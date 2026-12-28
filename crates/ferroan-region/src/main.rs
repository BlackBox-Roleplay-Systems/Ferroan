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
// Root-arrival and logout behavior ported from
//   Source/OpenSim.Region.CoreModules/ServiceConnectorsOut/GridUser/ActivityDetector.cs
//   Source/OpenSim.Region.CoreModules/ServiceConnectorsOut/Presence/PresenceDetector.cs
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs (Lookat)
//   Source/OpenSim.Region.Framework/Scenes/Scene.LoginArrivals.cs
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLUDPServer.cs (ping and outgoing workers)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs (async movement dispatch)
//   Source/OpenSim.Region.CoreModules/Framework/EntityTransfer/EntityTransferModule.cs
//     (TeleportAgentWithinRegion)
//   KanikaBreed/OpenSim-Tranquillity @ 40432e0f83d3802434f898a4e28687bd977d5cf5
// QR9 reference: Source/OpenSim.Region.ClientStack.LindenUDP/LLUDPServer.cs
// (HandleUseCircuitCode) and Source/OpenSim.Region.Framework/Scenes/{SceneBase,ScenePresence}.cs
// (AllocateLocalId and avatar creation) at c401bceecd1684832ae8ba86a31b5ee01a4ded7b.
// Ferroan changes: async lifecycle, generation-safe cleanup and process orchestration.
// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Register a single region with C# Robust and accept its local login messages.

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use std::env;
use std::net::{IpAddr, SocketAddr};
use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ferroan_client::{
    CapsRegistry, GroupChatPacket, HandshakeConfig, LandLayer, NameSource, RegionTerrainMessage,
    SceneAgentData, SceneAnswer, SceneRefused, SceneReply, TerrainHeightsMessage,
    TerrainTextureMessage, UserName,
};
use ferroan_config::{Config, RegionLoad};
use ferroan_region::config::{RegionConfig, RegionConfigError, StaffPermissions};
use ferroan_region::create_region::{CreateContext, KnownRegion, SceneRegistry};
use ferroan_region::fetch_caps::FetchCaps;
use ferroan_region::grid::{GridError, GridUserClient, PresenceClient};
use ferroan_region::groups::GroupsClient;
use ferroan_region::region_stop::{BackupSink, LiveBackup, finish_object_backup};
use ferroan_region::remote_admin::RemoteAdmin;
use ferroan_region::remote_asset::AssetClient;
use ferroan_region::simulation::{AcceptedAgent, SimulationState};
use ferroan_region::staff::StaffGate;
use ferroan_region::status::{RegionMeters, with_request_counts};
use ferroan_scene::TerrainFrame;
use tokio::net::TcpListener;
use tokio::sync::{Semaphore, mpsc, oneshot};
use uuid::Uuid;

#[cfg(test)]
use ferroan_client::CircuitServer;
#[cfg(test)]
use ferroan_client::SceneCall;
#[cfg(test)]
use ferroan_region::settings::region_info_model_for;
#[cfg(test)]
use ferroan_region::source_hop::HopEnv;
#[cfg(test)]
use ferroan_region::source_hop::HopPresence;
#[cfg(test)]
use tokio::sync::watch;

// Q795d: the areas that moved out of this file, one child module per area.
// Every item a move took out is `pub(super)` in its own, which is the
// visibility a private item of the crate root had, and each is re-bound
// below so this file's own code and its tests reach it by the name it had;
// a name only the tests reach is gated, so a non-test build warns of
// nothing. `serve` is in `startup`, split into one function per stage,
// its statements and their order unchanged, less a `mut` keyword the
// split leaves unused where the mutable use moved to a later stage. The
// move is re-runnable only
// while the branch carrying it is unmerged: `cargo xtask frame-split
// split-region <area>` reads an unsplit `main.rs` and rewrites the child
// modules from it, and refuses a file that already declares the areas'
// modules, as this file does once the move has run; a later round resolves
// in the child modules or restores the unsplit base and re-runs. The rest
// of the map is in docs/found/Q795.md.
mod circuit_dispatch;
mod group_bridge;
mod scene_call;
mod startup;

#[cfg(test)]
use circuit_dispatch::dispatch;
#[cfg(test)]
use circuit_dispatch::dispatch_circuits;
use ferroan_region::region_lifecycle;
use ferroan_region::region_restart;
#[cfg(test)]
use scene_call::scene_call;
use startup::start_region;
#[cfg(test)]
use startup::{serve, start_config};

#[derive(Debug, thiserror::Error)]
enum RunError {
    #[error("{0}")]
    Arguments(&'static str),
    #[error(transparent)]
    Config(#[from] RegionConfigError),
    /// `[RemoteAdmin] enabled_methods` names a method the plugin does not
    /// register (TB242). The pin throws `KeyNotFoundException` out of
    /// `Initialise`, because its catch is `NullReferenceException` only, so
    /// startup stops here too.
    #[error(transparent)]
    RemoteAdmin(#[from] ferroan_region::remote_admin::UnknownMethod),
    #[error(transparent)]
    Log(#[from] ferroan_log::LogError),
    #[error(transparent)]
    Grid(#[from] GridError),
    #[error(transparent)]
    Caps(#[from] ferroan_client::CapsError),
    #[error(transparent)]
    Circuit(#[from] ferroan_client::CircuitError),
    #[error("region I/O: {0}")]
    Io(#[from] std::io::Error),
    #[error("region task: {0}")]
    Task(#[from] tokio::task::JoinError),
    #[error("the circuit dispatcher stopped")]
    DispatcherStopped,
    #[error("timed out draining region logout notifications")]
    LogoutDrainTimeout,
    #[error("terrain: {0}")]
    Terrain(String),
    #[error("objects: {0}")]
    Objects(String),
    #[error("parcels: {0}")]
    Parcels(#[from] ferroan_scene::parcels::ParcelError),
    #[error("region settings: {0}")]
    Settings(String),
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("ferroan-region: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), RunError> {
    let Some(load) = arguments()? else {
        return Ok(());
    };
    let load = &load;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    // Q819: the loop is the only thing here that changed. The runtime is built
    // once and outlives every start, so `Handle::current` is the same for all of
    // them and the services door and the grid lane, which capture it, are not
    // left pointing at the threads of a runtime that has been dropped. The
    // configuration is read inside the start, so an edit an operator made during
    // the restart takes effect; the pin passes its process-level `Config` to
    // `SetupScene` instead (`OpenSimBase.cs` 452) and does not re-read the ini,
    // and `docs/found/Q819.md` records the divergence. An error from any start
    // ends the process the way an error from the first one does, because the
    // loop returns it unchanged and `main` prints it.
    // Q802: the saved-script store is one per process, created here and
    // cloned into every generation the loop runs: a stop's save writes the
    // entries into it and the next start's walk reads them back through the
    // frame. The pin's rows live in its SQLite `script_state.db` and survive
    // the process; Ferroan's store is in memory and lives within it
    // (`docs/found/Q802.md` records the divergence).
    let script_store = Arc::new(ferroan_scene::script_store::ScriptStore::new());
    // Q692: the one long-lived worker `region_lifecycle` holds both delayed
    // actions with. It is spawned once per process and never per request, which
    // is the row's rule and not a preference: a task started per call would
    // outlive the reply it was spawned for, and one started per delayed request
    // would hold a task for the length of that request's wait — up to an hour —
    // while `region.end-delay` refuses a longer one. `schedule` answers
    // `Refusal::NoWorker` once the abort below has taken its receiver, so a
    // request arriving after the loop is refused rather than silently dropped.
    let lifecycle = runtime.spawn(region_lifecycle::run());
    let started = runtime.block_on(region_restart::run_starts(move || {
        // Q819: the start is one named function and this loop is the only thing
        // between it and the runtime, so every generation clears the readout the
        // generation before it left. The clear is the start's and not the loop's,
        // so that a test driving the loop beside this crate's counter tests cannot
        // wipe a count it is measuring — a grep for `ferroan_diag::metrics()`
        // under `crates/ferroan-region/src` finds 80 reads across 25 files.
        let store = Arc::clone(&script_store);
        async move { start_region(load, store).await }
    }));
    // The loop has answered, so no start is waiting on a deadline and nothing is
    // left to fire. The worker is aborted rather than asked to stop: it holds no
    // state of its own beyond the slot's receiver, and an abort of a task parked
    // on a `watch` or a `sleep` needs no cleanup.
    lifecycle.abort();
    started?;
    Ok(())
}

fn arguments() -> Result<Option<RegionLoad>, RunError> {
    let mut argv = Config::default();
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => {
                println!(
                    "usage: ferroan-region [--inimaster FILE] [--inifile FILE] [--inidirectory DIR] [--background]"
                );
                return Ok(None);
            }
            "--inimaster" | "--inifile" | "--inidirectory" => {
                let value = args
                    .next()
                    .ok_or(RunError::Arguments("configuration option needs a value"))?;
                argv.set("Startup", &arg[2..], &value);
            }
            "--background" => {}
            _ => {
                return Err(RunError::Arguments(
                    "unsupported command-line argument; use --help",
                ));
            }
        }
    }
    Ok(Some(RegionLoad {
        config_dir: env::current_dir()?,
        argv,
        environment: env::vars().collect(),
    }))
}

/// `SendLandProperties` region values. The handshake word is the one stored
/// settings already applied, including `RestrictPushing`. A missing settings
/// row sends bonus 1. A missing estate leaves tax-free and the environment
/// override clear.
fn parcel_region(
    config: &RegionConfig,
    settings: Option<&ferroan_scene::RegionSettings>,
    estate: Option<&ferroan_scene::EstateAccess>,
) -> ferroan_scene::parcels::ParcelRegion {
    let object_bonus = settings.map(|row| row.object_bonus).unwrap_or(1.0);
    ferroan_scene::parcels::ParcelRegion::from_handshake(
        config.handshake.region_flags,
        object_bonus,
        config.object_capacity,
        estate.is_some_and(|access| access.tax_free),
        estate.is_some_and(|access| access.allow_environment_override),
    )
}

/// The region id the outgoing instant message carries: the stored row's when
/// there is one, the config's own otherwise. Every Pin10 store sets
/// `RegionUUID = regionUUID` on the default it returns for a missing row —
/// `SQLiteSimulationData.cs` 489-497, `MySQLSimulationData.cs` 864-865,
/// `NullSimulationData.cs` 105-109 — and `Scene.cs` 895 loads it with
/// `RegionInfo.RegionID`, so the pin's `GridInstantMessage` (96-99) always
/// carries the region's own uuid; a row is looked up by that id, so
/// `row.region_id` equals `config.id` when a row exists.
fn im_region_id_of(
    settings: Option<&ferroan_scene::RegionSettings>,
    config: &RegionConfig,
) -> Uuid {
    settings.map(|row| row.region_id).unwrap_or(config.id)
}

/// The three agent rules the parcel map holds, installed from one gate
/// (Q706's review): `Permissions.IsGod` at 1731 for the force owner,
/// `sp.IsGod` at 2398 for the god mark, and `GodController.UserLevel` at 2562
/// for the parcel freeze. The first two are different predicates in the pin and
/// disagree for a grid god who has not turned god mode on
/// ([`StaffGate::is_god_mode`]); [`god_mark_post`]'s pre-check reads the
/// second, so what this installs and what the pre-check refuses are the same
/// answer off the same cached level. The third is the cached level itself and
/// not either fold, because 2562 tests the account number alone: on the
/// shipped section it refuses a freeze for a grid god at level 200, the level
/// alone putting them outside 2562's `< 200` test where the second fold would
/// need a mode key that section carries neither of — and freezes an estate
/// owner at level 0 that both folds refuse, so a gate that read the second
/// fold instead would freeze that grid god. The direction that needs a
/// configured section is the estate owner's: `region_owner_is_god` and
/// `implicit_gods` on make them a god for 2398 at a level 2562 still freezes
/// (Q658a's review).
///
/// Extracted from `serve` for the reason [`region_info_model_for`] is: a map
/// that never gets these rules refuses everyone, because `ParcelMap`'s
/// installed defaults answer false — and for the level the default answers
/// `None`, which the freeze's gate reads as the 0 a missing account stores.
/// Every other god-mark test in this crate puts rules of its own on a map it
/// builds, so deleting the call in `serve` would leave the suite green while a
/// shipped region alerted a god the gate admits and froze one the pin refuses.
fn install_agent_rules(map: &ferroan_scene::parcels::ParcelMap, staff: &StaffGate) {
    let administrator = staff.clone();
    let god = staff.clone();
    let level = staff.clone();
    map.set_administrator(Arc::new(move |agent| administrator.is_administrator(agent)));
    map.set_god_mode(Arc::new(move |agent| god.is_god_mode(agent, None)));
    map.set_user_level(Arc::new(move |agent| level.cached_level(agent)));
}

/// The region values the frame's parcel elements, `SimStats` report and
/// region-identity script calls read: the parcel element's D108 flags and
/// `RegionInfo.ObjectCapacity`, the `EstateManagementModule.GetRegionFlags`
/// word the report writes at offset 18 (`SimStatsReporter.cs` 185, 260–266
/// and 405–409), `RegionLocX` and `RegionLocY`, and `RegionInfo.ExternalHostName`
/// for `llGetSimulatorHostname` (Q459).
async fn install_region_values(
    frame: &TerrainFrame,
    config: &RegionConfig,
    settings: Option<&ferroan_scene::RegionSettings>,
    estate: Option<&ferroan_scene::EstateAccess>,
) {
    let installed = parcel_region(config, settings, estate);
    match frame.set_parcel_region(installed) {
        Ok(pending) => {
            if let Err(error) = pending.wait().await {
                tracing::warn!("ferroan-region: parcel region values were not installed: {error}");
            }
        }
        Err(error) => {
            tracing::warn!("ferroan-region: parcel region values were not installed: {error}");
        }
    }
    // `estateModule.GetRegionFlags()` (`SimStatsReporter.cs` 260–266), computed
    // from the same loaded rows the pin's module reads. The parcel element
    // keeps its D108 word; this is the report's own.
    let stats_flags = ferroan_scene::estate_region_flags(settings, estate);
    match frame.stats_region_flags(Some(stats_flags)) {
        Ok(pending) => {
            if let Err(error) = pending.wait().await {
                tracing::warn!(
                    "ferroan-region: sim stats region flags were not installed: {error}"
                );
            }
        }
        Err(error) => {
            tracing::warn!("ferroan-region: sim stats region flags were not installed: {error}");
        }
    }
    match frame.set_region_location(config.location) {
        Ok(pending) => {
            if let Err(error) = pending.wait().await {
                tracing::warn!("ferroan-region: region location was not installed: {error}");
            }
        }
        Err(error) => {
            tracing::warn!("ferroan-region: region location was not installed: {error}");
        }
    }
    // `RegionInfo.RegionHandle` (Q701b): the word the handshake advertises
    // and the `ParcelInfoRequest` handler compares the parsed parcel id
    // against, deriving the reply's `GlobalX/Y` from its world metres.
    match frame.set_region_handle(config.handle()) {
        Ok(pending) => {
            if let Err(error) = pending.wait().await {
                tracing::warn!("ferroan-region: the region handle was not installed: {error}");
            }
        }
        Err(error) => {
            tracing::warn!("ferroan-region: the region handle was not installed: {error}");
        }
    }
    // `RegionInfo.ExternalHostName` (`RegionInfo.cs` 197–206, 374–379), the
    // host name `llGetSimulatorHostname` answers (`LSLSystemAPI.cs` 1882;
    // Q459). The config key is already bounded where it is read
    // (`config.rs` 537–549: no `SYSTEMIP`, at most 253 bytes), so this
    // installs the value as parsed and adds no second bound.
    match frame.set_simulator_hostname(config.external_host.clone()) {
        Ok(pending) => {
            if let Err(error) = pending.wait().await {
                tracing::warn!("ferroan-region: simulator hostname was not installed: {error}");
            }
        }
        Err(error) => {
            tracing::warn!("ferroan-region: simulator hostname was not installed: {error}");
        }
    }
    // `RegionInfo.RegionSettings.RegionUUID`, which the pin's
    // `GridInstantMessage` constructor reads for every instant message it
    // builds (Q625). The id is always the region's own, with or without a
    // stored row: every Pin10 store sets `RegionUUID = regionUUID` on the
    // default it returns for a missing row, and a row is looked up by
    // `config.id`, so `row.region_id` equals it anyway.
    match frame.set_im_region(im_region_id_of(settings, config)) {
        Ok(pending) => {
            if let Err(error) = pending.wait().await {
                tracing::warn!(
                    "ferroan-region: the instant-message region id was not installed: {error}"
                );
            }
        }
        Err(error) => {
            tracing::warn!(
                "ferroan-region: the instant-message region id was not installed: {error}"
            );
        }
    }
    // `RegionInfo.RegionSettings.AllowDamage` (`RegionSettings.cs` 148–152), the
    // region flag the script rows gate damage on (`LSLSystemAPI.cs` 13287, 20164
    // and 21741; `OSSL_Api.cs` 3840). The scene holds it beside the damage door
    // (Q572), and `the_stored_allow_damage_reaches_the_scene` drives it from a
    // stored row. The write path is the estates plan's region-options row.
    if let Some(settings) = settings {
        match frame.allow_damage(Some(settings.allow_damage)) {
            Ok(pending) => {
                if let Err(error) = pending.wait().await {
                    tracing::warn!("ferroan-region: AllowDamage was not installed: {error}");
                }
            }
            Err(error) => {
                tracing::warn!("ferroan-region: AllowDamage was not installed: {error}");
            }
        }
        // `LandObject.CanResell` (738-743) reads this on every sale edit.
        // A missing settings row keeps the pin's initializer, true, so
        // only a loaded row installs.
        match frame.set_allow_land_resell(settings.allow_land_resell) {
            Ok(pending) => {
                if let Err(error) = pending.wait().await {
                    tracing::warn!("ferroan-region: land resell was not installed: {error}");
                }
            }
            Err(error) => {
                tracing::warn!("ferroan-region: land resell was not installed: {error}");
            }
        }
        // `JoinDivideAllowed` (LandManagementModule.cs 1331-1336) reads this
        // before `Subdivide` (1230) and `Join` (1348) do anything else. A
        // missing settings row keeps the pin's initializer, true
        // (RegionSettings.cs 169), so only a loaded row installs.
        match frame.set_allow_land_join_divide(settings.allow_land_join_divide) {
            Ok(pending) => {
                if let Err(error) = pending.wait().await {
                    tracing::warn!(
                        "ferroan-region: land join and divide was not installed: {error}"
                    );
                }
            }
            Err(error) => {
                tracing::warn!("ferroan-region: land join and divide was not installed: {error}");
            }
        }
    }
    // `LandObject.UpdateLandProperties` forces the estate's deny
    // bits onto every parcel edit (688-699), so the region reads
    // them with the rest of the estate row. What it forces is
    // `EstateSettings.DenyMinors` and `DenyAnonymous`, whose getters are
    // `DoDenyMinors && m_DenyMinors` (EstateSettings.cs 236-239,
    // 156-159): `EstateManagementModule.RegionLoaded` (118-124) sets the
    // `DoDeny` halves from the two `[EstateManagement]` ignore keys, which
    // default to true with the section present — the shipped
    // `RegionServerDefaults.ini` 636-645 carries it with both keys
    // commented out — so a stock region stores the bits and does not
    // enforce them, and a config without the section enforces (the
    // module's field initializer, false, 60-61).
    if let (Some(map), Some(access)) = (frame.parcels(), estate) {
        map.set_estate_deny(
            access.deny_minors && !config.estate_ignore_minors,
            access.deny_anonymous && !config.estate_ignore_anonymous,
        );
    }
    // The parcel edit gate's permissions mode (Q647): `StaffPermissions`
    // folds one-to-one into the scene's `PermissionMode`. Enforcement keeps
    // the folded rules; bypass (`serverside_object_permissions = false`) and
    // no `DefaultPermissionsModule` answer through the edit's mode arms, as
    // the pin's `CanEditParcelProperties` (PermissionsModule.cs 1407-1408)
    // and the handler-less `Scene.Permissions` (942-953) do.
    let edit_permissions = match config.staff_permissions {
        StaffPermissions::NoModule => ferroan_scene::client_flags::PermissionMode::NoModule,
        StaffPermissions::Bypass => ferroan_scene::client_flags::PermissionMode::Bypass,
        StaffPermissions::Enforce => ferroan_scene::client_flags::PermissionMode::Enforce,
    };
    match frame.set_edit_permissions(edit_permissions) {
        Ok(pending) => {
            if let Err(error) = pending.wait().await {
                tracing::warn!("ferroan-region: the permissions mode was not installed: {error}");
            }
        }
        Err(error) => {
            tracing::warn!("ferroan-region: the permissions mode was not installed: {error}");
        }
    }
}

/// The region's HTTP app mounted the way `serve` mounts it: the remote-admin
/// middleware in front when the bind policy is `Shared`, the request counters
/// behind it, and the connect-info carry the middleware's address check reads.
///
/// `serve` and this file's `the_shared_mount_dispatches_the_root` both go
/// through here, the test over a real socket, so the two cannot drift apart:
/// a removed layer or a dropped carry fails the test and not only production
/// (Q688's first-pass review). The middleware answers the root for every
/// method but OPTIONS and passes everything else on, so the caps fallback
/// keeps answering `/` for OPTIONS as it does when remote admin is off.
fn shared_http_service(
    app: axum::Router,
    admin: Option<Arc<RemoteAdmin>>,
    meters: Arc<RegionMeters>,
) -> axum::extract::connect_info::IntoMakeServiceWithConnectInfo<axum::Router, SocketAddr> {
    let mut app = app;
    if let Some(admin) = admin {
        app = app.layer(axum::middleware::from_fn_with_state(
            admin,
            RemoteAdmin::middleware,
        ));
    }
    with_request_counts(app, meters).into_make_service_with_connect_info::<SocketAddr>()
}

/// The dedicated remote-admin listener's whole mount (P5.74): the
/// `BindPolicy::Listen` address and port resolved to the socket the policy
/// chose — an empty `bind_ip_address` binds where `[Network] bind_ip_address`
/// says, which is what `MainServer.DefaultListenIPAddress` holds
/// (`MainServer.cs` 394) — bound, and the router served with the connect-info
/// carry the dispatch reads the caller from. `serve` and this file's
/// `the_dedicated_listener_mount_dispatches_the_root` both go through here,
/// the test over a real socket, so the two cannot drift apart: a dropped
/// carry, a swapped fallback address or a router no longer wrapped in the
/// carry fails the test and not only production — the dedicated half of the
/// gap Q688's first-pass review closed for the shared mount.
async fn dedicated_admin_mount(
    admin: Arc<RemoteAdmin>,
    address: Option<IpAddr>,
    port: u16,
    http_ip: IpAddr,
) -> Result<
    (
        TcpListener,
        axum::extract::connect_info::IntoMakeServiceWithConnectInfo<axum::Router, SocketAddr>,
    ),
    RunError,
> {
    let socket = SocketAddr::new(address.unwrap_or(http_ip), port);
    tracing::info!("ferroan-region: remote admin listening on {socket}");
    let listener = TcpListener::bind(socket).await?;
    Ok((
        listener,
        RemoteAdmin::router(admin).into_make_service_with_connect_info::<SocketAddr>(),
    ))
}

/// What `admin_create_region` runs on (P5.75, Q689), built for a bound
/// listener. The registry starts with the one region this process holds, the
/// way the pin's `SceneManager` starts with the regions its configuration
/// loaded. The estate store is opened here and kept for the process, because
/// every create call writes through it; a store that is not configured, is a
/// SQLite file that is not there, or will not open leaves the context without
/// one, and the create flow answers that with the pin's null-service text
/// (docs/found/Q689.md records the decision).
async fn build_create_context(config: &RegionConfig) -> CreateContext {
    let estate = match (config.estate_store.as_deref(), config.estate_kind) {
        (Some(connection), Some(kind)) => {
            match ferroan_scene::open_create_pool(connection, kind).await {
                Ok(Some(pool)) => Some(pool),
                Ok(None) => {
                    tracing::warn!(
                        "ferroan-region: the configured estate store is a SQLite file \
                         that is not on disk ({connection}); admin_create_region will \
                         refuse until the file exists"
                    );
                    None
                }
                Err(error) => {
                    tracing::warn!(
                        "ferroan-region: the estate store was not opened for remote-admin \
                         create: {error}; admin_create_region will refuse until one is"
                    );
                    None
                }
            }
        }
        _ => {
            tracing::warn!(
                "ferroan-region: no estate store is configured; admin_create_region will \
                 refuse until one is"
            );
            None
        }
    };
    CreateContext::new(
        SceneRegistry::new(vec![KnownRegion {
            name: config.name.clone(),
            id: config.id,
            loc_x: config.location[0],
            loc_y: config.location[1],
            addr: config.udp_bind.ip(),
            port: config.udp_bind.port(),
            scope_id: config.scope_id,
        }]),
        estate,
        config.user_account_server_uri.clone(),
        config.regions_dir.clone(),
        config.remote_admin.region_limit.clone(),
        config.remote_admin.create_region_enable_voice.clone(),
        config.remote_admin.create_region_public.clone(),
        config.remote_admin.region_file_template.clone(),
    )
}

/// The `SimulatorGeo` the region installs for `llGetEnv` and
/// `llRequestSimulatorData` (Q460), composed from the region config: the world
/// location is the config's location scaled by `Constants.RegionSize` (256),
/// the size and external host and scope id the config's own fields, and the
/// version texts the geometry's defaults (Q435's answer 5). Factored out of
/// `serve` so the composition is tested against a configured location rather
/// than only through the replay's hand-written geometry.
fn simulator_geo(config: &RegionConfig) -> ferroan_scene::simulator_data::SimulatorGeo {
    ferroan_scene::simulator_data::SimulatorGeo {
        world_loc: (
            config.location[0].wrapping_mul(256),
            config.location[1].wrapping_mul(256),
        ),
        size: (config.size[0], config.size[1]),
        external_host: config.external_host.clone(),
        scope_id: config.scope_id,
        ..Default::default()
    }
}

/// The deregistration error and the backup error are both reported. The save
/// has already run. An earlier shutdown error is kept when only the backup fails.
fn finish_region(
    outcome: Result<(), RunError>,
    deregistered: Result<(), GridError>,
    saved: Result<(), String>,
) -> Result<(), RunError> {
    match (deregistered, saved) {
        (Ok(()), Ok(())) => outcome,
        (Err(grid), Ok(())) => {
            if let Err(error) = &outcome {
                tracing::error!("ferroan-region: shutdown stopped early: {error}");
            }
            Err(grid.into())
        }
        (Ok(()), Err(backup)) => {
            if outcome.is_err() {
                tracing::error!("ferroan-region: shutdown backup failed: {backup}");
                outcome
            } else {
                Err(RunError::Objects(backup))
            }
        }
        (Err(grid), Err(backup)) => Err(RunError::Objects(format!(
            "grid deregistration failed: {grid}; object backup failed: {backup}"
        ))),
    }
}

/// SQLite and MySQL regions queue prim backup on the frame and write it here
/// (Q75, P2.9b). Another store logs once and does not write. `PeriodicBackup`
/// stays the scene default, true.
async fn start_object_backup(
    frame: Option<&Arc<TerrainFrame>>,
    config: &RegionConfig,
) -> Option<LiveBackup> {
    let frame = frame?;
    let mut policy = config.backup.clone();
    let writes = config
        .object_store
        .as_ref()
        .is_some_and(|store| ferroan_region::objects::writes_object_backup(store.kind));
    if !writes {
        if config.object_store.is_some() {
            tracing::info!(
                "ferroan-region: object backup does not write this store; batches are dropped"
            );
        }
        policy.use_backup = false;
        policy.periodic = false;
        if let Err(error) = install_backup(frame, policy).await {
            tracing::warn!("ferroan-region: backup policy was not installed: {error}");
        }
        return None;
    }
    let store = config.object_store.clone()?;
    let Some(rx) = frame.take_backup_inbox() else {
        tracing::warn!("ferroan-region: backup queue was already taken");
        return None;
    };
    let parcel = default_parcel_identity(frame, config);
    let tx = frame.backup_sender();
    let task = ferroan_region::objects::spawn_backup_writer(rx, store, config.id, parcel);
    if let Err(error) = install_backup(frame, policy).await {
        tracing::warn!("ferroan-region: backup policy was not installed: {error}");
    }
    Some(LiveBackup::new(tx, task))
}

async fn install_backup(
    frame: &TerrainFrame,
    policy: ferroan_scene::BackupPolicy,
) -> Result<(), String> {
    frame
        .install_backup(policy)
        .map_err(|error| error.to_string())?
        .wait()
        .await
        .map_err(|error| error.to_string())
}

fn default_parcel_identity(
    frame: &TerrainFrame,
    config: &RegionConfig,
) -> ferroan_scene::DefaultParcel {
    if let Some(map) = frame.parcels()
        // Q648: the same rule the frame's store-write gate reads, so the
        // initial write and an edit's upsert name one parcel.
        && let Some(parcel) = map.default_parcel()
    {
        return ferroan_scene::DefaultParcel {
            id: parcel.id,
            owner: parcel.owner,
            claim_date: parcel.claim_date,
            local_id: parcel.local_id,
        };
    }
    ferroan_scene::DefaultParcel {
        id: Uuid::nil(),
        owner: config.estate_owner,
        claim_date: 0,
        local_id: 1,
    }
}

async fn notify_startup(grid_user: &GridUserClient, region: uuid::Uuid) {
    if let Err(error) = grid_user.logged_out_region(region).await {
        tracing::error!("ferroan-region: startup GridUser cleanup failed: {error}");
    }
}

/// `EnvironmentModule.Initialise` and `RegionLoaded` (76-92, 118-205): the
/// cap gate from the config, then — enabled — the default day asset, the
/// stored row with its WindLight migration and the clock reset. The asset
/// fetch is the region's asset client, the read the row names:
/// `asset.remote-body` bounds its body and `remote_asset` reports a hit
/// through ferroan-diag. A client that is absent or whose read fails answers
/// the null-asset branch; `docs/found/Q569c.md` records the pin's throw for
/// a missing asset service and this part's recorded divergence.
async fn load_environment_module(
    config: &RegionConfig,
) -> Result<ferroan_scene::EnvironmentModule, RunError> {
    let mut module = ferroan_scene::EnvironmentModule::new(config.id, config.name.clone());
    module.initialise(config.environment_settings_cap.as_deref());
    if !module.enabled() {
        return Ok(module);
    }
    let http = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(30))
        .build()
        .ok();
    let assets = http.and_then(|http| AssetClient::new(&config.asset_server_uri, http));
    let pool = match config.object_store.as_ref() {
        Some(store) => {
            let backend = match store.kind {
                ferroan_scene::ObjectStoreKind::Sqlite => ferroan_db::Backend::Sqlite,
                ferroan_scene::ObjectStoreKind::Mysql => ferroan_db::Backend::Mysql,
                ferroan_scene::ObjectStoreKind::Postgres => ferroan_db::Backend::Postgres,
            };
            // SQLite, as `open_region_settings` and the terrain load do: a
            // missing file stores nothing, and the pool never creates one
            // (`create_if_missing(false)`), so the module reads no stored row
            // and runs fresh — the shape an absent store takes. The
            // console-forms harness deletes the file between its two runs, and
            // failing the start there hid the module behind a store the rest
            // of the startup already treats as empty. Every other open
            // failure — permissions, a wrong schema, a remote store down —
            // stays fatal.
            let missing = store.kind == ferroan_scene::ObjectStoreKind::Sqlite
                && !ferroan_db::sqlite_filename(&store.connection)
                    .map_err(|error| RunError::Settings(error.to_string()))?
                    .exists();
            if missing {
                None
            } else {
                Some(
                    ferroan_db::Pool::open(backend, &store.connection, &["RegionStore"])
                        .await
                        .map_err(|error| RunError::Settings(error.to_string()))?,
                )
            }
        }
        None => None,
    };
    let result = module
        .region_loaded(pool.as_ref(), |id| {
            let assets = assets.clone();
            async move {
                match assets {
                    Some(client) => client.get(id).await.ok().flatten().map(|asset| asset.data),
                    None => None,
                }
            }
        })
        .await;
    if let Some(pool) = pool {
        pool.close().await;
    }
    result.map_err(|error| RunError::Settings(error.to_string()))?;
    if module.region_environment().is_some() {
        tracing::info!(
            "ferroan-region: applied region environment version {}",
            module.region_environment_version()
        );
    } else {
        tracing::info!("ferroan-region: no region environment is applied");
    }
    Ok(module)
}

async fn load_stored_settings(
    config: &mut RegionConfig,
) -> Result<Option<std::sync::Arc<ferroan_scene::RegionSettings>>, RunError> {
    ferroan_region::settings::apply_stored_settings(
        config.object_store.as_ref(),
        config.id,
        &mut config.handshake,
    )
    .await
    .map_err(RunError::Settings)
}

async fn load_stored_objects(
    config: &RegionConfig,
) -> Result<Arc<Vec<ferroan_scene::ObjectGroup>>, RunError> {
    let stored =
        ferroan_region::objects::load_stored_objects(config.object_store.as_ref(), config.id)
            .await
            .map_err(RunError::Objects)?;
    let (objects, prims) = {
        let prims: usize = stored.groups.iter().map(|group| group.parts.len()).sum();
        (stored.groups.len(), prims)
    };
    tracing::info!(
        "ferroan-region: loaded {objects} objects, {prims} prims in {ms} ms",
        ms = stored.elapsed_ms
    );
    Ok(stored.groups)
}

async fn load_terrain(config: &RegionConfig) -> Result<Option<Arc<TerrainFrame>>, RunError> {
    // `SimulationDataService` keeps terrain in the same store as prims and
    // settings: `[SimulationDataStore]` over `[DatabaseService]`.
    let mut baked: Option<ferroan_scene::Heightmap> = None;
    let map = match config.object_store.as_ref() {
        Some(store) => {
            let width = i32::try_from(config.size[0]).unwrap_or(i32::MAX);
            let height = i32::try_from(config.size[1]).unwrap_or(i32::MAX);
            let loaded = ferroan_scene::load_world_map(
                &store.connection,
                store.kind,
                config.id,
                width,
                height,
                config.initial_terrain,
            )
            .await
            .map_err(|error| RunError::Terrain(error.to_string()))?;
            log_world_map(&loaded, config.initial_terrain);
            baked = loaded.baked;
            Some(loaded.map)
        }
        None => None,
    };
    let parcels = match &config.object_store {
        Some(store) => {
            let parcels = ferroan_scene::parcels::open_stored_parcels(
                Some(&store.connection),
                store.kind,
                config.id,
                config.size,
                config.estate_owner,
            )
            .await?;
            tracing::info!("ferroan-region: loaded {} parcels", parcels.parcels().len());
            Some(parcels)
        }
        None => {
            let parcels = ferroan_scene::parcels::open_parcels(
                None,
                config.id,
                config.size,
                config.estate_owner,
            )
            .await?;
            tracing::info!("ferroan-region: loaded {} parcels", parcels.parcels().len());
            Some(parcels)
        }
    };
    let objects = load_stored_objects(config).await?;
    // Q153c: the region's own ini, so `[Startup] physics = Jolt` selects the Jolt
    // characters as an avatar's position writer. Every other door keeps D38's
    // stand-in whatever config it is handed, because the rigs' default config
    // already carries the production default for that key.
    let frame = TerrainFrame::with_region_ini(
        map,
        parcels,
        objects,
        config.prim_scale_limits,
        config.physics_scale_limits,
        config.collidable_prims,
        config.viewer_objects_cache,
        config.name.clone(),
        config.server.clone(),
    )
    .map_err(|error| RunError::Terrain(error.to_string()))?;
    frame.set_physical_prims(config.physical_prims);
    frame.set_linkset_capacity(config.linkset_prims);
    frame.set_propagate_permissions(config.propagate_permissions);
    // `BypassPermissions` is the module's `m_bypassPermissions`
    // (`PermissionsModule.cs` 158): true while server-side object permissions
    // are off, and true with no module at all, where
    // `Scene.Permissions.BypassPermissions` finds no handler and answers true
    // (`Scene.Permissions.cs` 222–234). The buy's `SetOwner` fold gate and
    // the contents move's removal gate read it (Q711).
    frame.set_bypass_permissions(config.staff_permissions != StaffPermissions::Enforce);
    // `TerrainModule.AddRegion`'s `m_baked` (`TerrainModule.cs` 243-250,
    // Q624): the pin's `Scene.Bakedmap` row is the estate-limit baseline and
    // the `Revert` brush's revert map. The store's row goes in before any
    // login can brush; when the store had none, the frame thread holds its
    // own copy of the startup map, as the pin's `UpdateBakedMap` (752-758)
    // copies the channel when `Scene.Bakedmap` is null.
    if let Some(baked) = baked {
        frame
            .set_baked_terrain(baked)
            .map_err(|error| RunError::Terrain(error.to_string()))?
            .wait()
            .await
            .map_err(|error| RunError::Terrain(error.to_string()))?;
    }
    frame
        .set_fly_slow(config.fly_slow)
        .map_err(|error| RunError::Terrain(error.to_string()))?
        .wait()
        .await
        .map_err(|error| RunError::Terrain(error.to_string()))?;
    // The script engine's god-function switch (Q496, D222):
    // `PhloxEngine.Initialise` reads `AllowGodFunctions` from
    // `[InWorldz.Phlox]` then `[YEngine]` before anything runs
    // (`PhloxEngine.cs` 293-298), and `llSetObjectPermMask` gates on it
    // before the administrator rule. Installed before logins, as the
    // engine's own `Initialise` is; false until then, as the engine's
    // default is.
    frame
        .set_allow_god_functions(config.allow_god_functions)
        .map_err(|error| RunError::Terrain(error.to_string()))?
        .wait()
        .await
        .map_err(|error| RunError::Terrain(error.to_string()))?;
    // `Scene.LegacySitOffsets` (`Scene.cs` 236, 985): the seated pose lift the
    // region's config picks, installed before logins as the pin's `Initialise`
    // runs before the first client and each presence copies the scene's value
    // at its login (`ScenePresence.cs` 1205).
    frame
        .set_legacy_sit_offsets(config.legacy_sit_offsets)
        .map_err(|error| RunError::Terrain(error.to_string()))?
        .wait()
        .await
        .map_err(|error| RunError::Terrain(error.to_string()))?;
    frame
        .set_use_trash_on_delete(config.use_trash_on_delete)
        .map_err(|error| RunError::Terrain(error.to_string()))?
        .wait()
        .await
        .map_err(|error| RunError::Terrain(error.to_string()))?;
    // The `[Economy]` money module (Q614): installed before logins, as the
    // pin's `Initialise` runs before the first client.
    frame
        .set_money_config(config.money.clone())
        .map_err(|error| RunError::Terrain(error.to_string()))?
        .wait()
        .await
        .map_err(|error| RunError::Terrain(error.to_string()))?;
    // The `[NPC]` module (Q627): the same install point, as the pin's
    // `NPCModule.Initialise` and `BotManager.Initialise` both run before the
    // first region is added.
    frame
        .set_npc_config(config.npc.clone())
        .map_err(|error| RunError::Terrain(error.to_string()))?
        .wait()
        .await
        .map_err(|error| RunError::Terrain(error.to_string()))?;
    // The `[Dwell]` module (Q654): `DefaultDwellModule.Initialise`
    // (`DwellModule.cs` 52-63) reads the section before the first client,
    // and the region installs the resolved flag here.
    frame
        .set_dwell_module(config.dwell_module)
        .map_err(|error| RunError::Terrain(error.to_string()))?
        .wait()
        .await
        .map_err(|error| RunError::Terrain(error.to_string()))?;
    // The `[LandManagement]` ban keys (Q704): `LandManagementModule.Initialise`
    // (`LandManagementModule.cs` 143-148) reads them before the first client,
    // and the region installs the resolved three here — the 147-148 fold
    // applied and the height kept as read, both on the config side.
    frame
        .set_ban_lines(config.ban_lines.clone())
        .map_err(|error| RunError::Terrain(error.to_string()))?
        .wait()
        .await
        .map_err(|error| RunError::Terrain(error.to_string()))?;
    // `Scene.RegionInfo.RegionHandle`: the dwell reply's `LandData.FakeID`
    // packs it with the parcel's last marked cell (`LandObject.cs` 1292).
    // Installed before logins, as the pin computes `FakeID` when it loads
    // the land.
    frame
        .set_region_handle(config.handle())
        .map_err(|error| RunError::Terrain(error.to_string()))?
        .wait()
        .await
        .map_err(|error| RunError::Terrain(error.to_string()))?;
    // The `[Map]`/`[Startup]` `WorldMapModule` key (Q740): the same install
    // point, as the pin's `WorldMapModule.Initialise` and `AddRegion` run
    // before the first client, and the `refreshmapvisibility` case's
    // `RequestModuleInterface<IWorldMapModule>()` reads their registration.
    frame
        .set_world_map_module(config.world_map_module.clone())
        .map_err(|error| RunError::Terrain(error.to_string()))?
        .wait()
        .await
        .map_err(|error| RunError::Terrain(error.to_string()))?;
    // The region's grid identity (Q544): `Scene.cs` 948 builds
    // `SceneGridInfo` from the region's config and `RegionInfo.ServerURI`
    // before the first script, and the six `osGet*` grid getters read it.
    // The frame resolved the config side at open with an empty server URI;
    // the region installs the resolved pair — the same server tree the
    // frame's own resolution and `RegionConfig.grid_home` read — before
    // logins, as the pin's constructor runs before the first script.
    frame
        .set_grid_info(ferroan_scene::grid_info::GridInfo::from_config(
            &config.server,
            &config.server_uri,
        ))
        .map_err(|error| RunError::Terrain(error.to_string()))?
        .wait()
        .await
        .map_err(|error| RunError::Terrain(error.to_string()))?;
    // The `[Attachments]` module (Q571b): the same install point, as the pin's
    // module loader runs `AttachmentsModule.Initialise` before the first
    // client and `AddRegion`/`RegionLoaded` — with the inventory-access gate
    // (111–121) — before the region advertises. The gate's input is the
    // resolved `[Modules] InventoryAccessModule` verdict; the answer, the
    // module's active state, the startup reads back for the console
    // registrations and the gate's warning.
    frame
        .set_attachments_config(config.attachments.clone(), config.inventory_access)
        .map_err(|error| RunError::Terrain(error.to_string()))?
        .wait()
        .await
        .map_err(|error| RunError::Terrain(error.to_string()))?;
    frame
        .set_interest(
            config.objects_culling_by_distance,
            config.support_viewer_objects_cache,
            config.reprioritization_interval_ms,
            config.root_reprioritization_distance,
        )
        .map_err(|error| RunError::Terrain(error.to_string()))?
        .wait()
        .await
        .map_err(|error| RunError::Terrain(error.to_string()))?;
    // `[Sounds] MaxDistance`, `RegionInfo.RegionHandle` and the `[Sounds]
    // Module` gate, the `SoundModule` values the frame does not own (Q613).
    frame
        .set_sound(
            config.sound_max_distance,
            config.handle(),
            config.sound_enabled,
        )
        .map_err(|error| RunError::Terrain(error.to_string()))?
        .wait()
        .await
        .map_err(|error| RunError::Terrain(error.to_string()))?;
    Ok(Some(Arc::new(frame)))
}

/// The region's local dynamic-texture assets (Q604): the frame's scene
/// caches the pin's `iac.Cache` entries there, and the `GetTexture` cap
/// reads them ahead of the asset service, as the pin's
/// `FlotsamAssetCache` answers a cache hit before it asks the service and
/// dynamic images never leave the region (`DynamicTextureModule.cs` 531,
/// 534). `serve` makes this one call, and the region's cap-wiring test
/// drives the cap through it, so a dropped bind reddens that test.
fn wire_dynamic_assets(fetch: &FetchCaps, terrain: &Option<Arc<TerrainFrame>>) {
    if let Some(terrain) = terrain {
        fetch.bind_dynamic_assets(terrain.dynamic_assets());
    }
}

/// The four console commands `AttachmentsModule.RegionLoaded` (123–150)
/// registers while the module is active (Q571b), in the pin's registration
/// order. Ferroan's remote console is the only console surface, so the region
/// console's `set auto_grant_attach_perms` lands here too — without the
/// invoker UUID `RegionConsoleModule.RunCommand` (125–126) appends, the
/// remote console having no invoker (`docs/found/Q571b.md` records the
/// mapping). Each handler runs on the console's blocking thread and waits on
/// the frame for the command's output; a stopped frame answers its error text
/// as the console line.
fn register_attachments_console(frame: Arc<TerrainFrame>, log_guard: &ferroan_log::Guard) {
    use ferroan_scene::attachments;

    log_guard.register_console_command(
        &["set", "auto_grant_attach_perms"],
        attachments::HELP_SET_AUTO_GRANT_ATTACH_PERMS,
        {
            let frame = Arc::clone(&frame);
            move |args: &[&str]| {
                let args: Vec<String> = args.iter().map(|word| word.to_string()).collect();
                frame
                    .set_auto_grant_attach_perms(args)
                    .and_then(ferroan_scene::Pending::blocking_wait)
                    .unwrap_or_else(|error| error.to_string())
            }
        },
    );
    log_guard.register_console_command(
        &["debug", "attachments", "log"],
        attachments::HELP_DEBUG_ATTACHMENTS_LOG,
        {
            let frame = Arc::clone(&frame);
            move |args: &[&str]| {
                let args: Vec<String> = args.iter().map(|word| word.to_string()).collect();
                frame
                    .debug_attachments_log(args)
                    .and_then(ferroan_scene::Pending::blocking_wait)
                    .unwrap_or_else(|error| error.to_string())
            }
        },
    );
    log_guard.register_console_command(
        &["debug", "attachments", "status"],
        attachments::HELP_DEBUG_ATTACHMENTS_STATUS,
        {
            let frame = Arc::clone(&frame);
            move |_args: &[&str]| {
                frame
                    .debug_attachments_status()
                    .and_then(ferroan_scene::Pending::blocking_wait)
                    .unwrap_or_else(|error| error.to_string())
            }
        },
    );
    log_guard.register_console_command(
        &["attachments", "show"],
        attachments::HELP_SHOW_ATTACHMENTS,
        {
            let frame = Arc::clone(&frame);
            move |args: &[&str]| {
                let names: Vec<String> = args.iter().map(|word| word.to_string()).collect();
                frame
                    .show_attachments(names)
                    .and_then(ferroan_scene::Pending::blocking_wait)
                    .unwrap_or_else(|error| error.to_string())
            }
        },
    );
}

/// Ferroan's lines for the cases `Scene.LoadWorldMap` logs.
fn log_world_map(loaded: &ferroan_scene::WorldMap, initial: ferroan_scene::InitialTerrain) {
    use ferroan_scene::TerrainSource;
    let name = match initial {
        ferroan_scene::InitialTerrain::Flat => "flat",
        ferroan_scene::InitialTerrain::PinheadIsland => "pinhead-island",
    };
    match loaded.source {
        TerrainSource::Stored => {}
        TerrainSource::Baked => {
            tracing::warn!("ferroan-region: terrain not found. Used stored baked terrain.");
        }
        TerrainSource::Generated => tracing::info!(
            "ferroan-region: no default terrain. Generated {name} and stored it as the terrain row."
        ),
        TerrainSource::GeneratedUnstored => tracing::warn!(
            "ferroan-region: the region store file does not exist. Running {name} without storing it."
        ),
    }
    if loaded.stored_baked {
        tracing::info!("ferroan-region: stored the heightmap as the bakedterrain row.");
    }
}

/// `MakeRootAgent` without physics: lift Z, and take the precomputed land packets.
/// Both answers are awaited, so the frame thread never blocks this worker.
/// A view child still takes the layers and keeps the posted Z.
async fn terrain_login(
    frame: Option<&TerrainFrame>,
    start: [f32; 3],
    lift: bool,
) -> ([f32; 3], Vec<LandLayer>) {
    let Some(frame) = frame else {
        return (start, Vec::new());
    };
    if !frame.has_map() {
        return (start, Vec::new());
    }
    let mut position = start;
    let ground = frame.ground(position[0], position[1]);
    let layers = frame.layers();
    let height = match ground {
        Ok(pending) => pending.wait().await,
        Err(error) => Err(error),
    };
    if lift {
        match height {
            Ok(height) => position[2] = ferroan_scene::movement_z(position[2], height),
            Err(error) => tracing::error!("ferroan-region: terrain height: {error}"),
        }
    }
    let layers = match layers {
        Ok(pending) => pending.wait().await,
        Err(error) => Err(error),
    };
    let land = match layers {
        Ok(layers) => layers
            .into_iter()
            .map(|layer| LandLayer {
                kind: layer.kind,
                data: layer.data,
            })
            .collect(),
        Err(error) => {
            tracing::error!("ferroan-region: terrain layers: {error}");
            Vec::new()
        }
    };
    (position, land)
}

/// The outbound chunks for one arrival's overlay: the frame's
/// `arrival_overlay` answer, in the frame's order. The rules are the map's —
/// a root with no parcel under them gets none (`sendClientInitialLandInfo`
/// returns before the overlay, after terrain was already queued), a child
/// skips that lookup and still receives it, and group cells use key presence
/// only — every one of them built on the frame thread from the frame's
/// current map, so an arrival after a parcel edit sees the edited bits.
fn overlay_chunks(
    packets: Vec<ferroan_scene::parcels::OverlayPacket>,
) -> Vec<ferroan_client::ParcelOverlayChunk> {
    packets
        .into_iter()
        .map(|packet| ferroan_client::ParcelOverlayChunk {
            sequence_id: packet.sequence_id,
            data: packet.data.to_vec(),
        })
        .collect()
}

async fn notify_region_presence(presence: &PresenceClient, region: uuid::Uuid) {
    if let Err(error) = presence.logout_region(region).await {
        tracing::error!("ferroan-region: Presence logoutregion failed: {error}");
    }
}

#[derive(Clone)]
struct LifecycleClients {
    grid_user: GridUserClient,
    presence: PresenceClient,
}

/// Counts dequeued generations. A test can hold one count after it is counted
/// and before that generation skips or poses, then sample the frame.
struct StartGate {
    count: AtomicUsize,
    hold: Mutex<Option<(usize, oneshot::Receiver<()>)>>,
}

impl StartGate {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            count: AtomicUsize::new(0),
            hold: Mutex::new(None),
        })
    }
}

/// A returning `UpdateAgent`'s animator fields for the frame's `CopyFrom`.
fn scene_animations(sent: ferroan_client::AgentAnimations) -> ferroan_scene::AnimationTransfer {
    let anim = |anim: ferroan_client::Anim| ferroan_scene::Anim {
        animation: anim.animation,
        sequence: anim.sequence,
        object_id: anim.object_id,
    };
    ferroan_scene::AnimationTransfer {
        animations: sent.animations.into_iter().map(anim).collect(),
        default_animation: sent.default_animation.map(anim),
        animation_state: sent.animation_state.map(anim),
        motion_state: sent.motion_state,
    }
}

/// The frame's animator for a departure's `CopyTo`.
fn agent_animations(live: ferroan_scene::AnimationTransfer) -> ferroan_client::AgentAnimations {
    let anim = |anim: ferroan_scene::Anim| ferroan_client::Anim {
        animation: anim.animation,
        object_id: anim.object_id,
        sequence: anim.sequence,
    };
    ferroan_client::AgentAnimations {
        animations: live.animations.into_iter().map(anim).collect(),
        default_animation: live.default_animation.map(anim),
        animation_state: live.animation_state.map(anim),
        motion_state: live.motion_state,
    }
}

fn pose_reply(stored: ferroan_scene::Presence) -> SceneReply {
    SceneReply::Pose(ferroan_client::LoginPose {
        position: stored.position,
        rotation: stored.rotation,
        velocity: stored.velocity,
        control_flags: stored.control_flags,
        draw_distance: stored.draw_distance,
    })
}

/// A post the frame answers. The circuit awaits the answer on its own task.
fn answered<T: Send + 'static>(
    posted: Result<ferroan_scene::Pending<T>, ferroan_scene::TerrainError>,
    reply: impl FnOnce(T) -> Result<SceneReply, SceneRefused> + Send + 'static,
) -> SceneAnswer {
    match posted {
        Ok(pending) => SceneAnswer::wait(async move {
            match pending.wait().await {
                Ok(value) => reply(value),
                Err(_) => Err(SceneRefused),
            }
        }),
        Err(_) => SceneAnswer::Ready(Err(SceneRefused)),
    }
}

/// A post with no answer. A full queue or a stopped frame is refused.
fn queued(posted: Result<(), ferroan_scene::TerrainError>) -> SceneAnswer {
    SceneAnswer::Ready(
        posted
            .map(|()| SceneReply::Applied)
            .map_err(|_| SceneRefused),
    )
}

/// Resolutions of a god mark's two existence tests in flight for one region.
/// Each carries an account lookup and, when a group is configured, a group
/// lookup; the pin makes the same two calls inside the handler
/// (`LandManagementModule.cs` 2417, 2422) on the client's async job queue, and
/// a flood of marks would otherwise start a task per packet. Past the cap the
/// post is dropped with a readout, as the pin's job queue drops one past 5000
/// (`LLClientView.cs` 786 and 801 over the engine 555 builds, bounded by
/// `JobEngine.QueueJob` 182-216) and the circuit drops one past
/// `client.group-updates`.
const MAX_GOD_MARKS: usize = 8;

/// The region-side half of a god mark's config gate: the `IsGod` rule 2398
/// reads, the configuration, the two service endpoints and the cap on what is
/// in flight. One struct because the login-scene closure captures all of it and
/// [`god_mark_post`] takes it as one argument; every field is read together and
/// none apart, so the split eight parameters would want is not one.
#[derive(Clone)]
struct GodMarkServices {
    staff: StaffGate,
    land: ferroan_scene::parcels::god::LandManagementConfig,
    account_uri: String,
    scope: Uuid,
    groups: GroupsClient,
    marks: Arc<AtomicUsize>,
}

/// One resolution's slot in [`MAX_GOD_MARKS`], returned on every exit path.
///
/// Both lookups are bounded (`grid.rs` 397 and `groups.rs` 330 give each a 30 s
/// ceiling) and neither unwraps on its own path, so a slot is not lost today;
/// this is what makes the cap hold without auditing them tomorrow. A task that
/// ends early — a panic in either call, or a cancellation added later — drops
/// this and gives its slot back.
struct MarkSlot(Arc<AtomicUsize>);

impl Drop for MarkSlot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// `ParcelGodMarkAsContent` (Q706): resolve the configured owner's account and
/// the configured group's record, then post the mark.
///
/// The pin's order is the god test (2398), then the parcel (2405-2415), then
/// the two service calls (2417, 2422), so a mark the region's rule refuses
/// spends neither a slot nor an outbound call. The rule 2398 reads is
/// `sp.IsGod`, the `GodController` flag, and not 1731's `Permissions.IsGod`:
/// [`StaffGate::is_god_mode`] is the predicate, and it is the one the frame's
/// installed rule carries, so a mark refused here is refused there and the
/// viewer hears the alert at 2400 and nothing else.
///
/// 2417 and 2422 both short-circuit on `IsNotZero()`, so a region whose two
/// configured ids are zero — every stock region, whose shipped `[LandManagement]`
/// section carries neither key — makes no service call and posts straight away.
/// Only an operator who configured an id reaches the lookup, and that runs on a
/// spawned task because the frame thread does not block on the account service.
fn god_mark_post(
    frame: Arc<TerrainFrame>,
    services: &GodMarkServices,
    agent: Uuid,
    local_id: i32,
) -> SceneAnswer {
    if !services.staff.is_god_mode(agent, None) {
        return queued(frame.parcel_god_mark(agent, local_id, services.land.clone(), false, false));
    }
    if services.land.god_parcel_owner.is_nil() && services.land.god_parcel_group.is_nil() {
        return queued(frame.parcel_god_mark(agent, local_id, services.land.clone(), false, false));
    }
    let waiting = services.marks.fetch_add(1, Ordering::AcqRel);
    if waiting >= MAX_GOD_MARKS {
        services.marks.fetch_sub(1, Ordering::AcqRel);
        ferroan_diag::drop_bound(
            ferroan_diag::PARCEL_GOD_MARKS,
            ferroan_diag::Kind::Hard,
            MAX_GOD_MARKS as u64,
            waiting as u64 + 1,
            "god marks",
        );
        return SceneAnswer::Ready(Ok(SceneReply::Applied));
    }
    let owner = services.land.god_parcel_owner;
    let group = services.land.god_parcel_group;
    let land = services.land.clone();
    let account_uri = services.account_uri.clone();
    let scope = services.scope;
    let groups = services.groups.clone();
    let marks = Arc::clone(&services.marks);
    tokio::spawn(async move {
        // A named binding, not `let _`: that drops the guard at the end of the
        // statement and spends the slot on every mark.
        let _slot = MarkSlot(Arc::clone(&marks));
        // A nil id answers false without a call, which is the `IsNotZero()`
        // half of 2417 and 2422; the frame applies that half again.
        let owner_exists =
            !owner.is_nil() && ferroan_region::grid::user_exists(&account_uri, scope, owner).await;
        let group_exists = !group.is_nil() && groups.group_exists(group).await;
        // The post is the circuit's own fire-and-forget one: a full inbound
        // queue drops the mark as it drops any other, and there is no answer
        // left to carry. `_slot` drops here, or during a panic's unwind.
        let _ = frame.parcel_god_mark(agent, local_id, land, owner_exists, group_exists);
    });
    SceneAnswer::Ready(Ok(SceneReply::Applied))
}

/// Group chat session packets one region holds in flight (Q753). Each carries
/// the pin's two connector calls — `GetGroupRecord` (666) and `MayChat` (668)
/// — which `GroupsMessagingModule.OnInstantMessage` (649-725) makes on the
/// client's async job queue, and a flood of session packets would otherwise
/// start a task per packet. Past the cap the packet is dropped with a readout,
/// as the pin's job queue drops one past 5000 (`LLClientView.cs` 786 and 801
/// over the engine 555 builds; `JobEngine.cs` 66 holds the bound and
/// `QueueJob` 182-216 enforces it) and the circuit drops one past
/// `client.group-updates`. The ceiling is
/// [`MAX_GOD_MARKS`]'s and for its reason: both hold two lookups per packet,
/// and the pin runs both handlers on that one queue.
const MAX_GROUP_CHAT_POSTS: usize = 8;

/// `GroupsMessagingModule.OnInstantMessage` (649-725) for one viewer packet:
/// the module's two event-queue elements and nothing else.
///
/// The pin raises this from `HandlerImprovedInstantMessage`
/// (`LLClientView.cs` 9126-9149) on the client's own task, its two connector
/// calls are synchronous there, and the viewer reads no answer: the two
/// elements on its event queue are the whole of what it sees. Ferroan's two
/// calls are async and the circuit posts this fire-and-forget — `post_scene`
/// drops the answer it is handed, so a `Waiting`
/// answer here would be cancelled unpolled and the module would never run —
/// and the work therefore rides a spawned task exactly as a god mark's two
/// existence lookups do ([`god_mark_post`]) and the 386 bridge does
/// (`request_agent_data_update`).
///
/// A module the gate leaves off spends no place and starts no task, which is
/// the pin's unregistered-module case: `HandlerImprovedInstantMessage` builds
/// the message and raises `OnInstantMessage` on a module that is not there.
fn group_chat_post(
    group_chat: &ferroan_region::group_chat::GroupChat,
    posts: &Arc<Semaphore>,
    agent: Uuid,
    packet: GroupChatPacket,
) -> SceneAnswer {
    if !group_chat.active() {
        return SceneAnswer::Ready(Ok(SceneReply::Applied));
    }
    let Ok(place) = posts.clone().try_acquire_owned() else {
        ferroan_diag::drop_bound(
            ferroan_diag::REGION_GROUP_CHAT_POSTS,
            ferroan_diag::Kind::Hard,
            MAX_GROUP_CHAT_POSTS as u64,
            (MAX_GROUP_CHAT_POSTS + 1) as u64,
            "group chat",
        );
        return SceneAnswer::Ready(Ok(SceneReply::Applied));
    };
    let group_chat = group_chat.clone();
    tokio::spawn(async move {
        // A named binding, not `let _`: that drops the permit at the end of the
        // statement and spends the place on every packet. An owned permit
        // returns its place on every exit path, a panic's unwind included, so
        // this is [`MarkSlot`]'s job without a second guard type.
        let _place = place;
        let _outcome = group_chat.on_instant_message(agent, &packet).await;
    });
    SceneAnswer::Ready(Ok(SceneReply::Applied))
}

/// The (260) `setregioninfo` write: the gate, the conversion and the queue
/// (`LLClientView.cs` 11030-11039). A gate failure is the pin's silent
/// return (11031): no alert, no write, and the connection lives. A full
/// queue drops the job as the pin's packet queue drops one when it is full
/// (`JobEngine.cs` 206-214) and reports the bound; the circuit gets no retry,
/// because the pin gives none.
fn set_region_info_write(
    jobs: mpsc::Sender<ferroan_region::region_info_write::RegionWriteJob>,
    staff: StaffGate,
    capacity: i32,
    agent: Uuid,
    message: ferroan_client::SetRegionInfoMessage,
) -> SceneAnswer {
    if !staff.can_issue_estate_command(agent) {
        return SceneAnswer::Ready(Ok(SceneReply::Applied));
    }
    let write = ferroan_region::region_info_write::write_from_message(&message, capacity);
    let job = ferroan_region::region_info_write::RegionWriteJob::Info(
        ferroan_region::region_info_write::RegionInfoWriteJob {
            write,
            stage: ferroan_region::region_info_write::WriteStage::Full,
            reply: None,
        },
    );
    match jobs.try_send(job) {
        Ok(()) => {}
        Err(mpsc::error::TrySendError::Full(_)) => {
            ferroan_diag::refuse(
                ferroan_diag::REGION_INFO_WRITES,
                ferroan_diag::Kind::Hard,
                ferroan_region::region_info_write::WRITE_QUEUE as u64,
                ferroan_region::region_info_write::WRITE_QUEUE as u64 + 1,
                "region-info",
            );
        }
        Err(mpsc::error::TrySendError::Closed(_)) => {
            tracing::warn!(
                "ferroan-region: the region info write worker is gone; the setregioninfo write was dropped"
            );
        }
    }
    SceneAnswer::Ready(Ok(SceneReply::Applied))
}

/// The (260) `texturedetail` write: the gate, the viewer's terrain-PBR flag
/// and the queue (`LLClientView.cs` 11056-11073,
/// `EstateManagementModule.cs` 635-683). A gate failure is the pin's silent
/// return at 11057, before the `foreach`: no alert, no write and no
/// handshake, and the connection lives. The flag is the **requesting**
/// viewer's (640), read once for the packet because it is the viewer's and
/// not the block's.
fn set_terrain_textures(
    jobs: mpsc::Sender<ferroan_region::region_info_write::RegionWriteJob>,
    staff: StaffGate,
    caps: &CapsRegistry,
    agent: Uuid,
    textures: Vec<TerrainTextureMessage>,
) -> SceneAnswer {
    if !staff.can_issue_estate_command(agent) {
        return SceneAnswer::Ready(Ok(SceneReply::Applied));
    }
    let pbr = supports_terrain_pbr(caps, agent);
    queue_terrain_writes(
        jobs,
        ferroan_region::region_info_write::terrain_texture_writes(&textures, pbr),
    )
}

/// The (260) `textureheights` write (`LLClientView.cs` 11074-11091,
/// `EstateManagementModule.cs` 686-712), with the same gate at 11075. No
/// viewer flag rides it: `SetEstateTerrainTextureHeights`'s `client` parameter
/// (686) is unused in its body.
fn set_terrain_heights(
    jobs: mpsc::Sender<ferroan_region::region_info_write::RegionWriteJob>,
    staff: StaffGate,
    agent: Uuid,
    heights: Vec<TerrainHeightsMessage>,
) -> SceneAnswer {
    if !staff.can_issue_estate_command(agent) {
        return SceneAnswer::Ready(Ok(SceneReply::Applied));
    }
    queue_terrain_writes(
        jobs,
        ferroan_region::region_info_write::terrain_height_writes(&heights),
    )
}

/// The (260) `setregionterrain` write: the gate and the queue
/// (`LLClientView.cs` 11095-11125, `EstateManagementModule.cs` 720-756). A
/// gate failure is the pin's silent return at 11096, which runs before the
/// length check and the conversions: no alert, no write and no packet, and
/// the connection lives.
///
/// One packet is one write here, unlike Q621's two terrain methods, so there
/// is no block to cut and [`queue_terrain_writes`]'s bound does not reach it:
/// the pin fires one event with the nine converted arguments (11116) and the
/// method runs one assignment set, one `SetWaterLevel` and one fan-out. The
/// queue bound still covers it — `region.info-writes`, whose route label is
/// `water` so a tripped queue does not read as a terrain or a region-info
/// refusal.
fn set_region_terrain_write(
    jobs: mpsc::Sender<ferroan_region::region_info_write::RegionWriteJob>,
    staff: StaffGate,
    agent: Uuid,
    terrain: RegionTerrainMessage,
) -> SceneAnswer {
    if !staff.can_issue_estate_command(agent) {
        return SceneAnswer::Ready(Ok(SceneReply::Applied));
    }
    let job = ferroan_region::region_info_write::RegionWriteJob::Water(ferroan_scene::WaterWrite {
        water_height: terrain.water_height,
        terrain_raise_limit: terrain.terrain_raise_limit,
        terrain_lower_limit: terrain.terrain_lower_limit,
    });
    match jobs.try_send(job) {
        Ok(()) => {}
        Err(mpsc::error::TrySendError::Full(_)) => {
            ferroan_diag::refuse(
                ferroan_diag::REGION_INFO_WRITES,
                ferroan_diag::Kind::Hard,
                ferroan_region::region_info_write::WRITE_QUEUE as u64,
                ferroan_region::region_info_write::WRITE_QUEUE as u64 + 1,
                "water",
            );
        }
        Err(mpsc::error::TrySendError::Closed(_)) => {
            tracing::warn!(
                "ferroan-region: the region write worker is gone; a water write was dropped"
            );
        }
    }
    SceneAnswer::Ready(Ok(SceneReply::Applied))
}

/// One converted packet onto the region's write queue. The circuit posts only
/// a packet that converted at least one block, so `writes` is never empty
/// here, and the pin's `foreach` over an empty `ParamList` fires no event and
/// queues nothing either (`LLClientView.cs` 11059, 11077).
///
/// The packet's blocks are cut to `region.terrain-blocks` before the job is
/// built, so one packet cannot put more than that many saves and fan-outs on
/// this worker (`region_info_write::cut_terrain_writes`,
/// `docs/LIMITS.md`). The cut keeps the packet's prefix, which is the pin's
/// own semantics at the throw, and reports the count the wire carried.
///
/// A full queue drops the job as the pin's packet queue drops one when it is
/// full (`JobEngine.cs` 206-214) and reports the bound under the id the
/// region-info write already reports (`region.info-writes`, `docs/LIMITS.md`):
/// the two share one queue and one worker, so one bound covers both. The
/// readout's route label is `terrain` rather than the region-info path's, so
/// a tripped terrain queue does not read as a `setregioninfo` refusal. A
/// worker that is gone logs and the packet is dropped, which is the pin's own
/// silence for a failed job (`JobEngine.cs` 246-250).
fn queue_terrain_writes(
    jobs: mpsc::Sender<ferroan_region::region_info_write::RegionWriteJob>,
    writes: Vec<ferroan_scene::TerrainWrite>,
) -> SceneAnswer {
    let writes = ferroan_region::region_info_write::cut_terrain_writes(writes);
    let job = ferroan_region::region_info_write::RegionWriteJob::Terrain(
        ferroan_region::region_info_write::TerrainWriteJob { writes },
    );
    match jobs.try_send(job) {
        Ok(()) => {}
        Err(mpsc::error::TrySendError::Full(_)) => {
            ferroan_diag::refuse(
                ferroan_diag::REGION_INFO_WRITES,
                ferroan_diag::Kind::Hard,
                ferroan_region::region_info_write::WRITE_QUEUE as u64,
                ferroan_region::region_info_write::WRITE_QUEUE as u64 + 1,
                "terrain",
            );
        }
        Err(mpsc::error::TrySendError::Closed(_)) => {
            tracing::warn!(
                "ferroan-region: the region write worker is gone; a terrain write was dropped"
            );
        }
    }
    SceneAnswer::Ready(Ok(SceneReply::Applied))
}

/// The (260) `estatechangecovenantid` write (Q724): the gate, the stamp and
/// the queue (`LLClientView.cs` 11137-11146,
/// `EstateManagementModule.cs` 787-796). A gate failure is the pin's silent
/// return at 11138, before the `foreach`: no alert, no write, and the
/// connection lives. The stamp is the pin's `Util.UnixTimeSinceEpoch()`
/// (`Util.cs` 1143-1147), taken once here — the instant the pin's walk would
/// have run — because the worker's per-block saves all carry it (the pin's
/// per-block stamps fall inside this one instant; docs/found/Q724.md). The
/// ids are cut to `region.covenant-blocks` before the job is built, so one
/// packet cannot put more than that many saves on this worker. A full queue
/// drops the job as the pin's packet queue drops one when it is full
/// (`JobEngine.cs` 206-214) and reports the bound under the id the region-info
/// write already reports (`region.info-writes`, `docs/LIMITS.md`): the four
/// jobs and the five paths share one queue and one worker, so one bound covers them.
fn change_estate_covenant(
    jobs: mpsc::Sender<ferroan_region::region_info_write::RegionWriteJob>,
    staff: StaffGate,
    agent: Uuid,
    ids: Vec<Uuid>,
) -> SceneAnswer {
    if !staff.can_issue_estate_command(agent) {
        return SceneAnswer::Ready(Ok(SceneReply::Applied));
    }
    let ids = ferroan_region::region_info_write::cut_covenant_ids(ids);
    let job = ferroan_region::region_info_write::RegionWriteJob::Covenant(
        ferroan_region::region_info_write::CovenantWriteJob {
            ids,
            at: unix_seconds(),
        },
    );
    match jobs.try_send(job) {
        Ok(()) => {}
        Err(mpsc::error::TrySendError::Full(_)) => {
            ferroan_diag::refuse(
                ferroan_diag::REGION_INFO_WRITES,
                ferroan_diag::Kind::Hard,
                ferroan_region::region_info_write::WRITE_QUEUE as u64,
                ferroan_region::region_info_write::WRITE_QUEUE as u64 + 1,
                "covenant",
            );
        }
        Err(mpsc::error::TrySendError::Closed(_)) => {
            tracing::warn!(
                "ferroan-region: the region write worker is gone; a covenant write was dropped"
            );
        }
    }
    SceneAnswer::Ready(Ok(SceneReply::Applied))
}

/// `Util.UnixTimeSinceEpoch()` (`Util.cs` 1143-1147): `(int)` of the seconds
/// past the Unix epoch, the stamp the covenant write carries. A clock before
/// the epoch reads as 0, and the `as i32` narrows as C#'s unchecked cast does.
fn unix_seconds() -> i32 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i32
}

/// `(remoteClient.ViewerFlags & ViewerFlags.TPBR) != 0`
/// (`EstateManagementModule.cs` 640) for one viewer, and
/// `SupportTerrainPBR` (`LLClientView.cs` 972) for the handshake that viewer
/// would be sent. Both come from `CapsFlags.TPBR`, which the seed names that
/// set it are `VTPBR` on a 256 m region and `VETPBR` (`BunchOfCaps.cs`
/// 385-397) — not `ModifyMaterialParams`, which sets `CapsFlags.PBR` alone
/// (406-408) and is the material path's bit (docs/found/Q65c3b.md). The
/// registry's flag is the pin's: `CapsRegistry::seed_flags` answers
/// `SeedFlags::supports_terrain_pbr`, stored by the seed handler for those
/// two names. Ferroan's regions are all
/// 256 × 256 (`ferroan-region`'s config refuses other sizes), so the pin's
/// size condition on `VTPBR` is always true here. A viewer with no
/// registration has answered no caps and so supports no PBR, which is the
/// pin's own default before `GetViewerCaps()` (932) runs.
fn supports_terrain_pbr(caps: &CapsRegistry, agent: Uuid) -> bool {
    caps.seed_flags(agent)
        .is_some_and(|flags| flags.supports_terrain_pbr.load(Ordering::Acquire))
}

/// `LLClientView.SendRegionHandshake`'s packet for one viewer, from the
/// region's `HandshakeConfig` and the terrain a write just left behind (Q621).
///
/// The pin reads the live `RegionSettings` (934-1010), so the resend carries
/// the post-write textures and elevations rather than the snapshot the config
/// took at startup, and 972-994 picks the set with the **receiving** viewer's
/// `SupportTerrainPBR`. [`HandshakeConfig::build`] makes that choice and every
/// non-terrain field; this overwrites the twelve terrain fields the pin reads
/// live. The elevations cast as 996-1010 do, `(float)`, and every value
/// reaching them is inside the elevation clamp (−100 to 4000,
/// `Constants.cs` 60-61), so the cast is finite and cannot be NaN.
///
/// Two of the pin's per-client inputs the config does not hold, answered here
/// as the login send already answers them: 938's
/// `Permissions.IsEstateManager` (owner or manager) is Ferroan's
/// `estate_owner == agent` test, which the three login build sites in
/// `ferroan-client/src/circuit.rs` run, and 1044's
/// `IServerSideBakingRegion.BakesFor(agent)` is the config's one
/// `server_side_baking` bit. docs/found/Q621.md records both.
fn terrain_handshake_for(
    config: &HandshakeConfig,
    caps: &CapsRegistry,
    agent: Uuid,
    terrain: &ferroan_scene::TerrainSettings,
) -> ferroan_protocol::msgs::RegionHandshake {
    let pbr = supports_terrain_pbr(caps, agent);
    let mut packet = config.build(config.estate_owner == agent, pbr);
    let textures = if pbr { &terrain.pbr } else { &terrain.textures };
    let info = &mut packet.region_info;
    // 975-981 and 987-993: the four detail ids of the set the viewer's flag
    // chose. `terrain_base0` to `_3` stay the four zero UUIDs 971 writes.
    info.terrain_detail0 = textures[0];
    info.terrain_detail1 = textures[1];
    info.terrain_detail2 = textures[2];
    info.terrain_detail3 = textures[3];
    // 996-1002: Elevation1 SW, NW, SE, NE in the wire order.
    info.terrain_start_height00 = terrain.start_heights[0] as f32;
    info.terrain_start_height01 = terrain.start_heights[1] as f32;
    info.terrain_start_height10 = terrain.start_heights[2] as f32;
    info.terrain_start_height11 = terrain.start_heights[3] as f32;
    // 1004-1010: Elevation2 sent as it stands, not Elevation2 minus Elevation1.
    info.terrain_height_range00 = terrain.height_ranges[0] as f32;
    info.terrain_height_range01 = terrain.height_ranges[1] as f32;
    info.terrain_height_range10 = terrain.height_ranges[2] as f32;
    info.terrain_height_range11 = terrain.height_ranges[3] as f32;
    packet
}

/// The (260) `refreshmapvisibility` command (Q740): the estate gate and the
/// post (`LLClientView.cs` 11290-11316). A gate failure is the pin's silent
/// return (11291): no alert, no regeneration, and the connection lives,
/// exactly as a post the region refuses. The frame runs the case's own
/// checks — the world map module (11293), the shared cooldown static (11299,
/// 11305-11306), the regeneration (11313) and the alert — and answers with
/// the alert to this client; a full inbound queue drops the command as the
/// pin's packet queue drops a job when it is full (`JobEngine.cs` 206-214)
/// and reports the bound.
fn map_visibility_refresh(frame: &TerrainFrame, staff: StaffGate, agent: Uuid) -> SceneAnswer {
    if !staff.can_issue_estate_command(agent) {
        return SceneAnswer::Ready(Ok(SceneReply::Applied));
    }
    queued(frame.refresh_map_visibility(agent))
}

/// The (260) `terrain`/`bake` request (Q739): the two gates and the frame
/// call, in the pin's order. `LLClientView.cs` 11235-11262 runs the packet's
/// gate first — `CanIssueEstateCommand(c.m_agentId, false)` at 11236, the
/// manager fold — and a refusal is the case's silent `return` (11262): no
/// alert, no event, the connection lives. The `bake` parameter then fires
/// `OnBakeTerrain` into `client_OnBakeTerrain`
/// (`TerrainModule.cs` 1546-1554), which asks the same chain with the owner
/// flag (1551, `CanIssueEstateCommand(agentId, true)` — the bypass value,
/// then `IsAdministrator`, then `IsEstateOwner` at
/// `EstateSettings.cs` 381-384) and does nothing when that fails: the `if`
/// has no `else`. A manager who is neither the owner nor an administrator
/// passes the packet's gate and writes nothing — the row's closing case,
/// recorded at the pin by the terrain-brush oracle's bake rows.
///
/// Past both gates the frame thread runs `UpdateBakedMap`
/// (`TerrainModule.cs` 752-759): the live map's copy becomes `m_baked`, the
/// revert baseline moves with it, and `Scene.SaveBakedTerrain` (757) writes
/// the `bakedterrain` row through the store worker. Nothing goes back to
/// the viewer: the pin's delegate returns void and the bake sends no packet
/// — the viewer's next `LayerData` and handshake are other paths'. Both
/// refusals answer `Applied` exactly as the pin's silent returns do, and
/// the frame call rides the inbound queue, whose full-queue refusal is the
/// pin's packet-queue drop (`JobEngine.cs` 206-214) reported under the
/// bound it already carries.
fn bake_terrain(frame: &TerrainFrame, staff: StaffGate, agent: Uuid) -> SceneAnswer {
    // The packet's gate (11236), before the parameter is even read.
    if !staff.can_issue_estate_command(agent) {
        return SceneAnswer::Ready(Ok(SceneReply::Applied));
    }
    // The handler's own gate (1551), with the owner flag.
    if !staff.can_issue_owner_estate_command(agent) {
        return SceneAnswer::Ready(Ok(SceneReply::Applied));
    }
    queued(frame.bake_terrain())
}

/// The (260) `terrain`/`download filename` request (Q737, P5.18e): the
/// packet's gate and the frame call. `LLClientView.cs` 11235-11262 asks
/// `CanIssueEstateCommand(agentId, false)` at 11236 before it reads the
/// parameter, and a gate failure is the pin's silent return (11262) — no
/// alert, no download, and the connection lives. The download runs no owner
/// gate, unlike the bake's: `HandleTerrainRequest`
/// (`EstateManagementModule.cs` 1858-1891) saves the region's terrain to an
/// in-memory `terrain.raw` through the Q733 saver, registers it with the Q735
/// Xfer manager under a fresh name and sends the viewer the two alerts and an
/// `InitiateDownload`, gated by the packet's ask alone. The frame call rides
/// the inbound queue, whose full-queue refusal is the pin's packet-queue drop
/// (`JobEngine.cs` 206-214) reported under the bound it already carries, and
/// `queued` answers it as every frame call's is.
fn request_terrain(
    frame: &TerrainFrame,
    staff: StaffGate,
    agent: Uuid,
    client_filename: String,
) -> SceneAnswer {
    // The packet's gate (11236), the download's only one:
    // HandleTerrainRequest runs no owner gate, unlike the bake's
    // TerrainModule.cs 1551.
    if !staff.can_issue_estate_command(agent) {
        return SceneAnswer::Ready(Ok(SceneReply::Applied));
    }
    queued(frame.request_terrain(agent, client_filename))
}

/// The (260) `terrain`/`upload filename` request (Q738, P5.18g): the packet's
/// gate and the frame call. `LLClientView.cs` 11235-11262 asks
/// `CanIssueEstateCommand(agentId, false)` at 11236 once for the whole `terrain`
/// case, and `upload filename` (11252-11255) is one of the three cases of the
/// switch inside it, so the upload's rights check is the download's, word for
/// word; a gate failure is the pin's silent return (11262) — no alert, no
/// `RequestXfer`, and the connection lives.
///
/// `HandleUploadTerrain` (`EstateManagementModule.cs` 1826-1856) runs no gate of
/// its own, unlike the bake's `TerrainModule.cs` 1551. What it does run is the
/// region's one-upload-at-a-time rule: it drops a place whose viewer left or
/// whose last chunk is older than `TerrainUploadIdle` (1793, two minutes;
/// 1831-1836), starts a `RequestXfer` when the place is free (1838-1850), and
/// answers "Another Terrain Upload is in progress.  Please wait your turn!"
/// (1853) when it is not. All three are the frame's, because only the frame
/// thread holds the place and the live heightmap; this function carries the
/// gate and nothing else. The frame call rides the inbound queue, whose
/// full-queue refusal is the pin's packet-queue drop (`JobEngine.cs` 206-214)
/// reported under the bound it already carries, and `queued` answers it as
/// every frame call's is.
fn upload_terrain(
    frame: &TerrainFrame,
    staff: StaffGate,
    agent: Uuid,
    client_filename: String,
) -> SceneAnswer {
    // The packet's gate (11236), the same ask the download takes and the
    // upload's only one.
    if !staff.can_issue_estate_command(agent) {
        return SceneAnswer::Ready(Ok(SceneReply::Applied));
    }
    queued(frame.upload_terrain(agent, client_filename))
}

/// The (260) `setregiondebug` request (Q741): the gate and the two frame
/// calls. `LLClientView.cs` 11202-11214 asks `CanIssueEstateCommand` first and
/// converts the three parameter words; a gate failure is the pin's silent
/// return (11203) — no alert, no write, and the connection lives. Then
/// `HandleEstateDebugRegionRequest` (`EstateManagementModule.cs` 1633-1656)
/// runs, and this is its two halves in its order.
///
/// The stored half goes first: the three `RegionSettings` disable flags and
/// `Scene.ScriptsEnabled` (1637-1639, 1644). The commands module's
/// `SetSceneDebugOptions` (1646-1656) follows and reaches the physics worker
/// through P3.58's [`TerrainFrame::estate_debug`], which changes the worker
/// only when the module is present. Of its three keys only `physics` moves
/// anything here: `scripting` re-assigns the value the stored half just wrote,
/// and the pin's `collisions` branch is a commented-out TODO
/// (`SceneCommandsModule.cs` 202-206).
///
/// `Save()` (1640) and `TriggerRegionInfoChange()` (1641) are not this row's.
/// The stored-row swap waits on the settings writer, the trigger's only
/// subscriber is the covenant check that a write never touching `Covenant`
/// leaves inert, and the row does not resend the handshake. Nothing goes back
/// to the viewer: the pin's delegate returns void.
fn set_region_debug(
    frame: &std::sync::Arc<TerrainFrame>,
    staff: &StaffGate,
    commands_present: bool,
    agent: Uuid,
    debug: ferroan_client::RegionDebugMessage,
) -> SceneAnswer {
    if !staff.can_issue_estate_command(agent) {
        return SceneAnswer::Ready(Ok(SceneReply::Applied));
    }
    let frame = std::sync::Arc::clone(frame);
    SceneAnswer::wait(async move {
        let state = frame
            .write_region_debug(
                debug.disable_scripts,
                debug.disable_collisions,
                debug.disable_physics,
            )
            .map_err(|_| SceneRefused)?
            .wait()
            .await
            .map_err(|_| SceneRefused)?;
        frame
            .estate_debug(commands_present, state.disable_physics)
            .map_err(|_| SceneRefused)?
            .wait()
            .await
            .map_err(|_| SceneRefused)?;
        Ok(SceneReply::Applied)
    })
}

/// The (260) `estateaccessdelta` manager delta (Q617): the gates, the owner
/// drop and the manager list are [`StaffGate::estate_access_delta_posted`]'s,
/// and the alert and the `setaccess` reply go to the frame, which queues them
/// on the requesting viewer's feed and carries the changed list to the parcel
/// map's estate row mirror. The pin's identities are the one live
/// `EstateSettings` object; Ferroan's are the shared cell inside the gate,
/// so the committed list is visible to every clone — admission, the caps
/// gate, this closure — before the frame answers. A stopped frame warns and
/// drops the delta; the circuit still gets its `Applied`, because the (260)
/// message has no error reply in the pin and the connection lives.
///
/// The **posted** form is what keeps the mirror agreeing with the gate. Each
/// login is served by its own task and the region spawns one per accepted
/// agent, so two circuits reach this closure at once; with the commit and the
/// hand-off as two steps they can be taken in one order and queued in the
/// other, and the frame would then install the earlier list last — leaving the
/// mirror holding a list older than the gate's until the next delta, and
/// refusing at the parcel edits' `IsEstateManagerOrOwner` read a manager the
/// gate had just admitted. The pin has no such window because every one of its
/// reads goes through the one live object. `estate_access_delta_posted` calls
/// the callback with the identities lock still held, so the frame queue's
/// order is the commit's order.
///
/// The fan-out parameter is Q719's: when the gate's send carries the
/// `doOtherEstates` facts, the frame's pending verdict joins the region's
/// fan-out queue here — inside the acquisition, so the walk waits for the
/// commit this closure has just ordered. The pin runs that walk inline
/// (936–956) because every estate it touches is already loaded; here each one
/// is a store round trip and the frame answers the viewer first. `None` — no
/// estate store to walk — leaves the delta to this estate alone, and a full
/// queue drops the walk with the readout
/// ([`ferroan_region::estate_fanout::admit_fanout`]); either way this estate
/// is committed and answered. The pin has no such drop to match: it grows its
/// delta queue without limit and works the backlog to its end.
fn estate_access_delta(
    frame: &TerrainFrame,
    staff: StaffGate,
    agent: Uuid,
    delta: ferroan_client::EstateAccessDeltaMessage,
    estate_fanout: Option<&mpsc::Sender<ferroan_region::estate_fanout::EstateFanOutJob>>,
) -> SceneAnswer {
    staff.estate_access_delta_posted(
        agent,
        delta.invoice,
        delta.access_type,
        delta.user,
        |send| {
            if send.is_drop() {
                // The pin's drop: the outer gate, the owner drop, or no bit
                // this region routes — Q618 added the ban bits, Q619 the allow
                // bits and Q620 the group bits to the routed set. No alert, no
                // list, no change. The fan-out facts ride a non-drop send only:
                // the gate builds them after its routed-bits test, so a drop
                // never carries them (Q719).
                return SceneAnswer::Ready(Ok(SceneReply::Applied));
            }
            // The gate's facts for the walk (920, `doOtherEstates`), read before
            // `send` moves into the frame call.
            let want_fanout = send.fan_out.is_some();
            match frame.estate_access_delta(agent, send) {
                // Only a delta the gate gave facts for takes a queue slot. One
                // with neither modifier bit has nothing to walk — the worker
                // returns at its `verdict.fan_out` test — so admitting it would
                // spend a slot a real walk may need, and count an
                // `estate.fanout-jobs` refusal for a delta no refusal could lose
                // anything from. The verdict is dropped instead: the frame has
                // already committed this delta, and its `let _ = reply.send(
                // verdict)` answers a dropped receiver without a word, so the
                // queue depth and the readout carry fan-out deltas alone, as
                // both say. With no store to walk (`estate_fanout` `None`) the
                // same arm takes the delta's verdict and leaves it to this
                // estate, which is the parameter's own meaning above.
                Ok(pending) if want_fanout && let Some(sender) = estate_fanout => {
                    ferroan_region::estate_fanout::admit_fanout(
                        sender,
                        ferroan_region::estate_fanout::EstateFanOutJob { pending },
                    );
                }
                Ok(_) => {}
                Err(error) => {
                    tracing::warn!(
                        "ferroan-region: the estate access delta was not queued: {error}"
                    );
                }
            }
            SceneAnswer::Ready(Ok(SceneReply::Applied))
        },
    )
}

/// `GroupsModule.SendDataUpdate`: the 387 `AgentDataUpdate` for one agent.
/// With the module off — the shipped config — no group is answered and no 387
/// goes out. The membership and the account name are looked up per request, as
/// C# does; a name miss reads as `Unknown`/`Unknown`, C#'s own account-null
/// branch.
fn agent_data_update(groups: GroupsClient, names: Arc<dyn NameSource>, agent: Uuid) -> SceneAnswer {
    if !groups.registered() {
        return SceneAnswer::Ready(Ok(SceneReply::Missing));
    }
    SceneAnswer::wait(async move {
        let membership = match groups.active_membership(agent).await {
            Ok(membership) => membership,
            Err(error) => {
                tracing::error!("ferroan-region: active group membership lookup failed: {error}");
                return Err(SceneRefused);
            }
        };
        let name = names
            .account(agent)
            .await
            .unwrap_or_else(|| UserName::new("Unknown", "Unknown"));
        let (active_group_id, group_name, group_title, group_powers) = membership
            .map_or((Uuid::nil(), String::new(), String::new(), 0), |m| {
                (m.group_id, m.group_name, m.group_title, m.group_powers)
            });
        Ok(SceneReply::AgentDataUpdate(SceneAgentData {
            first_name: name.first,
            last_name: name.last,
            group_title,
            group_name,
            active_group_id,
            group_powers,
        }))
    })
}

/// How many movement-complete events one circuit may queue for the region's
/// Hypergrid arrival listener before a full channel drops one. A dropped
/// firing costs nothing the pin would have delivered: the wiring holds its
/// fetch back while the forward delivers nothing (`hg_arrival.rs`'s
/// `FORWARD_DELIVERS`), so no firing consumes, and once the fetch runs again
/// the rows a dropped firing would have answered stay for a later arrival,
/// because the service deletes only inside a `GetMessages` that answers them
/// (`OfflineIMService.cs` 116–117). The UDP loop never waits on the listener,
/// and the drop carries the `region.movement-listener` readout
/// (`docs/limits/region.movement-listener.md`).
const MOVEMENT_LISTENER_DEPTH: usize = 4;

/// `ObjectPhysicsProperties` for one signed-in viewer.
type PhysicsEvents = Arc<dyn Fn(&[u8]) + Send + Sync>;

/// One viewer's frame feed, as the circuit drains it.
struct SceneFeed {
    object_animations: Arc<std::sync::atomic::AtomicBool>,
    supports_pbr: Arc<std::sync::atomic::AtomicBool>,
    /// `[ClientStack.LindenUDP] SupportViewerObjectsCache`. Handshake flags
    /// do not choose compressed blocks. They choose probes at `SendInitialData`.
    viewer_objects_cache: bool,
    viewer: Uuid,
    feed: Arc<ferroan_scene::terse::ViewerFeed>,
    region_handle: u64,
    /// Absent in tests that never select an object.
    events: Option<PhysicsEvents>,
}

impl ferroan_client::EntityUpdates for SceneFeed {
    fn has_updates(&self) -> bool {
        self.feed.has_updates()
    }

    fn take_updates(&self, batch: &mut ferroan_client::TaskBatch) {
        use ferroan_scene::terse::ViewerUpdate;
        let supports_animations = self
            .object_animations
            .load(std::sync::atomic::Ordering::Acquire);
        // One `ProcessEntityUpdates` pass. `m_killRecord` starts empty.
        self.feed.begin_update_pass();
        let pbr = self.supports_pbr.load(std::sync::atomic::Ordering::Acquire);
        let viewer = self.viewer;
        // One pass of what is already queued. The rez follow-up is a later
        // frame, so it cannot merge into the block this pass is still filling.
        self.feed.drain_pass(
            supports_animations,
            batch,
            ferroan_client::TaskBatch::accepts,
            |batch, update| match update {
                ViewerUpdate::Terse(block) => batch.push_terse(&block),
                ViewerUpdate::PrimTerse {
                    block,
                    texture_entry,
                } => batch.push_terse_with_texture(&block, &texture_entry),
                ViewerUpdate::Kill { local_id } => batch.note_kill(local_id),
                ViewerUpdate::Probe {
                    local_id,
                    crc,
                    flags,
                } => batch.push_probe(local_id, crc, flags),
                ViewerUpdate::Full {
                    update,
                    animations,
                    animation_count,
                    part,
                    queued,
                    cachable,
                } => {
                    // An animations-only word (Q477): the pin's
                    // `SendEntityUpdate` masks a word with no full-update
                    // bit to None (`LLClientView.cs` 5239-5244), so no
                    // entity update rides it — only the dequeue reservation
                    // (5196-5203, charged before the packet is chosen and
                    // kept when the packet is skipped) and the
                    // `ObjectAnimation` body, which the root's mesh-flags
                    // entry and the viewer's support gate (5698-5700). The
                    // branch runs before the update block is read: the
                    // packet does not depend on the part's block, even a
                    // refused one.
                    if queued.flags & ferroan_scene::FULL_UPDATE == 0 {
                        batch.push_animation_reservation(animation_count);
                        if let Some(anims) = animations.as_deref() {
                            let listed: Vec<(uuid::Uuid, i32)> =
                                anims.iter().map(|anim| (anim.id, anim.sequence)).collect();
                            batch.push_animation(ferroan_client::object_animation_payload(
                                part.uuid, &listed,
                            ));
                        }
                        if pbr && queued.flags & ferroan_scene::MATERIAL_OVR != 0 {
                            push_part_material(batch, part.as_ref());
                        }
                        return;
                    }
                    let Ok(update) = update.as_ref().as_ref() else {
                        return;
                    };
                    if self.viewer_objects_cache
                        && cachable
                        && let Some((flags, data)) = update.compressed_for(viewer)
                    {
                        // Pin9 subtracts 24 + 20 * count at dequeue, before it
                        // chooses compressed or full output, then may skip the
                        // packet. The count stays when the packet does not.
                        batch.push_compressed(flags, data, part.shape.pcode, animation_count);
                    } else if update.sends_full() {
                        batch.push_full(&update.block_for(viewer), animation_count);
                    } else {
                        return;
                    }
                    if let Some(anims) = animations.as_deref() {
                        let listed: Vec<(uuid::Uuid, i32)> =
                            anims.iter().map(|anim| (anim.id, anim.sequence)).collect();
                        batch.push_animation(ferroan_client::object_animation_payload(
                            part.uuid, &listed,
                        ));
                    }
                    if pbr && queued.flags & ferroan_scene::MATERIAL_OVR != 0 {
                        push_part_material(batch, part.as_ref());
                    }
                }
            },
        );
        // `CancelKill` for groups that re-entered during this pass.
        self.feed.finish_update_pass();
    }

    fn take_land_pass(&self) -> bool {
        self.feed.take_land_pass()
    }

    fn take_wind(&self) -> Option<ferroan_scene::wind::WindPacket> {
        self.feed.take_wind()
    }

    fn take_terrain_patches(&self, max: usize) -> Vec<ferroan_scene::TerrainLayer> {
        self.feed.take_terrain_patches(max)
    }

    fn time_dilation(&self) -> f32 {
        self.feed.time_dilation()
    }

    fn take_properties(&self, budget: i32) -> ferroan_client::PropertySend {
        let drained = self.feed.drain_properties(budget);
        if !drained.physics.is_empty()
            && let Some(events) = &self.events
        {
            events(&ferroan_scene::object_properties::physics_event(
                &drained.physics,
            ));
        }
        ferroan_client::PropertySend {
            objects: ferroan_client::object_property_packets(&drained.objects),
            families: drained.families,
        }
    }

    fn take_avatar_packets(&self, max: usize) -> Vec<ferroan_client::AvatarPacket> {
        let mut out = Vec::new();
        for packet in self.feed.take_avatar_packets(max) {
            match packet {
                ferroan_scene::AvatarPacket::CameraConstraint(plane) => {
                    out.push(ferroan_client::AvatarPacket::camera_constraint(plane));
                }
                ferroan_scene::AvatarPacket::Full(full) => {
                    let wire = avatar_wire(full.agent, full.local_id, &full.look);
                    let live = ferroan_client::LiveAvatar {
                        collision_plane: full.collision_plane,
                        position: full.position,
                        velocity: full.velocity,
                        rotation: full.rotation,
                        parent: full.parent,
                    };
                    out.push(ferroan_client::AvatarPacket::Full(wire.live_update(
                        self.region_handle,
                        &live,
                        self.feed.time_dilation(),
                    )));
                }
                ferroan_scene::AvatarPacket::SitResponse(response) => {
                    out.push(ferroan_client::AvatarPacket::SitResponse(response));
                }
                ferroan_scene::AvatarPacket::Appearance { agent, look } => {
                    out.push(ferroan_client::AvatarPacket::Appearance(
                        avatar_wire(agent, 0, &look).appearance(),
                    ));
                }
                ferroan_scene::AvatarPacket::Animations { agent, animations } => {
                    let set: Vec<ferroan_client::Anim> = animations
                        .iter()
                        .map(|anim| ferroan_client::Anim {
                            animation: anim.animation,
                            object_id: anim.object_id,
                            sequence: anim.sequence,
                        })
                        .collect();
                    out.push(ferroan_client::AvatarPacket::Animation(
                        ferroan_client::avatar_animation(self.viewer, agent, &set),
                    ));
                }
                ferroan_scene::AvatarPacket::Kill(ids) => {
                    out.extend(
                        ferroan_client::kill_packets(&ids)
                            .into_iter()
                            .map(ferroan_client::AvatarPacket::Kill),
                    );
                }
                ferroan_scene::AvatarPacket::Coarse(coarse) => {
                    out.push(ferroan_client::AvatarPacket::Coarse(
                        ferroan_client::coarse_update(
                            &coarse.locations,
                            coarse.you,
                            coarse.prey,
                            &coarse.agents,
                        ),
                    ));
                }
                ferroan_scene::AvatarPacket::Alert(text) => {
                    out.push(ferroan_client::AvatarPacket::Alert(
                        ferroan_client::alert_message(&text),
                    ));
                }
                // `SendAgentAlertMessage` (P3.61, Q181): the viewer's own
                // agent id, the "/" the method prepends, the task category.
                ferroan_scene::AvatarPacket::AgentAlert(text) => {
                    out.push(ferroan_client::AvatarPacket::AgentAlert(
                        ferroan_client::agent_alert(self.viewer, &text, false),
                    ));
                }
                // `SendAgentAlertMessage` with the pin's own modal flag
                // (Q712): the same builder, the flag as the module passed it.
                ferroan_scene::AvatarPacket::AgentAlertModal(text, modal) => {
                    out.push(ferroan_client::AvatarPacket::AgentAlert(
                        ferroan_client::agent_alert(self.viewer, &text, modal),
                    ));
                }
                // `RestartModule.DoOneNotice`'s countdown notice (Q726): the
                // `SendAlertMessage` whose one `AlertInfo` block carries this
                // region's name and the seconds to the next rung.
                ferroan_scene::AvatarPacket::RestartNotice { sim_name, seconds } => {
                    out.push(ferroan_client::AvatarPacket::Alert(
                        ferroan_client::restart_notice(&sim_name, seconds),
                    ));
                }
                ferroan_scene::AvatarPacket::SimStats(stats) => {
                    out.push(ferroan_client::AvatarPacket::SimStats(stats));
                }
                ferroan_scene::AvatarPacket::CreateUpdate(packet) => {
                    out.push(ferroan_client::AvatarPacket::CreateUpdate(packet));
                }
                ferroan_scene::AvatarPacket::BulkUpdate(packet) => {
                    out.push(ferroan_client::AvatarPacket::BulkUpdate(packet));
                }
                ferroan_scene::AvatarPacket::EconomyData(packet) => {
                    out.push(ferroan_client::AvatarPacket::EconomyData(packet));
                }
                ferroan_scene::AvatarPacket::MoneyBalanceReply(packet) => {
                    out.push(ferroan_client::AvatarPacket::MoneyBalanceReply(packet));
                }
                ferroan_scene::AvatarPacket::InstantMessage(packet) => {
                    out.push(ferroan_client::AvatarPacket::InstantMessage(packet));
                }
                ferroan_scene::AvatarPacket::PayPriceReply(packet) => {
                    out.push(ferroan_client::AvatarPacket::PayPriceReply(packet));
                }
                // The frame already built the packet from the region's live
                // estate and region-settings state; only the circuit's own
                // session is missing, and `take_avatar_packets` stamps it.
                ferroan_scene::AvatarPacket::RegionInfo(packet) => {
                    out.push(ferroan_client::AvatarPacket::RegionInfo(packet));
                }
                // The frame already built this one from the live model too
                // (Q724). It carries no `AgentData`, so unlike `RegionInfo`
                // above there is no session for the circuit to stamp.
                ferroan_scene::AvatarPacket::EstateCovenantReply(packet) => {
                    out.push(ferroan_client::AvatarPacket::EstateCovenantReply(packet));
                }
                // The frame already built the telehub reply from the installed
                // telehub state and its spawn points (Q743). It carries no
                // `AgentData`, so unlike `RegionInfo` above there is no session
                // for the circuit to stamp.
                ferroan_scene::AvatarPacket::TelehubInfo(packet) => {
                    out.push(ferroan_client::AvatarPacket::TelehubInfo(packet));
                }
                // The frame already built the `setaccess` packet from the
                // changed manager list (Q617); only the circuit's own
                // session is missing, and `take_avatar_packets` stamps it.
                ferroan_scene::AvatarPacket::EstateAccessList(packet) => {
                    out.push(ferroan_client::AvatarPacket::EstateAccessList(packet));
                }
                // The frame already built this one, from the region's
                // installed handshake builder and the terrain the write left
                // behind. It carries no `AgentData`, so unlike `RegionInfo`
                // above there is no session for the circuit to stamp (Q621).
                ferroan_scene::AvatarPacket::RegionHandshake(packet) => {
                    out.push(ferroan_client::AvatarPacket::RegionHandshake(packet));
                }
                // The frame already built both parcel media packets from the
                // parcel's stored fields (Q661). Neither carries an
                // `AgentData`, so as with `RegionInfo` above there is no
                // session for the circuit to stamp.
                ferroan_scene::AvatarPacket::ParcelMediaUpdate(packet) => {
                    out.push(ferroan_client::AvatarPacket::ParcelMediaUpdate(packet));
                }
                ferroan_scene::AvatarPacket::ParcelMediaCommandMessage(packet) => {
                    out.push(ferroan_client::AvatarPacket::ParcelMediaCommandMessage(
                        packet,
                    ));
                }
                ferroan_scene::AvatarPacket::Health(health) => {
                    out.push(ferroan_client::AvatarPacket::Health(health));
                }
                ferroan_scene::AvatarPacket::BlueBox(text) => {
                    out.push(ferroan_client::AvatarPacket::BlueBox(
                        ferroan_client::blue_box_message(self.viewer, &text),
                    ));
                }
                ferroan_scene::AvatarPacket::Descendents(packet) => {
                    out.push(ferroan_client::AvatarPacket::Descendents(packet));
                }

                ferroan_scene::AvatarPacket::ParcelOverlay { sequence_id, data } => {
                    out.push(ferroan_client::AvatarPacket::ParcelOverlay {
                        sequence_id,
                        data: data.to_vec(),
                    });
                }
                // The frame already built the reply with the recipient's own
                // agent id (`SendParcelDwellReply`, Q654); nothing is missing.
                ferroan_scene::AvatarPacket::ParcelDwellReply(packet) => {
                    out.push(ferroan_client::AvatarPacket::ParcelDwellReply(packet));
                }
                // The frame already built the reply from the cache snapshot
                // and the live region inputs (Q701b); the circuit encodes it
                // reliable and zero-coded as packet 55 is.
                ferroan_scene::AvatarPacket::ParcelInfoReply(packet) => {
                    out.push(ferroan_client::AvatarPacket::ParcelInfoReply(packet));
                }
                ferroan_scene::AvatarPacket::TriggeredSound(sound) => {
                    out.push(ferroan_client::AvatarPacket::TriggeredSound(
                        ferroan_client::triggered_sound(&sound),
                    ));
                }
                ferroan_scene::AvatarPacket::AccessListReply(packet) => {
                    out.push(ferroan_client::AvatarPacket::AccessListReply(*packet));
                }
                ferroan_scene::AvatarPacket::AttachedSoundGainChange(change) => {
                    out.push(ferroan_client::AvatarPacket::AttachedSoundGainChange(
                        ferroan_client::attached_sound_gain_change(&change),
                    ));
                }
                // `SendPlayAttachedSound` (Q613): the same task-category,
                // reliable, non-zero-coded packet the gain change rides.
                ferroan_scene::AvatarPacket::AttachedSound(sound) => {
                    out.push(ferroan_client::AvatarPacket::AttachedSound(
                        ferroan_client::attached_sound(&sound),
                    ));
                }
                // `SendPreLoadSound` (Q613): the sender sets
                // `Header.Zerocoded` (3302), so the circuit asks for the zero
                // coding and `build_raw` clears the flag when it does not
                // help, as `SendPacketData` does (774–792).
                ferroan_scene::AvatarPacket::PreloadSound(sound) => {
                    out.push(ferroan_client::AvatarPacket::PreloadSound(
                        ferroan_client::preload_sound(&sound),
                    ));
                }

                ferroan_scene::AvatarPacket::ForceObjectSelect {
                    reset_list,
                    local_ids,
                } => {
                    out.push(ferroan_client::AvatarPacket::ForceObjectSelect {
                        reset_list,
                        local_ids,
                    });
                }
                // The frame built the estate floater's packet whole (Q715);
                // only the circuit's own session is missing, and
                // `take_avatar_packets` stamps it into the `setaccess` packets
                // and into none of the `estateupdateinfo` one.
                ferroan_scene::AvatarPacket::EstateOwnerMessage(packet) => {
                    out.push(ferroan_client::AvatarPacket::EstateOwnerMessage(packet));
                }
                // The frame built the `ScriptControlChange` whole from the
                // script's `llTakeControls` (Q475): the controls word and the
                // two flags. It carries no `AgentData`, so as with the parcel
                // media packets above there is no session for the circuit to
                // stamp.
                ferroan_scene::AvatarPacket::ScriptControlChange(packet) => {
                    out.push(ferroan_client::AvatarPacket::ScriptControlChange(packet));
                }
                // The frame built the `ScriptQuestion` whole from the script's
                // `llRequestPermissions` (Q809): the task and item ids, the
                // root part's name and owner, the requested mask and the
                // script's experience id. Like the control packet above it
                // carries no `AgentData`, so there is no session for the
                // circuit to stamp.
                ferroan_scene::AvatarPacket::ScriptQuestion(packet) => {
                    out.push(ferroan_client::AvatarPacket::ScriptQuestion(packet));
                }
                // Q571d: the ground detach's two viewer replies, already
                // built by the frame. The session stamp and the coding
                // override are the circuit's, as they are for `RegionInfo`
                // and `PreloadSound` above. The second of the two, 160, is the
                // packet Q480c's `llClearCameraParams` sends as well, so its
                // arm is here and not down beside the setter's.
                ferroan_scene::AvatarPacket::RemoveInventoryItem(packet) => {
                    out.push(ferroan_client::AvatarPacket::RemoveInventoryItem(packet));
                }
                ferroan_scene::AvatarPacket::ClearFollowCamProperties(packet) => {
                    out.push(ferroan_client::AvatarPacket::ClearFollowCamProperties(
                        packet,
                    ));
                }
                // Q569d: the light-share push's `GenericMessage` rides the
                // task outbox with the same payload the scene built; the
                // circuit stamps the viewer's ids and forces plain coding.
                ferroan_scene::AvatarPacket::GenericMessage(message) => {
                    out.push(ferroan_client::AvatarPacket::GenericMessage(message));
                }
                // The frame's download machine produced the chunk (Q735); the
                // circuit frames it into the message `SendXferPacket` writes,
                // plain and not reliable as the pin's hand-built header is.
                ferroan_scene::AvatarPacket::Xfer(chunk) => {
                    out.push(ferroan_client::AvatarPacket::Xfer(
                        ferroan_scene::xfer::send_xfer_packet(&chunk),
                    ));
                }
                // The terrain download's opening packet (Q737). The frame
                // built it whole — the requesting agent in `AgentData.AgentID`,
                // the Xfer file's name and the viewer's own in the two
                // `FileData` fields — so there is no session for the circuit to
                // stamp and both sides carry the same message; the conversion
                // hands the packet over as it does `ParcelObjectOwners`.
                ferroan_scene::AvatarPacket::InitiateDownload(packet) => {
                    out.push(ferroan_client::AvatarPacket::InitiateDownload(packet));
                }
                // The terrain upload's three packets (Q738). The frame built all
                // three whole — `RequestXfer` from the machine's own
                // `request_start_xfer`, the confirm and the abort from the
                // packet the viewer sent — and none carries an `AgentData`
                // block, so as the parcel media packets below there is no
                // session for the circuit to stamp and the conversion hands each
                // over as it does `InitiateDownload`.
                ferroan_scene::AvatarPacket::RequestXfer(packet) => {
                    out.push(ferroan_client::AvatarPacket::RequestXfer(packet));
                }
                ferroan_scene::AvatarPacket::XferConfirm(packet) => {
                    out.push(ferroan_client::AvatarPacket::XferConfirm(packet));
                }
                ferroan_scene::AvatarPacket::XferAbort(packet) => {
                    out.push(ferroan_client::AvatarPacket::XferAbort(packet));
                }
                ferroan_scene::AvatarPacket::ParcelObjectOwners(packet) => {
                    out.push(ferroan_client::AvatarPacket::ParcelObjectOwners(packet));
                }
                // The follow-cam setter (Q480c) reaches the granting viewer
                // alone: the frame built it whole from a granted
                // `llSetCameraParams`, and it carries no `AgentData`, so as
                // with the parcel media packets above there is no session for
                // the circuit to stamp.
                ferroan_scene::AvatarPacket::SetFollowCamProperties(packet) => {
                    out.push(ferroan_client::AvatarPacket::SetFollowCamProperties(packet));
                }
                // The viewer-time delivery (Q569e) reaches one viewer per
                // packet: the frame built the phase from that viewer's own
                // environment and day fraction, and the packet carries no
                // `AgentData`, so as with the follow-cam setter above there is
                // no session for the circuit to stamp.
                ferroan_scene::AvatarPacket::ViewerTime(packet) => {
                    out.push(ferroan_client::AvatarPacket::ViewerTime(packet));
                }
                // The dialog family's three packets (Q368) reach the one viewer
                // their handler named, built whole by the frame's dialog seat:
                // `LoadURL` (194) and `ScriptDialog` (190) take the circuit's
                // reliable defaults and its coding from the templates, and
                // `ScriptTeleportRequest` (195) needs the zero coding the pin
                // sets by hand at 3874. All three carry no `AgentData`, so
                // there is no session for the circuit to stamp.
                ferroan_scene::AvatarPacket::LoadURL(packet) => {
                    out.push(ferroan_client::AvatarPacket::LoadURL(packet));
                }
                ferroan_scene::AvatarPacket::ScriptDialog(packet) => {
                    out.push(ferroan_client::AvatarPacket::ScriptDialog(packet));
                }
                ferroan_scene::AvatarPacket::ScriptTeleportRequest(packet) => {
                    out.push(ferroan_client::AvatarPacket::ScriptTeleportRequest(packet));
                }
            }
        }
        out
    }
}

/// `needMaterials` after the full block. A dropped full datagram was already dequeued.
fn push_part_material(batch: &mut ferroan_client::TaskBatch, part: &ferroan_scene::ObjectPart) {
    let Some(materials) = part.shape.materials.as_ref() else {
        return;
    };
    let faces: Vec<ferroan_client::Face<'_>> = materials
        .overrides
        .as_deref()
        .unwrap_or(&[])
        .iter()
        .map(|entry| ferroan_client::Face {
            te_index: entry.te_index,
            data: entry.data.as_str(),
        })
        .collect();
    if let Some(body) =
        ferroan_client::material_packet(part.local_id, part.shape.pcode, Some(&faces))
    {
        batch.push_material(body);
    }
}

/// The wire form of another avatar, from what its own viewer attached with.
fn avatar_wire(
    agent: Uuid,
    local_id: u32,
    look: &ferroan_scene::AvatarLook,
) -> ferroan_client::AvatarWire {
    let mut wire =
        ferroan_client::AvatarWire::standing(agent, local_id, &look.first_name, &look.last_name);
    wire.title.clone_from(&look.title);
    wire.visual_params.clone_from(&look.visual_params);
    wire.texture.clone_from(&look.texture);
    wire.height = look.height;
    wire.hover = look.hover;
    wire
}

/// Removes one agent's scene presence when its serve ends. `finish` awaits
/// the removal. A serve that panics or is aborted drops this instead, which
/// still queues the removal before a replacement can post.
struct ForgetPresence {
    frame: Option<Arc<TerrainFrame>>,
    agent: Uuid,
    /// Removes only the presence this generation seated.
    generation: Uuid,
}

impl ForgetPresence {
    fn new(frame: Option<Arc<TerrainFrame>>, agent: Uuid, generation: Uuid) -> Self {
        Self {
            frame,
            agent,
            generation,
        }
    }

    /// The presence's last position and look, when the frame had one.
    async fn finish(mut self) -> Option<ferroan_scene::Leaving> {
        let frame = self.frame.take()?;
        let removed = match frame.remove_owned(self.agent, self.generation) {
            Ok(pending) => pending.wait().await,
            Err(error) => Err(error),
        };
        match removed {
            Ok(leaving) => leaving,
            Err(error) => {
                tracing::debug!("ferroan-region: scene presence was not removed: {error}");
                None
            }
        }
    }
}

impl Drop for ForgetPresence {
    fn drop(&mut self) {
        if let Some(frame) = self.frame.take() {
            // Queued behind posts already sent. A newer generation's presence stays.
            let _ = frame.remove_owned(self.agent, self.generation);
        }
    }
}

async fn settle(
    grid_user: &GridUserClient,
    presence: &PresenceClient,
    config: &RegionConfig,
    agent: AcceptedAgent,
    became_root: bool,
    position: [f32; 3],
    look_at: [f32; 3],
) {
    // Keep the generation lease and admission gate throughout both HTTP
    // calls. A stale generation must never mark its replacement offline.
    let guard = agent.lock_lifecycle().await;
    let failed_login = !became_root && agent.via_login && !config.login_connect_wait.is_zero();
    // The replacement is the current generation, so this does not mark it offline.
    // `became_root` stays set after a demotion. The session flag is the root
    // bit at the moment this generation was removed.
    let replaced = became_root && agent.replaced_by_other_session();
    let result = if became_root && agent.still_root() {
        notify_logout(grid_user, presence, config, &agent, position, look_at).await
    } else if failed_login || replaced {
        notify_failed_login(grid_user, presence, &agent).await
    } else {
        Ok(())
    };
    drop(agent);
    drop(guard);
    if let Err(error) = result {
        tracing::error!("ferroan-region: logout notification failed: {error}");
    }
}

async fn notify_failed_login(
    grid_user: &GridUserClient,
    presence: &PresenceClient,
    agent: &AcceptedAgent,
) -> Result<(), GridError> {
    // Scene.LogOutLogin first checks that this exact Presence session remains;
    // a later login elsewhere removes it and must not be marked offline here.
    if !agent.may_logout_presence()
        || !presence
            .verify(agent.expect.agent_id, agent.expect.session_id)
            .await?
    {
        return Ok(());
    }
    if let Err(error) = presence.logout(agent.expect.session_id).await {
        tracing::error!("ferroan-region: failed-login Presence logout failed: {error}");
    }
    if agent.is_current()
        && let Some(previous) = grid_user.location(agent.expect.agent_id).await?
        && previous.online
    {
        grid_user
            .logged_out(
                agent.expect.agent_id,
                previous.region_id,
                previous.position,
                previous.look_at,
            )
            .await?;
    }
    Ok(())
}

async fn notify_root_arrival(
    grid_user: &GridUserClient,
    presence: &PresenceClient,
    config: &RegionConfig,
    agent: &AcceptedAgent,
    position: [f32; 3],
) {
    // The two OnMakeRootAgent detectors ignore their connector's bool result.
    // Failure is observable in diagnostics, but does not deny viewer arrival
    // or skip the other detector. The accepted local user is already known.
    if let Err(error) = presence
        .report_agent(agent.expect.session_id, config.id)
        .await
    {
        tracing::error!("ferroan-region: root Presence report failed: {error}");
    }
    // ScenePresence.Lookat still has its initial zero camera axis; the nonzero
    // CompleteMovement fallback belongs only to the viewer arrival packet.
    if let Err(error) = grid_user
        .set_last_position(agent.expect.agent_id, config.id, position, [0.0; 3])
        .await
    {
        tracing::error!("ferroan-region: root GridUser position report failed: {error}");
    }
}

async fn notify_logout(
    grid_user: &GridUserClient,
    presence: &PresenceClient,
    config: &RegionConfig,
    agent: &AcceptedAgent,
    position: [f32; 3],
    look_at: [f32; 3],
) -> Result<(), GridError> {
    let grid_result = if agent.is_current() {
        // ActivityDetector reads AbsolutePosition and ScenePresence.Lookat
        // (zero before camera updates), not CompleteMovement's nonzero
        // arrival-packet fallback.
        grid_user
            .logged_out(agent.expect.agent_id, config.id, position, look_at)
            .await
    } else {
        Ok(())
    };
    // Attempt both services even if the first refused or timed out. Presence
    // logout is session-specific, unlike GridUserService.LoggedOut.
    let presence_result = if agent.may_logout_presence() {
        presence.logout(agent.expect.session_id).await
    } else {
        Ok(())
    };
    grid_result.and(presence_result)
}

fn shutdown_signal() -> std::io::Result<impl std::future::Future<Output = std::io::Result<()>>> {
    #[cfg(unix)]
    {
        let mut terminate =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
        let mut interrupt =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt())?;
        Ok(async move {
            tokio::select! {
                _ = interrupt.recv() => Ok(()),
                _ = terminate.recv() => Ok(()),
            }
        })
    }
    #[cfg(not(unix))]
    {
        Ok(async { tokio::signal::ctrl_c().await })
    }
}

#[cfg(test)]
mod tests {
    use ferroan_client::SceneGroupTitle;

    // Q648's full-channel shutdown test drives the send helper the process
    // shutdown's `finish_object_backup` calls, and Q805 moved that helper and
    // `LiveBackup` into the library, so the test reaches it from there. Q224's
    // shutdown tests reach the one-message `send_backup` the same way.
    use ferroan_region::region_stop::{send_backup, send_shutdown_backup};

    use super::group_bridge::{
        arrival_active_group, group_activate, group_names, group_profile, group_titles,
    };
    use super::*;

    /// The serialization lock over this binary's reads of the process-global
    /// diagnostics registry. Five tests read a counter — three through
    /// [`info_writes_refuses`] and two through [`limit_hits`] — and libtest runs
    /// their bodies in parallel against one registry, so every test that
    /// snapshots a count around the call it measures holds this mutex: an
    /// increment or a clear from another landing between a `before` snapshot and
    /// its re-read would satisfy the delta even when that read's own call never
    /// reported. The three write helpers' full-queue sections report
    /// `region.info-writes`, the god-mark bound reports its own `drop`, and
    /// `the_start_clears_the_readout_before_it_loads` empties the whole registry,
    /// which is the strongest of the three things that can land in another's
    /// window. The hit's route is not a metrics label — `ferroan_limit_hits_total`
    /// keys on limit and action alone — so what the assertion proves is that the
    /// funnel's own `refuse` ran; the route stays the readout's own text.
    ///
    /// `std`'s mutex and not `tokio`'s: four of the five readers are synchronous
    /// `#[test]` bodies and cannot await a `tokio` guard. The one that is async
    /// holds it only across synchronous statements, which is the hazard
    /// `region_restart`'s own `hold` records and this lock avoids by keeping
    /// every holder free of awaits under the guard.
    static DIAG_SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn lock_diag_serial() -> std::sync::MutexGuard<'static, ()> {
        DIAG_SERIAL
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    /// The `region.info-writes` `refuse` count, read the way the crate's
    /// other counter tests read theirs: the metrics text's one line per
    /// (limit, action) pair.
    fn info_writes_refuses() -> u64 {
        let needle = format!(
            "ferroan_limit_hits_total{{limit=\"{}\",action=\"refuse\"}} ",
            ferroan_diag::REGION_INFO_WRITES
        );
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(&needle)?.parse().ok())
            .unwrap_or(0)
    }

    /// The start the binary runs clears the readout before it reads the
    /// configuration, and this is the witness that the call is there.
    ///
    /// The loop's own witness cannot be it. `the_loop_leaves_the_readout_alone`
    /// lives in `ferroan_region`'s library and proves the loop omits the clear;
    /// the library cannot see the binary's start, so before this test existed,
    /// deleting `ferroan_region::region_restart::prepare()` from
    /// [`start_config`] left every test in the workspace green with the readout
    /// race straight back. The two witnesses meet at the split: the library's
    /// proves the omission, this one proves the call.
    ///
    /// The load names a master ini nothing creates, so `RegionConfig::load`
    /// answers `ConfigError::MissingMaster` (`ferroan-config`'s `load.rs` 99)
    /// and [`start_region`]'s run is never reached. The start fails at the read,
    /// after the clear, and that is the whole of what this test asserts. The id
    /// is this test's own and no bound's, so it bounds nothing from outside and
    /// owes no row under `docs/limits/`, and it is unique so that no other test's
    /// refusal can move the count.
    ///
    /// It holds [`lock_diag_serial`] for the same reason the other four do:
    /// `prepare` empties the whole registry, and a clear landing inside another
    /// test's window would turn its count level. The body has no await under the
    /// guard, which is the shape the lock's own doc records.
    #[test]
    fn the_start_clears_the_readout_before_it_loads() {
        const ID: &str = "test.start-clear";
        let _serial = lock_diag_serial();
        let count = || limit_hits(ID, "refuse");
        let before = count();
        ferroan_diag::refuse(ID, ferroan_diag::Kind::Hard, 8, 9, "the-start-witness");
        let armed = count();
        assert_eq!(armed, before + 1, "the refusal was not counted: {ID}");

        let mut argv = Config::default();
        argv.set("Startup", "inimaster", "ferroan-q819-no-such-master.ini");
        // `RegionConfig` implements no `Debug`, so `expect_err` is not
        // available and the match says the same thing in the crate's own words.
        let error = match start_config(&RegionLoad {
            config_dir: std::env::temp_dir(),
            argv,
            environment: Default::default(),
        }) {
            Ok(_) => panic!("a master ini nothing creates must stop the start"),
            Err(error) => error,
        };
        assert!(
            matches!(error, RunError::Config(_)),
            "the start stopped somewhere other than the configuration read: {error:?}"
        );

        let after = count();
        assert_eq!(
            after, 0,
            "the start left the readout standing: {ID} went from {armed} to {after}"
        );
    }

    /// A gate over one estate owner, for the tests that need a rule rather
    /// than a mode. The shipped configuration enforces, so the owner is estate
    /// staff and nobody else is; `region_owner_is_god` (`PermissionsModule.cs`
    /// 622) is the one key that makes that owner an *administrator*, which is
    /// what `StaffGate::is_administrator` — the rule the frame's own map
    /// installs from the same gate — reads.
    fn staff_gate(owner: Uuid, region_owner_is_god: bool) -> StaffGate {
        staff_gate_with_permissions(
            owner,
            &format!("region_owner_is_god={region_owner_is_god}\n"),
        )
    }

    /// [`staff_gate`] with a `[Permissions]` body of its own, for the tests
    /// that need a key the one above does not carry.
    fn staff_gate_with_permissions(owner: Uuid, permissions: &str) -> StaffGate {
        let server = Config::parse(&format!(
            "[Network]\nbind_ip_address=127.0.0.1\nhttp_listener_port=9000\n\
             [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
             [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
             [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
             [Map]\nGenerateMaptiles=false\n\
             [Estates]\nDefaultEstateOwnerUUID={owner}\n\
             [Permissions]\n{permissions}"
        ))
        .unwrap();
        let regions = Config::parse(
            "[Ferroan Test]\nRegionUUID=00000000-0000-0000-0000-000000000074\n\
             Location=1000,1001\nInternalAddress=127.0.0.1\nInternalPort=9100\n\
             ExternalHostName=127.0.0.1\n",
        )
        .unwrap();
        StaffGate::from_config(&RegionConfig::from_configs(&server, &regions).unwrap())
    }

    /// The production `SimulatorGeo` composition (Q460): the world location is
    /// the configured location scaled by 256, and the size, external host and
    /// scope id are the config's own fields. The replay installs a hand-written
    /// geometry, so this is the check that `serve` reads the right fields and
    /// scales them the way the pin's harness does — its region at (1000, 1000)
    /// answers `DATA_SIM_POS` `<256000, 256000, 0>`.
    #[test]
    fn the_simulator_geo_composition_scales_the_configured_location() {
        let server = Config::parse(
            "[Network]\nbind_ip_address=127.0.0.1\nhttp_listener_port=9000\n\
             [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
             [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
             [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
             [Map]\nGenerateMaptiles=false\n\
             [Estates]\nDefaultEstateOwnerUUID=00000000-0000-0000-0000-000000000001\n",
        )
        .unwrap();
        let regions = Config::parse(
            "[Ferroan Test]\nRegionUUID=00000000-0000-0000-0000-000000000074\n\
             Location=1000,1001\nInternalAddress=127.0.0.1\nInternalPort=9100\n\
             ExternalHostName=grid.example.test\n",
        )
        .unwrap();
        let config = RegionConfig::from_configs(&server, &regions).unwrap();
        let geo = simulator_geo(&config);
        // The location scaled by Constants.RegionSize (256): 1000 -> 256000,
        // 1001 -> 256256, the two components distinct so a swap fails.
        assert_eq!(geo.world_loc, (256000, 256256));
        assert_eq!(geo.external_host, "grid.example.test");
        assert_eq!(geo.size, (config.size[0], config.size[1]));
        assert_eq!(geo.scope_id, config.scope_id);
    }

    /// A gate whose estate owner is the given agent, for the (260) write
    /// helper's tests: estate staff, and an administrator only where the key
    /// turns it into one.
    fn estate_gate(owner: Uuid) -> StaffGate {
        staff_gate(owner, false)
    }

    /// A gate whose estate owner is both an administrator and a god, for the
    /// god mark's own tests: that one agent admitted by each of the two rules
    /// and nobody else by either. `region_owner_is_god`
    /// (`PermissionsModule.cs` 622) makes the owner an administrator for 1731,
    /// and `implicit_gods` (`GodController.cs` 116-120) fills the
    /// constructor's `m_godlevel` from the rights level, so 2398's `sp.IsGod`
    /// is true for that owner at the implicit level 220 and false for a
    /// stranger, who has neither the identity nor an account level.
    fn god_gate(agent: Uuid) -> StaffGate {
        staff_gate_with_permissions(agent, "region_owner_is_god=true\nimplicit_gods=true\n")
    }

    /// The shipped `[Permissions]` section: `allow_grid_gods` true and both
    /// god-mode keys false (`fixtures/config/region-shipped/resolved.txt`
    /// 517-519), with `force_grid_gods_only`, `region_owner_is_god` and
    /// `region_manager_is_god` absent, which is their false default. On it a
    /// grid administrator at level 200 is an administrator for 1731 and not a
    /// god for 2398, which is the disagreement the mark's gate turns on.
    fn shipped_permissions_gate() -> StaffGate {
        staff_gate_with_permissions(
            Uuid::from_u128(0xc0),
            "allow_grid_gods=true\nautomatic_gods=false\nimplicit_gods=false\n",
        )
    }

    /// The (260) write helper: the gate's silent return, the conversion, and
    /// the queue. A refused agent queues nothing and the circuit still gets
    /// its Applied — the pin sends no alert (LLClientView.cs 11031) — and a
    /// full queue drops the job with the `region.info-writes` readout, again
    /// behind an Applied, as the pin's packet queue drops one.
    #[test]
    fn the_set_region_info_write_helper_gates_converts_and_queues() {
        use ferroan_client::SetRegionInfoMessage;
        use ferroan_region::region_info_write::{RegionInfoWriteJob, RegionWriteJob, WriteStage};

        let owner = Uuid::from_u128(42);
        let stranger = Uuid::from_u128(43);
        let gate = estate_gate(owner);
        let message = SetRegionInfoMessage {
            block_terraform: true,
            no_fly: false,
            allow_damage: false,
            block_land_resell: false,
            max_agents: 60,
            object_bonus_factor: 1.25,
            mature_level: 20,
            restrict_push_object: false,
            allow_parcel_changes: true,
        };

        // The gate failure queues nothing. The helper takes its sender by
        // value and drops it, so this clone keeps the channel open: an empty
        // receive is then the proof that nothing was queued, rather than the
        // disconnected answer an empty buffer with no sender also gives.
        let (jobs, mut inbox) = mpsc::channel(4);
        let keep_alive = jobs.clone();
        let answer = set_region_info_write(jobs, gate.clone(), 100, stranger, message.clone());
        assert!(matches!(
            answer,
            SceneAnswer::Ready(Ok(SceneReply::Applied))
        ));
        assert!(matches!(
            inbox.try_recv(),
            Err(mpsc::error::TryRecvError::Empty)
        ));
        drop(keep_alive);

        // The owner's write queues the converted message: every field the
        // handler assigns (EstateManagementModule.cs 543-563), the clamp,
        // the bucket, and the double negation of blockLandResell.
        let (jobs, mut inbox) = mpsc::channel(4);
        let answer = set_region_info_write(jobs, gate.clone(), 100, owner, message.clone());
        assert!(matches!(
            answer,
            SceneAnswer::Ready(Ok(SceneReply::Applied))
        ));
        let Ok(ferroan_region::region_info_write::RegionWriteJob::Info(job)) = inbox.try_recv()
        else {
            panic!("the owner's write queued");
        };
        assert_eq!(job.stage, WriteStage::Full);
        assert!(job.reply.is_none(), "the (260) path has no answer channel");
        assert_eq!(
            job.write,
            ferroan_scene::RegionInfoWrite {
                block_terraform: Some(true),
                block_fly: Some(false),
                allow_damage: Some(false),
                allow_land_resell: Some(true),
                restrict_pushing: Some(false),
                allow_land_join_divide: Some(true),
                block_show_in_search: None,
                agent_limit: Some(60),
                object_bonus: Some(1.25),
                maturity: Some(1),
            }
        );

        // A full queue drops the job with the readout; the answer is still
        // Applied. The counter is snapshotted around the call under the
        // serialization lock, so a funnel that stopped reporting fails here
        // instead of leaving the suite green.
        let (jobs, _inbox) = mpsc::channel(1);
        jobs.try_send(RegionWriteJob::Info(RegionInfoWriteJob {
            write: ferroan_scene::RegionInfoWrite::default(),
            stage: WriteStage::Full,
            reply: None,
        }))
        .unwrap();
        let _serial = lock_diag_serial();
        let before = info_writes_refuses();
        let answer = set_region_info_write(jobs, gate, 100, owner, message);
        assert_eq!(
            info_writes_refuses(),
            before + 1,
            "the full queue reports region.info-writes exactly once"
        );
        assert!(matches!(
            answer,
            SceneAnswer::Ready(Ok(SceneReply::Applied))
        ));
    }

    /// `terrain_handshake_for` (Q621): the twelve terrain fields come from the
    /// settings the write left behind and not from the config's startup
    /// snapshot, and the **receiving** viewer's flag chooses the set
    /// (`LLClientView.cs` 972-994). The rest of the packet is
    /// [`HandshakeConfig::build`]'s, which `ferroan-client`'s capture test
    /// already pins byte for byte, so this checks only what the resend changes.
    #[test]
    fn the_terrain_handshake_carries_the_written_terrain() {
        let owner = Uuid::from_u128(31);
        let plain = Uuid::from_u128(32);
        let pbr_viewer = Uuid::from_u128(33);
        let mut config = HandshakeConfig::for_region(Uuid::from_u128(1));
        config.estate_owner = owner;
        // A startup snapshot the live settings have moved past.
        config.terrain_textures = [Uuid::from_u128(0xaa); 4];
        config.terrain_pbr = [Uuid::from_u128(0xbb); 4];
        config.terrain_start_heights = [1.0; 4];
        config.terrain_height_ranges = [2.0; 4];
        let terrain = ferroan_scene::TerrainSettings {
            textures: [Uuid::from_u128(0x11); 4],
            pbr: [Uuid::from_u128(0x22); 4],
            start_heights: [11.5, 12.5, 13.5, 14.5],
            height_ranges: [61.5, 62.5, 63.5, 64.5],
        };
        let caps = CapsRegistry::new("http://127.0.0.1:9").unwrap();
        caps.register_agent(
            &format!("/CAPS/{}/0000/", pbr_viewer.as_simple()),
            pbr_viewer,
        )
        .unwrap();
        // The registry's terrain-PBR flag is the pin's `CapsFlags.TPBR`,
        // which `VTPBR` (256 m) and `VETPBR` set and `ModifyMaterialParams`
        // does not; the seed-name mapping itself is driven through the real
        // handler in `the_seed_names_decide_the_terrain_set_through_the_real_handler`.
        caps.seed_flags(pbr_viewer)
            .unwrap()
            .supports_terrain_pbr
            .store(true, Ordering::Release);
        assert!(supports_terrain_pbr(&caps, pbr_viewer));
        assert!(
            !supports_terrain_pbr(&caps, plain),
            "a viewer that answered no caps supports no PBR, which is the pin's \
             own default before GetViewerCaps() runs (932)"
        );

        // 996-1010: the eight elevations in the pin's SW, NW, SE, NE wire
        // order, and Elevation2 goes as it stands.
        let elevations = |packet: &ferroan_protocol::msgs::RegionHandshake| {
            assert_eq!(packet.region_info.terrain_start_height00, 11.5);
            assert_eq!(packet.region_info.terrain_start_height01, 12.5);
            assert_eq!(packet.region_info.terrain_start_height10, 13.5);
            assert_eq!(packet.region_info.terrain_start_height11, 14.5);
            assert_eq!(packet.region_info.terrain_height_range00, 61.5);
            assert_eq!(packet.region_info.terrain_height_range01, 62.5);
            assert_eq!(packet.region_info.terrain_height_range10, 63.5);
            assert_eq!(packet.region_info.terrain_height_range11, 64.5);
        };

        // 987-993: the classic set, for the estate owner and for a viewer with
        // no registration.
        for viewer in [owner, plain] {
            let packet = terrain_handshake_for(&config, &caps, viewer, &terrain);
            assert_eq!(packet.region_info.terrain_detail0, Uuid::from_u128(0x11));
            assert_eq!(packet.region_info.terrain_detail1, Uuid::from_u128(0x11));
            assert_eq!(packet.region_info.terrain_detail2, Uuid::from_u128(0x11));
            assert_eq!(packet.region_info.terrain_detail3, Uuid::from_u128(0x11));
            elevations(&packet);
            // 971: the four base ids stay the zero UUIDs, whatever the write.
            assert_eq!(packet.region_info.terrain_base0, Uuid::nil());
            assert_eq!(packet.region_info.terrain_base3, Uuid::nil());
            // 938 and 958: Ferroan's estate-owner test, as the login send's
            // three build sites run, and not the pin's owner-or-manager one.
            assert_eq!(
                packet.region_info.is_estate_manager,
                viewer == owner,
                "Ferroan's estate-owner test, as the login send's three build sites run"
            );
        }

        // 975-981: the PBR set, for the viewer whose seed named one.
        let packet = terrain_handshake_for(&config, &caps, pbr_viewer, &terrain);
        assert_eq!(packet.region_info.terrain_detail0, Uuid::from_u128(0x22));
        assert_eq!(packet.region_info.terrain_detail3, Uuid::from_u128(0x22));
        elevations(&packet);
        assert!(!packet.region_info.is_estate_manager);
    }

    /// Q621: `TerrainSettings::default()` and `HandshakeConfig::for_region` are
    /// one region written twice, in two crates that cannot see each other, and
    /// both `terrain_handshake.rs`'s `Default` doc and the region README name
    /// that. This is the only place the claim can be asserted.
    ///
    /// The capture behind both: `fixtures/circuit/manifest.json` records the C#
    /// region's own `terrain_detail` as the four ids `DEFAULT_TEXTURES` carries,
    /// and its `terrain_start_heights` and `terrain_height_ranges` as eight
    /// values of 10 and 60, which is what `RegionSettings.cs` 286-340 declares.
    /// `ferroan-scene`'s own test reads those eight and the four details off the
    /// wire. This one adds the `pbr` half, which has no capture behind it: the
    /// pin's `TerrainPBR1` to `_4` start at `UUID.Zero` (257-282) and the fill
    /// at `Scene.cs` 923-931 puts the classics in their place, measured by
    /// `regionstore_empty_pbr_matches_the_csharp_scene_save` against
    /// `fixtures/regionstore/settings.json`. So the `pbr` assertion below is the
    /// consistency claim and nothing more; the value behind it is measured there.
    #[test]
    fn the_default_and_the_login_config_start_from_one_region() {
        let default = ferroan_scene::TerrainSettings::default();
        let config = HandshakeConfig::for_region(Uuid::from_u128(1));
        assert_eq!(
            default.textures, config.terrain_textures,
            "TerrainTexture1 to _4"
        );
        assert_eq!(default.pbr, config.terrain_pbr, "TerrainPBR1 to _4");
        assert_eq!(
            default.start_heights,
            config.terrain_start_heights.map(f64::from),
            "Elevation1SW to _NE"
        );
        assert_eq!(
            default.height_ranges,
            config.terrain_height_ranges.map(f64::from),
            "Elevation2SW to _NE"
        );
    }

    /// Q621: the corner a (260) block names and the wire field the resent
    /// handshake reports are the same corner, on the pin's own order.
    ///
    /// The fixture measures it. `tools/region-write-oracle/Program.cs`
    /// 1076-1079 seeds `Elevation1SW` to `_NE` as 11, 12, 13 and 14, and
    /// 1092-1097 reports the four in that order, so `terrain260 set
    /// classic_null_level0` to `_level3` and `terrain260 heights corner0` to
    /// `corner3` name corner 0 as SW, 1 as NW, 2 as SE and 3 as NE.
    /// `SendRegionHandshake` writes Elevation1SW to `terrain_start_height00` and
    /// the rest in that order (996-1010), and the four detail ids come from the
    /// same four fields (975-993).
    ///
    /// Each corner's expected array is written out rather than indexed by the
    /// corner, because indexing cannot fail: `apply` puts the value at the
    /// corner's index and `terrain_handshake_for` reports that index back, so
    /// `field[corner]` holds by construction on either side and a reversed
    /// switch, a reversed array or a wrong index on either side is invisible to
    /// a per-side test. Here a corner mapped wrong on either side fails.
    #[test]
    fn each_corner_lands_on_the_wire_field_the_pin_names() {
        let owner = Uuid::from_u128(62);
        let mut config = HandshakeConfig::for_region(Uuid::from_u128(1));
        config.estate_owner = owner;
        let caps = CapsRegistry::new("http://127.0.0.1:9").unwrap();
        let plain = ferroan_scene::TerrainSettings::default();
        let base = terrain_handshake_for(&config, &caps, owner, &plain);
        let base_detail = [
            base.region_info.terrain_detail0,
            base.region_info.terrain_detail1,
            base.region_info.terrain_detail2,
            base.region_info.terrain_detail3,
        ];
        let base_low = [
            base.region_info.terrain_start_height00,
            base.region_info.terrain_start_height01,
            base.region_info.terrain_start_height10,
            base.region_info.terrain_start_height11,
        ];
        let base_high = [
            base.region_info.terrain_height_range00,
            base.region_info.terrain_height_range01,
            base.region_info.terrain_height_range10,
            base.region_info.terrain_height_range11,
        ];

        // The four corners' own values, each distinct from the region's starting
        // ones, applied one corner at a time in the pin's order.
        let texture = [
            Uuid::from_u128(0x6210),
            Uuid::from_u128(0x6211),
            Uuid::from_u128(0x6212),
            Uuid::from_u128(0x6213),
        ];
        let low = [11.5f32, 12.5, 13.5, 14.5];
        let high = [61.25f32, 62.25, 63.25, 64.25];

        let mut settings = plain;
        for corner in 0..4i32 {
            let index = usize::try_from(corner).expect("0 to 3");
            for write in [
                ferroan_scene::TerrainWrite::Texture {
                    corner,
                    texture: texture[index],
                    pbr: false,
                },
                ferroan_scene::TerrainWrite::Heights {
                    corner,
                    low: low[index],
                    high: high[index],
                },
            ] {
                let ferroan_scene::TerrainApplied::Moved(moved) = write.apply(&mut settings) else {
                    panic!("corner {corner} assigns");
                };
                settings = moved;
            }

            // The corners already written keep their own value, this one lands on
            // the field the pin names for it, and the ones not yet written are
            // still where the region started. Every slot is a literal rather than
            // the loop's index, so neither side's indexing can hide a wrong one.
            let expected_detail = match corner {
                0 => [texture[0], base_detail[1], base_detail[2], base_detail[3]],
                1 => [texture[0], texture[1], base_detail[2], base_detail[3]],
                2 => [texture[0], texture[1], texture[2], base_detail[3]],
                _ => texture,
            };
            let expected_low = match corner {
                0 => [low[0], base_low[1], base_low[2], base_low[3]],
                1 => [low[0], low[1], base_low[2], base_low[3]],
                2 => [low[0], low[1], low[2], base_low[3]],
                _ => low,
            };
            let expected_high = match corner {
                0 => [high[0], base_high[1], base_high[2], base_high[3]],
                1 => [high[0], high[1], base_high[2], base_high[3]],
                2 => [high[0], high[1], high[2], base_high[3]],
                _ => high,
            };
            let info = &terrain_handshake_for(&config, &caps, owner, &settings).region_info;
            assert_eq!(
                [
                    info.terrain_detail0,
                    info.terrain_detail1,
                    info.terrain_detail2,
                    info.terrain_detail3,
                ],
                expected_detail,
                "corner {corner} moves one TerrainTexture"
            );
            assert_eq!(
                [
                    info.terrain_start_height00,
                    info.terrain_start_height01,
                    info.terrain_start_height10,
                    info.terrain_start_height11,
                ],
                expected_low,
                "corner {corner} moves one Elevation1"
            );
            assert_eq!(
                [
                    info.terrain_height_range00,
                    info.terrain_height_range01,
                    info.terrain_height_range10,
                    info.terrain_height_range11,
                ],
                expected_high,
                "corner {corner} moves one Elevation2"
            );
            assert_ne!(
                expected_detail[index], base_detail[index],
                "corner {corner} is not where the region started"
            );
        }
    }

    /// The two (260) terrain helpers (Q621): the gate's silent return at
    /// `LLClientView.cs` 11057 and 11075, the requesting viewer's
    /// terrain-PBR flag on the texture write and not on the heights write
    /// (`EstateManagementModule.cs` 640, and 686's `client` parameter, which
    /// the body never reads), and the queue. A refused agent queues nothing and
    /// the circuit still gets its Applied, and a full queue drops the job with
    /// the `region.info-writes` readout, again behind an Applied, as the pin's
    /// packet queue drops one (`JobEngine.cs` 206-214).
    #[test]
    fn the_terrain_write_helpers_gate_and_queue() {
        use ferroan_client::{TerrainHeightsMessage, TerrainTextureMessage};
        use ferroan_region::region_info_write::{RegionWriteJob, TerrainWriteJob};
        use ferroan_scene::TerrainWrite;

        let owner = Uuid::from_u128(42);
        let stranger = Uuid::from_u128(43);
        let gate = estate_gate(owner);
        let texture = Uuid::from_u128(0x6210);
        let textures = vec![
            TerrainTextureMessage { corner: 0, texture },
            TerrainTextureMessage {
                corner: 2,
                texture: Uuid::nil(),
            },
        ];
        let heights = vec![TerrainHeightsMessage {
            corner: 1,
            low: 11.5,
            high: 61.25,
        }];
        let caps = CapsRegistry::new("http://127.0.0.1:9").unwrap();

        // The gate failure queues nothing. The helpers take their sender by
        // value and drop it, so a clone keeps the channel open: an empty
        // receive is then the proof, not the disconnected answer an empty
        // buffer with no sender also gives.
        let (jobs, mut inbox) = mpsc::channel(4);
        let keep_alive = jobs.clone();
        let answer = set_terrain_textures(jobs, gate.clone(), &caps, stranger, textures.clone());
        assert!(matches!(
            answer,
            SceneAnswer::Ready(Ok(SceneReply::Applied))
        ));
        let answer =
            set_terrain_heights(keep_alive.clone(), gate.clone(), stranger, heights.clone());
        assert!(matches!(
            answer,
            SceneAnswer::Ready(Ok(SceneReply::Applied))
        ));
        assert!(matches!(
            inbox.try_recv(),
            Err(mpsc::error::TryRecvError::Empty)
        ));
        drop(keep_alive);

        // The owner's texture write queues every block, in the packet's order,
        // with the flag the registry answers for it: this viewer registered no
        // caps, so 640 reads false and the classic set is the one 665-674
        // would write. The zero id is still converted here — the refusal is the
        // estate module's, at 637-638, and the worker runs it.
        let (jobs, mut inbox) = mpsc::channel(4);
        let answer = set_terrain_textures(jobs, gate.clone(), &caps, owner, textures.clone());
        assert!(matches!(
            answer,
            SceneAnswer::Ready(Ok(SceneReply::Applied))
        ));
        let Ok(RegionWriteJob::Terrain(TerrainWriteJob { writes })) = inbox.try_recv() else {
            panic!("the owner's texture write queued");
        };
        assert_eq!(
            writes,
            vec![
                TerrainWrite::Texture {
                    corner: 0,
                    texture,
                    pbr: false,
                },
                TerrainWrite::Texture {
                    corner: 2,
                    texture: Uuid::nil(),
                    pbr: false,
                },
            ]
        );

        // A viewer whose seed named a terrain-PBR cap — `VTPBR` on a 256 m
        // region or `VETPBR`, the names that set TPBR — writes the PBR set
        // (640); `ModifyMaterialParams` sets PBR alone and writes the classic
        // one, which the seed-name test below measures through the handler.
        caps.register_agent(&format!("/CAPS/{}/0000/", owner.as_simple()), owner)
            .unwrap();
        caps.seed_flags(owner)
            .unwrap()
            .supports_terrain_pbr
            .store(true, Ordering::Release);
        let (jobs, mut inbox) = mpsc::channel(4);
        set_terrain_textures(jobs, gate.clone(), &caps, owner, textures.clone());
        let Ok(RegionWriteJob::Terrain(TerrainWriteJob { writes })) = inbox.try_recv() else {
            panic!("the flagged viewer's write queued");
        };
        assert_eq!(
            writes[0],
            TerrainWrite::Texture {
                corner: 0,
                texture,
                pbr: true,
            },
            "the viewer's own flag decides the set"
        );

        // The heights write carries no flag: 686's `client` is unused.
        let (jobs, mut inbox) = mpsc::channel(4);
        set_terrain_heights(jobs, gate.clone(), owner, heights);
        let Ok(RegionWriteJob::Terrain(TerrainWriteJob { writes })) = inbox.try_recv() else {
            panic!("the owner's heights write queued");
        };
        assert_eq!(
            writes,
            vec![TerrainWrite::Heights {
                corner: 1,
                low: 11.5,
                high: 61.25,
            }]
        );

        // A full queue drops the job with the readout; the answer is still
        // Applied, behind the gate. The counter is snapshotted around the
        // call under the serialization lock, so a funnel that stopped
        // reporting fails here instead of leaving the suite green.
        let (jobs, _inbox) = mpsc::channel(1);
        jobs.try_send(RegionWriteJob::Terrain(TerrainWriteJob {
            writes: vec![TerrainWrite::Heights {
                corner: 0,
                low: 0.0,
                high: 0.0,
            }],
        }))
        .unwrap();
        let _serial = lock_diag_serial();
        let before = info_writes_refuses();
        let answer = set_terrain_textures(jobs, gate, &caps, owner, textures);
        assert_eq!(
            info_writes_refuses(),
            before + 1,
            "the full queue reports region.info-writes exactly once"
        );
        assert!(matches!(
            answer,
            SceneAnswer::Ready(Ok(SceneReply::Applied))
        ));
    }

    /// The (260) `estatechangecovenantid` helper (Q724): the gate's silent
    /// return at `LLClientView.cs` 11138, the cut of the walk's prefix and
    /// the queue with one stamp per packet. A refused agent queues nothing
    /// and the circuit still gets its Applied — the pin's `if` leaves no
    /// alert — and a full queue drops the job with the `region.info-writes`
    /// readout under the `covenant` route, again behind an Applied, as the
    /// pin's packet queue drops one (`JobEngine.cs` 206-214). The cut's own
    /// readout is proven in `region_info_write.rs`; this one proves the
    /// production funnel runs it and stamps once, where the pin's per-block
    /// re-read (`EstateManagementModule.cs` 794) differs only when a second
    /// boundary falls between blocks (docs/found/Q724.md).
    #[test]
    fn the_estate_covenant_write_helper_gates_cuts_and_queues() {
        use ferroan_region::region_info_write::{
            COVENANT_BLOCKS_PER_PACKET, CovenantWriteJob, RegionWriteJob,
        };

        let owner = Uuid::from_u128(42);
        let stranger = Uuid::from_u128(43);
        let gate = estate_gate(owner);
        let first = Uuid::from_u128(0xd2);
        let second = Uuid::from_u128(0xd3);
        let ids = vec![first, second];

        // The gate failure queues nothing. The helper takes its sender by
        // value and drops it, so a clone keeps the channel open: an empty
        // receive is then the proof, not the disconnected answer an empty
        // buffer with no sender also gives.
        let (jobs, mut inbox) = mpsc::channel(4);
        let keep_alive = jobs.clone();
        let answer = change_estate_covenant(jobs, gate.clone(), stranger, ids.clone());
        assert!(matches!(
            answer,
            SceneAnswer::Ready(Ok(SceneReply::Applied))
        ));
        assert!(matches!(
            inbox.try_recv(),
            Err(mpsc::error::TryRecvError::Empty)
        ));
        drop(keep_alive);

        // The owner's packet queues the walk's prefix in the packet's own
        // order under one stamp taken here, inside this call.
        let (jobs, mut inbox) = mpsc::channel(4);
        let before = unix_seconds();
        let answer = change_estate_covenant(jobs, gate.clone(), owner, ids);
        assert!(matches!(
            answer,
            SceneAnswer::Ready(Ok(SceneReply::Applied))
        ));
        let after = unix_seconds();
        let Ok(RegionWriteJob::Covenant(CovenantWriteJob { ids, at })) = inbox.try_recv() else {
            panic!("the owner's packet queued");
        };
        assert_eq!(
            ids,
            vec![first, second],
            "the packet's own prefix in its own order"
        );
        assert!(
            (before..=after).contains(&at),
            "one stamp taken inside the call, {at} not in {before}..={after}"
        );

        // A packet past the bound queues the bound's worth of ids in the
        // packet's own order: a funnel that forgot the cut fails here.
        let many: Vec<Uuid> = (0..(COVENANT_BLOCKS_PER_PACKET as u128 + 36))
            .map(Uuid::from_u128)
            .collect();
        let (jobs, mut inbox) = mpsc::channel(4);
        change_estate_covenant(jobs, gate.clone(), owner, many);
        let Ok(RegionWriteJob::Covenant(CovenantWriteJob { ids, .. })) = inbox.try_recv() else {
            panic!("the oversized packet queued");
        };
        assert_eq!(
            ids.len(),
            COVENANT_BLOCKS_PER_PACKET,
            "the bound's ids, not the packet's"
        );
        assert_eq!(
            ids,
            (0..COVENANT_BLOCKS_PER_PACKET as u128)
                .map(Uuid::from_u128)
                .collect::<Vec<_>>(),
            "the prefix in the packet's own order"
        );

        // A full queue drops the job with the readout; the answer is still
        // Applied. The counter is snapshotted around the call under the
        // serialization lock, so deleting the funnel's `refuse` — or its
        // reporting under any other id — fails here instead of leaving the
        // suite green.
        let (jobs, _inbox) = mpsc::channel(1);
        jobs.try_send(RegionWriteJob::Covenant(CovenantWriteJob {
            ids: vec![first],
            at: 0,
        }))
        .unwrap();
        let _serial = lock_diag_serial();
        let before = info_writes_refuses();
        let answer = change_estate_covenant(jobs, gate, owner, vec![second]);
        assert_eq!(
            info_writes_refuses(),
            before + 1,
            "the full queue reports region.info-writes exactly once"
        );
        assert!(matches!(
            answer,
            SceneAnswer::Ready(Ok(SceneReply::Applied))
        ));
    }

    /// The first-pass review's heights finding through the funnel the
    /// circuit's post reaches: a packet past `region.terrain-blocks` queues the
    /// bound's worth of blocks and no more (`set_terrain_heights` and
    /// `set_terrain_textures` → `queue_terrain_writes` → [`TerrainWriteJob`]),
    /// in the packet's own order, and still answers Applied behind the gate.
    /// The cut itself is proven in `region_info_write.rs`; this one proves the
    /// production funnel runs it, which a funnel that forgot the call would
    /// not, that the queue carries the prefix rather than the tail, and that
    /// both of the packet's methods go through it.
    #[test]
    fn a_terrain_packet_past_the_block_bound_queues_the_bound() {
        use ferroan_client::{TerrainHeightsMessage, TerrainTextureMessage};
        use ferroan_region::region_info_write::{
            RegionWriteJob, TERRAIN_BLOCKS_PER_PACKET, TerrainWriteJob,
        };
        use ferroan_scene::TerrainWrite;

        let owner = Uuid::from_u128(42);
        let gate = estate_gate(owner);
        // The wire's own worst case for `textureheights`: `"0 0 0"` converts at
        // five bytes, so the 4089 bytes a plain 4096-byte datagram leaves carry
        // about 800 of them (docs/found/Q621.md's block-count bullet).
        let heights: Vec<TerrainHeightsMessage> = (0..800)
            .map(|index| TerrainHeightsMessage {
                corner: (index % 4) as i16,
                low: index as f32,
                high: index as f32 + 1.0,
            })
            .collect();

        let (jobs, mut inbox) = mpsc::channel(4);
        let answer = set_terrain_heights(jobs, gate.clone(), owner, heights);
        assert!(
            matches!(answer, SceneAnswer::Ready(Ok(SceneReply::Applied))),
            "the cut packet still answers Applied, as the pin's packet does"
        );
        let Ok(RegionWriteJob::Terrain(TerrainWriteJob { writes })) = inbox.try_recv() else {
            panic!("the packet queued");
        };
        assert_eq!(
            writes.len(),
            TERRAIN_BLOCKS_PER_PACKET,
            "the queued job carries the bound's blocks, not the packet's"
        );
        assert_eq!(
            writes,
            (0..TERRAIN_BLOCKS_PER_PACKET)
                .map(|index| TerrainWrite::Heights {
                    corner: (index % 4) as i32,
                    low: index as f32,
                    high: index as f32 + 1.0,
                })
                .collect::<Vec<_>>(),
            "the queued job carries the packet's own prefix in its own order"
        );

        // The cut is in the funnel and not in one caller: a `texturedetail`
        // packet past the bound is cut in the same place, into its own prefix,
        // so a cut moved into `set_terrain_heights` fails here. The viewer
        // registered no caps, so 640 reads false and the writes carry the
        // classic set's flag.
        let textures: Vec<TerrainTextureMessage> = (0..200)
            .map(|index| TerrainTextureMessage {
                corner: (index % 4) as i16,
                texture: Uuid::from_u128(0x6210 + index as u128),
            })
            .collect();
        let caps = CapsRegistry::new("http://127.0.0.1:9").unwrap();
        let (jobs, mut inbox) = mpsc::channel(4);
        set_terrain_textures(jobs, gate, &caps, owner, textures);
        let Ok(RegionWriteJob::Terrain(TerrainWriteJob { writes })) = inbox.try_recv() else {
            panic!("the textures packet queued");
        };
        assert_eq!(
            writes.len(),
            TERRAIN_BLOCKS_PER_PACKET,
            "the textures packet is cut in the same funnel"
        );
        assert_eq!(
            writes,
            (0..TERRAIN_BLOCKS_PER_PACKET)
                .map(|index| TerrainWrite::Texture {
                    corner: (index % 4) as i32,
                    texture: Uuid::from_u128(0x6210 + index as u128),
                    pbr: false,
                })
                .collect::<Vec<_>>(),
            "the textures packet keeps its own prefix in its own order"
        );
    }

    /// The first-pass review's Q621 finding, as a test. The pin gates both
    /// terrain lines on `ViewerFlags.TPBR` alone, and the seed names that set
    /// TPBR are `VTPBR` on a 256 m region and `VETPBR` (`BunchOfCaps.cs`
    /// 385-397); `ModifyMaterialParams` sets `PBR` alone (406-408), the
    /// material path's bit (docs/found/Q65c3b.md).
    /// A viewer whose seed named `ModifyMaterialParams` only therefore writes
    /// the classic set (`EstateManagementModule.cs` 640) and receives the
    /// classic set in the resend (`LLClientView.cs` 972-994, `SupportTerrainPBR`
    /// set from `CapsFlags.TPBR` alone at 13776-13779). Ferroan's config
    /// refuses every region size but 256 × 256, so the pin's size condition
    /// on `VTPBR` is always true here. The seeds run through the real handler
    /// over the registry's router, so the mapping under test is the production
    /// one and not a flag the test stores itself; the fixture pins the
    /// consequence for a viewer whose `ViewerFlags` carry PBR without TPBR —
    /// `terrain260 set no_pbr_pbr_bit_only` (0x10000) writes the classic set
    /// where `pbr_with_every_bit` (0x7F000) writes the PBR one.
    #[tokio::test]
    async fn the_seed_names_decide_the_terrain_set_through_the_real_handler() {
        use ferroan_client::TerrainTextureMessage;
        use ferroan_region::region_info_write::{RegionWriteJob, TerrainWriteJob};
        use ferroan_scene::TerrainWrite;

        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let caps = CapsRegistry::new(&base).unwrap();
        let serving_caps = caps.clone();
        let serving =
            tokio::spawn(
                async move { axum::serve(listener, serving_caps.router()).await.unwrap() },
            );
        let http = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(10))
            .build()
            .unwrap();

        // One viewer per seed: the material cap alone, and the terrain cap.
        // Each viewer issues from a gate whose estate owner it is.
        let material = Uuid::from_u128(6211);
        let tpbr_viewer = Uuid::from_u128(6212);
        for (viewer, names) in [
            (material, ["EventQueueGet", "ModifyMaterialParams"]),
            (tpbr_viewer, ["EventQueueGet", "VETPBR"]),
        ] {
            let path = format!("/CAPS/{}0000/", viewer.as_simple());
            caps.register_agent(&path, viewer).unwrap();
            let mut array = ferroan_llsd::Llsd::new_array();
            for name in names {
                array.push(name);
            }
            let answer = http
                .post(format!("{base}{path}"))
                .header("content-type", "application/llsd+xml")
                .body(ferroan_llsd::to_xml(&array))
                .send()
                .await
                .unwrap();
            assert_eq!(answer.status().as_u16(), 200, "the seed of {viewer}");
        }

        let texture = Uuid::from_u128(0x6210);
        let textures = vec![TerrainTextureMessage { corner: 0, texture }];
        for (viewer, want_pbr) in [(material, false), (tpbr_viewer, true)] {
            assert_eq!(
                supports_terrain_pbr(&caps, viewer),
                want_pbr,
                "the seed names decide the terrain flag: {viewer}"
            );
            let gate = estate_gate(viewer);
            let (jobs, mut inbox) = mpsc::channel(4);
            let answer = set_terrain_textures(jobs, gate, &caps, viewer, textures.clone());
            assert!(matches!(
                answer,
                SceneAnswer::Ready(Ok(SceneReply::Applied))
            ));
            let Ok(RegionWriteJob::Terrain(TerrainWriteJob { writes })) = inbox.try_recv() else {
                panic!("the {viewer} write queued");
            };
            assert_eq!(
                writes,
                vec![TerrainWrite::Texture {
                    corner: 0,
                    texture,
                    pbr: want_pbr,
                }],
                "the seed names decide the set the write carries: {viewer}"
            );
        }

        // The resend's receiving viewer picks the set the same way (972-994),
        // and the live terrain rides it rather than the config's startup
        // snapshot.
        let mut config = HandshakeConfig::for_region(Uuid::from_u128(1));
        config.estate_owner = material;
        config.terrain_textures = [Uuid::from_u128(0xaa); 4];
        config.terrain_pbr = [Uuid::from_u128(0xbb); 4];
        let terrain = ferroan_scene::TerrainSettings {
            textures: [Uuid::from_u128(0x11); 4],
            pbr: [Uuid::from_u128(0x22); 4],
            start_heights: [1.0; 4],
            height_ranges: [2.0; 4],
        };
        for (viewer, want) in [(material, 0x11u128), (tpbr_viewer, 0x22u128)] {
            let packet = terrain_handshake_for(&config, &caps, viewer, &terrain);
            assert_eq!(
                packet.region_info.terrain_detail0,
                Uuid::from_u128(want),
                "the resend of {viewer} carries the set the seed names picked"
            );
        }
        serving.abort();
    }

    /// The (260) write's production routing: a `setregioninfo` packet on an
    /// admitted circuit reaches the write queue through the login-scene
    /// closure `dispatch_circuits` installs, and a stranger's packet reaches
    /// the same closure and queues nothing behind the gate. The helper test
    /// above calls `set_region_info_write` directly, and the client's
    /// `estate_owner_message_set_region_info_posts_converted_arguments` posts
    /// the converted call into a recording scene, so neither covers the arm
    /// that joins them: deleting that arm would leave both green while
    /// production fell through to `scene_call`'s refusal and stored nothing.
    ///
    /// The nine parameters are the helper test's message read backwards, and
    /// every step of the pair is pinned: the bool words by the fixture's
    /// `param260 bool` rows, the two decimal runs by its `convert260` rows,
    /// the conversion by the client's own test, and the write by the pin's
    /// handler (`EstateManagementModule.cs` 543-563) at the capacity the
    /// configuration's default gives (100, `RegionInfo.cs` 698).
    #[tokio::test]
    async fn a_260_setregioninfo_packet_queues_through_the_dispatch_closure() {
        use ferroan_protocol::msgs::{EstateOwnerMessage, estate_owner_message::ParamList};
        use ferroan_region::region_info_write::WriteStage;

        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let mut harness = Harness::with_scene(
            false,
            false,
            false,
            None,
            Duration::from_secs(120),
            Some(frame),
            GodAccount::plain(),
        )
        .await;
        let owner = harness.admit(false, false).await;
        let socket = open(&harness, owner).await;
        movement(&socket, owner, 2).await;
        wait_arrival(&socket).await;

        let mut message = EstateOwnerMessage::default();
        message.method_data.method = b"setregioninfo".to_vec();
        for parameter in ["1", "0", "0", "1", "60", "1.25", "20", "0", "1"] {
            message.param_list.push(ParamList {
                parameter: parameter.as_bytes().to_vec(),
            });
        }
        message.agent_data.agent_id = owner.agent_id;
        message.agent_data.session_id = owner.session_id;
        send(&socket, &message, 3).await;

        let ferroan_region::region_info_write::RegionWriteJob::Info(job) =
            tokio::time::timeout(Duration::from_secs(10), harness.region_inbox.recv())
                .await
                .expect("the routed write arrives on the queue")
                .expect("the harness holds the receiver open")
        else {
            panic!("the (260) write queued a region-info job, not a terrain one");
        };
        assert_eq!(job.stage, WriteStage::Full);
        assert!(job.reply.is_none(), "the (260) path has no answer channel");
        assert_eq!(
            job.write,
            ferroan_scene::RegionInfoWrite {
                block_terraform: Some(true),
                block_fly: Some(false),
                allow_damage: Some(false),
                allow_land_resell: Some(true),
                restrict_pushing: Some(false),
                allow_land_join_divide: Some(true),
                block_show_in_search: None,
                agent_limit: Some(60),
                object_bonus: Some(1.25),
                maturity: Some(1),
            }
        );

        // The same closure for an agent the gate refuses: the packet posts,
        // the helper returns its silent Applied, and nothing reaches the
        // queue. The window is the same path the write above took, so a
        // misrouted job would arrive well inside it.
        let stranger = harness.admit_other().await;
        let other = open(&harness, stranger).await;
        movement(&other, stranger, 2).await;
        wait_arrival(&other).await;
        message.agent_data.agent_id = stranger.agent_id;
        message.agent_data.session_id = stranger.session_id;
        send(&other, &message, 3).await;
        assert!(
            tokio::time::timeout(Duration::from_secs(3), harness.region_inbox.recv())
                .await
                .is_err(),
            "a refused agent queues nothing"
        );
        harness.finish().await.unwrap();
    }

    /// Seat a viewer in `harness` and hand back its circuit identity and the
    /// socket the region serves it on, arrived: the login this repository's own
    /// admission fixture writes, the circuit code opened over UDP, and the
    /// movement that completes the arrival.
    async fn seated_viewer(harness: &Harness) -> (CircuitExpect, tokio::net::UdpSocket) {
        let expect = harness.admit(false, false).await;
        let socket = open(harness, expect).await;
        movement(&socket, expect, 2).await;
        wait_arrival(&socket).await;
        (expect, socket)
    }

    /// One `SessionGroupStart` for `group`, the packet a viewer's ChatterBox
    /// sends to open a session. `MessageBlock.ID` carries the group and
    /// `ToAgentID` the same: the pin builds `im.imSessionID` from the former
    /// (`LLClientView.cs` 9142) and the module reads it as the group at
    /// 659-682, and the recipient of a session's start is the group and not an
    /// avatar. The packet needs its own sequence — a reliable packet whose
    /// sequence the circuit has already noted is dropped as a resend (2149) —
    /// and its own agent id, which `valid_packet_ids` matches against this
    /// circuit before the dialog switch reads it (6053-6066).
    async fn send_group_start(
        socket: &tokio::net::UdpSocket,
        expect: CircuitExpect,
        group: Uuid,
        sequence: u32,
    ) {
        let mut packet = ferroan_protocol::msgs::ImprovedInstantMessage::default();
        packet.agent_data.agent_id = expect.agent_id;
        packet.agent_data.session_id = expect.session_id;
        packet.message_block.to_agent_id = group;
        packet.message_block.id = group;
        packet.message_block.region_id = expect.region_id;
        packet.message_block.dialog = ferroan_client::DIALOG_SESSION_GROUP_START;
        packet.message_block.from_agent_name = b"Viewer\0Resident\0\0".to_vec();
        packet.message_block.message = b"hello\0".to_vec();
        send(socket, &packet, sequence).await;
    }

    /// The agent's caps queue, polled until it holds `want` elements. The
    /// module's work runs on the task the post spawned, because the circuit
    /// posts fire-and-forget and drops the answer, so nothing hands the test the
    /// moment the elements land. The timeout is the assertion's failure message.
    async fn queued_elements(harness: &Harness, agent: Uuid, want: usize) -> Vec<Vec<u8>> {
        tokio::time::timeout(Duration::from_secs(30), async {
            loop {
                let events = harness
                    .state
                    .caps()
                    .queued_events(agent)
                    .expect("the seated agent's queue reads");
                if events.len() >= want {
                    return events;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("the module queued its elements")
    }

    /// Q753 end to end over the region harness: a seated viewer's
    /// `SessionGroupStart` rides UDP into the region's circuit, the circuit's
    /// dialog switch posts it as one `SceneCall::GroupChat`, and
    /// `dispatch_circuits`'s login-scene closure hands it to the module, which
    /// answers with the two elements 672 and 679 enqueue and with nothing on the
    /// wire.
    ///
    /// This is the witness for that arm, and no other test in the row was: the
    /// client's test drives the same decode against a scene that only records the
    /// post, and the module's tests call `on_instant_message` directly, so
    /// nothing in the row crossed the closure. `scene_call.rs` answers `Applied`
    /// for any group chat that reaches the frame, which is what left deleting the
    /// arm invisible to every one of them while the row's headline behaviour —
    /// the two elements a start queues — went unwitnessed end to end.
    ///
    /// The second region is the same seed, the same seat — a member of East
    /// holding the chat power on it — the same packet and the same recipe with
    /// the one key the gate reads left out. Its connector is open and its queue
    /// readable, so its empty queue is a queue that could have been written and
    /// the difference between the two is the gate; it is read only after the
    /// first region's queue filled, so its window is the fill's own and not an
    /// assumption.
    #[tokio::test]
    async fn a_group_chat_session_start_reaches_the_module_over_the_wire() {
        // East, the group `fixtures/group-memberships/seed.sql` stores, and the
        // one seat holds `JoinChat` in once `HARNESS_SEAT_ROLE` is applied.
        let east = Uuid::from_u128(0x0a);
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let scratch = ferroan_testkit::TempDir::new("ferroan-q753-wire");
        let (groups_db, user_db) = seeded_store(&scratch, true).await;
        let mut on =
            Harness::with_group_chat(Some(Arc::clone(&frame)), &groups_db, &user_db, true).await;
        let mut off = Harness::with_group_chat(Some(frame), &groups_db, &user_db, false).await;
        assert!(
            on.groups.registered(),
            "the gate-on region's connector did not open"
        );
        assert!(
            off.groups.registered(),
            "the gate-off region's connector did not open, so its empty queue would prove nothing"
        );

        let (viewer, socket) = seated_viewer(&on).await;
        let (outsider, other) = seated_viewer(&off).await;
        send_group_start(&socket, viewer, east, 3).await;
        send_group_start(&other, outsider, east, 3).await;

        let stored = queued_elements(&on, viewer.agent_id, 2).await;
        assert_eq!(stored.len(), 2, "672 then 679 queue two elements");
        let reply = std::str::from_utf8(&stored[0]).expect("the queue stores UTF-8");
        let list = std::str::from_utf8(&stored[1]).expect("the queue stores UTF-8");
        // 672's reply first, then 679's list, in the order the queue stored
        // them. The bytes are the pin's own record and
        // `the_driven_start_stores_the_bytes_the_pin_enqueued` compares them;
        // what is new here is that they came through the circuit and the
        // closure, and that the closure's module read the group from the
        // connector rather than being handed one.
        assert!(
            reply
                .starts_with("<map><key>message</key><string>ChatterBoxSessionStartReply</string>"),
            "672 did not store the start reply first: {reply}"
        );
        assert!(
            list.starts_with(
                "<map><key>message</key><string>ChatterBoxSessionAgentListUpdates</string>"
            ),
            "679 did not store the agent list second: {list}"
        );
        // The name 666's lookup answered, read off the connector the closure ran
        // and not typed here: a region that posted the call and read no group
        // would answer `Refused` at 666-668 and queue nothing at all.
        let name = on
            .groups
            .group_record(Uuid::nil(), east, None)
            .await
            .expect("the lookup answers")
            .expect("the seed stores East")
            .group_name;
        assert!(
            reply.contains(&format!("<key>session_name</key><string>{name}</string>")),
            "the reply does not carry the name the connector answered: {reply}"
        );

        assert!(
            off.state.caps().present(outsider.agent_id),
            "the gate-off region's seat is not registered, so its empty queue proves nothing"
        );
        let nothing = off
            .state
            .caps()
            .queued_events(outsider.agent_id)
            .expect("the queue reads");
        assert!(
            nothing.is_empty(),
            "the gate-off region queued {} element(s) for the same dialog",
            nothing.len()
        );

        on.finish().await.unwrap();
        off.finish().await.unwrap();
        // Both connectors' pools are closed by their `finish`, so the folder
        // goes: docs/TESTING.md asks a test that opens a temporary database to
        // leave no handle behind, and on Windows an open one makes the removal a
        // sharing violation.
        drop(on);
        drop(off);
        scratch.assert_removed();
    }

    /// Wait until every place in `posts` is free again, so the tasks the posts
    /// started have ended and the databases they read are idle. The timeout is
    /// the assertion's failure message, as [`queued_elements`]'s is.
    async fn places_returned(posts: &Arc<Semaphore>, want: usize) {
        tokio::time::timeout(Duration::from_secs(30), async {
            while posts.available_permits() < want {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("the tasks gave their places back");
    }

    /// A `SessionGroupStart` for `group` from `by`, in the shape the circuit's
    /// dialog switch builds from the viewer's packet.
    fn group_start_packet(by: Uuid, group: Uuid) -> GroupChatPacket {
        GroupChatPacket {
            // Fully qualified: only this test module reads the constant, and a
            // crate-root `use` for it is dead in the non-test build of the
            // binary, which `-D warnings` refuses.
            dialog: ferroan_client::DIALOG_SESSION_GROUP_START,
            from_agent: by,
            to_agent: by,
            session: group,
        }
    }

    /// The bound on the places a region holds for session packets in flight
    /// (Q753), read at the function the login-scene closure's arm calls:
    /// [`MAX_GROUP_CHAT_POSTS`] packets are posted in a row, each answers as
    /// applied, and the next is refused with its own readout — so both the bound
    /// and the report have a witness and neither is only a comment. The permit
    /// bound with `let _` instead of a name, which releases its place at the end
    /// of the statement and so spends the place on every packet, is witnessed by
    /// the poll in the middle: the places are spent before it and still spent
    /// after it, because the tasks it starts are parked on their first lookup
    /// and not finished.
    ///
    /// Not over the wire, and the difference is the point. The circuit awaits
    /// between datagrams, a spawned task is polled inside that window and gives
    /// its place back inside it, so which packet would be the one past the bound
    /// is the scheduler's answer and not the bound's. This runtime is
    /// single-threaded for the same reason, and the posts below carry no await
    /// between them, so the tasks they start cannot have run.
    #[tokio::test(flavor = "current_thread")]
    async fn a_group_chat_packet_past_the_bound_is_refused_and_reports_it() {
        let east = Uuid::from_u128(0x0a);
        let seat = Uuid::from_u128(1);
        let scratch = ferroan_testkit::TempDir::new("ferroan-q753-bound");
        let groups = seeded_groups(&scratch).await;
        assert!(
            groups.registered(),
            "the local connector did not open, so the gate would answer off"
        );
        let caps = CapsRegistry::new("http://127.0.0.1:9").expect("the registry builds");
        caps.register_agent(&format!("/CAPS/{seat}-0000/"), seat)
            .expect("the agent registers");
        let group_chat = ferroan_region::group_chat::GroupChat::new(
            ferroan_region::group_chat::Gate::from_config(
                &Config::parse(&format!(
                    "[Groups]\nEnabled = true\nMessagingModule = {}\n",
                    ferroan_region::group_chat::MESSAGING_MODULE
                ))
                .expect("the gate config parses"),
            )
            .expect("the gate reads"),
            groups.clone(),
            caps,
        );
        assert!(
            group_chat.active(),
            "the gate is on and the connector is open, so the bound is what answers"
        );

        let posts = Arc::new(Semaphore::new(MAX_GROUP_CHAT_POSTS));
        // The guard is held only across synchronous statements, as its own note
        // requires, so every await in this test sits outside it.
        let (refused, spent) = {
            let _serial = lock_diag_serial();
            let before = limit_hits(ferroan_diag::REGION_GROUP_CHAT_POSTS, "drop");
            for _ in 0..MAX_GROUP_CHAT_POSTS {
                let answer =
                    group_chat_post(&group_chat, &posts, seat, group_start_packet(seat, east));
                assert!(
                    matches!(answer, SceneAnswer::Ready(Ok(SceneReply::Applied))),
                    "a packet inside the bound answers as applied"
                );
            }
            let answer = group_chat_post(&group_chat, &posts, seat, group_start_packet(seat, east));
            assert!(
                matches!(answer, SceneAnswer::Ready(Ok(SceneReply::Applied))),
                "the packet past the bound answers as applied, as the circuit's own drop does"
            );
            (
                limit_hits(ferroan_diag::REGION_GROUP_CHAT_POSTS, "drop") - before,
                posts.available_permits(),
            )
        };
        assert_eq!(
            refused,
            1,
            "exactly one packet of the {} was refused, so each of the first {} took a place",
            MAX_GROUP_CHAT_POSTS + 1,
            MAX_GROUP_CHAT_POSTS
        );
        assert_eq!(
            spent, 0,
            "every place is spent, so the refusal is the bound's and not a task's"
        );

        // The eight tasks have not run yet, because nothing has awaited. Poll
        // them once — on this test's single-threaded runtime that is all the
        // scheduler does before returning here — and the places are still spent:
        // each task is now parked inside the group record lookup its first
        // statement makes, and a permit released at the end of a statement
        // instead of held for the task's life would have given its place back in
        // this window. This is the half of the bound a post count cannot show,
        // and it is only deterministic because the runtime has one thread.
        tokio::task::yield_now().await;
        assert_eq!(
            posts.available_permits(),
            0,
            "the tasks hold their places while they run, so the bound counts packets in flight"
        );

        places_returned(&posts, MAX_GROUP_CHAT_POSTS).await;
        {
            let _serial = lock_diag_serial();
            let before = limit_hits(ferroan_diag::REGION_GROUP_CHAT_POSTS, "drop");
            let answer = group_chat_post(&group_chat, &posts, seat, group_start_packet(seat, east));
            assert!(
                matches!(answer, SceneAnswer::Ready(Ok(SceneReply::Applied))),
                "a packet after the tasks ended answers as applied"
            );
            assert_eq!(
                limit_hits(ferroan_diag::REGION_GROUP_CHAT_POSTS, "drop"),
                before,
                "a packet posted after the tasks ended finds a place and is not refused"
            );
        }
        places_returned(&posts, MAX_GROUP_CHAT_POSTS).await;

        groups.close().await;
        drop(group_chat);
        drop(groups);
        scratch.assert_removed();
    }

    /// The real offline-IM service on a temporary copy of the fixture schema,
    /// as `hg_arrival.rs`'s own tests run it: the harness points the region's
    /// `[Messaging] OfflineMessageURL` at its address, so the arrival wiring's
    /// fetch is the served endpoint's read-then-delete, not a stub.
    struct OfflineService {
        database: std::path::PathBuf,
        addr: SocketAddr,
        server: Option<tokio::task::JoinHandle<()>>,
        /// The service's pool drain handle, kept outside the spawned task so
        /// the passing path closes every connection before the folder goes.
        closer: Option<ferroan_db::PoolCloser>,
        /// Ends the serve task's graceful shutdown; the task completes on it.
        shutdown: Option<tokio::sync::oneshot::Sender<()>>,
        /// Declared last, so the panic path's field drops remove the folder
        /// after everything else. `stop` takes it once the pool is drained.
        dir: Option<ferroan_testkit::TempDir>,
    }

    impl Drop for OfflineService {
        /// The panic path: cancel the task without a drain. The passing path
        /// goes through `stop`, which joins the task and closes the pool
        /// before the folder is removed and asserted gone.
        fn drop(&mut self) {
            if let Some(server) = &self.server {
                server.abort();
            }
        }
    }

    impl OfflineService {
        /// The passing path's teardown, the contract `ferroan-testkit` names:
        /// stop the service and join it, drain its pool with a real await,
        /// then remove the folder and fail when it is still there. On Windows
        /// an open handle makes removal a sharing violation, so the drain is
        /// what lets the guard remove the folder there.
        async fn stop(&mut self) {
            if let Some(shutdown) = self.shutdown.take() {
                let _ = shutdown.send(());
            }
            if let Some(server) = self.server.take() {
                let _ = server.await;
            }
            self.closer
                .take()
                .expect("stop drains the service's pool once")
                .close()
                .await;
            if let Some(dir) = self.dir.take() {
                dir.assert_removed();
            }
        }
    }

    async fn offline_service() -> OfflineService {
        let dir = ferroan_testkit::TempDir::new("ferroan-q756-offline");
        let database = dir.path().join("IM_Store.db");
        std::fs::copy(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/db/sqlite/IM_Store.db"),
            &database,
        )
        .expect("the schema fixture");
        let service = Config::parse(&format!(
            "[DatabaseService]\nStorageProvider = OpenSim.Data.SQLite.dll\nConnectionString = Data Source={};Version=3\n",
            database.display()
        ))
        .expect("the service ini");
        let http = ferroan_services::offlineim::OfflineImHttp::open(&service)
            .await
            .expect("the service");
        let closer = http.closer();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (shutdown, stopped) = tokio::sync::oneshot::channel();
        let server = tokio::spawn(async move {
            axum::serve(listener, http.into_router())
                .with_graceful_shutdown(async move {
                    let _ = stopped.await;
                })
                .await
                .unwrap()
        });
        OfflineService {
            database,
            addr,
            server: Some(server),
            closer: Some(closer),
            shutdown: Some(shutdown),
            dir: Some(dir),
        }
    }

    /// One stored message through the service's own `STORE` method, addressed
    /// to `to` — the principal the fetch's `PrincipalID` names.
    async fn seed_message(service: &OfflineService, to: Uuid, from: u128, message: &str) {
        let mut fields = FieldMap::new();
        fields.insert("METHOD".to_string(), Field::Str("STORE".to_string()));
        fields.insert("ToAgentID".to_string(), Field::Str(to.to_string()));
        fields.insert(
            "FromAgentID".to_string(),
            Field::Str(Uuid::from_u128(from).to_string()),
        );
        fields.insert(
            "FromAgentName".to_string(),
            Field::Str("Sender Resident".to_string()),
        );
        fields.insert("Message".to_string(), Field::Str(message.to_string()));
        let reply = ferroan_http::post_form(&format!("http://{}/offlineim", service.addr), &fields)
            .await
            .expect("the store");
        assert_eq!(
            reply.get("RESULT"),
            Some(&Field::Str("True".to_string())),
            "the store answered {reply:?}"
        );
    }

    /// The rows the store holds for `principal`, read over a second connection
    /// so the read cannot consume them.
    async fn stored_message_count(service: &OfflineService, principal: Uuid) -> i64 {
        let pool = ferroan_db::open_sqlite_file(&service.database, &["IM_Store"])
            .await
            .expect("the probe pool");
        let (count,) =
            sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM im_offline WHERE PrincipalID = ?")
                .bind(principal.to_string())
                .fetch_one(pool.sqlite().expect("the sqlite pool"))
                .await
                .expect("the count");
        pool.close().await;
        count
    }

    /// A `MakeWriter` collecting everything the subscriber formats, as
    /// `terrain_save.rs`'s capture harness does, so the wiring's hold-back is
    /// an observed fact and not a window that expired. The subscriber is this
    /// thread's default, set before the region starts: the test's runtime is
    /// current-thread, so the region's dispatch and its per-circuit tasks are
    /// polled on this thread and their events reach it. A global install would
    /// be process-wide state shared with every other test in this binary, and
    /// one subscriber per process is all there is.
    ///
    /// Every subscriber built from this harness raises its maximum level to
    /// DEBUG: `tracing_subscriber::fmt()`'s own default is INFO
    /// (`Subscriber::DEFAULT_MAX_LEVEL`, tracing-subscriber 0.3.23
    /// `src/fmt/mod.rs` 349), and every line these two tests wait for is a
    /// `debug!`, so the default filters the wiring's readout out and the wait
    /// expires on a region that ran the arm — a capture that cannot see its own
    /// needle reads exactly like a wiring that never fired. `terrain_save.rs`'s
    /// harness needs no such line because what it waits for is an `error!`.
    #[derive(Clone, Default)]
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

    /// Wait, bounded, for `needle` in everything the subscriber has formatted,
    /// so the assertion after it cannot pass on a region whose movement arm
    /// never ran: the firing is observed, and the row count that follows is the
    /// wiring's doing rather than an arm that stayed idle.
    async fn wait_for_log_line(lines: &CapturedLines, needle: &str) -> String {
        let start = tokio::time::Instant::now();
        loop {
            let out = captured_text(lines);
            if out.contains(needle) {
                return out;
            }
            if start.elapsed() > Duration::from_secs(20) {
                panic!("the line {needle:?} never appeared within 20 s; captured:\n{out}");
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    /// Everything the subscriber has formatted so far, for an assertion whose
    /// failure has to say which leg stopped rather than that it did.
    fn captured_text(lines: &CapturedLines) -> String {
        String::from_utf8(
            lines
                .0
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .clone(),
        )
        .expect("the subscriber formats UTF-8")
    }

    /// The captured lines that mention any of `needles`, so a failure's text is
    /// the wiring's readout and not the region's whole debug output.
    fn captured_about(lines: &CapturedLines, needles: &[&str]) -> String {
        captured_text(lines)
            .lines()
            .filter(|line| needles.iter().any(|needle| line.contains(needle)))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The row's close on the real path, at the step the independent review of
    /// 15 December 2026 marked FIX 1: an HG visitor's `CompleteAgentMovement`
    /// packet raises the circuit's movement event — the pin's
    /// `OnCompleteMovementToRegion` scope, `LLClientView.cs` 9456–9463 — the
    /// region's select arm runs the arrival wiring against the scene frame, the
    /// wiring's gates open on the `ViaHGLogin` bit with both modules set, and
    /// the fetch is held back rather than run, because the service's
    /// read-then-delete (`OfflineIMService.cs` 107–117) would destroy the
    /// visitor's only copy of a forward that reaches no one. The visitor's two
    /// rows are therefore still there when the wiring's own hold-back line has
    /// been observed, and the direct `GET` at the end is the control that the
    /// service in this test does delete: two rows left behind are the
    /// hold-back's doing and not an inert store. A wiring that fetched would
    /// drain them and fail at the count.
    ///
    /// The seat the wiring reads is the one the serve setup posted through
    /// `attach_chat`; the frame answers requests in order, so a query behind
    /// that post sees the seat.
    #[tokio::test]
    async fn a_completed_hg_movement_leaves_the_stored_messages() {
        let lines = CapturedLines::default();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(lines.clone())
            .with_max_level(tracing_subscriber::filter::LevelFilter::DEBUG)
            .finish();
        // This thread's default, set before the region starts; the
        // current-thread runtime polls the region's tasks here.
        let _guard = ferroan_testkit::log_capture::set_default(subscriber);
        let mut service = offline_service().await;
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let mut harness =
            Harness::with_hg_arrival(Some(Arc::clone(&frame)), format!("http://{}", service.addr))
                .await;
        let visitor = harness.admit_hypergrid().await;
        seed_message(&service, visitor.agent_id, 0xF1, "first").await;
        seed_message(&service, visitor.agent_id, 0xF2, "second").await;
        let socket = open(&harness, visitor).await;
        movement(&socket, visitor, 2).await;
        wait_arrival(&socket).await;
        wait_for_log_line(
            &lines,
            &format!("the Hypergrid arrival for {}", visitor.agent_id),
        )
        .await;
        assert_eq!(
            stored_message_count(&service, visitor.agent_id).await,
            2,
            "the arrival consumed the visitor's stored messages"
        );
        // The control: the same service, asked directly, answers the set and
        // deletes it, so the count above is the wiring's hold-back and not a
        // store that never removes a row.
        let mut fields = FieldMap::new();
        fields.insert("METHOD".to_string(), Field::Str("GET".to_string()));
        fields.insert(
            "PrincipalID".to_string(),
            Field::Str(visitor.agent_id.to_string()),
        );
        let reply = ferroan_http::post_form(&format!("http://{}/offlineim", service.addr), &fields)
            .await
            .expect("the get");
        assert!(
            matches!(reply.get("RESULT"), Some(Field::Map(_))),
            "the direct get did not answer a set: {reply:?}"
        );
        assert_eq!(
            stored_message_count(&service, visitor.agent_id).await,
            0,
            "the direct get left the rows the pin's delete removes"
        );
        harness.finish().await.unwrap();
        service.stop().await;
    }

    /// The same packet on a plain arrival: the event fires — the circuit arms
    /// the listener per circuit, not per login — and the wiring's gate closes
    /// at the pin's bit test (`Constants.cs` 152,
    /// `GroupsServiceHGConnectorModule.cs` 171–172), so the fetch never runs
    /// and the stored set stays in place for a later HG arrival.
    ///
    /// The proof is the movement arm's own line for a stopped firing, which
    /// names the branch: the packet reached the wiring and the gate closed on
    /// the bit. A row count alone would not do it — under the hold-back every
    /// gate configuration leaves the rows where they are, which is why
    /// `hg_arrival.rs`'s closed-gate test asserts the outcome per branch and
    /// why this one waits for the branch instead of for a window to expire.
    #[tokio::test]
    async fn a_completed_movement_without_the_hg_bit_consumes_nothing() {
        let lines = CapturedLines::default();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(lines.clone())
            .with_max_level(tracing_subscriber::filter::LevelFilter::DEBUG)
            .finish();
        // This thread's default, set before the region starts; the
        // current-thread runtime polls the region's tasks here.
        let _guard = ferroan_testkit::log_capture::set_default(subscriber);
        let mut service = offline_service().await;
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let mut harness =
            Harness::with_hg_arrival(Some(Arc::clone(&frame)), format!("http://{}", service.addr))
                .await;
        let visitor = harness.admit(false, false).await;
        seed_message(&service, visitor.agent_id, 0xF1, "first").await;
        seed_message(&service, visitor.agent_id, 0xF2, "second").await;
        let socket = open(&harness, visitor).await;
        movement(&socket, visitor, 2).await;
        wait_arrival(&socket).await;
        wait_for_log_line(
            &lines,
            &format!(
                "the Hypergrid arrival ran no handler for {}: GateClosed",
                visitor.agent_id
            ),
        )
        .await;
        assert_eq!(stored_message_count(&service, visitor.agent_id).await, 2);
        harness.finish().await.unwrap();
        service.stop().await;
    }

    /// The two (260) terrain methods' production routing (Q621): a
    /// `texturedetail` and a `textureheights` packet on an admitted circuit
    /// reach the write queue through the login-scene closure
    /// `dispatch_circuits` installs, and a stranger's reaches the same closure
    /// and queues nothing behind the gate. The helper test above calls the two
    /// helpers directly and the client's own test posts the converted call into
    /// a recording scene, so neither covers the arms that join them: deleting
    /// either would leave both green while production fell through to
    /// `scene_call`'s refusal, which stores nothing and resends no handshake.
    ///
    /// The blocks are the shapes the pin's own walk leaves behind: corner 9
    /// converts and the estate module refuses it later (656-657, 676-677), and
    /// a doubled space makes three fields, which 11063 and 11081 skip.
    #[tokio::test]
    async fn a_260_terrain_packet_queues_through_the_dispatch_closure() {
        use ferroan_protocol::msgs::{EstateOwnerMessage, estate_owner_message::ParamList};
        use ferroan_region::region_info_write::{RegionWriteJob, TerrainWriteJob};
        use ferroan_scene::TerrainWrite;

        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let mut harness = Harness::with_scene(
            false,
            false,
            false,
            None,
            Duration::from_secs(120),
            Some(frame),
            GodAccount::plain(),
        )
        .await;
        let owner = harness.admit(false, false).await;
        let socket = open(&harness, owner).await;
        movement(&socket, owner, 2).await;
        wait_arrival(&socket).await;

        let packet = |method: &[u8], parameters: &[&str]| {
            let mut message = EstateOwnerMessage::default();
            message.method_data.method = method.to_vec();
            for parameter in parameters {
                message.param_list.push(ParamList {
                    parameter: parameter.as_bytes().to_vec(),
                });
            }
            message.agent_data.agent_id = owner.agent_id;
            message.agent_data.session_id = owner.session_id;
            message
        };
        let message = packet(
            b"texturedetail",
            &[
                "0 b8d3965aad78bf43699bbff8eca6c975",
                "9 b8d3965aad78bf43699bbff8eca6c976",
                "2  b8d3965aad78bf43699bbff8eca6c977",
            ],
        );
        send(&socket, &message, 3).await;
        let RegionWriteJob::Terrain(TerrainWriteJob { writes }) =
            tokio::time::timeout(Duration::from_secs(10), harness.region_inbox.recv())
                .await
                .expect("the routed write arrives on the queue")
                .expect("the harness holds the receiver open")
        else {
            panic!("a terrain packet queued a terrain job");
        };
        assert_eq!(
            writes,
            vec![
                TerrainWrite::Texture {
                    corner: 0,
                    texture: Uuid::parse_str("b8d3965a-ad78-bf43-699b-bff8eca6c975").unwrap(),
                    pbr: false,
                },
                TerrainWrite::Texture {
                    corner: 9,
                    texture: Uuid::parse_str("b8d3965a-ad78-bf43-699b-bff8eca6c976").unwrap(),
                    pbr: false,
                },
            ],
            "the doubled-space block is three fields and the pin skips it \
             (11063); corner 9 converts here and the estate module refuses it"
        );

        let message = packet(
            b"textureheights",
            &["1 11.5 61.25", "1 2", "3 -250 9000000"],
        );
        // A sequence the circuit has not seen: `open` used 1, the movement 2
        // and the texture packet above 3, and a repeat of 3 is a duplicate the
        // circuit does not act on twice.
        send(&socket, &message, 4).await;
        let RegionWriteJob::Terrain(TerrainWriteJob { writes }) =
            tokio::time::timeout(Duration::from_secs(10), harness.region_inbox.recv())
                .await
                .expect("the routed write arrives on the queue")
                .expect("the harness holds the receiver open")
        else {
            panic!("a heights packet queued a terrain job");
        };
        assert_eq!(
            writes,
            vec![
                TerrainWrite::Heights {
                    corner: 1,
                    low: 11.5,
                    high: 61.25,
                },
                TerrainWrite::Heights {
                    corner: 3,
                    low: -250.0,
                    high: 9_000_000.0,
                },
            ],
            "the two-field block is skipped (11081), and the clamp is the \
             elevation property's, which the write applies"
        );

        // The same closure for an agent the gate refuses: the packet posts,
        // the helper returns its silent Applied, and nothing reaches the queue.
        // The window is the same path the writes above took, so a misrouted job
        // would arrive well inside it.
        let stranger = harness.admit_other().await;
        let other = open(&harness, stranger).await;
        movement(&other, stranger, 2).await;
        wait_arrival(&other).await;
        let mut refused = packet(b"texturedetail", &["0 b8d3965aad78bf43699bbff8eca6c975"]);
        refused.agent_data.agent_id = stranger.agent_id;
        refused.agent_data.session_id = stranger.session_id;
        send(&other, &refused, 3).await;
        assert!(
            tokio::time::timeout(Duration::from_secs(3), harness.region_inbox.recv())
                .await
                .is_err(),
            "a refused agent queues nothing"
        );
        harness.finish().await.unwrap();
    }

    /// Q622's production routing: a `setregionterrain` packet on an admitted
    /// circuit reaches the write queue through the login-scene closure
    /// `dispatch_circuits` installs, and neither a packet whose length is not
    /// nine nor a stranger's reaches it. The client's own test posts the
    /// converted call into a recording scene and the region's worker test
    /// queues a job directly, so neither covers the arms that join them:
    /// deleting the circuit's arm, the closure's arm or the gate would leave
    /// both green while production fell through to `scene_call`'s refusal,
    /// which stores nothing and fans out to nobody.
    ///
    /// The parameters are the shapes the pin's own conversions leave behind:
    /// a water height past the panel's 100 m, which 730 clamps, and two stored
    /// limits outside the method's ranges, which only the worker can clamp.
    #[tokio::test]
    async fn a_260_water_packet_queues_through_the_dispatch_closure() {
        use ferroan_protocol::msgs::{EstateOwnerMessage, estate_owner_message::ParamList};
        use ferroan_region::region_info_write::RegionWriteJob;
        use ferroan_scene::WaterWrite;

        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let mut harness = Harness::with_scene(
            false,
            false,
            false,
            None,
            Duration::from_secs(120),
            Some(frame),
            GodAccount::plain(),
        )
        .await;
        let owner = harness.admit(false, false).await;
        let socket = open(&harness, owner).await;
        movement(&socket, owner, 2).await;
        wait_arrival(&socket).await;

        let mut message = EstateOwnerMessage::default();
        message.method_data.method = b"setregionterrain".to_vec();
        for parameter in [
            "250", "111.5", "-111.5", "true", "t", "7.5", "1", "yes", "19.25",
        ] {
            message.param_list.push(ParamList {
                parameter: parameter.as_bytes().to_vec(),
            });
        }
        message.agent_data.agent_id = owner.agent_id;
        message.agent_data.session_id = owner.session_id;
        send(&socket, &message, 3).await;
        let RegionWriteJob::Water(write) =
            tokio::time::timeout(Duration::from_secs(10), harness.region_inbox.recv())
                .await
                .expect("the routed write arrives on the queue")
                .expect("the harness holds the receiver open")
        else {
            panic!("a water packet queued a water job");
        };
        assert_eq!(
            write,
            WaterWrite {
                water_height: 250.0,
                terrain_raise_limit: 111.5,
                terrain_lower_limit: -111.5,
            },
            "the circuit converts and leaves the clamps to the method (730-732)"
        );

        // 11098-11101: a `ParamList` whose length is not nine logs and writes
        // nothing, and the same silence is a post that never happens. Eight is
        // the case that tells this method's exact nine apart from the
        // region-info path's "at least nine".
        let mut short = message.clone();
        short.param_list.pop();
        send(&socket, &short, 4).await;
        assert!(
            tokio::time::timeout(Duration::from_secs(3), harness.region_inbox.recv())
                .await
                .is_err(),
            "eight parameter blocks queue nothing"
        );

        // The same closure for an agent the gate refuses: 11096 runs before
        // the length check and the conversions, so the packet posts, the
        // helper returns its silent Applied and nothing reaches the queue.
        let stranger = harness.admit_other().await;
        let other = open(&harness, stranger).await;
        movement(&other, stranger, 2).await;
        wait_arrival(&other).await;
        let mut refused = message.clone();
        refused.agent_data.agent_id = stranger.agent_id;
        refused.agent_data.session_id = stranger.session_id;
        send(&other, &refused, 3).await;
        assert!(
            tokio::time::timeout(Duration::from_secs(3), harness.region_inbox.recv())
                .await
                .is_err(),
            "a refused agent queues nothing"
        );
        harness.finish().await.unwrap();
    }

    /// The next `AlertMessage` datagram on a socket: the decoded text plus
    /// the wire header the fixture records beside every alert line — the
    /// reliability and zero-code bits, the `AlertInfo` block count and the
    /// packet's own id. The loop reads and drops every other packet: an
    /// arrival's land packets and the throttle's retransmits share the
    /// socket with the alert.
    async fn recv_alert(socket: &tokio::net::UdpSocket) -> (String, bool, bool, usize, MsgId) {
        use ferroan_protocol::msgs::AlertMessage;
        tokio::time::timeout(Duration::from_secs(10), async {
            let mut bytes = [0; 4096];
            loop {
                let len = socket.recv(&mut bytes).await.unwrap();
                let packet = parse_packet(&bytes[..len]).unwrap();
                if packet.id == AlertMessage::ID {
                    let alert = packet.decode::<AlertMessage>().unwrap();
                    return (
                        ferroan_protocol::field_str(&alert.alert_data.message),
                        packet.reliable(),
                        packet.flags & ferroan_protocol::PacketFlags::ZEROCODED != 0,
                        alert.alert_info.len(),
                        packet.id,
                    );
                }
            }
        })
        .await
        .expect("the case answers with an alert")
    }

    /// The alert header the fixture's line for `case` records: the packet
    /// id, the reliability and zero-code bits and the `AlertInfo` block
    /// count, parsed off the line rather than substring-matched.
    fn fixture_alert_header(recording: &str, case: &str) -> (u16, bool, bool, usize) {
        let line = recording
            .lines()
            .find(|line| line.starts_with(&format!("case {case} ")))
            .unwrap_or_else(|| panic!("the fixture has no case {case}"));
        let field = |key: &str| {
            line.split_whitespace()
                .find_map(|word| word.strip_prefix(key))
                .unwrap_or_else(|| panic!("{case}: the line has no {key} field"))
        };
        (
            field("id=").parse().expect("the id parses"),
            field("reliable=") == "true",
            field("zerocoded=") == "true",
            field("info=").parse().expect("the count parses"),
        )
    }

    /// One received alert's header against the fixture's line for `case`:
    /// the reliability and zero-code bits, the `AlertInfo` count and the
    /// packet id the recording carries for that alert.
    fn assert_alert_header(recording: &str, case: &str, wire: (bool, bool, usize, MsgId)) {
        let (want_id, want_reliable, want_zerocoded, want_info) =
            fixture_alert_header(recording, case);
        let (reliable, zerocoded, info, id) = wire;
        assert_eq!(reliable, want_reliable, "{case}: the reliability bit");
        assert_eq!(zerocoded, want_zerocoded, "{case}: the zero-code bit");
        assert_eq!(info, want_info, "{case}: the AlertInfo count");
        assert_eq!(MsgId::Low(want_id), id, "{case}: the packet id");
    }

    /// Q740: the (260) `refreshmapvisibility` packet's whole path — the
    /// circuit posts the parameterless call, the dispatch closure's estate
    /// gate admits the owner, the frame runs the case's checks and the
    /// regeneration, and the client's first alert is `Terrain map generated`
    /// (LLClientView.cs 11314). The command's own second, inside the
    /// two-minute wait the success stored (11315), answers the wait text
    /// (11308) — the pin's static shared by every client in the process
    /// (11015-11016), and Ferroan's one frame runs every circuit's commands
    /// in turn.
    #[tokio::test]
    async fn a_260_refreshmapvisibility_packet_alerts_generated_then_the_wait() {
        use ferroan_protocol::msgs::EstateOwnerMessage;
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let mut harness = Harness::with_scene(
            false,
            false,
            false,
            None,
            Duration::from_secs(120),
            Some(Arc::clone(&frame)),
            GodAccount::plain(),
        )
        .await;
        let owner = harness.admit(false, false).await;
        let socket = open(&harness, owner).await;
        movement(&socket, owner, 2).await;
        wait_arrival(&socket).await;

        let mut message = EstateOwnerMessage::default();
        message.method_data.method = b"refreshmapvisibility".to_vec();
        // The case reads no parameter block: none travel with the packet.
        message.agent_data.agent_id = owner.agent_id;
        message.agent_data.session_id = owner.session_id;
        send(&socket, &message, 3).await;
        let (text, reliable, zerocoded, info, id) = recv_alert(&socket).await;
        assert_eq!(text, "Terrain map generated");
        assert_alert_header(
            include_str!("../../../fixtures/map-refresh/cases.txt"),
            "success-first",
            (reliable, zerocoded, info, id),
        );

        send(&socket, &message, 4).await;
        let (text, reliable, zerocoded, info, id) = recv_alert(&socket).await;
        assert_eq!(
            text,
            "Please wait at least 2 minutes between map generation commands"
        );
        assert_alert_header(
            include_str!("../../../fixtures/map-refresh/cases.txt"),
            "immediate-second",
            (reliable, zerocoded, info, id),
        );
        harness.finish().await.unwrap();
    }

    /// Q740: the gate is the case's first statement (LLClientView.cs
    /// 11291), and its failure is the pin's silent return: a stranger's
    /// command posts nothing, alerts nothing, and the module and cooldown
    /// behind it never run. The window is the same path the admitted command
    /// above took, so a stray alert would arrive well inside it.
    #[tokio::test]
    async fn a_strangers_refreshmapvisibility_packet_alerts_nothing() {
        use ferroan_protocol::msgs::EstateOwnerMessage;
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let mut harness = Harness::with_scene(
            false,
            false,
            false,
            None,
            Duration::from_secs(120),
            Some(Arc::clone(&frame)),
            GodAccount::plain(),
        )
        .await;
        let stranger = harness.admit_other().await;
        let socket = open(&harness, stranger).await;
        movement(&socket, stranger, 2).await;
        wait_arrival(&socket).await;

        let mut message = EstateOwnerMessage::default();
        message.method_data.method = b"refreshmapvisibility".to_vec();
        message.agent_data.agent_id = stranger.agent_id;
        message.agent_data.session_id = stranger.session_id;
        send(&socket, &message, 3).await;
        let mut alerts = Vec::new();
        let _ = tokio::time::timeout(Duration::from_secs(3), async {
            let mut bytes = [0; 4096];
            loop {
                let len = socket.recv(&mut bytes).await.unwrap();
                let packet = parse_packet(&bytes[..len]).unwrap();
                if packet.id == ferroan_protocol::msgs::AlertMessage::ID {
                    alerts.push(packet.id);
                    break;
                }
            }
        })
        .await;
        assert!(
            alerts.is_empty(),
            "the gate's silent return answered with {alerts:?}"
        );
        harness.finish().await.unwrap();
    }

    /// Q726: the (260) `restart` packet on a region whose `[EstateManagement]`
    /// refuses client restarts. The dispatch arm's estate gate (LLClientView.cs
    /// 11127) admits the owner the `[Estates]` default names, and
    /// `HandleEstateRestartSimRequest` (EstateManagementModule.cs 758–785) then
    /// answers the disabled branch at 762: `Region restart has been disabled on
    /// this simulator.` to `remoteClient`, the requesting root alone, and not to
    /// every root as the all-roots notices do (docs/found/Q726.md). The alert is
    /// the `AlertMessage` `SendAlertMessage` writes (LLClientView.cs
    /// 3210–3223), read here by `recv_alert`. The delay never builds a ladder:
    /// restarts are off, so the arm answers before the countdown runs.
    #[tokio::test]
    async fn a_260_restart_packet_when_the_region_disables_restarts_alerts_the_owner_alone() {
        use ferroan_protocol::msgs::{EstateOwnerMessage, estate_owner_message::ParamList};

        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let mut harness = Harness::with_scene_and_settings(
            false,
            false,
            false,
            None,
            Duration::from_secs(120),
            Some(Arc::clone(&frame)),
            GodAccount::plain(),
            "[EstateManagement]\nAllowRegionRestartFromClient=false\n".to_owned(),
        )
        .await;
        let owner = harness.admit(false, false).await;
        let socket = open(&harness, owner).await;
        movement(&socket, owner, 2).await;
        wait_arrival(&socket).await;

        let mut message = EstateOwnerMessage::default();
        message.method_data.method = b"restart".to_vec();
        // A positive delay: restarts are disabled, so the arm answers the alert
        // and no ladder is built (762).
        message.param_list.push(ParamList {
            parameter: b"120".to_vec(),
        });
        message.agent_data.agent_id = owner.agent_id;
        message.agent_data.session_id = owner.session_id;
        send(&socket, &message, 3).await;

        let (text, _reliable, _zerocoded, _info, _id) = recv_alert(&socket).await;
        assert_eq!(text, "Region restart has been disabled on this simulator.");
        harness.finish().await.unwrap();
    }

    /// Q726: the gate is the `restart` case's first statement (LLClientView.cs
    /// 11127) and its failure is the pin's silent return at 11129 — a stranger's
    /// packet posts nothing, alerts nothing, and `HandleEstateRestartSimRequest`
    /// never runs, so even on a region that disables restarts the stranger is not
    /// told. The window is the path the admitted owner took in the test above, so
    /// a stray alert would arrive well inside it.
    #[tokio::test]
    async fn a_strangers_restart_packet_alerts_nothing_when_restarts_are_disabled() {
        use ferroan_protocol::msgs::{EstateOwnerMessage, estate_owner_message::ParamList};

        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let mut harness = Harness::with_scene_and_settings(
            false,
            false,
            false,
            None,
            Duration::from_secs(120),
            Some(Arc::clone(&frame)),
            GodAccount::plain(),
            "[EstateManagement]\nAllowRegionRestartFromClient=false\n".to_owned(),
        )
        .await;
        let stranger = harness.admit_other().await;
        let socket = open(&harness, stranger).await;
        movement(&socket, stranger, 2).await;
        wait_arrival(&socket).await;

        let mut message = EstateOwnerMessage::default();
        message.method_data.method = b"restart".to_vec();
        message.param_list.push(ParamList {
            parameter: b"120".to_vec(),
        });
        message.agent_data.agent_id = stranger.agent_id;
        message.agent_data.session_id = stranger.session_id;
        send(&socket, &message, 3).await;

        let mut alerts = Vec::new();
        let _ = tokio::time::timeout(Duration::from_secs(3), async {
            let mut bytes = [0; 4096];
            loop {
                let len = socket.recv(&mut bytes).await.unwrap();
                let packet = parse_packet(&bytes[..len]).unwrap();
                if packet.id == ferroan_protocol::msgs::AlertMessage::ID {
                    alerts.push(packet.id);
                    break;
                }
            }
        })
        .await;
        assert!(
            alerts.is_empty(),
            "the gate's silent return answered with {alerts:?}"
        );
        harness.finish().await.unwrap();
    }

    /// The gate every test in this binary that installs the estate restart worker
    /// or arms the region's restart door holds (Q726).
    ///
    /// Both are process-global slots: `estate_restart::spawn` replaces the one
    /// command sender and `region_restart::arm` the one request sender, and each
    /// arm drops the sender the slot held. Libtest runs bodies in parallel in one
    /// binary, so two of these rows at once would drive each other's ladder and
    /// read each other's door — and a dropped sender turns the waiting row's
    /// `changed` into a closed channel rather than a restart, which is why the
    /// rows below name that outcome instead of reading it as an answer.
    /// `serve` arms the door on its first statement, so the row that drives
    /// `serve` holds this gate for the same reason as the wire rows.
    ///
    /// A `tokio` mutex and not `std`'s, for the hazard `lock_diag_serial`'s own
    /// doc records: this guard is held across awaits, and a `std` guard across
    /// an await point blocks the runtime thread the worker it waits on needs.
    async fn hold_restart_slots() -> tokio::sync::MutexGuard<'static, ()> {
        static GATE: std::sync::OnceLock<tokio::sync::Mutex<()>> = std::sync::OnceLock::new();
        GATE.get_or_init(|| tokio::sync::Mutex::new(()))
            .lock()
            .await
    }

    /// The next `AlertMessage` datagram on a socket, decoded whole: the
    /// countdown notice's readout is its one `AlertInfo` block's `ExtraParams`,
    /// which `recv_alert` drops. The loop reads and drops every other packet as
    /// `recv_alert` does, since an arrival's land packets and the throttle's
    /// retransmits share the socket with the alert.
    async fn recv_alert_message(
        socket: &tokio::net::UdpSocket,
    ) -> ferroan_protocol::msgs::AlertMessage {
        use ferroan_protocol::msgs::AlertMessage;
        tokio::time::timeout(Duration::from_secs(10), async {
            let mut bytes = [0; 4096];
            loop {
                let len = socket.recv(&mut bytes).await.unwrap();
                let packet = parse_packet(&bytes[..len]).unwrap();
                if packet.id == AlertMessage::ID {
                    return packet.decode::<AlertMessage>().unwrap();
                }
            }
        })
        .await
        .expect("the case answers with an alert")
    }

    /// A frame carrying this region's live name, the shape the pin leaves after
    /// the settings and the estate are loaded and before any login. The
    /// countdown notice carries the name the frame reads off its model, and a
    /// frame that never installed one would make the notice's `NAME` assertion
    /// vacuous.
    async fn named_frame(name: &str) -> Arc<TerrainFrame> {
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        frame
            .set_region_info_model(ferroan_scene::region_info::RegionInfoModel {
                sim_name: name.to_owned(),
                ..Default::default()
            })
            .unwrap()
            .wait()
            .await
            .unwrap();
        frame
    }

    /// One countdown notice off the wire: both message fields carry
    /// `RegionRestartSeconds`, the one `AlertInfo` block is filled, and its
    /// `ExtraParams` are the `{NAME, SECONDS}` document in the pin's insertion
    /// order — NAME before SECONDS, as the pin's two `osd.Add` calls place them
    /// (`RestartModule.cs` 203–217) — carrying this region's live name and the
    /// rung's seconds. Read off the packet and not off the builder, so the
    /// region's own mapping of the frame's `RestartNotice` onto the
    /// `SendAlertMessage` is on the path this asserts.
    fn assert_restart_notice(
        alert: &ferroan_protocol::msgs::AlertMessage,
        name: &str,
        seconds: i32,
    ) {
        assert_eq!(
            alert.alert_data.message, b"RegionRestartSeconds\0",
            "the alert's own message"
        );
        assert_eq!(alert.alert_info.len(), 1, "the one filled AlertInfo block");
        assert_eq!(
            alert.alert_info[0].message, b"RegionRestartSeconds\0",
            "the block's message"
        );
        let xml = String::from_utf8_lossy(&alert.alert_info[0].extra_params);
        let name_at = xml
            .find("<key>NAME</key>")
            .unwrap_or_else(|| panic!("the notice has no NAME key: {xml}"));
        let seconds_at = xml
            .find("<key>SECONDS</key>")
            .unwrap_or_else(|| panic!("the notice has no SECONDS key: {xml}"));
        assert!(name_at < seconds_at, "NAME is added before SECONDS: {xml}");
        assert!(
            xml.contains(&format!("<string>{name}</string>")),
            "the region's live name: {xml}"
        );
        assert!(
            xml.contains(&format!("<integer>{seconds}</integer>")),
            "the rung's seconds: {xml}"
        );
    }

    /// Q726: the `restart` packet on a region that admits client restarts — the
    /// enabled branch of the dispatch arm (`EstateManagementModule.cs` 783,
    /// `ScheduleRestart`) — walked end to end through the production worker.
    /// `estate_restart::spawn` installs the command slot over this region's
    /// frame, the packet's delay reaches the ladder, the first rung's notice goes
    /// to **every** root client as `DoOneNotice`'s `ForEachRootClient` walk
    /// (`RestartModule.cs` 211–213) reaches it, and the ladder's last hop opens
    /// the region's restart door (`region_restart::request`, the one door the
    /// pin's `RestartNow` at 180–185 reaches).
    ///
    /// The countdown is one second, the only positive delay whose whole ladder
    /// runs inside a test: `ScheduleRestart` walks a countdown down by 120 above
    /// 300, by 30 above 30 and by 15 below that (143–156), so every longer delay
    /// waits at least fifteen seconds for its next rung. One builds the single
    /// rung `[1]`, whose notice carries `SECONDS=1` and whose interval against
    /// the empty ladder behind it is that one second; the timer then draws an
    /// empty ladder, which is the pin's restart.
    #[tokio::test]
    async fn a_restart_packet_with_restarts_enabled_notices_every_root_and_opens_the_door() {
        use ferroan_protocol::msgs::{EstateOwnerMessage, estate_owner_message::ParamList};

        let _slots = hold_restart_slots().await;
        let frame = named_frame("Q726 Restart Region").await;
        let mut harness = Harness::with_scene(
            false,
            false,
            false,
            None,
            Duration::from_secs(120),
            Some(Arc::clone(&frame)),
            GodAccount::plain(),
        )
        .await;
        let owner = harness.admit(false, false).await;
        let owner_socket = open(&harness, owner).await;
        movement(&owner_socket, owner, 2).await;
        wait_arrival(&owner_socket).await;
        // The second root holds no estate command, and the walk reaches it
        // anyway: `ForEachRootClient` reads no permission, so a notice sent to
        // the requester alone would answer nothing here.
        let other = harness.admit_other().await;
        let other_socket = open(&harness, other).await;
        movement(&other_socket, other, 2).await;
        wait_arrival(&other_socket).await;

        // The door the ladder's last hop asks, armed before the worker so the
        // request lands on a receiver this row holds.
        let mut door = ferroan_region::region_restart::arm();
        ferroan_region::estate_restart::spawn(Some(Arc::clone(&frame)));

        let mut message = EstateOwnerMessage::default();
        message.method_data.method = b"restart".to_vec();
        message.param_list.push(ParamList {
            parameter: b"1".to_vec(),
        });
        message.agent_data.agent_id = owner.agent_id;
        message.agent_data.session_id = owner.session_id;
        send(&owner_socket, &message, 3).await;

        for socket in [&owner_socket, &other_socket] {
            let alert = recv_alert_message(socket).await;
            assert_restart_notice(&alert, "Q726 Restart Region", 1);
        }

        // The ladder's last hop, one second after the rung's notice armed it.
        // A closed read end is a third outcome and not a restart: `changed`
        // answers `Err` when every sender is gone, which reads here as a row
        // taking the slot out from under this one rather than as a ladder that
        // stopped. Naming it keeps the row from reporting a closed channel as
        // "the countdown reached the door".
        match tokio::time::timeout(Duration::from_secs(10), door.changed()).await {
            Err(elapsed) => panic!(
                "the countdown did not reach the region's restart door in ten seconds: {elapsed:?}"
            ),
            Ok(Err(closed)) => {
                panic!("the restart door's read end closed before the ladder asked it: {closed}")
            }
            Ok(Ok(())) => assert!(
                *door.borrow_and_update(),
                "the door was asked to restart the region"
            ),
        }
        ferroan_region::region_restart::disarm();
        harness.finish().await.unwrap();
    }

    /// Q726: the `-1` delay on the enabled branch
    /// (`EstateManagementModule.cs` 769–777 into `DelayRestart`,
    /// `RestartModule.cs` 260–283). A countdown whose first rung stands a thirty
    /// second timer, so the delay finds one standing and the cap allows it: the
    /// pin notifies every root client with its own text (267–270, through
    /// `SendNotificationToUsersInRegion`, `DialogModule.cs` 189–195) and then
    /// resumes the pristine ladder with the delay's hour added. The notification
    /// is the delay's only wire effect — the resumed ladder's head is popped
    /// without a notice (280), which `delay_notifies_and_resumes_the_original_ladder`
    /// holds in the ladder's own rows — and it reaches every root, where the
    /// disabled branch's alert reaches the requester alone.
    #[tokio::test]
    async fn a_minus_one_restart_packet_notifies_every_root_that_the_restart_is_delayed() {
        use ferroan_protocol::msgs::{EstateOwnerMessage, estate_owner_message::ParamList};

        let _slots = hold_restart_slots().await;
        let frame = named_frame("Q726 Restart Region").await;
        let mut harness = Harness::with_scene(
            false,
            false,
            false,
            None,
            Duration::from_secs(120),
            Some(Arc::clone(&frame)),
            GodAccount::plain(),
        )
        .await;
        let owner = harness.admit(false, false).await;
        let owner_socket = open(&harness, owner).await;
        movement(&owner_socket, owner, 2).await;
        wait_arrival(&owner_socket).await;
        let other = harness.admit_other().await;
        let other_socket = open(&harness, other).await;
        movement(&other_socket, other, 2).await;
        wait_arrival(&other_socket).await;

        let mut door = ferroan_region::region_restart::arm();
        ferroan_region::estate_restart::spawn(Some(Arc::clone(&frame)));

        // `build_ladder(120)` is `[120, 90, 60, 30, 15]`, whose head's interval
        // against the next rung is thirty seconds, so the timer stands while the
        // delay is sent and the row reads the first notice first.
        let mut message = EstateOwnerMessage::default();
        message.method_data.method = b"restart".to_vec();
        message.param_list.push(ParamList {
            parameter: b"120".to_vec(),
        });
        message.agent_data.agent_id = owner.agent_id;
        message.agent_data.session_id = owner.session_id;
        send(&owner_socket, &message, 3).await;
        let notice = recv_alert_message(&owner_socket).await;
        assert_restart_notice(&notice, "Q726 Restart Region", 120);

        // The delay: `-1` is the pin's own argument for it (769).
        let mut delayed = EstateOwnerMessage::default();
        delayed.method_data.method = b"restart".to_vec();
        delayed.param_list.push(ParamList {
            parameter: b"-1".to_vec(),
        });
        delayed.agent_data.agent_id = owner.agent_id;
        delayed.agent_data.session_id = owner.session_id;
        send(&owner_socket, &delayed, 4).await;

        let expected = b"/Region restart has been delayed.\0".to_vec();
        for (expect, socket) in [(owner, &owner_socket), (other, &other_socket)] {
            let alerts = alert_datagrams(socket, 1).await;
            assert_eq!(alerts.len(), 1, "one notification to each root");
            assert_eq!(
                alerts[0].agent_data.agent_id, expect.agent_id,
                "the receiving viewer's own id (3240)"
            );
            assert!(
                !alerts[0].alert_data.modal,
                "SendAgentAlertMessage(message, false)"
            );
            assert_eq!(
                alerts[0].alert_data.message, expected,
                "the delay's own text, with the slash the builder prepends"
            );
        }
        // The delay pushed the restart out by the hour; it did not run one, so
        // the door this row armed stays shut. `changed` answers on a send and
        // not on a value, so a countdown that reached its last hop inside the
        // window resolves it, and a read end another row closed is neither an
        // answer nor a silence: `is_err` is true only for the timeout, and the
        // message carries what the door did answer with.
        let quiet = tokio::time::timeout(Duration::from_secs(2), door.changed()).await;
        assert!(
            quiet.is_err(),
            "a delayed countdown asks no restart, and the door answered {quiet:?}"
        );
        ferroan_region::region_restart::disarm();
        harness.finish().await.unwrap();
    }

    /// Q726's review fix, on the wire: the operator's cancel of a standing
    /// countdown tells every root client. `RemoteAdminPlugin.cs` 331–333 hands
    /// `AbortRestart` `"Region restart has been aborted\n"`, and
    /// `RestartModule.cs` 287–292 stops the one `m_CountdownTimer` inside its
    /// guard and sends that string through `SendNotificationToUsersInRegion`
    /// (`DialogModule.cs` 189–195) to every root — the pin has one countdown
    /// timer, so the same call covers a viewer schedule and an admin schedule.
    ///
    /// The call is the one `crates/ferroan-region/src/remote_admin.rs`'s cancel
    /// arm makes, with the admin half's flag `false`: this row arms the countdown
    /// through the viewer's own door, so the ladder is the half standing. The
    /// admin half's cancel is read off a seated root's feed in that module's
    /// round `the_cancel_of_an_admin_scheduled_restart_tells_every_root`.
    ///
    /// This row reads its notification off two real viewer sockets: the text
    /// behind the "/" the feed builder prepends and the terminator
    /// `StringToBytes256` appends, the pin's own newline inside it, and the
    /// receiving viewer's own id. The countdown's arming is witnessed by the
    /// notice the rung posted first, so 287's guard has a timer to find.
    ///
    /// The other half of 287's guard — a cancel with nothing standing tells
    /// nobody — is read on a feed instead, in that module's own round
    /// `an_operator_cancel_of_a_viewer_countdown_tells_once_and_twice_tells_nobody`,
    /// and not here: `SendAgentAlertMessage` is reliable
    /// (`crates/ferroan-client/src/circuit.rs` 2095), so the circuit retransmits
    /// an alert until the viewer acknowledges it and a socket that never acks
    /// carries the first cancel's alert again however many cancels follow. That
    /// is the same reason the (260) routing round runs its refusal before any
    /// alert exists.
    #[tokio::test]
    async fn an_operator_cancel_of_a_standing_countdown_reaches_every_root() {
        use ferroan_protocol::msgs::{EstateOwnerMessage, estate_owner_message::ParamList};

        let _slots = hold_restart_slots().await;
        let frame = named_frame("Q726 Restart Region").await;
        let mut harness = Harness::with_scene(
            false,
            false,
            false,
            None,
            Duration::from_secs(120),
            Some(Arc::clone(&frame)),
            GodAccount::plain(),
        )
        .await;
        let owner = harness.admit(false, false).await;
        let owner_socket = open(&harness, owner).await;
        movement(&owner_socket, owner, 2).await;
        wait_arrival(&owner_socket).await;
        let other = harness.admit_other().await;
        let other_socket = open(&harness, other).await;
        movement(&other_socket, other, 2).await;
        wait_arrival(&other_socket).await;

        let mut door = ferroan_region::region_restart::arm();
        ferroan_region::estate_restart::spawn(Some(Arc::clone(&frame)));

        // A countdown whose first rung stands a thirty second timer, so the
        // cancel finds one standing — 287's guard reads exactly that.
        let mut message = EstateOwnerMessage::default();
        message.method_data.method = b"restart".to_vec();
        message.param_list.push(ParamList {
            parameter: b"120".to_vec(),
        });
        message.agent_data.agent_id = owner.agent_id;
        message.agent_data.session_id = owner.session_id;
        send(&owner_socket, &message, 3).await;
        let notice = recv_alert_message(&owner_socket).await;
        assert_restart_notice(&notice, "Q726 Restart Region", 120);

        ferroan_region::estate_restart::abort(ferroan_region::estate_restart::ABORT_MESSAGE, false);

        let expected = b"/Region restart has been aborted\n\0".to_vec();
        for (expect, socket) in [(owner, &owner_socket), (other, &other_socket)] {
            let alerts = alert_datagrams(socket, 1).await;
            assert_eq!(
                alerts[0].agent_data.agent_id, expect.agent_id,
                "the receiving viewer's own id (3240)"
            );
            assert!(
                !alerts[0].alert_data.modal,
                "SendAgentAlertMessage(message, false)"
            );
            assert_eq!(
                alerts[0].alert_data.message, expected,
                "333's own text, newline and all, behind the slash the builder \
                 prepends and the terminator StringToBytes256 appends"
            );
        }

        // The countdown never ran, so the door this row armed stays shut.
        let quiet = tokio::time::timeout(Duration::from_secs(2), door.changed()).await;
        assert!(
            quiet.is_err(),
            "a cancelled countdown asks no restart, and the door answered {quiet:?}"
        );
        ferroan_region::region_restart::disarm();
        harness.finish().await.unwrap();
    }

    /// Q726's command queue bound (`estate.restart-commands`, sixteen deep —
    /// `docs/limits/estate.restart-commands.md`): the worker's queue admits its
    /// depth and refuses the next command under that id, the shape the estate
    /// connector's post queue takes. The body holds no await between the two
    /// counter reads and none at all after the spawn, so no other row's refusal
    /// can move either count — the shape
    /// `the_god_mark_bound_refuses_past_the_cap_and_reports_it` records — and the
    /// worker is never polled, so the queue it would drain stays full.
    ///
    /// The runtime is this row's own declaration and not the default: the crate
    /// enables `rt-multi-thread`, so a plain `#[tokio::test]` runs the body on one
    /// worker thread while another is free to poll the spawned worker between two
    /// sends and drain the queue the bound is read off. A spawned task on a
    /// current-thread runtime runs only where the body awaits, and this body does
    /// not await after the spawn, which is what makes the sixteenth command land
    /// and the seventeenth refuse every time.
    #[tokio::test(flavor = "current_thread")]
    async fn the_restart_command_queue_refuses_past_its_bound_and_reports_it() {
        let _slots = hold_restart_slots().await;
        let _serial = lock_diag_serial();
        let before = limit_hits(ferroan_diag::ESTATE_RESTART_COMMANDS, "refuse");
        ferroan_region::estate_restart::spawn(None);
        for _ in 0..16 {
            ferroan_region::estate_restart::schedule(120);
        }
        assert_eq!(
            limit_hits(ferroan_diag::ESTATE_RESTART_COMMANDS, "refuse"),
            before,
            "the sixteenth command lands without a refusal"
        );
        ferroan_region::estate_restart::schedule(120);
        assert_eq!(
            limit_hits(ferroan_diag::ESTATE_RESTART_COMMANDS, "refuse"),
            before + 1,
            "the seventeenth reports under estate.restart-commands"
        );
    }

    /// Q726's countdown bound (`estate.restart-countdown`, 604,800 seconds —
    /// `docs/limits/estate.restart-countdown.md`), which the pin has no
    /// counterpart for: `ScheduleRestart` walks any positive countdown, so a
    /// delay near `i32::MAX` would build a ladder of some eighteen million rungs
    /// and post each one. A second past the bound is refused with this readout
    /// and schedules nothing; the bound itself is admitted. Both halves read the
    /// counter, and the body holds no await between the reads.
    #[tokio::test]
    async fn the_restart_countdown_bound_refuses_past_a_week_and_reports_it() {
        let _slots = hold_restart_slots().await;
        let _serial = lock_diag_serial();
        let before = limit_hits(ferroan_diag::ESTATE_RESTART_COUNTDOWN, "refuse");
        ferroan_region::estate_restart::spawn(None);
        ferroan_region::estate_restart::schedule(604_801);
        assert_eq!(
            limit_hits(ferroan_diag::ESTATE_RESTART_COUNTDOWN, "refuse"),
            before + 1,
            "a second past a week reports under estate.restart-countdown"
        );
        ferroan_region::estate_restart::schedule(604_800);
        assert_eq!(
            limit_hits(ferroan_diag::ESTATE_RESTART_COUNTDOWN, "refuse"),
            before + 1,
            "the bound itself is admitted, so the refusal is past it and not at it"
        );
    }

    /// Q726: the (260) `kickestate` packet raises the `EstateModule` override
    /// (EstateModule.cs 239–279) with the override's `kick` set. The owner is the
    /// estate owner, so the gate (LLClientView.cs 11321) admits it; the prey is a
    /// second seated avatar and a root presence of this region (258), so the
    /// override kicks it with the pin's own text (260–261) and returns without
    /// posting the estate connector (274). The kick sends that session's own
    /// `CircuitStop::Kick`, which the circuit forwards as the `KickUser` the
    /// prey's socket reads — the same packet the region's shutdown sends, carrying
    /// the estate's reason. The recognizer reads the prey from the first block
    /// (LLClientView.cs 11319–11327).
    #[tokio::test]
    async fn a_260_kickestate_packet_kicks_the_prey_the_owner_names() {
        use ferroan_protocol::msgs::{EstateOwnerMessage, estate_owner_message::ParamList};

        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let mut harness = Harness::with_scene(
            false,
            false,
            false,
            None,
            Duration::from_secs(120),
            Some(Arc::clone(&frame)),
            GodAccount::plain(),
        )
        .await;
        let owner = harness.admit(false, false).await;
        let owner_socket = open(&harness, owner).await;
        movement(&owner_socket, owner, 2).await;
        wait_arrival(&owner_socket).await;
        let prey = harness.admit_other().await;
        let prey_socket = open(&harness, prey).await;
        movement(&prey_socket, prey, 2).await;
        wait_arrival(&prey_socket).await;

        let mut message = EstateOwnerMessage::default();
        message.method_data.method = b"kickestate".to_vec();
        // The override reads the prey from the first block, as the pin's case
        // does; the recognizer parses it as a UUID.
        message.param_list.push(ParamList {
            parameter: prey.agent_id.to_string().into_bytes(),
        });
        message.agent_data.agent_id = owner.agent_id;
        message.agent_data.session_id = owner.session_id;
        send(&owner_socket, &message, 3).await;

        let mut buf = [0u8; 4096];
        let reason = tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                let len = prey_socket.recv(&mut buf).await.unwrap();
                let packet = parse_packet(&buf[..len]).unwrap();
                if packet.id == KickUser::ID {
                    return packet.decode::<KickUser>().unwrap().user_info.reason;
                }
            }
        })
        .await
        .expect("the owner's kickestate reaches the prey as a KickUser");
        // The pin's own text (EstateModule.cs 260–261), the circuit's
        // null-terminated form of it.
        let kicked = String::from_utf8_lossy(&reason);
        assert_eq!(kicked.trim_end_matches('\0'), "You have been kicked out");
        harness.finish().await.unwrap();
    }

    /// Q726: the gate is the `kickestate` case's first statement
    /// (LLClientView.cs 11321) and its failure is the pin's silent return — a
    /// stranger's packet posts nothing and kicks no one, so the `EstateModule`
    /// override (EstateModule.cs 239–279) never runs and the prey is neither
    /// sent home nor kicked. The stranger is the seated non-owner and it names
    /// the estate owner, a root presence of this region who would take the kick
    /// with the pin's own text if the gate let the sender through; the window is
    /// the one the admitted owner's kick took in the test above, so a stray kick
    /// would arrive well inside it.
    #[tokio::test]
    async fn a_strangers_kickestate_packet_kicks_no_one() {
        use ferroan_protocol::msgs::{EstateOwnerMessage, estate_owner_message::ParamList};

        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let mut harness = Harness::with_scene(
            false,
            false,
            false,
            None,
            Duration::from_secs(120),
            Some(Arc::clone(&frame)),
            GodAccount::plain(),
        )
        .await;
        // The target: the estate owner, seated and a root presence of this
        // region, so it would take the kick if the gate admitted the sender.
        let target = harness.admit(false, false).await;
        let target_socket = open(&harness, target).await;
        movement(&target_socket, target, 2).await;
        wait_arrival(&target_socket).await;
        // The sender: a non-owner, so the estate gate refuses it and the arm
        // returns before the override runs.
        let stranger = harness.admit_other().await;
        let stranger_socket = open(&harness, stranger).await;
        movement(&stranger_socket, stranger, 2).await;
        wait_arrival(&stranger_socket).await;

        let mut message = EstateOwnerMessage::default();
        message.method_data.method = b"kickestate".to_vec();
        // The override reads the prey from the first block, as the pin's case
        // does; the recognizer parses it as a UUID.
        message.param_list.push(ParamList {
            parameter: target.agent_id.to_string().into_bytes(),
        });
        message.agent_data.agent_id = stranger.agent_id;
        message.agent_data.session_id = stranger.session_id;
        send(&stranger_socket, &message, 3).await;

        // The gate's silent return: the named target is not kicked, well inside
        // the window the admitted owner's kick took in the test above.
        let mut kicks = Vec::new();
        let _ = tokio::time::timeout(Duration::from_secs(3), async {
            let mut bytes = [0; 4096];
            loop {
                let len = target_socket.recv(&mut bytes).await.unwrap();
                let packet = parse_packet(&bytes[..len]).unwrap();
                if packet.id == KickUser::ID {
                    kicks.push(packet.id);
                    break;
                }
            }
        })
        .await;
        assert!(
            kicks.is_empty(),
            "the gate's silent return kicked the target with {kicks:?}"
        );
        harness.finish().await.unwrap();
    }

    /// Q740: the case's second check is the world map module's registration
    /// (LLClientView.cs 11293-11298). A region whose `[Map]`/`[Startup]`
    /// key names no module — the config parser resolves it, and the test
    /// swaps the frame's copy the way the load would have — answers the
    /// missing-generator alert with the pin's misspelling (11296), whatever
    /// the cooldown holds, and regenerates nothing. The production install
    /// of that swap — the key reaching the frame through `load_terrain` —
    /// has its own test below, which fails when the install is removed.
    #[tokio::test]
    async fn a_region_without_the_world_map_module_alerts_the_misspelling() {
        use ferroan_protocol::msgs::EstateOwnerMessage;
        use ferroan_scene::map_refresh::WorldMapModule;

        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let mut harness = Harness::with_scene(
            false,
            false,
            false,
            None,
            Duration::from_secs(120),
            Some(Arc::clone(&frame)),
            GodAccount::plain(),
        )
        .await;
        frame
            .set_world_map_module(WorldMapModule::new(false))
            .unwrap()
            .wait()
            .await
            .unwrap();
        let owner = harness.admit(false, false).await;
        let socket = open(&harness, owner).await;
        movement(&socket, owner, 2).await;
        wait_arrival(&socket).await;

        let mut message = EstateOwnerMessage::default();
        message.method_data.method = b"refreshmapvisibility".to_vec();
        message.agent_data.agent_id = owner.agent_id;
        message.agent_data.session_id = owner.session_id;
        send(&socket, &message, 3).await;
        let (text, reliable, zerocoded, info, id) = recv_alert(&socket).await;
        assert_eq!(text, "Terrain map generator not avaiable");
        assert_alert_header(
            include_str!("../../../fixtures/map-refresh/cases.txt"),
            "module-absent",
            (reliable, zerocoded, info, id),
        );
        // The misspelling is the text: a second command inside the wait the
        // first did not start still answers the missing module, 11293 before
        // 11305 — the same row's answer, header included.
        send(&socket, &message, 4).await;
        let (text, reliable, zerocoded, info, id) = recv_alert(&socket).await;
        assert_eq!(text, "Terrain map generator not avaiable");
        assert_alert_header(
            include_str!("../../../fixtures/map-refresh/cases.txt"),
            "module-absent",
            (reliable, zerocoded, info, id),
        );
        harness.finish().await.unwrap();
    }

    /// Q740 review (check 4): the misspelling test above writes the frame's
    /// flag directly, so dropping the `set_world_map_module` install from
    /// `load_terrain` would leave every test green while a region configured
    /// without the module still answered it as present — the frame's default
    /// registers the module, as the shipped configuration's default key does.
    /// This drives the production load path instead: a bare config whose
    /// `[Map]` key names no module, the frame `load_terrain` builds from it,
    /// and the same (260) packet the end-to-end walks. The answer is the
    /// misspelling with the fixture's own header, so the config-to-frame
    /// wiring goes red when the install is removed and the frame's default
    /// answers `Terrain map generated`.
    #[tokio::test]
    async fn load_terrain_installs_the_world_map_module_the_key_names() {
        use ferroan_protocol::msgs::EstateOwnerMessage;

        let server = Config::parse(
            "[Network]\nbind_ip_address=127.0.0.1\nhttp_listener_port=9000\n\
             [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
             [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
             [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
             [Map]\nGenerateMaptiles=false\nWorldMapModule=None\n",
        )
        .unwrap();
        let regions = Config::parse(
            "[Ferroan Test]\nRegionUUID=00000000-0000-0000-0000-000000000074\n\
             Location=1000,1001\nInternalAddress=127.0.0.1\nInternalPort=9100\n\
             ExternalHostName=127.0.0.1\n",
        )
        .unwrap();
        let config = RegionConfig::from_configs(&server, &regions).unwrap();
        assert!(
            !config.world_map_module.enabled(),
            "the ini reached the config"
        );

        let frame = load_terrain(&config)
            .await
            .unwrap()
            .expect("load_terrain builds a frame");
        assert!(
            !frame.has_map(),
            "the bare config builds the map-less frame"
        );

        let mut harness = Harness::with_scene(
            false,
            false,
            false,
            None,
            Duration::from_secs(120),
            Some(frame),
            GodAccount::plain(),
        )
        .await;
        let owner = harness.admit(false, false).await;
        let socket = open(&harness, owner).await;
        movement(&socket, owner, 2).await;
        wait_arrival(&socket).await;

        let mut message = EstateOwnerMessage::default();
        message.method_data.method = b"refreshmapvisibility".to_vec();
        message.agent_data.agent_id = owner.agent_id;
        message.agent_data.session_id = owner.session_id;
        send(&socket, &message, 3).await;
        let (text, reliable, zerocoded, info, id) = recv_alert(&socket).await;
        assert_eq!(text, "Terrain map generator not avaiable");
        assert_alert_header(
            include_str!("../../../fixtures/map-refresh/cases.txt"),
            "module-absent",
            (reliable, zerocoded, info, id),
        );
        harness.finish().await.unwrap();
    }

    /// Q740: the fixture's gate rows and alert bytes, measured against the
    /// region's own gate and the client's alert builder. The gate rows: the
    /// stranger and the nil uuid the fixture ran are the two agents the
    /// estate gate refuses — the pin's silent return (LLClientView.cs
    /// 11291, PermissionsModule.cs 1548-1560 with its nil check at
    /// 674-679) — and the owner and the manager it admitted are the two
    /// `IsEstateManager` accepts. The alert bytes: every recorded text is
    /// one of the four alert constants with the pin's `StringToBytes256`
    /// terminator, the client's `alert_message` builder reproduces those
    /// bytes exactly, the protocol's field read round-trips them, and the
    /// header the pin wrote is the `AlertMessage` template's own — 134,
    /// reliable, unencoded, with the empty `AlertInfo` the pin's
    /// `SendAlertMessage` (3186-3193) leaves.
    #[test]
    fn the_fixture_gate_rows_and_alert_bytes_match_the_region() {
        use ferroan_scene::map_refresh::{COOLDOWN, GENERATED, IN_PROGRESS, NOT_AVAILABLE};

        let recording = include_str!("../../../fixtures/map-refresh/cases.txt");
        let owner = Uuid::from_u128(0x2a);
        let manager = Uuid::from_u128(0x2b);
        let stranger = Uuid::from_u128(0x2c);
        let mut gate = estate_gate(owner);
        gate.set_managers(vec![manager]);

        let mut alerts = 0;
        for line in recording.lines().filter(|line| line.starts_with("case ")) {
            let name = line.split_whitespace().nth(1).unwrap_or_default();
            let agent = fixture_field(line, "agent=").unwrap_or_default();
            let admitted = match agent.as_str() {
                "owner" | "manager" => true,
                "stranger" | "nil" => false,
                other => panic!("{name}: unknown agent {other}"),
            };
            let agent_uuid = match agent.as_str() {
                "owner" => owner,
                "manager" => manager,
                "nil" => Uuid::nil(),
                _ => stranger,
            };
            assert_eq!(
                gate.can_issue_estate_command(agent_uuid),
                admitted,
                "{name}: the gate's verdict for {agent}"
            );
            if !admitted {
                // The refusal is the pin's silent return: no datagram.
                assert!(line.contains("datagrams=0"), "{name}: the silent refusal");
            }
            let Some(text_hex) = fixture_field(line, "text=") else {
                continue;
            };
            alerts += 1;
            let wire = fixture_unhex(&text_hex);
            // The terminator NUL the pin's `StringToBytes256` appends.
            assert_eq!(wire.last(), Some(&0), "{name}: the text's terminator");
            let text =
                std::str::from_utf8(&wire[..wire.len() - 1]).expect("{name}: the text's UTF-8");
            assert!(
                [NOT_AVAILABLE, IN_PROGRESS, COOLDOWN, GENERATED].contains(&text),
                "{name}: {text:?} is not one of the four alerts"
            );
            // The client's builder reproduces the recorded bytes exactly.
            assert_eq!(
                ferroan_client::alert_message(text).alert_data.message,
                wire,
                "{name}: the builder's message field"
            );
            // The protocol's field read round-trips the same bytes.
            assert_eq!(
                ferroan_protocol::field_str(&wire),
                text,
                "{name}: the field read"
            );
            // The header the pin wrote: the `AlertMessage` template's own,
            // parsed off the line — the end-to-end tests compare the wire's
            // own header against these same fields, case by case.
            let (id, reliable, zerocoded, info) = fixture_alert_header(recording, name);
            assert_eq!(id, 134, "{name}: the packet id");
            assert!(reliable, "{name}: the reliability bit");
            assert!(!zerocoded, "{name}: the zero-code bit");
            assert_eq!(info, 0, "{name}: the AlertInfo count");
            // The packet the client builds carries the empty AlertInfo the
            // recording's count is.
            assert_eq!(
                ferroan_client::alert_message(text).alert_info.len(),
                info,
                "{name}: the builder's AlertInfo count"
            );
        }
        assert_eq!(alerts, 13, "the fixture's alert rows");
    }

    /// One `key=value` field of a fixture row. The value stops at the next
    /// space.
    fn fixture_field(line: &str, key: &str) -> Option<String> {
        line.split_whitespace()
            .find_map(|word| word.strip_prefix(key))
            .map(|value| value.to_owned())
    }

    /// Uppercase hex, the fixture's spelling, back to bytes.
    fn fixture_unhex(hex: &str) -> Vec<u8> {
        assert!(hex.len().is_multiple_of(2), "{hex} is not byte-aligned");
        (0..hex.len() / 2)
            .map(|index| {
                u8::from_str_radix(&hex[2 * index..2 * index + 2], 16)
                    .unwrap_or_else(|error| panic!("{hex}: {error}"))
            })
            .collect()
    }

    /// The (260) `setregiondebug` request's production routing (Q741): a
    /// packet on an admitted circuit reaches the login-scene closure
    /// `dispatch_circuits` installs, the gate lets the estate owner through,
    /// and the three stored flags land on the frame's model with
    /// `Scene.ScriptsEnabled` moving in the same call
    /// (`EstateManagementModule.cs` 1637-1644). The physics worker stops too,
    /// because a stock region has the commands module:
    /// `RegionModulesControllerPlugin.cs` 352-356 loads every registered
    /// non-shared module unless `[Modules] Setup_<id>` is exactly `disabled`,
    /// and the harness config names none.
    ///
    /// A stranger's packet reaches the same closure and changes nothing, which
    /// is `LLClientView.cs` 11203's silent return. Deleting the closure's arm
    /// leaves this red while the client's and the frame's tests stay green:
    /// the call then falls through to `scene_call`, which refuses it, and no
    /// flag moves.
    #[tokio::test]
    async fn a_260_setregiondebug_packet_reaches_the_frame_through_the_dispatch_closure() {
        use ferroan_protocol::msgs::{EstateOwnerMessage, estate_owner_message::ParamList};

        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let mut harness = Harness::with_scene(
            false,
            false,
            false,
            None,
            Duration::from_secs(120),
            Some(Arc::clone(&frame)),
            GodAccount::plain(),
        )
        .await;
        let owner = harness.admit(false, false).await;
        let socket = open(&harness, owner).await;
        movement(&socket, owner, 2).await;
        wait_arrival(&socket).await;

        // The worker starts enabled, and the read is the one that changes
        // nothing: `estate_debug` with the module absent reads the flag.
        assert!(
            frame
                .estate_debug(false, false)
                .unwrap()
                .wait()
                .await
                .unwrap(),
            "the worker starts stepping"
        );
        let (model, scripts) = frame.region_info_state().unwrap().wait().await.unwrap();
        assert!(scripts, "a fresh model leaves scripts on");
        assert!(!model.settings.disable_physics);

        let mut message = EstateOwnerMessage::default();
        message.method_data.method = b"setregiondebug".to_vec();
        // "1" is true, "0" is false and "y" is true: the packet's table.
        for parameter in ["1", "0", "y"] {
            message.param_list.push(ParamList {
                parameter: parameter.as_bytes().to_vec(),
            });
        }
        message.agent_data.agent_id = owner.agent_id;
        message.agent_data.session_id = owner.session_id;
        send(&socket, &message, 3).await;

        let (model, scripts) = landed(&frame).await;
        assert!(model.settings.disable_scripts, "parameter 0 stored");
        assert!(
            !model.settings.disable_collisions,
            "parameter 1 stored false"
        );
        assert!(model.settings.disable_physics, "parameter 2 stored");
        assert!(!scripts, "Scene.ScriptsEnabled moved immediately");
        let flags = model.region_flags();
        assert_eq!(flags & (1 << 12), 0, "collisions stay enabled");
        assert_eq!(flags & (1 << 13), 1 << 13, "scripts are disabled");
        assert_eq!(flags & (1 << 14), 1 << 14, "physics is disabled");
        // The worker's stop is the routed request's *second* half and
        // `landed` answers after the first, so the flag is waited for instead
        // of read once: the circuit task issues `estate_debug` only after
        // `write_region_debug`'s reply lands, and a test read queued ahead of
        // that would see the flag before it moved.
        assert!(
            !physics_flag_reaches(&frame, false).await,
            "the commands module is present, so the worker stopped"
        );

        // A stranger's packet, with different words: the gate refuses it and
        // every value above stands.
        let stranger = harness.admit_other().await;
        let other = open(&harness, stranger).await;
        movement(&other, stranger, 2).await;
        wait_arrival(&other).await;
        message.agent_data.agent_id = stranger.agent_id;
        message.agent_data.session_id = stranger.session_id;
        message.param_list.clear();
        for parameter in ["0", "1", "0"] {
            message.param_list.push(ParamList {
                parameter: parameter.as_bytes().to_vec(),
            });
        }
        send(&other, &message, 4).await;
        // The refusal is the absence of a write, so the window is polled and
        // every read inside it has to agree: the stranger's packet travels
        // through the circuit task and could otherwise land behind this read,
        // the race `physics_flag_held` was added for.
        region_debug_held(&frame, Duration::from_millis(500)).await;
        harness.finish().await.unwrap();
    }

    /// The same (260) `setregiondebug` request on a region whose config refuses
    /// the commands module (Q741): `[Modules]
    /// Setup_SceneCommandsModule=disabled`, the one word
    /// `RegionModulesControllerPlugin.cs` 352-356 skips a non-shared module
    /// on, so the pin's `Scene.RequestModuleInterface<ISceneCommandsModule>()`
    /// (1646) answers null and `HandleEstateDebugRegionRequest`'s
    /// `if (scm != null)` (1648) does not run. The stored half is
    /// unconditional — the pin's own comment at 1643 says it "pauses or resumes
    /// the scripts whether or not the scene commands module is loaded" — so the
    /// three flags and `Scene.ScriptsEnabled` still land, and the physics
    /// worker keeps stepping.
    ///
    /// This is the fixture's `debug all-on commands-absent` row driven through
    /// the real packet instead of reflection: that row records
    /// `disable_physics=True disable_scripts=True disable_collisions=True
    /// scripts_before=True scripts_after=False physics_before=True
    /// physics_after=True`, and its `commands-present` twin records
    /// `physics_after=False`. The test above is that twin.
    ///
    /// Hardcoding `true` for `commands_present` at the call site leaves this
    /// red while every other test stays green: the worker's flag would move to
    /// disabled by the `(!disablePhysics).ToString()` key. Hardcoding `false`
    /// leaves the test above red. The configured value therefore reaches
    /// `estate_debug` from the config and not from a literal.
    #[tokio::test]
    async fn a_260_setregiondebug_packet_with_the_module_disabled_keeps_the_worker_stepping() {
        use ferroan_protocol::msgs::{EstateOwnerMessage, estate_owner_message::ParamList};

        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let mut harness = Harness::with_commands_module_disabled(Some(Arc::clone(&frame))).await;
        let owner = harness.admit(false, false).await;
        let socket = open(&harness, owner).await;
        movement(&socket, owner, 2).await;
        wait_arrival(&socket).await;

        // The row's `physics_before` and the fresh model's four values. The
        // read is `estate_debug` with the module absent, which changes nothing.
        assert!(
            frame
                .estate_debug(false, false)
                .unwrap()
                .wait()
                .await
                .unwrap(),
            "the worker starts stepping"
        );
        let (model, scripts) = frame.region_info_state().unwrap().wait().await.unwrap();
        assert!(scripts, "a fresh model leaves scripts on");
        assert!(!model.settings.disable_physics);
        assert!(!model.settings.disable_scripts);
        assert!(!model.settings.disable_collisions);

        let mut message = EstateOwnerMessage::default();
        message.method_data.method = b"setregiondebug".to_vec();
        // All three on, the fixture's `all-on` input: parameter 0 is
        // `scripted`, 1 `collisionEvents` and 2 `physics`
        // (`LLClientView.cs` 11207-11209), and `"1"` is true in
        // `convertParamStringToBool`'s table (6494).
        for parameter in ["1", "1", "1"] {
            message.param_list.push(ParamList {
                parameter: parameter.as_bytes().to_vec(),
            });
        }
        message.agent_data.agent_id = owner.agent_id;
        message.agent_data.session_id = owner.session_id;
        send(&socket, &message, 3).await;

        let (model, scripts) = landed(&frame).await;
        assert!(model.settings.disable_scripts, "parameter 0 stored");
        assert!(model.settings.disable_collisions, "parameter 1 stored");
        assert!(model.settings.disable_physics, "parameter 2 stored");
        assert!(
            !scripts,
            "Scene.ScriptsEnabled moves with the module absent, as 1644 does"
        );
        let flags = model.region_flags();
        assert_eq!(flags & (1 << 12), 1 << 12, "collisions are disabled");
        assert_eq!(flags & (1 << 13), 1 << 13, "scripts are disabled");
        assert_eq!(flags & (1 << 14), 1 << 14, "physics is disabled");

        // The row's `physics_after`, and the assertion the review asked for:
        // the configured value reached `estate_debug`, so the worker never
        // moved. A literal `true` at the call site fails here. The flag is
        // held across a window rather than read once, because there is no
        // value to wait for: a wrong call site's `set_physics` would be in
        // the frame's queue inside the window, and this test's own read can
        // be the one queued ahead of it.
        physics_flag_held(&frame, Duration::from_millis(500)).await;
        harness.finish().await.unwrap();
    }

    /// The worker's physics flag, read until it reaches `want` or a deadline
    /// passes.
    ///
    /// The routed request's second half is issued by the circuit task only
    /// after the first half's reply lands, and [`TerrainFrame::request`] puts
    /// both on one FIFO channel, so a test that reads the flag the moment the
    /// model shows the stored write can have its read queued ahead of the
    /// production one and see the value before it moves. Waiting for the
    /// value removes that race and keeps both mutations: a call site
    /// hardcoding `false` never reaches `false`, and one hardcoding `true`
    /// reaches the wrong value and never the one a present module leaves.
    async fn physics_flag_reaches(frame: &Arc<TerrainFrame>, want: bool) -> bool {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
        loop {
            let flag = frame
                .estate_debug(false, false)
                .unwrap()
                .wait()
                .await
                .unwrap();
            if flag == want {
                return flag;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "the worker's physics flag never reached {want}"
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// Assert the worker's physics flag stays `true` for `window`.
    ///
    /// The commands-module-absent request's second half changes nothing, so
    /// unlike [`physics_flag_reaches`] there is no value to wait for and no
    /// completion to observe. What proves the configured value reached
    /// `estate_debug` is that the flag does not move, and a single read cannot
    /// show that: a wrong call site's `set_physics` may already be behind this
    /// test's read on the frame's queue. Every read inside the window has to
    /// agree, so a literal `true` at the call site reddens the test on its
    /// second read at the latest.
    async fn physics_flag_held(frame: &Arc<TerrainFrame>, window: Duration) {
        let deadline = tokio::time::Instant::now() + window;
        loop {
            assert!(
                frame
                    .estate_debug(false, false)
                    .unwrap()
                    .wait()
                    .await
                    .unwrap(),
                "the commands module is absent, so the worker kept stepping"
            );
            if tokio::time::Instant::now() >= deadline {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// Assert the estate owner's stored values, the scripts value and the
    /// worker's physics flag all stand for `window`.
    ///
    /// A refusal is the absence of a write, and a single read cannot show that:
    /// the refused packet travels through the circuit task and reaches the
    /// frame's queue behind this test's read, so a gate that stopped refusing
    /// could land its write after the one read and leave the block green. This
    /// is [`physics_flag_held`] for the stored half, for the same reason, and
    /// the values it holds are the owner request's: `["1", "0", "y"]` stores
    /// scripts and physics, leaves collisions, and moves `ScriptsEnabled` off.
    async fn region_debug_held(frame: &Arc<TerrainFrame>, window: Duration) {
        let deadline = tokio::time::Instant::now() + window;
        loop {
            let (model, scripts) = frame.region_info_state().unwrap().wait().await.unwrap();
            assert!(
                model.settings.disable_scripts,
                "a refused agent stores nothing"
            );
            assert!(
                !model.settings.disable_collisions,
                "a refused agent stores nothing"
            );
            assert!(
                model.settings.disable_physics,
                "a refused agent stores nothing"
            );
            assert!(!scripts, "a refused agent moves no scripts value");
            assert!(
                !frame
                    .estate_debug(false, false)
                    .unwrap()
                    .wait()
                    .await
                    .unwrap(),
                "a refused agent leaves the worker alone"
            );
            if tokio::time::Instant::now() >= deadline {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// The frame's model and scripts value once the routed request has landed:
    /// polled, because the closure answers on the circuit's own task and the
    /// write runs on the frame thread.
    ///
    /// "Landed" here is the request's **first** half only — the stored write.
    /// The circuit task issues the second (`estate_debug`) after this reply,
    /// so a caller that needs the worker's state waits for it with
    /// [`physics_flag_reaches`] or [`physics_flag_held`] rather than reading
    /// the flag once from here.
    async fn landed(frame: &Arc<TerrainFrame>) -> (ferroan_scene::RegionInfoModel, bool) {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
        loop {
            let state = frame.region_info_state().unwrap().wait().await.unwrap();
            if state.0.settings.disable_physics {
                return state;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "the routed request never landed"
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// Q739: the terrain-brush fixture's gate rows, replayed against the
    /// region's own staff gate. Every one of the fixture's cases records the
    /// pin's two `CanIssueEstateCommand` verdicts for its actor — the
    /// packet's `false` flag (`LLClientView.cs` 11236, the manager fold) and
    /// the handler's `true` flag (`TerrainModule.cs` 1551, the owner fold) —
    /// and the bake closes on the pair's split: a manager who is neither the
    /// owner nor an administrator passes the packet's gate and writes
    /// nothing. The replay builds one gate per row from the ini the oracle
    /// gave the pin's module — `[Permissions] allow_grid_gods=true` on every
    /// row (the oracle's `Settings` record), `serverside_object_permissions=
    /// false` under the bypass key, the module disabled under `NoModule` —
    /// with the case's own account level noted, and asserts both verdicts.
    #[test]
    fn the_terrain_bake_fixture_gate_rows_match_the_region_gates() {
        #[derive(serde::Deserialize)]
        struct Fixture {
            revision: String,
            users: Users,
            cases: Vec<Row>,
        }

        #[derive(serde::Deserialize)]
        struct Users {
            #[serde(rename = "estateOwner")]
            estate_owner: String,
            manager: String,
            #[serde(rename = "parcelOwner")]
            parcel_owner: String,
            stranger: String,
        }

        #[derive(serde::Deserialize)]
        struct Row {
            observed: Observed,
        }

        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Observed {
            id: String,
            actor: String,
            user_level: i32,
            estate_managers: bool,
            bypass: bool,
            no_module: bool,
            gates: Gates,
        }

        #[derive(serde::Deserialize)]
        struct Gates {
            manager: bool,
            owner: bool,
        }

        let text = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/terrain-brush/observations.json"),
        )
        .expect("the terrain-brush fixture reads");
        let fixture: Fixture =
            serde_json::from_str(&text).expect("the terrain-brush fixture parses");
        assert_eq!(
            fixture.revision, "7dbaf74dd6d4c520d31875b7e37a31fade29323a",
            "the fixture was generated at the row's pin"
        );
        let regions = Config::parse(
            "[Ferroan Test]\nRegionUUID=00000000-0000-0000-0000-000000000074\n\
             Location=1000,1001\nInternalAddress=127.0.0.1\nInternalPort=9100\n\
             ExternalHostName=127.0.0.1\n",
        )
        .unwrap();
        let manager = Uuid::parse_str(&fixture.users.manager).expect("the manager parses");
        let mut closing = 0;
        for row in &fixture.cases {
            let observed = &row.observed;
            let id = observed.id.as_str();
            // The oracle's `ActorId` switch: the fixture's actor names are
            // its own account constants.
            let actor = Uuid::parse_str(match observed.actor.as_str() {
                "estate-owner" => &fixture.users.estate_owner,
                "manager" => &fixture.users.manager,
                "owner" => &fixture.users.parcel_owner,
                "stranger" => &fixture.users.stranger,
                other => panic!("{id}: unknown actor {other}"),
            })
            .expect("the fixture's actor id parses");
            // `NoModule` is the oracle's unregistered module: the pin's
            // facade finds no handler and answers true to both flags
            // (`Scene.Permissions.cs` 867-880), which is the config's
            // disabled-module reading here.
            let module = if observed.no_module {
                "[Startup]\nSecurePermissionsLoading=false\n\
                 [Modules]\nSetup_DefaultPermissionsModule=disabled\n"
            } else {
                ""
            };
            let server = Config::parse(&format!(
                "[Network]\nbind_ip_address=127.0.0.1\nhttp_listener_port=9000\n\
                 [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
                 [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
                 [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
                 [Map]\nGenerateMaptiles=false\n\
                 [Estates]\nDefaultEstateOwnerUUID={estate}\n\
                 [Permissions]\nallow_grid_gods=true\n\
                 serverside_object_permissions={serverside}\n\
                 {module}",
                estate = fixture.users.estate_owner,
                serverside = !observed.bypass,
            ))
            .expect("the row's config parses");
            let config = RegionConfig::from_configs(&server, &regions)
                .unwrap_or_else(|error| panic!("{id}: the row's config reads: {error}"));
            let mut gate = StaffGate::from_config(&config);
            if observed.estate_managers {
                gate.set_managers(vec![manager]);
            }
            if observed.user_level > 0 {
                gate.note_level(actor, observed.user_level);
            }
            assert_eq!(
                gate.can_issue_estate_command(actor),
                observed.gates.manager,
                "{id}: the packet's gate (LLClientView.cs 11236)"
            );
            assert_eq!(
                gate.can_issue_owner_estate_command(actor),
                observed.gates.owner,
                "{id}: the handler's gate (TerrainModule.cs 1551)"
            );
            if observed.gates.manager && !observed.gates.owner {
                closing += 1;
            }
        }
        assert!(
            closing >= 1,
            "the fixture carries the row's closing case: a manager who passes \
             the packet's gate and fails the handler's"
        );
    }

    /// Q739: the shipped `bake_terrain` over a real frame — the two gates in
    /// the pin's order, then the inbound post that carries the row write.
    /// The estate owner's bake hands the frame thread a `Baked` job carrying
    /// the live map's cells, the row write the store worker performs. The
    /// manager — the row's closing case — passes the packet's gate (asserted
    /// here, so the pair below is the split and not a shared refusal) and
    /// fails the handler's: the pin's `if` has no `else`, so the region
    /// answers the `Applied` the pin's silent return leaves the connection
    /// with, and no job rides. The stranger fails the packet's gate itself.
    /// The end-to-end wire is
    /// `a_260_terrain_bake_packet_moves_the_baked_baseline_through_the_dispatch_closure`.
    #[tokio::test]
    async fn the_bake_helper_hands_the_owner_a_row_job_and_nothing_for_the_managers() {
        let owner = Uuid::from_u128(0x7390_0001);
        let manager = Uuid::from_u128(0x7390_0002);
        let stranger = Uuid::from_u128(0x7390_0003);
        let mut gate = estate_gate(owner);
        gate.set_managers(vec![manager]);

        let map = ferroan_scene::Heightmap::from_cells(32, 32, vec![18.0; 32 * 32]);
        let frame = TerrainFrame::start(map).unwrap();
        let mut inbox = frame
            .terrain_inbox()
            .expect("a fresh frame's terrain inbox is untaken");

        // The startup baseline: the pin's no-row fallback (`UpdateBakedMap`
        // 752-758) copies the loaded map while the store's row is absent.
        let baseline = frame
            .baked_terrain()
            .unwrap()
            .wait()
            .await
            .unwrap()
            .expect("the frame thread's startup copy");
        assert_eq!(
            baseline.cells(),
            [18.0; 32 * 32].as_slice(),
            "the fresh frame's baseline is the live map's copy"
        );

        // The estate owner: both gates admit, the post queues, the job rides.
        assert!(
            gate.can_issue_estate_command(owner),
            "the owner passes the packet's gate"
        );
        assert!(
            gate.can_issue_owner_estate_command(owner),
            "the owner passes the handler's"
        );
        let answer = bake_terrain(&frame, gate.clone(), owner);
        assert!(
            matches!(answer, SceneAnswer::Ready(Ok(SceneReply::Applied))),
            "the owner's bake answers the pin's silence with Applied"
        );
        let job = tokio::time::timeout(Duration::from_secs(10), inbox.recv())
            .await
            .expect("the owner's bake handed a row job")
            .expect("the queue is open");
        let ferroan_scene::TerrainSaveJob::Baked(stored) = job else {
            panic!("the owner's bake handed a job that is not the baked row's");
        };
        assert_eq!(
            stored.cells(),
            [18.0; 32 * 32].as_slice(),
            "the job carries the live map's cells"
        );

        // The manager: the packet's gate admits (11236) and the handler's
        // refuses (1551). The write the pin does not make, the region does
        // not make either.
        assert!(
            gate.can_issue_estate_command(manager),
            "the manager passes the packet's gate"
        );
        assert!(
            !gate.can_issue_owner_estate_command(manager),
            "the manager fails the handler's"
        );
        let answer = bake_terrain(&frame, gate.clone(), manager);
        assert!(
            matches!(answer, SceneAnswer::Ready(Ok(SceneReply::Applied))),
            "the refused bake answers Applied like the pin's silent return"
        );
        let arrived = tokio::time::timeout(Duration::from_millis(500), inbox.recv()).await;
        assert!(
            arrived.is_err(),
            "the manager's bake handed no row job: {arrived:?}"
        );

        // The stranger: the packet's gate itself refuses (11236), before the
        // parameter is even read.
        assert!(!gate.can_issue_estate_command(stranger));
        assert!(!gate.can_issue_owner_estate_command(stranger));
        let answer = bake_terrain(&frame, gate, stranger);
        assert!(
            matches!(answer, SceneAnswer::Ready(Ok(SceneReply::Applied))),
            "the refused bake answers Applied like the pin's silent return"
        );
        let arrived = tokio::time::timeout(Duration::from_millis(500), inbox.recv()).await;
        assert!(
            arrived.is_err(),
            "the stranger's bake handed no row job: {arrived:?}"
        );
    }

    /// Q739 end to end: a real 260 `terrain`/`bake` packet on an admitted
    /// circuit reaches the frame through the login-scene closure
    /// `dispatch_circuits` installs, the way Q741's `setregiondebug` does.
    /// The estate owner's bake moves the frame's baked baseline from the
    /// stored row's install to the live map's copy — the `UpdateBakedMap`
    /// (752-759) the pin's delegate runs — and a stranger's, refused at the
    /// packet's gate (11236), leaves the baseline standing across a held
    /// window, a refusal being the absence of a write.
    ///
    /// The manager fold (the packet's gate admits, the handler's refuses) has
    /// no harness seat: the harness's gate carries no managers and its config
    /// names none. The fixture's gate rows and
    /// `the_bake_helper_hands_the_owner_a_row_job_and_nothing_for_the_managers`
    /// carry that split.
    #[tokio::test]
    async fn a_260_terrain_bake_packet_moves_the_baked_baseline_through_the_dispatch_closure() {
        use ferroan_protocol::msgs::{EstateOwnerMessage, estate_owner_message::ParamList};

        let map = ferroan_scene::Heightmap::from_cells(32, 32, vec![18.0; 32 * 32]);
        let frame = Arc::new(TerrainFrame::start(map).unwrap());
        let mut harness = Harness::with_scene(
            false,
            false,
            false,
            None,
            Duration::from_secs(120),
            Some(Arc::clone(&frame)),
            GodAccount::plain(),
        )
        .await;
        let owner = harness.admit(false, false).await;
        let socket = open(&harness, owner).await;
        movement(&socket, owner, 2).await;
        wait_arrival(&socket).await;

        // A stored row stands in for the region's load: the baseline the
        // bake must move, installed the way `load_terrain` installs the
        // store's `bakedterrain` row.
        let row = ferroan_scene::Heightmap::from_cells(32, 32, vec![20.0; 32 * 32]);
        frame.set_baked_terrain(row).unwrap().wait().await.unwrap();
        let installed = frame
            .baked_terrain()
            .unwrap()
            .wait()
            .await
            .unwrap()
            .expect("the stored row's baseline");
        assert_eq!(
            installed.cells(),
            [20.0; 32 * 32].as_slice(),
            "the harness frame holds the row's baseline before the packet"
        );

        let mut message = EstateOwnerMessage::default();
        message.method_data.method = b"terrain".to_vec();
        message.param_list.push(ParamList {
            parameter: b"bake".to_vec(),
        });
        message.agent_data.agent_id = owner.agent_id;
        message.agent_data.session_id = owner.session_id;
        send(&socket, &message, 3).await;

        // The baseline moves to the live map's copy: polled, because the
        // packet travels through the circuit task and the write runs on the
        // frame thread.
        let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
        loop {
            let baked = frame
                .baked_terrain()
                .unwrap()
                .wait()
                .await
                .unwrap()
                .expect("the bake leaves a baseline");
            if baked.cells() == [18.0; 32 * 32].as_slice() {
                break;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "the owner's bake never moved the baseline"
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }

        // A distinct baseline goes back in before the stranger's packet: the
        // owner's bake leaves the baseline as the live map's copy (flat 18),
        // so a wrongly admitted stranger bake would install the very same
        // cells and the hold below would read an admission as a refusal.
        // With the distinct row installed, an admitted stranger bake replaces
        // 20.0 with the live map's 18.0 and the hold reddens.
        let distinct = ferroan_scene::Heightmap::from_cells(32, 32, vec![20.0; 32 * 32]);
        frame
            .set_baked_terrain(distinct)
            .unwrap()
            .wait()
            .await
            .unwrap();

        // A stranger's packet under the same words: the packet's gate
        // refuses it (11236) and the installed row stands. Held across a
        // window rather than read once, as `region_debug_held` holds: the
        // refused packet could otherwise land behind this read.
        let stranger = harness.admit_other().await;
        let other = open(&harness, stranger).await;
        movement(&other, stranger, 2).await;
        wait_arrival(&other).await;
        message.agent_data.agent_id = stranger.agent_id;
        message.agent_data.session_id = stranger.session_id;
        send(&other, &message, 4).await;
        let deadline = tokio::time::Instant::now() + Duration::from_millis(500);
        loop {
            let baked = frame
                .baked_terrain()
                .unwrap()
                .wait()
                .await
                .unwrap()
                .expect("the refused bake leaves the baseline standing");
            assert_eq!(
                baked.cells(),
                [20.0; 32 * 32].as_slice(),
                "a refused bake moves nothing: an admitted stranger's bake \
                 would replace the installed row with the live map's copy"
            );
            if tokio::time::Instant::now() >= deadline {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        harness.finish().await.unwrap();
    }

    /// Q737 end to end: a real 260 `terrain`/`download filename` packet on an
    /// admitted circuit reaches the frame through the login-scene closure
    /// `dispatch_circuits` installs, the way Q739's `terrain`/`bake` does, and
    /// the packet's gate (`LLClientView.cs` 11236) is the only thing between a
    /// connected client and the region's own terrain — `HandleTerrainRequest`
    /// (1858-1891) runs no further one. The estate owner's packet saves the
    /// region's terrain, answers the written alert (1885) and opens the transfer
    /// with the packet that names the registered key (1890); a stranger's,
    /// refused before any parameter is read, answers nothing at all — the pin's
    /// silent return at 11262 — and the region saves and registers nothing for
    /// it.
    ///
    /// The registration is witnessed through the opening packet's `SimFilename`
    /// and not through the Xfer module's own readout, which the frame keeps
    /// private: the packet names the file the module registered, so what the
    /// viewer receives is what the row's evidence describes.
    #[tokio::test]
    async fn a_260_terrain_download_packet_answers_the_owner_and_nothing_for_a_stranger() {
        use ferroan_protocol::msgs::estate_owner_message::ParamList;
        use ferroan_protocol::msgs::{AlertMessage, EstateOwnerMessage, InitiateDownload};

        // A region the LLRAW row saves: 21.0 is a height the lookup table holds
        // exactly, and 32×32 keeps the body at 13312 bytes, under every bound
        // the Xfer module holds.
        let map = ferroan_scene::Heightmap::from_cells(32, 32, vec![21.0; 32 * 32]);
        let frame = Arc::new(TerrainFrame::start(map).unwrap());
        let mut harness = Harness::with_scene(
            false,
            false,
            false,
            None,
            Duration::from_secs(120),
            Some(Arc::clone(&frame)),
            GodAccount::plain(),
        )
        .await;
        let owner = harness.admit(false, false).await;
        let socket = open(&harness, owner).await;
        movement(&socket, owner, 2).await;
        wait_arrival(&socket).await;

        let mut message = EstateOwnerMessage::default();
        message.method_data.method = b"terrain".to_vec();
        message.param_list.push(ParamList {
            parameter: b"download filename".to_vec(),
        });
        message.param_list.push(ParamList {
            parameter: b"my terrain".to_vec(),
        });
        message.agent_data.agent_id = owner.agent_id;
        message.agent_data.session_id = owner.session_id;
        send(&socket, &message, 3).await;

        let (text, _reliable, _zerocoded, _info, _id) = recv_alert(&socket).await;
        assert_eq!(
            text, "Terrain file written, starting download...",
            "1885's alert is the first thing the viewer is told"
        );

        // The opening packet, in the order the pin writes it: the alert above
        // (1885), then the registration (1887), then this (1890).
        let download = {
            let mut bytes = [0; 4096];
            tokio::time::timeout(Duration::from_secs(10), async {
                loop {
                    let len = socket.recv(&mut bytes).await.unwrap();
                    let packet = parse_packet(&bytes[..len]).unwrap();
                    if packet.id == InitiateDownload::ID {
                        break packet.decode::<InitiateDownload>().unwrap();
                    }
                }
            })
            .await
            .expect("the download opens a transfer for the viewer that asked")
        };
        assert_eq!(
            download.agent_data.agent_id, owner.agent_id,
            "1890's `AgentData.AgentID` is the agent that asked"
        );
        assert_eq!(
            download.file_data.viewer_filename,
            b"my terrain\0".to_vec(),
            "the viewer's own file name, terminator included"
        );
        let key = ferroan_protocol::field_str(&download.file_data.sim_filename);
        assert_eq!(
            Uuid::parse_str(&key)
                .expect("the registered key is a UUID")
                .get_version_num(),
            4,
            "1886's `(UUID.Random())` is a version 4"
        );
        assert_ne!(
            key, "my terrain",
            "the download's own file is not the viewer's name"
        );

        // A stranger under the same words: the packet's gate refuses it (11236)
        // before it reads a parameter, and the case returns silently (11262).
        // Held across the window the admitted packet above took, so a wrongly
        // admitted stranger lands inside it.
        let stranger = harness.admit_other().await;
        let other = open(&harness, stranger).await;
        movement(&other, stranger, 2).await;
        wait_arrival(&other).await;
        message.agent_data.agent_id = stranger.agent_id;
        message.agent_data.session_id = stranger.session_id;
        send(&other, &message, 3).await;
        let mut answers = Vec::new();
        let _ = tokio::time::timeout(Duration::from_secs(3), async {
            let mut bytes = [0; 4096];
            loop {
                let len = other.recv(&mut bytes).await.unwrap();
                let packet = parse_packet(&bytes[..len]).unwrap();
                if packet.id == AlertMessage::ID || packet.id == InitiateDownload::ID {
                    answers.push(packet.id);
                    break;
                }
            }
        })
        .await;
        assert!(
            answers.is_empty(),
            "the gate's silent return answered with {answers:?}"
        );
        harness.finish().await.unwrap();
    }

    /// The dispatcher's own arm for the download (Q737): the packet's gate runs
    /// in the login-scene closure `dispatch_circuits` installs, which a direct
    /// reach does not carry, so the arm keeps the match exhaustive and refuses
    /// — the answer Q739's bake and Q741's debug give the same way. Were it to
    /// queue the post instead, the region would save its terrain and offer it to
    /// a caller that never passed a gate.
    #[tokio::test]
    async fn a_direct_terrain_download_call_is_refused_by_the_dispatcher() {
        let frame = TerrainFrame::start_without_map().unwrap();
        let agent = Uuid::from_u128(737);
        let result = scene_call(
            &frame,
            agent,
            SceneCall::RequestTerrain("my terrain".to_owned()),
        )
        .reply()
        .await;
        assert!(
            matches!(result, Err(SceneRefused)),
            "the direct reach refuses rather than queues the post: {result:?}"
        );
    }

    /// Q738 end to end: a real 260 `terrain`/`upload filename` packet on an
    /// admitted circuit reaches the frame through the login-scene closure
    /// `dispatch_circuits` installs, and the packet's gate
    /// (`LLClientView.cs` 11236) is the only thing between a connected client
    /// and the region's one upload place — `HandleUploadTerrain`
    /// (`EstateManagementModule.cs` 1826-1856) runs no gate of its own, unlike
    /// the bake's `TerrainModule.cs` 1551. The estate owner's packet begins the
    /// transfer and answers it with the `RequestXfer` that opens it (1849,
    /// built by `SendXferRequest` 6047-6057); a stranger's, refused before any
    /// parameter is read, answers nothing at all — the pin's silent return at
    /// 11262 — and holds no place, so the owner's upload above is untouched.
    ///
    /// The region runs without a terrain map: the ask is decided before the
    /// load, and the no-map path is the frame's own witness
    /// (`frame/tests/terrain_upload.rs`). What this test adds is the gate and
    /// the route, which neither of those can see.
    #[tokio::test]
    async fn a_260_terrain_upload_packet_answers_the_owner_and_nothing_for_a_stranger() {
        use ferroan_protocol::msgs::estate_owner_message::ParamList;
        use ferroan_protocol::msgs::{AlertMessage, EstateOwnerMessage, RequestXfer};

        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let mut harness = Harness::with_scene(
            false,
            false,
            false,
            None,
            Duration::from_secs(120),
            Some(Arc::clone(&frame)),
            GodAccount::plain(),
        )
        .await;
        let owner = harness.admit(false, false).await;
        let socket = open(&harness, owner).await;
        movement(&socket, owner, 2).await;
        wait_arrival(&socket).await;

        let mut message = EstateOwnerMessage::default();
        message.method_data.method = b"terrain".to_vec();
        message.param_list.push(ParamList {
            parameter: b"upload filename".to_vec(),
        });
        message.param_list.push(ParamList {
            parameter: b"my terrain.raw".to_vec(),
        });
        message.agent_data.agent_id = owner.agent_id;
        message.agent_data.session_id = owner.session_id;
        send(&socket, &message, 3).await;

        let ask = {
            let mut bytes = [0; 4096];
            tokio::time::timeout(Duration::from_secs(10), async {
                loop {
                    let len = socket.recv(&mut bytes).await.unwrap();
                    let packet = parse_packet(&bytes[..len]).unwrap();
                    if packet.id == RequestXfer::ID {
                        break packet.decode::<RequestXfer>().unwrap();
                    }
                }
            })
            .await
            .expect("the upload opens a transfer for the viewer that asked")
        };
        assert_eq!(
            ferroan_protocol::field_str(&ask.xfer_id.filename),
            "my terrain.raw",
            "1844's `clientFileName`, through `Utils.StringToBytes` (81)"
        );
        assert_eq!(
            ask.xfer_id.id,
            ferroan_scene::xfer_upload::FIRST_XFER_ID,
            "`Util.GetNextXferID`'s first id (`Util.cs` 159, 691-700)"
        );

        // A stranger under the same words: the packet's gate refuses it (11236)
        // before it reads a parameter, and the case returns silently (11262).
        // Held across the window the admitted packet above took, so a wrongly
        // admitted stranger lands inside it, and the owner's place is still
        // held — 1853's refusal is the owner's to hear, not the stranger's.
        let stranger = harness.admit_other().await;
        let other = open(&harness, stranger).await;
        movement(&other, stranger, 2).await;
        wait_arrival(&other).await;
        message.agent_data.agent_id = stranger.agent_id;
        message.agent_data.session_id = stranger.session_id;
        send(&other, &message, 3).await;
        let mut answers = Vec::new();
        let _ = tokio::time::timeout(Duration::from_secs(3), async {
            let mut bytes = [0; 4096];
            loop {
                let len = other.recv(&mut bytes).await.unwrap();
                let packet = parse_packet(&bytes[..len]).unwrap();
                if packet.id == AlertMessage::ID || packet.id == RequestXfer::ID {
                    answers.push(packet.id);
                    break;
                }
            }
        })
        .await;
        assert!(
            answers.is_empty(),
            "the gate's silent return answered with {answers:?}"
        );
        harness.finish().await.unwrap();
    }

    /// The dispatcher's own arm for the upload (Q738): the packet's gate runs
    /// in the login-scene closure `dispatch_circuits` installs, which a direct
    /// reach does not carry, so the arm keeps the match exhaustive and refuses
    /// — the answer Q737's download, Q739's bake and Q741's debug give the same
    /// way. Were it to queue the post instead, the region would open a transfer
    /// and hold its one upload place for a caller that never passed a gate.
    #[tokio::test]
    async fn a_direct_terrain_upload_call_is_refused_by_the_dispatcher() {
        let frame = TerrainFrame::start_without_map().unwrap();
        let agent = Uuid::from_u128(738);
        let result = scene_call(
            &frame,
            agent,
            SceneCall::UploadTerrain("my terrain.raw".to_owned()),
        )
        .reply()
        .await;
        assert!(
            matches!(result, Err(SceneRefused)),
            "the direct reach refuses rather than queues the post: {result:?}"
        );
    }

    /// The (260) read's production routing: a `getinfo` packet on an admitted
    /// circuit that may issue estate commands reaches the frame through the
    /// login-scene closure `dispatch_circuits` installs, and the viewer that
    /// asked gets the whole reply on its own socket — the `estateupdateinfo`
    /// packet with both of its ids nil (`LLClientView.cs` 6698-6701) and the
    /// four `setaccess` lists carrying the asker's id and the session the
    /// circuit stamps (6518-6519). A stranger's packet reaches the same closure
    /// and gets nothing at all, the silent return at 11029.
    ///
    /// Neither end of the pair covers the arm that joins them: the client's
    /// `estate_info_request_posts_the_invoice` posts the call into a recording
    /// scene, and the frame's
    /// `the_estate_floater_reaches_only_the_client_that_asked` builds the
    /// packets without a circuit. Deleting the gate arm would leave both green
    /// while production answered a stranger's `getinfo` with the region's
    /// estate.
    #[tokio::test]
    async fn a_260_getinfo_packet_replies_through_the_dispatch_closure() {
        use ferroan_protocol::msgs::EstateOwnerMessage;

        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let mut harness = Harness::with_scene(
            false,
            false,
            false,
            None,
            Duration::from_secs(120),
            Some(frame),
            GodAccount::plain(),
        )
        .await;
        let owner = harness.admit(false, false).await;
        let socket = open(&harness, owner).await;
        movement(&socket, owner, 2).await;
        wait_arrival(&socket).await;

        // The request's method name is `getinfo`
        // (`estate_owner_message::estate_info_invoice`); the reply's first
        // packet is the `estateupdateinfo` one.
        let mut message = EstateOwnerMessage::default();
        message.method_data.method = b"getinfo\0".to_vec();
        message.method_data.invoice = Uuid::from_u128(0xe1);
        message.agent_data.agent_id = owner.agent_id;
        message.agent_data.session_id = owner.session_id;
        send(&socket, &message, 4).await;

        let replies = floater_datagrams(&socket, 5).await;
        // The measured bytes and not the constants the builder writes: this test
        // reads the reply off a real socket, so comparing it with the value
        // `estate_floater` put there would pass whatever those held. The pin's
        // `Utils.StringToBytes` appends the terminator (6701 and 6521), so the
        // wire carries `11` over seventeen bytes and `0a` over ten, which is
        // what the fixture's two `reencoded` rows read at the method's offset.
        assert_eq!(
            replies[0].method_data.method,
            b"estateupdateinfo\0".to_vec()
        );
        assert_eq!(replies[0].method_data.invoice, Uuid::from_u128(0xe1));
        assert_eq!(replies[0].agent_data.agent_id, Uuid::nil(), "6698-6701");
        assert_eq!(replies[0].agent_data.session_id, Uuid::nil(), "6698-6701");
        let methods: Vec<Vec<u8>> = replies[1..]
            .iter()
            .map(|reply| reply.method_data.method.clone())
            .collect();
        let lists: Vec<u8> = b"setaccess\0".to_vec();
        assert!(
            methods.iter().all(|method| **method == lists),
            "the four lists follow the detail packet"
        );
        for reply in &replies[1..] {
            assert_eq!(reply.agent_data.agent_id, owner.agent_id, "6518");
            assert_eq!(
                reply.agent_data.session_id, owner.session_id,
                "the circuit stamps it"
            );
            assert_eq!(reply.method_data.invoice, Uuid::from_u128(0xe1));
        }

        // A stranger's `getinfo` answers nothing at all: no packet, no alert.
        let stranger = harness.admit_other().await;
        let other = open(&harness, stranger).await;
        movement(&other, stranger, 2).await;
        wait_arrival(&other).await;
        message.agent_data.agent_id = stranger.agent_id;
        message.agent_data.session_id = stranger.session_id;
        send(&other, &message, 3).await;
        assert_eq!(
            floater_datagrams_quiet(&other).await,
            0,
            "a refused agent gets no reply at all"
        );
        harness.finish().await.unwrap();
    }

    /// The (260) `simulatormessage`'s production routing (Q664): a blue-box
    /// packet on an admitted circuit that may issue estate commands reaches
    /// the frame through the login-scene closure `dispatch_circuits`
    /// installs, and every root client in the region — the sender included —
    /// gets the text on its own socket as a non-modal `AgentAlertMessage`,
    /// the walk `SendNotificationToUsersInRegion` reaches
    /// (`DialogModule.cs` 189-195) carrying `SendAgentAlertMessage`'s text
    /// rules (`LLClientView.cs` 3232-3244): the "/" the method prepends, the
    /// receiving viewer's own agent id, and the field the pin's recording
    /// carries (`fixtures/alert-bytes`' `StringToBytes256` rule — content
    /// plus the terminator).
    ///
    /// The stranger's half runs first, before any alert exists on either
    /// socket: the reliable alert retransmits every 100 ms until acknowledged,
    /// and a quiet window after the fan-out would count the retransmissions
    /// instead of the refusal. A stranger's packet reaches the same closure
    /// and alerts no one — the silent return at 11166, and the same at 11176
    /// for the estate message — and the owner hears nothing of either, which
    /// is the fan-out's other half: the walk runs or it does not, per gate.
    #[tokio::test]
    async fn a_260_simulatormessage_packet_alerts_every_root_through_the_dispatch_closure() {
        use ferroan_protocol::msgs::EstateOwnerMessage;

        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let mut harness = Harness::with_scene(
            false,
            false,
            false,
            None,
            Duration::from_secs(120),
            Some(frame),
            GodAccount::plain(),
        )
        .await;
        let owner = harness.admit(false, false).await;
        let socket = open(&harness, owner).await;
        movement(&socket, owner, 2).await;
        wait_arrival(&socket).await;
        // The second root: it holds no estate command, and the walk reaches
        // it anyway — `ForEachRootClient` reads no permission.
        let other = harness.admit_other().await;
        let other_socket = open(&harness, other).await;
        movement(&other_socket, other, 2).await;
        wait_arrival(&other_socket).await;

        let mut message = EstateOwnerMessage::default();
        message.agent_data.agent_id = other.agent_id;
        message.agent_data.session_id = other.session_id;

        // The stranger first: its refusal must leave both sockets without a
        // single alert, and nothing has been sent yet to retransmit. Both
        // cases gate the same way — 11166 for the simulator message, 11176
        // for the estate message — so both are refused, and the owner hears
        // nothing of either: the walk runs or it does not, per gate.
        message.method_data.method = b"simulatormessage".to_vec();
        for parameter in [
            "ignored",
            "ignored",
            "00000000-0000-0000-0000-00000000002b\0",
            "Stranger\0",
            "The estate meeting starts\0",
        ] {
            message
                .param_list
                .push(ferroan_protocol::msgs::estate_owner_message::ParamList {
                    parameter: parameter.as_bytes().to_vec(),
                });
        }
        send(&other_socket, &message, 3).await;
        message.method_data.method = b"instantmessage".to_vec();
        message.param_list.clear();
        for parameter in ["Stranger\0", "The estate meeting starts\0"] {
            message
                .param_list
                .push(ferroan_protocol::msgs::estate_owner_message::ParamList {
                    parameter: parameter.as_bytes().to_vec(),
                });
        }
        send(&other_socket, &message, 4).await;
        assert_eq!(
            alert_datagrams_quiet(&socket).await,
            0,
            "the owner hears nothing of the stranger's blue-boxes"
        );
        assert_eq!(
            alert_datagrams_quiet(&other_socket).await,
            0,
            "the stranger hears nothing of its own"
        );

        // The owner's packet: the walk to both roots.
        message.param_list.clear();
        message.agent_data.agent_id = owner.agent_id;
        message.agent_data.session_id = owner.session_id;
        message.method_data.method = b"simulatormessage".to_vec();
        for parameter in [
            "ignored",
            "ignored",
            "00000000-0000-0000-0000-00000000002b\0",
            "Region Owner\0",
            "The estate meeting starts\0",
        ] {
            message
                .param_list
                .push(ferroan_protocol::msgs::estate_owner_message::ParamList {
                    parameter: parameter.as_bytes().to_vec(),
                });
        }
        send(&socket, &message, 5).await;

        let expected = b"/The estate meeting starts\0".to_vec();
        for (expect, sock) in [(owner, &socket), (other, &other_socket)] {
            let alerts = alert_datagrams(sock, 1).await;
            assert_eq!(alerts.len(), 1, "one alert to each root");
            assert_eq!(
                alerts[0].agent_data.agent_id, expect.agent_id,
                "the receiving viewer's own id (3240)"
            );
            assert!(
                !alerts[0].alert_data.modal,
                "SendAgentAlertMessage(message, false)"
            );
            assert_eq!(
                alerts[0].alert_data.message, expected,
                "3237-3241: the slash, the text and the terminator — the \
                 recording's rule for the field"
            );
        }
        harness.finish().await.unwrap();
    }

    /// The (260) `instantmessage`'s production routing (Q664): the raise
    /// reaches the estate handler's local half — `TriggerEstateMessage`
    /// (`EstateManagementModule.cs` 1627-1631, 2407-2410) fires
    /// `OnEstateMessage`, whose one subscriber is `on_estate_message` (Q663)
    /// — and the delivery is the same root walk, the same bytes as
    /// `simulatormessage`'s. The short form is the one the viewer's estate
    /// floater sends: two blocks, the name and the text, the sender the
    /// circuit's own agent (11187), which the delivery drops as the pin's
    /// `SendNotificationToUsersInRegion` drops both from-fields.
    #[tokio::test]
    async fn a_260_instantmessage_packet_raises_the_estate_message_through_the_dispatch_closure() {
        use ferroan_protocol::msgs::EstateOwnerMessage;

        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let mut harness = Harness::with_scene(
            false,
            false,
            false,
            None,
            Duration::from_secs(120),
            Some(frame),
            GodAccount::plain(),
        )
        .await;
        let owner = harness.admit(false, false).await;
        let socket = open(&harness, owner).await;
        movement(&socket, owner, 2).await;
        wait_arrival(&socket).await;
        let other = harness.admit_other().await;
        let other_socket = open(&harness, other).await;
        movement(&other_socket, other, 2).await;
        wait_arrival(&other_socket).await;

        let mut message = EstateOwnerMessage::default();
        message.method_data.method = b"instantmessage".to_vec();
        message.agent_data.agent_id = owner.agent_id;
        message.agent_data.session_id = owner.session_id;
        for parameter in ["Region Owner\0", "The estate meeting starts\0"] {
            message
                .param_list
                .push(ferroan_protocol::msgs::estate_owner_message::ParamList {
                    parameter: parameter.as_bytes().to_vec(),
                });
        }
        send(&socket, &message, 4).await;

        let expected = b"/The estate meeting starts\0".to_vec();
        for (expect, sock) in [(owner, &socket), (other, &other_socket)] {
            let alerts = alert_datagrams(sock, 1).await;
            assert_eq!(alerts.len(), 1, "the raise alerts every root");
            assert_eq!(alerts[0].agent_data.agent_id, expect.agent_id);
            assert!(!alerts[0].alert_data.modal);
            assert_eq!(
                alerts[0].alert_data.message, expected,
                "the message alone: the walk drops the two from-fields"
            );
        }
        harness.finish().await.unwrap();
    }

    /// The estate module off (Q664): `[Estates]` naming another handler
    /// leaves the pin's `m_enabled` false, `RegionLoaded` never subscribes
    /// the local half (`EstateModule.cs` 117-127) and the `instantmessage`
    /// raise meets an empty delegate chain — silence, while the gate still
    /// passes, so the difference is the subscription and not the staff
    /// state. The `simulatormessage` path does not run through the event:
    /// `EstateManagementModule` is a core module, its two subscriptions
    /// (2347-2348) are unconditional, and its alert still goes out. The
    /// asymmetry is the pin's own and this test is its witness.
    ///
    /// The quiet half runs before any alert exists on the socket, for the
    /// retransmission reason the `simulatormessage` routing test records.
    #[tokio::test]
    async fn the_estate_module_off_silences_the_raise_and_not_the_simulator_message() {
        use ferroan_protocol::msgs::EstateOwnerMessage;

        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let mut harness = Harness::with_scene_and_settings(
            false,
            false,
            false,
            None,
            Duration::from_secs(120),
            Some(frame),
            GodAccount::plain(),
            "[Estates]\nEstateCommunicationsHandler=Some Other Handler\n".to_owned(),
        )
        .await;
        let owner = harness.admit(false, false).await;
        let socket = open(&harness, owner).await;
        movement(&socket, owner, 2).await;
        wait_arrival(&socket).await;

        let mut message = EstateOwnerMessage::default();
        message.method_data.method = b"instantmessage".to_vec();
        message.agent_data.agent_id = owner.agent_id;
        message.agent_data.session_id = owner.session_id;
        for parameter in ["Region Owner\0", "The estate meeting starts\0"] {
            message
                .param_list
                .push(ferroan_protocol::msgs::estate_owner_message::ParamList {
                    parameter: parameter.as_bytes().to_vec(),
                });
        }
        send(&socket, &message, 4).await;
        assert_eq!(
            alert_datagrams_quiet(&socket).await,
            0,
            "the raise's event has no subscriber: RegionLoaded never ran the \
             subscription (EstateModule.cs 117-127)"
        );

        // The core module's path is untouched by the section.
        message.method_data.method = b"simulatormessage".to_vec();
        message.param_list.clear();
        for parameter in [
            "ignored",
            "ignored",
            "00000000-0000-0000-0000-00000000002b\0",
            "Region Owner\0",
            "The estate meeting starts\0",
        ] {
            message
                .param_list
                .push(ferroan_protocol::msgs::estate_owner_message::ParamList {
                    parameter: parameter.as_bytes().to_vec(),
                });
        }
        send(&socket, &message, 5).await;
        let alerts = alert_datagrams(&socket, 1).await;
        assert_eq!(alerts.len(), 1, "the core module's alert still goes out");
        assert_eq!(
            alerts[0].alert_data.message,
            b"/The estate meeting starts\0".to_vec()
        );
        harness.finish().await.unwrap();
    }

    /// The (260) delta helper: the gate's silent return, and the queue into
    /// the frame. A refused agent answers its `Applied` and queues nothing;
    /// the owner's delta queues the `setaccess` reply on the owner's feed,
    /// with the frame's default estate id (no model installed), and the
    /// mirror takes the committed list — which the gate's own later read
    /// also sees, the shared identities' proof. The frame's periodic sends
    /// share the feed, so the answer is read by variant.
    #[test]
    fn the_estate_access_delta_helper_gates_and_queues() {
        use ferroan_client::EstateAccessDeltaMessage;
        use ferroan_scene::AvatarPacket;

        let owner = Uuid::from_u128(42);
        let stranger = Uuid::from_u128(43);
        let added = Uuid::from_u128(44);
        let frame = Arc::new(
            TerrainFrame::start_region(
                None,
                Some(ferroan_scene::parcels::test_parcel_cover(owner, 0)),
            )
            .unwrap(),
        );
        let feed = frame.new_feed();
        let link = ferroan_scene::ViewerLink {
            feed: Arc::clone(&feed),
            seeds_sent: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            circuit_open: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            look: Arc::new(ferroan_scene::AvatarLook {
                first_name: "Owner".to_owned(),
                last_name: "Resident".to_owned(),
                title: String::new(),
                visual_params: vec![1],
                texture: vec![4],
                height: 1.9,
                hover: 0.0,
            }),
            teleport_flags: 1 << 7,
            rights: ferroan_scene::DeleteRights::default(),
            viewer_god: false,
        };
        frame.attach(owner, link).unwrap().blocking_wait().unwrap();
        // The arrival's own packets are not what this test reads.
        feed.take_avatar_packets(usize::MAX);

        let gate = estate_gate(owner);
        let delta = EstateAccessDeltaMessage {
            invoice: Uuid::from_u128(77),
            access_type: 256,
            user: added,
        };

        // The stranger's delta: the outer gate's silent return. The helper
        // answers Applied — the (260) message has no error reply in the pin —
        // and queues nothing. The frame answers requests in order, so anything
        // the stranger's request would queue lands in the same drain as the
        // owner's reply below, ahead of its packet, and the silence is read
        // from that drain.
        let answer = estate_access_delta(&frame, gate.clone(), stranger, delta.clone(), None);
        assert!(matches!(
            answer,
            SceneAnswer::Ready(Ok(SceneReply::Applied))
        ));

        // The owner's delta: the changed list queues as the setaccess reply
        // on the owner's feed, and the mirror took the list.
        let answer = estate_access_delta(&frame, gate.clone(), owner, delta, None);
        assert!(matches!(
            answer,
            SceneAnswer::Ready(Ok(SceneReply::Applied))
        ));

        // The helper queues the request and returns, so the reply lands on
        // the feed when the frame thread runs it.
        let mut lists = Vec::new();
        let mut alerts = Vec::new();
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            for packet in feed.take_avatar_packets(usize::MAX) {
                match packet {
                    AvatarPacket::EstateAccessList(packet) => lists.push(*packet),
                    AvatarPacket::Alert(text) => alerts.push(text),
                    _ => {}
                }
            }
            if !lists.is_empty() || std::time::Instant::now() > deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(lists.len(), 1, "one setaccess packet");
        assert!(
            alerts.is_empty(),
            "the stranger's silence and the owner's add raise no alert"
        );
        let reply = &lists[0];
        assert_eq!(reply.agent_data.agent_id, owner, "the requester's own id");
        assert_eq!(reply.method_data.method.as_slice(), b"setaccess\0");
        assert_eq!(reply.method_data.invoice, Uuid::from_u128(77));
        assert_eq!(reply.param_list.len(), 7);
        assert_eq!(
            reply.param_list[0].parameter,
            b"0\0".to_vec(),
            "the default estate id"
        );
        assert_eq!(reply.param_list[1].parameter, b"8\0".to_vec());
        assert_eq!(reply.param_list[5].parameter, b"1\0".to_vec());
        assert_eq!(
            reply.param_list[6].parameter,
            added.as_bytes().to_vec(),
            "the raw id block"
        );
        assert!(
            frame.parcels().expect("the map").is_estate_staff(added),
            "the mirror took the committed list"
        );
        assert!(gate.managers().contains(&added), "the gate's own read");
    }

    /// The admission gate's `want_fanout` half (Q719), which no other test in
    /// this crate reaches: every call to the helper above passes `None` for the
    /// store, and that fails the arm's second condition whatever the send
    /// carries. So a delta the gate gave no facts for would take a slot of the
    /// sixteen a real walk may need, and could count an `estate.fanout-jobs`
    /// refusal for a delta whose worker returns at its `verdict.fan_out` test
    /// without changing anything. The gate builds the facts only when either
    /// do-other-estates bit is set (`StaffGate`, 585), so the two deltas below
    /// differ in the bits alone: 256 is the routed manager add, 1 the first
    /// modifier, and both are the owner's so the owner-only gate (598) admits
    /// them either way.
    #[test]
    fn the_estate_access_delta_helper_admits_only_a_delta_carrying_the_facts() {
        use ferroan_client::EstateAccessDeltaMessage;
        use ferroan_region::estate_fanout::{EstateFanOutJob, FANOUT_QUEUE};

        let owner = Uuid::from_u128(42);
        let added = Uuid::from_u128(44);
        let frame = Arc::new(
            TerrainFrame::start_region(
                None,
                Some(ferroan_scene::parcels::test_parcel_cover(owner, 0)),
            )
            .unwrap(),
        );
        let feed = frame.new_feed();
        let link = ferroan_scene::ViewerLink {
            feed: Arc::clone(&feed),
            seeds_sent: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            circuit_open: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            look: Arc::new(ferroan_scene::AvatarLook {
                first_name: "Owner".to_owned(),
                last_name: "Resident".to_owned(),
                title: String::new(),
                visual_params: vec![1],
                texture: vec![4],
                height: 1.9,
                hover: 0.0,
            }),
            teleport_flags: 1 << 7,
            rights: ferroan_scene::DeleteRights::default(),
            viewer_god: false,
        };
        frame.attach(owner, link).unwrap().blocking_wait().unwrap();

        let gate = estate_gate(owner);
        let (sender, mut inbox) = mpsc::channel(FANOUT_QUEUE);

        // The modifier bit beside the routed one: the send carries the facts and
        // the frame's pending verdict takes the one slot.
        assert!(matches!(
            estate_access_delta(
                &frame,
                gate.clone(),
                owner,
                EstateAccessDeltaMessage {
                    invoice: Uuid::from_u128(77),
                    access_type: 256 | 1,
                    user: added,
                },
                Some(&sender)
            ),
            SceneAnswer::Ready(Ok(SceneReply::Applied))
        ));
        assert!(
            matches!(inbox.try_recv(), Ok(EstateFanOutJob { .. })),
            "a delta carrying the facts takes the slot"
        );

        // The same delta with neither modifier bit: routed, committed and
        // answered, and no slot spent and no refusal counted for it.
        assert!(matches!(
            estate_access_delta(
                &frame,
                gate,
                owner,
                EstateAccessDeltaMessage {
                    invoice: Uuid::from_u128(78),
                    access_type: 256,
                    user: added,
                },
                Some(&sender)
            ),
            SceneAnswer::Ready(Ok(SceneReply::Applied))
        ));
        assert!(
            matches!(inbox.try_recv(), Err(mpsc::error::TryRecvError::Empty)),
            "a delta with neither modifier bit takes no slot"
        );
    }

    /// The dispatch closure commits and hands off as **one ordered step** (Q617),
    /// which is what keeps the parcel map's mirror agreeing with the gate when two
    /// circuits reach it at once. Each login is served by its own task and the
    /// region spawns one per accepted agent (`serve_login` inside the per-agent
    /// `running.spawn(serve(agent, stopping))`), so this drives the real closure
    /// from two threads the way two viewers would.
    ///
    /// What it proves and what it does not. It proves the lock scope does not
    /// deadlock: the identities lock is now held across a post to the frame's
    /// request channel, and a frame thread that ever took the same lock would
    /// turn every concurrent delta into a hang rather than a failure. It proves
    /// the mirror ends holding both committed ids, which is the convergence the
    /// lost update broke. It is **not** a race reproduction — the window between
    /// a commit and a hand-off is a few instructions wide, so a build taking them
    /// as two steps would pass this almost every run. The ordering itself is
    /// proved deterministically by `StaffGate`'s
    /// `estate_access_delta_posted_holds_the_commit_across_the_post`, which stops
    /// inside the callback with the lock still held and asserts a second task
    /// cannot commit until it is released.
    #[test]
    fn the_estate_access_delta_helper_orders_two_concurrent_circuits() {
        use ferroan_client::EstateAccessDeltaMessage;
        use std::sync::mpsc;

        let owner = Uuid::from_u128(42);
        let first = Uuid::from_u128(44);
        let second = Uuid::from_u128(45);
        let frame = Arc::new(
            TerrainFrame::start_region(
                None,
                Some(ferroan_scene::parcels::test_parcel_cover(owner, 0)),
            )
            .unwrap(),
        );
        let gate = estate_gate(owner);
        assert!(
            gate.managers().is_empty(),
            "the helper's own list starts empty"
        );

        let (done_tx, done_rx) = mpsc::channel::<&'static str>();
        for (who, user) in [("A", first), ("B", second)] {
            let frame = Arc::clone(&frame);
            let gate = gate.clone();
            let done_tx = done_tx.clone();
            std::thread::spawn(move || {
                let delta = EstateAccessDeltaMessage {
                    invoice: Uuid::from_u128(77),
                    access_type: 256,
                    user,
                };
                let answer = estate_access_delta(&frame, gate, owner, delta, None);
                assert!(
                    matches!(answer, SceneAnswer::Ready(Ok(SceneReply::Applied))),
                    "the (260) message has no error reply in the pin"
                );
                done_tx.send(who).expect("the done channel is live");
            });
        }
        drop(done_tx);

        // Two posts to an unbounded channel. A hang past this bound is the
        // deadlock the lock scope must not have, and it is reported as one
        // rather than left to stop the suite.
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        let mut seen = Vec::new();
        while seen.len() < 2 {
            match done_rx.recv_timeout(Duration::from_millis(50)) {
                Ok(who) => seen.push(who),
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    assert!(
                        std::time::Instant::now() < deadline,
                        "only {seen:?} of the two circuits finished: the commit and \
                         the hand-off of it are deadlocked on the identities lock"
                    );
                }
                Err(other) => panic!("the done channel failed: {other:?}"),
            }
        }
        seen.sort();
        assert_eq!(seen, vec!["A", "B"], "both circuits answered");

        // The frame thread installs the mirror from the queue, in queue order.
        let parcels = frame.parcels().expect("the map");
        let settled = std::time::Instant::now() + Duration::from_secs(10);
        while !(parcels.is_estate_staff(first) && parcels.is_estate_staff(second)) {
            assert!(
                std::time::Instant::now() < settled,
                "the mirror took {} but not both",
                if parcels.is_estate_staff(first) {
                    "the first"
                } else {
                    "neither"
                }
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        // Both ids and nothing else, and deliberately not in this order: which of
        // the two threads wins the identities lock first decides the order the
        // commits land in, so an exact comparison here reports a race the
        // documentation above says this test is not. The rate is the host's
        // load, not the test's: two batteries of 200 runs each reddened the
        // exact-order form 3 times in one and 21 in the other, the second at
        // loadavg 50-66, and this form 0 of 200 in both.
        // What the length carries is the lost update this row fixed — two
        // circuits that both read the empty list leave one id behind, not two —
        // and the two `contains` carry which ids.
        let committed = gate.managers();
        assert_eq!(
            committed.len(),
            2,
            "the gate's own list carries exactly the two commits"
        );
        for (who, user) in [("A", first), ("B", second)] {
            assert!(committed.contains(&user), "the gate carries {who}'s commit");
        }
        assert!(
            parcels.is_estate_staff(first) && parcels.is_estate_staff(second),
            "the mirror agrees with the gate"
        );
    }

    /// The next `setaccess` 260 datagram whose block count is `blocks`,
    /// reading past the circuit's other packets: a reliable packet this
    /// socket never acknowledges is retransmitted, so the first 260 on the
    /// socket is not necessarily the reply the request just earned, and the
    /// two replies this test reads differ in their block count.
    async fn setaccess_reply_with_blocks(
        socket: &tokio::net::UdpSocket,
        blocks: usize,
    ) -> ferroan_protocol::msgs::EstateOwnerMessage {
        use ferroan_protocol::msgs::EstateOwnerMessage;
        tokio::time::timeout(Duration::from_secs(10), async {
            let mut bytes = [0; 4096];
            loop {
                let len = socket.recv(&mut bytes).await.unwrap();
                let packet = parse_packet(&bytes[..len]).unwrap();
                if packet.id != EstateOwnerMessage::ID {
                    continue;
                }
                let message = packet.decode::<EstateOwnerMessage>().unwrap();
                if message.method_data.method.as_slice() == b"setaccess\0"
                    && message.param_list.len() == blocks
                {
                    return message;
                }
            }
        })
        .await
        .expect("the setaccess reply arrives")
    }

    /// The (260) delta's production routing: an `estateaccessdelta` packet on
    /// an admitted circuit reaches the frame through the login-scene closure
    /// `dispatch_circuits` installs, and the `setaccess` reply comes back on
    /// the viewer's own socket — the wire the pin's viewer reads. The helper
    /// test above calls `estate_access_delta` directly, and the client's
    /// `estate_owner_message_estate_access_delta_posts_converted_values` posts
    /// the converted call into a recording scene, so neither covers the arm
    /// that joins them: deleting that arm would leave both green while
    /// production fell through to `scene_call`'s refusal and replied nothing.
    ///
    /// The remove's reply also proves the shared identities end to end: the
    /// gate clone the closure holds sees the manager the add committed, so
    /// the remove finds it and the list comes back empty. The harness's
    /// admitted agent is the configuration's estate owner, and the stranger
    /// on the same closure gets the outer gate's silence.
    #[tokio::test]
    async fn a_260_estateaccessdelta_packet_replies_through_the_dispatch_closure() {
        use ferroan_protocol::msgs::{EstateOwnerMessage, estate_owner_message::ParamList};

        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let mut harness = Harness::with_scene(
            false,
            false,
            false,
            None,
            Duration::from_secs(120),
            Some(frame),
            GodAccount::plain(),
        )
        .await;
        let owner = harness.admit(false, false).await;
        let socket = open(&harness, owner).await;
        movement(&socket, owner, 2).await;
        wait_arrival(&socket).await;

        // The owner adds a manager: bit 256, the user the fixture's owner
        // will remove again below.
        let added = "00000000-0000-4000-8000-000000000064";
        let mut message = EstateOwnerMessage::default();
        message.method_data.method = b"estateaccessdelta".to_vec();
        message.method_data.invoice = Uuid::from_u128(77);
        for parameter in ["ignored", "256", added] {
            message.param_list.push(ParamList {
                parameter: parameter.as_bytes().to_vec(),
            });
        }
        message.agent_data.agent_id = owner.agent_id;
        message.agent_data.session_id = owner.session_id;
        send(&socket, &message, 3).await;

        let reply = setaccess_reply_with_blocks(&socket, 7).await;
        assert_eq!(reply.method_data.invoice, Uuid::from_u128(77));
        assert_eq!(
            reply.agent_data.session_id, owner.session_id,
            "the circuit stamps the reply"
        );
        assert_eq!(
            reply.param_list[0].parameter,
            b"0\0".to_vec(),
            "the default estate id"
        );
        assert_eq!(reply.param_list[1].parameter, b"8\0".to_vec());
        assert_eq!(reply.param_list[5].parameter, b"1\0".to_vec());
        assert_eq!(
            reply.param_list[6].parameter,
            Uuid::parse_str(added).unwrap().as_bytes().to_vec()
        );

        // The remove: the closure's gate clone holds the committed manager,
        // so the list comes back empty and the packet carries no ids.
        message.param_list[1].parameter = b"512".to_vec();
        send(&socket, &message, 4).await;
        let reply = setaccess_reply_with_blocks(&socket, 6).await;
        assert_eq!(reply.method_data.invoice, Uuid::from_u128(77));
        assert_eq!(reply.param_list[5].parameter, b"0\0".to_vec());

        // The stranger on the same closure: the outer gate's silence, in the
        // window the write's test above uses for its refused agent.
        let stranger = harness.admit_other().await;
        let other = open(&harness, stranger).await;
        movement(&other, stranger, 2).await;
        wait_arrival(&other).await;
        message.agent_data.agent_id = stranger.agent_id;
        message.agent_data.session_id = stranger.session_id;
        message.param_list[1].parameter = b"256".to_vec();
        send(&other, &message, 3).await;
        let quiet = tokio::time::timeout(Duration::from_secs(3), async {
            let mut bytes = [0; 4096];
            loop {
                let len = other.recv(&mut bytes).await.unwrap();
                let packet = parse_packet(&bytes[..len]).unwrap();
                if packet.id == EstateOwnerMessage::ID {
                    return packet.decode::<EstateOwnerMessage>().unwrap();
                }
            }
        })
        .await;
        assert!(quiet.is_err(), "a refused agent gets no setaccess");
        harness.finish().await.unwrap();
    }

    /// The circuit's login callback keeps the frame, and therefore a backup
    /// sender, for the whole call. Deregistration has already failed. The
    /// writer still stores the edited linkset and then exits.
    #[tokio::test]
    async fn shutdown_saves_when_deregister_fails_while_the_circuit_holds_the_frame() {
        let dir = ferroan_testkit::TempDir::new("ferroan-region-shutdown");
        let path = dir.path().join("store.db");
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/persist/seeded.db");
        std::fs::copy(fixture, &path).unwrap();
        let connection = format!("Data Source={};Version=3", path.display());
        let region = Uuid::parse_str("00000000-0000-0000-0000-000000000074").unwrap();
        let pool =
            ferroan_db::Pool::open(ferroan_db::Backend::Sqlite, &connection, &["RegionStore"])
                .await
                .unwrap();
        let groups = ferroan_scene::load_objects(&pool, region).await.unwrap();
        pool.close().await;
        let frame = Arc::new(TerrainFrame::with_objects(None, Arc::new(groups), None).unwrap());
        let inbox = frame.take_backup_inbox().expect("backup inbox");
        let mut backup = Some(BackupSink::Owned(LiveBackup::new(
            frame.backup_sender(),
            ferroan_region::objects::spawn_backup_writer(
                inbox,
                ferroan_region::config::ObjectStore {
                    connection: connection.clone(),
                    kind: ferroan_scene::ObjectStoreKind::Sqlite,
                },
                region,
                ferroan_scene::DefaultParcel {
                    id: Uuid::nil(),
                    owner: Uuid::nil(),
                    claim_date: 0,
                    local_id: 1,
                },
            ),
        )));
        install_backup(&frame, ferroan_scene::BackupPolicy::default())
            .await
            .unwrap();
        let owner = frame.stored_groups()[0].parts[0].owner_id;
        let root_id = frame.stored_groups()[0].parts[0].local_id;
        let link = ferroan_scene::ViewerLink {
            feed: frame.new_feed(),
            seeds_sent: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            circuit_open: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            look: Arc::new(ferroan_scene::AvatarLook {
                first_name: "Owner".to_owned(),
                last_name: "Resident".to_owned(),
                title: String::new(),
                visual_params: vec![1],
                texture: vec![4],
                height: 1.9,
                hover: 0.0,
            }),
            teleport_flags: 1 << 7,
            rights: ferroan_scene::DeleteRights::default(),
            viewer_god: false,
        };
        frame.attach(owner, link).unwrap().wait().await.unwrap();
        // Attach registers the viewer. Edit still needs a seated presence;
        // a missing presence denies the name change.
        frame
            .post_login(
                owner,
                ferroan_scene::Presence {
                    position: [128.0, 128.0, 25.0],
                    rotation: [0.0, 0.0, 0.0, 1.0],
                    velocity: [0.0, 0.0, 0.0],
                    control_flags: 0,
                    draw_distance: 255.0,
                },
                Uuid::nil(),
            )
            .unwrap()
            .wait()
            .await
            .unwrap();
        let start = frame.frames().unwrap().wait().await.unwrap();
        frame
            .object_name(owner, vec![(root_id, "edited root".to_owned())])
            .unwrap();
        let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
        loop {
            let now = frame.frames().unwrap().wait().await.unwrap();
            if now >= start.saturating_add(2) {
                break;
            }
            assert!(tokio::time::Instant::now() < deadline, "frame did not tick");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let circuit = CircuitServer::bind().await.unwrap();
        let scene_frame = Arc::clone(&frame);
        circuit.set_login_scene(Arc::new(move |agent, call| {
            scene_call(&scene_frame, agent, call)
        }));
        let server = Config::parse(
            "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n\
             [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
             [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
             [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
             [Map]\nGenerateMaptiles=false\n\
             [DatabaseService]\nStorageProvider=OpenSim.Data.SQLite.dll\n\
             ConnectionString=\"Data Source=127.0.0.1;Version=3\"\n",
        )
        .unwrap();
        let regions = Config::parse(
            "[Ferroan Test]\nRegionUUID=00000000-0000-0000-0000-000000000074\n\
             Location=1000,1001\nInternalAddress=127.0.0.1\nInternalPort=9100\n\
             ExternalHostName=127.0.0.1\n",
        )
        .unwrap();
        let config = RegionConfig::from_configs(&server, &regions).unwrap();
        let (agents, _accepted) = mpsc::channel(4);
        let caps = CapsRegistry::new("http://127.0.0.1:9").unwrap();
        let mut simulation = SimulationState::new(&config, caps, agents);
        simulation.bind_circuit(circuit.clone());
        simulation.keep_scene(Arc::clone(&frame));
        let saved = tokio::time::timeout(
            Duration::from_secs(15),
            finish_object_backup(Some(Arc::clone(&frame)), &mut backup, &mut simulation, None),
        )
        .await
        .expect("shutdown backup timed out while the circuit held the frame");
        assert!(saved.is_ok(), "{saved:?}");
        let shutdown = finish_region(
            Ok(()),
            Err(GridError::Rejected {
                message: "grid down".to_owned(),
            }),
            saved,
        );
        match shutdown {
            Err(RunError::Grid(GridError::Rejected { message })) => {
                assert!(message.contains("grid down"), "{message}");
            }
            other => panic!("expected the deregister error, got {other:?}"),
        }
        drop(circuit);
        let pool =
            ferroan_db::Pool::open(ferroan_db::Backend::Sqlite, &connection, &["RegionStore"])
                .await
                .unwrap();
        let stored = ferroan_scene::load_objects(&pool, region).await.unwrap();
        pool.close().await;
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0].parts.len(), 2);
        assert!(
            stored[0]
                .parts
                .iter()
                .any(|part| part.name == "edited root")
        );
        // Each part copy reads the clock. Two real readings can share a low
        // 32 bits, so this reopen does not require the CRCs to differ.
        for part in &stored[0].parts {
            assert!(part.pseudo_crc.is_some());
            assert_ne!(part.pseudo_crc, Some(7401));
            assert_ne!(part.pseudo_crc, Some(7402));
        }
    }

    /// Q648 direction A, end to end through the real path: a viewer's edits
    /// of the default parcel go through the frame's doors, the frame queues
    /// the store write the pin's `UpdateLandObject` event chain reaches (D39:
    /// the default parcel only; the frame never runs SQL, D6/Q74), the writer
    /// task runs it, and the file the region reopens holds the edits. The
    /// store is the same seeded fixture the C# evidence leg drives; its
    /// bitmap column is the writer's fallback value itself, so this test's
    /// private copy carries a one-bit-distinct column and the reopened row's
    /// bitmap assertion tells a retained column from the fallback.
    #[tokio::test]
    async fn a_viewer_edit_of_the_default_parcel_is_stored_by_the_writer() {
        let dir = ferroan_testkit::TempDir::new("ferroan-region-land-edit");
        let path = dir.path().join("store.db");
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/persist/seeded.db");
        std::fs::copy(fixture, &path).unwrap();
        let connection = format!("Data Source={};Version=3", path.display());
        let region = Uuid::parse_str("00000000-0000-0000-0000-000000000074").unwrap();
        let owner = Uuid::parse_str("00000000-0000-0000-0000-000000000210").unwrap();

        // The fixture's seeded column is the writer's fallback value
        // itself — 512 bytes of `0xFF`, the `DEFAULT_BITMAP_LEN`
        // substitution `store_land_object` makes for a missing bitmap — so
        // an assertion on the reopened row cannot tell a retained column
        // from the fallback. This copy's column becomes a one-bit-distinct
        // one: byte 0 keeps bits 1-7 and loses bit 0, which the legacy
        // 64-stride (`bitmap_cells`) maps to cell 0, the southwest corner —
        // away from the overlay's centre. The fixture's single seeded
        // parcel takes the one unclaimed cell back through `fill_unclaimed`
        // (`parcels.len() == 1`, D80's area recount), so the grid, the
        // default parcel's identity and the edits' target are unchanged,
        // and the reopened row must answer these bytes.
        let mut distinct = vec![0xff_u8; 512];
        distinct[0] = 0xFE;
        let hex: String = distinct.iter().map(|byte| format!("{byte:02X}")).collect();
        let pool = sqlx::SqlitePool::connect_with(
            sqlx::sqlite::SqliteConnectOptions::new().filename(&path),
        )
        .await
        .unwrap();
        let updated = sqlx::query(&format!(
            "UPDATE land SET Bitmap = x'{hex}' WHERE RegionUUID = ?1"
        ))
        .bind(region.to_string())
        .execute(&pool)
        .await
        .unwrap();
        assert_eq!(updated.rows_affected(), 1, "the fixture holds one land row");
        ferroan_db::close_sqlx_pool(&pool).await;

        // The startup load: this store's parcels, then the frame.
        let parcels = ferroan_scene::parcels::open_stored_parcels(
            Some(&connection),
            ferroan_scene::ObjectStoreKind::Sqlite,
            region,
            [256, 256],
            owner,
        )
        .await
        .unwrap();
        let current = parcels.by_local_id(1).cloned().unwrap();
        assert_eq!(current.name, "Your Parcel", "the seeded default parcel");
        let frame = Arc::new(TerrainFrame::start_region(None, Some(parcels)).unwrap());
        let inbox = frame.take_backup_inbox().expect("backup inbox");
        // The writer's identity is the parcel the frame's gate reads, which is
        // the same rule `default_parcel_identity` applies at startup.
        let mut backup = Some(LiveBackup {
            tx: frame.backup_sender(),
            task: ferroan_region::objects::spawn_backup_writer(
                inbox,
                ferroan_region::config::ObjectStore {
                    connection: connection.clone(),
                    kind: ferroan_scene::ObjectStoreKind::Sqlite,
                },
                region,
                ferroan_scene::DefaultParcel {
                    id: current.id,
                    owner: current.owner,
                    claim_date: current.claim_date,
                    local_id: current.local_id,
                },
            ),
        });

        // The two doors the row closes on: the UDP property edit and the
        // clean-time edit, both from the parcel's owner.
        let mut args = ferroan_scene::parcels::edit::LandUpdateArgs {
            name: current.name.clone(),
            desc: current.description.clone(),
            parcel_flags: current.flags,
            sale_price: current.sale_price,
            auth_buyer: current.auth_buyer,
            group: current.group,
            category: current.category as u8,
            user_location: current.location,
            user_look_at: current.look_at,
            landing_type: current.landing_type,
            music_url: current.music_url.to_string(),
            media_url: current.media_url.clone(),
            media_id: current.media_id,
            media_auto_scale: current.media_auto_scale,
            pass_price: current.pass_price,
            pass_hours: current.pass_hours,
            snapshot: current.snapshot,
            without_media_details: true,
            ..Default::default()
        };
        args.name = "Stored by the writer".into();
        frame.parcel_properties_update(owner, 1, args).unwrap();
        frame.parcel_clean_time(owner, 1, 4242).unwrap();

        // The arrival overlay reads the live map after the inbound drain: the
        // synchronous point that both edits applied.
        let members = std::collections::BTreeSet::new();
        let _overlay = frame
            .arrival_overlay(owner, [128.0, 128.0, 25.0], false, &members)
            .unwrap()
            .wait()
            .await
            .unwrap();

        // A message behind the edits: the writer's queue is FIFO, so its
        // answer proves both land writes ran before it.
        let (done_tx, done_rx) = tokio::sync::oneshot::channel();
        backup
            .as_ref()
            .unwrap()
            .tx
            .try_send(ferroan_scene::QueuedBackup {
                batch: ferroan_scene::BackupBatch::default(),
                land: None,
                removals: Vec::new(),
                done: Some(done_tx),
                finish: false,
            })
            .unwrap();
        tokio::time::timeout(Duration::from_secs(10), done_rx)
            .await
            .expect("the writer answered")
            .unwrap()
            .unwrap();

        // Shutdown: the finish message goes out behind the writes and the
        // writer exits on it. No `Backup(true)` answer is taken here — the
        // frame's own flush had room for both edits — so the helper skips its
        // batch send and only the finish message goes out, the arm
        // `finish_object_backup` takes when the frame produced no answer.
        let live = backup.take().unwrap();
        let saved = send_shutdown_backup(&live, None, None).await;
        assert!(saved.is_ok(), "{saved:?}");
        drop(live.tx);
        live.task.await.unwrap();
        drop(frame);

        // The file the region reopens holds both edits and the row's own
        // bitmap.
        let map = ferroan_scene::parcels::open_stored_parcels_at(
            Some(&connection),
            ferroan_scene::ObjectStoreKind::Sqlite,
            region,
            [256, 256],
            owner,
            1_700_000_000,
        )
        .await
        .unwrap();
        let stored = map.default_parcel().cloned().unwrap();
        assert_eq!(stored.name, "Stored by the writer");
        assert_eq!(stored.other_clean_time, 4242);
        assert_eq!(stored.flags, current.flags, "the echoed flags are stored");
        assert_eq!(
            map.stored_bitmap(1).map(<[u8]>::to_vec),
            Some(distinct),
            "the row's own bytes come back, not the writer's whole-region fallback"
        );
    }

    /// The shutdown path with a full writer channel (Q648 review round). The
    /// receiver is held and the writer spawns only after the shutdown answer
    /// is taken, so the full channel is the state the frame's flush provably
    /// meets — the state a loaded region reaches at shutdown. The `Backup(true)`
    /// answer carries the pending write, the region's blocking send puts it on
    /// the channel before the finish message, and the reopened store holds the
    /// edit. Both sends are [`send_shutdown_backup`], the helper
    /// `finish_object_backup` calls, driven on the answer the frame produced:
    /// the production line that carries the pending write is the line under
    /// test, not a sequence this test writes out beside it.
    #[tokio::test]
    async fn a_full_channel_at_shutdown_still_stores_the_default_parcel_edit() {
        let dir = ferroan_testkit::TempDir::new("ferroan-region-land-shutdown");
        let path = dir.path().join("store.db");
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/persist/seeded.db");
        std::fs::copy(fixture, &path).unwrap();
        let connection = format!("Data Source={};Version=3", path.display());
        let region = Uuid::parse_str("00000000-0000-0000-0000-000000000074").unwrap();
        let owner = Uuid::parse_str("00000000-0000-0000-0000-000000000210").unwrap();

        let parcels = ferroan_scene::parcels::open_stored_parcels(
            Some(&connection),
            ferroan_scene::ObjectStoreKind::Sqlite,
            region,
            [256, 256],
            owner,
        )
        .await
        .unwrap();
        let current = parcels.by_local_id(1).cloned().unwrap();
        let frame = Arc::new(TerrainFrame::start_region(None, Some(parcels)).unwrap());
        let inbox = frame.take_backup_inbox().expect("backup inbox");

        // Four fillers, then the edit: its own flush finds the channel full
        // and the write stays pending. Nothing drains until the writer spawns
        // below, so the full channel cannot heal before the shutdown.
        for _ in 0..4 {
            frame
                .backup_sender()
                .try_send(ferroan_scene::QueuedBackup {
                    batch: ferroan_scene::BackupBatch::default(),
                    land: None,
                    removals: Vec::new(),
                    done: None,
                    finish: false,
                })
                .expect("the four-slot channel takes its fillers");
        }
        frame.parcel_clean_time(owner, 1, 4242).unwrap();
        let members = std::collections::BTreeSet::new();
        let _overlay = frame
            .arrival_overlay(owner, [128.0, 128.0, 25.0], false, &members)
            .unwrap()
            .wait()
            .await
            .unwrap();

        // The shutdown answer carries the write the full channel kept.
        let answer = frame
            .force_backup()
            .expect("the frame takes the backup request")
            .wait()
            .await
            .expect("the frame answers the backup");
        let pending = answer
            .land
            .first()
            .expect("the full channel left the write for the answer to carry");
        assert_eq!(pending.parcel.other_clean_time, 4242);

        // The writer starts now: the fillers, then the answer's land write on
        // its own message (Q224: a list, and a divide can leave two), then the
        // batch message, then the finish message it exits on.
        let live = LiveBackup {
            tx: frame.backup_sender(),
            task: ferroan_region::objects::spawn_backup_writer(
                inbox,
                ferroan_region::config::ObjectStore {
                    connection: connection.clone(),
                    kind: ferroan_scene::ObjectStoreKind::Sqlite,
                },
                region,
                ferroan_scene::DefaultParcel {
                    id: current.id,
                    owner: current.owner,
                    claim_date: current.claim_date,
                    local_id: current.local_id,
                },
            ),
        };
        // The production shutdown sequence on that answer. The helper reads
        // `answer.land` itself, so dropping the write there — the loss 5338124
        // fixed — leaves the reopened store below without the edit and reddens
        // this test.
        let saved = send_shutdown_backup(&live, Some(answer), None).await;
        assert!(saved.is_ok(), "{saved:?}");
        drop(live.tx);
        live.task.await.unwrap();
        drop(frame);

        // The reopened store holds the edit.
        let map = ferroan_scene::parcels::open_stored_parcels_at(
            Some(&connection),
            ferroan_scene::ObjectStoreKind::Sqlite,
            region,
            [256, 256],
            owner,
            1_700_000_000,
        )
        .await
        .unwrap();
        let stored = map.default_parcel().cloned().unwrap();
        assert_eq!(
            stored.other_clean_time, 4242,
            "the shutdown delivered the edit"
        );
        assert_eq!(stored.name, current.name, "the unedited fields stay");
    }

    /// The shutdown path with a full writer channel and a **divide** — the case
    /// Q224's bounded pending list exists for, and the one a single-store test
    /// cannot reach. The frame's own divide builds an answer carrying two
    /// stores, the parent's shrunken row and the cut's, and
    /// [`send_shutdown_backup`]'s per-store loop puts both on the channel; the
    /// reopened store then holds both rows, each with the area the divide gave
    /// it.
    ///
    /// The helper is the line under test rather than a sequence written out
    /// beside it, as in the test above, and the membership assert is what gives
    /// it teeth: reduced to the first element the cut's row is never written and
    /// the reopened map holds no parcel with its id. That loss is invisible in
    /// the areas on their own — a store carrying one parcel of a region leaves
    /// the rest unclaimed, and `ParcelMap::fill_unclaimed` (D80, in
    /// `ferroan-scene`) grows the lone parcel to the whole region, so the
    /// survivor reads back at the region's
    /// area whether its own row landed or not — which is why the test checks
    /// both ids are present before it checks either area.
    #[tokio::test]
    async fn a_full_channel_at_shutdown_stores_a_divide_s_both_rows() {
        let dir = ferroan_testkit::TempDir::new("ferroan-region-land-shutdown-divide");
        let path = dir.path().join("store.db");
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/persist/seeded.db");
        std::fs::copy(fixture, &path).unwrap();
        let connection = format!("Data Source={};Version=3", path.display());
        let region = Uuid::parse_str("00000000-0000-0000-0000-000000000074").unwrap();
        let owner = Uuid::parse_str("00000000-0000-0000-0000-000000000210").unwrap();

        let parcels = ferroan_scene::parcels::open_stored_parcels(
            Some(&connection),
            ferroan_scene::ObjectStoreKind::Sqlite,
            region,
            [256, 256],
            owner,
        )
        .await
        .unwrap();
        let cover = parcels.by_local_id(1).cloned().expect("the seeded cover");
        let frame = Arc::new(TerrainFrame::start_region(None, Some(parcels)).unwrap());
        let inbox = frame.take_backup_inbox().expect("backup inbox");

        // Four fillers, then the divide: both of its stores stay pending, which
        // is the state Q648's one slot could not carry. Nothing drains until the
        // writer spawns below.
        for _ in 0..4 {
            frame
                .backup_sender()
                .try_send(ferroan_scene::QueuedBackup {
                    batch: ferroan_scene::BackupBatch::default(),
                    land: None,
                    removals: Vec::new(),
                    done: None,
                    finish: false,
                })
                .expect("the four-slot channel takes its fillers");
        }
        frame.parcel_divide(owner, 0, 0, 128, 256).unwrap();

        let answer = frame
            .force_backup()
            .expect("the frame takes the backup request")
            .wait()
            .await
            .expect("the frame answers the backup");
        let held = answer.land.clone();
        assert_eq!(
            held.len(),
            2,
            "the divide left both stores pending behind the full channel"
        );
        assert_ne!(held[0].parcel.id, held[1].parcel.id, "two parcels");

        let live = LiveBackup {
            tx: frame.backup_sender(),
            task: ferroan_region::objects::spawn_backup_writer(
                inbox,
                ferroan_region::config::ObjectStore {
                    connection: connection.clone(),
                    kind: ferroan_scene::ObjectStoreKind::Sqlite,
                },
                region,
                ferroan_scene::DefaultParcel {
                    id: cover.id,
                    owner: cover.owner,
                    claim_date: cover.claim_date,
                    local_id: cover.local_id,
                },
            ),
        };
        let saved = send_shutdown_backup(&live, Some(answer), None).await;
        assert!(saved.is_ok(), "{saved:?}");
        drop(live.tx);
        live.task.await.unwrap();
        drop(frame);

        // The pin stores the parent first (1313) and the cut second (1316), and
        // the answer carries them in that order: the frame drains its pending
        // list front to back, so the shutdown's first send is the parent's.
        assert_eq!(held[0].parcel.id, cover.id, "the parent is stored first");
        assert_ne!(
            held[0].parcel.area, cover.area,
            "and its row is the one the divide shrank it to"
        );

        // Both rows are in the reopened store. Membership comes first for every
        // held parcel, because a store that lost one of them leaves the map with
        // a single parcel and `ParcelMap::fill_unclaimed` (D80) then grows that
        // parcel to the whole region and claims the remainder with it: the
        // survivor reads back at the region's area whether its own row landed or
        // not, so the areas below are witnesses only once both rows are in the
        // map.
        let map = ferroan_scene::parcels::open_stored_parcels_at(
            Some(&connection),
            ferroan_scene::ObjectStoreKind::Sqlite,
            region,
            [256, 256],
            owner,
            1_700_000_000,
        )
        .await
        .unwrap();
        for land in &held {
            assert!(
                map.parcels().iter().any(|p| p.id == land.parcel.id),
                "the shutdown stored parcel {}",
                land.parcel.id
            );
        }
        for land in &held {
            let stored = map
                .parcels()
                .iter()
                .find(|parcel| parcel.id == land.parcel.id)
                .expect("the membership loop above found it");
            assert_eq!(
                stored.area, land.parcel.area,
                "parcel {} carries the area the divide gave it",
                land.parcel.id
            );
        }
    }

    /// A temp copy of the persist fixture, for the two order tests below.
    struct LandStore {
        _dir: ferroan_testkit::TempDir,
        path: std::path::PathBuf,
        connection: String,
    }

    fn land_store(tag: &str) -> LandStore {
        let dir = ferroan_testkit::TempDir::new(tag);
        let path = dir.path().join("store.db");
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/persist/seeded.db");
        std::fs::copy(fixture, &path).unwrap();
        LandStore {
            _dir: dir,
            connection: format!("Data Source={};Version=3", path.display()),
            path,
        }
    }

    /// The `land` table's rows in rowid order, lower-cased. The two tests below
    /// read this rather than the parcel loader, because every row in them claims
    /// the whole region and the loader's `ParcelMap::insert` drops an
    /// overlapping parcel: an absence it reported would say nothing about the
    /// write under test.
    async fn land_rows(store: &LandStore) -> Vec<String> {
        let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", store.path.display()))
            .await
            .expect("the temp copy opens");
        let rows = sqlx::query_as::<_, (String,)>("SELECT UUID FROM land ORDER BY rowid")
            .fetch_all(&pool)
            .await
            .expect("the land table reads");
        ferroan_db::close_sqlx_pool(&pool).await;
        rows.into_iter()
            .map(|(uuid,)| uuid.to_lowercase())
            .collect()
    }

    /// The `land` table's DELETEs and upserts in the order the writer ran them.
    /// The writer's startup UPSERTs the default parcel before its loop, so a
    /// test marks the log after a message of its own has been answered and reads
    /// the entries past the mark.
    async fn land_log(store: &LandStore) -> Vec<(i64, String, String)> {
        let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", store.path.display()))
            .await
            .expect("the temp copy opens");
        let rows = sqlx::query_as::<_, (i64, String, String)>(
            "SELECT seq, tag, parcel FROM q224_land_order ORDER BY seq",
        )
        .fetch_all(&pool)
        .await
        .expect("the land order log reads");
        ferroan_db::close_sqlx_pool(&pool).await;
        rows
    }

    impl LandStore {
        async fn exec(&self, sql: &str) {
            let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", self.path.display()))
                .await
                .expect("the temp copy opens");
            sqlx::query(sql)
                .execute(&pool)
                .await
                .expect("the statement runs");
            ferroan_db::close_sqlx_pool(&pool).await;
        }
    }

    /// A log of the `land` table's DELETE and upsert triggers. The three are
    /// separate because `store_land_object` upserts: a row already there takes
    /// the `DO UPDATE` arm and fires the update trigger, a new one fires the
    /// insert.
    async fn install_land_order_log(store: &LandStore) {
        for statement in [
            "CREATE TABLE q224_land_order (seq INTEGER PRIMARY KEY, tag TEXT, parcel TEXT)",
            "CREATE TRIGGER q224_log_remove BEFORE DELETE ON land \
             BEGIN INSERT INTO q224_land_order(tag, parcel) VALUES ('remove', OLD.UUID); END",
            "CREATE TRIGGER q224_log_insert AFTER INSERT ON land \
             BEGIN INSERT INTO q224_land_order(tag, parcel) VALUES ('store', NEW.UUID); END",
            "CREATE TRIGGER q224_log_update AFTER UPDATE ON land \
             BEGIN INSERT INTO q224_land_order(tag, parcel) VALUES ('store', NEW.UUID); END",
        ] {
            store.exec(statement).await;
        }
    }

    /// Makes every `DELETE FROM land` fail, as `objects.rs`'s own skip test does:
    /// that is the first statement `remove_land_object` runs and the one
    /// `store_land_object` does not run at all.
    async fn refuse_land_deletes(store: &LandStore) {
        store
            .exec(
                "CREATE TRIGGER q224_refuse_delete BEFORE DELETE ON land \
                 BEGIN SELECT RAISE(ABORT, 'q224 test refusal'); END",
            )
            .await;
    }

    /// A writer over `store`, with a sender the test holds.
    fn live_backup(
        store: &LandStore,
        region: Uuid,
        cover: &ferroan_scene::parcels::Parcel,
    ) -> LiveBackup {
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        LiveBackup {
            tx,
            task: ferroan_region::objects::spawn_backup_writer(
                rx,
                ferroan_region::config::ObjectStore {
                    connection: store.connection.clone(),
                    kind: ferroan_scene::ObjectStoreKind::Sqlite,
                },
                region,
                ferroan_scene::DefaultParcel {
                    id: cover.id,
                    owner: cover.owner,
                    claim_date: cover.claim_date,
                    local_id: cover.local_id,
                },
            ),
        }
    }

    /// **The shutdown removes a join's slaves before it stores the master**, the
    /// order `performFinalLandJoin` gives (916 then 917) and the one
    /// `write_land` runs inside a message carrying both. The answer is what a
    /// join behind a full writer channel leaves the frame: the slaves' removals
    /// and the master's store, both still pending. Each store leaves on a
    /// message of its own, so the removals riding the batch message behind them
    /// — the order this function had before the FIX — commits the master's union
    /// bitmap over the slave's row still standing, and the next load reads the
    /// older slave back and loses the cells only the master owned.
    ///
    /// The witness is the order log and not the end state: both orders end with
    /// the slave gone and the master stored, so only the sequence of the `land`
    /// table's DELETE and upsert tells them apart.
    #[tokio::test]
    async fn a_shutdown_join_removes_its_slaves_before_it_stores_the_master() {
        let store = land_store("ferroan-region-land-shutdown-order");
        install_land_order_log(&store).await;
        let region = Uuid::parse_str("00000000-0000-0000-0000-000000000074").unwrap();
        let owner = Uuid::parse_str("00000000-0000-0000-0000-000000000210").unwrap();
        let parcels = ferroan_scene::parcels::open_stored_parcels(
            Some(&store.connection),
            ferroan_scene::ObjectStoreKind::Sqlite,
            region,
            [256, 256],
            owner,
        )
        .await
        .unwrap();
        let cover = parcels.by_local_id(1).cloned().expect("the seeded cover");
        let master_id = Uuid::from_u128(0x2240_0001);
        let mut master_parcel = cover.clone();
        master_parcel.id = master_id;
        master_parcel.local_id = 2;
        master_parcel.name = "q224-shutdown-master".to_owned();
        let master = ferroan_scene::StoredLand {
            parcel: master_parcel,
            bitmap: parcels.stored_bitmap(1).map(<[u8]>::to_vec),
        };

        let live = live_backup(&store, region, &cover);
        // The startup UPSERT of the default parcel lands before the writer's
        // loop, and it lands on the cover row - this test's removal target - so
        // drain past it with a message of its own and mark the log after it.
        send_backup(
            &live.tx,
            ferroan_scene::BackupBatch::default(),
            None,
            Vec::new(),
            false,
            None,
        )
        .await
        .expect("the writer answers a message of its own");
        let mark = land_log(&store).await.len() as i64;

        let saved = send_shutdown_backup(
            &live,
            Some(ferroan_scene::ForcedBackupAnswer {
                batch: ferroan_scene::BackupBatch::default(),
                land: vec![master],
                removals: vec![cover.id],
            }),
            None,
        )
        .await;
        assert!(saved.is_ok(), "{saved:?}");
        drop(live.tx);
        live.task.await.unwrap();

        let after: Vec<(String, String)> = land_log(&store)
            .await
            .into_iter()
            .filter(|(seq, _, _)| *seq > mark)
            .map(|(_, tag, parcel)| (tag, parcel))
            .collect();
        assert_eq!(
            after,
            vec![
                ("remove".to_owned(), cover.id.to_string()),
                ("store".to_owned(), master_id.to_string()),
            ],
            "the slave's DELETE ran before the master's upsert; the store-first order \
             commits the master over a row still standing"
        );
        let rows = land_rows(&store).await;
        assert!(
            rows.contains(&master_id.to_string()),
            "the master's row is in the store: {rows:?}"
        );
        assert!(
            !rows.contains(&cover.id.to_string()),
            "the slave's row is gone: {rows:?}"
        );
    }

    /// **A removal that failed twice takes the shutdown's land stores with it.**
    /// The review's harm was that a slave removal failing "leaves that corrupt
    /// state for good since the store already committed", and reordering alone
    /// does not close it: the store would still run after the failed removal. So
    /// the stores are skipped, as `write_land` skips its store for the same
    /// reason. Under the store-first order the master's row is in the table
    /// here, which is what makes this test load-bearing rather than a restatement
    /// of the trigger.
    #[tokio::test]
    async fn a_shutdown_removal_that_fails_keeps_the_master_off_the_store() {
        let store = land_store("ferroan-region-land-shutdown-skip");
        refuse_land_deletes(&store).await;
        let region = Uuid::parse_str("00000000-0000-0000-0000-000000000074").unwrap();
        let owner = Uuid::parse_str("00000000-0000-0000-0000-000000000210").unwrap();
        let parcels = ferroan_scene::parcels::open_stored_parcels(
            Some(&store.connection),
            ferroan_scene::ObjectStoreKind::Sqlite,
            region,
            [256, 256],
            owner,
        )
        .await
        .unwrap();
        let cover = parcels.by_local_id(1).cloned().expect("the seeded cover");
        let master_id = Uuid::from_u128(0x2240_0002);
        let mut master_parcel = cover.clone();
        master_parcel.id = master_id;
        master_parcel.local_id = 2;
        master_parcel.name = "q224-must-not-land".to_owned();
        let master = ferroan_scene::StoredLand {
            parcel: master_parcel,
            bitmap: parcels.stored_bitmap(1).map(<[u8]>::to_vec),
        };

        let live = live_backup(&store, region, &cover);
        let saved = send_shutdown_backup(
            &live,
            Some(ferroan_scene::ForcedBackupAnswer {
                batch: ferroan_scene::BackupBatch::default(),
                land: vec![master],
                removals: vec![cover.id],
            }),
            None,
        )
        .await;
        let error = saved.expect_err("a removal that fails twice is reported");
        assert!(
            error.contains("a land removal failed"),
            "the ack names the failed removal: {error}"
        );
        drop(live.tx);
        live.task.await.unwrap();

        let rows = land_rows(&store).await;
        assert!(
            !rows.contains(&master_id.to_string()),
            "the store was skipped, so the master's row was never written: {rows:?}"
        );
        assert!(
            rows.contains(&cover.id.to_string()),
            "the slave's row is still standing, untouched: {rows:?}"
        );
    }

    /// A failed land write must not take the object batch with it (Q648
    /// review round): the pin's `StoreLandObject` and the object backup are
    /// separate calls, and one `QueuedBackup` can carry both, which is what
    /// `write_land` and `write_batch` run off the same message. Since Q224 the
    /// shutdown sequence puts each store on a message of its own ahead of the
    /// batch, so this drives the writer's contract directly rather than through
    /// `send_shutdown_backup`. With the land table gone the land write fails;
    /// the batch's delete still runs, and the reopened store holds the
    /// consequence. The ack carrying the land error alone does not tell the two
    /// implementations apart — the deleted group does.
    #[tokio::test]
    async fn a_failed_land_write_still_lets_the_batch_run() {
        let dir = ferroan_testkit::TempDir::new("ferroan-region-land-failure");
        let path = dir.path().join("store.db");
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/persist/seeded.db");
        std::fs::copy(fixture, &path).unwrap();
        let connection = format!("Data Source={};Version=3", path.display());
        let region = Uuid::parse_str("00000000-0000-0000-0000-000000000074").unwrap();
        let owner = Uuid::parse_str("00000000-0000-0000-0000-000000000210").unwrap();

        // The land write's payload and the batch's delete target, both from
        // this store: the default parcel's row and its one object group.
        let map = ferroan_scene::parcels::open_stored_parcels(
            Some(&connection),
            ferroan_scene::ObjectStoreKind::Sqlite,
            region,
            [256, 256],
            owner,
        )
        .await
        .unwrap();
        let parcel = map.default_parcel().cloned().unwrap();
        let land = ferroan_scene::StoredLand {
            parcel: parcel.clone(),
            bitmap: map.stored_bitmap(parcel.local_id).map(<[u8]>::to_vec),
        };
        let stored = ferroan_scene::open_objects(
            &connection,
            region,
            ferroan_scene::ObjectStoreKind::Sqlite,
        )
        .await
        .unwrap();
        let group = stored
            .first()
            .and_then(|g| g.parts.first())
            .map(|part| part.uuid)
            .expect("the fixture store holds a group");

        // The land table is gone: every land write fails, the writer's
        // startup seed included, which it logs and carries on.
        let pool = sqlx::SqlitePool::connect_with(
            sqlx::sqlite::SqliteConnectOptions::new().filename(&path),
        )
        .await
        .unwrap();
        sqlx::query("DROP TABLE land").execute(&pool).await.unwrap();
        ferroan_db::close_sqlx_pool(&pool).await;

        let (tx, rx) = tokio::sync::mpsc::channel(4);
        let task = ferroan_region::objects::spawn_backup_writer(
            rx,
            ferroan_region::config::ObjectStore {
                connection: connection.clone(),
                kind: ferroan_scene::ObjectStoreKind::Sqlite,
            },
            region,
            ferroan_scene::DefaultParcel {
                id: parcel.id,
                owner: parcel.owner,
                claim_date: parcel.claim_date,
                local_id: parcel.local_id,
            },
        );
        let (done_tx, done_rx) = tokio::sync::oneshot::channel();
        tx.send(ferroan_scene::QueuedBackup {
            batch: ferroan_scene::BackupBatch {
                save: vec![],
                delete: vec![group],
            },
            land: Some(land),
            removals: Vec::new(),
            done: Some(done_tx),
            finish: false,
        })
        .await
        .unwrap();
        let ack = tokio::time::timeout(Duration::from_secs(10), done_rx)
            .await
            .expect("the writer answered")
            .unwrap();
        assert!(ack.is_err(), "the failed land write is the ack: {ack:?}");

        // The batch ran behind it: the group is gone from the reopened store.
        let reopened = ferroan_scene::open_objects(
            &connection,
            region,
            ferroan_scene::ObjectStoreKind::Sqlite,
        )
        .await
        .unwrap();
        let present: Vec<Uuid> = reopened
            .iter()
            .filter_map(|g| g.parts.first())
            .map(|part| part.uuid)
            .collect();
        assert!(
            !present.contains(&group),
            "the batch's delete ran behind the failed land write"
        );
        drop(tx);
        task.await.unwrap();
    }

    #[tokio::test]
    async fn mysql_storage_provider_startup_does_not_open_sqlite() {
        let server = ferroan_config::Config::parse(
            "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n\
             [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
             [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
             [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
             [Map]\nGenerateMaptiles=false\n\
             [DatabaseService]\nStorageProvider=OpenSim.Data.MySQL.dll\n\
             ConnectionString=\"Data Source=127.0.0.1;Port=1;Database=ferroan;User ID=ferroan;Password=unused\"\n",
        )
        .unwrap();
        let regions = ferroan_config::Config::parse(
            "[Ferroan Test]\nRegionUUID=6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01\n\
             Location=1000,1001\nInternalAddress=127.0.0.1\nInternalPort=9100\n\
             ExternalHostName=127.0.0.1\n",
        )
        .unwrap();
        let mut config = RegionConfig::from_configs(&server, &regions).unwrap();
        assert_eq!(
            config.object_store.as_ref().map(|store| store.kind),
            Some(ferroan_scene::ObjectStoreKind::Mysql)
        );
        let settings = load_stored_settings(&mut config).await.unwrap_err();
        let settings = settings.to_string();
        assert!(
            settings.contains("could not connect to mysql"),
            "{settings}"
        );
        // Terrain is read from the MySQL store, which is not running: startup
        // stops on the MySQL connect, not on a SQLite file named by the string.
        match load_terrain(&config).await {
            Err(RunError::Terrain(text)) => {
                assert!(
                    text.starts_with("terrain store: could not connect to mysql"),
                    "{text}"
                );
            }
            Err(other) => panic!("unexpected error: {other}"),
            Ok(_) => panic!("an unreachable MySQL store loaded terrain"),
        }

        let bare = ferroan_config::Config::parse(
            "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n\
             [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
             [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
             [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
             [Map]\nGenerateMaptiles=false\n\
             [DatabaseService]\n\
             ConnectionString=Data Source=127.0.0.1;Database=ferroan;User ID=ferroan;Password=unused\n",
        )
        .unwrap();
        let bare_config = RegionConfig::from_configs(&bare, &regions).unwrap();
        assert!(bare_config.object_store.is_none());
        let bare_terrain = load_terrain(&bare_config).await.unwrap().unwrap();
        assert!(!bare_terrain.has_map());
        assert_eq!(bare_terrain.parcels().unwrap().parcels().len(), 1);
    }

    /// The Q544 install test's script: the name and the two URIs, said in
    /// one fixed order under a ceiling that lets the gated calls through.
    const WIRING_SCRIPT: &str = concat!(
        "default\n{\n    state_entry()\n    {\n",
        "        llSay(0, \"name=[\" + osGetGridName() + \"]\");\n",
        "        llSay(0, \"home=[\" + osGetGridHomeURI() + \"]\");\n",
        "        llSay(0, \"gatekeeper=[\" + osGetGridGatekeeperURI() + \"]\");\n",
        "    }\n}\n",
    );

    /// Q544: the region installs the resolved grid identity at load — the
    /// production half of `Scene.cs` 948. The frame's own open-time
    /// resolution runs with an empty default URI, so without this install a
    /// running region answers both URI getters the empty string; only this
    /// wiring carries the region's config tree and the server URI the
    /// region builds to the frame. The test drives the getters from a real
    /// script through `start_region_script`, the region start's own entry,
    /// and pins the name the region's config holds and the two URIs the
    /// server URI's normalization makes.
    #[tokio::test]
    async fn the_region_installs_the_grid_identity_at_load() {
        // Seed a SQLite store the way the region's backup writer saves one:
        // a single part holding a single LSL item, so `load_terrain` loads
        // the group and the frame holds the item the script start re-reads.
        // The row is exactly what the scene replay's `grid_part` builds —
        // the item id, the inventory type and the running flag — and the
        // start drives the same three ids the replay drives.
        let dir = ferroan_testkit::TempDir::new("ferroan-region-grid-wiring");
        let path = dir.path().join("store.db");
        let connection = format!("Data Source={};Version=3", path.display());
        let region_id = Uuid::parse_str("54400054-4400-4000-8000-000000000544").unwrap();
        let part_id = Uuid::from_u128(0x5440_0001);
        let item_id = Uuid::from_u128(0x5440_0011);
        let asset_id = Uuid::parse_str("00000000-0000-0000-0000-000005440007").unwrap();
        {
            // The schema-store fixture, copied the way the environment tests
            // copy it: the migrations and object tables exist, so `Pool::open`
            // passes its schema check and `save_groups` writes into a ready
            // store. The fixture's own rows belong to other region ids, and
            // the load below filters on this test's.
            std::fs::copy(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../fixtures/regionstore/settings.db"),
                &path,
            )
            .unwrap();
            let pool =
                ferroan_db::Pool::open(ferroan_db::Backend::Sqlite, &connection, &["RegionStore"])
                    .await
                    .unwrap();
            let mut part = ferroan_scene::blank_part();
            part.uuid = part_id;
            let mut row = ferroan_scene::blank_item(1);
            row.item_id = item_id;
            row.inv_type = ferroan_scene::INV_TYPE_LSL;
            row.running = true;
            part.items.push(row);
            ferroan_scene::save_groups(
                &pool,
                region_id,
                &[ferroan_scene::ObjectGroup {
                    from_item_id: Uuid::nil(),
                    rez_parameter: None,
                    parts: vec![part],
                }],
            )
            .await
            .unwrap();
            pool.close().await;
        }
        // The connection string carries `;`, which the ini reader ends a
        // value at outside a quote, so the value is quoted the way the
        // store-bearing inis above quote theirs.
        let server = Config::parse(&format!(
            "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n\
             [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
             [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
             [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
             [Map]\nGenerateMaptiles=false\n\
             [DatabaseService]\nConnectionString=\"{connection}\"\n\
             [OSSL]\nOSFunctionThreatLevel = Moderate\n\
             [GridInfo]\nGridName = Region Installed Grid\n"
        ))
        .unwrap();
        let regions = Config::parse(
            "[Ferroan Test]\nRegionUUID=54400054-4400-4000-8000-000000000544\n\
             Location=1000,1001\nInternalAddress=127.0.0.1\nInternalPort=9100\n\
             ExternalHostName=127.0.0.1\n",
        )
        .unwrap();
        let config = RegionConfig::from_configs(&server, &regions).unwrap();
        // The store resolution the ini above must produce: a SQLite
        // connection with no provider is the object store (`config.rs`'s
        // `provider_kind`), which is what carries the seeded group into the
        // frame.
        assert!(config.object_store.is_some());
        // The server URI the region builds from its own `ExternalHostName`
        // and listener port (`config.rs` 550), trailing slash and all — the
        // slash the `OSHHTPHost` normalization cuts.
        assert_eq!(config.server_uri, "http://127.0.0.1:9100/");
        let frame = load_terrain(&config).await.unwrap().unwrap();
        let item = ferroan_scene::RegionScriptItem {
            item_id,
            part_id,
            asset_id,
        };
        // The std channel the frame's own request plumbing carries: the
        // sink runs on the script thread and the test drains it after the
        // start's reply, with a timeout that shrinks once the first note
        // lands.
        let (tx, rx) = std::sync::mpsc::channel();
        let sink: ferroan_scene::RegionSink = Box::new(move |note| {
            let _ = tx.send(note);
        });
        let outcome = frame
            .start_region_script(
                item,
                WIRING_SCRIPT.as_bytes(),
                true,
                sink,
                ferroan_scene::EngineLayout::new("InWorldz.Phlox"),
            )
            .expect("the frame is running")
            .wait()
            .await
            .expect("the frame answered");
        assert!(
            matches!(outcome, ferroan_scene::RegionScriptOutcome::Started { .. }),
            "the wiring script did not start: {outcome:?}"
        );
        let mut says = Vec::new();
        let mut wait = Duration::from_secs(60);
        while let Ok(note) = rx.recv_timeout(wait) {
            if let ferroan_scene::RegionNote::Says(driven) = note {
                says.extend(driven);
            }
            wait = Duration::from_millis(250);
        }
        let lines: Vec<(i32, String)> = says
            .iter()
            .map(|say| {
                (
                    say.channel,
                    String::from_utf8_lossy(&say.message).into_owned(),
                )
            })
            .collect();
        assert_eq!(
            lines,
            vec![
                (0, "name=[Region Installed Grid]".to_owned()),
                (0, "home=[http://127.0.0.1:9100]".to_owned()),
                (0, "gatekeeper=[http://127.0.0.1:9100]".to_owned()),
            ],
            "the region did not install the resolved grid identity"
        );
    }

    /// Q625: the instant-message region id is the region's own even when no
    /// stored settings row exists. Every Pin10 store sets `RegionUUID =
    /// regionUUID` on the default it returns for a missing row
    /// (`SQLiteSimulationData.cs` 489-497, `MySQLSimulationData.cs` 864-865,
    /// `NullSimulationData.cs` 105-109), and `Scene.cs` 895 loads it with
    /// `RegionInfo.RegionID`, so the pin's `GridInstantMessage` always carries
    /// the region's uuid; the nil the startup used to send diverged on a fresh
    /// region whose store has no `regionsettings` row yet. The scene side —
    /// whatever `set_im_region` installs is what the outgoing message carries —
    /// is `an_inventory_offer_travels_from_the_queue_to_the_viewer` in
    /// `crates/ferroan-scene/src/frame.rs`; this is the region's choice, and
    /// `install_region_values` passes it through [`im_region_id_of`].
    #[test]
    fn the_instant_message_region_id_is_the_regions_own_without_a_row() {
        let region = Uuid::parse_str("00000000-0000-0000-0000-000000000625").unwrap();
        let server = ferroan_config::Config::parse(
            "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n\
             [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
             [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
             [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
             [Map]\nGenerateMaptiles=false\n",
        )
        .unwrap();
        let regions = ferroan_config::Config::parse(&format!(
            "[Ferroan Test]\nRegionUUID={region}\nLocation=1000,1001\n\
             InternalAddress=127.0.0.1\nInternalPort=9100\nExternalHostName=127.0.0.1\n"
        ))
        .unwrap();
        let config = RegionConfig::from_configs(&server, &regions).unwrap();
        assert_eq!(
            im_region_id_of(None, &config),
            region,
            "no stored row: the config's own id, not the nil the startup used to send"
        );
    }

    /// The other half of the same value, and the half nothing covered: the call
    /// site. The test above pins what [`im_region_id_of`] answers, and
    /// `an_inventory_offer_travels_from_the_queue_to_the_viewer` in
    /// `crates/ferroan-scene/src/frame.rs` pins that whatever
    /// [`TerrainFrame::set_im_region`]
    /// installs is what an outgoing message carries. What is left is the argument
    /// `install_region_values` passes, and a test of the helper cannot see it.
    /// Measured, not argued: reverting the call to
    /// `settings.map(|row| row.region_id).unwrap_or_default()` — the nil a fresh
    /// region's store has no row for, which `1a0a24164` fixed — builds clean and
    /// leaves all 605 tests of this crate passing over 11 result sections, and
    /// `install_region_values` is private to this binary, so no other crate can
    /// reach it either.
    ///
    /// So this reads the source, the way `serve_installs_the_region_reprioritization`
    /// below reads it for the reason its own comment gives. There is no cheaper
    /// behavioural route from here: the frame holds the installed id in a field the
    /// frame thread alone reads and exposes no accessor for, and the scene observes
    /// it only by putting it in an outgoing message, which this crate's socket
    /// harness has no decoder for.
    #[test]
    fn install_region_values_passes_the_regions_own_id_to_the_frame() {
        let source = include_str!("main.rs");
        let body = source
            .split_once("async fn install_region_values(")
            .expect("install_region_values")
            .1
            .split_once("\nasync fn ")
            .expect("the install ends at the next function");
        let call = body
            .0
            .find("frame.set_im_region(")
            .map(|start| &body.0[start..])
            .expect("the install sets the instant-message region id");
        assert!(
            call.starts_with("frame.set_im_region(im_region_id_of(settings, config))"),
            "the install must pass the region's own id with or without a stored row; \
             what it passes is `{}`",
            call.lines().next().unwrap_or("")
        );
    }

    /// `serve` installs the region interval and distance on the frame. The
    /// frame's built-in values match the shipped file, so a test of those
    /// defaults still passes when the call is deleted. A non-default pair
    /// is what the call stores.
    #[tokio::test]
    async fn serve_installs_the_region_reprioritization() {
        let source = include_str!("startup.rs");
        let rest = source.split_once("async fn serve(").expect("serve").1;
        // `serve` is the driver now: its body runs to the first brace at
        // column zero, and the stages below it are the moved body, one
        // function per stage. The slice the assertions read is the called
        // stages' own text in the driver's call order, so a marker that
        // leaves the startup path reddens the test.
        let (driver, below) = rest.split_once("\n}\n").expect("the driver's close");
        let mut calls: Vec<(usize, &str)> = [
            "stage_config",
            "stage_environment",
            "stage_listeners",
            "stage_caps",
            "stage_workers",
            "stage_estate",
            "stage_http",
            "stage_register",
            "stage_circuits",
            "stage_shutdown",
        ]
        .iter()
        .map(|stage| {
            let at = driver
                .find(&format!("{stage}("))
                .unwrap_or_else(|| panic!("{stage}: the driver does not call the stage"));
            (at, *stage)
        })
        .collect();
        calls.sort();
        let mut body = String::new();
        let mut rest_stages = below;
        for (_, stage) in &calls {
            let open = rest_stages
                .find(&format!("async fn {stage}("))
                .unwrap_or_else(|| panic!("{stage}: the stages do not hold it"));
            let after = &rest_stages[open..];
            let close = after.find("\n}\n").expect("the stage's close");
            body.push_str(&after[..close + 3]);
            body.push('\n');
            rest_stages = &after[close..];
        }
        let call = body
            .find("frame.set_reprioritize(")
            .map(|start| &body[start..])
            .expect("serve installs reprioritization");
        assert!(
            call.contains("config.reprioritization_interval_ms"),
            "serve must pass the region interval"
        );
        assert!(
            call.contains("config.root_reprioritization_distance"),
            "serve must pass the region distance"
        );

        let server = ferroan_config::Config::parse(
            "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n\
             [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
             [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
             [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
             [Map]\nGenerateMaptiles=false\n\
             [InterestManagement]\nReprioritizationInterval=7500\n\
             RootReprioritizationDistance=48\n\
             [DatabaseService]\n\
             ConnectionString=Data Source=127.0.0.1;Database=ferroan;User ID=ferroan;Password=unused\n",
        )
        .unwrap();
        let regions = ferroan_config::Config::parse(
            "[Ferroan Test]\nRegionUUID=6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01\n\
             Location=1000,1001\nInternalAddress=127.0.0.1\nInternalPort=9100\n\
             ExternalHostName=127.0.0.1\n",
        )
        .unwrap();
        let config = RegionConfig::from_configs(&server, &regions).unwrap();
        assert!(config.object_store.is_none());
        assert_eq!(config.reprioritization_interval_ms, 7500.0);
        assert_eq!(config.root_reprioritization_distance, 48.0);
        let frame = load_terrain(&config).await.unwrap().unwrap();
        assert_eq!(frame.reprioritize_settings(), (2000.0, 32.0));
        frame.set_reprioritize(
            config.reprioritization_interval_ms,
            config.root_reprioritization_distance,
        );
        assert_eq!(frame.reprioritize_settings(), (7500.0, 48.0));
    }

    /// One stage's own text in `startup.rs`, from its signature to the brace at
    /// column zero that closes it: the slice this file's other source
    /// assertions read.
    fn startup_stage<'a>(source: &'a str, name: &str) -> &'a str {
        let open = source
            .find(&format!("async fn {name}("))
            .unwrap_or_else(|| panic!("{name}: the startup does not hold it"));
        let after = &source[open..];
        let close = after.find("\n}\n").expect("the stage's close");
        &after[..close + 3]
    }

    /// Q646's two wiring changes live in the stages Q795d split `serve` into,
    /// and no test drives `serve`: the endpoint test builds its own
    /// `CapsRegistry` over the grant set `caps_policy::cap_grants` builds and
    /// its own `RegionImage`, so neither line is observed by anything that runs
    /// the region. Deleting either would leave the suite green while a shipped
    /// region refused `MapLayer` on every agent and answered 404 for every
    /// `regionImage`. The source assertion is what reddens on that deletion, in
    /// the shape this file's other source assertions already use; the compiler
    /// cannot stand in for it, because a wholesale deletion removes the binding
    /// with the use.
    #[test]
    fn serve_grants_the_map_layer_cap_and_registers_the_region_image_route() {
        let source = include_str!("startup.rs");

        let caps = startup_stage(source, "stage_caps");
        let built = caps
            .find("ferroan_region::world_map::map_layer_service()")
            .expect(
                "stage_caps must build the MapLayer service the pin's OnRegisterCaps \
                 (272) registers",
            );
        let registry = caps
            .find("CapsRegistry::with_grants(")
            .expect("stage_caps builds the region's cap registry");
        assert!(
            built < registry,
            "the service is built at {built} and the registry opens at {registry}, so \
             the registry cannot be the one answering with it"
        );
        assert!(
            caps[registry..].contains("map_layer,"),
            "the service must be composed into the chain the registry answers from and \
             not only bound beside it"
        );

        let http = startup_stage(source, "stage_http");
        assert!(
            http.contains("ferroan_region::world_map::RegionImage::new("),
            "stage_http must build the region image the pin's AddHandlers (235) \
             registers, from the stored settings row's tile id"
        );
        assert!(
            http.contains("app.merge(region_image.routes())"),
            "stage_http must merge the regionImage route into the region's server; \
             without it the name the pin registers is not served"
        );
    }

    /// The attachments wiring (Q571b), both halves: `load_terrain` installs
    /// the resolved section and the gate's input — the frame's own door
    /// reads the active state back, on with the gate open and dark with it
    /// closed — and `stage_config`'s branch and the registration's content
    /// hold the pin's shape: the four commands register only while the
    /// module is
    /// active, the pin's warning logs only when the section is on and the
    /// gate says no, and the four register in the pin's order, each with its
    /// ported help constant and its own frame door. The console registry exports
    /// no enumerator, so
    /// the branch and the registration are the source's, as the
    /// reprioritization test's source half is; the install is the frame's
    /// real answer.
    #[tokio::test]
    async fn the_attachments_wiring_installs_the_section_and_gates_the_console() {
        let base = "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n\
             [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
             [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
             [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
             [Map]\nGenerateMaptiles=false\n\
             [DatabaseService]\n\
             ConnectionString=Data Source=127.0.0.1;Database=ferroan;User ID=ferroan;Password=unused\n";
        let regions = ferroan_config::Config::parse(
            "[Ferroan Test]\nRegionUUID=6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01\n\
             Location=1000,1001\nInternalAddress=127.0.0.1\nInternalPort=9100\n\
             ExternalHostName=127.0.0.1\n",
        )
        .unwrap();
        async fn active_of(
            server: &ferroan_config::Config,
            regions: &ferroan_config::Config,
        ) -> bool {
            let config = RegionConfig::from_configs(server, regions).unwrap();
            let frame = load_terrain(&config).await.unwrap().unwrap();
            frame
                .attachments_active()
                .map_err(|error| error.to_string())
                .unwrap()
                .wait()
                .await
                .map_err(|error| error.to_string())
                .unwrap()
        }

        // The gate open and the section on: the frame answers active.
        let open = ferroan_config::Config::parse(&format!(
            "{base}[Attachments]\nEnabled=true\n\
             [Modules]\nInventoryAccessModule=BasicInventoryAccessModule\n"
        ))
        .unwrap();
        assert!(
            active_of(&open, &regions).await,
            "the installed module reads back active"
        );
        // The section on but the gate's input absent: the frame answers dark.
        let dark =
            ferroan_config::Config::parse(&format!("{base}[Attachments]\nEnabled=true\n")).unwrap();
        assert!(
            !active_of(&dark, &regions).await,
            "the gate's input darkens the install"
        );

        // The startup stage's branch: the readback feeds `if active`, the
        // registration sits inside it, and the warning sits behind the
        // section's own verdict in the else-if. Q795d moved `serve`'s body
        // into one function per stage, so the slice reads the stage the
        // driver calls — the stage's own text, and the driver's call of it —
        // in the form `serve_installs_the_region_reprioritization` uses, and
        // narrower than the whole of `startup.rs`: a marker that leaves the
        // startup path reddens the test.
        let source = include_str!("main.rs");
        let startup = include_str!("startup.rs");
        let (driver, stages) = startup
            .split_once("async fn serve(")
            .expect("serve")
            .1
            .split_once("\n}\n")
            .expect("the driver's close");
        assert!(
            driver.contains("stage_config("),
            "the driver calls the stage the attachments wiring lives in"
        );
        let body = stages
            .split_once("async fn stage_config(")
            .expect("stage_config")
            .1
            .split_once("\n}\n")
            .expect("the stage's close")
            .0;
        let at = |needle: &str| {
            body.find(needle)
                .unwrap_or_else(|| panic!("stage_config lost {needle}"))
        };
        assert!(at("let active = frame") < at("if active {"));
        assert!(at("if active {") < at("register_attachments_console("));
        assert!(at("register_attachments_console(") < at("} else if config.attachments.enabled {"));
        assert!(
            at("} else if config.attachments.enabled {")
                < at("tracing::warn!(\"{}\", ferroan_scene::attachments::GATE_WARNING)")
        );

        // The registration: four commands, and each registration's own piece
        // holds its own words, its own help constant and its own frame door —
        // and none of the other three doors, so a closure's body cannot sit
        // behind another's words.
        let reg = source
            .split_once("fn register_attachments_console(")
            .expect("register_attachments_console")
            .1
            .split_once("\n}\n")
            .expect("the registration ends at its own brace")
            .0;
        let doors = [
            ".set_auto_grant_attach_perms(",
            ".debug_attachments_log(",
            ".debug_attachments_status(",
            ".show_attachments(",
        ];
        let pieces: Vec<&str> = reg.split("register_console_command(").skip(1).collect();
        assert_eq!(pieces.len(), 4, "the four commands register once each");
        for (index, piece) in pieces.iter().enumerate() {
            let words = match index {
                0 => "&[\"set\", \"auto_grant_attach_perms\"]",
                1 => "&[\"debug\", \"attachments\", \"log\"]",
                2 => "&[\"debug\", \"attachments\", \"status\"]",
                _ => "&[\"attachments\", \"show\"]",
            };
            let help = match index {
                0 => "attachments::HELP_SET_AUTO_GRANT_ATTACH_PERMS",
                1 => "attachments::HELP_DEBUG_ATTACHMENTS_LOG",
                2 => "attachments::HELP_DEBUG_ATTACHMENTS_STATUS",
                _ => "attachments::HELP_SHOW_ATTACHMENTS",
            };
            assert!(piece.contains(words), "registration {index} lost its words");
            assert!(piece.contains(help), "registration {index} lost its help");
            for (door_index, door) in doors.iter().enumerate() {
                assert_eq!(
                    piece.contains(door),
                    door_index == index,
                    "registration {index} carries {door} behind the wrong words"
                );
            }
        }
    }

    /// `serve` installs the stored terrain row on the frame and the region's own
    /// handshake builder beside it, before the write worker can take a job
    /// (Q621). The harness never runs that part of `serve`, and neither half of
    /// the install is new machinery: `TerrainSettings::from_stored` over a real
    /// store row is what
    /// `region_info_write::tests::a_terrain_packet_moves_the_row_and_resends_the_handshake`
    /// installs, and `terrain_handshake_for` is what this file's own packet tests
    /// drive. What no test could see is that `serve` performs them, on the row it
    /// loaded, in front of the worker. A frame that misses the install starts on
    /// [`ferroan_scene::TerrainSettings::default`], so the first terrain write
    /// would store those defaults over the row's other corners, and the resend
    /// would answer zero with the log line saying a builder was never installed.
    ///
    /// The arrangement is `serve_installs_the_region_reprioritization`'s, for the
    /// same reason: `serve`'s body is the subject, so the call is asserted in it.
    /// A test that repeated the two expressions would pass with the body deleted,
    /// which is the mutation this one exists to refuse. The installs are pinned
    /// as awaited as well: both frame methods hand back the frame's `Pending`,
    /// and a dropped `wait` is the fire-and-forget refactor the two slice
    /// assertions below refuse.
    #[test]
    fn serve_installs_the_terrain_row_and_the_handshake_builder() {
        let source = include_str!("startup.rs");
        let rest = source.split_once("async fn serve(").expect("serve").1;
        // `serve` is the driver now: its body runs to the first brace at
        // column zero, and the stages below it are the moved body, one
        // function per stage. The slice the assertions read is the called
        // stages' own text in the driver's call order, so a marker that
        // leaves the startup path reddens the test.
        let (driver, below) = rest.split_once("\n}\n").expect("the driver's close");
        let mut calls: Vec<(usize, &str)> = [
            "stage_config",
            "stage_environment",
            "stage_listeners",
            "stage_caps",
            "stage_workers",
            "stage_estate",
            "stage_http",
            "stage_register",
            "stage_circuits",
            "stage_shutdown",
        ]
        .iter()
        .map(|stage| {
            let at = driver
                .find(&format!("{stage}("))
                .unwrap_or_else(|| panic!("{stage}: the driver does not call the stage"));
            (at, *stage)
        })
        .collect();
        calls.sort();
        let mut body = String::new();
        let mut rest_stages = below;
        for (_, stage) in &calls {
            let open = rest_stages
                .find(&format!("async fn {stage}("))
                .unwrap_or_else(|| panic!("{stage}: the stages do not hold it"));
            let after = &rest_stages[open..];
            let close = after.find("\n}\n").expect("the stage's close");
            body.push_str(&after[..close + 3]);
            body.push('\n');
            rest_stages = &after[close..];
        }
        let row = body
            .find("let stored_terrain = region_settings")
            .expect("serve maps the row it loaded");
        // The whole call, not the method name: `serve` could keep both methods
        // and still install something else, and the row is the point of the
        // install. A default in place of `stored_terrain` is the mutation this
        // refuses.
        let terrain = body
            .find("frame.set_terrain_settings(stored_terrain)")
            .expect("serve installs the terrain settings");
        let builder = body
            .find("frame.set_handshake_builder(Arc::new(move |agent, terrain| {")
            .expect("serve installs the handshake builder");
        let worker = body
            .find("spawn_write_worker(")
            .expect("serve spawns the write worker");
        assert!(
            row < terrain && terrain < builder && builder < worker,
            "the row, the install, the builder and the worker must appear in that order \
             in serve, the worker being the first thing that can take a job: row at {row}, \
             terrain at {terrain}, builder at {builder}, worker at {worker}"
        );

        let install = &body[row..builder];
        assert!(
            install.contains(".map(ferroan_scene::TerrainSettings::from_stored)"),
            "the install must map the row `serve` loaded rather than build a fresh one; \
             what it reads is `{}`",
            install.lines().next().unwrap_or("")
        );
        assert!(
            install.contains(".unwrap_or_default();"),
            "a region with no stored row must start from the fresh `RegionSettings` the \
             pin's initialisers give, which is `TerrainSettings::default`"
        );
        assert!(
            install.contains("let handshake_config = config.handshake.clone();")
                && install.contains("let handshake_caps = caps.clone();"),
            "the builder must be made from the region's own config and caps registry, the \
             same two the login send reads, so the resend and the login agree on every \
             field they share"
        );
        assert!(
            body.contains(
                "terrain_handshake_for(&handshake_config, &handshake_caps, agent, terrain)"
            ),
            "the installed builder must be the region's own `terrain_handshake_for` and \
             not a stand-in: the resent packet's fields are its and no other's"
        );

        // Both installs are awaited, not fire-and-forget: the frame methods
        // hand back the frame's `Pending`, and a dropped wait leaves the
        // request queued behind the worker's first job. The same slice idiom
        // as the install check above: the wait must sit between the fragments
        // it orders.
        assert!(
            body[terrain..builder].contains("pending.wait().await"),
            "the terrain install must be awaited before the builder goes in: a dropped \
             `pending.wait()` leaves `SetTerrainSettings` racing the worker's first job"
        );
        assert!(
            body[builder..worker].contains("pending.wait().await"),
            "the builder install must be awaited before the worker is spawned: a dropped \
             `pending.wait()` leaves `SetHandshakeBuilder` racing the worker's first job"
        );
    }

    /// `serve` hands the frame `load_terrain` returned to the remote admin it
    /// builds, in both bind shapes (Q696's self-review). The admin's reset body
    /// writes the region's parcels only through that frame: an admin built with
    /// one writes the map
    /// (`the_recorded_reset_cases_write_what_the_pin_writes`), and one built
    /// without answers the identical `success` true reply and writes nothing
    /// (`a_region_without_a_frame_answers_the_reply_and_writes_nothing`), so the
    /// reply alone cannot tell the two apart. What no test could see is that
    /// `serve` passes the frame and not `None`: both behavioural tests build
    /// their own admin, so replacing `terrain.clone()` with `None` in the
    /// `admin_region` closure leaves every one of them green while a reset
    /// silently writes no parcel.
    /// The arrangement is `serve_installs_the_terrain_row_and_the_handshake_builder`'s,
    /// for the same reason: `serve`'s body is the subject, so the argument is
    /// asserted in it. A test that built an admin from `terrain` and drove a
    /// reset would pass with `serve`'s argument deleted, which is the mutation
    /// this one exists to refuse.
    #[test]
    fn serve_hands_the_loaded_frame_to_the_remote_admin() {
        let source = include_str!("startup.rs");
        let rest = source.split_once("async fn serve(").expect("serve").1;
        // `serve` is the driver now: its body runs to the first brace at
        // column zero, and the stages below it are the moved body, one
        // function per stage. The slice the assertions read is the called
        // stages' own text in the driver's call order, so a marker that
        // leaves the startup path reddens the test.
        let (driver, below) = rest.split_once("\n}\n").expect("the driver's close");
        let mut calls: Vec<(usize, &str)> = [
            "stage_config",
            "stage_environment",
            "stage_listeners",
            "stage_caps",
            "stage_workers",
            "stage_estate",
            "stage_http",
            "stage_register",
            "stage_circuits",
            "stage_shutdown",
        ]
        .iter()
        .map(|stage| {
            let at = driver
                .find(&format!("{stage}("))
                .unwrap_or_else(|| panic!("{stage}: the driver does not call the stage"));
            (at, *stage)
        })
        .collect();
        calls.sort();
        let mut body = String::new();
        let mut rest_stages = below;
        for (_, stage) in &calls {
            let open = rest_stages
                .find(&format!("async fn {stage}("))
                .unwrap_or_else(|| panic!("{stage}: the stages do not hold it"));
            let after = &rest_stages[open..];
            let close = after.find("\n}\n").expect("the stage's close");
            body.push_str(&after[..close + 3]);
            body.push('\n');
            rest_stages = &after[close..];
        }
        // The frame is the one `load_terrain` returned, bound before the admin is
        // built; asserting the argument name alone would pass on a `terrain`
        // bound to something else, so the binding is pinned too.
        assert!(
            body.contains("let terrain = load_terrain(&config)"),
            "serve must bind the frame from `load_terrain` before building the admin"
        );
        // Whitespace-insensitive: both branches write the chain the same way,
        // so one squashed needle covers both shapes. Counting constructions
        // rather than matching a whole call keeps the check honest about a
        // trailing comma the two shapes differ in. The needle carries the
        // create-context link Q689's listener builds, the services link Q694a's
        // exists body posts through and the two startup keys Q692's restart and
        // shutdown read, so it reddens if any of the three is dropped.
        let squashed: String = body.chars().filter(|c| !c.is_whitespace()).collect();
        let total = squashed.matches("RemoteAdmin::new(").count();
        let framed = squashed
            .matches("RemoteAdmin::new(&config.remote_admin)?.with_create_context(create_context.clone()).with_region(admin_region()).with_services(admin_services()).with_startup(admin_startup())")
            .count();
        // Two constructions — `BindPolicy::Shared` on the region's own HTTP
        // server and `BindPolicy::Listen` on a dedicated listener. A count that
        // drifts from two means a shape was added or dropped, which this test
        // must see rather than pass over.
        assert_eq!(
            total, 2,
            "serve builds the remote admin twice, for the shared and the dedicated bind"
        );
        // Every construction carries all four attachments. Skipping
        // `.with_region(admin_region())` is the first mutation this refuses: a
        // region-less body answers the same `success` true reply. Skipping Q689's
        // `.with_create_context(create_context.clone())` reddens it the same way
        // and leaves create region unimplemented. Skipping Q694a's leaves
        // `services` at `None`, so exists answers the pin's null-reference text.
        // Skipping Q692's `.with_startup(admin_startup())` leaves both
        // `[Startup]` keys at `Default`, so a restart with
        // `InworldRestartShutsDown` set schedules the region start instead of the
        // process end and `SkipDelayOnEmptyRegion` never shortens a wait.
        assert_eq!(
            framed, total,
            "every `RemoteAdmin::new` in serve attaches the region through
             `with_region(admin_region())`, the two services through
             `with_services(admin_services())` and Q692's two startup keys
             through `with_startup(admin_startup())`, behind the create-context
             link Q689 adds; skipping one writes no parcel, answers the throw,
             or restarts the region when the pin ends the process"
        );
        // The region's frame is the loaded one: `frame: None` in the closure is
        // the mutation this refuses, in the shape `serve` now carries it.
        assert_eq!(
            squashed.matches("frame:terrain.clone()").count(),
            1,
            "the admin region closure hands the loaded frame to the region, not `None`"
        );
    }

    /// `serve` attaches the region's runtime stop to the slot the listener
    /// carries (Q690). `admin_delete_region` and `admin_close_region` run the
    /// region's stop through that slot and answer `the region has no runtime
    /// stop attached` when it holds nothing, so with the install deleted a
    /// production region answers the pin's `success` true reply and stops
    /// nothing — and every behavioural test of those two bodies builds its own
    /// `AdminRegion` over its own slot, so each stays green. A second
    /// `StopSlot` handed to the stage that builds the listener is the same hole
    /// from the other side: the handle installs, the reply is identical, and no
    /// listener reads the slot it went into. The arrangement is
    /// `serve_hands_the_loaded_frame_to_the_remote_admin`'s, for the same
    /// reason: `serve`'s body is the subject, so the argument is asserted in it.
    /// A test that built its own slot and drove a delete would pass with
    /// `serve`'s install deleted, which is the mutation this one exists to
    /// refuse.
    #[test]
    fn serve_attaches_the_runtime_stop_to_the_listeners_slot() {
        let source = include_str!("startup.rs");
        let rest = source.split_once("async fn serve(").expect("serve").1;
        // The driver's own text and the stage that builds the listener, sliced
        // the way the test above slices them: the install is in the driver and
        // the closure that reads the slot is in the stage.
        let (driver, below) = rest.split_once("\n}\n").expect("the driver's close");
        let open = below
            .find("async fn stage_listeners(")
            .expect("stage_listeners");
        let after = &below[open..];
        let close = after.find("\n}\n").expect("the stage's close");
        let squashed_driver: String = driver.chars().filter(|c| !c.is_whitespace()).collect();
        let squashed_stage: String = after[..close + 3]
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        // One slot, built in the driver and handed on. `AdminRegion::stop` is a
        // required field, so a closure that drops it does not compile; these
        // two are what name the lines a reader has to keep together.
        assert_eq!(
            squashed_driver.matches("StopSlot::new()").count(),
            1,
            "serve builds the region's stop slot once, and the listener reads that \
             one"
        );
        assert!(
            squashed_driver.contains("stage_listeners(&config,&terrain,&start_chat,&stop_slot)"),
            "serve hands the slot it built to `stage_listeners`; a fresh slot at the \
             call installs the handle where no listener reads it"
        );
        assert!(
            squashed_stage.contains("stop_slot:&Arc<ferroan_region::remote_admin::StopSlot>"),
            "`stage_listeners` takes the slot as a parameter"
        );
        assert_eq!(
            squashed_stage.matches("stop:Arc::clone(stop_slot)").count(),
            1,
            "the region closure hands the slot to `AdminRegion`, once, for both binds"
        );
        // The install sits in the gap between the two stages that bracket it:
        // `stage_workers` yields the simulation the handle stops and
        // `stage_estate` takes that simulation mutably, so the code as written
        // compiles in neither other order — and the assertion is what says so,
        // in the words a reader needs when the gap moves.
        let workers = driver
            .find("stage_workers(")
            .expect("the driver calls stage_workers");
        let estate = driver
            .find("stage_estate(")
            .expect("the driver calls stage_estate");
        let install = driver
            .find("stop_slot.install(")
            .expect("the driver installs the handle");
        // `stage_http` is the bound that makes `STOP_NOT_ATTACHED` unreachable in
        // production, and the reason is where the sockets are read rather than
        // where they are bound: `stage_listeners` binds them and spawns nothing
        // but the shutdown signal, and the `axum::serve` tasks that accept are
        // spawned inside `stage_http`, so a request arriving earlier waits in the
        // kernel's backlog. The two bounds above do not reach that far: an install
        // moved past `stage_estate` and still before `stage_http` satisfies them,
        // compiles — the mutable borrow `stage_estate` takes has ended by then —
        // and would leave a delete served in that window destroying every scene
        // object before answering a refusal the pin cannot produce.
        let http = driver
            .find("stage_http(")
            .expect("the driver calls stage_http");
        assert!(
            workers < install && install < estate && install < http,
            "the handle is installed after `stage_workers`, before `stage_estate` and \
             before `stage_http`, whose stage spawns the tasks that accept"
        );
        assert_eq!(
            squashed_driver.matches("stop_slot.install(").count(),
            1,
            "serve installs one handle into the slot"
        );
        // The handle's eight arguments, and the one seat this row leaves empty.
        // `kick` is the sender that flips the circuits watch, which ends the
        // dispatch task that answers the very call the stop runs for, so the stop
        // takes `Scene.Close`'s kick loop over the sessions when it is `None`;
        // `save` is the process's writer through the queue-only seat, so a stop
        // writes the batch `Backup(true)` collected and leaves the writer's task
        // handle to the shutdown that ends and joins it. A watch sender in the
        // `kick` seat, an owned writer in the `save` seat, or a ninth argument
        // reddens this.
        assert!(
            squashed_driver.contains(concat!(
                "stop_slot.install(Arc::new(",
                "ferroan_region::region_stop::RegionStop::new(",
                "config.id,config.name.clone(),terrain.clone(),simulation.clone(),",
                "None,start_chat.clone(),",
                "object_backup.as_ref().map(|live|BackupSink::Shared(live.sender())),",
                "ferroan_region::region_stop::STOP_BOUND,)))"
            )),
            "the handle takes the region's id, name, frame, simulation and chat \
             route with the stop bound, no circuits watch, and the process's \
             writer through the queue-only seat"
        );
    }

    /// `serve` binds the experience write caps' two handles (Q669's review
    /// round's FIX): the acquire gate in `stage_estate`, after the estate load
    /// and the sibling gate, the way `region_info_gate` is bound, and the
    /// frame-thread metadata scene in `stage_workers`, where the media
    /// capability binds its own scene.
    ///
    /// No unit test can see these two binds: the cap replay binds its own
    /// stand-ins and the frame-binding test binds `FrameMetadataScene` itself,
    /// and the harness never runs `serve`. What no test could see is that the
    /// shipped startup performs the binds — a stage that drops one ships the
    /// region the review round named: the fourteen names granted and the two
    /// inputs they need never supplied, so the POST creates nothing and
    /// `GetMetadata` answers the absent-part document for every request. A
    /// source-structure witness in the shape of the two `serve_installs_*`
    /// tests above: the called stages' own text in the driver's call order, so
    /// a marker that leaves the startup path reddens the test.
    #[test]
    fn serve_binds_the_experience_handles() {
        let source = include_str!("startup.rs");
        let rest = source.split_once("async fn serve(").expect("serve").1;
        // `serve` is the driver: its body runs to the first brace at column
        // zero, and the stages below it are the moved body, one function per
        // stage. The slices the assertions read are the two stages' own text.
        let (driver, below) = rest.split_once("\n}\n").expect("the driver's close");
        let mut calls: Vec<(usize, &str)> = ["stage_workers", "stage_estate"]
            .iter()
            .map(|stage| {
                let at = driver
                    .find(&format!("{stage}("))
                    .unwrap_or_else(|| panic!("{stage}: the driver does not call the stage"));
                (at, *stage)
            })
            .collect();
        calls.sort();
        let mut held: Vec<(&str, String)> = Vec::new();
        let mut rest_stages = below;
        for (_, stage) in &calls {
            let open = rest_stages
                .find(&format!("async fn {stage}("))
                .unwrap_or_else(|| panic!("{stage}: the stages do not hold it"));
            let after = &rest_stages[open..];
            let close = after.find("\n}\n").expect("the stage's close");
            held.push((stage, after[..close + 3].to_owned()));
            rest_stages = &after[close..];
        }

        let (_, workers) = held
            .iter()
            .find(|(stage, _)| *stage == "stage_workers")
            .expect("stage_workers");
        let media_at = workers
            .find("media.bind_scene(")
            .expect("the media capability binds its scene");
        let metadata_at = workers
            .find("experience.bind_metadata_scene(")
            .expect("stage_workers binds the metadata scene");
        assert!(
            media_at < metadata_at,
            "the metadata bind must sit where the media capability binds its \
             scene, over the same frame"
        );
        assert!(
            workers[metadata_at..].contains("FrameMetadataScene::new(Arc::clone(frame))"),
            "the bound read is the frame-thread inventory read over the region's \
             own frame, not a stand-in"
        );

        let (_, estate) = held
            .iter()
            .find(|(stage, _)| *stage == "stage_estate")
            .expect("stage_estate");
        let gate_at = estate
            .find("region_info_gate.set(")
            .expect("the sibling gate binds");
        let acquire_at = estate
            .find("experience.bind_acquire(")
            .expect("stage_estate binds the acquire gate");
        assert!(
            gate_at < acquire_at,
            "the acquire gate must bind after the estate load and the sibling \
             gate, the way the FIX asks: the gate reads the estate identities \
             the store loaded"
        );
        let acquire = &estate[acquire_at..];
        assert!(
            acquire.contains("AcquireContext::new("),
            "the bound context is `Initialise` 61's read over the staff gate"
        );
        assert!(
            acquire.contains("&config.server"),
            "the policy string is the region config's own `[Experience] \
             ExperienceCreators` read"
        );
        assert!(
            acquire.contains("simulation.staff_gate()"),
            "the gate is the simulation's staff gate, the estate identities the \
             store loaded"
        );
    }

    /// `stage_environment` installs the region's services on the frame before
    /// the script walk (Q445's review round's FIX), and `serve` holds the
    /// strong `Arc` the installed doors upgrade weakly.
    ///
    /// No test can see these: `key_value_replay` builds its own services and
    /// calls `frame.set_service_source` on a frame it constructs, the door
    /// tests in `service_door.rs` build their own source over their own
    /// holder, and the harness never runs `serve`. What no test could see is
    /// that the shipped startup performs the install — a stage that drops it
    /// ships the region this row named: every session boxes the no-services
    /// door and the six calls answer the pin's missing-module returns (`0,12`
    /// and the three `*SL` wrapper defaults) while every test stays green. A
    /// driver that binds the holder with `_` instead of a name drops the `Arc`
    /// at the `let`, which is the same answer for the rest of the run (D240),
    /// and an install moved below the walk boxes the first sessions' doors
    /// from nothing, the thread's admission having already run. A
    /// source-structure witness in the shape of the `serve_installs_*` tests
    /// above: the called stages' own text in the driver's call order, so a
    /// marker that leaves the startup path reddens the test.
    #[test]
    fn serve_installs_the_key_value_service_source() {
        let source = include_str!("startup.rs");
        let rest = source.split_once("async fn serve(").expect("serve").1;
        // `serve` is the driver: its body runs to the first brace at column
        // zero, and the stages below it are the moved body, one function per
        // stage. The slice the assertions read is the called stage's own text.
        let (driver, below) = rest.split_once("\n}\n").expect("the driver's close");
        let mut calls: Vec<(usize, &str)> = [
            "stage_config",
            "stage_environment",
            "stage_listeners",
            "stage_caps",
            "stage_workers",
            "stage_estate",
            "stage_http",
            "stage_register",
            "stage_circuits",
            "stage_shutdown",
        ]
        .iter()
        .map(|stage| {
            let at = driver
                .find(&format!("{stage}("))
                .unwrap_or_else(|| panic!("{stage}: the driver does not call the stage"));
            (at, *stage)
        })
        .collect();
        calls.sort();
        let mut held: Vec<(&str, String)> = Vec::new();
        let mut rest_stages = below;
        for (_, stage) in &calls {
            let open = rest_stages
                .find(&format!("async fn {stage}("))
                .unwrap_or_else(|| panic!("{stage}: the stages do not hold it"));
            let after = &rest_stages[open..];
            let close = after.find("\n}\n").expect("the stage's close");
            held.push((stage, after[..close + 3].to_owned()));
            rest_stages = &after[close..];
        }
        let stage = held
            .iter()
            .find(|(name, _)| *name == "stage_environment")
            .map(|(_, text)| text)
            .expect("stage_environment");

        // Whitespace-insensitive: the needles cross rustfmt's line breaks, and
        // one squashed needle covers the shape the formatter writes.
        let squashed: String = stage.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(
            squashed.contains("RegionServices::new().with_experience(config.experience.clone(),"),
            "the installed services are the region's own, built over the config's \
             experience connector; a fresh holder answers the same missing-store \
             returns as no install at all"
        );
        // Q370b: the same shape for the email install. `start_email`'s own
        // behaviour is witnessed in `startup.rs`'s tests; what no test of that
        // function can see is whether this stage calls it and puts what comes
        // back on the services, and a stage that did neither would ship a region
        // whose `[SMTP]` section configured a module no script could reach.
        assert!(
            squashed.contains("start_email(config,&now)"),
            "the email module is built from the region's own read before the \
             services are built over it, which is the order the pin's module load \
             takes: `AddRegion` returns before it claims the interface slot when \
             the read left the module off (`EmailModule.cs` 216-219)"
        );
        assert!(
            squashed.contains(
                "services=services.with_email(Arc::clone(&installed.module),now.clone())"
            ),
            "the module `start_email` built is the one the door holds; dropping \
             this install leaves every region answering the missing-module \
             returns for `llEmail`, `llTargetedEmail` and `llGetNextEmail` while \
             every test stays green"
        );
        assert!(
            squashed.contains("ScriptServiceDoorSource::new(&services)"),
            "the source the frame installs is over the holder the stage built"
        );
        let install_at = stage
            .find("frame.set_service_source(source)")
            .expect("stage_environment installs the service source");
        assert!(
            stage[install_at..].contains("pending.wait().await"),
            "the install is awaited, as the geometry and grid installs above it \
             are: a dropped `wait` is the fire-and-forget shape the two \
             `serve_installs_*` tests above refuse"
        );
        let walk_at = stage
            .find("region_scripts::start_loaded_scripts(")
            .expect("the stage starts the script walk");
        assert!(
            install_at < walk_at,
            "the service source must be installed before the walk starts an \
             item, the window the row names and Q460's grid install shares"
        );
        assert!(
            squashed.contains("environment_module,services,email_egress,))"),
            "the stage hands the strong holder back as the fifth element of its \
             tuple and the mail worker's end as the sixth; dropping either there \
             leaves nothing for the driver to hold"
        );
        let driver_squashed: String = driver.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(
            driver_squashed
                .contains("environment_module,_services,_email_egress,)=stage_environment("),
            "the driver binds the fifth element as the named `_services`, which \
             holds the `Arc` the installed doors upgrade weakly for the run, and \
             the sixth as the named `_email_egress`, whose drop ends the mail \
             worker; `_` in either place drops it at the `let` and the doors \
             answer the pin's missing-store returns from then on (D240), while \
             the mail worker outlives the region"
        );
    }

    /// `serve` installs the environment module's door on the frame and hands
    /// the frame's settings-save queue to the write worker (Q803), and no unit
    /// test can see either: every region test in the crate builds a frame with
    /// `TerrainFrame::start_without_map` and calls the stage's own work, and
    /// none starts a region, because the harness the wiring needs is the whole
    /// of this driver's start path. This row's own frame tests drive the two
    /// entry points — `TerrainFrame::set_environment_module` and
    /// `spawn_write_worker_with_settings` — so both startup hunks could be
    /// deleted and they would stay green. That is the blind spot Q669's review
    /// round recorded for the experience handles and answered the same way: a
    /// source-structure witness over the two stages' own text, in the shape of
    /// the two `serve_installs_*` tests above, so a startup that drops the
    /// install or the handoff reddens the test instead of shipping the region.
    #[test]
    fn serve_installs_the_environment_door() {
        let source = include_str!("startup.rs");
        let rest = source.split_once("async fn serve(").expect("serve").1;
        // `serve` is the driver and the stages below it are its moved body, one
        // function per stage, exactly as `serve_binds_the_experience_handles`
        // reads them.
        let (_, below) = rest.split_once("\n}\n").expect("the driver's close");
        let stage = |name: &str| -> String {
            let open = below
                .find(&format!("async fn {name}("))
                .unwrap_or_else(|| panic!("{name}: the stages do not hold it"));
            let after = &below[open..];
            let close = after.find("\n}\n").expect("the stage's close");
            after[..close + 3].to_owned()
        };

        let workers = stage("stage_workers");
        let at_guard = workers
            .find("if let Some(frame) = terrain")
            .expect("stage_workers holds the loaded frame");
        let at_install = workers
            .find("frame.set_environment_module(simulation.environment())")
            .expect("stage_workers installs the environment module on the frame");
        let at_circuit = workers
            .find("simulation.bind_circuit(")
            .expect("stage_workers binds the circuit");
        let at_clone = workers
            .find("simulation.clone()")
            .expect("stage_workers clones the state onto another task");
        assert!(
            at_guard < at_install && at_install < at_circuit && at_circuit < at_clone,
            "the door installs over the loaded frame, before the state is bound \
             to the circuit and cloned onto another task, so the frame holds the \
             module before anything downstream reads it: \
             {at_guard} < {at_install} < {at_circuit} < {at_clone}"
        );
        assert_eq!(
            workers.matches("set_environment_module(").count(),
            1,
            "one install, and it hands the frame the state's own `Arc` rather \
             than building a module: a second instance would be a second \
             `m_DefaultEnv` for one region, the process static the pin's \
             `EnvironmentModule` carries (60)"
        );

        let estate = stage("stage_estate");
        let at_inbox = estate
            .find("frame.settings_save_inbox()")
            .expect("stage_estate takes the frame's settings-save queue");
        let at_worker = estate
            .find("spawn_write_worker_with_settings(")
            .expect("stage_estate starts the worker that drains the queue");
        let at_plain = estate
            .find("spawn_write_worker(")
            .expect("stage_estate keeps the worker the queue-less arm starts");
        assert!(
            at_inbox < at_worker && at_worker < at_plain,
            "the queue is taken once and the worker that drains it starts with \
             it, and the plain worker after it is the `None` arm's fallback: \
             {at_inbox} < {at_worker} < {at_plain}"
        );
        assert!(
            estate[at_worker..].contains("config.object_store.clone()"),
            "the worker the saves join is the one over the region's own object \
             store, so a stored settings row is the same write the five \
             viewer-driven paths make and not a second connection"
        );
    }

    /// The dwell oracle's own recording of the fixture region's handle — the
    /// top-level `handle` field of `fixtures/dwell/observations.json`, what
    /// the pin's `RegionInfo` carried for `Location=256,256`
    /// (`Util.UIntsToLong`, `RegionInfo.cs` 427-429). The round-10
    /// self-review's ask: the two config assertions below read this recording
    /// instead of a literal recomputed from the formula under test, so a
    /// `handle()` that disagrees with the pin's output reddens both.
    fn fixture_recorded_handle() -> u64 {
        let text = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/dwell/observations.json"),
        )
        .expect("the dwell fixture reads");
        let fixture: serde_json::Value =
            serde_json::from_str(&text).expect("the dwell fixture parses");
        fixture["handle"].as_u64().expect("the fixture's handle")
    }

    /// `load_terrain` installs the resolved `[Dwell]` flag and the region's
    /// own handle on the frame before the first login (Q654) — `serve` calls
    /// it before anything listens: the pin's `DefaultDwellModule.Initialise`
    /// (`DwellModule.cs` 52-63) reads the section before the first client,
    /// and `LandObject` packs `FakeID` with the scene's own handle
    /// (`RegionInfo.cs` 427-429, `LandObject.cs` 1292). The other dwell
    /// tests install their own flag and handle, and the frame's defaults
    /// (off, 0) are what a deleted or re-argumented call leaves behind with
    /// no read-back getter to show it — so the load body's source is what
    /// pins the wiring, in the form `serve_installs_the_region_reprioritization`
    /// uses for the interval pair and stricter: the two calls are matched
    /// whole, argument included. The parse beside them shows the two fields
    /// carry the shipped section's verdict and the fixture's handle, the pair
    /// the e2e test's literals stand for. The behavioural complement below
    /// drives the same load over the wire and reddens when the load's install
    /// outcome is wrong — the flag off is the pin's silence, a wrong handle
    /// packs a different fake id — while this match is what pins each call's
    /// own text, the handle install being an idempotent pair with the sound
    /// line's.
    #[test]
    fn load_terrain_installs_the_dwell_flag_and_handle() {
        let source = include_str!("main.rs");
        let body = source
            .split_once("async fn load_terrain(")
            .expect("load_terrain")
            .1
            .split_once("fn log_world_map(")
            .expect("log_world_map")
            .0;
        assert!(
            body.contains("frame\n        .set_dwell_module(config.dwell_module)"),
            "the terrain load must install the resolved [Dwell] flag, argument whole"
        );
        assert!(
            body.contains("frame\n        .set_region_handle(config.handle())"),
            "the terrain load must install the region's own handle, argument whole"
        );
        // One install of the handle in this function. The sound line at its
        // end writes the same frame field through `Request::Sound`, so a
        // second `set_region_handle` here would be a duplicate the match
        // above cannot tell apart from the first, and the record's "idempotent
        // pair" would be describing two calls of one kind.
        assert_eq!(
            body.matches("set_region_handle(").count(),
            1,
            "load_terrain installs the region handle once"
        );
        let server = ferroan_config::Config::parse(
            "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n\
             [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
             [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
             [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
             [Map]\nGenerateMaptiles=false\n\
             [Dwell]\nDwellModule = DefaultDwellModule\n\
             [DatabaseService]\n\
             ConnectionString=Data Source=127.0.0.1;Database=ferroan;User ID=ferroan;Password=unused\n",
        )
        .unwrap();
        let regions = ferroan_config::Config::parse(
            "[Ferroan Test]\nRegionUUID=6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01\n\
             Location=256,256\nInternalAddress=127.0.0.1\nInternalPort=9100\n\
             ExternalHostName=127.0.0.1\n",
        )
        .unwrap();
        let config = RegionConfig::from_configs(&server, &regions).unwrap();
        assert!(
            config.dwell_module,
            "the shipped section turns the module on"
        );
        assert_eq!(
            config.handle(),
            fixture_recorded_handle(),
            "world location 256, 256 packs the fixture's recorded handle"
        );
    }

    /// The round-4 self-review's ask: the source-text match above cannot see a
    /// call that stays in the text but stops taking effect — moved behind an
    /// early return, dead-coded — and every other dwell test installs its own
    /// flag and handle by hand, so only this test drives the production load.
    /// It runs the real `load_terrain` over the real config parse — the
    /// shipped section's verdict and the fixture's handle, the pair the
    /// literals below stand for — and then the e2e test's socket flow against
    /// the frame the load returned, so the load's install outcome is pinned on
    /// the wire. What reddens what is measured, not assumed — the battery at
    /// this tip, both halves re-run when the first-pass review asked for it:
    /// the flag call is the module's only writer, so re-argumenting it to
    /// false is the pin's silence, the driven test's 30 s wait for the reply
    /// and its red beside the source match's (`load-dwell` reddens both). The
    /// handle install is an idempotent pair: the second writer is this
    /// function's own sound line, `set_sound(config.sound_max_distance,
    /// config.handle())`, the last install `load_terrain` makes, and its
    /// `Request::Sound` arm writes the same frame field after the dwell call
    /// (Q610; `docs/found/Q654.md` names the arm's lines at the tip the
    /// battery ran at). So re-argumenting only the dwell call leaves the
    /// outcome correct — the driven test stays green and the source match
    /// reddens alone (`load-handle`) — while re-argumenting the sound line's
    /// reddens the driven test at the pin's parcel id and Q610's own driven
    /// test, so neither call is decoration. That is the pair dividing the
    /// work — the text match pins each call's own line, and the driven test
    /// reddens when no writer leaves the frame with the right handle: the
    /// handle packs the fake id's first eight bytes little-endian
    /// (`land_id.rs` 65-82), so the frame's default 0 packs a different id
    /// than the pin-recorded literal below. Q610's
    /// `load_terrain_installs_the_sounds_distance_and_the_region_handle`
    /// established the driven form in this file. The finding's "left
    /// unawaited" variant is inert at the API — both setters queue their
    /// `Request` at call time (`frame.rs` 4033-4048) and the `Pending` is
    /// only the frame's confirmation — so dropping it changes nothing the
    /// wire can see.
    ///
    /// The parcel is the generated whole-region default (`fill_unclaimed`
    /// over the empty map: local id 1, every cell marked, dwell 0.0), not the
    /// fixture's stored one: no production fixture store carries a full cover
    /// at dwell 90 (`fixtures/persist/seeded.db`'s single land row is the
    /// default at 0, and `DefaultParcel` has no dwell field to write), so the
    /// reply's dwell is the default's 0.0 and the pin-recorded full-cover
    /// parcel id — the same literal the e2e asserts off `observations.json` —
    /// is what the installed handle must pack.
    #[tokio::test]
    async fn load_terrain_installs_the_dwell_flag_and_handle_over_the_wire() {
        use ferroan_protocol::Msg;
        use ferroan_protocol::msgs::ParcelDwellReply;
        let server = ferroan_config::Config::parse(
            "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n\
             [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
             [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
             [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
             [Map]\nGenerateMaptiles=false\n\
             [Dwell]\nDwellModule = DefaultDwellModule\n\
             [Estates]\nDefaultEstateOwnerUUID=00000000-0000-0000-0000-000000000007\n",
        )
        .unwrap();
        let regions = ferroan_config::Config::parse(
            "[Ferroan Test]\nRegionUUID=6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01\n\
             Location=256,256\nInternalAddress=127.0.0.1\nInternalPort=9100\n\
             ExternalHostName=127.0.0.1\n",
        )
        .unwrap();
        let config = RegionConfig::from_configs(&server, &regions).unwrap();
        assert!(
            config.object_store.is_none(),
            "the driven load takes the storeless path: no DatabaseService section"
        );
        assert!(
            config.dwell_module,
            "the shipped section turns the module on"
        );
        assert_eq!(
            config.handle(),
            fixture_recorded_handle(),
            "the config's handle is the oracle's recording for 256, 256"
        );

        // The production load itself — not a hand-built frame.
        let frame = load_terrain(&config)
            .await
            .unwrap()
            .expect("load_terrain builds a frame");

        let mut harness = Harness::with_god_account(Some(frame)).await;
        let expect = harness.admit(false, false).await;
        let socket = open(&harness, expect).await;
        wait_packet(&socket, RegionHandshake::ID).await;
        movement(&socket, expect, 2).await;
        wait_arrival(&socket).await;

        let mut request = ferroan_protocol::msgs::ParcelDwellRequest::default();
        request.agent_data.agent_id = expect.agent_id;
        request.agent_data.session_id = expect.session_id;
        request.data.local_id = 1;
        send(&socket, &request, 3).await;

        // The arrival's own packets may still be in flight; collect until the
        // reply shows up.
        let reply = tokio::time::timeout(Duration::from_secs(30), async {
            let mut bytes = [0; 4096];
            loop {
                let len = socket.recv(&mut bytes).await.unwrap();
                let packet = parse_packet(&bytes[..len]).unwrap();
                if packet.id == ParcelDwellReply::ID {
                    return packet.decode::<ParcelDwellReply>().unwrap();
                }
            }
        })
        .await
        .expect("the dwell reply arrives");
        assert_eq!(reply.agent_data.agent_id, expect.agent_id);
        assert_eq!(reply.data.local_id, 1);
        assert_eq!(
            reply.data.dwell, 0.0,
            "the generated default parcel's dwell rides the reply as the pin's F32"
        );
        assert_eq!(
            reply.data.parcel_id.to_string(),
            "00000100-0000-0100-fc00-0000fc000000",
            "the pin's dwell-sent parcel id: the full cover's last cell with the handle load_terrain installed"
        );
        harness.finish().await.unwrap();
    }

    /// Q704's call-site pin, in the dwell test's own shape: the ban keys'
    /// install is one line in `load_terrain`, argument whole, and the text
    /// match reddens when the line moves or the argument is re-spelled.
    #[test]
    fn load_terrain_installs_the_ban_lines() {
        let source = include_str!("main.rs");
        let body = source
            .split_once("async fn load_terrain(")
            .expect("load_terrain")
            .1
            .split_once("fn log_world_map(")
            .expect("log_world_map")
            .0;
        assert!(
            body.contains("frame\n        .set_ban_lines(config.ban_lines.clone())"),
            "the terrain load must install the resolved [LandManagement] ban keys, argument whole"
        );
        assert_eq!(
            body.matches("set_ban_lines(").count(),
            1,
            "load_terrain installs the ban lines once"
        );
    }

    /// Q704's driven witness, in the world-map install's shape (that row's
    /// review check 4): dropping the `set_ban_lines` install from
    /// `load_terrain` would leave every other test green on the frame's field
    /// initials, so the production load is driven with a `[LandManagement]`
    /// section that resolves away from them and the frame's read-back is asked
    /// what it holds.
    #[tokio::test]
    async fn load_terrain_installs_the_ban_lines_the_keys_resolve() {
        let server = Config::parse(
            "[Network]\nbind_ip_address=127.0.0.1\nhttp_listener_port=9000\n\
             [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
             [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
             [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
             [Map]\nGenerateMaptiles=false\n\
             [LandManagement]\nDisableParcelBans=true\nShowParcelBansLines=true\nBanLineSafeHeight=40\n",
        )
        .unwrap();
        let regions = Config::parse(
            "[Ferroan Test]\nRegionUUID=00000000-0000-0000-0000-000000000074\n\
             Location=1000,1001\nInternalAddress=127.0.0.1\nInternalPort=9100\n\
             ExternalHostName=127.0.0.1\n",
        )
        .unwrap();
        let config = RegionConfig::from_configs(&server, &regions).unwrap();
        assert!(
            !config.ban_lines.forceful && !config.ban_lines.show_lines,
            "the ini reached the config: 143-144's fold and 147-148's"
        );
        assert_eq!(config.ban_lines.safe_height, 40.0, "kept as read (146)");

        let frame = load_terrain(&config)
            .await
            .unwrap()
            .expect("load_terrain builds a frame");
        let held = frame
            .ban_lines()
            .expect("the frame is running")
            .wait()
            .await
            .expect("the read-back answers");
        assert_eq!(
            held, config.ban_lines,
            "the frame holds the resolved three, install and read-back included"
        );
        assert_ne!(
            held,
            ferroan_scene::BanLines::default(),
            "the read-back is the install's, not the field initials a dropped install would leave"
        );
        drop(frame);
    }

    /// The startup path opens the experience connector before the terrain
    /// (Q641's review): a grid region whose remote connector cannot name its
    /// service does not start, and the error is the config error, not the
    /// terrain's. The unreachable MySQL store behind the gate is what makes
    /// the wiring's absence fail fast: delete the `resolve_experience` call
    /// and startup stops on the terrain instead, which this test reddens on.
    /// This is the only test that calls `serve`. It used to be the only one
    /// that *could*: `ferroan_log::install`'s `try_init` answered
    /// `AlreadyInstalled` to a second caller before any stage ran. Q819 made
    /// that install re-point the registry's one subscriber instead, so a
    /// second caller now reaches the stages, and `serve` binds the region's
    /// listeners in `stage_listeners` — the port below is the region's own —
    /// so a second caller would take this one's.
    #[tokio::test]
    async fn serve_stops_on_a_remote_connector_that_cannot_name_its_service() {
        // `serve`'s first statement arms the region's restart door, which is the
        // process-global slot `hold_restart_slots` serialises: without the gate
        // this row's arm drops the sender a Q726 wire row's `door.changed()` is
        // waiting on, and that row reads the closed channel as an answer.
        let _slots = hold_restart_slots().await;
        let server = ferroan_config::Config::parse(
            "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n\
             [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
             [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
             [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
             [Map]\nGenerateMaptiles=false\n\
             [Modules]\nExperienceServices = RemoteExperienceServicesConnector\n\
             [DatabaseService]\nStorageProvider=OpenSim.Data.MySQL.dll\n\
             ConnectionString=\"Data Source=127.0.0.1;Port=1;Database=ferroan;User ID=ferroan;Password=unused\"\n",
        )
        .unwrap();
        // The same continuations as `experience.rs`'s `startup_config`, and the
        // same hazard: a `\` eats the newline and the next line's indentation,
        // so a `\n` missing before one glues `[GridService]` onto
        // `bind_ip_address` and the gate below would fail for the wrong reason —
        // a missing URI rather than a missing section. Both are asserted before
        // `serve` runs, so the test cannot pass on a glued ini.
        assert_eq!(
            server.get("Network", "bind_ip_address"),
            Some("127.0.0.2"),
            "the ini's continuation glued the next section onto bind_ip_address"
        );
        assert_eq!(
            server.get("GridService", "GridServerURI"),
            Some("http://127.0.0.1:8003"),
            "the ini's continuation did not open the GridService section"
        );
        let regions = ferroan_config::Config::parse(
            "[Ferroan Test]\nRegionUUID=6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01\n\
             Location=1000,1001\nInternalAddress=127.0.0.1\nInternalPort=9100\n\
             ExternalHostName=127.0.0.1\n",
        )
        .unwrap();
        let config = RegionConfig::from_configs(&server, &regions).unwrap();
        match serve(
            config,
            Arc::new(ferroan_scene::script_store::ScriptStore::new()),
        )
        .await
        {
            Err(RunError::Config(error)) => {
                let text = error.to_string();
                assert!(
                    text.contains("[ExperienceService] ExperienceServerURI"),
                    "startup stopped on the wrong config error: {text}"
                );
            }
            Err(other) => panic!("startup stopped somewhere else: {other}"),
            Ok(end) => panic!("a remote connector with no section started the region: {end:?}"),
        }
    }

    /// The shared mount driven the way `serve` drives it (Q688's first-pass
    /// review): the same `shared_http_service` `serve` calls, over a real
    /// socket, with an XML-RPC body posted to `/`. The body is one the dispatch
    /// answers 200 for if it ever sees one with an address — the wrong-password
    /// `admin_broadcast` `fixtures/remote-admin/http.json` records — so the 200
    /// below can only come from the middleware and the connect-info carry
    /// together: a removed layer answers the fallback's 404, and a dropped
    /// carry answers the refusal's 404. The non-root path shows the layer
    /// passes the region on, with no dispatch CORS header on the fallback's
    /// reply.
    #[tokio::test]
    async fn the_shared_mount_dispatches_the_root() {
        let settings = ferroan_region::config::RemoteAdminSettings {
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
        let admin = Arc::new(RemoteAdmin::new(&settings).expect("a listener"));
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let address = socket.local_addr().expect("the address");
        // A stand-in for the region's own routers: the fallback answers 404
        // with no body for a path the region does not serve, as the caps
        // fallback does.
        let base = axum::Router::new().fallback(region_fallback);
        let service = shared_http_service(base, Some(admin), Arc::new(RegionMeters::new()));
        tokio::spawn(async move {
            axum::serve(socket, service)
                .await
                .expect("the listener serves");
        });
        let client = reqwest::Client::new();
        // An empty or unparsable body answers 404 from the dispatch too, so
        // only a body that would answer 200 tells the mount from no mount.
        let dispatchable = "<methodCall><methodName>admin_broadcast</methodName><params><param><value><struct>\
                            <member><name>password</name><value><string>nope</string></value></member>\
                            </struct></value></param></params></methodCall>";

        let wrong = client
            .post(format!("http://{address}/"))
            .header(reqwest::header::CONTENT_TYPE, "text/xml")
            .body(dispatchable.to_owned())
            .send()
            .await
            .expect("the root answers");
        assert_eq!(
            wrong.status().as_u16(),
            200,
            "the mount carried the root to the dispatch: a removed layer or a \
             dropped connect-info carry answers 404 here"
        );
        let reply = wrong.bytes().await.expect("the reply");
        assert!(
            String::from_utf8_lossy(&reply).contains("wrong password"),
            "the root reached the auth: {}",
            String::from_utf8_lossy(&reply)
        );

        let elsewhere = client
            .post(format!("http://{address}/simstatus"))
            .header(reqwest::header::CONTENT_TYPE, "text/xml")
            .body(dispatchable.to_owned())
            .send()
            .await
            .expect("another path answers");
        assert_eq!(
            elsewhere.status().as_u16(),
            404,
            "a path that is not the root is passed on to the region (HandleRequest 639)"
        );
        assert!(
            elsewhere
                .headers()
                .get(reqwest::header::ACCESS_CONTROL_ALLOW_ORIGIN)
                .is_none(),
            "the dispatch's CORS header is not on a reply the middleware passed on"
        );
    }

    /// The stand-in fallback the mount test serves: 404 with no body, as the
    /// caps fallback answers for a path the region does not serve.
    async fn region_fallback() -> (axum::http::StatusCode, String) {
        (axum::http::StatusCode::NOT_FOUND, String::new())
    }

    /// The dedicated listener's mount driven the way `serve` drives it (Q688's
    /// self-review): the same `dedicated_admin_mount` `serve` calls, over a
    /// real socket, in both directions of the address rule. The policy's
    /// address wins over the region's own bind address, and an empty policy
    /// address falls back to it; the decoy is TEST-NET-1, not a local address,
    /// so a mount that swapped the two inputs fails to bind rather than
    /// answering, and one that ignored the policy address binds the decoy. The
    /// posted body then proves the carry: a root request with no connect-info
    /// is refused 404 — `a_root_request_with_no_connect_info_is_refused`
    /// records the pin's answer for it — so the 200 wrong-password fault below
    /// can only come from the listener serving the router with the carry.
    #[tokio::test]
    async fn the_dedicated_listener_mount_dispatches_the_root() {
        let decoy: IpAddr = "192.0.2.7".parse().expect("a TEST-NET-1 address");
        let loopback: IpAddr = "127.0.0.1".parse().expect("a loopback address");
        let settings = ferroan_region::config::RemoteAdminSettings {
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
        let admin = Arc::new(RemoteAdmin::new(&settings).expect("a listener"));

        // The policy's address wins: with the decoy as the region's own
        // address, a swapped pair binds an interface this host does not have.
        let (listener, service) =
            dedicated_admin_mount(Arc::clone(&admin), Some(loopback), 0, decoy)
                .await
                .expect("the policy address binds");
        let bound = listener.local_addr().expect("the bound address");
        assert_eq!(bound.ip(), loopback, "the policy's address wins the bind");
        let serving = tokio::spawn(async move {
            axum::serve(listener, service)
                .await
                .expect("the listener serves");
        });

        let client = reqwest::Client::new();
        // The body `fixtures/remote-admin/http.json` records the dispatch
        // answering 200 for with the pin's wrong-password fault.
        let dispatchable = "<methodCall><methodName>admin_broadcast</methodName><params><param><value><struct>\
                            <member><name>password</name><value><string>nope</string></value></member>\
                            </struct></value></param></params></methodCall>";
        let wrong = client
            .post(format!("http://{bound}/"))
            .header(reqwest::header::CONTENT_TYPE, "text/xml")
            .body(dispatchable.to_owned())
            .send()
            .await
            .expect("the root answers");
        assert_eq!(
            wrong.status().as_u16(),
            200,
            "the mount carried the root to the dispatch: a dropped carry \
             answers the refusal's 404 here"
        );
        let reply = wrong.bytes().await.expect("the reply");
        assert!(
            String::from_utf8_lossy(&reply).contains("wrong password"),
            "the root reached the auth: {}",
            String::from_utf8_lossy(&reply)
        );
        serving.abort();

        // The fallback direction: an empty policy address binds where the
        // region's own bind address says, which is what
        // `MainServer.DefaultListenIPAddress` holds.
        let (listener, _service) = dedicated_admin_mount(Arc::clone(&admin), None, 0, loopback)
            .await
            .expect("the fallback address binds");
        let bound = listener.local_addr().expect("the bound address");
        assert_eq!(
            bound.ip(),
            loopback,
            "an empty policy address falls back to the region's own"
        );
    }

    /// The binary's own wiring, driven the way `serve` drives it (Q689's
    /// self-review): `build_create_context` over a configured `RegionConfig` —
    /// the estate store the `[EstateDataStore]` section names, the regions
    /// directory and the account URI, the four create keys as written, and the
    /// registry seeded with the process's own region from the config's name,
    /// id, location, address and scope — attached with the same
    /// `with_create_context` call `serve` makes, and a create request posted
    /// through the shared mount over a real socket. The reply must be the
    /// create flow's own body: the store the wiring opened carries the flow
    /// past the checks to the pin's own owner-details refusal, while the
    /// not-implemented stub's text would mean the context never reached the
    /// dispatch. Dropping `build_create_context`'s call or either
    /// `.with_create_context(...)` reddens this test, and a wrong seed reddens
    /// the field checks below.
    #[tokio::test]
    async fn the_serve_wiring_carries_the_create_context_to_the_dispatch() {
        let dir = ferroan_testkit::TempDir::new("ferroan-region-create-wiring");
        // The folder's own regions directory, copied out of the guard: the
        // body below owns the path it reads back, and the guard outlives it.
        let regions_dir = dir.path().join("Regions");
        // The store is the migrated fixture's copy, the way the estate
        // service's own tests take it: the open succeeds, so the pool is the
        // proof the wiring carried the configured store, and the request's
        // estate name matches nothing in it, so the flow runs to the pin's
        // own owner-details refusal.
        let store = dir.path().join("EstateStore.db");
        std::fs::copy(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/db/sqlite/EstateStore.db"),
            &store,
        )
        .expect("the fixture store");
        let server = ferroan_config::Config::parse(&format!(
            "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.1\n\
             [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
             [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
             [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
             [Map]\nGenerateMaptiles=false\n\
             [UserAccountService]\nUserAccountServerURI=http://127.0.0.1:8099\n\
             [EstateDataStore]\nStorageProvider=SQLite\n\
             ConnectionString=\"Data Source={};Version=3;\"\n\
             [RemoteAdmin]\nenabled=true\naccess_password=s3cret-pass\n\
             region_limit=2\ncreate_region_enable_voice=true\n\
             create_region_public=false\nregion_file_template={{4}}wiring.ini\n",
            store.display()
        ))
        .unwrap();
        let regions = ferroan_config::Config::parse(
            "[Wiring Region]\nRegionUUID=6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b02\n\
             Location=1201,1202\nInternalAddress=127.0.0.9\nInternalPort=9200\n\
             ExternalHostName=wiring.example.test\n\
             ScopeID=3f9c2a17-5d6e-4b08-9c1f-0a2b3c4d5e6f\n",
        )
        .unwrap();
        let mut config = RegionConfig::from_configs(&server, &regions).unwrap();
        // `RegionConfig::load` sets the directory from the config directory's
        // `Startup.regionload_regionsdir`; `from_configs` leaves it empty, so
        // the test carries the value `serve`'s config would hold.
        config.regions_dir = regions_dir.clone();

        let context = Arc::new(build_create_context(&config).await);
        // The handle the cleanup closes the pool through while the body owns
        // its own.
        let outcome_context = Arc::clone(&context);
        // The body runs under `caught`, so a failed assertion cannot skip the
        // teardown: the estate pool the wiring opened closes with a real await
        // and the folder's removal is proven on both paths — the pattern
        // `tests/create_region.rs` sets.
        let outcome = ferroan_testkit::caught(async move {
            // The seed is the config's own region, field for field.
            let seeded = context.registry.first().expect("the seeded region");
            assert_eq!(seeded.name, "Wiring Region", "the seeded name");
            assert_eq!(
                seeded.id.to_string(),
                "6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b02",
                "the seeded id"
            );
            assert_eq!((seeded.loc_x, seeded.loc_y), (1201, 1202), "the seed");
            assert_eq!(seeded.addr.to_string(), "127.0.0.9", "the seeded address");
            assert_eq!(seeded.port, 9200, "the seeded port");
            assert_eq!(
                seeded.scope_id.to_string(),
                "3f9c2a17-5d6e-4b08-9c1f-0a2b3c4d5e6f",
                "the seeded scope"
            );
            // The store, the directory, the account URI and the four keys the pin
            // reads per call, each a distinguishing non-default.
            assert!(context.estate.is_some(), "the configured store opened");
            assert_eq!(context.regions_dir, regions_dir, "the regions directory");
            assert_eq!(
                context.accounts_uri, "http://127.0.0.1:8099",
                "the account service URI"
            );
            assert_eq!(context.region_limit.as_deref(), Some("2"), "region_limit");
            assert_eq!(
                context.enable_voice.as_deref(),
                Some("true"),
                "create_region_enable_voice"
            );
            assert_eq!(
                context.public.as_deref(),
                Some("false"),
                "create_region_public"
            );
            assert_eq!(
                context.file_template.as_deref(),
                Some("{4}wiring.ini"),
                "region_file_template"
            );

            // The shared mount the way `serve` builds it for port 0: the context
            // attached with the same call, over a real socket.
            let admin = Arc::new(
                RemoteAdmin::new(&config.remote_admin)
                    .expect("a listener")
                    .with_create_context(Some(Arc::clone(&context))),
            );
            let socket = tokio::net::TcpListener::bind("127.0.0.1:0")
                .await
                .expect("bind");
            let address = socket.local_addr().expect("the address");
            let base = axum::Router::new().fallback(region_fallback);
            let service = shared_http_service(base, Some(admin), Arc::new(RegionMeters::new()));
            tokio::spawn(async move {
                axum::serve(socket, service)
                    .await
                    .expect("the listener serves");
            });
            // The recorded case's own member shape: a random id, a name and a
            // location the seed does not collide with, and an estate name the
            // wired store holds no row for.
            let create = "<methodCall><methodName>admin_create_region</methodName><params><param><value><struct>\
                <member><name>password</name><value><string>s3cret-pass</string></value></member>\
                <member><name>region_name</name><value><string>NewRegion</string></value></member>\
                <member><name>listen_ip</name><value><string>127.0.0.5</string></value></member>\
                <member><name>external_address</name><value><string>wiring.example.test</string></value></member>\
                <member><name>estate_name</name><value><string>WiringEstate</string></value></member>\
                <member><name>region_x</name><value><i4>1000</i4></value></member>\
                <member><name>region_y</name><value><i4>1000</i4></value></member>\
                <member><name>listen_port</name><value><i4>9002</i4></value></member>\
                </struct></value></param></params></methodCall>";
            let posted = reqwest::Client::new()
                .post(format!("http://{address}/"))
                .header(reqwest::header::CONTENT_TYPE, "text/xml")
                .body(create.to_owned())
                .send()
                .await
                .expect("the root answers");
            assert_eq!(posted.status().as_u16(), 200, "the dispatch answered");
            let body = posted.text().await.expect("the body");
            assert!(
                !body.contains("not implemented"),
                "the stub answered, so the context never reached the method: {body}"
            );
            assert!(
                body.contains("Estate owner details not provided."),
                "the wired store did not carry the flow to the owner check: {body}"
            );
        })
        .await;
        // Close the owning pool before the cleanup, on success and on the
        // unwind path alike: the runtime is still the test's own and drives
        // sqlx's connection tasks, and the guard's bounded removal then runs
        // with no handle open. The store's SQLite file is what Windows
        // refuses to remove under a sharing violation while a connection
        // holds it. `finish` proves the folder is gone, or re-raises the
        // body's own failure once it is.
        if let Some(estate) = outcome_context.estate.as_ref() {
            estate.closer().close().await;
        }
        dir.finish(outcome);
    }

    /// The third way the context ends without an estate pool — the one this
    /// round's self-review found silent: a configured SQLite store whose file
    /// is not on disk. The other two ways, unconfigured and a driver failure,
    /// warn at wiring; this one answered every create with the pin's
    /// null-service text and no server-side line at all, while the found
    /// notes say the three ways each leave "a warning for the failures". The
    /// warn and the context's `None` are both asserted, so the arm cannot go
    /// back to silence unnoticed.
    #[tokio::test]
    async fn the_missing_estate_file_warns_at_wiring() {
        let lines = CapturedLines::default();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(lines.clone())
            .with_max_level(tracing_subscriber::filter::LevelFilter::DEBUG)
            .finish();
        // This thread's default, set before the wiring runs; the
        // current-thread runtime polls `build_create_context` here, so the
        // warn is dispatched into this capture.
        let _guard = ferroan_testkit::log_capture::set_default(subscriber);
        let dir = ferroan_testkit::TempDir::new("ferroan-region-missing-store");
        let store = dir.path().join("EstateStore.db");
        assert!(!store.exists(), "the folder must not hold the store file");
        let server = ferroan_config::Config::parse(&format!(
            "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.1\n\
             [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
             [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
             [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
             [Map]\nGenerateMaptiles=false\n\
             [UserAccountService]\nUserAccountServerURI=http://127.0.0.1:8099\n\
             [EstateDataStore]\nStorageProvider=SQLite\n\
             ConnectionString=\"Data Source={};Version=3;\"\n\
             [RemoteAdmin]\nenabled=true\naccess_password=s3cret-pass\n\
             region_limit=2\ncreate_region_enable_voice=true\n\
             create_region_public=false\nregion_file_template={{4}}missing.ini\n",
            store.display()
        ))
        .expect("the server config");
        let regions = ferroan_config::Config::parse(
            "[Wiring Region]\nRegionUUID=6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b02\n\
             Location=1201,1202\nInternalAddress=127.0.0.9\nInternalPort=9200\n\
             ExternalHostName=wiring.example.test\n\
             ScopeID=3f9c2a17-5d6e-4b08-9c1f-0a2b3c4d5e6f\n",
        )
        .expect("the region config");
        let config = RegionConfig::from_configs(&server, &regions).expect("the region config");
        let context = build_create_context(&config).await;
        assert!(
            context.estate.is_none(),
            "a missing SQLite file must leave the context without a pool"
        );
        // The warn already fired inside `build_create_context`; the bounded
        // wait returns on its first pass and would only expire if the arm
        // went back to silence.
        wait_for_log_line(
            &lines,
            "the configured estate store is a SQLite file that is not on disk",
        )
        .await;
    }

    /// The stored `AllowDamage` reaches the scene through the startup path the
    /// region runs (Q572), in both directions: a row that stores the flag on is read
    /// back by the frame's own request, the one the script rows will make, and a row
    /// that stores it off writes it back off.
    ///
    /// The row is the region store fixture's, which stores `allow_damage = 1` for the
    /// test region, and the install is `install_region_values`, the helper `serve`
    /// calls with exactly these two values. The first direction is the one that
    /// proves the install ran: the scene starts the flag false and so does the pin's
    /// stored default (`RegionSettings.cs` 148–152), so a stored `false` reads back
    /// `false` whether the install ran or not. The scene's own default is checked
    /// first, so a scene that started the flag on would fail there rather than pass
    /// by accident, and the loader's answer is checked between the two so a row the
    /// loader read as off fails on the row and not on the scene. The second direction
    /// runs on the same scene, which a moment ago read `true`, so it tells an install
    /// that writes the row from one that writes a literal.
    #[tokio::test]
    async fn the_stored_allow_damage_reaches_the_scene() {
        let dir = ferroan_testkit::TempDir::new("ferroan-region-allow-damage");
        let path = dir.path().join("settings.db");
        std::fs::copy(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/regionstore/settings.db"),
            &path,
        )
        .unwrap();
        let server = ferroan_config::Config::parse(&format!(
            "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n\
             [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
             [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
             [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
             [Map]\nGenerateMaptiles=false\n\
             [DatabaseService]\nStorageProvider=OpenSim.Data.SQLite.dll\n\
             ConnectionString=\"Data Source={};Version=3\"\n",
            path.display()
        ))
        .unwrap();
        let regions = ferroan_config::Config::parse(
            "[Ferroan Test]\nRegionUUID=11111111-1111-1111-1111-111111111111\n\
             Location=1000,1001\nInternalAddress=127.0.0.1\nInternalPort=9100\n\
             ExternalHostName=127.0.0.1\n",
        )
        .unwrap();
        let mut config = RegionConfig::from_configs(&server, &regions).unwrap();
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        assert!(
            !frame.allow_damage(None).unwrap().wait().await.unwrap(),
            "the scene starts the flag off, as the pin's stored default does"
        );
        let stored = load_stored_settings(&mut config).await.unwrap();
        let stored = stored.as_deref().expect("the fixture stores a row");
        assert!(
            stored.allow_damage,
            "the region store fixture must store the flag on"
        );
        install_region_values(&frame, &config, Some(stored), None).await;
        assert!(
            frame.allow_damage(None).unwrap().wait().await.unwrap(),
            "the flag the script rows read is the stored row's"
        );

        // The same scene and the same config, with the copied row's flag turned off.
        // The scene read `true` a moment ago, so this is the install writing what the
        // row says rather than a literal and rather the scene's own default.
        let pool = sqlx::SqlitePool::connect_with(
            sqlx::sqlite::SqliteConnectOptions::new().filename(&path),
        )
        .await
        .unwrap();
        let turned =
            sqlx::query("UPDATE regionsettings SET allow_damage = 0 WHERE regionuuid = ?1")
                .bind("11111111-1111-1111-1111-111111111111")
                .execute(&pool)
                .await
                .unwrap();
        assert_eq!(turned.rows_affected(), 1, "the copied row was updated");
        ferroan_db::close_sqlx_pool(&pool).await;
        let off = load_stored_settings(&mut config).await.unwrap();
        let off = off.as_deref().expect("the row is still there");
        assert!(!off.allow_damage, "the copied row now stores the flag off");
        install_region_values(&frame, &config, Some(off), None).await;
        assert!(
            !frame.allow_damage(None).unwrap().wait().await.unwrap(),
            "the install writes the stored row's flag, not a literal"
        );
    }

    /// The handle the region installs at startup is the word its config
    /// packs, read back through the frame's own request (Q701b). The whole
    /// `ParcelInfoRequest` answer hangs on the handler comparing the parsed
    /// id's handle against what the scene holds (`LandManagementModule.cs`
    /// 2316): a region whose install dropped the `set_region_handle` call, or
    /// passed it anything but `config.handle()`, answers every request as
    /// foreign — caching the stock connector's null and replying nothing
    /// (2330-2336) — while the frame test of the install path drives the
    /// setter directly and every other parcel-info test writes the scene's
    /// field itself. Measured before this test: with the call deleted, the
    /// crate's 788 tests over 14 result sections stayed green at rc 0. This
    /// drives `serve`'s own install helper and reads the word back through
    /// the frame's request. The literal between the two reads is what keeps
    /// the comparison from passing vacuously: the config must pack the
    /// non-zero word `Location = 1000,1001` names, so the post-install read
    /// proves the wiring carried it rather than a second reading of zero.
    #[tokio::test]
    async fn the_startup_installs_the_config_handle_on_the_frame() {
        let server = ferroan_config::Config::parse(
            "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n\
             [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
             [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
             [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
             [Map]\nGenerateMaptiles=false\n\
             [DatabaseService]\n\
             ConnectionString=Data Source=127.0.0.1;Database=ferroan;User ID=ferroan;Password=unused\n",
        )
        .unwrap();
        let regions = ferroan_config::Config::parse(
            "[Ferroan Test]\nRegionUUID=44444444-4444-4444-4444-444444444444\n\
             Location=1000,1001\nInternalAddress=127.0.0.1\nInternalPort=9100\n\
             ExternalHostName=127.0.0.1\n",
        )
        .unwrap();
        let config = RegionConfig::from_configs(&server, &regions).unwrap();
        assert_eq!(
            config.handle(),
            (256_000u64 << 32) | 256_256,
            "Location 1000,1001 packs to the world metres 256000 and 256256"
        );
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        assert_eq!(
            frame.region_handle().unwrap().wait().await.unwrap(),
            0,
            "a fresh frame reports 0, as the setter's document says"
        );
        install_region_values(&frame, &config, None, None).await;
        assert_eq!(
            frame.region_handle().unwrap().wait().await.unwrap(),
            config.handle(),
            "the install passes the config's handle to the frame"
        );
    }

    /// Q746: the region's startup arms the circuit's groups-module flag from
    /// the parsed config — `dispatch_circuits` reads `GroupsClient::registered()`
    /// and writes it before serving, so the circuit's 207 drop follows the
    /// config rather than a default. This runs the real startup over a parsed
    /// config with the groups connector on and off and reads the flag back
    /// from the server being served: the remote pair registers from the config
    /// alone — no store, no server — so the value is the config's. A startup
    /// that dropped the arming call or inverted the value fails one side.
    #[tokio::test]
    async fn the_startup_arms_the_circuit_groups_flag_from_the_config() {
        let mut on = Harness::with_groups(None).await;
        tokio::time::timeout(Duration::from_secs(10), async {
            while !on.circuit.groups_module() {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        })
        .await
        .expect("the startup arms the flag from the config's groups connector");
        on.finish().await.unwrap();

        let mut off = Harness::with_scene(
            false,
            false,
            false,
            None,
            Duration::from_secs(120),
            None,
            GodAccount::plain(),
        )
        .await;
        // The off side has no positive signal to poll for: give the startup
        // the window the on side's poll takes, then assert the flag stayed at
        // its unarmed default, as the shipped config's unregistered module
        // leaves it.
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert!(
            !off.circuit.groups_module(),
            "no groups connector in the config leaves the flag off"
        );
        off.finish().await.unwrap();
    }

    /// The estate word the report sends is computed from the rows the install
    /// was given, not from fresh defaults: a stored settings row and a stored
    /// estate produce the word `estate_region_flags` computes for exactly
    /// those two, read back through the frame's own request. The estate-side
    /// bits are asserted on their own so an install that passed fresh defaults
    /// or dropped the estate fails here and not only in the comparison.
    #[tokio::test]
    async fn the_installed_estate_word_comes_from_the_stored_rows() {
        let dir = ferroan_testkit::TempDir::new("ferroan-region-estate-word");
        let path = dir.path().join("settings.db");
        std::fs::copy(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/regionstore/settings.db"),
            &path,
        )
        .unwrap();
        let server = ferroan_config::Config::parse(&format!(
            "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n\
             [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
             [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
             [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
             [Map]\nGenerateMaptiles=false\n\
             [DatabaseService]\nStorageProvider=OpenSim.Data.SQLite.dll\n\
             ConnectionString=\"Data Source={};Version=3\"\n",
            path.display()
        ))
        .unwrap();
        let regions = ferroan_config::Config::parse(
            "[Ferroan Test]\nRegionUUID=11111111-1111-1111-1111-111111111111\n\
             Location=1000,1001\nInternalAddress=127.0.0.1\nInternalPort=9100\n\
             ExternalHostName=127.0.0.1\n",
        )
        .unwrap();
        let mut config = RegionConfig::from_configs(&server, &regions).unwrap();
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        assert_eq!(
            frame
                .stats_region_flags(None)
                .unwrap()
                .wait()
                .await
                .unwrap(),
            0,
            "the scene starts the word at 0, as the pin's report sends while \
             its estate module is missing"
        );
        let stored = load_stored_settings(&mut config).await.unwrap();
        let stored = stored.as_deref().expect("the fixture stores a row");
        let estate = ferroan_scene::EstateAccess {
            owner: None,
            managers: Vec::new(),
            tax_free: false,
            allow_environment_override: true,
            allow_landmark: false,
            allow_set_home: true,
            allow_voice: false,
            block_dwell: true,
            reset_home_on_teleport: false,
            deny_minors: false,
            deny_anonymous: false,
        };
        install_region_values(&frame, &config, Some(stored), Some(&estate)).await;
        let installed = frame
            .stats_region_flags(None)
            .unwrap()
            .wait()
            .await
            .unwrap();
        assert_eq!(
            installed,
            ferroan_scene::estate_region_flags(Some(stored), Some(&estate)),
            "the install writes the word the loaded rows compute"
        );
        // The estate's `AllowSetHome` and `BlockDwell` are in the word and its
        // `AllowVoice` is not, so an install that passed fresh defaults
        // (0x14000006) or dropped the estate fails on these too.
        assert_eq!(installed & (1 << 2), 1 << 2, "AllowSetHome");
        assert_eq!(installed & (1 << 18), 1 << 18, "BlockDwell");
        assert_eq!(installed & (1 << 28), 0, "AllowVoice");
        assert_ne!(installed, 0x1400_0006, "not the fresh-default word");
    }

    /// One frame holding one part with the two running LSL items the identity
    /// test starts: `45901` before the install and `45903` after it, so the
    /// second start is a fresh item and not a re-start of the held one.
    fn identity_frame() -> Arc<TerrainFrame> {
        let item = |id: u128| ferroan_scene::InventoryItem {
            item_id: Uuid::from_u128(id),
            parent_part_id: Uuid::nil(),
            asset_id: Uuid::from_u128(id),
            parent_id: Uuid::nil(),
            inv_type: ferroan_scene::INV_TYPE_LSL,
            asset_type: 7,
            name: "script".to_owned(),
            description: String::new(),
            creation_date: 0,
            creator_id: Uuid::nil().to_string(),
            xml_creator_data: None,
            owner_id: Uuid::nil(),
            last_owner_id: Uuid::nil(),
            group_id: Uuid::nil(),
            next_permissions: 0,
            current_permissions: 0,
            base_permissions: 0,
            everyone_permissions: 0,
            group_permissions: 0,
            flags: 0,
            experience_id: Uuid::nil(),
            running: true,
            perms_granter: Uuid::nil(),
            perms_mask: 0,
        };
        let mut part = ferroan_scene::blank_part();
        part.uuid = Uuid::from_u128(45900);
        part.owner_id = Uuid::from_u128(45900);
        part.items.push(item(45901));
        part.items.push(item(45903));
        Arc::new(
            TerrainFrame::with_objects(
                None,
                Arc::new(vec![ferroan_scene::ObjectGroup {
                    from_item_id: Uuid::nil(),
                    rez_parameter: None,
                    parts: vec![part],
                }]),
                None,
            )
            .unwrap(),
        )
    }

    /// What one running item's region start says: `llGetSimulatorHostname` on
    /// channel 0 and `llGetRegionName` on channel 1. This is the path a live
    /// region runs — the frame's `StartRegionScript` handler, the script
    /// thread's region-start command and the scene bridge — and not a call
    /// into either handler.
    async fn identity_answers(frame: &TerrainFrame, item: u128, source: &[u8]) -> [Vec<u8>; 2] {
        let outcome = frame
            .start_region_script(
                ferroan_scene::RegionScriptItem {
                    item_id: Uuid::from_u128(item),
                    part_id: Uuid::from_u128(45900),
                    asset_id: Uuid::from_u128(item),
                },
                source,
                true,
                Box::new(|_| {}),
                ferroan_scene::EngineLayout::from_region("InWorldz.Phlox", true, true),
            )
            .unwrap()
            .wait()
            .await
            .unwrap();
        let says = match outcome {
            ferroan_scene::RegionScriptOutcome::Started { says, .. } => says,
            other => panic!("the region start did not run: {other:?}"),
        };
        assert_eq!(
            says.len(),
            2,
            "the script said {} lines, not two",
            says.len()
        );
        assert_eq!(says[0].channel, 0, "the host name is not on channel 0");
        assert_eq!(says[1].channel, 1, "the region name is not on channel 1");
        [says[0].message.clone(), says[1].message.clone()]
    }

    /// The two text answers this row installs are the config's own values, read
    /// back through the real script path. `install_region_values` sends
    /// `RegionConfig.external_host` to `set_simulator_hostname` (278) and
    /// `region_info_model_for` fills `RegionInfoModel.sim_name` from
    /// `RegionConfig.name`, and no other test in the row drives either one:
    /// the replay in `ferroan-scene` installs both straight onto the frame, so
    /// a wrong field, an empty string or a dropped install here would leave
    /// every other test green while a live region answered the empty text for
    /// `llGetSimulatorHostname` forever. The two config values differ, so a
    /// swap between them reads wrong too.
    #[tokio::test]
    async fn the_installed_identity_is_what_the_scripts_answer() {
        let server = ferroan_config::Config::parse(
            "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n\
             [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
             [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
             [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
             [Map]\nGenerateMaptiles=false\n\
             [DatabaseService]\nStorageProvider=OpenSim.Data.SQLite.dll\n\
             ConnectionString=\"Data Source=q459-identity.db;Version=3\"\n",
        )
        .unwrap();
        let regions = ferroan_config::Config::parse(
            "[Ferroan Identity]\nRegionUUID=22222222-2222-2222-2222-222222222222\n\
             Location=1000,1001\nInternalAddress=127.0.0.1\nInternalPort=9100\n\
             ExternalHostName=192.0.2.11\n",
        )
        .unwrap();
        let config = RegionConfig::from_configs(&server, &regions).unwrap();
        assert_eq!(
            config.name, "Ferroan Identity",
            "the region section names the region, as `config.rs` 416-422 reads it"
        );
        assert_eq!(config.external_host, "192.0.2.11");
        assert_ne!(
            config.name, config.external_host,
            "the two answers must differ or a swap reads right"
        );

        let source = b"default { state_entry() { llSay(0, \"host \" + llGetSimulatorHostname()); llSay(1, \"name \" + llGetRegionName()); } }";
        let frame = identity_frame();

        // Nothing is installed yet, so both answers are the frame's own empty
        // text — the pin's `?? string.Empty` form, and the only absent case
        // that reaches the frame: the section name and `ExternalHostName` are
        // both required (`config.rs` 421-422, 537), so a region ini missing
        // one fails to parse rather than arriving here empty.
        let before = identity_answers(&frame, 45901, source).await;
        assert_eq!(
            before[0], b"host ",
            "a frame nothing was installed on already answers a host name"
        );
        assert_eq!(
            before[1], b"name ",
            "a frame nothing was installed on already answers a region name"
        );

        install_region_values(&frame, &config, None, None).await;
        frame
            .set_region_info_model(region_info_model_for(&config, None, None))
            .unwrap()
            .wait()
            .await
            .unwrap();

        let after = identity_answers(&frame, 45903, source).await;
        assert_eq!(
            after[0],
            format!("host {}", config.external_host).into_bytes(),
            "llGetSimulatorHostname answers the config's own host name, not the internal address and not the empty text"
        );
        assert_eq!(
            after[1],
            format!("name {}", config.name).into_bytes(),
            "llGetRegionName answers the config's own section name"
        );
        assert_ne!(after[0], before[0], "the install changed the host answer");
        assert_ne!(after[1], before[1], "the install changed the name answer");
    }

    /// The region's estate install, from the stored rows to the doors the
    /// scene answers through: `install_region_values` — the seam `serve`
    /// calls — installs the estate row's `DenyMinors` and `DenyAnonymous` on
    /// the parcel map and the settings row's `AllowLandResell` on the scene.
    /// Nothing else drives either install line: the frame tests drive the
    /// setters and the request directly, and the word test's estate literal
    /// stores both deny bits false, the `EstateBan` default. The fixture's
    /// settings row stores the resell flag off (read off
    /// `fixtures/regionstore/settings.db`), and the scene and the pin's
    /// initializer (`RegionSettings.cs` 162) both start it on, so each
    /// install has exactly one direction that can pass without running.
    #[tokio::test]
    async fn the_region_installs_the_estate_deny_bits_and_the_resell_flag() {
        let dir = ferroan_testkit::TempDir::new("ferroan-region-estate-install");
        let path = dir.path().join("settings.db");
        std::fs::copy(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/regionstore/settings.db"),
            &path,
        )
        .unwrap();
        let server = ferroan_config::Config::parse(&format!(
            "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n\
             [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
             [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
             [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
             [Map]\nGenerateMaptiles=false\n\
             [DatabaseService]\nStorageProvider=OpenSim.Data.SQLite.dll\n\
             ConnectionString=\"Data Source={};Version=3\"\n",
            path.display()
        ))
        .unwrap();
        let regions = ferroan_config::Config::parse(
            "[Ferroan Test]\nRegionUUID=11111111-1111-1111-1111-111111111111\n\
             Location=1000,1001\nInternalAddress=127.0.0.1\nInternalPort=9100\n\
             ExternalHostName=127.0.0.1\n",
        )
        .unwrap();
        let mut config = RegionConfig::from_configs(&server, &regions).unwrap();
        let parcels =
            ferroan_scene::parcels::open_parcels(None, config.id, [256, 256], Uuid::nil())
                .await
                .unwrap();
        let frame = Arc::new(TerrainFrame::start_region(None, Some(parcels)).unwrap());
        let flags = frame.parcels().unwrap().estate_flags();
        assert!(
            !flags.deny_minors && !flags.deny_anonymous,
            "the map starts the deny bits off, as the EstateBan default does"
        );
        assert!(
            frame.allow_land_resell().unwrap().wait().await.unwrap(),
            "the scene starts the flag on, as the pin's initializer does"
        );
        let stored = load_stored_settings(&mut config).await.unwrap();
        let stored = stored.as_deref().expect("the fixture stores a row");
        assert!(
            !stored.allow_land_resell,
            "the region store fixture must store the flag off"
        );
        let estate = ferroan_scene::EstateAccess {
            owner: None,
            managers: Vec::new(),
            tax_free: false,
            allow_environment_override: true,
            allow_landmark: true,
            allow_set_home: false,
            allow_voice: true,
            block_dwell: false,
            reset_home_on_teleport: true,
            deny_minors: true,
            deny_anonymous: true,
        };
        install_region_values(&frame, &config, Some(stored), Some(&estate)).await;
        let flags = frame.parcels().unwrap().estate_flags();
        assert!(
            flags.deny_minors,
            "the install writes the estate row's DenyMinors"
        );
        assert!(
            flags.deny_anonymous,
            "the install writes the estate row's DenyAnonymous"
        );
        assert!(
            !frame.allow_land_resell().unwrap().wait().await.unwrap(),
            "the install writes the stored row's flag, not the pin's initializer"
        );
    }

    /// The estate deny install follows the `[EstateManagement]` section, as the
    /// pin's module does. `EstateManagementModule.Initialise` (88-97) reads the
    /// two ignore keys with the section present, defaulting each to true, and
    /// without the section the fields keep their initializer, false (60-61);
    /// `RegionLoaded` (118-124) sets `DoDenyMinors`/`DoDenyAnonymous` to their
    /// negations, and the `EstateSettings` getters (236-239, 156-159) AND them
    /// with the stored bits. The shipped `RegionServerDefaults.ini` 636-645
    /// carries the section with both keys commented out, so a stock region
    /// stores the bits and does not force them; the section-absent config
    /// enforces. The test drives `install_region_values` — the seam `serve`
    /// calls — over one estate row with both stored bits on.
    #[tokio::test]
    async fn the_estate_deny_install_follows_the_estate_management_section() {
        let estate = ferroan_scene::EstateAccess {
            owner: None,
            managers: Vec::new(),
            tax_free: false,
            allow_environment_override: true,
            allow_landmark: false,
            allow_set_home: true,
            allow_voice: false,
            block_dwell: true,
            reset_home_on_teleport: false,
            deny_minors: true,
            deny_anonymous: true,
        };
        // (section text, DenyMinors enforced, DenyAnonymous enforced)
        for (section, minors, anonymous) in [
            // The shipped defaults: the section present, both keys commented
            // out, so both read true and neither stored bit is forced.
            (
                "[EstateManagement]\nAllowRegionRestartFromClient=true\n",
                false,
                false,
            ),
            // One key answered false: that bit forces, the other still
            // defaults to true and stays ignored.
            (
                "[EstateManagement]\nIgnoreEstateMinorAccessControl=false\n",
                true,
                false,
            ),
            (
                "[EstateManagement]\nIgnoreEstatePaymentAccessControl=false\n",
                false,
                true,
            ),
            // No section at all: the module's field initializer, false, so
            // both stored bits force.
            ("", true, true),
        ] {
            let server = ferroan_config::Config::parse(&format!(
                "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n\
                 [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
                 [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
                 [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
                 [Map]\nGenerateMaptiles=false\n{section}"
            ))
            .unwrap();
            let regions = ferroan_config::Config::parse(
                "[Ferroan Test]\nRegionUUID=11111111-1111-1111-1111-111111111111\n\
                 Location=1000,1001\nInternalAddress=127.0.0.1\nInternalPort=9100\n\
                 ExternalHostName=127.0.0.1\n",
            )
            .unwrap();
            let config = RegionConfig::from_configs(&server, &regions).unwrap();
            let parcels =
                ferroan_scene::parcels::open_parcels(None, config.id, [256, 256], Uuid::nil())
                    .await
                    .unwrap();
            let frame = TerrainFrame::start_region(None, Some(parcels)).unwrap();
            install_region_values(&frame, &config, None, Some(&estate)).await;
            let flags = frame.parcels().unwrap().estate_flags();
            let context = format!("section {section:?}");
            assert_eq!(
                flags.deny_minors, minors,
                "{context}: the stored DenyMinors forces only when the ignore key is false"
            );
            assert_eq!(
                flags.deny_anonymous, anonymous,
                "{context}: the stored DenyAnonymous forces only when the ignore key is false"
            );
        }
    }

    /// The region installs the permissions mode the parcel edit gate reads:
    /// `StaffPermissions` folds one-to-one into the scene's `PermissionMode`
    /// and the install posts it through the frame request, so the door answers
    /// it back. Enforcement is the default; `serverside_object_permissions =
    /// false` under a loaded `DefaultPermissionsModule` bypasses (the module's
    /// `m_bypassPermissionsValue`, PermissionsModule.cs 81-82, 158), which the
    /// edit's `CanEditParcelProperties` answers before any rule (1407-1408);
    /// and a region whose `[Permissions] permissionmodules` lists no
    /// `DefaultPermissionsModule` runs handler-less (Scene.Permissions.cs
    /// 911-923, 942-953), which `StaffPermissions::read` answers NoModule.
    /// `the_permissions_mode_admits_the_stranger_where_enforcement_refuses`
    /// drives what each mode admits once installed.
    #[tokio::test]
    async fn the_region_installs_the_permissions_mode() {
        // (extra server sections, folded StaffPermissions, installed mode)
        for (section, folded, expected) in [
            (
                "",
                StaffPermissions::Enforce,
                ferroan_scene::client_flags::PermissionMode::Enforce,
            ),
            (
                "[Permissions]\nserverside_object_permissions=false\n",
                StaffPermissions::Bypass,
                ferroan_scene::client_flags::PermissionMode::Bypass,
            ),
            (
                "[Permissions]\npermissionmodules=PrimLimitsModule\n",
                StaffPermissions::NoModule,
                ferroan_scene::client_flags::PermissionMode::NoModule,
            ),
        ] {
            let server = ferroan_config::Config::parse(&format!(
                "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n\
                 [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
                 [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
                 [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
                 [Map]\nGenerateMaptiles=false\n{section}"
            ))
            .unwrap();
            let regions = ferroan_config::Config::parse(
                "[Ferroan Test]\nRegionUUID=11111111-1111-1111-1111-111111111111\n\
                 Location=1000,1001\nInternalAddress=127.0.0.1\nInternalPort=9100\n\
                 ExternalHostName=127.0.0.1\n",
            )
            .unwrap();
            let config = RegionConfig::from_configs(&server, &regions).unwrap();
            let context = format!("section {section:?}");
            assert_eq!(
                config.staff_permissions, folded,
                "{context}: the config folds the sections into one mode"
            );
            let frame = TerrainFrame::start_region(None, None).unwrap();
            install_region_values(&frame, &config, None, None).await;
            let installed = frame.edit_permissions().unwrap().wait().await.unwrap();
            assert_eq!(
                installed, expected,
                "{context}: the install posts the mode the edit gate reads"
            );
        }
    }

    /// The installed mode reaches a stranger's stored edit end to end in the
    /// crate that folds it: the config reads into `StaffPermissions`,
    /// `install_region_values` posts it into the scene, and the frame's edit
    /// door admits or refuses on it. The observable is the `SoundLocal` bit in
    /// the arrival overlay's cell byte: the edit's delta carries that bit
    /// through the `ChangeMedia` gate (`LandObject.cs` 634-659), so a refused
    /// edit stores nothing and the byte keeps the startup value. Under bypass
    /// the module answers `m_bypassPermissionsValue` before any rule
    /// (`PermissionsModule.cs` 1407-1408), and with no module registered the
    /// handler-less `Scene.Permissions` answers true (`Scene.Permissions.cs`
    /// 942-953), so the stranger stores; enforcement keeps the folded rules
    /// and refuses a non-owner who is not an administrator (1138-1152).
    #[tokio::test]
    async fn the_installed_mode_admits_the_stranger_s_stored_edit() {
        let owner = Uuid::from_u128(7);
        let stranger = Uuid::from_u128(62);
        let members = std::collections::BTreeSet::new();
        let sound = ferroan_scene::parcels::edit::flags::SOUND_LOCAL;
        // (extra server sections, the stranger's edit stores)
        for (section, admitted) in [
            ("", false),
            ("[Permissions]\nserverside_object_permissions=false\n", true),
            ("[Permissions]\npermissionmodules=PrimLimitsModule\n", true),
        ] {
            let server = ferroan_config::Config::parse(&format!(
                "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n\
                 [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
                 [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
                 [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
                 [Map]\nGenerateMaptiles=false\n{section}"
            ))
            .unwrap();
            let regions = ferroan_config::Config::parse(
                "[Ferroan Test]\nRegionUUID=11111111-1111-1111-1111-111111111111\n\
                 Location=1000,1001\nInternalAddress=127.0.0.1\nInternalPort=9100\n\
                 ExternalHostName=127.0.0.1\n",
            )
            .unwrap();
            let config = RegionConfig::from_configs(&server, &regions).unwrap();
            let frame = TerrainFrame::start_region(
                None,
                Some(ferroan_scene::parcels::test_parcel_cover(owner, 0)),
            )
            .unwrap();
            install_region_values(&frame, &config, None, None).await;
            let local_id = frame.parcels().unwrap().by_local_id(1).unwrap().local_id;
            let current = frame
                .parcels()
                .unwrap()
                .by_local_id(local_id)
                .cloned()
                .unwrap();
            // The viewer echoes its cached copy for every field the edit does
            // not change (LLClientView.cs 10908-10930); only the flags carry
            // the bit.
            let args = ferroan_scene::parcels::edit::LandUpdateArgs {
                name: current.name.clone(),
                desc: current.description.clone(),
                parcel_flags: current.flags ^ sound,
                sale_price: current.sale_price,
                auth_buyer: current.auth_buyer,
                group: current.group,
                category: current.category as u8,
                user_location: current.location,
                user_look_at: current.look_at,
                landing_type: current.landing_type,
                music_url: current.music_url.to_string(),
                media_url: current.media_url.clone(),
                media_id: current.media_id,
                media_auto_scale: current.media_auto_scale,
                pass_price: current.pass_price,
                pass_hours: current.pass_hours,
                snapshot: current.snapshot,
                without_media_details: true,
                ..Default::default()
            };
            frame
                .parcel_properties_update(stranger, local_id, args)
                .unwrap();
            let overlay = frame
                .arrival_overlay(owner, [128.0, 128.0, 20.0], false, &members)
                .unwrap()
                .wait()
                .await
                .unwrap();
            assert_eq!(overlay.len(), 4, "a 256 m region is four chunks");
            let bit = overlay[2].data[32] & 0x20;
            let context = format!("section {section:?}");
            if admitted {
                assert_ne!(
                    bit, 0,
                    "{context}: the stranger's edit stores under the installed mode"
                );
            } else {
                assert_eq!(bit, 0, "{context}: enforcement refuses the stranger's edit");
            }
        }
    }

    /// The installed mode reaches 1731's gate end to end (first-pass review
    /// FIX), the same chain [`the_installed_mode_admits_the_stranger_s_stored_edit`]
    /// drives for the edit: the ini's `serverside_object_permissions` folds into
    /// `StaffPermissions`, `install_region_values` posts it into the scene and
    /// `install_agent_rules` puts the region's own folded rule on the map, in
    /// `serve`'s order. Under bypass a stranger that map's rule refuses still
    /// force-owners the parcel, because `IsGridAdministrator` answers
    /// `m_bypassPermissionsValue` — true from its initializer,
    /// `PermissionsModule.cs` 81-82 — for every non-nil user (640-643), and
    /// `serverside_object_permissions = false` is what sets `m_bypassPermissions`
    /// (158); enforcement keeps the folded rule and 1731-1732 stores nothing.
    /// The observable is the arrival overlay the frame builds from its live map
    /// — `TerrainFrame::parcels` is the load-time handle, so it still reads the
    /// startup copy after a post — with the parcel's new owner as the requester:
    /// cell byte 1 (someone else's) before and 3 (the requester's) after, as
    /// [`a_region_post_reaches_the_frame_s_store`] reads it. NoModule is not
    /// asserted here:
    /// its handler-less arm is the recorded deferral at
    /// [docs/found/Q386.md](../../../docs/found/Q386.md) and keeps the folded
    /// rule, and `the_god_force_owner_gate_reads_the_installed_permissions_mode`
    /// in the scene drives the gate itself over both asserted modes.
    #[tokio::test]
    async fn the_installed_mode_admits_the_stranger_s_god_force_owner() {
        let owner = Uuid::from_u128(7);
        let stranger = Uuid::from_u128(62);
        let forced = Uuid::from_u128(0xa2);
        // (extra server sections, the stranger's force owner stores)
        for (section, admitted) in [
            ("", false),
            ("[Permissions]\nserverside_object_permissions=false\n", true),
        ] {
            let server = ferroan_config::Config::parse(&format!(
                "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n\
                 [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
                 [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
                 [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
                 [Map]\nGenerateMaptiles=false\n{section}"
            ))
            .unwrap();
            let regions = ferroan_config::Config::parse(
                "[Ferroan Test]\nRegionUUID=11111111-1111-1111-1111-111111111111\n\
                 Location=1000,1001\nInternalAddress=127.0.0.1\nInternalPort=9100\n\
                 ExternalHostName=127.0.0.1\n",
            )
            .unwrap();
            let config = RegionConfig::from_configs(&server, &regions).unwrap();
            let context = format!("section {section:?}");
            assert_eq!(
                config.staff_permissions,
                if admitted {
                    StaffPermissions::Bypass
                } else {
                    StaffPermissions::Enforce
                },
                "{context}: the config folds the section into one mode"
            );
            let frame = TerrainFrame::start_region(
                None,
                Some(ferroan_scene::parcels::test_parcel_cover(owner, 0)),
            )
            .unwrap();
            install_agent_rules(frame.parcels().unwrap(), &StaffGate::from_config(&config));
            install_region_values(&frame, &config, None, None).await;
            let local_id = frame.parcels().unwrap().by_local_id(1).unwrap().local_id;
            let none = std::collections::BTreeSet::new();
            // The parcel is the estate owner's, so the packet's owner reads it
            // as somebody else's before the post.
            let before = owners(&frame, forced, &none).await;
            assert_eq!(
                before,
                vec![1; 4096],
                "{context}: the parcel is the estate owner's"
            );
            post_and_round_trip(
                &frame,
                stranger,
                SceneCall::ParcelGodForceOwner {
                    local_id,
                    owner: forced,
                },
            )
            .await;
            let after = owners(&frame, forced, &none).await;
            if admitted {
                assert_eq!(
                    after,
                    vec![3; 4096],
                    "{context}: 640-643 admits the stranger and 1741 moved the parcel"
                );
            } else {
                assert_eq!(
                    after, before,
                    "{context}: enforcement refuses the stranger, 1731-1732 stored nothing"
                );
            }
        }
    }

    /// The arrival overlay is built from the frame's current map (Q647): a
    /// `SoundLocal` edit stored through the production inbound door — the one
    /// the circuit's `ParcelPropertiesUpdate` dispatch posts — shows in the
    /// overlay the `arrival_overlay` door answers, while the load-time handle
    /// still holds the startup copy. The pin's `sendClientInitialLandInfo`
    /// reads the live `LandData`, so an arrival built from the stale copy
    /// would send the pre-edit byte. The editor stands at (128, 128): cell
    /// (32, 32), the 2080th from the southwest, in the third chunk at offset
    /// 32 — the cell the frame's own `SoundLocal` test reads.
    #[tokio::test]
    async fn the_arrival_overlay_sees_an_edit_the_load_time_map_does_not() {
        let owner = Uuid::from_u128(7);
        let frame = TerrainFrame::start_region(
            None,
            Some(ferroan_scene::parcels::test_parcel_cover(owner, 0)),
        )
        .unwrap();
        let local_id = frame.parcels().unwrap().by_local_id(1).unwrap().local_id;
        let current = frame
            .parcels()
            .unwrap()
            .by_local_id(local_id)
            .cloned()
            .unwrap();
        let sound = ferroan_scene::parcels::edit::flags::SOUND_LOCAL;
        // The viewer echoes its cached copy for every field the edit does not
        // change (LLClientView.cs 10908-10930); only the flags carry the bit.
        let args = ferroan_scene::parcels::edit::LandUpdateArgs {
            name: current.name.clone(),
            desc: current.description.clone(),
            parcel_flags: current.flags ^ sound,
            sale_price: current.sale_price,
            auth_buyer: current.auth_buyer,
            group: current.group,
            category: current.category as u8,
            user_location: current.location,
            user_look_at: current.look_at,
            landing_type: current.landing_type,
            music_url: current.music_url.to_string(),
            media_url: current.media_url.clone(),
            media_id: current.media_id,
            media_auto_scale: current.media_auto_scale,
            pass_price: current.pass_price,
            pass_hours: current.pass_hours,
            snapshot: current.snapshot,
            without_media_details: true,
            ..Default::default()
        };
        let members = std::collections::BTreeSet::new();
        let before = frame
            .arrival_overlay(owner, [128.0, 128.0, 20.0], false, &members)
            .unwrap()
            .wait()
            .await
            .unwrap();
        assert_eq!(before.len(), 4, "a 256 m region is four chunks");
        assert_eq!(
            before[2].data[32] & 0x20,
            0,
            "the startup map carries no SoundLocal at the cell"
        );
        frame
            .parcel_properties_update(owner, local_id, args)
            .unwrap();
        // The frame answers every request after the inbound posts before it,
        // so the edit is stored when this arrival reads.
        let after = frame
            .arrival_overlay(owner, [128.0, 128.0, 20.0], false, &members)
            .unwrap()
            .wait()
            .await
            .unwrap();
        assert_eq!(after.len(), 4, "the edit moves no parcel");
        assert_ne!(
            after[2].data[32] & 0x20,
            0,
            "the arrival's overlay shows the edited bit"
        );
        assert_eq!(
            after[2].data[32] & !0x20_u8,
            before[2].data[32] & !0x20_u8,
            "and nothing else moved"
        );
        // The load-time handle keeps the startup copy, as its doc says: the
        // region's other readers there take identity and geometry, which an
        // edit does not move.
        assert_eq!(
            frame
                .parcels()
                .unwrap()
                .by_local_id(local_id)
                .unwrap()
                .flags
                & sound,
            0,
            "the load-time copy keeps the pre-edit flags"
        );
    }

    /// The settings database with the Pin9 fixture's sample cell stored in
    /// the test region, the fixture case itself and the database's path. The
    /// returned directory keeps the database alive for the caller.
    async fn stored_environment_db() -> (
        serde_json::Value,
        ferroan_testkit::TempDir,
        std::path::PathBuf,
    ) {
        let fixture: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../fixtures/regionstore/environment-apply.json"),
            )
            .unwrap(),
        )
        .unwrap();
        let sample = fixture["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|case| case["name"] == "sample")
            .unwrap()
            .clone();
        let text = sample["text"].as_str().unwrap().to_owned();
        let dir = ferroan_testkit::TempDir::new("ferroan-region-env");
        let path = dir.path().join("settings.db");
        std::fs::copy(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/regionstore/settings.db"),
            &path,
        )
        .unwrap();
        let pool = sqlx::SqlitePool::connect_with(
            sqlx::sqlite::SqliteConnectOptions::new().filename(&path),
        )
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO regionenvironment (region_id, llsd_settings) VALUES (?1, ?2)
             ON CONFLICT(region_id) DO UPDATE SET llsd_settings = excluded.llsd_settings",
        )
        .bind("11111111-1111-1111-1111-111111111111")
        .bind(text)
        .execute(&pool)
        .await
        .unwrap();
        ferroan_db::close_sqlx_pool(&pool).await;
        (sample, dir, path)
    }

    /// The region config for the environment tests, with `cap_lines` — the
    /// `[ClientStack.LindenCaps]` section or nothing — spliced in ahead of
    /// the store section.
    fn environment_test_config(path: &std::path::Path, cap_lines: &str) -> RegionConfig {
        let server = ferroan_config::Config::parse(&format!(
            "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n\
             [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
             [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
             [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
             [Map]\nGenerateMaptiles=false\n\
             {cap_lines}\
             [DatabaseService]\nStorageProvider=OpenSim.Data.SQLite.dll\n\
             ConnectionString=\"Data Source={};Version=3\"\n",
            path.display()
        ))
        .unwrap();
        let regions = ferroan_config::Config::parse(
            "[Ferroan Test]\nRegionUUID=11111111-1111-1111-1111-111111111111\n\
             Location=1000,1001\nInternalAddress=127.0.0.1\nInternalPort=9100\n\
             ExternalHostName=127.0.0.1\n",
        )
        .unwrap();
        RegionConfig::from_configs(&server, &regions).unwrap()
    }

    /// The region process applies the document stored in a C#-written settings
    /// file. The scalars are the Pin9 `RegionLoaded` fixture's sample case.
    #[tokio::test]
    async fn sqlite_startup_applies_the_stored_region_environment() {
        let (sample, _dir, path) = stored_environment_db().await;
        let mut config = environment_test_config(
            &path,
            "[ClientStack.LindenCaps]\nCap_EnvironmentSettings=localhost\n",
        );
        assert_eq!(
            config.object_store.as_ref().map(|store| store.kind),
            Some(ferroan_scene::ObjectStoreKind::Sqlite)
        );
        let _settings = load_stored_settings(&mut config).await.unwrap().unwrap();
        assert_eq!(config.handshake.water_height, 42.5);
        let module = load_environment_module(&config).await.unwrap();
        assert!(module.enabled());
        // The asset client is absent in the test — no asset server URI — so
        // the default resolves through the null-asset branch to a fresh
        // environment, which is what the pin's 170 `??=` leaves.
        let default = module.default_environment().expect("the default resolved");
        assert_eq!(default.day_length, 14400);
        assert_eq!(default.day_offset, 57600);
        let applied = module
            .region_environment()
            .expect("the sample cell applies");
        assert_eq!(sample["applied"].as_bool(), Some(true));
        assert_eq!(
            i64::from(module.region_environment_version()),
            sample["version"].as_i64().unwrap()
        );
        assert_ne!(module.region_environment_version(), -1);
        assert_eq!(
            i64::from(applied.day_length),
            sample["day_length"].as_i64().unwrap()
        );
        assert_eq!(
            i64::from(applied.day_offset),
            sample["day_offset"].as_i64().unwrap()
        );
        assert_eq!(i64::from(applied.flags), sample["flags"].as_i64().unwrap());
        let altitudes = sample["altitudes"].as_array().unwrap();
        for index in 0..3 {
            assert_eq!(
                applied.altitudes[index],
                altitudes[index].as_f64().unwrap() as f32
            );
        }
        config.object_store = None;
        let absent = load_environment_module(&config).await.unwrap();
        assert!(absent.enabled());
        assert!(absent.region_environment().is_none());
        assert_eq!(absent.region_environment_version(), -1);
    }

    /// A missing SQLite file stores nothing, so the module runs fresh instead
    /// of failing the start: the pool never creates the file
    /// (`create_if_missing(false)`), and the console-forms harness deletes it
    /// between its two runs — PR #767's CI failure, where the region exited
    /// before `INITIALIZATION COMPLETE` while the settings, terrain and parcel
    /// loads around it already treated the same missing file as empty. The
    /// shape is the one an absent store takes: the module stays enabled, the
    /// default resolves through the null-asset branch, and no stored row
    /// applies. Every other open failure stays fatal — the test above holds
    /// the file-present path.
    #[tokio::test]
    async fn a_missing_sqlite_file_leaves_the_environment_fresh() {
        let dir = ferroan_testkit::TempDir::new("ferroan-region-env-missing");
        let path = dir.path().join("settings.db");
        assert!(!path.exists());
        let config = environment_test_config(
            &path,
            "[ClientStack.LindenCaps]\nCap_EnvironmentSettings=localhost\n",
        );
        assert_eq!(
            config.object_store.as_ref().map(|store| store.kind),
            Some(ferroan_scene::ObjectStoreKind::Sqlite)
        );
        let module = load_environment_module(&config).await.unwrap();
        assert!(module.enabled());
        let default = module.default_environment().expect("the default resolved");
        assert_eq!(default.day_length, 14400);
        assert_eq!(default.day_offset, 57600);
        assert!(module.region_environment().is_none());
        assert_eq!(module.region_environment_version(), -1);
    }

    /// The cap gate (76-92): without the `[ClientStack.LindenCaps]` section
    /// `Initialise` returns without a log line and the module stays
    /// disabled, and a value other than `localhost` — the empty string the
    /// absent key reads as included — logs that the module is disabled and
    /// stays disabled. Both runs have the stored row in place, so the gate,
    /// not the store, is what leaves the module without an environment.
    #[tokio::test]
    async fn the_cap_gate_leaves_the_stored_environment_unapplied() {
        let (_sample, _dir, path) = stored_environment_db().await;
        for cap_lines in [
            "",
            "[ClientStack.LindenCaps]\n",
            "[ClientStack.LindenCaps]\nCap_EnvironmentSettings=someother\n",
            "[ClientStack.LindenCaps]\nCap_EnvironmentSettings=\n",
        ] {
            let config = environment_test_config(&path, cap_lines);
            let module = load_environment_module(&config).await.unwrap();
            assert!(
                !module.enabled(),
                "cap lines {cap_lines:?}: the module stays disabled"
            );
            assert!(
                module.region_environment().is_none(),
                "cap lines {cap_lines:?}: the stored row does not load"
            );
            assert_eq!(module.region_environment_version(), -1);
            assert!(
                module.default_environment().is_none(),
                "cap lines {cap_lines:?}: RegionLoaded never runs"
            );
        }
    }

    #[tokio::test]
    async fn terrain_is_stored_in_the_simulation_data_store() {
        let dir = ferroan_testkit::TempDir::new("ferroan-region-terrain");
        let path = dir.path().join("RegionStore.db");
        std::fs::copy(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/prim-updates/scene.db"),
            &path,
        )
        .unwrap();
        let seed = sqlx::SqlitePool::connect_with(
            sqlx::sqlite::SqliteConnectOptions::new().filename(&path),
        )
        .await
        .unwrap();
        sqlx::raw_sql(include_str!("../../../fixtures/regionstore/parcels.sql"))
            .execute(&seed)
            .await
            .unwrap();
        // Put the parcel fixture's home rows in the prim fixture's region.
        sqlx::query("UPDATE land SET RegionUUID = ? WHERE RegionUUID = ?")
            .bind("6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01")
            .bind("11111111-1111-1111-1111-111111111111")
            .execute(&seed)
            .await
            .unwrap();
        ferroan_db::close_sqlx_pool(&seed).await;
        // `[DatabaseService]` names MySQL; `[SimulationDataStore]` replaces it.
        let server = ferroan_config::Config::parse(&format!(
            "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n\
             [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
             [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
             [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
             [Map]\nGenerateMaptiles=false\n\
             [DatabaseService]\nStorageProvider=OpenSim.Data.MySQL.dll\n\
             ConnectionString=Data Source=127.0.0.1;Port=1;Database=ferroan;User ID=ferroan;Password=unused\n\
             [SimulationDataStore]\nStorageProvider=OpenSim.Data.SQLite.dll\n\
             ConnectionString=URI=file:{};UseUTF16Encoding=True\n",
            path.display()
        ))
        .unwrap();
        let mut regions = ferroan_config::Config::parse(
            "[Ferroan Test]\nRegionUUID=6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01\n\
             Location=1000,1001\nInternalAddress=127.0.0.1\nInternalPort=9100\n\
             ExternalHostName=127.0.0.1\n",
        )
        .unwrap();
        regions.set("Ferroan Test", "ClampPrimSize", "true");
        regions.set("Ferroan Test", "NonPhysicalPrimMin", "2");
        let config = RegionConfig::from_configs(&server, &regions).unwrap();
        let terrain = load_terrain(&config).await.unwrap().unwrap();
        assert!(terrain.has_map());
        let parcels = terrain.parcels().unwrap();
        assert_eq!(parcels.parcels().len(), 3);
        assert_eq!(parcels.at_cell(1, 0).unwrap().name, "West");
        assert_eq!(parcels.at_cell(2, 0).unwrap().name, "East");
        let groups = terrain.stored_groups();
        let linked = groups.iter().find(|group| group.parts.len() == 2).unwrap();
        let child = &linked.parts[1]; // Persisted scale (0.5, 0.5, 0.5).
        assert_ne!(linked.parts[0].local_id, 0);
        assert_eq!(child.parent_id, linked.parts[0].local_id);
        assert_eq!(child.shape.scale, [2.0; 3]);
        let stored = ferroan_scene::open_terrain(
            &format!("URI=file:{};UseUTF16Encoding=True", path.display()),
            config.id,
            256,
            256,
            ferroan_scene::ObjectStoreKind::Sqlite,
        )
        .await
        .unwrap();
        assert!(stored.is_some());
    }

    /// Q746: the three ownership `SceneCall` arms are the only join between
    /// the decoded packet and the frame's `apply_parcel_*` handlers — the
    /// circuit's tests post into a recording scene and the frame's tests
    /// drive `apply` directly, so a dropped arm, a release swapped with the
    /// reclaim, or a foreign local id or group would leave both green while
    /// production stored nothing. This drives all three through `scene_call`,
    /// the function the dispatch closure calls, into a real frame over the
    /// region store's parcel fixture, in bypass mode so the gates admit
    /// without a seated identity. The witness is the parcel element the
    /// arrived agent then receives through the sender: the initial-land
    /// request is answered after every request the frame has seen, so the
    /// change an arm queued is already stored when the element is built, and
    /// the load-time map handle — which an edit never moves — cannot vouch
    /// for it. Each arm leaves the element a different way: the deed moves
    /// the owner to the parcel's group, marks it group-owned and keeps the
    /// sale fields and the claim date; the release hands the parcel to the
    /// estate owner, clears the group and the sale fields and leaves the
    /// claim and the avatar fields alone; the reclaim turns the three avatar
    /// fields back on and stamps the claim.
    #[tokio::test]
    async fn the_ownership_scene_calls_arm_reach_the_frame() {
        use ferroan_scene::client_flags::PermissionMode;

        let dir = ferroan_testkit::TempDir::new("ferroan-region-ownership-arms");
        let path = dir.path().join("RegionStore.db");
        std::fs::copy(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/prim-updates/scene.db"),
            &path,
        )
        .unwrap();
        let seed = sqlx::SqlitePool::connect_with(
            sqlx::sqlite::SqliteConnectOptions::new().filename(&path),
        )
        .await
        .unwrap();
        sqlx::raw_sql(include_str!("../../../fixtures/regionstore/parcels.sql"))
            .execute(&seed)
            .await
            .unwrap();
        ferroan_db::close_sqlx_pool(&seed).await;
        let estate = Uuid::from_u128(77);
        let connection = format!("Data Source={};Version=3", path.display());
        let parcels = ferroan_scene::parcels::open_parcels(
            Some(&connection),
            "11111111-1111-1111-1111-111111111111".parse().unwrap(),
            [256, 256],
            estate,
        )
        .await
        .unwrap();
        let west = parcels
            .parcels()
            .iter()
            .find(|parcel| parcel.name == "West")
            .expect("the fixture stores West in this region");
        // The witnesses must be non-vacuous: a grouped parcel on sale with an
        // authorised buyer, owned by someone other than the estate armed here.
        assert!(
            !west.group.is_nil()
                && west.sale_price > 0
                && !west.auth_buyer.is_nil()
                && west.owner != estate,
            "the arms' fixture parcel must be grouped, on sale, with a buyer, and not the estate's"
        );
        let local_id = west.local_id;
        let group = west.group;
        let sale_price = west.sale_price;
        let auth_buyer = west.auth_buyer;
        let frame = Arc::new(TerrainFrame::start_region(None, Some(parcels)).unwrap());
        frame
            .set_edit_permissions(PermissionMode::Bypass)
            .unwrap()
            .wait()
            .await
            .unwrap();
        let seen = Arc::new(Mutex::new(Vec::<Vec<u8>>::new()));
        let record = Arc::clone(&seen);
        frame
            .set_parcel_sender(Arc::new(move |_agent, element| {
                record.lock().unwrap().push(element.to_vec());
            }))
            .unwrap()
            .wait()
            .await
            .unwrap();
        let agent = Uuid::from_u128(99);
        frame
            .arrive(
                agent,
                ferroan_scene::Presence {
                    position: [6.0, 2.0, 30.0],
                    rotation: [0.0, 0.0, 0.0, 1.0],
                    velocity: [0.0, 0.0, 0.0],
                    control_flags: 0,
                    draw_distance: 64.0,
                },
                [1.0, 0.0, 0.0],
            )
            .unwrap()
            .wait()
            .await
            .unwrap();

        // The deed first: it is the only arm that moves the owner to a group,
        // and the only one that keeps the sale fields and the claim date.
        let reply = scene_call(
            &frame,
            agent,
            SceneCall::ParcelDeedToGroup {
                local_id,
                group_id: group,
            },
        )
        .reply()
        .await
        .unwrap();
        assert!(matches!(reply, SceneReply::Applied), "the deed arm queues");
        let text = String::from_utf8_lossy(&send_and_take(&frame, &seen, agent).await).into_owned();
        assert!(
            text.contains(&format!("<key>OwnerID</key><uuid>{group}</uuid>")),
            "the deed moves the owner to the parcel's group: {text}"
        );
        assert!(
            text.contains(&format!("<key>GroupID</key><uuid>{group}</uuid>")),
            "the deed sets the group as the parcel's own: {text}"
        );
        assert!(
            text.contains("<key>IsGroupOwned</key><boolean>1</boolean>"),
            "the deed marks the parcel group-owned: {text}"
        );
        assert!(
            text.contains(&format!(
                "<key>SalePrice</key><integer>{sale_price}</integer>"
            )),
            "the deed keeps the sale price: {text}"
        );
        assert!(
            text.contains(&format!("<key>AuthBuyerID</key><uuid>{auth_buyer}</uuid>")),
            "the deed keeps the authorised buyer: {text}"
        );
        let claimed = claim_date_of(&text);

        // The release: the estate owner takes it, the group and the sale
        // fields go, and the claim date stays — the reclaim is the arm that
        // stamps it.
        let reply = scene_call(&frame, agent, SceneCall::ParcelRelease { local_id })
            .reply()
            .await
            .unwrap();
        assert!(
            matches!(reply, SceneReply::Applied),
            "the release arm queues"
        );
        let text = String::from_utf8_lossy(&send_and_take(&frame, &seen, agent).await).into_owned();
        assert!(
            text.contains(&format!("<key>OwnerID</key><uuid>{estate}</uuid>")),
            "the release hands the parcel to the estate owner: {text}"
        );
        assert!(
            text.contains("<key>GroupID</key><uuid />"),
            "the release clears the group: {text}"
        );
        assert!(
            text.contains("<key>IsGroupOwned</key><boolean>0</boolean>"),
            "the release clears the group-owned bit: {text}"
        );
        assert!(
            text.contains("<key>SalePrice</key><integer />"),
            "the release clears the sale price: {text}"
        );
        assert!(
            text.contains("<key>AuthBuyerID</key><uuid />"),
            "the release clears the authorised buyer: {text}"
        );
        assert!(
            text.contains("<key>SeeAVs</key><boolean>0</boolean>"),
            "abandon leaves the avatar fields as the fixture stores them: {text}"
        );
        assert_eq!(
            claim_date_of(&text),
            claimed,
            "abandon does not stamp the claim: {text}"
        );

        // The reclaim: the three avatar fields come back and the claim
        // stamps — the two things the release above leaves alone.
        let reply = scene_call(&frame, agent, SceneCall::ParcelReclaim { local_id })
            .reply()
            .await
            .unwrap();
        assert!(
            matches!(reply, SceneReply::Applied),
            "the reclaim arm queues"
        );
        let text = String::from_utf8_lossy(&send_and_take(&frame, &seen, agent).await).into_owned();
        assert!(
            text.contains("<key>SeeAVs</key><boolean>1</boolean>"),
            "the reclaim turns SeeAVs back on: {text}"
        );
        assert!(
            text.contains("<key>AnyAVSounds</key><boolean>1</boolean>"),
            "the reclaim turns AnyAVSounds back on: {text}"
        );
        assert!(
            text.contains("<key>GroupAVSounds</key><boolean>1</boolean>"),
            "the reclaim turns GroupAVSounds back on: {text}"
        );
        assert!(
            text.contains(&format!("<key>OwnerID</key><uuid>{estate}</uuid>")),
            "the reclaim keeps the estate owner: {text}"
        );
        assert_ne!(
            claim_date_of(&text),
            claimed,
            "the reclaim stamps the claim: {text}"
        );
    }

    /// Force the frame to build the arrived agent's parcel element and take
    /// it: the sender door is empty between arms, so the one element that
    /// arrives is the one this arm's store produced.
    async fn send_and_take(
        frame: &TerrainFrame,
        seen: &Mutex<Vec<Vec<u8>>>,
        agent: Uuid,
    ) -> Vec<u8> {
        seen.lock().unwrap().clear();
        frame.initial_land(agent).unwrap().wait().await.unwrap();
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 1, "the arrived agent hears exactly one element");
        seen[0].clone()
    }

    /// The claim date's serialized run, whatever format it carries.
    fn claim_date_of(text: &str) -> String {
        let key = "<key>ClaimDate</key>";
        let start = text
            .find(key)
            .map(|i| i + key.len())
            .expect("the element carries the claim date");
        let rest = &text[start..];
        let end = rest.find("</date>").unwrap_or(rest.len());
        rest[..end].to_string()
    }

    use ferroan_client::CircuitExpect;
    use ferroan_client::EntityUpdates;
    use ferroan_http::{Field, FieldMap};
    use ferroan_protocol::msgs::{
        AgentMovementComplete, AgentUpdate, CompleteAgentMovement, CompletePingCheck,
        DisableSimulator, KickUser, LogoutReply, LogoutRequest, RegionHandshake, SetAlwaysRun,
        StartPingCheck, UseCircuitCode,
    };
    use ferroan_protocol::{Msg, MsgId, build_packet, parse_packet};
    use serde_json::{Value, json};
    use std::sync::{Arc, Mutex};
    use uuid::Uuid;

    fn csharp_lifecycle() -> Value {
        serde_json::from_str(include_str!("../../../fixtures/pin3/lifecycle.json")).unwrap()
    }

    /// The task drain sends an avatar terse block. Dropping that arm would
    /// leave the batch empty.
    #[tokio::test]
    async fn a_task_drain_sends_the_avatar_terse_block() {
        use std::sync::atomic::AtomicBool;

        use ferroan_scene::{AvatarLook, Presence, ViewerLink};

        let frame = TerrainFrame::start_without_map().unwrap();
        let agent = Uuid::from_u128(46);
        let feed = frame.new_feed();
        let seeds = Arc::new(AtomicBool::new(false));
        let link = ViewerLink {
            feed: Arc::clone(&feed),
            seeds_sent: Arc::clone(&seeds),
            circuit_open: Arc::new(AtomicBool::new(true)),
            look: Arc::new(AvatarLook {
                first_name: "Terse".into(),
                last_name: "Resident".into(),
                title: String::new(),
                visual_params: vec![1],
                texture: vec![2],
                height: 1.9,
                hover: 0.0,
            }),
            teleport_flags: 1 << 7,
            rights: ferroan_scene::DeleteRights::default(),
            viewer_god: false,
        };
        let local_id = frame.attach(agent, link).unwrap().wait().await.unwrap();
        let pose = Presence {
            position: [128.0, 128.0, 25.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            velocity: [0.0, 0.0, 0.0],
            control_flags: 0,
            draw_distance: 255.0,
        };
        frame
            .post_login(agent, pose, Uuid::nil())
            .unwrap()
            .wait()
            .await
            .unwrap();
        frame
            .arrive(agent, pose, [1.0, 0.0, 0.0])
            .unwrap()
            .wait()
            .await
            .unwrap();
        seeds.store(true, std::sync::atomic::Ordering::Release);
        frame.handshake_reply(agent, 0x7).unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while !feed.has_updates() {
            assert!(
                std::time::Instant::now() < deadline,
                "no terse update arrived"
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let scene = SceneFeed {
            viewer_objects_cache: false,
            object_animations: Arc::new(AtomicBool::new(false)),
            supports_pbr: Arc::new(AtomicBool::new(false)),
            viewer: agent,
            feed,
            region_handle: 0,
            events: None,
        };
        let packets = ferroan_client::TaskBatch::drain(&scene, 0, 10_000, 8);
        assert!(!packets.terse.is_empty());
        assert_eq!(&packets.terse[0].0[0..4], &local_id.to_le_bytes());
    }

    /// The task drain sends a prim terse block. Emptying that arm leaves the batch without it.
    #[tokio::test]
    async fn a_task_drain_sends_the_prim_terse_block() {
        use std::sync::atomic::AtomicBool;

        use ferroan_scene::{AvatarLook, ObjectStoreKind, Presence, PrimEdit, ViewerLink};

        let dir = ferroan_testkit::TempDir::new("ferroan-prim-terse");
        let path = dir.path().join("scene.db");
        std::fs::copy(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/prim-updates/scene.db"),
            &path,
        )
        .unwrap();
        let region = Uuid::from_u128(0x6d1a7f4e_0c3b_4f53_9a1e_5f0e3c2a9b01);
        let groups = ferroan_scene::open_objects(
            &format!("Data Source={};Version=3", path.display()),
            region,
            ObjectStoreKind::Sqlite,
        )
        .await
        .unwrap();
        let frame = TerrainFrame::with_objects(None, Arc::new(groups), None).unwrap();
        let root = frame
            .stored_groups()
            .iter()
            .flat_map(|group| group.parts.iter())
            .find(|part| part.parent_id == 0 && !(part.shape.pcode == 9 && part.shape.state != 0))
            .expect("stored root")
            .clone();
        let local_id = root.local_id;
        let owner = root.owner_id;
        let feed = frame.new_feed();
        let link = ViewerLink {
            feed: Arc::clone(&feed),
            seeds_sent: Arc::new(AtomicBool::new(false)),
            circuit_open: Arc::new(AtomicBool::new(true)),
            look: Arc::new(AvatarLook {
                first_name: "Edit".into(),
                last_name: "Resident".into(),
                title: String::new(),
                visual_params: vec![1],
                texture: vec![2],
                height: 1.9,
                hover: 0.0,
            }),
            teleport_flags: 1 << 7,
            rights: ferroan_scene::DeleteRights::default(),
            viewer_god: false,
        };
        frame.attach(owner, link).unwrap().wait().await.unwrap();
        let pose = Presence {
            position: [128.0, 128.0, 25.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            velocity: [0.0, 0.0, 0.0],
            control_flags: 0,
            draw_distance: 255.0,
        };
        frame
            .post_login(owner, pose, Uuid::nil())
            .unwrap()
            .wait()
            .await
            .unwrap();
        let moved_x = if root.group_position[0] < 200.0 {
            root.group_position[0] + 5.0
        } else {
            root.group_position[0] - 5.0
        };
        let mut data = Vec::new();
        for axis in [moved_x, root.group_position[1], root.group_position[2]] {
            data.extend(axis.to_le_bytes());
        }
        frame
            .object_change(
                owner,
                vec![PrimEdit {
                    local_id,
                    kind: 1,
                    data,
                }],
            )
            .unwrap();
        let scene = SceneFeed {
            object_animations: Arc::new(AtomicBool::new(false)),
            supports_pbr: Arc::new(AtomicBool::new(false)),
            viewer: owner,
            feed: Arc::clone(&feed),
            region_handle: 0,
            events: None,
            viewer_objects_cache: false,
        };
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let mut found = Vec::new();
        loop {
            if feed.has_updates() {
                let packets = ferroan_client::TaskBatch::drain(&scene, 0, 10_000, 32);
                found.extend(packets.terse.into_iter().filter(|(block, _)| {
                    block.len() == ferroan_scene::terse::PRIM_TERSE_LEN
                        && block[..4] == local_id.to_le_bytes()
                }));
            }
            if !found.is_empty() {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "no prim terse block arrived"
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(found.len(), 1);
    }

    /// The end-to-end wire proof of Q604: a viewer attached to the
    /// recording's part, one dynamic texture request through the frame's
    /// real handle, and the terse block the drain sends is the pin's
    /// recorded block — the 44-byte block and the texture-entry section
    /// behind it — with the local id and the random asset id substituted
    /// for the recording's. The texture section *is* the stored entry
    /// behind its `u32` length, so this comparison is also the stored
    /// entry's, and the asset the store holds is read back from the frame.
    #[tokio::test]
    async fn a_dynamic_texture_request_sends_the_pins_recorded_terse_block() {
        use std::sync::atomic::AtomicBool;

        use ferroan_scene::dynamic_texture::{
            DynamicTextureAnswer, DynamicTextureBody, DynamicTextureRequest,
        };
        use ferroan_scene::{AvatarLook, Presence, ViewerLink};

        let document: serde_json::Value = serde_json::from_str(include_str!(
            "../../../fixtures/dynamic-texture/record.json"
        ))
        .expect("the dynamic texture recording parses");
        let case = document["cases"]
            .as_array()
            .expect("the cases array")
            .iter()
            .find(|case| case["name"].as_str() == Some("vector_data_all_sides"))
            .expect("the recording carries the all-sides case");
        let record_scene = &document["scene"];
        let unhex = |text: &str| -> Vec<u8> {
            assert!(
                text.len().is_multiple_of(2),
                "the recorded hex has a half byte"
            );
            (0..text.len() / 2)
                .map(|index| {
                    u8::from_str_radix(&text[index * 2..index * 2 + 2], 16).expect("a hex byte")
                })
                .collect()
        };
        let hex =
            |bytes: &[u8]| -> String { bytes.iter().map(|byte| format!("{byte:02x}")).collect() };
        let token: Uuid = "00000000-0000-4000-8000-000000000001"
            .parse()
            .expect("the mask token parses");

        let prim: Uuid = record_scene["part_uuid"]
            .as_str()
            .expect("the part uuid")
            .parse()
            .expect("the recorded part uuid parses");
        let owner: Uuid = record_scene["owner"]
            .as_str()
            .expect("the owner")
            .parse()
            .expect("the recorded owner parses");
        let position = record_scene["position"].as_array().expect("the position");
        let at = [
            position[0].as_f64().expect("x") as f32,
            position[1].as_f64().expect("y") as f32,
            position[2].as_f64().expect("z") as f32,
        ];
        let mut part = ferroan_scene::blank_part();
        part.uuid = prim;
        part.name = record_scene["part_name"]
            .as_str()
            .expect("the name")
            .to_owned();
        part.owner_id = owner;
        part.group_position = at;
        part.shape.texture = unhex(
            record_scene["initial_entry_hex"]
                .as_str()
                .expect("the entry"),
        );
        let frame = TerrainFrame::with_objects(
            None,
            Arc::new(vec![ferroan_scene::ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![part],
            }]),
            None,
        )
        .expect("the frame opens");
        let local_id = frame
            .stored_groups()
            .iter()
            .flat_map(|group| group.parts.iter())
            .find(|part| part.uuid == prim)
            .expect("the recorded root")
            .local_id;

        let feed = frame.new_feed();
        let link = ViewerLink {
            feed: Arc::clone(&feed),
            seeds_sent: Arc::new(AtomicBool::new(false)),
            circuit_open: Arc::new(AtomicBool::new(true)),
            look: Arc::new(AvatarLook {
                first_name: "Dynamic".into(),
                last_name: "Texture".into(),
                title: String::new(),
                visual_params: vec![1],
                texture: vec![2],
                height: 1.9,
                hover: 0.0,
            }),
            teleport_flags: 1 << 7,
            rights: ferroan_scene::DeleteRights::default(),
            viewer_god: false,
        };
        frame
            .attach(owner, link)
            .expect("the attach")
            .wait()
            .await
            .expect("attached");
        let pose = Presence {
            position: [at[0] + 2.0, at[1] + 2.0, at[2]],
            rotation: [0.0, 0.0, 0.0, 1.0],
            velocity: [0.0, 0.0, 0.0],
            control_flags: 0,
            draw_distance: 255.0,
        };
        frame
            .post_login(owner, pose, Uuid::nil())
            .expect("the login")
            .wait()
            .await
            .expect("logged in");
        let scene = SceneFeed {
            object_animations: Arc::new(AtomicBool::new(false)),
            supports_pbr: Arc::new(AtomicBool::new(false)),
            viewer: owner,
            feed: Arc::clone(&feed),
            region_handle: 0,
            events: None,
            viewer_objects_cache: false,
        };

        // Drain the arrivals before the request: an offer merges into the
        // queued word for the part (`merge_flags`), and a full word the
        // arrival queued would carry the texture as a full update instead
        // of the improved-terse block this test reads.
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while feed.has_updates() {
            let _ = ferroan_client::TaskBatch::drain(&scene, 0, 10_000, 32);
            if std::time::Instant::now() > deadline {
                panic!("the arrival updates never drained");
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }

        let request = DynamicTextureRequest {
            prim,
            content_type: case["request"]["content_type"]
                .as_str()
                .expect("the content type")
                .to_owned(),
            body: DynamicTextureBody::Data,
            extra_params: case["request"]["extra"]
                .as_str()
                .expect("the extras")
                .to_owned(),
            blend: case["request"]["blend"].as_bool().expect("the blend"),
            alpha: case["request"]["alpha"].as_i64().expect("the alpha") as u8,
            disp: case["request"]["disp"].as_i64().expect("the disp") as i32,
            face: case["request"]["face"].as_i64().expect("the face") as i32,
        };
        let answer = frame
            .dynamic_texture(request)
            .expect("the request")
            .wait()
            .await
            .expect("the answer");
        let (asset, chat) = match answer {
            DynamicTextureAnswer::Id { asset, chat } => (asset, chat),
            other => panic!("the request answered {other:?}"),
        };
        assert!(chat.is_none(), "the data path wrote a chat");
        assert_ne!(asset, Uuid::nil(), "the request answered the zero");
        assert_eq!(asset.get_version_num(), 4, "the id is not version 4");

        // The terse block the drain sends for the part.
        let mut pair = None;
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while pair.is_none() {
            let packets = ferroan_client::TaskBatch::drain(&scene, 0, 10_000, 32);
            for (block, texture) in packets.terse {
                if block.len() == ferroan_scene::terse::PRIM_TERSE_LEN
                    && block[..4] == local_id.to_le_bytes()
                {
                    pair = Some((block, texture));
                    break;
                }
            }
            if pair.is_none() {
                assert!(
                    std::time::Instant::now() < deadline,
                    "no dynamic texture terse block arrived"
                );
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        }
        let (block, texture) = pair.expect("the pair");

        let wire = &case["wire"];
        assert_eq!(wire["size_byte"].as_u64(), Some(44), "the pin's size byte");
        let mut expected_block = unhex(wire["block_hex"].as_str().expect("the block"));
        let pin_local_id = wire["local_id"].as_u64().expect("the local id") as u32;
        assert_eq!(
            u32::from_le_bytes(expected_block[0..4].try_into().expect("the id")),
            pin_local_id,
            "the recording's block does not carry its own local id"
        );
        expected_block[0..4].copy_from_slice(&local_id.to_le_bytes());
        assert_eq!(block, expected_block, "the terse block");

        // The texture section: the recording's token out for this run's id.
        // The recorded section carries the packet's `u16` total length in
        // front of the `u32`-lengthed payload the terse pair holds; the
        // pair's own `u16` rides the `ObjectData` encode the client test
        // compares.
        let recorded_section = unhex(wire["texture_section_hex"].as_str().expect("the section"));
        let (totlen, payload) = recorded_section.split_at(2);
        assert_eq!(
            u16::from_le_bytes(totlen.try_into().expect("the u16")),
            payload.len() as u16,
            "the recording's section length is not its own payload"
        );
        let expected_section = hex(payload).replace(&hex(token.as_bytes()), &hex(asset.as_bytes()));
        assert_eq!(hex(&texture), expected_section, "the texture section");

        // The asset the frame's store holds.
        let held = frame.dynamic_assets().get(asset).expect("the cached asset");
        assert_eq!(
            held.type_code as i64,
            case["asset"]["type"].as_i64().expect("the type"),
            "the asset type"
        );
        assert!(held.local, "the asset is not local");
        assert_eq!(
            held.temporary,
            case["asset"]["temporary"].as_bool().expect("temporary"),
            "the temporary bit"
        );
        assert_eq!(
            held.creator_id,
            case["asset"]["creator"].as_str().expect("the creator"),
            "the creator"
        );
        assert_eq!(
            held.description,
            case["asset"]["description"]
                .as_str()
                .expect("the description"),
            "the description"
        );
        assert!(
            held.name.starts_with("DynamicImage"),
            "the asset name is {}",
            held.name
        );
        assert!(
            held.data.len() >= 4,
            "the codestream is {} bytes",
            held.data.len()
        );
        assert_eq!(
            hex(&held.data[..4]),
            case["asset"]["data_head_hex"].as_str().expect("the head"),
            "the codestream markers"
        );
    }

    /// Q604 round-three review (check 4): the fetch cap's dynamic arm had a
    /// test that bound the store by hand, and the end-to-end test above reads
    /// the frame's store directly, so dropping the bind from `serve` would
    /// leave every check green while a viewer's fetch for a dynamic texture
    /// fell through to the asset service and answered a miss. This drives the
    /// wiring the way `serve` makes it — the same helper, on a frame
    /// `load_terrain` built — and answers through the cap's public service,
    /// the surface the listener exposes, so the bind the helper makes is what
    /// puts the store where the cap reads it.
    #[tokio::test]
    async fn the_serve_wiring_answers_the_frames_cached_dynamic_asset_through_the_cap() {
        use axum::http::StatusCode;

        use ferroan_client::CapExchange;
        use ferroan_services::Asset;

        let server = Config::parse(
            "[Network]\nbind_ip_address=127.0.0.1\nhttp_listener_port=9000\n\
             [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
             [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
             [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
             [Map]\nGenerateMaptiles=false\nWorldMapModule=None\n",
        )
        .unwrap();
        let regions = Config::parse(
            "[Ferroan Test]\nRegionUUID=00000000-0000-0000-0000-000000000074\n\
             Location=1000,1001\nInternalAddress=127.0.0.1\nInternalPort=9100\n\
             ExternalHostName=127.0.0.1\n",
        )
        .unwrap();
        let config = RegionConfig::from_configs(&server, &regions).unwrap();
        let frame = load_terrain(&config)
            .await
            .unwrap()
            .expect("load_terrain builds a frame");
        let fetch = Arc::new(FetchCaps::new(&config));
        // The call `serve` makes, on a frame `load_terrain` built.
        wire_dynamic_assets(&fetch, &Some(frame.clone()));
        // An asset the request path would have cached, under an id of this
        // row's own.
        let id = Uuid::from_u128(0x6042);
        frame.dynamic_assets().cache(Asset {
            id,
            name: "DynamicImage1".to_owned(),
            description: "URL image : Local image".to_owned(),
            type_code: 0,
            local: true,
            temporary: true,
            creator_id: Uuid::from_u128(1).to_string(),
            flags: 0,
            data: b"serve-wired-body".to_vec(),
            upload_attempts: 0,
        });
        let answer = fetch.service()(CapExchange {
            name: "GetTexture".to_owned(),
            path: "/texture".to_owned(),
            method: "GET".to_owned(),
            query: format!("texture_id={id}"),
            range: None,
            body: Vec::new(),
            agent_id: Uuid::from_u128(1),
            peer: None,
        })
        .await;
        assert!(answer.handled, "the cap handled the exchange");
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(answer.body, b"serve-wired-body");
        assert_eq!(answer.content_type, "image/x-j2c");
    }

    /// A restored animesh root with one known animation sends that
    /// `ObjectAnimation` when the viewer negotiated the capability, and only
    /// the full update when it did not (`LLClientView.cs` 5196–5203, 5685–5727).
    #[tokio::test]
    async fn a_restored_animesh_sends_one_object_animation_when_the_viewer_supports_it() {
        use std::sync::atomic::{AtomicBool, Ordering};

        use ferroan_protocol::msgs::ObjectAnimation;
        use ferroan_protocol::{PacketFlags, parse_packet};
        use ferroan_scene::{ObjectAnimation as StoredAnimation, ObjectStoreKind};

        let dir = ferroan_testkit::TempDir::new("ferroan-object-anim");
        let path = dir.path().join("scene.db");
        std::fs::copy(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/prim-updates/scene.db"),
            &path,
        )
        .unwrap();
        let region = uuid::Uuid::from_u128(0x6d1a7f4e_0c3b_4f53_9a1e_5f0e3c2a9b01);
        let mut groups = ferroan_scene::open_objects(
            &format!("Data Source={};Version=3", path.display()),
            region,
            ObjectStoreKind::Sqlite,
        )
        .await
        .unwrap();
        let known = uuid::Uuid::from_u128(0x0a11);
        let mut armed = false;
        for group in &mut groups {
            let Some(part) = group
                .parts
                .iter_mut()
                .find(|part| part.shape.extra_params.contains(&0x70))
            else {
                continue;
            };
            part.animations = Some(vec![StoredAnimation {
                id: known,
                name: "turn".into(),
                sequence: 41,
            }]);
            armed = true;
            break;
        }
        assert!(armed, "animesh root");
        let frame = TerrainFrame::with_objects(None, std::sync::Arc::new(groups), None).unwrap();
        let part = frame
            .stored_groups()
            .iter()
            .flat_map(|group| group.parts.iter())
            .find(|part| {
                part.animations
                    .as_ref()
                    .is_some_and(|anims| anims.iter().any(|anim| anim.id == known))
            })
            .expect("animated mesh")
            .clone();
        let feed = frame.new_feed();
        let support = std::sync::Arc::new(AtomicBool::new(true));
        let scene = SceneFeed {
            object_animations: std::sync::Arc::clone(&support),
            supports_pbr: std::sync::Arc::new(AtomicBool::new(false)),
            viewer: part.owner_id,
            feed: std::sync::Arc::clone(&feed),
            region_handle: 0,
            events: None,
            viewer_objects_cache: false,
        };
        feed.offer_full_anim(4, part.local_id);
        let on = ferroan_client::TaskBatch::drain(&scene, 0, 10_000, 8);
        assert_eq!(on.animations.len(), 1);
        assert!(!on.full.is_empty());
        let mut wire = vec![PacketFlags::RELIABLE, 0, 0, 0, 1, 0];
        wire.extend_from_slice(&on.animations[0]);
        let message = parse_packet(&wire)
            .unwrap()
            .decode::<ObjectAnimation>()
            .unwrap();
        assert_eq!(message.sender.id, part.uuid);
        assert_eq!(message.animation_list.len(), 1);
        assert_eq!(message.animation_list[0].anim_id, known);
        assert_eq!(message.animation_list[0].anim_sequence_id, 41);

        support.store(false, Ordering::Release);
        feed.offer_full_anim(4, part.local_id);
        let off = ferroan_client::TaskBatch::drain(&scene, 0, 10_000, 8);
        assert!(off.animations.is_empty());
        assert!(!off.full.is_empty());
    }

    /// A queued animation whose root no longer has the mesh-flags entry still
    /// sends the full update and skips `ObjectAnimation` (`LLClientView.cs`
    /// 5698–5700). `offer_full_anim` does not repeat the schedule-time check.
    #[tokio::test]
    async fn a_queued_animation_without_the_root_mesh_entry_sends_no_packet() {
        use std::sync::atomic::AtomicBool;

        use ferroan_scene::{ObjectAnimation as StoredAnimation, ObjectStoreKind};

        let dir = ferroan_testkit::TempDir::new("ferroan-object-anim-stale");
        let path = dir.path().join("scene.db");
        std::fs::copy(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/prim-updates/scene.db"),
            &path,
        )
        .unwrap();
        let region = uuid::Uuid::from_u128(0x6d1a7f4e_0c3b_4f53_9a1e_5f0e3c2a9b01);
        let mut groups = ferroan_scene::open_objects(
            &format!("Data Source={};Version=3", path.display()),
            region,
            ObjectStoreKind::Sqlite,
        )
        .await
        .unwrap();
        let known = uuid::Uuid::from_u128(0x0b22);
        let mut armed = false;
        for group in &mut groups {
            let root = &mut group.parts[0];
            if root.shape.extra_params.contains(&0x70) {
                continue;
            }
            root.animations = Some(vec![StoredAnimation {
                id: known,
                name: "turn".into(),
                sequence: 41,
            }]);
            armed = true;
            break;
        }
        assert!(armed, "plain root");
        let frame = TerrainFrame::with_objects(None, std::sync::Arc::new(groups), None).unwrap();
        let part = frame
            .stored_groups()
            .iter()
            .flat_map(|group| group.parts.iter())
            .find(|part| {
                part.animations
                    .as_ref()
                    .is_some_and(|anims| anims.iter().any(|anim| anim.id == known))
            })
            .expect("queued animation")
            .clone();
        assert!(
            !part.shape.extra_params.contains(&0x70),
            "root still has the mesh-flags entry"
        );
        let feed = frame.new_feed();
        let scene = SceneFeed {
            object_animations: std::sync::Arc::new(AtomicBool::new(true)),
            supports_pbr: std::sync::Arc::new(AtomicBool::new(false)),
            viewer: part.owner_id,
            feed: std::sync::Arc::clone(&feed),
            region_handle: 0,
            events: None,
            viewer_objects_cache: false,
        };
        feed.offer_full_anim(4, part.local_id);
        let sent = ferroan_client::TaskBatch::drain(&scene, 0, 10_000, 8);
        assert!(sent.animations.is_empty());
        assert!(!sent.full.is_empty());
    }

    /// One ordinary full update with one animation and no root mesh entry costs
    /// 212 bytes (18 + 150 + 44). A 169-byte budget therefore takes that part
    /// and leaves the next one queued (`LLClientView.cs` 5037, 5196–5203,
    /// 5309–5321, 5698–5700). The suppressed packet is not refunded.
    #[tokio::test]
    async fn a_missing_root_mesh_entry_still_reserves_one_animation_on_a_169_byte_budget() {
        use std::sync::atomic::AtomicBool;

        use ferroan_protocol::msgs::ObjectUpdate;
        use ferroan_protocol::parse_packet;
        use ferroan_scene::terse::ViewerUpdate;
        use ferroan_scene::{ObjectAnimation as StoredAnimation, ObjectStoreKind};

        let dir = ferroan_testkit::TempDir::new("ferroan-object-anim-budget");
        let path = dir.path().join("scene.db");
        std::fs::copy(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/prim-updates/scene.db"),
            &path,
        )
        .unwrap();
        let region = uuid::Uuid::from_u128(0x6d1a7f4e_0c3b_4f53_9a1e_5f0e3c2a9b01);
        let mut groups = ferroan_scene::open_objects(
            &format!("Data Source={};Version=3", path.display()),
            region,
            ObjectStoreKind::Sqlite,
        )
        .await
        .unwrap();
        let known = uuid::Uuid::from_u128(0x0c33);
        let mut armed = false;
        for group in &mut groups {
            let root = &mut group.parts[0];
            if root.shape.extra_params.contains(&0x70) || matches!(root.shape.pcode, 95 | 111 | 255)
            {
                continue;
            }
            root.animations = Some(vec![StoredAnimation {
                id: known,
                name: "turn".into(),
                sequence: 41,
            }]);
            armed = true;
            break;
        }
        assert!(armed, "ordinary root");
        let frame = TerrainFrame::with_objects(None, std::sync::Arc::new(groups), None).unwrap();
        let stored = frame.stored_groups();
        let first = stored
            .iter()
            .flat_map(|group| group.parts.iter())
            .find(|part| {
                part.animations
                    .as_ref()
                    .is_some_and(|anims| anims.iter().any(|anim| anim.id == known))
            })
            .expect("queued animation")
            .clone();
        assert!(
            !first.shape.extra_params.contains(&0x70),
            "root still has the mesh-flags entry"
        );
        assert!(
            !matches!(first.shape.pcode, 95 | 111 | 255),
            "a tree costs 70 and would not cross 169"
        );
        let second = stored
            .iter()
            .flat_map(|group| group.parts.iter())
            .find(|part| part.local_id != first.local_id)
            .expect("second part")
            .clone();
        let feed = frame.new_feed();
        let scene = SceneFeed {
            object_animations: std::sync::Arc::new(AtomicBool::new(true)),
            supports_pbr: std::sync::Arc::new(AtomicBool::new(false)),
            viewer: first.owner_id,
            feed: std::sync::Arc::clone(&feed),
            region_handle: 0,
            events: None,
            viewer_objects_cache: false,
        };
        feed.offer_full_anim(4, first.local_id);
        feed.offer_full(4, second.local_id);
        let sent = ferroan_client::TaskBatch::drain(&scene, 0, 169, 8);
        assert!(sent.animations.is_empty());
        let mut sent_ids = Vec::new();
        for body in &sent.full {
            let mut wire = vec![0xc0, 0, 0, 0, 1, 0];
            wire.extend_from_slice(body);
            let packet = parse_packet(&wire)
                .unwrap()
                .decode::<ObjectUpdate>()
                .unwrap();
            sent_ids.extend(packet.object_data.iter().map(|block| block.id));
        }
        assert_eq!(sent_ids, vec![first.local_id]);
        let Some(ViewerUpdate::Full { part: waiting, .. }) = feed.take_update() else {
            panic!("the 169-byte budget drained the second part");
        };
        assert_eq!(waiting.local_id, second.local_id);
        assert!(feed.take_update().is_none());
    }

    /// An animations-only word (Q477: a script's start or stop landing on a
    /// part whose group is no attachment) sends its `ObjectAnimation` and no
    /// entity update at all: the pin's `SendEntityUpdate` masks a word with
    /// no full-update bit to None (`LLClientView.cs` 5239-5244), so the block
    /// never rides, while the dequeue reservation and the packet do
    /// (5196-5203, 5685-5727). A viewer that never negotiated the capability
    /// takes the word and sends nothing (`LLClientView.cs` 5196-5203).
    #[tokio::test]
    async fn an_animation_only_word_sends_the_packet_and_no_entity_update() {
        use std::sync::atomic::{AtomicBool, Ordering};

        use ferroan_protocol::msgs::ObjectAnimation;
        use ferroan_protocol::{PacketFlags, parse_packet};
        use ferroan_scene::{ObjectAnimation as StoredAnimation, ObjectStoreKind};

        let dir = ferroan_testkit::TempDir::new("ferroan-anim-only");
        let path = dir.path().join("scene.db");
        std::fs::copy(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/prim-updates/scene.db"),
            &path,
        )
        .unwrap();
        let region = uuid::Uuid::from_u128(0x6d1a7f4e_0c3b_4f53_9a1e_5f0e3c2a9b01);
        let mut groups = ferroan_scene::open_objects(
            &format!("Data Source={};Version=3", path.display()),
            region,
            ObjectStoreKind::Sqlite,
        )
        .await
        .unwrap();
        let known = uuid::Uuid::from_u128(0x0d44);
        let mut armed = false;
        for group in &mut groups {
            let Some(part) = group
                .parts
                .iter_mut()
                .find(|part| part.shape.extra_params.contains(&0x70))
            else {
                continue;
            };
            part.animations = Some(vec![StoredAnimation {
                id: known,
                name: "turn".into(),
                sequence: 41,
            }]);
            armed = true;
            break;
        }
        assert!(armed, "animesh root");
        let frame = TerrainFrame::with_objects(None, std::sync::Arc::new(groups), None).unwrap();
        let part = frame
            .stored_groups()
            .iter()
            .flat_map(|group| group.parts.iter())
            .find(|part| {
                part.animations
                    .as_ref()
                    .is_some_and(|anims| anims.iter().any(|anim| anim.id == known))
            })
            .expect("animated mesh")
            .clone();
        let feed = frame.new_feed();
        let support = std::sync::Arc::new(AtomicBool::new(true));
        let scene = SceneFeed {
            object_animations: std::sync::Arc::clone(&support),
            supports_pbr: std::sync::Arc::new(AtomicBool::new(false)),
            viewer: part.owner_id,
            feed: std::sync::Arc::clone(&feed),
            region_handle: 0,
            events: None,
            viewer_objects_cache: false,
        };
        feed.offer_animation(4, part.local_id);
        let on = ferroan_client::TaskBatch::drain(&scene, 0, 10_000, 8);
        // The packet, with the part as its sender and the entry's own id and
        // sequence.
        assert_eq!(on.animations.len(), 1);
        let mut wire = vec![PacketFlags::RELIABLE, 0, 0, 0, 1, 0];
        wire.extend_from_slice(&on.animations[0]);
        let message = parse_packet(&wire)
            .unwrap()
            .decode::<ObjectAnimation>()
            .unwrap();
        assert_eq!(message.sender.id, part.uuid);
        assert_eq!(message.animation_list.len(), 1);
        assert_eq!(message.animation_list[0].anim_id, known);
        assert_eq!(message.animation_list[0].anim_sequence_id, 41);
        // And no entity update: neither the full list nor the compressed one
        // holds anything — the animations-only word rides alone.
        assert!(
            on.full.is_empty(),
            "an animations-only word sent a full update"
        );
        assert!(
            on.compressed.is_empty(),
            "an animations-only word sent a compressed update"
        );

        // The viewer that never negotiated the capability takes the word and
        // sends nothing, reservation and packet both.
        support.store(false, Ordering::Release);
        feed.offer_animation(4, part.local_id);
        let off = ferroan_client::TaskBatch::drain(&scene, 0, 10_000, 8);
        assert!(off.animations.is_empty());
        assert!(off.full.is_empty());
        assert!(off.compressed.is_empty());
        assert!(
            !feed.has_updates(),
            "the unsupported viewer's word stayed queued"
        );
    }

    /// The dequeue reservation on an animations-only word (Q477): the same
    /// `24 + 20 * count` the full and compressed pushes charge, taken at the
    /// dequeue before the packet is chosen. A 44-byte budget — exactly one
    /// one-animation reservation — therefore takes one of two queued
    /// animations-only words and leaves the other queued, and the two passes
    /// together send exactly the one packet the mesh-flags entry allows.
    /// Without the reservation both words would leave in the first pass.
    #[tokio::test]
    async fn an_animation_only_reservation_is_charged_at_dequeue() {
        use std::sync::atomic::AtomicBool;

        use ferroan_scene::{ObjectAnimation as StoredAnimation, ObjectStoreKind};

        let dir = ferroan_testkit::TempDir::new("ferroan-anim-only-budget");
        let path = dir.path().join("scene.db");
        std::fs::copy(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/prim-updates/scene.db"),
            &path,
        )
        .unwrap();
        let region = uuid::Uuid::from_u128(0x6d1a7f4e_0c3b_4f53_9a1e_5f0e3c2a9b01);
        let mut groups = ferroan_scene::open_objects(
            &format!("Data Source={};Version=3", path.display()),
            region,
            ObjectStoreKind::Sqlite,
        )
        .await
        .unwrap();
        let known = uuid::Uuid::from_u128(0x0e55);
        // One animesh root and one ordinary root: whichever leaves first, the
        // mesh-flags entry decides only whether that pass carries a packet,
        // and the reservation is charged either way.
        let mut meshed = false;
        let mut plain = false;
        for group in &mut groups {
            for part in group.parts.iter_mut() {
                if matches!(part.shape.pcode, 95 | 111 | 255) {
                    continue;
                }
                let is_mesh = part.shape.extra_params.contains(&0x70);
                if (is_mesh && meshed) || (!is_mesh && plain) {
                    continue;
                }
                part.animations = Some(vec![StoredAnimation {
                    id: known,
                    name: "turn".into(),
                    sequence: 41,
                }]);
                if is_mesh {
                    meshed = true;
                } else {
                    plain = true;
                }
                if meshed && plain {
                    break;
                }
            }
            if meshed && plain {
                break;
            }
        }
        assert!(meshed && plain, "an animesh root and an ordinary root");
        let frame = TerrainFrame::with_objects(None, std::sync::Arc::new(groups), None).unwrap();
        let parts: Vec<_> = frame
            .stored_groups()
            .iter()
            .flat_map(|group| group.parts.iter())
            .filter(|part| {
                part.animations
                    .as_ref()
                    .is_some_and(|anims| anims.iter().any(|anim| anim.id == known))
            })
            .cloned()
            .collect();
        assert_eq!(parts.len(), 2, "both armed roots are live");
        let feed = frame.new_feed();
        let scene = SceneFeed {
            object_animations: std::sync::Arc::new(AtomicBool::new(true)),
            supports_pbr: std::sync::Arc::new(AtomicBool::new(false)),
            viewer: parts[0].owner_id,
            feed: std::sync::Arc::clone(&feed),
            region_handle: 0,
            events: None,
            viewer_objects_cache: false,
        };
        for part in &parts {
            feed.offer_animation(4, part.local_id);
        }
        // The first pass: one reservation fits, so exactly one word leaves —
        // the other waits, which is the reservation's proof.
        let first = ferroan_client::TaskBatch::drain(&scene, 0, 44, 8);
        assert!(
            first.animations.len() <= 1,
            "the 44-byte budget drained both animations-only words"
        );
        assert!(first.full.is_empty());
        assert!(first.compressed.is_empty());
        assert!(
            feed.has_updates(),
            "the second animations-only word left with the first"
        );
        // The second pass takes the rest, and the two passes together carry
        // exactly the one packet the mesh-flags entry allows.
        let second = ferroan_client::TaskBatch::drain(&scene, 0, 10_000, 8);
        assert!(second.full.is_empty());
        assert!(second.compressed.is_empty());
        assert_eq!(
            first.animations.len() + second.animations.len(),
            1,
            "the two passes did not carry exactly one ObjectAnimation"
        );
        assert!(!feed.has_updates());
    }

    /// A root without the mesh-flags entry still reserves the animation at
    /// the dequeue and sends no packet (Q477, `LLClientView.cs` 5196-5203,
    /// then 5698-5700): with two queued animations-only words on two such
    /// roots, a 44-byte budget takes exactly one — the reservation, charged
    /// with the packet suppressed — and leaves the other queued.
    #[tokio::test]
    async fn a_root_without_the_mesh_entry_reserves_the_animation_and_sends_no_packet() {
        use std::sync::atomic::AtomicBool;

        use ferroan_scene::{ObjectAnimation as StoredAnimation, ObjectStoreKind};

        let dir = ferroan_testkit::TempDir::new("ferroan-anim-only-no-mesh");
        let path = dir.path().join("scene.db");
        std::fs::copy(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/prim-updates/scene.db"),
            &path,
        )
        .unwrap();
        let region = uuid::Uuid::from_u128(0x6d1a7f4e_0c3b_4f53_9a1e_5f0e3c2a9b01);
        let mut groups = ferroan_scene::open_objects(
            &format!("Data Source={};Version=3", path.display()),
            region,
            ObjectStoreKind::Sqlite,
        )
        .await
        .unwrap();
        let known = uuid::Uuid::from_u128(0x0a77);
        // Two ordinary roots: the frame's allocator gives the parts their
        // local ids, so the armed pair is found frame-side by the animation
        // it carries, the way the reservation test above finds its pair.
        let mut armed = 0;
        for group in &mut groups {
            for part in group.parts.iter_mut() {
                if part.shape.extra_params.contains(&0x70)
                    || matches!(part.shape.pcode, 95 | 111 | 255)
                {
                    continue;
                }
                part.animations = Some(vec![StoredAnimation {
                    id: known,
                    name: "turn".into(),
                    sequence: 41,
                }]);
                armed += 1;
                if armed == 2 {
                    break;
                }
            }
            if armed == 2 {
                break;
            }
        }
        assert_eq!(armed, 2, "two plain roots");
        let frame = TerrainFrame::with_objects(None, std::sync::Arc::new(groups), None).unwrap();
        let parts: Vec<_> = frame
            .stored_groups()
            .iter()
            .flat_map(|group| group.parts.iter())
            .filter(|part| {
                part.animations
                    .as_ref()
                    .is_some_and(|anims| anims.iter().any(|anim| anim.id == known))
            })
            .cloned()
            .collect();
        assert_eq!(parts.len(), 2, "both armed roots are live");
        for part in &parts {
            assert!(
                !part.shape.extra_params.contains(&0x70),
                "an armed root still has the mesh-flags entry"
            );
        }
        let feed = frame.new_feed();
        let scene = SceneFeed {
            object_animations: std::sync::Arc::new(AtomicBool::new(true)),
            supports_pbr: std::sync::Arc::new(AtomicBool::new(false)),
            viewer: parts[0].owner_id,
            feed: std::sync::Arc::clone(&feed),
            region_handle: 0,
            events: None,
            viewer_objects_cache: false,
        };
        for part in &parts {
            feed.offer_animation(4, part.local_id);
        }
        let sent = ferroan_client::TaskBatch::drain(&scene, 0, 44, 8);
        // No packet on either root — the mesh-flags gate suppresses it — but
        // the reservation was charged: one word left the queue, the other
        // waits, and a budget that took both would prove no reservation.
        assert!(sent.animations.is_empty());
        assert!(sent.full.is_empty());
        assert!(sent.compressed.is_empty());
        assert!(
            feed.has_updates(),
            "the suppressed packet's reservation was not charged"
        );
    }

    /// The zero-count half of a landed stop's wire path (Q477): the pin's
    /// `RemoveAnimation` empties the dictionaries and leaves them non-null
    /// (`SceneObjectPart.cs` 6042-6076), so the part still schedules — the
    /// bit's strip runs only for a null collection (3471-3482) — the
    /// dequeue still charges `24 + 20 * 0` (`LLClientView.cs`
    /// 5196-5203) and the `ObjectAnimation` packet still goes out with its
    /// count byte zero (5684-5727, over `GetAnimations`' 0 for the empty
    /// dictionary, 6096-6115). The frame test
    /// `stopping_the_last_animation_offers_the_word_with_the_emptied_collection`
    /// proves a landed stop leaves the part in the state armed here — the
    /// emptied collection materialized, the animations-only word offered
    /// with a zero count — and the stored scene's
    /// `stop_of_a_part_that_plays_nothing_is_false` pins the
    /// materialization; this is the drain half. A 24-byte budget takes
    /// exactly one of the two queued zero-count words — the reservation,
    /// charged at the dequeue; a drain that skipped it for an empty
    /// collection would take both — and the two passes together carry
    /// exactly the one zero-entry packet the mesh-flags entry allows, with
    /// no entity update on either pass.
    #[tokio::test]
    async fn the_emptied_collection_still_charges_the_reservation_and_sends_the_zero_count_packet()
    {
        use std::sync::atomic::AtomicBool;

        use ferroan_protocol::msgs::ObjectAnimation;
        use ferroan_protocol::{PacketFlags, parse_packet};
        use ferroan_scene::ObjectStoreKind;

        let dir = ferroan_testkit::TempDir::new("ferroan-anim-zero-count");
        let path = dir.path().join("scene.db");
        std::fs::copy(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/prim-updates/scene.db"),
            &path,
        )
        .unwrap();
        let region = uuid::Uuid::from_u128(0x6d1a7f4e_0c3b_4f53_9a1e_5f0e3c2a9b01);
        let mut groups = ferroan_scene::open_objects(
            &format!("Data Source={};Version=3", path.display()),
            region,
            ObjectStoreKind::Sqlite,
        )
        .await
        .unwrap();
        // One animesh root and one ordinary root, both carrying the state a
        // landed stop of the last animation leaves: the collection emptied
        // and materialized, never nulled.
        let mut mesh_uuid = None;
        let mut plain_uuid = None;
        for group in &mut groups {
            for part in group.parts.iter_mut() {
                if matches!(part.shape.pcode, 95 | 111 | 255) {
                    continue;
                }
                let is_mesh = part.shape.extra_params.contains(&0x70);
                if (is_mesh && mesh_uuid.is_some()) || (!is_mesh && plain_uuid.is_some()) {
                    continue;
                }
                part.animations = Some(Vec::new());
                if is_mesh {
                    mesh_uuid = Some(part.uuid);
                } else {
                    plain_uuid = Some(part.uuid);
                }
                if mesh_uuid.is_some() && plain_uuid.is_some() {
                    break;
                }
            }
            if mesh_uuid.is_some() && plain_uuid.is_some() {
                break;
            }
        }
        let (Some(mesh_uuid), Some(plain_uuid)) = (mesh_uuid, plain_uuid) else {
            panic!("no animesh root and no ordinary root to arm");
        };
        let frame = TerrainFrame::with_objects(None, std::sync::Arc::new(groups), None).unwrap();
        let parts: Vec<_> = frame
            .stored_groups()
            .iter()
            .flat_map(|group| group.parts.iter())
            .filter(|part| part.uuid == mesh_uuid || part.uuid == plain_uuid)
            .cloned()
            .collect();
        assert_eq!(parts.len(), 2, "both armed roots are live");
        for part in &parts {
            assert_eq!(
                part.animations.as_deref(),
                Some(&[][..]),
                "the armed root did not keep the emptied collection"
            );
        }
        let mesh = parts
            .iter()
            .find(|part| part.uuid == mesh_uuid)
            .expect("the mesh root");
        let feed = frame.new_feed();
        let scene = SceneFeed {
            object_animations: std::sync::Arc::new(AtomicBool::new(true)),
            supports_pbr: std::sync::Arc::new(AtomicBool::new(false)),
            viewer: mesh.owner_id,
            feed: std::sync::Arc::clone(&feed),
            region_handle: 0,
            events: None,
            viewer_objects_cache: false,
        };
        for part in &parts {
            feed.offer_animation(4, part.local_id);
        }
        // The first pass: the zero-count reservation is 24 bytes, so exactly
        // one of the two queued words leaves — the other waits, which is the
        // charge's proof.
        let first = ferroan_client::TaskBatch::drain(&scene, 0, 24, 8);
        assert!(first.full.is_empty());
        assert!(first.compressed.is_empty());
        assert!(first.animations.len() <= 1);
        assert!(
            feed.has_updates(),
            "the 24-byte zero-count reservation was not charged"
        );
        // The second pass takes the rest, and the two passes together carry
        // exactly the one packet the mesh-flags entry allows: the zero-entry
        // `ObjectAnimation` of the emptied collection, from the mesh root.
        let second = ferroan_client::TaskBatch::drain(&scene, 0, 10_000, 8);
        assert!(second.full.is_empty());
        assert!(second.compressed.is_empty());
        let mut bodies = first.animations;
        bodies.extend(second.animations);
        assert_eq!(
            bodies.len(),
            1,
            "the two passes did not carry exactly one zero-entry packet"
        );
        let mut wire = vec![PacketFlags::RELIABLE, 0, 0, 0, 1, 0];
        wire.extend_from_slice(&bodies[0]);
        let message = parse_packet(&wire)
            .unwrap()
            .decode::<ObjectAnimation>()
            .unwrap();
        assert_eq!(
            message.sender.id, mesh_uuid,
            "the zero-entry packet's sender is not the mesh root"
        );
        assert!(
            message.animation_list.is_empty(),
            "the packet carried entries for the emptied collection"
        );
        assert!(!feed.has_updates());
    }

    async fn elapse(duration: Duration) {
        tokio::time::pause();
        tokio::time::advance(duration).await;
        tokio::time::resume();
    }

    struct Harness {
        state: SimulationState,
        base: String,
        udp: SocketAddr,
        // The served circuit, for the startup test that reads the armed
        // groups-module flag back (Q746).
        circuit: CircuitServer,
        requests: Arc<Mutex<Vec<FieldMap>>>,
        presence_missing: Arc<std::sync::atomic::AtomicBool>,
        fail_presence_logout: Arc<std::sync::atomic::AtomicBool>,
        hold_next_logout: Arc<Mutex<Option<oneshot::Receiver<()>>>>,
        sessions: Arc<Mutex<std::collections::HashSet<String>>>,
        online: Arc<std::sync::atomic::AtomicBool>,
        stop: Option<watch::Sender<bool>>,
        running: Option<tokio::task::JoinHandle<Result<(), GridError>>>,
        tasks: Vec<tokio::task::AbortHandle>,
        started: Arc<StartGate>,
        users: Arc<Mutex<std::collections::HashMap<String, String>>>,
        account_hits: Arc<std::sync::atomic::AtomicUsize>,
        // The (260) write queue's receiver, kept so the routing test can read
        // the job the dispatch closure queued. No other test sends a write, so
        // every other harness's queue stays empty and never fills.
        region_inbox: mpsc::Receiver<ferroan_region::region_info_write::RegionWriteJob>,
        // The groups connector the region serves, copied out before the config
        // moves into the dispatch task. A harness whose connector is local holds
        // that service's two pools open, and [`Harness::finish`] closes them
        // once the dispatch task has ended (Q753; docs/TESTING.md asks a test
        // that opens a temporary database to leave no handle behind).
        groups: GroupsClient,
    }
    impl Drop for Harness {
        fn drop(&mut self) {
            for task in &self.tasks {
                task.abort();
            }
        }
    }
    /// The two knobs [`Harness::with_scene`] takes beyond the arrival
    /// controls. Grouped because `with_scene` already takes seven arguments
    /// and both knobs are the same kind of thing — what this region is — so
    /// an eighth would be one more flag beside a bool.
    struct GodAccount {
        /// Grid gods allowed with `automatic_gods` and the account service
        /// answering level 200 for every agent.
        enabled: bool,
        /// `[LandManagement] DefaultAdministratorOwnerUUID`, when the test
        /// wants the mark's configured owner set. Without it the region takes
        /// the fast path and the mark answers the ini alert whatever the
        /// account service says.
        land_owner: Option<Uuid>,
    }

    impl GodAccount {
        /// The plain harness: no grid gods and no configured god parcel owner,
        /// which is what every `with_scene` caller that is not about a god
        /// mark wants.
        fn plain() -> Self {
            Self {
                enabled: false,
                land_owner: None,
            }
        }
    }

    impl Harness {
        async fn new(short_timeout: bool, fail_grid_user: bool) -> Self {
            Self::with_arrival_control(short_timeout, fail_grid_user, false, None).await
        }

        async fn with_arrival_control(
            short_timeout: bool,
            fail_grid_user: bool,
            fail_arrival: bool,
            report_gate: Option<Arc<tokio::sync::Semaphore>>,
        ) -> Self {
            Self::with_settings(
                short_timeout,
                fail_grid_user,
                fail_arrival,
                report_gate,
                Duration::from_secs(120),
            )
            .await
        }

        async fn with_settings(
            short_timeout: bool,
            fail_grid_user: bool,
            fail_arrival: bool,
            report_gate: Option<Arc<tokio::sync::Semaphore>>,
            login_wait: Duration,
        ) -> Self {
            Self::with_scene(
                short_timeout,
                fail_grid_user,
                fail_arrival,
                report_gate,
                login_wait,
                None,
                GodAccount {
                    enabled: false,
                    land_owner: None,
                },
            )
            .await
        }

        /// The god-account harness: grid gods allowed with `automatic_gods`
        /// and the account service answering level 200 for every agent, as
        /// the attach path's viewer-god fetch expects.
        async fn with_god_account(scene: Option<Arc<TerrainFrame>>) -> Self {
            Self::with_scene(
                false,
                false,
                false,
                None,
                Duration::from_secs(120),
                scene,
                GodAccount {
                    enabled: true,
                    land_owner: None,
                },
            )
            .await
        }

        /// The same harness with `[LandManagement]` carrying a configured god
        /// parcel owner, so the region's mark takes the slow path and resolves
        /// it against the account service this harness already stubs.
        async fn with_god_account_and_land_owner(
            scene: Option<Arc<TerrainFrame>>,
            land_owner: Uuid,
        ) -> Self {
            Self::with_scene(
                false,
                false,
                false,
                None,
                Duration::from_secs(120),
                scene,
                GodAccount {
                    enabled: true,
                    land_owner: Some(land_owner),
                },
            )
            .await
        }

        async fn with_scene(
            short_timeout: bool,
            fail_grid_user: bool,
            fail_arrival: bool,
            report_gate: Option<Arc<tokio::sync::Semaphore>>,
            login_wait: Duration,
            scene: Option<Arc<TerrainFrame>>,
            god: GodAccount,
        ) -> Self {
            Self::with_scene_and_settings(
                short_timeout,
                fail_grid_user,
                fail_arrival,
                report_gate,
                login_wait,
                scene,
                god,
                String::new(),
            )
            .await
        }

        /// The Hypergrid arrival harness (Q756): the connector's load gate
        /// open, the offline module selected against `offline_url`, and
        /// whatever scene frame the arrival wiring reads its seat from.
        async fn with_hg_arrival(scene: Option<Arc<TerrainFrame>>, offline_url: String) -> Self {
            Self::with_scene_and_settings(
                false,
                false,
                false,
                None,
                Duration::from_secs(120),
                scene,
                GodAccount::plain(),
                format!(
                    "[Groups]\nEnabled=true\nServicesConnectorModule=Groups HG Service Connector\n[Messaging]\nOfflineMessageModule=Offline Message Module V2\nOfflineMessageURL={offline_url}\n"
                ),
            )
            .await
        }

        /// The commands-module-absent harness (Q741): the region config names
        /// `[Modules] Setup_SceneCommandsModule=disabled`, the one word
        /// `RegionModulesControllerPlugin.cs` 352-356 skips a non-shared
        /// module on, so `RegionConfig::scene_commands_module` is false and the
        /// login-scene closure hands `set_region_debug` a false
        /// `commands_present`. A stock region names no key and loads the
        /// module, which is what every other harness here runs.
        async fn with_commands_module_disabled(scene: Option<Arc<TerrainFrame>>) -> Self {
            Self::with_scene_and_settings(
                false,
                false,
                false,
                None,
                Duration::from_secs(120),
                scene,
                GodAccount::plain(),
                "[Modules]\nSetup_SceneCommandsModule=disabled\n".to_string(),
            )
            .await
        }

        /// The groups-connector harness (Q746): the parsed config names the
        /// remote groups pair, so `GroupsClient::registered()` answers true and
        /// the startup arms the circuit's groups-module flag before serving.
        /// The connector registers from the config alone — it touches no store
        /// and no server — so the flag's value is the config's, which is what
        /// the arming test reads back.
        async fn with_groups(scene: Option<Arc<TerrainFrame>>) -> Self {
            Self::with_scene_and_settings(
                false,
                false,
                false,
                None,
                Duration::from_secs(120),
                scene,
                GodAccount::plain(),
                "[Groups]\nEnabled=true\nModule=Groups Module V2\nServicesConnectorModule=Groups Remote Service Connector\nGroupsServerURI=http://127.0.0.1:9\n"
                    .to_string(),
            )
            .await
        }

        /// The gated groups-connector harness (Q451's review FIX A): the remote
        /// groups pair the config pass registers, over a stub that records the
        /// form it was sent and then parks on `gate`, so a test can hold the
        /// membership answer the region's arrival seat reads and decide when it
        /// lands. `None` for the gate answers at once, which is
        /// [`Harness::with_groups`]'s shape with a live stub behind it. Only that
        /// read parks: the region posts a second `GETMEMBERSHIP` form, the zero
        /// requester's, before it serves a circuit, and parking it would hold the
        /// handshake rather than the answer — [`is_arrival_membership_read`] names
        /// the difference and the recording witnesses it.
        ///
        /// The reply is the pinned connector's own recorded bytes for the East
        /// member (`fixtures/group-memberships/active-membership.json`, Pin10
        /// `7dbaf74dd6`), and the stub answers it for whichever agent it is
        /// asked, as `with_avatar_service`'s answers every agent the same rows:
        /// the service's answer is this test's fixture, the reading of it is
        /// `groups.rs`'s witness and its landing on a part is
        /// `the_arrival_names_the_group_a_deed_before_the_first_387_uses`'s. Its
        /// listener is dropped with the test runtime, as the mock grid service's
        /// handle is.
        async fn with_groups_gated(
            scene: Option<Arc<TerrainFrame>>,
            posts: Arc<Mutex<Vec<String>>>,
            gate: Option<Arc<tokio::sync::Semaphore>>,
        ) -> Self {
            let response = recorded_membership_response();
            let recorded = Arc::clone(&posts);
            let app = axum::Router::new().route(
                "/groups",
                axum::routing::post(move |body: String| {
                    let recorded = Arc::clone(&recorded);
                    let gate = gate.clone();
                    let response = response.clone();
                    async move {
                        // Only the arrival's read parks. The region posts the zero
                        // requester's `ALL=true` form before it serves a circuit,
                        // and parking that one holds the handshake instead of the
                        // membership answer, so the gate waits on
                        // [`is_arrival_membership_read`] and not on the method.
                        let gate = if is_arrival_membership_read(&body) {
                            gate
                        } else {
                            None
                        };
                        recorded.lock().unwrap().push(body);
                        // The record is pushed before the gate, so a test that has
                        // seen the form has also seen the caller reach the
                        // connector and park here.
                        if let Some(gate) = gate {
                            gate.acquire_owned().await.unwrap().forget();
                        }
                        (axum::http::StatusCode::OK, response)
                    }
                }),
            );
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let uri = format!("http://{}", listener.local_addr().unwrap());
            tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
            Self::with_scene_and_settings(
                false,
                false,
                false,
                None,
                Duration::from_secs(120),
                scene,
                GodAccount::plain(),
                format!(
                    "[Groups]\nEnabled=true\nModule=Groups Module V2\nServicesConnectorModule=Groups Remote Service Connector\nGroupsServerURI={uri}\n"
                ),
            )
            .await
        }

        /// The avatar-service harness (Q571e): `[AvatarService]`'s
        /// `AvatarServerURI` names a stub that answers `getavatar` at `/avatar`
        /// with the stored `_ap_` rows the test hands it, so `serve_agent` has
        /// rows to post between the attach and the arrival. The stub answers
        /// every agent the same reply and serves the one login a test drives;
        /// its listener is dropped with the test runtime, as the mock grid
        /// service's own handle is.
        async fn with_avatar_service(scene: Option<Arc<TerrainFrame>>, rows: &'static str) -> Self {
            let stub = axum::Router::new()
                .route("/avatar", axum::routing::post(move || async move { rows }));
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let uri = format!("http://{}", listener.local_addr().unwrap());
            tokio::spawn(async move { axum::serve(listener, stub).await.unwrap() });
            Self::with_scene_and_settings(
                false,
                false,
                false,
                None,
                Duration::from_secs(120),
                scene,
                GodAccount::plain(),
                format!("[AvatarService]\nAvatarServerURI={uri}\n"),
            )
            .await
        }

        /// The group chat harness (Q753): the local groups connector open over
        /// the two databases [`Harness::seeded_store`] copied, and `[Groups]`
        /// carrying the pair the config pass registers the connector on. The
        /// grid user store is named in the section the fixed ini already carries,
        /// which is why the harness merges its settings instead of appending
        /// them.
        ///
        /// `messaging` writes the one key the module's gate reads,
        /// `[Groups] MessagingModule`. Everything else — the seed, the pair, the
        /// harness recipe and the packet a test sends — is the same in both, so
        /// a test that seats a viewer in both regions differs by that key alone.
        /// `MessagingEnabled` is written by neither: the gate defaults it true,
        /// so leaving it out is what turns the module on.
        async fn with_group_chat(
            scene: Option<Arc<TerrainFrame>>,
            groups_db: &std::path::Path,
            user_db: &std::path::Path,
            messaging: bool,
        ) -> Self {
            let connection =
                |path: &std::path::Path| format!("Data Source={};Version=3", path.display());
            let gate = if messaging {
                format!(
                    "MessagingModule={}\n",
                    ferroan_region::group_chat::MESSAGING_MODULE
                )
            } else {
                String::new()
            };
            Self::with_scene_and_settings(
                false,
                false,
                false,
                None,
                Duration::from_secs(120),
                scene,
                GodAccount::plain(),
                format!(
                    "[Groups]\nEnabled=true\nModule=Groups Module V2\n\
                     ServicesConnectorModule=Groups Local Service Connector\n\
                     Realm=os_groups\nConnectionString={}\n{gate}\
                     [DatabaseService]\nStorageProvider=OpenSim.Data.SQLite.dll\n\
                     [GridUserService]\nConnectionString={}\n",
                    connection(groups_db),
                    connection(user_db),
                ),
            )
            .await
        }

        /// One `&`-separated form field's value, searching every pair. The
        /// walk's own requests lead with `METHOD`, so a first-pair-only read
        /// answers the empty string for the rest.
        fn form_value(body: &str, key: &str) -> String {
            body.split('&')
                .filter_map(|pair| pair.split_once('='))
                .find(|(name, _)| *name == key)
                .map(|(_, value)| value.to_owned())
                .unwrap_or_default()
        }

        /// The four items one arriving avatar wears, as the avatar service's
        /// `_ap_` rows name them, and the two ids the inventory stub answers
        /// differently. Kept here and not in the test because the stub and the
        /// test must agree on them and the stub is the constructor's.
        const WALK_HELD: &str = "11111111-1111-1111-1111-111111111111";
        const WALK_MISSING: &str = "22222222-2222-2222-2222-222222222222";
        const WALK_SECOND: &str = "33333333-3333-3333-3333-333333333333";
        const WALK_FOREIGN: &str = "44444444-4444-4444-4444-444444444444";
        /// The owner the inventory answers the hand item with, so that 508's
        /// test fails on an owner and not on a missing field.
        const WALK_STRANGER: &str = "55555555-5555-4555-8555-555555555555";
        /// The asset every answered item carries. The walk reads no asset —
        /// `StoredAttachment` carries the point and the item, because the
        /// avatar service writes a nil asset for every row — but the row it
        /// answers is a full one and `build_item` reads the field.
        const WALK_ASSET: &str = "66666666-6666-4666-8666-666666666666";

        /// The arrival walk's harness (Q571e1): the `[InventoryService]`
        /// section's `InventoryServerURI` names a stub that answers every
        /// `/xinventory` form and records each body it was sent, and
        /// `[AvatarService]`'s names one answering `getavatar` with the stored
        /// `_ap_` rows the test hands it.
        ///
        /// `[Modules]` names `BasicInventoryAccessModule`, which is the
        /// inventory-access gate's whole input (`crates/ferroan-region/src/config.rs`
        /// 974–975) and the one thing beside the config that the pin's
        /// `RegionLoaded` gate (`AttachmentsModule.cs` 111–121) reads before it
        /// turns the module off. The install is made here and not by
        /// `load_terrain`, which reads the same two values off the config and
        /// which the harness does not run: the harness builds its own frame and
        /// spawns `dispatch_circuits` directly.
        ///
        /// The reply is `XInventoryInConnector.HandleGetMultipleItems`'s
        /// (622–659) — `resultSet["item_" + count++]` over the ids the service
        /// answered, the literal `"NULL"` where it holds no item — which
        /// `crates/ferroan-region/src/inventory.rs` 194–204 reads as one slot
        /// per `item_<n>` key in the reply's order. The stub answers each id it
        /// was asked for, in the order asked, so the slots line up with the
        /// walk's rows: `WALK_MISSING` comes back `NULL` and `WALK_FOREIGN`
        /// comes back owned by `WALK_STRANGER`, which reaches 502–507 and
        /// 508–513, and the other two come back owned by the principal the
        /// request named, which reaches 522–541.
        async fn with_inventory_service(
            scene: Option<Arc<TerrainFrame>>,
            rows: String,
            calls: Arc<Mutex<Vec<String>>>,
        ) -> Self {
            Self::with_inventory_service_gated(scene, rows, calls, None).await
        }

        /// [`Harness::with_inventory_service`] with the inventory stub's answer
        /// held behind `inventory_gate`, a zero-permit semaphore as the grid
        /// service's `report_gate` holds one of its own: the stub records the
        /// body it was sent and then parks, so a walk this harness starts is
        /// held at the fetch and the test decides when the answer lands. `None`
        /// answers at once and is every caller but the departure's, which needs
        /// the walk still in flight when the avatar leaves.
        async fn with_inventory_service_gated(
            scene: Option<Arc<TerrainFrame>>,
            rows: String,
            calls: Arc<Mutex<Vec<String>>>,
            inventory_gate: Option<Arc<tokio::sync::Semaphore>>,
        ) -> Self {
            let avatar = axum::Router::new()
                .route("/avatar", axum::routing::post(move || async move { rows }));
            let avatar_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let avatar_uri = format!("http://{}", avatar_listener.local_addr().unwrap());
            tokio::spawn(async move { axum::serve(avatar_listener, avatar).await.unwrap() });

            let recorded = Arc::clone(&calls);
            let inventory = axum::Router::new().route(
                "/xinventory",
                axum::routing::post(move |body: String| {
                    let recorded = Arc::clone(&recorded);
                    let gate = inventory_gate.clone();
                    async move {
                        recorded
                            .lock()
                            .unwrap_or_else(|poison| poison.into_inner())
                            .push(body.clone());
                        // The record is pushed before the gate, so a test that
                        // has seen the body has also seen the walk reach the
                        // fetch and park here.
                        if let Some(gate) = gate {
                            gate.acquire_owned().await.unwrap().forget();
                        }
                        let principal = Self::form_value(&body, "PRINCIPAL");
                        let asked = Self::form_value(&body, "ITEMS");
                        let mut reply = String::from("<?xml version=\"1.0\"?><ServerResponse>");
                        for (index, id) in asked.split(',').enumerate() {
                            if id == Self::WALK_MISSING {
                                // The `NULL` 652 writes for an item the service
                                // does not hold is a string, so `BuildXmlData`
                                // 451–453 writes it as a text node and the
                                // element carries no attribute.
                                reply.push_str(&format!(
                                    "<item_{index}>NULL</item_{index}>",
                                    index = index,
                                ));
                            } else {
                                // `EncodeItem` 736–738 answers a dictionary, and
                                // 443–449 writes a dictionary as an element
                                // carrying `type="List"`, so an item the service
                                // holds is one.
                                let owner = if id == Self::WALK_FOREIGN {
                                    Self::WALK_STRANGER.to_owned()
                                } else {
                                    principal.clone()
                                };
                                reply.push_str(&format!(
                                    concat!(
                                        "<item_{index} type=\"List\">",
                                        "<AssetID>{asset}</AssetID><AssetType>6</AssetType>",
                                        "<ID>{id}</ID><InvType>6</InvType>",
                                        "<Name>worn {id}</Name><Owner>{owner}</Owner>",
                                        "</item_{index}>",
                                    ),
                                    index = index,
                                    asset = Self::WALK_ASSET,
                                    id = id,
                                    owner = owner,
                                ));
                            }
                        }
                        reply.push_str("</ServerResponse>");
                        (axum::http::StatusCode::OK, reply)
                    }
                }),
            );
            let inventory_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let inventory_uri = format!("http://{}", inventory_listener.local_addr().unwrap());
            tokio::spawn(async move { axum::serve(inventory_listener, inventory).await.unwrap() });

            let harness = Self::with_scene_and_settings(
                false,
                false,
                false,
                None,
                Duration::from_secs(120),
                scene.clone(),
                GodAccount::plain(),
                format!(
                    "[AvatarService]\nAvatarServerURI={avatar_uri}\n[InventoryService]\nInventoryServerURI={inventory_uri}\n[Modules]\nInventoryAccessModule=BasicInventoryAccessModule\n"
                ),
            )
            .await;
            if let Some(frame) = &scene {
                let active = frame
                    .set_attachments_config(
                        ferroan_scene::attachments::AttachmentsModuleConfig::default(),
                        true,
                    )
                    .unwrap()
                    .wait()
                    .await
                    .unwrap();
                assert!(active, "the module this harness installs is active");
            }
            harness
        }

        /// [`Harness::with_scene`] with the test's own ini keys merged over the
        /// god settings, for a test whose wiring reads keys the fixed ini does
        /// not carry. A key may also join a section the fixed ini does carry,
        /// which appending text could not do; see the merge below.
        #[allow(clippy::too_many_arguments)]
        async fn with_scene_and_settings(
            short_timeout: bool,
            fail_grid_user: bool,
            fail_arrival: bool,
            report_gate: Option<Arc<tokio::sync::Semaphore>>,
            login_wait: Duration,
            scene: Option<Arc<TerrainFrame>>,
            god: GodAccount,
            extra_settings: String,
        ) -> Self {
            let requests = Arc::new(Mutex::new(Vec::new()));
            let seen = requests.clone();
            let presence_missing = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let missing = presence_missing.clone();
            let sessions = Arc::new(Mutex::new(std::collections::HashSet::new()));
            let service_sessions = sessions.clone();
            let online = Arc::new(std::sync::atomic::AtomicBool::new(true));
            let service_online = online.clone();
            let fail_presence_logout = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let fail_logout = fail_presence_logout.clone();
            let hold_next_logout = Arc::new(Mutex::new(None::<oneshot::Receiver<()>>));
            let logout_gate = Arc::clone(&hold_next_logout);
            let users = Arc::new(Mutex::new(std::collections::HashMap::new()));
            let service_users = users.clone();
            let account_hits = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let service_hits = account_hits.clone();
            let app = axum::Router::new().fallback(move |body: String| {
                let fields = ferroan_http::parse_query_string(&body).unwrap();
                let method = match &fields["METHOD"] { Field::Str(s) => s.clone(), _ => panic!() };
                let session = match fields.get("SessionID") { Some(Field::Str(s)) => s.clone(), _ => String::new() };
                seen.lock().unwrap().push(fields);
                let report_gate = report_gate.clone();
                let hold = if method == "logout" { logout_gate.lock().unwrap().take() } else { None };
                let missing = missing.clone();
                let sessions = service_sessions.clone();
                let online = service_online.clone();
                let fail_logout = fail_logout.clone();
                let users = service_users.clone();
                let service_hits = service_hits.clone();
                async move {
                    if let Some(release) = hold { let _ = release.await; }
                    if method == "report" && let Some(gate) = report_gate {
                        gate.acquire_owned().await.unwrap().forget();
                    }
                    if method == "logout" { sessions.lock().unwrap().remove(&session); }
                    if method == "loggedout" && !fail_grid_user { online.store(false, std::sync::atomic::Ordering::Relaxed); }
                    if method == "getagent" && (missing.load(std::sync::atomic::Ordering::Relaxed) || !sessions.lock().unwrap().contains(&session)) {
                        "<ServerResponse><result>null</result></ServerResponse>".to_string()
                    } else if method == "getagent" {
                        let user = users.lock().unwrap().get(&session).cloned().unwrap_or_else(|| {
                            "00000000-0000-4000-8000-000000000001".to_string()
                        });
                        format!("<ServerResponse><result type=\"List\"><UserID>{user}</UserID><RegionID>00000000-0000-0000-0000-000000000000</RegionID></result></ServerResponse>")
                    } else if method == "getgriduserinfo" {
                        "<ServerResponse><result type=\"List\"><Online>True</Online><LastRegionID>00000000-0000-4000-8000-000000000900</LastRegionID><LastPosition>&lt;1, 2, 3&gt;</LastPosition><LastLookAt>&lt;0, 1, 0&gt;</LastLookAt></result></ServerResponse>".to_string()
                    } else if method == "getaccount" {
                        service_hits.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        "<ServerResponse><result type=\"List\"><UserLevel>200</UserLevel></result></ServerResponse>".to_string()
                    } else if (method == "logout" && fail_logout.load(std::sync::atomic::Ordering::Relaxed))
                        || (fail_grid_user && method == "loggedout")
                        || (fail_arrival && matches!(method.as_str(), "report" | "setposition"))
                    {
                        "<ServerResponse><result>Failure</result></ServerResponse>".to_string()
                    } else {
                        "<ServerResponse><result>Success</result></ServerResponse>".to_string()
                    }
                }
            });
            let mock = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let service = format!("http://{}", mock.local_addr().unwrap());
            let mock = tokio::spawn(async move { axum::serve(mock, app).await.unwrap() });
            let god_settings = if god.enabled {
                format!(
                    "[Permissions]\nallow_grid_gods=true\nautomatic_gods=true\n[UserAccountService]\nUserAccountServerURI={service}\n"
                )
            } else {
                String::new()
            };
            let land_settings = match god.land_owner {
                Some(owner) => format!("[LandManagement]\nDefaultAdministratorOwnerUUID={owner}\n"),
                None => String::new(),
            };
            let mut config = Config::parse(&format!(
                "[Network]\nhttp_listener_port=9000\nbind_ip_address=127.0.0.1\n[GridService]\nGridServerURI={service}\n[PresenceService]\nPresenceServerURI={service}\n[GridUserService]\nGridUserServerURI={service}\n[Map]\nGenerateMaptiles=false\n[Estates]\nDefaultEstateOwnerUUID=00000000-0000-4000-8000-000000000001\n{god_settings}{land_settings}"
            )).unwrap();
            // The test's own keys are merged in and not appended as text. A
            // repeated ini section replaces the earlier one
            // (`ferroan-config`), so appending a second `[GridUserService]`
            // block would drop the `GridUserServerURI` the parse below requires,
            // and the group-chat harness (Q753) has to add a `ConnectionString`
            // to that same section. A merge copies a section key by key, so a
            // caller naming a section the fixed ini already carries joins that
            // section, and one naming no section at all joins none: every
            // caller here names its own, the estate test among them, because
            // the key it silences is read from `[Estates]`.
            config
                .merge(&Config::parse(&extra_settings).unwrap())
                .unwrap();
            let regions = Config::parse("[Fixture Region]\nRegionUUID=00000000-0000-4000-8000-000000000002\nLocation=1000,1000\nInternalAddress=127.0.0.1\nInternalPort=9000\nExternalHostName=127.0.0.1\n").unwrap();
            let mut config = RegionConfig::from_configs(&config, &regions).unwrap();
            config.login_connect_wait = login_wait;
            config.resolve_control_plane().await.unwrap();
            // The pin's groups module is not live until `Initialise` completes,
            // and the region's startup is the pass that opens a local connector
            // (`startup.rs`). The harness runs no startup pass, so it opens the
            // connector here or a local source stays pending and
            // `registered()` answers false. Every other variant is already final
            // at `from_config` — no `[Groups]` section, the remote pair, or the
            // HG pair the config pass leaves unregistered — and `open` returns
            // those unchanged, so this is a no-op for them.
            config.resolve_groups().await.unwrap();
            if short_timeout {
                config.circuit_timing.ack_timeout = Duration::from_millis(20);
            }
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let base = format!("http://{}", listener.local_addr().unwrap());
            let caps = CapsRegistry::new(&base).unwrap();
            let (sender, agents) = mpsc::channel(1);
            let started = StartGate::new();
            let mut state = SimulationState::new(&config, caps.clone(), sender.clone());
            if let Some(frame) = &scene {
                state.keep_scene(Arc::clone(frame));
            }
            let circuit = CircuitServer::bind()
                .await
                .unwrap()
                .with_timing(config.circuit_timing)
                .unwrap()
                .with_throttle(config.circuit_throttle);
            state.bind_circuit(circuit.clone());
            let app = state.clone().router().merge(caps.router());
            let http = tokio::spawn(async move {
                axum::serve(
                    listener,
                    app.into_make_service_with_connect_info::<SocketAddr>(),
                )
                .await
                .unwrap()
            });
            let (stop, stopped) = watch::channel(false);
            let udp = circuit.local_addr().unwrap();
            let hop = HopEnv::from_region(&config, caps.clone(), HopPresence::live(state.clone()));
            // The harness runs no write worker: the receiver stays in the
            // harness, unread, so a setregioninfo write finds a queue that is
            // open and never drained. The routing test reads it.
            let (region_writes, region_inbox) =
                mpsc::channel(ferroan_region::region_info_write::WRITE_QUEUE);
            let circuit_for_harness = circuit.clone();
            let groups_for_harness = config.groups.clone();
            // Q664: the estate handler the (260) `instantmessage` raise
            // delivers through. The harness serves no `/estate` route, but
            // the `[Estates]` section is present with no other handler named,
            // so the module is on and the raise has its subscriber, exactly
            // as the pin's `RegionLoaded` (EstateModule.cs 117–127) leaves
            // it. The hub is the handler's teleport leg's, which no dispatch
            // path calls.
            //
            // The connector is `None` (Q725) and the fan-out queue is `None`
            // (Q719): the harness runs no write worker, serves no `/estate`
            // route and opens no estate store for the walk, so neither the
            // covenant trigger nor the handler's two receive-side legs has a
            // caller here, and the harness asserts the raise's delivery and
            // the dispatch's routing rather than a post.
            let estate_handler = ferroan_region::estate::handler(
                &config,
                scene.as_ref(),
                &ferroan_client::ServerTeleportHub::new(),
                None,
            );
            let running = tokio::spawn(dispatch_circuits(
                circuit,
                config,
                scene,
                agents,
                stopped,
                Arc::clone(&started),
                hop,
                state.staff_gate(),
                region_writes,
                caps.clone(),
                estate_handler,
                None,
                None,
                state.clone(),
            ));
            let tasks = vec![
                mock.abort_handle(),
                http.abort_handle(),
                running.abort_handle(),
            ];
            Self {
                state,
                base,
                udp,
                // The served circuit itself, so the startup test can read the
                // groups-module flag `dispatch_circuits` armed back (Q746).
                circuit: circuit_for_harness,
                requests,
                presence_missing,
                fail_presence_logout,
                hold_next_logout,
                sessions,
                online,
                stop: Some(stop),
                running: Some(running),
                tasks,
                started,
                users,
                account_hits,
                region_inbox,
                groups: groups_for_harness,
            }
        }

        async fn admit(&self, replacement: bool, same_session: bool) -> CircuitExpect {
            let started = self.started.count.load(Ordering::Acquire);
            let expect = self.submit_login(replacement, same_session).await;
            tokio::time::timeout(Duration::from_secs(2), async {
                while self.started.count.load(Ordering::Acquire) == started {
                    tokio::task::yield_now().await;
                }
            })
            .await
            .unwrap();
            expect
        }

        async fn submit_login(&self, replacement: bool, same_session: bool) -> CircuitExpect {
            let mut body: Value = serde_json::from_str(include_str!(
                "../../../fixtures/region-login/create-agent.request.json"
            ))
            .unwrap();
            if replacement {
                body["caps_path"] = json!(Uuid::from_u128(10).to_string());
                body["circuit_code"] = json!("2");
                if !same_session {
                    body["session_id"] = json!(Uuid::from_u128(11).to_string());
                }
            }
            let session_id = body["session_id"].as_str().unwrap().to_owned();
            let agent_id = body["agent_id"].as_str().unwrap().to_owned();
            self.sessions.lock().unwrap().insert(session_id.clone());
            self.users.lock().unwrap().insert(session_id, agent_id);
            self.online
                .store(true, std::sync::atomic::Ordering::Relaxed);
            let response = reqwest::Client::builder()
                .timeout(Duration::from_secs(3))
                .build()
                .unwrap()
                .post(format!(
                    "{}/agent/{}/",
                    self.base,
                    body["agent_id"].as_str().unwrap()
                ))
                .header("content-type", "application/json")
                .body(body.to_string())
                .send()
                .await
                .unwrap();
            assert!(response.status().is_success());
            let value: Value = serde_json::from_str(&response.text().await.unwrap()).unwrap();
            assert_eq!(value["success"], true);
            CircuitExpect {
                agent_id: body["agent_id"].as_str().unwrap().parse().unwrap(),
                session_id: body["session_id"].as_str().unwrap().parse().unwrap(),
                circuit_code: body["circuit_code"].as_str().unwrap().parse().unwrap(),
                region_id: "00000000-0000-4000-8000-000000000002".parse().unwrap(),
            }
        }

        async fn admit_other(&self) -> CircuitExpect {
            let mut body: Value = serde_json::from_str(include_str!(
                "../../../fixtures/region-login/create-agent.request.json"
            ))
            .unwrap();
            body["agent_id"] = json!(Uuid::from_u128(20).to_string());
            body["session_id"] = json!(Uuid::from_u128(21).to_string());
            body["secure_session_id"] = json!(Uuid::from_u128(22).to_string());
            body["circuit_code"] = json!("7");
            body["caps_path"] = json!(Uuid::from_u128(23).to_string());
            body["first_name"] = json!("Other");
            body["last_name"] = json!("Resident");
            let session_id = body["session_id"].as_str().unwrap().to_owned();
            let agent_id = body["agent_id"].as_str().unwrap().to_owned();
            self.sessions.lock().unwrap().insert(session_id.clone());
            self.users.lock().unwrap().insert(session_id, agent_id);
            self.online
                .store(true, std::sync::atomic::Ordering::Relaxed);
            let started = self.started.count.load(Ordering::Acquire);
            let response = reqwest::Client::builder()
                .timeout(Duration::from_secs(3))
                .build()
                .unwrap()
                .post(format!(
                    "{}/agent/{}/",
                    self.base,
                    body["agent_id"].as_str().unwrap()
                ))
                .header("content-type", "application/json")
                .body(body.to_string())
                .send()
                .await
                .unwrap();
            assert!(response.status().is_success());
            let value: Value = serde_json::from_str(&response.text().await.unwrap()).unwrap();
            assert_eq!(value["success"], true, "{value}");
            tokio::time::timeout(Duration::from_secs(2), async {
                while self.started.count.load(Ordering::Acquire) == started {
                    tokio::task::yield_now().await;
                }
            })
            .await
            .unwrap();
            CircuitExpect {
                agent_id: body["agent_id"].as_str().unwrap().parse().unwrap(),
                session_id: body["session_id"].as_str().unwrap().parse().unwrap(),
                circuit_code: body["circuit_code"].as_str().unwrap().parse().unwrap(),
                region_id: "00000000-0000-4000-8000-000000000002".parse().unwrap(),
            }
        }

        async fn admit_child(&self) -> CircuitExpect {
            let mut body: Value = serde_json::from_str(include_str!(
                "../../../fixtures/region-login/create-agent.request.json"
            ))
            .unwrap();
            body["child"] = json!(true);
            body["teleport_flags"] = json!("16");
            body["caps_path"] = json!(Uuid::from_u128(30).to_string());
            let session_id = body["session_id"].as_str().unwrap().to_owned();
            let agent_id = body["agent_id"].as_str().unwrap().to_owned();
            self.sessions.lock().unwrap().insert(session_id.clone());
            self.users.lock().unwrap().insert(session_id, agent_id);
            self.online
                .store(true, std::sync::atomic::Ordering::Relaxed);
            let started = self.started.count.load(Ordering::Acquire);
            let response = reqwest::Client::builder()
                .timeout(Duration::from_secs(3))
                .build()
                .unwrap()
                .post(format!(
                    "{}/agent/{}/",
                    self.base,
                    body["agent_id"].as_str().unwrap()
                ))
                .header("content-type", "application/json")
                .body(body.to_string())
                .send()
                .await
                .unwrap();
            assert!(response.status().is_success(), "{}", response.status());
            let value: Value = serde_json::from_str(&response.text().await.unwrap()).unwrap();
            assert_eq!(value["success"], true, "{value}");
            tokio::time::timeout(Duration::from_secs(2), async {
                while self.started.count.load(Ordering::Acquire) == started {
                    tokio::task::yield_now().await;
                }
            })
            .await
            .unwrap();
            CircuitExpect {
                agent_id: body["agent_id"].as_str().unwrap().parse().unwrap(),
                session_id: body["session_id"].as_str().unwrap().parse().unwrap(),
                circuit_code: body["circuit_code"].as_str().unwrap().parse().unwrap(),
                region_id: "00000000-0000-4000-8000-000000000002".parse().unwrap(),
            }
        }

        /// The Hypergrid visitor (Q756): the fixture's login with the
        /// `ViaHGLogin` bit added to the teleport word
        /// (`Constants.cs` 152), the bit the connector's circuit test reads.
        /// The arrival packets are the plain fixture's: both words are
        /// nonzero, and the client's landing tests read the word, not the
        /// bit (`crates/ferroan-client`'s `land_at_complete`).
        async fn admit_hypergrid(&self) -> CircuitExpect {
            let mut body: Value = serde_json::from_str(include_str!(
                "../../../fixtures/region-login/create-agent.request.json"
            ))
            .unwrap();
            // The fixture's 4224 with `ViaHGLogin` (1 << 30) added.
            body["teleport_flags"] = json!((4224u32 | (1 << 30)).to_string());
            let session_id = body["session_id"].as_str().unwrap().to_owned();
            let agent_id = body["agent_id"].as_str().unwrap().to_owned();
            self.sessions.lock().unwrap().insert(session_id.clone());
            self.users.lock().unwrap().insert(session_id, agent_id);
            self.online
                .store(true, std::sync::atomic::Ordering::Relaxed);
            let started = self.started.count.load(Ordering::Acquire);
            let response = reqwest::Client::builder()
                .timeout(Duration::from_secs(3))
                .build()
                .unwrap()
                .post(format!(
                    "{}/agent/{}/",
                    self.base,
                    body["agent_id"].as_str().unwrap()
                ))
                .header("content-type", "application/json")
                .body(body.to_string())
                .send()
                .await
                .unwrap();
            assert!(response.status().is_success(), "{}", response.status());
            let value: Value = serde_json::from_str(&response.text().await.unwrap()).unwrap();
            assert_eq!(value["success"], true, "{value}");
            tokio::time::timeout(Duration::from_secs(2), async {
                while self.started.count.load(Ordering::Acquire) == started {
                    tokio::task::yield_now().await;
                }
            })
            .await
            .unwrap();
            CircuitExpect {
                agent_id: body["agent_id"].as_str().unwrap().parse().unwrap(),
                session_id: body["session_id"].as_str().unwrap().parse().unwrap(),
                circuit_code: body["circuit_code"].as_str().unwrap().parse().unwrap(),
                region_id: "00000000-0000-4000-8000-000000000002".parse().unwrap(),
            }
        }

        fn count(&self, method: &str) -> usize {
            self.requests
                .lock()
                .unwrap()
                .iter()
                .filter(|fields| fields.get("METHOD") == Some(&Field::Str(method.into())))
                .count()
        }

        async fn seed_status(&self) -> reqwest::StatusCode {
            let fixture: Value = serde_json::from_str(include_str!(
                "../../../fixtures/region-login/create-agent.request.json"
            ))
            .unwrap();
            reqwest::Client::builder()
                .timeout(Duration::from_secs(2))
                .build()
                .unwrap()
                .post(format!(
                    "{}/CAPS/{}0000/",
                    self.base,
                    fixture["caps_path"].as_str().unwrap()
                ))
                .header("content-type", "application/llsd+xml")
                .body("<llsd><array/></llsd>")
                .send()
                .await
                .unwrap()
                .status()
        }

        async fn wait_seed_removed(&self) {
            tokio::time::timeout(Duration::from_secs(2), async {
                while self.seed_status().await != reqwest::StatusCode::NOT_FOUND {
                    tokio::task::yield_now().await;
                }
            })
            .await
            .unwrap();
        }

        async fn matches_csharp_state(&self, expected: &Value) {
            let active = self.seed_status().await == reqwest::StatusCode::OK;
            assert_eq!(json!(active), expected["circuit"]);
            assert_eq!(
                json!(self.online.load(std::sync::atomic::Ordering::Relaxed)),
                expected["online"]
            );
            let initial_session = "00000000-0000-4000-8000-000000000004";
            let present = !self
                .presence_missing
                .load(std::sync::atomic::Ordering::Relaxed)
                && self.sessions.lock().unwrap().contains(initial_session);
            assert_eq!(json!(present), expected["presence_session"]);
        }

        async fn finish(&mut self) -> Result<(), GridError> {
            self.state.stop_accepting();
            if let Some(stop) = self.stop.take() {
                let _ = stop.send(true);
            }
            let finished =
                tokio::time::timeout(Duration::from_secs(3), self.running.take().unwrap())
                    .await
                    .unwrap()
                    .unwrap();
            // The dispatch task has ended, so nothing reads the connector again
            // and a local one's two pools close here. A client with no local
            // source — every harness but the group chat one — closes nothing.
            self.groups.close().await;
            finished
        }
    }

    async fn send<M: Msg>(socket: &tokio::net::UdpSocket, message: &M, sequence: u32) {
        let mut wire = Vec::new();
        build_packet(message, sequence, true, false, &[], &mut wire);
        socket.send(&wire).await.unwrap();
    }

    async fn open(harness: &Harness, expect: CircuitExpect) -> tokio::net::UdpSocket {
        let socket = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        socket.connect(harness.udp).await.unwrap();
        let mut message = UseCircuitCode::default();
        message.circuit_code.id = expect.agent_id;
        message.circuit_code.session_id = expect.session_id;
        message.circuit_code.code = expect.circuit_code;
        send(&socket, &message, 1).await;
        socket
    }

    async fn movement(socket: &tokio::net::UdpSocket, expect: CircuitExpect, sequence: u32) {
        let mut message = CompleteAgentMovement::default();
        message.agent_data.agent_id = expect.agent_id;
        message.agent_data.session_id = expect.session_id;
        message.agent_data.circuit_code = expect.circuit_code;
        send(socket, &message, sequence).await;
    }

    async fn wait_arrival(socket: &tokio::net::UdpSocket) {
        wait_packet(socket, AgentMovementComplete::ID).await;
    }

    async fn wait_packet(socket: &tokio::net::UdpSocket, id: MsgId) {
        tokio::time::timeout(Duration::from_secs(3), async {
            let mut bytes = [0; 4096];
            loop {
                let len = socket.recv(&mut bytes).await.unwrap();
                if parse_packet(&bytes[..len]).unwrap().id == id {
                    break;
                }
            }
        })
        .await
        .unwrap();
    }

    /// The `ParcelOverlay` datagrams on a socket until `chunks` distinct
    /// sequence ids have been seen, in wire order. An arrival's chunks are
    /// reliable and this socket never acknowledges them, so the circuit
    /// retransmits them; the collector stops at the first complete pass. Every
    /// other packet an arrival sends is read and dropped: the overlay is not
    /// the only thing that follows a movement.
    async fn overlay_datagrams(
        socket: &tokio::net::UdpSocket,
        chunks: usize,
    ) -> Vec<(i32, Vec<u8>)> {
        use ferroan_protocol::msgs::ParcelOverlay;
        let mut found = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        // Generous beside `wait_packet`'s three seconds: the chunks are task
        // packets behind the circuit's throttle, and a loaded host slows both.
        tokio::time::timeout(Duration::from_secs(30), async {
            let mut bytes = [0; 4096];
            while seen.len() < chunks {
                let len = socket.recv(&mut bytes).await.unwrap();
                let packet = parse_packet(&bytes[..len]).unwrap();
                if packet.id != ParcelOverlay::ID {
                    continue;
                }
                let message = packet.decode::<ParcelOverlay>().unwrap();
                seen.insert(message.parcel_data.sequence_id);
                found.push((message.parcel_data.sequence_id, message.parcel_data.data));
            }
        })
        .await
        .unwrap();
        found
    }

    /// Every `EstateOwnerMessage` datagram on a socket until `count` have been
    /// seen, in wire order. An estate floater reply is five or six task packets
    /// behind the circuit's throttle, so the window is generous beside
    /// `wait_packet`'s three seconds; every other packet an arrival sends is
    /// read and dropped.
    async fn floater_datagrams(
        socket: &tokio::net::UdpSocket,
        count: usize,
    ) -> Vec<ferroan_protocol::msgs::EstateOwnerMessage> {
        use ferroan_protocol::msgs::EstateOwnerMessage;
        let mut found = Vec::new();
        tokio::time::timeout(Duration::from_secs(30), async {
            let mut bytes = [0; 4096];
            while found.len() < count {
                let len = socket.recv(&mut bytes).await.unwrap();
                let packet = parse_packet(&bytes[..len]).unwrap();
                if packet.id != EstateOwnerMessage::ID {
                    continue;
                }
                found.push(packet.decode::<EstateOwnerMessage>().unwrap());
            }
        })
        .await
        .unwrap();
        found
    }

    /// How many `EstateOwnerMessage` datagrams reach a socket in three seconds.
    /// The negative half of the routing test: a refused agent's `getinfo`
    /// answers nothing, so this counts what must not arrive, and the window is
    /// the one the write's stranger row uses.
    async fn floater_datagrams_quiet(socket: &tokio::net::UdpSocket) -> usize {
        use ferroan_protocol::msgs::EstateOwnerMessage;
        let mut count = 0;
        let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
        let mut bytes = [0; 4096];
        while let Some(remaining) = deadline.checked_duration_since(tokio::time::Instant::now()) {
            match tokio::time::timeout(remaining, socket.recv(&mut bytes)).await {
                Ok(Ok(len)) => {
                    if parse_packet(&bytes[..len]).unwrap().id == EstateOwnerMessage::ID {
                        count += 1;
                    }
                }
                Ok(Err(error)) => panic!("the refused agent's socket errored: {error}"),
                Err(_) => break,
            }
        }
        count
    }

    /// Every `AgentAlertMessage` datagram on a socket until `count` have been
    /// seen, in wire order (Q664). The blue-box alerts ride the task outbox
    /// behind the circuit's throttle like the floater reply does, so the
    /// window is `floater_datagrams`' and every other packet an arrival sends
    /// is read and dropped.
    async fn alert_datagrams(
        socket: &tokio::net::UdpSocket,
        count: usize,
    ) -> Vec<ferroan_protocol::msgs::AgentAlertMessage> {
        use ferroan_protocol::msgs::AgentAlertMessage;
        let mut found = Vec::new();
        tokio::time::timeout(Duration::from_secs(30), async {
            let mut bytes = [0; 4096];
            while found.len() < count {
                let len = socket.recv(&mut bytes).await.unwrap();
                let packet = parse_packet(&bytes[..len]).unwrap();
                if packet.id != AgentAlertMessage::ID {
                    continue;
                }
                found.push(packet.decode::<AgentAlertMessage>().unwrap());
            }
        })
        .await
        .unwrap();
        found
    }

    /// How many `AgentAlertMessage` datagrams reach a socket in three seconds
    /// (Q664). The negative halves of the routing tests: a refused agent's
    /// blue-box sends nothing, and the estate module off leaves the
    /// `instantmessage` raise without its subscriber, so this counts what
    /// must not arrive, and the window is the one the floater's stranger row
    /// uses.
    async fn alert_datagrams_quiet(socket: &tokio::net::UdpSocket) -> usize {
        use ferroan_protocol::msgs::AgentAlertMessage;
        let mut count = 0;
        let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
        let mut bytes = [0; 4096];
        while let Some(remaining) = deadline.checked_duration_since(tokio::time::Instant::now()) {
            match tokio::time::timeout(remaining, socket.recv(&mut bytes)).await {
                Ok(Ok(len)) => {
                    if parse_packet(&bytes[..len]).unwrap().id == AgentAlertMessage::ID {
                        count += 1;
                    }
                }
                Ok(Err(error)) => panic!("the refused agent's socket errored: {error}"),
                Err(_) => break,
            }
        }
        count
    }

    #[tokio::test]
    async fn validated_arrival_reports_once_and_service_failure_does_not_deny_arrival() {
        for fail_arrival in [false, true] {
            let mut harness = Harness::with_arrival_control(false, false, fail_arrival, None).await;
            let expect = harness.admit(false, false).await;
            assert_eq!(harness.count("report"), 0);
            assert_eq!(harness.count("setposition"), 0);
            let socket = open(&harness, expect).await;
            movement(
                &socket,
                CircuitExpect {
                    circuit_code: expect.circuit_code + 1,
                    ..expect
                },
                2,
            )
            .await;
            movement(&socket, expect, 3).await;
            wait_arrival(&socket).await;
            // A duplicate sequence and a distinct valid movement must not run
            // root detectors again; a subsequent replacement does run them.
            movement(&socket, expect, 3).await;
            movement(&socket, expect, 4).await;
            let next = harness.admit(true, false).await;
            assert_eq!(harness.count("report"), 1);
            assert_eq!(harness.count("setposition"), 1);
            let second = open(&harness, next).await;
            movement(&second, next, 2).await;
            wait_arrival(&second).await;
            assert_eq!(harness.count("report"), 2);
            assert_eq!(harness.count("setposition"), 2);
            harness.finish().await.unwrap();
        }
    }

    #[tokio::test]
    async fn a_replacement_waiting_for_logout_allows_another_root_to_arrive() {
        let mut harness = Harness::new(false, false).await;
        let first = harness.admit(false, false).await;
        let socket = open(&harness, first).await;
        movement(&socket, first, 2).await;
        wait_arrival(&socket).await;

        let (release, hold) = oneshot::channel();
        *harness.hold_next_logout.lock().unwrap() = Some(hold);
        let next = harness.submit_login(true, false).await;
        tokio::time::timeout(Duration::from_secs(2), async {
            while harness.count("logout") == 0 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        assert_eq!(harness.started.count.load(Ordering::Acquire), 1);
        let other = harness.admit_other().await;
        let other_socket = open(&harness, other).await;
        movement(&other_socket, other, 2).await;
        wait_arrival(&other_socket).await;
        assert_eq!(harness.started.count.load(Ordering::Acquire), 2);

        release.send(()).unwrap();
        let next_socket = open(&harness, next).await;
        wait_packet(&next_socket, RegionHandshake::ID).await;
        movement(&next_socket, next, 2).await;
        wait_arrival(&next_socket).await;
        harness.finish().await.unwrap();
    }

    #[tokio::test]
    async fn dispatch_reaps_finished_tasks_while_admission_is_idle() {
        let (submit, queue) = mpsc::channel(1);
        let (_stop, stopping) = watch::channel(false);
        let dispatcher = tokio::spawn(dispatch(
            queue,
            stopping,
            1,
            |result, _| async move { result },
        ));
        for _ in 0..3 {
            let (result, reaped) = oneshot::channel::<()>();
            submit.send(result).await.unwrap();
            // The sender is the task output. It is dropped only when the JoinSet is reaped.
            assert!(
                tokio::time::timeout(Duration::from_secs(1), reaped)
                    .await
                    .unwrap()
                    .is_err()
            );
        }
        drop(submit);
        dispatcher.await.unwrap();
    }

    #[tokio::test]
    async fn two_arrivals_with_the_region_frame_receive_distinct_object_local_ids() {
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let mut harness = Harness::with_scene(
            false,
            false,
            false,
            None,
            Duration::from_secs(120),
            Some(frame.clone()),
            GodAccount::plain(),
        )
        .await;
        let previous_id = frame.allocate_local_id();
        let first = harness.admit(false, false).await;
        let second = harness.admit_other().await;
        let mut ids = Vec::new();
        for expect in [first, second] {
            let socket = open(&harness, expect).await;
            movement(&socket, expect, 2).await;
            let id = tokio::time::timeout(Duration::from_secs(2), async {
                let mut buf = [0; 4096];
                loop {
                    let len = socket.recv(&mut buf).await.unwrap();
                    let packet = parse_packet(&buf[..len]).unwrap();
                    if packet.id == ferroan_protocol::msgs::ObjectUpdate::ID {
                        let update = packet
                            .decode::<ferroan_protocol::msgs::ObjectUpdate>()
                            .unwrap();
                        let block = &update.object_data[0];
                        if block.full_id == expect.agent_id {
                            break block.id;
                        }
                    }
                }
            })
            .await
            .unwrap();
            assert_ne!(id, 0);
            ids.push(id);
        }
        assert_ne!(ids[0], ids[1]);
        // A serve that cannot attach draws its fallback from this same counter.
        let fallback = frame.allocate_local_id();
        assert_eq!(ids, [previous_id + 1, previous_id + 2]);
        assert_eq!(fallback, previous_id + 3);
        harness.finish().await.unwrap();
    }

    #[tokio::test]
    async fn two_roots_keep_their_circuits_when_one_logs_out() {
        let mut harness = Harness::new(false, false).await;
        let first = harness.admit(false, false).await;
        let second = harness.admit_other().await;
        let left = open(&harness, first).await;
        let right = open(&harness, second).await;
        wait_packet(&left, RegionHandshake::ID).await;
        wait_packet(&right, RegionHandshake::ID).await;
        let mut ping = StartPingCheck::default();
        ping.ping_id.ping_id = 11;
        send(&left, &ping, 2).await;
        ping.ping_id.ping_id = 12;
        send(&right, &ping, 2).await;
        wait_packet(&left, CompletePingCheck::ID).await;
        wait_packet(&right, CompletePingCheck::ID).await;
        let mut logout = LogoutRequest::default();
        logout.agent_data.agent_id = first.agent_id;
        logout.agent_data.session_id = first.session_id;
        send(&left, &logout, 3).await;
        wait_packet(&left, LogoutReply::ID).await;
        ping.ping_id.ping_id = 13;
        send(&right, &ping, 3).await;
        wait_packet(&right, CompletePingCheck::ID).await;
        logout.agent_data.agent_id = second.agent_id;
        logout.agent_data.session_id = second.session_id;
        send(&right, &logout, 4).await;
        wait_packet(&right, LogoutReply::ID).await;
        harness.finish().await.unwrap();
    }

    async fn scene_until<T>(
        frame: &TerrainFrame,
        mut read: impl FnMut(&TerrainFrame) -> ferroan_scene::Pending<T>,
        mut done: impl FnMut(&T) -> bool,
    ) -> T {
        tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                let value = read(frame).wait().await.unwrap();
                if done(&value) {
                    return value;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap()
    }

    async fn walk(socket: &tokio::net::UdpSocket, expect: CircuitExpect, sequence: u32) {
        let mut update = AgentUpdate::default();
        update.agent_data.agent_id = expect.agent_id;
        update.agent_data.session_id = expect.session_id;
        update.agent_data.far = 128.0;
        update.agent_data.control_flags = 1;
        send(socket, &update, sequence).await;
    }

    /// The next `SimStats` the viewer's socket receives, decoded, with the raw
    /// datagram. The reporter's interval is three seconds.
    async fn next_sim_stats(
        socket: &tokio::net::UdpSocket,
    ) -> (ferroan_protocol::msgs::SimStats, Vec<u8>) {
        use ferroan_protocol::msgs::SimStats;
        tokio::time::timeout(Duration::from_secs(8), async {
            let mut bytes = [0; 4096];
            loop {
                let len = socket.recv(&mut bytes).await.unwrap();
                let packet = parse_packet(&bytes[..len]).unwrap();
                if packet.id == SimStats::ID {
                    return (packet.decode::<SimStats>().unwrap(), bytes[..len].to_vec());
                }
            }
        })
        .await
        .unwrap()
    }

    fn sim_stat(message: &ferroan_protocol::msgs::SimStats, id: u32) -> f32 {
        message
            .stat
            .iter()
            .find(|stat| stat.stat_id == id)
            .unwrap()
            .stat_value
    }

    /// A root viewer on a real circuit reads idle, running and idle again
    /// from the frame's own reports. The default script's `state_entry` runs
    /// on the script thread. Nothing in this test sets a count, a time or an
    /// event.
    #[tokio::test]
    async fn a_root_viewer_reads_script_stats_from_the_region_reports() {
        use ferroan_protocol::PacketFlags;
        // `StatsID` in `SimStats.cs`: ScriptMS 10, ActiveScripts 15, ScriptEps 31.
        const STATS_ID_SCRIPT_MS: u32 = 10;
        const STATS_ID_ACTIVE_SCRIPTS: u32 = 15;
        const STATS_ID_SCRIPT_EPS: u32 = 31;

        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let mut harness = Harness::with_scene(
            false,
            false,
            false,
            None,
            Duration::from_secs(120),
            Some(Arc::clone(&frame)),
            GodAccount::plain(),
        )
        .await;
        // The values `serve` installs from Regions.ini.
        let server = Config::parse(
            "[Network]\nhttp_listener_port=9100\n\
             [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
             [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
             [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
             [Map]\nGenerateMaptiles=false\n",
        )
        .unwrap();
        let regions = Config::parse(
            "[Ferroan Test]\nRegionUUID=00000000-0000-0000-0000-000000000074\n\
             Location=1000,1001\nInternalAddress=127.0.0.1\nInternalPort=9100\n\
             ExternalHostName=127.0.0.1\nMaxPrims=22\n",
        )
        .unwrap();
        let config = RegionConfig::from_configs(&server, &regions).unwrap();
        install_region_values(&frame, &config, None, None).await;

        let first = harness.admit(false, false).await;
        let agent = first.agent_id;
        let socket = open(&harness, first).await;
        wait_packet(&socket, RegionHandshake::ID).await;
        movement(&socket, first, 2).await;
        wait_arrival(&socket).await;
        scene_until(&frame, |f| f.presence(agent).unwrap(), Option::is_some).await;

        let (idle, raw) = next_sim_stats(&socket).await;
        assert_eq!(raw[0] & PacketFlags::RELIABLE, 0);
        assert_eq!(raw[0] & PacketFlags::ZEROCODED, 0);
        assert_eq!(idle.region.region_x, 1000);
        assert_eq!(idle.region.region_y, 1001);
        assert_eq!(idle.region.object_capacity, 22);
        // The report's region flags are the estate module's word
        // (`SimStatsReporter.cs` 260–266, 408), computed here from no stored
        // row and no estate: the pin's fresh defaults, the four bits the
        // oracle records for its fresh pair. The parcel element's D108 word
        // (0x14108026 on a fresh region) is not what this packet carries.
        assert_eq!(idle.region.region_flags, 0x1400_0006);
        // `StatsID.Agents` 13 and `ChildAgents` 14.
        assert_eq!(sim_stat(&idle, 13), 1.0, "root agents");
        assert_eq!(sim_stat(&idle, 14), 0.0, "child agents");
        assert_eq!(sim_stat(&idle, STATS_ID_ACTIVE_SCRIPTS), 0.0);
        assert_eq!(sim_stat(&idle, STATS_ID_SCRIPT_MS), 0.0);
        assert_eq!(sim_stat(&idle, STATS_ID_SCRIPT_EPS), 0.0);
        assert!(sim_stat(&idle, 1) > 0.0, "sim fps");

        // `ScriptEps` is `Math.Round(events * updateTimeFactor)`: one event in
        // a three-second interval rounds to 0, two round to 1.
        let lsl = include_bytes!("../../../fixtures/script-default/lsl.txt");
        let routing = ferroan_scene::RezRouting {
            object: 0,
            flags: 0,
            layout: ferroan_scene::EngineLayout::new("InWorldz.Phlox"),
        };
        for id in [1, 2] {
            let said = frame
                .rez_script(id, lsl, true, routing.clone())
                .unwrap()
                .wait()
                .await
                .unwrap()
                .unwrap();
            assert_eq!(said.message, b"Script running");
        }
        // Both rezzes follow the idle report at once, so the next interval
        // holds both events.
        let (running, _) = next_sim_stats(&socket).await;
        assert_eq!(sim_stat(&running, STATS_ID_ACTIVE_SCRIPTS), 2.0);
        assert!(sim_stat(&running, STATS_ID_SCRIPT_MS) > 0.0);
        assert!(sim_stat(&running, STATS_ID_SCRIPT_EPS) > 0.0);

        for id in [1, 2] {
            assert!(frame.derez_script(id).unwrap().wait().await.unwrap());
        }
        let (idle_again, _) = next_sim_stats(&socket).await;
        assert_eq!(sim_stat(&idle_again, STATS_ID_ACTIVE_SCRIPTS), 0.0);
        assert_eq!(sim_stat(&idle_again, STATS_ID_SCRIPT_MS), 0.0);
        assert_eq!(sim_stat(&idle_again, STATS_ID_SCRIPT_EPS), 0.0);
        harness.finish().await.unwrap();
    }

    /// The rows an arriving agent wears are the ones the avatar service
    /// answered: `serve_agent` fetches them, posts them between the attach and
    /// the arrival `serve_login` raises, and the presence that arrival builds
    /// holds them. The post is the only production-wired behaviour of the
    /// hand-off and `serve_agent`'s file carries no test module, so this walks
    /// the shipped circuit path instead of calling the frame's door directly.
    #[tokio::test]
    async fn an_arriving_agent_wears_the_rows_the_avatar_service_stored() {
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let mut harness = Harness::with_avatar_service(
            Some(Arc::clone(&frame)),
            concat!(
                "<ServerResponse><result type=\"List\"><AvatarType>1</AvatarType>",
                "<_ap_4>11111111-1111-1111-1111-111111111111,22222222-2222-2222-2222-222222222222</_ap_4>",
                "<_ap_6>33333333-3333-3333-3333-333333333333</_ap_6>",
                "</result></ServerResponse>"
            ),
        )
        .await;

        let first = harness.admit(false, false).await;
        let agent = first.agent_id;
        let socket = open(&harness, first).await;
        wait_packet(&socket, RegionHandshake::ID).await;
        movement(&socket, first, 2).await;
        wait_arrival(&socket).await;
        scene_until(&frame, |f| f.presence(agent).unwrap(), Option::is_some).await;

        let row = |point: i32, item: &str| ferroan_scene::attachments::StoredAttachment {
            point,
            item: Some(Uuid::parse_str(item).unwrap()),
        };
        assert_eq!(
            frame
                .stored_attachment_rows(agent)
                .unwrap()
                .wait()
                .await
                .unwrap(),
            vec![
                row(4, "11111111-1111-1111-1111-111111111111"),
                row(4, "22222222-2222-2222-2222-222222222222"),
                row(6, "33333333-3333-3333-3333-333333333333"),
            ],
            "the presence the arrival built wears every stored row the service \
             answered, in the reply's order"
        );
        harness.finish().await.unwrap();
    }

    /// The arrival walk end to end (Q571e1): the arrival the circuit raises
    /// starts one walk for the avatar, the walk fetches every stored row in one
    /// `GETMULTIPLEITEMS` call, rezzes the two items the inventory answers for
    /// this avatar — two of them on one point — and lifts the row it answers
    /// with nothing and the row it answers for another owner. `wait_arrival`
    /// below sees the arrival's own packet, and the one fetch below carries the
    /// four rows the avatar service had installed at that arrival, in the rows'
    /// own order, so what the walk read is the appearance the arrival wrote.
    ///
    /// Expectation source: the C# at Pin10 — `AttachmentsModule.RezAttachments`'s
    /// fetch and loop, 495–542 (the fetch at 495, the null slot's removal at 505,
    /// the wrong owner's at 511 and the internal at 534) and
    /// `XInventoryInConnector.HandleGetMultipleItems` 622–659 (the `item_<n>`
    /// slots and the literal `NULL` at 652).
    #[tokio::test]
    async fn an_arrival_walk_rezzes_what_the_inventory_answers_and_lifts_the_rest() {
        let lines = CapturedLines::default();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(lines.clone())
            .with_max_level(tracing_subscriber::filter::LevelFilter::DEBUG)
            .finish();
        // This thread's default, set before the region starts: the walk is a
        // task of its own and the current-thread runtime polls it here, so what
        // it logged is a failure's evidence and not a guess at it.
        let _guard = ferroan_testkit::log_capture::set_default(subscriber);
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let calls: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let rows = format!(
            concat!(
                "<ServerResponse><result type=\"List\"><AvatarType>1</AvatarType>",
                "<_ap_4>{held},{missing},{second}</_ap_4>",
                "<_ap_6>{foreign}</_ap_6>",
                "</result></ServerResponse>"
            ),
            held = Harness::WALK_HELD,
            missing = Harness::WALK_MISSING,
            second = Harness::WALK_SECOND,
            foreign = Harness::WALK_FOREIGN,
        );
        let mut harness =
            Harness::with_inventory_service(Some(Arc::clone(&frame)), rows, Arc::clone(&calls))
                .await;

        let first = harness.admit(false, false).await;
        let agent = first.agent_id;
        let socket = open(&harness, first).await;
        wait_packet(&socket, RegionHandshake::ID).await;
        movement(&socket, first, 2).await;
        wait_arrival(&socket).await;
        scene_until(&frame, |f| f.presence(agent).unwrap(), Option::is_some).await;

        // The worker's queue, taken before the walk can post to it. The harness
        // runs no rez worker, so a posted request stays here unread.
        let mut inbox = frame
            .inventory_rez_inbox()
            .expect("the harness takes the rez queue once");
        let rezzed = match tokio::time::timeout(Duration::from_secs(20), async {
            let held = inbox.recv().await.expect("the queue stayed open");
            let second = inbox.recv().await.expect("the queue stayed open");
            (held, second)
        })
        .await
        {
            Ok(pair) => pair,
            Err(_) => panic!(
                "the arrival walk rezzed neither of the two items the inventory \
                 answered for this avatar; what the walk logged:\n{}\nand what \
                 the inventory stub received:\n{:?}",
                captured_about(&lines, &["attachment", "ATTACHMENTS"]),
                calls.lock().unwrap_or_else(|poison| poison.into_inner()),
            ),
        };
        let posted: Vec<(
            Uuid,
            Option<ferroan_scene::inventory_rez::AttachmentRez>,
            Uuid,
        )> = [rezzed.0, rezzed.1]
            .into_iter()
            .map(|request| (request.item_id, request.attachment, request.group))
            .collect();
        assert_eq!(
            posted,
            vec![
                (
                    Uuid::parse_str(Harness::WALK_HELD).unwrap(),
                    Some(ferroan_scene::inventory_rez::AttachmentRez {
                        point: 4,
                        append: true
                    }),
                    Uuid::nil()
                ),
                (
                    Uuid::parse_str(Harness::WALK_SECOND).unwrap(),
                    Some(ferroan_scene::inventory_rez::AttachmentRez {
                        point: 4,
                        append: true
                    }),
                    Uuid::nil()
                ),
            ],
            "534's two rezzes, in the rows' own order and both on the head point \
             with `append` true; the group is nil because 1289–1298's \
             `ActiveGroupId` has no counterpart here"
        );

        // The loop ran to its end: the two rows the inventory refused are gone
        // and the two it answered for stay, because the seat is the worker's
        // and the harness runs none.
        let row = |point: i32, item: &str| ferroan_scene::attachments::StoredAttachment {
            point,
            item: Some(Uuid::parse_str(item).unwrap()),
        };
        let left = scene_until(
            &frame,
            |f| f.stored_attachment_rows(agent).unwrap(),
            |worn| worn.len() == 2,
        )
        .await;
        assert_eq!(
            left,
            vec![row(4, Harness::WALK_HELD), row(4, Harness::WALK_SECOND)],
            "505 lifted the row the inventory answered with nothing and 511 the \
             one it answered for another avatar"
        );
        assert!(
            inbox.try_recv().is_err(),
            "the walk posted nothing past the two: a lifted row is not rezzed"
        );

        // The guard lives in a block of its own. `drop(recorded)` used to end
        // the hold, but clippy's `await_holding_lock` reads the harness's
        // shutdown below as still inside it, and a test that will not compile
        // under `-D warnings` proves nothing about the walk.
        {
            let recorded = calls.lock().unwrap_or_else(|poison| poison.into_inner());
            assert_eq!(
                recorded.len(),
                1,
                "one fetch for every row, as 490's comment says, and not one per row"
            );
            let fields = ferroan_http::parse_query_string(&recorded[0]).unwrap();
            let text = |key: &str| match fields.get(key) {
                Some(Field::Str(value)) | Some(Field::Uuid(value)) => value.clone(),
                _ => String::new(),
            };
            assert_eq!(text("METHOD"), "GETMULTIPLEITEMS");
            assert_eq!(text("PRINCIPAL"), agent.to_string());
            assert_eq!(
                text("ITEMS"),
                format!(
                    "{},{},{},{}",
                    Harness::WALK_HELD,
                    Harness::WALK_MISSING,
                    Harness::WALK_SECOND,
                    Harness::WALK_FOREIGN
                ),
                "the ids in the appearance's own rows order, the two on the head \
                 point first"
            );
            assert_eq!(text("COUNT"), "4", "the request counts what it asked for");
        }
        harness.finish().await.unwrap();
    }

    /// The departure's end of a walk still in flight (Q571e1): an avatar whose
    /// arrival walk is parked at the inventory fetch logs out, and once the
    /// fetch is released nothing the walk would have posted reaches the frame —
    /// neither a rez for either of the two items the inventory answers for this
    /// avatar, nor an appearance lift for either it answers with nothing or for
    /// another owner.
    ///
    /// This drives the production wiring and not the book's own method. The
    /// three tests beside `AttachmentWalks` call `end` directly; this one leaves
    /// the avatar's walk running, logs the avatar out through the circuit, and
    /// only then answers the fetch, so a region whose departure never called
    /// `attachment_walks.end` posts both rezzes and logs both lifts here and is
    /// red. The premise is witnessed and not assumed: the stub records the body
    /// before it parks, so the walk is at the fetch when the logout is sent, and
    /// the presence's going is the departure's own completion — `end` runs
    /// before it, so a walk still held would be held by nothing.
    ///
    /// Expectation source: the C# at Pin10 has no departure to interleave with —
    /// `AttachmentsModule.RezAttachments` 495–542 runs to completion on the
    /// scene's thread inside the movement that raised it — so the order this test
    /// witnesses is Ferroan's own, drawn where D39 puts the thread boundary.
    #[tokio::test]
    async fn a_logout_ends_a_walk_the_inventory_has_not_answered() {
        let lines = CapturedLines::default();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(lines.clone())
            .with_max_level(tracing_subscriber::filter::LevelFilter::DEBUG)
            .finish();
        // This thread's default, set before the region starts: the walk is a task
        // of its own and the current-thread runtime polls it here, so the lifts
        // below are the region's own lines and not an inference from their
        // absence.
        let _guard = ferroan_testkit::log_capture::set_default(subscriber);
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let calls: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let gate = Arc::new(tokio::sync::Semaphore::new(0));
        let rows = format!(
            concat!(
                "<ServerResponse><result type=\"List\"><AvatarType>1</AvatarType>",
                "<_ap_4>{held},{missing},{second}</_ap_4>",
                "<_ap_6>{foreign}</_ap_6>",
                "</result></ServerResponse>"
            ),
            held = Harness::WALK_HELD,
            missing = Harness::WALK_MISSING,
            second = Harness::WALK_SECOND,
            foreign = Harness::WALK_FOREIGN,
        );
        let mut harness = Harness::with_inventory_service_gated(
            Some(Arc::clone(&frame)),
            rows,
            Arc::clone(&calls),
            Some(Arc::clone(&gate)),
        )
        .await;

        let first = harness.admit(false, false).await;
        let agent = first.agent_id;
        let socket = open(&harness, first).await;
        wait_packet(&socket, RegionHandshake::ID).await;
        movement(&socket, first, 2).await;
        wait_arrival(&socket).await;
        scene_until(&frame, |f| f.presence(agent).unwrap(), Option::is_some).await;

        // The worker's queue, taken before the walk can post to it. The harness
        // runs no rez worker, so a posted request stays here unread.
        let mut inbox = frame
            .inventory_rez_inbox()
            .expect("the harness takes the rez queue once");

        // The walk is at the fetch and parked there: the stub holds the body and
        // the answer, so no row of 499's loop has run for any of the four.
        let asked = tokio::time::timeout(Duration::from_secs(20), async {
            loop {
                // The guard lives in a block of its own, as the arrival walk's
                // own read of the same list does further up: clippy's
                // `await_holding_lock` reads the sleep below as still inside a
                // hold the explicit `drop` ended, and a test that will not
                // compile under `-D warnings` proves nothing about the
                // departure.
                let first = {
                    let recorded = calls.lock().unwrap_or_else(|poison| poison.into_inner());
                    recorded.first().cloned()
                };
                if let Some(body) = first {
                    break body;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("the arrival walk reached the inventory fetch within 20 s");
        assert!(
            asked.contains(Harness::WALK_FOREIGN),
            "the fetch the walk parked at carries all four rows: {asked}"
        );

        let mut logout = LogoutRequest::default();
        logout.agent_data.agent_id = agent;
        logout.agent_data.session_id = first.session_id;
        send(&socket, &logout, 3).await;
        wait_packet(&socket, LogoutReply::ID).await;
        scene_until(&frame, |f| f.presence(agent).unwrap(), Option::is_none).await;

        // Now the answer lands. A walk the departure did not end would post both
        // rezzes and log both lifts from here, and the five seconds below are
        // long against a region task that has the answer in hand.
        gate.add_permits(1);
        let posted = tokio::time::timeout(Duration::from_secs(5), inbox.recv()).await;
        assert!(
            posted.is_err(),
            "a walk that outlived its avatar posted a rez to a frame that no \
             longer holds the agent; what the walk logged:\n{}\nand what the \
             inventory stub received:\n{:?}",
            captured_about(&lines, &["attachment", "ATTACHMENTS"]),
            calls.lock().unwrap_or_else(|poison| poison.into_inner()),
        );
        let lifts = captured_about(&lines, &["[ATTACHMENTS MODULE]"]);
        assert!(
            !lifts.contains(&agent.to_string()),
            "nor an appearance lift for an avatar the frame no longer holds: {lifts}"
        );
        harness.finish().await.unwrap();
    }

    /// One `RezObjectRequest` off the worker's queue, bounded at twenty seconds
    /// as the walk's own test bounds its pair, and naming the attachments log on
    /// a timeout so a red reads as a refusal and not as a hang.
    async fn next_rez(
        inbox: &mut tokio::sync::mpsc::Receiver<ferroan_scene::inventory_rez::RezObjectRequest>,
        lines: &CapturedLines,
    ) -> ferroan_scene::inventory_rez::RezObjectRequest {
        match tokio::time::timeout(Duration::from_secs(20), inbox.recv()).await {
            Ok(Some(request)) => request,
            Ok(None) => panic!("the rez queue closed under the test"),
            Err(_) => panic!(
                "no rez reached the queue; what the wear handlers logged:\n{}",
                captured_about(lines, &["ATTACHMENTS", "attachment"]),
            ),
        }
    }

    /// The viewer's two wear packets across the thread boundary D39 draws
    /// (Q571e1). The client's tests stop at the `SceneCall` the circuit posts and
    /// the scene's at the frame's answer, so this is the one place the whole
    /// crossing is read: a 395 and a 396 out over the admitted agent's own UDP
    /// socket, through the circuit's arms, through the region's two posts, into
    /// the frame's gates and back out of the rez worker's queue as the
    /// `RezObjectRequest` 1303 builds.
    ///
    /// The batch carries three pairs and the middle one is the item the arrival
    /// already wears, so the queue reads two and not three: 813's loop drops a
    /// refused pair and the region's post skips the `None` at its index. The two
    /// that land are in the packet's own order, which is the assertion with
    /// weight — 815's save is armed behind the loop, so a post that sorted,
    /// deduplicated or reversed the pairs would arm a save the pin does not arm.
    ///
    /// Expectation source: the C# at Pin10 —
    /// `LLClientView.HandlerRezSingleAttachmentFromInv` 9382–9387 and
    /// `HandleRezMultipleAttachmentsFromInv` 9389–9400 with its loop at
    /// 9396–9397; `AttachmentsModule.Client_OnRezSingleAttachmentFromInv`
    /// 1429–1443 and `Client_OnRezMultipleAttachmentsFromInv` 1445–1452;
    /// `RezSingleAttachmentFromInventory` 763–800 with the append split at
    /// 796–797 and the internal's `RezObject` at 1303; and
    /// `RezMultipleAttachmentsFromInventory` 802–816 with its loop at 813 and
    /// its one save at 815.
    #[tokio::test]
    async fn a_viewer_wear_packet_reaches_the_rez_queue_with_the_item_and_the_point() {
        let lines = CapturedLines::default();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(lines.clone())
            .with_max_level(tracing_subscriber::filter::LevelFilter::DEBUG)
            .finish();
        // This thread's default, set before the region starts: the walk and the
        // two posts are tasks of their own and the current-thread runtime polls
        // them here, so what they logged is a failure's evidence and not a guess.
        let _guard = ferroan_testkit::log_capture::set_default(subscriber);
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let calls: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        // The walk's own four rows, so the avatar arrives wearing one the batch
        // below asks for a second time and 777–794 has something to refuse.
        let rows = format!(
            concat!(
                "<ServerResponse><result type=\"List\"><AvatarType>1</AvatarType>",
                "<_ap_4>{held},{missing},{second}</_ap_4>",
                "<_ap_6>{foreign}</_ap_6>",
                "</result></ServerResponse>"
            ),
            held = Harness::WALK_HELD,
            missing = Harness::WALK_MISSING,
            second = Harness::WALK_SECOND,
            foreign = Harness::WALK_FOREIGN,
        );
        let mut harness =
            Harness::with_inventory_service(Some(Arc::clone(&frame)), rows, Arc::clone(&calls))
                .await;

        let first = harness.admit(false, false).await;
        let agent = first.agent_id;
        let socket = open(&harness, first).await;
        wait_packet(&socket, RegionHandshake::ID).await;
        movement(&socket, first, 2).await;
        wait_arrival(&socket).await;
        scene_until(&frame, |f| f.presence(agent).unwrap(), Option::is_some).await;

        // The worker's queue, taken before the walk can post to it. The harness
        // runs no rez worker, so a posted request stays here unread.
        let mut inbox = frame
            .inventory_rez_inbox()
            .expect("the harness takes the rez queue once");
        // The walk's two, read and put past: what follows is the packets', and a
        // rez of the walk's left here would read as one of theirs. Neither is
        // one of the four the batch asks for, so nothing below depends on the
        // walk having finished its two lifts.
        for expected in [Harness::WALK_HELD, Harness::WALK_SECOND] {
            let request = next_rez(&mut inbox, &lines).await;
            assert_eq!(
                request.item_id,
                Uuid::parse_str(expected).unwrap(),
                "the arrival walk's own rez, drained before the packets'"
            );
        }

        // 395, point 5 with the append bit on. The bit travels raw: 796–797
        // splits it on the frame's side of D39 and not on the circuit's.
        let single = Uuid::parse_str("77777777-7777-4777-8777-777777777777").unwrap();
        let mut one = ferroan_protocol::msgs::RezSingleAttachmentFromInv::default();
        one.agent_data.agent_id = agent;
        one.agent_data.session_id = first.session_id;
        one.object_data.item_id = single;
        one.object_data.attachment_pt = 0x85;
        send(&socket, &one, 3).await;

        let request = next_rez(&mut inbox, &lines).await;
        assert_eq!(request.agent, agent, "the wearer is the packet's own agent");
        assert_eq!(request.item_id, single, "1303's item is the packet's own");
        assert_eq!(
            request.attachment,
            Some(ferroan_scene::inventory_rez::AttachmentRez {
                point: 5,
                append: true,
            }),
            "796–797's split: the masked point and the bit it left behind"
        );
        assert_eq!(
            request.group,
            Uuid::nil(),
            "1289–1298 has no counterpart here"
        );
        assert!(
            inbox.try_recv().is_err(),
            "9385 invokes the event once and drops it, so one request and not two"
        );

        // 396, three pairs: a fresh item, the one already worn, and a second
        // fresh item on the head point with its append bit.
        let block = |item: Uuid, point: u8| {
            ferroan_protocol::msgs::rez_multiple_attachments_from_inv::ObjectData {
                item_id: item,
                attachment_pt: point,
                ..Default::default()
            }
        };
        let first_pair = Uuid::parse_str("88888888-8888-4888-8888-888888888888").unwrap();
        let last_pair = Uuid::parse_str("99999999-9999-4999-8999-999999999999").unwrap();
        let worn = Uuid::parse_str(Harness::WALK_HELD).unwrap();
        let mut many = ferroan_protocol::msgs::RezMultipleAttachmentsFromInv::default();
        many.agent_data.agent_id = agent;
        many.agent_data.session_id = first.session_id;
        many.object_data = vec![block(first_pair, 5), block(worn, 4), block(last_pair, 0x86)];
        send(&socket, &many, 4).await;

        let posted: Vec<(Uuid, Option<ferroan_scene::inventory_rez::AttachmentRez>)> = [
            next_rez(&mut inbox, &lines).await,
            next_rez(&mut inbox, &lines).await,
        ]
        .into_iter()
        .map(|request| {
            assert_eq!(request.agent, agent, "the wearer is the packet's own agent");
            assert_eq!(request.group, Uuid::nil(), "1303's group is nil here");
            (request.item_id, request.attachment)
        })
        .collect();
        assert_eq!(
            posted,
            vec![
                (
                    first_pair,
                    Some(ferroan_scene::inventory_rez::AttachmentRez {
                        point: 5,
                        append: false,
                    })
                ),
                (
                    last_pair,
                    Some(ferroan_scene::inventory_rez::AttachmentRez {
                        point: 6,
                        append: true,
                    })
                ),
            ],
            "813's loop in the packet's own order, the already-worn pair dropped \
             at 777–794, and the bit read per pair rather than per batch: the \
             first carries none and the second carries 0x80 into 796–797's \
             split; 815's save sits behind the loop, which is why the order is \
             the assertion and not a detail of it"
        );
        assert!(
            inbox.try_recv().is_err(),
            "9399 invokes once for the whole list, so three pairs post at most twice"
        );
        harness.finish().await.unwrap();
    }

    #[tokio::test]
    async fn a_logout_removes_the_scene_presence_and_a_new_login_starts_fresh() {
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let mut harness = Harness::with_scene(
            false,
            false,
            false,
            None,
            Duration::from_secs(120),
            Some(Arc::clone(&frame)),
            GodAccount::plain(),
        )
        .await;
        let first = harness.admit(false, false).await;
        let agent = first.agent_id;
        let socket = open(&harness, first).await;
        wait_packet(&socket, RegionHandshake::ID).await;
        movement(&socket, first, 2).await;
        wait_arrival(&socket).await;
        let login = scene_until(&frame, |f| f.presence(agent).unwrap(), Option::is_some)
            .await
            .unwrap();
        // A high sequence on the first circuit, a walk, and always-run.
        walk(&socket, first, 50).await;
        let mut run = SetAlwaysRun::default();
        run.agent_data.agent_id = agent;
        run.agent_data.session_id = first.session_id;
        run.agent_data.always_run = true;
        send(&socket, &run, 51).await;
        let walking = scene_until(
            &frame,
            |f| f.motion(agent).unwrap(),
            |motion| motion.is_some_and(|motion| motion.always_run),
        )
        .await
        .unwrap();
        assert_eq!(walking.control_flags, 1);
        assert!(walking.target_velocity[0] > 0.0);
        let mut logout = LogoutRequest::default();
        logout.agent_data.agent_id = agent;
        logout.agent_data.session_id = first.session_id;
        send(&socket, &logout, 52).await;
        wait_packet(&socket, LogoutReply::ID).await;
        // The serve ended: no ghost for chat, terse updates or a re-login.
        scene_until(&frame, |f| f.presence(agent).unwrap(), Option::is_none).await;
        assert!(
            frame
                .chat_positions(&[agent])
                .unwrap()
                .wait()
                .await
                .unwrap()
                .is_empty()
        );

        let second = harness.admit(true, false).await;
        let socket = open(&harness, second).await;
        wait_packet(&socket, RegionHandshake::ID).await;
        movement(&socket, second, 2).await;
        wait_arrival(&socket).await;
        let fresh = scene_until(&frame, |f| f.presence(agent).unwrap(), Option::is_some)
            .await
            .unwrap();
        // The login pose again, not where the first circuit walked to. Z may
        // already be on the ground after a tick.
        assert_eq!(fresh.position[..2], login.position[..2]);
        assert_eq!(fresh.control_flags, 0);
        assert_eq!(fresh.draw_distance, 255.0);
        let rested = frame.motion(agent).unwrap().wait().await.unwrap().unwrap();
        assert!(!rested.always_run);
        assert_eq!(rested.target_velocity, [0.0, 0.0, 0.0]);
        // A new client view: sequence 3 is newer than nothing, not older than 50.
        walk(&socket, second, 3).await;
        let walking = scene_until(
            &frame,
            |f| f.motion(agent).unwrap(),
            |motion| motion.is_some_and(|motion| motion.control_flags == 1),
        )
        .await
        .unwrap();
        assert!(walking.target_velocity[0] > 0.0);
        harness.finish().await.unwrap();
        assert!(
            frame
                .presence(agent)
                .unwrap()
                .wait()
                .await
                .unwrap()
                .is_none()
        );
    }

    /// The attach path wires the GodController's initial viewer-god flag end
    /// to end: `serve_agent` fetches the account level for the grid-god
    /// candidate — the fixture agent is the estate owner here, as C# fetches
    /// the account for every presence (`ScenePresence.cs` 1208–1218) and
    /// applies the level to every agent (`GodController.cs` 138) —
    /// `viewer_ui_god` fills the flag, and the frame's link carries it for
    /// the hide checks. A replacement attach for the same agent then reads
    /// the cached level: the account service saw one fetch.
    #[tokio::test]
    async fn the_attach_path_fetches_and_caches_the_viewer_god_level() {
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let mut harness = Harness::with_god_account(Some(Arc::clone(&frame))).await;
        let first = harness.admit(false, false).await;
        let agent = first.agent_id;
        let old = open(&harness, first).await;
        wait_packet(&old, RegionHandshake::ID).await;
        movement(&old, first, 2).await;
        wait_arrival(&old).await;
        assert_eq!(
            scene_until(&frame, |f| f.viewer_god(agent).unwrap(), Option::is_some).await,
            Some(true),
            "a grid-god estate owner keeps the viewer-god flag on the link"
        );
        assert_eq!(
            harness
                .account_hits
                .load(std::sync::atomic::Ordering::Acquire),
            1,
            "the first attach fetched the account level once"
        );
        // The replacement re-runs the same attach steps for the same agent.
        let second = harness.admit(true, false).await;
        wait_packet(&old, DisableSimulator::ID).await;
        let socket = open(&harness, second).await;
        wait_packet(&socket, RegionHandshake::ID).await;
        movement(&socket, second, 2).await;
        wait_arrival(&socket).await;
        assert_eq!(
            scene_until(&frame, |f| f.viewer_god(agent).unwrap(), Option::is_some).await,
            Some(true)
        );
        assert_eq!(
            harness
                .account_hits
                .load(std::sync::atomic::Ordering::Acquire),
            1,
            "the second attach read the cached level"
        );
        harness.finish().await.unwrap();
    }

    /// Q654 end to end over the region harness: a viewer logs into a region
    /// whose `[Dwell]` module is on, whose handle is installed and whose
    /// parcel covers the region at dwell 90, then asks local id 1 over UDP.
    /// The `ParcelDwellReply` that reaches the wire carries the recipient's
    /// own agent id, the echoed local id, the parcel's fake id — the installed
    /// handle packed with the full cover's last cell — and the stored dwell,
    /// the whole datagram-to-wire path `DwellModule.cs` 92-106 reaches through
    /// `LLClientView.SendParcelDwellReply` (4437-4450). The fixture replay in
    /// the frame test proves the fields against the pin; this proves the
    /// region's own wiring posts them.
    #[tokio::test]
    async fn a_dwell_request_answers_the_seated_viewer_over_the_wire() {
        use ferroan_protocol::Msg;
        use ferroan_protocol::msgs::ParcelDwellReply;
        let owner = Uuid::from_u128(7);
        let handle = 281_474_976_776_192_u64;
        let frame = Arc::new(
            TerrainFrame::start_region(
                None,
                Some(ferroan_scene::parcels::test_parcel_dwell(owner, 90.0)),
            )
            .unwrap(),
        );
        frame.set_dwell_module(true).unwrap().wait().await.unwrap();
        frame
            .set_region_handle(handle)
            .unwrap()
            .wait()
            .await
            .unwrap();
        let mut harness = Harness::with_god_account(Some(frame)).await;
        let expect = harness.admit(false, false).await;
        let socket = open(&harness, expect).await;
        wait_packet(&socket, RegionHandshake::ID).await;
        movement(&socket, expect, 2).await;
        wait_arrival(&socket).await;

        let mut request = ferroan_protocol::msgs::ParcelDwellRequest::default();
        request.agent_data.agent_id = expect.agent_id;
        request.agent_data.session_id = expect.session_id;
        request.data.local_id = 1;
        send(&socket, &request, 3).await;

        // The arrival's own packets may still be in flight; collect until the
        // reply shows up.
        let reply = tokio::time::timeout(Duration::from_secs(30), async {
            let mut bytes = [0; 4096];
            loop {
                let len = socket.recv(&mut bytes).await.unwrap();
                let packet = parse_packet(&bytes[..len]).unwrap();
                if packet.id == ParcelDwellReply::ID {
                    return packet.decode::<ParcelDwellReply>().unwrap();
                }
            }
        })
        .await
        .expect("the dwell reply arrives");
        assert_eq!(reply.agent_data.agent_id, expect.agent_id);
        assert_eq!(reply.data.local_id, 1);
        assert_eq!(reply.data.dwell, 90.0);
        // The pin's own value, not the production packer restated: the
        // `dwell-sent` case records the same full cover at dwell 90 and its
        // `parcelId` is `00000100-0000-0100-fc00-0000fc000000`
        // (`fixtures/dwell/observations.json`, and `reply.txt`'s
        // `parcel_id` line) — an expectation built from `build_fake_parcel_id`
        // would pass even if the walk or the packing were wrong.
        assert_eq!(
            reply.data.parcel_id.to_string(),
            "00000100-0000-0100-fc00-0000fc000000",
            "the pin's dwell-sent parcel id: the full cover's last cell with the installed handle"
        );
        harness.finish().await.unwrap();
    }

    /// The arrival's overlay reaches the viewer's wire (Q647, the third
    /// self-review). `serve_agent` posts the frame's `arrival_overlay` door,
    /// waits for the answer and hands the chunks to the circuit, which writes
    /// one `ParcelOverlay` datagram per chunk; the frame's own test reads the
    /// door, this reads the region. A `SoundLocal` edit stored on the frame
    /// before the login shows as the 0x20 bit in every one of the region's
    /// 4096 cell bytes — the fixture parcel covers the whole 256 m map — and an
    /// arrival with no edit carries none, so a region that sent the load-time
    /// copy, or none of the chunks, or them out of order, cannot pass both
    /// halves.
    ///
    /// The edit's place before the login is measured, not assumed: the region
    /// stages an arrival's chunks when the presence is created, so a chunk
    /// posted after it is not in what the movement sends. It is not lost — the
    /// edit's own `needOverlay` re-send (`LandObject.cs` 713-717) carries the
    /// whole overlay to the attached presence — but a test that edited after
    /// the login would be reading that re-send and not the arrival.
    #[tokio::test]
    async fn the_arrival_sends_the_edited_overlay_bit_over_the_wire() {
        let owner = Uuid::from_u128(7);
        for edited in [false, true] {
            let frame = Arc::new(
                TerrainFrame::start_region(
                    None,
                    Some(ferroan_scene::parcels::test_parcel_cover(owner, 0)),
                )
                .unwrap(),
            );
            if edited {
                // The viewer echoes its cached copy for every field the edit
                // does not change (LLClientView.cs 10908-10930); only the
                // flags carry the bit. The parcel's owner passes every gate.
                let local_id = frame.parcels().unwrap().by_local_id(1).unwrap().local_id;
                let current = frame
                    .parcels()
                    .unwrap()
                    .by_local_id(local_id)
                    .cloned()
                    .unwrap();
                let sound = ferroan_scene::parcels::edit::flags::SOUND_LOCAL;
                let args = ferroan_scene::parcels::edit::LandUpdateArgs {
                    name: current.name.clone(),
                    desc: current.description.clone(),
                    parcel_flags: current.flags ^ sound,
                    sale_price: current.sale_price,
                    auth_buyer: current.auth_buyer,
                    group: current.group,
                    category: current.category as u8,
                    user_location: current.location,
                    user_look_at: current.look_at,
                    landing_type: current.landing_type,
                    music_url: current.music_url.to_string(),
                    media_url: current.media_url.clone(),
                    media_id: current.media_id,
                    media_auto_scale: current.media_auto_scale,
                    pass_price: current.pass_price,
                    pass_hours: current.pass_hours,
                    snapshot: current.snapshot,
                    without_media_details: true,
                    ..Default::default()
                };
                frame
                    .parcel_properties_update(owner, local_id, args)
                    .unwrap();
            }
            let mut harness = Harness::with_god_account(Some(Arc::clone(&frame))).await;
            let expect = harness.admit(false, false).await;
            let socket = open(&harness, expect).await;
            wait_packet(&socket, RegionHandshake::ID).await;
            movement(&socket, expect, 2).await;
            let chunks = overlay_datagrams(&socket, 4).await;
            let context = format!("edited={edited}");
            let mut order: Vec<i32> = Vec::new();
            for (sequence, _) in &chunks {
                if !order.contains(sequence) {
                    order.push(*sequence);
                }
            }
            assert_eq!(
                order,
                vec![0, 1, 2, 3],
                "{context}: the four chunks leave in the frame's order"
            );
            for (sequence, data) in &chunks {
                assert_eq!(
                    data.len(),
                    1024,
                    "{context}: chunk {sequence} is the template's size"
                );
                let set = data.iter().filter(|byte| *byte & 0x20 != 0).count();
                if edited {
                    assert_eq!(
                        set, 1024,
                        "{context}: chunk {sequence} carries the edited bit in every cell byte"
                    );
                } else {
                    assert_eq!(
                        set, 0,
                        "{context}: chunk {sequence} carries no SoundLocal bit before the edit"
                    );
                }
            }
            harness.finish().await.unwrap();
        }
    }

    #[tokio::test]
    async fn a_replaced_login_removes_the_old_presence_before_the_new_one_posts() {
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let mut harness = Harness::with_scene(
            false,
            false,
            false,
            None,
            Duration::from_secs(120),
            Some(Arc::clone(&frame)),
            GodAccount::plain(),
        )
        .await;
        let first = harness.admit(false, false).await;
        let agent = first.agent_id;
        let old = open(&harness, first).await;
        wait_packet(&old, RegionHandshake::ID).await;
        movement(&old, first, 2).await;
        wait_arrival(&old).await;
        walk(&old, first, 50).await;
        let mut run = SetAlwaysRun::default();
        run.agent_data.agent_id = agent;
        run.agent_data.session_id = first.session_id;
        run.agent_data.always_run = true;
        send(&old, &run, 51).await;
        scene_until(
            &frame,
            |f| f.motion(agent).unwrap(),
            |motion| motion.is_some_and(|motion| motion.always_run),
        )
        .await;
        // A second login for the same agent replaces the first circuit. The
        // old serve ends through `replaced()` and removes its presence; the
        // new serve's seat then posts a fresh one.
        let second = harness.admit(true, false).await;
        wait_packet(&old, DisableSimulator::ID).await;
        let seated = scene_until(
            &frame,
            |f| f.motion(agent).unwrap(),
            |motion| motion.is_some_and(|motion| !motion.always_run),
        )
        .await
        .unwrap();
        assert_eq!(seated.target_velocity, [0.0, 0.0, 0.0]);
        let socket = open(&harness, second).await;
        wait_packet(&socket, RegionHandshake::ID).await;
        movement(&socket, second, 2).await;
        wait_arrival(&socket).await;
        walk(&socket, second, 3).await;
        scene_until(
            &frame,
            |f| f.motion(agent).unwrap(),
            |motion| motion.is_some_and(|motion| motion.control_flags == 1),
        )
        .await;
        harness.finish().await.unwrap();
        assert!(
            frame
                .presence(agent)
                .unwrap()
                .wait()
                .await
                .unwrap()
                .is_none()
        );
    }

    #[tokio::test]
    async fn a_dropped_serve_still_removes_its_presence() {
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let agent = Uuid::from_u128(77);
        frame
            .post_login(
                agent,
                ferroan_scene::Presence {
                    position: [1.0, 2.0, 3.0],
                    rotation: [0.0, 0.0, 0.0, 1.0],
                    velocity: [0.0; 3],
                    control_flags: 0,
                    draw_distance: 255.0,
                },
                Uuid::nil(),
            )
            .unwrap()
            .wait()
            .await
            .unwrap();
        // A panicking or aborted serve never reaches `finish`.
        drop(ForgetPresence::new(
            Some(Arc::clone(&frame)),
            agent,
            Uuid::nil(),
        ));
        assert!(
            frame
                .presence(agent)
                .unwrap()
                .wait()
                .await
                .unwrap()
                .is_none()
        );
        // `finish` takes the frame, so the drop after it does nothing more.
        ForgetPresence::new(Some(Arc::clone(&frame)), agent, Uuid::nil())
            .finish()
            .await;
        ForgetPresence::new(None, agent, Uuid::nil()).finish().await;
    }

    /// A replaced root's cleanup does not remove the view child that replaced it.
    #[tokio::test]
    async fn a_replaced_root_does_not_remove_the_view_child() {
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let agent = Uuid::from_u128(78);
        let root = Uuid::from_u128(1);
        let child = Uuid::from_u128(2);
        frame
            .post_login(
                agent,
                ferroan_scene::Presence {
                    position: [200.0, 128.0, 25.0],
                    rotation: [0.0, 0.0, 0.0, 1.0],
                    velocity: [0.0; 3],
                    control_flags: 0,
                    draw_distance: 255.0,
                },
                root,
            )
            .unwrap()
            .wait()
            .await
            .unwrap();
        frame
            .seat_view_child(
                agent,
                ferroan_scene::Presence {
                    position: [-56.0, 128.0, 6.916],
                    rotation: [0.0, 0.0, 0.0, 1.0],
                    velocity: [0.0; 3],
                    control_flags: 0,
                    draw_distance: 0.0,
                },
                child,
            )
            .unwrap()
            .wait()
            .await
            .unwrap();
        drop(ForgetPresence::new(Some(Arc::clone(&frame)), agent, root));
        let seat = frame.seated(agent).unwrap().wait().await.unwrap().unwrap();
        assert_eq!(seat.pose.position[0], -56.0);
        assert!(seat.child);
        assert!(!seat.actor);
        ForgetPresence::new(Some(frame), agent, child)
            .finish()
            .await;
    }

    /// The HTTP seat of a view child whose circuit is skipped must not remain
    /// for the next login to pose over.
    #[tokio::test]
    async fn a_skipped_view_child_is_removed_before_the_next_login_poses() {
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let mut harness = Harness::with_scene(
            false,
            false,
            false,
            None,
            Duration::from_secs(120),
            Some(Arc::clone(&frame)),
            GodAccount::plain(),
        )
        .await;
        let first = harness.admit(false, false).await;
        let agent = first.agent_id;
        let socket = open(&harness, first).await;
        movement(&socket, first, 2).await;
        wait_arrival(&socket).await;

        let (release_logout, hold_logout) = oneshot::channel();
        *harness.hold_next_logout.lock().unwrap() = Some(hold_logout);
        // Pause the view child after it is counted and before it checks
        // `is_current`. The root drops its agent before the lifecycle lock, so
        // the next login has to be accepted during this pause or the child is
        // still current and gets served.
        let (release_child, hold_child) = oneshot::channel();
        *harness.started.hold.lock().unwrap() = Some((2, hold_child));

        let mut child: Value = serde_json::from_str(include_str!(
            "../../../fixtures/region-login/create-agent.request.json"
        ))
        .unwrap();
        let child_session = Uuid::from_u128(80).to_string();
        child["session_id"] = json!(child_session);
        child["secure_session_id"] = json!(Uuid::from_u128(81).to_string());
        child["circuit_code"] = json!("8");
        child["caps_path"] = json!(Uuid::from_u128(82).to_string());
        child["teleport_flags"] = json!("0");
        child["child"] = json!(true);
        child["start_pos"] = json!("<-56, 128, 6.916>");
        harness
            .sessions
            .lock()
            .unwrap()
            .insert(child_session.clone());
        harness
            .users
            .lock()
            .unwrap()
            .insert(child_session, agent.to_string());
        let response = reqwest::Client::builder()
            .timeout(Duration::from_secs(3))
            .build()
            .unwrap()
            .post(format!("{}/agent/{agent}/", harness.base))
            .header("content-type", "application/json")
            .body(child.to_string())
            .send()
            .await
            .unwrap();
        assert!(response.status().is_success(), "{}", response.status());
        let value: Value = serde_json::from_str(&response.text().await.unwrap()).unwrap();
        assert_eq!(value["success"], true, "{value}");
        let seated = frame.seated(agent).unwrap().wait().await.unwrap().unwrap();
        assert_eq!(seated.pose.position[0], -56.0);
        assert!(seated.child);

        tokio::time::timeout(Duration::from_secs(2), async {
            while harness.count("logout") == 0 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        assert_eq!(harness.started.count.load(Ordering::Acquire), 1);

        let third = {
            let login = harness.submit_login(true, false);
            tokio::pin!(login);
            tokio::select! {
                _ = &mut login => panic!("the replacement login finished while the root logout was held"),
                _ = tokio::time::sleep(Duration::from_millis(200)) => {}
            }
            release_logout.send(()).unwrap();
            login.await
        };
        tokio::time::timeout(Duration::from_secs(2), async {
            while harness.started.count.load(Ordering::Acquire) < 2 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        let (release_pose, hold_pose) = oneshot::channel();
        *harness.started.hold.lock().unwrap() = Some((3, hold_pose));
        release_child.send(()).unwrap();
        tokio::time::timeout(Duration::from_secs(2), async {
            while harness.started.count.load(Ordering::Acquire) < 3 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        assert!(
            frame.seated(agent).unwrap().wait().await.unwrap().is_none(),
            "a skipped view child stayed in the frame"
        );
        release_pose.send(()).unwrap();

        let socket = open(&harness, third).await;
        movement(&socket, third, 2).await;
        wait_arrival(&socket).await;
        let arrived = scene_until(
            &frame,
            |frame| frame.presence(agent).unwrap(),
            Option::is_some,
        )
        .await
        .unwrap();
        assert_eq!(arrived.position[0], 128.0);
        assert_eq!(arrived.position[1], 128.0);
        let mut logout = LogoutRequest::default();
        logout.agent_data.agent_id = agent;
        logout.agent_data.session_id = third.session_id;
        send(&socket, &logout, 3).await;
        wait_packet(&socket, LogoutReply::ID).await;
        scene_until(
            &frame,
            |frame| frame.presence(agent).unwrap(),
            Option::is_none,
        )
        .await;
        harness.finish().await.unwrap();
    }

    #[tokio::test]
    async fn shutdown_finishes_arrival_writes_before_logout() {
        let gate = Arc::new(tokio::sync::Semaphore::new(0));
        let mut harness =
            Harness::with_arrival_control(false, false, false, Some(gate.clone())).await;
        let expect = harness.admit(false, false).await;
        let socket = open(&harness, expect).await;
        movement(&socket, expect, 2).await;
        tokio::time::timeout(Duration::from_secs(2), async {
            while harness.count("report") == 0 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        harness.state.stop_accepting();
        harness.stop.take().unwrap().send(true).unwrap();
        assert_eq!(harness.count("loggedout"), 0);
        gate.add_permits(1);
        harness.finish().await.unwrap();
        let methods: Vec<_> = harness
            .requests
            .lock()
            .unwrap()
            .iter()
            .map(|f| f["METHOD"].clone())
            .collect();
        assert_eq!(
            methods,
            ["getagent", "report", "setposition", "loggedout", "logout"]
                .map(|s| Field::Str(s.into()))
        );
    }

    #[tokio::test]
    async fn held_arrival_backend_does_not_block_udp_ping_handling() {
        let gate = Arc::new(tokio::sync::Semaphore::new(0));
        let mut harness =
            Harness::with_arrival_control(false, false, false, Some(gate.clone())).await;
        let expect = harness.admit(false, false).await;
        let socket = open(&harness, expect).await;
        movement(&socket, expect, 2).await;
        tokio::time::timeout(Duration::from_secs(2), async {
            while harness.count("report") == 0 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        let mut ping = StartPingCheck::default();
        ping.ping_id.ping_id = 73;
        send(&socket, &ping, 3).await;
        tokio::time::timeout(Duration::from_secs(2), async {
            let mut bytes = [0; 4096];
            loop {
                let len = socket.recv(&mut bytes).await.unwrap();
                let packet = parse_packet(&bytes[..len]).unwrap();
                assert_ne!(
                    packet.id,
                    AgentMovementComplete::ID,
                    "arrival must await reporting"
                );
                if packet.id == CompletePingCheck::ID {
                    assert_eq!(
                        packet
                            .decode::<CompletePingCheck>()
                            .unwrap()
                            .ping_id
                            .ping_id,
                        73
                    );
                    break;
                }
            }
        })
        .await
        .expect("UDP ping response blocked behind service report");
        assert_eq!(harness.count("setposition"), 0);
        gate.add_permits(1);
        wait_arrival(&socket).await;
        harness.finish().await.unwrap();
    }

    #[tokio::test]
    async fn logout_during_pending_arrival_finishes_writes_before_cleanup() {
        let gate = Arc::new(tokio::sync::Semaphore::new(0));
        let mut harness =
            Harness::with_arrival_control(false, false, false, Some(gate.clone())).await;
        let expect = harness.admit(false, false).await;
        let socket = open(&harness, expect).await;
        movement(&socket, expect, 2).await;
        tokio::time::timeout(Duration::from_secs(2), async {
            while harness.count("report") == 0 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        let mut logout = LogoutRequest::default();
        logout.agent_data.agent_id = expect.agent_id;
        logout.agent_data.session_id = expect.session_id;
        send(&socket, &logout, 3).await;
        tokio::time::timeout(Duration::from_secs(2), async {
            let mut bytes = [0; 4096];
            loop {
                let len = socket.recv(&mut bytes).await.unwrap();
                let packet = parse_packet(&bytes[..len]).unwrap();
                assert_ne!(packet.id, AgentMovementComplete::ID);
                if packet.id == LogoutReply::ID {
                    break;
                }
            }
        })
        .await
        .unwrap();
        assert_eq!(harness.count("loggedout"), 0);
        gate.add_permits(1);
        harness.finish().await.unwrap();
        let methods: Vec<_> = harness
            .requests
            .lock()
            .unwrap()
            .iter()
            .map(|f| f["METHOD"].clone())
            .collect();
        assert_eq!(
            methods,
            ["getagent", "report", "setposition", "loggedout", "logout"]
                .map(|s| Field::Str(s.into()))
        );
    }

    #[tokio::test]
    async fn replacement_waits_for_root_writes_and_old_generation_cannot_report_again() {
        for same_session in [false, true] {
            let gate = Arc::new(tokio::sync::Semaphore::new(0));
            let mut harness =
                Harness::with_arrival_control(false, false, false, Some(gate.clone())).await;
            let expect = harness.admit(false, false).await;
            let socket = open(&harness, expect).await;
            movement(&socket, expect, 2).await;
            tokio::time::timeout(Duration::from_secs(2), async {
                while harness.count("report") == 0 {
                    tokio::task::yield_now().await;
                }
            })
            .await
            .unwrap();
            {
                let admission = harness.admit(true, same_session);
                tokio::pin!(admission);
                assert!(
                    tokio::time::timeout(Duration::from_millis(20), &mut admission)
                        .await
                        .is_err()
                );
                assert_eq!(
                    harness.count("getagent"),
                    1,
                    "replacement verification must wait behind reporting"
                );
                gate.add_permits(1);
                admission.await;
            }
            // A late movement from the superseded circuit cannot trigger
            // another old write. Shutdown drains the accepted replacement.
            movement(&socket, expect, 3).await;
            harness.finish().await.unwrap();
            assert_eq!(harness.count("report"), 1);
            assert_eq!(harness.count("setposition"), 1);
            assert_eq!(harness.count("loggedout"), 1);
            assert_eq!(harness.count("logout"), 1 + usize::from(!same_session));
            let methods: Vec<_> = harness
                .requests
                .lock()
                .unwrap()
                .iter()
                .map(|f| f["METHOD"].clone())
                .collect();
            assert_eq!(
                &methods[..4],
                ["getagent", "report", "setposition", "getagent"].map(|s| Field::Str(s.into()))
            );
        }
    }

    #[tokio::test]
    async fn shutdown_and_inactivity_both_report_griduser_and_presence_logout() {
        for timeout in [false, true] {
            let mut harness = Harness::new(timeout, false).await;
            let expect = harness.admit(false, false).await;
            if timeout {
                let _socket = open(&harness, expect).await;
                tokio::time::timeout(Duration::from_secs(2), async {
                    while harness.count("logout") == 0 {
                        tokio::task::yield_now().await;
                    }
                })
                .await
                .unwrap();
            }
            harness.finish().await.unwrap();
            assert_eq!(harness.count("loggedout"), 1);
            assert_eq!(harness.count("logout"), 1);
        }
    }

    #[tokio::test]
    async fn replacement_cleanup_cannot_offline_the_new_generation_or_reused_session() {
        for same_session in [false, true] {
            let mut harness = Harness::new(false, false).await;
            harness.admit(false, false).await;
            harness.admit(true, same_session).await;
            assert_eq!(harness.count("loggedout"), 0);
            assert_eq!(harness.count("logout"), usize::from(!same_session));
            harness.finish().await.unwrap();
            assert_eq!(harness.count("loggedout"), 1);
            assert_eq!(harness.count("logout"), 1 + usize::from(!same_session));
        }
    }

    #[tokio::test]
    async fn griduser_failure_still_removes_presence_and_keeps_dispatcher_available() {
        let mut harness = Harness::new(false, true).await;
        let expect = harness.admit(false, false).await;
        let socket = open(&harness, expect).await;
        movement(&socket, expect, 2).await;
        wait_arrival(&socket).await;
        let mut logout = LogoutRequest::default();
        logout.agent_data.agent_id = expect.agent_id;
        logout.agent_data.session_id = expect.session_id;
        send(&socket, &logout, 3).await;
        tokio::time::timeout(Duration::from_secs(2), async {
            while harness.count("logout") == 0 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        // A failed handler did not stop admission or the dispatcher.
        harness.wait_seed_removed().await;
        assert_eq!(
            json!(harness.seed_status().await == reqwest::StatusCode::OK),
            csharp_lifecycle()["close_handlers"]["circuit"]
        );
        harness.admit(true, false).await;
        assert_eq!(harness.count("loggedout"), 1);
        assert_eq!(harness.count("logout"), 1);
        let result = harness.finish().await;
        assert_eq!(
            json!(result.is_err()),
            csharp_lifecycle()["close_handlers"]["close_threw"]
        );
        result.unwrap();
    }

    #[tokio::test]
    async fn pending_login_deadline_preserves_last_location_and_releases_caps() {
        let mut harness =
            Harness::with_settings(false, false, false, None, Duration::from_secs(120)).await;
        harness.admit(false, false).await;
        let fixture = csharp_lifecycle();
        harness
            .matches_csharp_state(&fixture["never_connected"]["before"])
            .await;
        elapse(Duration::from_secs(121)).await;
        tokio::time::timeout(Duration::from_secs(2), async {
            while harness.count("loggedout") == 0 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        {
            let requests = harness.requests.lock().unwrap();
            let logout = requests
                .iter()
                .find(|f| f["METHOD"] == Field::Str("loggedout".into()))
                .unwrap();
            assert_eq!(
                logout["RegionID"],
                Field::Str("00000000-0000-4000-8000-000000000900".into())
            );
            assert_eq!(logout["Position"], Field::Str("<1, 2, 3>".into()));
            assert_eq!(logout["LookAt"], Field::Str("<0, 1, 0>".into()));
            let methods: Vec<_> = requests.iter().map(|f| f["METHOD"].clone()).collect();
            assert_eq!(
                methods,
                [
                    "getagent",
                    "getagent",
                    "logout",
                    "getgriduserinfo",
                    "loggedout"
                ]
                .map(|s| Field::Str(s.into()))
            );
        }
        harness.wait_seed_removed().await;
        harness
            .matches_csharp_state(&fixture["never_connected"]["after"])
            .await;
        harness.admit(true, false).await;
        harness.finish().await.unwrap();
    }

    #[tokio::test]
    async fn expired_old_session_does_not_log_out_a_new_grid_login() {
        let mut harness =
            Harness::with_settings(false, false, false, None, Duration::from_secs(120)).await;
        harness.admit(false, false).await;
        harness
            .presence_missing
            .store(true, std::sync::atomic::Ordering::Relaxed);
        elapse(Duration::from_secs(121)).await;
        tokio::time::timeout(Duration::from_secs(2), async {
            while harness.count("getagent") < 2 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        harness.finish().await.unwrap();
        harness.wait_seed_removed().await;
        harness
            .matches_csharp_state(&csharp_lifecycle()["later_session"])
            .await;
        assert_eq!(harness.count("logout"), 0);
        assert_eq!(harness.count("getgriduserinfo"), 0);
        assert_eq!(harness.count("loggedout"), 0);
    }

    #[tokio::test]
    async fn zero_wait_keeps_unopened_login_beyond_client_inactivity() {
        let mut harness = Harness::with_settings(true, false, false, None, Duration::ZERO).await;
        harness.admit(false, false).await;
        elapse(Duration::from_secs(121)).await;
        assert_eq!(harness.count("getagent"), 1);
        assert_eq!(harness.count("logout"), 0);
        assert!(!harness.running.as_ref().unwrap().is_finished());
        assert_eq!(harness.seed_status().await, reqwest::StatusCode::OK);
        harness
            .matches_csharp_state(&csharp_lifecycle()["zero_wait"])
            .await;
        harness.finish().await.unwrap();
        assert_eq!(harness.count("loggedout"), 0);
    }

    #[tokio::test]
    async fn connected_and_root_logins_survive_login_deadline_like_csharp() {
        for root in [false, true] {
            let mut harness =
                Harness::with_settings(false, false, false, None, Duration::from_secs(1)).await;
            let expect = harness.admit(false, false).await;
            let socket = open(&harness, expect).await;
            let mut bytes = [0; 4096];
            tokio::time::timeout(Duration::from_secs(2), async {
                loop {
                    let len = socket.recv(&mut bytes).await.unwrap();
                    if parse_packet(&bytes[..len]).unwrap().id == RegionHandshake::ID {
                        break;
                    }
                }
            })
            .await
            .unwrap();
            if root {
                movement(&socket, expect, 2).await;
                wait_arrival(&socket).await;
            }
            elapse(Duration::from_secs(2)).await;
            harness
                .matches_csharp_state(
                    &csharp_lifecycle()[if root {
                        "root_arrived"
                    } else {
                        "connected_past_deadline"
                    }],
                )
                .await;
            assert_eq!(harness.count("logout"), 0);
            harness.finish().await.unwrap();
            if !root {
                harness
                    .matches_csharp_state(&csharp_lifecycle()["removed_before_root"])
                    .await;
            }
        }
    }

    #[tokio::test]
    async fn a_far_hop_does_not_log_presence_out() {
        let mut harness = Harness::new(false, false).await;
        let expect = harness.admit(false, false).await;
        let socket = open(&harness, expect).await;
        movement(&socket, expect, 2).await;
        wait_arrival(&socket).await;
        assert_eq!(harness.count("logout"), 0);
        assert_eq!(harness.count("loggedout"), 0);
        harness.state.close_departed(
            expect.agent_id,
            &ferroan_region::children::FarDestination {
                end: ferroan_region::simulation_client::RegionEnd {
                    server_uri: "http://127.0.0.1:9/".to_string(),
                    region_id: Uuid::from_u128(99),
                    name: "Away".to_string(),
                    loc_x: 768,
                    loc_y: 768,
                },
                size_x: 256,
                size_y: 256,
            },
        );
        harness.finish().await.unwrap();
        assert_eq!(harness.count("logout"), 0);
        assert_eq!(harness.count("loggedout"), 0);
    }

    #[tokio::test]
    async fn a_demoted_child_timeout_does_not_log_presence_out() {
        let mut harness = Harness::new(true, false).await;
        let expect = harness.admit(false, false).await;
        let socket = open(&harness, expect).await;
        movement(&socket, expect, 2).await;
        wait_arrival(&socket).await;
        harness.state.demote_child(expect.agent_id).unwrap();
        drop(socket);
        tokio::time::timeout(Duration::from_secs(2), async {
            while harness.seed_status().await != reqwest::StatusCode::NOT_FOUND {
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("the demoted child did not time out");
        assert_eq!(harness.count("logout"), 0);
        assert_eq!(harness.count("loggedout"), 0);
        harness.finish().await.unwrap();
        assert_eq!(harness.count("logout"), 0);
        assert_eq!(harness.count("loggedout"), 0);
    }

    #[tokio::test]
    async fn a_fresh_child_that_never_roots_does_not_log_presence_out() {
        let mut harness =
            Harness::with_settings(false, false, false, None, Duration::from_secs(1)).await;
        harness.admit_child().await;
        let seed = format!("{}/CAPS/{}0000/", harness.base, Uuid::from_u128(30));
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(2))
            .build()
            .unwrap();
        let before = client
            .post(&seed)
            .header("content-type", "application/llsd+xml")
            .body("<llsd><array/></llsd>")
            .send()
            .await
            .unwrap()
            .status();
        assert_eq!(before, reqwest::StatusCode::OK);
        elapse(Duration::from_secs(2)).await;
        tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                let status = client
                    .post(&seed)
                    .header("content-type", "application/llsd+xml")
                    .body("<llsd><array/></llsd>")
                    .send()
                    .await
                    .unwrap()
                    .status();
                if status == reqwest::StatusCode::NOT_FOUND {
                    break;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("the child seed was not released");
        assert_eq!(harness.count("logout"), 0);
        assert_eq!(harness.count("loggedout"), 0);
        harness.finish().await.unwrap();
        assert_eq!(harness.count("logout"), 0);
        assert_eq!(harness.count("loggedout"), 0);
    }

    #[tokio::test]
    async fn a_demoted_child_replaced_by_another_session_does_not_log_presence_out() {
        let mut harness = Harness::new(false, false).await;
        let expect = harness.admit(false, false).await;
        let socket = open(&harness, expect).await;
        movement(&socket, expect, 2).await;
        wait_arrival(&socket).await;
        harness.state.demote_child(expect.agent_id).unwrap();
        harness.admit(true, false).await;
        let deadline = std::time::Instant::now() + Duration::from_millis(300);
        while std::time::Instant::now() < deadline {
            assert_eq!(harness.count("logout"), 0);
            assert_eq!(harness.count("loggedout"), 0);
            tokio::task::yield_now().await;
        }
        harness.finish().await.unwrap();
        let old = Field::Str(expect.session_id.to_string());
        let logged_old = harness.requests.lock().unwrap().iter().any(|fields| {
            fields.get("METHOD") == Some(&Field::Str("logout".into()))
                && fields.get("SessionID") == Some(&old)
        });
        assert!(!logged_old);
    }

    #[tokio::test]
    async fn close_agent_of_a_root_still_logs_presence_out() {
        let mut harness = Harness::new(false, false).await;
        let expect = harness.admit(false, false).await;
        let socket = open(&harness, expect).await;
        movement(&socket, expect, 2).await;
        wait_arrival(&socket).await;
        let denied = reqwest::Client::builder()
            .timeout(Duration::from_secs(2))
            .build()
            .unwrap()
            .delete(format!(
                "{}/agent/{}/{}/?auth=not-the-session",
                harness.base, expect.agent_id, expect.region_id
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(denied.status(), reqwest::StatusCode::OK);
        assert_eq!(harness.count("logout"), 0);
        let closed = reqwest::Client::builder()
            .timeout(Duration::from_secs(2))
            .build()
            .unwrap()
            .delete(format!(
                "{}/agent/{}/{}/?auth={}",
                harness.base, expect.agent_id, expect.region_id, expect.session_id
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(closed.status(), reqwest::StatusCode::OK);
        tokio::time::timeout(Duration::from_secs(2), async {
            while harness.count("logout") == 0 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("CloseAgent did not log the root out");
        assert_eq!(harness.count("loggedout"), 1);
        let mut saw_disable = false;
        let mut buf = [0u8; 4096];
        let deadline = std::time::Instant::now() + Duration::from_millis(200);
        while std::time::Instant::now() < deadline {
            match tokio::time::timeout(Duration::from_millis(40), socket.recv(&mut buf)).await {
                Ok(Ok(len)) => {
                    if parse_packet(&buf[..len]).unwrap().id == DisableSimulator::ID {
                        saw_disable = true;
                    }
                }
                _ => break,
            }
        }
        assert!(!saw_disable, "CloseAgent must not send DisableSimulator");
        harness.finish().await.unwrap();
    }

    #[tokio::test]
    async fn same_endpoint_circuit_open_preserves_pending_login_like_csharp() {
        let mut harness = Harness::new(false, false).await;
        let expect = harness.admit(false, false).await;
        let socket = open(&harness, expect).await;
        let mut again = UseCircuitCode::default();
        again.circuit_code.id = expect.agent_id;
        again.circuit_code.session_id = expect.session_id;
        again.circuit_code.code = expect.circuit_code;
        send(&socket, &again, 2).await;
        let mut ping = StartPingCheck::default();
        ping.ping_id.ping_id = 74;
        send(&socket, &ping, 3).await;
        tokio::time::timeout(Duration::from_secs(2), async {
            let mut bytes = [0; 4096];
            loop {
                let len = socket.recv(&mut bytes).await.unwrap();
                if parse_packet(&bytes[..len]).unwrap().id == CompletePingCheck::ID {
                    break;
                }
            }
        })
        .await
        .unwrap();
        let captured = csharp_lifecycle()["pre_root_endpoint_reconnect"].clone();
        assert_eq!(captured["same_endpoint_preserves_presence"], true);
        harness
            .matches_csharp_state(&captured["same_endpoint"])
            .await;
        assert_eq!(harness.count("logout"), 0);
        movement(&socket, expect, 4).await;
        wait_arrival(&socket).await;
        assert_eq!(harness.count("report"), 1);
        harness.finish().await.unwrap();
    }

    /// TB11. A different UDP endpoint keeps the circuit, scene presence,
    /// watcher, Presence session and online flag (Pin5, #437). Rust still
    /// refuses the other endpoint; this reconnect is not ported.
    #[test]
    fn csharp_pre_root_other_endpoint_keeps_watcher_and_online() {
        let captured = csharp_lifecycle()["pre_root_endpoint_reconnect"].clone();
        let after = &captured["after"];
        let shows_fix = after["circuit"] == true
            && after["scene_presence"] == true
            && after["watched"] == true
            && after["presence_session"] == true
            && after["online"] == true;
        assert!(
            shows_fix,
            "TB11: fixtures/pin3/lifecycle.json pre_root_endpoint_reconnect.after does not keep the circuit, scene presence, watcher, Presence session and GridUser online state. The fixture is the evidence; do not claim the fix if C# still drops them. {after}"
        );
    }

    #[tokio::test]
    async fn startup_cleanup_matches_csharp_and_ignores_old_robust_failure() {
        for case in ["startup_success", "startup_old_robust_failure"] {
            let fixture = csharp_lifecycle()[case].clone();
            let captured = fixture.clone();
            let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let seen = calls.clone();
            let app = axum::Router::new().fallback(
                move |method: axum::http::Method,
                      uri: axum::http::Uri,
                      headers: axum::http::HeaderMap,
                      body: String| {
                    assert_eq!(method.as_str(), captured["method"].as_str().unwrap());
                    assert_eq!(uri.path(), captured["path"].as_str().unwrap());
                    assert_eq!(
                        headers["content-type"],
                        captured["content_type"].as_str().unwrap()
                    );
                    assert_eq!(body, captured["request"].as_str().unwrap());
                    seen.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let reply = captured["response"].as_str().unwrap().to_owned();
                    async move { reply }
                },
            );
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let base = format!("http://{}", listener.local_addr().unwrap());
            let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
            let region = fixture["detector_region_calls"][0]
                .as_str()
                .unwrap()
                .parse()
                .unwrap();
            notify_startup(&GridUserClient::new(&base), region).await;
            assert_eq!(
                calls.load(std::sync::atomic::Ordering::Relaxed),
                fixture["detector_region_calls"].as_array().unwrap().len()
            );
            server.abort();
        }
    }

    #[tokio::test]
    async fn presence_logoutregion_matches_csharp_and_ignores_failure() {
        let fixture: Value =
            serde_json::from_str(include_str!("../../../fixtures/pin3/login-robustness.json"))
                .unwrap();
        let region = fixture["logout_region"]["region"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap();
        for reply in [
            fixture["logout_region"]["calls"][0]["response"]
                .as_str()
                .unwrap(),
            "<ServerResponse><result>Failure</result></ServerResponse>",
        ] {
            let seen = Arc::new(Mutex::new(Vec::new()));
            let recorded = seen.clone();
            let body_reply = reply.to_owned();
            let app = axum::Router::new().fallback(move |uri: axum::http::Uri, body: String| {
                recorded.lock().unwrap().push((uri.path().to_owned(), body));
                let body_reply = body_reply.clone();
                async move { body_reply }
            });
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let base = format!("http://{}", listener.local_addr().unwrap());
            let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
            notify_region_presence(&PresenceClient::new(&base), region).await;
            server.abort();
            let seen = seen.lock().unwrap();
            assert_eq!(seen.len(), 1);
            assert_eq!(seen[0].0, fixture["logout_region"]["calls"][0]["path"]);
            assert_eq!(
                seen[0].1,
                fixture["logout_region"]["calls"][0]["request"]
                    .as_str()
                    .unwrap()
            );
        }
    }

    #[tokio::test]
    async fn presence_logout_failure_keeps_the_dispatcher_and_the_next_login() {
        let mut harness = Harness::new(false, false).await;
        let expect = harness.admit(false, false).await;
        let socket = open(&harness, expect).await;
        movement(&socket, expect, 2).await;
        wait_arrival(&socket).await;
        harness
            .fail_presence_logout
            .store(true, std::sync::atomic::Ordering::Relaxed);
        let mut logout = LogoutRequest::default();
        logout.agent_data.agent_id = expect.agent_id;
        logout.agent_data.session_id = expect.session_id;
        send(&socket, &logout, 3).await;
        tokio::time::timeout(Duration::from_secs(2), async {
            while harness.count("logout") == 0 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        assert!(
            !harness.running.as_ref().unwrap().is_finished(),
            "a Presence logout Failure must not stop the dispatcher"
        );
        harness
            .fail_presence_logout
            .store(false, std::sync::atomic::Ordering::Relaxed);
        harness.admit(true, false).await;
        harness.finish().await.unwrap();
    }

    #[tokio::test]
    async fn failed_presence_on_a_root_replacement_still_logs_the_old_root_out() {
        let mut harness = Harness::new(false, false).await;
        let expect = harness.admit(false, false).await;
        let socket = open(&harness, expect).await;
        movement(&socket, expect, 2).await;
        wait_arrival(&socket).await;
        harness
            .presence_missing
            .store(true, std::sync::atomic::Ordering::Relaxed);
        let mut body: Value = serde_json::from_str(include_str!(
            "../../../fixtures/region-login/create-agent.request.json"
        ))
        .unwrap();
        body["caps_path"] = json!(Uuid::from_u128(10).to_string());
        body["circuit_code"] = json!("2");
        body["session_id"] = json!(Uuid::from_u128(11).to_string());
        let response = reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap()
            .post(format!(
                "{}/agent/{}/",
                harness.base,
                body["agent_id"].as_str().unwrap()
            ))
            .header("content-type", "application/json")
            .body(body.to_string())
            .send()
            .await
            .unwrap();
        let value: Value = serde_json::from_str(&response.text().await.unwrap()).unwrap();
        assert_ne!(value.get("success"), Some(&json!(true)));
        assert!(harness.count("loggedout") >= 1);
        assert!(harness.count("logout") >= 1);
        harness
            .presence_missing
            .store(false, std::sync::atomic::Ordering::Relaxed);
        harness.admit(true, false).await;
        harness.finish().await.unwrap();
    }

    async fn wait_id(socket: &tokio::net::UdpSocket, id: ferroan_protocol::MsgId) {
        let mut buf = [0u8; 4096];
        tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                let len = socket.recv(&mut buf).await.unwrap();
                if parse_packet(&buf[..len]).unwrap().id == id {
                    break;
                }
            }
        })
        .await
        .unwrap();
    }

    fn closing_packets(buf: &[u8]) -> Option<ferroan_protocol::IncomingPacket> {
        let packet = parse_packet(buf).unwrap();
        matches!(packet.id, KickUser::ID | DisableSimulator::ID).then_some(packet)
    }

    #[tokio::test]
    async fn shutdown_kicks_then_disables_and_timeout_or_replacement_only_disables() {
        let mut harness = Harness::new(false, false).await;
        let expect = harness.admit(false, false).await;
        let socket = open(&harness, expect).await;
        wait_id(&socket, RegionHandshake::ID).await;
        harness.finish().await.unwrap();
        let mut order = Vec::new();
        let mut buf = [0u8; 4096];
        let deadline = std::time::Instant::now() + Duration::from_millis(400);
        while std::time::Instant::now() < deadline {
            match tokio::time::timeout(Duration::from_millis(50), socket.recv(&mut buf)).await {
                Ok(Ok(len)) => {
                    if let Some(packet) = closing_packets(&buf[..len]) {
                        if packet.id == KickUser::ID {
                            let kick = packet.decode::<KickUser>().unwrap();
                            assert_eq!(kick.user_info.reason, b"The simulator is going down.\0");
                            assert_eq!(kick.target_block.target_ip, [0, 0, 0, 0]);
                            assert_eq!(kick.target_block.target_port, 0);
                            assert!(packet.reliable());
                        }
                        if packet.id == DisableSimulator::ID {
                            assert!(packet.reliable() && packet.body.is_empty());
                        }
                        order.push(packet.id);
                    }
                }
                _ => break,
            }
        }
        assert_eq!(order, vec![KickUser::ID, DisableSimulator::ID]);

        let mut harness = Harness::new(true, false).await;
        let expect = harness.admit(false, false).await;
        let socket = open(&harness, expect).await;
        let mut order = Vec::new();
        let mut buf = [0u8; 4096];
        tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                let len = socket.recv(&mut buf).await.unwrap();
                if let Some(packet) = closing_packets(&buf[..len]) {
                    order.push(packet.id);
                    if packet.id == DisableSimulator::ID {
                        assert!(packet.reliable() && packet.body.is_empty());
                        break;
                    }
                }
            }
        })
        .await
        .unwrap();
        assert_eq!(order, vec![DisableSimulator::ID]);
        harness.finish().await.unwrap();

        let mut harness = Harness::new(false, false).await;
        let expect = harness.admit(false, false).await;
        let socket = open(&harness, expect).await;
        wait_id(&socket, RegionHandshake::ID).await;
        let next = harness.admit(true, false).await;
        let mut order = Vec::new();
        let mut buf = [0u8; 4096];
        tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                let len = socket.recv(&mut buf).await.unwrap();
                if let Some(packet) = closing_packets(&buf[..len]) {
                    order.push(packet.id);
                    if packet.id == DisableSimulator::ID {
                        break;
                    }
                }
            }
        })
        .await
        .unwrap();
        assert_eq!(order, vec![DisableSimulator::ID]);
        let replacement = open(&harness, next).await;
        wait_id(&replacement, RegionHandshake::ID).await;
        harness.finish().await.unwrap();
    }

    #[tokio::test]
    async fn scene_departure_reads_always_run_from_the_frame() {
        let frame = TerrainFrame::start_without_map().unwrap();
        let agent = Uuid::from_u128(7);
        let pose = ferroan_client::LoginPose {
            position: [128.0, 128.0, 25.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            velocity: [0.0; 3],
            control_flags: 0,
            draw_distance: 255.0,
        };
        scene_call(&frame, agent, SceneCall::Arrive(pose, [1.0, 0.0, 0.0]))
            .reply()
            .await
            .unwrap();
        for enabled in [true, false] {
            scene_call(&frame, agent, SceneCall::AlwaysRun(enabled))
                .reply()
                .await
                .unwrap();
            let SceneReply::Departure(departure) = scene_call(&frame, agent, SceneCall::Departure)
                .reply()
                .await
                .unwrap()
            else {
                panic!("expected the frame's departure state");
            };
            assert_eq!(departure.pose.always_run, enabled);
        }
    }

    /// The number of `RegionHandshake` packets one feed holds, draining it — the
    /// read `region_info_write::tests::handshakes` makes for Q621's fan-out.
    fn feed_handshake_count(feed: &ferroan_scene::terse::ViewerFeed) -> usize {
        feed.take_avatar_packets(usize::MAX)
            .into_iter()
            .filter(|packet| matches!(packet, ferroan_scene::AvatarPacket::RegionHandshake(_)))
            .count()
    }

    /// Q623 (P5.18d): the `texturecommit` call reaches the region's empty
    /// handler and resends no handshake. `HandleCommitEstateTerrainTextureRequest`
    /// (EstateManagementModule.cs 715–718) is empty — its one line is the
    /// commented-out `sendRegionHandshakeToAll()` (717) — so a commit changes no
    /// setting and fans no packet out, where the `texturedetail` and
    /// `textureheights` writes do (Q621's worker test in
    /// `region_info_write::tests`). The case carries no estate gate
    /// (LLClientView.cs 11092–11094), so the handler accepts any client's commit
    /// and answers `Applied`, where the gated terrain arms refuse a call the
    /// login-scene closure should have routed. The positive control runs the
    /// frame's own fan-out and counts it, so the commit's silence is the empty
    /// handler's and not a builder or feed that never records.
    #[tokio::test]
    async fn the_texture_commit_call_is_accepted_and_resends_no_handshake() {
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let agent = Uuid::from_u128(623);
        // One open viewer, attached the way region_info_write's helper does:
        // `is_open` is the only gate `send_region_handshake_to_all` applies.
        let feed = frame.new_feed();
        let link = ferroan_scene::ViewerLink {
            feed: Arc::clone(&feed),
            seeds_sent: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            circuit_open: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            look: Arc::new(ferroan_scene::AvatarLook {
                first_name: "Terrain".to_owned(),
                last_name: "Commit".to_owned(),
                title: String::new(),
                visual_params: vec![1, 2, 3],
                texture: vec![4, 5],
                height: 1.9,
                hover: 0.0,
            }),
            teleport_flags: 1 << 7,
            rights: ferroan_scene::DeleteRights::default(),
            viewer_god: false,
        };
        frame.attach(agent, link).unwrap().wait().await.unwrap();
        // A builder for the fan-out; the test reads the feed, not the builder.
        frame
            .set_handshake_builder(Arc::new(
                |_agent: Uuid, _settings: &ferroan_scene::TerrainSettings| {
                    ferroan_protocol::msgs::RegionHandshake::default()
                },
            ))
            .unwrap()
            .wait()
            .await
            .unwrap();

        // Positive control: the frame's own fan-out reaches the viewer, so the
        // feed counts a resend when one happens.
        frame
            .send_region_handshake_to_all(ferroan_scene::TerrainSettings::default())
            .unwrap()
            .wait()
            .await
            .unwrap();
        assert_eq!(
            feed_handshake_count(&feed),
            1,
            "the control fan-out reaches the viewer"
        );

        // The commit: accepted by the empty handler, and it fans nothing out.
        let reply = scene_call(&frame, agent, SceneCall::CommitEstateTerrainTexture)
            .reply()
            .await
            .unwrap();
        assert!(
            matches!(reply, SceneReply::Applied),
            "the empty handler accepts the commit: {reply:?}"
        );
        assert_eq!(
            feed_handshake_count(&feed),
            0,
            "the commit resends no handshake (EstateManagementModule.cs 715–718)"
        );
    }

    /// A returning `UpdateAgent`'s animator fields go through the frame's
    /// `CopyFrom`, and the next departure's `CopyTo` reads them back.
    #[tokio::test]
    async fn a_return_animation_set_reaches_the_next_departure_through_the_frame() {
        let frame = TerrainFrame::start_without_map().unwrap();
        let agent = Uuid::from_u128(8);
        let fly = Uuid::from_u128(0xaec4610c_757f_bc4e_c092_c6e9caf18daf);
        let extra = ferroan_client::Anim {
            animation: Uuid::from_u128(5),
            object_id: Uuid::from_u128(6),
            sequence: 41,
        };
        let sent = ferroan_client::Anim {
            animation: fly,
            object_id: Uuid::from_u128(9),
            sequence: 40,
        };
        let pose = ferroan_client::ReturnPose {
            origin: Uuid::from_u128(70),
            animations: ferroan_client::AgentAnimations {
                animations: vec![extra],
                default_animation: Some(sent),
                animation_state: None,
                motion_state: 1,
            },
            ..Default::default()
        };
        scene_call(&frame, agent, SceneCall::Complete(pose))
            .reply()
            .await
            .unwrap();
        let SceneReply::Departure(departure) = scene_call(&frame, agent, SceneCall::Departure)
            .reply()
            .await
            .unwrap()
        else {
            panic!("expected the frame's departure state");
        };
        let copied = ferroan_client::Anim {
            object_id: Uuid::nil(),
            ..sent
        };
        let animations = departure.pose.animations;
        assert_eq!(animations.default_animation, Some(copied));
        assert_eq!(animations.animation_state, Some(copied));
        assert_eq!(animations.animations, [extra]);
        assert_eq!(animations.motion_state, 1);
    }

    #[tokio::test]
    async fn the_scene_feed_delivers_the_child_in_the_same_drain_as_a_refused_root() {
        use ferroan_protocol::msgs::ObjectUpdate;

        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../fixtures/regionstore/objects-xml.json"
        ))
        .unwrap();
        let mut group =
            ferroan_scene::from_xml2(fixture["groups"][1]["xml2"].as_str().unwrap()).unwrap();
        assert_eq!(group.parts.len(), 2);
        group.parts[0]
            .shape
            .texture
            .resize(usize::from(u16::MAX) + 1, 1);
        let child = group.parts[1].uuid;
        let frame = TerrainFrame::with_objects(None, Arc::new(vec![group]), None).unwrap();
        let viewer = Uuid::from_u128(91);
        let feed = frame.new_feed();
        frame
            .attach(
                viewer,
                ferroan_scene::ViewerLink {
                    feed: Arc::clone(&feed),
                    seeds_sent: Arc::new(true.into()),
                    circuit_open: Arc::new(true.into()),
                    look: Arc::new(ferroan_scene::AvatarLook {
                        first_name: "Test".into(),
                        last_name: "User".into(),
                        title: String::new(),
                        texture: Vec::new(),
                        visual_params: Vec::new(),
                        height: 1.8,
                        hover: 0.0,
                    }),
                    teleport_flags: 1 << 7,
                    rights: ferroan_scene::DeleteRights::default(),
                    viewer_god: false,
                },
            )
            .unwrap()
            .wait()
            .await
            .unwrap();
        let pose = ferroan_scene::Presence {
            position: [128.0, 128.0, 25.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            velocity: [0.0; 3],
            control_flags: 0,
            draw_distance: 255.0,
        };
        frame
            .post_login(viewer, pose, uuid::Uuid::nil())
            .unwrap()
            .wait()
            .await
            .unwrap();
        frame
            .arrive(viewer, pose, [1.0, 0.0, 0.0])
            .unwrap()
            .wait()
            .await
            .unwrap();
        frame.handshake_reply(viewer, 0x7).unwrap();
        let wake = feed.wake();
        tokio::time::timeout(Duration::from_secs(5), async {
            while !feed.has_updates() {
                wake.notified().await;
            }
        })
        .await
        .unwrap();
        // Wait for the frame that offered the root to finish offering its child.
        frame.frames().unwrap().wait().await.unwrap();
        let packets = drain_scene(feed, viewer, false);
        let ferroan_client::TaskPackets { full, .. } = packets;
        assert_eq!(full.len(), 1);
        let mut wire = vec![0xc0, 0, 0, 0, 1, 0];
        wire.extend_from_slice(&full[0]);
        let packet = ferroan_protocol::parse_packet(&wire)
            .unwrap()
            .decode::<ObjectUpdate>()
            .unwrap();
        assert_eq!(packet.object_data.len(), 1);
        assert_eq!(packet.object_data[0].full_id, child);
    }

    #[tokio::test]
    async fn camera_callback_delivers_pinned_hit_plane_and_reset() {
        use ferroan_protocol::msgs::CameraConstraint;
        let source: serde_json::Value = serde_json::from_str(include_str!(
            "../../../fixtures/regionstore/objects-xml.json"
        ))
        .unwrap();
        let mut group =
            ferroan_scene::from_xml2(source["groups"][1]["xml2"].as_str().unwrap()).unwrap();
        group.parts[0].volume_detect = false;
        group.parts[0].flags &= !0x4000;
        let frame = TerrainFrame::with_objects(None, Arc::new(vec![group]), None).unwrap();
        let object_id = frame.stored_groups()[0].parts[0].local_id;
        let agent = Uuid::from_u128(91);
        let feed = frame.new_feed();
        let viewer = frame
            .attach(
                agent,
                ferroan_scene::ViewerLink {
                    feed: Arc::clone(&feed),
                    seeds_sent: Arc::new(true.into()),
                    circuit_open: Arc::new(true.into()),
                    look: Arc::new(ferroan_scene::AvatarLook {
                        first_name: "Test".into(),
                        last_name: "User".into(),
                        title: String::new(),
                        texture: Vec::new(),
                        visual_params: Vec::new(),
                        height: 1.8,
                        hover: 0.0,
                    }),
                    teleport_flags: 0,
                    rights: Default::default(),
                    viewer_god: false,
                },
            )
            .unwrap()
            .wait()
            .await
            .unwrap();
        let fixture = include_str!("../../../fixtures/jolt-file/camera/rays.txt");
        let bits = |line: &str| {
            line.split_whitespace()
                .skip(1)
                .map(|x| u32::from_str_radix(x, 16).unwrap())
                .collect::<Vec<_>>()
        };
        let input = bits(
            fixture
                .lines()
                .find(|line| line.starts_with("constraint_hit "))
                .unwrap(),
        );
        let hit = ferroan_scene::CameraReply {
            hit: true,
            id: object_id,
            depth_bits: 3.0_f32.to_bits(),
            position_bits: input[..3].try_into().unwrap(),
            normal_bits: input[3..].try_into().unwrap(),
        };
        let miss = ferroan_scene::CameraReply { hit: false, ..hit };
        for ray in [hit, hit, miss, miss] {
            frame.camera_ray_reply(agent, viewer, ray).unwrap();
        }
        frame.frames().unwrap().wait().await.unwrap();
        let adapter = SceneFeed {
            feed,
            viewer: agent,
            region_handle: 7,
            object_animations: Arc::default(),
            supports_pbr: Arc::default(),
            events: None,
            viewer_objects_cache: false,
        };
        let packets = adapter.take_avatar_packets(8);
        let planes: Vec<_> = fixture
            .lines()
            .filter(|line| line.starts_with("constraint_plane "))
            .map(bits)
            .collect();
        assert_eq!(packets.len(), 2);
        assert_eq!(planes.len(), packets.len());
        for (packet, expected) in packets.into_iter().zip(planes) {
            let ferroan_client::AvatarPacket::CameraConstraint(packet) = packet else {
                panic!("camera packet");
            };
            let mut wire = Vec::new();
            ferroan_protocol::build_packet(&packet, 1, true, false, &[], &mut wire);
            let received = ferroan_protocol::parse_packet(&wire)
                .unwrap()
                .decode::<CameraConstraint>()
                .unwrap();
            assert_eq!(
                received
                    .camera_collide_plane
                    .plane
                    .to_array()
                    .map(f32::to_bits)
                    .as_slice(),
                expected
            );
        }
    }

    /// Q156 on the viewer connection: a region restored with a one-metre
    /// box, a viewer whose `AgentUpdate` puts its camera behind the box,
    /// then in clear space. The frame casts against the box the restore put
    /// in the physics scene, and the circuit adapter sends the Pin9 hit
    /// plane, then the reset, as `CameraConstraint` packets.
    #[tokio::test]
    async fn a_restored_wall_constrains_the_viewer_camera_then_resets() {
        // The review's three walls. Pin9 hits the near face at X = 126.5 for
        // each: the hollow box through the mesher's triangle mesh, the
        // physical one through its convex cells (camera-shapes.txt).
        for variant in ["solid", "hollow", "physical"] {
            restored_wall_case(variant).await;
        }
    }

    async fn restored_wall_case(variant: &str) {
        use ferroan_protocol::msgs::CameraConstraint;
        let agent = Uuid::from_u128(92);
        let mut part = ferroan_scene::blank_part();
        part.uuid = Uuid::from_u128(93);
        part.owner_id = agent;
        part.group_position = [126.0, 128.0, 26.0];
        part.shape.scale = [1.0, 1.0, 1.0];
        part.shape.profile_curve = 1;
        part.shape.path_curve = 16;
        part.shape.path_scale_x = 100;
        part.shape.path_scale_y = 100;
        match variant {
            "hollow" => part.shape.profile_hollow = 25000,
            "physical" => {
                part.shape.profile_hollow = 25000;
                // PrimFlags.Physics.
                part.flags |= 1;
            }
            _ => {}
        }
        let group = ferroan_scene::ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part],
        };
        let frame = TerrainFrame::with_objects(None, Arc::new(vec![group]), None).unwrap();
        let feed = frame.new_feed();
        frame
            .attach(
                agent,
                ferroan_scene::ViewerLink {
                    feed: Arc::clone(&feed),
                    seeds_sent: Arc::new(true.into()),
                    circuit_open: Arc::new(true.into()),
                    look: Arc::new(ferroan_scene::AvatarLook {
                        first_name: "Test".into(),
                        last_name: "User".into(),
                        title: String::new(),
                        texture: Vec::new(),
                        visual_params: Vec::new(),
                        height: 1.8,
                        hover: 0.0,
                    }),
                    teleport_flags: 0,
                    rights: Default::default(),
                    viewer_god: false,
                },
            )
            .unwrap()
            .wait()
            .await
            .unwrap();
        frame
            .post_login(
                agent,
                ferroan_scene::Presence {
                    position: [128.0, 128.0, 25.0],
                    rotation: [0.0, 0.0, 0.0, 1.0],
                    velocity: [0.0; 3],
                    control_flags: 0,
                    draw_distance: 255.0,
                },
                Uuid::nil(),
            )
            .unwrap()
            .wait()
            .await
            .unwrap();
        let adapter = SceneFeed {
            feed,
            viewer: agent,
            region_handle: 7,
            object_animations: Arc::default(),
            supports_pbr: Arc::default(),
            events: None,
            viewer_objects_cache: false,
        };
        let fixture = include_str!("../../../fixtures/jolt-file/camera/rays.txt");
        let oracle_plane = |step: &str| -> Vec<u32> {
            let head = format!("check {step} ");
            fixture
                .lines()
                .skip_while(|line| !line.starts_with(&head))
                .skip(1)
                .take_while(|line| !line.starts_with("check "))
                .find_map(|line| line.strip_prefix("check_plane "))
                .unwrap()
                .split(' ')
                .map(|x| u32::from_str_radix(x, 16).unwrap())
                .collect()
        };
        let now = ferroan_scene::clock_ms(std::time::Instant::now());
        for (sequence, camera, step) in [
            (1, [124.0, 128.0, 26.0], "behind"),
            (2, [128.0, 124.0, 26.0], "clear"),
        ] {
            frame
                .agent_update(
                    agent,
                    ferroan_scene::MotionUpdate {
                        now_ms: now + u64::from(sequence) * 50,
                        sequence,
                        child: false,
                        in_transit: false,
                        body_rotation: [0.0, 0.0, 0.0, 1.0],
                        head_rotation: [0.0, 0.0, 0.0, 1.0],
                        state: 0,
                        camera_center: camera,
                        camera_at: [1.0, 0.0, 0.0],
                        camera_left: [0.0, 1.0, 0.0],
                        camera_up: [0.0, 0.0, 1.0],
                        far: 96.0,
                        control_flags: 0,
                        flags: 0,
                    },
                )
                .unwrap();
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            let packet = loop {
                let found = adapter
                    .take_avatar_packets(64)
                    .into_iter()
                    .find_map(|packet| match packet {
                        ferroan_client::AvatarPacket::CameraConstraint(packet) => Some(packet),
                        _ => None,
                    });
                if let Some(packet) = found {
                    break packet;
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "{variant}: no {step} plane"
                );
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            };
            let mut wire = Vec::new();
            ferroan_protocol::build_packet(&packet, 1, true, false, &[], &mut wire);
            let received = ferroan_protocol::parse_packet(&wire)
                .unwrap()
                .decode::<CameraConstraint>()
                .unwrap();
            assert_eq!(
                received
                    .camera_collide_plane
                    .plane
                    .to_array()
                    .map(f32::to_bits)
                    .as_slice(),
                oracle_plane(step),
                "{variant}: {step}"
            );
        }
    }

    #[tokio::test]
    async fn a_cached_child_leaves_as_object_update_compressed() {
        use ferroan_protocol::msgs::ObjectUpdateCompressed;

        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../fixtures/regionstore/objects-xml.json"
        ))
        .unwrap();
        let mut group =
            ferroan_scene::from_xml2(fixture["groups"][1]["xml2"].as_str().unwrap()).unwrap();
        assert_eq!(group.parts.len(), 2);
        group.parts[0]
            .shape
            .texture
            .resize(usize::from(u16::MAX) + 1, 1);
        let child = group.parts[1].uuid;
        let frame = TerrainFrame::with_objects(None, Arc::new(vec![group]), None).unwrap();
        let viewer = Uuid::from_u128(91);
        let feed = frame.new_feed();
        frame
            .attach(
                viewer,
                ferroan_scene::ViewerLink {
                    feed: Arc::clone(&feed),
                    seeds_sent: Arc::new(true.into()),
                    circuit_open: Arc::new(true.into()),
                    look: Arc::new(ferroan_scene::AvatarLook {
                        first_name: "Test".into(),
                        last_name: "User".into(),
                        title: String::new(),
                        texture: Vec::new(),
                        visual_params: Vec::new(),
                        height: 1.8,
                        hover: 0.0,
                    }),
                    teleport_flags: 1 << 7,
                    rights: ferroan_scene::DeleteRights::default(),
                    viewer_god: false,
                },
            )
            .unwrap()
            .wait()
            .await
            .unwrap();
        let pose = ferroan_scene::Presence {
            position: [128.0, 128.0, 25.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            velocity: [0.0; 3],
            control_flags: 0,
            draw_distance: 255.0,
        };
        frame
            .post_login(viewer, pose, uuid::Uuid::nil())
            .unwrap()
            .wait()
            .await
            .unwrap();
        frame
            .arrive(viewer, pose, [1.0, 0.0, 0.0])
            .unwrap()
            .wait()
            .await
            .unwrap();
        frame.handshake_reply(viewer, 0x7).unwrap();
        let wake = feed.wake();
        tokio::time::timeout(Duration::from_secs(5), async {
            while !feed.has_updates() {
                wake.notified().await;
            }
        })
        .await
        .unwrap();
        frame.frames().unwrap().wait().await.unwrap();
        let ferroan_client::TaskPackets {
            full, compressed, ..
        } = drain_scene(feed, viewer, true);
        assert!(full.is_empty());
        assert_eq!(compressed.len(), 1);
        let mut wire = vec![0xc0, 0, 0, 0, 1, 0];
        wire.extend_from_slice(&compressed[0]);
        let packet = ferroan_protocol::parse_packet(&wire).unwrap();
        assert_eq!(packet.id, ObjectUpdateCompressed::ID);
        assert_ne!(packet.flags & ferroan_protocol::PacketFlags::ZEROCODED, 0);
        let update = packet.decode::<ObjectUpdateCompressed>().unwrap();
        assert_eq!(update.object_data.len(), 1);
        assert_eq!(&update.object_data[0].data[..16], child.as_bytes());
    }

    /// A physical root is not cachable. Cache on still sends the full blocks.
    /// Dropping `&& cachable` sends the compressed payload built for that group.
    #[tokio::test]
    async fn a_physical_root_stays_on_the_full_update_when_the_cache_is_on() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../fixtures/regionstore/objects-xml.json"
        ))
        .unwrap();
        let mut group =
            ferroan_scene::from_xml2(fixture["groups"][1]["xml2"].as_str().unwrap()).unwrap();
        assert_eq!(group.parts.len(), 2);
        group.parts[0].flags |= 1;
        let frame = TerrainFrame::with_objects(None, Arc::new(vec![group]), None).unwrap();
        let viewer = Uuid::from_u128(91);
        let feed = frame.new_feed();
        frame
            .attach(
                viewer,
                ferroan_scene::ViewerLink {
                    feed: Arc::clone(&feed),
                    seeds_sent: Arc::new(true.into()),
                    circuit_open: Arc::new(true.into()),
                    look: Arc::new(ferroan_scene::AvatarLook {
                        first_name: "Test".into(),
                        last_name: "User".into(),
                        title: String::new(),
                        texture: Vec::new(),
                        visual_params: Vec::new(),
                        height: 1.8,
                        hover: 0.0,
                    }),
                    teleport_flags: 1 << 7,
                    rights: ferroan_scene::DeleteRights::default(),
                    viewer_god: false,
                },
            )
            .unwrap()
            .wait()
            .await
            .unwrap();
        let pose = ferroan_scene::Presence {
            position: [128.0, 128.0, 25.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            velocity: [0.0; 3],
            control_flags: 0,
            draw_distance: 255.0,
        };
        frame
            .post_login(viewer, pose, uuid::Uuid::nil())
            .unwrap()
            .wait()
            .await
            .unwrap();
        frame
            .arrive(viewer, pose, [1.0, 0.0, 0.0])
            .unwrap()
            .wait()
            .await
            .unwrap();
        frame.handshake_reply(viewer, 0x7).unwrap();
        let wake = feed.wake();
        tokio::time::timeout(Duration::from_secs(5), async {
            while !feed.has_updates() {
                wake.notified().await;
            }
        })
        .await
        .unwrap();
        frame.frames().unwrap().wait().await.unwrap();
        let ferroan_client::TaskPackets {
            full, compressed, ..
        } = drain_scene(feed, viewer, true);
        assert!(!full.is_empty());
        assert!(compressed.is_empty());
    }

    /// Handshake `0x5` is `0x7` with the empty-cache bit clear. A cachable
    /// linkset leaves as `ObjectUpdateCached`, reliable and not zero-coded,
    /// with the stored `PseudoCRC`. `RequestMultipleObjects` then drains the
    /// compressed blocks. A physical root stays on the full update.
    #[tokio::test]
    async fn a_filled_cache_sends_cached_probes_then_compressed_replies() {
        use ferroan_protocol::msgs::ObjectUpdateCached;
        use ferroan_types::PERM_ALL_EFFECTIVE;

        let mut group = xml_linkset();
        group.parts[0].pseudo_crc = Some(6510);
        group.parts[0].base_mask = PERM_ALL_EFFECTIVE;
        group.parts[0].owner_mask = PERM_ALL_EFFECTIVE;
        group.parts[1].pseudo_crc = Some(6509);
        let (frame, viewer, feed) = arrive_stored(group, 0x4 | 0x1).await;
        let ferroan_client::TaskPackets {
            full,
            compressed,
            probes,
            ..
        } = drain_scene(Arc::clone(&feed), viewer, true);
        assert!(full.is_empty());
        assert!(compressed.is_empty());
        assert_eq!(probes.len(), 1);
        let mut wire = vec![0x40, 0, 0, 0, 1, 0];
        wire.extend_from_slice(&probes[0]);
        let packet = ferroan_protocol::parse_packet(&wire).unwrap();
        assert_eq!(packet.id, ObjectUpdateCached::ID);
        assert!(packet.reliable());
        assert_eq!(packet.flags & ferroan_protocol::PacketFlags::ZEROCODED, 0);
        let update = packet.decode::<ObjectUpdateCached>().unwrap();
        assert!(
            update
                .object_data
                .iter()
                .all(|block| block.update_flags != 0),
            "each probe carries GenerateClientFlags, not a zero word"
        );
        let mut crcs: Vec<u32> = update.object_data.iter().map(|block| block.crc).collect();
        crcs.sort();
        assert_eq!(crcs, vec![6509, 6511]);
        let ids: Vec<u32> = update.object_data.iter().map(|block| block.id).collect();
        frame
            .request_objects(viewer, ids)
            .unwrap()
            .wait()
            .await
            .unwrap();
        let ferroan_client::TaskPackets {
            full,
            compressed,
            probes,
            ..
        } = drain_scene(feed, viewer, true);
        assert!(full.is_empty());
        assert!(probes.is_empty());
        assert_eq!(compressed.len(), 1);
        let mut wire = vec![0xc0, 0, 0, 0, 1, 0];
        wire.extend_from_slice(&compressed[0]);
        let packet = ferroan_protocol::parse_packet(&wire).unwrap();
        assert_ne!(packet.flags & ferroan_protocol::PacketFlags::ZEROCODED, 0);
        let reply = packet
            .decode::<ferroan_protocol::msgs::ObjectUpdateCompressed>()
            .unwrap();
        assert_eq!(reply.object_data.len(), 2);
        let mut reply_crcs: Vec<u32> = reply
            .object_data
            .iter()
            .map(|block| u32::from_le_bytes(block.data[22..26].try_into().unwrap()))
            .collect();
        reply_crcs.sort();
        assert_eq!(reply_crcs, vec![6509, 6511]);
    }

    /// A cachable child whose texture entry is 65,536 bytes cannot be probed.
    /// With one reliable slot already spent on the root probe, that skip must
    /// not dequeue the following TemporaryOnRez full update.
    #[tokio::test]
    async fn a_skipped_child_probe_does_not_spend_the_last_slot() {
        use ferroan_protocol::msgs::ObjectUpdateCached;

        const TEMPORARY_ON_REZ: u32 = 0x2000_0000;

        async fn drain(
            oversized: bool,
        ) -> (ferroan_client::TaskPackets, ferroan_client::TaskPackets) {
            let mut link = xml_linkset();
            if oversized {
                link.parts[1]
                    .shape
                    .texture
                    .resize(usize::from(u16::MAX) + 1, 1);
            }
            let mut temporary = xml_linkset();
            temporary.parts.truncate(1);
            temporary.parts[0].uuid = Uuid::from_u128(0x7100_0000_0000_4000_8000_0000_0000_0001);
            temporary.parts[0].flags |= TEMPORARY_ON_REZ;
            let frame =
                TerrainFrame::with_objects(None, Arc::new(vec![link, temporary]), None).unwrap();
            let viewer = Uuid::from_u128(94);
            let feed = frame.new_feed();
            frame
                .attach(
                    viewer,
                    ferroan_scene::ViewerLink {
                        feed: Arc::clone(&feed),
                        seeds_sent: Arc::new(true.into()),
                        circuit_open: Arc::new(true.into()),
                        look: Arc::new(ferroan_scene::AvatarLook {
                            first_name: "Test".into(),
                            last_name: "User".into(),
                            title: String::new(),
                            texture: Vec::new(),
                            visual_params: Vec::new(),
                            height: 1.8,
                            hover: 0.0,
                        }),
                        teleport_flags: 1 << 7,
                        rights: ferroan_scene::DeleteRights::default(),
                        viewer_god: false,
                    },
                )
                .unwrap()
                .wait()
                .await
                .unwrap();
            let pose = ferroan_scene::Presence {
                position: [128.0, 128.0, 25.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                velocity: [0.0; 3],
                control_flags: 0,
                draw_distance: 255.0,
            };
            frame
                .post_login(viewer, pose, uuid::Uuid::nil())
                .unwrap()
                .wait()
                .await
                .unwrap();
            frame
                .arrive(viewer, pose, [1.0, 0.0, 0.0])
                .unwrap()
                .wait()
                .await
                .unwrap();
            frame.handshake_reply(viewer, 0x4 | 0x1).unwrap();
            // The frame after `SendInitialData` queues the avatar's own terse
            // update, and the frame thread keeps running. That update would
            // take the one reliable slot before the parts, so wait for it and
            // take it: the parts are queued by then.
            let wake = feed.wake();
            tokio::time::timeout(Duration::from_secs(5), async {
                while !feed.has_avatar_terse() {
                    wake.notified().await;
                }
            })
            .await
            .unwrap();
            assert!(!feed.take_terse(0).is_empty());
            let scene_feed = SceneFeed {
                feed: Arc::clone(&feed),
                viewer,
                region_handle: 7,
                object_animations: Arc::default(),
                supports_pbr: Arc::new(false.into()),
                viewer_objects_cache: true,
                events: None,
            };
            let first = ferroan_client::TaskBatch::drain(&scene_feed, 7, 0, 1);
            let second = ferroan_client::TaskBatch::drain(&scene_feed, 7, 0, 1);
            (first, second)
        }

        fn records(body: &[u8]) -> usize {
            let mut wire = vec![0x40, 0, 0, 0, 1, 0];
            wire.extend_from_slice(body);
            ferroan_protocol::parse_packet(&wire)
                .unwrap()
                .decode::<ObjectUpdateCached>()
                .unwrap()
                .object_data
                .len()
        }

        let (first, second) = drain(false).await;
        assert!(first.full.is_empty());
        assert_eq!(first.probes.len(), 1);
        assert_eq!(records(&first.probes[0]), 2);
        assert!(!second.full.is_empty());

        let (first, second) = drain(true).await;
        assert!(first.full.is_empty(), "the temporary update stayed queued");
        assert_eq!(first.probes.len(), 1);
        assert_eq!(records(&first.probes[0]), 1);
        assert!(
            !second.full.is_empty(),
            "the temporary update was not dropped"
        );
    }

    #[tokio::test]
    async fn a_physical_root_with_a_filled_cache_stays_on_the_full_update() {
        let mut group = xml_linkset();
        group.parts[0].flags |= 1;
        let (_frame, viewer, feed) = arrive_stored(group, 0x4 | 0x1).await;
        let ferroan_client::TaskPackets {
            full,
            compressed,
            probes,
            ..
        } = drain_scene(feed, viewer, true);
        assert!(probes.is_empty());
        assert!(compressed.is_empty());
        assert!(!full.is_empty());
    }

    /// Arrival omits `MaterialOvr` for a reflection probe and for an empty
    /// override list. `RequestPrim` adds it whenever `RenderMaterials` is
    /// present (`Scene.PacketHandlers.cs` 177–181), and a PBR viewer then
    /// gets the streaming body, including `{'id':…,'od':[],'te':[]}`.
    #[tokio::test]
    async fn a_request_sends_materials_for_a_probe_and_an_empty_override_list() {
        let mut group = xml_linkset();
        group.parts[0].shape.extra_params = vec![1, 0x90, 0, 9, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        group.parts[0].shape.materials = Some(ferroan_scene::RenderMaterials {
            overrides: Some(vec![ferroan_scene::MaterialOverride {
                te_index: 0,
                data: "{}".into(),
            }]),
        });
        group.parts[1].shape.materials = Some(ferroan_scene::RenderMaterials {
            overrides: Some(Vec::new()),
        });
        let (frame, viewer, feed) = arrive_stored(group, 0x7).await;
        let mut parts = Vec::new();
        while let Some(update) = feed.take_update() {
            match update {
                ferroan_scene::terse::ViewerUpdate::Terse(_)
                | ferroan_scene::terse::ViewerUpdate::PrimTerse { .. } => {}
                ferroan_scene::terse::ViewerUpdate::Full { part, queued, .. } => {
                    assert_eq!(queued.flags & ferroan_scene::MATERIAL_OVR, 0);
                    let empty = part
                        .shape
                        .materials
                        .as_ref()
                        .and_then(|materials| materials.overrides.as_ref())
                        .is_some_and(|entries| entries.is_empty());
                    parts.push((part.local_id, part.shape.pcode, empty));
                }
                ferroan_scene::terse::ViewerUpdate::Probe { .. } => {
                    panic!("the empty-cache bit keeps the arrival on the full update");
                }
                ferroan_scene::terse::ViewerUpdate::Kill { .. } => {
                    panic!("arrival does not kill a stored part");
                }
            }
        }
        assert_eq!(parts.len(), 2);
        let ids: Vec<u32> = parts.iter().map(|(id, _, _)| *id).collect();
        frame
            .request_objects(viewer, ids)
            .unwrap()
            .wait()
            .await
            .unwrap();
        let ferroan_client::TaskPackets { materials, .. } =
            drain_scene_pbr(feed, viewer, true, true);
        assert_eq!(materials.len(), 2);
        for (id, pcode, empty) in parts {
            let faces = if empty {
                Vec::new()
            } else {
                vec![ferroan_client::Face {
                    te_index: 0,
                    data: "{}",
                }]
            };
            let body = ferroan_client::material_packet(id, pcode, Some(&faces)).unwrap();
            assert!(
                materials.contains(&body),
                "missing material body for local id {id}"
            );
        }
    }

    fn xml_linkset() -> ferroan_scene::ObjectGroup {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../fixtures/regionstore/objects-xml.json"
        ))
        .unwrap();
        let group =
            ferroan_scene::from_xml2(fixture["groups"][1]["xml2"].as_str().unwrap()).unwrap();
        assert_eq!(group.parts.len(), 2);
        group
    }

    async fn arrive_stored(
        group: ferroan_scene::ObjectGroup,
        flags: u32,
    ) -> (TerrainFrame, Uuid, Arc<ferroan_scene::terse::ViewerFeed>) {
        let frame = TerrainFrame::with_objects(None, Arc::new(vec![group]), None).unwrap();
        let viewer = Uuid::from_u128(93);
        let feed = frame.new_feed();
        frame
            .attach(
                viewer,
                ferroan_scene::ViewerLink {
                    feed: Arc::clone(&feed),
                    seeds_sent: Arc::new(true.into()),
                    circuit_open: Arc::new(true.into()),
                    look: Arc::new(ferroan_scene::AvatarLook {
                        first_name: "Test".into(),
                        last_name: "User".into(),
                        title: String::new(),
                        texture: Vec::new(),
                        visual_params: Vec::new(),
                        height: 1.8,
                        hover: 0.0,
                    }),
                    teleport_flags: 1 << 7,
                    rights: ferroan_scene::DeleteRights::default(),
                    viewer_god: false,
                },
            )
            .unwrap()
            .wait()
            .await
            .unwrap();
        let pose = ferroan_scene::Presence {
            position: [128.0, 128.0, 25.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            velocity: [0.0; 3],
            control_flags: 0,
            draw_distance: 255.0,
        };
        frame
            .post_login(viewer, pose, uuid::Uuid::nil())
            .unwrap()
            .wait()
            .await
            .unwrap();
        frame
            .arrive(viewer, pose, [1.0, 0.0, 0.0])
            .unwrap()
            .wait()
            .await
            .unwrap();
        frame.handshake_reply(viewer, flags).unwrap();
        let wake = feed.wake();
        tokio::time::timeout(Duration::from_secs(5), async {
            while !feed.has_updates() {
                wake.notified().await;
            }
        })
        .await
        .unwrap();
        frame.frames().unwrap().wait().await.unwrap();
        (frame, viewer, feed)
    }

    fn drain_scene(
        feed: Arc<ferroan_scene::terse::ViewerFeed>,
        viewer: Uuid,
        viewer_objects_cache: bool,
    ) -> ferroan_client::TaskPackets {
        drain_scene_pbr(feed, viewer, viewer_objects_cache, false)
    }

    fn drain_scene_pbr(
        feed: Arc<ferroan_scene::terse::ViewerFeed>,
        viewer: Uuid,
        viewer_objects_cache: bool,
        supports_pbr: bool,
    ) -> ferroan_client::TaskPackets {
        let scene_feed = SceneFeed {
            feed,
            viewer,
            region_handle: 7,
            object_animations: Arc::default(),
            supports_pbr: Arc::new(supports_pbr.into()),
            viewer_objects_cache,
            events: None,
        };
        ferroan_client::TaskBatch::drain(&scene_feed, 7, 0, 8)
    }

    /// The feed turns the frame's avatar packets into the wire messages:
    /// another avatar's full update with its local id, name and live values,
    /// its appearance, its animations as another viewer gets them, and the
    /// kill.
    /// `SendAnimations` picks the layout by the viewer the feed belongs to:
    /// the agent's own viewer gets an animation that names another object
    /// first, with that object, and any other viewer gets the set in order
    /// with no objects. No set the frame makes today names another object,
    /// so the set is queued on the feed directly.
    #[test]
    fn the_scene_feed_gives_only_the_agents_own_viewer_the_object_layout() {
        let frame = TerrainFrame::start_without_map().unwrap();
        let agent = Uuid::from_u128(95);
        let other = Uuid::from_u128(96);
        let object = Uuid::from_u128(97);
        let stand = ferroan_scene::Anim {
            animation: Uuid::from_u128(0x2408fe9e_df1d_1d7d_f4ff_1384fa7b350f),
            sequence: 1,
            object_id: agent,
        };
        let held = ferroan_scene::Anim {
            animation: Uuid::from_u128(0xa11),
            sequence: 9,
            object_id: object,
        };
        let packets_for = |viewer: Uuid| {
            let feed = frame.new_feed();
            feed.send_avatar_packet(ferroan_scene::AvatarPacket::Animations {
                agent,
                animations: vec![stand, held],
            });
            let scene_feed = SceneFeed {
                viewer,
                object_animations: Arc::default(),
                supports_pbr: Arc::default(),
                viewer_objects_cache: false,
                feed,
                region_handle: 77,
                events: None,
            };
            let packets = scene_feed.take_avatar_packets(usize::MAX);
            assert_eq!(packets.len(), 1);
            let ferroan_client::AvatarPacket::Animation(animation) = &packets[0] else {
                panic!("an AvatarAnimation");
            };
            assert_eq!(animation.sender.id, agent);
            let list: Vec<(Uuid, i32)> = animation
                .animation_list
                .iter()
                .map(|block| (block.anim_id, block.anim_sequence_id))
                .collect();
            let sources: Vec<Uuid> = animation
                .animation_source_list
                .iter()
                .map(|block| block.object_id)
                .collect();
            (list, sources)
        };
        assert_eq!(
            packets_for(agent),
            (
                vec![(held.animation, 9), (stand.animation, 1)],
                vec![object]
            )
        );
        assert_eq!(
            packets_for(other),
            (vec![(stand.animation, 1), (held.animation, 9)], Vec::new())
        );
    }

    /// Q735's region-binary path: `scene_call` hands the circuit's three xfer
    /// posts to the frame, and the `SceneFeed` turns the chunks the frame's
    /// machine answers with into the wire message. The circuit-side tests
    /// walk the same machine through their own feed adapter; this one walks
    /// the production conversion, so a dropped arm in either match fails
    /// here rather than at a viewer.
    #[tokio::test]
    async fn the_xfer_posts_reach_the_viewer_through_scene_call_and_the_feed() {
        let frame = TerrainFrame::start_without_map().unwrap();
        let agent = Uuid::from_u128(99);
        let feed = frame.new_feed();
        frame
            .attach(
                agent,
                ferroan_scene::ViewerLink {
                    feed: Arc::clone(&feed),
                    seeds_sent: Arc::new(true.into()),
                    circuit_open: Arc::new(true.into()),
                    look: Arc::new(ferroan_scene::AvatarLook {
                        first_name: "Test".into(),
                        last_name: "User".into(),
                        title: String::new(),
                        texture: Vec::new(),
                        visual_params: Vec::new(),
                        height: 1.8,
                        hover: 0.0,
                    }),
                    teleport_flags: 0,
                    rights: Default::default(),
                    viewer_god: false,
                },
            )
            .unwrap()
            .wait()
            .await
            .unwrap();
        let adapter = SceneFeed {
            feed,
            viewer: agent,
            region_handle: 7,
            object_animations: Arc::default(),
            supports_pbr: Arc::default(),
            viewer_objects_cache: false,
            events: None,
        };

        let bytes: Vec<u8> = (0..2_500).map(|i| (i % 251) as u8).collect();
        frame
            .xfer_add_file("terrain-ish".to_owned(), bytes.clone())
            .unwrap();
        frame.frames().unwrap().wait().await.unwrap();

        // The request answers applied, and the start packet rides the feed.
        let reply = scene_call(
            &frame,
            agent,
            SceneCall::XferRequest {
                xfer_id: 100,
                file_name: "terrain-ish".to_owned(),
                task_throttle: 18_500,
                ping_ms: 20,
            },
        )
        .reply()
        .await
        .unwrap();
        assert!(matches!(reply, SceneReply::Applied));
        frame.frames().unwrap().wait().await.unwrap();
        let packets = adapter.take_avatar_packets(usize::MAX);
        assert_eq!(packets.len(), 1, "the stop-and-wait start burst");
        let ferroan_client::AvatarPacket::Xfer(message) = &packets[0] else {
            panic!("an xfer chunk");
        };
        assert_eq!(message.xfer_id.id, 100);
        assert_eq!(message.xfer_id.packet, 0);
        assert_eq!(
            message.data_packet.data,
            [&2_500_u32.to_le_bytes(), &bytes[0..1_000]].concat(),
            "the first packet carries the total length"
        );

        // The confirm walks the next packet out the same way.
        let reply = scene_call(
            &frame,
            agent,
            SceneCall::XferConfirm {
                xfer_id: 100,
                packet: 0,
            },
        )
        .reply()
        .await
        .unwrap();
        assert!(matches!(reply, SceneReply::Applied));
        frame.frames().unwrap().wait().await.unwrap();
        let packets = adapter.take_avatar_packets(usize::MAX);
        assert_eq!(packets.len(), 1);
        let ferroan_client::AvatarPacket::Xfer(message) = &packets[0] else {
            panic!("an xfer chunk");
        };
        assert_eq!(message.xfer_id.id, 100);
        assert_eq!(message.xfer_id.packet, 1);
        assert_eq!(message.data_packet.data, bytes[1_000..2_000].to_vec());

        // The abort ends the transfer: the ack that follows finds nothing
        // and nothing rides the feed.
        let reply = scene_call(&frame, agent, SceneCall::XferAbort { xfer_id: 100 })
            .reply()
            .await
            .unwrap();
        assert!(matches!(reply, SceneReply::Applied));
        let reply = scene_call(
            &frame,
            agent,
            SceneCall::XferConfirm {
                xfer_id: 100,
                packet: 1,
            },
        )
        .reply()
        .await
        .unwrap();
        assert!(matches!(reply, SceneReply::Applied));
        frame.frames().unwrap().wait().await.unwrap();
        assert!(
            adapter.take_avatar_packets(usize::MAX).is_empty(),
            "the aborted transfer sends nothing"
        );
    }

    /// P3.61 (Q181): the feed's `SendAgentAlertMessage` turn — the viewer's
    /// own agent id, the "/" the method prepends (`LLClientView.cs` 3237),
    /// not modal, and the dialog body the frame carried.
    #[test]
    fn the_scene_feed_stamps_the_agent_alert_with_the_viewer_and_the_slash() {
        let frame = TerrainFrame::start_without_map().unwrap();
        let viewer = Uuid::from_u128(98);
        let feed = frame.new_feed();
        feed.send_avatar_packet(ferroan_scene::AvatarPacket::AgentAlert(
            "Object was too complex to be made physical: (4 of 3 convex hulls)".to_owned(),
        ));
        let scene_feed = SceneFeed {
            viewer,
            object_animations: Arc::default(),
            supports_pbr: Arc::default(),
            viewer_objects_cache: false,
            feed,
            region_handle: 77,
            events: None,
        };
        let packets = scene_feed.take_avatar_packets(usize::MAX);
        assert_eq!(packets.len(), 1);
        let ferroan_client::AvatarPacket::AgentAlert(alert) = &packets[0] else {
            panic!("an AgentAlertMessage");
        };
        assert_eq!(alert.agent_data.agent_id, viewer);
        assert!(!alert.alert_data.modal);
        assert_eq!(
            ferroan_protocol::field_str(&alert.alert_data.message),
            "/Object was too complex to be made physical: (4 of 3 convex hulls)"
        );
    }

    #[test]
    fn the_scene_feed_writes_another_avatars_packets() {
        let frame = TerrainFrame::start_without_map().unwrap();
        let feed = frame.new_feed();
        let agent = Uuid::from_u128(90);
        let look = Arc::new(ferroan_scene::AvatarLook {
            first_name: "Chat".to_string(),
            last_name: "Bot".to_string(),
            title: String::new(),
            visual_params: vec![7, 8],
            texture: vec![1; 64],
            height: 1.8,
            hover: 0.0,
        });
        let link = ferroan_scene::ViewerLink {
            feed: frame.new_feed(),
            seeds_sent: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            circuit_open: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            look: Arc::clone(&look),
            teleport_flags: 1 << 7,
            rights: ferroan_scene::DeleteRights::default(),
            viewer_god: false,
        };
        let watcher = Uuid::from_u128(91);
        let watcher_link = ferroan_scene::ViewerLink {
            feed: Arc::clone(&feed),
            seeds_sent: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            circuit_open: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            look: Arc::clone(&look),
            teleport_flags: 1 << 7,
            rights: ferroan_scene::DeleteRights::default(),
            viewer_god: false,
        };
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        runtime.block_on(async {
            frame
                .attach(watcher, watcher_link)
                .unwrap()
                .wait()
                .await
                .unwrap();
            let local_id = frame.attach(agent, link).unwrap().wait().await.unwrap();
            let pose = ferroan_scene::Presence {
                position: [100.0, 120.0, 22.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                velocity: [0.0; 3],
                control_flags: 0,
                draw_distance: 255.0,
            };
            frame
                .arrive(agent, pose, [1.0, 0.0, 0.0])
                .unwrap()
                .wait()
                .await
                .unwrap();
            frame.remove(agent).unwrap().wait().await.unwrap();
            let scene_feed = SceneFeed {
                viewer: watcher,
                object_animations: Arc::default(),
                supports_pbr: Arc::default(),
                viewer_objects_cache: false,
                feed,
                region_handle: 77,
                events: None,
            };
            let packets = scene_feed.take_avatar_packets(usize::MAX);
            assert_eq!(packets.len(), 4);
            let ferroan_client::AvatarPacket::Full(update) = &packets[0] else {
                panic!("the full update comes first");
            };
            assert_eq!(update.region_data.region_handle, 77);
            let block = &update.object_data[0];
            assert_eq!(block.id, local_id);
            assert_eq!(block.full_id, agent);
            assert_eq!(block.scale.z, 1.8);
            assert!(
                String::from_utf8_lossy(&block.name_value)
                    .contains("FirstName STRING RW SV Chat\n")
            );
            assert_eq!(&block.object_data[16..20], &100.0f32.to_le_bytes());
            let ferroan_client::AvatarPacket::Appearance(appearance) = &packets[1] else {
                panic!("the appearance follows");
            };
            assert_eq!(appearance.sender.id, agent);
            assert_eq!(appearance.visual_param.len(), 2);
            let ferroan_client::AvatarPacket::Animation(animation) = &packets[2] else {
                panic!("the animations follow");
            };
            assert_eq!(animation.sender.id, agent);
            assert_eq!(animation.animation_list.len(), 1);
            assert_eq!(
                animation.animation_list[0].anim_id,
                Uuid::from_u128(0x2408fe9e_df1d_1d7d_f4ff_1384fa7b350f)
            );
            assert_eq!(animation.animation_list[0].anim_sequence_id, 1);
            assert!(animation.animation_source_list.is_empty());
            let ferroan_client::AvatarPacket::Kill(kill) = &packets[3] else {
                panic!("the kill comes last");
            };
            assert_eq!(kill.object_data[0].id, local_id);
        });
    }

    /// The region's `SceneFeed` copies the seat group's root local id from the
    /// scene's seated avatar block into the viewer's update, as
    /// `LLClientView.cs` 7537–7541 reads `ParentPart.ParentGroup.LocalId`. The
    /// scene produces this block for a real sit and the client encodes
    /// `parent_id` into the block, each asserted in its own crate; this is the
    /// pass-through between them, so a `parent_id` that a literal `0` replaces
    /// fails here.
    #[test]
    fn the_scene_feed_carries_a_seated_avatars_seat_group_root() {
        let frame = TerrainFrame::start_without_map().unwrap();
        let feed = frame.new_feed();
        let agent = Uuid::from_u128(62918);
        let look = Arc::new(ferroan_scene::AvatarLook {
            first_name: "Sitter".to_string(),
            last_name: "Npc".to_string(),
            title: String::new(),
            visual_params: Vec::new(),
            texture: Vec::new(),
            height: 1.8,
            hover: 0.0,
        });
        // The seated block the scene's sit test produces: the group-local offset
        // and the seat's tilted rotation, with the seat group's root local id as
        // the parent rather than the zero of a standing avatar.
        let seated = ferroan_scene::AvatarFull {
            agent,
            local_id: 200,
            look: Arc::clone(&look),
            collision_plane: [0.0, 0.0, 0.0, 1.0],
            position: [0.0, 0.035_355_34, 1.364_644_7],
            velocity: [0.0; 3],
            rotation: [0.382_683_4, 0.0, 0.0, 0.923_879_5],
            parent: 112,
        };
        feed.send_avatar_packet(ferroan_scene::AvatarPacket::Full(seated));
        let scene_feed = SceneFeed {
            viewer: Uuid::from_u128(91),
            object_animations: Arc::default(),
            supports_pbr: Arc::default(),
            viewer_objects_cache: false,
            feed,
            region_handle: 77,
            events: None,
        };
        let packets = scene_feed.take_avatar_packets(usize::MAX);
        assert_eq!(packets.len(), 1);
        let ferroan_client::AvatarPacket::Full(update) = &packets[0] else {
            panic!("the seated avatar's full update");
        };
        assert_eq!(
            update.object_data[0].parent_id, 112,
            "the seat group's root local id reaches the viewer"
        );
    }

    /// Q198a: the seated parent rides the bridge. A full update whose
    /// `AvatarFull.parent` is a linkset root's local id reaches the wire
    /// block's `ParentID` field (`CreateAvatarUpdateBlock` 7537-7541) through
    /// `take_avatar_packets`: dropping the `parent: full.parent` copy would
    /// leave the block's default 0 and this test red.
    #[test]
    fn the_seated_parent_rides_the_bridge_into_the_block() {
        let feed = Arc::new(ferroan_scene::terse::ViewerFeed::new(
            ferroan_scene::terse::AvatarBoard::default(),
        ));
        let look = ferroan_scene::AvatarLook {
            first_name: "Seated".to_string(),
            last_name: "Resident".to_string(),
            title: String::new(),
            visual_params: vec![7, 8],
            texture: vec![1; 64],
            height: 1.9,
            hover: 0.0,
        };
        feed.send_avatar_packet(ferroan_scene::AvatarPacket::Full(
            ferroan_scene::AvatarFull {
                agent: Uuid::from_u128(90),
                local_id: 77,
                look: Arc::new(look),
                collision_plane: [0.0, 0.0, 0.0, 1.0],
                // A seated block's position is the group-relative seat offset.
                position: [0.0, 0.0, 1.05],
                velocity: [0.0; 3],
                rotation: [0.0, 0.0, 0.0, 1.0],
                parent: 5,
            },
        ));
        let scene_feed = SceneFeed {
            object_animations: Arc::default(),
            supports_pbr: Arc::default(),
            viewer_objects_cache: false,
            viewer: Uuid::from_u128(91),
            feed,
            region_handle: 77,
            events: None,
        };
        let packets = scene_feed.take_avatar_packets(1);
        assert_eq!(packets.len(), 1);
        let ferroan_client::AvatarPacket::Full(update) = &packets[0] else {
            panic!("the full update comes through, got {:?}", packets[0]);
        };
        assert_eq!(update.object_data[0].parent_id, 5);
    }

    fn override_list(faces: &[(u8, &str)]) -> ferroan_scene::RenderMaterials {
        ferroan_scene::RenderMaterials {
            overrides: Some(
                faces
                    .iter()
                    .map(|(te_index, data)| ferroan_scene::MaterialOverride {
                        te_index: *te_index,
                        data: (*data).to_owned(),
                    })
                    .collect(),
            ),
        }
    }

    fn material_scene() -> (ferroan_scene::ObjectGroup, Uuid, Uuid, Uuid) {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../fixtures/regionstore/objects-xml.json"
        ))
        .unwrap();
        let mut group =
            ferroan_scene::from_xml2(fixture["groups"][1]["xml2"].as_str().unwrap()).unwrap();
        group.parts.truncate(1);
        group.parts[0].shape.pcode = 9;
        group.parts[0].shape.extra_params = vec![0];
        group.parts[0].animations = None;
        group.parts[0].shape.materials = Some(override_list(&[
            (0, "{'bc':[r1,r0,r0,r1]}"),
            (2, "{'ds':1}"),
        ]));
        let root = group.parts[0].uuid;
        let mut tree = group.parts[0].clone();
        tree.uuid = Uuid::from_u128(0x6500_0000_0000_4000_8000_0000_0000_0003);
        tree.link_num = 2;
        tree.shape.pcode = 255;
        tree.shape.materials = Some(override_list(&[(0, "{'tree':1}")]));
        let tree_id = tree.uuid;
        let mut probe = group.parts[0].clone();
        probe.uuid = Uuid::from_u128(0x6500_0000_0000_4000_8000_0000_0000_0006);
        probe.link_num = 3;
        probe.shape.pcode = 9;
        probe.shape.extra_params = vec![1, 0x90, 0, 9, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        probe.shape.materials = Some(override_list(&[(0, "{'probe':1}")]));
        let probe_id = probe.uuid;
        group.parts.push(tree);
        group.parts.push(probe);
        (group, root, tree_id, probe_id)
    }

    async fn delivered(
        group: ferroan_scene::ObjectGroup,
        pbr: bool,
    ) -> (Vec<(Uuid, u8, u32)>, Vec<String>) {
        use ferroan_protocol::msgs::{GenericStreamingMessage, ObjectUpdate};

        let frame = TerrainFrame::with_objects(None, Arc::new(vec![group]), None).unwrap();
        let viewer = Uuid::from_u128(91);
        let feed = frame.new_feed();
        frame
            .attach(
                viewer,
                ferroan_scene::ViewerLink {
                    feed: Arc::clone(&feed),
                    seeds_sent: Arc::new(true.into()),
                    circuit_open: Arc::new(true.into()),
                    look: Arc::new(ferroan_scene::AvatarLook {
                        first_name: "Test".into(),
                        last_name: "User".into(),
                        title: String::new(),
                        texture: Vec::new(),
                        visual_params: Vec::new(),
                        height: 1.8,
                        hover: 0.0,
                    }),
                    teleport_flags: 1 << 7,
                    rights: ferroan_scene::DeleteRights::default(),
                    viewer_god: false,
                },
            )
            .unwrap()
            .wait()
            .await
            .unwrap();
        let pose = ferroan_scene::Presence {
            position: [128.0, 128.0, 25.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            velocity: [0.0; 3],
            control_flags: 0,
            draw_distance: 255.0,
        };
        frame
            .post_login(viewer, pose, uuid::Uuid::nil())
            .unwrap()
            .wait()
            .await
            .unwrap();
        frame
            .arrive(viewer, pose, [1.0, 0.0, 0.0])
            .unwrap()
            .wait()
            .await
            .unwrap();
        frame.handshake_reply(viewer, 0x7).unwrap();
        let wake = feed.wake();
        tokio::time::timeout(Duration::from_secs(5), async {
            while !feed.has_updates() {
                wake.notified().await;
            }
        })
        .await
        .unwrap();
        frame.frames().unwrap().wait().await.unwrap();
        let scene_feed = SceneFeed {
            feed,
            viewer,
            region_handle: 7,
            object_animations: Arc::default(),
            supports_pbr: Arc::new(pbr.into()),
            viewer_objects_cache: false,
            events: None,
        };
        let ferroan_client::TaskPackets {
            full, materials, ..
        } = ferroan_client::TaskBatch::drain(&scene_feed, 7, 0, 8);
        let mut parts = Vec::new();
        for body in full {
            let mut wire = vec![0xc0, 0, 0, 0, 1, 0];
            wire.extend(body);
            let packet = ferroan_protocol::parse_packet(&wire)
                .unwrap()
                .decode::<ObjectUpdate>()
                .unwrap();
            for block in packet.object_data {
                if block.p_code != 47 {
                    parts.push((block.full_id, block.p_code, block.id));
                }
            }
        }
        let mut notes = Vec::new();
        for body in materials {
            assert_eq!(body[0], 31);
            let message = GenericStreamingMessage::decode(&body[1..]).unwrap();
            assert_eq!(message.method_data.method, 16757);
            notes.push(String::from_utf8(message.data_block.data).unwrap());
        }
        (parts, notes)
    }

    #[tokio::test]
    async fn a_pbr_viewer_gets_material_overrides_for_an_ordinary_part_only() {
        let (group, root, tree, probe) = material_scene();
        let (parts, notes) = delivered(group, true).await;
        let local = parts.iter().find(|part| part.0 == root).unwrap().2;
        assert!(parts.iter().any(|part| part.0 == tree && part.1 == 255));
        assert!(parts.iter().any(|part| part.0 == probe && part.1 == 9));
        assert_eq!(
            notes,
            vec![format!(
                "{{'id':i{local},'te':[i0,i2],'od':[{{'bc':[r1,r0,r0,r1]}},{{'ds':1}}]}}"
            )]
        );

        let (mut group, root, _, _) = material_scene();
        group.parts.truncate(1);
        group.parts[0].shape.materials = Some(ferroan_scene::RenderMaterials {
            overrides: Some(vec![ferroan_scene::MaterialOverride {
                te_index: 0,
                data: "a".repeat(5000),
            }]),
        });
        let (parts, notes) = delivered(group, true).await;
        assert!(parts.iter().any(|part| part.0 == root));
        assert!(notes.is_empty());

        let (group, root, _, _) = material_scene();
        let (parts, notes) = delivered(group, false).await;
        assert!(parts.iter().any(|part| part.0 == root));
        assert!(notes.is_empty());
    }

    /// A stored row with restrict pushing and object bonus 2 reaches the
    /// parcel region. `InitialLand` is posted for that agent.
    #[tokio::test]
    async fn a_stored_row_sets_push_override_and_bonus_and_initial_land_uses_the_agent() {
        let dir = ferroan_testkit::TempDir::new("ferroan-region-parcel");
        let path = dir.path().join("settings.db");
        std::fs::copy(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/regionstore/settings.db"),
            &path,
        )
        .unwrap();
        let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", path.display()))
            .await
            .unwrap();
        let updated = sqlx::query(
            "UPDATE regionsettings SET object_bonus = 2.0, restrict_pushing = 1 \
             WHERE lower(regionUUID) = '11111111-1111-1111-1111-111111111111'",
        )
        .execute(&pool)
        .await
        .unwrap()
        .rows_affected();
        ferroan_db::close_sqlx_pool(&pool).await;
        assert_eq!(updated, 1);

        let server = ferroan_config::Config::parse(
            "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n\
             [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
             [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
             [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
             [Map]\nGenerateMaptiles=false\n",
        )
        .unwrap();
        let regions = ferroan_config::Config::parse(
            "[Ferroan Test]\nRegionUUID=11111111-1111-1111-1111-111111111111\n\
             Location=1000,1001\nInternalAddress=127.0.0.1\nInternalPort=9100\n\
             ExternalHostName=127.0.0.1\nMaxPrims=22000\n",
        )
        .unwrap();
        let mut config = RegionConfig::from_configs(&server, &regions).unwrap();
        assert_eq!(config.object_capacity, 22_000);
        config.object_store = Some(ferroan_region::config::ObjectStore {
            connection: format!("Data Source={};Version=3", path.display()),
            kind: ferroan_scene::ObjectStoreKind::Sqlite,
        });
        let settings = load_stored_settings(&mut config).await.unwrap().unwrap();
        assert!(settings.restrict_pushing);
        assert_eq!(settings.object_bonus, 2.0);
        let estate = ferroan_scene::EstateAccess {
            owner: None,
            managers: Vec::new(),
            tax_free: false,
            allow_environment_override: true,
            allow_landmark: true,
            allow_set_home: false,
            allow_voice: true,
            block_dwell: false,
            reset_home_on_teleport: true,
            deny_minors: false,
            deny_anonymous: false,
        };
        let region = parcel_region(&config, Some(settings.as_ref()), Some(&estate));
        assert_eq!(region.object_bonus, 2.0);
        assert_eq!(region.object_capacity, 22_000);
        assert_eq!(region.region_flags & (1 << 22), 1 << 22);
        assert_eq!(region.region_flags & (1 << 9), 1 << 9);
        assert!(!region.tax_free);
        // The report's own word reads the same two rows: the estate's
        // `ResetHomeOnTeleport` and the missing `AllowSetHome`, and the stored
        // `RestrictPushing` as `RestrictPushObject`.
        let stats_flags =
            ferroan_scene::estate_region_flags(Some(settings.as_ref()), Some(&estate));
        assert_eq!(stats_flags & (1 << 3), 1 << 3);
        assert_eq!(stats_flags & (1 << 2), 0);
        assert_eq!(stats_flags & (1 << 22), 1 << 22);
        assert_eq!(stats_flags & (1 << 28), 1 << 28);

        let parcels =
            ferroan_scene::parcels::open_parcels(None, config.id, [256, 256], Uuid::nil())
                .await
                .unwrap();
        let frame = TerrainFrame::start_region(None, Some(parcels)).unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let record = Arc::clone(&seen);
        frame
            .set_parcel_sender(Arc::new(move |agent, _element| {
                record.lock().unwrap().push(agent);
            }))
            .unwrap()
            .wait()
            .await
            .unwrap();
        let agent = Uuid::from_u128(0x61c1);
        frame
            .arrive(
                agent,
                ferroan_scene::Presence {
                    position: [128.0, 128.0, 25.0],
                    rotation: [0.0, 0.0, 0.0, 1.0],
                    velocity: [0.0, 0.0, 0.0],
                    control_flags: 0,
                    draw_distance: 64.0,
                },
                [1.0, 0.0, 0.0],
            )
            .unwrap()
            .wait()
            .await
            .unwrap();
        scene_call(&frame, agent, SceneCall::InitialLand)
            .reply()
            .await
            .unwrap();
        assert_eq!(seen.lock().unwrap().as_slice(), &[agent]);
    }

    /// Q614 (P5.36a), end to end through the real circuit: an
    /// `EconomyDataRequest` on an open circuit answers the shipped
    /// `EconomyData` packet (Low(25), reliable, zero-coded), and a matching
    /// `MoneyBalanceRequest` answers the zero-balance `MoneyBalanceReply`
    /// (Low(314), reliable, zero-coded).
    #[tokio::test]
    async fn the_money_module_answers_on_an_open_circuit() {
        use ferroan_protocol::PacketFlags;
        use ferroan_protocol::msgs::{
            EconomyData, EconomyDataRequest, MoneyBalanceReply, MoneyBalanceRequest,
        };

        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let mut harness = Harness::with_scene(
            false,
            false,
            false,
            None,
            Duration::from_secs(120),
            Some(Arc::clone(&frame)),
            GodAccount::plain(),
        )
        .await;
        let expect = harness.admit(false, false).await;
        let socket = open(&harness, expect).await;
        movement(&socket, expect, 2).await;
        wait_arrival(&socket).await;

        send(&socket, &EconomyDataRequest::default(), 3).await;
        let data = tokio::time::timeout(Duration::from_secs(3), async {
            let mut bytes = [0; 4096];
            loop {
                let len = socket.recv(&mut bytes).await.unwrap();
                let packet = parse_packet(&bytes[..len]).unwrap();
                if packet.id == EconomyData::ID {
                    assert_ne!(
                        packet.flags & PacketFlags::RELIABLE,
                        0,
                        "SendEconomyData sets the packet reliable (LLClientView.cs 3062-3088)"
                    );
                    return packet.decode::<EconomyData>().unwrap();
                }
            }
        })
        .await
        .expect("the economy packet");
        assert_eq!(data.info.object_capacity, 15_000);
        assert_eq!(data.info.object_count, 0);
        assert_eq!(data.info.price_upload, 0);
        assert_eq!(data.info.price_group_create, -1);
        assert_eq!(data.info.price_public_object_decay, 4);

        let transaction = Uuid::from_u128(0xF709);
        let mut request = MoneyBalanceRequest::default();
        request.agent_data.agent_id = expect.agent_id;
        request.agent_data.session_id = expect.session_id;
        request.money_data.transaction_id = transaction;
        send(&socket, &request, 4).await;
        let reply = tokio::time::timeout(Duration::from_secs(3), async {
            let mut bytes = [0; 4096];
            loop {
                let len = socket.recv(&mut bytes).await.unwrap();
                let packet = parse_packet(&bytes[..len]).unwrap();
                if packet.id == MoneyBalanceReply::ID {
                    assert_ne!(
                        packet.flags & PacketFlags::RELIABLE,
                        0,
                        "SendMoneyBalance sets the packet reliable (LLClientView.cs 2320-2338)"
                    );
                    return packet.decode::<MoneyBalanceReply>().unwrap();
                }
            }
        })
        .await
        .expect("the balance reply");
        assert_eq!(reply.money_data.agent_id, expect.agent_id);
        assert_eq!(reply.money_data.transaction_id, transaction);
        assert!(reply.money_data.transaction_success);
        assert_eq!(reply.money_data.money_balance, 0);
        assert!(reply.money_data.description.is_empty());
        harness.finish().await.unwrap();
    }

    /// `LLUDPServer` drops a `MoneyBalanceRequest` whose `AgentData` ids
    /// disagree with the circuit's before the module sees it (1327-1330,
    /// `NeedValidateIDs`): the mismatch produces neither the module's alert
    /// nor a reply, and the matching request sent after it still answers.
    #[tokio::test]
    async fn a_mismatched_money_balance_request_never_reaches_the_module() {
        use ferroan_protocol::msgs::{AlertMessage, MoneyBalanceReply, MoneyBalanceRequest};

        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let mut harness = Harness::with_scene(
            false,
            false,
            false,
            None,
            Duration::from_secs(120),
            Some(Arc::clone(&frame)),
            GodAccount::plain(),
        )
        .await;
        let expect = harness.admit(false, false).await;
        let socket = open(&harness, expect).await;
        movement(&socket, expect, 2).await;
        wait_arrival(&socket).await;

        let transaction = Uuid::from_u128(0xF70A);
        let mut mismatched = MoneyBalanceRequest::default();
        mismatched.agent_data.agent_id = Uuid::from_u128(0xDEAD);
        mismatched.agent_data.session_id = expect.session_id;
        mismatched.money_data.transaction_id = transaction;
        send(&socket, &mismatched, 3).await;
        let mut matching = MoneyBalanceRequest::default();
        matching.agent_data.agent_id = expect.agent_id;
        matching.agent_data.session_id = expect.session_id;
        matching.money_data.transaction_id = transaction;
        send(&socket, &matching, 4).await;

        let reply = tokio::time::timeout(Duration::from_secs(3), async {
            let mut bytes = [0; 4096];
            let mut alerts = 0;
            let mut strangers = 0;
            loop {
                let len = socket.recv(&mut bytes).await.unwrap();
                let packet = parse_packet(&bytes[..len]).unwrap();
                if packet.id == AlertMessage::ID {
                    alerts += 1;
                } else if packet.id == MoneyBalanceReply::ID {
                    let decoded = packet.decode::<MoneyBalanceReply>().unwrap();
                    if decoded.money_data.transaction_id == transaction {
                        assert_eq!(alerts, 0, "the dropped request produced no alert");
                        assert_eq!(strangers, 0, "the dropped request produced no reply");
                        return decoded;
                    }
                    strangers += 1;
                }
            }
        })
        .await
        .expect("the matching reply");
        assert_eq!(reply.money_data.money_balance, 0);
        harness.finish().await.unwrap();
    }

    /// A module the `[Economy]` section does not name registers nothing:
    /// both requests travel the real circuit and answer no economy packet,
    /// no balance reply and no alert. The ini half is `config.rs`'s; the
    /// region installs the resolved section at load (`load_terrain`), and
    /// this test swaps the frame's module for the disabled one the same way
    /// the load would have.
    #[tokio::test]
    async fn a_disabled_money_module_sends_nothing_on_an_open_circuit() {
        use ferroan_protocol::msgs::{
            AlertMessage, EconomyData, EconomyDataRequest, MoneyBalanceReply, MoneyBalanceRequest,
        };

        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let mut harness = Harness::with_scene(
            false,
            false,
            false,
            None,
            Duration::from_secs(120),
            Some(Arc::clone(&frame)),
            GodAccount::plain(),
        )
        .await;
        let expect = harness.admit(false, false).await;
        frame
            .set_money_config(ferroan_scene::money::MoneyModuleConfig {
                enabled: false,
                ..Default::default()
            })
            .unwrap()
            .wait()
            .await
            .unwrap();
        let socket = open(&harness, expect).await;
        movement(&socket, expect, 2).await;
        wait_arrival(&socket).await;

        send(&socket, &EconomyDataRequest::default(), 3).await;
        let mut request = MoneyBalanceRequest::default();
        request.agent_data.agent_id = expect.agent_id;
        request.agent_data.session_id = expect.session_id;
        request.money_data.transaction_id = Uuid::from_u128(0xF70B);
        send(&socket, &request, 4).await;

        let mut money = Vec::new();
        let _ = tokio::time::timeout(Duration::from_secs(2), async {
            let mut bytes = [0; 4096];
            loop {
                let len = socket.recv(&mut bytes).await.unwrap();
                let packet = parse_packet(&bytes[..len]).unwrap();
                if packet.id == EconomyData::ID
                    || packet.id == MoneyBalanceReply::ID
                    || packet.id == AlertMessage::ID
                {
                    money.push(packet.id);
                    break;
                }
            }
        })
        .await;
        assert!(
            money.is_empty(),
            "a disabled module answered with {money:?}"
        );
        harness.finish().await.unwrap();
    }

    /// Q615: the pay price answer travels the real circuit. A
    /// `RequestPayPrice` for a stored part answers a `PayPriceReply` carrying
    /// the root part's pay price and the requested id (`requestPayPrice`
    /// 667–680 over `SendPayPrice` 2339–2371). A request for an unknown id
    /// gets nothing — the part is missing (674–676).
    #[tokio::test]
    async fn a_pay_price_request_answers_on_an_open_circuit() {
        use ferroan_protocol::msgs::{PayPriceReply, RequestPayPrice};

        let part_uuid = Uuid::from_u128(0x6150_0007);
        let mut part = ferroan_scene::blank_part();
        part.uuid = part_uuid;
        part.pay_price = [100, 200, 300, 400, 500];
        part.shape.pcode = 9;
        part.shape.scale = [1.0, 1.0, 1.0];
        let groups = Arc::new(vec![ferroan_scene::ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part],
        }]);
        let frame = Arc::new(TerrainFrame::with_objects(None, groups, None).unwrap());
        let mut harness = Harness::with_scene(
            false,
            false,
            false,
            None,
            Duration::from_secs(120),
            Some(Arc::clone(&frame)),
            GodAccount::plain(),
        )
        .await;
        let expect = harness.admit(false, false).await;
        let socket = open(&harness, expect).await;
        movement(&socket, expect, 2).await;
        wait_arrival(&socket).await;

        let mut request = RequestPayPrice::default();
        request.object_data.object_id = part_uuid;
        send(&socket, &request, 3).await;

        let reply = tokio::time::timeout(Duration::from_secs(3), async {
            let mut bytes = [0; 4096];
            loop {
                let len = socket.recv(&mut bytes).await.unwrap();
                let packet = parse_packet(&bytes[..len]).unwrap();
                if packet.id == PayPriceReply::ID {
                    return packet.decode::<PayPriceReply>().unwrap();
                }
            }
        })
        .await
        .expect("the pay price reply");
        assert_eq!(reply.object_data.object_id, part_uuid);
        assert_eq!(reply.object_data.default_pay_price, 100);
        let buttons: Vec<i32> = reply.button_data.iter().map(|b| b.pay_button).collect();
        assert_eq!(buttons, [200, 300, 400, 500]);

        // An unknown id: the part is missing, and nothing is sent. The
        // first reply is reliable and this socket never acks, so its
        // rewrites keep arriving; only a reply carrying the missing id
        // would be an answer to the second request.
        let missing_uuid = Uuid::from_u128(0x9999);
        let mut missing = RequestPayPrice::default();
        missing.object_data.object_id = missing_uuid;
        send(&socket, &missing, 4).await;
        let mut answered = Vec::new();
        let _ = tokio::time::timeout(Duration::from_secs(2), async {
            let mut bytes = [0; 4096];
            loop {
                let len = socket.recv(&mut bytes).await.unwrap();
                let packet = parse_packet(&bytes[..len]).unwrap();
                if packet.id == PayPriceReply::ID {
                    let decoded = packet.decode::<PayPriceReply>().unwrap();
                    if decoded.object_data.object_id == missing_uuid {
                        answered.push(missing_uuid);
                        break;
                    }
                }
            }
        })
        .await;
        assert!(answered.is_empty(), "a missing part answered");
        harness.finish().await.unwrap();
    }

    /// Counts the bridge's account lookups and answers each one with a fixed
    /// `Option`, so a test can tell the `Unknown`/`Unknown` answer from a
    /// lookup that never happened. The test keeps the counter's `Arc` and
    /// hands the fake to the bridge as its own.
    struct CountingNames {
        lookups: Arc<AtomicUsize>,
        answer: Option<UserName>,
    }

    impl CountingNames {
        fn named(answer: Option<UserName>) -> Self {
            Self {
                lookups: Arc::new(AtomicUsize::new(0)),
                answer,
            }
        }
    }

    impl NameSource for CountingNames {
        fn account(&self, _id: Uuid) -> ferroan_client::NameFuture {
            self.lookups.fetch_add(1, Ordering::SeqCst);
            Box::pin(std::future::ready(self.answer.clone()))
        }

        fn grid_user(&self, _id: Uuid) -> ferroan_client::NameFuture {
            Box::pin(std::future::ready(None))
        }
    }

    /// The `Chat` role the module's `MayChat` (261-265) tests: the seeded
    /// memberships carry no chat power, so a seed that expects a session to open
    /// adds one to East for agents one and two, whose roles are `Member` and
    /// `Owner`. The library's copy is in
    /// `crates/ferroan-region/src/group_chat/tests.rs`, which this binary's
    /// tests cannot reach.
    const CHAT_ROLE: &str = "\
INSERT INTO os_groups_roles(GroupID,RoleID,Name,Title,Powers)
VALUES ('00000000-0000-0000-0000-00000000000a','00000000-0000-0000-0000-000000000030','Chat','Chat',65536);
INSERT INTO os_groups_rolemembership(GroupID,RoleID,PrincipalID)
VALUES ('00000000-0000-0000-0000-00000000000a','00000000-0000-0000-0000-000000000030','00000000-0000-0000-0000-000000000001'),
       ('00000000-0000-0000-0000-00000000000a','00000000-0000-0000-0000-000000000030','00000000-0000-0000-0000-000000000002');";

    /// The seat the region harness gives its first viewer: a member of East
    /// holding the [`CHAT_ROLE`] role. The login fixture names
    /// `00000000-0000-4000-8000-000000000001`, which is neither of the library's
    /// two — those carry zeros where this carries `4000-8000` — and the
    /// committed seed stores no `os_groups_membership` row for it, so
    /// `MayChat` (261-265), which reads the membership through the connector,
    /// answers none and refuses the start. The seed derives
    /// `os_groups_rolemembership` from `os_groups_membership` with one `SELECT`
    /// that has run by the time this applies, so both tables are written here.
    /// The same id is the harness ini's `DefaultEstateOwnerUUID`, which is why
    /// the harness's viewer is its estate owner and a stranger to every group
    /// the fixture stores.
    const HARNESS_SEAT_ROLE: &str = "\
INSERT INTO os_groups_membership(GroupID,PrincipalID,SelectedRoleID)
VALUES ('00000000-0000-0000-0000-00000000000a','00000000-0000-4000-8000-000000000001','00000000-0000-0000-0000-000000000030');
INSERT INTO os_groups_rolemembership(GroupID,RoleID,PrincipalID)
VALUES ('00000000-0000-0000-0000-00000000000a','00000000-0000-0000-0000-000000000030','00000000-0000-4000-8000-000000000001');";

    /// The Q745 fixture store copied into `scratch` with the memberships seed
    /// applied over it, and the grid user fixture copied beside it, because the
    /// local service opens both pools (`GroupsServiceBase.cs` 36-37, 84-90).
    /// `chat` adds [`CHAT_ROLE`] and [`HARNESS_SEAT_ROLE`], the chat power for
    /// the agents each kind of test seats. Returns the two database paths, which
    /// the caller names in the config it builds; `scratch` outlives them, and
    /// the client opened over them holds both files open until it is closed.
    async fn seeded_store(
        scratch: &ferroan_testkit::TempDir,
        chat: bool,
    ) -> (std::path::PathBuf, std::path::PathBuf) {
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let path = scratch.path().join("os_groups_Store.db");
        std::fs::copy(
            manifest.join("../../fixtures/db/sqlite/os_groups_Store.db"),
            &path,
        )
        .unwrap();
        let user = scratch.path().join("griduser.db");
        std::fs::copy(
            manifest.join("../../fixtures/db/sqlite/GridUserStore.db"),
            &user,
        )
        .unwrap();
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(
                sqlx::sqlite::SqliteConnectOptions::new()
                    .filename(&path)
                    .create_if_missing(false),
            )
            .await
            .unwrap();
        sqlx::raw_sql(include_str!("../../../fixtures/group-memberships/seed.sql"))
            .execute(&pool)
            .await
            .unwrap();
        if chat {
            sqlx::raw_sql(CHAT_ROLE).execute(&pool).await.unwrap();
            sqlx::raw_sql(HARNESS_SEAT_ROLE)
                .execute(&pool)
                .await
                .unwrap();
        }
        ferroan_db::close_sqlx_pool(&pool).await;
        (path, user)
    }

    /// A local groups client over the Q745 fixture store, seeded the way the
    /// `groups.rs` tests seed theirs: agent one is an East member, agent two
    /// holds East's owners role but has no principal row, and agent three is
    /// in no group. The scratch directory outlives the returned client, whose
    /// service holds both pools — the groups store and the grid user store,
    /// as the shipped `SQLiteStandalone.ini` names them — open until the
    /// caller closes it.
    async fn seeded_groups(scratch: &ferroan_testkit::TempDir) -> GroupsClient {
        let (path, user) = seeded_store(scratch, false).await;
        let mut config = Config::parse(
            "[Groups]\nEnabled=true\nModule=Groups Module V2\nServicesConnectorModule=Groups Local Service Connector\n",
        )
        .unwrap();
        config.set(
            "DatabaseService",
            "StorageProvider",
            "OpenSim.Data.SQLite.dll",
        );
        config.set(
            "Groups",
            "ConnectionString",
            &format!("Data Source={};Version=3", path.display()),
        );
        config.set("Groups", "Realm", "os_groups");
        config.set(
            "GridUserService",
            "ConnectionString",
            &format!("Data Source={};Version=3", user.display()),
        );
        GroupsClient::open(&config).await.unwrap()
    }

    /// The reply bytes the pinned `GroupsServiceRemoteConnector` got for the
    /// East member, read out of the Q745 recording rather than written down a
    /// second time (`fixtures/group-memberships/active-membership.json`), so the
    /// stub a gated harness serves is the C# service's own answer and not a
    /// round trip of this crate's reader. The pin is asserted here as `groups.rs`'s
    /// own reader asserts it, which is what makes a fixture moved to another
    /// revision fail the test that serves it rather than answer for one.
    fn recorded_membership_response() -> String {
        let recording: serde_json::Value = serde_json::from_str(include_str!(
            "../../../fixtures/group-memberships/active-membership.json"
        ))
        .unwrap();
        assert!(recording["pin"].as_str().unwrap().starts_with("7dbaf74dd6"));
        let member = &recording["agents"][0];
        assert_eq!(member["label"].as_str().unwrap(), "member");
        let request = member["remote"]["request"].as_str().unwrap();
        // The recording's own request is the shape [`is_arrival_membership_read`]
        // picks out, which is what ties that predicate to the C# connector and not
        // to a guess about it.
        assert!(request.contains("METHOD=GETMEMBERSHIP"));
        assert!(!request.contains("ALL=true"), "{request}");
        member["remote"]["response"].as_str().unwrap().to_owned()
    }

    /// Whether a recorded post is the membership read the arrival seat makes.
    ///
    /// `remote_active_membership` (`src/groups.rs` 1556-1568) sends `AgentID` and
    /// `RequestingAgentID` as the same agent and no `ALL` key, which is the form
    /// `fixtures/group-memberships/active-membership.json` records; the zero
    /// requester's form at 1534-1550 carries `ALL=true`. The region posts that one
    /// before a circuit is served, so a stub that parks on `METHOD=GETMEMBERSHIP`
    /// alone parks the startup read with it and no handshake ever goes out — which
    /// is how this witness first failed, three seconds into a `RegionHandshake`
    /// wait and with the arrival's read never made. The same predicate keeps the
    /// wait honest in the other direction: a poll that matched on `METHOD` alone
    /// would see the startup post, leave the loop at once and assert nothing about
    /// the read the fix added.
    fn is_arrival_membership_read(body: &str) -> bool {
        body.contains("METHOD=GETMEMBERSHIP") && !body.contains("ALL=true")
    }

    /// The shipped config leaves the module off: the bridge answers no group
    /// and no name lookup happens, as the handler table answers the 386 with
    /// no entry (`LLClientView.cs` 8568).
    #[tokio::test]
    async fn the_bridge_answers_no_group_without_the_module() {
        let names = CountingNames::named(Some(UserName::new("Known", "Resident")));
        let lookups = Arc::clone(&names.lookups);
        let source: Arc<dyn NameSource> = Arc::new(names);
        let result = agent_data_update(GroupsClient::default(), source, Uuid::from_u128(1))
            .reply()
            .await;
        assert!(matches!(result, Ok(SceneReply::Missing)));
        assert_eq!(lookups.load(Ordering::SeqCst), 0);
    }

    /// An agent in no group still gets the 387 with every field at its
    /// default, and the account-null branch — a miss reads as
    /// `Unknown`/`Unknown` — after the one lookup (`SendDataUpdate`,
    /// `GroupsModule.cs` 1608–1650).
    #[tokio::test]
    async fn the_bridge_answers_a_default_group_for_an_agent_in_no_group() {
        let scratch = ferroan_testkit::TempDir::new("ferroan-region-bridge");
        let groups = seeded_groups(&scratch).await;
        let names = CountingNames::named(None);
        let lookups = Arc::clone(&names.lookups);
        let source: Arc<dyn NameSource> = Arc::new(names);
        let result = agent_data_update(groups.clone(), source, Uuid::from_u128(3))
            .reply()
            .await
            .unwrap();
        let SceneReply::AgentDataUpdate(data) = result else {
            panic!("the agent in no group was not answered");
        };
        assert_eq!(data.first_name, "Unknown");
        assert_eq!(data.last_name, "Unknown");
        assert_eq!(data.active_group_id, Uuid::nil());
        assert!(data.group_name.is_empty());
        assert!(data.group_title.is_empty());
        assert_eq!(data.group_powers, 0);
        assert_eq!(lookups.load(Ordering::SeqCst), 1);
        groups.close().await;
        scratch.assert_removed();
    }

    /// A member reads the seeded group with the account name attached: the
    /// East membership the store answers and the name the `NameSource`
    /// gives, as `SendDataUpdate` reads both per request.
    #[tokio::test]
    async fn the_bridge_answers_the_seeded_group_with_the_account_name() {
        let scratch = ferroan_testkit::TempDir::new("ferroan-region-bridge");
        let groups = seeded_groups(&scratch).await;
        let names = CountingNames::named(Some(UserName::new("First", "Last")));
        let lookups = Arc::clone(&names.lookups);
        let source: Arc<dyn NameSource> = Arc::new(names);
        let result = agent_data_update(groups.clone(), source, Uuid::from_u128(1))
            .reply()
            .await
            .unwrap();
        let SceneReply::AgentDataUpdate(data) = result else {
            panic!("the East member was not answered");
        };
        assert_eq!(data.active_group_id, Uuid::from_u128(10));
        assert_eq!(data.group_name, "East");
        assert_eq!(data.group_title, "Member");
        assert_eq!(data.group_powers, 33554440);
        assert_eq!(data.first_name, "First");
        assert_eq!(data.last_name, "Last");
        assert_eq!(lookups.load(Ordering::SeqCst), 1);
        groups.close().await;
        scratch.assert_removed();
    }

    /// A groups read that fails at runtime refuses the bridge before any name
    /// lookup: the circuit logs the failure and sends no 387, as C#'s thrown
    /// read leaves the handler. The service opened — it holds its pools and
    /// `registered()` is true — and the failure is the store refusing the
    /// read: the principals table is dropped under the opened client, so the
    /// active-membership read answers a store error. A store that cannot open
    /// at all stops startup before the bridge runs
    /// (`GroupsClient::open`, covered in `groups.rs`).
    #[tokio::test]
    async fn the_bridge_refuses_when_a_groups_read_fails() {
        let scratch = ferroan_testkit::TempDir::new("ferroan-region-bridge");
        let groups = seeded_groups(&scratch).await;
        assert!(groups.registered());
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(
                sqlx::sqlite::SqliteConnectOptions::new()
                    .filename(scratch.path().join("os_groups_Store.db"))
                    .create_if_missing(false),
            )
            .await
            .unwrap();
        sqlx::raw_sql("DROP TABLE os_groups_principals")
            .execute(&pool)
            .await
            .unwrap();
        ferroan_db::close_sqlx_pool(&pool).await;
        let names = CountingNames::named(None);
        let lookups = Arc::clone(&names.lookups);
        let source: Arc<dyn NameSource> = Arc::new(names);
        let result = agent_data_update(groups.clone(), source, Uuid::from_u128(1))
            .reply()
            .await;
        assert!(matches!(result, Err(SceneRefused)));
        assert_eq!(lookups.load(Ordering::SeqCst), 0);
        groups.close().await;
        scratch.assert_removed();
    }

    /// The configuration behind the staff gate the (351) bridge reads. The
    /// permissions module is the default and server-side object permissions are
    /// on, so the gate is `Enforce` and `is_administrator` is the module's own
    /// handler (`config.rs`); `extra` names the three god keys the
    /// override's second half reads.
    fn staff_config(extra: &str) -> RegionConfig {
        let server = Config::parse(&format!(
            "[Network]\nbind_ip_address=127.0.0.1\nhttp_listener_port=9000\n\
             [GridService]\nGridServerURI=http://127.0.0.1:9000\n\
             [PresenceService]\nPresenceServerURI=http://127.0.0.1:9000\n\
             [GridUserService]\nGridUserServerURI=http://127.0.0.1:9000\n\
             [Map]\nGenerateMaptiles=false\n\
             [Permissions]\nserverside_object_permissions=true\n{extra}"
        ))
        .unwrap();
        let regions = Config::parse(
            "[Fixture Region]\nRegionUUID=00000000-0000-0000-0000-000000000007\n\
             Location=1000,1000\nInternalAddress=127.0.0.1\nInternalPort=9000\n\
             ExternalHostName=127.0.0.1\n",
        )
        .unwrap();
        RegionConfig::from_configs(&server, &regions).unwrap()
    }

    /// The gate for the profile's ordinary path: no grid god, no estate owner
    /// and no automatic viewer god, so `is_administrator` answers false for
    /// every agent and the override at 11923-11933 never fires.
    fn plain_staff() -> StaffGate {
        StaffGate::from_config(&staff_config(""))
    }

    /// The gate for the override: grid gods allowed and the viewer level filled
    /// from the rights level automatically, the pair `viewer_ui_god` reads
    /// (`staff.rs`), with the agent's level remembered first so
    /// `god_level` reads the cache and makes no account request.
    fn god_staff(agent: Uuid) -> StaffGate {
        let gate =
            StaffGate::from_config(&staff_config("allow_grid_gods=true\nautomatic_gods=true\n"));
        gate.note_level(agent, ferroan_region::staff::GOD_USER_LEVEL);
        gate
    }

    /// East's enrolment fee and open-enrolment flag, named so the override is
    /// observable rather than reading the fixture's own defaults: a member reads
    /// the stored 250 and the override's zero is a difference, and
    /// `OpenEnrollment` starts false so the override's `true` is one too
    /// (`LLClientView.cs` 11929-11930). Both are the columns the pin's parses
    /// read (`GroupsDataUtils.GroupRecord`, `groups.rs`).
    async fn set_east_enrolment(scratch: &ferroan_testkit::TempDir) {
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(
                sqlx::sqlite::SqliteConnectOptions::new()
                    .filename(scratch.path().join("os_groups_Store.db"))
                    .create_if_missing(false),
            )
            .await
            .unwrap();
        sqlx::raw_sql(
            "UPDATE os_groups_groups SET MembershipFee=250, OpenEnrollment='false' \
             WHERE GroupID='00000000-0000-0000-0000-00000000000a'",
        )
        .execute(&pool)
        .await
        .unwrap();
        ferroan_db::close_sqlx_pool(&pool).await;
    }

    /// The module off answers all four of Q758's requests the same way the 386
    /// above is answered: no group, no packet, and no name lookup
    /// (`LLClientView.cs` 11808-11809, 11848-11849 and 11883-11884).
    #[tokio::test]
    async fn the_bridge_answers_no_group_for_the_four_requests_without_the_module() {
        let off = GroupsClient::default();
        let agent = Uuid::from_u128(1);
        let east = Uuid::from_u128(10);
        let names: Arc<dyn NameSource> = Arc::new(CountingNames::named(None));
        assert!(matches!(
            group_activate(off.clone(), names, agent, east)
                .reply()
                .await,
            Ok(SceneReply::Missing)
        ));
        assert!(matches!(
            group_names(off.clone(), agent, vec![east]).reply().await,
            Ok(SceneReply::Missing)
        ));
        assert!(matches!(
            group_titles(off.clone(), agent, east).reply().await,
            Ok(SceneReply::Missing)
        ));
        assert!(matches!(
            group_profile(off.clone(), plain_staff(), agent, east)
                .reply()
                .await,
            Ok(SceneReply::Missing)
        ));
    }

    /// Q758's (368) for a member: the choice is stored, the 387's four fields
    /// are read back from the store and not taken from the id the packet
    /// carried, the title is handed to the circuit for the frame, and the
    /// membership rows follow (`GroupsModule.ActivateGroup` 788-799,
    /// `SendAgentGroupDataUpdate` 1537-1556).
    #[tokio::test]
    async fn the_bridge_answers_an_activate_with_the_group_and_its_rows() {
        let scratch = ferroan_testkit::TempDir::new("ferroan-region-bridge");
        let groups = seeded_groups(&scratch).await;
        let agent = Uuid::from_u128(1);
        let east = Uuid::from_u128(10);
        let names = CountingNames::named(Some(UserName::new("First", "Last")));
        let lookups = Arc::clone(&names.lookups);
        let source: Arc<dyn NameSource> = Arc::new(names);
        let result = group_activate(groups.clone(), source, agent, east)
            .reply()
            .await
            .unwrap();
        let SceneReply::GroupUpdate(update) = result else {
            panic!("the activate was not answered");
        };
        assert_eq!(update.agent_data.active_group_id, east);
        assert_eq!(update.agent_data.group_name, "East");
        assert_eq!(update.agent_data.group_title, "Member");
        assert_eq!(update.agent_data.group_powers, 33554440);
        assert_eq!(update.agent_data.first_name, "First");
        assert_eq!(update.agent_data.last_name, "Last");
        assert_eq!(lookups.load(Ordering::SeqCst), 1);
        assert_eq!(update.title, "Member", "the title the frame stores");
        let rows: Vec<(u128, String)> = update
            .memberships
            .iter()
            .map(|row| (row.group_id.as_u128(), row.group_name.clone()))
            .collect();
        assert_eq!(
            rows,
            [(10, "East".to_owned()), (11, "West".to_owned())],
            "both of the member's rows, East before West as the store answers them"
        );
        assert!(
            update.memberships.iter().all(|row| row.accept_notices),
            "the seeded rows name no notice cell, so the schema's default answers true"
        );
        // The write `SetAgentActiveGroup` makes (`GroupsService.cs` 726-745):
        // the principal row now names East, which is what the next (386) reads.
        let active = groups.active_membership(agent).await.unwrap();
        assert!(active.is_some_and(|membership| membership.group_id == east));
        groups.close().await;
        scratch.assert_removed();
    }

    /// The zero id (368): stored without the membership test, so the title comes
    /// off, and the rows still go out because they are read from the agent's
    /// memberships and not from the active group (`GroupsModule.cs` 1552,
    /// `GetProfileListedGroupMemberships` 1564-1605).
    #[tokio::test]
    async fn the_zero_group_takes_the_title_off_and_keeps_the_rows() {
        let scratch = ferroan_testkit::TempDir::new("ferroan-region-bridge");
        let groups = seeded_groups(&scratch).await;
        let agent = Uuid::from_u128(1);
        let east = Uuid::from_u128(10);
        let names = CountingNames::named(Some(UserName::new("First", "Last")));
        let source: Arc<dyn NameSource> = Arc::new(names);
        let before = groups.active_membership(agent).await.unwrap();
        assert!(
            before.is_some_and(|membership| membership.group_id == east),
            "the seed leaves agent one active in East, so the zero id takes a title off"
        );
        let result = group_activate(groups.clone(), source, agent, Uuid::nil())
            .reply()
            .await
            .unwrap();
        let SceneReply::GroupUpdate(update) = result else {
            panic!("the zero activate was not answered");
        };
        assert_eq!(update.agent_data.active_group_id, Uuid::nil());
        assert!(update.agent_data.group_name.is_empty());
        assert!(update.agent_data.group_title.is_empty());
        assert_eq!(update.agent_data.group_powers, 0);
        assert_eq!(update.title, "", "the tag comes off");
        assert_eq!(
            update.memberships.len(),
            2,
            "the rows are the agent's, not the active group's"
        );
        let active = groups.active_membership(agent).await.unwrap();
        assert!(
            active.is_none_or(|membership| membership.group_id == Uuid::nil()),
            "the stored choice is the zero id"
        );
        groups.close().await;
        scratch.assert_removed();
    }

    /// A group the person does not belong to: `SetAgentActiveGroup` denies the
    /// choice and answers null (`GroupsService.cs` 734-738), `ActivateGroup`
    /// ignores that and sends the data anyway (792-798), and the read-back
    /// therefore shows the group the agent was already in. West first, so the
    /// unchanged group is one the second packet did not name.
    #[tokio::test]
    async fn an_activate_for_a_group_the_agent_does_not_belong_to_reads_back_the_old_one() {
        let scratch = ferroan_testkit::TempDir::new("ferroan-region-bridge");
        let groups = seeded_groups(&scratch).await;
        let agent = Uuid::from_u128(1);
        let west = Uuid::from_u128(11);
        let absent = Uuid::from_u128(0x0c);
        let names: Arc<dyn NameSource> =
            Arc::new(CountingNames::named(Some(UserName::new("First", "Last"))));
        let result = group_activate(groups.clone(), Arc::clone(&names), agent, west)
            .reply()
            .await
            .unwrap();
        let SceneReply::GroupUpdate(update) = result else {
            panic!("the first activate was not answered");
        };
        assert_eq!(update.agent_data.active_group_id, west);
        assert_eq!(update.agent_data.group_name, "West");
        assert_eq!(update.title, update.agent_data.group_title);

        let result = group_activate(groups.clone(), Arc::clone(&names), agent, absent)
            .reply()
            .await
            .unwrap();
        let SceneReply::GroupUpdate(update) = result else {
            panic!("the denied activate was not answered");
        };
        assert_eq!(
            update.agent_data.active_group_id, west,
            "the denied choice left the stored one alone"
        );
        assert_eq!(update.agent_data.group_name, "West");
        let active = groups.active_membership(agent).await.unwrap();
        assert!(active.is_some_and(|membership| membership.group_id == west));
        groups.close().await;
        scratch.assert_removed();
    }

    /// Where the two arrival-deed tests below put their box, and the ids the
    /// script start names.
    const ARRIVAL_DEED_AT: [f32; 3] = [128.0, 130.0, 25.0];
    const ARRIVAL_DEED_PART: u128 = 0x451_0000_0000_000B;
    const ARRIVAL_DEED_ITEM: u128 = 0x451_0000_0000_000C;
    const ARRIVAL_DEED_ASSET: u128 = 0x451_0000_0000_000D;

    /// The frame the two arrival-deed tests ride: one box holding one running LSL
    /// item, owned by `agent` and masked the way the scene replay's flags-0 rig
    /// masks its host (`DTO_MASKS_ALL`), so the deed's own gates read the rights
    /// they read there and refuse nothing but the group.
    fn arrival_deed_frame(agent: Uuid) -> (Arc<TerrainFrame>, ferroan_scene::RegionScriptItem) {
        let mut part = ferroan_scene::blank_part();
        part.uuid = Uuid::from_u128(ARRIVAL_DEED_PART);
        part.owner_id = agent;
        part.name = "own-box".to_owned();
        part.group_position = ARRIVAL_DEED_AT;
        part.shape.scale = [1.0, 1.0, 1.0];
        part.rezzer_id = agent;
        part.base_mask = ferroan_types::PERM_ALL_EFFECTIVE;
        part.owner_mask = ferroan_types::PERM_ALL_EFFECTIVE;
        let mut row = ferroan_scene::blank_item(1);
        row.item_id = Uuid::from_u128(ARRIVAL_DEED_ITEM);
        row.inv_type = ferroan_scene::INV_TYPE_LSL;
        row.asset_type = ferroan_scene::notecard::ASSET_TYPE_LSL_TEXT;
        row.running = true;
        part.items.push(row);
        let frame = Arc::new(
            TerrainFrame::with_objects(
                None,
                Arc::new(vec![ferroan_scene::ObjectGroup {
                    from_item_id: Uuid::nil(),
                    rez_parameter: None,
                    parts: vec![part],
                }]),
                None,
            )
            .expect("the frame opened"),
        );
        (
            frame,
            ferroan_scene::RegionScriptItem {
                item_id: Uuid::from_u128(ARRIVAL_DEED_ITEM),
                part_id: Uuid::from_u128(ARRIVAL_DEED_PART),
                asset_id: Uuid::from_u128(ARRIVAL_DEED_ASSET),
            },
        )
    }

    /// The box's script: the flags-0 deed to `agent`, then a say carrying the
    /// deed's own answer, so the wait below ends on the deed and not on a clock.
    /// The call's shape is the fixture's own
    /// (`fixtures/script-oracle/derez-transfer-ownership-present-flags0.lsl`).
    fn arrival_deed_script(agent: Uuid) -> String {
        format!(
            "default\n{{\n    state_entry()\n    {{\n        llSay(0, \"flags0=\" + (string)(llTransferOwnership((key)\"{agent}\", 0, [])));\n    }}\n}}\n"
        )
    }

    /// Start the box's deed script and answer the lines it said on channel 0.
    /// The start's own outcome is asserted here, so a test below reads one text
    /// and one failure: an empty text is a script that never ran.
    async fn arrival_deed_say(
        frame: &TerrainFrame,
        item: ferroan_scene::RegionScriptItem,
        script: &str,
    ) -> String {
        let (tx, rx) = std::sync::mpsc::channel();
        let sink: ferroan_scene::RegionSink = Box::new(move |note| {
            let _ = tx.send(note);
        });
        let outcome = frame
            .start_region_script(
                item,
                script.as_bytes(),
                true,
                sink,
                ferroan_scene::EngineLayout::new("InWorldz.Phlox"),
            )
            .expect("the frame is running")
            .wait()
            .await
            .expect("the frame answered");
        assert!(
            matches!(outcome, ferroan_scene::RegionScriptOutcome::Started { .. }),
            "the deed script did not start: {outcome:?}"
        );
        let mut says = Vec::new();
        let mut wait = Duration::from_secs(60);
        while let Ok(note) = rx.recv_timeout(wait) {
            if let ferroan_scene::RegionNote::Says(driven) = note {
                says.extend(driven);
            }
            wait = Duration::from_millis(250);
        }
        says.iter()
            .filter(|say| say.channel == 0)
            .map(|say| String::from_utf8_lossy(&say.message).into_owned())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The region's own save of the one box the deed ran on, which is the read
    /// that carries the group `SetOwner` writes to every part
    /// (`SceneObjectGroup.cs` 3928): `admin_save_xml` serialises the store's
    /// runtime layer — `StoredScene::snapshot_group` reads it ahead of the
    /// admitted copy (`crates/ferroan-scene/src/stored_scene.rs`
    /// 11988-12009) — while `stored_groups` answers the admitted copy and so
    /// keeps the id the box arrived with. The frame exposes no narrower public
    /// read of one part's group, and `Pending::blocking_wait` panics on a tokio
    /// worker, so this awaits.
    async fn arrival_deed_document(frame: &TerrainFrame) -> String {
        frame
            .admin_save_xml(ferroan_scene::SceneXmlFormat::Xml2)
            .expect("the frame holds the box the deed ran on")
            .wait()
            .await
            .expect("the frame answered the save")
    }

    /// Whether the save wrote `group` as the box's `<GroupID>`, in `Out::uuid`'s
    /// own shape (`crates/ferroan-scene/src/xml.rs` 2061-2065). The region holds
    /// one box with one part and the agent is its owner, its last owner and its
    /// rezzer, so the group is the only uuid the deed moves and an element that
    /// names anything else is the box's group and nothing's.
    async fn arrival_deed_names(frame: &TerrainFrame, group: Uuid) -> bool {
        arrival_deed_document(frame)
            .await
            .contains(&format!("<GroupID><UUID>{group}</UUID></GroupID>"))
    }

    /// Q451's review FIX A, end to end: the group an arriving viewer's presence
    /// carries is the one the region's arrival refresh read from the connector,
    /// and a flags-0 deed made before the first 387 carries it onto the part
    /// `SceneObjectGroup.SetOwner` writes (`SceneObjectGroup.cs` 3928). The pin
    /// names the group inside the presence's constructor
    /// (`Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs` 1253) and
    /// `GiveToTempWearer` reads it off the wearer's client view
    /// (`Source/Phlox.ScriptEngine/LSLSystemAPI.cs` 3981), so a viewer who deeds
    /// an object in the seconds after arriving deeds it to the group it is in.
    /// Ferroan's presence starts at the zero id
    /// (`crates/ferroan-scene/src/frame/inbound.rs` 1670) and took its group only
    /// from a 387 (`crates/ferroan-client/src/circuit.rs` 3357), so without the
    /// refresh the box below is deed to no group.
    ///
    /// Every link runs for real: the membership read the region's arrival seat
    /// makes before it posts, the connector the fixture store backs, the arrival
    /// post that carries the group it read, the frame, a script on the frame's own
    /// script thread and the saved document the group is read back from. No 387 is
    /// sent and none can be — this test has no circuit — so the group on the part
    /// can only have come from the arrival. The control below is the same chain
    /// with the module off.
    #[tokio::test]
    async fn the_arrival_names_the_group_a_deed_before_the_first_387_uses() {
        let scratch = ferroan_testkit::TempDir::new("ferroan-region-arrival-group");
        let groups = seeded_groups(&scratch).await;
        // The fixture store leaves agent one active in East (`GroupsService.cs`
        // 726-745's own row), which is the membership the pin's constructor reads
        // and the one the refresh has to name.
        let agent = Uuid::from_u128(1);
        let east = Uuid::from_u128(10);
        let member = groups.active_membership(agent).await.unwrap();
        assert!(
            member
                .as_ref()
                .is_some_and(|membership| membership.group_id == east),
            "the fixture store leaves agent one active in East, which is the group the arrival has to name: {member:?}"
        );

        let (frame, item) = arrival_deed_frame(agent);
        // Q451's review FIX A: the seat reads the membership *before* it posts, so
        // the group rides into the arrival and the presence is never seated with
        // the zero id. This is the read the circuit's arrival arm makes.
        let active_group = arrival_active_group(groups.clone(), agent).await;
        assert_eq!(
            active_group,
            Some(east),
            "the arrival read named nothing or the wrong group, so the part below cannot carry East: {active_group:?}"
        );
        let reply = scene_call::scene_call_arrival(
            &frame,
            agent,
            login_pose(),
            ARRIVAL_DEED_AT,
            None,
            active_group,
        )
        .reply()
        .await;
        assert!(
            matches!(reply, Ok(SceneReply::Pose(_))),
            "the arrival's own answer did not reach the circuit unchanged behind the read"
        );

        let say = arrival_deed_say(&frame, item, &arrival_deed_script(agent)).await;
        assert_eq!(
            say, "flags0=0",
            "the flags-0 deed did not answer the pin's 0, so the group below is not the deed's"
        );
        assert!(
            arrival_deed_names(&frame, east).await,
            "the box was not deed to East ({}): the deed ran and answered 0, so the group the arrival named did not reach the part `SetOwner` writes (3928)",
            east
        );
        groups.close().await;
        scratch.assert_removed();
    }

    /// The gate's other half and the control the test above needs: a region with
    /// no groups module — the shipped configuration — has no `m_GroupsModule` for
    /// the pin's constructor to read (`LLClientView.cs` 13199), so the client view
    /// keeps the zero id and the deed deeds to no group. The read here names
    /// nothing, the arrival posts with no group and still hands the circuit its own
    /// answer.
    #[tokio::test]
    async fn a_deed_before_the_first_387_in_a_region_with_no_groups_module_deeds_to_no_group() {
        let agent = Uuid::from_u128(1);
        // East is the group the fixture store would have named had a connector
        // been behind the hook, which is the id the save below must not carry.
        let east = Uuid::from_u128(10);
        let (frame, item) = arrival_deed_frame(agent);
        let active_group = arrival_active_group(GroupsClient::default(), agent).await;
        assert_eq!(
            active_group, None,
            "a client with no connector is not registered, so the read names nothing and the arrival posts with no group"
        );
        let reply = scene_call::scene_call_arrival(
            &frame,
            agent,
            login_pose(),
            ARRIVAL_DEED_AT,
            None,
            active_group,
        )
        .reply()
        .await;
        assert!(
            matches!(reply, Ok(SceneReply::Pose(_))),
            "the arrival's own answer did not reach the circuit unchanged behind the read"
        );

        let say = arrival_deed_say(&frame, item, &arrival_deed_script(agent)).await;
        assert_eq!(
            say, "flags0=0",
            "the flags-0 deed did not answer the pin's 0, so the group below is not the deed's"
        );
        assert!(
            !arrival_deed_names(&frame, east).await,
            "a region with no groups module named no group for the arrival, so the deed carried the zero id 3981 reads (13199)"
        );
    }

    /// Q451's review FIX A, the ordering itself, and the only witness of it.
    ///
    /// The review found the membership read *behind* the arrival: the frame had
    /// already run the arrival operation and announced the recipient, so a script
    /// running in that window passed `llTransferOwnership`'s presence gate
    /// (`LSLSystemAPI.cs` 10625-10626) and deed the box with the nil group the
    /// presence still carried — the review's own reproduction moved the script
    /// invocation between the arrival post and the wait for the refresh and got a
    /// 0 back with the saved object failing the recipient's East group. The seat
    /// now reads the membership first and names the group inside the arrival, so
    /// the pin's property holds: `GetScenePresence` never answers a presence whose
    /// constructor has not finished (`Scene.cs` 3430-3436, the constructor's last
    /// statement being `RefreshGroupMembership`, `ScenePresence.cs` 1253).
    ///
    /// **What the witness reads, and why not the presence.** The frame already
    /// holds a presence for this agent before the arrival runs — the login pose
    /// seats one (`Request::Pose`, `crates/ferroan-scene/src/frame.rs`
    /// 12867-12897), measured here rather than assumed, and an earlier draft of
    /// this test asserted the presence away and was red on the fixed tree. What
    /// the fix promises is not the absence of a presence but the absence of the
    /// arrival *operation*, and the seat's own trace of it is the viewer address
    /// Q374a posts behind it: `None` while the read is parked, because
    /// `scene_call_arrival` has not run, and the peer's address once the gate is
    /// released, because it has. The frame's channel is a FIFO processed in post
    /// order, so both answers are deterministic and neither is a timed negative —
    /// put the post back ahead of the read and the first assertion reddens at
    /// once, which neither deed test can do, because both call the seat's halves
    /// by hand in the order the fix states.
    ///
    /// This never reads the group. The group's landing on a part is
    /// `the_arrival_names_the_group_a_deed_before_the_first_387_uses`'s, and the
    /// two together are the fix: this one witnesses the order and that one the
    /// value, and a mutation that keeps one and drops the other reddens exactly
    /// one of them. It drives the region's own arrival seat through a real UDP
    /// circuit, the way
    /// `the_arrival_seat_carries_the_viewer_circuit_address_onto_the_presence`
    /// does, so it witnesses the closure and not a re-implementation of it.
    ///
    /// Two bounds and one trap, all measured. The hold is on the arrival's read
    /// and not on the method: the region posts the zero requester's `ALL=true`
    /// form before it serves a circuit, so a stub that parks every
    /// `GETMEMBERSHIP` holds the handshake instead and the witness never reaches
    /// the arrival — which is how this test first ran, three seconds into a
    /// `RegionHandshake` wait. [`is_arrival_membership_read`] names the difference
    /// and the recording's own request witnesses it.
    #[tokio::test]
    async fn the_arrival_seat_does_not_run_until_the_membership_answers() {
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let posts: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        // No permits: the stub parks the arrival's membership read here until the
        // test grants one, which is the hold `with_inventory_service_gated` gives
        // the arrival walk. The region's own startup read answers at once, so the
        // circuit is served and the handshake goes out.
        let gate = Arc::new(tokio::sync::Semaphore::new(0));
        let mut harness = Harness::with_groups_gated(
            Some(Arc::clone(&frame)),
            Arc::clone(&posts),
            Some(Arc::clone(&gate)),
        )
        .await;
        let owner = harness.admit(false, false).await;
        let socket = open(&harness, owner).await;
        let from = socket.local_addr().unwrap();
        wait_packet(&socket, RegionHandshake::ID).await;
        movement(&socket, owner, 2).await;

        // The seat reaches the connector and parks there. The bound is
        // `resolution_finished`'s — 500 polls at 20 ms — because the form is a
        // loopback post that answers in microseconds when it answers at all, and
        // a test host under load is not a loopback. The matcher is the stub's own
        // predicate and not the method alone: the region posted the zero
        // requester's `ALL=true` form before the handshake went out, so a poll
        // matching on `METHOD=GETMEMBERSHIP` would leave this loop at once on a
        // post the fix never made and then assert nothing about this one.
        let mut posted = false;
        for _ in 0..500 {
            posted = posts
                .lock()
                .unwrap()
                .iter()
                .any(|post| is_arrival_membership_read(post));
            if posted {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(
            posted,
            "the arrival seat never posted the membership read the pin's constructor makes inside it (ScenePresence.cs 1253)"
        );

        // The arrival operation has not run, so the seat has posted nothing
        // behind it. This is the review's window, read off the frame's own board
        // and not off a clock: one read, answered by the frame in post order.
        assert_eq!(
            frame
                .viewer_address(owner.agent_id)
                .unwrap()
                .wait()
                .await
                .unwrap(),
            None,
            "the arrival seat ran while the membership answer was still in flight, so a script in that window deed the box with the nil group the review found"
        );

        gate.add_permits(1);
        wait_arrival(&socket).await;
        assert_eq!(
            scene_until(
                &frame,
                |frame| frame.viewer_address(owner.agent_id).unwrap(),
                |value| value.is_some(),
            )
            .await,
            Some(from),
            "the release let the seat run and the presence holds the peer its circuit was reached from"
        );
        harness.finish().await.unwrap();
    }

    /// Q758's (237): one name per id the request carries, in the packet's own
    /// order, a group with no row answering `Unknown` and so does a zero id
    /// (`GroupsModule.HandleUUIDGroupNameRequest` 323-340,
    /// `SendGroupNameReply` 3595-3610).
    #[tokio::test]
    async fn the_bridge_answers_one_name_per_id_and_unknown_for_the_rest() {
        let scratch = ferroan_testkit::TempDir::new("ferroan-region-bridge");
        let groups = seeded_groups(&scratch).await;
        let agent = Uuid::from_u128(1);
        let asked = vec![
            Uuid::from_u128(10),
            Uuid::from_u128(0x0c),
            Uuid::from_u128(11),
            Uuid::nil(),
        ];
        let result = group_names(groups.clone(), agent, asked.clone())
            .reply()
            .await
            .unwrap();
        let SceneReply::GroupNames(names) = result else {
            panic!("the names request was not answered");
        };
        let pairs: Vec<(u128, String)> = names
            .iter()
            .map(|(id, name)| (id.as_u128(), name.clone()))
            .collect();
        assert_eq!(
            pairs,
            [
                (10, "East".to_owned()),
                (0x0c, "Unknown".to_owned()),
                (11, "West".to_owned()),
                (0, "Unknown".to_owned()),
            ],
            "one reply per id, in the packet's own order, and `Unknown` for the id \
             with no row and for the zero id"
        );
        groups.close().await;
        scratch.assert_removed();
    }

    /// Q758's (375): one title per role the agent holds, the membership's
    /// selected role marked, and the role's `Name` and not its `Title`
    /// (`GroupsModule.GroupTitlesRequest` 803-826). East holds three roles and
    /// the member holds two of them — the owners role belongs to agent two — so
    /// the list is two and not three.
    #[tokio::test]
    async fn the_bridge_answers_the_titles_the_member_holds_and_marks_the_selected() {
        let scratch = ferroan_testkit::TempDir::new("ferroan-region-bridge");
        let groups = seeded_groups(&scratch).await;
        let agent = Uuid::from_u128(1);
        let east = Uuid::from_u128(10);
        let west = Uuid::from_u128(11);
        let result = group_titles(groups.clone(), agent, east)
            .reply()
            .await
            .unwrap();
        let SceneReply::GroupTitles(titles) = result else {
            panic!("the titles request was not answered");
        };
        let mut ids: Vec<u128> = titles.iter().map(|title| title.role_id.as_u128()).collect();
        ids.sort_unstable();
        assert_eq!(
            ids,
            [0x00, 0x10],
            "Everyone and Land, the two the member holds"
        );
        let selected: Vec<&SceneGroupTitle> =
            titles.iter().filter(|title| title.selected).collect();
        assert_eq!(selected.len(), 1, "the membership selects one role");
        assert_eq!(selected[0].role_id.as_u128(), 0x00);
        assert_eq!(
            selected[0].title, "Everyone",
            "the role's Name column (815)"
        );

        // West holds one role, the one the membership selects.
        let result = group_titles(groups.clone(), agent, west)
            .reply()
            .await
            .unwrap();
        let SceneReply::GroupTitles(titles) = result else {
            panic!("the West titles request was not answered");
        };
        assert_eq!(titles.len(), 1);
        assert!(titles[0].selected);
        assert_eq!(titles[0].role_id.as_u128(), 0x00);
        groups.close().await;
        scratch.assert_removed();
    }

    /// The (375) for an agent with no role in the group, and for a group with no
    /// row: an empty list and not nothing, because `HandleGroupTitlesRequest`
    /// (11846-11876) builds a block per title and sends whatever the list holds.
    #[tokio::test]
    async fn the_bridge_answers_an_empty_title_list_rather_than_nothing() {
        let scratch = ferroan_testkit::TempDir::new("ferroan-region-bridge");
        let groups = seeded_groups(&scratch).await;
        let east = Uuid::from_u128(10);
        for (agent, group) in [
            (Uuid::from_u128(3), east),
            (Uuid::from_u128(1), Uuid::from_u128(0x0c)),
            (Uuid::from_u128(1), Uuid::nil()),
        ] {
            let result = group_titles(groups.clone(), agent, group)
                .reply()
                .await
                .unwrap();
            let SceneReply::GroupTitles(titles) = result else {
                panic!("the titles request was answered with something else");
            };
            assert!(titles.is_empty(), "{agent:?} in {group:?} holds no title");
        }
        groups.close().await;
        scratch.assert_removed();
    }

    /// Q758's (351) for a member: the fourteen fields the group owns and the two
    /// the member owns, `Money` zero because the pin writes `profile.Money = 0;`
    /// at 911 (`GroupsModule.GroupProfileRequest` 891-924, `LLClientView.cs`
    /// 11906-11921) and `GroupProfileData` defaults it to zero when there is no
    /// row.
    #[tokio::test]
    async fn the_bridge_answers_the_profile_with_the_members_own_fields() {
        let scratch = ferroan_testkit::TempDir::new("ferroan-region-bridge");
        let groups = seeded_groups(&scratch).await;
        let east = Uuid::from_u128(10);
        let result = group_profile(groups.clone(), plain_staff(), Uuid::from_u128(1), east)
            .reply()
            .await
            .unwrap();
        let SceneReply::GroupProfile(profile) = result else {
            panic!("the profile request was not answered");
        };
        assert_eq!(profile.group_id, east);
        assert_eq!(profile.name, "East");
        assert_eq!(profile.founder_id, Uuid::from_u128(2));
        assert_eq!(profile.owner_role, Uuid::from_u128(0x20));
        assert_eq!(profile.insignia_id, Uuid::nil());
        assert_eq!(profile.member_title, "Member", "the member's own title");
        assert_eq!(profile.powers_mask, 33554440, "the member's own powers");
        assert_eq!(profile.money, 0, "the pin writes Money = 0 at 911");
        assert_eq!(profile.membership_count, 2);
        assert_eq!(profile.roles_count, 3);
        groups.close().await;
        scratch.assert_removed();
    }

    /// The two the member owns, for an agent with no row in the group: empty and
    /// zero, from `GroupProfileData`'s own field initialisers, while the
    /// group's fourteen still go out (917-921).
    #[tokio::test]
    async fn the_profile_of_a_group_the_agent_is_not_in_carries_no_member_fields() {
        let scratch = ferroan_testkit::TempDir::new("ferroan-region-bridge");
        let groups = seeded_groups(&scratch).await;
        let east = Uuid::from_u128(10);
        let result = group_profile(groups.clone(), plain_staff(), Uuid::from_u128(3), east)
            .reply()
            .await
            .unwrap();
        let SceneReply::GroupProfile(profile) = result else {
            panic!("the profile request was not answered");
        };
        assert_eq!(profile.name, "East", "the group's own fields still go out");
        assert_eq!(profile.founder_id, Uuid::from_u128(2));
        assert!(profile.member_title.is_empty());
        assert_eq!(profile.powers_mask, 0);
        groups.close().await;
        scratch.assert_removed();
    }

    /// A group with no row answers nothing: the pin's `d.GroupID.IsZero()` test
    /// (11903-11904) reached from the side that holds the record, and the same
    /// answer the module-off case gives, so the circuit needs no third reply.
    #[tokio::test]
    async fn the_profile_of_a_group_with_no_row_is_unanswered() {
        let scratch = ferroan_testkit::TempDir::new("ferroan-region-bridge");
        let groups = seeded_groups(&scratch).await;
        for group in [Uuid::from_u128(0x0c), Uuid::nil()] {
            let result = group_profile(groups.clone(), plain_staff(), Uuid::from_u128(1), group)
                .reply()
                .await;
            assert!(
                matches!(result, Ok(SceneReply::Missing)),
                "{group:?} has no row and must answer nothing"
            );
        }
        groups.close().await;
        scratch.assert_removed();
    }

    /// The god override (11923-11933), and its two halves read separately: an
    /// administrator who is not a member of the group and whose viewer carries
    /// god mode reads `OpenEnrollment` true and `MembershipFee` zero, an
    /// administrator who *is* a member reads the stored pair, and a member who
    /// is no administrator reads the stored pair too. The third call is the one
    /// that would pass if the membership test were dropped, and the second if
    /// the viewer-god test were.
    #[tokio::test]
    async fn the_profile_override_reaches_a_god_who_is_not_a_member_alone() {
        let scratch = ferroan_testkit::TempDir::new("ferroan-region-bridge");
        let groups = seeded_groups(&scratch).await;
        set_east_enrolment(&scratch).await;
        let east = Uuid::from_u128(10);
        let member = Uuid::from_u128(1);
        let owner = Uuid::from_u128(2);
        let outsider = Uuid::from_u128(3);

        let result = group_profile(groups.clone(), plain_staff(), member, east)
            .reply()
            .await
            .unwrap();
        let SceneReply::GroupProfile(stored) = result else {
            panic!("the member's profile was not answered");
        };
        assert_eq!(stored.membership_fee, 250, "the stored fee");
        assert!(!stored.open_enrollment, "the stored flag");

        let result = group_profile(groups.clone(), god_staff(outsider), outsider, east)
            .reply()
            .await
            .unwrap();
        let SceneReply::GroupProfile(overridden) = result else {
            panic!("the god's profile was not answered");
        };
        assert_eq!(overridden.membership_fee, 0, "the override zeroes the fee");
        assert!(overridden.open_enrollment, "the override opens enrolment");

        // Agent two holds East's owners role, so the membership test at 11923
        // is false for a god that holds it.
        let result = group_profile(groups.clone(), god_staff(owner), owner, east)
            .reply()
            .await
            .unwrap();
        let SceneReply::GroupProfile(member_god) = result else {
            panic!("the member god's profile was not answered");
        };
        assert_eq!(
            member_god.membership_fee, 250,
            "a member god reads the stored fee"
        );
        assert!(
            !member_god.open_enrollment,
            "a member god reads the stored flag"
        );
        groups.close().await;
        scratch.assert_removed();
    }

    /// The one production mapping into `RegionInfoModel::new` (Q616a). Its two
    /// capacity arguments are adjacent `i32` parameters, so a call site that
    /// swaps them compiles, and every viewer would then be told
    /// `HardMaxAgents` is the object bound and `HardMaxObjects` the agent
    /// bound with nothing red. This region names both bounds and they differ,
    /// so neither assertion below can pass by symmetry.
    #[test]
    fn the_region_info_model_takes_the_config_s_own_capacities() {
        let server = Config::parse(
            "[Network]\nhttp_listener_port=9100\n\
             [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
             [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
             [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
             [Map]\nGenerateMaptiles=false\n",
        )
        .unwrap();
        let regions = Config::parse(
            "[Ferroan Test]\nRegionUUID=00000000-0000-0000-0000-000000000074\n\
             Location=1000,1001\nInternalAddress=127.0.0.1\nInternalPort=9100\n\
             ExternalHostName=127.0.0.1\nRegionType=Ferroan Basic\n\
             MaxPrims=15000\nMaxAgents=44\n",
        )
        .unwrap();
        let config = RegionConfig::from_configs(&server, &regions).unwrap();
        assert_ne!(
            config.agent_capacity, config.object_capacity,
            "the two bounds have to differ or a swap is invisible"
        );
        let model = region_info_model_for(&config, None, None);
        assert_eq!(model.agent_capacity, 44, "MaxAgents reaches the agent slot");
        assert_eq!(
            model.object_capacity, 15_000,
            "MaxPrims reaches the object slot"
        );
        assert_eq!(model.sim_name, "Ferroan Test");
        assert_eq!(model.region_type, "Ferroan Basic");
        // The packet is what a viewer reads, so the slots are checked there too.
        let packet = model.packet(Uuid::nil(), Uuid::nil());
        assert_eq!(packet.region_info2.hard_max_agents, 44);
        assert_eq!(packet.region_info2.hard_max_objects, 15_000);
    }

    /// The god mark's bound (Q706): with the counter at the cap the resolution
    /// is refused and reported, and the slot comes back. The pin's job queue
    /// drops a job past its 5000 (`LLClientView.cs` 786 over the engine 555
    /// builds); this is the same refusal at Ferroan's eight, and a bound no
    /// test reads is a bound nobody sees fail.
    #[tokio::test]
    async fn the_god_mark_bound_refuses_past_the_cap_and_reports_it() {
        // The fifth of the five readers, and the only one of them that is
        // async; it holds the guard across synchronous statements only, which is
        // the shape the lock's own doc records.
        let _serial = lock_diag_serial();
        let groups = GroupsClient::from_config(
            &ferroan_config::Config::parse("[Modules]\nSetup_GroupsModule=disabled\n").unwrap(),
        )
        .unwrap();
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        // One id configured, so the fast path does not take and the two lookups
        // would run. The counter is already at the cap, so neither starts and no
        // account service is reached: the refusal is synchronous.
        let land = ferroan_scene::parcels::god::LandManagementConfig {
            god_parcel_owner: Uuid::from_u128(0xc0),
            ..Default::default()
        };
        let services = GodMarkServices {
            // The gate admits this agent, so the mark reaches the cap check
            // rather than being refused by the pin's first test.
            staff: god_gate(Uuid::from_u128(1)),
            land,
            account_uri: "http://127.0.0.1:9".to_owned(),
            scope: Uuid::nil(),
            groups,
            marks: Arc::new(AtomicUsize::new(MAX_GOD_MARKS)),
        };
        let before = limit_hits(ferroan_diag::PARCEL_GOD_MARKS, "drop");
        let answer = god_mark_post(frame, &services, Uuid::from_u128(1), 1);
        assert!(
            matches!(answer, SceneAnswer::Ready(Ok(SceneReply::Applied))),
            "a dropped mark answers as applied, as the circuit's own drop does"
        );
        assert_eq!(
            limit_hits(ferroan_diag::PARCEL_GOD_MARKS, "drop"),
            before + 1,
            "the refusal leaves a readout"
        );
        assert_eq!(
            services.marks.load(Ordering::Acquire),
            MAX_GOD_MARKS,
            "the refusal gives its slot back, so it is not spent twice over"
        );
    }

    /// The region's own routing of a viewer's god mark (Q706): the one
    /// production line that sends a `ParcelGodMark` to [`god_mark_post`]
    /// instead of falling through to the scene's fallback arm, which posts
    /// with no configuration and stores the ini alert. Deleting it would send
    /// a configured region's mark down the fallback and keep every other test
    /// in the workspace green, because each of them either calls
    /// [`god_mark_post`] directly or reads that fallback.
    ///
    /// This drives the real login scene over a real circuit: a UDP
    /// `ParcelGodMarkAsContent` in, the region's own `[LandManagement]`
    /// configuration and the harness's stub account service resolving the
    /// configured owner, the frame storing the reset, and the parcel read back
    /// through the arrival overlay — the live view of the frame's map, and the
    /// reason this asserts the store and not the wire, where the arrival's
    /// retransmitted chunks would read as the parcel's state before the mark.
    ///
    /// The configured owner is not the admitted agent, so the move is what the
    /// overlay reads: nibble 3 while the parcel is the agent's, 1 once the
    /// mark has stored the configured owner over it (`parcel_byte`'s
    /// ownership, `crates/ferroan-scene/src/parcels/overlay.rs` 126-146).
    #[tokio::test]
    async fn the_region_routes_a_viewer_god_mark_to_the_resolution() {
        // The fixture's admitted agent, which the harness also installs as the
        // estate owner, so the grid-god level the stub answers makes it an
        // administrator under the region's own rule as well as the frame's.
        let agent = Uuid::parse_str("00000000-0000-4000-8000-000000000001").unwrap();
        let owner = Uuid::from_u128(0xc0);
        let none = std::collections::BTreeSet::new();
        let frame = Arc::new(
            TerrainFrame::start_region(
                None,
                Some(ferroan_scene::parcels::test_parcel_cover(agent, 0)),
            )
            .unwrap(),
        );
        // Both rules the two handlers read, installed here because the harness
        // runs `dispatch_circuits` and not `serve`, which is where the region
        // installs them from one gate: 1731's for the force owner and 2398's
        // for the mark, and this test's mark is the mark.
        let parcels = frame.parcels().unwrap();
        parcels.set_administrator(Arc::new(move |who| who == agent));
        parcels.set_god_mode(Arc::new(move |who| who == agent));
        let local_id = frame.parcels().unwrap().by_local_id(1).unwrap().local_id;

        let mut harness =
            Harness::with_god_account_and_land_owner(Some(Arc::clone(&frame)), owner).await;
        let expect = harness.admit(false, false).await;
        assert_eq!(
            expect.agent_id, agent,
            "the fixture admits the estate owner"
        );
        let socket = open(&harness, expect).await;
        wait_packet(&socket, RegionHandshake::ID).await;
        movement(&socket, expect, 2).await;
        wait_arrival(&socket).await;
        assert_eq!(
            owners(&frame, agent, &none).await,
            vec![3; 4096],
            "the parcel is the agent's before the mark"
        );

        let mut mark = ferroan_protocol::msgs::ParcelGodMarkAsContent::default();
        mark.agent_data.agent_id = expect.agent_id;
        mark.agent_data.session_id = expect.session_id;
        mark.parcel_data.local_id = local_id;
        send(&socket, &mark, 3).await;

        // The resolution runs on the region's own task, so wait for the store
        // to move rather than for a timer: bounded at ten seconds, and the
        // observable is the parcel itself.
        let mut read = vec![0; 4096];
        for _ in 0..500 {
            read = owners(&frame, agent, &none).await;
            if read.first() != Some(&3) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(
            read,
            vec![1; 4096],
            "the routed mark stored the configured owner over the parcel, so no cell reads as the agent's"
        );
        harness.finish().await.unwrap();
    }

    /// Q374a end to end through the region's own dispatch: a real UDP socket
    /// opens the circuit, the circuit publishes the peer it was reached from,
    /// the login-scene closure reads that board for the `Arrive` alone, and the
    /// address lands on the presence the frame seated. Reading it back off the
    /// frame is the only witness this crate has, the field being the scene's and
    /// nothing outside it reading it until Q374's predicate lands; without this
    /// test, deleting the post in `scene_call_arrival` or the `Arrive` arm
    /// in the closure would leave every suite green.
    ///
    /// The bound before the arrival is the ordering the closure depends on: the
    /// handshake is out, the presence is not seated yet, and the scene answers
    /// `None` for an agent it does not hold, as the pin's null-presence guard at
    /// `LSLSystemAPI.cs` 15384 answers false. After it, the address is the
    /// socket's own local address — the transport peer, and nothing derived from
    /// a packet field, a header or a script argument.
    #[tokio::test]
    async fn the_arrival_seat_carries_the_viewer_circuit_address_onto_the_presence() {
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let mut harness = Harness::with_scene(
            false,
            false,
            false,
            None,
            Duration::from_secs(120),
            Some(Arc::clone(&frame)),
            GodAccount::plain(),
        )
        .await;
        let owner = harness.admit(false, false).await;
        let socket = open(&harness, owner).await;
        let from = socket.local_addr().unwrap();
        wait_packet(&socket, RegionHandshake::ID).await;
        assert_eq!(
            frame
                .viewer_address(owner.agent_id)
                .unwrap()
                .wait()
                .await
                .unwrap(),
            None,
            "the circuit has the peer and the scene has no presence for it yet"
        );
        movement(&socket, owner, 2).await;
        wait_arrival(&socket).await;
        // The address rides a second post behind the arrival on the frame's own
        // channel, so it lands after `AgentMovementComplete` is out. Wait for the
        // read rather than for a timer, bounded as `scene_until` is.
        let address = scene_until(
            &frame,
            |frame| frame.viewer_address(owner.agent_id).unwrap(),
            |value| value.is_some(),
        )
        .await;
        assert_eq!(
            address,
            Some(from),
            "the presence holds the peer its circuit was reached from, whole and port included"
        );
        harness.finish().await.unwrap();
    }

    /// Wait for a spawned god-mark resolution to give its slot back, bounded.
    ///
    /// Ten seconds: 500 polls at 20 ms. The crate's own `scene_until` waits
    /// three seconds for a frame round trip, and a test host under load is not
    /// a loopback — the work being waited on is two HTTP calls that answer in
    /// microseconds when they answer at all, so the bound is a failure bound
    /// and not an estimate. A resolution that has not finished by then fails
    /// the test rather than holding a slot for the next one.
    async fn resolution_finished(marks: &AtomicUsize) -> bool {
        for _ in 0..500 {
            if marks.load(Ordering::Acquire) == 0 {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        false
    }

    /// The god mark's success path (Q706): the two service answers decide it,
    /// and no other test in this crate reads them. The bound test presets the
    /// counter and the end-to-end test supplies both booleans by hand, so a
    /// resolution that answered false for either — or that inverted the
    /// `IsNotZero()` half of 2417 or 2422 — would keep every other test green
    /// and turn a configured region's passing mark into the ini alert. This one
    /// runs the real resolution against two stubs on one port (`get_account`
    /// posts to `/accounts` and wants a `result` map, `remote_group_exists`
    /// posts to `/groups` and wants a `RESULT` map) and reads the parcel back
    /// through the arrival overlay. Both stubs answer with `type="List"`, which
    /// is what `crates/ferroan-http/src/xml.rs` 539-551 reads as a map: an
    /// element without it is text, so a `type="Map"` stub answers a string and
    /// the group branch stays false while every assertion here still passes.
    ///
    /// Each case gets its own frame, because a mark writes the parcel the next
    /// case would start from. The expectations are the pin's ownership at
    /// 2470-2478: a valid configured owner takes the parcel and clears the
    /// group ownership, otherwise the configured group owns it.
    #[tokio::test]
    async fn a_configured_god_mark_stores_what_the_services_answered() {
        let god = Uuid::from_u128(61);
        let owner = Uuid::from_u128(0xc0);
        let group = Uuid::from_u128(0xd0);
        let app = axum::Router::new()
            .route(
                "/accounts",
                axum::routing::post(|| async {
                    "<ServerResponse><result type=\"List\"><UserLevel>200</UserLevel></result></ServerResponse>"
                }),
            )
            .route(
                "/groups",
                axum::routing::post(move || async move {
                    format!(
                        "<ServerResponse><RESULT type=\"List\"><GroupID>{group}</GroupID></RESULT></ServerResponse>"
                    )
                }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let service = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let groups = GroupsClient::from_config(
            &ferroan_config::Config::parse(&format!(
                "[Groups]\nEnabled=true\nModule=Groups Module V2\n\
                 ServicesConnectorModule=Groups Remote Service Connector\nGroupsServerURI={base}\n"
            ))
            .unwrap(),
        )
        .unwrap();
        assert!(
            groups.registered(),
            "the stub groups connector must be live"
        );

        let mut members = std::collections::BTreeSet::new();
        members.insert(group);
        let none = std::collections::BTreeSet::new();
        let cases = [
            // label, configured owner, configured group, members, overlay byte
            ("owner only", owner, Uuid::nil(), &none, 1u8),
            ("group only", Uuid::nil(), group, &members, 2u8),
            ("both ids", owner, group, &none, 1u8),
        ];
        for (label, god_parcel_owner, god_parcel_group, members, expected) in cases {
            let frame = Arc::new(
                TerrainFrame::start_region(
                    None,
                    Some(ferroan_scene::parcels::test_parcel_cover(
                        god,
                        ferroan_scene::parcels::god::SALE_AND_DIRECTORY
                            | ferroan_scene::parcels::edit::flags::CREATE_OBJECTS,
                    )),
                )
                .unwrap(),
            );
            let parcels = frame.parcels().unwrap();
            parcels.set_administrator(Arc::new(move |agent| agent == god));
            parcels.set_god_mode(Arc::new(move |agent| agent == god));
            let local_id = frame.parcels().unwrap().by_local_id(1).unwrap().local_id;
            scene_call(
                &frame,
                god,
                SceneCall::Arrive(login_pose(), [1.0, 0.0, 0.0]),
            )
            .reply()
            .await
            .unwrap();
            assert_eq!(
                owners(&frame, god, members).await,
                vec![3; 4096],
                "{label}: the parcel is the god's before the mark"
            );

            let marks = Arc::new(AtomicUsize::new(0));
            let services = GodMarkServices {
                staff: god_gate(god),
                // All three fields of the config, spelled out: the struct has
                // no others, so a `..Default::default()` here is needless.
                land: ferroan_scene::parcels::god::LandManagementConfig {
                    god_parcel_owner,
                    god_parcel_group,
                    god_parcel_name: "Admin Parcel".into(),
                },
                account_uri: base.clone(),
                scope: Uuid::nil(),
                groups: groups.clone(),
                marks: Arc::clone(&marks),
            };
            god_mark_post(Arc::clone(&frame), &services, god, local_id);
            // The resolution runs on its own task; wait for it, then let the
            // frame drain the post before reading.
            assert!(
                resolution_finished(&marks).await,
                "{label}: the resolution finished inside the bound; the count read {} instead of 0",
                marks.load(Ordering::Acquire)
            );
            round_trip(&frame, god).await;
            let read = owners(&frame, god, members).await;
            let wrong = read.iter().filter(|byte| **byte != expected).count();
            assert_eq!(
                read,
                vec![expected; 4096],
                "{label}: the mark stored what the two services answered, so all 4096 cells should read {expected} and {wrong} disagree"
            );
        }
        service.abort();
    }

    /// Which of the two paths a god mark takes (Q706). `god_mark_post` is
    /// synchronous and `#[tokio::test]` runs on the current thread, so a task
    /// `tokio::spawn`ed from it cannot have run by the time the call returns:
    /// the slot counter reads 1 only if the mark started a resolution. That
    /// makes the fast-path predicate `god_parcel_owner.is_nil() &&
    /// god_parcel_group.is_nil()` — the `IsNotZero()` halves of
    /// `LandManagementModule.cs` 2417 and 2422 — readable without a stubbed
    /// account service, and each of the four configurations answers for itself
    /// rather than for the `&&` that joins them.
    #[tokio::test]
    async fn the_god_mark_takes_a_slot_only_when_an_id_is_configured() {
        let owner = Uuid::from_u128(0xc0);
        let group = Uuid::from_u128(0xd0);
        let cases = [
            ("neither id configured", Uuid::nil(), Uuid::nil(), 0usize),
            ("owner only", owner, Uuid::nil(), 1),
            ("group only", Uuid::nil(), group, 1),
            ("both ids", owner, group, 1),
        ];
        for (label, god_parcel_owner, god_parcel_group, expected) in cases {
            let groups = GroupsClient::from_config(
                &ferroan_config::Config::parse("[Modules]\nSetup_GroupsModule=disabled\n").unwrap(),
            )
            .unwrap();
            let services = GodMarkServices {
                staff: god_gate(Uuid::from_u128(1)),
                land: ferroan_scene::parcels::god::LandManagementConfig {
                    god_parcel_owner,
                    god_parcel_group,
                    ..Default::default()
                },
                account_uri: "http://127.0.0.1:9".to_owned(),
                scope: Uuid::nil(),
                groups,
                marks: Arc::new(AtomicUsize::new(0)),
            };
            let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
            let answer = god_mark_post(frame, &services, Uuid::from_u128(1), 1);
            assert!(
                matches!(answer, SceneAnswer::Ready(Ok(SceneReply::Applied))),
                "{label}: a mark answers as applied whichever path it took"
            );
            assert_eq!(
                services.marks.load(Ordering::Acquire),
                expected,
                "{label}: the slot count is what the pin's two IsNotZero tests at 2417 and 2422 allow"
            );
            // Let the spawned task run to the end: the guard has to give the
            // slot back on the completing path too, not only on the one where
            // the task never starts. Both lookups answer at once here — port 9
            // on loopback refuses immediately, and a disabled groups module
            // returns false without I/O.
            assert!(
                resolution_finished(&services.marks).await,
                "{label}: the resolution finished and released its slot inside the bound; the count read {} instead of 0",
                services.marks.load(Ordering::Acquire)
            );
        }
    }

    /// A mark holds its slot for the length of its resolution (Q706). The cap
    /// is only a cap while a resolution's slot stays taken, and
    /// `the_god_mark_bound_refuses_past_the_cap_and_reports_it` presets the
    /// counter to the cap, so it reads the refusal branch without reading the
    /// accumulation behind it: a guard that gave the slot back the moment it
    /// was made would keep that test green and leave every mark past the first
    /// resolving at once. This one binds a listener and never accepts, so the
    /// account call connects and then waits for a reply that never comes and
    /// the slot is held across the wait. Dropping the listener ends the call
    /// and the slot comes back.
    #[tokio::test]
    async fn a_god_mark_holds_its_slot_until_the_lookup_answers() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let uri = format!("http://{}", listener.local_addr().unwrap());
        let groups = GroupsClient::from_config(
            &ferroan_config::Config::parse("[Modules]\nSetup_GroupsModule=disabled\n").unwrap(),
        )
        .unwrap();
        let services = GodMarkServices {
            staff: god_gate(Uuid::from_u128(1)),
            // One id configured, so the mark resolves instead of taking the
            // fast path; the owner is the configured one and the group is not.
            land: ferroan_scene::parcels::god::LandManagementConfig {
                god_parcel_owner: Uuid::from_u128(0xc0),
                ..Default::default()
            },
            account_uri: uri,
            scope: Uuid::nil(),
            groups,
            marks: Arc::new(AtomicUsize::new(0)),
        };
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        god_mark_post(Arc::clone(&frame), &services, Uuid::from_u128(1), 1);
        // The count is one from the moment the call returns whichever guard is
        // in place; what the wait tells apart is whether it is still one once
        // the spawned task has started and reached its read. The 200 ms is for
        // that start and not for the assertion: a task begins in microseconds
        // even on a loaded host, and the lookup cannot finish before the
        // listener is dropped, so no wait length makes this read 0 by accident.
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(
            services.marks.load(Ordering::Acquire),
            1,
            "the slot is held while the account lookup is in flight"
        );
        drop(listener);
        assert!(
            resolution_finished(&services.marks).await,
            "the lookup ended and gave its slot back; the count read {} instead of 0",
            services.marks.load(Ordering::Acquire)
        );
    }

    /// A mark from anyone the administrator rule refuses takes no slot and
    /// starts no resolution (Q706). The pin returns at `!sp.IsGod`
    /// (`LandManagementModule.cs` 2398) before it reads either configured id at
    /// 2417 or 2422, so an unprivileged agent on a circuit cannot spend the
    /// eight `parcel.god-marks` slots or drive outbound account and group calls;
    /// the post still goes to the frame, whose own gate — the same rule, read
    /// from the same [`StaffGate`] — sends the alert.
    #[tokio::test]
    async fn a_refused_mark_starts_no_resolution() {
        let groups = GroupsClient::from_config(
            &ferroan_config::Config::parse("[Modules]\nSetup_GroupsModule=disabled\n").unwrap(),
        )
        .unwrap();
        let services = GodMarkServices {
            // The gate admits `0xc0`, and the mark is from `0xc1`.
            staff: god_gate(Uuid::from_u128(0xc0)),
            // Both ids configured, so an ungated mark would resolve.
            land: ferroan_scene::parcels::god::LandManagementConfig {
                god_parcel_owner: Uuid::from_u128(0xc0),
                god_parcel_group: Uuid::from_u128(0xd0),
                ..Default::default()
            },
            account_uri: "http://127.0.0.1:9".to_owned(),
            scope: Uuid::nil(),
            groups,
            marks: Arc::new(AtomicUsize::new(0)),
        };
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let answer = god_mark_post(frame, &services, Uuid::from_u128(0xc1), 1);
        assert!(matches!(
            answer,
            SceneAnswer::Ready(Ok(SceneReply::Applied))
        ));
        assert_eq!(
            services.marks.load(Ordering::Acquire),
            0,
            "a refused mark spends neither a slot nor an outbound call"
        );
    }

    /// A grid administrator who has not turned god mode on is refused before
    /// the lookup (Q706's review FIX). 2398 reads `sp.IsGod`, the
    /// `GodController` flag, and on the shipped `[Permissions]` section neither
    /// mode key is on, so the constructor leaves `m_godlevel` at zero
    /// (`GodController.cs` 116-128); the only thing that moves it is the
    /// viewer's own toggle — `RequestGodlikePowers` reaches
    /// `UpdateGodLevels` (161-198) through `RequestGodMode` (213-222) — and
    /// that packet is not ported. 1731's `Permissions.IsGod` is a different
    /// rule and still admits this agent, which is the whole of the difference:
    /// `a_refused_mark_starts_no_resolution` covers a stranger, and this covers
    /// the agent the administrator rule would let through.
    ///
    /// The observable is the slot. The alert and the untouched parcel are the
    /// frame's, and `the_mark_refuses_a_grid_administrator_who_has_not_toggled`
    /// in `ferroan-scene` reads them off a viewer's feed; a refused mark posts
    /// straight through with both existence answers false, so the parcel cannot
    /// move here whatever the gate answers, and asserting that would prove
    /// nothing.
    #[tokio::test]
    async fn a_grid_administrator_who_has_not_toggled_spends_no_slot() {
        let groups = GroupsClient::from_config(
            &ferroan_config::Config::parse("[Modules]\nSetup_GroupsModule=disabled\n").unwrap(),
        )
        .unwrap();
        let staff = shipped_permissions_gate();
        let agent = Uuid::from_u128(0xc1);
        staff.note_level(agent, ferroan_region::staff::GOD_USER_LEVEL);
        assert!(
            staff.is_administrator(agent),
            "1731's rule admits a grid god at the level"
        );
        assert!(
            !staff.is_god_mode(agent, None),
            "2398's does not, and it reads the same cached level"
        );
        let services = GodMarkServices {
            staff,
            // Both ids configured, so an admitted mark would resolve.
            land: ferroan_scene::parcels::god::LandManagementConfig {
                god_parcel_owner: Uuid::from_u128(0xc0),
                god_parcel_group: Uuid::from_u128(0xd0),
                ..Default::default()
            },
            account_uri: "http://127.0.0.1:9".to_owned(),
            scope: Uuid::nil(),
            groups,
            marks: Arc::new(AtomicUsize::new(0)),
        };
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let answer = god_mark_post(frame, &services, agent, 1);
        assert!(matches!(
            answer,
            SceneAnswer::Ready(Ok(SceneReply::Applied))
        ));
        assert_eq!(
            services.marks.load(Ordering::Acquire),
            0,
            "the mark the gate refuses spends neither a slot nor an outbound call"
        );
    }

    /// The production install, covered in its halves (Q706's review, check 4,
    /// and Q658a's review, which added the third rule). `serve` puts all three
    /// agent rules on the frame's map through [`install_agent_rules`], and no
    /// test in this crate drives that call: every other god-mark test builds
    /// its own map and installs rules of its own, while `ParcelMap`'s defaults
    /// answer false — so deleting the call in `serve` would leave the suite
    /// green while a shipped region refused every mark. The source assertion
    /// below is what reddens on that deletion, in the shape
    /// `serve_installs_the_region_reprioritization` already uses; the rest is
    /// what reddens on any rule answering the wrong predicate.
    ///
    /// Three agents under three rules. On the shipped `[Permissions]` section a
    /// grid god at level 200 is an administrator under 1731 and not a god under
    /// 2398, and the estate owner is neither: that disagreement is the whole of
    /// Q706's FIX, and the level rule is the third answer beside it — 200 for
    /// the grid god and `None` for everyone whose level was never fetched. With
    /// `implicit_gods` and `region_owner_is_god` on, the estate owner is both
    /// folded rules — what a region that configured god mode looks like — and
    /// so is the grid god, whose level 200 clears the constructor's fill; the
    /// owner's level stays `None`, which 2562 freezes them on while both folds
    /// admit them.
    /// The map's own defaults are read first so the test cannot pass on rules
    /// another test left installed.
    #[test]
    fn install_agent_rules_puts_the_three_agent_rules_on_the_map() {
        // Q795d split `serve` into stages in `startup.rs`; the install lives
        // in `stage_estate`, so the source assertion reads that file.
        let body = include_str!("startup.rs");
        let call = body
            .find("install_agent_rules(")
            .map(|start| &body[start..])
            .expect("serve installs the agent rules on the frame's map");
        assert!(
            call.starts_with("install_agent_rules(map, &simulation.staff_gate())"),
            "the install must pass the frame's map and the region's own gate; what it \
             passes is `{}`",
            call.lines().next().unwrap_or("")
        );

        let owner = Uuid::from_u128(0xc0);
        let grid_god = Uuid::from_u128(0xc1);
        let stranger = Uuid::from_u128(0xc2);
        let frame = TerrainFrame::start_region(
            None,
            Some(ferroan_scene::parcels::test_parcel_cover(owner, 0)),
        )
        .unwrap();
        let parcels = frame.parcels().expect("the frame started with a map");
        assert!(
            !parcels.is_administrator(grid_god)
                && !parcels.is_god_mode(grid_god)
                && parcels.user_level(grid_god).is_none(),
            "the map's own defaults refuse everyone and know no level, which is what \
             makes the install load-bearing"
        );

        // The shipped section: 1731 admits the grid god, 2398 does not.
        let shipped = shipped_permissions_gate();
        shipped.note_level(grid_god, ferroan_region::staff::GOD_USER_LEVEL);
        install_agent_rules(parcels, &shipped);
        assert!(
            parcels.is_administrator(grid_god) && !parcels.is_god_mode(grid_god),
            "the disagreement the FIX turns on: 1731 admits this agent and the mark's \
             rule refuses it"
        );
        assert!(
            !parcels.is_administrator(owner) && !parcels.is_god_mode(owner),
            "the estate owner is neither on the shipped section"
        );
        assert!(
            !parcels.is_administrator(stranger) && !parcels.is_god_mode(stranger),
            "a stranger is neither under either rule"
        );
        assert_eq!(
            parcels.user_level(grid_god),
            Some(ferroan_region::staff::GOD_USER_LEVEL),
            "2562 reads the account level the region fetched, not either fold"
        );
        assert_eq!(
            parcels.user_level(owner),
            None,
            "an agent whose level was never fetched has none, which 2562 reads as 0"
        );

        // God mode configured: the estate owner is both, and so is the grid god.
        let mode = staff_gate_with_permissions(
            owner,
            "allow_grid_gods=true\nregion_owner_is_god=true\nimplicit_gods=true\n",
        );
        mode.note_level(grid_god, ferroan_region::staff::GOD_USER_LEVEL);
        install_agent_rules(parcels, &mode);
        assert!(
            parcels.is_administrator(owner) && parcels.is_god_mode(owner),
            "the estate owner is an administrator and a god once the mode keys are on"
        );
        assert!(
            parcels.is_administrator(grid_god) && parcels.is_god_mode(grid_god),
            "the grid god is both too: `implicit_gods` fills `m_godlevel` from the \
             level at construction (`GodController.cs` 116-120)"
        );
        assert!(
            !parcels.is_administrator(stranger) && !parcels.is_god_mode(stranger),
            "the stranger is still neither"
        );
        assert_eq!(
            parcels.user_level(grid_god),
            Some(ferroan_region::staff::GOD_USER_LEVEL),
            "the level rule reads the cache under both configurations"
        );
        assert_eq!(
            parcels.user_level(owner),
            None,
            "the estate owner's level stays unfetched: both folds admit them \
             and 2562 freezes them anyway, which is the second direction of \
             Q658a's FIX"
        );
    }

    /// The region's bound readouts are Prometheus counters, read the way
    /// `tests/currency_endpoints.rs` reads its own. The action is a parameter and
    /// not a default, because this bound calls [`ferroan_diag::drop_bound`] and so
    /// reports `drop` where most bounds in this crate report `refuse`; a helper
    /// that assumed one of the two reads a count of zero for the other.
    fn limit_hits(limit: &str, action: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"{action}\"}} ");
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
            .unwrap_or(0)
    }

    /// The region's door to both handlers, end to end in the crate that folds
    /// the permissions. `the_installed_mode_admits_the_stranger_s_stored_edit`
    /// is the same shape for Q647's edit, and it reads the store the way this
    /// one does: `frame.parcels()` is the map the frame *started* with, and a
    /// handler's write replaces the frame thread's copy — `ParcelMap::replaced`
    /// answers a new map — so the observable is the arrival overlay, which the
    /// frame builds on its own thread from the map it holds now.
    ///
    /// One parcel covers the whole 256 m region, so all four chunks' 4096 cells
    /// carry the same ownership byte and the assertions are over every cell
    /// rather than over a position. The byte's low nibble is `parcel_byte`'s
    /// ownership (`crates/ferroan-scene/src/parcels/overlay.rs` 126-146): 3 the
    /// parcel is the requester's, 2 it is group-owned and the requester a
    /// member, 1 another agent's. The two bits above the nibble are SoundLocal
    /// and not-SeeAVs, and neither the seed nor either handler's writes move
    /// them over this parcel: the seed holds SoundLocal off and SeeAVs on, and
    /// the reset stores SeeAVs on and a flag word without SoundLocal.
    ///
    /// The force owner goes through [`scene_call`], so this covers the region's
    /// arm and not only the frame's entry method. The mark goes through
    /// [`TerrainFrame::parcel_god_mark`] with the two service answers supplied:
    /// resolving them needs an account service, and
    /// `the_god_mark_bound_refuses_past_the_cap_and_reports_it` covers the
    /// resolution and the cap. A third post goes through [`scene_call`] with no
    /// configuration, which is the shipped region's answer and the fallback arm
    /// the login-scene closure bypasses.
    ///
    /// The closure's own routing is a separate test's: this one drives
    /// [`scene_call`]'s arms and the frame's entry methods, and
    /// `the_region_routes_a_viewer_god_mark_to_the_resolution` drives the
    /// login scene a mark really arrives through. The two are kept apart
    /// because the fallback arm is what a stock region reaches and the routed
    /// arm is what a configured one does, and a test that conflated them could
    /// not say which one stored.
    #[tokio::test]
    async fn a_region_post_reaches_the_frame_s_store() {
        let god = Uuid::from_u128(61);
        let forced = Uuid::from_u128(0xa2);
        let group = Uuid::from_u128(0xf0);
        let frame = TerrainFrame::start_region(
            None,
            Some(ferroan_scene::parcels::test_parcel_cover(
                god,
                ferroan_scene::parcels::god::SALE_AND_DIRECTORY
                    | ferroan_scene::parcels::edit::flags::CREATE_OBJECTS,
            )),
        )
        .unwrap();
        // The two rules the two handlers read — 1731's `Permissions.IsGod` for
        // the force owner and 2398's `sp.IsGod` for the mark — installed on the
        // map the frame's own gates read rather than folded from a config: this
        // test is about the post reaching the store, not about the mode.
        let parcels = frame.parcels().unwrap();
        parcels.set_administrator(Arc::new(move |agent| agent == god));
        parcels.set_god_mode(Arc::new(move |agent| agent == god));
        let local_id = frame.parcels().unwrap().by_local_id(1).unwrap().local_id;
        let none = std::collections::BTreeSet::new();
        let mut members = std::collections::BTreeSet::new();
        members.insert(group);

        // The parcel is the god's, so the god's own arrival reads 3.
        assert_eq!(owners(&frame, god, &none).await, vec![3; 4096]);

        // 1729-1747: the owner moves to the packet's and ForSale comes off with
        // the other three, so no branch of `parcel_byte` but the last is left.
        post_and_round_trip(
            &frame,
            god,
            SceneCall::ParcelGodForceOwner {
                local_id,
                owner: forced,
            },
        )
        .await;
        assert_eq!(
            owners(&frame, god, &none).await,
            vec![1; 4096],
            "1741 moved the parcel off the god and 1744 took ForSale off"
        );

        // 2392-2488 with only the group valid: 2473-2474 make the configured
        // group the owner and the group ownership, which is what the second
        // branch of `parcel_byte` reads for a member of it.
        scene_call(
            &frame,
            god,
            SceneCall::Arrive(login_pose(), [1.0, 0.0, 0.0]),
        )
        .reply()
        .await
        .unwrap();
        let land = ferroan_scene::parcels::god::LandManagementConfig {
            god_parcel_group: group,
            god_parcel_name: "Admin Parcel".into(),
            ..Default::default()
        };
        frame
            .parcel_god_mark(god, local_id, land, false, true)
            .unwrap();
        round_trip(&frame, god).await;
        assert_eq!(
            owners(&frame, god, &members).await,
            vec![2; 4096],
            "2473-2474 made the configured group the owner and the group owner"
        );

        // The shipped region: neither id configured, so the fallback arm posts
        // with both answers false and 2426-2430 stores nothing.
        post_and_round_trip(&frame, god, SceneCall::ParcelGodMark { local_id }).await;
        assert_eq!(
            owners(&frame, god, &members).await,
            vec![2; 4096],
            "2429 returned before the reset, so the mark left the parcel alone"
        );
    }

    /// Every cell's ownership byte, from an arrival overlay the frame builds on
    /// its own thread from the map it holds now.
    async fn owners(
        frame: &TerrainFrame,
        requester: Uuid,
        members: &std::collections::BTreeSet<Uuid>,
    ) -> Vec<u8> {
        let chunks = frame
            .arrival_overlay(requester, [128.0, 128.0, 25.0], false, members)
            .unwrap()
            .wait()
            .await
            .unwrap();
        chunks
            .iter()
            .flat_map(|chunk| chunk.data.iter().map(|byte| byte & 0x0f))
            .collect()
    }

    /// A parcel post carries no answer of its own, so it is followed by a
    /// round trip: `drain_inbound` runs on every request receipt, and the reply
    /// is what says the drain ran before the read below.
    async fn post_and_round_trip(frame: &TerrainFrame, agent: Uuid, call: SceneCall) {
        scene_call(frame, agent, call).reply().await.unwrap();
        round_trip(frame, agent).await;
    }

    async fn round_trip(frame: &TerrainFrame, agent: Uuid) {
        scene_call(frame, agent, SceneCall::AlwaysRun(true))
            .reply()
            .await
            .unwrap();
    }

    fn login_pose() -> ferroan_client::LoginPose {
        ferroan_client::LoginPose {
            position: [128.0, 128.0, 25.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            velocity: [0.0; 3],
            control_flags: 0,
            draw_distance: 255.0,
        }
    }

    /// Q624 self-review (check 4): the store's `bakedterrain` row reaches
    /// `TerrainFrame` only through `load_terrain`'s `baked = loaded.baked` and
    /// the `set_baked_terrain` install below it, and a frame test that calls
    /// `set_baked_terrain` itself leaves that wiring green while a region runs
    /// on the startup copy — the gap the sound-distance test below closes for
    /// `[Sounds] MaxDistance`. This seeds a terrain row at 21 and a distinct
    /// `bakedterrain` row at 100, drives `load_terrain` over the store and reads
    /// the baseline back: dropping `baked = loaded.baked`, skipping the install,
    /// or letting the startup copy clobber the stored row leaves 21.0 in place
    /// and reddens this.
    #[tokio::test]
    async fn load_terrain_installs_the_stored_baked_row_as_the_frame_baseline() {
        let dir = ferroan_testkit::TempDir::new("ferroan-region-baked");
        let path = dir.path().join("store.db");
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/persist/seeded.db");
        std::fs::copy(fixture, &path).unwrap();
        let connection = format!("Data Source={};Version=3", path.display());

        let mut server = Config::parse(
            "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n[GridService]\nGridServerURI=http://127.0.0.1:8003\n[PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n[GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n[Map]\nGenerateMaptiles=false\n",
        )
        .unwrap();
        server.set("DatabaseService", "StorageProvider", "SQLite");
        server.set("DatabaseService", "ConnectionString", &connection);
        let regions = Config::parse(
            "[Ferroan Test]\nRegionUUID=00000000-0000-0000-0000-000000000074\nLocation=1000,1001\nInternalAddress=127.0.0.1\nInternalPort=9100\nExternalHostName=127.0.0.1\n",
        )
        .unwrap();
        let config = RegionConfig::from_configs(&server, &regions).unwrap();
        assert!(
            config.object_store.is_some(),
            "the store reached the config"
        );

        // A terrain row at 21 and a distinct `bakedterrain` row at 100 for this
        // region: the store "had" a baked row, so `world_map` hands it back in
        // `WorldMap.baked` and `load_terrain` installs it, while the frame
        // thread's startup copy holds the terrain row's 21.
        let map = ferroan_scene::Heightmap::from_cells(256, 256, vec![21.0; 256 * 256]);
        let baked = ferroan_scene::Heightmap::from_cells(256, 256, vec![100.0; 256 * 256]);
        {
            let pool =
                ferroan_db::Pool::open(ferroan_db::Backend::Sqlite, &connection, &["RegionStore"])
                    .await
                    .unwrap();
            ferroan_scene::store_terrain(&pool, config.id, &map)
                .await
                .unwrap();
            ferroan_scene::store_baked_terrain(&pool, config.id, &baked)
                .await
                .unwrap();
            pool.close().await;
        }

        let frame = load_terrain(&config)
            .await
            .unwrap()
            .expect("load_terrain builds a frame");
        let installed = frame
            .baked_terrain()
            .unwrap()
            .wait()
            .await
            .unwrap()
            .expect("the store's bakedterrain row reached the frame");
        assert!(
            installed.cells().iter().all(|cell| *cell == 100.0),
            "the frame's baseline is the store's `bakedterrain` row (100.0), not the 21.0 terrain row the startup copy would hold: {:?}",
            &installed.cells()[..4]
        );
    }

    /// A server config with an optional `[EstateManagement]` section appended,
    /// for the two ignore keys `estate_access_ignores` reads under it.
    fn estate_config(estate_management: &str) -> RegionConfig {
        let server = Config::parse(&format!(
            "[Network]\nhttp_listener_port=9100\n\
             [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
             [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
             [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
             [Map]\nGenerateMaptiles=false\n{estate_management}"
        ))
        .unwrap();
        let regions = Config::parse(
            "[Ferroan Test]\nRegionUUID=00000000-0000-0000-0000-000000000074\n\
             Location=1000,1001\nInternalAddress=127.0.0.1\nInternalPort=9100\n\
             ExternalHostName=127.0.0.1\n",
        )
        .unwrap();
        RegionConfig::from_configs(&server, &regions).unwrap()
    }

    /// A stored estate row with both deny bits on and everything else at the
    /// pin's fresh values, the row a region whose operators stored the bits
    /// loads.
    fn stored_deny_row() -> ferroan_scene::StoredEstate {
        ferroan_scene::StoredEstate {
            estate_id: 120,
            regions: Vec::new(),
            name: "Deny".to_owned(),
            owner: Uuid::nil(),
            abuse_email: String::new(),
            parent_estate_id: 1,
            price_per_meter: 1,
            redirect_grid_x: 0,
            redirect_grid_y: 0,
            billable_factor: 0.0,
            sun_position: 0.0,
            allow_landmark: true,
            allow_parcel_changes: true,
            allow_set_home: true,
            use_global_time: false,
            fixed_sun: false,
            allow_voice: true,
            allow_direct_teleport: false,
            deny_anonymous: true,
            deny_identified: false,
            deny_transacted: false,
            abuse_email_to_estate_owner: false,
            block_dwell: false,
            estate_skip_scripts: false,
            reset_home_on_teleport: false,
            tax_free: false,
            public_access: true,
            deny_minors: true,
            allow_environment_override: false,
            managers: Vec::new(),
            users: Vec::new(),
            groups: Vec::new(),
            allowed_experiences: Vec::new(),
            key_experiences: Vec::new(),
            blocked_experiences: Vec::new(),
            bans: Vec::new(),
        }
    }

    /// The `DoDeny` factor the estate word reads: the pin's `GetEstateFlags`
    /// (2360-2405) reads the `DenyAnonymous` and `DenyMinors` properties,
    /// whose getters (EstateSettings.cs 156-159, 236-239) fold `DoDeny*`
    /// (307-308) into the stored bits, and `EstateManagementModule.RegionLoaded`
    /// (122-123) replaces the `true` initialisers with the negations of the
    /// two `[EstateManagement]` ignore keys at region load. The shipped
    /// `RegionServerDefaults.ini` 636-645 carries the section with both keys
    /// commented out, so a stock region stores the bits and does not answer
    /// them; a config without the section enforces (the module's field
    /// initialisers, 60-61); and each factor folds its own key only —
    /// `DoDenyAnonymous` from `IgnoreEstatePaymentAccessControl` (123). This
    /// drives `region_info_model_for` over a stored row with both bits on and
    /// the three config shapes, reading the word `estateupdateinfo`'s
    /// parameter 3 carries; the fixture's two `DoDeny` rows measure the same
    /// suppression on the pin's own property.
    #[test]
    fn the_estate_word_folds_the_deny_factor_the_config_carries() {
        let stored = stored_deny_row();

        // Stock: the section present, both keys absent, as the shipped ini
        // carries them commented out.
        let stock = estate_config("[EstateManagement]\nAllowRegionRestartFromClient=true\n");
        let word = region_info_model_for(&stock, None, Some(&stored)).estate_flags();
        assert_eq!(
            word & (1 << 23),
            0,
            "a stock region does not answer the stored DenyAnonymous"
        );
        assert_eq!(
            word & (1 << 30),
            0,
            "a stock region does not answer the stored DenyMinors"
        );

        // No section: the module's field initialisers keep both ignores
        // false, so both stored bits are answered.
        let bare = estate_config("");
        let word = region_info_model_for(&bare, None, Some(&stored)).estate_flags();
        assert_ne!(
            word & (1 << 23),
            0,
            "without the section DenyAnonymous is answered"
        );
        assert_ne!(
            word & (1 << 30),
            0,
            "without the section DenyMinors is answered"
        );

        // One key false and the other absent: each factor folds its own key,
        // and the absent payment key keeps its `GetBoolean` default of true.
        let mixed = estate_config("[EstateManagement]\nIgnoreEstateMinorAccessControl=false\n");
        let word = region_info_model_for(&mixed, None, Some(&stored)).estate_flags();
        assert_ne!(
            word & (1 << 30),
            0,
            "IgnoreEstateMinorAccessControl=false answers DenyMinors"
        );
        assert_eq!(
            word & (1 << 23),
            0,
            "an absent payment key still ignores DenyAnonymous"
        );
    }

    /// `[Sounds] MaxDistance` and `RegionInfo.RegionHandle` reach the frame only
    /// through `load_terrain`, and every frame test installs both by calling
    /// `TerrainFrame::set_sound` itself, so dropping that call would leave the
    /// suite green while the distance fell back to the 100 m default and the
    /// handle to 0. This drives `load_terrain` over the seeded store and reads
    /// both back out of one `TriggerSoundLimited`: the cut-off is the configured
    /// 42.5 m and not 100, and the packet carries the configured handle.
    /// `TriggerSoundLimited` reads no `SoundRadius`, so the stored part's 0 is
    /// not in the way.
    #[tokio::test]
    async fn load_terrain_installs_the_sounds_distance_and_the_region_handle() {
        let dir = ferroan_testkit::TempDir::new("ferroan-region-sound");
        let path = dir.path().join("store.db");
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/persist/seeded.db");
        std::fs::copy(fixture, &path).unwrap();
        let connection = format!("Data Source={};Version=3", path.display());

        let mut server = Config::parse(
            "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n[GridService]\nGridServerURI=http://127.0.0.1:8003\n[PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n[GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n[Map]\nGenerateMaptiles=false\n",
        )
        .unwrap();
        server.set("DatabaseService", "StorageProvider", "SQLite");
        server.set("DatabaseService", "ConnectionString", &connection);
        server.set("Sounds", "MaxDistance", "42.5");
        let regions = Config::parse(
            "[Ferroan Test]\nRegionUUID=00000000-0000-0000-0000-000000000074\nLocation=1000,1001\nInternalAddress=127.0.0.1\nInternalPort=9100\nExternalHostName=127.0.0.1\n",
        )
        .unwrap();

        let config = RegionConfig::from_configs(&server, &regions).unwrap();
        assert_eq!(
            config.sound_max_distance, 42.5,
            "the ini reached the config"
        );
        let handle = config.handle();
        assert_ne!(handle, 0, "Location gives a non-zero handle");
        assert!(
            config.object_store.is_some(),
            "the store reached the config"
        );

        let frame = load_terrain(&config)
            .await
            .unwrap()
            .expect("load_terrain builds a frame");
        let part = &frame.stored_groups()[0].parts[0];
        let at = part.group_position;
        let prim = part.uuid;

        // One viewer inside the configured distance and one past it. `arrive` is
        // what gives a posted pose the actor that makes it a root.
        let agents = [
            (Uuid::from_u128(0x710), at[0] + 20.0),
            (Uuid::from_u128(0x711), at[0] + 45.0),
        ];
        let mut feeds = Vec::new();
        for (agent, x) in agents {
            let feed = frame.new_feed();
            frame
                .attach(
                    agent,
                    ferroan_scene::ViewerLink {
                        feed: Arc::clone(&feed),
                        seeds_sent: Arc::new(std::sync::atomic::AtomicBool::new(false)),
                        circuit_open: Arc::new(std::sync::atomic::AtomicBool::new(true)),
                        look: Arc::new(ferroan_scene::AvatarLook {
                            first_name: "Sound".to_owned(),
                            last_name: "Resident".to_owned(),
                            title: String::new(),
                            visual_params: vec![1],
                            texture: vec![4],
                            height: 1.9,
                            hover: 0.0,
                        }),
                        teleport_flags: 1 << 7,
                        rights: ferroan_scene::DeleteRights::default(),
                        viewer_god: false,
                    },
                )
                .unwrap()
                .wait()
                .await
                .unwrap();
            let pose = ferroan_scene::Presence {
                position: [x, at[1], at[2]],
                rotation: [0.0, 0.0, 0.0, 1.0],
                velocity: [0.0, 0.0, 0.0],
                control_flags: 0,
                draw_distance: 255.0,
            };
            frame
                .post_login(agent, pose, Uuid::nil())
                .unwrap()
                .wait()
                .await
                .unwrap();
            frame
                .arrive(agent, pose, [1.0, 0.0, 0.0])
                .unwrap()
                .wait()
                .await
                .unwrap();
            feeds.push((agent, feed));
        }

        frame
            .trigger_sound_limited(ferroan_scene::sound::TriggerSoundLimited {
                object_id: prim,
                sound: Uuid::from_u128(0x610),
                volume: 0.8,
                min: [at[0] - 200.0, at[1] - 200.0, at[2] - 200.0],
                max: [at[0] + 200.0, at[1] + 200.0, at[2] + 200.0],
            })
            .unwrap();
        // A round trip through the frame thread, so the trigger above has been
        // served by the time it answers.
        let placed = frame
            .chat_positions(&agents.iter().map(|(agent, _)| *agent).collect::<Vec<_>>())
            .unwrap()
            .wait()
            .await
            .unwrap();
        for (agent, x) in agents {
            let found = *placed
                .get(&agent)
                .unwrap_or_else(|| panic!("{agent}: not a logged-in presence"));
            assert_eq!(found, [x, at[1], at[2]], "{agent}: the pose moved");
        }

        let mut heard = Vec::new();
        for (agent, feed) in &feeds {
            for packet in feed.take_avatar_packets(usize::MAX) {
                if let ferroan_scene::AvatarPacket::TriggeredSound(sound) = packet {
                    heard.push((*agent, sound));
                }
            }
        }
        assert_eq!(
            heard.len(),
            1,
            "only the presence inside the configured 42.5 m is served, got {heard:?}"
        );
        let (served, packet) = &heard[0];
        assert_eq!(*served, agents[0].0, "the farther presence was served");
        assert_eq!(packet.sound_id, Uuid::from_u128(0x610));
        assert_eq!(
            packet.handle, handle,
            "the frame carries RegionInfo.RegionHandle, not 0"
        );
        assert_eq!(packet.position, part.group_position);
    }

    /// The `[Sounds] Module` answer's only production path: the reader's gate
    /// rides `load_terrain`'s `set_sound` call as its third argument, and a
    /// Module key naming another assembly closes every door. The same trigger
    /// at the same distance that the sibling test (no Module key, gate open)
    /// serves one presence inside 42.5 m posts nothing here — so dropping the
    /// argument or hardcoding it open reddens this test, and the sibling
    /// reddens if the gate closes who should not be. (Q613)
    #[tokio::test]
    async fn load_terrain_silences_the_sound_doors_when_the_module_key_names_another_module() {
        let dir = ferroan_testkit::TempDir::new("ferroan-region-sound-gate");
        let path = dir.path().join("store.db");
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/persist/seeded.db");
        std::fs::copy(fixture, &path).unwrap();
        let connection = format!("Data Source={};Version=3", path.display());

        let mut server = Config::parse(
            "[Network]\nhttp_listener_port=9110\nbind_ip_address=127.0.0.2\n[GridService]\nGridServerURI=http://127.0.0.1:8003\n[PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n[GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n[Map]\nGenerateMaptiles=false\n",
        )
        .unwrap();
        server.set("DatabaseService", "StorageProvider", "SQLite");
        server.set("DatabaseService", "ConnectionString", &connection);
        server.set("Sounds", "MaxDistance", "42.5");
        server.set(
            "Sounds",
            "Module",
            "OpenSim.Region.CoreModules.dll:OtherModule",
        );
        let regions = Config::parse(
            "[Ferroan Test]\nRegionUUID=00000000-0000-0000-0000-000000000074\nLocation=1000,1001\nInternalAddress=127.0.0.1\nInternalPort=9110\nExternalHostName=127.0.0.1\n",
        )
        .unwrap();

        let config = RegionConfig::from_configs(&server, &regions).unwrap();
        assert_eq!(
            config.sound_max_distance, 42.5,
            "the distance still reads beside the Module key"
        );
        assert!(
            !config.sound_enabled,
            "the ini's Module key naming another assembly disables the gate"
        );

        let frame = load_terrain(&config)
            .await
            .unwrap()
            .expect("load_terrain builds a frame");
        let part = &frame.stored_groups()[0].parts[0];
        let at = part.group_position;
        let prim = part.uuid;

        // One viewer 20 m out — inside the configured 42.5 m, where the open
        // gate serves the packet.
        let agent = Uuid::from_u128(0x713);
        let feed = frame.new_feed();
        frame
            .attach(
                agent,
                ferroan_scene::ViewerLink {
                    feed: Arc::clone(&feed),
                    seeds_sent: Arc::new(std::sync::atomic::AtomicBool::new(false)),
                    circuit_open: Arc::new(std::sync::atomic::AtomicBool::new(true)),
                    look: Arc::new(ferroan_scene::AvatarLook {
                        first_name: "Sound".to_owned(),
                        last_name: "Gated".to_owned(),
                        title: String::new(),
                        visual_params: vec![1],
                        texture: vec![4],
                        height: 1.9,
                        hover: 0.0,
                    }),
                    teleport_flags: 1 << 7,
                    rights: ferroan_scene::DeleteRights::default(),
                    viewer_god: false,
                },
            )
            .unwrap()
            .wait()
            .await
            .unwrap();
        let pose = ferroan_scene::Presence {
            position: [at[0] + 20.0, at[1], at[2]],
            rotation: [0.0, 0.0, 0.0, 1.0],
            velocity: [0.0, 0.0, 0.0],
            control_flags: 0,
            draw_distance: 255.0,
        };
        frame
            .post_login(agent, pose, Uuid::nil())
            .unwrap()
            .wait()
            .await
            .unwrap();
        frame
            .arrive(agent, pose, [1.0, 0.0, 0.0])
            .unwrap()
            .wait()
            .await
            .unwrap();

        frame
            .trigger_sound_limited(ferroan_scene::sound::TriggerSoundLimited {
                object_id: prim,
                sound: Uuid::from_u128(0x611),
                volume: 0.8,
                min: [at[0] - 200.0, at[1] - 200.0, at[2] - 200.0],
                max: [at[0] + 200.0, at[1] + 200.0, at[2] + 200.0],
            })
            .unwrap();
        // A round trip through the frame thread, so the trigger above has been
        // served — or refused — by the time it answers.
        frame
            .chat_positions(&[agent])
            .unwrap()
            .wait()
            .await
            .unwrap();

        let heard: Vec<_> = feed
            .take_avatar_packets(usize::MAX)
            .into_iter()
            .filter(|packet| matches!(packet, ferroan_scene::AvatarPacket::TriggeredSound(_)))
            .collect();
        assert!(
            heard.is_empty(),
            "the closed gate posts nothing at the distance the open gate serves, got {heard:?}"
        );
    }

    /// `HandleSoundTrigger` (`LLClientView.cs` 9516–9525) invokes
    /// `OnSoundTrigger` with the circuit's agent id as the owner, the object and
    /// the parent, and the packet's own three ids are never read. Nothing else
    /// in the crate reaches that substitution: the frame tests call
    /// `TerrainFrame::trigger_sound` directly with the ids they choose, and
    /// `a_recorded_sound_trigger_packet_decodes_to_the_frame_post` stops at the
    /// post. So an arm that read `sound_id` for all three, or that dropped the
    /// substitution altogether, would leave the suite green. This drives
    /// `SceneCall::SoundTrigger` through `scene_call` and reads the three ids
    /// back out of the delivered packet.
    #[tokio::test]
    async fn a_viewer_sound_trigger_through_scene_call_carries_the_agents_three_ids() {
        let frame = TerrainFrame::start_without_map().unwrap();
        let agent = Uuid::from_u128(0x61d);
        let feed = frame.new_feed();
        frame
            .attach(
                agent,
                ferroan_scene::ViewerLink {
                    feed: Arc::clone(&feed),
                    seeds_sent: Arc::new(std::sync::atomic::AtomicBool::new(false)),
                    circuit_open: Arc::new(std::sync::atomic::AtomicBool::new(true)),
                    look: Arc::new(ferroan_scene::AvatarLook {
                        first_name: "Sound".to_owned(),
                        last_name: "Trigger".to_owned(),
                        title: String::new(),
                        visual_params: vec![1],
                        texture: vec![4],
                        height: 1.9,
                        hover: 0.0,
                    }),
                    teleport_flags: 1 << 7,
                    rights: ferroan_scene::DeleteRights::default(),
                    viewer_god: false,
                },
            )
            .unwrap()
            .wait()
            .await
            .unwrap();
        let pose = ferroan_scene::Presence {
            position: [128.0, 128.0, 25.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            velocity: [0.0, 0.0, 0.0],
            control_flags: 0,
            draw_distance: 255.0,
        };
        frame
            .post_login(agent, pose, Uuid::nil())
            .unwrap()
            .wait()
            .await
            .unwrap();
        // `arrive` is what gives a posted pose the actor that makes it a root,
        // and only a root is served.
        frame
            .arrive(agent, pose, [1.0, 0.0, 0.0])
            .unwrap()
            .wait()
            .await
            .unwrap();

        let sound = Uuid::from_u128(0x610);
        let position = [130.0, 128.0, 25.0];
        let handle = 0x202_0000_0007u64;
        let gain = 0.75f32;
        scene_call(
            &frame,
            agent,
            SceneCall::SoundTrigger {
                sound_id: sound,
                gain,
                position,
                handle,
            },
        )
        .reply()
        .await
        .unwrap();
        // A round trip through the frame thread, so the post above has been
        // served by the time it answers.
        frame
            .chat_positions(&[agent])
            .unwrap()
            .wait()
            .await
            .unwrap();

        let heard: Vec<_> = feed
            .take_avatar_packets(usize::MAX)
            .into_iter()
            .filter_map(|packet| match packet {
                ferroan_scene::AvatarPacket::TriggeredSound(sound) => Some(sound),
                _ => None,
            })
            .collect();
        assert_eq!(heard.len(), 1, "the triggering agent hears its own sound");
        let packet = &heard[0];
        assert_eq!(packet.sound_id, sound);
        assert_eq!(
            packet.owner_id, agent,
            "HandleSoundTrigger passes the agent for the owner"
        );
        assert_eq!(packet.object_id, agent, "and for the object");
        assert_eq!(packet.parent_id, agent, "and for the parent");
        assert_eq!(packet.handle, handle);
        assert_eq!(packet.position, position);
        assert_eq!(packet.gain, gain);
    }

    /// `RequestRegionInfo` (141, Q714) through `scene_call`: the arm routes to
    /// the frame, and the frame answers with one `RegionInfo` packet to the
    /// agent that asked.
    ///
    /// Three arms of this match are stubs that refuse, and they cover four
    /// variants between them — `SetRegionInfo`, the two (260) terrain writes,
    /// which share one arm through its `|` pattern, and
    /// `refreshmapvisibility`. The login-scene closure intercepts all four
    /// before the frame, so an arm written as another stub would leave the
    /// suite green while every viewer's Region tab stayed empty. This drives
    /// the call through `scene_call` and reads the packet back out of the
    /// requester's own feed.
    ///
    /// The agent is nobody in particular: not the estate owner and not a
    /// manager, and no gate is consulted on this route. That is the pin's
    /// shape, not an oversight — `HandleRequestRegionInfo`
    /// (`LLClientView.cs` 11352-11356) invokes `OnRegionInfoRequest` and
    /// `HandleRegionInfoRequest` (`EstateManagementModule.cs` 1894-1920) reads
    /// no permission, so every client that can ask can read the Region tab.
    /// Q715's `getinfo` is the row that gates on `CanIssueEstateCommand`
    /// (`LLClientView.cs` 11025), and a gate added here would make this test
    /// red for the wrong reason.
    #[tokio::test]
    async fn a_region_info_request_through_scene_call_reaches_the_requester() {
        let frame = TerrainFrame::start_without_map().unwrap();
        let agent = Uuid::from_u128(0x714);
        let feed = frame.new_feed();
        frame
            .attach(
                agent,
                ferroan_scene::ViewerLink {
                    feed: Arc::clone(&feed),
                    seeds_sent: Arc::new(std::sync::atomic::AtomicBool::new(false)),
                    circuit_open: Arc::new(std::sync::atomic::AtomicBool::new(true)),
                    look: Arc::new(ferroan_scene::AvatarLook {
                        first_name: "Region".to_owned(),
                        last_name: "Info".to_owned(),
                        title: String::new(),
                        visual_params: vec![1],
                        texture: vec![4],
                        height: 1.9,
                        hover: 0.0,
                    }),
                    teleport_flags: 1 << 7,
                    rights: ferroan_scene::DeleteRights::default(),
                    viewer_god: false,
                },
            )
            .unwrap()
            .wait()
            .await
            .unwrap();
        frame
            .set_region_info_model(ferroan_scene::RegionInfoModel {
                sim_name: "Q714 Route".to_owned(),
                region_type: "Basic".to_owned(),
                ..Default::default()
            })
            .unwrap()
            .wait()
            .await
            .unwrap();

        scene_call(&frame, agent, SceneCall::RequestRegionInfo)
            .reply()
            .await
            .unwrap();
        // A round trip through the frame thread, so the post above has been
        // served by the time it answers.
        frame
            .chat_positions(&[agent])
            .unwrap()
            .wait()
            .await
            .unwrap();

        let heard: Vec<_> = feed
            .take_avatar_packets(usize::MAX)
            .into_iter()
            .filter_map(|packet| match packet {
                ferroan_scene::AvatarPacket::RegionInfo(info) => Some(*info),
                _ => None,
            })
            .collect();
        assert_eq!(heard.len(), 1, "one RegionInfo to the viewer who asked");
        assert_eq!(heard[0].agent_data.agent_id, agent);
        assert_eq!(heard[0].region_info.sim_name, b"Q714 Route\0");
        assert_eq!(heard[0].region_info2.product_name, b"Basic\0");
    }

    /// Q829: the `GridUser` row an arrival writes carries the centre the
    /// character is created at and not the seat `terrain_login` lifted to. The
    /// scene test reads the frame's door; this reads the region's own write, so
    /// a `serve_agent` that went back to reporting the seat fails here. The map
    /// is the live login's geometry — the captured `start_pos` `<128, 128, 0>`
    /// (`fixtures/region-login/create-agent.request.json`) over a 25.0 m cell,
    /// the height of the generated pinhead-island's cell (128, 128) — where
    /// `movement_z` lifts the seat to 25.81 and the pin's `ArrivalCentreZ`
    /// (`JoltScene.cs` 1214-1221) puts the actor at 25.0 + 1.05 + 0.0 + 0.01.
    /// The expected centre is read off the committed capture in
    /// `fixtures/arrival-centre/` and not typed here: that capture is the C#
    /// region at the pin's own measurement over this cell, `26.059999465942383`,
    /// whose f32 is the `26.06` the row must carry, 0.25 m above the seat. A
    /// literal written from the formula would be the number Ferroan's arithmetic
    /// gives over the same cell, so a lift wrong in the same way as the literal
    /// would have passed.
    ///
    /// The region is opened through `with_region_ini` on an ini that says
    /// `physics = Jolt`, because Q829 gates the lift on the pose owner and not on
    /// the map: `ArrivalCentreZ` has one production caller, inside the Jolt
    /// module's `CreateAvatar`, so a region on D38's stand-in reports the seat
    /// and this row would read 25.81.
    #[tokio::test]
    async fn the_region_reports_the_centre_the_character_is_created_at() {
        let map = ferroan_scene::Heightmap::from_cells(256, 256, vec![25.0; 256 * 256]);
        // Q829: a Jolt region, opened through the one door that resolves the
        // operator's ini. `start_region` hands a config no door resolves, so its
        // frame answers D38's stand-in and the arrival is the seat; the same map
        // and the same login through that door answer 25.81 and redden below.
        let frame = Arc::new(
            TerrainFrame::with_region_ini(
                Some(map),
                None,
                Arc::default(),
                None,
                Default::default(),
                true,
                true,
                String::new(),
                Config::parse("[Startup]\nphysics = Jolt\n").expect("the region ini"),
            )
            .unwrap(),
        );
        let mut harness = Harness::with_god_account(Some(frame)).await;
        let expect = harness.admit(false, false).await;
        let socket = open(&harness, expect).await;
        wait_packet(&socket, RegionHandshake::ID).await;
        movement(&socket, expect, 2).await;
        tokio::time::timeout(Duration::from_secs(10), async {
            while harness.count("setposition") == 0 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("the root arrival reports a position");
        // The guard is dropped before `finish`, which needs the harness mutably.
        let text = {
            let requests = harness.requests.lock().unwrap();
            let field = requests
                .iter()
                .find(|fields| fields.get("METHOD") == Some(&Field::Str("setposition".into())))
                .and_then(|fields| fields.get("Position"))
                .unwrap_or_else(|| panic!("the root arrival posted a position"));
            match field {
                Field::Str(text) => text.clone(),
                _ => panic!("the posted position is not a string"),
            }
        };
        let mut coordinates = text
            .strip_prefix('<')
            .and_then(|rest| rest.strip_suffix('>'))
            .unwrap_or_else(|| panic!("a `<x, y, z>` vector, got {text:?}"))
            .split(',');
        let mut values = [0.0f32; 3];
        for value in &mut values {
            *value = coordinates
                .next()
                .unwrap_or_else(|| panic!("three coordinates, got {text:?}"))
                .trim()
                .parse()
                .unwrap_or_else(|error: std::num::ParseFloatError| panic!("{text:?}: {error}"));
        }
        assert!(
            coordinates.next().is_none(),
            "no fourth coordinate: {text:?}"
        );
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../fixtures/arrival-centre/exchanges.json"
        ))
        .expect("the arrival-centre capture parses");
        let captured: [f32; 3] =
            serde_json::from_value(fixture["online"]["arrival_position"].clone())
                .expect("the capture's arrival position is three decimals");
        assert_eq!(
            values, captured,
            "the row carries the arrival centre and not the 25.81 seat: {text}"
        );
        harness.finish().await.unwrap();
    }
}
