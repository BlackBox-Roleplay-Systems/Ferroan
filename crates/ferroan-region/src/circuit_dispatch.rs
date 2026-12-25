// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The circuit dispatch: the context the agent sessions share, the
//! task that answers one region's circuits, the bounded admission
//! loop under it and one agent's session.
//!
//! Q795d moved these out of the region binary's `main.rs` and edited
//! no body, so a feature that edits one of them lands here and not
//! in `main.rs`, and a merge that changes one of them lands here too.
//! The split command runs only against an unsplit `main.rs`: once the
//! move has landed, main's `main.rs` declares this module and the
//! command refuses it, so a later round resolves in the child
//! modules, or restores the `main.rs` from before the declarations
//! landed and re-runs `split-region all`. Every item is
//! `pub(super)`, which is the visibility a private item of the crate
//! root had before the move: the whole binary, and no one outside
//! it. The measurement behind the split and the rest of the map are
//! in [docs/found/Q795.md](../../../docs/found/Q795.md).

use super::scene_call::scene_call;
use super::*;
use ferroan_client::CircuitServer;
use ferroan_client::CircuitStop;
use ferroan_client::SceneCall;
use ferroan_region::simulation::DISPATCH_CAPACITY;
use ferroan_region::simulation::release_callback;
use ferroan_region::source_hop::HopEnv;
use ferroan_region::source_hop::HopLogin;
use std::collections::BTreeSet;
use std::collections::HashMap;
use std::future::Future;
use tokio::sync::watch;
use tokio::task::JoinSet;

#[derive(Clone)]
pub(super) struct DispatchCtx {
    pub(super) circuit: CircuitServer,
    pub(super) config: RegionConfig,
    pub(super) terrain: Option<Arc<TerrainFrame>>,
    pub(super) clients: LifecycleClients,
    pub(super) stop: watch::Receiver<bool>,
    /// Tests wait until a dequeued agent has passed same-agent cleanup.
    pub(super) started: Arc<StartGate>,
    pub(super) hop: HopEnv,
    /// Account, group and alias lookups, and the creator-name cache the
    /// circuit's `UUIDNameRequest` answers from.
    pub(super) owners: ferroan_region::owners::RegionOwners,
    /// The estate staff and god flags, sharing the admission level cache.
    /// The login flow reads the viewer-god flag from it at attach.
    pub(super) staff: StaffGate,
    /// The arrival walk's single-flight book (Q571e1): one walk per avatar,
    /// refused and reported under `region.attachment-walks` while one runs, and
    /// ended at the avatar's departure.
    pub(super) attachment_walks: Arc<ferroan_region::attachment_walk::AttachmentWalks>,
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn dispatch_circuits(
    circuit: CircuitServer,
    config: RegionConfig,
    terrain: Option<Arc<TerrainFrame>>,
    agents: mpsc::Receiver<AcceptedAgent>,
    stop: watch::Receiver<bool>,
    started: Arc<StartGate>,
    hop: HopEnv,
    // Shared with the admission gate: the level cache and the estate store.
    staff: StaffGate,
    // The region's write queue (Q616, Q621): the (260) setregioninfo method,
    // the two (260) terrain methods and the DispatchRegionInfo cap share one
    // worker, because all of them mutate the one `RegionSettings` object.
    region_writes: mpsc::Sender<ferroan_region::region_info_write::RegionWriteJob>,
    // The cap registry, for the requesting viewer's terrain-PBR flag
    // (`EstateManagementModule.cs` 640) on the (260) terrain write.
    caps: CapsRegistry,
    // The estate handler the `/estate` route reads (Q663), shared with the
    // (260) `instantmessage` raise (Q664): `None` is the module off, and the
    // raise's event has no subscriber, exactly as the pin's
    // `EstateModule.RegionLoaded` leaves it unsubscribed.
    estate_handler: Option<Arc<ferroan_region::estate::EstateHandler>>,
) -> Result<(), GridError> {
    circuit.enable_chat();
    // UserManagementModule: names from the account service, then GridUser.
    // Creator names are inserted into this same cache.
    let grid_names: Arc<dyn NameSource> = ferroan_region::names::GridNames::new(
        &config.user_account_server_uri,
        config.scope_id,
        &config.grid_user_server_uri,
        config.grid_home.clone(),
    );
    let names = ferroan_client::RegionNames::start(Arc::clone(&grid_names));
    circuit.install_names(names.clone());
    // WorldMapModule and MapSearchModule: a map click's rectangle and a map
    // name search go to the grid service, and the blocks come back on the Land
    // category with the search's alert on Task. One worker serves every
    // agent's blocks; a second answers the searches, as the pin's two
    // execution contexts do.
    circuit.install_world_map(ferroan_client::WorldMap::start(
        ferroan_region::world_map::GridMapBlocks::new(&config),
        ferroan_region::world_map::GridMapNames::new(&config),
        config.scope_id,
        config.name.clone(),
    ));
    let owners = ferroan_region::owners::RegionOwners::new(&config, names);
    // GroupsModule: a 386 `AgentDataUpdateRequest` is answered from the group
    // connector and the account service, not the frame. With the module off —
    // the shipped config — the bridge answers no group and no 387 goes out.
    let groups = config.groups.clone();
    // The same module gates the 207 `ParcelDeedToGroup` packet one layer
    // earlier: `HandleParcelDeedToGroup` (LLClientView.cs 12126-12133)
    // returns before decoding while `m_GroupsModule is null`, so the circuit
    // drops the deed packet unless the module is registered. The flag rides
    // every later serve; the shipped config leaves it off.
    circuit.set_groups_module(groups.registered());
    // The arrival walk's book and its inventory client (Q571e1). Built here and
    // not inside the frame block below because the login-scene closure is
    // `move`, and because `config` moves into the dispatch context further
    // down. A `None` client is a region with no `[InventoryService]
    // InventoryServerURI`, and no walk is started for it, which is the pin's
    // null connector at `AttachmentsModule.cs` 495–497 answering nothing.
    let attachment_walks = Arc::new(ferroan_region::attachment_walk::AttachmentWalks::default());
    let walk_inventory =
        ferroan_region::attachment_walk::inventory_client(&config.inventory_server_uri);
    if let Some(frame) = terrain.as_ref() {
        let frame = Arc::clone(frame);
        // The (260) write's gate and capacity, copied out before `staff` and
        // `config` move into the dispatch context below.
        let estate_gate = staff.clone();
        // The arrival walk's book and its inventory client (Q571e1), copied out
        // for the same reason; the book also rides the dispatch context so the
        // avatar's departure can end its walk.
        let walks = attachment_walks.clone();
        let walk_inventory = walk_inventory.clone();
        let capacity = config.agent_capacity;
        let terrain_caps = caps;
        // The god mark's two existence tests (Q706): the account service and
        // the groups connector, neither of which the frame thread can reach;
        // the administrator rule that gates them, which is the frame's own;
        // and the cap on the resolutions in flight.
        let mark_services = GodMarkServices {
            staff: staff.clone(),
            land: config.land_management.clone(),
            account_uri: config.user_account_server_uri.clone(),
            scope: config.scope_id,
            groups: groups.clone(),
            marks: Arc::new(AtomicUsize::new(0)),
        };
        // The commands module's presence for the (260) `setregiondebug`
        // request (Q741), resolved from `[Modules]` at startup and copied out
        // for the same reason.
        let scene_commands = config.scene_commands_module;
        // The region's id for the (260) `instantmessage` raise (Q664): the
        // value `TriggerEstateMessage` reads off `Scene.RegionInfo.RegionID`
        // (`EstateManagementModule.cs` 2409), which is the configured region
        // id the handler holds beside it.
        let region_id = config.id;
        circuit.set_login_scene(Arc::new(move |agent, call| {
            if let SceneCall::AgentDataUpdateRequest = call {
                return agent_data_update(groups.clone(), Arc::clone(&grid_names), agent);
            }
            if let SceneCall::ParcelGodMark { local_id } = call {
                return god_mark_post(Arc::clone(&frame), &mark_services, agent, local_id);
            }
            if let SceneCall::SetRegionInfo(write) = call {
                return set_region_info_write(
                    region_writes.clone(),
                    estate_gate.clone(),
                    capacity,
                    agent,
                    write,
                );
            }
            // Q621: the two terrain methods join the same queue and worker.
            // The gate is the pin's `CanIssueEstateCommand` at 11057 and
            // 11075, before the `foreach`, and the texture write's set comes
            // from the requesting viewer's flag (640).
            if let SceneCall::SetTerrainTextures(textures) = call {
                return set_terrain_textures(
                    region_writes.clone(),
                    estate_gate.clone(),
                    &terrain_caps,
                    agent,
                    textures,
                );
            }
            if let SceneCall::SetTerrainHeights(heights) = call {
                return set_terrain_heights(
                    region_writes.clone(),
                    estate_gate.clone(),
                    agent,
                    heights,
                );
            }
            // Q724: `estatechangecovenantid` joins the same queue and worker.
            // The gate is the pin's `CanIssueEstateCommand` at 11138, before
            // the `foreach`, and the stamp is the pin's
            // `Util.UnixTimeSinceEpoch()` taken once for the packet.
            if let SceneCall::ChangeEstateCovenant(ids) = call {
                return change_estate_covenant(
                    region_writes.clone(),
                    estate_gate.clone(),
                    agent,
                    ids,
                );
            }
            // Q622: `setregionterrain` joins the same queue and worker. The
            // gate is the pin's `CanIssueEstateCommand` at 11096, before the
            // length check and the conversions.
            if let SceneCall::SetRegionTerrain(terrain) = call {
                return set_region_terrain_write(
                    region_writes.clone(),
                    estate_gate.clone(),
                    agent,
                    terrain,
                );
            }
            if let SceneCall::RefreshMapVisibility = call {
                return map_visibility_refresh(&frame, estate_gate.clone(), agent);
            }
            // Q739: `terrain`/`bake` joins the same routed calls. The
            // packet's gate is the pin's `CanIssueEstateCommand` at 11236
            // and the handler's is the owner-flag ask at
            // `TerrainModule.cs` 1551; both run here, where the staff state
            // lives, before the frame sees the call.
            if let SceneCall::BakeTerrain = call {
                return bake_terrain(&frame, estate_gate.clone(), agent);
            }
            // Q737: `terrain`/`download filename` joins the same routed calls.
            // Its gate is the packet's `CanIssueEstateCommand` at 11236 — the
            // download's only one, since `HandleTerrainRequest`
            // (`EstateManagementModule.cs` 1858-1891) runs no owner gate,
            // unlike the bake's `TerrainModule.cs` 1551 — and it runs here,
            // where the staff state lives, before the frame sees the call. The
            // viewer's file name rides the post for the frame to echo back.
            if let SceneCall::RequestTerrain(client_filename) = call {
                return request_terrain(&frame, estate_gate.clone(), agent, client_filename);
            }
            if let SceneCall::SetRegionDebug(debug) = call {
                return set_region_debug(&frame, &estate_gate, scene_commands, agent, debug);
            }
            if let SceneCall::EstateInfoRequest { .. } = call
                // `LLClientView.cs` 11024–11029: the `getinfo` case asks
                // `CanIssueEstateCommand` at 11025 before it raises
                // `OnDetailedEstateDataRequest`, and returns at 11029 either
                // way, so a client that may not issue estate commands gets no
                // reply and no alert — the check and the silent return the
                // `setregioninfo` case makes at 11031 and 11040, and the
                // answer `set_region_info_write` gives a refusal it queues
                // nothing for.
                && !estate_gate.can_issue_estate_command(agent)
            {
                return SceneAnswer::Ready(Ok(SceneReply::Applied));
            }
            // Q664: the two (260) blue-box cases join the same routed calls.
            // `simulatormessage` (LLClientView.cs 11165–11174) gates on the
            // pin's `CanIssueEstateCommand` at 11166 and its handler is
            // `SendSimulatorBlueBoxMessage` (EstateManagementModule.cs
            // 1618–1625); `instantmessage` (11175–11201) gates the same way
            // at 11176 and raises `OnEstateMessage` through
            // `SendEstateBlueBoxMessage` (1627–1631, 2407–2410) into the
            // estate handler's local half. The gates run here, where the
            // staff state lives, and the raises are
            // `ferroan_region::estate_messages`' — a refusal of either is
            // the pin's silent return, and so is the raise of a region whose
            // estate module is off, whose event has no subscriber.
            if let SceneCall::SimulatorBlueBox(bluebox) = call {
                return ferroan_region::estate_messages::simulator_blue_box(
                    &frame,
                    estate_gate.clone(),
                    agent,
                    bluebox,
                );
            }
            if let SceneCall::EstateBlueBox(bluebox) = call {
                return ferroan_region::estate_messages::estate_blue_box(
                    estate_handler.clone(),
                    region_id,
                    estate_gate.clone(),
                    agent,
                    bluebox,
                );
            }
            // Q716: `estatechangeinfo` (LLClientView.cs 11264–11271) joins the
            // same routed calls. The gate is the pin's
            // `CanIssueEstateCommand` at 11265, asked before either word is
            // converted, and a refusal is the case's silent `return` at 11271:
            // no write, no packet, no alert and no error. The two words are
            // already converted at the circuit, and a packet whose words will
            // not convert never posted.
            if let SceneCall::EstateChangeInfo(change) = call {
                return ferroan_region::estate_change_info::estate_change_write(
                    &frame,
                    &estate_gate,
                    agent,
                    change,
                );
            }
            if let SceneCall::EstateAccessDelta(delta) = call {
                return estate_access_delta(&frame, estate_gate.clone(), agent, delta);
            }
            // Q571e1: `ScenePresence.CompleteMovement`'s attachment block
            // (2531–2546), which the pin runs on the scene's thread inside the
            // movement completion and whose one arrival the circuit raises as
            // this call. The arrival posts first — `scene_call` posts it
            // synchronously and the frame answers its requests in post order,
            // so the walk reads the appearance the arrival installed — and the
            // walk starts behind it, off this thread (D39). A walk the book
            // refuses costs the arrival nothing: it is already posted.
            if let SceneCall::Arrive(..) = call {
                let answer = scene_call(&frame, agent, call);
                if let Some(inventory) = walk_inventory.as_ref() {
                    walks.start(Arc::clone(&frame), inventory.clone(), agent);
                }
                return answer;
            }
            // The viewer's own two wear requests, which the pin subscribes at
            // `AttachmentsModule.cs` 997–998 and answers synchronously on its
            // scene thread. Neither sends anything back (9385 and 9399 invoke
            // and drop), so both post and answer applied.
            if let SceneCall::RezSingleAttachmentFromInv(item_id, point) = call {
                return rez_single_attachment_post(Arc::clone(&frame), agent, item_id, point);
            }
            if let SceneCall::RezMultipleAttachmentsFromInv(items) = call {
                return rez_multiple_attachments_post(Arc::clone(&frame), agent, items);
            }
            scene_call(&frame, agent, call)
        }));
    }
    let ctx = DispatchCtx {
        circuit,
        clients: LifecycleClients {
            grid_user: GridUserClient::new(&config.grid_user_server_uri),
            presence: PresenceClient::new(&config.presence_server_uri),
        },
        config,
        terrain,
        stop: stop.clone(),
        started,
        hop,
        owners,
        staff,
        attachment_walks,
    };
    tracing::debug!(
        alias = ctx.owners.alias_enabled(),
        "owner lookups follow the region's account, groups and alias connectors"
    );
    dispatch(agents, stop, DISPATCH_CAPACITY, |mut agent, stopping| {
        let ctx = ctx.clone();
        async move {
            agent.wait_for_predecessor().await;
            ctx.started.count.fetch_add(1, Ordering::Release);
            let hold = {
                let mut gate = ctx
                    .started
                    .hold
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner());
                let now = ctx.started.count.load(Ordering::Acquire);
                match gate.take() {
                    Some((count, hold)) if now == count => Some(hold),
                    other => {
                        *gate = other;
                        None
                    }
                }
            };
            if let Some(hold) = hold {
                let _ = hold.await;
            }
            if stopping
                || *ctx.stop.borrow()
                || ctx.stop.has_changed().is_err()
                || !agent.is_current()
            {
                // The HTTP accept may already have seated this generation.
                // This branch never reaches `ForgetPresence`.
                if let Some(frame) = ctx.terrain.as_ref() {
                    match frame.remove_owned(agent.expect.agent_id, agent.generation()) {
                        Ok(pending) => {
                            let _ = pending.wait().await;
                        }
                        Err(error) => {
                            tracing::debug!(
                                "ferroan-region: skipped presence was not removed: {error}"
                            );
                        }
                    }
                }
                let position = agent.start_pos;
                settle(
                    &ctx.clients.grid_user,
                    &ctx.clients.presence,
                    &ctx.config,
                    agent,
                    false,
                    position,
                    [0.0; 3],
                )
                .await;
            } else {
                serve_agent(ctx, agent).await;
            }
        }
    })
    .await;
    Ok(())
}

/// Reap completions even when admission is idle. Dropping the set aborts its tasks.
/// Closing admission drains every reserved generation before shutdown returns.
pub(super) async fn dispatch<T, F, R>(
    mut agents: mpsc::Receiver<T>,
    mut stop: watch::Receiver<bool>,
    capacity: usize,
    serve: impl Fn(T, bool) -> F,
) where
    F: Future<Output = R> + Send + 'static,
    R: Send + 'static,
{
    let mut running = JoinSet::new();
    let mut stopping = *stop.borrow();
    if stopping {
        agents.close();
    }
    loop {
        tokio::select! {
            biased;
            changed = stop.changed(), if !stopping => {
                if changed.is_err() || *stop.borrow() {
                    stopping = true;
                    agents.close();
                }
            }
            Some(result) = running.join_next(), if !running.is_empty() => {
                if let Err(error) = result { tracing::error!("circuit task ended: {error}"); }
            }
            next = agents.recv(), if running.len() < capacity => {
                let Some(agent) = next else { break };
                running.spawn(serve(agent, stopping));
            }
        }
    }
    while let Some(result) = running.join_next().await {
        if let Err(error) = result {
            tracing::error!("circuit task ended: {error}");
        }
    }
}

pub(super) async fn serve_agent(ctx: DispatchCtx, mut agent: AcceptedAgent) {
    let DispatchCtx {
        circuit,
        config,
        terrain,
        mut stop,
        clients,
        hop,
        staff,
        attachment_walks,
        ..
    } = ctx;
    let LifecycleClients {
        grid_user,
        presence,
    } = clients;
    // The guard goes first so even an early return or a panic removes the presence.
    let forget = ForgetPresence::new(terrain.clone(), agent.expect.agent_id, agent.generation());
    let mut root_arrived = false;
    let view_child = agent.return_slot.is_view();
    let already_stopped = *stop.borrow_and_update();
    let (position, land, members, group_powers) = if already_stopped {
        (agent.start_pos, Vec::new(), BTreeSet::new(), HashMap::new())
    } else {
        // RefreshGroupMembership runs in the ScenePresence constructor, before
        // the viewer connects. A transport error leaves the map empty: the
        // overlay still goes out, and every group cell reads as non-member.
        let frame = terrain.as_deref();
        let ((position, land), memberships) = tokio::join!(
            terrain_login(frame, agent.start_pos, !view_child),
            config.groups.memberships(agent.expect.agent_id),
        );
        let group_powers = match memberships {
            Ok(rows) => rows.into_iter().collect(),
            Err(error) => {
                tracing::error!("ferroan-region: group membership lookup failed: {error}");
                HashMap::new()
            }
        };
        let members = group_powers.keys().copied().collect();
        (position, land, members, group_powers)
    };
    // Logout reports this. It starts as the login position and follows a local landing.
    let landed = Arc::new(Mutex::new(position));
    // `LLClientView.IsActive`: the frame sends minimap dots only once the
    // viewer's `UseCircuitCode` has opened the circuit.
    let circuit_open = Arc::new(std::sync::atomic::AtomicBool::new(false));
    if !already_stopped {
        let (mut avatar, stored_attachments) = ferroan_region::avatar::load(
            &config.avatar_server_uri,
            agent.expect.agent_id,
            &agent.first_name,
            &agent.last_name,
        )
        .await;
        let expect = agent.expect;
        let half_height = avatar.height / 2.0;
        let mut arrival = config.arrival(position);
        arrival.land = land;
        arrival.teleport_flags = agent.teleport_flags;
        arrival.crossing_flags = 0;
        // `sendClientInitialLandInfo` → `SendParcelOverlay` reads the live
        // `LandData`, so the overlay is built on the frame thread from the map
        // the frame holds now: a parcel edit this region made replaces that
        // map, and the load-time handle would send the startup copy (Q647).
        // The frame answers every request after the inbound posts before it,
        // so an edit stored before this arrival is already in the map it
        // reads. A frame that cannot answer sends none, as a region with no
        // map does, and says so.
        let packets = match terrain.as_deref() {
            Some(frame) => {
                match frame.arrival_overlay(
                    expect.agent_id,
                    position,
                    agent.return_slot.is_child(),
                    &members,
                ) {
                    Ok(pending) => match pending.wait().await {
                        Ok(packets) => packets,
                        Err(error) => {
                            tracing::warn!(
                                "ferroan-region: the arrival overlay was not built: {error}"
                            );
                            Vec::new()
                        }
                    },
                    Err(error) => {
                        tracing::warn!(
                            "ferroan-region: the arrival overlay was not built: {error}"
                        );
                        Vec::new()
                    }
                }
            }
            None => Vec::new(),
        };
        arrival.overlay = overlay_chunks(packets);
        // `GodController`'s initial `IsViewerUIGod`, built at the same point
        // as the C# presence (`ScenePresence.cs` 1208–1218). The account
        // lookup runs for every grid-god candidate, estate staff included,
        // as C# fetches the account for every presence, and shares the
        // admission cache; a failure reads as no level.
        let god_level = staff.god_level(expect.agent_id).await;
        let viewer_god = staff.viewer_ui_god(expect.agent_id, god_level);
        // The owner and the frame use the same region id space, even if attach fails.
        let attached = if let Some(frame) = terrain.as_deref() {
            let feed = frame.new_feed();
            let link = ferroan_scene::ViewerLink {
                feed: Arc::clone(&feed),
                seeds_sent: Arc::clone(&agent.seeds_sent),
                circuit_open: Arc::clone(&circuit_open),
                teleport_flags: agent.teleport_flags,
                look: Arc::new(ferroan_scene::AvatarLook {
                    first_name: avatar.first_name.clone(),
                    last_name: avatar.last_name.clone(),
                    title: avatar.title.clone(),
                    visual_params: avatar.visual_params.clone(),
                    texture: avatar.texture.clone(),
                    height: avatar.height,
                    hover: avatar.hover,
                }),
                rights: ferroan_scene::DeleteRights {
                    groups: group_powers.clone(),
                    ..ferroan_scene::DeleteRights::default()
                },
                viewer_god,
            };
            let attached = match frame.attach(expect.agent_id, link) {
                Ok(pending) => pending.wait().await.ok(),
                Err(_) => None,
            };
            if attached.is_some() {
                // Q571e: the stored `_ap_` rows the pin's appearance carries
                // from the presence's construction, posted between the attach
                // and the arrival the circuit raises inside `serve_login`
                // below. The frame answers requests in the order they arrive,
                // so the arrival finds them; a refusal leaves the arriving
                // presence with the constructor's empty attachment half, as a
                // failed `getavatar` does. An attach that failed posts nothing,
                // because there is no viewer for the rows to wait beside.
                if let Err(error) = frame.stored_attachments(expect.agent_id, stored_attachments) {
                    tracing::warn!(
                        "ferroan-region: the stored attachments were not posted: {error}"
                    );
                }
                let events = {
                    let hop = hop.clone();
                    let viewer = expect.agent_id;
                    Arc::new(move |element: &[u8]| hop.enqueue_event(viewer, element))
                        as Arc<dyn Fn(&[u8]) + Send + Sync>
                };
                arrival.updates = Some(ferroan_client::EntityFeed {
                    wake: feed.wake(),
                    updates: Arc::new(SceneFeed {
                        viewer: expect.agent_id,
                        object_animations: Arc::clone(&agent.object_animations),
                        supports_pbr: Arc::clone(&agent.supports_pbr),
                        viewer_objects_cache: config.viewer_objects_cache,
                        feed,
                        region_handle: arrival.region_handle,
                        events: Some(events),
                    }),
                });
            }
            attached
        } else {
            None
        };
        avatar.local_id = attached.unwrap_or_else(|| {
            // The production region always has a frame. Isolated circuit tests can omit it.
            terrain
                .as_deref()
                .map_or(1, TerrainFrame::allocate_local_id)
        });
        arrival.avatar = Some(avatar);
        if let Some(appearance) = &agent.appearance {
            arrival.bake = Some(ferroan_region::simulation_client::seated_bake(appearance));
        }
        // TeleportAgentWithinRegion. Godlike needs a cached user level, so it
        // stays off. The frame owns the landing and IsFlying. A handle this
        // grid does not know gets the not-found packet and one offline map
        // block. An in-view hop demotes this root and keeps the caps and the
        // circuit. SendLocalTeleport's queue is the circuit's.
        arrival.teleport = Some(ferroan_client::TeleportRegion {
            world_x: config.location[0].wrapping_mul(256),
            world_y: config.location[1].wrapping_mul(256),
            size_x: config.size[0] as f32,
            size_y: config.size[1] as f32,
            default_landing: [128.0, 128.0, 30.0],
            half_height,
            allow_movement: true,
            godlike: false,
            position: Arc::clone(&landed),
        });
        arrival.return_slot = Some(agent.return_slot.clone());
        let mut promotions = agent.return_slot.take_promotions();
        // The region's Hypergrid arrival listener (`hg_arrival.rs`), armed
        // only while the connector's load gate is open: the pin's connector
        // subscribes its handler per client only when the module loaded
        // (`GroupsServiceHGConnectorModule.cs` 105, 160–163). The circuit
        // raises one event per `CompleteAgentMovement` packet whose circuit
        // code matches, with no root-or-child guard and no dedup, as the pin
        // raises `OnCompleteMovementToRegion` (`LLClientView.cs` 9456–9463).
        let mut movement_listener = if config.hg_arrival.active() {
            let (sender, receiver) = mpsc::channel(MOVEMENT_LISTENER_DEPTH);
            arrival.movement = Some(sender);
            Some(receiver)
        } else {
            None
        };
        // A different session already staged the previous root's children.
        // The closes go out on a separate task with the old session id.
        // This login does not wait on them.
        hop.close_staged(expect.agent_id).await;
        arrival.source_hop = Some(hop.install(HopLogin {
            agent_id: expect.agent_id,
            session_id: expect.session_id,
            secure_session_id: agent.secure_session_id,
            circuit_code: expect.circuit_code,
            caps_path: agent.caps_path.clone(),
            first_name: agent.first_name.clone(),
            last_name: agent.last_name.clone(),
            viewer: agent.viewer.clone(),
            channel: agent.channel.clone(),
            mac: agent.mac.clone(),
            id0: agent.id0.clone(),
            service_urls: agent.service_urls.clone(),
            appearance: agent.appearance.clone(),
        }));
        let (report, mut report_ready) = oneshot::channel();
        let (opened, mut opening) = oneshot::channel();
        let (close_tx, close_rx) = oneshot::channel();
        // Scene.CacheUserName. CreateAgent's service URLs are not kept, so
        // every arrival is a resident of this grid, as an empty HomeURI is.
        circuit.cache_arrival_name(expect.agent_id, &agent.first_name, &agent.last_name);
        circuit.attach_chat(
            expect.agent_id,
            format!("{} {}", agent.first_name, agent.last_name),
            position,
            agent.generation(),
        );
        if view_child && let Some(frame) = terrain.as_deref() {
            // After the chat pose on the same queue, so a login hold cannot
            // remain. The HTTP accept already seated this child; this one
            // keeps the posted start if that pose has not run yet.
            let posted = ferroan_scene::Presence {
                position,
                rotation: [0.0, 0.0, 0.0, 1.0],
                velocity: [0.0; 3],
                control_flags: 0,
                draw_distance: agent.start_far,
            };
            let seated = match frame.seat_view_child(expect.agent_id, posted, agent.generation()) {
                Ok(pending) => pending.wait().await,
                Err(error) => Err(error),
            };
            if let Err(error) = seated {
                tracing::debug!("ferroan-region: view child was not seated: {error}");
            }
        }
        let serving = circuit.serve_login(expect, arrival, report, opened, close_rx);
        tokio::pin!(serving);
        let mut close_tx = Some(close_tx);
        let mut reported = false;
        let mut connected = false;
        let deadline = agent.accepted_at + config.login_connect_wait;
        loop {
            tokio::select! {
                biased;
                result = stop.changed() => {
                    if result.is_err() || *stop.borrow() {
                        // Scene.Close kicks a connected viewer. An unopened
                        // login is dropped with no DisableSimulator.
                        if connected && let Some(tx) = close_tx.take() {
                            let _ = tx.send(CircuitStop::Shutdown);
                            match (&mut serving).await {
                                Ok(()) => tracing::info!("ferroan-region: LogoutReply sent"),
                                Err(error) => {
                                    tracing::error!("ferroan-region: circuit ended: {error}")
                                }
                            }
                        }
                        break;
                    }
                }
                kind = agent.replaced() => {
                    match kind {
                        CircuitStop::Quiet => {
                            tracing::info!("ferroan-region: CloseAgent closed the circuit")
                        }
                        CircuitStop::Disable | CircuitStop::Shutdown => {
                            tracing::info!("ferroan-region: circuit replaced by a new login")
                        }
                    }
                    if let Some(tx) = close_tx.take() {
                        let _ = tx.send(kind);
                    }
                    match (&mut serving).await {
                        Ok(()) => tracing::info!("ferroan-region: LogoutReply sent"),
                        Err(error) => tracing::error!("ferroan-region: circuit ended: {error}"),
                    }
                    break;
                }
                _ = &mut opening, if !connected => {
                    connected = true;
                    circuit_open.store(true, std::sync::atomic::Ordering::Release);
                }
                _ = tokio::time::sleep_until(deadline), if !connected && !config.login_connect_wait.is_zero() => {
                    tracing::error!("ferroan-region: login viewer did not connect before its deadline");
                    break;
                }
                report = &mut report_ready, if !reported => {
                    reported = true;
                    if let Ok(report) = report {
                        // A view child completes movement without becoming root.
                        // The oneshot still completes so the circuit cannot hang.
                        if !agent.return_slot.is_view() {
                            root_arrived = true;
                        }
                        // C# runs movement callbacks separately from ping,
                        // ACK and resend handling. Keep polling UDP during
                        // HTTP, but defer cancellation until writes finish.
                        let reporting = async {
                            let _guard = agent.lock_lifecycle().await;
                            if agent.is_current() && !agent.return_slot.is_view() {
                                agent.mark_root();
                                notify_root_arrival(&grid_user, &presence, &config, &agent, position).await;
                            }
                        };
                        tokio::pin!(reporting);
                        let ended = tokio::select! {
                            _ = &mut reporting => None,
                            result = &mut serving => {
                                // A logout or timeout cannot cancel a write
                                // which could otherwise race its cleanup.
                                reporting.await;
                                Some(result)
                            }
                        };
                        report.complete();
                        if let Some(result) = ended {
                            match result {
                                Ok(()) => tracing::info!("ferroan-region: LogoutReply sent"),
                                Err(error) => tracing::error!("ferroan-region: circuit ended: {error}"),
                            }
                            break;
                        }
                    }
                }
                promoted = async {
                    match promotions.as_mut() {
                        Some(incoming) => incoming.recv().await,
                        None => std::future::pending().await,
                    }
                }, if promotions.is_some() => {
                    let Some(token) = promoted else {
                        promotions = None;
                        continue;
                    };
                    // The parked circuit already consumed the login signal.
                    // This one makes the child root again, then the circuit
                    // sends AgentMovementComplete. A view child does not.
                    if !agent.return_slot.is_view() {
                        root_arrived = true;
                    }
                    let position = token.position;
                    *landed.lock().unwrap_or_else(|poison| poison.into_inner()) = position;
                    let reporting = async {
                        let _guard = agent.lock_lifecycle().await;
                        if agent.is_current() && !agent.return_slot.is_view() {
                            agent.mark_root();
                            if let Some(callback) = agent.return_slot.take_callback() {
                                tokio::spawn(release_callback(callback));
                            }
                            notify_root_arrival(
                                &grid_user,
                                &presence,
                                &config,
                                &agent,
                                position,
                            )
                            .await;
                        }
                    };
                    tokio::pin!(reporting);
                    let ended = tokio::select! {
                        _ = &mut reporting => None,
                        result = &mut serving => {
                            reporting.await;
                            Some(result)
                        }
                    };
                    token.complete();
                    if let Some(result) = ended {
                        match result {
                            Ok(()) => tracing::info!("ferroan-region: LogoutReply sent"),
                            Err(error) => {
                                tracing::error!("ferroan-region: circuit ended: {error}")
                            }
                        }
                        break;
                    }
                }
                event = async {
                    match movement_listener.as_mut() {
                        Some(listener) => listener.recv().await,
                        None => std::future::pending().await,
                    }
                }, if movement_listener.is_some() => {
                    if event.is_none() {
                        // The circuit ended and took its sender with it.
                        movement_listener = None;
                        continue;
                    }
                    // The pin raises the handler for this packet
                    // (`LLClientView.cs` 9456–9463). The wiring runs to
                    // completion before the circuit is dropped, as the
                    // root-arrival arm does for its service work; what it runs
                    // today is the gates and the hold-back, and the report or
                    // its absence is logged inside the wiring.
                    let firing = async {
                        use ferroan_region::hg_arrival::ArrivalOutcome;
                        let outcome = config
                            .hg_arrival
                            .on_movement_complete(
                                terrain.as_deref(),
                                agent.expect.agent_id,
                                agent.teleport_flags,
                            )
                            .await;
                        // The wiring logs the two branches that reach the
                        // service or would have reached it (`FetchHeld`,
                        // `FetchFailed`), and when the fetch runs it logs the
                        // count it forwarded; a firing that stopped before
                        // them says why here, so a closed gate is told apart
                        // from a wiring that never ran. The three stops are
                        // named rather than caught: a catch-all would also
                        // bind `Fetched`, whose forwarding the wiring has
                        // already logged, and that firing would carry a
                        // second line denying the first. `Fetched` cannot
                        // arrive while `FORWARD_DELIVERS` is false, and the
                        // row that turns it owns this arm's next change.
                        match outcome {
                            ArrivalOutcome::FetchHeld | ArrivalOutcome::FetchFailed => {}
                            stopped @ (
                                ArrivalOutcome::ConnectorClosed
                                | ArrivalOutcome::NoSeat
                                | ArrivalOutcome::GateClosed
                            ) => tracing::debug!(
                                "ferroan-region: the Hypergrid arrival ran no handler for {}: {stopped:?}",
                                agent.expect.agent_id
                            ),
                            // The fetch ran and the core forwarded it, and the
                            // wiring logged the count and each message's own
                            // report, so this arm adds no line.
                            ArrivalOutcome::Fetched(_) => {}
                        }
                    };
                    tokio::pin!(firing);
                    let ended = tokio::select! {
                        _ = &mut firing => None,
                        result = &mut serving => {
                            firing.await;
                            Some(result)
                        }
                    };
                    if let Some(result) = ended {
                        match result {
                            Ok(()) => tracing::info!("ferroan-region: LogoutReply sent"),
                            Err(error) => {
                                tracing::error!("ferroan-region: circuit ended: {error}")
                            }
                        }
                        break;
                    }
                }
                result = &mut serving => {
                    match result {
                        Ok(()) if agent.still_root() => {
                            tracing::info!("ferroan-region: LogoutReply sent")
                        }
                        Ok(()) => tracing::info!("ferroan-region: circuit closed"),
                        Err(error) => tracing::error!("ferroan-region: circuit ended: {error}"),
                    }
                    break;
                }
            }
        }
    }
    // Q571e1: the arrival walk ends before the presence leaves the frame. A
    // walk still holding the frame's plan answer would post its rezzes and its
    // appearance lifts to a frame that no longer holds this viewer, which the
    // pin cannot reach: its `RezAttachments` runs to completion on the scene's
    // thread inside `CompleteMovement`, before any departure.
    attachment_walks.end(agent.expect.agent_id).await;
    // The serve is over: the presence leaves the frame, so nothing reads a
    // ghost and a later login of this agent posts a fresh pose and filter.
    // A same-agent replacement waits for this generation to finish cleanup
    // before it posts to the frame.
    let leaving = forget.finish().await;
    // The reply is already out. Close the neighbour child before the harness
    // stops the proxy, the same moment a root logout closes known children.
    if agent.still_root() {
        hop.close_open_child(agent.expect.agent_id, agent.expect.session_id)
            .await;
    }
    // The circuit that was replaced drains the same list when it ends first.
    // The sends do not hold this cleanup. Abort and await this circuit's
    // admission tasks before this take: a cancelled admission stages its
    // close when the guard drops, and an earlier take leaves it in the book.
    hop.abort_admissions(agent.expect.agent_id).await;
    hop.close_staged(agent.expect.agent_id).await;
    // ActivityDetector reads AbsolutePosition and Lookat when the connection
    // closes: the walked position and the flattened camera at axis. Without
    // a frame record, the login or landing position and a zero look.
    let (logout_position, logout_look) = match leaving {
        Some(leaving) => (leaving.position, leaving.look_at),
        None => (
            *landed.lock().unwrap_or_else(|poison| poison.into_inner()),
            [0.0; 3],
        ),
    };
    // A far hop, a demoted child and a child that never rooted leave Presence
    // where it is. Failed login is a ViaLogin session that never rooted. A
    // root that was still root when another Presence session replaced it
    // still logs that session out. A demoted or departed generation does not.
    settle(
        &grid_user,
        &presence,
        &config,
        agent,
        root_arrived,
        logout_position,
        logout_look,
    )
    .await;
}

/// The viewer's one wear request (395, Q571e1): ask the frame for the plan its
/// gates leave, then post the rez that plan answers.
///
/// `Client_OnRezSingleAttachmentFromInv` (`AttachmentsModule.cs` 1429–1443)
/// answers the presence test with a `LogError` and null, and calls
/// `RezSingleAttachmentFromInventory` (763–800), whose 799 call is
/// `RezSingleAttachmentFromInventoryInternal` (1279–1382) — and the pin runs all
/// of it on the scene's thread inside the packet's handler (9382–9387). Ferroan
/// splits it at the thread boundary D39 draws: the frame's door answers the plan
/// the gates leave, and the post to the region's rez worker is made from here,
/// because the worker's queue is a `TerrainFrame` field and `Scene` sits inside
/// the frame thread and cannot reach it.
///
/// One task per packet, as `god_mark_post` makes one per god mark: the circuit's
/// arm posts and drops the answer, so a future that had to await the plan would
/// be dropped unpolled. A 396 is one task however many blocks it carries,
/// because the frame's own door loops as 802–816 does.
///
/// The task carries no cap of its own and owes none, which is the one place it
/// parts ways with the precedent it names. `god_mark_post` caps its resolutions
/// because each of its tasks awaits two account and group lookups over HTTP,
/// whose latency belongs to a remote server; this one awaits the frame's own
/// answer, which the frame gives on its next tick, and its only outward effect
/// is [`TerrainFrame::rez_object`] — a `try_send` into the region's rez worker,
/// capped at 16 jobs and refusing with a readout under
/// `region.inventory-rez-jobs`
/// ([docs/limits/region.inventory-rez-jobs.md](../../../docs/limits/region.inventory-rez-jobs.md))
/// when the worker is behind. What a flood of 395s can hold, then, is one tick's
/// worth of oneshot receivers, and what it can get rezzed is the cap's 16 at a
/// time and reported.
fn rez_single_attachment_post(
    frame: Arc<TerrainFrame>,
    agent: Uuid,
    item_id: Uuid,
    point: u8,
) -> SceneAnswer {
    // The handle is dropped, as `god_mark_post` drops its own: the task lives
    // one frame round trip and the circuit holds no join point for it.
    match frame.rez_attachment_from_inv(agent, item_id, point) {
        Ok(pending) => {
            tokio::spawn(async move {
                match pending.wait().await {
                    // 765–766's disabled gate and 777–794's already-worn
                    // refusal both answer null, and the pin sends nothing for
                    // either: 9385 invokes the event and drops its
                    // `ISceneEntity`.
                    Ok(Some(request)) => {
                        if let Err(error) = frame.rez_object(request) {
                            tracing::warn!(
                                "ferroan-region: the attachment rez of item {item_id} was not posted for {agent}: {error}"
                            );
                        }
                    }
                    Ok(None) => {}
                    Err(error) => {
                        tracing::warn!(
                            "ferroan-region: the frame stopped before the attachment plan for item {item_id} of {agent}: {error}"
                        );
                    }
                }
            });
        }
        Err(error) => {
            tracing::warn!(
                "ferroan-region: the attachment plan for item {item_id} of {agent} was not posted: {error}"
            );
        }
    }
    SceneAnswer::Ready(Ok(SceneReply::Applied))
}

/// The viewer's batch wear request (396, Q571e1), and the same split as
/// [`rez_single_attachment_post`] over the frame's own loop.
///
/// `Client_OnRezMultipleAttachmentsFromInv` (1445–1452) answers the presence
/// test with a `LogError` and calls `RezMultipleAttachmentsFromInventory`
/// (802–816), which raises the save queue once at 815 and then calls
/// `RezSingleAttachmentFromInventory` per pair at 813 — so the pairs are the
/// frame's to split and the save is the frame's to arm, and what comes back here
/// is one request per pair the gates let through, posted in the packet's order.
/// `HeaderData.TotalObjects` is not read: the pin's handler loops
/// `rez.ObjectData` (9396–9397) and never consults it, and the count byte that
/// does precede the blocks is decode's own, so an over-claimed one fails decode
/// and the circuit's arm posts nothing rather than posting a short batch.
fn rez_multiple_attachments_post(
    frame: Arc<TerrainFrame>,
    agent: Uuid,
    items: Vec<(Uuid, u8)>,
) -> SceneAnswer {
    let count = items.len();
    match frame.rez_attachments_from_inv(agent, items) {
        Ok(pending) => {
            tokio::spawn(async move {
                match pending.wait().await {
                    Ok(requests) => {
                        for request in requests {
                            // A pair the gates refused is `None` in its place, as
                            // 813's loop drops it; the rest post in order.
                            let Some(request) = request else {
                                continue;
                            };
                            if let Err(error) = frame.rez_object(request) {
                                tracing::warn!(
                                    "ferroan-region: an attachment rez of the {count}-pair batch was not posted for {agent}: {error}"
                                );
                            }
                        }
                    }
                    Err(error) => {
                        tracing::warn!(
                            "ferroan-region: the frame stopped before the {count}-pair attachment plan of {agent}: {error}"
                        );
                    }
                }
            });
        }
        Err(error) => {
            tracing::warn!(
                "ferroan-region: the {count}-pair attachment plan of {agent} was not posted: {error}"
            );
        }
    }
    SceneAnswer::Ready(Ok(SceneReply::Applied))
}
