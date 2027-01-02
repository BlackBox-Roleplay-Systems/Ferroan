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
// Also cited, under its own notice (BSD-3-Clause (Halcyon)):
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Server.RegionServer/OpenSimBase.cs
//   Source/OpenSim.ApplicationPlugins.RegionModulesController/RegionModulesControllerPlugin.cs
//   Source/OpenSim.Region.CoreModules/Avatar/UserProfiles/UserProfileModule.cs
//   Source/OpenSim.Framework/GridInfo.cs
//   Source/OpenSim.Region.CoreModules/Scripting/LSLHttp/UrlModule.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPartInventory.cs
//   Source/OpenSim.Region.CoreModules/Scripting/EMailModules/EmailModule.cs
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//   Source/OpenSim.Framework/RegionInfo.cs
//   Source/OpenSim.Services.Interfaces/IGridService.cs
//   Source/OpenSim.Region.CoreModules/ServiceConnectorsOut/Grid/RegionGridServiceConnector.cs
//   plus 28 more, each cited with its lines in the comments below.
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's startup: `serve` split into one function per stage, in the
//! order the stages run, with the driver that calls them at the top of this
//! file.
//!
//! Q795d moved these out of the region binary's `main.rs`. The stage split
//! is the one place the move is not a pure one: every statement keeps its
//! order inside its stage, and what a stage needs arrives as an argument
//! and what it makes leaves as a return value, so no behaviour, log line
//! or error text changed. The only text a stage body loses is a `mut` the
//! split leaves unused once the mutable use moved to a later stage, and
//! the command reports each one. A stage also declares
//! `#[allow(clippy::needless_borrow)]`, because the frozen lines borrow
//! names `serve` held owned and the stage takes them as references, the
//! shape clippy reads as a needless borrow of the reference. The split
//! command re-runs the move:
//! `cargo xtask frame-split split-region all` reads an unsplit `main.rs`,
//! cuts the areas' items and `serve`'s segments at the anchors in
//! `xtask/src/region_split.rs`, and rewrites this file, its two siblings and
//! `main.rs`; it refuses a `main.rs` that already declares the modules, so
//! a later round resolves in the child modules, or restores the unsplit
//! base and re-runs. The measurement behind the split and the rest of the
//! map are in [docs/found/Q795.md](../../../docs/found/Q795.md).

use super::circuit_dispatch::dispatch_circuits;
use super::*;
use ferroan_client::CircuitServer;
use ferroan_client::ServerTeleportHub;
use ferroan_region::authentication::AuthClient;
use ferroan_region::authentication::AuthenticationService;
use ferroan_region::grid::GridClient;
use ferroan_region::inventory::InventoryClient;
use ferroan_region::region_restart::RegionEnd;
use ferroan_region::remote_admin::BindPolicy;
use ferroan_region::settings::region_info_model_for;
use ferroan_region::source_hop::HopEnv;
use ferroan_region::source_hop::HopPresence;
use ferroan_region::status::StatusState;
use ferroan_region::status::metrics_router;
use ferroan_region::status::region_router;
use std::sync::OnceLock;
use tokio::sync::watch;

/// One start's clear and its configuration read, split out of [`start_region`]
/// so a test can drive both without reaching the run.
///
/// The clear is here and not in the loop, and
/// [`run_starts`](ferroan_region::region_restart::run_starts) records why at
/// length: the clear empties one process-global cell, so a loop that emptied it
/// between generations would wipe a readout another start in the same process
/// was measuring. Two witnesses cover the pair, one each side of the split.
/// `the_loop_leaves_the_readout_alone` in `ferroan_region`'s library proves the
/// loop omits it, and `the_start_clears_the_readout_before_it_loads` in the
/// binary's own test module proves this function makes it — neither can see the
/// other's half, and deleting the call here reddens only the second.
pub(super) fn start_config(load: &RegionLoad) -> Result<RegionConfig, RunError> {
    ferroan_region::region_restart::prepare();
    let config = RegionConfig::load(load)?;
    Ok(config)
}

/// One start of the region binary: the clear, the configuration read and the
/// run. The binary builds its runtime once and hands this to
/// [`run_starts`](ferroan_region::region_restart::run_starts) as the loop's
/// start, so every generation is this function and the loop is the only thing
/// between them.
///
/// The configuration is read inside the start, so an edit an operator made
/// during the restart takes effect. The pin passes its process-level `Config`
/// to `SetupScene` instead (`OpenSimBase.cs` 452) and does not re-read the ini,
/// and `docs/found/Q819.md` records the divergence.
///
/// `store` is the region's saved-script store (Q802): the binary's `run`
/// creates one per process and the loop clones it into every generation, so
/// a stop's save writes the entries into it and the next start's walk reads
/// them back. [`stage_environment`] installs it in the frame before the walk
/// starts an item.
pub(super) async fn start_region(
    load: &RegionLoad,
    store: Arc<ferroan_scene::script_store::ScriptStore>,
) -> Result<RegionEnd, RunError> {
    serve(start_config(load)?, store).await
}

pub(super) async fn serve(
    mut config: RegionConfig,
    store: Arc<ferroan_scene::script_store::ScriptStore>,
) -> Result<RegionEnd, RunError> {
    // Q819: this start's restart request, armed before the first stage so a
    // request that arrives while the region is still starting is answered by
    // this start rather than left for the next one. `serve` is called again by
    // the binary's loop only when it answers `RegionEnd::Restart`, and the next
    // start arms a channel at `false`, so a request made with no start running
    // is dropped and never fires on a start that did not ask for it.
    let restart = ferroan_region::region_restart::arm();
    // Q692: this start's process-end request, armed beside the restart's and for
    // the same reason. `XmlRpcShutdownMethod` 614–620 arms a timer whose
    // `Elapsed` handler is `m_application.Shutdown()` (627–630), so the pin's
    // process ends on a deadline the request set; here the deadline is held by
    // `crate::region_lifecycle`'s one worker and this is the door it fires. A
    // request that arrives while no start is armed is dropped rather than
    // answered by the next one, exactly as the restart's is.
    let end = ferroan_region::region_lifecycle::arm();
    let (log_guard, terrain, region_settings) = stage_config(&mut config).await?;
    // Q445: the fourth element is the services holder — the strong `Arc` the
    // installed doors' weak references upgrade. Holding it to the end of the
    // run is the use: the frame closes, the thread's source and the doors go
    // with it, and an abandoned lane worker's upgrade then answers the pin's
    // missing-store returns (D240). The fifth is Q370b's outbound mail worker's
    // end, held for the same reason: it is dropped after `stage_shutdown` has run
    // the region's close, and its drop is what ends that one worker.
    // Q847: the instant-message route's seat. `stage_environment` fills it when
    // the door installs, before the script walk starts an item; the shutdown
    // stage takes it from here and joins the delivery thread. Held by this
    // local for the run, the way `_services` above is.
    let mut instant_message: Option<ferroan_region::instant_message_door::ScriptInstantMessage> =
        None;
    // Q843: the two outbound script doors' seat, for the same reason and in the
    // same shape. `stage_environment` fills it when both doors install, before
    // the script walk starts an item; the shutdown stage takes it from here and
    // ends both. Held by this local for the run.
    let mut script_outbound: Option<ferroan_region::script_outbound::ScriptOutboundDoors> = None;
    // Q944: the region's outbound grid send's seat, for the same reason and in
    // the same shape. `stage_environment` fills it when the route builds, before
    // the script walk starts an item; the shutdown stage takes it from here and
    // closes the queue, which ends the worker. Held by this local for the run.
    let mut grid_send: Option<Arc<ferroan_region::grid_send::GridSendRoute>> = None;
    let (mut start_chat, mut object_backup, environment_module, _services, _email_egress) =
        stage_environment(
            &mut config,
            &terrain,
            &region_settings,
            store,
            &mut instant_message,
            &mut script_outbound,
            &mut grid_send,
        )
        .await?;
    // Q690: the region's runtime stop, which `admin_delete_region` and
    // `admin_close_region` run. The slot is built here and the handle installed
    // after `stage_workers`, which is the stage that yields the simulation the
    // stop needs; the listener that carries the slot is built before it, so the
    // slot is what carries the handle across that order.
    let stop_slot = Arc::new(ferroan_region::remote_admin::StopSlot::new());
    let (
        mut shutdown,
        meters,
        circuit,
        listener,
        metrics_listener,
        remote_admin_shared,
        remote_admin_listener,
    ) = stage_listeners(&config, &terrain, &start_chat, &stop_slot).await?;
    let (
        fetch,
        caps,
        region_info_jobs,
        region_info_inbox,
        region_info_gate,
        estate_access_context,
        estate_change_info_caps,
        media,
        experience_caps,
        environment_caps,
        simulator_features_caps,
    ) = stage_caps(&config, &terrain).await?;
    let (
        mut simulation,
        agents,
        mut child_drive,
        mut take_drive,
        mut buy_drive,
        mut set_home_drive,
        mut appearance_save,
        mut item_delete,
        mut attachment_save,
        mut terrain_save,
        mut terrain_decode,
        mut notecard_store,
        mut cross_drive,
        mut rez_drive,
        mut script_rez_drive,
        mut rez_new_script_drive,
        mut give_drive,
        mut remote_load_drive,
        mut response_drive,
        mut inventory_ops_drive,
        mut notecard_drive,
        mut transfer_drive,
        offer_sender,
        mut offer_drive,
        mut account_drive,
        mut owner_name_drive,
        mut landmark_drive,
        mut group_powers_drive,
        region_write_drive,
        teleport_hub,
    ) = stage_workers(
        &config,
        &terrain,
        &region_settings,
        &start_chat,
        environment_module,
        &circuit,
        &caps,
        &fetch,
        &media,
        &experience_caps,
        &meters,
        &object_backup,
    )
    .await?;
    // Q569f: the environment cap's two handles. The stage above built the
    // simulation the module lives in and installed it on the frame, so this is
    // the first point both the light-share walk's registry and the replies'
    // `regionID` exist; until it runs the cap answers 501, and the listener
    // does not serve until after. The registry is the same one the chain above
    // was built from and the module the same `Arc` the frame holds.
    environment_caps.bind(caps.clone(), simulation.environment());
    // Q918: the same two handles for the `SimulatorFeatures` cap, on the same
    // precedent — the feature store the stage above built the simulation around
    // and the registry the chain was built from. Until this runs the cap answers
    // 501, and the listener does not serve until after.
    simulator_features_caps.bind(simulation.features(), caps.clone());
    // Q569f: the two handles the setters read that the gets and the delete do
    // not. The estate gate is the region's own and the same one the estate row's
    // cap binds in `stage_estate`, because both setters ask
    // `CanIssueEstateCommand` (554, 729) and the pin asks the scene's
    // permissions module; the asset service is `SetExtEnvironmentSettings` 593's
    // day-environment fetch, which the pin takes from `m_scene.AssetService`
    // (`RegionLoaded` 137-142, where a null one disables the whole module). It
    // is built here rather than shared with the stages above because those build
    // one inside an `if let Some(frame)` and this cap outlives all of them; the
    // builder, the redirect policy and the timeout are the ones every other site
    // in this file uses, and an unset `asset_server_uri` answers `None`, which
    // is the pin's null service and leaves the day-asset arm's 501 to say so.
    environment_caps.bind_gate(simulation.staff_gate());
    // The script arm of a saved item (Q857) asks
    // `PermissionsModule.IsAdministrator` (617-631) twice — 1426 for the
    // configured editor set and 2089 for the override — and it takes the
    // region's own gate, cloned here on the precedent above: the estate owner
    // and the manager list it answers from live behind the gate's own locks and
    // the estate load below writes through them, while the flags it copies come
    // from the config and nothing at runtime changes one.
    fetch.bind_staff(simulation.staff_gate());
    let environment_assets = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(30))
        .build()
        .ok()
        .and_then(|http| AssetClient::new(&config.asset_server_uri, http));
    environment_caps.bind_assets(environment_assets);
    // Q690: attach the region's stop. `kick` is left out because the sender that
    // flips the circuits watch ends `stage_circuits`'s dispatch task and with it
    // the process, and the remote-admin listener is what answers the call that
    // stops the region; `RegionStop::stop` takes `Scene.Close`'s kick loop over
    // the sessions instead. `save` is this region's writer through the queue-only
    // seat: a stop queues the batch `Backup(true)` collected on it and leaves the
    // writer's task handle to the shutdown, which sends the finish message and
    // joins it. A store that writes no backups has no writer and the seat is
    // `None`, the absence `start_object_backup` logged.
    stop_slot.install(Arc::new(ferroan_region::region_stop::RegionStop::new(
        config.id,
        config.name.clone(),
        terrain.clone(),
        simulation.clone(),
        None,
        start_chat.clone(),
        object_backup
            .as_ref()
            .map(|live| BackupSink::Shared(live.sender())),
        ferroan_region::region_stop::STOP_BOUND,
    )));
    let mut environment_store_drive = None;
    let mut estate_fanout_drive = None;
    let mut estate_fanout_jobs = None;
    let (mut region_write_drive, mut estate_write_drive, estate_connector) = stage_estate(
        &config,
        &mut simulation,
        &terrain,
        &region_settings,
        &caps,
        &region_info_gate,
        &estate_access_context,
        &estate_change_info_caps,
        &experience_caps,
        region_info_inbox,
        region_write_drive,
        &mut environment_store_drive,
        &mut estate_fanout_drive,
        &mut estate_fanout_jobs,
    )
    .await?;
    // Q942's first finding needs a delivery handle in two places that start at
    // different stages: the group subscription `grid_instant_message::attach`
    // builds for the region's XML-RPC dispatch, and the group chat and notice
    // create paths `stage_circuits` builds inside the circuit dispatch. Both must
    // spend from **one** budget, because `FrameDelivery::new` allocates a fresh
    // `DeliveryBudget` and a clone shares it — Q942's second finding, and
    // [docs/limits/region.group-chat-deliveries.md](../../../docs/limits/region.group-chat-deliveries.md)
    // registers one aggregate for the region. So the handle is built here, from
    // the same `terrain` both consumers read, and split the way `estate_connector`
    // is split below: a clone to `stage_http`, the original moved to
    // `stage_circuits`. A region with no frame has nothing to deliver and no
    // subscriber is built, so the two are `Some` together.
    let group_delivery: Option<Arc<dyn ferroan_region::group_chat::Delivery>> =
        terrain.as_ref().map(|frame| {
            let delivery: Arc<dyn ferroan_region::group_chat::Delivery> = Arc::new(
                ferroan_region::group_chat::FrameDelivery::new(Arc::clone(frame)),
            );
            delivery
        });
    let (
        mut http,
        stop_http,
        mut metrics_task,
        stop_metrics,
        mut remote_admin_task,
        stop_remote_admin,
        estate_handler,
    ) = stage_http(
        &config,
        &terrain,
        &region_settings,
        &log_guard,
        &meters,
        &simulation,
        &caps,
        &region_info_jobs,
        &remote_admin_shared,
        listener,
        metrics_listener,
        remote_admin_listener,
        &teleport_hub,
        estate_connector.clone(),
        group_delivery.clone(),
        offer_sender,
    )
    .await?;
    // Q675: the region's one map upload worker. It draws the tile from a
    // reading the frame thread answers (`ferroan_scene`'s
    // `map_tile_snapshot`), cuts it into 256 m cells, encodes each at quality
    // 95 and posts them; the registration request `stage_register` raises is
    // its first drawing and the refresh interval its later ones. A module that
    // is off starts nothing and arms no timer, and a region with no frame has
    // nothing to draw.
    let mut map_upload = terrain
        .as_ref()
        .and_then(|frame| config.map_image.spawn(frame.clone()));
    let (grid, terrain, stop_http, stop_metrics, stop_remote_admin) = stage_register(
        &config,
        &mut simulation,
        &mut object_backup,
        &mut map_upload,
        &mut child_drive,
        &mut take_drive,
        &mut buy_drive,
        &mut set_home_drive,
        &mut appearance_save,
        &mut item_delete,
        &mut attachment_save,
        &mut terrain_save,
        &mut terrain_decode,
        &mut notecard_store,
        &mut cross_drive,
        &mut rez_drive,
        &mut script_rez_drive,
        &mut rez_new_script_drive,
        &mut region_write_drive,
        &mut environment_store_drive,
        &mut estate_fanout_drive,
        &mut estate_write_drive,
        &mut give_drive,
        &mut remote_load_drive,
        &mut response_drive,
        &mut inventory_ops_drive,
        &mut notecard_drive,
        &mut transfer_drive,
        &mut offer_drive,
        &mut account_drive,
        &mut owner_name_drive,
        &mut landmark_drive,
        &mut group_powers_drive,
        &mut http,
        stop_http,
        &mut metrics_task,
        stop_metrics,
        &mut remote_admin_task,
        stop_remote_admin,
        terrain,
        &meters,
    )
    .await?;
    let (outcome, terrain_hold, restart_requested) = stage_circuits(
        &config,
        circuit,
        terrain,
        agents,
        &mut simulation,
        &caps,
        &region_info_jobs,
        &mut shutdown,
        &mut http,
        estate_handler,
        estate_connector,
        group_delivery,
        // Q768: the route between regions, cloned out of the seat `stage_environment`
        // filled above for Q944. The seat keeps the original for `stage_shutdown`
        // to close and this clone is the away queue's onward leg, so the queue's
        // worker and the route outlive each other by exactly the length of the
        // dispatch closure that holds the queue.
        grid_send.clone(),
        estate_fanout_jobs,
        restart,
        end,
    )
    .await?;
    stage_shutdown(
        &config,
        &meters,
        grid,
        &mut simulation,
        &mut object_backup,
        &mut map_upload,
        &mut child_drive,
        &mut take_drive,
        &mut buy_drive,
        &mut set_home_drive,
        &mut appearance_save,
        &mut item_delete,
        &mut attachment_save,
        &mut terrain_save,
        &mut terrain_decode,
        &mut notecard_store,
        &mut cross_drive,
        &mut rez_drive,
        &mut script_rez_drive,
        &mut rez_new_script_drive,
        &mut region_write_drive,
        &mut environment_store_drive,
        &mut estate_fanout_drive,
        &mut estate_write_drive,
        &mut remote_load_drive,
        &mut notecard_drive,
        &mut transfer_drive,
        &mut account_drive,
        &mut inventory_ops_drive,
        &mut owner_name_drive,
        &mut landmark_drive,
        &mut group_powers_drive,
        &mut start_chat,
        &mut instant_message,
        &mut script_outbound,
        &mut grid_send,
        &mut http,
        stop_http,
        &mut metrics_task,
        stop_metrics,
        &mut remote_admin_task,
        stop_remote_admin,
        outcome,
        terrain_hold,
        restart_requested,
    )
    .await
}

/// The region's opening: the log, the prioritization warning, the
/// experience connector, the terrain and the stored settings.
#[allow(clippy::needless_borrow)]
async fn stage_config(
    mut config: &mut RegionConfig,
) -> Result<
    (
        ferroan_log::Guard,
        Option<Arc<TerrainFrame>>,
        Option<Arc<ferroan_scene::RegionSettings>>,
    ),
    RunError,
> {
    let log_guard = ferroan_log::install(&config.logs)?;
    // The map image module's one line, held by the configuration read that ran
    // before this install and written here once the layer exists
    // (`MapImageService::write_notice`).
    config.map_image.write_notice();
    if ferroan_region::config::prioritization_scheme_differs(
        config.prioritization_scheme.as_deref(),
    ) {
        let scheme = config.prioritization_scheme.as_deref().unwrap_or("").trim();
        tracing::warn!(
            "ferroan-region: [InterestManagement] UpdatePrioritizationScheme is {scheme}; entity updates use BestAvatarResponsiveness"
        );
    }
    // The experience connector the shipped includes select (Grid.ini 29 and
    // GridHypergrid.ini 35 the remote one; Standalone.ini 26 and 134–135 the
    // local one with its in-process MySQL service): it opens here, before the
    // terrain, as the pin's module loader initialises the connectors before
    // the region loads. A grid region whose remote connector cannot name its
    // service does not start, the loader's catch not covering Initialise's
    // throw; a standalone region whose store cannot load starts with the
    // connector off, as C# logs and stays disabled. The opened client is held
    // on the config the agent dispatch carries, for the caps module Q643
    // ports.
    config.resolve_experience().await?;
    // The groups connector the shipped includes select (the standalone
    // ini's `[Groups]` section names the local connector: the region's groups
    // service over the `os_groups` tables): it opens here, before the terrain,
    // as the pin's module loader initialises the connectors before the region
    // loads. A local open that fails stops the start: the pin's
    // `GroupsServiceLocalConnectorModule.Initialise` throws from its
    // `GroupsServiceBase` constructor (74-94), and the loader calls
    // `Initialise` outside the catch that wraps only `CreateInstance`
    // (`RegionModulesControllerPlugin.cs` 173-184). Ferroan's `Pool::open`
    // does not migrate (Q33a): a fresh groups.db stops the start here, and a
    // C#-migrated file opens as at the pin (`docs/found/Q747.md`).
    config.resolve_groups().await?;
    // Q860: the profile service the `[UserProfiles]` section names. The pin
    // resolves `ProfileServiceURL`'s host inside `UserProfileModule.Initialise`
    // and throws when it does not resolve (`UserProfileModule.cs` 294-302), and
    // the loader calls `Initialise` outside the catch around `CreateInstance`
    // (`RegionModulesControllerPlugin.cs` 173-184), so a mistyped service host
    // leaves the region not started rather than running with four reads that
    // cannot answer. It runs before the terrain, as the pin's module loader
    // initialises before the region loads.
    config.resolve_profiles().await?;
    // Q370b: the second half of the `[SMTP]` read — the pin's `Initialise`
    // resolves `SMTP_SERVER_HOSTNAME` inside its constructor
    // (`GridInfo.cs` 263-271), so the read cannot finish until the host
    // resolves or fails. A failure logs and returns (156-161), leaving
    // `m_Enabled` at its false initial: 213 is the only place it is set. It
    // runs before the terrain, as the pin's module loader initialises before
    // the region loads.
    config.resolve_email().await;
    // Q844a: the second half of the URL module's `[Network]` read — the pin's
    // `Initialise` resolves `ExternalHostNameForLSL` through
    // `Util.GetHostFromDNS` (`UrlModule.cs` 152) and assigns `m_enabled` only
    // where it answered (160), so the read cannot finish until the host
    // resolves or fails. A failure logs and returns (153-158), leaving
    // `m_enabled` at its false initial from 122; a total that is not a signed
    // 32-bit integer throws out of `GetInt` at 166 with no `catch` around it,
    // and the loader calls `Initialise` outside the catch that wraps only
    // `CreateInstance` (`RegionModulesControllerPlugin.cs` 173-184), so the
    // region does not start. Both halves run before the terrain, as the pin's
    // module loader initialises before the region loads.
    config.resolve_url().await?;
    let terrain = load_terrain(&config).await?;
    // `AttachmentsModule.RegionLoaded`'s console half (Q571b): the four
    // commands register only past the gate (111–121 returns before the
    // registrations at 123–150), and the gate's warning is the pin's text,
    // typo included (119). The remote console is Ferroan's only console
    // surface, so all four land there — including the one the pin puts on the
    // region console (`docs/found/Q571b.md` records the mapping); the console
    // exists only with `[Network] ConsoleUser`, and
    // `register_console_command` is a no-op without it, as the pin's
    // `m_regionConsole?.AddCommand` is without a region console.
    if let Some(frame) = &terrain {
        let active = frame
            .attachments_active()
            .map_err(|error| RunError::Terrain(error.to_string()))?
            .wait()
            .await
            .map_err(|error| RunError::Terrain(error.to_string()))?;
        if active {
            register_attachments_console(Arc::clone(frame), &log_guard);
        } else if config.attachments.enabled {
            tracing::warn!("{}", ferroan_scene::attachments::GATE_WARNING);
        }
    }
    // The stored region settings are read before the script walk: the
    // pin's `CreateScriptInstance` returns before starting an item when
    // `RegionSettings.DisableScripts` is on
    // (SceneObjectPartInventory.cs:494), so the walk needs the stored
    // answer. The load also overlays the handshake, which the walk does
    // not read.
    let region_settings = load_stored_settings(&mut config).await?;
    Ok((log_guard, terrain, region_settings))
}

/// Q844a: the one line the pin writes when a URL gate refused
/// (`UrlModule.cs` 141, 148 and 156 at Pin10 `7dbaf74dd6`, each
/// `m_log.LogWarning("[URL MODULE]: " + m_ErrorStr)`), and what an operator
/// reads instead of a region whose every grant denies with a reason nothing
/// printed.
///
/// [`ferroan_region::lsl_http::UrlConfig::enabled`] false implies `error` holds one of the
/// three texts [`ferroan_region::config::url_settings`] and
/// [`ferroan_region::config::settle_url_host`] write: all three refusals set it, and the
/// only path that enables the module clears it. The pin logs on the same
/// condition — 141, 148 and 156 are the three `else` arms of `Initialise`, and
/// nothing else reaches `m_enabled = true` at 160 — so the guard is the pin's and
/// not a hedge, and a config that is off with no text would mean a fourth refusal
/// was added without one here.
fn warn_url_module_off(config: &ferroan_region::lsl_http::UrlConfig) {
    if !config.enabled {
        tracing::warn!("[URL MODULE]: {}", config.error);
    }
}

/// The region's environment: the simulator geometry and grid, the
/// chat route, the backup worker, the
/// environment module and the control plane.
///
/// `instant_message` is the Q847 route's slot, filled when the door installs
/// and left `None` when it does not. It is an out parameter and not an element
/// of the tuple below because the driver's wiring test pins that tuple's shape
/// — the fourth element is the services holder the driver holds for the run —
/// and this row may not edit the driver. `script_outbound` is Q843's seat for
/// the same reason and in the same shape, and `grid_send` is Q944's: the
/// region's outbound grid send, filled when the route builds and left `None`
/// when the region has no terrain to mount it on. The shutdown stage takes it
/// from there and closes the queue, which is what ends the worker.
#[allow(clippy::needless_borrow)]
async fn stage_environment(
    config: &mut RegionConfig,
    terrain: &Option<Arc<TerrainFrame>>,
    region_settings: &Option<Arc<ferroan_scene::RegionSettings>>,
    store: Arc<ferroan_scene::script_store::ScriptStore>,
    instant_message: &mut Option<ferroan_region::instant_message_door::ScriptInstantMessage>,
    script_outbound: &mut Option<ferroan_region::script_outbound::ScriptOutboundDoors>,
    grid_send: &mut Option<Arc<ferroan_region::grid_send::GridSendRoute>>,
) -> Result<
    (
        Option<Arc<Mutex<ferroan_region::region_scripts::StartChat>>>,
        Option<LiveBackup>,
        ferroan_scene::EnvironmentModule,
        // Q445: the strong holder of the region's services, which the
        // installed source reaches weakly (D240). The caller holds it for
        // the region's run; nothing reads it.
        Arc<ferroan_region::service_door::RegionServices>,
        // Q370b: the outbound mail worker's end. The caller holds it for the
        // region's run and nothing reads it; its drop ends the worker.
        Option<EmailEgress>,
    ),
    RunError,
> {
    // Q460: the simulator geometry and the neighbour grid the two
    // environment functions read, installed before the script walk starts
    // an item — the pin's region holds its `RegionInfo` and its
    // `GridService` before `CreateScriptInstances` runs, and a script's
    // first `llRequestSimulatorData` reads both. The world location is the
    // config's location scaled by `Constants.RegionSize` — the composition
    // `handle()` applies (config.rs 757) and the registration's `locX` and
    // `locY` fields carry — and the version texts are the geometry's own
    // defaults ("Ferroan <workspace version>", Q435's answer 5). An install
    // failure warns, as the region info model's does: the functions then
    // answer the fresh-region state and the default neighbour reply.
    // Q370b: the email module, built before the services so the door can be
    // installed with it. The pin's `AddRegion` returns before
    // `scene.RegisterModuleInterface<IEmailModule>(this)` when `m_Enabled` is
    // false (`EmailModule.cs` 216-219), so a region whose `[SMTP]` section left
    // the module off holds none and `llEmail` and `llGetNextEmail` answer the
    // missing-module returns they already do (`LSLSystemAPI.cs` 15438-15449,
    // 15456) — which is every shipped region's answer until an operator turns
    // the section on.
    let now = ferroan_region::service_door::region_clock();
    let email = start_email(config, &now);
    // Q445: the region's services behind one door per session — D240's seat,
    // which this fills. The connector the walk's sessions' key-value bodies
    // reach is the config's, resolved at stage_config; a region whose config
    // left it off installs the off client, and the bodies answer the pin's
    // missing-store returns for it (D240). The strong holder is the caller's
    // binding for the region's run: the source and the doors reach the
    // services weakly, so an abandoned lane worker keeps nothing past the
    // shutdown (D240's rule), and this is what keeps the store reachable
    // until the frame closes.
    let mut services = ferroan_region::service_door::RegionServices::new()
        .with_experience(config.experience.clone(), tokio::runtime::Handle::current());
    if let Some(installed) = &email {
        services = services.with_email(Arc::clone(&installed.module), now.clone());
    }
    let email_egress = email.map(|installed| installed.egress);
    let services = Arc::new(services);
    if let Some(frame) = &terrain {
        let geo = simulator_geo(&config);
        match frame.set_simulator_geo(geo) {
            Ok(pending) => {
                if let Err(error) = pending.wait().await {
                    tracing::warn!(
                        "ferroan-region: the simulator geometry was not installed: {error}"
                    );
                }
            }
            Err(error) => {
                tracing::warn!("ferroan-region: the simulator geometry was not installed: {error}");
            }
        }
        let grid = Arc::new(ferroan_region::grid::LaneSimulatorGrid::new(
            ferroan_region::grid::GridClient::new(&config),
            tokio::runtime::Handle::current(),
        ));
        match frame.set_simulator_grid(grid) {
            Ok(pending) => {
                if let Err(error) = pending.wait().await {
                    tracing::warn!("ferroan-region: the simulator grid was not installed: {error}");
                }
            }
            Err(error) => {
                tracing::warn!("ferroan-region: the simulator grid was not installed: {error}");
            }
        }
        // Q735: the Xfer download machine's two clocks open with the region,
        // as the pin's module load does (`XferModule.Initialise` 68-72): the
        // first tick waits about 30.75 s and the first expiry sweep about
        // 330 s from here. The post needs no wait — no viewer request arrives
        // before the frame thread drains it.
        if let Err(error) = frame.xfer_initialise() {
            tracing::warn!("ferroan-region: the xfer module was not initialised: {error}");
        }
        // The service source, installed beside the grid and before the walk
        // for the same reason: every started item's admission boxes its
        // session's door from it and registers the six key-value bodies over
        // it (Q445). An install failure warns as the others do, and the
        // region starts without the supply: every session boxes the
        // no-services door and the calls answer the pin's missing-module
        // returns.
        let source = ferroan_region::service_door::ScriptServiceDoorSource::new(&services);
        match frame.set_service_source(source) {
            Ok(pending) => {
                if let Err(error) = pending.wait().await {
                    tracing::warn!("ferroan-region: the service source was not installed: {error}");
                }
            }
            Err(error) => {
                tracing::warn!("ferroan-region: the service source was not installed: {error}");
            }
        }
        // Q844a: the region's URL module and the source of its bridges, built
        // and installed beside the service source and before the walk for the
        // same reason — every started item's admission boxes its session's
        // bridge from it, and the engine's four URL calls reach the module
        // through that bridge (`UrlModule.cs` 223-456). The pin loads and
        // initialises its module before `AddRegion` registers it
        // (`RegionModulesControllerPlugin.cs` 173-184, `UrlModule.Initialise`
        // 119-169), and the config's `resolve_url` has already run the same
        // gates: an absent `[Network]`, no host, or a host that does not
        // resolve each leave `enabled` false carrying the pin's own error text,
        // and the module then denies every grant with it exactly as 227-231
        // does — so a region with the section off installs the source and the
        // scripts get the denial, not the absence of a module.
        //
        // A module the config could not open installs no source, and every
        // session then answers the pin's no-module returns. `UrlModule::new`
        // refuses a host over `HOST_BYTE_CAP` — which the ini can carry and the
        // pin carries unbounded — a shard or user-agent text over
        // `VALUE_BYTE_CAP`, and a total over `URL_CAP`; each refusal reports its
        // own readout and the line below warns as the others do.
        // Q844a: the pin writes its reason where its gate refuses — 141, 148 and
        // 156 each log `[URL MODULE]: ` followed by `m_ErrorStr` — and that is
        // before `AddRegion` registers the module, so an operator reads it long
        // before a script asks for a URL and is denied. Ferroan stored the same
        // three texts in `config.url.config.error` and said none of them: a
        // region whose `[Network]` section was absent, or carried no host, or
        // named one that did not resolve started quiet, and every grant then
        // denied with a reason nothing had ever printed. [`warn_url_module_off`]
        // carries the stored text once for all three cases, at the install the
        // pin's `Initialise` precedes.
        warn_url_module_off(&config.url.config);
        let url_module = ferroan_region::lsl_http::UrlModule::new(config.url.config.clone());
        match url_module {
            Ok(module) => {
                let source =
                    ferroan_region::url_host::RegionUrlSource::new(Arc::new(Mutex::new(module)));
                match frame.set_url_source(Arc::new(source)) {
                    Ok(pending) => {
                        if let Err(error) = pending.wait().await {
                            tracing::warn!(
                                "ferroan-region: the URL source was not installed: {error}"
                            );
                        }
                    }
                    Err(error) => {
                        tracing::warn!("ferroan-region: the URL source was not installed: {error}");
                    }
                }
            }
            Err(bound) => {
                tracing::warn!("ferroan-region: the URL module was not opened: {bound:?}");
            }
        }
        // Q802: the region's saved-script store, installed beside the
        // service source and before the walk for the same reason — a
        // stop's save writes the entries into it and the next start's walk
        // reads them back through the frame. An install failure warns as
        // the others do, and the region starts with no store: the run
        // loop's exit hook saves nowhere and the walk restores nothing,
        // every item beginning fresh.
        match frame.set_script_store(store) {
            Ok(pending) => {
                if let Err(error) = pending.wait().await {
                    tracing::warn!(
                        "ferroan-region: the saved-script store was not installed: {error}"
                    );
                }
            }
            Err(error) => {
                tracing::warn!("ferroan-region: the saved-script store was not installed: {error}");
            }
        }
    }
    // `Scene.cs` 1105–1118 would install `MaptileStaticUUID` on
    // `RegionSettings.TerrainImageID` here when `GenerateMaptiles` is false.
    // `RegionConfig::from_configs` reads the two ini keys and refuses a region
    // that names one, because nothing serves the asset yet: the settings row's
    // map tile id is P5.58 (Q674)'s to write and the grid region record's
    // `regionMapTexture` is P5.55 (Q645)'s to fill from the stored
    // `TerrainImageID`. The refusal's own comment names both, and
    // `docs/found/Q672.md` records what the full install needs.
    // `Scene.CreateScriptInstances` at the pin: every loaded prim's LSL
    // item is fetched, compiled and started here, before the region
    // advertises itself. A fetch failure skips the item, as the pin's
    // StoreScriptError does. Until Phase 5 supplies parcel script rules,
    // the parcel allows the script. The started items' chat route stays
    // open while the region runs, for the says of their later drives, and
    // is closed on shutdown; on an early return its drop closes it.
    // The stored `DisableScripts` answer, read once: the region-start walk
    // gates on it, and that walk runs before the region's listeners bind, so
    // the stored row is the right one there. The rez workers take no copy of
    // it: the pin tests the flag per script instance
    // (`SceneObjectPartInventory.cs` 494, Q450b/Q450e), so both rez walks
    // read the frame's live one at each script's admission and an estate
    // write that lands while the region runs governs the scripts after it.
    let scripts_disabled = region_settings
        .as_deref()
        .is_some_and(|settings| settings.disable_scripts);
    // The chat route is shared under a mutex from here: the rez worker (Q450b)
    // takes it for a rezzed object's `on_rez` says while the region runs.
    let mut start_chat: Option<Arc<Mutex<ferroan_region::region_scripts::StartChat>>> = None;
    if let Some(frame) = &terrain {
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(30))
            .build()
            .ok();
        let assets = http.and_then(|http| AssetClient::new(&config.asset_server_uri, http));
        let mut chat = ferroan_region::region_scripts::StartChat::new(frame);
        // The frame's `llWhisper` and `llShout` scene calls hand the chat
        // line they computed to this sink (Q364); it queues onto the route
        // the walk's delivery thread drains. Installed before the walk so
        // the first started item's first drive already has it; the delivery
        // thread itself still spawns lazily on the first item, so a region
        // that starts none spawns none.
        if let Err(error) = chat.install_chat_sink(frame).await {
            tracing::warn!(
                "ferroan-region: region start: scene chat sink not installed; whisper and shout are computed and dropped: {error}"
            );
        }
        // Q944: the region's outbound grid send, built beside the two doors that
        // feed it and before either installs, because the walk's first started
        // item can call `llInstantMessage` on its first drive and the give's
        // off-region arm can fire on the same frame pass. `MessageTransferModule`
        // is a region-wide module at the pin — `SendInstantMessage` 140-184 hands
        // a message no seat here holds to `SendGridInstantMessageViaXMLRPC` at
        // 183 — so this is the one route both senders reach and the one depth of
        // outbound messages the region holds. The seat is filled before either
        // install so a refusal of either door leaves the route held and closed at
        // shutdown rather than running its worker past the region.
        //
        // Whether the region builds one at all is the pin's own registration test,
        // and it is a test on the configured module and not on either sender: an
        // `AddRegion` (`MessageTransferModule.cs` 90-101,
        // `HGMessageTransferModule.cs` 79-88) puts an `IMessageTransferModule` on
        // the scene only where the module is enabled;
        // `MessageTransferModule.Initialise` (70-88) leaves it enabled when the
        // section is absent and disabled when the section's
        // `MessageTransferModule` names something else; and
        // `HGMessageTransferModule.Initialise` (65-77, guard 67-72) guards on
        // `cnf != null && value != Name`, so an absent section enables it too and
        // the two are mutually exclusive only once the section names one of them.
        // With the stock key naming neither module the scene holds no transfer
        // module, so `LSLSystemAPI.llInstantMessage` (1685-1686) returns on the
        // null module and `InventoryTransferModule` (260-271) takes its
        // null-module case, and a region that built and mounted this route would
        // send where the pin sends nothing. The seat then stays `None` and both
        // senders keep the answer they shipped with: the scene's nil door, and
        // Q847's counted drop.
        //
        // The undeliverable hook is not set here and cannot be: the route is built
        // from `[Messaging]` and the service URIs, the offline store is read from a
        // later section below, and `ScriptInstantMessage::install` subscribes the
        // store's worker to the event once it holds both. That is the pin's own
        // order — the scene registers its transfer modules and
        // `OfflineIMRegionModule.RegionLoaded` 109 subscribes to the one it finds
        // there — and a message that reached `HandleUndeliverableMessage` 186 in
        // the window before the subscription is counted and answered `false` at
        // 204, which is what the pin answers with no handler.
        let grid_route = if config.messaging.enabled || config.hypergrid_transfer {
            let route = ferroan_region::grid_send::GridSendRoute::build(
                ferroan_region::grid_send::GridSendSettings {
                    grid_server_uri: config.grid_server_uri.clone(),
                    presence_server_uri: config.presence_server_uri.clone(),
                    user_account_server_uri: config.user_account_server_uri.clone(),
                    scope_id: config.scope_id,
                    message_key: config.messaging.message_key.clone(),
                    hypergrid: config.hypergrid_transfer,
                },
            );
            *grid_send = Some(Arc::clone(&route));
            // Q666 left the frame's off-region slot `None` for want of a row that
            // mounts a region-wide transfer module; this is that row, so the give's
            // hand-off (`InventoryTransferModule.cs` 260-271) reaches the wire
            // instead of the pin's null-module case. A refusal warns and leaves the
            // slot as Q666 shipped it.
            match frame.set_off_region_send_door(Some(Arc::new(
                ferroan_region::grid_send::GridSendOffRegionDoor::new(Arc::clone(&route)),
            ))) {
                Ok(pending) => {
                    if let Err(error) = pending.wait().await {
                        tracing::warn!(
                            "ferroan-region: region start: the off-region send door was not installed; an off-region give sends nothing: {error}"
                        );
                    }
                }
                Err(error) => tracing::warn!(
                    "ferroan-region: region start: the off-region send door was not installed; an off-region give sends nothing: {error}"
                ),
            }
            Some(route)
        } else {
            tracing::debug!(
                "ferroan-region: region start: [Messaging] names no message transfer module, so the region holds none and builds no outbound grid send"
            );
            None
        };
        // Q869: the offline store the door's third arm reaches, and the presence
        // connector that decides whether the pin would have stored, built before
        // the door because the pin's `RegionLoaded` 109 subscribes the module to
        // the transfer module before the region serves anything. The store is read
        // off the same ini `config.messaging` and `config.hg_arrival` read and the
        // presence connector off `config.presence_server_uri`, which every other
        // grid connector is built from. `None` is a region that did not select
        // `Offline Message Module V2`, which is every shipped region's answer —
        // `RegionServerDefaults.ini` 1057-1058 carries both keys commented out —
        // and then no presence connector is built either, since a region that
        // opens no store has no lookup to answer. A malformed
        // `ForwardOfflineGroupMessages` stops startup as every other boolean reader
        // in this crate does, and only once the module is selected, so the stock
        // configuration never reads it.
        let offline_arm = ferroan_region::instant_message_door::OfflineArm::from_config(
            &config,
            tokio::runtime::Handle::current(),
        )?;
        // Q847: the instant-message door, installed over the same window as the
        // chat sink's and for the same reason — the walk's first started item
        // can call `llInstantMessage` on its first drive. A refusal leaves the
        // region without a door and warns as the others do: the scene then
        // answers the pin's null-module return (`LSLSystemAPI.cs` 1684-1685),
        // which is the state Q369 shipped, so no recipient can tell a dropped
        // message from one the grid took. Q944 hands it the route above, so
        // arm 2 — a recipient with no seat in this region — reaches the wire
        // instead of being dropped, and `None` here is the Q847 state or the
        // state of a region whose `[Messaging]` names no transfer module.
        // Holding both, this call is also where the two arms are joined: `install`
        // subscribes the offline worker to the route's undeliverable hook, so the
        // store runs after the send has been answered and one seat miss asks the
        // presence service one question and not two.
        match ferroan_region::instant_message_door::ScriptInstantMessage::install(
            frame,
            grid_route,
            offline_arm,
        )
        .await
        {
            Ok(route) => *instant_message = Some(route),
            Err(error) => tracing::warn!(
                "ferroan-region: region start: instant-message door not installed; llInstantMessage is computed and dropped: {error}"
            ),
        }
        // Q843: the region's two outbound script doors, installed over the same
        // window and for the same reason — the walk's first started item can call
        // `llHTTPRequest` or `llOpenRemoteDataChannel` on its first drive, and a
        // door installed after it answers the pin's null-module case for exactly
        // the calls this row exists to serve. Both modules are built from the
        // region's own configuration here, and the operator's outbound filter
        // runs on every connection the wire makes — the first request and every
        // redirect hop. The host's name lookup rides that wire's own `Dns` and the
        // construction of the two module filters, and neither door: both doors'
        // pre-checks are answered by the frame loop for the script thread, so they
        // hold the operator's map alone and a name the map does not carry is judged
        // at the connect gate instead (`install`'s doc names the one shape that
        // costs). The filters resolve the hostnames the operator's `[Network]`
        // lists carry here and not at their first refresh, because a refresh
        // re-walks only the except list's hosts. A refusal leaves the region without
        // the doors and warns as the others do: the scene then answers the pin's
        // null-module return on every HTTP and remote-data path, which is the
        // state Q333, Q372, Q443 and Q568 shipped.
        match ferroan_region::script_outbound::ScriptOutboundDoors::install(
            frame,
            &config.server,
            ferroan_outbound::Dns::default(),
            Some(ferroan_region::script_outbound::system_resolver()),
            ferroan_region::script_outbound::now_seconds(),
        )
        .await
        {
            Ok(doors) => *script_outbound = Some(doors),
            Err(error) => tracing::warn!(
                "ferroan-region: region start: script outbound doors not installed; llHTTPRequest and llOpenRemoteDataChannel answer the pin's null module: {error}"
            ),
        }
        let records = ferroan_region::region_scripts::start_loaded_scripts(
            frame,
            assets.as_ref(),
            scripts_disabled,
            &config.script_engines,
            &mut chat,
        )
        .await;
        ferroan_region::region_scripts::log_summary(&records);
        start_chat = Some(Arc::new(Mutex::new(chat)));
    }
    let object_backup = start_object_backup(terrain.as_ref(), &config).await;
    let environment_module = load_environment_module(&config).await?;
    config.resolve_control_plane().await?;
    Ok((
        start_chat,
        object_backup,
        environment_module,
        services,
        email_egress,
    ))
}

/// The region's outbound mail worker, ended when this is dropped (Q370b).
///
/// The notify wakes the worker out of its select and the abort ends it between
/// awaits, the ending every other drive here takes in `stage_shutdown`; this one
/// is not threaded through that stage because the region's close has already run
/// by the time the caller's scope ends. Mail still held at that point is dropped
/// and counted under `email.egress-queue`, and the count is the worker's own: it
/// rides on a guard inside its future, so the abort — which drops that future
/// without polling it again — cannot skip it. The pin has no outbound queue to
/// lose it from — its `SendEmail` sends inline and its `Close()` is empty
/// (`EmailModule.cs` 242-244) — and `docs/found/Q370b.md` records the difference.
struct EmailEgress {
    task: tokio::task::JoinHandle<()>,
    shutdown: Arc<tokio::sync::Notify>,
}

impl Drop for EmailEgress {
    fn drop(&mut self) {
        self.shutdown.notify_waiters();
        self.task.abort();
    }
}

/// What [`start_email`] installed (Q370b).
struct EmailStartup {
    module: Arc<Mutex<ferroan_region::email::EmailModule>>,
    egress: EmailEgress,
}

/// Q370b: build the region's email module over its `[SMTP]` read and start its
/// one transport worker. `None` — and so nothing installed on the services —
/// when the read left the module off, which is the pin's `AddRegion` returning
/// before it claims the interface slot (`EmailModule.cs` 216-219).
fn start_email(
    config: &RegionConfig,
    now: &ferroan_region::service_door::Now,
) -> Option<EmailStartup> {
    if !config.email.config.enabled {
        return None;
    }
    let mut settings = config.email.clone();
    // 204: the reading the queue expiry and the three hourly throttles are based
    // on. The read itself carries no clock, so the region's is installed here,
    // once, as the pin's `Initialise` takes its own `now`.
    settings.config.start = now();
    let (egress, rx) = ferroan_region::smtp::Egress::new(settings.transport);
    // `with_egress` answers `None` for a sender its strict parse refuses. That
    // read already refused one and left the module off, so the branch above has
    // returned; the `?` is the disagreement's own answer, silent because the gate
    // has already written the reason.
    let mut module = ferroan_region::email::EmailModule::with_egress(settings.config, egress)?;
    let shutdown = Arc::new(tokio::sync::Notify::new());
    let Some(task) = module.spawn_egress(rx, Arc::clone(&shutdown)) else {
        // `with_egress` installed one, so this cannot happen; a worker that never
        // started would leave every mail queued and dropped at the bound.
        tracing::warn!("ferroan-region: the email transport did not start");
        return None;
    };
    // `AddRegion`'s own line (231), written where the pin writes it: once the
    // interface is claimed.
    tracing::info!("[EMAIL]: Activated DefaultEmailModule");
    Some(EmailStartup {
        module: Arc::new(Mutex::new(module)),
        egress: EmailEgress { task, shutdown },
    })
}

/// The region the P5.75b bodies read (Q691). The pin's plugin reaches its
/// scene through `m_application.SceneManager`; a Ferroan region process
/// hosts one, so the identity and the frame behind it are attached here.
/// The slot is Q690's: the two destructive bodies run the region's stop
/// through it, and `serve` installs the handle into it after its workers
/// exist.
///
/// A function and not a closure inside [`stage_listeners`] so that a test can
/// build one from a configured [`RegionConfig`] and drive the listener it is
/// mounted on (Q694d): the three were locals of a stage that binds the region's
/// sockets, and nothing outside that stage could run them.
pub(crate) fn build_admin_region(
    config: &RegionConfig,
    terrain: &Option<Arc<TerrainFrame>>,
    stop_slot: &Arc<ferroan_region::remote_admin::StopSlot>,
) -> ferroan_region::remote_admin::AdminRegion {
    ferroan_region::remote_admin::AdminRegion {
        id: config.id,
        name: config.name.clone(),
        frame: terrain.clone(),
        stop: Arc::clone(stop_slot),
    }
}

// The services the remote-admin user bodies post to: the two the P5.76a1
// body reads (Q694a), the authentication service P5.76a2 adds (Q694b), and
// the grid, inventory and region P5.76a3 adds (Q694c). The pin reaches all
// of them through its scene, so every one is the configuration's own read:
// `[UserAccountService] UserAccountServerURI`, `[RegionInfo] ScopeID`
// (RegionInfo.cs 703, whose shipped default is the zero id),
// `[GridUserService] GridUserServerURI` — the last behind the client the
// region already builds for startup registration below —
// `[AuthenticationService] AuthenticationServerURI`, whose absence is the
// pin's scene holding no authentication module and so carries no client,
// `[GridService] GridServerURI`, `[InventoryService] InventoryServerURI`
// (whose absence is the pin's scene holding no inventory service and so
// carries no client) and `[RegionInfo] RegionID`, the home the create body
// falls to when the grid's default regions are empty.
// P5.77b (Q698) adds the last, `[MapImageService]`, which is not a client
// but the module `XmlRpcRefreshMap` asks the scene for.
// P5.76a4 (Q694d) adds `[RegionInfo] Location` as the running region's own
// handle, which the update body's home move reads before it asks any grid
// service.
/// The services [`build_admin_region`]'s listener posts through, each read from
/// the configuration and none of them from a literal. A function and not a
/// closure inside [`stage_listeners`] for the reason given there, and the one
/// every remote-admin user body's wiring test builds (Q694d).
pub(crate) fn build_admin_services(
    config: &RegionConfig,
) -> ferroan_region::remote_admin::AdminServices {
    ferroan_region::remote_admin::AdminServices {
        accounts_uri: config.user_account_server_uri.clone(),
        scope_id: config.scope_id,
        grid_user: GridUserClient::new(&config.grid_user_server_uri),
        auth: (!config.authentication_server_uri.is_empty()).then(|| {
            Arc::new(AuthClient::new(&config.authentication_server_uri))
                as Arc<dyn AuthenticationService>
        }),
        grid: GridClient::from_base(&config.grid_server_uri),
        inventory: reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(30))
            .build()
            .ok()
            .and_then(|http| InventoryClient::new(&config.inventory_server_uri, http)),
        region_id: config.id,
        // `[RegionInfo] Location`, packed the way the pin packs `RegionInfo`'s
        // own two coordinates into `RegionHandle` (`IGridService.cs` 496–498)
        // and keys its region-info cache on (`RegionGridServiceConnector.cs`
        // 152–153). The update body's home move reads it before it asks any grid
        // service, so a region whose grid is unreachable still homes an account
        // on the region the request was made to (Q694d).
        region_handle: config.handle(),
        // `[MapImageService]`, which `XmlRpcRefreshMap` (2336–2363) asks the
        // scene for as its `IMapImageUploadModule` (Q698). The region's own
        // service object, so the same one `generate_maptiles` would spawn a
        // worker for; a configuration that turns the module off leaves it
        // disabled and the body answers the pin's null-module `success` false.
        map_image: config.map_image.clone(),
        // The name-keyed account cache the configured connector carries across
        // requests (Q694d). The pin's `RemoteUserAccountServiceConnector` builds
        // one `UserAccountCache` in `Initialise` (`RemoteUserAccountServiceConnector.cs`
        // 79) and consults it before it posts a name lookup (149), so a second
        // update of the same avatar never reaches the accounts service. The
        // cache is built with the services and not per request, and handed over
        // as an `Arc` because `AdminServices` is `Clone`: one region's listener,
        // its router and any clone of it share these entries.
        accounts_cache: Arc::new(ferroan_region::remote_admin::AccountNameCache::new()),
    }
}

/// The two `[Startup]` keys `XmlRpcRestartMethod` reads at 272 and 341
/// (Q692). The pin reads both from `m_configSource` at the moment of the
/// request; `RegionConfig` resolves them once with the rest of the
/// configuration, because a listener is built from the configuration alone
/// and the row's range is the plugin's and not `RestartModule`'s.
pub(crate) fn build_admin_startup(
    config: &RegionConfig,
) -> ferroan_region::remote_admin::RestartStartup {
    ferroan_region::remote_admin::RestartStartup {
        restart_shuts_down: config.restart_shuts_down,
        skip_delay_on_empty_region: config.skip_delay_on_empty_region,
    }
}

/// The shutdown watch, the meters, the circuit and the HTTP
/// listeners, the remote-admin binds and the two startup
/// notifications.
///
/// `pub(crate)` and not private for the review Q694d's second FIX asks for: the
/// test that runs the production mount now enters the region's listeners through
/// this stage and posts to the listener the stage opens, so a hand-over made
/// inside it — the services, the frame, the stop slot — is one a mutation
/// reddens. The call in `serve` is the only other caller and is unchanged.
#[allow(clippy::needless_borrow)]
pub(crate) async fn stage_listeners(
    config: &RegionConfig,
    terrain: &Option<Arc<TerrainFrame>>,
    start_chat: &Option<Arc<Mutex<ferroan_region::region_scripts::StartChat>>>,
    stop_slot: &Arc<ferroan_region::remote_admin::StopSlot>,
) -> Result<
    (
        tokio::task::JoinHandle<std::io::Result<()>>,
        Arc<RegionMeters>,
        CircuitServer,
        TcpListener,
        Option<TcpListener>,
        Option<Arc<RemoteAdmin>>,
        Option<(
            TcpListener,
            axum::extract::connect_info::IntoMakeServiceWithConnectInfo<axum::Router, SocketAddr>,
        )>,
    ),
    RunError,
> {
    // Install handlers before registration. A termination received while the
    // bounded grid request is in flight is handled as soon as it completes,
    // so a successful registration is still followed by deregistration.
    let shutdown = tokio::spawn(shutdown_signal()?);
    // Bind both sockets before advertising the region. Early viewer datagrams
    // remain in the socket until Robust supplies the matching circuit.
    let meters = Arc::new(RegionMeters::new());
    ferroan_diag::set_context("ferroan-region", &config.name);
    ferroan_diag::set_configuration(&format!(
        "server=ferroan-region name={} id={} http_bind={} udp_bind={}",
        config.name, config.id, config.http_bind, config.udp_bind
    ));
    ferroan_diag::set_snapshot({
        let meters = Arc::clone(&meters);
        Arc::new(move || meters.diag_lines())
    });
    let mut circuit = CircuitServer::bind_at(config.udp_bind)
        .await?
        .with_handshake(config.handshake.clone())
        .with_timing(config.circuit_timing)?
        .with_throttle(config.circuit_throttle)
        .with_udp_counters(meters.udp());
    // The region's frame health (Q805): the same `Arc` the frame's handle holds,
    // so the socket stamps the two packet directions `Scene.ThreadAlive` stamps
    // from the pin's LLUDP threads (`Scene.cs` 6468–6479). A region whose scene
    // has not loaded has no frame and no health to attach, and its readout stays
    // in the pin's "still starting" branch (`Scene.cs` 6064–6070).
    if let Some(frame) = terrain.as_deref() {
        circuit = circuit.with_frame_health(frame.health());
    }
    if let Some(path) = &config.udp_capture
        && let Err(error) = circuit.open_datagram_log(path)
    {
        tracing::warn!("ferroan-region: datagram capture did not open: {error}");
    }
    // The started items' later says (a script resumed after a sleep) go to
    // the circuits seated for chat when each say is delivered, so a viewer
    // who arrives while a script sleeps hears it (ChatModule.cs 451-456).
    if let Some(chat) = &start_chat {
        chat.lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .set_audience(circuit.chat_audience_source());
    }
    let listener = TcpListener::bind(config.http_bind).await?;
    let metrics_listener = match config.monitoring.metrics_listen {
        Some(listen) => Some(TcpListener::bind(listen).await?),
        None => None,
    };
    // [RemoteAdmin] (P5.74, Q688). `enabled` false binds nothing, and section 5
    // item 4 of the Phase 5 region plan refuses to bind while the password is
    // empty or still the shipped word. A whitelist name that is not a method
    // stops startup on the binds this build makes, as the pin's does (TB242).
    // The refused branch below reads no table: where the pin would have died
    // on the name there — an empty or shipped password — Ferroan instead
    // starts the region without a listener, which is the divergence
    // docs/found/Q688.md records.
    let remote_admin_policy =
        RemoteAdmin::bind_policy(&config.remote_admin, config.http_bind.port());
    // What admin_create_region runs on (P5.75, Q689), built only where a
    // listener will serve the method.
    let create_context = match &remote_admin_policy {
        BindPolicy::Shared | BindPolicy::Listen { .. } => {
            Some(Arc::new(build_create_context(config).await))
        }
        BindPolicy::Off | BindPolicy::Refused(_) => None,
    };
    // The three builders each live above this stage as a `pub(crate) fn`, and
    // the closure only calls it: the review Q694d's FIX 4 asks for an executing
    // one, and FIX 2's asks for the stage itself to be the thing a test runs,
    // which is why the stage is `pub(crate)` too. See `build_admin_region`,
    // `build_admin_services` and `build_admin_startup` for what each carries
    // and why it is a function.
    let admin_region = || build_admin_region(config, terrain, stop_slot);
    let admin_services = || build_admin_services(config);
    let admin_startup = || build_admin_startup(config);
    let remote_admin_shared = match &remote_admin_policy {
        // Port 0: the plugin gets the region's own HTTP server, so the dispatch
        // goes on that server's root and no socket of its own is bound. The
        // attached region's frame is what `XmlRpcResetLand`'s writes go through (P5.76b);
        // a region whose scene has not loaded leaves the frame `None`, and a reset then iterates
        // no parcels — `success` true with nothing written, the pin's server
        // whose scene manager holds none. A started frame that stops later is
        // the other failure (docs/found/Q696.md records it).
        BindPolicy::Shared => Some(Arc::new(
            RemoteAdmin::new(&config.remote_admin)?
                .with_create_context(create_context.clone())
                .with_region(admin_region())
                .with_services(admin_services())
                .with_startup(admin_startup()),
        )),
        BindPolicy::Refused(refusal) => {
            tracing::error!(
                "ferroan-region: [RemoteAdmin] is enabled but {}; refusing to bind a remote-admin listener",
                refusal.reason()
            );
            None
        }
        BindPolicy::Off | BindPolicy::Listen { .. } => None,
    };
    let remote_admin_listener = match &remote_admin_policy {
        BindPolicy::Listen { address, port } => Some(
            dedicated_admin_mount(
                Arc::new(
                    RemoteAdmin::new(&config.remote_admin)?
                        .with_create_context(create_context.clone())
                        .with_region(admin_region())
                        .with_services(admin_services())
                        .with_startup(admin_startup()),
                ),
                *address,
                *port,
                config.http_bind.ip(),
            )
            .await?,
        ),
        BindPolicy::Off | BindPolicy::Refused(_) | BindPolicy::Shared => None,
    };
    // PresenceDetector.AddRegion and ActivityDetector.AddRegion clear users
    // stranded by a previous process. Finish before exposing admission: stale
    // Robust registration may still address this listener. A refusal is
    // nonfatal, as in C#.
    notify_region_presence(&PresenceClient::new(&config.presence_server_uri), config.id).await;
    notify_startup(
        &GridUserClient::new(&config.grid_user_server_uri),
        config.id,
    )
    .await;
    Ok((
        shutdown,
        meters,
        circuit,
        listener,
        metrics_listener,
        remote_admin_shared,
        remote_admin_listener,
    ))
}

/// The cap registry: the fetch and bake caps, the parcel,
/// region-info, estate-access, inventory, experience, group member data and
/// environment caps, the media cap and the registry that composes them.
#[allow(clippy::needless_borrow)]
async fn stage_caps(
    config: &RegionConfig,
    terrain: &Option<Arc<TerrainFrame>>,
) -> Result<
    (
        Arc<FetchCaps>,
        CapsRegistry,
        mpsc::Sender<ferroan_region::region_info_write::RegionWriteJob>,
        mpsc::Receiver<ferroan_region::region_info_write::RegionWriteJob>,
        Arc<OnceLock<StaffGate>>,
        Arc<OnceLock<ferroan_region::estate_access::EstateContext>>,
        Arc<ferroan_region::estate_change_info::EstateChangeInfoCaps>,
        Arc<ferroan_region::object_media::ObjectMedia>,
        Arc<ferroan_region::experience_caps::ExperienceCaps>,
        Arc<ferroan_region::environment_caps::EnvironmentCaps>,
        Arc<ferroan_region::simulator_features::SimulatorFeaturesCaps>,
    ),
    RunError,
> {
    let fetch = Arc::new(FetchCaps::new(&config));
    let bakes = Arc::new(ferroan_region::viewer_bakes::BakeUploads::new());
    // LandManagementModule.EventManagerOnRegisterCaps registers
    // RemoteParcelRequest on every agent. It reads the region's parcel map off
    // the frame, so it holds the same frame the simulation does, and its
    // remote branches (Q701c) ask the grid the region registered with, through
    // the same GridClient and the config's ScopeID.
    let parcel_caps = Arc::new(ferroan_region::parcel_id::ParcelIdCaps::new(
        terrain.clone(),
        config.handle(),
        config.id,
        config.scope_id,
        Arc::new(GridClient::new(&config)),
    ));
    // The same handler registers ParcelPropertiesUpdate on every agent
    // (LandManagementModule.cs 2087-2091, Q660): the viewer's About Land
    // panel writes the parcel through it. The presence read, the land-list
    // lookup and the queued edit all go through the same frame.
    let parcel_props_caps =
        Arc::new(ferroan_region::parcel_properties::ParcelPropertiesCaps::new(terrain.clone()));
    // BunchOfCaps.RegisterRegionServiceHandlers registers DispatchRegionInfo
    // on every region's cap set (`BunchOfCaps.cs` 231-232). Its write runs on
    // the region's write worker, and the (260) setregioninfo method queues
    // onto the same worker through `dispatch_circuits`, so the queue and the
    // estate gate are made here and shared. The gate binds after the estate
    // store loads, below; the cap fails closed to 501 until it does, and the
    // listener does not serve until after that.
    let (region_info_jobs, region_info_inbox) =
        mpsc::channel(ferroan_region::region_info_write::WRITE_QUEUE);
    let region_info_gate: Arc<OnceLock<StaffGate>> = Arc::new(OnceLock::new());
    let region_info_caps = Arc::new(ferroan_region::region_info_write::RegionInfoWriteCaps::new(
        terrain.clone(),
        config.agent_capacity,
        region_info_jobs.clone(),
        Arc::clone(&region_info_gate),
    ));
    // EstateAccessCapModule.RegisterCaps (EstateAccess.cs 127-135) registers
    // the cap on every accepted agent of a region whose Initialise (54-68)
    // found Cap_EstateAccess enabled; the shipped defaults enable it
    // (RegionServerDefaults.ini 924), and caps_policy grants it there. Its
    // four lists come from the estate row startup loads below and its gate is
    // the region's staff gate; both bind into one context after that load,
    // and the cap fails closed to 401 until it does, as the listener does not
    // serve until after that.
    let estate_access_context: Arc<OnceLock<ferroan_region::estate_access::EstateContext>> =
        Arc::new(OnceLock::new());
    let estate_access_caps = Arc::new(ferroan_region::estate_access::EstateAccessCaps::new(
        terrain.clone(),
        Arc::clone(&estate_access_context),
    ));
    // EstateChangeInfoCapModule.RegisterCaps (EstateChangeInfo.cs 123-130)
    // registers one local handler per agent of a region whose Initialise
    // (55-64) found Cap_EstateChangeInfo exactly "localhost". The shipped
    // defaults carry that key **commented out** —
    // `;Cap_EstateChangeInfo = "localhost"  broken on viewers`
    // (RegionServerDefaults.ini 925) — so a stock region grants no URL for it
    // and caps_policy registers nothing; the cap exists for an operator who
    // sets the key. Its gate binds in `stage_estate` beside the estate row's,
    // and until it does the cap answers 501 and serves no write.
    let mut estate_change_info_caps =
        ferroan_region::estate_change_info::EstateChangeInfoCaps::new();
    if let Some(frame) = &terrain {
        estate_change_info_caps.set_frame(Arc::clone(frame));
    }
    let estate_change_info_caps = Arc::new(estate_change_info_caps);
    let inventory_caps = ferroan_region::viewer_bakes::compose(bakes.service(), fetch.service());
    // ExperienceModule's ten read caps (Q643). They read the experience
    // connector and the groups client, neither of which is the scene, and their
    // names are disjoint from every name above, so the compose order between
    // them does not matter; they sit before the media capability so the scene
    // reader stays last.
    let experience_caps = Arc::new(ferroan_region::experience_caps::ExperienceCaps::new(
        config.experience.clone(),
        config.groups.clone(),
    ));
    // EnvironmentModule.OnRegisterCaps (352-369) registers the two environment
    // names on the region's own event, and every handler goes through the frame
    // the same way the media capability's does, so this sits before it. The
    // delete's and the setters' row write and viewer walk need the object store,
    // which is the region's own and the same one the terrain and estate writers
    // open per job. The name is the region's own and what the pin's three
    // failure messages interpolate: `caps.RegionName` at 662 and `m_scene.Name`
    // at 769-771, 790 and 802, the two being one string here as
    // `docs/found/Q569f.md` records.
    let environment_caps = Arc::new(ferroan_region::environment_caps::EnvironmentCaps::new(
        terrain.clone(),
        config.object_store.clone(),
        config.name.clone(),
    ));
    // The media capability reads the scene, so it is tried before the two names
    // below it: its two names are disjoint from the inventory, asset and upload
    // names above and from `SimulatorFeatures`.
    let media = Arc::new(ferroan_region::object_media::ObjectMedia::new());
    // The build window's three capabilities and the mesh upload flag (Q919).
    // The three cost caps ask the frame for the parts one request names, so
    // they hold the same frame the parcel caps hold and keep `None` before it
    // is up; the flag answers one word whatever the region holds
    // (`MeshUploadFlagModule.cs` 122-135) and reads no body, so its service is
    // stateless like the map layer's. All four names are disjoint from every
    // name below, so they are tried first.
    let object_costs = Arc::new(ferroan_region::object_costs::ObjectCosts::new(
        terrain.clone(),
    ));
    let mesh_upload_flag = ferroan_region::mesh_upload_flag::mesh_upload_flag_service();
    // BunchOfCaps.OnRegisterCaps (207-211) registers GroupMemberData on every
    // agent's cap set behind `AllowCapGroupMemberData`, whose field initialiser
    // is `true` (BunchOfCapsModule.cs 53) and whose section read (143-144) only
    // overwrites it; `caps_policy` grants it above the section check for that
    // reason, and `RegionServerDefaults.ini` 941 ships the key on. The handler
    // reads the frame's presence for the guard at 2184-2189 and the group
    // connector for the two reads at 2215 and 2219, so it holds the same frame
    // and the same connector the rest of the region does.
    let group_member_data_caps =
        Arc::new(ferroan_region::group_member_data::GroupMemberDataCaps::new(
            terrain.clone(),
            config.groups.clone(),
        ));
    // SimulatorFeaturesModule.RegisterCaps (232-246) registers the name on the
    // region's own event. Its handler reads the feature store and the agent's
    // TPBR flag, and neither exists when the chain is built, so it is created
    // empty here and bound once `stage_workers` has the simulation state.
    let simulator_features_caps =
        Arc::new(ferroan_region::simulator_features::SimulatorFeaturesCaps::new());
    // WorldMapModule.OnRegisterCaps (272) registers MapLayer on every agent's
    // cap set. Its reply is the one layer GetOSDMapLayerResponse (301-311)
    // names, so the service holds no state and no scene; its name is disjoint
    // from every name below, so it is tried before them.
    let map_layer = ferroan_region::world_map::map_layer_service();
    // MaterialsModule.OnRegisterCaps (230-243) registers two names on every
    // agent's cap set with no config gate: RenderMaterials, the older-materials
    // pair this row grants, and ModifyMaterialParams, the PBR pair whose scene
    // side is Q505 and whose UDP send is Q65c3b. Only the first is granted
    // here, because a grant whose handler is a refusal is a URL a viewer is
    // given and cannot use. Its name is disjoint from every name in the chain
    // below, so its place in the nesting decides nothing; it sits beside the
    // map layer, the other cap whose handler holds no scene.
    //
    // The store it answers is the region's own, and the pin fills it two ways:
    // from a part's texture entry as an object joins the scene
    // (`EventManager_OnObjectAddedToScene` 212-219 through
    // `GetStoredMaterialsInPart` 339-372, reading the asset service at
    // 392-397) and from a viewer's PUT (553-733). The first is ported below and
    // run here; the second is not, because it needs a path from a capability
    // handler to a stored prim's texture entry that Ferroan does not have.
    // `docs/found/Q923.md` records both fills and the PUT as the rest.
    let materials_store = std::sync::Arc::new(std::sync::Mutex::new(
        ferroan_scene::materials_store::MaterialsStore::new(),
    ));
    // `AddRegion` (99) hangs the object-added event on the scene, so a region
    // that restores its objects fills the store before the listener is built and
    // before the first viewer can ask for anything. The frame's stored snapshot
    // is what that event walked: `stage_config` loaded the groups through
    // `load_stored_objects` and nothing has rezzed or deleted since, so the same
    // parts are the same parts.
    //
    // The module's own switch gates the walk and not only the grant. `AddRegion`
    // (93-94) returns before it subscribes to `OnObjectAddedToScene` (99) when
    // `m_enabled` is false, so a region that has it switched off fills nothing at
    // the pin either; `materials::grant`, called through `caps_policy::cap_grants`
    // at 151, reads the same key and grants no path. A region with the module off
    // therefore has a store no cap can reach and a cap that was never granted, and
    // walking it would still spend up to `MAX_STARTUP_MATERIAL_ASSETS` fetches and
    // the whole of `MAX_STARTUP_FILL`. The same reader `grant` uses is the reader
    // here. Its `Err` is one of the throws `Initialise` makes at 77-78, so an
    // unreadable value ends the start before any of this, whether or not the
    // module would have been on -- which is the pin's order too, since
    // `Initialise` reads both keys before `AddRegion` tests the switch. The reader
    // takes the server section and not the region, which is why `cap_grants` at
    // config.rs 1272 is built from `server` too.
    let materials_on = ferroan_region::materials::enabled(&config.server)?;
    // Q923: the frame records the material ids its admissions name only while the
    // module is on, and the switch is pushed here rather than left to the
    // capability because an admission can happen before the cap stage builds it —
    // the frame is running by the time `stage_config` has loaded the groups. A
    // region with the module off therefore records nothing and reports no drop for
    // a queue nobody will drain.
    if let Some(frame) = terrain.as_ref() {
        frame.set_materials_tracking(materials_on);
    }
    // The asset client is built here and not shared with `environment_caps`'s,
    // for the reason that cap's own comment gives: the two are bound in different
    // stages and one outliving the other is not worth a shared seat. An unset
    // `asset_server_uri` answers `None`, which is the pin's null `AssetService`,
    // and the pass below runs for it too: 322 stores the embedded value before
    // 392 asks an asset service for one, so a region with no URI still adopts
    // what its parts' own `OpenSim`/`Materials` attributes carry and only the
    // fetch is skipped (Q923's second finding).
    let materials_assets = if materials_on {
        reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(30))
            .build()
            .ok()
            .and_then(|http| AssetClient::new(&config.asset_server_uri, http))
    } else {
        None
    };
    let mut deferred = Vec::new();
    // The module's switch and the frame gate this walk, and the asset client
    // does not. The switch is the pin's: `AddRegion` (93-94) returns before it
    // subscribes to `OnObjectAddedToScene` (99), so a region with the module off
    // fills nothing there either. The client is not, because 322 stores the
    // embedded value twenty lines before 392 asks an asset service for one, so a
    // region whose `asset_server_uri` is unset still adopts what its parts' own
    // `OpenSim`/`Materials` attributes carry and only the fetch is skipped
    // (Q923's second finding).
    if materials_on && let Some(frame) = terrain.as_ref() {
        let groups = frame.stored_groups();
        let fill = ferroan_region::materials::fill_stored_objects(
            &materials_store,
            &groups,
            materials_assets.as_ref(),
        )
        .await;
        deferred = fill.outstanding;
        // Q923's third finding: under `FillStop::Collected` the ids past the bound
        // are cut and not carried, so `deferred` is empty and nothing would ever
        // go back for them. The cut leaves one id — the last the bound took — and
        // the read path's walk starts after it.
        if let Some(cursor) = fill.cut_at {
            frame.note_material_cut(cursor);
        }
        if fill.stopped.is_some() {
            tracing::warn!(
                named = fill.named,
                stored = fill.stored,
                cleared = fill.cleared,
                adopted = fill.adopted,
                carried = deferred.len(),
                "the region start's materials pass ended before it ran out of \
                 groups, so the objects past that point are served without their \
                 normal and specular maps until a read resolves them"
            );
        } else if fill.named > 0 || fill.adopted > 0 {
            tracing::debug!(
                named = fill.named,
                stored = fill.stored,
                cleared = fill.cleared,
                adopted = fill.adopted,
                "the region start read the legacy materials its stored objects \
                 reference"
            );
        }
    }
    // Q923: the frame and the asset service go to the capability as well as to
    // the start's fill, because the ids a part admitted after the start names and
    // the ids this pass did not reach are both resolved on a read rather than on
    // the add. `materials_assets` is `None` for a region with no asset server, and
    // the capability then leaves the frame's queue alone rather than taking ids it
    // cannot resolve.
    let materials_caps = std::sync::Arc::new(ferroan_region::materials::MaterialsCaps::new(
        materials_store,
        terrain.clone(),
        materials_assets.clone(),
        deferred,
    ));
    let caps = CapsRegistry::with_grants(
        &config.server_uri,
        config.cap_grants.clone(),
        Some(ferroan_region::viewer_bakes::compose(
            ferroan_region::viewer_bakes::compose(mesh_upload_flag, object_costs.service()),
            // The older-materials service nests *under* the map layer's and not
            // over it, which composes the same two services and reddens nothing,
            // because `compose` tries its primary first and falls through on
            // `handled: false` and the two cap names are disjoint: neither
            // claims a path the other answers. The order is not free either.
            // Q646's source witness in `main.rs` slices this stage's text from
            // the registry's call to its close and looks for the map layer's
            // binding followed by a comma, so a pair written the other way
            // round fails a test that has nothing to do with materials -- which
            // is what happened here until the two were put back in this order.
            // Q919's side of this merge moved `map_layer` under the build-window
            // pair and kept the rest of the chain as its fallback, so the pair
            // this side wrote sits where that side put `map_layer` and the chain
            // nests under both: the pair is ahead of every name it was ahead of,
            // no service is reached twice, and `compose` is called with the two
            // arguments it takes.
            ferroan_region::viewer_bakes::compose(
                ferroan_region::viewer_bakes::compose(map_layer, materials_caps.service()),
                ferroan_region::viewer_bakes::compose(
                    ferroan_region::viewer_bakes::compose(
                        ferroan_region::viewer_bakes::compose(
                            ferroan_region::viewer_bakes::compose(
                                ferroan_region::viewer_bakes::compose(
                                    ferroan_region::viewer_bakes::compose(
                                        ferroan_region::viewer_bakes::compose(
                                            parcel_props_caps.service(),
                                            parcel_caps.service(),
                                        ),
                                        region_info_caps.service(),
                                    ),
                                    estate_access_caps.service(),
                                ),
                                estate_change_info_caps.service(),
                            ),
                            inventory_caps,
                        ),
                        // The group panel's cap beside the experience caps: it reads
                        // the groups connector too, its name is disjoint from every
                        // name above and below it, and it sits before the media
                        // capability for the reason the comment on the experience
                        // caps above gives.
                        ferroan_region::viewer_bakes::compose(
                            experience_caps.service(),
                            group_member_data_caps.service(),
                        ),
                    ),
                    ferroan_region::viewer_bakes::compose(
                        ferroan_region::viewer_bakes::compose(
                            environment_caps.service(),
                            media.service(),
                        ),
                        simulator_features_caps.service(),
                    ),
                ),
            ),
        )),
    )?;
    fetch.bind_uploader_routes(caps.uploader_routes());
    bakes.bind_routes(caps.uploader_routes());
    fetch.bind_local_assets(Arc::clone(&bakes));
    // The two saves read the agent's presence off the frame before they write
    // anything (`Scene.Inventory.cs` 745), through the same handle the parcel
    // caps and the dynamic-texture cache hold.
    if let Some(terrain) = terrain {
        fetch.bind_frame(Arc::clone(terrain));
    }
    // The region's local dynamic-texture assets (Q604), bound through the
    // helper the wiring's own test drives.
    wire_dynamic_assets(&fetch, &terrain);
    Ok((
        fetch,
        caps,
        region_info_jobs,
        region_info_inbox,
        region_info_gate,
        estate_access_context,
        estate_change_info_caps,
        media,
        experience_caps,
        environment_caps,
        simulator_features_caps,
    ))
}

/// The simulation state and the region's workers: the admission
/// queue, the fifteen worker tasks and the frame senders.
#[allow(clippy::too_many_arguments)]
#[allow(clippy::needless_borrow)]
async fn stage_workers(
    config: &RegionConfig,
    terrain: &Option<Arc<TerrainFrame>>,
    region_settings: &Option<Arc<ferroan_scene::RegionSettings>>,
    start_chat: &Option<Arc<Mutex<ferroan_region::region_scripts::StartChat>>>,
    environment_module: ferroan_scene::EnvironmentModule,
    circuit: &CircuitServer,
    caps: &CapsRegistry,
    fetch: &Arc<FetchCaps>,
    media: &Arc<ferroan_region::object_media::ObjectMedia>,
    experience: &Arc<ferroan_region::experience_caps::ExperienceCaps>,
    meters: &Arc<RegionMeters>,
    object_backup: &Option<LiveBackup>,
) -> Result<
    (
        SimulationState,
        mpsc::Receiver<AcceptedAgent>,
        Option<tokio::task::JoinHandle<()>>,
        Option<tokio::task::JoinHandle<()>>,
        Option<tokio::task::JoinHandle<()>>,
        Option<tokio::task::JoinHandle<()>>,
        Option<tokio::task::JoinHandle<()>>,
        Option<tokio::task::JoinHandle<()>>,
        Option<ferroan_region::attachment_save::SaveWorker>,
        Option<tokio::task::JoinHandle<()>>,
        Option<tokio::task::JoinHandle<()>>,
        Option<tokio::task::JoinHandle<()>>,
        Option<tokio::task::JoinHandle<()>>,
        Option<tokio::task::JoinHandle<()>>,
        Option<tokio::task::JoinHandle<()>>,
        Option<tokio::task::JoinHandle<()>>,
        Option<tokio::task::JoinHandle<()>>,
        Option<tokio::task::JoinHandle<()>>,
        Option<tokio::task::JoinHandle<()>>,
        Option<tokio::task::JoinHandle<()>>,
        Option<tokio::task::JoinHandle<()>>,
        Option<tokio::task::JoinHandle<()>>,
        // Q907: the offer arm's queue and the worker that drains it, in that
        // order and beside the two other region-side workers they follow. The
        // sender is not a handle: the shutdown stage cancels the worker and the
        // arm stops sending on its own, so what the caller holds is the door and
        // not the thread.
        Option<mpsc::Sender<ferroan_region::offer_drive::OfferJob>>,
        Option<tokio::task::JoinHandle<()>>,
        Option<tokio::task::JoinHandle<()>>,
        Option<tokio::task::JoinHandle<()>>,
        Option<tokio::task::JoinHandle<()>>,
        Option<tokio::task::JoinHandle<()>>,
        Option<tokio::task::JoinHandle<()>>,
        ServerTeleportHub,
    ),
    RunError,
> {
    // A full child share must leave room for queued roots as well as running ones.
    let (accepted, agents) = ferroan_region::simulation::dispatch_queue();
    let mut simulation =
        SimulationState::with_meters(&config, caps.clone(), accepted, meters.clone());
    simulation.set_environment(environment_module);
    // Q803: the environment module's door. The state now holds the module, so
    // the frame is given the same `Arc` — not a second instance, which would be
    // a second `m_DefaultEnv` for one region — and a getter can be read on the
    // frame thread through `TerrainFrame::environment_region_day_length`. The
    // pin's LSL code reaches the module through
    // `World?.RequestModuleInterface<IEnvironmentModule>()` once
    // `EnvironmentModule.AddRegion` (108-116) has registered it; this is the
    // install that replaces the registry for a script. Installed before the
    // state is cloned onto another task and before the listener serves, as the
    // world-map door is.
    if let Some(frame) = terrain {
        match frame.set_environment_module(simulation.environment()) {
            Ok(pending) => {
                if let Err(error) = pending.wait().await {
                    tracing::warn!(
                        "ferroan-region: the environment module was not installed on the frame: {error}"
                    );
                }
            }
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the environment module was not installed on the frame: {error}"
                );
            }
        }
    }
    // Q569e: the viewer-time delivery's wiring, beside the door above and for
    // the same reason. The pin attaches `UpdateEnvTime` to `OnFrame` at
    // `EnvironmentModule.RegionLoaded` 208 and reads `m_eventQueue` off the
    // module's own field at 928, both resolved by the time the region serves;
    // Ferroan's scene crate cannot build either closure, so the frame is given
    // the pair [`ferroan_region::light_share_push::viewer_delivery`] bundles
    // from the same registry the light-share walk closes over per call. The
    // delivery reads the module the door above installs, so it is installed
    // after it and before the listener serves.
    if let Some(frame) = terrain {
        let delivery = ferroan_region::light_share_push::viewer_delivery(caps);
        match frame.set_viewer_delivery(delivery) {
            Ok(pending) => {
                if let Err(error) = pending.wait().await {
                    tracing::warn!(
                        "ferroan-region: the viewer-time delivery was not installed on the frame: {error}"
                    );
                }
            }
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the viewer-time delivery was not installed on the frame: {error}"
                );
            }
        }
    }
    simulation.bind_circuit(circuit.clone());
    // Child HTTP runs on this task. The scene thread only try_sends a notice.
    // Abort the task on the way out: it holds the frame, and the frame holds
    // the notice sender, so the task would not otherwise see the channel close.
    let mut child_drive = None;
    let mut take_drive = None;
    let mut buy_drive = None;
    let mut set_home_drive = None;
    let mut appearance_save = None;
    let mut item_delete = None;
    let mut attachment_save = None;
    let mut terrain_save = None;
    let mut terrain_decode = None;
    let mut notecard_store = None;
    let mut cross_drive = None;
    let mut rez_drive = None;
    let mut script_rez_drive = None;
    let mut rez_new_script_drive = None;
    let mut give_drive = None;
    let mut remote_load_drive = None;
    let mut response_drive = None;
    let mut inventory_ops_drive = None;
    let mut notecard_drive = None;
    let mut transfer_drive = None;
    let mut offer_sender = None;
    let mut offer_drive = None;
    let mut account_drive = None;
    let mut owner_name_drive = None;
    let mut landmark_drive = None;
    let mut group_powers_drive = None;
    let region_write_drive = None;
    // Q482c: the server-initiated teleport. One hub is the door between
    // the two sides: the frame checks the presence and queues the spec to
    // the agent's circuit seat (that sender), and the circuit seats each
    // served agent when its circuit code opens and sends what the queue
    // answers. Both halves install before logins are enabled, as the
    // parcel and give sinks do. The home read is the region's —
    // GridUser's `Home*` fields, then the grid's `GetRegionByUUID` for
    // the handle — the same two reads the pin's `TeleportHome` runs
    // (`EntityTransferModule.cs` 1722, 1742). Built here, beside the drives,
    // because the estate handler's attach below (Q663) shares it: the two
    // home methods' pre-start packet rides the same seats the door does.
    // The name read is Q511's leg of the same door: the `osTeleportAgent`
    // and `osTeleportOwner` region-name forms hand a foreign name to
    // `Scene.RequestTeleportLocation`, which resolves it through
    // `GridService.GetRegionByName` and answers "The region '<name>' could
    // not be found." on a zero handle (`Scene.cs` 5402-5417 at Pin10). The
    // pin reaches that lookup from `Util.FireAndForget`'s thread, so
    // Ferroan's circuit runs it off its own loop and the answer comes back
    // on the agent's seat (D6).
    let teleport_hub = ServerTeleportHub::new();
    if let Some(frame) = &terrain {
        media.bind_scene(Arc::clone(frame));
        // The `GetMetadata` capability's scene read (Q669): the frame-thread
        // inventory read behind the trait, bound here where the media
        // capability binds its own scene, so `GetMetadata` answers what the
        // scene holds now (D6). A region without a frame keeps none, as the
        // media capability does, and the cap answers the pin's absent-part
        // document until the bind lands.
        experience.bind_metadata_scene(Arc::new(
            ferroan_region::experience_caps::FrameMetadataScene::new(Arc::clone(frame)),
        ));
        // Q721's three frame seams, bound here for the same reason as the scene
        // read above and before the first login. The module's own enable setting
        // goes first (Q721's review FIX 1): `AddRegion` (`ExperienceModule.cs`
        // 70-71 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) returns
        // before it subscribes `OnAvatarEnteringNewParcel` at 75 when `m_Enabled`
        // is false, so the frame is told which of the two states the region is
        // in and its parcel-entry call site raises nothing when the answer is
        // `false`. It rides the frame's own request channel and is answered
        // before the two seams below are posted, so no revocation can be queued
        // behind an install that had not landed yet.
        let experience_module = ferroan_region::experience_caps::enabled(&config.server);
        match frame.set_experience_module(experience_module) {
            Ok(pending) => {
                if let Err(error) = pending.wait().await {
                    tracing::warn!(
                        "ferroan-region: the [Experience] module state was not installed, so the parcel-entry revocation cause runs whatever the config says: {error}"
                    );
                }
            }
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the [Experience] module state was not installed, so the parcel-entry revocation cause runs whatever the config says: {error}"
                );
            }
        }
        // The block cause's hop carries the `UpdateScriptExperiencePerms` call
        // `SetExperiencePermissions` makes at 382 when the avatar blocks an
        // Experience, and the cache is the `m_ExperiencePermissions` counterpart
        // the revocation walk reads at 664 — the region's dependency runs the
        // other way from the scene's, so the walk reaches it through
        // `ferroan_scene::ExperienceAllowed` and not through a copy. Both are
        // bound only when the module is on, which is the pin's own shape:
        // `RegionLoaded` 95-96 returns before it registers the caps, resolves
        // the service or subscribes `OnNewClient`, so a disabled region never
        // fills the cache and a walk that ran would read 664's false branch and
        // clear every grant the avatar gave. `simulation.rs` 676 already skips
        // the login cache fill on the same setting, and the caps are granted only
        // under it (`experience_caps::grant` 390-392), so the PUT the hop serves
        // is unreachable either way; the gate keeps the three seams in one state
        // rather than leaving two of them installed for a module the pin never
        // loaded. A region without a frame keeps none of them, as the media
        // capability keeps none. Neither install can fail while the frame is
        // still serving, and a refused one warns and leaves the region running,
        // as the estate Experience door's install at `circuit_dispatch.rs`
        // 278–289 does.
        if experience_module {
            experience.bind_revoke_scene(Arc::new(
                ferroan_region::experience_caps::FrameRevokeScene::new(Arc::clone(frame)),
            ));
            let cache: Arc<dyn ferroan_scene::ExperienceAllowed> =
                Arc::new(experience.permission_cache());
            match frame.set_experience_allowed(Some(cache)) {
                Ok(pending) => {
                    if let Err(error) = pending.wait().await {
                        tracing::warn!(
                            "ferroan-region: the experience permission cache was not installed, so the revocation walk reads no cache and revokes every Experience grant on the next parcel entry: {error}"
                        );
                    }
                }
                Err(error) => {
                    tracing::warn!(
                        "ferroan-region: the experience permission cache was not installed, so the revocation walk reads no cache and revokes every Experience grant on the next parcel entry: {error}"
                    );
                }
            }
        }
        simulation.keep_objects(frame.stored_groups());
        simulation.keep_scene(Arc::clone(frame));
        let (minimum, maximum) = config.region_view.limits();
        frame.set_view_limits(minimum, maximum);
        frame.set_reprioritize(
            config.reprioritization_interval_ms,
            config.root_reprioritization_distance,
        );
        match ferroan_region::simulation_client::SimulationClient::new() {
            Ok(client) => {
                let (tx, rx) = mpsc::channel(ferroan_scene::CHILD_NOTICE_QUEUE);
                frame.watch_children(tx);
                child_drive = Some(tokio::spawn(ferroan_region::child_drive::run(
                    rx,
                    simulation.clone(),
                    config.clone(),
                    Arc::clone(frame),
                    client,
                )));
            }
            Err(error) => {
                tracing::warn!("ferroan-region: child neighbours will not be posted: {error}");
            }
        }
        // The take copy worker (Q212). The frame holds the sender, so a missing
        // worker closes the channel and admitted jobs are dropped with their own
        // log line rather than pile up; only a full queue reports
        // `region.take-jobs`.
        match frame.take_inbox() {
            Some(inbox) => {
                let http = reqwest::Client::builder()
                    .redirect(reqwest::redirect::Policy::none())
                    .timeout(Duration::from_secs(30))
                    .build()
                    .ok();
                let inventory = http.as_ref().and_then(|http| {
                    InventoryClient::new(&config.inventory_server_uri, http.clone())
                });
                let assets = http.and_then(|http| AssetClient::new(&config.asset_server_uri, http));
                match (inventory, assets) {
                    (Some(inventory), Some(assets)) => {
                        let backup_tx = object_backup
                            .as_ref()
                            .map(ferroan_region::region_stop::LiveBackup::sender);
                        take_drive = Some(ferroan_region::take_drive::spawn(
                            inbox,
                            inventory,
                            assets,
                            backup_tx,
                            Arc::clone(frame),
                            config.propagate_permissions,
                        ));
                    }
                    _ => tracing::warn!(
                        "ferroan-region: take copies will not run; the inventory or asset service URI is missing"
                    ),
                }
            }
            None => {
                tracing::warn!("ferroan-region: the take queue was already taken");
            }
        }
        // The buy worker (Q711). The frame holds the sender, so a missing
        // worker closes the channel and admitted copy and contents jobs drop
        // with their own log line rather than pile up; only a full queue
        // reports `region.buy-jobs`. The bypass flag is the same resolution
        // the rez worker reads: the module's `m_bypassPermissions`
        // (`PermissionsModule.cs` 158), true while server-side object
        // permissions are off, and true with no module at all.
        match frame.buy_inbox() {
            Some(inbox) => {
                let http = reqwest::Client::builder()
                    .redirect(reqwest::redirect::Policy::none())
                    .timeout(Duration::from_secs(30))
                    .build()
                    .ok();
                let inventory = http.as_ref().and_then(|http| {
                    InventoryClient::new(&config.inventory_server_uri, http.clone())
                });
                let assets = http.and_then(|http| AssetClient::new(&config.asset_server_uri, http));
                match (inventory, assets) {
                    (Some(inventory), Some(assets)) => {
                        let bypass = config.staff_permissions != StaffPermissions::Enforce;
                        buy_drive = Some(ferroan_region::buy_drive::spawn(
                            inbox,
                            inventory,
                            assets,
                            Arc::clone(frame),
                            config.propagate_permissions,
                            bypass,
                            config.handle(),
                        ));
                    }
                    _ => tracing::warn!(
                        "ferroan-region: object buys will not run; the inventory or asset service URI is missing"
                    ),
                }
            }
            None => {
                tracing::warn!("ferroan-region: the buy queue was already taken");
            }
        }
        // The set-home worker (Q658b). The frame holds the sender and the
        // slot counter, so a missing worker closes the channel and the
        // admitted requests drop with their own log line, as the buy worker's
        // do. The staff gate is the region's own, cloned as the estate rows
        // clone it: the chain reads `IsAdministrator` and `IsGod` through it
        // and nothing else here holds one.
        match frame.set_home_inbox() {
            Some(inbox) => {
                set_home_drive = Some(ferroan_region::set_home_drive::spawn(
                    inbox,
                    Arc::clone(frame),
                    config,
                    simulation.staff_gate(),
                ));
            }
            None => {
                tracing::warn!("ferroan-region: the set-home queue was already taken");
            }
        }
        // The appearance save worker (Q52). The frame's appearance timer fills
        // the channel; an empty avatar service URI writes no row, as the login
        // `getavatar` is skipped then too. The receiver is taken either way: with
        // no worker it is dropped, which closes the queue, so the frame takes the
        // silent closed path instead of filling the channel and reporting a
        // full-queue refusal for a write nothing would perform.
        match frame.appearance_inbox() {
            Some(inbox) if !config.avatar_server_uri.is_empty() => {
                // Q917: the inventory service resolves the outfit the job
                // carries to the assets the items name. A region without its
                // URI passes `None`, and the worker then writes the stored rows
                // and none of what the viewer listed, which it logs.
                let http = reqwest::Client::builder()
                    .redirect(reqwest::redirect::Policy::none())
                    .timeout(Duration::from_secs(30))
                    .build()
                    .ok();
                let inventory =
                    http.and_then(|http| InventoryClient::new(&config.inventory_server_uri, http));
                appearance_save = Some(ferroan_region::appearance_save::spawn(
                    inbox,
                    config.avatar_server_uri.clone(),
                    inventory,
                    // Q917 FIX 4: the frame takes the resolutions the worker's
                    // inventory lookups named, the way the pin's
                    // `SetAppearanceAssets` writes them onto the presence it
                    // resolves (AvatarFactoryModule.cs 921, 970).
                    Arc::clone(frame),
                ));
            }
            Some(_inbox) => {
                // No avatar service: dropping the receiver closes the queue.
            }
            None => {
                tracing::warn!("ferroan-region: the appearance save queue was already taken");
            }
        }
        // The inventory item delete worker (Q571d). The frame's ground detach
        // fills the channel with one agent's item list, the worn object's own
        // item; a region without an inventory service URI deletes none. The
        // receiver is taken either way: with no worker it is dropped, which
        // closes the queue, so the frame logs the loss it carries instead of
        // filling a channel nothing would perform.
        match frame.item_delete_inbox() {
            Some(inbox) => {
                let http = reqwest::Client::builder()
                    .redirect(reqwest::redirect::Policy::none())
                    .timeout(Duration::from_secs(30))
                    .build()
                    .ok();
                let inventory =
                    http.and_then(|http| InventoryClient::new(&config.inventory_server_uri, http));
                match inventory {
                    Some(inventory) => {
                        item_delete = Some(ferroan_region::item_delete::spawn(inbox, inventory));
                    }
                    None => tracing::warn!(
                        "ferroan-region: inventory deletes will not run; the inventory service URI is missing"
                    ),
                }
            }
            None => {
                tracing::warn!("ferroan-region: the item delete queue was already taken");
            }
        }
        // The worn attachment's inventory save worker (Q571h). Two of the
        // frame's three exits post — a logout or a dropped circuit, and an
        // inventory detach — one job per worn attachment; a teleport away posts
        // none, because `DeleteAttachmentsFromScene` (576) deletes and clears
        // without reaching `UpdateDetachedObject`. The worker runs
        // `AttachmentsModule.UpdateKnownItem` (1028) over the snapshot: read
        // the item back, fold the permissions, store a new asset for the group
        // and repoint the item at it. Like the item delete worker it needs both
        // service URIs, and the receiver is taken either way so a region
        // without them closes the queue instead of filling it. Unlike the item
        // delete worker its stop is a bounded wait rather than an abort
        // (`ferroan_region::attachment_save::SaveWorker::stop`), because a
        // detach's save is the difference between an attachment that survives
        // the logout and one that does not.
        match frame.attachment_save_inbox() {
            Some(inbox) => {
                let http = reqwest::Client::builder()
                    .redirect(reqwest::redirect::Policy::none())
                    .timeout(Duration::from_secs(30))
                    .build()
                    .ok();
                let inventory = http.as_ref().and_then(|http| {
                    InventoryClient::new(&config.inventory_server_uri, http.clone())
                });
                let assets = http.and_then(|http| AssetClient::new(&config.asset_server_uri, http));
                match (inventory, assets) {
                    (Some(inventory), Some(assets)) => {
                        attachment_save = Some(ferroan_region::attachment_save::SaveWorker::spawn(
                            inbox,
                            inventory,
                            assets,
                            Arc::clone(frame),
                            config.handle(),
                        ));
                    }
                    _ => tracing::warn!(
                        "ferroan-region: worn attachment saves will not run; the inventory or asset service URI is missing"
                    ),
                }
            }
            None => {
                tracing::warn!("ferroan-region: the attachment save queue was already taken");
            }
        }
        // The terrain store worker (Q382). The frame's terrain tick hands a
        // tainted map over every `UpdateTerrainEveryNFrames` frames; a region
        // without an object store has no map and never fills the channel. The
        // receiver is taken either way: with no worker it is dropped, which
        // closes the queue, so the frame takes the abandoning closed path
        // instead of filling the channel and reporting a full-queue refusal
        // for a write nothing would perform.
        match (frame.terrain_inbox(), config.object_store.clone()) {
            (Some(inbox), Some(store)) => {
                terrain_save = Some(ferroan_region::terrain_save::spawn(inbox, store, config.id));
            }
            (Some(_inbox), None) => {
                // No object store: dropping the receiver closes the queue.
            }
            (None, _) => {
                tracing::warn!("ferroan-region: the terrain save queue was already taken");
            }
        }
        // The terrain decode worker (Q738). The frame hands one assembled
        // upload file over when its last packet arrives and this worker decodes
        // it off the frame thread, which runs every viewer's frame (D6). Unlike
        // the store worker above it has no dependency that can be missing — it
        // reads no store and posts no HTTP — so the receiver is taken whenever
        // it is there and the queue is never closed by a region that starts.
        if let Some(inbox) = frame.terrain_decode_inbox() {
            terrain_decode = Some(ferroan_region::terrain_decode::spawn(
                inbox,
                Arc::clone(frame),
            ));
        }
        // The notecard asset store worker (Q537). The frame queues one asset
        // per admitted `osMakeNotecard`; a region without an asset service URI
        // stores none. The receiver is taken either way: with no worker it is
        // dropped, which closes the queue, so the frame takes the silent
        // closed path instead of filling the channel and reporting a
        // full-queue refusal for a store nothing would perform.
        match frame.notecard_asset_inbox() {
            Some(inbox) if !config.asset_server_uri.is_empty() => {
                let http = reqwest::Client::builder()
                    .redirect(reqwest::redirect::Policy::none())
                    .timeout(Duration::from_secs(30))
                    .build()
                    .ok();
                match http.and_then(|http| AssetClient::new(&config.asset_server_uri, http)) {
                    Some(assets) => {
                        notecard_store = Some(ferroan_region::notecard_store::spawn(inbox, assets));
                    }
                    None => tracing::warn!(
                        "ferroan-region: notecard assets will not be stored; the asset service request client could not be built"
                    ),
                }
            }
            Some(_inbox) => {
                // No asset service: dropping the receiver closes the queue.
            }
            None => {
                tracing::warn!("ferroan-region: the notecard asset queue was already taken");
            }
        }
        // The object crossing worker (Q77). A missing worker leaves the
        // channel closed, so a crossing keeps its object.
        match (
            frame.cross_inbox(),
            ferroan_region::simulation_client::SimulationClient::new(),
        ) {
            (Some(inbox), Ok(client)) => {
                cross_drive = Some(ferroan_region::object_cross::spawn(
                    inbox,
                    Arc::clone(frame),
                    ferroan_region::object_cross::CrossContext::new(&config, client),
                ));
            }
            (None, _) => tracing::warn!("ferroan-region: the crossing queue was already taken"),
            (_, Err(error)) => {
                tracing::warn!("ferroan-region: objects will not cross: {error}");
            }
        }
        // The rez worker (Q73). The frame holds the sender; the worker is the
        // queue's one receiver. A closed queue — no rez worker holds the
        // receiver, a missing inventory or asset URI, or an inbox already
        // taken — is not the bound: the request drops with its own log line
        // instead. Only a full queue reports `region.inventory-rez-jobs`
        // (docs/LIMITS.md).
        // `BypassPermissions` is the module's `m_bypassPermissions`
        // (`PermissionsModule.cs` 158): true while server-side object
        // permissions are off, and true with no module at all, where
        // `Scene.Permissions.BypassPermissions` finds no handler and answers
        // true (`Scene.Permissions.cs` 221–233).
        match frame.inventory_rez_inbox() {
            Some(inbox) => {
                let http = reqwest::Client::builder()
                    .redirect(reqwest::redirect::Policy::none())
                    .timeout(Duration::from_secs(30))
                    .build()
                    .ok();
                let inventory = http.as_ref().and_then(|http| {
                    InventoryClient::new(&config.inventory_server_uri, http.clone())
                });
                let assets = http.and_then(|http| AssetClient::new(&config.asset_server_uri, http));
                match (inventory, assets) {
                    (Some(inventory), Some(assets)) => {
                        let bypass = config.staff_permissions != StaffPermissions::Enforce;
                        // The script facts (Q450b/Q450e): the region's engine
                        // layout and the chat route the region-start walk
                        // opened — shared under the mutex, so a rezzed
                        // object's `on_rez` says ride the same delivery
                        // thread. The stored `DisableScripts` answer is not
                        // among them: the pin tests it per script instance
                        // (`SceneObjectPartInventory.cs` 494), so the walk
                        // reads the frame's live flag at each script's
                        // admission. A region that reached this block has a
                        // frame, and a frame opened the route, so the clone
                        // is always `Some`; `None` would start the scripts
                        // with a sink that drops their notes.
                        rez_drive = Some(ferroan_region::rez_drive::spawn(
                            Arc::clone(frame),
                            inbox,
                            inventory,
                            assets,
                            fetch.library().clone(),
                            config.propagate_permissions,
                            bypass,
                            config.name.clone(),
                            config.script_engines.clone(),
                            start_chat.clone(),
                        ));
                    }
                    _ => tracing::warn!(
                        "ferroan-region: inventory rezzes will not run; the inventory or asset service URI is missing"
                    ),
                }
            }
            None => {
                tracing::warn!("ferroan-region: the rez queue was already taken");
            }
        }
        // The script-rez worker (Q450d). An admitted `llRezObject` or
        // `llRezAtRoot` waits here for the object asset the frame thread cannot
        // read (D39); the frame holds the sender and the worker is the queue's
        // one receiver. A closed queue — no worker, or no asset URI — is not
        // the bound: the frame logs its own warning and answers the same
        // `Refusal::JobQueue` a full queue does (`frame.rs` 15406-15412); only
        // a full queue reports `region.script-rez-jobs` in docs/limits/.
        //
        // Q450e gave it a second job: after the frame answers, the worker also
        // starts the scripts of whatever the placement rezzed, through the same
        // door and the same walk the rez worker above runs. So it takes the same
        // two script facts — the engine layout and the chat route, shared under
        // the region's mutex exactly as it is there, because a rezzed object's
        // `on_rez` says ride the same delivery thread as its owner's. Neither
        // door carries the stored `DisableScripts` flag: the pin tests it per
        // script instance (`SceneObjectPartInventory.cs` 494), so the walk both
        // workers run reads the frame's live flag at each script's admission.
        // An estate write that moves it while the region runs governs the
        // scripts after it.
        match frame.script_rez_inbox() {
            Some(inbox) => {
                let http = reqwest::Client::builder()
                    .redirect(reqwest::redirect::Policy::none())
                    .timeout(Duration::from_secs(30))
                    .build()
                    .ok();
                match http.and_then(|http| AssetClient::new(&config.asset_server_uri, http)) {
                    Some(assets) => {
                        script_rez_drive = Some(ferroan_region::script_rez_drive::spawn(
                            Arc::clone(frame),
                            inbox,
                            assets,
                            config.groups.clone(),
                            config.script_engines.clone(),
                            start_chat.clone(),
                        ));
                    }
                    None => tracing::warn!(
                        "ferroan-region: script rezzes will not run; the asset service URI is missing"
                    ),
                }
            }
            None => {
                tracing::warn!("ferroan-region: the script-rez queue was already taken");
            }
        }
        // The new-script worker (Q897, P5.103a). The viewer put a script into an
        // object's Contents; the frame gates and writes the row and answers a
        // seed, and this worker fetches the script's text — the default script
        // asset's, which the row stores by id — and starts it (D39). It takes
        // the script-rez worker's two script facts for the script-rez worker's
        // reasons: the engine layout and the chat route, shared under the
        // region's mutex exactly as it is there, because the new script's says
        // ride the same delivery thread as its owner's. Neither door carries the
        // stored `DisableScripts` flag: the pin tests it per script instance
        // (`SceneObjectPartInventory.cs` 494), so the walk both workers run
        // reads the frame's live flag at the script's admission.
        //
        // A missing asset URI does not close the queue (Q897, P5.103a). The
        // worker is the inbox's one receiver, so a region that skipped spawning
        // it for want of an endpoint would discard every later New Script packet
        // at the frame (`scene_rez_new_script.rs` 125-130) — and the owner would
        // lose the requested inventory item, even with scripts disabled. An empty
        // `asset_server_uri` is a supported configuration (`config.rs` 460-461),
        // and the pin stores the row at `Scene.Inventory.cs` 2731 before it
        // tests `DisableScripts` (`SceneObjectPartInventory.cs` 494) or handles
        // an absent asset (534-543). So the client is optional and the worker
        // always spawns; what is lost without it is the start, which the worker
        // reports as the pin's own missing-asset refusal.
        //
        // A closed queue is not the bound: the frame logs its own warning and
        // the packet goes unacted on, as the pin's does when its `OnRezScript`
        // is null (`LLClientView.cs` 10654-10655). Only a full queue reports
        // `region.rez-new-script-jobs` (docs/limits/).
        match frame.rez_new_script_inbox() {
            Some(inbox) => {
                let assets = reqwest::Client::builder()
                    .redirect(reqwest::redirect::Policy::none())
                    .timeout(Duration::from_secs(30))
                    .build()
                    .ok()
                    .and_then(|http| AssetClient::new(&config.asset_server_uri, http));
                if assets.is_none() {
                    tracing::warn!(
                        "ferroan-region: new scripts will not start; the asset service URI is missing, but the inventory write still happens"
                    );
                }
                rez_new_script_drive = Some(ferroan_region::rez_new_script_drive::spawn(
                    Arc::clone(frame),
                    inbox,
                    assets,
                    config.script_engines.clone(),
                    start_chat.clone(),
                ));
            }
            None => {
                tracing::warn!("ferroan-region: the new-script queue was already taken");
            }
        }
        // The give worker (Q625). An admitted offer waits here for the
        // inventory service; the frame holds the sender and the worker is the
        // queue's one receiver. A closed queue — no give worker holds the
        // receiver, a missing inventory URI, or an inbox already taken — is not
        // the bound: the offer drops with its own log line instead, and nothing
        // is copied or sent. Only a full queue reports `region.give-jobs`
        // (docs/LIMITS.md).
        match frame.give_inbox() {
            Some(inbox) => {
                let http = reqwest::Client::builder()
                    .redirect(reqwest::redirect::Policy::none())
                    .timeout(Duration::from_secs(30))
                    .build()
                    .ok();
                let inventory = http.as_ref().and_then(|http| {
                    InventoryClient::new(&config.inventory_server_uri, http.clone())
                });
                match inventory {
                    Some(inventory) => {
                        let bypass = config.staff_permissions != StaffPermissions::Enforce;
                        give_drive = Some(ferroan_region::give_drive::spawn(
                            Arc::clone(frame),
                            inbox,
                            inventory,
                            config.propagate_permissions,
                            bypass,
                        ));
                    }
                    None => tracing::warn!(
                        "ferroan-region: inventory offers will not be given; the inventory service URI is missing"
                    ),
                }
            }
            None => {
                tracing::warn!("ferroan-region: the give queue was already taken");
            }
        }
        // The remote-load worker (Q452). An admitted start waits here for
        // the asset service; the frame holds the sender and the worker is
        // the queue's one receiver. A closed queue — no worker holds the
        // receiver, a missing asset URI, or an inbox already taken — is not
        // the bound: the start drops with its own log line instead, and the
        // copied item stays in the destination's task inventory. Only a full
        // queue reports `region.remote-load-jobs` (docs/LIMITS.md).
        match frame.remote_load_inbox() {
            Some(inbox) => {
                let http = reqwest::Client::builder()
                    .redirect(reqwest::redirect::Policy::none())
                    .timeout(Duration::from_secs(30))
                    .build()
                    .ok();
                match http.and_then(|http| AssetClient::new(&config.asset_server_uri, http)) {
                    Some(assets) => {
                        // The region's scripts-disabled setting, read once
                        // at the region's open as the region start reads it.
                        let scripts_disabled = region_settings
                            .as_deref()
                            .is_some_and(|settings| settings.disable_scripts);
                        // The chat route the region-start walk opened, shared
                        // under the mutex with the rez worker, so a remotely
                        // loaded copy's speech reaches its viewer as a rezzed
                        // object's `on_rez` says do (Q275's third ruling).
                        remote_load_drive = Some(ferroan_region::remote_load_drive::spawn(
                            Arc::clone(frame),
                            inbox,
                            assets,
                            config.script_engines.clone(),
                            scripts_disabled,
                            start_chat.clone(),
                        ));
                    }
                    None => tracing::warn!(
                        "ferroan-region: remote loads will not start; the asset service URI is missing"
                    ),
                }
            }
            None => {
                tracing::warn!("ferroan-region: the remote-load queue was already taken");
            }
        }
        // The response worker (Q665). An admitted decline or task accept waits
        // here for the inventory service's trash read and move; the frame holds
        // the acceptor and the worker is the queue's one receiver. A closed
        // queue — no response worker holds the receiver, a missing inventory
        // URI, or an inbox already taken — is not the bound: the job drops with
        // its own log line instead, and nothing moves or is sent. Only a full
        // queue reports `region.response-jobs` (docs/LIMITS.md).
        match frame.response_inbox() {
            Some(inbox) => {
                let http = reqwest::Client::builder()
                    .redirect(reqwest::redirect::Policy::none())
                    .timeout(Duration::from_secs(30))
                    .build()
                    .ok();
                let inventory = http.as_ref().and_then(|http| {
                    InventoryClient::new(&config.inventory_server_uri, http.clone())
                });
                match inventory {
                    Some(inventory) => {
                        response_drive = Some(ferroan_region::response_drive::spawn(
                            Arc::clone(frame),
                            inbox,
                            inventory,
                        ));
                    }
                    None => tracing::warn!(
                        "ferroan-region: inventory accepts and declines will not move; the inventory service URI is missing"
                    ),
                }
            }
            None => {
                tracing::warn!("ferroan-region: the response queue was already taken");
            }
        }
        // The inventory-operations worker (Q854, its removals Q855, its create
        // and four folder operations Q911, its three edits Q912). An admitted
        // operation the viewer itself queued waits here for the inventory
        // service's answer — a move's `MoveItems` and its read-backs, a create's
        // add, a folder operation's write, an edit's reads and writes — and the
        // frame holds the admit and the worker is the queue's one receiver. A
        // closed queue — no inventory-operations worker holds the receiver, a
        // missing inventory URI, or an inbox already taken — is not the bound:
        // the job drops with its own log line instead and nothing moves, is
        // stored, is edited or is sent. Only a full queue reports
        // `region.inventory-op-jobs` (docs/LIMITS.md).
        match frame.inventory_op_inbox() {
            Some(inbox) => {
                let http = reqwest::Client::builder()
                    .redirect(reqwest::redirect::Policy::none())
                    .timeout(Duration::from_secs(30))
                    .build()
                    .ok();
                let inventory = http.as_ref().and_then(|http| {
                    InventoryClient::new(&config.inventory_server_uri, http.clone())
                });
                // Q911: the landmark branch of a create stores one asset
                // (`InventoryAccessModule.cs` 214-215), and a region with no
                // asset service URI holds `None` there, which is the pin's null
                // `m_ServerURI` (`AssetServicesConnector.cs` 347-348): `Store`
                // answers null without a request and the item keeps the random
                // id `CreateAsset` made. Every other job kind ignores it.
                let assets = http.and_then(|http| AssetClient::new(&config.asset_server_uri, http));
                match inventory {
                    Some(inventory) => {
                        // Q912's three edits read what the inventory service does
                        // not answer: the permissions module's two gates, the
                        // staff gate behind the second of them, and the
                        // in-process library the copy reads first (1599-1601).
                        // The bypass resolves the same way the rez, buy and save
                        // workers resolve it, and `simulation.staff_gate()` is the
                        // gate `fetch.bind_staff` already bound at 228.
                        let gates = ferroan_region::inventory_ops_drive::EditGates {
                            bypass: config.staff_permissions != StaffPermissions::Enforce,
                            script_creators_admins_only: config.script_creators_admins_only,
                            staff: Some(simulation.staff_gate()),
                            library: fetch.library().clone(),
                        };
                        inventory_ops_drive = Some(ferroan_region::inventory_ops_drive::spawn(
                            Arc::clone(frame),
                            inbox,
                            inventory,
                            assets,
                            gates,
                        ));
                    }
                    None => tracing::warn!(
                        "ferroan-region: inventory moves and edits will not run; the inventory service URI is missing"
                    ),
                }
            }
            None => {
                tracing::warn!("ferroan-region: the inventory-operations queue was already taken");
            }
        }
        // The inventory-offer worker (Q907). A grid offer the inventory arm took
        // at `InventoryTransferModule.OnGridInstantMessage` 429-471 and 472-506
        // waits here for the recipient's own copy — the service read at 445, 457,
        // 483 or 491 — for the bulk update 451 or 461 owes and for the post 469 or
        // 504 makes, in that order and in one frame request. The queue is the arm's
        // and not the frame's, because the raise runs on the HTTP task and the
        // frame thread does no I/O (D39), so neither of the two places the arm runs
        // can read; a missing inventory URI leaves the sender without a worker and
        // the arm answers the handler's `FALSE` with a line of its own. Only a full
        // queue reports `im.grid-offer-jobs` (docs/limits/).
        {
            let http = reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(30))
                .build()
                .ok();
            let inventory = http
                .as_ref()
                .and_then(|http| InventoryClient::new(&config.inventory_server_uri, http.clone()));
            match inventory {
                Some(inventory) => {
                    let (sender, inbox) =
                        tokio::sync::mpsc::channel(ferroan_region::offer_drive::OFFER_JOBS);
                    offer_sender = Some(sender);
                    offer_drive = Some(ferroan_region::offer_drive::spawn(
                        Arc::clone(frame),
                        inbox,
                        inventory,
                    ));
                }
                None => tracing::warn!(
                    "ferroan-region: grid inventory offers will not be answered; the inventory service URI is missing"
                ),
            }
        }
        // The notecard fetch worker (Q375). The frame's notecard reads queue
        // their misses here, as the pin queues every miss on the thread pool
        // (`AnswerNotecardRead`, `LSLSystemAPI.cs` 415-439), and the worker
        // runs the asset GET the frame thread may not (D39). A missing asset
        // service URI leaves the queue without a worker: the inbox drops with
        // this block, the frame's queue closes, and every read answers the
        // fetch-failure shape with the frame's own log line — the row's one
        // refusal, and not `region.notecard-fetch-jobs`, which bounds the
        // queue only while a worker holds it open.
        match frame.notecard_inbox() {
            Some(inbox) => {
                let http = reqwest::Client::builder()
                    .redirect(reqwest::redirect::Policy::none())
                    .timeout(Duration::from_secs(30))
                    .build()
                    .ok();
                let assets = http.and_then(|http| AssetClient::new(&config.asset_server_uri, http));
                match assets {
                    Some(assets) => {
                        notecard_drive = Some(ferroan_region::notecard_drive::spawn(
                            Arc::clone(frame),
                            inbox,
                            assets,
                        ));
                    }
                    None => tracing::warn!(
                        "ferroan-region: notecard fetches will not run; the asset service URI is missing"
                    ),
                }
            }
            None => {
                tracing::warn!("ferroan-region: the notecard queue was already taken");
            }
        }
        // The asset-transfer worker (Q939). The frame's transfer reads queue
        // here: the item read `HandleSimInventoryTransferRequestWithPermsCheck`
        // runs off its own thread (`LLClientView.cs` 10203-10207, the
        // `GetItem` at 1345) and `MakeAssetRequest`'s `m_assetService.Get`
        // (13306-13307), and the worker runs both because the frame thread does
        // no I/O (D6, D39). Both URIs are needed and neither is optional: the
        // item read wants the inventory service and the asset read wants the
        // asset service, and a worker holding only one would answer the other's
        // jobs with a null the viewer reads as "no such asset". A missing URI
        // leaves the queue without a worker, the inbox drops with this block,
        // the frame's queue closes, and every read is dropped with the frame's
        // own log line — the row's one refusal, and not `region.transfer-jobs`,
        // which bounds the queue only while a worker holds it open.
        match frame.transfer_inbox() {
            Some(inbox) => {
                let http = reqwest::Client::builder()
                    .redirect(reqwest::redirect::Policy::none())
                    .timeout(Duration::from_secs(30))
                    .build()
                    .ok();
                let assets = http
                    .as_ref()
                    .and_then(|http| AssetClient::new(&config.asset_server_uri, http.clone()));
                let inventory = http.as_ref().and_then(|http| {
                    InventoryClient::new(&config.inventory_server_uri, http.clone())
                });
                match (assets, inventory) {
                    (Some(assets), Some(inventory)) => {
                        transfer_drive = Some(ferroan_region::asset_transfer_drive::spawn(
                            Arc::clone(frame),
                            inbox,
                            assets,
                            inventory,
                            // The library the rez worker reads (Q73) and the
                            // inventory-edit gates read (Q912), handed here for
                            // `CanGetAgentInventoryItem`'s fallback at
                            // `InventoryAccessModule.cs` 1349-1352: a shipped
                            // grid's Welcome notecard and its library scripts are
                            // library rows, not rows of any viewer's inventory.
                            fetch.library().clone(),
                        ));
                    }
                    _ => tracing::warn!(
                        "ferroan-region: asset transfers will not run; the asset or \
                         inventory service URI is missing"
                    ),
                }
            }
            None => {
                tracing::warn!("ferroan-region: the transfer queue was already taken");
            }
        }
        // Q484b: the region's user-account reach, and the one worker that runs
        // the lookups the frame thread may not (D39). `llRequestUsername` and
        // `llName2Key` fall back to `World.UserAccountService.GetUserAccount`
        // (`LSLSystemAPI.cs` 4916 and 5189-5190 at Pin10) and the pin blocks on
        // it inside the script engine's own body, so the lookup leaves the frame
        // as a job and comes back through `account_resolved`. A region with no
        // `[UserAccountService] UserAccountServerURI` installs no reach at all
        // and answers the pin's null service — the two requests keep the query
        // key their 100 ms `SysReturn` owes them and raise no event, and
        // `llName2Key` answers the zero key.
        if !config.user_account_server_uri.is_empty() {
            let accounts: Arc<dyn ferroan_scene::name_requests::AccountNames> = Arc::new(
                ferroan_region::grid::LaneAccountNames::new(&config.user_account_server_uri),
            );
            match frame.set_account_names(Some(Arc::clone(&accounts))) {
                Ok(pending) => {
                    if let Err(error) = pending.wait().await {
                        tracing::warn!(
                            "ferroan-region: the account reach was not installed: {error}"
                        );
                    }
                }
                Err(error) => {
                    tracing::warn!("ferroan-region: the account reach was not installed: {error}");
                }
            }
            match frame.account_inbox() {
                Some(inbox) => {
                    account_drive = Some(ferroan_region::account_drive::spawn(
                        Arc::clone(frame),
                        inbox,
                        accounts,
                    ));
                }
                None => {
                    tracing::warn!("ferroan-region: the account queue was already taken");
                }
            }
        }
        // Q368: the region's owner-identity reach, and the one worker that runs
        // the lookup the frame thread may not (D39). `llTextBox` reaches the
        // gated `DialogModule.SendTextBoxToUser` (`DialogModule.cs` 166-178 at
        // Pin10), which sends only when `SceneObjectGroup.GetOwnerName`
        // (6973-6998) resolves the owner's pair — the group record for a
        // group-owned root and the account service otherwise, and never the
        // presence, so an offline owner and a group both send — and the lookup
        // leaves the frame as a job carrying the send it defers and comes back
        // through `owner_name_resolved`. A region with neither service installs
        // no reach and answers the pin's false branch: no text box, and the
        // script's 1 s at `LSLSystemAPI.cs` 1787 still due.
        //
        // Both legs are gated inside `OwnerNameReach::new`, which drops a groups
        // connector that answered no setup gate — `SceneObjectGroup.cs` 6980's
        // `groups is not null`, the pin's `AddRegion` (100-108) test — and an
        // empty account URI, so a region with neither installs no reach and the
        // guard below is a branch and not a formality. The grid user leg
        // (`UserManagementModule.cs` 1040-1077, reached only where 1024's account
        // answered null) is installed behind that account leg and not beside it,
        // because 1045 is never reached on a region whose 1024 read faults
        // (TB426); `[GridUserService] GridUserServerURI` is required in a shipped
        // config, so the leg is there for every region that has an account one.
        let owners = ferroan_region::owner_name_drive::OwnerNameReach::new(
            Some(&config.groups),
            Some(&config.user_account_server_uri),
            &config.grid_user_server_uri,
            &config.grid_home,
        );
        if owners.installed() {
            let names: Arc<dyn ferroan_scene::owner_names::OwnerNames> = Arc::new(owners);
            match frame.set_owner_names(Some(Arc::clone(&names))) {
                Ok(pending) => {
                    if let Err(error) = pending.wait().await {
                        tracing::warn!(
                            "ferroan-region: the owner-name reach was not installed: {error}"
                        );
                    }
                }
                Err(error) => {
                    tracing::warn!(
                        "ferroan-region: the owner-name reach was not installed: {error}"
                    );
                }
            }
            match frame.owner_name_inbox() {
                Some(inbox) => {
                    owner_name_drive = Some(ferroan_region::owner_name_drive::spawn(
                        Arc::clone(frame),
                        inbox,
                        names,
                    ));
                }
                None => {
                    tracing::warn!("ferroan-region: the owner-name queue was already taken");
                }
            }
        }
        // The landmark fetch worker (Q448). `llRequestInventoryData`'s hits
        // queue their asset read here, as the pin queues every one on the
        // thread pool (`LSLSystemAPI.cs` 5912), and the worker runs the asset
        // GET the frame thread may not (D39). A missing asset service URI
        // leaves the queue without a worker: the inbox drops with this block,
        // the frame's queue closes, and every hit answers its query key with no
        // event and the frame's own log line — the row's one refusal, and not
        // `region.landmark-fetch-jobs`, which bounds the queue only while a
        // worker holds it open.
        match frame.landmark_inbox() {
            Some(inbox) => {
                let http = reqwest::Client::builder()
                    .redirect(reqwest::redirect::Policy::none())
                    .timeout(Duration::from_secs(30))
                    .build()
                    .ok();
                let assets = http.and_then(|http| AssetClient::new(&config.asset_server_uri, http));
                match assets {
                    Some(assets) => {
                        landmark_drive = Some(ferroan_region::landmark_drive::spawn(
                            Arc::clone(frame),
                            inbox,
                            assets,
                        ));
                    }
                    None => tracing::warn!(
                        "ferroan-region: landmark fetches will not run; the asset service URI is missing"
                    ),
                }
            }
            None => {
                tracing::warn!("ferroan-region: the landmark queue was already taken");
            }
        }
        // The group-powers worker (Q876). A permission check that finds a
        // viewer's copy of the group service's answer past its age posts the
        // viewer here instead of fetching, because the frame thread does no I/O
        // (D39) and its check may not block; the worker reads the service again
        // and posts the answer back through `group_powers_updated`. The pin needs
        // no worker and no queue — `PermissionsModule.GroupMemberPowers` blocks on
        // `GroupsModule.GetMembershipData` inside the check and the addon's cache
        // serves it (`RemoteConnectorCacheWrapper.cs` 49, 83, 350) — so the queue
        // is Ferroan's own bound, not a port of one, and
        // `docs/limits/region.group-powers-jobs.md` records it.
        //
        // Gated on the connector, as the owner-name reach is gated on its two
        // services: `GroupsClient::memberships` answers the empty map for
        // `Source::None` (groups.rs 382-384), which is what the arrival already
        // stored for a region with no connector, so a revalidation there could
        // only re-store it. The inbox is taken and dropped in that case, which
        // closes the queue: the frame's `try_send` then answers `Closed`, its
        // mark stays set, it never asks again and never reports a bound that a
        // region with no connector cannot reach.
        if config.groups.registered() {
            match frame.group_powers_inbox() {
                Some(inbox) => {
                    group_powers_drive = Some(ferroan_region::group_powers_drive::spawn(
                        Arc::clone(frame),
                        inbox,
                        config.groups.clone(),
                    ));
                }
                None => {
                    tracing::warn!("ferroan-region: the group-powers queue was already taken");
                }
            }
        } else {
            drop(frame.group_powers_inbox());
        }
        let caps_out = caps.clone();
        let installed = frame.set_parcel_sender(Arc::new(move |agent, element| {
            if let Err(error) = caps_out.enqueue_raw_for(agent, element, "parcel-properties") {
                tracing::warn!(
                    "ferroan-region: parcel properties were not queued for {agent}: {error}"
                );
            }
        }));
        match installed {
            Ok(pending) => {
                if let Err(error) = pending.wait().await {
                    tracing::warn!("ferroan-region: parcel sender was not installed: {error}");
                }
            }
            Err(error) => {
                tracing::warn!("ferroan-region: parcel sender was not installed: {error}");
            }
        }
        // The sink a given copy's bulk-update element is queued through
        // (Q625): `EventQueueGetModule.SendBulkUpdateInventoryItem` writes the
        // element to the recipient's own queue, and this is that queue.
        let give_caps = caps.clone();
        let installed = frame.set_give_sender(Arc::new(move |agent, element| {
            if let Err(error) = give_caps.enqueue_raw_for(agent, element, "inventory-give") {
                tracing::warn!(
                    "ferroan-region: a given item's bulk update was not queued for {agent}: {error}"
                );
            }
        }));
        match installed {
            Ok(pending) => {
                if let Err(error) = pending.wait().await {
                    tracing::warn!("ferroan-region: the give sender was not installed: {error}");
                }
            }
            Err(error) => {
                tracing::warn!("ferroan-region: the give sender was not installed: {error}");
            }
        }
        // The sink a `ScriptRunningReply` element is queued through (Q846):
        // `LLClientView.SendScriptRunningReply` (3697-3717) sends the event
        // whenever the region holds an event-queue module and the UDP packet
        // only when it holds none, and a shipped region holds one, so this is
        // the form the viewer's script control reads back. The caller name is
        // the element's own.
        let script_caps = caps.clone();
        let installed = frame.set_script_sender(Arc::new(move |agent, element| {
            if let Err(error) = script_caps.enqueue_raw_for(agent, element, "script-running-reply")
            {
                tracing::warn!(
                    "ferroan-region: a script running-state reply was not queued for {agent}: {error}"
                );
            }
        }));
        match installed {
            Ok(pending) => {
                if let Err(error) = pending.wait().await {
                    tracing::warn!("ferroan-region: the script sender was not installed: {error}");
                }
            }
            Err(error) => {
                tracing::warn!("ferroan-region: the script sender was not installed: {error}");
            }
        }
        // The question `LLClientView.WantsScriptEngines` asks (3719-3724):
        // whether this viewer listed `SetScriptEngine` in its seed request
        // (`BunchOfCaps.cs` 322-323, applied by the seed loop's `default:` arm
        // at 410), which latches `Caps.CapsFlags.ScriptEngineChoice`
        // (`Caps.cs` 129-130). The pin reads that bit off the caps module per
        // reply and not at login; the registry latches the same bit from the
        // same seed name and is read the same way, live, by the scene's script
        // control. A viewer with no registration answers `None` here exactly as
        // `GetCapsForUser` answers null there, and neither is told a script's
        // engines (Q846).
        let engine_caps = caps.clone();
        let installed = frame.set_script_engines_wanted(Arc::new(move |agent| {
            engine_caps
                .seed_flags(agent)
                .is_some_and(|flags| flags.script_engine_choice.load(Ordering::Acquire))
        }));
        match installed {
            Ok(pending) => {
                if let Err(error) = pending.wait().await {
                    tracing::warn!(
                        "ferroan-region: the script engines probe was not installed: {error}"
                    );
                }
            }
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the script engines probe was not installed: {error}"
                );
            }
        }
        // All six install before logins are enabled, as the parcel and give
        // sinks do; the hub itself is built beside the drives above, so
        // the estate handler's attach shares it (Q663). The landmark source
        // joined the same call in Q482e: `ServerTeleport::Landmark` reads the
        // destination region through it before the circuit reduces the
        // landmark's position (`EntityTransferModule.cs` 1652, 1660). Q916's
        // two viewer reads joined it last: a `TeleportLandmarkRequest` (65)
        // reads its landmark asset through the first and a
        // `RegionHandleRequest` (309) through the second, and neither reaches
        // the frame, because the pin runs both from `LLClientView`'s own packet
        // handler (`LLClientView.cs` 10717 and `ServiceThrottleModule.cs` 125
        // at Pin10 `7dbaf74dd6`).
        circuit.install_server_teleport(
            teleport_hub.clone(),
            Arc::new(ferroan_region::grid::GridHomeSource::new(&config)),
            Arc::new(ferroan_region::grid::GridNameSource::new(&config)),
            Arc::new(ferroan_region::grid::GridLandmarkSource::new(&config)),
            Arc::new(ferroan_region::viewer_reads::GridLandmarkAssetSource::new(
                &config,
            )),
            Arc::new(ferroan_region::viewer_reads::GridRegionHandleSource::new(
                &config,
            )),
        );
        let sink_hub = teleport_hub.clone();
        let installed = frame
            .set_server_teleport_sender(Arc::new(move |agent, spec| sink_hub.deliver(agent, spec)));
        match installed {
            Ok(pending) => {
                if let Err(error) = pending.wait().await {
                    tracing::warn!(
                        "ferroan-region: the teleport sender was not installed: {error}"
                    );
                }
            }
            Err(error) => {
                tracing::warn!("ferroan-region: the teleport sender was not installed: {error}");
            }
        }
    }
    Ok((
        simulation,
        agents,
        child_drive,
        take_drive,
        buy_drive,
        set_home_drive,
        appearance_save,
        item_delete,
        attachment_save,
        terrain_save,
        terrain_decode,
        notecard_store,
        cross_drive,
        rez_drive,
        script_rez_drive,
        rez_new_script_drive,
        give_drive,
        remote_load_drive,
        response_drive,
        inventory_ops_drive,
        notecard_drive,
        transfer_drive,
        offer_sender,
        offer_drive,
        account_drive,
        owner_name_drive,
        landmark_drive,
        group_powers_drive,
        region_write_drive,
        teleport_hub,
    ))
}

/// The estate rows and the frame's installs: the parcel
/// administrator, the region values, the region-info model, the
/// terrain row, the handshake builder, the estate connector (Q725), the
/// write worker, the environment worker, the estate fan-out worker (Q719)
/// and the water height. The fan-out worker needs no frame — the verdict
/// carries everything it walks — so it starts from the store this
/// stage already reads, and hands its drive and queue back through
/// the two out-parameters for `serve` to carry on.
#[allow(clippy::too_many_arguments)]
#[allow(clippy::needless_borrow)]
async fn stage_estate(
    config: &RegionConfig,
    simulation: &mut SimulationState,
    terrain: &Option<Arc<TerrainFrame>>,
    region_settings: &Option<Arc<ferroan_scene::RegionSettings>>,
    caps: &CapsRegistry,
    region_info_gate: &Arc<OnceLock<StaffGate>>,
    estate_access_context: &Arc<OnceLock<ferroan_region::estate_access::EstateContext>>,
    estate_change_info_caps: &Arc<ferroan_region::estate_change_info::EstateChangeInfoCaps>,
    experience: &Arc<ferroan_region::experience_caps::ExperienceCaps>,
    region_info_inbox: mpsc::Receiver<ferroan_region::region_info_write::RegionWriteJob>,
    mut region_write_drive: Option<tokio::task::JoinHandle<()>>,
    environment_store_drive: &mut Option<tokio::task::JoinHandle<()>>,
    estate_fanout_drive: &mut Option<tokio::task::JoinHandle<()>>,
    estate_fanout_jobs: &mut Option<mpsc::Sender<ferroan_region::estate_fanout::EstateFanOutJob>>,
) -> Result<
    (
        Option<tokio::task::JoinHandle<()>>,
        Option<ferroan_region::estate_write::EstateWriter>,
        Option<Arc<ferroan_region::estate_connector::EstateConnector>>,
    ),
    RunError,
> {
    let mut stored_estate = None;
    // The estate writer (Q723), built below once the frame's base row and the
    // store's pool are both in hand. `None` is a region with no estate store to
    // write to, and the frame's admit then finds the queue it never took closed
    // and warns; `stage_shutdown` drains whatever this holds.
    let mut estate_write_drive: Option<ferroan_region::estate_write::EstateWriter> = None;
    match (config.estate_store.as_deref(), config.estate_kind) {
        (Some(connection), Some(kind)) => {
            match ferroan_scene::open_estate_on(connection, kind, config.id).await {
                Ok(Some(access)) => {
                    stored_estate = Some(access.clone());
                    simulation.apply_estate(access);
                }
                Ok(None) => {}
                Err(error) => {
                    tracing::warn!("ferroan-region: estate tables were not read: {error}");
                }
            }
            // The fan-out worker's own pool (Q719): the estate access above is
            // the frame's install and not a pool the walk can hold, so this
            // opens the store the way `build_create_context` does for the
            // create row — a second connection, held for the process. The
            // worker needs no frame: the verdict carries everything it walks,
            // so it starts here, before the frame's installs, and no job can
            // be admitted until the circuits serve after every stage below.
            // Without a pool the queue stays `None` and a delta with the
            // do-other-estates bits changes this estate alone.
            match ferroan_scene::open_create_pool(connection, kind).await {
                Ok(Some(pool)) => {
                    let (jobs, inbox) = mpsc::channel(ferroan_region::estate_fanout::FANOUT_QUEUE);
                    *estate_fanout_drive = Some(
                        ferroan_region::estate_fanout::spawn_fanout_worker(pool, inbox),
                    );
                    *estate_fanout_jobs = Some(jobs);
                }
                Ok(None) => {
                    tracing::warn!(
                        "ferroan-region: the configured estate store is a SQLite file \
                         that is not on disk ({connection}); estate deltas with the \
                         do-other-estates bits will change only this estate"
                    );
                }
                Err(error) => {
                    tracing::warn!(
                        "ferroan-region: the estate store was not opened for the fan-out \
                         worker: {error}; estate deltas with the do-other-estates bits \
                         will change only this estate"
                    );
                }
            }
        }
        (Some(_), None) => {
            tracing::warn!(
                "ferroan-region: estate connection has no SQLite, MySQL or PostgreSQL provider"
            );
        }
        (None, _) => {}
    }
    // The DispatchRegionInfo cap's gate reads the estate identities the store
    // loaded above: bind the same snapshot the parcel administrator closure
    // and the circuit dispatch take. Until this runs the cap fails closed to
    // 501, and the listener does not serve until after it.
    let _ = region_info_gate.set(simulation.staff_gate());
    // The acquire gate `CanAcquireExperience` 342-351 asks (Q669): the same
    // staff gate, bound after the same estate load for the same reason — the
    // estate owner and the manager list it answers from are what the store
    // holds — over the policy the region config's `[Experience]
    // ExperienceCreators` key carries, the read `Initialise` 61 makes. Until
    // this runs the `AgentExperiences` POST creates nothing and its answer
    // omits `purchase`, and the listener does not serve until after it.
    experience.bind_acquire(ferroan_region::experience_caps::AcquireContext::new(
        &config.server,
        simulation.staff_gate(),
    ));
    // The full estate row, which is the estate half of the region's live
    // model (Q616a). The access columns above are the narrower read the parcel
    // ban list and the staff gate use, and stay as they were; this one loads
    // the settings row and the lists the `RegionInfo` packet reads. A store
    // that cannot be read leaves the model on the C# fresh `EstateSettings`
    // defaults, so the region starts rather than refusing, and every arm below
    // says which of the three cases it is and that the defaults are what a
    // viewer is told. The log line is the only place that is visible: the
    // counter carries the bound, not the consequence.
    let mut stored_full_estate = None;
    if let (Some(connection), Some(kind)) = (config.estate_store.as_deref(), config.estate_kind) {
        match ferroan_scene::open_stored_estate_on(connection, kind, config.id).await {
            Ok(Some(row)) => stored_full_estate = Some(row),
            // No row for this region. A fresh grid has no estate and the pin
            // reads the same `EstateSettings` initialisers, so this is the
            // expected case and not a warning.
            Ok(None) => {}
            // A row a bound refused. `load_estate` already reported it through
            // ferroan-diag under its own limit id at the check that refused it
            // (`estate.list-rows` or `estate.text-bytes`, both in LIMITS.md),
            // so this line does not report the same bound twice; it names the
            // bound and the fallback, which is the half the counter does not
            // carry. The behaviour is unchanged: the region starts.
            Err(ferroan_scene::EstateError::Limit(id)) => {
                tracing::warn!(
                    "ferroan-region: the estate row was refused by the {id} bound; the region \
                     keeps the C# fresh EstateSettings defaults, EstateID 0 and AllowVoice, \
                     AllowLandmark and AllowSetHome on"
                );
            }
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the estate row was not read: {error}; the region keeps the \
                     C# fresh EstateSettings defaults, EstateID 0 and AllowVoice, AllowLandmark \
                     and AllowSetHome on"
                );
            }
        }
    }
    // The EstateAccess cap's context (Q718): the staff gate and the estate
    // lists snapshot from the row loaded above — a store that gave nothing
    // snapshots to the fresh EstateSettings shape, the empty lists the pin's
    // cap answers on a region without an estate row. Binding happens after
    // the estate load and before the listener serves, as the gate above is.
    let _ = estate_access_context.set(ferroan_region::estate_access::EstateContext {
        gate: simulation.staff_gate(),
        lists: ferroan_region::estate_access::EstateLists::from_stored(stored_full_estate.as_ref()),
    });
    // The EstateChangeInfo cap's gate (Q716): the same staff gate, bound at the
    // same point, so the cap's 401 at EstateChangeInfo.cs 140-144 reads the
    // estate owner and managers the row loaded above. Until it is bound the cap
    // answers 501 and serves no write, as the listener does not serve until
    // after this.
    estate_change_info_caps.bind_gate(simulation.staff_gate());
    // The estate connector (Q725), built inside the frame guard below and
    // returned for `serve` to hand the `/estate` route and the circuit
    // dispatch. `None` is the module off or the token unset: the pin's
    // `Initialise` returns at 74–77 before it builds the connector at 88,
    // so its `EstateModule` is connector-less there, and every leg stays
    // inert (docs/found/Q725.md).
    let mut estate_connector = None;
    if let Some(frame) = &terrain {
        if let Some(map) = frame.parcels() {
            if let Some(access) = stored_estate.as_ref() {
                map.set_estate(access.owner, access.managers.clone(), access.tax_free);
            }
            // Two rules, one gate: 1731's `Permissions.IsGod` for the force
            // owner and 2398's `sp.IsGod` for the mark, which are different
            // predicates in the pin and disagree for a grid god who has not
            // turned god mode on (`StaffGate::is_god_mode`). The mark's
            // pre-check reads the second one, so what this installs and
            // what it refuses are the same answer.
            install_agent_rules(map, &simulation.staff_gate());
        }
        install_region_values(
            frame,
            &config,
            region_settings.as_deref(),
            stored_estate.as_ref(),
        )
        .await;
        // The live estate and region-settings model the `RegionInfo` packet
        // reads (Q616a). The mapping itself lives in `region_info_model_for`,
        // which a test drives with two capacities that differ.
        let model = region_info_model_for(
            &config,
            region_settings.as_deref(),
            stored_full_estate.as_ref(),
        );
        match frame.set_region_info_model(model) {
            Ok(pending) => {
                if let Err(error) = pending.wait().await {
                    tracing::warn!(
                        "ferroan-region: the region info model was not installed: {error}"
                    );
                }
            }
            Err(error) => {
                tracing::warn!("ferroan-region: the region info model was not installed: {error}");
            }
        }
        // The estate row every later estate write overlays onto (Q723). It goes
        // on beside the model above and before the writer below can take a job,
        // for the same reason: the first admitted write has a base to overlay and
        // a store to write it to. A region with no row installs `None` and the
        // frame then admits nothing — the fresh-grid case, where the pin would
        // store an `EstateID` 0 that no backend's settings row matches
        // (docs/found/Q723.md records it).
        match frame.set_estate_base(stored_full_estate.clone()) {
            Ok(pending) => {
                if let Err(error) = pending.wait().await {
                    tracing::warn!(
                        "ferroan-region: the estate write base was not installed: {error}"
                    );
                }
            }
            Err(error) => {
                tracing::warn!("ferroan-region: the estate write base was not installed: {error}");
            }
        }
        // The live terrain half of `Scene.RegionInfo.RegionSettings` and the
        // packet a terrain write resends (Q621). Both go on before the worker
        // below can take a job, so the first write already has a model, a
        // store and a builder. `region_settings` is the row
        // `apply_stored_settings` gave `HandshakeConfig` above and
        // `region_info_model_for` gave the model: the same four texture ids on
        // both sets and the same eight elevations. A region with no row starts
        // from the fresh `RegionSettings` the pin's initialisers give, which
        // is [`ferroan_scene::TerrainSettings::default`].
        let stored_terrain = region_settings
            .as_deref()
            .map(ferroan_scene::TerrainSettings::from_stored)
            .unwrap_or_default();
        match frame.set_terrain_settings(stored_terrain) {
            Ok(pending) => {
                if let Err(error) = pending.wait().await {
                    tracing::warn!(
                        "ferroan-region: the terrain settings were not installed: {error}"
                    );
                }
            }
            Err(error) => {
                tracing::warn!("ferroan-region: the terrain settings were not installed: {error}");
            }
        }
        let handshake_config = config.handshake.clone();
        let handshake_caps = caps.clone();
        match frame.set_handshake_builder(Arc::new(move |agent, terrain| {
            // Q569d: the latch `SendRegionHandshake`'s PBR arm makes
            // (LLClientView.cs 972-982), the bit `GetViewerCaps` preserves
            // at 13783, noted for the viewer this packet is built for.
            ferroan_region::light_share_push::note_handshake_pbr(&handshake_caps, agent);
            terrain_handshake_for(&handshake_config, &handshake_caps, agent, terrain)
        })) {
            Ok(pending) => {
                if let Err(error) = pending.wait().await {
                    tracing::warn!(
                        "ferroan-region: the region handshake builder was not installed: {error}"
                    );
                }
            }
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the region handshake builder was not installed: {error}"
                );
            }
        }
        // The estate connector (Q725), built here and not earlier: its seed
        // reads the covenant off the live model, so it waits on the install
        // above, and its worker's first trigger already has a connector to
        // carry because the write worker below starts after this. The cap's
        // binding joins the gate's at the same point, so a (260)
        // `estatechangeinfo` that lands before the listener serves still posts.
        estate_connector =
            ferroan_region::estate_connector::EstateConnector::build(config, Arc::clone(frame))
                .await;
        if let Some(connector) = &estate_connector {
            estate_change_info_caps.bind_connector(Arc::clone(connector));
        }
        // The region's write worker (Q616, Q621): the DispatchRegionInfo cap,
        // the (260) setregioninfo method and the two (260) terrain methods
        // queue here, and the worker owns the model move, the stored row and
        // the fan-out, in the pin's order. It starts after the model and the
        // terrain state are installed and the listener does not serve until
        // after this block, so no job can precede either.
        //
        // Q803 gives it a second leg: the frame's script-driven settings-save
        // queue, drained by the same task so the stored row's
        // read-modify-write stays serialised and a save never runs on the frame
        // thread. The queue is the frame's own and bounded by
        // `region.settings-saves`; the worker takes it here and once, as it
        // takes the other inboxes.
        match frame.settings_save_inbox() {
            Some(settings) => {
                region_write_drive = Some(
                    ferroan_region::region_info_write::spawn_write_worker_with_settings(
                        Arc::clone(frame),
                        region_info_inbox,
                        settings,
                        config.object_store.clone(),
                        config.id,
                        estate_connector.clone(),
                    ),
                );
            }
            None => {
                tracing::warn!(
                    "ferroan-region: the settings-save queue was already taken, so the write worker serves the viewer-driven paths only"
                );
                region_write_drive = Some(ferroan_region::region_info_write::spawn_write_worker(
                    Arc::clone(frame),
                    region_info_inbox,
                    config.object_store.clone(),
                    config.id,
                    estate_connector.clone(),
                ));
            }
        }
        // The region's environment worker (Q462): the frame's script-driven
        // environment-store queue, drained by its own task over the same object
        // store and the same module and caps registry the frame writes. It is a
        // second task and not a third leg of the write worker above, because the
        // two hold different handles — `light_share_push.rs`'s own note gives the
        // reason — and it starts here, after the module is installed on the frame
        // and before the listener serves, so no job can precede either.
        match frame.environment_store_inbox() {
            Some(inbox) => {
                *environment_store_drive = Some(
                    ferroan_region::light_share_push::spawn_environment_store_worker(
                        Arc::clone(frame),
                        caps.clone(),
                        simulation.environment(),
                        inbox,
                        config.object_store.clone(),
                    ),
                );
            }
            None => {
                tracing::warn!(
                    "ferroan-region: the environment-store queue was already taken, so a script's llSetEnvironment changes the module and the viewers but never stores the row"
                );
            }
        }
        // The estate writer (Q723): the frame thread admits a whole
        // `StoredEstate` row into its own bounded queue and this task stores it,
        // off the frame thread, in the order they were admitted. It takes the
        // frame's inbox here and once, as it takes the other inboxes, and it
        // starts after the base row above is installed so no job can precede it.
        //
        // The pool is opened here and not shared with the remote-admin create
        // context's, for the reason `open_writer_pool`'s document gives. A region
        // with no estate store gets no writer and never takes the inbox, and the
        // frame then admits nothing at all: the same region installs no base row
        // above, so the admit returns before it reaches the queue. A live queue no
        // task serves is not this path either, and neither is a closed one — the
        // sender sees `Closed` only once the writer task has ended and dropped the
        // receiver, and that arm logs the loss rather than reporting a bound the
        // queue never reached.
        //
        // The connector above is handed over too (Q720): a job the frame admits
        // with `notify` raises `TriggerEstateInfoChange` once its row is stored,
        // and this task is the only one that knows when that is. A region with no
        // estate connection passes `None` and the raise has nowhere to go, which
        // is the pin's `null` event.
        if let Some(pool) = ferroan_region::estate_write::open_writer_pool(config).await
            && let Some(inbox) = frame.estate_write_inbox()
        {
            estate_write_drive = Some(ferroan_region::estate_write::EstateWriter::spawn(
                pool,
                inbox,
                estate_connector.clone(),
            ));
        }
        if let Some(settings) = region_settings.as_deref() {
            let narrow = settings.water_height as f32;
            let height = if narrow.is_finite() { narrow } else { 0.0 };
            match frame.set_water_height(height) {
                Ok(pending) => {
                    if let Err(error) = pending.wait().await {
                        tracing::warn!("ferroan-region: water height was not installed: {error}");
                    }
                }
                Err(error) => {
                    tracing::warn!("ferroan-region: water height was not installed: {error}");
                }
            }
            // The telehub the set-home chain's last allow reads (Q658b). The
            // pin's `IsNotZero` guard (2659-2660) refuses a region with no
            // telehub, and the frame's field is nil until this runs, so a region
            // with no stored settings row answers no group allow the same way
            // without the call.
            match frame.set_telehub_object(settings.telehub_object) {
                Ok(pending) => {
                    if let Err(error) = pending.wait().await {
                        tracing::warn!(
                            "ferroan-region: the telehub object was not installed: {error}"
                        );
                    }
                }
                Err(error) => {
                    tracing::warn!("ferroan-region: the telehub object was not installed: {error}");
                }
            }
            // The spawn points the telehub floater's reply turns into world
            // directions (Q743). `SendTelehubInfo` (2424-2427) reads
            // `RegionInfo.RegionSettings.l_SpawnPoints` and passes each row
            // through `SpawnPoint.GetLocation`, so a region that restarted with
            // a stored list answers the same points it answered before. The row
            // reader cut the list at `region.spawn-points` and kept the first
            // that many in row order (`settings.rs` 110-111), which is the order
            // `spawnpoint remove` addresses, so the install keeps that order and
            // the two requests above install the object and its list together.
            match frame.set_telehub_spawn_points(settings.spawn_points.clone()) {
                Ok(pending) => {
                    if let Err(error) = pending.wait().await {
                        tracing::warn!(
                            "ferroan-region: the spawn points were not installed: {error}"
                        );
                    }
                }
                Err(error) => {
                    tracing::warn!("ferroan-region: the spawn points were not installed: {error}");
                }
            }
        }
    }
    Ok((region_write_drive, estate_write_drive, estate_connector))
}

/// The status and console mounts, the currency attach, the estate
/// handler's attach — which answers the handler beside the router for the
/// (260) `instantmessage` raise (Q664) — and the three HTTP servers' tasks.
#[allow(clippy::too_many_arguments)]
#[allow(clippy::needless_borrow)]
async fn stage_http(
    config: &RegionConfig,
    terrain: &Option<Arc<TerrainFrame>>,
    region_settings: &Option<Arc<ferroan_scene::RegionSettings>>,
    log_guard: &ferroan_log::Guard,
    meters: &Arc<RegionMeters>,
    simulation: &SimulationState,
    caps: &CapsRegistry,
    region_info_jobs: &mpsc::Sender<ferroan_region::region_info_write::RegionWriteJob>,
    remote_admin_shared: &Option<Arc<RemoteAdmin>>,
    listener: TcpListener,
    metrics_listener: Option<TcpListener>,
    remote_admin_listener: Option<(
        TcpListener,
        axum::extract::connect_info::IntoMakeServiceWithConnectInfo<axum::Router, SocketAddr>,
    )>,
    teleport_hub: &ServerTeleportHub,
    // The estate connector (Q725) the `/estate` route's handler holds for its
    // two receive-side legs. `serve` clones it here and moves the original to
    // `stage_circuits`, so the route and the (260) `estatechangeinfo`
    // completion post through the one connector and the one queue.
    estate_connector: Option<Arc<ferroan_region::estate_connector::EstateConnector>>,
    // The region's **one** delivery handle (Q942's second finding), a clone of the
    // one `serve` builds. `attach` spends it on the group subscription it mounts
    // for the XML-RPC dispatch, and `serve` moves the original to `stage_circuits`
    // so the circuit's group chat and notice create path spend from the same
    // `DeliveryBudget`; a second handle would be a second aggregate, which
    // `docs/limits/region.group-chat-deliveries.md` does not register.
    group_delivery: Option<Arc<dyn ferroan_region::group_chat::Delivery>>,
    // Q907: the inventory arm's queue. `stage_workers` built it beside the offer
    // worker that holds the receiver and `serve` carries it here, because the arm
    // is subscribed inside the handler `attach` builds and the handler is built
    // once per region. `None` is a region with no scene loaded or no inventory
    // service URI, and the arm answers the offers it cannot hand over with its own
    // line and the handler's `FALSE`.
    offers: Option<mpsc::Sender<ferroan_region::offer_drive::OfferJob>>,
) -> Result<
    (
        tokio::task::JoinHandle<std::io::Result<()>>,
        oneshot::Sender<()>,
        Option<tokio::task::JoinHandle<std::io::Result<()>>>,
        Option<oneshot::Sender<()>>,
        Option<tokio::task::JoinHandle<std::io::Result<()>>>,
        Option<oneshot::Sender<()>>,
        Option<Arc<ferroan_region::estate::EstateHandler>>,
    ),
    RunError,
> {
    let status = StatusState::new(
        config.id,
        config.name.clone(),
        &config.monitoring,
        meters.clone(),
        terrain.clone(),
    );
    let mut app = simulation
        .clone()
        .router()
        .merge(caps.router())
        .merge(region_router(status));
    // `MonitorModule.AddRegion` registers `monitor report` on the scene
    // (`MonitorModule.cs` 91–94 at Pin10 `7dbaf74dd6`); the remote console is
    // this server's console, so the command goes there. The pin registers it
    // unconditionally, so a region that loaded no scene keeps the command and
    // prints the zeros the monitor page falls back to.
    ferroan_region::status::register_monitor_report(&log_guard, &config.name, terrain.as_ref());
    // Q482c: the server-initiated teleport's console surface. The pin has no
    // teleport console command; this is the region's operational trigger over
    // the frame's internal call, and the live harness's `script-teleport`
    // scenario drives it for the Ferroan side. It registers beside the
    // monitor's, unconditionally, with the scene the region loaded.
    ferroan_region::teleport_console::register_teleport_commands(&log_guard, terrain.as_ref());
    // Q727: the estate console's five commands, which
    // `EstateManagementCommands.Initialise` (`EstateManagementCommands.cs`
    // 51-84 at Pin10 `7dbaf74dd6`) registers on the scene the estate module was
    // added to. A region that loaded no scene has no estate module and so
    // registers none of them, which is what leaves the words answering
    // `Invalid command`. The writes join the queue the four packet paths use, so
    // no two of them interleave a read-modify-write of the one
    // `Scene.RegionInfo.RegionSettings`.
    if let Some(frame) = terrain.as_ref() {
        let console = ferroan_region::estate_console::EstateConsole::new(
            region_info_jobs.clone(),
            Arc::clone(frame),
            // The pin reads the estate owner's name through the scene's
            // `IUserManagement` (`EstateManagementModule.cs` 52 and 120), and
            // Ferroan ports no user-management module, so the seam is installed
            // empty and `estate show` answers the text
            // `UserManagementModule.GetUserName` gives for an id it holds no
            // user for (`UserManagementModule.cs` 403). [docs/found/Q727.md]
            // records that as the row's open question.
            None,
        );
        ferroan_region::estate_console::register_estate_console_commands(&log_guard, console);
    }
    // Q703: the land console's two commands, which
    // `LandManagementModule.RegisterCommands` (`LandManagementModule.cs`
    // 2698-2716 at Pin10 `7dbaf74dd6`) registers from `AddRegion` (181) on the
    // scene the land module was added to. The same window that leaves the estate
    // words answering `Invalid command` leaves these two, because `AddRegion`
    // runs only once a scene exists. `land clear` reaches the frame through a
    // door and blocks for the answer, so it prints the pin's line only after the
    // reset has run and both of its queues have been offered; `land show` reads
    // the map the frame holds.
    if let Some(frame) = terrain.as_ref() {
        // The two owner cells 2791-2796 and 2822-2829 print come off the region's
        // own two services — `m_groupManager` and `m_userManager`, both resolved
        // by `AddRegion` (186-188) — so the console installs the same reach the
        // frame's text-box path is built from above, from the same four
        // configuration values, and both legs stay gated inside
        // `OwnerNameReach::new`: a region with neither service installs no seam
        // and answers the pin's miss text for every parcel, as it did before.
        //
        // The handle is this server's own runtime, which the console's blocking
        // thread drives each lookup to completion on; see
        // `land_console::name_seams` for what one report spends, for the two ids
        // `UserManagementModule.Init` (1346-1347) seeds permanently and which the
        // reach answers ahead of both services, and for the expiring cache the
        // reach does not hold.
        let names = ferroan_region::owner_name_drive::OwnerNameReach::new(
            Some(&config.groups),
            Some(&config.user_account_server_uri),
            &config.grid_user_server_uri,
            &config.grid_home,
        );
        let (owner_names, group_names) = ferroan_region::land_console::name_seams(
            names,
            config.scope_id,
            &tokio::runtime::Handle::current(),
        );
        ferroan_region::land_console::register_land_commands(
            &log_guard,
            ferroan_region::land_console::LandConsole::new(Arc::clone(frame), &config.name)
                .with_owner_names(owner_names)
                .with_group_names(group_names),
        );
    }
    // `SampleMoneyModule.AddRegion` (130–171) puts `/currency.php` and
    // `/landtool.php` on the default server inside its `if (m_enabled)` guard,
    // so a region whose `[Economy]` section names another module serves neither
    // path and a request to one is not a currency reply, and `RegionLoaded`
    // (177–190) publishes `currency-base-uri`. Both are the one call, which a
    // test drives (Q709).
    app = ferroan_region::currency::attach(app, &config, &simulation);
    // `WorldMapModule.AddHandlers` registers one handler on the default server
    // (231–235): `regionImage` plus this region's id with its
    // dashes removed, answered by `OnHTTPGetMapImage` (1152–1237) from the
    // stored map tile. The tile id is the settings row's `map_tile_ID` column,
    // which is `RegionSettings.TerrainImageID`
    // (`PGSQLSimulationData.cs` 1129 and 1682). It is read once here because
    // the frame publishes no live `RegionSettings`: a row P5.58 (Q674) writes,
    // or an estate refresh replaces, after startup is not seen until the next
    // start. [docs/found/Q646.md](../../../docs/found/Q646.md) records that and
    // the two `IndexPHPHandler` arms this does not carry.
    let http = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(30))
        .build()
        .ok();
    let assets = http.and_then(|http| AssetClient::new(&config.asset_server_uri, http));
    let region_image = Arc::new(ferroan_region::world_map::RegionImage::new(
        config.id,
        region_settings
            .as_deref()
            .map(|settings| settings.map_tile_id)
            .unwrap_or(Uuid::nil()),
        assets,
    ));
    app = app.merge(region_image.routes());
    // `EstateModule.Initialise` (67–96 at Pin10 `7dbaf74dd6`) puts
    // `/estate` on the default server when the module is on — which the
    // absent `[Estates]` section leaves it (83–86), the shipped defaults
    // carrying no such section — and a section naming another handler turns
    // it off (74–77). The one call takes the scene the region loaded and the
    // teleport hub the Q482c wiring above installed: the two home methods'
    // pre-start packet rides the same seats the door does (Q663). The answer
    // carries the handler beside the router: the circuit dispatch's
    // `instantmessage` raise delivers through the same instance the route
    // reads, and `None` is the module off, its event without a subscriber
    // (Q664). The connector rides along (Q725): the handler holds it for the
    // known-covenant record and the estate message's post, and `None` leaves
    // both legs inert.
    let (mut app, estate_handler) = ferroan_region::estate::attach(
        app,
        &config,
        terrain.as_ref(),
        &teleport_hub,
        estate_connector,
    );
    if let Some(console) = log_guard.console_router() {
        app = app.merge(console);
    }
    // `MessageTransferModule.PostInitialise` 103-109 at Pin10 `7dbaf74dd6` puts
    // `grid_instant_message` on the region's own server while the module is
    // enabled, and the mount — including the `[Messaging] MessageTransferModule`
    // 77-80 gate in front of it — is `grid_instant_message::attach`, whose own
    // doc names the two shapes and the fault a disabled module leaves. The last
    // argument is Q907's offer queue: the inventory arm the handler subscribes
    // hands the two dialogs it cannot finish here to `stage_workers`' worker
    // through it, and `None` leaves the arm answering those offers with its own
    // line and the handler's `FALSE`.
    let app = ferroan_region::grid_instant_message::attach(
        app,
        &config.messaging,
        terrain,
        &config.control_plane,
        remote_admin_shared.as_ref(),
        &config.groups,
        group_delivery,
        offers,
    )
    .await;
    let service = shared_http_service(app, remote_admin_shared.clone(), meters.clone());
    let (stop_http, stopped) = oneshot::channel();
    let http = tokio::spawn(async move {
        axum::serve(ferroan_http::accepted_nodelay(listener), service)
            .with_graceful_shutdown(async {
                let _ = stopped.await;
            })
            .await
    });
    let (stop_metrics, metrics_task) = if let Some(listener) = metrics_listener {
        let metrics = metrics_router(meters.clone());
        let (stop_metrics, stopped_metrics) = oneshot::channel();
        let task = tokio::spawn(async move {
            axum::serve(ferroan_http::accepted_nodelay(listener), metrics)
                .with_graceful_shutdown(async {
                    let _ = stopped_metrics.await;
                })
                .await
        });
        (Some(stop_metrics), Some(task))
    } else {
        (None, None)
    };
    let (stop_remote_admin, remote_admin_task) =
        if let Some((listener, service)) = remote_admin_listener {
            let (stop_remote_admin, stopped_remote_admin) = oneshot::channel();
            let task = tokio::spawn(async move {
                axum::serve(ferroan_http::accepted_nodelay(listener), service)
                    .with_graceful_shutdown(async {
                        let _ = stopped_remote_admin.await;
                    })
                    .await
            });
            (Some(stop_remote_admin), Some(task))
        } else {
            (None, None)
        };
    Ok((
        http,
        stop_http,
        metrics_task,
        stop_metrics,
        remote_admin_task,
        stop_remote_admin,
        estate_handler,
    ))
}

/// The grid registration and, when it fails, the whole shutdown's
/// abort cascade; the logins-enabled line when it holds.
#[allow(clippy::too_many_arguments)]
#[allow(clippy::needless_borrow)]
async fn stage_register(
    config: &RegionConfig,
    mut simulation: &mut SimulationState,
    object_backup: &mut Option<LiveBackup>,
    map_upload: &mut Option<tokio::task::JoinHandle<()>>,
    child_drive: &mut Option<tokio::task::JoinHandle<()>>,
    take_drive: &mut Option<tokio::task::JoinHandle<()>>,
    buy_drive: &mut Option<tokio::task::JoinHandle<()>>,
    set_home_drive: &mut Option<tokio::task::JoinHandle<()>>,
    appearance_save: &mut Option<tokio::task::JoinHandle<()>>,
    item_delete: &mut Option<tokio::task::JoinHandle<()>>,
    attachment_save: &mut Option<ferroan_region::attachment_save::SaveWorker>,
    terrain_save: &mut Option<tokio::task::JoinHandle<()>>,
    terrain_decode: &mut Option<tokio::task::JoinHandle<()>>,
    notecard_store: &mut Option<tokio::task::JoinHandle<()>>,
    cross_drive: &mut Option<tokio::task::JoinHandle<()>>,
    rez_drive: &mut Option<tokio::task::JoinHandle<()>>,
    script_rez_drive: &mut Option<tokio::task::JoinHandle<()>>,
    rez_new_script_drive: &mut Option<tokio::task::JoinHandle<()>>,
    region_write_drive: &mut Option<tokio::task::JoinHandle<()>>,
    environment_store_drive: &mut Option<tokio::task::JoinHandle<()>>,
    estate_fanout_drive: &mut Option<tokio::task::JoinHandle<()>>,
    estate_write_drive: &mut Option<ferroan_region::estate_write::EstateWriter>,
    give_drive: &mut Option<tokio::task::JoinHandle<()>>,
    remote_load_drive: &mut Option<tokio::task::JoinHandle<()>>,
    response_drive: &mut Option<tokio::task::JoinHandle<()>>,
    inventory_ops_drive: &mut Option<tokio::task::JoinHandle<()>>,
    notecard_drive: &mut Option<tokio::task::JoinHandle<()>>,
    transfer_drive: &mut Option<tokio::task::JoinHandle<()>>,
    offer_drive: &mut Option<tokio::task::JoinHandle<()>>,
    account_drive: &mut Option<tokio::task::JoinHandle<()>>,
    owner_name_drive: &mut Option<tokio::task::JoinHandle<()>>,
    landmark_drive: &mut Option<tokio::task::JoinHandle<()>>,
    group_powers_drive: &mut Option<tokio::task::JoinHandle<()>>,
    http: &mut tokio::task::JoinHandle<std::io::Result<()>>,
    stop_http: oneshot::Sender<()>,
    metrics_task: &mut Option<tokio::task::JoinHandle<std::io::Result<()>>>,
    stop_metrics: Option<oneshot::Sender<()>>,
    remote_admin_task: &mut Option<tokio::task::JoinHandle<std::io::Result<()>>>,
    stop_remote_admin: Option<oneshot::Sender<()>>,
    terrain: Option<Arc<TerrainFrame>>,
    meters: &Arc<RegionMeters>,
) -> Result<
    (
        GridClient,
        Option<Arc<TerrainFrame>>,
        oneshot::Sender<()>,
        Option<oneshot::Sender<()>>,
        Option<oneshot::Sender<()>>,
    ),
    RunError,
> {
    let grid = GridClient::new(&config);
    // Q675: `Scene.RegisterRegionWithGrid` (2401-2426) reaches
    // `RegenerateMaptile` (6427-6431) before it registers with the grid, and
    // `WorldMapModule.GenerateMaptile` (1547) uploads the tile it drew, but only
    // inside `if (m_generateMaptiles)` (2409): a region that does not generate
    // tiles posts nothing at registration. `RegionConfig` resolves that same
    // key, so the permit is raised under the pin's condition and not
    // unconditionally. The post the pin would not make is also a request a
    // capture sees between the registration request and its reply, and the
    // login fixture's pairing refuses one that is not alone. The request is a
    // permit on the worker's own notify, so nothing here waits for a tile and
    // the grid registration does not; a refusal is logged by `request` itself,
    // and a module that is off has nothing to log, as the pin's `AddRegion`
    // gate (132-133) returns before any line.
    if config.generate_maptiles {
        config.map_image.request();
    }
    if let Err(error) = grid.register(&config).await {
        // The map upload worker goes with it: a tile in flight is abandoned the
        // way the pin's timer thread dies with the process.
        if let Some(task) = map_upload.as_mut() {
            task.abort();
            let _ = task.await;
        }
        if let Some(task) = child_drive.as_mut() {
            task.abort();
            let _ = task.await;
            simulation.abort_every_admission().await;
            ferroan_region::child_drive::close_staged_after_stop(&simulation).await;
        }
        if let Some(task) = take_drive.as_mut() {
            task.abort();
            let _ = task.await;
        }
        if let Some(task) = buy_drive.as_mut() {
            task.abort();
            let _ = task.await;
        }
        // The set-home worker goes with it (Q658b): a write in flight is
        // abandoned the way the pin's synchronous `SetHome` call would die with
        // the process, and the viewer it was answering is told nothing.
        if let Some(task) = set_home_drive.as_mut() {
            task.abort();
            let _ = task.await;
        }
        if let Some(task) = appearance_save.as_mut() {
            task.abort();
            let _ = task.await;
        }
        // The inventory delete worker goes with it (Q571d): a delete in
        // flight is abandoned the same way, and the worn item stays in the
        // agent's inventory while the object it carried is already on the
        // ground — the pin's own ignored `DeleteItems` answer's outcome.
        if let Some(task) = item_delete.as_mut() {
            task.abort();
            let _ = task.await;
        }
        // The attachment save worker too (Q571h). Its bounded stop costs nothing
        // here and loses nothing: logins are not enabled yet — the
        // `INITIALIZATION COMPLETE` line below is the first one a region reaches
        // with logins open, and the circuit dispatcher is spawned after this
        // stage — so no avatar was ever worn and the queue is necessarily empty.
        if let Some(worker) = attachment_save.as_mut() {
            worker.stop().await;
        }
        // The terrain store worker goes with it. The pin has no shutdown
        // terrain save — the tick is the only writer — so a region that
        // stops between ticks loses the change there too.
        if let Some(task) = terrain_save.as_mut() {
            task.abort();
            let _ = task.await;
        }
        // The terrain decode worker goes with it (Q738): a decode in flight is
        // abandoned the same way, and the file's ground is never merged, which
        // is what the pin's own process death at 1750 does to an upload — the
        // old ground stays and the viewer is not answered.
        if let Some(task) = terrain_decode.as_mut() {
            task.abort();
            let _ = task.await;
        }
        // The notecard asset store worker too: a store in flight is abandoned
        // the same way, and the queued assets' items stay landed pointing at
        // assets the service never took — the pin's own ignored store
        // failure's outcome.
        if let Some(task) = notecard_store.as_mut() {
            task.abort();
            let _ = task.await;
        }
        if let Some(task) = cross_drive.as_mut() {
            task.abort();
            let _ = task.await;
        }
        if let Some(task) = rez_drive.as_mut() {
            task.abort();
            let _ = task.await;
        }
        if let Some(task) = script_rez_drive.as_mut() {
            task.abort();
            let _ = task.await;
        }
        // The viewer's new script dies here with its worker (Q897): the asset
        // read is abandoned and the frame's answer channel drops, so a job in
        // flight leaves its row in the object's Contents and no session, which
        // is what the pin's own handler thread leaves when the process goes.
        if let Some(task) = rez_new_script_drive.as_mut() {
            task.abort();
            let _ = task.await;
        }
        // A region-info write in flight dies here with its worker: the cap's
        // answer channel drops and the request answers 500.
        if let Some(task) = region_write_drive.as_mut() {
            task.abort();
            let _ = task.await;
        }
        // A script-driven environment store in flight dies here with its
        // worker (Q462): the row it was to write is not written, the queued
        // jobs' answer channels drop, and the module keeps whatever the setters
        // wrote — the one window, which the pin has none of, in which the
        // module and the row can disagree.
        if let Some(task) = environment_store_drive.as_mut() {
            task.abort();
            let _ = task.await;
        }
        // An estate fan-out walk in flight dies here with its worker (Q719):
        // an estate's read or write is abandoned, the queued jobs' pending
        // verdicts drop, and the owner's other estates keep the rows they had.
        if let Some(task) = estate_fanout_drive.as_mut() {
            task.abort();
            let _ = task.await;
        }
        // The estate writer is abandoned here and not drained (Q723). A start
        // that failed to register serves no viewer, so no estate change was ever
        // announced to one, and the rows still queued go with every other
        // worker's queued job. [`EstateWriter::drain`] is the bound a stop with
        // a region behind it waits under.
        //
        // [`EstateWriter::drain`]:
        // ferroan_region::estate_write::EstateWriter::drain
        if let Some(mut writer) = estate_write_drive.take() {
            writer.abort().await;
        }
        if let Some(task) = give_drive.as_mut() {
            task.abort();
            let _ = task.await;
        }
        // A remote-load start in flight dies here with its worker, as the
        // rez worker's does: the copied item stays in the destination's
        // task inventory.
        if let Some(task) = remote_load_drive.as_mut() {
            task.abort();
            let _ = task.await;
        }
        // The response worker goes with it (Q665): a decline or task accept in
        // flight is abandoned the way the give worker's is.
        if let Some(task) = response_drive.as_mut() {
            task.abort();
            let _ = task.await;
        }
        // The inventory-operations worker goes with it (Q854): a move in flight
        // is abandoned the way the response worker's is, so its read-backs never
        // reach the mover's queue and the rows stay moved in the store.
        if let Some(task) = inventory_ops_drive.as_mut() {
            task.abort();
            let _ = task.await;
        }
        // The notecard fetch worker goes with it (Q375): a fetch in flight is
        // abandoned the way the buy worker's is.
        if let Some(task) = notecard_drive.as_mut() {
            task.abort();
            let _ = task.await;
        }
        // The transfer worker goes with it (Q939): a read in flight is abandoned
        // the way the notecard worker's is, and the answers it owed are left
        // without their packets as the pin leaves them.
        if let Some(task) = transfer_drive.as_mut() {
            task.abort();
            let _ = task.await;
        }
        // The inventory-offer worker goes with it (Q907): a service read, a folder
        // walk or a post in flight is abandoned the way the response worker's is,
        // so the offer it owed is never posted and the slot it carried is dropped
        // with the job. The task holds the frame while it waits for the next job
        // and the frame owns the router the arm's sender lives in, so a leak here
        // retains the generation before it across `region_restart::run_starts`,
        // exactly as Q854's finding named for the inventory-operations worker.
        if let Some(task) = offer_drive.as_mut() {
            task.abort();
            let _ = task.await;
        }
        // The account lookup worker goes with it (Q484b): a lookup in flight is
        // abandoned the same way, and the request it owed keeps the key its
        // 100 ms `SysReturn` already gave it and raises no event.
        if let Some(task) = account_drive.as_mut() {
            task.abort();
            let _ = task.await;
        }
        // The owner-name worker goes with it (Q368): a lookup in flight is
        // abandoned the same way, and the text box it owed is left unsent, which
        // is the pin's own null-client case and not a new observable.
        if let Some(task) = owner_name_drive.as_mut() {
            task.abort();
            let _ = task.await;
        }
        // The landmark fetch worker goes with it (Q448): a fetch in flight is
        // abandoned the way the notecard worker's is, and the answers it owed
        // are left without their events as the pin leaves them.
        if let Some(task) = landmark_drive.as_mut() {
            task.abort();
            let _ = task.await;
        }
        // The group-powers worker goes with it (Q876): a fetch in flight is
        // abandoned and its answer never lands, which leaves the frame's mark set
        // and the copy answering its own age — the pin's own case when its handler
        // thread dies mid-fetch. The queued jobs' marks stay set for the same
        // reason, and the frame is going down with them.
        if let Some(task) = group_powers_drive.as_mut() {
            task.abort();
            let _ = task.await;
        }
        let _ = stop_http.send(());
        http.abort();
        let _ = http.await;
        if let Some(stop) = stop_metrics {
            let _ = stop.send(());
        }
        if let Some(task) = metrics_task.as_mut() {
            task.abort();
            let _ = task.await;
        }
        if let Some(stop) = stop_remote_admin {
            let _ = stop.send(());
        }
        if let Some(task) = remote_admin_task.as_mut() {
            task.abort();
            let _ = task.await;
        }
        // The owned seat: the batch, the finish message, then the writer joined.
        let mut seat = object_backup.take().map(BackupSink::Owned);
        if let Err(backup) = finish_object_backup(terrain, &mut seat, &mut simulation, None).await {
            tracing::error!("ferroan-region: shutdown backup failed: {backup}");
        }
        return Err(error.into());
    }
    meters.set_registered(true);
    let region_name = &config.name;
    tracing::info!("INITIALIZATION COMPLETE FOR {region_name} - LOGINS ENABLED");
    Ok((grid, terrain, stop_http, stop_metrics, stop_remote_admin))
}

/// The two ways this start is asked to end without a failure — a shutdown
/// signal and a restart request — waited on in one branch and biased (Q819).
///
/// `biased` and not a bare `select`, because a bare one picks among ready
/// branches at random and left to it the two would be a coin flip: an
/// operator's Ctrl-C answered by the region coming back up. A restart that wins
/// means the region comes back with the signal already consumed, because
/// `tokio::signal::unix::signal` registers a new handler per start and the OS
/// signal is not pending, so the restarted region would ignore it and the
/// operator would have to press again.
///
/// The pair is the outer select's branch value: `Some(outcome)` when the signal
/// ended the wait and carries what its handler answered, `None` when the region
/// was asked to start again, and the second half of the pair is whether that
/// ask reached this start.
///
/// A function and not an `async` block inside `stage_circuits` so that
/// `a_signal_that_stands_with_a_restart_request_wins_it` drives the select the
/// region runs, and not a copy of it.
///
/// Q692 adds a third arm to that pair and it goes **between** the two, because
/// the row's own rule orders them: "a pending shutdown ends with the process".
/// A shutdown request that stands with a restart request ends the process and
/// does not start the region again, and a restart request that stands with one
/// loses to it. Both answers are `(None, false)` — the region runs its stop
/// either way and [`end_of_stop`] maps a `false` to `RegionEnd::ShutDown`, which
/// is what the binary's loop leaves on — so what the arm decides is only which
/// of the three fires, never what the process then does.
///
/// The restart receiver is taken **by value** and not borrowed, so it is dropped
/// when this function returns and the wait for an end is the whole of its life.
/// That is what makes `ferroan_region::region_restart::request` answer `false`
/// for a start that has left its wait: the send finds no receiver however full
/// the process-wide slot is, and no statement in `stage_circuits` has to run for
/// the answer to follow. `region_restart::disarm` is then the `requested`
/// readout's close and not the caller's, and [`ferroan_region::region_lifecycle`]
/// 's end door is armed and closed by the same two calls for the same reason.
async fn wait_for_an_end(
    mut shutdown: &mut tokio::task::JoinHandle<std::io::Result<()>>,
    mut end: tokio::sync::watch::Receiver<bool>,
    mut restart: tokio::sync::watch::Receiver<bool>,
) -> (Option<Result<(), RunError>>, bool) {
    tokio::select! {
        biased;
        signal = &mut shutdown => (
            Some(
                signal
                    .map_err(RunError::Task)
                    .and_then(|result| result.map_err(RunError::Io)),
            ),
            false,
        ),
        ended = end.changed() => {
            // Q692: `XmlRpcShutdownMethod`'s timer fired. The caller of the
            // shutdown has its answer already — `success` true was written at
            // 622 before the timer was armed at 614 — so as with the restart
            // below, the region runs its stop and only the answer differs, and
            // here the answer is the one a signal gives.
            //
            // A closed channel reads as a request and not as none, and not
            // because the read is preferred: the pair this function returns
            // carries the dispatch outcome and whether a restart was asked for,
            // and an end request is `(None, false)` whatever the channel said,
            // so there is no third answer to give an error. The case does not
            // arise. `serve` arms the door before it stages anything and
            // `region_lifecycle::disarm` closes it after this wait has returned,
            // so the sender outlives every park on it; a test that wants the arm
            // idle holds a live sender and not a dropped one, which is what the
            // `idle_end` helper below now returns.
            let _ = ended;
            (None, false)
        },
        asked = restart.changed() => {
            // The caller of the restart has its answer already:
            // `region_restart::request` answered when it sent, the way the
            // pin's restart timer is armed and fires later
            // (`RestartModule.cs` 222–258). The region runs the same stop
            // either way; only the answer the binary acts on differs. A
            // closed channel is this start's own sender going away with it,
            // which cannot happen while `serve` holds the channel, and reads
            // as no request.
            (None, asked.is_ok())
        },
    }
}

/// The circuit dispatch's spawn, the wait for the first of the
/// shutdown signal, the HTTP server, a process-end request, a restart
/// request or the dispatcher to end, and the logout drain.
///
/// The third element of the answer is whether a restart was requested (Q819).
/// It is separate from the dispatch outcome on purpose: a requested restart is
/// not a failure, the region runs the same stop either way, and what differs is
/// only the answer the binary acts on afterwards. A request that stands
/// alongside a shutdown signal is dropped with the signal, because the operator
/// asked the process to end and starting the region again would ignore that.
/// Q692's process-end request stands between the two: it is dropped by a signal
/// for the same reason, and it drops a restart request that stands with it.
#[allow(clippy::too_many_arguments)]
#[allow(clippy::needless_borrow)]
async fn stage_circuits(
    config: &RegionConfig,
    circuit: CircuitServer,
    terrain: Option<Arc<TerrainFrame>>,
    agents: mpsc::Receiver<AcceptedAgent>,
    simulation: &mut SimulationState,
    caps: &CapsRegistry,
    region_info_jobs: &mpsc::Sender<ferroan_region::region_info_write::RegionWriteJob>,
    shutdown: &mut tokio::task::JoinHandle<std::io::Result<()>>,
    mut http: &mut tokio::task::JoinHandle<std::io::Result<()>>,
    estate_handler: Option<Arc<ferroan_region::estate::EstateHandler>>,
    // The estate connector (Q725) the (260) `estatechangeinfo` completion
    // posts through. `serve` moves it here after cloning it for `stage_http`,
    // so the route and the cap share the one connector and the one queue.
    estate_connector: Option<Arc<ferroan_region::estate_connector::EstateConnector>>,
    // The region's **one** delivery handle (Q942's second finding). `serve` builds
    // it from the frame and clones it into `stage_http` for the group subscription
    // `grid_instant_message::attach` mounts, moving the original here; the dispatch
    // clones it into group chat and into the notice create path. The two stages
    // must share it, because a construction allocates a fresh `DeliveryBudget` and
    // a clone shares the `Arc`, and
    // `docs/limits/region.group-chat-deliveries.md` registers one aggregate.
    group_delivery: Option<Arc<dyn ferroan_region::group_chat::Delivery>>,
    // The route between regions (Q944), cloned out of `serve`'s seat the way
    // `estate_connector` is: the original stays there for `stage_shutdown` to
    // close, and this clone is what `dispatch_circuits` hands to
    // `GroupNoticeAway` for Q768's 530-531 away queue. A route is closed by
    // taking its sending end, so the clone neither holds it open nor keeps it
    // alive: the seat's own end is what `close` takes.
    grid_send: Option<Arc<ferroan_region::grid_send::GridSendRoute>>,
    estate_fanout: Option<mpsc::Sender<ferroan_region::estate_fanout::EstateFanOutJob>>,
    restart: tokio::sync::watch::Receiver<bool>,
    end: tokio::sync::watch::Receiver<bool>,
) -> Result<(Result<(), RunError>, Option<Arc<TerrainFrame>>, bool), RunError> {
    let (stop_circuits, stopped_circuits) = watch::channel(false);
    let hop = HopEnv::from_region(&config, caps.clone(), HopPresence::live(simulation.clone()));
    let terrain_hold = terrain.clone();
    // Q726: the viewer restart ladder's worker for this start, reached through
    // the process-wide command slot the (260) `restart` raise and the
    // remote-admin cancel send into. One start stands one worker; a later
    // start's spawn replaces the slot, and this start's worker returns once its
    // queue drains. The frame is this start's region, the same the circuits post
    // their notices through.
    ferroan_region::estate_restart::spawn(terrain_hold.clone());
    let mut circuits = tokio::spawn(dispatch_circuits(
        circuit,
        config.clone(),
        terrain,
        agents,
        stopped_circuits,
        StartGate::new(),
        hop,
        simulation.staff_gate(),
        region_info_jobs.clone(),
        caps.clone(),
        estate_handler,
        estate_connector,
        group_delivery,
        grid_send,
        estate_fanout,
        simulation.clone(),
    ));
    let mut circuits_consumed = false;
    let mut restart_requested = false;
    let mut outcome: Result<(), RunError> = tokio::select! {
        result = &mut http => match result {
            Ok(result) => result.map_err(RunError::Io),
            Err(error) => Err(RunError::Task(error)),
        },
        result = &mut circuits => {
            circuits_consumed = true;
            match result {
                Ok(Ok(())) => Err(RunError::DispatcherStopped),
                Ok(Err(error)) => Err(RunError::Grid(error)),
                Err(error) => Err(RunError::Task(error)),
            }
        },
        // Q819 and Q692: the three ways this start is asked to end without a
        // failure — a shutdown signal, a process-end request and a restart
        // request — are waited on in one branch and biased in that order, so a
        // signal that stands with a request wins it and the process ends
        // instead of starting the region again, and a process-end request wins
        // over a restart request for the reason the row gives.
        end = wait_for_an_end(shutdown, end, restart) => {
            let (ended, requested) = end;
            restart_requested = requested;
            match ended {
                Some(outcome) => outcome,
                None => Ok(()),
            }
        },
    };
    // Q819: this start has left its wait for an end and the answer above is
    // decided. `wait_for_an_end` took the receiver by value and dropped it when
    // the wait returned, so `request`'s `false` is already structural and does
    // not come from this call. What this closes is the readout: `requested`
    // reports the sender's own value out of the process-wide slot, and it would go
    // on reporting a restart for a start that has already answered through the
    // whole of the stop — the deregistration, the three server joins and the
    // final backup, bounded at 275 s on the drain path — and for the life of the
    // process when the answer was a shut down. The next start arms a channel of
    // its own.
    ferroan_region::region_restart::disarm();
    // Q692: the end door closes with it, for the reason the one above gives —
    // `requested` would otherwise go on reading an end against a start that has
    // already answered through the whole of the stop.
    ferroan_region::region_lifecycle::disarm();
    shutdown.abort();
    simulation.stop_accepting();
    let _ = stop_circuits.send(true);
    if !circuits_consumed {
        // Allow time for in-flight detector writes, replacement cleanup and a final
        // admission. Each agent drains independently within the shutdown deadline.
        let drained = tokio::time::timeout(Duration::from_secs(275), &mut circuits).await;
        let error = match drained {
            Ok(Ok(Ok(()))) => None,
            Ok(Ok(Err(error))) => Some(RunError::Grid(error)),
            Ok(Err(error)) => Some(RunError::Task(error)),
            Err(_) => {
                circuits.abort();
                let _ = circuits.await;
                Some(RunError::LogoutDrainTimeout)
            }
        };
        if let Some(error) = error {
            tracing::error!("ferroan-region: logout cleanup failed: {error}");
            outcome = Err(error);
        }
    }
    Ok((outcome, terrain_hold, restart_requested))
}

/// Q819: why a start that ran its stop to its end answers, and the only place
/// that answer is composed.
///
/// `stage_shutdown`'s last statement calls this instead of writing the choice
/// itself. The reason is a test's, and it is worth stating because the test is
/// small: by the time the stop has run, the restart receiver has been consumed
/// by [`wait_for_an_end`] and all that is left is the boolean the stage above
/// returned, so the mapping is one `if` over one `bool` that no caller can
/// observe — [`stage_shutdown`] takes thirty arguments and [`serve`] binds the
/// region's listeners, and neither is reachable from a test. Naming it makes the
/// mapping's own mutation, "every end is a shut down", redden rather than
/// compile, and the binary looping never is the row's central behaviour.
///
/// What it does not witness is the link into it: that the boolean this receives
/// is the one [`wait_for_an_end`] recorded. `docs/found/Q819.md` carries that
/// gap with the reason it is not closed here.
fn end_of_stop(restart: bool) -> RegionEnd {
    if restart {
        RegionEnd::Restart
    } else {
        RegionEnd::ShutDown
    }
}

/// The shutdown: the workers' abort cascade, the deregistration,
/// the three servers' joins, the chat route's close and the final
/// backup, reported through `finish_region`.
///
/// The answer is why the region ended, Q819: `RegionEnd::Restart` when the
/// stage above took a restart request and `RegionEnd::ShutDown` otherwise. An
/// error outranks both — a stop that did not complete is not a region that
/// ended cleanly, and starting again over one is how one leak becomes two.
#[allow(clippy::too_many_arguments)]
#[allow(clippy::needless_borrow)]
async fn stage_shutdown(
    config: &RegionConfig,
    meters: &Arc<RegionMeters>,
    grid: GridClient,
    mut simulation: &mut SimulationState,
    object_backup: &mut Option<LiveBackup>,
    map_upload: &mut Option<tokio::task::JoinHandle<()>>,
    child_drive: &mut Option<tokio::task::JoinHandle<()>>,
    take_drive: &mut Option<tokio::task::JoinHandle<()>>,
    buy_drive: &mut Option<tokio::task::JoinHandle<()>>,
    set_home_drive: &mut Option<tokio::task::JoinHandle<()>>,
    appearance_save: &mut Option<tokio::task::JoinHandle<()>>,
    item_delete: &mut Option<tokio::task::JoinHandle<()>>,
    attachment_save: &mut Option<ferroan_region::attachment_save::SaveWorker>,
    terrain_save: &mut Option<tokio::task::JoinHandle<()>>,
    terrain_decode: &mut Option<tokio::task::JoinHandle<()>>,
    notecard_store: &mut Option<tokio::task::JoinHandle<()>>,
    cross_drive: &mut Option<tokio::task::JoinHandle<()>>,
    rez_drive: &mut Option<tokio::task::JoinHandle<()>>,
    script_rez_drive: &mut Option<tokio::task::JoinHandle<()>>,
    rez_new_script_drive: &mut Option<tokio::task::JoinHandle<()>>,
    region_write_drive: &mut Option<tokio::task::JoinHandle<()>>,
    environment_store_drive: &mut Option<tokio::task::JoinHandle<()>>,
    estate_fanout_drive: &mut Option<tokio::task::JoinHandle<()>>,
    estate_write_drive: &mut Option<ferroan_region::estate_write::EstateWriter>,
    remote_load_drive: &mut Option<tokio::task::JoinHandle<()>>,
    notecard_drive: &mut Option<tokio::task::JoinHandle<()>>,
    transfer_drive: &mut Option<tokio::task::JoinHandle<()>>,
    account_drive: &mut Option<tokio::task::JoinHandle<()>>,
    inventory_ops_drive: &mut Option<tokio::task::JoinHandle<()>>,
    owner_name_drive: &mut Option<tokio::task::JoinHandle<()>>,
    landmark_drive: &mut Option<tokio::task::JoinHandle<()>>,
    group_powers_drive: &mut Option<tokio::task::JoinHandle<()>>,
    start_chat: &mut Option<Arc<Mutex<ferroan_region::region_scripts::StartChat>>>,
    instant_message: &mut Option<ferroan_region::instant_message_door::ScriptInstantMessage>,
    script_outbound: &mut Option<ferroan_region::script_outbound::ScriptOutboundDoors>,
    grid_send: &mut Option<Arc<ferroan_region::grid_send::GridSendRoute>>,
    mut http: &mut tokio::task::JoinHandle<std::io::Result<()>>,
    stop_http: oneshot::Sender<()>,
    metrics_task: &mut Option<tokio::task::JoinHandle<std::io::Result<()>>>,
    stop_metrics: Option<oneshot::Sender<()>>,
    remote_admin_task: &mut Option<tokio::task::JoinHandle<std::io::Result<()>>>,
    stop_remote_admin: Option<oneshot::Sender<()>>,
    outcome: Result<(), RunError>,
    terrain_hold: Option<Arc<TerrainFrame>>,
    restart: bool,
) -> Result<RegionEnd, RunError> {
    // The map upload worker goes with it (Q675): a tile in flight is abandoned
    // the way the pin's timer thread dies with the process, and the refresh
    // timer that armed it stops with the task.
    if let Some(task) = map_upload.as_mut() {
        task.abort();
        let _ = task.await;
    }
    if let Some(task) = child_drive.as_mut() {
        task.abort();
        let _ = task.await;
        // Spawned admissions outlive the drive task. Abort them so a guard
        // that logout already won stages its close, then take every close.
        simulation.abort_every_admission().await;
        ferroan_region::child_drive::close_staged_after_stop(&simulation).await;
    }
    // The copy worker goes with it: a copy in flight is abandoned the way the
    // pin's worker thread dies with the process. The buy worker too, and the
    // rez worker.
    if let Some(task) = take_drive.as_mut() {
        task.abort();
        let _ = task.await;
    }
    if let Some(task) = buy_drive.as_mut() {
        task.abort();
        let _ = task.await;
    }
    // The set-home worker too (Q658b), and for the same reason: a home write in
    // flight is abandoned and the viewer whose request was in flight is told
    // nothing, as the pin's own crash leaves it.
    if let Some(task) = set_home_drive.as_mut() {
        task.abort();
        let _ = task.await;
    }
    // The appearance save worker goes with it: a row write in flight is
    // abandoned the same way. The terrain store worker too, and the pin has
    // no shutdown terrain save at all — the tick is the only writer, so a
    // region that stops between ticks loses the change there as well.
    if let Some(task) = appearance_save.as_mut() {
        task.abort();
        let _ = task.await;
    }
    // The inventory delete worker goes with it (Q571d), and a delete in
    // flight is abandoned the same way.
    if let Some(task) = item_delete.as_mut() {
        task.abort();
        let _ = task.await;
    }
    // The attachment save worker is the one worker here that is waited for
    // rather than aborted first (Q571h): a detach that handed its save over
    // before the stop gets to write it, under the same five seconds the three
    // servers below are given, and reported through `region.attachment-save-drain`
    // when it runs past. The pin has no shutdown save at all — `Scene.Close()`
    // never derezes attachments — so a save the drain does not reach is lost the
    // way the pin loses it, with the item still pointing at the asset it had
    // before the detach.
    if let Some(worker) = attachment_save.as_mut() {
        worker.stop().await;
    }
    if let Some(task) = terrain_save.as_mut() {
        task.abort();
        let _ = task.await;
    }
    // The terrain decode worker goes with it (Q738), and a file it had not
    // answered yet is dropped the same way: the frame never hears, the old
    // ground stays, and the viewer's "Loading...." alert (1742) is the last
    // thing they were told — which is what the pin's own process death does
    // mid-load.
    if let Some(task) = terrain_decode.as_mut() {
        task.abort();
        let _ = task.await;
    }
    // The notecard asset store worker goes with it, and the queued assets'
    // items stay landed pointing at assets the service never took — the
    // pin's ignored store failure's own outcome.
    if let Some(task) = notecard_store.as_mut() {
        task.abort();
        let _ = task.await;
    }
    // A crossing still being posted dies here with its worker: the task is
    // cancelled before it answers, so the frame never hears and the object
    // stays, as the pin's crossing thread dies with the process.
    if let Some(task) = cross_drive.as_mut() {
        task.abort();
        let _ = task.await;
    }
    if let Some(task) = rez_drive.as_mut() {
        task.abort();
        let _ = task.await;
    }
    // A script rez in flight dies here with its worker: the object asset read
    // is abandoned and the caller's answer channel drops, as the pin's own rez
    // thread does with the process.
    if let Some(task) = script_rez_drive.as_mut() {
        task.abort();
        let _ = task.await;
    }
    // The viewer's new script goes with it too (Q897): the asset read is
    // abandoned and the frame's answer channel drops, so a job in flight leaves
    // its row in the object's Contents and no session started.
    if let Some(task) = rez_new_script_drive.as_mut() {
        task.abort();
        let _ = task.await;
    }
    // The region-info write worker goes with it: a write in flight — model,
    // row or fan-out — is abandoned the way the appearance save worker's row
    // write is, and the queued jobs' answer channels drop.
    if let Some(task) = region_write_drive.as_mut() {
        task.abort();
        let _ = task.await;
    }
    // The environment worker goes with it (Q462): a store in flight — the row
    // or the walk — is abandoned the way the write worker's is, and the queued
    // jobs' answer channels drop. The module keeps whatever the setters wrote;
    // the row behind it is the store's to write and this is the one window,
    // which the pin has no, in which the two can disagree.
    if let Some(task) = environment_store_drive.as_mut() {
        task.abort();
        let _ = task.await;
    }
    // The estate fan-out worker goes with it (Q719): a walk in flight — an
    // estate's read or write — is abandoned the way the environment worker's
    // is, and the queued jobs' pending verdicts drop, which the frame's arms
    // answer with nothing. The pin has no shutdown walk either: its delta
    // worker dies with the process mid-batch, and the estates the flush had
    // not reached stay as they were.
    if let Some(task) = estate_fanout_drive.as_mut() {
        task.abort();
        let _ = task.await;
    }
    // The remote-load worker goes with it: a start in flight is abandoned
    // the way the rez worker's is, and the copied item stays.
    if let Some(task) = remote_load_drive.as_mut() {
        task.abort();
        let _ = task.await;
    }
    // The notecard fetch worker goes with it (Q375): a fetch in flight is
    // abandoned the way the buy worker's is, and the reads it owed are left
    // without their events as the pin leaves them.
    if let Some(task) = notecard_drive.as_mut() {
        task.abort();
        let _ = task.await;
    }
    // The transfer worker goes with it (Q939): a read in flight is abandoned
    // the same way, and the answers it owed are left without their packets.
    if let Some(task) = transfer_drive.as_mut() {
        task.abort();
        let _ = task.await;
    }
    // The account lookup worker goes with it (Q484b), as the notecard one does.
    if let Some(task) = account_drive.as_mut() {
        task.abort();
        let _ = task.await;
    }
    // The inventory operations worker goes with it (Q854), as the account one
    // does. It is not the only worker that holds something across a wait: this
    // task owns the frame while it waits for the next job and the frame owns the
    // sender the queue comes from, so a start that left it running kept both for
    // the life of the runtime, and `main.rs` shares one runtime across the
    // starts `region_restart::run_starts` loops over. Each restart therefore
    // retained the generation before it.
    if let Some(task) = inventory_ops_drive.as_mut() {
        task.abort();
        let _ = task.await;
    }
    // The owner-name worker goes with it (Q368), as the account one does.
    if let Some(task) = owner_name_drive.as_mut() {
        task.abort();
        let _ = task.await;
    }
    if let Some(task) = landmark_drive.as_mut() {
        task.abort();
        let _ = task.await;
    }
    // The group-powers worker goes with it (Q876), as the fetch one does: a
    // revalidation in flight is abandoned, its answer never lands, and the
    // frame's copy keeps answering the age it reached.
    if let Some(task) = group_powers_drive.as_mut() {
        task.abort();
        let _ = task.await;
    }
    // PresenceDetector.RemoveRegion. A failure is logged and shutdown continues.
    notify_region_presence(&PresenceClient::new(&config.presence_server_uri), config.id).await;
    meters.set_registered(false);
    let deregistered = grid.deregister(config.id).await;
    if let Some(stop) = stop_metrics {
        let _ = stop.send(());
    }
    if let Some(task) = metrics_task.as_mut()
        && !task.is_finished()
        && tokio::time::timeout(Duration::from_secs(5), &mut *task)
            .await
            .is_err()
    {
        task.abort();
        let _ = task.await;
    }
    if let Some(stop) = stop_remote_admin {
        let _ = stop.send(());
    }
    if let Some(task) = remote_admin_task.as_mut()
        && !task.is_finished()
        && tokio::time::timeout(Duration::from_secs(5), &mut *task)
            .await
            .is_err()
    {
        task.abort();
        let _ = task.await;
    }
    let _ = stop_http.send(());
    if !http.is_finished()
        && tokio::time::timeout(Duration::from_secs(5), &mut http)
            .await
            .is_err()
    {
        http.abort();
        let _ = http.await;
    }
    if let Err(error) = &deregistered {
        tracing::error!("ferroan-region: deregistration failed: {error}");
    } else {
        tracing::info!("ferroan-region: deregistered");
    }
    // No viewer is left to hear the started items' later says, nor a rezzed
    // object's `on_rez` says (Q450b). The route is joined here, after the
    // rez worker's abort above: no sink is built against a closed route.
    if let Some(chat) = start_chat.take() {
        chat.lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .close();
    }
    // Q847: the instant-message route's delivery thread joins at the same
    // point, after the same aborts. The door stays on the frame: the thread's
    // receiver dies with the thread, so a scene call still in flight finds its
    // queue disconnected and drops its message instead of blocking the frame
    // over a shutdown already under way.
    if let Some(mut route) = instant_message.take() {
        route.close();
    }
    // Q944: the outbound grid send's queue closes at the same point and is not
    // joined. The frame never waits for the network, and a post already on the
    // wire runs to its own ten-second deadline or not at all; what closing
    // guarantees is that no message queued after here is sent, and that the
    // worker ends once the queue drains. The frame's off-region door stays, so a
    // give still in flight finds the queue closed, hears `WorkerGone`, and the
    // frame runs the pin's null-module case on it (`InventoryTransferModule.cs`
    // 263) rather than blocking over a shutdown already under way.
    if let Some(route) = grid_send.take() {
        route.close();
    }
    // Q843: the two outbound script doors end at the same point. Both come off
    // the frame first, so no scene call still in flight can start a request
    // against a door on its way out, and then the stop flag goes up so every
    // transport answer after it is the pin's failure shape without a socket. A
    // request already on the wire runs to the configured `RequestsTimeOut` and
    // no further, which is what keeps the worker's join — when the last handle
    // goes, with the frame — a wait rather than a hang.
    if let Some(mut doors) = script_outbound.take() {
        doors.close().await;
    }
    // The owned seat, as `stage_register`'s abort cascade takes it.
    let mut seat = object_backup.take().map(BackupSink::Owned);
    let saved = finish_object_backup(terrain_hold, &mut seat, &mut simulation, None).await;
    // The estate drain (Q723), after the final backup and before the region
    // answers. Every row the region admitted is already in the queue: the two
    // flag doors and the access-delta flush admit only as frame requests sent by
    // the circuit dispatch — which `stage_circuits` drained or aborted before
    // this stage — or by the HTTP server serving the cap router and the
    // remote-admin server, both stopped above. The drain signals that admissions
    // are over; the task serves the queue and leaves on its emptiness, and the
    // drain joins it under its bound. It does not wait for the frame's sender:
    // the process still holds `Arc<TerrainFrame>` clones past this point — the
    // cap set's, the remote-admin mounts' — so the sender drops only when the run
    // ends, after the drain has answered. A crossing aborts the writer with the
    // rows still queued and reports `estate.stop-bound`.
    //
    // The outcome is not changed by a crossing. The pin's own
    // `StoreEstateSettings` throws into its handler and the viewer sees the
    // failure while `Scene.Close()` runs to its last step regardless, so a lost
    // estate row is a lost row and not a failed close; the readout is the counter
    // and the writer's own warn inside `drain`, which is where an operator finds
    // it.
    if let Some(mut writer) = estate_write_drive.take()
        && !writer
            .drain(ferroan_region::estate_write::ESTATE_DRAIN_BOUND)
            .await
    {
        tracing::error!(
            "ferroan-region: the estate writes the frame admitted were not all stored; \
             the live estate keeps their changes and the store does not"
        );
    }
    finish_region(outcome, deregistered, saved)?;
    // Q819: the stop ran to its end and the error path above did not fire, so
    // the binary may start the region again. What this stop leaves is
    // enumerated in `ferroan_region::region_restart`'s module doc, and the
    // loop's leak test counts it over twenty starts.
    Ok(end_of_stop(restart))
}

#[cfg(test)]
mod tests {
    use super::{
        EmailStartup, RegionConfig, end_of_stop, stage_caps, stage_environment, start_email,
        wait_for_an_end, warn_url_module_off,
    };
    use ferroan_llsd::{Llsd, from_xml};
    use ferroan_region::email::SendRequest;
    use ferroan_region::region_restart::RegionEnd;
    use ferroan_region::simulator_features::SIMULATOR_FEATURES_CAP;
    use ferroan_scene::features::{SimulatorFeatures, SimulatorFeaturesConfig};
    use sha2::{Digest, Sha256};
    use std::collections::BTreeSet;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;
    use tokio::sync::watch;
    use uuid::Uuid;

    /// A shutdown task that has run to completion, so its arm of the nested
    /// select is ready when the select is entered and the pick below is the
    /// bias and not an unready arm.
    async fn finished_shutdown() -> tokio::task::JoinHandle<std::io::Result<()>> {
        let handle = tokio::spawn(async { Ok::<(), std::io::Error>(()) });
        finished(&handle).await;
        handle
    }

    /// A process-end request that never arrives (Q692), so the arm it feeds is
    /// not ready when the select is entered and the tests below keep witnessing
    /// Q819's pair alone.
    ///
    /// The sender comes back and every caller has to hold it. A channel whose
    /// sender is gone is **closed**, and a `watch` receiver on a closed channel
    /// answers `changed()` at once rather than parking, so dropping the sender
    /// here would make the end arm ready on the first poll and every round below
    /// would take it: the signal's rounds would still pass on the bias, and the
    /// "no signal standing" round at the end of Q819's test would read a restart
    /// as an end and fail. The pair is the honest idle state — armed, and with
    /// nothing asked of it — which is also what `serve` holds while it waits.
    fn idle_end() -> (watch::Sender<bool>, watch::Receiver<bool>) {
        watch::channel(false)
    }

    /// Yield until `handle`'s task has completed, and say so if it has not.
    ///
    /// A bounded loop and not a fixed number of yields, because the number a
    /// current-thread runtime needs is a scheduler detail and not a property of
    /// this test.
    async fn finished(handle: &tokio::task::JoinHandle<std::io::Result<()>>) {
        for _ in 0..1000 {
            if handle.is_finished() {
                return;
            }
            tokio::task::yield_now().await;
        }
        panic!(
            "the shutdown task never ran, so the arm below would not be ready \
             and the test would not be witnessing the bias"
        );
    }

    /// Q819: an operator's Ctrl-C that stands with a restart request ends the
    /// region and does not start it again.
    ///
    /// Both waits are armed before the select is entered, so the two arms are
    /// ready together and the pick is the thing under test. `biased` makes it
    /// the signal's every round; without it `tokio::select!` picks among ready
    /// branches at random and this passes about half the runs. The rounds are
    /// what turns a coin flip into a witness: over `ROUNDS` of them, the
    /// restart arm winning once is `1/2^ROUNDS` under the bias and close to
    /// certain without it.
    ///
    /// Every round also requires the read end to be gone when the wait returns,
    /// whichever arm fired. That is the structural half of the restart door's
    /// close: `wait_for_an_end` takes the receiver by value, so a request
    /// arriving after the wait finds no receiver to send into and
    /// `region_restart::request` answers `false` on its own, and not through a
    /// call `stage_circuits` has to remember to make.
    #[tokio::test]
    async fn a_signal_that_stands_with_a_restart_request_wins_it() {
        const ROUNDS: usize = 64;
        for round in 0..ROUNDS {
            let (sender, restart) = watch::channel(false);
            let mut shutdown = finished_shutdown().await;
            // The request stands: the watch is already changed when the select
            // is entered, so `restart.changed()` is ready without a poll.
            sender.send_modify(|asked| *asked = true);

            let (_end_sender, end) = idle_end();
            let (outcome, requested) = wait_for_an_end(&mut shutdown, end, restart).await;
            assert!(
                outcome.is_some(),
                "round {round} took the restart arm while a shutdown signal \
                 stood, so the nested select is no longer biased"
            );
            assert!(
                !requested,
                "round {round} recorded a restart the biased select should not \
                 have polled"
            );
            // The wait owns the read end and takes it out with it, so a request
            // arriving after this point finds no receiver to send into and
            // `region_restart::request` answers `false` on its own. Borrowing the
            // receiver instead would leave the channel live through the whole of
            // the stop, and a request arriving there would be answered `true` by a
            // start that has already answered. The close is this drop; the
            // `disarm` at the call site beside it closes the readout.
            assert_eq!(
                sender.receiver_count(),
                0,
                "round {round} left the read end alive after the wait returned"
            );
        }

        // The other direction, so the rounds above are not witnessed by an arm
        // that never fires: a request with no signal standing is a restart.
        let (sender, restart) = watch::channel(false);
        let mut shutdown = tokio::spawn(async {
            std::future::pending::<()>().await;
            Ok::<(), std::io::Error>(())
        });
        sender.send_modify(|asked| *asked = true);
        let (_end_sender, end) = idle_end();
        let (outcome, requested) = wait_for_an_end(&mut shutdown, end, restart).await;
        assert!(
            outcome.is_none(),
            "a request with no signal standing ended the region instead of \
             asking for a restart: {outcome:?}"
        );
        assert!(
            requested,
            "a request with no signal standing was not recorded as one"
        );
        // The arm that fired took the read end with it, as the rounds above
        // require of the arm that did not.
        assert_eq!(
            sender.receiver_count(),
            0,
            "the restart arm left the read end alive after the wait returned"
        );
    }

    /// Q692: a process-end request that stands with a restart request ends the
    /// process and does not start the region again.
    ///
    /// That is the row's own rule — a pending shutdown ends with the process —
    /// and it is why [`wait_for_an_end`] puts the end arm **between** the signal
    /// and the restart in its bias. The rounds and the read-end check are Q819's
    /// test's: over `ROUNDS` of them the restart arm winning once is
    /// `1/2^ROUNDS` under the bias and close to certain without it, and the
    /// receiver count is the structural half, because `wait_for_an_end` takes
    /// both receivers by value and drops them whichever arm fired.
    ///
    /// The answer is `(None, false)`, the pair a signal gives and not the one a
    /// restart gives: [`end_of_stop`] maps a `false` to `RegionEnd::ShutDown`,
    /// which is what the binary's loop leaves on. The pin reaches the same place
    /// by a different road — `shutdownTimer_Elapsed`'s `m_application.Shutdown()`
    /// (627–630) ends the process outright — and the difference is that here the
    /// region runs its stop first, which is what Q819's restart arm does too.
    #[tokio::test]
    async fn a_process_end_request_stands_with_a_restart_request_and_wins_it() {
        const ROUNDS: usize = 64;
        // One pending signal task for every round: `wait_for_an_end` takes it by
        // mutable reference, so the same handle serves all of them and no round
        // leaks one.
        let mut shutdown = tokio::spawn(async {
            std::future::pending::<()>().await;
            Ok::<(), std::io::Error>(())
        });
        for round in 0..ROUNDS {
            let (end_sender, end) = watch::channel(false);
            let (restart_sender, restart) = watch::channel(false);
            // Both requests stand when the select is entered, so both arms are
            // ready without a poll and the pick is the bias and not an unready
            // arm.
            end_sender.send_modify(|asked| *asked = true);
            restart_sender.send_modify(|asked| *asked = true);

            let (outcome, requested) = wait_for_an_end(&mut shutdown, end, restart).await;
            assert!(
                outcome.is_none(),
                "round {round} took the signal's arm while a process-end request \
                 stood, so the nested select is no longer biased"
            );
            assert!(
                !requested,
                "round {round} recorded a restart while a process-end request \
                 stood, so the end arm no longer outranks it"
            );
            assert_eq!(
                restart_sender.receiver_count(),
                0,
                "round {round} left the restart read end alive after the wait \
                 returned, so a request arriving there would be answered by a \
                 start that has already answered"
            );
        }

        // The other direction, so the rounds above are not witnessed by an arm
        // that never fires: an end request with nothing standing beside it is
        // the process ending, and the answer is the one the binary leaves on.
        let (end_sender, end) = watch::channel(false);
        let (restart_sender, restart) = watch::channel(false);
        end_sender.send_modify(|asked| *asked = true);
        let (outcome, requested) = wait_for_an_end(&mut shutdown, end, restart).await;
        assert!(
            outcome.is_none(),
            "a process-end request with nothing standing beside it ended the \
             region with a failure: {outcome:?}"
        );
        assert!(
            !requested,
            "a process-end request was recorded as a restart"
        );
        assert_eq!(
            end_of_stop(requested),
            RegionEnd::ShutDown,
            "the binary's loop would start the region again over a process-end \
             request"
        );
        assert_eq!(
            restart_sender.receiver_count(),
            0,
            "the end arm left the restart read end alive after the wait returned"
        );
        shutdown.abort();
    }

    /// Q819: the two answers a start that ran its stop to its end gives, driven
    /// through the function that stop calls to compose it.
    ///
    /// `end_of_stop` is `stage_shutdown`'s last statement, and driving it here is
    /// the whole of what a test can drive: `stage_shutdown` takes thirty
    /// arguments and `serve` binds the region's listeners, so neither is reachable
    /// from this crate's tests and the mapping would otherwise be witnessed by
    /// compilation alone. The mutation this reddens is the mapping's own —
    /// answering `ShutDown` for both — and the consequence is the binary looping
    /// never, which is the behaviour the row is about.
    ///
    /// The link into it is not witnessed, and the reason is recorded rather than
    /// left to the reader: the boolean this receives is the one `wait_for_an_end`
    /// recorded and `stage_circuits` returned as its third element, and no test
    /// drives either function's caller. `docs/found/Q819.md` carries the gap.
    #[test]
    fn a_complete_stop_answers_the_way_the_binary_acts_on() {
        assert_eq!(
            end_of_stop(true),
            RegionEnd::Restart,
            "a start that took a restart request answered as if none had been, \
             so the binary leaves and the region never starts again"
        );
        assert_eq!(
            end_of_stop(false),
            RegionEnd::ShutDown,
            "a start that took no request answered as if one had, so the binary \
             runs the region a second time over a stop nobody asked to repeat"
        );
    }

    /// Q923: the registry `stage_caps` builds serves the older-materials cap, and
    /// serves it through the chain this module composes.
    ///
    /// `crates/ferroan-region/tests/materials_cap.rs` stands its own registry over
    /// `MaterialsCaps::service()` alone, so that test stays green when this module
    /// stops composing the materials service — and the granted `RenderMaterials`
    /// URL a viewer is handed would then answer nothing, because no route holds
    /// the path and the registry's fallback takes it. This walks the stage's own
    /// registry instead: the grant set is the one `RegionConfig::from_configs`
    /// built for a stock region, an agent is registered against it, the seed
    /// answers the name with the URL the registry allocated, and a GET goes out
    /// over a socket to that URL. The mutation it reddens is the deletion of
    /// `materials_caps.service()` from the `viewer_bakes::compose` nesting.
    ///
    /// What it witnesses is the path and not the fill. The stage is handed no
    /// frame here, so there are no stored objects and the store stays empty; the
    /// answer is then the empty document the pin answers for a region with no
    /// legacy materials — the `empty-get` row of `fixtures/materials-cap/cases.json`,
    /// and the one reply on which the pin's `DeflateStream` and flate2's
    /// `Compression::best` agree byte for byte. The test below is the one that
    /// fills the store, and it is the one that would stay green if this stage
    /// stopped running the fill over the loaded objects.
    #[tokio::test]
    async fn the_cap_stage_registry_serves_the_older_materials_cap() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a loopback port");
        let port = listener.local_addr().expect("the bound port").port();
        let mut config = smtp_region_config("");
        // The fixture ini names port 9000, which another lane on this host may be
        // holding. `CapsRegistry::with_grants` builds every granted URL from
        // `server_uri` and no other line of this stage reads it, so the bound port
        // goes there and the ini keeps its shipped shape.
        config.server_uri = format!("http://127.0.0.1:{port}");
        let (
            _fetch,
            caps,
            _jobs,
            _inbox,
            _gate,
            _estate_context,
            _estate,
            _media,
            _xp,
            _env,
            _features,
        ) = stage_caps(&config, &None)
            .await
            .expect("the cap stage builds over a stock region");
        let registry = caps.clone();
        caps.register_agent("/CAPS/q923stage0000/", Uuid::nil())
            .expect("the agent registers");
        let served = tokio::spawn(async move {
            axum::serve(listener, registry.router())
                .await
                .expect("the cap listener serves");
        });

        let origin = format!("http://127.0.0.1:{port}");
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .expect("a client");
        let seed = http
            .post(format!("{origin}/CAPS/q923stage0000/"))
            .header(axum::http::header::CONTENT_TYPE, "application/llsd+xml")
            .body(format!(
                "<llsd><array><string>{}</string></array></llsd>",
                ferroan_region::materials::RENDER_MATERIALS_CAP
            ))
            .send()
            .await
            .expect("the seed");
        assert_eq!(seed.status(), axum::http::StatusCode::OK);
        let seed_body = seed.bytes().await.expect("the seed body");
        let granted = ferroan_llsd::from_xml(&seed_body).expect("the seed is LLSD");
        let url = granted
            .get(ferroan_region::materials::RENDER_MATERIALS_CAP)
            .to_osd_string();
        assert!(
            url.starts_with(&format!("{origin}/")),
            "the granted URL {url:?} is not on this region's listener"
        );

        let answer = http.get(&url).send().await.expect("the get");
        assert_eq!(answer.status(), axum::http::StatusCode::OK);
        let body = answer.bytes().await.expect("the get body");
        assert_eq!(
            body.as_ref(),
            ferroan_scene::materials::EMPTY_MATERIALS_RESPONSE,
            "the stage's own registry answered something other than the empty \
             document, so the chain it composes is not the one the door test \
             stands up"
        );
        served.abort();
    }

    /// Q923 FIX 1: the stage fills the store the capability serves from the
    /// objects the frame loaded, and both handlers then answer it through the seed
    /// URL a viewer is given.
    ///
    /// `AddRegion` (99 at Pin10 `7dbaf74dd6`) hangs `EventManager_OnObjectAddedToScene`
    /// on the scene and 212-219 walks every part of every group it admits, so a
    /// region that restores its objects holds the materials those objects
    /// reference before the first viewer arrives. This drives the whole path over
    /// a socket: one stored part whose default face names one asset, that asset
    /// served by a mock asset service, `stage_caps` run over the frame holding the
    /// part, and then a GET and a POST for the id through the URL the seed
    /// answers. Before the fill was connected both answered the empty document
    /// with a 200, and the viewer lost the face's normal and specular maps.
    ///
    /// The material and the expectation are both the recording's: the `plain`
    /// face's own `osmaterial` bytes as the asset the service serves, and the
    /// `held-get-one` row's own inflated digest and length as what a store holding
    /// that one material answers. Nothing here works out the answer from the input.
    #[tokio::test]
    async fn the_cap_stage_serves_the_materials_the_loaded_objects_reference() {
        use sha2::Digest as _;

        let recording: serde_json::Value =
            serde_json::from_str(include_str!("../../../fixtures/materials-cap/cases.json"))
                .expect("the recording parses");
        let plain = recording["materials"]
            .as_array()
            .expect("the materials group")
            .iter()
            .find(|row| row["name"] == serde_json::json!("plain"))
            .cloned()
            .expect("the recording holds a plain face");
        let asset_id = Uuid::parse_str(plain["id"].as_str().expect("the recorded id"))
            .unwrap_or_else(|error| panic!("the recorded id is not a uuid: {error}"));
        let asset = base64::engine::Engine::decode(
            &base64::engine::general_purpose::STANDARD,
            plain["asset"].as_str().expect("the recorded asset"),
        )
        .expect("the recorded asset is base64");
        assert_eq!(
            format!("{:x}", sha2::Sha256::digest(&asset)),
            plain["asset_sha256"].as_str().expect("the digest"),
            "the fixture moved, so the asset this test serves is not the one it recorded"
        );

        // The part's texture entry, as a restored one arrives: the default face
        // carrying the material id, encoded and decoded the way the object reader
        // does it. The round trip is asserted rather than assumed, so a failure
        // here names the entry and not the cap.
        let mut entry = ferroan_types::TextureEntry::new(ferroan_types::WHITE_TEXTURE);
        entry.apply_default(&ferroan_types::TextureFaceSet {
            material_id: Some(asset_id),
            ..Default::default()
        });
        let texture = entry.to_bytes();
        let reread = ferroan_types::TextureEntry::from_bytes(&texture)
            .expect("the entry the test wrote decodes");
        assert_eq!(
            reread.default_view().map(|view| view.material_id),
            Some(asset_id),
            "the texture entry does not carry the material id back, so the walk \
             below has nothing to name"
        );

        let mut part = ferroan_scene::blank_part();
        part.shape.texture = texture;
        let groups = vec![ferroan_scene::ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part],
        }];
        let frame = ferroan_scene::TerrainFrame::with_objects(None, Arc::new(groups), None)
            .expect("the frame admits the restored group");
        assert_eq!(
            frame.stored_groups().len(),
            1,
            "the frame did not keep the group, so the stage has nothing to walk"
        );

        let assets = mock_asset_service(vec![(asset_id, asset)]).await;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a loopback port");
        let port = listener.local_addr().expect("the bound port").port();
        let mut config =
            smtp_region_config(&format!("\n[AssetService]\nAssetServerURI={assets}\n"));
        config.server_uri = format!("http://127.0.0.1:{port}");
        assert!(
            !config.asset_server_uri.is_empty(),
            "the ini did not carry the asset service, so the stage fills nothing"
        );

        let (
            _fetch,
            caps,
            _jobs,
            _inbox,
            _gate,
            _estate_context,
            _estate,
            _media,
            _xp,
            _env,
            _features,
        ) = stage_caps(&config, &Some(Arc::new(frame)))
            .await
            .expect("the cap stage builds over a region with stored objects");

        caps.register_agent("/CAPS/q923fill0000/", Uuid::nil())
            .expect("the agent registers");
        let served = tokio::spawn(async move {
            axum::serve(listener, caps.router())
                .await
                .expect("the cap listener serves");
        });

        let origin = format!("http://127.0.0.1:{port}");
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .expect("a client");
        let seed = http
            .post(format!("{origin}/CAPS/q923fill0000/"))
            .header(axum::http::header::CONTENT_TYPE, "application/llsd+xml")
            .body(format!(
                "<llsd><array><string>{}</string></array></llsd>",
                ferroan_region::materials::RENDER_MATERIALS_CAP
            ))
            .send()
            .await
            .expect("the seed");
        assert_eq!(seed.status(), axum::http::StatusCode::OK);
        let seed_body = seed.bytes().await.expect("the seed body");
        let granted = ferroan_llsd::from_xml(&seed_body).expect("the seed is LLSD");
        let url = granted
            .get(ferroan_region::materials::RENDER_MATERIALS_CAP)
            .to_osd_string();

        // 750-782: the whole store, which is the one material the part named.
        let answer = http.get(&url).send().await.expect("the get");
        assert_eq!(answer.status(), axum::http::StatusCode::OK);
        let body = answer.bytes().await.expect("the get body");
        assert_ne!(
            body.as_ref(),
            ferroan_scene::materials::EMPTY_MATERIALS_RESPONSE,
            "the GET still answers the empty document, so the loaded object's \
             material never reached the store the capability serves"
        );
        assert_answers_like(&recording, "held-get-one", &body);

        // 473-551: the subset the request names, in the request's own order. The
        // id is spelled as a binary element here and as a uuid element in
        // `crates/ferroan-region/tests/materials_cap.rs`'s `post-uuid-id` row, and
        // the pin answers the two with one document.
        let array = ferroan_llsd::Llsd::Array(vec![ferroan_llsd::Llsd::Binary(
            asset_id.as_bytes().to_vec(),
        )]);
        let zipped = ferroan_scene::materials::z_compress_osd(&array).expect("the stream");
        let mut map = ferroan_llsd::Map::new();
        map.insert("Zipped".to_owned(), ferroan_llsd::Llsd::Binary(zipped));
        let posted = http
            .post(&url)
            .header(axum::http::header::CONTENT_TYPE, "application/llsd+xml")
            .body(ferroan_llsd::to_xml(&ferroan_llsd::Llsd::Map(map)))
            .send()
            .await
            .expect("the post");
        assert_eq!(posted.status(), axum::http::StatusCode::OK);
        let posted_body = posted.bytes().await.expect("the post body");
        assert_answers_like(&recording, "held-get-one", &posted_body);
        served.abort();
    }

    /// Q923 FIX 2's gate, witnessed at the site the finding named.
    ///
    /// The finding is that `stage_caps` would not enter the fill without an asset
    /// client, so a region started with no `asset_server_uri` adopted nothing and
    /// both verbs answered the empty document over a part that carried its material
    /// in its own `OpenSim`/`Materials` attribute. The repair is at the gate and
    /// the pin's order is what justifies it — `GetStoredMaterialsInPart` runs
    /// `GetLegacyStoredMaterialsInPart` at 348, which stores the embedded value at
    /// 322, twenty lines before the asset get at 392 — but a gate is a decision
    /// about whether a callee runs at all, and the test that witnesses the callee
    /// (`the_startup_fill_adopts_with_no_asset_service_at_all`, in
    /// `crates/ferroan-region/src/materials.rs`) calls `fill_stored_objects`
    /// directly with `None` and so cannot see it. Re-adding `&&
    /// materials_assets.is_some()` to the gate left every test in the crate green;
    /// this test is the one that reddens.
    ///
    /// It drives the stage itself over a socket, as the two tests above do: a
    /// stored part whose attribute carries the recording's `one-plain-element` row
    /// and whose texture names a **different** id, the module on, no
    /// `[AssetService]` section at all, and then a GET through the URL the seed
    /// grants. The attribute is the only route to the store, so a reply that is
    /// not the empty document and carries that one id can only have come through
    /// the gate. The expectation is the recording's own — one row, that id, and the
    /// material the pin decoded from those bytes — and nothing here works the
    /// answer out from the input.
    #[tokio::test]
    async fn the_cap_stage_adopts_the_embedded_material_with_no_asset_service() {
        use std::io::Read as _;

        let recording: serde_json::Value =
            serde_json::from_str(include_str!("../../../fixtures/materials-cap/cases.json"))
                .expect("the recording parses");
        let row = recording["legacy"]
            .as_array()
            .expect("the legacy group")
            .iter()
            .find(|entry| entry["name"] == serde_json::json!("one-plain-element"))
            .cloned()
            .expect("the recording carries a one-plain-element row");
        assert_eq!(
            row["count"].as_u64(),
            Some(1),
            "the recorded row does not adopt one material, so the reply this test \
             expects is not the one the pin answers"
        );
        let legacy_id = Uuid::parse_str(row["ids"][0].as_str().expect("the recorded id"))
            .expect("the recorded id is a uuid");
        let face = match ferroan_llsd::from_xml(
            row["materials"][0]
                .as_str()
                .expect("the recorded material")
                .as_bytes(),
        ) {
            Ok(ferroan_llsd::Llsd::Map(map)) => map,
            other => panic!("the recorded material is not an LLSD map: {other:?}"),
        };

        // 348 reads the attribute and 352-364 the faces, and the two name different
        // ids here: the texture's is the one a fetch would have had to reach, and
        // with no asset service nothing can reach it.
        let texture_id = Uuid::from_bytes([0x9a; 16]);
        let mut entry = ferroan_types::TextureEntry::new(ferroan_types::WHITE_TEXTURE);
        entry.apply_default(&ferroan_types::TextureFaceSet {
            material_id: Some(texture_id),
            ..Default::default()
        });
        let mut element = ferroan_llsd::Map::new();
        element.insert("ID".to_owned(), ferroan_llsd::Llsd::Uuid(legacy_id));
        element.insert("Material".to_owned(), ferroan_llsd::Llsd::Map(face.clone()));
        // Four levels, the array last: the namespace map, then the store map
        // `SetStore` writes (`DAMap.cs` 228-247), then that store's
        // `"Materials"`, then the array. `legacy_entries` reads the same four and
        // documents why; `dyn_attrs_from_llsd` is `pub(crate)` to
        // `ferroan-scene`, so this crate spells the shape out. A three-level form
        // was here until Q923's fix round.
        let mut inner = ferroan_llsd::Map::new();
        inner.insert(
            "Materials".to_owned(),
            ferroan_llsd::Llsd::Array(vec![ferroan_llsd::Llsd::Map(element)]),
        );
        let mut stores = ferroan_llsd::Map::new();
        stores.insert("Materials".to_owned(), ferroan_llsd::Llsd::Map(inner));
        let mut namespaces = ferroan_llsd::Map::new();
        namespaces.insert("OpenSim".to_owned(), ferroan_llsd::Llsd::Map(stores));
        let mut part = ferroan_scene::blank_part();
        part.shape.texture = entry.to_bytes();
        part.dyn_attrs = Some(ferroan_scene::DynAttrs { namespaces });
        let groups = vec![ferroan_scene::ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part],
        }];
        let frame = ferroan_scene::TerrainFrame::with_objects(None, Arc::new(groups), None)
            .expect("the frame admits the restored group");
        assert_eq!(
            frame.stored_groups().len(),
            1,
            "the frame did not keep the group, so a stage that walked it would have \
             had nothing to adopt and this test would pass either way"
        );

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a loopback port");
        let port = listener.local_addr().expect("the bound port").port();
        // No `[AssetService]` section: this is the review's reproduction, with only
        // that URI cleared and everything else the test above keeps.
        let mut config = smtp_region_config("");
        config.server_uri = format!("http://127.0.0.1:{port}");
        assert!(
            config.asset_server_uri.is_empty(),
            "the ini carried an asset service, so the stage would have had a client \
             and this test would not witness the gate"
        );
        assert!(
            ferroan_region::materials::enabled(&config.server)
                .expect("the switch reads as a boolean"),
            "the module is off, so the stage fills nothing whatever the gate says"
        );
        assert!(
            config
                .cap_grants
                .contains(ferroan_region::materials::RENDER_MATERIALS_CAP),
            "the module is on and the grant set still holds no cap, so the path this \
             test seeds is not the one a viewer is given"
        );

        let (
            _fetch,
            caps,
            _jobs,
            _inbox,
            _gate,
            _estate_context,
            _estate,
            _media,
            _xp,
            _env,
            _features,
        ) = stage_caps(&config, &Some(Arc::new(frame)))
            .await
            .expect("the cap stage builds over a region with no asset service");
        caps.register_agent("/CAPS/q923gate0000/", Uuid::nil())
            .expect("the agent registers");
        let served = tokio::spawn(async move {
            axum::serve(listener, caps.router())
                .await
                .expect("the cap listener serves");
        });

        let origin = format!("http://127.0.0.1:{port}");
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .expect("a client");
        let seed = http
            .post(format!("{origin}/CAPS/q923gate0000/"))
            .header(axum::http::header::CONTENT_TYPE, "application/llsd+xml")
            .body(format!(
                "<llsd><array><string>{}</string></array></llsd>",
                ferroan_region::materials::RENDER_MATERIALS_CAP
            ))
            .send()
            .await
            .expect("the seed");
        assert_eq!(seed.status(), axum::http::StatusCode::OK);
        let seed_body = seed.bytes().await.expect("the seed body");
        let granted = ferroan_llsd::from_xml(&seed_body).expect("the seed is LLSD");
        let url = granted
            .get(ferroan_region::materials::RENDER_MATERIALS_CAP)
            .to_osd_string();

        // 750-782 over a store holding the one material 322 put there.
        let answer = http.get(&url).send().await.expect("the get");
        assert_eq!(answer.status(), axum::http::StatusCode::OK);
        let body = answer.bytes().await.expect("the get body");
        assert_ne!(
            body.as_ref(),
            ferroan_scene::materials::EMPTY_MATERIALS_RESPONSE,
            "the GET answers the empty document, so the stage did not enter the fill \
             with no asset service: this is the review's reproduction, and the gate \
             at `materials_on && let Some(frame)` has an asset client back in it"
        );
        let document = ferroan_llsd::from_xml(&body).expect("the reply is LLSD XML");
        let mut plain = Vec::new();
        flate2::read::ZlibDecoder::new(document.get("Zipped").as_binary())
            .read_to_end(&mut plain)
            .expect("the stream is a zlib stream, which 808 opens it as");
        let (inflated, _) =
            ferroan_llsd::from_binary(&plain).expect("the inflated document is LLSD");
        let rows = inflated.as_array();
        assert_eq!(
            rows.len(),
            1,
            "the reply carries {} rows where the recorded row adopts one",
            rows.len()
        );
        assert_eq!(
            rows[0].get("ID").as_binary(),
            legacy_id.as_bytes(),
            "the row is not for the material the part's attribute names"
        );
        assert_eq!(
            rows[0].get("Material"),
            &ferroan_llsd::Llsd::Map(face),
            "the material the cap answers is not the one the recording decoded from \
             the pin's own bytes"
        );
        assert_ne!(
            rows[0].get("ID").as_binary(),
            texture_id.as_bytes(),
            "the row is for the texture's id, which no asset service was asked about"
        );
        served.abort();
    }

    /// The material the `index`th stored part of a test scene names (Q923's third
    /// finding).
    ///
    /// A derived id and not a generated one, so a test can name the id a bound cut
    /// at: the thousand and twenty fourth part of a scene of one thousand and
    /// twenty five names this one, and that is the cursor the start has to leave.
    fn stored_material_at(index: usize) -> Uuid {
        Uuid::from_u128(
            0x9231_0000_0000_0000_0000_0000_0000_0000
                + u128::try_from(index).expect("a test scene stays below u128::MAX"),
        )
    }

    /// `count` stored parts in one group, each naming its own material and each
    /// with its own uuid and local id (Q923's third finding).
    ///
    /// The ids are distinct and the parts are distinct because
    /// [`ferroan_scene::TerrainFrame::with_objects`] admits them into the scene and
    /// not only into the row the start walks: a shared local id would collapse the
    /// runtime layer to one part and the walk the read path makes over the scene
    /// would read a scene shorter than the one the start collected from.
    fn stored_parts_naming(count: usize) -> Vec<ferroan_scene::ObjectPart> {
        (0..count)
            .map(|index| {
                let mut entry = ferroan_types::TextureEntry::new(ferroan_types::WHITE_TEXTURE);
                entry.apply_default(&ferroan_types::TextureFaceSet {
                    material_id: Some(stored_material_at(index)),
                    ..Default::default()
                });
                let local_id = u32::try_from(index + 1).expect("a test scene stays below u32::MAX");
                let mut part = ferroan_scene::blank_part();
                part.shape.texture = entry.to_bytes();
                part.uuid = Uuid::from_u128(u128::from(local_id) + 0x5731_0000_0000_0000_0000);
                part.local_id = local_id;
                part
            })
            .collect()
    }

    /// The frame [`stored_parts_naming`] builds, as one stored group.
    fn frame_naming(count: usize) -> Arc<ferroan_scene::TerrainFrame> {
        let frame = ferroan_scene::TerrainFrame::with_objects(
            None,
            Arc::new(vec![ferroan_scene::ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: stored_parts_naming(count),
            }]),
            None,
        )
        .expect("the frame admits the stored group");
        assert_eq!(
            frame
                .stored_groups()
                .iter()
                .map(|group| group.parts.len())
                .sum::<usize>(),
            count,
            "the frame did not keep every part, so the stage walked a shorter scene \
             than this test built and the cursor would name another part"
        );
        Arc::new(frame)
    }

    /// Q923's third finding at the door that leaves the mark: a start whose stored
    /// objects name more materials than the collection bound holds leaves a cursor
    /// and not a remainder list.
    ///
    /// The review's reproduction is a region naming one thousand and twenty five
    /// references whose assets are absent, and the thousand and twenty fifth never
    /// appeared in a reply again. The repair is that the bound's cut leaves one id
    /// — the last the bound took — on the scene, and the capability's read walks
    /// the scene from it on the next read that finds nothing outstanding. What this
    /// test witnesses is the *leaving*: `stage_caps` run over a frame one part past
    /// the bound, with the module on and no asset service so that the collection
    /// runs and nothing is fetched, and the cursor read back off the same frame.
    /// The walk itself is witnessed in `crates/ferroan-region/src/materials.rs`, by
    /// `the_walk_finds_the_material_the_start_cut`, which takes this cursor and
    /// shows the id past it is resolved.
    ///
    /// The value is the thousand and twenty fourth part's own material and not the
    /// thousand and twenty fifth's: a mark left at the cut id would start the walk
    /// *at* an id already fetched rather than after it, and a mark left at the
    /// first would walk the whole scene. Both are wrong in a way the read path
    /// would not report.
    #[tokio::test]
    async fn the_cap_stage_leaves_the_cursor_the_start_cut() {
        let bound = ferroan_region::materials::MAX_TRACKED_MATERIAL_IDS;
        let config = smtp_region_config("");
        assert!(
            ferroan_region::materials::enabled(&config.server)
                .expect("the switch reads as a boolean"),
            "the module is off, so the stage collects no ids, cuts nothing and \
             leaves no cursor, and this test would pass on a stage that never ran"
        );
        assert!(
            config
                .cap_grants
                .contains(ferroan_region::materials::RENDER_MATERIALS_CAP),
            "the module is on and the grant set holds no cap, so the stage this \
             test reads the cursor off is not the one a viewer is given"
        );
        assert!(
            config.asset_server_uri.is_empty(),
            "the ini carried an asset service, so the stage would spend its fetches \
             on the ids in front of the cut and the cursor would be a figure this \
             test did not build"
        );

        let frame = frame_naming(bound + 1);
        stage_caps(&config, &Some(Arc::clone(&frame)))
            .await
            .expect("the cap stage builds over a region with stored objects");

        assert_eq!(
            frame.materials_cut(),
            Some(stored_material_at(bound - 1)),
            "the stage left no cursor for the ids the collection bound cut, or one \
             that is not the last id it took, so nothing ever goes back for the ids \
             past the bound: this is the review's reproduction"
        );
    }

    /// The control for the test above: a start whose stored objects name exactly as
    /// many materials as the bound holds is not cut, and leaves no cursor.
    ///
    /// A mark set where nothing was cut would be worse than no mark at all. The
    /// flag is what keeps a region whose references are all missing from walking
    /// the scene on every read for the life of the region, and a stage that left
    /// one unconditionally would put every region in that state — each quiet read
    /// walking up to [`ferroan_region::materials::MAX_TRACKED_MATERIAL_IDS`] ids
    /// and fetching them, forever, with nothing to show for it.
    ///
    /// `crates/ferroan-region/src/materials.rs`
    /// `a_region_of_missing_references_walks_once_and_then_stops` witnesses the
    /// stopping given a mark; this witnesses that the start withholds one where
    /// there was nothing to remember.
    #[tokio::test]
    async fn the_cap_stage_leaves_no_cursor_when_the_bound_cut_nothing() {
        let bound = ferroan_region::materials::MAX_TRACKED_MATERIAL_IDS;
        let config = smtp_region_config("");
        assert!(
            ferroan_region::materials::enabled(&config.server)
                .expect("the switch reads as a boolean"),
            "the module is off, so the stage collects no ids and this test could not \
             tell a bound that cut nothing from a stage that never ran"
        );

        let frame = frame_naming(bound);
        stage_caps(&config, &Some(Arc::clone(&frame)))
            .await
            .expect("the cap stage builds over a region at the bound");

        assert_eq!(
            frame.materials_cut(),
            None,
            "the stage left a cursor for a scene the collection bound never cut, so \
             every read of this region walks the scene again and the walk never ends"
        );
    }

    /// One reply's inflated document is the recording's row's, down to its digest
    /// and its length.
    ///
    /// The stream is read with a plain zlib decoder and not with
    /// [`ferroan_scene::materials::z_decompress_to_osd`], so the figure compared is
    /// bytes neither side's own LLSD parser has touched, which is what the pin
    /// records from `ZDecompressBytesToOsd` (805-813) and `SerializeLLSDBinary`
    /// (798). Ferroan's deflate stream is a different program's and is not
    /// compared; the integration test measures that margin.
    fn assert_answers_like(recording: &serde_json::Value, name: &str, body: &[u8]) {
        use sha2::Digest as _;
        use std::io::Read as _;

        let row = recording["verbs"]
            .as_array()
            .expect("the verbs group")
            .iter()
            .find(|entry| entry["name"] == serde_json::json!(name))
            .unwrap_or_else(|| panic!("the recording carries no {name} row"));
        let document = ferroan_llsd::from_xml(body).expect("the reply is LLSD XML");
        let mut plain = Vec::new();
        flate2::read::ZlibDecoder::new(document.get("Zipped").as_binary())
            .read_to_end(&mut plain)
            .expect("the stream is a zlib stream, which 808 opens it as");
        assert_eq!(
            format!("{:x}", sha2::Sha256::digest(&plain)),
            row["inflated_sha256"].as_str().expect("the digest"),
            "{name}: the document this region answered is not the one the pin compressed"
        );
        assert_eq!(
            plain.len(),
            row["inflated_length"].as_u64().expect("the length") as usize,
            "{name}: the document's length is not the recording's"
        );
        // The row names the id the loaded part referenced, and carries the
        // material the asset service served.
        let (document, _) =
            ferroan_llsd::from_binary(&plain).expect("the inflated document is LLSD");
        let rows = document.as_array();
        assert_eq!(
            rows.len(),
            1,
            "{name}: the reply carries {} rows",
            rows.len()
        );
        assert_eq!(
            rows[0].get("ID").as_binary(),
            recording["materials"]
                .as_array()
                .expect("the materials group")
                .iter()
                .find(|entry| entry["name"] == serde_json::json!("plain"))
                .and_then(|entry| entry["id"].as_str())
                .and_then(|id| Uuid::parse_str(id).ok())
                .expect("the recorded id")
                .as_bytes(),
            "{name}: the row is not for the material the loaded part referenced"
        );
        let material = rows[0].get("Material");
        let recorded = ferroan_llsd::from_xml(
            recording["materials"]
                .as_array()
                .expect("the materials group")
                .iter()
                .find(|entry| entry["name"] == serde_json::json!("plain"))
                .and_then(|entry| entry["stored_osd"].as_str())
                .expect("the recorded osd")
                .as_bytes(),
        )
        .expect("the recorded osd is LLSD XML");
        assert_eq!(
            material, &recorded,
            "{name}: the material the cap answers is not the one the recording \
             decoded from the pin's own asset bytes"
        );
    }

    /// A mock asset service holding the documents it is given, read at
    /// `/assets/{id}` the way `remote_asset.rs` 103 asks. Only the document's
    /// `data` reaches the store, so the type code is the mock's and not the
    /// asset's.
    async fn mock_asset_service(documents: Vec<(Uuid, Vec<u8>)>) -> String {
        use axum::response::IntoResponse as _;

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a loopback port");
        let base = format!("http://{}", listener.local_addr().expect("the bound port"));
        let served = Arc::new(documents);
        let app = axum::Router::new().route(
            "/assets/{id}",
            axum::routing::get(
                move |axum::extract::Path(id): axum::extract::Path<String>| {
                    let served = Arc::clone(&served);
                    async move {
                        let Ok(asset) = Uuid::parse_str(&id) else {
                            return axum::http::StatusCode::NOT_FOUND.into_response();
                        };
                        let Some(data) = served
                            .iter()
                            .find(|(held, _)| *held == asset)
                            .map(|(_, data)| data)
                        else {
                            return axum::http::StatusCode::NOT_FOUND.into_response();
                        };
                        let asset = ferroan_services::Asset {
                            id: asset,
                            name: "osmaterial".to_owned(),
                            description: String::new(),
                            type_code: 0,
                            local: false,
                            temporary: false,
                            creator_id: Uuid::nil().to_string(),
                            flags: 0,
                            data: data.clone(),
                            upload_attempts: 0,
                        };
                        (
                            axum::http::StatusCode::OK,
                            [(axum::http::header::CONTENT_TYPE, "text/xml")],
                            ferroan_services::encode_asset(&asset),
                        )
                            .into_response()
                    }
                },
            ),
        );
        tokio::spawn(async move {
            axum::serve(listener, app)
                .await
                .expect("the asset service serves");
        });
        base
    }

    /// A mock asset service that answers 404 to every id and counts what asked.
    ///
    /// [`fill_stored_objects`] reads a 404 as "nothing to store" and moves on to
    /// the next id, so this counts the *requests* and not the answers: the question
    /// it witnesses is whether the start spent the fetches at all, which is the
    /// cost the module's switch is there to avoid.
    async fn counting_asset_service() -> (String, Arc<std::sync::atomic::AtomicUsize>) {
        use axum::response::IntoResponse as _;

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a loopback port");
        let base = format!("http://{}", listener.local_addr().expect("the bound port"));
        let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counter = Arc::clone(&asked);
        let app = axum::Router::new().route(
            "/assets/{id}",
            axum::routing::get(move |_id: axum::extract::Path<String>| {
                let counter = Arc::clone(&counter);
                async move {
                    counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    axum::http::StatusCode::NOT_FOUND.into_response()
                }
            }),
        );
        tokio::spawn(async move {
            axum::serve(listener, app)
                .await
                .expect("the counting asset service serves");
        });
        (base, asked)
    }

    /// Q923 FIX 1's own switch: with `[Materials] enable_materials` off the start
    /// asks the asset service for nothing, because the pin asks for nothing.
    ///
    /// `AddRegion` (93-94 at Pin10 `7dbaf74dd6`) returns before it subscribes to
    /// `OnObjectAddedToScene` (99), so the event [`fill_stored_objects`] ports never
    /// fires, and `materials::grant` reads the same key and grants no path — which
    /// `crates/ferroan-region/tests/materials_cap.rs` 564-569 measures. What the
    /// switch costs a start is not the store but the walk: up to
    /// `MAX_STARTUP_MATERIAL_ASSETS` fetches and the whole of `MAX_STARTUP_FILL` on
    /// a region whose cap was never granted and whose store nothing can reach.
    ///
    /// The counter is the witness, because `stage_caps` hands back the registry and
    /// not the store the fill wrote. The service answers 404 to every id, so a walk
    /// that ran is counted and a walk that did not is not; the control is the test
    /// above, which over the same frame with the module on is asked and fills.
    #[tokio::test]
    async fn the_cap_stage_walks_no_materials_when_the_module_is_switched_off() {
        let recording: serde_json::Value =
            serde_json::from_str(include_str!("../../../fixtures/materials-cap/cases.json"))
                .expect("the recording parses");
        let asset_id = Uuid::parse_str(
            recording["materials"]
                .as_array()
                .expect("the materials group")
                .iter()
                .find(|row| row["name"] == serde_json::json!("plain"))
                .and_then(|row| row["id"].as_str())
                .expect("the recording holds a plain face with an id"),
        )
        .expect("the recorded id is a uuid");

        // The same stored part the test above loads, so the two differ in the one
        // key and in nothing else.
        let mut entry = ferroan_types::TextureEntry::new(ferroan_types::WHITE_TEXTURE);
        entry.apply_default(&ferroan_types::TextureFaceSet {
            material_id: Some(asset_id),
            ..Default::default()
        });
        let mut part = ferroan_scene::blank_part();
        part.shape.texture = entry.to_bytes();
        let groups = vec![ferroan_scene::ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part],
        }];
        let frame = ferroan_scene::TerrainFrame::with_objects(None, Arc::new(groups), None)
            .expect("the frame admits the restored group");
        assert_eq!(
            frame.stored_groups().len(),
            1,
            "the frame did not keep the group, so a stage that walked it would \
             have had nothing to name and this test would pass either way"
        );

        let (assets, asked) = counting_asset_service().await;
        let config = smtp_region_config(&format!(
            "\n[AssetService]\nAssetServerURI={assets}\n[Materials]\nenable_materials=false\n"
        ));
        assert!(
            !config.asset_server_uri.is_empty(),
            "the ini did not carry the asset service, so this test could not tell \
             a skipped walk from a fill that found nothing"
        );
        assert!(
            !ferroan_region::materials::enabled(&config.server)
                .expect("the switch reads as a boolean"),
            "the ini did not switch the module off, so the stage would fill and \
             this test would fail for the wrong reason"
        );
        assert!(
            !config
                .cap_grants
                .contains(ferroan_region::materials::RENDER_MATERIALS_CAP),
            "the module is off and the grant set still holds the cap, so the gate \
             this test measures is not the switch the pin's `AddRegion` tests"
        );

        stage_caps(&config, &Some(Arc::new(frame)))
            .await
            .expect("the cap stage builds over a region with the module off");

        assert_eq!(
            asked.load(std::sync::atomic::Ordering::SeqCst),
            0,
            "the start asked the asset service {} time(s) for materials on a \
             region whose module is switched off, so it spent fetches and the \
             ceiling on a store no cap can reach",
            asked.load(std::sync::atomic::Ordering::SeqCst)
        );
    }

    /// Q694b: the admin builder hands the authentication client over, and carries
    /// none when the configured key is empty. The test keeps `stage_listeners`'
    /// name because the chain it witnesses runs from that stage to the builder it
    /// now calls.
    ///
    /// A source-structure witness, and no longer the only kind there is. Q694d's
    /// FIX 4 hoisted the three admin builders out of `stage_listeners` and into
    /// functions of their own, so `main.rs`'s
    /// `the_configured_region_mount_runs_the_recorded_update` builds one from an
    /// ini file, mounts it on a real socket and posts a recorded update to it.
    /// What that test cannot see is the key this field is built from: its case 22
    /// carries a password and the service is configured, and the pin's answer is a
    /// bare false over no socket, so "nothing was dialled" is equally the answer of
    /// a client built from another key or of no client at all. This is the only
    /// check that the client comes from `[AuthenticationService]
    /// AuthenticationServerURI`.
    ///
    /// `crates/ferroan-region/src/authentication.rs` builds its own client from a
    /// literal and replays the recording against that, so every one of those tests
    /// stays green with this builder's `auth` replaced by `None` — and a region
    /// shipping without a client answers the pin's `no authentication module
    /// loaded` (`RemoteAdminPlugin.cs` 1560-1565) from every body P5.76a3 and
    /// P5.76a5 write over it, with no test the less able to see it. The mutation
    /// this reddens is the builder's own.
    ///
    /// The two needles are read off the builder's own text and not off the whole
    /// file, and each carries the field's name so a comment naming the key cannot
    /// satisfy either: the first is the guard attached to the field, the second the
    /// client built from that key. Each is killed by a mutation the other survives
    /// — `auth: None` reddens the first and leaves the second's text gone with it,
    /// and a client built from another key reddens only the second.
    #[test]
    fn stage_listeners_hands_the_authentication_client_over() {
        let source = include_str!("startup.rs");
        // The builder and not the closure that calls it: Q694d's FIX 4 hoisted
        // the three out of this stage so a test can run them, and a needle into
        // the stage would now find a one-line call.
        let at = source
            .find("pub(crate) fn build_admin_services(")
            .expect("the builder the stage's closure calls");
        let close = source[at..]
            .find("\n}\n")
            .map(|offset| at + offset + 3)
            .expect("the builder's close");
        // Whitespace-insensitive, as `main.rs`'s frame witness is: the two
        // assertions below are substrings of one squashed run, so a reflow of
        // the closure cannot move either.
        let builder: String = source[at..close]
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();

        assert!(
            builder.contains("auth:(!config.authentication_server_uri.is_empty())"),
            "`admin_services` does not guard `auth` on the configured key being \
             empty, so either the region ships no authentication client whatever \
             the ini says or a region with no key gets one posting to a relative \
             address — `new Uri` refuses it before any socket is opened, the face \
             `fixtures/remote-admin/user-exists.json`'s empty-URI case records — \
             instead of the pin's no-module answer"
        );
        assert!(
            builder.contains("AuthClient::new(&config.authentication_server_uri)"),
            "`auth` is not built from `[AuthenticationService] AuthenticationServerURI`, \
             so the client posts somewhere the configuration does not name"
        );
    }

    /// Q847: `stage_environment` installs the instant-message door before it
    /// starts the script walk, the driver carries the route into the run and into
    /// the shutdown, and the shutdown closes it.
    ///
    /// A source-structure witness, in the shape `main.rs`'s
    /// `serve_installs_the_key_value_service_source` uses and for the reason
    /// recorded above at Q694b's: the install is one statement inside a stage
    /// whose driver binds the region's listeners, and `serve` is not reachable
    /// from this crate's tests. The integration test at
    /// `crates/ferroan-region/tests/instant_message_door.rs` proves what the door
    /// does once it is on the frame — a real Phlox script's message off a seated
    /// recipient's own feed — and it calls `ScriptInstantMessage::install` itself,
    /// so every one of those tests stays green with this stage's call deleted.
    /// That is the regression Q838 recorded and the one this row exists to end:
    /// Q369 left `set_instant_message_door` with one caller, a test, and every
    /// `llInstantMessage` in a shipped region returned at the nil door while the
    /// whole suite passed.
    ///
    /// The four mutations this reddens are the install's own: its deletion, its
    /// move below the walk, a driver that drops the route at its `let` instead of
    /// carrying it (D240), and a shutdown that leaves the delivery thread running
    /// past the region.
    #[test]
    fn stage_environment_installs_the_instant_message_door_before_the_walk() {
        fn squash(text: &str) -> String {
            text.chars().filter(|c| !c.is_whitespace()).collect()
        }
        let source = include_str!("startup.rs");

        // The stage's own text, from its signature to its close: the first brace
        // at column zero, the way `main.rs`'s frame witness reads it.
        let (_, below) = source
            .split_once("async fn stage_environment(")
            .expect("stage_environment");
        let close = below.find("\n}\n").expect("the stage's close");
        let stage = &below[..close + 3];

        // Every needle below is whitespace-free and read off the squashed stage:
        // rustfmt decides where a broken call's arguments begin, and a needle that
        // spans that break matches nothing in the raw text at all.
        let flat = squash(stage);
        let install_at = flat
            .find("ScriptInstantMessage::install(")
            .expect("the stage does not install the instant-message door");
        let walk_at = flat
            .find("region_scripts::start_loaded_scripts(")
            .expect("the stage does not start the script walk");
        assert!(
            install_at < walk_at,
            "the door is installed after the script walk starts, so the first \
             started item's first drive calls `llInstantMessage` against no door \
             and the region ships the state Q369 left: the pin's null-module \
             return on every call (`LSLSystemAPI.cs` 1684-1685 at Pin10)"
        );
        assert!(
            flat.contains(".await{Ok(route)=>*instant_message=Some(route),"),
            "the stage installs the door and does not put the route in its out \
             parameter, so the driver holds `None` for the whole run and the \
             shutdown stage has nothing to close"
        );
        // Q869: the offline arm is built from the ini and handed to the install
        // above the walk, so the door's third arm exists before the first script
        // can call. Deleting the `let` leaves every other test green, because the
        // integration tests install the door themselves.
        //
        // The needles are the arm's own names and not the store's. The stage builds
        // `OfflineArm`, which holds the store *and* the presence connector the pin's
        // 519 lookup answers through, so a needle reading `OfflineMessages::from_config`
        // matches nothing here however the stage is written: the guard would pass on a
        // stage that built no arm at all, or panic on one that built the right thing.
        let offline_at = flat
            .find("OfflineArm::from_config(&config,")
            .expect("the stage does not build the offline arm");
        assert!(
            offline_at < install_at,
            "the offline arm is built after the door installs, so the door's \
             third arm is `None` for the whole run and an undelivered message is \
             counted and dropped as Q847 shipped it"
        );
        // Q944's route is the install's second argument and the arm its third, so
        // one needle witnesses both hands reaching the door: the route the gate
        // above built and the arm the stage built from the ini.
        assert!(
            flat.contains("ScriptInstantMessage::install(frame,grid_route,offline_arm,)"),
            "the stage builds the offline arm and the grid route and does not pass \
             them to the install, so the delivery thread holds `None` and neither \
             the second nor the third arm runs however the ini reads"
        );

        // The driver: both calls carry the route, so what the install built lives
        // as long as the region and not as long as the `let` that received it.
        let driver = source
            .split_once("async fn serve(")
            .expect("serve")
            .1
            .split_once("\n}\n")
            .expect("the driver's close")
            .0;
        let carries_route = |call: &str| {
            let at = driver
                .find(call)
                .unwrap_or_else(|| panic!("{call}: the driver does not call the stage"));
            let after = &driver[at..];
            let end = after
                .find(".await")
                .unwrap_or_else(|| panic!("{call}: the driver's call has no await"));
            squash(&after[..end]).contains("&mutinstant_message,")
        };
        assert!(
            carries_route("stage_environment("),
            "the driver does not carry the install's route into the run, so it \
             holds `None` for the whole run however the stage answered"
        );
        assert!(
            carries_route("stage_shutdown("),
            "the driver does not carry the route to the shutdown stage, so the \
             door's delivery thread outlives the region"
        );

        // And the shutdown closes what the stage installed.
        let (_, below_shutdown) = source
            .split_once("async fn stage_shutdown(")
            .expect("stage_shutdown");
        let close = below_shutdown.find("\n}\n").expect("the stage's close");
        assert!(
            squash(&below_shutdown[..close + 3])
                .contains("ifletSome(mutroute)=instant_message.take(){route.close();}"),
            "the shutdown stage does not close the route, so a scene call still \
             in flight finds its queue connected and the frame waits on a thread \
             the region has stopped serving"
        );
    }

    /// Q944: `stage_environment` builds the region's outbound grid send only where
    /// `[Messaging]` enables a transfer module, builds it before either sender
    /// installs, mounts it on the frame's off-region slot, hands the same route to
    /// the instant-message door, carries it through the driver and closes the
    /// queue at the shutdown.
    ///
    /// The same source-structure witness as the one above and for the same
    /// reason: Q666 left `set_off_region_send_door` with no production caller and
    /// Q838 recorded that shape, so a route built here and installed on nothing
    /// would leave the whole suite green while an off-region give and an
    /// arm-2 `llInstantMessage` both went nowhere. The mutations this reddens are
    /// the route's deletion, the gate's deletion or its move below the build, the
    /// route's installation below the script walk, a frame door built over a
    /// second route rather than this one, a door that never reaches the frame, and
    /// a shutdown that leaves the worker running past the region. The gate's other
    /// half — that a region under a key naming no module really does hold `None` —
    /// is what `the_region_entry_point_builds_no_route_when_no_module_is_configured`
    /// proves behaviourally, since a source needle cannot see a branch not taken.
    #[test]
    fn stage_environment_installs_the_grid_send_before_the_walk() {
        fn squash(text: &str) -> String {
            text.chars().filter(|c| !c.is_whitespace()).collect()
        }
        let source = include_str!("startup.rs");
        let (_, below) = source
            .split_once("async fn stage_environment(")
            .expect("stage_environment");
        let close = below.find("\n}\n").expect("the stage's close");
        let stage = &below[..close + 3];
        let squashed = squash(stage);

        // The gate, and the three things that must be inside it. The pin registers
        // an `IMessageTransferModule` only where `[Messaging]` enables one
        // (`MessageTransferModule.AddRegion` 90-101 and
        // `HGMessageTransferModule.AddRegion` 79-88 at Pin10), and a region that
        // built or mounted a route under a key naming neither module would send
        // where the pin's scene holds none: `LSLSystemAPI.llInstantMessage`
        // 1685-1686 returns on the null module and `InventoryTransferModule.cs`
        // 260-271 takes its null-module case. The branch is read as the text
        // between the gate and its own `else`, so a build or a mount moved out of
        // it reddens this however the ordering reads, and the ordering is what puts
        // both before the walk.
        // Every offset below is read off `squashed` and not off `stage`, because the
        // gate's own needle spans the whitespace rustfmt puts between a condition
        // and its branch; mixing the two would compare offsets in two coordinate
        // spaces and an ordering assert would read as anything.
        let gate_at = squashed
            .find("ifconfig.messaging.enabled||config.hypergrid_transfer")
            .expect("the stage does not gate the route on the configured transfer module");
        let gate_else = squashed[gate_at..]
            .find("}else{")
            .map(|at| gate_at + at)
            .expect("the gate has no else branch, so no key leaves the seat `None`");
        let build_at = squashed
            .find("grid_send::GridSendRoute::build(")
            .expect("the stage does not build the grid send route");
        let door_at = squashed
            .find("set_off_region_send_door(")
            .expect("the stage does not mount the route on the frame's off-region slot");
        assert!(
            gate_at < build_at && build_at < gate_else && gate_at < door_at && door_at < gate_else,
            "the route is not built and mounted between the transfer-module gate's \
             opening and its `else`, so a region whose `[Messaging]` names neither \
             module still mounts a sender the pin's scene has no module for \
             (`InventoryTransferModule.cs` 263 at Pin10 is the pin's null-module \
             case on the give's off-region branch)"
        );
        let walk_at = squashed
            .find("region_scripts::start_loaded_scripts(")
            .expect("the stage does not start the script walk");
        assert!(
            door_at < walk_at,
            "the route is not mounted before the script walk starts, so the first \
             started item's first drive and the first off-region give both run \
             against no sender and the region ships the state Q666 left"
        );
        assert!(
            squashed.contains("*grid_send=Some(Arc::clone(&route));"),
            "the stage builds the route and does not put it in its out parameter, \
             so the driver holds `None` for the whole run and the shutdown stage \
             has nothing to close"
        );
        // One route, two senders: the frame's door takes a clone of the same
        // `Arc` and the gate's branch hands the instant-message door the `route`
        // itself, so a region holds one depth of outbound messages and not one
        // per sender. The `else` branch is what leaves the seat `None` under a key
        // naming no module, and the behavioural test below is what proves it.
        assert!(
            squashed.contains("GridSendOffRegionDoor::new(Arc::clone(&route))")
                && squashed.contains("Some(route)}else{")
                && squashed
                    .contains("ScriptInstantMessage::install(frame,grid_route,offline_arm,)"),
            "the two senders are not handed the same route, so a region holds one \
             queue per sender and the pin's one region-wide `m_messageTransferModule` \
             (`Scene.cs` 183 at Pin10) has no Ferroan counterpart"
        );

        let driver = source
            .split_once("async fn serve(")
            .expect("serve")
            .1
            .split_once("\n}\n")
            .expect("the driver's close")
            .0;
        for call in ["stage_environment(", "stage_shutdown("] {
            let at = driver
                .find(call)
                .unwrap_or_else(|| panic!("{call}: the driver does not call the stage"));
            let after = &driver[at..];
            let end = after
                .find(".await")
                .unwrap_or_else(|| panic!("{call}: the driver's call has no await"));
            assert!(
                squash(&after[..end]).contains("&mutgrid_send,"),
                "{call} is not handed the route's seat, so the driver holds `None` \
                 for the whole run and the shutdown stage has nothing to close"
            );
        }

        let (_, below_shutdown) = source
            .split_once("async fn stage_shutdown(")
            .expect("stage_shutdown");
        let close = below_shutdown.find("\n}\n").expect("the stage's close");
        assert!(
            squash(&below_shutdown[..close + 3])
                .contains("ifletSome(route)=grid_send.take(){route.close();}"),
            "the shutdown stage does not close the queue, so the worker outlives \
             the region: it holds a strong `Arc` of the route, which holds the \
             sender, so the channel never closes and the task never ends"
        );
    }

    /// Q854's independent review, the finding that an ordinary shutdown omits the
    /// inventory worker's handle: `stage_workers` spawns the worker and returns
    /// the handle, `serve` carries it to `stage_shutdown`, and the stage cancels
    /// and joins it as it does the account worker's. The mutations this reddens
    /// are the stage's own — a shutdown that leaves the task running — and the
    /// driver's, a `serve` that hands the stage another handle instead of this
    /// one (the shape D240 records for the instant-message route).
    ///
    /// What a leaked task holds is not one allocation. This task owns the frame
    /// while it waits for the next job and the frame owns the sender the queue
    /// comes from, and `main.rs` shares one runtime across the starts
    /// `region_restart::run_starts` loops over, so each restart retained the
    /// generation before it. It also holds the inbox receiver, so the start after
    /// a leak finds `inventory_op_inbox` taken and every move logs the closed
    /// queue instead of running.
    #[test]
    fn stage_shutdown_cancels_and_joins_the_inventory_worker() {
        fn squash(text: &str) -> String {
            text.chars().filter(|c| !c.is_whitespace()).collect()
        }
        let source = include_str!("startup.rs");

        // The stage spawns the worker and hands its handle back in the tuple. The
        // needle is the tuple's own neighbourhood and not the bare field name, so
        // a comment naming the worker cannot satisfy it.
        let (_, below) = source
            .split_once("async fn stage_workers(")
            .expect("stage_workers");
        let close = below.find("\n}\n").expect("the stage's close");
        let stage = &below[..close + 3];
        assert!(
            stage
                .contains("inventory_ops_drive = Some(ferroan_region::inventory_ops_drive::spawn("),
            "the stage does not spawn the inventory operations worker, so no move \
             ever runs"
        );
        assert!(
            squash(stage).contains("response_drive,inventory_ops_drive,notecard_drive,"),
            "the stage does not hand the worker's handle back, so the driver \
             holds `None` for the whole run and the shutdown stage has nothing to \
             cancel"
        );

        // The driver: the handle it received is the one the shutdown stage is
        // given, and not another `None`.
        let driver = source
            .split_once("async fn serve(")
            .expect("serve")
            .1
            .split_once("\n}\n")
            .expect("the driver's close")
            .0;
        let call = driver
            .find("stage_shutdown(")
            .expect("the driver calls the shutdown stage");
        let after = &driver[call..];
        let end = after
            .find(".await")
            .expect("the driver's call has no await");
        assert!(
            squash(&after[..end]).contains("&mutinventory_ops_drive,"),
            "the driver does not carry the worker's handle to the shutdown stage, \
             so the task outlives the region and every restart on the shared \
             runtime retains the generation before it"
        );

        // And the stage cancels and joins it. The registration failure aborts the
        // same handle further up the file; this is the ordinary shutdown's own
        // text, from the stage's signature to its close, so the two cannot stand
        // in for each other.
        let (_, below_shutdown) = source
            .split_once("async fn stage_shutdown(")
            .expect("stage_shutdown");
        let close = below_shutdown.find("\n}\n").expect("the stage's close");
        assert!(
            squash(&below_shutdown[..close + 3]).contains(
                "ifletSome(task)=inventory_ops_drive.as_mut(){task.abort();let_=task.await;}"
            ),
            "the shutdown stage does not cancel and join the inventory worker, so \
             a restart retains the task, the frame it owns and the inbox receiver \
             it holds for the life of the runtime"
        );
    }

    /// Q843: `stage_environment` builds both outbound script doors from the
    /// region's configuration and installs them before it starts the script walk,
    /// the driver carries the seat into the run and into the shutdown, and the
    /// shutdown ends them.
    ///
    /// The same source-structure witness as Q847's above and for the same reason,
    /// and it reddens the same regression: Q333, Q372, Q443 and Q568 each left
    /// their module and door with test callers only, so `scene_open.rs` opened
    /// `http_request` and `remote_data` as `None` in a shipped region and every
    /// `llHTTPRequest` and `llOpenRemoteDataChannel` answered the pin's
    /// null-module case while the whole suite passed. The integration tests at
    /// `crates/ferroan-region/tests/script_outbound_door.rs` call
    /// `ScriptOutboundDoors::install` themselves and so stay green with this
    /// stage's call deleted; that is the gap, and this test is what closes it.
    ///
    /// The seven mutations this reddens are the install's own: its deletion, its
    /// move below the walk, a build that reads the pin's defaults instead of the
    /// region's configuration, a stage that gives the wire no resolver so a name
    /// is judged against the operator's map alone, a stage that hands the doors
    /// the resolver instead of the map — which no test can redden, because the
    /// frame loop it stalls only blocks in a region that resolves a real name —
    /// a driver that drops the seat at its `let` instead of carrying it (D240),
    /// and a shutdown that leaves the doors on a frame the region has stopped
    /// serving.
    #[test]
    fn stage_environment_installs_the_script_outbound_doors_before_the_walk() {
        fn squash(text: &str) -> String {
            text.chars().filter(|c| !c.is_whitespace()).collect()
        }
        let source = include_str!("startup.rs");

        // The stage's own text, from its signature to its close: the first brace
        // at column zero, the way `main.rs`'s frame witness reads it.
        let (_, below) = source
            .split_once("async fn stage_environment(")
            .expect("stage_environment");
        let close = below.find("\n}\n").expect("the stage's close");
        let stage = &below[..close + 3];

        let install_at = stage
            .find("ScriptOutboundDoors::install(")
            .expect("the stage does not install the script outbound doors");
        let walk_at = stage
            .find("region_scripts::start_loaded_scripts(")
            .expect("the stage does not start the script walk");
        assert!(
            install_at < walk_at,
            "the doors are installed after the script walk starts, so the first \
             started item's first drive calls `llHTTPRequest` against no door and \
             the region ships the state Q333 left: the pin's null-module return \
             on every call, which is what `scene_open.rs`'s `http_request: None` \
             has meant in every region since"
        );
        let squashed = squash(stage);
        assert!(
            squashed.contains("ScriptOutboundDoors::install(frame,&config.server,"),
            "the doors are not built from the region's own resolved configuration, \
             so the pin's field initials are the whole configuration and an \
             operator's `[Network]`, `[ScriptsHttpRequestModule]` and `[XMLRPC]` \
             keys are read by nothing"
        );
        assert!(
            squashed.contains("Some(ferroan_region::script_outbound::system_resolver()),"),
            "the wire is not built over the host's name lookup, so the outbound \
             filter judges literal addresses only and a name that resolves into \
             the operator's network is allowed — the pin's \
             `ConnectToAllowedAddress` resolves every name (`OutboundUrlFilter.cs` \
             573-604 at Pin10)"
        );
        assert!(
            squashed.contains("ferroan_outbound::Dns::default(),"),
            "the doors are not given the map alone, so a resolver reaches the \
             filter pre-check the frame loop answers for the script thread and \
             `getaddrinfo` runs on the frame loop, which D6 and AGENTS.md section \
             6 keep off the network"
        );
        assert!(
            squashed.contains("*script_outbound=Some(doors),"),
            "the stage installs the doors and does not put the seat in its out \
             parameter, so the driver holds `None` for the whole run and the \
             shutdown stage has nothing to end"
        );

        // The driver: both calls carry the seat, so what the install built lives
        // as long as the region and not as long as the `let` that received it.
        let driver = source
            .split_once("async fn serve(")
            .expect("serve")
            .1
            .split_once("\n}\n")
            .expect("the driver's close")
            .0;
        let carries_seat = |call: &str| {
            let at = driver
                .find(call)
                .unwrap_or_else(|| panic!("{call}: the driver does not call the stage"));
            let after = &driver[at..];
            let end = after
                .find(".await")
                .unwrap_or_else(|| panic!("{call}: the driver's call has no await"));
            squash(&after[..end]).contains("&mutscript_outbound,")
        };
        assert!(
            carries_seat("stage_environment("),
            "the driver does not carry the install's seat into the run, so it \
             holds `None` for the whole run however the stage answered"
        );
        assert!(
            carries_seat("stage_shutdown("),
            "the driver does not carry the seat to the shutdown stage, so the \
             HTTP request module's worker thread outlives the region"
        );

        // And the shutdown ends what the stage installed.
        let (_, below_shutdown) = source
            .split_once("async fn stage_shutdown(")
            .expect("stage_shutdown");
        let close = below_shutdown.find("\n}\n").expect("the stage's close");
        assert!(
            squash(&below_shutdown[..close + 3])
                .contains("ifletSome(mutdoors)=script_outbound.take(){doors.close().await;}"),
            "the shutdown stage does not end the doors, so both stay on the frame \
             and a scene call still in flight can start a request against a door \
             the region has stopped serving"
        );
    }

    /// Q846: the region's startup install of the script-running sink sits in
    /// `stage_workers`, the driver awaits that stage before `stage_register`,
    /// and the `LOGINS ENABLED` line is the register stage's own close, so the
    /// sink is in place before logins open — the order
    /// `TerrainFrame::set_script_sender`'s doc promises ("the region points it
    /// at one agent's event queue before logins are enabled") and the one the
    /// first-pass review of 27 December found no test holding.
    ///
    /// The mutations this reddens are the install's own: its deletion, its move
    /// into `stage_register` or any stage after it, the caller name's leaving
    /// the element's, and the logins line's leaving the register stage. No test
    /// here drives `stage_workers` — it needs the region's whole config and
    /// spawns the region's workers — so this is a structural witness in the
    /// shape of the door witness above, and the behavioural one is the pending
    /// both-servers scenario; the frame's door the install points at is
    /// witnessed behaviourally by
    /// `the_two_doors_a_shipped_region_uses_answer_on_the_installed_sink` in
    /// `crates/ferroan-scene`, which installs its own sink and so cannot see
    /// this wiring.
    #[test]
    fn stage_workers_installs_the_script_sender_before_logins_are_enabled() {
        fn squash(text: &str) -> String {
            text.chars().filter(|c| !c.is_whitespace()).collect()
        }
        let source = include_str!("startup.rs");

        // The stage's own text, from its signature to its close: the first
        // brace at column zero, the way the door witness above reads it.
        let (_, below) = source
            .split_once("async fn stage_workers(")
            .expect("stage_workers");
        let close = below.find("\n}\n").expect("the stage's close");
        let stage = &below[..close + 3];

        // The install: the frame's door, over the caps registry's queue, under
        // the caller name the element's own.
        assert!(
            stage.contains("frame.set_script_sender(Arc::new(move |agent, element| {"),
            "the stage does not install the script-running sink, so a shipped \
             region answers the viewer's read on the UDP packet form while its \
             doc and the pin both answer on the event queue"
        );
        assert!(
            squash(stage)
                .contains("script_caps.enqueue_raw_for(agent,element,\"script-running-reply\")"),
            "the sink does not queue through the caps registry under the \
             element's own caller name"
        );

        // The second install beside it (Q846's FIX 2): the probe
        // `WantsScriptEngines` (3719-3724) answers from, over the registry's
        // own `SetScriptEngine` latch and read live per reply rather than at
        // login. Deleted, this reddens here and every viewer is answered on the
        // five-argument element.
        assert!(
            stage.contains("frame.set_script_engines_wanted(Arc::new(move |agent| {"),
            "the stage does not install the script-engines probe, so a viewer \
             that listed SetScriptEngine in its seed request is never told a \
             script's engines while the pin tells it"
        );
        assert!(
            squash(stage)
                .contains("engine_caps.seed_flags(agent).is_some_and(|flags|flags.script_engine_choice.load(Ordering::Acquire))"),
            "the probe does not read the registry's `SetScriptEngine` latch"
        );

        // The driver: the workers stage is awaited before the register stage.
        let driver = source
            .split_once("async fn serve(")
            .expect("serve")
            .1
            .split_once("\n}\n")
            .expect("the driver's close")
            .0;
        let workers_at = driver
            .find("= stage_workers(")
            .unwrap_or_else(|| panic!("the driver does not call stage_workers"));
        let register_at = driver
            .find("= stage_register(")
            .unwrap_or_else(|| panic!("the driver does not call stage_register"));
        assert!(
            workers_at < register_at,
            "the driver runs the stage that enables logins before the stage \
             that installs the sink, so the first login's first read answers \
             on the packet form"
        );

        // And the logins line is the register stage's own, so the order above
        // places the install before it.
        let (_, below_register) = source
            .split_once("async fn stage_register(")
            .expect("stage_register");
        let close = below_register.find("\n}\n").expect("the register's close");
        assert!(
            below_register[..close + 3].contains("LOGINS ENABLED"),
            "the logins-enabled line left the register stage, so the order \
             above no longer places the install before it"
        );
    }

    /// Q721's two frame seams, installed in the stage above and for the same
    /// reason: before the first login. The block cause's hop needs a
    /// `RevokeScene` and the revocation walk needs the permission cache, and a
    /// region that installs neither still answers every PUT and still runs the
    /// walk — it stores and posts nothing, and revokes **every** Experience
    /// grant on the next parcel entry, because the walk reads 664's false
    /// branch for every agent at once. That is a silent difference, so it gets a
    /// structural witness in the shape of the one above.
    ///
    /// Q721's review FIX 1 added a third install in front of them and a gate
    /// around them: the module's own enable setting, which `AddRegion`
    /// (`ExperienceModule.cs` 70-71 at Pin10) reads before it subscribes
    /// `OnAvatarEnteringNewParcel` at 75, and the two seams bound only under it,
    /// which is the pin's own shape at `RegionLoaded` 95-96. The gate is
    /// witnessed here for the same reason the seams are: a stage that installed
    /// both for a module the pin never loaded leaves the walk reading 664's
    /// false branch for every agent, which is the silent difference above with
    /// the config switched off.
    ///
    /// The mutations this reddens are the installs' own: any of the three
    /// deleted, any moved out of `stage_workers` into a stage after it, the hop's
    /// handle coming from somewhere other than the frame the region is starting,
    /// the cache coming from somewhere other than the caps' own permission cache —
    /// which would leave the walk reading a second writer of state the cache
    /// owns — either install's `Result` being unwrapped, which turns a refused
    /// install into a panic at startup instead of the warning below, the module
    /// setting's not being read from the config, and either seam moving out from
    /// under the gate.
    ///
    /// No test here drives `stage_workers`, for the reason the witness above
    /// gives: it needs the region's whole config and spawns the region's
    /// workers. The behavioural halves are
    /// `the_block_cause_posts_only_for_a_block_the_service_stored` and
    /// `an_unbound_revoke_scene_lets_a_stored_block_answer_without_panicking` in
    /// `experience_caps.rs`, which bind a recording scene and drive the real
    /// PUT, `a_frame_with_no_cache_installed_revokes_every_grant_on_the_next_entry`
    /// in `crates/ferroan-scene`, which drives the walk with the seam absent, and
    /// the pair `a_disabled_region_revokes_nothing_on_a_parcel_entry` and
    /// `an_enabled_region_revokes_on_the_same_parcel_entry` in
    /// `crates/ferroan-scene`'s `frame/tests/experience_revoke.rs`, which drive
    /// the parcel entry under both settings and read the grant either way.
    #[test]
    fn stage_workers_installs_the_two_frame_seams_q721_binds() {
        fn squash(text: &str) -> String {
            text.chars().filter(|c| !c.is_whitespace()).collect()
        }
        let source = include_str!("startup.rs");

        // The stage's own text, from its signature to its close, read the way
        // the witness above reads it.
        let (_, below) = source
            .split_once("async fn stage_workers(")
            .expect("stage_workers");
        let close = below.find("\n}\n").expect("the stage's close");
        let stage = &below[..close + 3];

        // The module's own state, read from the config's `[Experience]` section
        // and answered before the two seams are posted, so no revocation is
        // queued behind an install that had not landed yet.
        let squashed = squash(stage);
        assert!(
            stage.contains("ferroan_region::experience_caps::enabled(&config.server)")
                && squashed.contains("matchframe.set_experience_module(experience_module)"),
            "the stage does not install the module's enable setting over the \
             frame's request channel and answer its `Result`, so the frame raises \
             the parcel-entry cause whatever the config says — which is the \
             regression FIX 1 found, a disabled region clearing a persisted grant"
        );

        // The gate: both seams inside the block the setting opens. The check is
        // the seam's own indentation and not its position relative to the gate's
        // opening, because a seam moved past the block's close is still after it
        // and still contains the string; `cargo fmt` leaves a gated block one
        // level deeper than its own `if`, so the indent is the reading that says
        // which of the two a seam is in.
        let gate = stage
            .find("if experience_module {")
            .expect("the gate the module setting opens");
        // The indent of whatever sits at `at`, read off the line it is on.
        let indent_of = |at: usize| {
            let line = stage[..at].rfind('\n').map(|at| at + 1).unwrap_or(0);
            stage[line..at].chars().take_while(|c| *c == ' ').count()
        };
        let gate_indent = indent_of(gate);
        assert!(
            stage[..gate].contains("frame.set_experience_module(experience_module)"),
            "the module's enable setting is installed after the gate, so the gate \
             reads a value the frame has not been told yet"
        );
        for (seam, what) in [
            (
                "experience.bind_revoke_scene(Arc::new(",
                "the block cause's RevokeScene",
            ),
            (
                "frame.set_experience_allowed(Some(cache))",
                "the walk's permission cache",
            ),
        ] {
            let at = stage
                .find(seam)
                .unwrap_or_else(|| panic!("the stage does not bind {what}"));
            assert!(
                at > gate,
                "{what} is bound before the gate, so a region with the module off \
                 installs a seam the pin never loaded"
            );
            assert!(
                indent_of(at) > gate_indent,
                "{what} sits at the gate's own indentation rather than one level \
                 inside it, so it is installed whatever the config says"
            );
        }

        // The block cause's hop: over the frame the region is starting, under
        // the caps chain the PUT handler reads.
        assert!(
            stage.contains("experience.bind_revoke_scene(Arc::new(")
                && squashed.contains(
                    "ferroan_region::experience_caps::FrameRevokeScene::new(Arc::clone(frame))"
                ),
            "the stage does not bind the frame as the block cause's RevokeScene, \
             so a shipped region stores an avatar's block and posts no walk"
        );

        // The walk's cache: the caps' own permission cache and not a copy of
        // it, behind the trait the scene crate can name.
        assert!(
            stage.contains("frame.set_experience_allowed(Some(cache))")
                && squashed.contains("Arc::new(experience.permission_cache())"),
            "the stage does not install the caps' own permission cache as the \
             walk's ExperienceAllowed, so the walk reads a second writer of \
             state the cache owns or reads none at all"
        );

        // And the install answers the door's `Result`, so a refusal warns and
        // leaves the region running rather than failing the stage: the pin's own
        // 380 answers false for an avatar that has gone and the walk then does
        // nothing, which is the same shape.
        assert!(
            squashed.contains("matchframe.set_experience_allowed(Some(cache))"),
            "the cache install does not answer the door's `Result`, so a refused \
             install panics at startup instead of warning and leaving the region \
             running"
        );
    }

    /// Answers the one host these cases configure, so the gate's DNS half needs no
    /// resolver on the host — the shape `config.rs`'s own fixture uses.
    struct LoopbackDns;

    impl ferroan_services::grid::DnsResolver for LoopbackDns {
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

    /// One region over the shipped defaults with an `[SMTP]` section the caller
    /// chooses. The shape is the one `config.rs`'s and `currency.rs`'s own tests
    /// build.
    fn smtp_region_config(smtp: &str) -> RegionConfig {
        let server = ferroan_config::Config::parse(&format!(
            "[Network]\nbind_ip_address=127.0.0.1\nhttp_listener_port=9000\n\
             [GridService]\nGridServerURI=http://127.0.0.1:9000\n\
             [PresenceService]\nPresenceServerURI=http://127.0.0.1:9000\n\
             [GridUserService]\nGridUserServerURI=http://127.0.0.1:9000\n\
             [Map]\nGenerateMaptiles=false\n\
             [Startup]\nemailmodule = DefaultEmailModule\n{smtp}"
        ))
        .expect("the fixture ini parses");
        let regions = ferroan_config::Config::parse(
            "[Fixture Region]\nRegionUUID=00000000-0000-0000-0000-000000000002\n\
             Location=1000,1000\nInternalAddress=127.0.0.1\nInternalPort=9000\n\
             ExternalHostName=127.0.0.1\n",
        )
        .expect("the fixture regions parse");
        RegionConfig::from_configs(&server, &regions).expect("the region config builds")
    }

    /// The read [`RegionConfig::from_configs`] leaves pending, settled the way
    /// `stage_config` settles it before this module's own stage runs.
    async fn settled(mut config: RegionConfig) -> RegionConfig {
        ferroan_region::config::settle_email_host(&mut config.email, &config.server, &LoopbackDns)
            .await;
        config
    }

    /// A region config whose `server_uri` is the loopback port `port`.
    ///
    /// The port has to be one this process is already listening on, because
    /// `RegionConfig` builds `server_uri` from `ExternalHostName` and
    /// `http_listener_port` (config.rs 1102) and the cap registry mints every
    /// granted URL from that string: a config naming a port nothing serves would
    /// assemble a chain whose answers could not be fetched.
    fn loopback_region_config(port: u16) -> RegionConfig {
        let server = ferroan_config::Config::parse(&format!(
            "[Network]\nbind_ip_address=127.0.0.1\nhttp_listener_port={port}\n\
             [GridService]\nGridServerURI=http://127.0.0.1:{port}\n\
             [PresenceService]\nPresenceServerURI=http://127.0.0.1:{port}\n\
             [GridUserService]\nGridUserServerURI=http://127.0.0.1:{port}\n\
             [Map]\nGenerateMaptiles=false\n"
        ))
        .expect("the fixture ini parses");
        let regions = ferroan_config::Config::parse(&format!(
            "[Fixture Region]\nRegionUUID=00000000-0000-0000-0000-000000000002\n\
             Location=1000,1000\nInternalAddress=127.0.0.1\nInternalPort={port}\n\
             ExternalHostName=127.0.0.1\n"
        ))
        .expect("the fixture regions parse");
        RegionConfig::from_configs(&server, &regions).expect("the region config builds")
    }

    /// Q918's review FIX 5: the cap chain the region's own startup assembles,
    /// driven end to end rather than read as text.
    ///
    /// Two checks already name this stage and neither sees what it composes.
    /// `main.rs`'s source assertion reads `stage_caps`'s text for the service
    /// inside the `with_grants` call, and
    /// `crates/ferroan-region/tests/simulator_features.rs` builds its own chain
    /// over its own service and its own registry. The stage returns **two**
    /// values that have to be the same one: the registry it hands back dispatches
    /// through the service composed into it, and the handle it hands back is what
    /// the driver binds. Returning a fresh, unbound service for the bind leaves
    /// the composed one unbound forever, so every feature GET answers 501 while
    /// both of those checks stay green — the reviewer measured exactly that.
    ///
    /// This drives the two values the stage returns and nothing else builds:
    /// binds the handle it hands back to the registry it hands back, serves that
    /// registry on a loopback port the config names, registers an agent against
    /// it, seeds the name and GETs the URL the seed answers. It reddens on the
    /// swap above, on a service dropped out of the composed chain, and on a
    /// registry built over a different grant set.
    #[tokio::test]
    async fn the_assembled_cap_chain_answers_a_seeded_simulator_features_get() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a loopback port");
        let port = listener.local_addr().expect("the bound port").port();
        let config = loopback_region_config(port);

        let (
            _fetch,
            caps,
            _region_info_jobs,
            _region_info_inbox,
            _region_info_gate,
            _estate_access_context,
            _estate_change_info_caps,
            _media,
            _experience_caps,
            _environment_caps,
            simulator_features_caps,
        ) = stage_caps(&config, &None)
            .await
            .expect("the cap chain assembles");

        let mut features = SimulatorFeatures::new();
        features.add_default_features(&SimulatorFeaturesConfig::default());
        simulator_features_caps.bind(Arc::new(Mutex::new(features)), caps.clone());

        let agent =
            Uuid::parse_str("00000000-0000-0000-0000-000000000918").expect("the recording's agent");
        let seed_path = "/CAPS/q918staged0000000000000000/";
        caps.register_agent(seed_path, agent)
            .expect("the agent registers");

        let serving = caps.clone();
        let server = tokio::spawn(async move {
            axum::serve(listener, serving.router())
                .await
                .expect("serve");
        });

        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .expect("a client");
        let base = config.server_uri.trim_end_matches('/').to_owned();
        let seed = http
            .post(format!("{base}{seed_path}"))
            .header("content-type", "application/llsd+xml")
            .body("<llsd><array><string>SimulatorFeatures</string></array></llsd>")
            .send()
            .await
            .expect("the seed");
        assert_eq!(seed.status(), 200, "the assembled chain refused the seed");
        let parsed =
            from_xml(&seed.bytes().await.expect("the seed's body")).expect("the seed answers LLSD");
        let Llsd::Map(entries) = parsed else {
            panic!("the seed answers a map");
        };
        let url = entries
            .get(SIMULATOR_FEATURES_CAP)
            .unwrap_or_else(|| panic!("the seed answers no {SIMULATOR_FEATURES_CAP} URL"))
            .to_osd_string()
            .to_owned();
        assert!(
            url.starts_with(&format!("{base}/")),
            "the granted URL {url} is not on the registry's own base {base}, so the \
             registry that minted it is not the one being served"
        );

        let reply = http.get(&url).send().await.expect("the GET");
        let status = reply.status();
        let body = reply.bytes().await.expect("the GET's body");
        assert_eq!(
            status.as_u16(),
            200,
            "the assembled chain answered {status}: the handle this stage returns and \
             the service its registry dispatches through are not the same one"
        );
        let parsed = from_xml(&body).expect("the reply is LLSD");
        let Llsd::Map(map) = parsed else {
            panic!("the reply is not a map");
        };
        assert!(
            map.contains_key("MaxAgentGroups"),
            "the reply holds no key the default set states, so it is not the store the \
             region filled and not the handler that answered"
        );

        server.abort();
    }

    /// Q370b: the `[SMTP]` read builds the region's email module and its one
    /// transport worker, and a read that left the module off builds neither.
    ///
    /// The mail goes to a receiver on 127.0.0.1 inside this test and the address
    /// is under `example.com`, as every mail check in this repository is, so no
    /// test here sends to a real mail server. What the connection witnesses is the
    /// chain `stage_environment` installs and no other test in the crate walks:
    /// ini to read, read to module, module to queue, queue to the transport task,
    /// and that task to the host and port the configuration named. The door's own
    /// answers are `service_door.rs`'s; what was missing is that this stage calls
    /// the read at all and puts what comes back on the services.
    #[tokio::test]
    async fn the_smtp_read_builds_the_module_and_a_live_worker_or_nothing() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a loopback port");
        let port = listener.local_addr().expect("the bound port").port();
        let (arrived, reached) = tokio::sync::oneshot::channel::<bool>();
        let acceptor = tokio::spawn(async move {
            // Accept and close at once. The witness is that the worker opened the
            // connection the read configured; a greeting would only make it wait.
            let opened = listener.accept().await.is_ok();
            let _ = arrived.send(opened);
        });

        let on = settled(smtp_region_config(&format!(
            "[SMTP]\nenabled = true\nenableEmailToSMTP = true\n\
             SMTP_SERVER_HOSTNAME = 127.0.0.1\nSMTP_SERVER_PORT = {port}\n\
             SMTP_SERVER_FROM = sender@example.com\n"
        )))
        .await;
        assert!(
            on.email.config.enabled,
            "the read left the module off, so nothing below witnesses the install"
        );
        let now = ferroan_region::service_door::region_clock();
        let EmailStartup { module, egress } =
            start_email(&on, &now).expect("an enabled [SMTP] section installs the module");
        assert!(
            !egress.task.is_finished(),
            "the section built the module but its transport worker was not running"
        );
        // What `stage_environment` does with it: the door holds the module, so a
        // script's `RequestModuleInterface<IEmailModule>()` finds one.
        let services = ferroan_region::service_door::RegionServices::new()
            .with_email(Arc::clone(&module), now.clone());
        assert!(
            services.has_email(),
            "the module `start_email` built never reached the services"
        );

        let answer = module
            .lock()
            .expect("the module's own lock")
            .send(SendRequest {
                object_id: Uuid::nil(),
                owner_id: Uuid::nil(),
                address: "receiver@example.com",
                subject: "hello",
                body: "world",
                name: "Prim",
                position: "128, 64, 100",
                region: "Ferroan Test",
                present: true,
                now: 1000.0,
                unix_time: 0,
                local: &BTreeSet::new(),
            });
        assert_eq!(
            answer,
            Ok("smtp"),
            "the module refused a mail the read configured it to send"
        );

        let opened = tokio::time::timeout(Duration::from_secs(20), reached)
            .await
            .expect("the worker never opened the connection the read configured")
            .expect("the receiver ended without answering");
        assert!(opened, "the connection the worker opened failed");

        // The two things `EmailEgress::drop` does, in the order it does them, and
        // the worker gone for both. A worker that outlived the region would be one
        // transport task per region past its close.
        egress.shutdown.notify_waiters();
        egress.task.abort();
        for _ in 0..1000 {
            if egress.task.is_finished() {
                break;
            }
            tokio::task::yield_now().await;
        }
        assert!(
            egress.task.is_finished(),
            "the notify and abort did not end the worker"
        );
        acceptor.abort();
        drop(egress);

        // A read that left the module off builds nothing, which is the pin's
        // `AddRegion` returning before it claims the interface slot
        // (`EmailModule.cs` 216-219).
        let no_section = settled(smtp_region_config("[SMTP]\nenabled = false\n")).await;
        assert!(
            start_email(&no_section, &now).is_none(),
            "a section whose `enabled` is false installed a module"
        );
        let unresolvable = settled(smtp_region_config(
            "[SMTP]\nenabled = true\nSMTP_SERVER_HOSTNAME = no.such.host.invalid.test\n",
        ))
        .await;
        assert!(
            !unresolvable.email.config.enabled,
            "a hostname nothing resolved left the module on"
        );
        assert!(
            start_email(&unresolvable, &now).is_none(),
            "a read the DNS gate refused installed a module"
        );

        // `enableEmailToSMTP = false` is not one of them: the pin's else branch at
        // 184-188 runs before 190 and `m_Enabled` is set at 213 either way, so the
        // module is installed and holds no SMTP transport. The keys 163-182 would
        // have read are carried at values that throw, which is what
        // `smtp-disabled-with-post-gate-keys` records.
        let smtp_off = settled(smtp_region_config(
            "[SMTP]\nenabled = true\nenableEmailToSMTP = false\n\
             SMTP_SERVER_HOSTNAME = 127.0.0.1\nSMTP_SERVER_PORT = abc\n\
             SMTP_SERVER_FROM = not an address\nSMTP_VerifyCertChain = false\n",
        ))
        .await;
        assert!(
            smtp_off.email.config.enabled && !smtp_off.email.config.smtp,
            "enableEmailToSMTP false did not leave the module on with SMTP off"
        );
        assert!(
            start_email(&smtp_off, &now).is_some(),
            "a region with SMTP turned off installed no module, which is the \
             pin's `m_Enabled` at 213 running outside the SMTP branch"
        );
        assert_eq!(
            smtp_off.email.ssl_policy_mask,
            // `~SslPolicyErrors.None`, the mask 186 stores and the one
            // `config.rs`'s `POLICY_ALL_MASK` names.
            Some(-1),
            "the section-off path replaced the mask 186 stores"
        );
    }

    /// Q698: the admin builder hands the configured `[MapImageService]` over, and
    /// not one built here. The test keeps `stage_listeners`' name for the reason
    /// the one above gives.
    ///
    /// A source-structure witness, and still the only kind that sees this field.
    /// Q694d's FIX 4 hoisted the three admin builders out of `stage_listeners`, so
    /// `main.rs`'s `the_configured_region_mount_runs_the_recorded_update` now runs
    /// one over a configured region and a real socket — but neither recorded case
    /// it posts is `admin_refresh_map`, so `map_image` is unobserved there exactly
    /// as it is here. Every test that drives `admin_refresh_map` builds
    /// `AdminServices` by hand and names its own module — the recording's replay
    /// passes one in, the user suite passes `off()` — so all of them stay green
    /// with this field replaced by `MapImageService::off()`, and a region shipping
    /// a disabled module answers the pin's null-module `success` false from
    /// `XmlRpcRefreshMap` (`RemoteAdminPlugin.cs` 2336–2363) however its ini reads.
    /// The mutation this reddens is the builder's own.
    ///
    /// The needle carries the field's name and the configured object's read, so a
    /// comment naming either cannot satisfy it: what the builder hands over is the
    /// configuration's own object, the same one `generate_maptiles` would spawn a
    /// worker for.
    #[test]
    fn stage_listeners_hands_the_map_image_service_over() {
        let source = include_str!("startup.rs");
        // The builder and not the closure that calls it: Q694d's FIX 4 hoisted
        // the three out of this stage so a test can run them, and a needle into
        // the stage would now find a one-line call.
        let at = source
            .find("pub(crate) fn build_admin_services(")
            .expect("the builder the stage's closure calls");
        let close = source[at..]
            .find("\n}\n")
            .map(|offset| at + offset + 3)
            .expect("the builder's close");
        // Whitespace-insensitive, as the witness above is: the needle is a
        // substring of one squashed run, so a reflow of the closure cannot move
        // it.
        let builder: String = source[at..close]
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();

        assert!(
            builder.contains("map_image:config.map_image.clone()"),
            "`admin_services` does not hand the configured `[MapImageService]` \
             over, so the region ships a map service the configuration does not \
             name and `admin_refresh_map` answers the pin's null-module \
             `success` false in a region whose ini turns the module on"
        );
    }

    /// Q762: `stage_caps` builds the group panel's cap and composes its service
    /// into the chain the registry answers from.
    ///
    /// A source-structure witness for the reason Q646's is. No test drives
    /// `stage_caps` — every reference to it in the repository is a string in a
    /// source assertion, the one at Q646's and the one below — and the endpoint
    /// tests build their own `CapsRegistry` over their own chain, so deleting
    /// either the build or the compose layer leaves the suite green while a
    /// shipped region answers 404 for the `GroupMemberData` path
    /// `caps_policy::cap_grants` grants on every agent's seed. That path is what
    /// the viewer's group panel reads a group's member list, titles and powers
    /// through (`BunchOfCaps.cs` 207-211), and the refusal is silent: the seed
    /// still names the cap, so the panel fails on a 404 and nothing in the log
    /// says the region never built the handler. The compiler cannot stand in for
    /// this either, because a wholesale deletion removes the binding with the
    /// use.
    ///
    /// Both needles are read out of one whitespace-free run, so a reflow of the
    /// chain cannot move them, and each carries the objects the handler reads:
    /// the stage's own frame and the configuration's own connector. A comment
    /// naming either cannot satisfy them.
    #[test]
    fn stage_caps_builds_and_composes_the_group_member_data_cap() {
        let source = include_str!("startup.rs");
        let (_, below) = source
            .split_once("async fn stage_caps(")
            .expect("stage_caps");
        let close = below.find("\n}\n").expect("the stage's close");
        let stage = &below[..close + 3];

        let built = stage
            .find("ferroan_region::group_member_data::GroupMemberDataCaps::new(")
            .expect(
                "stage_caps must build the cap BunchOfCaps.OnRegisterCaps (207-211) \
                 registers behind AllowCapGroupMemberData",
            );
        let registry = stage
            .find("CapsRegistry::with_grants(")
            .expect("stage_caps builds the region's cap registry");
        assert!(
            built < registry,
            "the cap is built at {built} and the registry opens at {registry}, so the \
             registry cannot be the one answering with it"
        );

        let chain: String = stage.chars().filter(|c| !c.is_whitespace()).collect();
        // Both needles stop at the last argument and carry no closing paren or
        // trailing comma: rustfmt's comma after the final argument is not stable
        // across a reflow, and what the witness is for is the two objects and
        // their order inside the call, not the punctuation after them.
        assert!(
            chain.contains(
                "ferroan_region::group_member_data::GroupMemberDataCaps::new(\
                 terrain.clone(),config.groups.clone()"
            ),
            "the cap must hold the stage's own frame — the one the parcel caps and the \
             two saves read presence from — and the configuration's own connector, \
             which is the one the (366) bridge and the experience caps read"
        );
        assert!(
            chain.contains("compose(experience_caps.service(),group_member_data_caps.service()"),
            "the cap's service must be composed into the chain the registry answers \
             from and not only bound beside it, or the registry never reaches it"
        );
    }

    /// A region's configuration for the two entry-point tests below: a shipped
    /// region's ini, plus the one `[Messaging]` section either varies. An empty
    /// `messaging` leaves the section out entirely, which is the shipped shape and
    /// the one the pin leaves the plain transfer module enabled in.
    fn entry_point_config(messaging: &str) -> RegionConfig {
        let mut text = String::from(
            "[Network]\nbind_ip_address=127.0.0.1\nhttp_listener_port=9000\n\
             [GridService]\nGridServerURI=http://127.0.0.1:9000\n\
             [PresenceService]\nPresenceServerURI=http://127.0.0.1:9000\n\
             [GridUserService]\nGridUserServerURI=http://127.0.0.1:9000\n\
             [Map]\nGenerateMaptiles=false\n\
             [Startup]\nemailmodule = DefaultEmailModule\n\
             [XMLRPC]\nXmlRpcPort = 43210\n",
        );
        if !messaging.is_empty() {
            text.push_str("[Messaging]\n");
            text.push_str(messaging);
            text.push('\n');
        }
        let server = ferroan_config::Config::parse(&text).expect("the fixture ini parses");
        let regions = ferroan_config::Config::parse(
            "[Fixture Region]\nRegionUUID=00000000-0000-0000-0000-000000000003\n\
             Location=1000,1000\nInternalAddress=127.0.0.1\nInternalPort=9000\n\
             ExternalHostName=127.0.0.1\n",
        )
        .expect("the fixture regions parse");
        RegionConfig::from_configs(&server, &regions).expect("the region config builds")
    }

    /// Q843: the region's own entry point installs both outbound doors, out of the
    /// region's own configuration.
    ///
    /// This is the behavioural half of the witness above, and it runs the stage
    /// rather than reading it. Text cannot tell a live call from one nothing
    /// reaches — the review made the production installer unreachable in its copy
    /// and the source-structure witness stayed green — and the run below is what
    /// reddens that. It is the only test in the repository that calls
    /// `stage_environment`; `tests/script_outbound_door.rs` builds its own frame
    /// and calls `ScriptOutboundDoors::install` itself, so every run there stays
    /// green with this stage's call deleted. What neither covers is the remote
    /// data's **external** caller: nothing binds `[XMLRPC] XmlRpcPort` in Ferroan
    /// (`xmlrpc.rs` 47-54, "Nothing is bound here… The inbound body reaches
    /// `handle_request` from whichever listener serves the port"), while the pin's
    /// `PostInitialise` asks `MainServer.Instance.GetHttpServer(port)` for one and
    /// registers `llRemoteData` on it (`XMLRPCModule.cs` 137-138). That listener
    /// is another row's, and the side-by-side against it stays pending.
    ///
    /// The frame holds no objects, so `start_loaded_scripts` starts nothing and the
    /// stage reaches its tail without the SLua engine or a store. The doors are
    /// closed before the frame drops, the way `stage_shutdown` does, so no wire
    /// worker outlives the test.
    ///
    /// The mutations this reddens are the stage's own and the read's: the call
    /// deleted, moved out of the stage's reach, or gated behind a condition a
    /// shipped region does not meet; a stage that leaves the seat `None` however
    /// the install answered; and an install built out of the pin's defaults rather
    /// than the region's configuration, which the port below names and no
    /// source-structure witness can see.
    #[tokio::test]
    async fn the_region_entry_point_installs_both_outbound_doors() {
        /// A port no default carries, so a doors value built without the region's
        /// ini cannot answer it. Nothing binds it: see the doc above.
        const XMLRPC_PORT: i32 = 43210;
        let mut config = entry_point_config("");
        let frame = Arc::new(
            ferroan_scene::TerrainFrame::with_objects(None, Arc::new(vec![]), None)
                .expect("the frame starts"),
        );
        let mut instant_message = None;
        let mut script_outbound = None;
        let mut grid_send = None;
        let (_start_chat, _backup, _environment, _services, _email_egress) = stage_environment(
            &mut config,
            &Some(Arc::clone(&frame)),
            &None,
            Arc::new(ferroan_scene::script_store::ScriptStore::new()),
            &mut instant_message,
            &mut script_outbound,
            &mut grid_send,
        )
        .await
        .expect("the stage runs to its end over a shipped region's configuration");

        let mut doors = script_outbound.take().expect(
            "the region's entry point installed no outbound doors, so llHTTPRequest \
             and llOpenRemoteDataChannel answer the pin's null module in a shipped \
             region while every run that calls `ScriptOutboundDoors::install` itself \
             stays green",
        );
        assert_eq!(
            doors.xmlrpc_port(),
            XMLRPC_PORT,
            "the doors were not built out of the region's own configuration, so the \
             stage installed something the ini never named"
        );
        assert!(
            doors.xmlrpc().is_some() && doors.remote().is_some(),
            "the stage put a seat on the run that holds neither door, so the region \
             ships one outbound path and answers the pin's null module on the other"
        );
        // The seat the stage wrote is the seat `stage_shutdown` ends, so closing it
        // here takes both doors back off the frame and the run holds nothing past
        // the region.
        doors.close().await;
        assert!(
            doors.xmlrpc().is_none() && doors.remote().is_none(),
            "`close` left a door on a frame the region has stopped serving, which is \
             the state `stage_shutdown` exists to end"
        );
        // Q944's gate, on the shipped shape. This ini carries no `[Messaging]`
        // section, which is the case the pin leaves the plain transfer module
        // enabled in (`MessageTransferModule.Initialise` 75 skipped), so the scene
        // holds an `IMessageTransferModule` and the region builds the route the
        // pin's `SendInstantMessage` 183 would have used.
        let route = grid_send.take().expect(
            "a region with no `[Messaging]` section built no outbound grid send, so \
             Ferroan disables the plain transfer module the pin enables and an \
             `llInstantMessage` to a recipient elsewhere is dropped",
        );
        route.close();
        drop(frame);
    }

    /// Q944's first-pass review, check 7: the gate's other half. A region whose
    /// `[Messaging] MessageTransferModule` names a handler that is neither
    /// `MessageTransferModule` nor `HGMessageTransferModule` holds no transfer
    /// module at the pin — both `Initialise`s return before setting `m_Enabled`,
    /// so neither `AddRegion` registers one (`MessageTransferModule.cs` 70-88 and
    /// 90-101, `HGMessageTransferModule.cs` 65-77 and 79-88 at Pin10) — and the
    /// two senders therefore answer the pin's null-module case: `llInstantMessage`
    /// returns at `LSLSystemAPI.cs` 1685-1686 and the inventory give takes
    /// `InventoryTransferModule.cs` 260-271's `else` with a null module.
    ///
    /// This is the run the source-structure witness cannot be: a needle reads the
    /// gate's text and cannot see a branch not taken, so a stage that built the
    /// route and mounted the door outside the gate — or built it inside and then
    /// wrote the seat whatever the gate answered — left every witness green while
    /// the region sent where the pin sends nothing. The same stage runs here over
    /// the one section that turns it off, and the seat comes back `None`.
    ///
    /// The mutations this reddens are the gate's own: deleted, inverted, or narrowed
    /// to one of its two readers, which would drop the hypergrid region the pin
    /// keeps a module for.
    #[tokio::test]
    async fn the_region_entry_point_builds_no_route_when_no_module_is_configured() {
        let mut config = entry_point_config("MessageTransferModule=OtherTransferModule\n");
        assert!(
            !config.messaging.enabled && !config.hypergrid_transfer,
            "the fixture ini did not turn the transfer module off, so this run \
             witnesses nothing about the gate"
        );
        let frame = Arc::new(
            ferroan_scene::TerrainFrame::with_objects(None, Arc::new(vec![]), None)
                .expect("the frame starts"),
        );
        let mut instant_message = None;
        let mut script_outbound = None;
        let mut grid_send = None;
        let (_start_chat, _backup, _environment, _services, _email_egress) = stage_environment(
            &mut config,
            &Some(Arc::clone(&frame)),
            &None,
            Arc::new(ferroan_scene::script_store::ScriptStore::new()),
            &mut instant_message,
            &mut script_outbound,
            &mut grid_send,
        )
        .await
        .expect("the stage runs to its end over a region with no transfer module");
        assert!(
            grid_send.is_none(),
            "the stage built and mounted an outbound grid send under a key naming \
             neither transfer module, so the region posts a grid message the pin's \
             scene has no module to post it with"
        );
        // The gate is the route's and not the region's: the instant-message door
        // still installs, because Q847's door is what counts a message no seat
        // holds and Q869's store is what may take it, and neither is the pin's
        // transfer module.
        assert!(
            instant_message.is_some(),
            "the gate took the instant-message door with it, so `llInstantMessage` \
             is computed and dropped rather than counted as Q847 shipped it"
        );
        if let Some(mut doors) = script_outbound.take() {
            doors.close().await;
        }
        drop(frame);
    }

    /// Q919's first-pass review, check 4: the build window's four names answered
    /// through the region's own `stage_caps` and over the region's own listener.
    ///
    /// `crates/ferroan-region/tests/build_window_costs.rs` replays the pin's
    /// seventy-one recorded cases, but it composes its own chain —
    /// `compose(mesh_upload_flag_service(), costs.service())` — because
    /// `stage_caps` belongs to the binary and an integration test cannot reach
    /// it. That copy witnesses the four handlers and nothing of the wiring that
    /// puts them on the region, so deleting `mesh_upload_flag` or
    /// `object_costs.service()` from `stage_caps`'s chain, or composing the pair
    /// over a name an existing service already answers, left every test in the
    /// repository green. This runs the stage and asks the registry it returns, in
    /// the shape the run above uses for `stage_environment`: text cannot tell a
    /// live call from one nothing reaches.
    ///
    /// The frame holds no object, so what is replayed is the recorded rows whose
    /// answer does not depend on a part — the two `empty-list` rows,
    /// `selected-empty` and the mesh flag's `GET` — and the bytes of a case the
    /// frame's parts decide stay in the replay named above, which is the only
    /// place they are compared. `MapLayer` is asked because the pair is composed
    /// **ahead of** every existing name in the chain: a composition that
    /// displaced one of them would leave the four answering and this one a 404.
    #[tokio::test]
    async fn stage_caps_answers_the_build_window_and_the_map_layer_over_the_listener() {
        /// A recording read whole, so a stale fixture reddens here rather than
        /// being compared against. Its revision is asserted below.
        fn fixture(relative: &str) -> serde_json::Value {
            let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .join("fixtures")
                .join(relative);
            let text =
                std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path:?}: {error}"));
            serde_json::from_str(&text).unwrap_or_else(|error| panic!("{path:?}: {error}"))
        }

        /// One row of the recording, by cap and case name.
        fn recorded_case<'a>(
            cases: &'a [serde_json::Value],
            cap: &str,
            name: &str,
        ) -> &'a serde_json::Value {
            cases
                .iter()
                .find(|row| row["cap"].as_str() == Some(cap) && row["name"].as_str() == Some(name))
                .unwrap_or_else(|| panic!("the recording holds no {cap}/{name} row"))
        }

        /// One recorded row asked of the URL the stage granted, its status and its
        /// body compared whole. The two fixtures spell the length differently,
        /// `body_len` and `body_bytes`, so either is read, and a row that carries
        /// no verb of its own is asked with the one the caller names.
        async fn answer(
            http: &reqwest::Client,
            url: &str,
            method: &str,
            request: Option<&str>,
            row: &serde_json::Value,
            what: String,
        ) {
            let verb = row["method"].as_str().unwrap_or(method);
            let mut sent = http.request(
                reqwest::Method::from_bytes(verb.as_bytes()).expect("the recorded method"),
                url,
            );
            if let Some(request) = request {
                sent = sent.body(request.to_owned());
            }
            let reply = sent
                .send()
                .await
                .unwrap_or_else(|error| panic!("{what}: {error}"));
            assert_eq!(
                reply.status().as_u16(),
                row["status"].as_u64().expect("status") as u16,
                "{what}: the status is not the pin's. A 404 here is a name the chain \
                 does not answer, which is the wiring this test is for"
            );
            let body = reply.bytes().await.expect("the reply's body");
            assert_eq!(
                body.len(),
                row["body_len"]
                    .as_u64()
                    .or_else(|| row["body_bytes"].as_u64())
                    .expect("the recorded length") as usize,
                "{what}: the reply is not the length the pin wrote"
            );
            assert_eq!(
                format!("{:x}", Sha256::digest(&body)),
                row["body_sha256"].as_str().expect("body_sha256"),
                "{what}: the reply is not the pin's bytes.\nrecorded: {}\nFerroan:  {}",
                row["body"].as_str().unwrap_or_default(),
                String::from_utf8_lossy(&body)
            );
        }

        let recording = fixture("viewer-bakes/cases.json");
        let layer = fixture("world-map/layer.json");
        for (name, document) in [
            ("viewer-bakes/cases.json", &recording),
            ("world-map/layer.json", &layer),
        ] {
            assert!(
                document["revision"]
                    .as_str()
                    .unwrap_or_default()
                    .starts_with("7dbaf74dd6"),
                "{name} is recorded at {:?}, not at Pin10",
                document["revision"].as_str()
            );
        }

        let physics = ferroan_region::object_costs::PHYSICS_DATA_CAP;
        let cost = ferroan_region::object_costs::OBJECT_COST_CAP;
        let selected = ferroan_region::object_costs::RESOURCE_COST_SELECTED_CAP;
        let flag = ferroan_region::mesh_upload_flag::MESH_UPLOAD_FLAG_CAP;
        let map = ferroan_region::world_map::MAP_LAYER_CAP;
        let names = [physics, cost, selected, flag, map];

        // The stage builds the registry over `config.server_uri` and the seed's
        // URLs are cut from it at registration, so the port is known before the
        // configuration is: the listener is bound here and handed to `axum::serve`
        // below, and no other code binds it.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("the listener binds");
        let port = listener.local_addr().expect("the port").port();
        let base = format!("http://127.0.0.1:{port}");
        let server = ferroan_config::Config::parse(&format!(
            "[Network]\nhttp_listener_port={port}\nbind_ip_address=127.0.0.1\n\
             [GridService]\nGridServerURI=http://127.0.0.1:9000\n\
             [PresenceService]\nPresenceServerURI=http://127.0.0.1:9000\n\
             [GridUserService]\nGridUserServerURI=http://127.0.0.1:9000\n\
             [Map]\nGenerateMaptiles=false\n\
             [Mesh]\nAllowMeshUpload = true\n"
        ))
        .expect("the server config parses");
        let regions = ferroan_config::Config::parse(
            "[Fixture Region]\nRegionUUID=00000000-0000-0000-0000-000000000919\n\
             Location=1000,1000\nInternalAddress=127.0.0.1\nInternalPort=9000\n\
             ExternalHostName=127.0.0.1\n",
        )
        .expect("the regions config parses");
        let config =
            RegionConfig::from_configs(&server, &regions).expect("the region config builds");
        let frame = Arc::new(
            ferroan_scene::TerrainFrame::with_objects(None, Arc::new(vec![]), None)
                .expect("the frame starts"),
        );

        let staged = stage_caps(&config, &Some(Arc::clone(&frame)))
            .await
            .expect("the stage runs to its end over a shipped region's configuration");
        let caps = staged.1;
        let agent = Uuid::parse_str("91919191-2222-3333-4444-555555555556").expect("the agent");
        caps.register_agent("/CAPS/q919stage0000/", agent)
            .expect("the agent registers");
        tokio::spawn(async move {
            axum::serve(listener, caps.router())
                .await
                .expect("the region serves its caps");
        });

        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .expect("the client");

        // The seed answers a name only when the client asked for it, and the URL
        // it answers with is the one this registry allocated (caps.rs 406-409).
        let mut asked = String::from("<llsd><array>");
        for name in names.iter().copied() {
            asked.push_str("<string>");
            asked.push_str(name);
            asked.push_str("</string>");
        }
        asked.push_str("</array></llsd>");
        let reply = http
            .post(format!("{base}/CAPS/q919stage0000/"))
            .header(axum::http::header::CONTENT_TYPE, "application/llsd+xml")
            .body(asked)
            .send()
            .await
            .expect("the seed");
        assert_eq!(reply.status(), axum::http::StatusCode::OK, "the seed");
        let bytes = reply.bytes().await.expect("the seed's body");
        let parsed = ferroan_llsd::from_xml(&bytes).expect("the seed's llsd");
        let mut urls = std::collections::BTreeMap::new();
        for name in names.iter().copied() {
            let url = parsed.get(name).to_osd_string();
            assert!(
                url.starts_with(&format!("{base}/")),
                "the URL the stage's registry granted for {name} is {url:?}, which is not \
                 on the listener this test serves"
            );
            urls.insert(name, url);
        }

        let cases = recording["build_costs"]["cases"]
            .as_array()
            .expect("the cases");
        for (cap, name) in [(physics, "empty-list"), (cost, "empty-list")] {
            let row = recorded_case(cases, cap, name);
            answer(
                &http,
                &urls[cap],
                "POST",
                Some(row["request"].as_str().expect("the request")),
                row,
                format!("{cap}/{name}"),
            )
            .await;
        }
        let row = recorded_case(cases, selected, "selected-empty");
        answer(
            &http,
            &urls[selected],
            "POST",
            Some(row["request"].as_str().expect("the request")),
            row,
            format!("{selected}/selected-empty"),
        )
        .await;

        // The mesh flag answers `GET` with the one word a viewer reads before it
        // will offer an upload (MeshUploadFlagModule.cs 111-112 at Pin10), over
        // the shipped `[Mesh] AllowMeshUpload = true` this test's ini carries.
        // Its `POST` 404 is not asked here: a 404 is also what a name the chain
        // does not answer returns, so that row witnesses nothing this one does
        // not, and `build_window_costs.rs` asks it against a chain it built.
        let flag_row = recording["build_costs"]["mesh_upload_flag"]["configurations"]
            .as_array()
            .expect("the configurations")
            .iter()
            .find(|row| row["configuration"] == serde_json::Value::String("true".to_owned()))
            .expect("no row for the shipped configuration");
        assert!(
            flag_row["mesh_upload_flag_registered"]
                .as_bool()
                .expect("mesh_upload_flag_registered"),
            "the shipped configuration does not register the name, and this test's ini \
             carries the key that turns it on"
        );
        answer(
            &http,
            &urls[flag],
            "GET",
            None,
            &flag_row["handler_get"],
            format!("{flag} GET"),
        )
        .await;

        // The name the pair is composed ahead of, and the one a displaced
        // composition would take with it.
        let map_row = layer["map_layer"]["verbs"]
            .as_array()
            .expect("the verbs")
            .iter()
            .find(|row| row["verb"] == serde_json::Value::String("POST".to_owned()))
            .expect("no recorded POST for MapLayer");
        answer(
            &http,
            &urls[map],
            "POST",
            None,
            map_row,
            format!("{map} POST"),
        )
        .await;
    }

    /// Q694c: the admin builder hands the grid client, the inventory client and
    /// the scene's own region id over, each read from the configured key and none
    /// of them from a literal. The test keeps `stage_listeners`' name for the
    /// reason the one above gives.
    ///
    /// A source-structure witness, and still the only kind that sees all three.
    /// Q694d's FIX 4 hoisted the three admin builders out of `stage_listeners`, so
    /// `main.rs`'s `the_configured_region_mount_runs_the_recorded_update` now runs
    /// one over a configured region and a real socket; of these three fields it
    /// observes `grid`, through the one posted position lookup, and `region_id`,
    /// through the home case 8 writes, and observes `inventory` not at all, because
    /// neither recorded case it posts is a create. Every test that drives a
    /// create-user case builds `AdminServices` by hand and names its own grid, its
    /// own inventory and its own region —
    /// `crates/ferroan-region/tests/create_user.rs` is the only other reader of all
    /// three — so all twenty-one recorded cases stay green with `grid` dropped,
    /// with `inventory` left permanently `None` or with `region_id` another
    /// region's: a shipped region then fails the create the pin answers
    /// (`RemoteAdminPlugin.cs` 2568–2582, the inventory client read before the
    /// account lookup and the store behind it) or homes the account somewhere other
    /// than the region that asked for it (2603–2604). The mutations this reddens
    /// are the builder's own.
    ///
    /// Each needle carries its field's name and the configured key's read, so a
    /// comment naming either cannot satisfy it, and each is killed by a mutation
    /// the other two survive.
    #[test]
    fn stage_listeners_hands_the_grid_inventory_and_region_over() {
        let source = include_str!("startup.rs");
        // The builder and not the closure that calls it: Q694d's FIX 4 hoisted
        // the three out of this stage so a test can run them, and a needle into
        // the stage would now find a one-line call.
        let at = source
            .find("pub(crate) fn build_admin_services(")
            .expect("the builder the stage's closure calls");
        let close = source[at..]
            .find("\n}\n")
            .map(|offset| at + offset + 3)
            .expect("the builder's close");
        // Whitespace-insensitive, as the two above are: each assertion is a
        // substring of one squashed run, so a reflow of the closure cannot move
        // it.
        let builder: String = source[at..close]
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();

        assert!(
            builder.contains("grid:GridClient::from_base(&config.grid_server_uri)"),
            "`admin_services` does not hand the grid client over from \
             `[GridService] GridServerURI`, so the create body's home lookup and \
             its `setaccount` post reach no grid and every case the pin answers \
             fails here"
        );
        assert!(
            builder.contains("InventoryClient::new(&config.inventory_server_uri"),
            "`admin_services` does not build the inventory client from \
             `[InventoryService] InventoryServerURI`, so a region whose ini names \
             the service ships no client and every create fails with the pin's \
             `No IInventoryService available...` before any account lookup. \
             `InventoryClient::new` answers `None` on an empty endpoint, which is \
             the gate the configuration's absence reads through"
        );
        assert!(
            builder.contains("region_id:config.id"),
            "`admin_services` does not hand the scene's own region over as \
             `[RegionInfo] RegionID`, so a create whose grid answers no default \
             region homes the account in a region other than the one that asked \
             for it"
        );
    }

    /// Q694d: the admin builder hands the account service's URI and the region's
    /// own scope over, each read from the configured key and neither of them from
    /// a literal. The test keeps `stage_listeners`' name for the reason the one
    /// above gives.
    ///
    /// A source-structure witness, and now the weaker of the two kinds that see
    /// these fields. Q694d's FIX 4 hoisted the three admin builders out of
    /// `stage_listeners`, so `main.rs`'s
    /// `the_configured_region_mount_runs_the_recorded_update` builds one from an
    /// ini file, mounts it and posts two recorded updates to it, and both fields
    /// are observed there through the forms that arrive: the account service's
    /// stub is reached only at the URI the ini names, and every posted lookup
    /// carries the scope the ini names. This one is kept beside that because it
    /// names the two keys in one place, costs nothing next to a socket, and
    /// reddens on a builder reading either from a literal that happens to agree
    /// with the ini the mount test writes.
    ///
    /// Every test that drives an `admin_update_user` case builds `AdminServices`
    /// by hand and names its own URI and its own scope —
    /// `crates/ferroan-region/tests/update_user.rs` is the only other reader of
    /// both — so all twenty-three recorded cases stay green with `accounts_uri`
    /// another grid's or with `scope_id` another region's: a shipped region then
    /// asks a different accounts service for the name, or asks it at a scope the
    /// row is not stored under, and the pin's two lookups —
    /// `RemoteAdminPlugin.cs` 1404 at the scene's scope and `ChangeUserPassword`
    /// 2643 at `UUID.Zero` — stop being two calls that differ in one cell. The
    /// mutations this reddens are the builder's own.
    ///
    /// These are the two fields no earlier witness named: Q694b's is the
    /// authentication client's, Q694c's the grid, the inventory and the region,
    /// and Q698's the map module's. `admin_exists_user` reads the same pair
    /// through a replay that builds its own services, so neither hand-over had a
    /// witness before this row, and this is the first body whose two calls differ
    /// in the scope cell alone.
    #[test]
    fn stage_listeners_hands_the_account_service_and_its_scope_over() {
        let source = include_str!("startup.rs");
        // The builder and not the closure that calls it: Q694d's FIX 4 hoisted
        // the three out of this stage so a test can run them, and a needle into
        // the stage would now find a one-line call.
        let at = source
            .find("pub(crate) fn build_admin_services(")
            .expect("the builder the stage's closure calls");
        let close = source[at..]
            .find("\n}\n")
            .map(|offset| at + offset + 3)
            .expect("the builder's close");
        // Whitespace-insensitive, as the three above are: each assertion is a
        // substring of one squashed run, so a reflow of the closure cannot move
        // it.
        let builder: String = source[at..close]
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();

        assert!(
            builder.contains("accounts_uri:config.user_account_server_uri.clone()"),
            "`admin_services` does not hand the account service over from \
             `[UserAccountService] UserAccountServerURI`, so the update body's \
             two lookups and the exists body's one reach no accounts service and \
             every case the pin answers fails"
        );
        assert!(
            builder.contains("scope_id:config.scope_id"),
            "`admin_services` does not hand the region's own scope over as \
             `[RegionInfo] ScopeID`, so the update's first lookup at 1404 asks \
             at a scope other than the scene's, and the second at 2643 — which \
             asks at `UUID.Zero` and differs from the first in that one cell — \
             stops being a second call at all"
        );
    }

    /// Q703: `stage_http`'s land-console registration hands the console the
    /// region's own resident and group legs, and not `None`.
    ///
    /// A source-structure witness, in the shape
    /// `stage_listeners_hands_the_authentication_client_over` uses above for the
    /// same reason: the registration is a local of a stage that binds the
    /// region's whole HTTP surface, so neither it nor `serve` is reachable from
    /// this crate's tests, and the owner-cell tests in
    /// `crates/ferroan-region/src/land_console.rs` build their own reach over
    /// seeded legs. Every one of those stays green with this block replaced by
    /// the bare `LandConsole::new`, which is the defect the review named: the
    /// constructor leaves both lookups `None`, the formatter then always takes
    /// the missing-record path, and a running region prints `UnknownUMM2 <uuid>`
    /// for a resident the grid holds and `Unknown Group` for a group it holds a
    /// record of (`LandManagementModule.cs` 2791-2796 and 2822-2829). The
    /// mutation this reddens is the block's own.
    ///
    /// Three needles, each read off the block's own text and each carrying a
    /// `config.` field name so a comment naming the service cannot satisfy one:
    /// the reach built from the four configuration values, the seams built from
    /// that reach and this runtime, and the two builders each handed one half of
    /// the pair. A reach built from another set of values reddens the first and
    /// leaves the other two green; `None` in either builder reddens the third
    /// alone; a seam built from a second reach reddens the second. The first two
    /// stop short of their call's closing parenthesis, which Rust lets carry a
    /// trailing comma, and so read the same however the block is laid out.
    #[test]
    fn stage_http_hands_the_land_console_the_regions_own_legs() {
        let source = include_str!("startup.rs");
        let (_, below) = source
            .split_once("async fn stage_http(")
            .expect("stage_http");
        let seams = below
            .find("land_console::name_seams(")
            .expect("the registration builds the console's two seams");
        // The reach the seams are built from: the construction immediately above
        // them, and the one in `stage_workers` is above the stage this test cut
        // at, so the last one before the seams is this block's.
        let reach_at = below[..seams]
            .rfind("OwnerNameReach::new(")
            .expect("the reach the seams are built from");
        // Whitespace-insensitive, as the two above are: each assertion is a
        // substring of one squashed run, so a reflow of the block cannot move it.
        let reach: String = below[reach_at..seams]
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        let registered = below[seams..]
            .find("register_land_commands(")
            .map(|offset| seams + offset)
            .expect("the registration");
        let end = below[registered..]
            .find(");\n")
            .map(|offset| registered + offset + 3)
            .expect("the registration's close");
        let installed: String = below[seams..end]
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();

        assert!(
            reach.contains(
                "OwnerNameReach::new(Some(&config.groups),Some(&config.user_account_server_uri),\
                 &config.grid_user_server_uri,&config.grid_home"
            ),
            "the console's reach is not built from `[Groups]`'s connector, \
             `[UserAccountService] UserAccountServerURI`, `[GridUserService]`'s uri and \
             `[GridHome]`, so the two owner cells 2791-2796 and 2822-2829 print are not \
             the names the region's own services hold — the reach the frame's \
             text-box path is built from at `stage_workers` reads the same four"
        );
        assert!(
            installed.contains(
                "land_console::name_seams(names,config.scope_id,&tokio::runtime::Handle::current()"
            ),
            "the two seams are not built from the reach this block constructed, over \
             `[RegionInfo] ScopeID` and this server's runtime handle, so either the \
             account leg is asked under a scope the configuration does not name or a \
             blocking lookup is driven from a thread that is not the console's own"
        );
        assert!(
            installed.contains(".with_owner_names(owner_names).with_group_names(group_names)"),
            "the registration does not hand both halves of the pair to the console, so \
             the bare constructor's `None` reaches the formatter and every parcel of a \
             running region prints the pin's miss text"
        );
    }

    /// Q844a: the URL source is installed by the stage that starts the region,
    /// and before the walk that starts its scripts.
    ///
    /// A source-structure witness, in the shape
    /// [`stage_environment_installs_the_instant_message_door_before_the_walk`]
    /// above and for the reason it records: the install is one statement inside a
    /// stage whose driver binds the region's listeners, `serve` is not reachable
    /// from this crate's tests, and every test that exercises the bridge installs
    /// its own source — the scene's at
    /// `crates/ferroan-scene/src/frame/tests/url_door_replay.rs` and the region's
    /// at `crates/ferroan-region/tests/url_calls.rs`. That is the review's
    /// finding: with the installation below deleted, all nine region URL tests
    /// and both scene door tests still passed, because none of them reads what
    /// startup does. A region that ships no source answers the pin's no-module
    /// returns on all four URL calls (`LSLSystemAPI.cs` at Pin10
    /// `7dbaf74dd6`), which is the state Q369 left the instant-message door in and
    /// the one this test exists to end.
    ///
    /// The mutations this reddens are the install's own: its deletion, its move
    /// below `region_scripts::start_loaded_scripts(` so the first started item's
    /// first drive boxes a session with no bridge, and a build or a warning below
    /// the install so the reason printed is for a module the region never built.
    #[test]
    fn stage_environment_installs_the_url_source_before_the_walk() {
        fn squash(text: &str) -> String {
            text.chars().filter(|c| !c.is_whitespace()).collect()
        }
        let source = include_str!("startup.rs");

        // The stage's own text, from its signature to its close: the first brace
        // at column zero, the way the two witnesses above read it.
        let (_, below) = source
            .split_once("async fn stage_environment(")
            .expect("stage_environment");
        let close = below.find("\n}\n").expect("the stage's close");
        let stage = &below[..close + 3];

        let at = |needle: &str, why: &str| {
            stage
                .find(needle)
                .unwrap_or_else(|| panic!("the stage does not {why}"))
        };
        let warn_at = at("warn_url_module_off(", "say why the URL module is off");
        let build_at = at("lsl_http::UrlModule::new(", "build the URL module");
        let install_at = at("frame.set_url_source(", "install the URL source");
        let walk_at = at(
            "region_scripts::start_loaded_scripts(",
            "start the script walk",
        );
        assert!(
            warn_at < build_at,
            "the stage builds the URL module before it prints the reason the gate \
             refused, so the operator's one line describes a module the region \
             never built"
        );
        assert!(
            build_at < install_at,
            "the stage installs a URL source it did not build from the config's \
             module, so the bridge the scripts reach is not the one `Initialise` \
             gates (`UrlModule.cs` 119-169 at Pin10 `7dbaf74dd6`)"
        );
        assert!(
            install_at < walk_at,
            "the URL source is installed after the script walk starts, so the \
             first started item's first drive boxes its session with no bridge and \
             the region ships the pin's no-module returns on every URL call"
        );

        // The installed source is the module built above and nothing else: a
        // second `UrlModule::new` further down would install one and leave the
        // other to the config's own bounds, and the two would disagree about
        // whether the region has a URL module at all.
        let squashed = squash(stage);
        assert!(
            squashed.contains("RegionUrlSource::new(Arc::new(Mutex::new(module)))"),
            "the stage does not wrap the module it built in the source the frame \
             holds, so `set_url_source` receives something else"
        );
        assert!(
            squashed.contains("frame.set_url_source(Arc::new(source))"),
            "the stage does not hand the built source to the frame as a strong \
             holder, so the bridge dies with the stage and every session boxes \
             the nil door"
        );
        assert_eq!(
            squashed.matches("UrlModule::new(").count(),
            1,
            "the stage builds more than one URL module, so which one the scripts \
             reach depends on the order of two statements"
        );
    }

    /// A `MakeWriter` collecting everything the subscriber formats, as
    /// `terrain_save.rs`'s capture harness does, so the warning is an observed
    /// fact and not a claim about a callsite.
    #[derive(Clone)]
    struct CapturedLines(Arc<std::sync::Mutex<Vec<u8>>>);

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

    /// The lines [`warn_url_module_off`] writes for one config, under this
    /// thread's own subscriber and this thread alone.
    fn warned(config: &ferroan_region::lsl_http::UrlConfig) -> Vec<String> {
        let lines = Arc::new(std::sync::Mutex::new(Vec::<u8>::new()));
        let subscriber = tracing_subscriber::fmt()
            .with_writer(CapturedLines(Arc::clone(&lines)))
            .finish();
        let _guard = ferroan_testkit::log_capture::set_default(subscriber);
        warn_url_module_off(config);
        String::from_utf8_lossy(&lines.lock().unwrap_or_else(|poison| poison.into_inner()))
            .lines()
            .map(str::to_owned)
            .collect()
    }

    /// Q844a: each of the three gates that refuses leaves the operator the pin's
    /// own line, and a module the gate let through leaves nothing.
    ///
    /// `UrlModule.Initialise` logs `[URL MODULE]: ` followed by `m_ErrorStr` at
    /// 141, 148 and 156 (`UrlModule.cs` at Pin10 `7dbaf74dd6`), before
    /// `AddRegion` registers the module and so long before a script asks. What
    /// this witnesses is the whole chain the review found missing — the ini's
    /// shape, the text [`ferroan_region::config::url_settings`] and
    /// [`ferroan_region::config::settle_url_host`] store for it, and
    /// [`warn_url_module_off`] printing that text — rather than the text alone,
    /// which `config.rs`'s fixture test already pins.
    #[tokio::test]
    async fn each_url_refusal_warns_once_and_an_enabled_module_never_warns() {
        // The gate's DNS half runs over the module's own [`LoopbackDns`], which
        // answers `127.0.0.1` — the pin's literal-address arm of
        // `Util.GetHostFromDNS` (`Util.cs` 1783-1789) — and the pin's null for
        // every other name, which is what 152-158's refusal follows.
        let parse = |text: &str| {
            ferroan_config::Config::parse(text)
                .unwrap_or_else(|error| panic!("the ini parses: {error}"))
        };
        for (id, ini, want) in [
            (
                "network-missing",
                "[GridService]\nGridServerURI=x\n",
                "[Network] configuration missing, HTTP listener for LSL disabled",
            ),
            (
                "host-unset",
                "[Network]\nshard=OpenSim\n",
                "ExternalHostNameForLSL not defined in configuration, HTTP listener \
                 for LSL disabled",
            ),
            (
                "unresolved",
                "[Network]\nExternalHostNameForLSL=no-such-host.invalid\n",
                "Could not resolve ExternalHostNameForLSL, HTTP listener for LSL \
                 disabled",
            ),
            (
                "enabled",
                "[Network]\nExternalHostNameForLSL=127.0.0.1\n",
                "",
            ),
        ] {
            let mut settings = ferroan_region::config::url_settings(&parse(ini), 9000)
                .unwrap_or_else(|error| panic!("{id}: {error}"));
            ferroan_region::config::settle_url_host(&mut settings, &LoopbackDns)
                .await
                .unwrap_or_else(|error| panic!("{id}: {error}"));
            assert_eq!(
                settings.config.enabled,
                want.is_empty(),
                "{id}: the gate's verdict is what decides the warning"
            );
            let lines = warned(&settings.config);
            if want.is_empty() {
                assert!(
                    lines.is_empty(),
                    "{id}: an enabled module wrote {} which is not the pin's 160-161",
                    lines.join(" / ")
                );
                continue;
            }
            assert_eq!(
                settings.config.error, want,
                "{id}: the stored text is the pin's own"
            );
            assert_eq!(
                lines.len(),
                1,
                "{id}: 141, 148 and 156 each log once, so the operator gets one \
                 line and not one per script that asks; got {:?}",
                lines
            );
            assert!(
                lines[0].contains(&format!("[URL MODULE]: {want}")),
                "{id}: the pin's prefix and its text, got {:?}",
                lines[0]
            );
        }
    }
}
