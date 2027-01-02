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
//   Source/Phlox.ScriptEngine/PhloxEngine.cs,
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs.
// Also cited, under its own notice (MPL-2.0):
//   Source/Phlox.ScriptEngine/WallclockZone.cs,
//   Source/Phlox.ScriptEngine/PhloxListenManager.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/PhloxEngine.cs
//   Source/OpenSim.ApplicationPlugins.RegionModulesController/RegionModulesControllerPlugin.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/Phlox.ScriptEngine/WallclockZone.cs
//   Source/Phlox.ScriptEngine/PhloxListenManager.cs
//   Source/OpenSim.Region.CoreModules/Scripting/DynamicTexture/DynamicTextureModule.cs
//   Source/OpenSim.ApplicationPlugins.RemoteController/RemoteAdminPlugin.cs
//   Source/OpenSim.Region.ScriptEngine.Shared/Api/OSSL_Api.cs
//   Source/OpenSim.Region.CoreModules/Avatar/Attachments/AttachmentsModule.cs
//   Source/OpenSim.Region.CoreModules/World/Terrain/TerrainModule.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Opening a region's frame: `TerrainFrame`'s constructors, the
//! scene they build, and the inboxes the region's workers take and
//! hand back.
//!
//! Q795a moved this run of `impl TerrainFrame` out of
//! `crate::frame` with no edit to any body, so a feature that
//! edits one of these lands here and not in `frame.rs`. A merge
//! that changes one of these bodies lands its change here, as the
//! one that brought this file up to date did; see
//! [docs/found/Q795.md](../../../../docs/found/Q795.md) for the
//! measurement behind the split and for the rest of the map.

use super::*;

use ferroan_scripting::{ListenLimits, ListenManager};

impl TerrainFrame {
    /// Precomputes land packets on the frame thread, then returns.
    pub fn start(map: Heightmap) -> Result<Self, TerrainError> {
        Self::start_region(Some(map), None)
    }

    /// Tick and store login poses when the region has no heightmap.
    pub fn start_without_map() -> Result<Self, TerrainError> {
        Self::start_region(None, None)
    }

    /// Start the frame with its immutable startup parcel map.
    pub fn start_region(
        map: Option<Heightmap>,
        parcels: Option<crate::parcels::ParcelMap>,
    ) -> Result<Self, TerrainError> {
        Self::with_object_settings(
            map,
            parcels,
            Arc::default(),
            None,
            PhysicsScaleLimits::default(),
            true,
            true,
            String::new(),
            default_jolt_config()?,
        )
    }

    /// Admit this region's restored groups before the first avatar can attach.
    pub fn with_objects(
        map: Option<Heightmap>,
        groups: Arc<Vec<ObjectGroup>>,
        limits: Option<PrimScaleLimits>,
    ) -> Result<Self, TerrainError> {
        Self::with_object_settings(
            map,
            None,
            groups,
            limits,
            PhysicsScaleLimits::default(),
            true,
            true,
            String::new(),
            default_jolt_config()?,
        )
    }

    /// Use the region's configured scale limits, CollidablePrims setting,
    /// viewer-object cache and ini. `region_name` is the region's name for the
    /// wind module's console text and logs (`m_scene.Name`). `config` is
    /// passed to `Physics::start`, so `[Jolt]` keys and the warning for a
    /// `[Startup] physics` other than `Jolt` apply here.
    /// `viewer_objects_cache` is the region's already parsed
    /// `[ClientStack.LindenUDP] SupportViewerObjectsCache`. Absent means on.
    /// Ordinary startup does not place the stock drop box.
    #[allow(clippy::too_many_arguments)]
    pub fn with_object_settings(
        map: Option<Heightmap>,
        parcels: Option<crate::parcels::ParcelMap>,
        groups: Arc<Vec<ObjectGroup>>,
        limits: Option<PrimScaleLimits>,
        physics: PhysicsScaleLimits,
        collidable_prims: bool,
        viewer_objects_cache: bool,
        region_name: String,
        config: Config,
    ) -> Result<Self, TerrainError> {
        Self::open_scene(
            map,
            parcels,
            groups,
            limits,
            physics,
            collidable_prims,
            viewer_objects_cache,
            region_name,
            FramePhysics {
                config,
                stock_heartbeat: None,
            },
            false,
        )
    }

    /// [`Self::with_object_settings`] for the region's own ini, which is the one
    /// config whose `[Startup] physics` selects a pose owner (Q153c).
    ///
    /// The region's `main` calls this and every other door here hands a config a
    /// test built. [`crate::frame::default_jolt_config`] already carries
    /// `physics = Jolt`, because that is the production default, so a door that
    /// read the key without knowing where the config came from would move every
    /// frame in the workspace onto Jolt characters and change the evidence of
    /// every row that stepped the stand-in. D38's default stays the stand-in, and
    /// the switch is the operator's to throw through the ini.
    #[allow(clippy::too_many_arguments)]
    pub fn with_region_ini(
        map: Option<Heightmap>,
        parcels: Option<crate::parcels::ParcelMap>,
        groups: Arc<Vec<ObjectGroup>>,
        limits: Option<PrimScaleLimits>,
        physics: PhysicsScaleLimits,
        collidable_prims: bool,
        viewer_objects_cache: bool,
        region_name: String,
        config: Config,
    ) -> Result<Self, TerrainError> {
        Self::open_scene(
            map,
            parcels,
            groups,
            limits,
            physics,
            collidable_prims,
            viewer_objects_cache,
            region_name,
            FramePhysics {
                config,
                stock_heartbeat: None,
            },
            true,
        )
    }

    /// The stock drop scenario. The frame's reply carries that box. Ordinary
    /// [`Self::start`] does not call this.
    #[cfg(test)]
    pub(crate) fn start_stock_drop(heartbeat_seconds: f32) -> Result<Self, TerrainError> {
        Self::open_scene(
            None,
            None,
            Arc::default(),
            None,
            PhysicsScaleLimits::default(),
            true,
            true,
            String::new(),
            FramePhysics {
                config: default_jolt_config()?,
                stock_heartbeat: Some(heartbeat_seconds),
            },
            false,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn open_scene(
        map: Option<Heightmap>,
        mut parcels: Option<crate::parcels::ParcelMap>,
        groups: Arc<Vec<ObjectGroup>>,
        limits: Option<PrimScaleLimits>,
        physics: PhysicsScaleLimits,
        collidable_prims: bool,
        viewer_objects_cache: bool,
        region_name: String,
        frame_physics: FramePhysics,
        region_ini: bool,
    ) -> Result<Self, TerrainError> {
        // `ForceUpdateLandInfo` stores the bounding box before the first encode.
        if let Some(parcels) = parcels.as_mut() {
            parcels.update_geometry(map.as_ref());
        }
        // The wind module reads the region ini while the scene opens, as
        // `WindModule.Initialise` and `AddRegion` run there: the gates, the
        // plugin discovery and the volume store come up before the first tick,
        // and the region name is the console and log text (`m_scene.Name`).
        let wind = crate::wind::WindModule::new(&frame_physics.config, region_name, None);
        let parcels = parcels.map(Arc::new);
        // `PhloxEngine.Initialise` (`PhloxEngine.cs` 248–251) reads the gate
        // from the region's config before anything runs; a value the gate
        // refuses throws out of the module's `Initialise`, and the region
        // does not start (`RegionModulesControllerPlugin.cs` 401, no catch).
        let ossl = Arc::new(OsslGate::new(&frame_physics.config)?);
        // `Scene.cs` 948: `SceneGridInfo = new GridInfo(config,
        // RegionInfo.ServerURI)`. The frame resolves the config side here,
        // with an empty server URI: the region's own resolution — the pin's
        // `RegionInfo.ServerURI` — arrives through `Request::SetGridInfo`
        // before logins (`crates/ferroan-region/src/main.rs`), and this one
        // is what a frame nobody installed answers from. The DNS step the
        // pin's constructor runs is not ported, as `grid_info.rs` records.
        let grid = crate::grid_info::GridInfo::from_config(&frame_physics.config, "");
        // The `[GridInfoService]` snapshot the two config-reading grid
        // getters answer from (Q544).
        let grid_service = frame_physics
            .config
            .keys("GridInfoService")
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
            .collect();
        // `PhloxEngine.Initialise` (`PhloxEngine.cs` 248–251, 304, 307, 310,
        // 311) reads the engine's anti-abuse switches beside the gate, in the
        // same throw-on-a-bad-boolean shape (Q348). Ferroan reads the four its
        // own rows implement; the pin reads nine and the other five gate
        // slowdowns it has and this port does not.
        let throttles = EngineThrottles::from_config(&frame_physics.config)?;
        // `PhloxEngine.Initialise` (`PhloxEngine.cs` 279-285) reads the
        // `[Chat]` distances beside the gate and the throttles, and a
        // `GetInt` throw there fails region startup the same way (Q460).
        // The read resolves the environment strings `llGetEnv` answers; the
        // grid name and the `[GridInfoService]` texts come with it.
        let sim_env = crate::simulator_data::SimulatorEnv::from_config(&frame_physics.config)?;
        // `Scene.m_update_terrain` (`Scene.cs` 388, 1158): the terrain tick's
        // period, read from the region's config before the first frame, as
        // the scene constructor reads it. A value the frame test cannot divide
        // by stops the open, as the backup interval does (Q382).
        let update_terrain = terrain_interval(&frame_physics.config)?;
        // `Scene.m_update_temp_cleaning` (`Scene.cs` 391, 1159 at Pin10): the
        // temporary sweep's period, read in the pin's own `[Startup]` block one
        // line below the terrain one (1158). A value the frame test cannot
        // divide by stops the open, as the terrain interval above does (Q849).
        let update_temp_cleaning = temp_cleaning_interval(&frame_physics.config)?;
        // The notecard knobs (Q375): `NotecardThrottle`, `NotecardPause` and
        // `NotecardCache` beside the gate's, and the line cap the pin reads
        // lazily on the first read (`LSLSystemAPI.cs` 466-485 at Pin10) —
        // Ferroan resolves it here, once per scene open, as it resolves
        // `GetWallclockTimeZone` below. A value the pin's Nini reads throw
        // on stops the open instead of the first call.
        let notecard_cfg = NotecardConfig::from_config(&frame_physics.config)?;
        // The miss shouts' `ChatSleep` gate, the engine throttles' own
        // reading of the same key the pin's `ChatSleep` checks.
        let chat_throttle = throttles.chat_throttle;
        // `HttpInFlightThrottle` (Q372): the back-pressure `llHTTPRequest`
        // runs under — the frame's own reading of the engine's third switch,
        // the script thread's engine state carrying no copy of it.
        let http_in_flight_throttle = throttles.http_in_flight_throttle;
        // `LinkMessageThrottle` (P4.23/Q275): the switch the linked message's
        // back-pressure walks under, read the same way as the one above.
        let link_message_throttle = throttles.link_message_throttle;
        // `[Network] shard` (Q372): the `X-SecondLife-Shard` header's value.
        // The pin reads it per call through Nini's `GetString` with the
        // default "OpenSim" (`LSLSystemAPI.cs` 15317 at Pin10); Ferroan
        // resolves it once per scene open like every other config value here.
        // An absent key takes the default, and a present-empty value stays
        // empty, as Nini's does.
        let http_shard = frame_physics
            .config
            .get("Network", "shard")
            .unwrap_or("OpenSim")
            .to_owned();
        // `WallclockTimeZone` (`LSLSystemAPI.cs` 1895-1910 at Pin10):
        // `GetWallclockTimeZone` from `[InWorldz.Phlox]`, else the same key
        // from `[YEngine]`, else UTC — the pin reads it once per script API
        // life and caches it, and Ferroan resolves it here, once per scene
        // open. An unknown id is UTC with the pin's warning
        // (`WallclockZone.cs` 38-40): the pin warns once per id for the
        // life of the process, Ferroan once per open — the warning is
        // server-log text either way, and docs/found/Q510.md records the
        // difference.
        let zone_id = frame_physics
            .config
            .get("InWorldz.Phlox", "GetWallclockTimeZone")
            .or_else(|| frame_physics.config.get("YEngine", "GetWallclockTimeZone"))
            .unwrap_or("")
            .to_owned();
        let wallclock_zone = match lookup_zone(&zone_id) {
            ZoneLookup::Known(zone) => Some(zone),
            ZoneLookup::Unknown => {
                log::warn!(
                    "ferroan-scene: GetWallclockTimeZone '{zone_id}' is not a known time zone; llGetWallclock uses UTC"
                );
                None
            }
            ZoneLookup::Empty => None,
        };
        // The wall-clock verification cell (Q510), shared with the frame's
        // handle so a test injects the pin's `WallclockUtcNow` instant.
        let wall_override = Arc::new(Mutex::new(None));
        // The collision-sound clock cell (Q611), the same shape for the two
        // throttle windows the pin reads off its boot-based clocks.
        let collision_clock = Arc::new(Mutex::new(None));
        // The attached-sound seam's record sink (Q612's first-pass review,
        // check 4), shared with the frame's handle so a test reads back the
        // six arguments the attached call site passed while the body is
        // Q613's. Tests only: the production build has no field to fill.
        #[cfg(test)]
        let attached_seam = Arc::new(Mutex::new(Vec::new()));
        let cast_refused_logs = Arc::new(Mutex::new(HashMap::new()));
        let has_map = map.is_some();
        let (tx, rx) = mpsc::channel();
        let (inbound, inbound_rx) = mpsc::sync_channel(SCENE_INBOUND);
        let (ready_tx, ready_rx) = mpsc::channel();
        let wake = Arc::new(AtomicBool::new(false));
        let frame_wake = Arc::clone(&wake);
        let board = AvatarBoard::default();
        let local_ids = Arc::new(LocalIds::default());
        // The region's actor counter (Q981's fix round), beside the local id
        // space and for the same reason: one region-wide identity the frame
        // thread hands out and every presence's body holds. The handle needs
        // nothing of it, because the handle never builds a presence.
        let actor_serials = Arc::new(ActorSerials::default());
        let objects = Arc::new(StoredScene::admit(
            groups,
            limits,
            physics,
            collidable_prims,
            viewer_objects_cache,
            || local_ids.allocate(),
        ));
        // The region's local dynamic-texture assets (Q604), shared with the
        // handle so the region's `GetTexture` binding reads what the scene
        // caches.
        let dynamic_assets = Arc::new(crate::dynamic_texture::DynamicTextureAssets::new());
        let watch = Arc::new(ChildWatch::new());
        // Culling stays off until `set_interest`. The cache flag is the same
        // value admission already used, so a disabled region cache sends full
        // updates before the region replaces both settings.
        let interest = crate::culling::settings(
            false,
            viewer_objects_cache,
            crate::culling::DEFAULT_REPRIORITIZATION_INTERVAL_MS,
            crate::culling::MIN_REPRIORITIZATION_DISTANCE,
        );
        let time_dilation = Arc::new(AtomicU32::new(1.0f32.to_bits()));
        // The region's frame health (Q805), shared with the handle so a query
        // outside the frame thread reads the stamps the loop writes without
        // waiting on a frame, the shape `stats` and `time_dilation` already use.
        let health = Arc::new(crate::frame_health::FrameHealth::new());
        // The live god flags (Q858 FIX 3 and FIX 4), one value shared with the
        // handle for exactly the reason `health` is: the frame thread writes
        // this at attach, toggle and departure and the region reads it off the
        // handle for the god-mark pre-check and the group profile override, and
        // D39 keeps the scene on that thread, so the handle's copy is the only
        // one the region can reach. Two `LiveGodFlags::new()` calls here would
        // be two maps that never meet — the region would read `None` for every
        // agent and refuse every god mark and every override, and no test in
        // either crate would see it, since the scene's own tests read the scene
        // and the region's read the handle.
        let live_god_flags = crate::frame::LiveGodFlags::new();
        // The live outfit map (Q917 FIX 1), for exactly the reason `health` and
        // `live_god_flags` are: the frame thread folds every viewer's
        // `AgentIsNowWearing` into it and the region's circuits read it back for
        // the four-second wearables reply, which their own serve task sends and
        // which never sees the `Scene`. One value, built here and cloned into
        // both; two `OutfitWindow::new()` calls would be two maps that never
        // meet, and the circuit would reply with the list its viewer arrived in
        // for the rest of the session.
        let outfit_window = crate::outfit_window::OutfitWindow::new();
        // The same one value, built here and cloned into both, for the same
        // reason and the same trap (Q917 FIX 6): the scene raises this count as
        // it hands a row write to the region's save worker and that worker lowers
        // it once the row is written, and the region's login read waits on it. Two
        // `PendingWrites::new()` calls would be two counts that never meet, and a
        // login waiting on one would be released by a write the other never saw.
        let pending_writes = crate::pending_writes::PendingWrites::new();
        let (backup_tx, backup_rx) = backup_channel();
        let (take_tx, take_rx) = take_channel();
        let (buy_tx, buy_rx) = buy_channel();
        let (set_home_tx, set_home_rx) = set_home_channel();
        let (notecard_asset_tx, notecard_asset_rx) =
            tokio::sync::mpsc::channel(NOTECARD_ASSET_JOBS);
        let (landmark_tx, landmark_rx) =
            tokio::sync::mpsc::channel(crate::inventory_edits::LANDMARK_JOBS);
        let (inventory_rez_tx, inventory_rez_rx) = tokio::sync::mpsc::channel(INVENTORY_REZ_JOBS);
        let (rez_new_script_tx, rez_new_script_rx) =
            tokio::sync::mpsc::channel(REZ_NEW_SCRIPT_JOBS);
        let (script_rez_tx, script_rez_rx) = script_rez_channel();
        let (settings_save_tx, settings_save_rx) = crate::environment_door::settings_save_channel();
        let (environment_store_tx, environment_store_rx) =
            crate::environment_door::environment_store_channel();
        let (estate_write_tx, estate_write_rx) = crate::estate_write::estate_write_channel();
        let oar_wires = oar_objects::oar_objects_wires();
        let (give_tx, give_rx) = tokio::sync::mpsc::channel(GIVE_JOBS);
        let (remote_load_tx, remote_load_rx) = tokio::sync::mpsc::channel(REMOTE_LOAD_JOBS);
        let (response_tx, response_rx) = tokio::sync::mpsc::channel(RESPONSE_JOBS);
        let (inventory_op_tx, inventory_op_rx) = tokio::sync::mpsc::channel(INVENTORY_OP_JOBS);
        // The `region.inventory-op-jobs` count (Q854, extended by Q855, Q911,
        // Q912, Q915 and Q929): moves, removals, creations, folder operations,
        // the three viewer edits, the task items a viewer drags out of an
        // object's contents and the two gesture toggles admitted and not yet
        // answered, reserved by the ten doors — `inventory_move_items`,
        // `inventory_remove_items`, `inventory_create_item`,
        // `inventory_folder_op`, `inventory_update_items`,
        // `inventory_copy_items`, `inventory_link_items`,
        // `scene_task_inventory_move`, `activate_gestures` and
        // `deactivate_gestures` — each on the thread that posted it, and freed
        // when the frame applies a job's last delivery, or by the worker where
        // the job has no delivery to apply. Q915's door runs on this same
        // thread and holds the sender and the count on `Scene` beside the
        // scene's other worker queues, so all admissions count against one
        // bound and one channel; its job always has a delivery to apply,
        // because 711-715's reply rides whatever the add answered.
        let inventory_op_waiting = Arc::new(AtomicUsize::new(0));
        let (save_tx, save_rx) = appearance_channel();
        let (delete_tx, delete_rx) = item_delete_channel();
        let (attachment_save_tx, attachment_save_rx) = attachment_save_channel();
        let (terrain_tx, terrain_rx) = terrain_channel();
        let (terrain_decode_tx, terrain_decode_rx) = terrain_decode_channel();
        let take_waiting = Arc::new(AtomicUsize::new(0));
        let buy_waiting = Arc::new(AtomicUsize::new(0));
        let set_home_waiting = Arc::new(AtomicUsize::new(0));
        let (notecard_tx, notecard_rx) = tokio::sync::mpsc::channel(NOTECARD_JOBS);
        let notecard_waiting = Arc::new(AtomicUsize::new(0));
        // Q939's asset-transfer read queue, its own for the reason
        // `docs/limits/region.transfer-jobs.md` records: a second producer on
        // the notecard queue would stale that row's arithmetic, which D-Q790
        // puts out of this row's reach. The item read and the asset read share
        // one queue because both are one viewer's open transfer and the pin
        // bounds neither.
        let (transfer_tx, transfer_rx) = tokio::sync::mpsc::channel(TRANSFER_JOBS);
        let transfer_waiting = Arc::new(AtomicUsize::new(0));
        let (account_tx, account_rx) = tokio::sync::mpsc::channel(ACCOUNT_JOBS);
        // Q368's owner-identity queue, its own and not the account queue's for
        // the reason `docs/limits/region.owner-name-jobs.md` records: a second
        // producer on `ACCOUNT_JOBS`' queue would stale that row's arithmetic,
        // which D-Q790 puts out of this row's reach.
        let (owner_name_tx, owner_name_rx) = tokio::sync::mpsc::channel(OWNER_NAME_JOBS);
        // Q876's group-powers revalidation queue, its own for the reason
        // `docs/limits/region.group-powers-jobs.md` records: a second producer on
        // another queue would stale that row's arithmetic, which D-Q790 puts out
        // of this row's reach.
        let (group_powers_tx, group_powers_rx) =
            tokio::sync::mpsc::channel(crate::group_powers::GROUP_POWERS_JOBS);
        let name_places = Arc::new(AtomicUsize::new(0));
        let name_waiters = Arc::new(AtomicUsize::new(0));
        let name_entered = Arc::new(AtomicUsize::new(0));
        let (cross_tx, cross_rx) = cross_channel();
        // Resolved once, so the scene and the handle's `#[cfg(test)]` copy hold
        // one value and not two answers to one question. The scene moves to the
        // frame thread below and D39 keeps it there, so the handle's copy is the
        // only way a test can read what this door decided.
        let selection = physics_selection::select(region_ini, &frame_physics.config);
        let pose_owner = selection.owner;
        // Q909's fourth item: the per-step physics record, off unless the
        // region's own ini asks for it. The same door and the same `region_ini`
        // gate as [`physics_selection::select`] above, and for the same
        // reason: a rig that hands this door a config it built must not be able
        // to switch a region's readout on.
        let physics_step_log = character::step_log_from(region_ini, &frame_physics.config);
        // Q842c: the line is the decision's own name, so a region that logs it
        // is a region on Jolt characters and one on the stand-in logs nothing.
        // Q924 left the bytes alone and narrowed when they are written: the line
        // names the value `Jolt`, so a region that reached the characters on
        // `ubODE` or `BulletSim` would log a claim about its own ini that is not
        // what the ini says, and `select` hands the line out for `Jolt` alone.
        // The live harness reads it back as the Ferroan side of a `--physics
        // jolt` run; `require_jolt_physics` beside it covers the C# region,
        // whose module logs a line of its own.
        if let Some(line) = selection.line {
            tracing::info!("{line}");
        }
        // Q924: a value of the Ferroan-own key Ferroan will not guess at. The
        // warning names the key and the one value it acts on, so a misspelling
        // is loud at the start and not silent for a whole release.
        if let Some(warning) = physics_selection::operator_warning(selection.operator) {
            tracing::warn!("{warning}");
        }
        // Q830: the line the harness reads back. Here and not inside `select`,
        // because `select` is also what every rig calls and a rig's frame must
        // not write a region's readout.
        pose_owner.log_resolved(region_ini, selection.operator);
        // Q368's production dialog door: the seat registry the frame fills as
        // viewers attach and empties as they leave, and the door that writes
        // the family's four sends to the seated viewer's own feed. Every scene
        // opens with one, the way it opens with a listen manager and a grid;
        // a test that wants the pin's null-module stance takes it back out
        // through `set_dialog_door`, and an avatar the region holds no viewer
        // for is the pin's null-client case whatever the door is.
        let (dialog_seats, dialog_door) = crate::dialog_seats::production();
        let scene = Scene {
            presences: HashMap::new(),
            viewers: HashMap::new(),
            pending_attachments: HashMap::new(),
            now_wearing: outfit_window.clone(),
            board: board.clone(),
            local_ids: Arc::clone(&local_ids),
            actor_serials: Arc::clone(&actor_serials),
            watch: Arc::clone(&watch),
            parcels: parcels.clone(),
            parcel_out: None,
            parcel_region: crate::parcels::ParcelRegion::default(),
            ban_lines: scene_ban_enforcement::BanLines::default(),
            give_out: None,
            script_out: None,
            script_engines_wanted: None,
            server_teleport_out: None,
            im_region_id: Uuid::nil(),
            im_parent_estate_id: inventory_transfer::DEFAULT_PARENT_ESTATE_ID,
            stats_region_flags: 0,
            external_hostname: String::new(),
            money: crate::money::MoneyModule::default(),
            land_validate_listeners: Vec::new(),
            land_buy_listeners: Vec::new(),
            dwell_module: false,
            lure_module: false,
            prim_limits_module: false,
            region_handle: 0,
            world_map: crate::map_refresh::WorldMapModule::default(),
            environment: None,
            viewer_delivery: None,
            map_regen: crate::map_refresh::MapRegenCooldown::default(),
            maptile_regenerations: 0,
            region_info: crate::region_info::RegionInfoModel::default(),
            estate_base: None,
            terrain: crate::terrain_handshake::TerrainSettings::default(),
            handshake_builder: None,
            xfer: crate::xfer::XferModule::new(),
            task_inventory_files: HashMap::new(),
            task_inventory_bytes: 0,
            parcel_info: crate::parcels::info::ParcelInfoCache::default(),
            sim_env,
            sim_geo: crate::simulator_data::SimulatorGeo::default(),
            sim_grid: None,
            frame_count: 0,
            unix_start: 0,
            scripts_enabled: true,
            ossl: Arc::clone(&ossl),
            url_source: None,
            grid,
            grid_service,
            npc: crate::npc::NpcModule::default(),
            npcs: HashMap::new(),
            npc_attachments: None,
            attachments: crate::attachments::AttachmentsModule::default(),
            extra_settings: HashMap::new(),
            bots: crate::bot::BotSession::new(),
            nav_poll_next: Instant::now() + Duration::from_millis(crate::bot::NAV_POLL_INTERVAL_MS),
            pending_transfers: HashMap::new(),
            next_transfer_call: 0,
            default_landing: DEFAULT_NPC_LANDING,
            groups: Arc::clone(&objects.groups),
            parcel_seq: HashMap::new(),
            access_transactions: HashMap::new(),
            objects: Arc::clone(&objects),
            dynamic_assets: Arc::clone(&dynamic_assets),
            dynamic_updaters: HashMap::new(),
            dynamic_seq: 0,
            fly_slow: false,
            allow_god_functions: false,
            legacy_sit_offsets: true,
            sit_claims: HashMap::new(),
            use_trash_on_delete: true,
            interest,
            water_height: rez::DEFAULT_WATER_HEIGHT,
            telehub_object: Uuid::nil(),
            spawn_points: Vec::new(),
            water_pending: None,
            inertia_pending: Vec::new(),
            pending_script_brushes: Vec::new(),
            #[cfg(test)]
            inertia_forwarded: Vec::new(),
            #[cfg(test)]
            float_on_water_forwarded: Vec::new(),
            #[cfg(test)]
            vehicle_forwarded: Vec::new(),
            #[cfg(test)]
            move_forwarded: Vec::new(),
            #[cfg(test)]
            hover_forwarded: Vec::new(),
            #[cfg(test)]
            buoyancy_forwarded: Vec::new(),
            #[cfg(test)]
            push_forwarded: Vec::new(),
            allow_damage: false,
            damage_listener: None,
            allow_land_resell: true,
            allow_land_join_divide: true,
            permission_mode: PermissionMode::Enforce,
            group_powers: HashMap::new(),
            group_powers_generation: 0,
            remote_data: None,
            // `PhloxEngine.Initialise` reads the caps and the chat ranges from
            // the region's config before the engine runs
            // (`PhloxEngine.cs` 279-290), and the manager takes them in its
            // constructor (`PhloxListenManager.cs` 201-215).
            listens: ListenManager::new(ListenLimits::from_config(&frame_physics.config)),
            http_request: None,
            http_shard,
            http_in_flight_throttle,
            link_message_throttle,
            instant_message: None,
            off_region_send: None,
            experience_door: None,
            experience_batch: super::scene_estate_experiences::ExperienceBatch::default(),
            experience_allowed: None,
            // Q721's review FIX 1: the pin's `AddRegion` (70-71) returns before
            // the parcel subscription at 75 when `[Experience] Enabled` is not
            // the literal "true", so the frame starts unsubscribed and the
            // region installs it through `set_experience_module`.
            experience_module: false,
            experience_denials: std::collections::VecDeque::new(),
            experience_denial_items: std::collections::HashSet::new(),
            // Q666's hand-off seat: the frame's own request channel, so a door
            // can post the pin's callback answer back onto this loop.
            frame_tx: tx.clone(),
            dialog_door: Some(dialog_door),
            dialog_seats,
            chat_sink: None,
            rez_follow: Mutex::new(Vec::new()),
            #[cfg(test)]
            rez_follow_hold: false,
            physics_enabled: true,
            held_rays: Vec::new(),
            camera_supported: false,
            camera_out: Vec::new(),
            camera_waiting: Vec::new(),
            sit_out: Vec::new(),
            sit_waiting: Vec::new(),
            physics_sit_gate: false,
            physics_placed: HashMap::new(),
            physics_gate_uncertain: std::collections::BTreeSet::new(),
            held_bodies: Vec::new(),
            #[cfg(test)]
            pending_rays: 0,
            #[cfg(test)]
            held_answered_pose: None,
            time_dilation: Arc::clone(&time_dilation),
            health: Arc::clone(&health),
            live_god_flags: live_god_flags.clone(),
            script_rez_tx,
            settings_save_tx,
            environment_store_tx,
            estate_write_tx,
            oar_objects: oar_objects::OarObjectDriver::new(
                oar_wires.jobs_tx,
                oar_wires.events_rx,
                Arc::clone(&oar_wires.state),
            ),
            script_rez_die_at_edge: AtomicBool::new(false),
            backup: crate::persist::BackupPolicy {
                use_backup: false,
                periodic: false,
                ..crate::persist::BackupPolicy::default()
            },
            backup_tx: backup_tx.clone(),
            _backup_hold: None,
            backup_stopped: false,
            land_queue: crate::persist::LandQueue::default(),
            oar_parcels: std::collections::VecDeque::default(),
            terrain_modify: Arc::new(Mutex::new(())),
            next_modify_terrain: None,
            baked: None,
            pending_height_mutation: None,
            pending_terrain_install: None,
            terrain_flush_stamps: Vec::new(),
            update_terrain_every_n_frames: update_terrain,
            // `Scene.m_update_temp_cleaning` (`Scene.cs` 391, 1159 at Pin10):
            // the temporary sweep's period, the read above. The pin counts frames
            // with it and its name says seconds; Ferroan does the same with the
            // validated figure (`temp_cleaning_interval`, Q849).
            update_temp_cleaning_every_n_frames: update_temp_cleaning,
            terrain_tx,
            _terrain_hold: None,
            terrain_upload: None,
            terrain_xfer_ids: crate::xfer_upload::XferIdSource::default(),
            terrain_decode_tx,
            _terrain_decode_hold: None,
            take_tx: take_tx.clone(),
            _take_hold: None,
            take_waiting: Arc::clone(&take_waiting),
            attach_copy_waits: HashMap::new(),
            task_move_waits: HashMap::new(),
            buy_tx,
            _buy_hold: None,
            buy_waiting: Arc::clone(&buy_waiting),
            set_home_tx,
            _set_home_hold: None,
            set_home_waiting: Arc::clone(&set_home_waiting),
            // Q912's three admissions and Q915's task move run on this thread
            // and not on the circuit task's, so the scene holds the worker's
            // sender beside the take's and the buy's. It is a clone of what
            // `TerrainFrame` holds below; the bound's counter is not, because
            // those doors reserve a place on the posting thread and not here —
            // Q915's reserves out of `inventory_op_waiting`, cloned below.
            inventory_op_tx: inventory_op_tx.clone(),
            notecard_tx: notecard_tx.clone(),
            _notecard_hold: None,
            notecard_waiting: Arc::clone(&notecard_waiting),
            inventory_op_waiting: Arc::clone(&inventory_op_waiting),
            transfer_tx: transfer_tx.clone(),
            _transfer_hold: None,
            transfer_waiting: Arc::clone(&transfer_waiting),
            transfers: HashMap::new(),
            notecard_cfg,
            chat_throttle,
            notecard_cache: NotecardCache::new(),
            scene_reply_slot: None,
            pending_sync_reply: None,
            pending_name_reply: None,
            pending_text_box: None,
            account_names: None,
            account_tx: account_tx.clone(),
            _account_hold: None,
            owner_names: None,
            owner_name_tx: owner_name_tx.clone(),
            _owner_name_hold: None,
            group_powers_tx: group_powers_tx.clone(),
            _group_powers_hold: None,
            name_places: Arc::clone(&name_places),
            name_waiters: Arc::clone(&name_waiters),
            name_entered: Arc::clone(&name_entered),
            name_queue: std::collections::VecDeque::new(),
            open_agent_requests: HashMap::new(),
            notecard_asset_tx,
            _notecard_asset_hold: None,
            landmark_tx,
            _landmark_hold: None,
            appearance: HashMap::new(),
            save_tx: Some(save_tx.clone()),
            pending_writes: pending_writes.clone(),
            delete_tx: Some(delete_tx),
            attachment_save_tx: Some(attachment_save_tx),
            cross_tx,
            _cross_hold: None,
            crossings: HashMap::new(),
            sound_max_distance: crate::sound::DEFAULT_MAX_DISTANCE,
            // The region installs the ini's `[Sounds] Module` answer through
            // `set_sound` at startup; until then the enabled side stands, as
            // `SoundModule.Initialise` 70–71 does for a config with no
            // section. (Q613)
            sound_enabled: true,
            script_clock: FrameScriptClock::idle(),
            perms_questions: HashMap::new(),
            control_records: HashMap::new(),
            remote_load_tx,
            script_runtime: None,
            wallclock_zone,
            wall_override: Arc::clone(&wall_override),
            collision_clock: Arc::clone(&collision_clock),
            #[cfg(test)]
            attached_seam: Arc::clone(&attached_seam),
            #[cfg(test)]
            sale_seam: None,
            #[cfg(test)]
            targets_walk_held: false,
            wind,
            cast_refused_logs: Arc::clone(&cast_refused_logs),
            return_throttle: Mutex::new(crate::frame::scene_return_objects::ReturnThrottle::new()),
            // Q153c's one decision, resolved once above and never again: the
            // operator's ini is the only config whose `[Startup] physics`
            // selects a pose owner, so a rig that hands this door a config it
            // built keeps D38's stand-in whatever that config says.
            pose_owner,
            characters: HashMap::new(),
            character_extent: (crate::walk::DEFAULT_EXTENT, crate::walk::DEFAULT_EXTENT),
            physics_step_log,
            physics_steps: 0,
        };
        // Start the packet clock before the first AgentUpdate can be stamped.
        clock_ms(Instant::now());
        // The frame's own handle on its request channel, for the scene-call
        // bridge the script thread installs (Q432c): a script's inline scene
        // call rides the channel the frame already answers.
        let bridge_tx = tx.clone();
        // The status layer's handle on the reporter's sums (Q700), taken here
        // before the scene moves to the frame thread so both hold one `Arc`.
        let stats = Arc::clone(&scene.script_clock.stats);
        let thread = std::thread::Builder::new()
            .name("ferroan-scene".to_owned())
            .spawn(move || {
                run(
                    map,
                    scene,
                    rx,
                    inbound_rx,
                    frame_wake,
                    ready_tx,
                    frame_physics,
                    ossl,
                    throttles,
                    bridge_tx,
                )
            })
            .map_err(|_| TerrainError::Thread)?;
        ready_rx.recv().map_err(|_| TerrainError::Thread)?;
        Ok(Self {
            tx,
            inbound,
            wake,
            say_in_flight: AtomicBool::new(false),
            thread: Some(thread),
            has_map,
            parcels,
            objects,
            dynamic_assets,
            local_ids,
            board,
            watch,
            time_dilation,
            health,
            live_god_flags,
            outfit_window,
            pending_writes,
            backup_tx,
            backup_rx: Mutex::new(Some(backup_rx)),
            take_rx: Mutex::new(Some(take_rx)),
            buy_rx: Mutex::new(Some(buy_rx)),
            set_home_rx: Mutex::new(Some(set_home_rx)),
            notecard_rx: Mutex::new(Some(notecard_rx)),
            transfer_rx: Mutex::new(Some(transfer_rx)),
            account_rx: Mutex::new(Some(account_rx)),
            owner_name_rx: Mutex::new(Some(owner_name_rx)),
            group_powers_rx: Mutex::new(Some(group_powers_rx)),
            notecard_asset_rx: Mutex::new(Some(notecard_asset_rx)),
            landmark_rx: Mutex::new(Some(landmark_rx)),
            appearance_rx: Mutex::new(Some(save_rx)),
            item_delete_rx: Mutex::new(Some(delete_rx)),
            attachment_save_rx: Mutex::new(Some(attachment_save_rx)),
            cross_rx: Mutex::new(Some(cross_rx)),
            terrain_rx: Mutex::new(Some(terrain_rx)),
            terrain_decode_rx: Mutex::new(Some(terrain_decode_rx)),
            inventory_rez_tx,
            inventory_rez_rx: Mutex::new(Some(inventory_rez_rx)),
            rez_new_script_tx,
            rez_new_script_rx: Mutex::new(Some(rez_new_script_rx)),
            script_rez_rx: Mutex::new(Some(script_rez_rx)),
            settings_save_rx: Mutex::new(Some(settings_save_rx)),
            environment_store_rx: Mutex::new(Some(environment_store_rx)),
            estate_write_rx: Mutex::new(Some(estate_write_rx)),
            oar_jobs_rx: Mutex::new(Some(oar_wires.jobs_rx)),
            oar_events_tx: Mutex::new(Some(oar_wires.events_tx)),
            oar_state: oar_wires.state,
            give_tx,
            give_rx: Mutex::new(Some(give_rx)),
            remote_load_rx: Mutex::new(Some(remote_load_rx)),
            response_tx,
            response_rx: Mutex::new(Some(response_rx)),
            inventory_op_tx,
            inventory_op_rx: Mutex::new(Some(inventory_op_rx)),
            inventory_op_waiting,
            take_waiting,
            buy_waiting,
            set_home_waiting,
            notecard_waiting,
            transfer_waiting,
            name_places,
            name_waiters,
            name_entered,
            rez_waiting: Arc::new(AtomicUsize::new(0)),
            #[cfg(test)]
            wall_override,
            #[cfg(test)]
            collision_clock,
            #[cfg(test)]
            attached_seam,
            stats,
            #[cfg(test)]
            cast_refused_logs,
            #[cfg(test)]
            pose_owner,
            // Q849's copy of the period the door read above (227) and installed on
            // the scene (526), for the reason `pose_owner`'s doc gives. The local
            // is `update_temp_cleaning` because the pin's field is `m_update_temp_cleaning`.
            #[cfg(test)]
            update_temp_cleaning_every_n_frames: update_temp_cleaning,
        })
    }

    /// The region's local dynamic-texture asset store (Q604): the handle
    /// side of the `Arc` the frame thread's scene caches into. The region
    /// binds it to its `GetTexture` cap, so a viewer reads the asset the
    /// pin's `FlotsamAssetCache` would have kept region-local
    /// (DynamicTextureModule.cs 534).
    pub fn dynamic_assets(&self) -> Arc<crate::dynamic_texture::DynamicTextureAssets> {
        Arc::clone(&self.dynamic_assets)
    }

    /// The region's frame health (Q805): the handle side of the `Arc` the frame
    /// thread's scene stamps. A query reads it without waiting on a frame, the
    /// shape [`Self::stats_snapshot`] uses for the reporter's sums, and the
    /// pin's caller is `Scene.GetHealth` (`Scene.cs` 6038–6115) through
    /// `XmlRpcRegionQueryMethod` (`RemoteAdminPlugin.cs` 1950).
    #[must_use]
    pub fn health(&self) -> Arc<crate::frame_health::FrameHealth> {
        Arc::clone(&self.health)
    }

    /// The live god flags the region reads for the god-mark pre-check and the
    /// group profile override (Q858 FIX 3 and FIX 4). The frame thread writes
    /// this at attach, toggle and departure.
    #[must_use]
    pub fn live_god_flags(&self) -> crate::frame::LiveGodFlags {
        self.live_god_flags.clone()
    }

    /// The live outfit map the region's circuits read for the four-second
    /// wearables reply (Q917 FIX 1). The frame thread folds every
    /// `AgentIsNowWearing` into it; this hands out the same map the scene holds,
    /// so a reply names the outfit the viewer is wearing now and not the one it
    /// arrived in.
    #[must_use]
    pub fn outfit_window(&self) -> crate::outfit_window::OutfitWindow {
        self.outfit_window.clone()
    }

    /// The count of appearance row writes queued or in flight per agent (Q917
    /// FIX 6). The frame thread's scene raises it as `queue_save` hands a job to
    /// the region's save worker; this hands out the same count, so the region's
    /// login can wait for the previous session's row write before it reads the
    /// stored one, and the save worker can lower it from its own task.
    #[must_use]
    pub fn pending_writes(&self) -> crate::pending_writes::PendingWrites {
        self.pending_writes.clone()
    }

    /// The region task takes this once and writes each queued batch.
    pub fn take_backup_inbox(
        &self,
    ) -> Option<tokio::sync::mpsc::Receiver<crate::persist::QueuedBackup>> {
        self.backup_rx
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .take()
    }

    /// A clone the region uses for the shutdown batch. The frame keeps its own.
    pub fn backup_sender(&self) -> tokio::sync::mpsc::Sender<crate::persist::QueuedBackup> {
        self.backup_tx.clone()
    }

    /// The region's copy worker takes this once and copies each admitted job.
    /// Every job the inbox takes back its `region.take-jobs` slot, so the
    /// frame's reservation keeps counting the jobs accepted and untaken.
    pub fn take_inbox(&self) -> Option<crate::take::TakeInbox> {
        self.take_rx
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .take()
            .map(|rx| crate::take::TakeInbox::new(rx, Arc::clone(&self.take_waiting)))
    }

    /// The region's buy worker takes this once and copies each admitted job.
    /// Every job the inbox takes back its `region.buy-jobs` slot, so the
    /// frame's reservation keeps counting the jobs accepted and untaken.
    pub fn buy_inbox(&self) -> Option<crate::buy::BuyInbox> {
        self.buy_rx
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .take()
            .map(|rx| crate::buy::BuyInbox::new(rx, Arc::clone(&self.buy_waiting)))
    }

    /// The region's set-home worker takes this once and answers each admitted
    /// request (Q658b). Every job the inbox takes back its
    /// `region.set-home-jobs` slot, so the frame's reservation keeps counting
    /// the jobs accepted and untaken.
    pub fn set_home_inbox(&self) -> Option<crate::set_home::SetHomeInbox> {
        self.set_home_rx
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .take()
            .map(|rx| crate::set_home::SetHomeInbox::new(rx, Arc::clone(&self.set_home_waiting)))
    }

    /// The region's notecard worker takes this once and fetches each admitted
    /// job (Q375). Every job the inbox takes back its `region.notecard-fetch-jobs`
    /// slot, so the frame's reservation keeps counting the jobs accepted and
    /// untaken.
    pub fn notecard_inbox(&self) -> Option<NotecardInbox> {
        self.notecard_rx
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .take()
            .map(|rx| NotecardInbox::new(rx, Arc::clone(&self.notecard_waiting)))
    }

    /// The region's transfer worker takes this once and fetches each admitted
    /// job (Q939). Every job the inbox takes back its `region.transfer-jobs`
    /// slot, so the frame's reservation keeps counting the jobs accepted and
    /// untaken. The viewer's own `transfer.inflight` figure is **not** here:
    /// it is the scene's, and it is released when the answer lands rather than
    /// when the job is taken, because the read is still open in between.
    pub fn transfer_inbox(&self) -> Option<TransferInbox> {
        self.transfer_rx
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .take()
            .map(|rx| TransferInbox::new(rx, Arc::clone(&self.transfer_waiting)))
    }

    /// The region's account worker takes this once and runs each admitted
    /// lookup (Q484b). `None` when it was already taken.
    pub fn account_inbox(&self) -> Option<AccountInbox> {
        self.account_rx
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .take()
            .map(AccountInbox::new)
    }

    /// The region's owner-name worker takes this once and runs each admitted
    /// lookup (Q368). `None` when it was already taken.
    pub fn owner_name_inbox(&self) -> Option<OwnerNameInbox> {
        self.owner_name_rx
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .take()
            .map(OwnerNameInbox::new)
    }

    /// The region's group-powers worker takes this once and runs each stale
    /// viewer's re-fetch (Q876). `None` when it was already taken. A raw
    /// receiver and not an inbox newtype, as [`Self::appearance_inbox`] and
    /// [`Self::item_delete_inbox`] are: the job carries the agent and nothing
    /// else, so there is no second handle for the inbox to hold.
    pub fn group_powers_inbox(
        &self,
    ) -> Option<tokio::sync::mpsc::Receiver<crate::group_powers::GroupPowersJob>> {
        self.group_powers_rx
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .take()
    }

    /// The async-cap observables of Q484b's two requests (P4.G9.10b): the places
    /// held for their outstanding account lookups, the requests waiting for one,
    /// the lookups handed to the region's account worker, and the sessions with
    /// a lookup outstanding. The frame thread writes all four and no production
    /// reader takes them; a replay reads three of them to compare the recording's
    /// `async-cap` section against the cap it describes, which is the same
    /// reason [`Self::wall_override`] exists on this side. The fourth is the one
    /// the section's `parked` line would need and no frame observable carries it,
    /// so the line is left unmatched — `crates/ferroan-scene/src/name_requests.rs`
    /// records why, and `docs/found/Q273.md` records the round.
    pub fn name_request_stats(&self) -> crate::name_requests::NameRequestStats {
        use std::sync::atomic::Ordering;
        let places = self.name_places.load(Ordering::Acquire);
        let waiters = self.name_waiters.load(Ordering::Acquire);
        crate::name_requests::NameRequestStats {
            places,
            waiters,
            entered: self.name_entered.load(Ordering::Acquire),
            outstanding: places.saturating_add(waiters),
        }
    }

    /// The region's asset worker takes this once and stores each admitted
    /// `osMakeNotecard` asset the way the pin's deferred call does
    /// (`World.AssetService.Store`, `OSSL_Api.cs` 2286 at Pin10). `None` when
    /// it was already taken.
    pub fn notecard_asset_inbox(
        &self,
    ) -> Option<tokio::sync::mpsc::Receiver<crate::notecard::NotecardAsset>> {
        self.notecard_asset_rx
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .take()
    }

    /// The region's landmark worker takes this once and fetches each admitted
    /// `llRequestInventoryData` asset the way the pin's queued read does
    /// (`World.AssetService.Get`, `LSLSystemAPI.cs` 5916 at Pin10, Q448).
    /// `None` when it was already taken.
    pub fn landmark_inbox(
        &self,
    ) -> Option<tokio::sync::mpsc::Receiver<crate::inventory_edits::LandmarkJob>> {
        self.landmark_rx
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .take()
    }

    /// The region's save worker takes this once and drains the deferred
    /// `AgentSetAppearance` row writes. `None` when it was already taken.
    pub fn appearance_inbox(&self) -> Option<tokio::sync::mpsc::Receiver<AppearanceSave>> {
        self.appearance_rx
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .take()
    }

    /// The region's delete worker takes this once and drains the inventory
    /// item deletes a ground detach posted (`InventoryService.DeleteItems`,
    /// `AttachmentsModule.cs` 891 at Pin10, Q571d). `None` when it was
    /// already taken.
    pub fn item_delete_inbox(&self) -> Option<tokio::sync::mpsc::Receiver<ItemDelete>> {
        self.item_delete_rx
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .take()
    }

    /// The region's save worker takes this once and drains the inventory saves
    /// of worn attachments the logout derez and the inventory detach posted
    /// (`UpdateKnownItem`, `AttachmentsModule.cs` 1028 at Pin10, reached from
    /// 546 and 916; the moved-away delete at 576 writes nothing, Q571h).
    /// `None` when it was already taken.
    pub fn attachment_save_inbox(
        &self,
    ) -> Option<tokio::sync::mpsc::Receiver<crate::attachment_save::AttachmentSave>> {
        self.attachment_save_rx
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .take()
    }

    /// The region's store worker takes this once and drains the heightmaps
    /// the frame hands off: the tainted live map of each due tick, writing
    /// its `terrain` row (`EventManager_OnTerrainTick`, `TerrainModule.cs`
    /// 949–971 at Pin10), and the baked copy of each bake, writing its
    /// `bakedterrain` row (`UpdateBakedMap`, 752–759, Q739). `None` when it
    /// was already taken.
    pub fn terrain_inbox(&self) -> Option<tokio::sync::mpsc::Receiver<crate::TerrainSaveJob>> {
        self.terrain_rx
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .take()
    }
    /// The region's decode worker takes this once and drains the upload files
    /// the frame has finished assembling (Q738): it runs
    /// [`crate::terrain_formats::decode_from_stream`] on each and posts the channel back
    /// through [`Self::terrain_decoded`], which the frame thread merges. `None`
    /// when it was already taken.
    pub fn terrain_decode_inbox(
        &self,
    ) -> Option<tokio::sync::mpsc::Receiver<crate::TerrainDecodeJob>> {
        self.terrain_decode_rx
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .take()
    }
    /// The region's crossing worker takes this once and runs each crossing.
    pub fn cross_inbox(&self) -> Option<crate::crossing::CrossInbox> {
        self.cross_rx
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .take()
            .map(crate::crossing::CrossInbox::new)
    }

    /// The crossing worker's answer. `crossed` is a successful `CreateObject`:
    /// the group is deleted, silently and from the store. Anything else keeps
    /// it, put back inside the border with a full update.
    pub fn finish_crossing(&self, root: u32, crossed: bool) -> Result<(), TerrainError> {
        self.request(Request::CrossDone { root, crossed })
    }

    /// `UseSceneBackup`, `PeriodicBackup` and the persistence window.
    pub fn install_backup(
        &self,
        policy: crate::persist::BackupPolicy,
    ) -> Result<Pending<()>, TerrainError> {
        let (reply, answer) = pending();
        self.request(Request::InstallBackup { policy, reply })?;
        Ok(answer)
    }

    /// Test-only (Q707): rewinds the region-start stamp the run loop wrote at
    /// its top — `Scene.m_unixStartTime`, the instant a startup-admitted
    /// box's autoreturn age is measured against — to `seconds` ago. The
    /// sweep's own "now" reads the host clock, so a test that injects a
    /// wall-clock instant here would skew the two apart and must not.
    #[cfg(test)]
    pub fn age_region_start(&self, seconds: i64) -> Result<Pending<()>, TerrainError> {
        let (reply, answer) = pending();
        self.request(Request::AgeRegionStart { seconds, reply })?;
        Ok(answer)
    }

    /// `Backup(true)` after circuits have drained. The returned answer is what
    /// the region task writes: the collected batch, plus the pending
    /// default-parcel store write when the shutdown flush found the writer's
    /// channel full (Q648 — the region's blocking sends put it on the channel
    /// before the finish message). Dirty groups are cleared as C# clears
    /// `HasGroupChanged` before `StoreObject`.
    pub fn force_backup(
        &self,
    ) -> Result<Pending<crate::persist::ForcedBackupAnswer>, TerrainError> {
        let (reply, answer) = pending();
        self.request(Request::ForcedBackup { reply })?;
        Ok(answer)
    }
}
