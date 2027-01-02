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
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateManagementModule.cs
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateModule.cs
//   Source/OpenSim.Region.CoreModules/Framework/UserManagement/UserManagementModule.cs
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//   Source/OpenSim.Region.CoreModules/Avatar/Attachments/AttachmentsModule.cs
//   Source/OpenSim.Region.CoreModules/Avatar/InstantMessage/PresenceModule.cs
//   Source/OpenSim.ApplicationPlugins.RegionModulesController/RegionModulesControllerPlugin.cs
//   Source/OpenSim.Region.CoreModules/Avatar/Friends/FriendsModule.cs
//   Source/OpenSim.Region.CoreModules/Avatar/InstantMessage/InstantMessageModule.cs
//   Source/OpenSim.Framework.Monitoring/JobEngine.cs
//   Source/OpenSim.Region.CoreModules/Avatar/Profile/BasicProfileModule.cs
//   Source/OpenSim.Region.CoreModules/World/Terrain/TerrainModule.cs
//   plus 5 more, each cited with its lines in the comments below.
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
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

use super::avatar_picker::avatar_picker;
use super::group_bridge::{
    arrival_active_group, group_accept_notices, group_activate, group_create, group_members,
    group_names, group_profile, group_role_data, group_role_members, group_titles, group_update,
};
use super::group_invites::{group_invite, group_invite_response};
use super::group_notice_attachment::{GroupNoticeAttachment, group_notice_attachment_post};
use super::group_notice_send::{GroupNoticeSend, MAX_NOTICE_POSTS, group_notice_post};
use super::group_notices::{group_notice_request, group_notices_list};
use super::presence_bridge::presence_notifications;
use super::profile_bridge::generic_message;
use super::scene_call::{scene_call, scene_call_arrival};
use super::*;
use ferroan_client::CircuitServer;
use ferroan_client::CircuitStop;
use ferroan_client::SceneCall;
use ferroan_region::simulation::DISPATCH_CAPACITY;
use ferroan_region::simulation::SimulationState;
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
    /// The region's friends module (Q914), which `dispatch_circuits` builds and
    /// the login-scene closure's three arms answer from. `serve_agent` holds the
    /// same `Arc` to fill the friend list at arrival and spend its refcount at
    /// departure, the two ends of the pin's `OnNewClient` (352-373) and
    /// `OnClientClosed` (408-427).
    pub(super) friendships: Arc<ferroan_region::friends::Friendships>,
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
    // The estate connector (Q725) the (260) `estatechangeinfo` completion
    // posts through — the pin's `TriggerEstateInfoChange` at
    // `EstateManagementModule.cs` 2275: `None` is the module off, which the
    // pin's `Initialise` leaves connector-less — its early return at 77
    // precedes the build at 88 — or the token unset,
    // which Ferroan does not post with (docs/found/Q725.md).
    estate_connector: Option<Arc<ferroan_region::estate_connector::EstateConnector>>,
    // The region's **one** delivery handle (Q942's second finding). `serve` builds
    // it from the frame and clones it into `stage_http`, where
    // `grid_instant_message::attach` mounts the group subscription that forwards a
    // grid notice to the local root; the original is moved here and cloned into
    // `GroupChat` and into `GroupNoticeSend` below. All three spend from the one
    // `DeliveryBudget`, because a construction allocates a fresh one and a clone
    // shares the `Arc`, and `docs/limits/region.group-chat-deliveries.md`
    // registers one aggregate for the region. `None` is a region with no frame,
    // which is the same `Option` this block's `terrain` reads.
    group_delivery: Option<Arc<dyn ferroan_region::group_chat::Delivery>>,
    // The estate fan-out queue (Q719): when the gate's send carries the
    // `doOtherEstates` facts, the frame's pending verdict joins it here and
    // the region's worker walks the owner's other estates. `None` is no
    // estate store to walk, and the delta stays with this estate alone.
    estate_fanout: Option<mpsc::Sender<ferroan_region::estate_fanout::EstateFanOutJob>>,
    // Q726: the region's simulation state, which the (260) `teleporthomeuser`
    // and `kickestate` raises hand the `EstateModule` override's kick leg
    // (`EstateModule.cs` 263, the presence's close); the home leg does not read
    // it. The dispatch arm clones it per call, the closure holding one.
    simulation: SimulationState,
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
    // Q920: the (26) people search scans this same cache for its second pass —
    // `GetUserData`'s walk over `m_userCacheByID.Values`
    // (`UserManagementModule.cs` 311 at Pin10
    // `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) — so the bridge takes a clone
    // of it here, before `RegionOwners::new` below consumes the original, and
    // with the account service's URI and the scope its first pass posts to (287),
    // read off the config the same way `GridNames::new` above reads them.
    let picker_names = names.clone();
    let picker_account_uri = config.user_account_server_uri.clone();
    let picker_scope = config.scope_id;
    // …and the module that decides whether this door exists at all:
    // `[Modules] UserManagementModule` (Q920's finding 1). The pin subscribes
    // `OnNewClient` only from an enabled module (`UserManagementModule.cs`
    // 121-136, the test at 123) and `OnAvatarPickerRequest` only from there
    // (190-195, the `+=` at 194), so a region whose configuration names neither
    // module has no subscriber and a (26) goes nowhere.
    let picker_module = config.user_management;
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
    // connector and the account service, not the frame, and so are Q758's (368),
    // (237), (351) and (375). With the module off — the shipped config — the
    // bridge answers no group and no packet goes out.
    let groups = config.groups.clone();
    // The same module gates the 207 `ParcelDeedToGroup` packet one layer
    // earlier: `HandleParcelDeedToGroup` (LLClientView.cs 12126-12133)
    // returns before decoding while `m_GroupsModule is null`, so the circuit
    // drops the deed packet unless the module is registered. The flag rides
    // every later serve; the shipped config leaves it off.
    circuit.set_groups_module(groups.registered());
    // GroupsMessagingModule (P5.23c, Q753): a group chat session's four dialogs
    // are answered here and not by the frame, for the same reason the 386 above
    // is — the module reads the groups connector and writes the caps registry's
    // event queues, and neither is the frame's. The gate is
    // `[Groups] MessagingModule` (83-127), which the shipped region leaves
    // unset, so `active()` answers false and the arm below posts nothing. The
    // module itself is built inside the terrain block: Q754 gave it three seams,
    // the presence connector and two off the frame — the delivery 584 makes and
    // the estate parent 97 stamps per line — and only the first needs no region
    // with a frame at all.
    // The places a session packet may hold in flight, one region's worth. The
    // module's connector calls are async here and the circuit posts the packet
    // fire-and-forget, so its work rides a spawned task and this is what bounds
    // those tasks (`group_chat_post`). Q754's fan-out adds calls inside one task,
    // not tasks, so the bound is unchanged.
    let group_chat_posts = Arc::new(Semaphore::new(MAX_GROUP_CHAT_POSTS));
    // Q942 (row P5.28a): the places a group notice create path may hold in flight,
    // one region's worth, and a second counter of its own and not a share of the
    // one above. The two answer different packets — 427's `GroupNotice` arm and
    // `GroupsMessagingModule.OnInstantMessage` (649-725) — and the pin runs both on
    // the same client job queue, whose bound (`JobEngine.cs` 66, 5000 jobs) is one
    // count of jobs and not a weight, so each handler gets the same figure and
    // neither's flood spends the other's places. A notice's work is heavier than a
    // session packet's — one membership read, one write and one read per delivered
    // member — which is why the figure is recorded in its own file under
    // `docs/limits/` and not borrowed by reference. The deliveries the fan-out makes
    // take places from Q754's `region.group-chat-deliveries` budget and this row
    // gives them no second counter.
    let group_notice_posts = Arc::new(Semaphore::new(MAX_NOTICE_POSTS));
    // UserProfileModule (P5.107, Q860): the four generic messages the module
    // registers — the (42) classifieds, the (176) notes, the (178) picks and the
    // (184) pick record — are answered from the profiles connector and not from
    // the frame, and the connector is `[UserProfiles] ProfileServiceURL`. With
    // the section absent or its URI empty the connector is unregistered and the
    // bridge answers nothing for every method, which is the pin's
    // `m_genericPacketHandlers.Count == 0` return at `LLClientView.cs`
    // 8985-8986. Copied out here because the login-scene closure below is
    // `move` and `config` moves into the dispatch context further down.
    let profiles = config.profiles.clone();
    // The arrival walk's book and its inventory client (Q571e1). Built here and
    // not inside the frame block below because the login-scene closure is
    // `move`, and because `config` moves into the dispatch context further
    // down. A `None` client is a region with no `[InventoryService]
    // InventoryServerURI`, and no walk is started for it, which is the pin's
    // null connector at `AttachmentsModule.cs` 495–497 answering nothing.
    let attachment_walks = Arc::new(ferroan_region::attachment_walk::AttachmentWalks::default());
    let walk_inventory =
        ferroan_region::attachment_walk::inventory_client(&config.inventory_server_uri);
    // Q862: the presence connector the `requestonlinenotification` method
    // answers from. Built here and not inside the terrain block below because
    // the login-scene closure is `move`, and because `config` moves into the
    // dispatch context further down.
    let presence = PresenceClient::new(&config.presence_server_uri);
    // The module that registers the method gates the request one layer earlier,
    // the way `GroupsModule` gates the 207 deed packet above:
    // `PresenceModule.OnNewClient` (`PresenceModule.cs` 111-114) registers
    // `requestonlinenotification` only from a loaded module, and a region whose
    // `[Modules]` section says `Setup_PresenceModule = disabled`
    // (`RegionModulesControllerPlugin.cs` 104 and 259-266) never loads it, so
    // `HandleGenericMessage` returns at `LLClientView.cs` 8985-8986 before it
    // reads the packet and the service is asked nothing. The flag rides every
    // later serve. A stock region names no key and loads the module, so the
    // connector is built and the method is answered; the connector itself is not
    // gated, because `[PresenceService] PresenceServerURI` is required and a
    // connector that cannot answer refuses the post instead.
    circuit.set_presence_module(config.presence_module);
    // Q914: the friends connector and the module's cache, built here and not
    // inside the terrain block below for the reason Q862's presence connector
    // gives — the login-scene closure is `move`, and `config` moves into the
    // dispatch context further down.
    //
    // `Friendships::new` takes the region's user-account reach for
    // `GetFriendshipRequesterName` (`FriendsModule.cs` 728-732), which is the
    // offer's name and the offer's alone: the accept and the decline read
    // `LLClientView.Name` (451) off the client `serve_agent` hands the module at
    // `OnNewClient`, and the same reach already serves the frame at
    // `startup.rs` 2396-2400. All of it is one configured URI and a clone.
    let friendships = Arc::new(ferroan_region::friends::Friendships::new(
        config.friends.clone(),
        Arc::new(std::sync::Mutex::new(
            ferroan_region::friends::FriendsCache::default(),
        )),
        ferroan_region::grid::LaneAccountNames::new(&config.user_account_server_uri),
        config.id,
    ));
    // The login-scene closure below is `move` and `DispatchCtx` is built further
    // down, so the module the three doors run is one `Arc` in two places and not
    // one value moved twice. `serve_agent` holds the other, and it is what fills
    // the cache at arrival and spends the refcount at departure: the pin's
    // `OnNewClient` (352-373) and `OnClientClosed` (408-427) are one module's two
    // ends and so are these.
    let friendships_for_doors = Arc::clone(&friendships);
    // Q758: the caps registry the membership rows leave as an
    // `AgentGroupDataUpdate` event while the viewing agent's event queue is
    // open (`LLClientView.cs` 4221-4225), the 389 being the path a region with
    // no `IEventQueue` takes (4228-4246). Copied out before `caps` moves into
    // the terrain branch below.
    circuit.set_caps_registry(caps.clone());
    // The handle arrives from `serve` rather than being built here, so the three
    // paths that deliver share one `DeliveryBudget`. Both halves of the `if let`
    // come from the same `Option` upstream — `serve` builds the handle from the
    // frame it hands down — so the pair is `Some` together and a region with a
    // frame always reaches the block.
    if let (Some(frame), Some(delivery)) = (terrain.as_ref(), group_delivery.as_ref()) {
        let frame = Arc::clone(frame);
        // Q754: the value `GridInstantMessage`'s scene constructor stamps at 98
        // and that neither the circuit nor the module carries, because the
        // circuit holds the viewer's packet and not the region's `RegionInfo`.
        // The region id is the configured one: `main.rs` 284-296 proves the
        // stored row is looked up by it and so carries it, which is what the
        // frame's own `im_region_id` resolves to. The estate parent 97 stamps is
        // deliberately not read here. The pin reads it per message — 9135 builds
        // one message per line — so the module asks the frame per line through
        // `FrameEstate`, and an estate whose parent changes is followed on the
        // next line. Reading it once at region start, as an earlier pass of this
        // row did, left a changed parent to the next start;
        // `docs/found/Q754.md` records the divergence and its closing.
        // Q942's second finding: **one** delivery handle for the region's paths and
        // not one each. `FrameDelivery::new` builds a fresh `DeliveryBudget` of
        // `MAX_DELIVERIES` places, so two constructions are two budgets and each
        // path's bound is the region's whole figure on its own: chat spending all
        // 4,096 places left the notice path free to spend 4,096 more, and
        // `docs/limits/region.group-chat-deliveries.md` registers one aggregate.
        // `serve` builds it and clones it into the group subscription
        // `grid_instant_message::attach` mounts; the two clones below share its
        // `Arc`, and building one here instead would be a second budget.
        let group_chat = ferroan_region::group_chat::GroupChat::new(
            config.group_chat.clone(),
            groups.clone(),
            caps.clone(),
            Arc::new(ferroan_region::group_chat::RegionPresence::new(
                presence.clone(),
            )),
            Arc::clone(delivery),
            Arc::new(ferroan_region::group_chat::FrameEstate::new(Arc::clone(
                &frame,
            ))),
            // Q755: `RegionLoaded` 169-175's `IMessageTransferModule`, which 410
            // hands the grid forward to. Q331's core, reached through the seam;
            // the grid walk behind it is empty until the outbound transport Q868
            // owns lands, and `TransferSender::lost` counts what that costs.
            Arc::new(ferroan_region::group_chat::TransferSender::new()),
            ferroan_region::group_chat::Identity {
                region_id: config.id,
            },
        );
        // Q943: a viewer's private message. Built here and not inside the
        // login-scene closure below for the reason `group_chat` is: that closure
        // is `move`, and the module is one handle every packet spends from. The
        // region id is the configured one for the same reason the comment above
        // gives `Identity`'s, and the estate parent is read per message off the
        // frame and not here.
        //
        // The lane started here carries the region's one delivery worker, and it
        // lives as long as this closure and the sender with it: the worker ends
        // when the last sender goes, so a stopped region's queued deliveries are
        // dropped and not run against a frame that is leaving.
        //
        // Built only when `[Messaging] InstantMessageModule` selects this module
        // (`RegionConfig::instant_message_module`), because the pin's own
        // `Initialise` (`InstantMessageModule.cs` 54-64) leaves `m_enabled` false
        // when the key names another module and `RegionLoaded` (76-79) then
        // returns before the subscription at 95 — so `OnClientConnect` (110-112)
        // never registers `OnInstantMessage` and no viewer packet reaches the
        // module at all. Not building it is that: the arm below answers `Applied`
        // with nothing posted, so a delivery, a typing indicator and the
        // not-logged-in reply are all off together and no place is taken for one.
        // A region with no `[Messaging]` section keeps the module, as 56's own
        // guard does.
        let private_message = config.instant_message_module.then(|| {
            ferroan_region::private_message::Lane::start(
                ferroan_region::private_message::PrivateMessage::new(Arc::clone(&frame), config.id),
            )
        });
        // Q942 (row P5.28a): the group notice create path, `GroupsModule`'s
        // `GroupNotice` arm (427-533). It is built here and not beside the module
        // above because it needs the frame twice — for the 436, 442, 482 and 491
        // alerts, and for the 524 root read and 526 send that
        // `GroupNoticeDelivery` carries — and the delivery is the library's seam,
        // not a second one of this file's. The inventory client is the arrival
        // walk's, the one 485's `GetItem` has: a region naming no
        // `[InventoryService] InventoryServerURI` has none, and the arm answers that
        // read with the pin's null item rather than losing the notice.
        let group_notices = GroupNoticeSend::new(
            groups.clone(),
            Arc::clone(&frame),
            walk_inventory.clone(),
            Arc::clone(delivery),
        );
        // Q771 (P5.29): the two dialogs after 533 — 33's accept and 34's decline,
        // `GroupsModule.cs` 535-587 and 589-648 — which are the same handler's
        // other two branches and which read the copy 501's hold put in the group's
        // own folder. Built beside the create path because it asks the same two
        // clients: the groups connector for 560's and 604's `GetGroupNotice`, and
        // the arrival walk's inventory service for 577's give and 624's read. It
        // takes its place from the semaphore above rather than a second one, the
        // pin running 32, 33 and 34 inside the one `OnInstantMessage` handler on
        // its one job queue. The two permission figures are the give worker's own
        // (`startup.rs` 2243-2249): 577's `GiveInventoryItem` is P5.32's and reads
        // both at 1270 and 1433.
        let group_notice_attachments = GroupNoticeAttachment::new(
            groups.clone(),
            Arc::clone(&frame),
            walk_inventory.clone(),
            config.propagate_permissions,
            config.staff_permissions != StaffPermissions::Enforce,
        );
        // The (260) write's gate and capacity, copied out before `staff` and
        // `config` move into the dispatch context below.
        let estate_gate = staff.clone();
        // The arrival walk's book and its inventory client (Q571e1), copied out
        // for the same reason; the book also rides the dispatch context so the
        // avatar's departure can end its walk.
        let walks = attachment_walks.clone();
        let walk_inventory = walk_inventory.clone();
        // Q758: the (351) profile's god override reads the same gate, and the
        // closure below captures its own handle for the same reason.
        let profile_staff = staff.clone();
        let capacity = config.agent_capacity;
        // Q921: the caps registry the (173) for a *waiting* viewer goes through.
        // The asker's (173) rides its own circuit and is written by
        // `circuit_avatar_properties.rs` 338-361, but 201-212's loop raises the
        // same event for every other client in `ClientsWaitingProps`, and those
        // circuits are not the one the (169) arrived on — so the region needs the
        // registry the terrain block is about to take. Copied out before `caps`
        // moves two lines below, the way `circuit.set_caps_registry` copies it
        // further up.
        let profile_caps = caps.clone();
        let terrain_caps = caps;
        // The god mark's two existence tests (Q706): the account service and
        // the groups connector, neither of which the frame thread can reach;
        // and the cap on the resolutions in flight.
        let mark_services = GodMarkServices {
            land: config.land_management.clone(),
            account_uri: config.user_account_server_uri.clone(),
            scope: config.scope_id,
            groups: groups.clone(),
            marks: Arc::new(AtomicUsize::new(0)),
        };
        // Q861: the four profile writes read two things the connector cannot answer
        // — the sender's locality, from the account service, and a note target's
        // root NPC-ness, from the frame — so they take the same copied-out services
        // the god marks do, and `profiles` rides inside them.
        //
        // The third is the sender's own `ProfileServerURI`, which 1922 resolves for a
        // foreign one and 1464, 1362 and 1501 post to. The region's copy is the
        // circuit that arrived with the agent: `dispatch_circuits` holds the
        // simulation state beside this and `SimulationState::circuit_service_url`
        // reads the service URL the arrival's `serviceurls` carried, so the closure
        // holds a handle on that state and not on a second book of its own.
        let arrivals: profile_writes::Arrivals = {
            let simulation = simulation.clone();
            Arc::new(move |agent: Uuid| {
                simulation.circuit_service_url(agent, profile_writes::PROFILE_SERVER_URI)
            })
        };
        let profile_services = profile_writes::Services::new(
            profiles.clone(),
            config.user_account_server_uri.clone(),
            config.scope_id,
            Arc::clone(&frame),
            arrivals,
        );
        // Q921: the (169) resident route's five handles. `profile_services` is
        // Q861's four and the pin's `rpc`, `m_userManagementModule` and `Scene`
        // through one connector; the four beside it are the ones
        // `RequestAvatarProperties` (1629-1748) and `ProcessRequest` (112-220)
        // reach and the writes do not — the groups connector 156-157 reads, the
        // caps registry 201-212's loop raises the (173) on, the presence
        // connector 1979 asks, and the frame both the NPC leg's `FindPresence`
        // and the waiting viewers' feed go through.
        let avatar_services = avatar_properties::Services::new(
            profile_services.clone(),
            Arc::clone(&frame),
            groups.clone(),
            profile_caps,
            presence.clone(),
        );
        // The two wear posts' cap (Q571e1), per region as the god marks' is: the
        // posts are tasks of their own, the frame's request channel refuses for
        // no room, and this count is the only bound a flood of 395s or 396s
        // leaves.
        let wear_posts = Arc::new(AtomicUsize::new(0));
        // The commands module's presence for the (260) `setregiondebug`
        // request (Q741), resolved from `[Modules]` at startup and copied out
        // for the same reason.
        let scene_commands = config.scene_commands_module;
        // The region's id for the (260) `instantmessage` raise (Q664): the
        // value `TriggerEstateMessage` reads off `Scene.RegionInfo.RegionID`
        // (`EstateManagementModule.cs` 2409), which is the configured region
        // id the handler holds beside it.
        let region_id = config.id;
        // Q726: the (260) `restart` command's gate, `AllowRegionRestartFromClient`
        // (`EstateManagementModule.cs` 760), copied out before `config` moves
        // into the dispatch context below.
        let allow_restart = config.allow_region_restart_from_client;
        // Q374a: the login-scene closure reads the owner viewer's circuit address
        // at the arrival seat, so it holds a handle on the address board and not
        // on the server. The closure is stored on `CircuitInner`, so one that
        // captured the server would hold an `Arc<CircuitInner>` from inside the
        // field that owns it: the count would never reach zero, `CircuitInner`'s
        // `Drop` would never abort the reader or stop the map's workers, and a
        // region stop would leave the UDP socket bound. `circuit` itself moves
        // into the dispatch context below.
        let scene_addresses = circuit.viewer_addresses();
        // Q720: the region's door over one queued estate Experience request,
        // installed before the closure below can post one. This task is the
        // region's one accept loop and not one per circuit — `stage_circuits`
        // spawns it once per region start and `serve_agent` is the per-circuit
        // half — so the door and the counter inside it are built once per
        // region, which is what makes `estate.experience-inflight` the
        // per-region bound its own limit file states, and what keeps the door
        // the closure below posts through and the one the frame's arm settles
        // through one counter and not two. A later start builds a later frame
        // (`load_terrain`) and installs its own door on it, and `run_starts`
        // runs the starts one after another, so no frame holds two.
        //
        // The pin's worker asks the client's liveness and the requester's
        // rights at dequeue (`EstateManagementModule.cs` 1359-1360 and
        // 1376-1382) because its queue is a queue of its own, and this frame's
        // request channel is one
        // for the same reason — the frame loop runs on its own thread (D6) and
        // the circuit is free to accept the next packet the moment it posts — so
        // the door carries both answers across to the arm that consumes the
        // request, and the place a posted request holds under
        // `estate.experience-inflight` is given back through it. The install
        // rides the same channel as the deltas it governs, so it lands in the
        // queue's order and no delta is consumed before it.
        let experience_door = ferroan_region::estate_experience_door::ExperienceDoor::new(
            staff.clone(),
            simulation.clone(),
        );
        let installed =
            Arc::clone(&experience_door) as Arc<dyn ferroan_scene::EstateExperienceDoor>;
        match frame.set_experience_door(Some(installed)) {
            Ok(pending) => {
                if let Err(error) = pending.wait().await {
                    tracing::warn!(
                        "ferroan-region: the estate experience door was not installed, so a queued Experience delta is neither rechecked at consumption nor bounded: {error}"
                    );
                }
            }
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the estate experience door was not installed, so a queued Experience delta is neither rechecked at consumption nor bounded: {error}"
                );
            }
        }
        let friendships = friendships_for_doors;
        // The frame's live outfit map (Q917 FIX 1), so a viewer's wearables
        // reply names the outfit its `AgentIsNowWearing` folded into and not
        // the one it arrived in. The pin reads the presence's own list when the
        // four second delay expires (`AvatarFactoryModule.cs` 1282-1284).
        circuit.set_outfit_window(frame.outfit_window());
        // Q760: the region the (349)'s invite message names at
        // `GroupsModule.cs` 1448, which the pin reads off
        // `m_sceneList[0].RegionInfo` (1413). The frame holds the same value
        // behind `set_im_region` and does not expose it, and `im_region_id_of`
        // (main.rs 311-316) answers `config.id` whenever no loaded section names
        // one, so the dispatch takes it here; `docs/found/Q760.md` records it.
        let im_region_id = config.id;
        circuit.set_login_scene(Arc::new(move |agent, call| {
            if let SceneCall::AgentDataUpdateRequest = call {
                return agent_data_update(
                    groups.clone(),
                    Arc::clone(&grid_names),
                    Arc::clone(&frame),
                    agent,
                );
            }
            // Q753: a group chat session's four dialogs — `SessionAdd` (13),
            // `SessionGroupStart` (15), `SessionSend` (17) and `SessionDrop`
            // (18). The pin raises `OnInstantMessage` from
            // `HandlerImprovedInstantMessage` (`LLClientView.cs` 9126-9149) and
            // `GroupsMessagingModule.OnInstantMessage` (649-725) answers with
            // two event-queue elements and no packet at all. The circuit posts
            // this fire-and-forget and drops the answer it is handed, so the
            // module's two async connector calls ride a spawned task: a
            // `Waiting` answer here would be cancelled unpolled and the module
            // would never run. The outcome the module reached is read off the
            // agent's queue and off its session state, not off the answer — the
            // pin gives the viewer no answer to read either.
            if let SceneCall::GroupChat(packet) = call {
                return group_chat_post(&group_chat, &group_chat_posts, agent, packet);
            }
            // Q943: a viewer's private message, the two typing indicators and
            // object mail — `ImprovedInstantMessage` dialogs 0, 19, 20, 41 and
            // 42, which `InstantMessageModule.OnInstantMessage` (141-190) admits
            // and `GroupsMessagingModule` leaves to it. The pin raises the module
            // on the client's own packet worker and runs it to completion there
            // (`LLClientView.cs` 555, 786, 8546; `JobEngine.cs` 71, 225, 246);
            // the circuit posts this fire-and-forget, so the delivery rides the
            // region's lane and the recipient's place is taken before the packet
            // is queued (`private_message_post`). The viewer reads no answer to
            // this packet on either server: what it can read is the reply the
            // pin's callback writes to the sender's own feed when the delivery
            // fails, and that comes back on the feed and not as this answer.
            if let SceneCall::PrivateMessage(packet) = call {
                return match private_message.as_ref() {
                    Some(lane) => private_message_post(lane, packet),
                    // 54-64 left the module disabled, so 78-79 returned before
                    // the subscription at 95 and no client ever raised
                    // `OnInstantMessage`. The post is still answered `Applied`,
                    // as the pin's handler is void and the viewer is owed no
                    // answer to its own packet.
                    None => SceneAnswer::Ready(Ok(SceneReply::Applied)),
                };
            }
            // Q758: the (368), (237), (351) and (375) join the same bridge and
            // the same module test, each answering from the connector and not
            // from the frame. The profile also reads the staff gate for the
            // god's open-enrolment override (`LLClientView.cs` 11923-11933),
            // which is the one group call that is not the module's alone. Q762
            // adds the (366) to the same four, and it reads no gate either:
            // `HandleGroupMembersRequest` (11941-11985) tests no permission at
            // all, so the region's answer is the connector's list and nothing
            // else.
            if let SceneCall::ActivateGroup(group) = call {
                return group_activate(groups.clone(), Arc::clone(&grid_names), agent, group);
            }
            if let SceneCall::GroupMembers(group) = call {
                return group_members(groups.clone(), agent, group);
            }
            if let SceneCall::GroupNames(ids) = call {
                return group_names(groups.clone(), agent, ids);
            }
            if let SceneCall::GroupProfile(group) = call {
                return group_profile(groups.clone(), profile_staff.clone(), Arc::clone(&frame), agent, group);
            }
            // Q763: the (371) role data and the (373) role members join the same
            // closure and the same connector, each answered from the store and
            // not from the frame. `HandleGroupRoleDataRequest` (11987-12022) and
            // `HandleGroupRoleMembersRequest` (12024-12068) each read the
            // packet's one group id and nothing else, and the service call under
            // the second narrows the list by the requester's own membership
            // (`GroupsService.cs` 472-482) and does not refuse on it. Both are
            // registered `doAsync` at Pin10 (8684, 8685), like the five above.
            // The row's other two packets are not here:
            // `HandleGroupRoleUpdate` (12178-12196) and `HandleGroupRoleChanges`
            // (12198-12213) write, and a write the pin answers by pushing the
            // group's data to every member in the region
            // (`GroupsModule.RefreshMembersInRegion` 1683-1694) needs a
            // per-agent push the frame does not carry yet — `docs/found/Q763.md`
            // names it.
            if let SceneCall::GroupRoleData(group) = call {
                return group_role_data(groups.clone(), agent, group);
            }
            if let SceneCall::GroupRoleMembers(group) = call {
                return group_role_members(groups.clone(), agent, group);
            }
            if let SceneCall::GroupTitles(group) = call {
                return group_titles(groups.clone(), agent, group);
            }
            // Q767: the two group notice packets join the same bridge shape —
            // each answered from the connector and not from the frame, as
            // `GroupsModule` answers them — and the (60) additionally hands the
            // message it builds to the instant-message door Q847 installed,
            // because that is what `OutgoingInstantMessage` (1656-1665) does
            // with the root client it finds. Both are registered `doAsync` at
            // Pin10 (8691, 8692), like the four above. The (370) is not here:
            // P5.24c (Q759) owns `HandleSetGroupAcceptNotices`.
            if let SceneCall::GroupNoticesList(group) = call {
                return group_notices_list(groups.clone(), agent, group);
            }
            if let SceneCall::GroupNotice(notice) = call {
                return group_notice_request(groups.clone(), Arc::clone(&frame), agent, notice);
            }
            // Q759: the (339) create, the (341) update and the (370)
            // accept-notices flags join the same bridge and the same module
            // test. Of the three, the create alone is not the module's: it
            // reads the staff gate for the `LevelGroupCreate` test
            // (`GroupsModule.cs` 985-987), the way Q758's profile reads it for
            // the god override above, and the other two are the connector's.
            if let SceneCall::CreateGroup { name, settings } = call {
                return group_create(
                    groups.clone(),
                    Arc::clone(&grid_names),
                    Arc::clone(&frame),
                    agent,
                    name,
                    settings,
                );
            }
            if let SceneCall::UpdateGroupInfo { group, settings } = call {
                return group_update(groups.clone(), agent, group, settings);
            }
            if let SceneCall::SetGroupAcceptNotices {
                group,
                accept_notices,
                list_in_profile,
            } = call
            {
                return group_accept_notices(
                    groups.clone(),
                    agent,
                    group,
                    accept_notices,
                    list_in_profile,
                );
            }
            // Q942 (row P5.28a): a viewer's group notice, `im.dialog` 32, which the
            // circuit decoded off the same `ImprovedInstantMessage` a chat session's
            // four ride and which `GroupsModule.OnInstantMessage`'s `GroupNotice` arm
            // (427-533) answers. The pin raises it from
            // `HandlerImprovedInstantMessage` (`LLClientView.cs` 9126-9149) on the
            // client's one async job queue, whose concurrency is 1 (`JobEngine.cs`
            // 71, 75) and which runs one action to completion before it takes the
            // next (246). Q942's FIX 1: the circuit queues this post on the one
            // group worker the requests above ride, and the region answers it with a
            // marked parts answer whose driver runs the arm to its end under the
            // region's own count of places, so a (58) list request sent just after a
            // notice cannot overtake it. The viewer reads no answer either: what it
            // sees is the alerts 436, 442, 482 and 491 raise and the notice messages
            // 526 sends.
            if let SceneCall::GroupNoticeSend(packet) = call {
                return group_notice_post(&group_notices, &group_notice_posts, agent, packet);
            }
            // Q771: the accept and the decline, 33 and 34, which the circuit's
            // dialog switch reads off the same instant message 32 rides and which
            // `GroupsModule.OnInstantMessage` answers at 535 and 589. The queueing
            // is Q942's FIX 1 for the same reason and on the same worker; what the
            // viewer reads back is the create-update 586 or 647 puts on its feed
            // and the refusal alert 582 raises, and neither is an answer to this
            // post.
            if let SceneCall::GroupNoticeAttachment(packet) = call {
                return group_notice_attachment_post(
                    &group_notice_attachments,
                    &group_notice_posts,
                    agent,
                    packet,
                );
            }
            // Q760: the (349) invite and the two (254) dialogs that answer one
            // join the same bridge and the same module test as the group requests above,
            // and both leave their message on the instant-message door Q847
            // installed, because `OutgoingInstantMessage` (1656-1665) hands it to
            // the root client `GetActiveRootClient` finds. The (349) is
            // registered `doAsync` at Pin10 (8700) and answers no packet:
            // `HandleInviteGroupRequest` is a `void` delegate over
            // `InviteGroup`'s `bool` and discards it (12255-12258). The region id
            // the invite message names (1448) is the one read off the config
            // above, because the frame's own copy is behind `set_im_region`.
            if let SceneCall::InviteGroup { group, invitees } = call {
                return group_invite(
                    groups.clone(),
                    Arc::clone(&grid_names),
                    Arc::clone(&frame),
                    im_region_id,
                    agent,
                    group,
                    invitees,
                );
            }
            if let SceneCall::GroupInviteResponse { dialog, invite } = call {
                return group_invite_response(
                    groups.clone(),
                    Arc::clone(&grid_names),
                    Arc::clone(&frame),
                    agent,
                    dialog,
                    invite,
                );
            }
            // Q862: the `GenericMessage` (261) method `requestonlinenotification`,
            // which `PresenceModule.OnNewClient` (`PresenceModule.cs` 113)
            // registers. The method table is the client's own at the pin and the
            // circuit holds the one name this row answers; the answer is the
            // presence connector's, because the frame holds no presence record of
            // its own.
            if let SceneCall::RequestOnlineNotification(args) = call {
                return presence_notifications(presence.clone(), args);
            }
            // Q914: the three friendship doors — the offer a viewer raises as an
            // instant message whose dialog is 38, and the accept and the decline
            // that answer it. All three packets are registered async at the pin
            // (`LLClientView.cs` 8546-8548), so each reaches this closure from
            // the circuit's one async engine and the region answers from a
            // spawned task, the shape Q862's presence door and Q753's group chat
            // set: the friends service is an HTTP call and D39 keeps the frame
            // thread off it.
            //
            // The frame is what carries the two packets the doors send to a
            // viewer other than the caller: `TerrainFrame::seated` is
            // `FriendsModule.LocateClientObject` (574-587) and
            // `TerrainFrame::send_instant_message` is `SendInstantMessage`
            // (1167-1256). The caller's own (322) rides the answer.
            if let SceneCall::FriendshipOffer(packet) = call {
                return ferroan_region::friends::friendship_offer(
                    friendships.clone(),
                    Arc::clone(&frame),
                    packet,
                );
            }
            if let SceneCall::FriendshipAccept { friend } = call {
                return ferroan_region::friends::friendship_accept(
                    friendships.clone(),
                    Arc::clone(&frame),
                    agent,
                    friend,
                );
            }
            if let SceneCall::FriendshipDecline { friend } = call {
                return ferroan_region::friends::friendship_decline(
                    friendships.clone(),
                    Arc::clone(&frame),
                    agent,
                    friend,
                );
            }
            // Q920: the (26) `AvatarPickerRequest`, a viewer's people search.
            // `UserManagementModule` subscribes `OnAvatarPickerRequest` at
            // `OnNewClient` (`UserManagementModule.cs` 194 at Pin10
            // `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) and answers at 240-247
            // with `GetUserData(query, 500, 1)`; the answer is the account
            // service's rows and this region's own name cache, because the frame
            // holds no people record of its own. The cache is the one
            // `UUIDNameRequest` already fills and the one `grid_names` above
            // feeds, so the clone taken before `RegionOwners::new` is the same
            // `m_userCacheByID` the pin's second pass walks (311).
            if let SceneCall::AvatarPicker { query } = call {
                // Q920's finding 1: the subscription is conditional on the module
                // being enabled, so with `[Modules] UserManagementModule` naming
                // neither module there is no subscriber and a (26) has no answer
                // at all — no account-service call, no cache scan and no (28).
                // `SceneReply::Missing` is that silence, because
                // `circuit_avatar_picker.rs` 289-294 answers `None` for anything
                // but an `Ok(SceneReply::AvatarPicker(..))` and the circuit then
                // sends nothing. The empty list the frame's own fall-through arm
                // answers (`scene_call.rs` 755-784) is **not** the same thing: it
                // is what an enabled module with no account service answers, and
                // it puts a count-zero (28) on the wire.
                if !picker_module.enabled() {
                    return SceneAnswer::Ready(Ok(SceneReply::Missing));
                }
                return avatar_picker(
                    picker_account_uri.clone(),
                    picker_scope,
                    picker_names.clone(),
                    query,
                    picker_module,
                );
            }
            // Q860: the (261) generic messages join the same routing. The
            // circuit has already lower-cased and trimmed the packet's method
            // name (`LLClientView.cs` 8990), so what reaches here is the key the
            // module's dictionary is looked up by, and `profile_bridge::HANDLERS`
            // holds the four methods `UserProfileModule.OnNewClient` registers
            // (433, 439, 440 and 445) in name order. A method the table does not
            // hold answers nothing, as the pin's dictionary lookup that misses
            // does (8992); `autopilot`, registered at `LLClientView.cs` 8759, is
            // one such method here and not in Ferroan at all.
            if let SceneCall::GenericMessage { method, args } = call {
                return generic_message(profiles.clone(), agent, &method, &args);
            }
            // Q861: the four profile writes whose whole handler is one JSON-RPC
            // call, in packet-name order. They share the (261)'s connector, its
            // cache and the circuit's one worker, because in the pin all eight
            // write events are registered `doAsync: true` on the one
            // `m_asyncPacketProcess` engine (`LLClientView.cs` 8544, 8570, 8713,
            // 8714, 8723, 8725, 8727 and 8728) and `UserProfileModule` is the
            // only subscriber any of them has (429-450). Three of the four
            // answer no packet when the service takes the call, so a
            // [`SceneReply::Missing`] here is the success and not a failure.
            if let SceneCall::AvatarNotesUpdate(notes) = call {
                return profile_writes::avatar_notes_update(
                    profile_services.clone(),
                    agent,
                    notes,
                );
            }
            if let SceneCall::ClassifiedDelete(classified) = call {
                return profile_writes::classified_delete(
                    profile_services.clone(),
                    agent,
                    classified,
                );
            }
            if let SceneCall::PickDelete(pick) = call {
                return profile_writes::pick_delete(profile_services.clone(), agent, pick);
            }
            if let SceneCall::UpdateUserInfo(info) = call {
                return profile_writes::update_user_info(profile_services.clone(), agent, info);
            }
            // Q921: the (399) `UserInfoRequest`, whose handler is
            // `UserProfileModule.UserPreferencesRequest` (1515-1533) and not one
            // of the four generic messages above, so it has no entry in
            // `profile_bridge::HANDLERS`. It rides the same registered gate:
            // the pin subscribes `OnUserInfoRequest` at 449 inside the same
            // `Enabled` test those four are registered under. Unlike all four it
            // does answer a region with no profile service —
            // `HandleUserInfoRequest` (9549-9553) has an `else` that sends
            // `(false, true, "")` when nothing is subscribed — and the handler
            // below is that `else`, not a silence.
            if matches!(call, SceneCall::UserInfoRequest) {
                return user_preferences::user_preferences_request(profile_services.clone(), agent);
            }
            // Q885: the (169) `AvatarPropertiesRequest`, and Q921 answers it here
            // rather than in `scene_call.rs`, because the resident route reads four
            // connectors — the profile service, the account service, the groups
            // module and the caps registry — and the frame holds none of them.
            // What Q885's arm answered survives: its NPC leg is
            // `avatar_properties.rs`'s, and both doors reach it through the one
            // `scene_call::npc_profile_reply` builder.
            //
            // The gate is the module's **subscription** and not its registration,
            // and on this call the two differ. `UserProfileModule.Initialise`
            // (275-315) leaves `Enabled` false and returns with no `[UserProfiles]`
            // section (281-286) and with a section whose `ProfileServiceURL` is
            // empty or absent (290-295); `RegionLoaded` (363-380) returns at
            // 365-366 while it is false, then asks for `IUserManagement` at 370
            // and logs an error and sets `Enabled = false` at 371-376 when the
            // region loads none, and subscribes `OnNewClient` at 378 only past
            // both; and `OnNewClient` registers `RequestAvatarProperties` at 428.
            // A region that configures a service and names no user-management
            // module therefore has no subscriber, so
            // `HandleAvatarPropertiesRequest` (`LLClientView.cs` 9060-9064)
            // invokes an empty delegate and the viewer hears nothing whatever the
            // avatar is. `ProfilesClient::subscribed()` is that three-test state;
            // `registered()` — the two-test state Q860's four generic messages
            // gate on above and that Q885 gated this call on — is not, and
            // `ProfilesClient::subscribed()`'s own doc records the widening as
            // deliberate and as confined to the three arms that need it: this
            // (169) at 529, the (174) at 549 and the (43) at 576.
            //
            // The pin does answer something when the section is *absent*, and
            // it is not this: `BasicProfileModule.Initialise` returns while the
            // section is present (`BasicProfileModule.cs` 54-61), `AddRegion`
            // subscribes the same scene event at 74 when it is not, and that
            // module's `RequestAvatarProperties` (124-172) reads the user account
            // at 144 and sends a basic reply — the account's name as its
            // membership and its creation date as `M/d/yyyy` under the invariant
            // culture (146-153, 163-164), empty about text (156), a zero image
            // (158) and "No profile data" (155) — then an interests reply whose
            // five fields are all empty (170-171). Ferroan has no such module,
            // so an absent section sends nothing here and the difference is
            // recorded as a divergence and a proposed split in `docs/found/Q885.md`
            // rather than ported.
            if let SceneCall::AvatarProperties { target } = call {
                if !profiles.subscribed() {
                    return SceneAnswer::Ready(Ok(SceneReply::Missing));
                }
                return avatar_properties::avatar_properties_request(
                    avatar_services.clone(),
                    agent,
                    target,
                );
            }
            // Q921: the (174) `AvatarPropertiesUpdate`, the write the viewer's own
            // profile page raises, and the one of the two Q921 arms whose subject
            // is never a packet field — `AvatarPropertiesUpdate` (1759-1786) takes
            // `remoteClient.AgentId` from the circuit and reads no id off the
            // packet, so `agent` is both the writer and the avatar the refresh at
            // 1785 asks about. The gate is the (169) arm's `subscribed()` for the
            // reason it gives: 428 and 429 are two subscriptions in one
            // `OnNewClient`, so the (169) and the (174) are never in different
            // states, and the handler re-enters `RequestAvatarProperties` on the
            // same client the packet arrived on.
            if let SceneCall::AvatarPropertiesUpdate(update) = call {
                if !profiles.subscribed() {
                    return SceneAnswer::Ready(Ok(SceneReply::Missing));
                }
                return avatar_properties::avatar_properties_update(
                    avatar_services.clone(),
                    agent,
                    update,
                );
            }
            // Q927: the (175) `AvatarInterestsUpdate`, the write the viewer's
            // interests tab raises, and the arm beside the (174) above for the
            // reason that arm gives: 429 and 430 are two of the three subscriptions
            // `OnNewClient` makes together at 428-430, so a region that answers one
            // answers the other, and `HandleAvatarInterestsUpdate` (12416-12425)
            // reads the packet's five fields and invokes
            // `UserProfileModule.AvatarInterestsUpdate` (1595-1627) on the same
            // client. The subject is again never a packet field — 1603 writes
            // `remoteClient.AgentId` — so `agent` is both the writer and the avatar
            // the refresh at 1626 asks about.
            if let SceneCall::AvatarInterestsUpdate(update) = call {
                if !profiles.subscribed() {
                    return SceneAnswer::Ready(Ok(SceneReply::Missing));
                }
                return avatar_properties::avatar_interests_update(
                    avatar_services.clone(),
                    agent,
                    update,
                );
            }
            // Q921: the (43) `ClassifiedInfoRequest`, the second of the two viewer
            // paths this row owes and the one whose subject is a classified rather
            // than an avatar. `LLClientView.HandleClassifiedInfoRequest`
            // (12289-12295) reads the packet's one field and invokes
            // `UserProfileModule.ClassifiedInfoRequest` (609-686), which drains the
            // two books at 57-58, answers from the cache at 631-648 or from
            // `classifieds_info_query` at 650-684, and raises the (44) at 640-643
            // or 682-684. The gate is the (169) and (174) arms' `subscribed()` for
            // the reason they give: 435 subscribes `OnClassifiedInfoRequest` in the
            // same `OnNewClient` as 428 and 429, so a region that configures a
            // service and names no user-management module has no subscriber and the
            // viewer hears nothing whatever the classified is.
            //
            // Unlike the (169) and the (174) it needs none of the frame, the
            // groups module, the caps registry or the presence connector, but it
            // does need `profile_services`: 650's `GetUserProfileServerURI` takes
            // the **owner** the books named at 618 and not the asker, so the
            // handler resolves a locality for an id the circuit never carried and
            // posts 657 to whichever grid answered. That is the account service's
            // URI, the scope and the owner's arriving `ProfileServerURI`, and the
            // connector holds none of the three.
            if let SceneCall::ClassifiedInfoRequest(classified) = call {
                if !profiles.subscribed() {
                    return SceneAnswer::Ready(Ok(SceneReply::Missing));
                }
                return classified_info::classified_info_request(
                    profile_services.clone(),
                    agent,
                    classified,
                );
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
            // Q738: `terrain`/`upload filename` joins the same routed calls
            // and takes the same gate. The pin reads both parameters inside the
            // one `CanIssueEstateCommand(agentId, false)` ask at
            // `LLClientView.cs` 11236 — `upload filename` is a case of the
            // switch at 11241, and `HandleUploadTerrain`
            // (`EstateManagementModule.cs` 1826-1856) runs no gate of its own,
            // unlike the bake's `TerrainModule.cs` 1551 — so the rights check
            // is the download's, word for word, and a failure is the pin's
            // silent return at 11262: no alert, no `RequestXfer`, and the
            // connection lives.
            if let SceneCall::UploadTerrain(client_filename) = call {
                return upload_terrain(&frame, estate_gate.clone(), agent, client_filename);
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
                    estate_connector.clone(),
                );
            }
            // Q743: `telehub` (LLClientView.cs 11273-11288) joins the same
            // routed calls, and the region's write queue like `estatechangeid`
            // does. The gate is the pin's `CanIssueEstateCommand` at 11274,
            // asked before either parameter is read, and a refusal is the
            // case's silent `return` at 11288: no conversion, no event, no
            // packet, no alert and no error. The word and `param1` are already
            // converted at the circuit — `info ui` reads no second block, and a
            // word that will not convert leaves `param1` at zero (11276-11284)
            // — so a packet that arrives here has passed the pin's own
            // conversions.
            if let SceneCall::Telehub(message) = call {
                return ferroan_region::telehub::estate_telehub(
                    region_writes.clone(),
                    &estate_gate,
                    agent,
                    message,
                );
            }
            if let SceneCall::EstateAccessDelta(delta) = call {
                return estate_access_delta(
                    &frame,
                    estate_gate.clone(),
                    agent,
                    delta,
                    estate_fanout.as_ref(),
                );
            }
            // Q720: `estateexperiencedelta` (LLClientView.cs 11156–11164), the
            // pin's second estate delta worker. The outer gate at 11157 is the
            // same call 11148 makes for the delta above, so the arm sits beside
            // it and asks the same gate; the six bits mean something else to
            // this worker than they do to that one, and the gate answers them
            // with the three lists' branch instructions. There is no owner drop
            // (1281–1299 has no counterpart of 816–817) and no identities
            // commit, so unlike the arm above this is not the posted form.
            //
            // The call's second field is the circuit's own identity — the
            // session id and the generation, which the packet does not carry:
            // the pin's request holds `public IClientAPI remote_client;` beside
            // its three converted fields (`EstateManagementModule.cs`
            // 1271–1277 at Pin10 `7dbaf74dd6`), so its dequeue liveness test
            // (1359–1360) and its flush's reply (1344–1345) reach the
            // connection the request arrived on. Both are carried down as that
            // circuit and not as the agent alone, which is what lets a
            // replacement leave the old request's work behind instead of
            // inheriting it — the generation included, because a replayed
            // admission can keep the session id and still replace the circuit.
            if let SceneCall::EstateExperienceDelta(delta, circuit) = call {
                return estate_experience_delta(
                    &frame,
                    estate_gate.clone(),
                    agent,
                    circuit,
                    delta,
                    estate_fanout.as_ref(),
                    &experience_door,
                );
            }
            // Q726: `restart` (LLClientView.cs 11126–11136) posts one call
            // carrying every converted delay, and the gate at 11127 is the
            // region's, asked once per packet as the pin's `foreach` sees it
            // once; a refusal is the case's silent return at 11129. Each delay
            // then answers `HandleEstateRestartSimRequest`
            // (EstateManagementModule.cs 758–785): the disabled alert to this
            // client alone (762), the `-1` delay (769–777) or `ScheduleRestart`
            // (783), the pin's ladder now this region's `estate_restart`, whose
            // last hop is the one restart door the admin restart reaches. The
            // arm is synchronous because the circuit posts the call
            // (`post_scene` drops the answer), so an awaited answer would be
            // dropped before it ran.
            if let SceneCall::EstateRestart(seconds) = call {
                if estate_gate.can_issue_estate_command(agent) {
                    for delay in seconds {
                        if !allow_restart {
                            match frame.admin_alert_user(
                                agent,
                                "Region restart has been disabled on this simulator.".to_owned(),
                            ) {
                                Ok(_) => {}
                                Err(error) => tracing::warn!(
                                    "ferroan-region: the restart-disabled alert was not sent: {error}"
                                ),
                            }
                        } else if delay == -1 {
                            ferroan_region::estate_restart::delay();
                        } else {
                            ferroan_region::estate_restart::schedule(delay);
                        }
                    }
                }
                return SceneAnswer::Ready(Ok(SceneReply::Applied));
            }
            // Q726: `teleporthomeuser` (11216–11222) and `kickestate`
            // (11319–11327) raise the `EstateModule` override
            // (EstateModule.cs 239–279), awaited on the circuit's task — send
            // the prey home, or kick it out when the override's `kick` is set,
            // while it is a root presence of this region, else post the estate
            // connector's one-user home. The gate at 11217 and 11321 is the
            // region's; a refusal is the pin's silent return. The raise is
            // awaited here and not posted, as `forward_estate_home_one` says,
            // because the override's legs run on the answer's future.
            if let SceneCall::EstateTeleportHomeOne { prey, kick } = call {
                if !estate_gate.can_issue_estate_command(agent) {
                    return SceneAnswer::Ready(Ok(SceneReply::Applied));
                }
                let handler = estate_handler.clone();
                let simulation = simulation.clone();
                return SceneAnswer::wait(async move {
                    if let Some(handler) = handler {
                        handler.raise_home_one(&simulation, prey, kick).await;
                    }
                    Ok(SceneReply::Applied)
                });
            }
            // Q726: `teleporthomeallusers` (11223–11228) raises the override's
            // all-users form (EstateModule.cs 281–312) — every root of this
            // region sent home and the estate's other regions asked — awaited as
            // the one user's is. The gate at 11224 is the region's.
            if let SceneCall::EstateTeleportHomeAll = call {
                if !estate_gate.can_issue_estate_command(agent) {
                    return SceneAnswer::Ready(Ok(SceneReply::Applied));
                }
                let handler = estate_handler.clone();
                return SceneAnswer::wait(async move {
                    if let Some(handler) = handler {
                        handler.raise_home_all().await;
                    }
                    Ok(SceneReply::Applied)
                });
            }
            // Q374a: only the arrival seat reads the address, so an `Arrive`
            // consults the board and carries it into `scene_call_arrival`, which
            // puts it on the presence the frame seats. Every other call takes the
            // plain path, except the two wear arms below. The pin reads the
            // address off the owner's `ControllingClient` (`LSLSystemAPI.cs`
            // 15387), never off a forwarded-for header. The board cannot be empty
            // here for want of a publish: `UseCircuitCode` publishes before any
            // other packet is read, and `State::handle` drops every packet that
            // is not one while the serve has no peer, so the arrival — dispatched
            // from `send_arrival`, which the serve loop reaches only with a peer
            // set — always reads a peer this serve opened, and the latest one
            // where a child re-opened the circuit from another endpoint.
            // Q571e1: `ScenePresence.CompleteMovement`'s attachment block
            // (2531–2546), which the pin runs on the scene's thread inside the
            // movement completion and whose one arrival the circuit raises as
            // this call.
            // Q451's review FIX A: the presence this arrival seats is named with
            // the agent's active group *inside* the arrival, as the pin's
            // `ScenePresence` constructor names the client view's
            // (`ScenePresence.cs` 1253) before the scene graph publishes the
            // presence (`SceneGraph.cs` 732). The membership is read here, on
            // this thread and not the frame's, and the group rides into the post,
            // so there is no moment at which the presence is seated, announced
            // and past `llTransferOwnership`'s presence gate
            // (`LSLSystemAPI.cs` 10625-10626) with its group still nil. The
            // answer the circuit gets is the arrival's own — the read adds no
            // reply of its own and refuses nothing — and the circuit awaits it
            // before it sends the arrival packet, so the viewer cannot act on
            // the presence either.
            // The walk (Q571e1) still starts behind the post: the seat posts
            // synchronously and the frame answers its requests in post order, so
            // the walk reads the appearance the arrival installed — but now the
            // post itself waits on the membership, so the walk waits with it. A
            // walk the book refuses costs the arrival nothing: it is already
            // posted.
            if let SceneCall::Arrive(pose, look_at) = call {
                let viewer_address = scene_addresses.address(agent);
                let seat_frame = Arc::clone(&frame);
                let seat_groups = groups.clone();
                let seat_walks = walks.clone();
                let seat_inventory = walk_inventory.clone();
                return SceneAnswer::wait(async move {
                    let active_group = arrival_active_group(seat_groups, agent).await;
                    let answer = scene_call_arrival(
                        &seat_frame,
                        agent,
                        pose,
                        look_at,
                        viewer_address,
                        active_group,
                    );
                    if let Some(inventory) = seat_inventory.as_ref() {
                        seat_walks.start(Arc::clone(&seat_frame), inventory.clone(), agent);
                    }
                    answer.reply().await
                });
            }
            // The viewer's own two wear requests, which the pin subscribes at
            // `AttachmentsModule.cs` 997–998 and answers synchronously on its
            // scene thread. Neither sends anything back (9385 and 9399 invoke
            // and drop), so both post and answer applied, and both take one of
            // the region's wear-post slots before either asks the frame.
            if let SceneCall::RezSingleAttachmentFromInv(item_id, point) = call {
                return rez_single_attachment_post(
                    Arc::clone(&frame),
                    &wear_posts,
                    agent,
                    item_id,
                    point,
                );
            }
            if let SceneCall::RezMultipleAttachmentsFromInv(items) = call {
                return rez_multiple_attachments_post(
                    Arc::clone(&frame),
                    &wear_posts,
                    agent,
                    items,
                );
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
        friendships,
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
    let (position, land, members, group_powers, active_group) = if already_stopped {
        (
            agent.start_pos,
            Vec::new(),
            BTreeSet::new(),
            HashMap::new(),
            Uuid::nil(),
        )
    } else {
        // RefreshGroupMembership runs in the ScenePresence constructor, before
        // the viewer connects. A transport error leaves the map empty: the
        // overlay still goes out, and every group cell reads as non-member.
        //
        // Its second leg is the active group. `GetActiveMembershipData`
        // (`GroupsModule.cs` 943–946) reads the grid's row, and 13221–13237
        // keeps it only when the membership map above holds that id, writing the
        // zero defaults when it does not, when no row answers, or when the
        // lookup failed. Both legs go out together because the pin runs the whole
        // method at one statement (`ScenePresence.cs` 1253), and the
        // `GroupMemberData` cap's zero-id fallback (`BunchOfCaps.cs`
        // 2208–2213) reads the result on the first request, before any group
        // update can arrive (Q762).
        let frame = terrain.as_deref();
        let ((position, land), memberships, active) = tokio::join!(
            terrain_login(frame, agent.start_pos, !view_child),
            config.groups.memberships(agent.expect.agent_id),
            config.groups.active_membership(agent.expect.agent_id),
        );
        let group_powers = match memberships {
            Ok(rows) => rows.into_iter().collect(),
            Err(error) => {
                tracing::error!("ferroan-region: group membership lookup failed: {error}");
                HashMap::new()
            }
        };
        let active_group = match active {
            Ok(Some(active)) if group_powers.contains_key(&active.group_id) => active.group_id,
            Ok(_) => Uuid::nil(),
            Err(error) => {
                tracing::error!("ferroan-region: active group lookup failed: {error}");
                Uuid::nil()
            }
        };
        let members = group_powers.keys().copied().collect();
        (position, land, members, group_powers, active_group)
    };
    // Q829: the arrival this region reports is the centre the frame creates the
    // character at on a region whose pose owner is the character leg, and the
    // seat `terrain_login` lifted to on one the stand-in owns. The pin builds
    // the actor at the arrival centre in `JoltScene.CreateAvatar` (1164-1204)
    // and `ActivityDetector` samples `SceneAgent.AbsolutePosition` after it, so
    // its arrival is the centre on all three axes: that getter writes
    // `m_pos = PhysicsActor.Position` and returns it once `MakeRootAgent` has
    // created the actor (`ScenePresence.cs` 784-790), and `CompleteMovement`
    // re-reads it for `MoveAgentIntoRegion` (2325-2331, 2375, 2451), so the
    // packet carries the centre over the `StartPos` the field held at the head
    // of that method. `ArrivalCentreZ` has that one production caller and no
    // other, so a region on any other backend takes the position as given and
    // reports the seat it has. This region's half of the centre is the
    // `GridUser` row and the spawn; the packet's half is the frame's `Arrive`
    // answer, which runs the same arithmetic over the pose the record keeps, so
    // all three carry one number either way. The pose the region steps from is
    // the seat. A region with no map, or a frame that cannot answer, reports the
    // seat it has, as `terrain_login` does.
    let arrival_centre = match terrain.as_deref() {
        Some(frame) => match frame.arrival_centre(position) {
            Ok(pending) => match pending.wait().await {
                Ok(centre) => centre,
                Err(error) => {
                    tracing::error!("ferroan-region: arrival centre: {error}");
                    position
                }
            },
            Err(error) => {
                tracing::error!("ferroan-region: arrival centre: {error}");
                position
            }
        },
        None => position,
    };
    // Logout reports this. It starts as the login position and follows a local landing.
    let landed = Arc::new(Mutex::new(position));
    // `LLClientView.IsActive`: the frame sends minimap dots only once the
    // viewer's `UseCircuitCode` has opened the circuit.
    let circuit_open = Arc::new(std::sync::atomic::AtomicBool::new(false));
    if !already_stopped {
        // Q917 FIX 6: the row writes this agent's previous session left queued,
        // before the read of them. The pin stores the row inside the close and
        // returns (`AvatarFactoryModule.cs` 148 into the synchronous 921 and 923),
        // so a relog cannot read a row the session before it had not written;
        // Ferroan hands that write to the save worker and acknowledges the removal
        // at once, which leaves the worker inside the inventory read while this
        // viewer is already back. The wait is here and not on the frame thread,
        // and the count it waits on is the one the frame thread raised when it
        // queued the job (`pending_writes`), so no service I/O reaches the frame
        // and no second writer reaches the scene (D6).
        // The answer says whether the deadline ran out. It does not refuse the
        // admission — D6's own rule at `set_appearance.rs` 284 is that the login
        // must not be refused on a service hiccup, and the pin seats the
        // presence whatever the avatar service did (`LLLoginService.cs`
        // 1070-1073) — but a row read after the deadline may be one the session
        // before it had not finished writing, so everything taken from it is
        // marked below as not having been read.
        let mut queued_before = 0;
        let mut settled_before = 0;
        // Q917 FIX 6: two figures are taken around the read and the retained outfit
        // after it, and none of the three is answered by the read itself.
        //
        // The retained outfit is taken **once**, below the read, and that one sample
        // is the one the admission acts on. An earlier version took it before the
        // read as well, and this paragraph argued the first sample was the one that
        // saw the departing session's entry; the review's second run read the code
        // instead of the paragraph and found the first sample was discarded either
        // way — overwritten under `if stale` below, and unread when `stale` is false,
        // both of its consumers being guarded by `stale`. It cost a lock on the
        // window and a clone of every retained layer on each admission that met a
        // queued write, which is the common case for a relogin. The question the
        // first sample was argued to answer is the second one's together with the
        // re-read below: the save worker settles its last job the moment the write's
        // HTTP call returns (`appearance_save.rs`'s `run`, into `settled`) and
        // `settled` takes a departed entry with it, so an entry still standing after
        // a counter that moved is the stamped one (`outfit_window.rs`'s `resolve`
        // stamps before it raises the counter), and an admission that finds none
        // re-reads the row rather than concluding from the landing that the record
        // is what the first read held.
        //
        // The count and the settle counter are both taken at the two ends of the
        // read, and between them they say whether the row is a read of the record
        // at all. A count above zero when the read starts is a write the service
        // had not taken when the read was served; a count above zero when it ends
        // is one queued inside the read's flight. Neither sees a write that
        // **both** started and finished inside the read, because the depth stands
        // at zero at either end — which is the review's point, and the reason the
        // counter is sampled too. The counter is raised once by every row write the
        // worker settles and never lowered, so a counter that moved across the read
        // says a row was written inside it however short the gap was. A counter
        // that did not move and a count of zero at both ends is the write having
        // landed before the service copied the row, which the worker's own order
        // guarantees — it raises the counter after `save`'s POST returned — so the
        // row is the record's however long the wait above ran, and a crossing that
        // ran out a moment before the write settled is not stale.
        let mut retained = None;
        if let Some(frame) = terrain.as_deref() {
            // The wait is the bound `region.appearance-save-wait` describes and its
            // own readout is raised inside the call. What it answers decides nothing
            // at this site: the two figures the admission acts on are the two below,
            // and the entry is sampled once and after the read.
            ferroan_region::appearance_save::after_queued_writes(frame, agent.expect.agent_id)
                .await;
            let writes = frame.pending_writes();
            queued_before = writes.queued(agent.expect.agent_id);
            settled_before = writes.settles(agent.expect.agent_id);
        }
        let (mut avatar, mut stored) = ferroan_region::avatar::load(
            &config.avatar_server_uri,
            agent.expect.agent_id,
            &agent.first_name,
            &agent.last_name,
        )
        .await;
        let mut stale = queued_before > 0;
        if let Some(frame) = terrain.as_deref() {
            let writes = frame.pending_writes();
            stale |= writes.queued(agent.expect.agent_id) > 0
                || writes.settles(agent.expect.agent_id) != settled_before;
        }
        if stale && let Some(frame) = terrain.as_deref() {
            // Q917 FIX 6: the one sample, and the one the lay-over below reads. An
            // entry taken before the read would hold the asset leg the departing
            // viewer's packet carried, which is the zero — `now_wearing::Wearing`
            // has no asset field — and the write that would have named the asset
            // (`SetAppearanceAssets` 921, ahead of the store at 923) can both start
            // and finish inside the read, which the depth cannot see and the counter
            // above can. Laying that clone over the reply is the review's finding:
            // the returning presence carries the item with the zero asset. Sampled
            // here the entry is either the stamped one or gone, and gone means the
            // branch below reads the settled row rather than overwriting it with
            // what the packet held.
            retained = frame.outfit_window().retained(agent.expect.agent_id);
        }
        // Q917 finding 6, reading (b): the outfit the departing viewer left
        // behind. The frame thread holds that entry while the write their
        // departure queued is still in flight (`outfit_window.rs`'s `depart` and
        // the save worker's `settled`), because the pin stores the row inside its
        // own close and this region acknowledges the removal at once. A stale
        // admission is the one that can meet it: the row read above is then one
        // the session before it had not finished writing, and the retained entry
        // is the only thing in the region that knows what the departing viewer
        // wore. It is laid over that row slot by slot, so the slots the viewer
        // changed — and the slots they took something off, which the retained
        // entry holds nothing in — are the ones it answers and every other keeps
        // what the service holds.
        //
        // A stale admission whose sample finds no entry to lay over
        // reads the row **once more**, which is the review's other half: the write
        // may have settled after the service copied the row, and the second read is
        // the one that sees it land. One read and not a loop, because the bound above
        // is already five seconds and the pin's own close writes the row
        // synchronously — a second read is this port's repair and not its shape. An
        // admission that is not stale reads once, as before: a count of zero at both
        // ends *and* a counter that did not move is the write having landed, which is
        // also what a refused or failed write leaves, so the stored row counts and
        // the person is not held in clothes the service does not have for longer than
        // the window.
        if stale && retained.is_none() {
            let (again, second) = ferroan_region::avatar::load(
                &config.avatar_server_uri,
                agent.expect.agent_id,
                &agent.first_name,
                &agent.last_name,
            )
            .await;
            avatar = again;
            stored = second;
        }
        let laid_over = if stale {
            retained
                .as_deref()
                .map(|rows| ferroan_scene::outfit_window::lay_over(rows, &stored.wearables))
        } else {
            None
        };
        // Q917 FIX 6: the attachment rows go with the wearables. A write still
        // in flight is the previous session's `setavatar`, and `AvatarService`
        // deletes every stored row the written appearance does not carry
        // (`AvatarService.cs` 112 at Pin10 `7dbaf74dd6`), so a login that read
        // them before it landed and wrote them back after it would take the
        // attachments that session added. `None` is Q571g's "never read": the
        // stored rows stand and the next save keeps them.
        let mut stored_attachments = stored.attachments;
        if stale {
            stored_attachments = None;
        }
        // Q917 FIX 3: the baseline the viewer's first `AgentIsNowWearing` folds
        // into. This region's own read of the row is the one that can fail, and a
        // failure answers no rows, so the outfit is chosen here rather than posted
        // as read: the admitted appearance the login packed when the read failed,
        // and the constructor's own when neither answered. The pin never starts a
        // presence with an empty list (`LLLoginService.cs` 1070-1073,
        // `Scene.cs` 3436, `ScenePresence.cs` 1239), and an empty one takes the
        // slots the viewer did not name down with the slot it did. A crossing that
        // found the previous session's outfit retained answers with that instead,
        // laid over this row slot by slot (`lay_over` above), so the slots the
        // departing viewer changed are the slots this baseline holds.
        let stored_wearables = laid_over.unwrap_or_else(|| {
            ferroan_region::avatar::login_outfit(&stored.wearables, agent.appearance.as_ref())
        });
        // Q917 FIX 3 and FIX 6: whether that baseline is a read of the row at
        // all. A failed `getavatar` answers no rows, and a row read while a write
        // was in flight may be one the session before it had not finished
        // writing. In neither case does the pin's presence hold what the service
        // holds, so the frame keeps the baseline beside the folded rows and the
        // save a change queues takes every slot the viewer's own packets did not
        // name from the row it reads at save time (`AvatarFactoryModule.cs`
        // 1391-1396) rather than writing the constructor's defaults over the
        // resident's stored pants.
        let unreadable = stored.wearables.is_empty() || stale;
        let expect = agent.expect;
        let half_height = avatar.height / 2.0;
        let mut arrival = config.arrival(arrival_centre);
        arrival.land = land;
        arrival.teleport_flags = agent.teleport_flags;
        arrival.crossing_flags = 0;
        // The constructor's `RefreshGroupMembership` result (Q762). The circuit
        // posts it to the frame after the `Arrive` that builds the presence, so
        // the cap's zero-id fallback reads this group rather than the zero the
        // fresh presence holds. Zero posts nothing.
        arrival.active_group = active_group;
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
        // The presence's `GodController`, built at the same point as the C#
        // one (`ScenePresence.cs` 1208–1218) and carried on the viewer's link
        // from there (Q858). The account lookup runs for every grid-god
        // candidate, estate staff included, as C# fetches the account for
        // every presence, and shares the admission cache; a failure reads as
        // no level.
        let god_level = staff.god_level(expect.agent_id).await;
        let god = staff.god_controller(expect.agent_id, god_level);
        // Q899 FIX 1: the two halves of `AvatarAppearance` the look carries,
        // and they are the two the presence is seeded with above and not the
        // read alone. The pin has one appearance and not two: the login packs
        // it, `Scene.cs` 3436 seats it and `ScenePresence.cs` 1239 assigns it,
        // so the presence the viewer sits in and the look a bot is cloned from
        // that presence hold the same records. Reading only the service row
        // here left the two apart whenever that row answered nothing — an
        // empty avatar-service URI, a failed `getavatar` or a read still
        // behind the previous session's write — and the admitted appearance
        // the circuit carried was spent on the bake and the baseline and never
        // on the look. `login_outfit` and `login_attachments` are the one
        // answer both halves now take.
        //
        // Q899's review round put the same seat on the frame's side, and it is
        // the reason the attachment half is not only a clone's business:
        // `Request::Arrive` seeds the presence's model from this look's records
        // on every leg no read answered, as `Scene.cs` 3436 seats the circuit's
        // appearance into the presence it creates. So the two halves below are
        // the appearance the viewer sits in until a read replaces it, and the
        // `stored_attachments` post below is a replay over that seat and not
        // the seat's only source — which is what makes a leg that never read
        // anything leave the admission standing. An attach this path refused
        // posts nothing, so the arrival drains no rows and neither seeds the
        // model nor marks it unread.
        let outfit = ferroan_scene::Outfit {
            wearables: stored_wearables.clone(),
            attachments: ferroan_region::avatar::login_attachments(
                stored_attachments.as_deref(),
                agent.appearance.as_ref(),
            ),
        };
        // The owner and the frame use the same region id space, even if attach fails.
        let attached = if let Some(frame) = terrain.as_deref() {
            // Q941: the seated viewer's feed, carrying this circuit's own
            // session. `ChangePlacement`'s removal (681) writes it at
            // `LLClientView.cs` 13574 and the frame has no other handle on it.
            let feed = frame.new_feed_for(expect.session_id);
            let link = ferroan_scene::ViewerLink {
                feed: Arc::clone(&feed),
                seeds_sent: Arc::clone(&agent.seeds_sent),
                circuit_open: Arc::clone(&circuit_open),
                teleport_flags: Arc::clone(&agent.teleport_flags_cell),
                look: Arc::new(ferroan_scene::AvatarLook {
                    outfit,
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
                god,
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
                // so the arrival finds them. `None` is the leg a failed
                // `getavatar` and a grid that configures no avatar service both
                // answer with (Q571g, and Q899 FIX 1 for the empty URI), and it
                // rides the same post: the arrival seeds the presence's model
                // from the look's records and marks the presence as never
                // having read the rows, so the admission stands in the list the
                // two owner copies read and the next appearance save keeps the
                // resident's stored ones instead of writing an empty set over
                // them. A refusal leaves the arriving presence with the
                // constructor's empty attachment half. An attach that failed
                // posts nothing, because there is no viewer for the rows to
                // wait beside.
                if let Err(error) = frame.stored_attachments(expect.agent_id, stored_attachments) {
                    tracing::warn!(
                        "ferroan-region: the stored attachments were not posted: {error}"
                    );
                }
                // Q917: the outfit beside them, which the pin reads onto the
                // presence's appearance as it is built and which every
                // `AgentIsNowWearing` the viewer sends then folds into rather
                // than replacing. It is posted after the attachments and before
                // the arrival, in the same window and for the same reason, and
                // the choice above has already been made, so a login the avatar
                // service answered nothing for posts the constructor's layers
                // and not an empty list. A refusal — the one failure on this
                // path that is not a read — still leaves the viewer's first list
                // folding into an empty set, the shape a failed `getavatar`
                // leaves the attachment half in, and the next login posts it
                // again.
                if let Err(error) =
                    frame.stored_wearables(expect.agent_id, stored_wearables, unreadable)
                {
                    tracing::warn!("ferroan-region: the stored outfit was not posted: {error}");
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
        // FriendsModule.OnNewClient (352-373), whose last instruction is
        // `CacheFriends(client)` (372) and whose comment at 365-371 says it must
        // not be async: code after it can outrun the fill and read a still empty
        // list, which is what makes the offer's duplicate test at 679-687 able to
        // fire at all. The pin blocks the scene's event thread for the length of
        // the call and so does this; a friends service that cannot be answered
        // answers the empty array at `FriendsServicesConnector.cs` 149-154 and
        // the login goes on. `FriendsModule` subscribes `OnInstantMessage` at 354
        // before it and returns at 356-357 for an `INPC`, so a non-client agent is
        // not cached here either; `cache_friends` runs for every arrival and the
        // door's own `registered()` test is the gate the pin's module loader is.
        //
        // The two names go in beside the fill because the pin's `OnNewClient` is
        // handed the `IClientAPI` and reads `client.Name` (`LLClientView.cs` 451)
        // off it whenever a door asks — `AddFriendship` (755) and
        // `OnDenyFriendRequest` (786) both do — and Ferroan's doors are reached
        // from a closure the region gives the agent and not the circuit. The same
        // two parts are the ones `Scene.CacheUserName` caches above and
        // `attach_chat` joins below, and `Friendships` spends them at
        // `client_closed`, so the module holds the client for as long as the
        // region does.
        ctx.friendships
            .cache_friends(expect.agent_id, &agent.first_name, &agent.last_name)
            .await;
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
                        CircuitStop::Kick(_) => {
                            tracing::info!("ferroan-region: estate command kicked the agent")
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
                                notify_root_arrival(
                                    &grid_user,
                                    &presence,
                                    &config,
                                    &agent,
                                    arrival_centre,
                                )
                                .await;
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
    // FriendsModule.OnClientClosed (408-427)'s dictionary half, at the same
    // moment: the serve is over and the presence has left the frame, so the
    // refcount `CacheFriends` raised comes down and the list goes with the last
    // client holding it. `m_OnlineFriendsCache`'s removal at 419 and the
    // `StatusChange(agentID, false)` at 411-415 belong with the online notices,
    // which Q914's first part does not port.
    ctx.friendships.client_closed(agent.expect.agent_id);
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

/// Wear posts one region holds in flight, bounded as [`MAX_GOD_MARKS`] bounds the
/// region's god marks (Q571e1). Both 395 and 396 start a task of their own, and
/// the frame's request channel is a `std::sync::mpsc` one that refuses for no
/// room (`frame.rs`'s `Request` sender), so this is the only count between a flood
/// of either packet and an unbounded task set: one slot per packet, held until
/// the frame's answer arrives and the rez is posted.
///
/// 64 is above what a region's agents produce in one tick. A post lives one frame
/// round trip and the frame answers its requests on its next tick, so the count a
/// flood reaches is a same-tick burst and not a rate; an arrival's own rezzes ride
/// the arrival walk under `region.attachment-walks` and not this count, and a
/// viewer wears in one packet per gesture, a batch being one packet however many
/// pairs it carries.
const MAX_WEAR_POSTS: usize = 64;

/// One wear post's slot in [`MAX_WEAR_POSTS`], returned on every exit path.
///
/// The task that holds one gives its slot back when it ends, and the post that
/// never starts a task — the frame's door answering an error — gives it back on
/// the way out of the function. A task that ends early, a panic in the wait or a
/// cancellation added later, drops this and so holds no slot.
struct WearSlot(Arc<AtomicUsize>);

impl Drop for WearSlot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Take one of the region's wear-post slots, or report the bound and answer
/// `None` past the cap.
///
/// The count is raised before the frame's door is asked and lowered again here,
/// so a post the cap refuses queues no request nobody reads: a refused post costs
/// its caller one comparison and one readout under
/// `region.attachment-wear-posts`
/// ([docs/limits/region.attachment-wear-posts.md](../../../docs/limits/region.attachment-wear-posts.md)),
/// observed at the count that would have been in flight, as [`god_mark_post`]
/// observes `parcel.god-marks` at `MAX_GOD_MARKS + 1`.
fn wear_slot(posts: &Arc<AtomicUsize>) -> Option<WearSlot> {
    let waiting = posts.fetch_add(1, Ordering::AcqRel);
    if waiting >= MAX_WEAR_POSTS {
        posts.fetch_sub(1, Ordering::AcqRel);
        ferroan_diag::refuse(
            ferroan_diag::REGION_ATTACHMENT_WEAR_POSTS,
            ferroan_diag::Kind::Hard,
            MAX_WEAR_POSTS as u64,
            waiting as u64 + 1,
            "attachment wear posts",
        );
        return None;
    }
    Some(WearSlot(Arc::clone(posts)))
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
/// And counted as `god_mark_post`'s marks are, because nothing else counts them.
/// The frame's request channel is a `std::sync::mpsc` one that refuses for no
/// room, so [`MAX_WEAR_POSTS`] slots per region are the only bound on the task
/// set a flood of 395s leaves, and [`wear_slot`] takes one before the frame's
/// door is asked, so a refused post queues no request nobody reads. The post's
/// own outward effect stays [`TerrainFrame::rez_object`] — a `try_send` into the
/// region's rez worker, capped at 16 jobs and refusing with a readout under
/// `region.inventory-rez-jobs`
/// ([docs/limits/region.inventory-rez-jobs.md](../../../docs/limits/region.inventory-rez-jobs.md))
/// when the worker is behind — which is why this cap is not that one: the two
/// count different things, and a post past this one is reported under
/// `region.attachment-wear-posts`
/// ([docs/limits/region.attachment-wear-posts.md](../../../docs/limits/region.attachment-wear-posts.md)).
fn rez_single_attachment_post(
    frame: Arc<TerrainFrame>,
    posts: &Arc<AtomicUsize>,
    agent: Uuid,
    item_id: Uuid,
    point: u8,
) -> SceneAnswer {
    let Some(slot) = wear_slot(posts) else {
        return SceneAnswer::Ready(Ok(SceneReply::Applied));
    };
    // The handle is dropped, as `god_mark_post` drops its own: the task lives
    // one frame round trip and the circuit holds no join point for it. The slot
    // rides the task and is given back when it ends, and is given back here too
    // when the frame refused the door and no task was started.
    match frame.rez_attachment_from_inv(agent, item_id, point) {
        Ok(pending) => {
            tokio::spawn(async move {
                // A named binding, not `let _`: that drops the slot at the end
                // of the statement and spends it on every post.
                let _slot = slot;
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
///
/// [`rez_single_attachment_post`]'s cap applies here as it does there: a batch
/// holds one slot of [`MAX_WEAR_POSTS`] however many pairs it carries, as it
/// starts one task, and a batch past the cap queues no request at all.
fn rez_multiple_attachments_post(
    frame: Arc<TerrainFrame>,
    posts: &Arc<AtomicUsize>,
    agent: Uuid,
    items: Vec<(Uuid, u8)>,
) -> SceneAnswer {
    let count = items.len();
    let Some(slot) = wear_slot(posts) else {
        return SceneAnswer::Ready(Ok(SceneReply::Applied));
    };
    // The slot is taken before the frame's door, and the batch holds one whatever
    // the pair count is, as the packet holds one task.
    match frame.rez_attachments_from_inv(agent, items) {
        Ok(pending) => {
            tokio::spawn(async move {
                // A named binding, not `let _`: that drops the slot at the end of
                // the statement and spends it on every post.
                let _slot = slot;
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn agent(tail: u128) -> Uuid {
        Uuid::from_u128(0x571e_3000_0000_4000_8000_0000_0000_0000 | tail)
    }

    /// This bound's refusal count, read the way this crate's counter tests read
    /// theirs: the metrics text's one line per (limit, action) pair. The route is
    /// not a metrics label, so what the count proves is that the funnel's own
    /// `refuse` ran twice; the readout's text below carries the route, the kind
    /// and the two numbers the limits row names.
    fn wear_post_refusals() -> u64 {
        let needle = format!(
            "ferroan_limit_hits_total{{limit=\"{}\",action=\"refuse\"}} ",
            ferroan_diag::REGION_ATTACHMENT_WEAR_POSTS
        );
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(&needle)?.parse().ok())
            .unwrap_or(0)
    }

    /// [`MAX_WEAR_POSTS`]'s bound, at both of the region's wear packets and read
    /// off the counter and off the registry's readout.
    ///
    /// The counter is preset to the cap rather than filled by 64 posts, as
    /// `the_god_mark_bound_refuses_past_the_cap_and_reports_it` presets its own:
    /// what the bound owes is what happens on the 65th, and a test that reached
    /// 64 through the frame's door would be racing the frame thread for the
    /// answer instead of reading the cap. Both packets are called because they
    /// are two call sites over one counter, and a cap applied at one of them is
    /// a cap on one packet and not on the other.
    ///
    /// The frame holds no presence for the agent, so a post this cap admits would
    /// answer its plan with nothing and post no rez; none is admitted, and the
    /// region's outbound calls are not reached either way.
    #[tokio::test]
    async fn a_wear_post_past_the_cap_is_refused_at_both_packets_and_reports_it() {
        // The count is a delta over a store this binary's other tests *clear*, so
        // the binary's one gate is held for the whole body (Q958).
        // `crate::diag_serial` says why one gate and not this module's own.
        let _diag = crate::diag_serial::hold();

        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let posts = Arc::new(AtomicUsize::new(MAX_WEAR_POSTS));
        let before = wear_post_refusals();

        let single = rez_single_attachment_post(
            Arc::clone(&frame),
            &posts,
            agent(0x00a1),
            Uuid::from_u128(0x11),
            0,
        );
        let batch = rez_multiple_attachments_post(
            Arc::clone(&frame),
            &posts,
            agent(0x00a2),
            vec![(Uuid::from_u128(0x21), 0), (Uuid::from_u128(0x22), 1)],
        );
        for (packet, answer) in [("395", single), ("396", batch)] {
            assert!(
                matches!(answer, SceneAnswer::Ready(Ok(SceneReply::Applied))),
                "a refused {packet} still answers applied, as 9385 and 9399 invoke and drop"
            );
        }
        assert_eq!(
            posts.load(Ordering::Acquire),
            MAX_WEAR_POSTS,
            "neither refusal spent a slot, and neither gave back one it had not taken"
        );
        assert_eq!(
            wear_post_refusals(),
            before + 2,
            "each packet reported its own refusal, and no other bound's"
        );
        let report = ferroan_diag::render();
        assert!(
            report.contains(&format!(
                "limit {} hard refuse configured={MAX_WEAR_POSTS} observed={} route=attachment wear posts",
                ferroan_diag::REGION_ATTACHMENT_WEAR_POSTS,
                MAX_WEAR_POSTS + 1
            )),
            "the readout names the bound, the count in flight and the route: {report}"
        );
    }

    /// A post holds its slot across the frame's round trip and gives it back when
    /// its task ends, which is what makes the cap a bound on the posts in flight
    /// and not a budget the region spends once and never recovers.
    ///
    /// The first assertion needs no yield: `tokio::spawn` schedules and the test
    /// body owns the thread until it awaits, so the task has not run and the slot
    /// is the post's alone — the shape
    /// `a_second_walk_for_one_avatar_is_refused_while_the_first_runs` relies on.
    /// The second waits on the frame thread with a deadline and not with a count
    /// of turns, because when the answer arrives is the frame's and not the
    /// runtime's.
    #[tokio::test]
    async fn a_wear_post_holds_its_slot_until_the_frame_answers() {
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let posts = Arc::new(AtomicUsize::new(0));

        let answer = rez_single_attachment_post(
            Arc::clone(&frame),
            &posts,
            agent(0x00b1),
            Uuid::from_u128(0x31),
            0,
        );
        assert!(matches!(
            answer,
            SceneAnswer::Ready(Ok(SceneReply::Applied))
        ));
        assert_eq!(
            posts.load(Ordering::Acquire),
            1,
            "the post holds its slot while the frame's plan is outstanding"
        );

        let released = tokio::time::timeout(Duration::from_secs(10), async {
            while posts.load(Ordering::Acquire) != 0 {
                tokio::task::yield_now().await;
            }
        })
        .await;
        assert!(
            released.is_ok(),
            "the frame answered the post's plan request within ten seconds"
        );

        // The slot is back, so the next post is admitted and holds one again.
        let again =
            rez_single_attachment_post(frame, &posts, agent(0x00b2), Uuid::from_u128(0x32), 0);
        assert!(matches!(again, SceneAnswer::Ready(Ok(SceneReply::Applied))));
        assert_eq!(
            posts.load(Ordering::Acquire),
            1,
            "a region that stops flooding is admitted again"
        );
    }

    /// A batch holds one slot whatever its pair count is, as it starts one task
    /// and the frame's door loops the pairs itself (802–816). The count the pairs
    /// carry is not the count the cap spends, and a cap that charged one slot per
    /// pair would refuse a region wearing three items at once.
    #[tokio::test]
    async fn a_wear_batch_holds_one_slot_however_many_pairs_it_carries() {
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let posts = Arc::new(AtomicUsize::new(0));

        let answer = rez_multiple_attachments_post(
            Arc::clone(&frame),
            &posts,
            agent(0x00c1),
            vec![
                (Uuid::from_u128(0x41), 0),
                (Uuid::from_u128(0x42), 1),
                (Uuid::from_u128(0x43), 2),
            ],
        );
        assert!(matches!(
            answer,
            SceneAnswer::Ready(Ok(SceneReply::Applied))
        ));
        assert_eq!(posts.load(Ordering::Acquire), 1, "three pairs, one slot");

        let released = tokio::time::timeout(Duration::from_secs(10), async {
            while posts.load(Ordering::Acquire) != 0 {
                tokio::task::yield_now().await;
            }
        })
        .await;
        assert!(
            released.is_ok(),
            "the frame answered the batch's plan request within ten seconds"
        );
    }

    /// The captured Robust `CreateAgent` body, which `simulation.rs`'s own
    /// admission tests post. [`serve_agent`] takes an `AcceptedAgent`, and the
    /// only way to mint one is the region's admission, so the login here is the
    /// capture and not a hand-built argument.
    const CREATE_AGENT_REQUEST: &str =
        include_str!("../../../fixtures/region-login/create-agent.request.json");

    /// The grid's `VerifyUserPresence` answer, spelled as `simulation.rs`'s own
    /// admission tests spell it.
    fn served_presence_reply(user: Uuid) -> String {
        format!(
            "<?xml version=\"1.0\"?><ServerResponse><result type=\"List\"><UserID>{user}</UserID></result></ServerResponse>"
        )
    }

    /// One row of the pin's `Friends` table, written the way the store writes it:
    /// both ids as the canonical text the join binds and `Flags` as the number in
    /// text. One direction only, which is the shape the store's own `left join`
    /// answers a missing reverse row from (`crates/ferroan-services/src/friends/
    /// store.rs` 134 spells that row's `TheirFlags` as `-1`).
    async fn seed_store_friend(pool: &ferroan_db::Pool, principal: Uuid, friend: Uuid) {
        sqlx::query(
            "insert into Friends (PrincipalID, Friend, Flags, Offered) values (?, ?, '1', '0')",
        )
        .bind(principal.to_string())
        .bind(friend.to_string())
        .execute(pool.sqlite().expect("a SQLite pool"))
        .await
        .expect("the row went into the store");
    }

    /// A spawned task the case cannot leave running.
    ///
    /// `Drop` aborts and cannot join, because joining is async, so a failed
    /// assertion unwinding through one of these stops the task **before** the
    /// pool closes and before `ferroan_testkit::TempDir` takes the store with
    /// it — the ordering `tests/friendships.rs` keeps for its own fixture, where
    /// `Serving` is `Service`'s first field for the same reason. That file's type
    /// is not reachable from the region's bin target, so this case carries its
    /// own. The success path calls [`TaskGuard::stop`], which aborts *and* joins.
    struct TaskGuard<T>(Option<tokio::task::JoinHandle<T>>);

    impl<T> TaskGuard<T> {
        /// Aborts the task and joins it, for a path that leaves the task running
        /// and then stops: the session's wait below running out, and the two
        /// listeners at the end of the case.
        async fn stop(&mut self) {
            if let Some(handle) = self.0.take() {
                handle.abort();
                let _ = handle.await;
            }
        }

        /// The handle, borrowed for an await that must **observe** the task
        /// rather than cancel it. The guard keeps holding it, so a wait that runs
        /// out and unwinds through here still aborts what it was watching.
        fn handle(&mut self) -> &mut tokio::task::JoinHandle<T> {
            self.0.as_mut().expect("the task is still held")
        }
    }

    impl<T> Drop for TaskGuard<T> {
        fn drop(&mut self) {
            if let Some(handle) = &self.0 {
                handle.abort();
            }
        }
    }

    /// **Q914's two ends of the pin's friends module, through the region's own
    /// per-agent session.**
    ///
    /// `FriendsModule.OnNewClient` (352-373) ends with `CacheFriends(client)`
    /// (372) and `OnClientClosed` (408-427) spends the refcount that call raised.
    /// Both are calls in [`serve_agent`], and a test that reaches
    /// [`Friendships`](ferroan_region::friends::Friendships) itself cannot see
    /// either one: `crates/ferroan-region/tests/friendships.rs` calls
    /// `cache_friends` and `client_closed` on the module directly, so deleting
    /// the arrival fill or the departure release in the session leaves every one
    /// of them green — and the entry's claim that the fill at arrival is what
    /// keeps the offer's duplicate test at 679-687 able to fire is untested.
    ///
    /// So this case drives the whole path. The login is the captured Robust
    /// `CreateAgent` posted to `SimulationState::router` with the grid's presence
    /// answered by a stub, which is the admission `simulation.rs`'s own tests
    /// drive; the region's ini names a `[FriendsService]`, so `config.friends` is
    /// a real connector; the service behind it is the pin's own SQLite schema on
    /// a loopback port, seeded with two rows for the captured agent before the
    /// login; and the `DispatchCtx` is built the way `dispatch_circuits` builds
    /// it, so the session that runs is the session the region runs.
    ///
    /// What is read is the module's cache at the two moments the pin has. The
    /// first wait is the arrival fill: deleting `serve_agent`'s
    /// `ctx.friendships.cache_friends(expect.agent_id, first, last)` reddens it, because
    /// nothing else enters an agent — `begin` is `CacheFriends`'s own first half
    /// and no door calls it. The absence after the serve ends is the departure
    /// release: deleting `serve_agent`'s
    /// `ctx.friendships.client_closed(agent.expect.agent_id)` reddens it. The last
    /// two steps are the refcount's witness and not the list's, which the entry
    /// above cannot otherwise make: the store gains a third row while the serve is
    /// over and the cache holds nothing, so the departure fetched nothing to put
    /// back, and the next arrival answers `true` and holds all three. `begin`
    /// answers `false` and fetches nothing for an agent the cache still holds, so
    /// `true` there is only available to an entry whose refcount was really spent
    /// and whose list really went with it.
    ///
    /// The viewer never connects, which is the shape this witnesses best: the
    /// circuit's deadline is the pin's zero default (`login_connect_wait`), so the
    /// session parks in its `select` and the two ends are the only two moments the
    /// case can read. Nothing else on the path reaches the grid: `settle` in
    /// `main.rs` computes `failed_login` false for a session that never became
    /// root on a zero wait and so answers `Ok(())` without a call, which is why
    /// the case cannot hang on a neighbour.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_served_agent_is_cached_at_arrival_and_released_at_departure() {
        use std::io::Write as _;

        // --- the friends service: the pin's schema, one loopback port ---
        let dir = ferroan_testkit::TempDir::new("q914-served-friends");
        let store = dir.path().join("FriendsStore.db");
        std::fs::copy(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/db/sqlite/FriendsStore.db"),
            &store,
        )
        .expect("the store fixture copied");
        let connection = format!("Data Source={};Version=3;", store.display());
        let mut service_config = ferroan_config::Config::default();
        service_config.set(
            "FriendsService",
            "LocalServiceModule",
            "OpenSim.Services.FriendsService.dll:FriendsService",
        );
        service_config.set(
            "FriendsService",
            "StorageProvider",
            "OpenSim.Data.SQLite.dll",
        );
        service_config.set("FriendsService", "ConnectionString", &connection);
        service_config.set("FriendsService", "Realm", "Friends");
        let http = ferroan_services::FriendsHttp::open(&service_config)
            .await
            .expect("the friends service opened");
        let pool = ferroan_db::Pool::connect(ferroan_db::Backend::Sqlite, &connection)
            .await
            .expect("the test's own connection to the store");
        let friends_listener =
            tokio::net::TcpListener::bind(std::net::SocketAddr::from(([127, 0, 0, 1], 0)))
                .await
                .expect("a loopback port");
        let service_uri = format!(
            "http://{}",
            friends_listener.local_addr().expect("the bound address")
        );
        let friends_router = http.clone().into_router();
        let mut serving_friends = TaskGuard(Some(tokio::spawn(async move {
            axum::serve(friends_listener, friends_router)
                .await
                .expect("the friends service served")
        })));

        // --- the three friends the served agent holds, and a fourth ---
        let captured: serde_json::Value =
            serde_json::from_str(CREATE_AGENT_REQUEST).expect("the captured login is JSON");
        let served = Uuid::parse_str(captured["agent_id"].as_str().expect("an agent id"))
            .expect("the captured agent id");
        let region = Uuid::parse_str(captured["destination_uuid"].as_str().expect("a region id"))
            .expect("the captured region id");
        // The name the arrival below hands the module, read off the same capture
        // the region reads it from: `serve_agent` passes `agent.first_name` and
        // `agent.last_name` to `cache_friends`, and these are the two cells of
        // the login that become them.
        let served_first = captured["first_name"]
            .as_str()
            .expect("a first name")
            .to_owned();
        let served_last = captured["last_name"]
            .as_str()
            .expect("a last name")
            .to_owned();
        let first = Uuid::from_u128(0x914_0201);
        let second = Uuid::from_u128(0x914_0202);
        let third = Uuid::from_u128(0x914_0203);
        seed_store_friend(&pool, served, first).await;
        seed_store_friend(&pool, served, second).await;

        // --- the region, its admission and the circuit it serves on ---
        let grid = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a loopback port");
        let base = format!("http://{}", grid.local_addr().expect("the bound address"));
        let server = ferroan_config::Config::parse(&format!(
            "[Network]\nbind_ip_address=127.0.0.1\nhttp_listener_port=9000\n[GridService]\nGridServerURI={base}\n[PresenceService]\nPresenceServerURI={base}\n[GridUserService]\nGridUserServerURI={base}\n[Map]\nGenerateMaptiles=false\n[Modules]\nFriendsModule=FriendsModule\n[Friends]\nConnector=OpenSim.Services.Connectors.dll:FriendsServicesConnector\n[FriendsService]\nFriendsServerURI={service_uri}\n"
        ))
        .expect("the server section");
        let regions = ferroan_config::Config::parse(&format!(
            "[Served Region]\nRegionUUID={region}\nLocation=1000,1000\nInternalAddress=127.0.0.1\nInternalPort=9000\nExternalHostName=127.0.0.1\n"
        ))
        .expect("the region section");
        let config = RegionConfig::from_configs(&server, &regions).expect("the region config");
        let circuit = ferroan_client::CircuitServer::bind()
            .await
            .expect("the region's circuit");
        let caps = ferroan_client::CapsRegistry::new(&base).expect("the caps registry");
        let (sender, mut admitted) = mpsc::channel(1);
        let state = SimulationState::new(&config, caps.clone(), sender);
        state.bind_circuit(circuit.clone());
        let hop = ferroan_region::source_hop::HopEnv::from_region(
            &config,
            caps.clone(),
            ferroan_region::source_hop::HopPresence::live(state.clone()),
        );
        let grid_names: Arc<dyn ferroan_client::NameSource> = ferroan_region::names::GridNames::new(
            &config.user_account_server_uri,
            config.scope_id,
            &config.grid_user_server_uri,
            config.grid_home.clone(),
        );
        let owners = ferroan_region::owners::RegionOwners::new(
            &config,
            ferroan_client::RegionNames::start(Arc::clone(&grid_names)),
        );
        let app = state.router().merge(caps.router()).route(
            "/presence",
            axum::routing::post(move || async move { served_presence_reply(served) }),
        );
        let mut serving_grid = TaskGuard(Some(tokio::spawn(async move {
            axum::serve(
                grid,
                app.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .await
            .expect("the grid served")
        })));
        let mut compressed = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        compressed
            .write_all(CREATE_AGENT_REQUEST.as_bytes())
            .expect("the captured login compressed");
        let answer = reqwest::Client::builder()
            .timeout(Duration::from_secs(20))
            .build()
            .expect("a client")
            .post(format!("{base}/agent/{served}/"))
            .header("content-type", "application/json")
            .header("x-content-encoding", "gzip")
            .body(compressed.finish().expect("the gzip stream closed"))
            .send()
            .await
            .expect("the captured login reached the region");
        assert_eq!(
            answer.status().as_u16(),
            200,
            "the region admitted the captured login"
        );
        let accepted = tokio::time::timeout(Duration::from_secs(20), admitted.recv())
            .await
            .expect("the admission answered within twenty seconds")
            .expect("the dispatch queue was open");

        // --- the session's own context, built as `dispatch_circuits` builds it ---
        let cache = Arc::new(std::sync::Mutex::new(
            ferroan_region::friends::FriendsCache::default(),
        ));
        let friendships = Arc::new(ferroan_region::friends::Friendships::new(
            config.friends.clone(),
            Arc::clone(&cache),
            ferroan_region::grid::LaneAccountNames::new(&config.user_account_server_uri),
            config.id,
        ));
        assert!(
            friendships.registered(),
            "the region's own `[Modules]`, `[Friends]` and `[FriendsService]` opened \
             the connector, which is the gate `OnNewClient` is only reached through"
        );
        let staff = ferroan_region::staff::StaffGate::from_config(&config);
        let (stop_sender, stop) = watch::channel(false);
        let ctx = DispatchCtx {
            circuit: circuit.clone(),
            clients: LifecycleClients {
                grid_user: GridUserClient::new(&config.grid_user_server_uri),
                presence: PresenceClient::new(&config.presence_server_uri),
            },
            config,
            terrain: None,
            stop: stop.clone(),
            started: StartGate::new(),
            hop,
            owners,
            staff,
            attachment_walks: Arc::new(ferroan_region::attachment_walk::AttachmentWalks::default()),
            friendships: Arc::clone(&friendships),
        };
        let mut session = TaskGuard(Some(tokio::spawn(serve_agent(ctx, accepted))));

        // --- arrival: the fill `OnNewClient` 372 runs ---
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        let cached = loop {
            let rows = friendships.cached_friends(served);
            if rows.len() == 2 {
                break rows;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "the arrival never filled the friends cache: the session's \
                 `cache_friends` is the only call that enters an agent, and \
                 `begin` is `CacheFriends`'s own first half"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        };
        let mut held: Vec<String> = cached.iter().map(|row| row.friend.clone()).collect();
        held.sort();
        let mut wanted = vec![first.to_string(), second.to_string()];
        wanted.sort();
        assert_eq!(held, wanted, "the cache holds the store's two rows");
        assert!(
            cached.iter().all(|row| row.principal_id == served
                && row.my_flags == 1
                && row.their_flags == -1),
            "every row is the served agent's own, read through the connector and \
             not defaulted: {cached:?}"
        );

        // --- departure: the refcount `OnClientClosed` 418-424 spends ---
        stop_sender.send(true).expect("the region's stop is live");
        let waited = tokio::time::timeout(
            Duration::from_secs(30),
            std::pin::Pin::new(session.handle()),
        )
        .await;
        if waited.is_err() {
            // The wait ran out and the case is about to unwind through the guard,
            // whose `Drop` can abort but cannot join. Abort and join here, so the
            // session is not left holding the context, the cache entry and the
            // circuit behind a store the temp directory is about to take, and let
            // the `expect` below say what happened.
            session.stop().await;
        }
        waited
            .expect("the session ended when the region stopped")
            .expect("the session task did not panic");
        assert!(
            !cache.lock().expect("the cache lock").is_cached(served),
            "the entry is gone: `client_closed` spent the refcount `cache_friends` \
             raised and the last client holding it takes the list with it"
        );
        assert!(
            friendships.cached_friends(served).is_empty(),
            "and the list went with the entry"
        );

        // --- the refcount, and not the list ---
        seed_store_friend(&pool, served, third).await;
        assert!(
            friendships.cached_friends(served).is_empty(),
            "the store changed while the serve was over and the cache stayed empty"
        );
        assert!(
            friendships
                .cache_friends(served, &served_first, &served_last)
                .await,
            "the next arrival fetched again, which `begin` answers `true` for only \
             when the entry is not held"
        );
        assert_eq!(
            friendships.cached_friends(served).len(),
            3,
            "and the list is the store's now, the third row and all"
        );

        // The two listeners first, so the store behind them is not being served
        // while the pool closes and the temp directory is removed — the order
        // `tests/friendships.rs`'s `Service::stop` keeps, and the one the guard
        // above keeps on the paths that never reach here.
        serving_grid.stop().await;
        serving_friends.stop().await;
        pool.close().await;
        http.closer().close().await;
        dir.assert_removed();
    }
}
