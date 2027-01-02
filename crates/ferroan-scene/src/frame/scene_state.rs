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
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs,
//   Source/OpenSim.Region.OptionalModules/World/NPC/BotManager.cs,
//   Source/Phlox.ScriptEngine/PhloxEngine.cs, and 1 more.
// Also cited, under its own notice (MPL-2.0):
//   Source/OpenSim.Region.PhysicsModules.Jolt/JoltScene.cs,
//   Source/Phlox.ScriptEngine/WallclockZone.cs,
//   Source/OpenSim.Region.PhysicsModules.Jolt/JoltCharacter.cs.
// Also cited, under its own notice (Apache-2.0):
//   Source/InWorldz.Phlox/Glue/SyscallShim.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//   Source/OpenSim.Region.CoreModules/Avatar/Attachments/AttachmentsModule.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPartInventory.cs
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//   Source/OpenSim.Region.ClientStack.LindenCaps/BunchOfCaps/BunchOfCaps.cs
//   Source/OpenSim.Region.CoreModules/Framework/EntityTransfer/EntityTransferModule.cs
//   Source/OpenSim.Framework/GridInstantMessage.cs
//   Source/OpenSim.Region.Framework/Scenes/SimStatsReporter.cs
//   Source/OpenSim.Region.Framework/Scenes/EventManager.cs
//   Source/OpenSim.Region.OptionalModules/World/MoneyModule/SampleMoneyModule.cs
//   Source/OpenSim.Region.CoreModules/World/Land/LandManagementModule.cs
//   plus 38 more, each cited with its lines in the comments below.
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The scene's own state: `Scene` and its fields, the queue slots
//! that bound the region's worker doors, the script frame's clock and
//! the bridge the script thread's scene calls ride.
//!
//! Q795b moved these out of `crate::frame` and edited no body, so a
//! feature that edits one of them lands here and not in `frame.rs`,
//! and a merge that changes one of them lands here too. The split
//! command runs only against an unsplit `frame.rs`: once the move
//! has landed, main's `frame.rs` declares this module and the command
//! refuses it, so a later round resolves in the child modules, or
//! restores the `frame.rs` from before the declarations landed and
//! re-runs `split all`. Every item is
//! `pub(super)`, which is the visibility a private item of
//! `crate::frame` had before the move: the frame module and its
//! descendants, and no one else. For a struct that is the field's own
//! scope too, so `Scene`'s fields read from here exactly as they read
//! from `frame.rs`. The measurement behind the split and the rest of
//! the map are in
//! [docs/found/Q795.md](../../../../docs/found/Q795.md).

use super::*;

use std::collections::VecDeque;

use crate::asset_transfer::{TRANSFER_JOBS, TransferJob};
use ferroan_scripting::ListenManager;

/// The three words one `llTakeControls` call arrived with, the Ferroan home of
/// the pin's `MiscAttributes[(int)MiscAttr.Control]` record
/// (`LSLSystemAPI.cs` 3439-3440 at Pin10 `7dbaf74dd6`, written by the call itself
/// and read back by `ReleaseControlsOnUnload` 761-773, `OnScriptInjected`
/// 910-936 and `OnGroupCrossedAvatarReady` 1341-1350).
///
/// The pin keeps the record on the inventory item, so it dies with the item and
/// survives the avatar that held the registration. Ferroan's [`Scene`] keeps it
/// per item beside the presences for the same two reasons — a stop releases the
/// registration and must leave something to take up again (Q799's review FIX
/// 3), and the granter can go and come back in between — and the registration
/// itself stays on the presence, where [`ControlState`] keeps it.
///
/// The entry count is the count of LSL items that took controls and whose group
/// is still in the region and whose own item is still in that group: the pin's
/// is the same count, bounded by the region's stored items, because its record
/// is a word of the script instance's own runtime state and
/// `DeleteSceneObject(group, silent, removeScripts: true)` ends the instance —
/// and with it the record — when the group leaves (`Scene.cs` 2934-2940).
/// Ferroan's map is scene state rather than instance state, so
/// `Scene::retire_control_records` gives it that same end at every door a group
/// leaves by: the derez delete and the take, the border crossing and its
/// `DIE_AT_EDGE` delete, and the attachment's own four, which reach the pin's
/// end through 588's two-argument delete or through an explicit
/// `RemoveScriptInstances(true)` (`AttachmentsModule.cs` 946, 1275) even where
/// Q450 records that Ferroan holds no script instance to remove there.
///
/// It gives it the same end at the five doors that take one item out of a group
/// which **stays** — `osRemoveLinkInventory`, `llRemoveInventory`,
/// `iwRemoveLinkInventory`, the buy worker's contents move and
/// `llRemoteLoadScriptPin`'s exclusive removal — where the pin's end is
/// `RemoveInventoryItem` (`SceneObjectPartInventory.cs` 1472-1514) dropping the
/// instance at 1482 and raising `TriggerRemoveScript` for an LSL row at 1497. A
/// group door could not reach that item: `Scene::leaving_group_items`
/// enumerates the scripts the group still holds, and the one just removed is
/// not among them, so the entry stood until the restart's prune while the live
/// item count stood still — a growth `llRemoteLoadScriptPin` alone could
/// produce without end, repeated loads over one name churning item ids.
///
/// [`Request::PruneSavedScripts`]'s `keep` set stays the restart's own sweep for
/// an item the walk passed over.
///
/// Crate-visible rather than frame-visible because the frame answers this type
/// to its own test accessor: `TerrainFrame::control_record` is how a case reads
/// the map the frame owns instead of inferring a record from what a later
/// request does, and a type named in a crate-visible signature has to be one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ControlTake {
    /// `controls`, the mask the script asked for, as `u32` — the words
    /// [`ControlState::register`] takes and the registration derives from.
    pub(crate) controls: u32,
    /// `accept`: whether the script hears the control events.
    pub(crate) accept: i32,
    /// `pass_on`: whether the avatar's movement passes through.
    pub(crate) pass_on: i32,
}

/// The presences, the attached viewers and the board their blocks read.
pub(super) struct Scene {
    pub(super) presences: HashMap<Uuid, Avatar>,
    pub(super) viewers: HashMap<Uuid, Viewer>,
    /// The stored `_ap_` rows an attached viewer has not arrived with yet
    /// (Q571e). The region posts them between [`Request::Attach`] and the
    /// arrival that builds the presence, because the pin's appearance carries
    /// them from the presence's construction and both readers of them — the
    /// startup wear's already-worn check and the arrival rez — run after that.
    /// [`Request::Arrive`] drains the entry into the model the presence is
    /// built with, and a departure takes the entry with the viewer and the
    /// presence beside it, so this holds one entry per attached agent that has
    /// not arrived and nothing else — the same shape [`Self::viewers`] and
    /// [`Self::presences`] hold, and no bound of its own.
    ///
    /// The `Option` is Q571g's: `None` says no read answered — a login
    /// `getavatar` that failed, or a grid that configures no avatar service for
    /// the URI to fetch (Q899 FIX 1) — which the region posts in place of a list
    /// it could not read, and the drain then seeds the presence's model from the
    /// records its viewer link's look carries and marks the presence's
    /// `attachments_unread`, rather than wearing an empty half over the
    /// resident's stored rows.
    pub(super) pending_attachments:
        HashMap<Uuid, Option<Vec<crate::attachments::StoredAttachment>>>,
    /// The outfit each attached viewer is wearing, as
    /// `ScenePresence.Appearance.Wearables` holds it (Q917): the stored rows
    /// the region posts between its attach and its arrival, folded with every
    /// later `AgentIsNowWearing` the viewer sends. The pin keeps it on the
    /// presence's appearance beside the look; Ferroan's look is a shared
    /// `Arc<AvatarLook>` that `set_appearance` replaces whole and that carries
    /// no wearable rows, so the outfit has its own entry per agent, taken with
    /// the viewer and the presence on a departure exactly as
    /// [`Self::pending_attachments`] is — with one exception, Q917 finding 6: a
    /// departure that left a row write queued or in flight holds its entry until
    /// the save worker settles that job, because the pin stores the row inside
    /// its own close and this frame thread acknowledges the removal at once (D6).
    /// Those are the jobs `region.appearance-saves` bounds at 64.
    ///
    /// It is an [`OutfitWindow`](crate::outfit_window::OutfitWindow) rather than
    /// a `HashMap` of its own because the wearables reply is sent by the
    /// circuit's serve task and that task never sees this `Scene`
    /// (Q917 FIX 1): the window is the one map both threads reach, so the
    /// circuit's reply and this thread's save queue read the same rows. One
    /// entry per attached agent, and each entry the stored rows `avatar.rows`
    /// bounds at 4,096 slots folded with the viewer's own lists, so no bound of
    /// its own — a slot is a `u8` and a layer holds five items, but the stored
    /// width the fold copies through is wider than the packet's reach
    /// (`now_wearing::merge_now_wearing`, Q917 FIX 5).
    pub(super) now_wearing: crate::outfit_window::OutfitWindow,
    pub(super) board: AvatarBoard,
    pub(super) local_ids: Arc<LocalIds>,
    /// The region's one actor counter (Q981's fix round), beside the local id
    /// space and for the same reason: an identity that has to stay distinct for
    /// the life of the region and be reachable from a presence the frame thread
    /// holds. Every body in the region draws from it — `motion::Body::new` for a
    /// presence's first actor and `motion::Body::drop_jump_press` for every one
    /// after — and a seat is stamped with the number of the actor it was built
    /// for, so a presence that replaces another arrives above the number the
    /// seat it inherits already holds. The scene reads it only to hand it to
    /// [`Avatar::new`]; no route here draws from it.
    pub(super) actor_serials: Arc<ActorSerials>,
    pub(super) watch: Arc<ChildWatch>,
    pub(super) parcels: Option<Arc<crate::parcels::ParcelMap>>,
    pub(super) parcel_out: Option<ParcelSender>,
    pub(super) parcel_region: crate::parcels::ParcelRegion,
    /// The `[LandManagement]` ban-line keys the enforcement reads (Q653):
    /// `LandManagementModule`'s `m_showBansLines` (93), `m_allowedForcefulBans`
    /// (92) and `m_BanLineSafeHeight` (111). Q704 (P5.12d) resolves the three
    /// ini keys (143-148), the 147-148 fold and the kept-as-read height
    /// included, and the region installs the result through `set_ban_lines`
    /// before logins; the field initialisers are the defaults until then, and
    /// the enforcement is [`scene_ban_enforcement`](super::scene_ban_enforcement).
    pub(super) ban_lines: scene_ban_enforcement::BanLines,
    /// The sink a given copy's bulk-update element is queued through
    /// (`EventQueueGetModule.SendBulkUpdateInventoryItem`, 466-516). The region
    /// points it at the recipient's own event queue, as it does
    /// [`Self::parcel_out`]. A missing sink logs and drops the element.
    pub(super) give_out: Option<GiveSender>,
    /// The sink a `ScriptRunningReply` element is queued through (Q846). The
    /// region points it at the recipient's own event queue, as it does
    /// [`Self::give_out`], and its presence is the pin's test: `SendScriptRunningReply`
    /// (`LLClientView.cs` 3697–3717 at Pin10) sends the event whenever
    /// `Scene.RequestModuleInterface<IEventQueue>()` answers a module and the UDP
    /// packet only when it answers null, so `None` here is that null and the read
    /// falls back to the packet. Unlike [`Self::give_out`] a missing sink is not
    /// a mis-wired region and logs nothing.
    pub(super) script_out: Option<ScriptSender>,
    /// The question `LLClientView.WantsScriptEngines` asks of the region's caps
    /// module (Q846): `SendScriptRunningReply` (`LLClientView.cs` 3697-3717 at
    /// Pin10) builds the seven-field element only for a viewer whose caps carry
    /// `Caps.CapsFlags.ScriptEngineChoice`, set by listing `SetScriptEngine` in
    /// its seed request (`BunchOfCaps.cs` 322-323, 410), and the five-field one
    /// otherwise. The region installs the probe over `CapsRegistry::seed_flags`
    /// through `TerrainFrame::set_script_engines_wanted`, beside
    /// [`Self::script_out`], and `None` is the pin's `CapsModule` null: no
    /// viewer is told a script's engines.
    pub(super) script_engines_wanted: Option<ScriptEnginesWanted>,
    /// The sink a server-initiated teleport is queued through (Q482c). The
    /// region points it at the agent's circuit seat, as it does
    /// [`Self::parcel_out`]. A missing sink, or a seat that is absent or full,
    /// refuses the call: the pin's `GetScenePresence` leg answers null or a
    /// deleted presence with a silent return (`Scene.cs` 5391-5393,
    /// 5439-5441), and `TeleportHome` answers `false`
    /// (`EntityTransferModule.cs` 1702-1709), so no packet goes out for a
    /// refusal. Ferroan holds no deleted-presence state, so its membership
    /// check is both of the pin's legs (Q615).
    pub(super) server_teleport_out: Option<ServerTeleportSender>,
    /// `RegionInfo.RegionSettings.RegionUUID`, which the pin's
    /// `GridInstantMessage` constructor reads off the scene
    /// (`GridInstantMessage.cs` 96-99). It starts at the nil value and the
    /// region installs it once, through `Request::ImRegion`, from the resolved
    /// settings, and nothing takes it back.
    ///
    /// Its neighbour is not the same shape and this comment does not cover it:
    /// the constructor's other read, `RegionInfo.EstateSettings.ParentEstateID`,
    /// is [`Self::im_parent_estate_id`], which starts at
    /// [`inventory_transfer::DEFAULT_PARENT_ESTATE_ID`] and nothing on the
    /// region side changes. Of the three fields named here only
    /// [`Self::parcel_region`] keeps a capture default until the region
    /// installs it, and `im_region_id` is the one the region installs.
    pub(super) im_region_id: Uuid,
    /// [`inventory_transfer::DEFAULT_PARENT_ESTATE_ID`], which nothing on the
    /// region side changes.
    pub(super) im_parent_estate_id: u32,
    /// `EstateManagementModule.GetRegionFlags`, the word the `SimStats` report
    /// writes at offset 18 (`SimStatsReporter.cs` 260–266, 408;
    /// `LLClientView.cs` 6134–6137). Installed from the loaded region and
    /// estate settings before logins; the parcel element keeps
    /// [`parcel_region`](Self::parcel_region)'s D108 word.
    pub(super) stats_region_flags: u32,
    /// `RegionInfo.ExternalHostName`, the host name `llGetSimulatorHostname`
    /// answers (`LSLSystemAPI.cs` 1882 at Pin10 `7dbaf74dd6`). Installed from
    /// the region's `ExternalHostName` config key before logins; the empty
    /// text until then, as the pin answers a scene whose region info carries
    /// none (Q459).
    pub(super) external_hostname: String,
    /// The region's money module (`SampleMoneyModule`), installed from the
    /// resolved `[Economy]` section before logins. The default is the shipped
    /// region: the module registered with the Nini-default prices.
    pub(super) money: crate::money::MoneyModule,
    /// The `OnValidateLandBuy` handlers the region appended after the money
    /// module's (`EventManager.cs` 1141), which `TriggerValidateLandBuy`
    /// (2339-2359) runs before the buy phase. The land module's own validator is
    /// not in it: it is the core module's handler and
    /// [`crate::parcels::buy::process_parcel_buy`] calls it directly. The
    /// shipped money module's `ValidateLandBuy` (`SampleMoneyModule.cs`
    /// 708-718) is not in it either — [`Self::apply_parcel_buy`] puts it first
    /// behind `AddRegion`'s `if (m_enabled)` guard (132), so a test frame cannot
    /// hold an enabled module with its handlers unsubscribed. Production leaves
    /// this empty; the frame's tests append stand-ins.
    pub(super) land_validate_listeners: Vec<crate::parcels::buy::LandBuyListener>,
    /// The `OnLandBuy` handlers the region appended after the money module's
    /// (`EventManager.cs` 1152), which `TriggerLandBuy` (2317-2337) runs before
    /// every `OnLandBuyTransfer` handler, so a handler that charges has recorded
    /// the payment before the transfer handler reads it
    /// (`LandManagementModule.cs` 1802-1804). The shipped money module's
    /// `processLandBuy` (720-728) runs first, put there by
    /// [`Self::apply_parcel_buy`] behind `AddRegion`'s `if (m_enabled)` guard
    /// (132), so a region that registered the module validates and debits every
    /// buy and the transfer gate (1808) has something to read. A region that
    /// named another module subscribed neither handler: `economyValidated` and
    /// `amountDebited` keep their initial values and no buy transfers, price 0
    /// included. Production leaves this empty; the frame's tests append
    /// stand-ins to both lists.
    pub(super) land_buy_listeners: Vec<crate::parcels::buy::LandBuyListener>,
    /// `DefaultDwellModule.m_Enabled` (`DwellModule.cs` 40, 52-63), as the
    /// region's config resolved the `[Dwell]` section's `DwellModule` key.
    /// False until the region installs it before logins, as the pin's
    /// `Initialise` runs before the first client; while it is false
    /// `OnNewClient` (92-95) subscribes nobody and a `ParcelDwellRequest`
    /// goes unanswered (`LLUDPServer.cs` 1327-1330 runs the pin's
    /// `NeedValidateIDs`, and 11009's `?.Invoke` finds no subscriber).
    pub(super) dwell_module: bool,
    /// `LureModule.m_Enabled` (`LureModule.cs` 46, 48-58), as the region's
    /// config resolved the `[Messaging]` section's `LureModule` key and the
    /// message transfer module's own selection of it (`MessageTransferModule.cs`
    /// 74-77, `HGMessageTransferModule.cs` 65-77). False until the region
    /// installs it before logins, as the pin's `Initialise` runs before the
    /// first client; while it is false `AddRegion` (62-63) subscribes no
    /// client, so `OnNewClient` (110-115) never wires the viewer's
    /// `OnTeleportLureRequest` and a `TeleportLureRequest` (71) moves nobody.
    /// The pin reaches the same field a second way: `RegionLoaded` (74-96)
    /// clears `m_Enabled` and unsubscribes (89-93) when
    /// `RequestModuleInterface<IMessageTransferModule>()` (82) answers null,
    /// which is what neither transfer module registers for once
    /// `[Messaging] MessageTransferModule` names a third module. The region
    /// folds both legs into the one boolean, as `hg_arrival.rs` folds the
    /// transfer gate for the Hypergrid arrival.
    pub(super) lure_module: bool,
    /// `PrimLimitsModule.m_enabled` (`PrimLimitsModule.cs` 49, 56-68), as the
    /// region's config resolved the `permissionmodules` key: on only when the
    /// list names `PrimLimitsModule` and `[Modules]` does not set
    /// `Setup_PrimLimitsModule` to `disabled`. False until the region installs
    /// it before logins, as the pin's `Initialise` runs before the first
    /// client; while it is false `AddRegion` (74-76) returns before it
    /// subscribes `CanRezObject` (80), so the parcel bound
    /// `Scene::parcel_capacity_allows` reads is not read and a ground rez is
    /// held to the region's own object count alone (Q851).
    pub(super) prim_limits_module: bool,
    /// `Scene.RegionInfo.RegionHandle`: the dwell reply's `LandData.FakeID`
    /// packs it with the parcel's last marked cell
    /// (`LandObject.cs` 1271, 1292 through `Util.BuildFakeParcelID`), and
    /// `TriggerSoundLimited` writes it into a triggered sound's packet
    /// (`SoundModule.cs` 451, Q610). Zero until the region installs it
    /// before logins, as the pin has no region info before the scene loads
    /// its land. Every install path carries the same `RegionConfig::handle` —
    /// `set_region_handle` for the dwell reply, the startup install beside
    /// the region location (Q701b) and `set_sound` for the sound line — so
    /// the install is idempotent.
    ///
    /// `Scene.RegionInfo.RegionHandle` (`RegionInfo.cs` 427-430): the world
    /// metres packed by `Util.UIntsToLong(WorldLocX, WorldLocY)`, the value
    /// the region installs from its config at startup — the same word
    /// `RegionConfig::handle` packs and the handshake advertises. A fresh
    /// frame reports 0. The `ParcelInfoRequest` handler compares the parsed
    /// handle against it (`LandManagementModule.cs` 2316) and derives the
    /// reply's `GlobalX/Y` from its world metres (Q701b).
    pub(super) region_handle: u64,
    /// The world map module's registration on this scene
    /// (`WorldMapModule.AddRegion`, WorldMapModule.cs 156-181), which the
    /// `refreshmapvisibility` case's `RequestModuleInterface<IWorldMapModule>()`
    /// stands in for (Q740). Installed from the resolved `[Map]`/`[Startup]`
    /// `WorldMapModule` key before logins; the default is the shipped region:
    /// the key commented out at `RegionServerDefaults.ini` 503, so it resolves
    /// to its `"WorldMap"` default and the module registers.
    pub(super) world_map: crate::map_refresh::WorldMapModule,
    /// The region's environment module, installed before logins (Q803): the
    /// same [`Arc`](crate::environment_door::SharedEnvironment) the region's
    /// `SimulationState::environment` holds, so the frame reads the module the
    /// cap handlers, the stores and the light-share push write and there is one
    /// `m_DefaultEnv` per region and not one per half of it. `None` before the
    /// region installs it, and a getter read answers `None` — the pin's
    /// pre-`RegionLoaded` state, which its `GetRegionEnvironment`
    /// (`EnvironmentModule.cs` 1007-1010) reaches as a throw on `m_scene`.
    ///
    /// The guard is tokio's because the region awaits its row write under it;
    /// the frame thread reads with `blocking_lock`, which a plain thread may do
    /// (D6, and `TerrainFrame::thread` is a `std::thread::JoinHandle`). No
    /// region-side completion holds the guard across an await that waits on
    /// this thread: `light_share_push`'s three all scope it to their store and
    /// drop it before they post the refresh.
    pub(super) environment: Option<crate::environment_door::SharedEnvironment>,
    /// The region's viewer-time wiring, installed before logins (Q569e): the
    /// two closures the per-tick delivery reads and the scene crate cannot
    /// build, as [`RefreshSpec`](crate::light_share::RefreshSpec)'s two fields
    /// are for Q569d's walk — the caps registration behind `GetViewerCaps`
    /// (`EnvironmentModule.cs` 924, 957) and the viewer's own event queue
    /// behind `WindlightRefreshEvent` (928). `None` before the region installs
    /// it, and both the delivery and the parcel-entry handler answer it as no
    /// wiring: the pin's two subscribers do not exist before `RegionLoaded`
    /// (208-209) attaches them.
    pub(super) viewer_delivery: Option<crate::viewer_time::ViewerDelivery>,
    /// The pin's `m_lastMapRegenTime` static (LLClientView.cs 11015): the
    /// two-minute map regeneration cooldown every client's
    /// `refreshmapvisibility` shares (Q740). The region is one process with
    /// one frame, so this is that shared instance — the pin's static is
    /// shared by every client and region in the process (11016), and every
    /// circuit's command reaches this copy in turn on the frame thread.
    pub(super) map_regen: crate::map_refresh::MapRegenCooldown,
    /// How many regenerations the `refreshmapvisibility` case has run
    /// (Q740): the readout of the seam [`Self::regenerate_maptile`] is. The
    /// pin's regeneration draws and stores the tile (Scene.cs 6427-6431,
    /// WorldMapModule.cs 1526 onward); the tile bytes are part 2, P5.58
    /// (Q674), and this count stands in for them until that row fills the
    /// seam. It grows by one per completed regeneration, at most once per
    /// cooldown per process, and nothing refuses on it.
    pub(super) maptile_regenerations: u64,
    /// `Scene.RegionInfo` with its `RegionSettings` and `EstateSettings`
    /// (Q616a), which the `RegionInfo` packet reads. Installed before logins
    /// and replaced when a write lands.
    pub(super) region_info: crate::region_info::RegionInfoModel,
    /// The estate row the region loaded at startup (Q723), which every admitted
    /// estate write overlays the live model onto through
    /// [`estate_row_for_write`](crate::estate_write::estate_row_for_write). It
    /// is not a second copy of the model: each column has exactly one source,
    /// the twenty-five the model carries coming from it and the three it has no
    /// field for — `UseGlobalTime`, `FixedSun`, `SunPosition` — plus the three
    /// experience lists and `regions` coming from here. `None` before the region
    /// installs it and for a region whose store gave no row, and then no write
    /// is admitted at all.
    pub(super) estate_base: Option<crate::estate_store::StoredEstate>,
    /// The terrain half of `Scene.RegionInfo.RegionSettings` (Q621):
    /// `TerrainTexture1` to `_4`, `TerrainPBR1` to `_4` and the eight
    /// elevations. The `RegionInfo` packet does not read them and
    /// [`crate::region_info::RegionInfoSettings`] does not carry them; the
    /// resent handshake does. Installed from the loaded row before logins and
    /// moved by the two viewer terrain writes.
    pub(super) terrain: crate::terrain_handshake::TerrainSettings,
    /// `LLClientView.SendRegionHandshake`'s packet builder (Q621), installed
    /// by the region, which owns the `HandshakeConfig` and the caps registry.
    /// `None` before the region installs it, and then
    /// [`Self::send_region_handshake_to_all`] sends nothing: the pin's
    /// `sendRegionHandshakeToAll` (205-208) always has the estate module
    /// beside it, so a region that fans out without one has a wiring bug.
    pub(super) handshake_builder: Option<crate::terrain_handshake::HandshakeBuilder>,
    /// The region's Xfer download machine (`XferModule.cs` 39, Q735): the
    /// files producers registered for viewer download and the transfers their
    /// requests started. One instance per region, as `INonSharedRegionModule`
    /// makes it, on the frame thread: the viewer's `RequestXfer`,
    /// `ConfirmXferPacket` and `AbortXfer` arrive as inbound posts, and the
    /// frame tick drives the resend and expiry sweep where the pin subscribes
    /// `OnRegionHeartbeatEnd` (79). It starts uninitialised, as the pin's two
    /// clock fields start at 0, until [`TerrainFrame::xfer_initialise`] runs.
    pub(super) xfer: crate::xfer::XferModule,
    /// The task-inventory file cache (Q856, P5.103): the five fields
    /// `SceneObjectPartInventory` keeps per prim — `m_inventoryFileData`,
    /// `m_inventoryFileName`, `m_inventoryFileNameBytes`,
    /// `m_inventoryFileNameSerial` and `m_inventoryPrivileged` (44-48 and 62) — as
    /// one entry per part that has built a file, keyed by the part's UUID. The
    /// frame thread owns it, like `xfer` itself, so a second request for an
    /// unchanged prim answers from it the way 1572-1578 does. The serial the
    /// cache shadows is `ObjectPart::inventory_serial`, which the load and the
    /// edits already keep.
    ///
    /// An entry leaves with its part. The pin's five fields live on the
    /// `SceneObjectPart`, so they die at the delete and the map is never larger
    /// than the parts the region holds; Ferroan's is keyed by UUID and outlives
    /// the part on every path that removes a group without retiring it, so
    /// `Scene::retire_task_inventory_files` runs at all eight — the derez and the
    /// delete without the trash, the four attachment departures and the two
    /// crossings.
    pub(super) task_inventory_files:
        HashMap<Uuid, crate::frame::scene_task_inventory_file::InventoryFileCache>,
    /// The bytes [`Self::task_inventory_files`] holds across every part: the
    /// running total `Scene::task_inventory_fits` charges a built file against
    /// before the file is registered or the entry replaced. Kept beside the map
    /// and not summed from it because the bound asks for the sum on every request
    /// and the map runs to the region's part count. `task-inventory.files-bytes`.
    pub(super) task_inventory_bytes: u64,
    /// The `ParcelInfoRequest` reply cache (`LandManagementModule.cs` 99,
    /// Q701b). The frame thread owns it: no lock and no timer thread, the
    /// purge riding the frame tick the way `appearance_due` stands in for
    /// the C# timer.
    pub(super) parcel_info: crate::parcels::info::ParcelInfoCache,
    /// The config-resolved environment strings `llGetEnv` answers
    /// (Q460), read once at open because the region ini does not change
    /// after it: the `[Chat]` distances and the `[GridInfoService]` and
    /// grid-name texts. A `[Chat]` distance the pin's `GetInt` cannot
    /// convert refused the open, as the pin's `PhloxEngine.Initialise`
    /// throw refuses region startup.
    pub(super) sim_env: crate::simulator_data::SimulatorEnv,
    /// The region's geometry and identity for the two environment functions
    /// (Q460): the world location, the sizes, the external host, the scope
    /// and the version texts. The region installs it through
    /// [`TerrainFrame::set_simulator_geo`] before its scripts start; the
    /// default is the fresh-`RegionInfo` state.
    pub(super) sim_geo: crate::simulator_data::SimulatorGeo,
    /// The region's neighbour grid for `llRequestSimulatorData` (Q460),
    /// installed through [`TerrainFrame::set_simulator_grid`]. `None` is
    /// the pin's null `World.GridService`: the neighbour lookup answers the
    /// body's default reply.
    pub(super) sim_grid: Option<Arc<dyn crate::simulator_data::SimulatorGrid>>,
    /// The run loop's frame counter, mirrored for the `llGetEnv` handler
    /// (Q460): `World.Frame` (Scene.cs 1755), which the loop increments
    /// once per tick. The handler reads the mirror; the loop keeps its own
    /// counter for `Request::Frames`.
    pub(super) frame_count: u64,
    /// `Scene.m_unixStartTime` (Scene.cs 1657): the Unix seconds the region
    /// started, read at the top of the run loop. `region_start_time` answers
    /// it and `region_up_time` the difference from now (Q460).
    pub(super) unix_start: i64,
    /// The region's frame health (Q805): the same [`Arc`] the frame's handle
    /// holds, so the run loop writes `Scene.m_lastFrameTick` and
    /// `m_firstHeartbeat` (`Scene.cs` 1964, 1971–1972) and the root arrival
    /// writes `m_LastLogin` (3476) on state a query outside the frame thread
    /// reads. The two packet stamps are written by the circuit's counting
    /// socket, not from here.
    pub(super) health: Arc<crate::frame_health::FrameHealth>,
    /// The live god flags the region reads for the god-mark pre-check and the
    /// group profile override (Q858 FIX 3 and FIX 4). The frame thread writes
    /// this at attach, toggle and departure.
    pub(super) live_god_flags: crate::frame::LiveGodFlags,
    /// `Scene.m_scripts_enabled` (`Scene.cs` 173), the live scripts-enabled
    /// value (Q741). The constructor writes it from `!DisableScripts`
    /// (`Scene.cs` 960), which is what installing the model does here, and
    /// the estate debug request writes it again from its own parameter
    /// (`EstateManagementModule.cs` 1644) before the commands module's
    /// `scripting` key reaches the same setter (`SceneCommandsModule.cs`
    /// 188-193). It is the value, not the suspension: Ferroan has no script
    /// suspension yet, so nothing pauses or resumes when it moves, and the
    /// pin's other reader — the commands module's `debug scene get` dump
    /// (`SceneCommandsModule.cs` 135) — is not ported.
    pub(super) scripts_enabled: bool,
    /// The region's OSSL gate (Q418, D167), the one built from the region ini
    /// at the start and given to the script thread for its pure `os*` bodies.
    /// The frame's scene-call handler reads this same gate for the gated
    /// `os*` calls it answers (Q546), because the pin runs `OsslCheck` inside
    /// the engine before the body reaches `World` and a scene binding's body
    /// is the handler. The gate is immutable, so the two holders are one
    /// object.
    pub(super) ossl: Arc<OsslGate>,
    /// The region's source of URL bridges (Q844a), installed by
    /// [`TerrainFrame::set_url_source`] before the script walk starts an item,
    /// the window Q445's service source uses for the same reason. The frame
    /// boxes one bridge per session here, at the start, over the three ids the
    /// pin's `RequestURL` reads off the script's host (`UrlModule.cs` 243-248),
    /// and hands it to the script thread as that start's URL slot. `None` is a
    /// region that installed no source, which is what startup leaves it at when
    /// `UrlModule::new` refuses the configured host, shard or total against its
    /// bounds. A module the `[Network]` gate left off still installs, and
    /// answers the pin's denial with the module's own error text through its
    /// bridge; every start of a `None` region passes no bridge, which is the
    /// pin's missing-URL-module case.
    pub(super) url_source: Option<Arc<dyn ferroan_scripting::UrlHostSource>>,
    /// The region's grid identity (Q544): the four values
    /// `osGetGridName`, `osGetGridNick`, `osGetGridHomeURI` and
    /// `osGetGridGatekeeperURI` read. The pin's counterpart is
    /// `Scene.SceneGridInfo` (`Scene.cs` 852, 948), built once from the
    /// region's config and its server URI; the frame resolves the config side
    /// at open with an empty server URI and the region's own resolution
    /// replaces it through [`Request::SetGridInfo`] before logins.
    pub(super) grid: crate::grid_info::GridInfo,
    /// The `[GridInfoService]` section's keys, snapshotted at open (Q544):
    /// what `osGetGridLoginURI` (`login`) and `osGetGridCustom` (any key)
    /// read. The pin reads `m_ScriptEngine.ConfigSource` at the call
    /// (`LSLSystemAPI.cs` 11766-11770, 11780-11785 at Pin10); the section
    /// has no runtime change path, so the open-time snapshot is the same
    /// reading. The section's size is bounded by the config parser's
    /// per-section key cap, as every section is.
    pub(super) grid_service: HashMap<String, String>,
    /// The region's NPC module (`NPCModule`), installed from the resolved
    /// `[NPC]` section before logins (Q627). The default is the shipped
    /// region: the section exists with every key commented, so the module is
    /// enabled with the Nini-default flags and the cap at its field initial.
    pub(super) npc: crate::npc::NpcModule,
    /// The module's in-memory NPC records (`NPCModule.m_avatars`,
    /// `NPCModule.cs` 45, 236), by agent id (Q628). The seat each record
    /// describes — the look and the local id — rides the presence's
    /// [`Avatar::npc`], as `ScenePresence.Appearance` and
    /// `ScenePresence.LocalId` do beside the pin's dictionary. Nothing here
    /// is persisted: the pin's `CreateNPC`, `DeleteNPC`, `CloseAgent` and
    /// `RemoveClient` contain no persistence call.
    pub(super) npcs: HashMap<Uuid, crate::npc::NpcRecord>,
    /// The attachments door the NPC paths reach through
    /// ([`crate::npc::NpcAttachments`]). `None` until the attachments rows
    /// (P2.13a–g, Q571) install one: the create and the appearance change
    /// then run the pin's null-module case (`NPCModule.cs` 132–133,
    /// 142–143; `ScenePresence.cs` 2531–2546).
    pub(super) npc_attachments: Option<Arc<dyn crate::npc::NpcAttachments>>,
    /// The region's attachments module (`AttachmentsModule`), installed from
    /// the resolved `[Attachments]` section and the gate's input before logins
    /// (Q571b). The default is the region with no module: `Initialise` has
    /// not run, so nothing is enabled or registered and the script rows'
    /// null-module cases hold.
    pub(super) attachments: crate::attachments::AttachmentsModule,
    /// `Scene.m_extraSettings` (Scene.cs 359, 896): the region's extra
    /// settings, by name (Q571b). The pin loads the dictionary from
    /// `simDataService.GetExtra` at construction and persists each store
    /// through `SaveExtra` (6789); Ferroan's store is in-memory and starts
    /// empty, and the region-extra write and the change trigger — which has
    /// no subscribers at this pin — are deferred (docs/found/Q571b.md). The
    /// one writer at this part is `set auto_grant_attach_perms`; the pin's
    /// one reader is `LSL_Api.cs` 4780, a phase 4 row.
    pub(super) extra_settings: HashMap<String, String>,
    /// The region's bot session (`BotManager.m_bots` and the two outfit maps,
    /// `BotManager.cs` 144–151), by bot id (Q631). A bot is an NPC plus this
    /// record: the seat each record describes rides the presence's
    /// [`Avatar::npc`] as an NPC's does (Q628), and the scene the pin's record
    /// carries (`BotData.BotScene`) is this frame, one region per frame. Nothing
    /// here is persisted — the pin's `CreateBotIn` and `RemoveBot` contain no
    /// persistence call, and the remove's one persistence statement
    /// (`m_persistence?.OnBotRemoved`, 573) reaches a manager P5.45a builds.
    pub(super) bots: crate::bot::BotSession,
    /// `BotManager.m_navPollTimer`'s next fire (161–162, 190–193, Q634): the
    /// pin's 500 ms `System.Timers.Timer` on a thread-pool thread, which the
    /// frame's tick stands in for as it does for every other driver (D6), each
    /// pass firing at the first tick past its deadline. Seeded half a second
    /// past the scene's own start, as the timer is seeded when `Initialise`
    /// starts it.
    pub(super) nav_poll_next: Instant,
    /// `RegionInfo.DefaultLandingPoint` (`RegionInfo.cs` 117), the landing
    /// point `CompleteMovement` substitutes for the (128, 128, 22.5) sentinel
    /// (`ScenePresence.cs` 2371–2373) — on an NPC create's position too, as
    /// the check carries no `IsNPC` gate. The seed is the pin's field initial;
    /// at the pin the value is per-region — `RegionInfo`'s config constructor
    /// reads a `DefaultLanding` key with the parse default `<128, 128, 30>`
    /// and sanity-clamps it (`RegionInfo.cs` 637–648, 711–758) — while the
    /// shipped ini carries no such key, so the stock region lands on the seed.
    /// Ferroan has no writer: the region's local-teleport construction
    /// hardcodes the same initial (`crates/ferroan-region/src/main.rs`), and
    /// the row that owns region configuration installs a configured value
    /// here for both paths (docs/found/Q628.md).
    pub(super) default_landing: [f32; 3],
    /// Groups admitted at startup. The prim tally reads this set and the rezzed prims.
    pub(super) groups: Arc<Vec<ObjectGroup>>,
    /// `LandObject.m_lastSeqId` for each local id, shared by every client.
    pub(super) parcel_seq: HashMap<i32, i32>,
    /// `LandObject.m_listTransactions` (LandObject.cs 64) for each local id:
    /// the transaction ids a stored update recorded at 1128-1130, so the next
    /// packet on that flags word appends instead of clearing the parcel's access
    /// and ban lists (Q651). An update the cap refuses records nothing, because
    /// the pin's `Add` runs on the one path that then assigns
    /// `ParcelAccessList` (1155-1171). The pin holds one cache per land object;
    /// the frame holds one per local id, which outlives a parcel replace the
    /// same way the pin's land object does.
    pub(super) access_transactions: HashMap<i32, crate::parcels::access::ListTransactions>,
    pub(super) objects: Arc<StoredScene>,
    /// The region's local dynamic-texture assets (Q604), the frame side of
    /// the `Arc` the handle gives the region's `GetTexture` binding. The
    /// pin's `iac.Cache` (DynamicTextureModule.cs 534) fills it.
    pub(super) dynamic_assets: Arc<crate::dynamic_texture::DynamicTextureAssets>,
    /// The in-flight dynamic-texture updaters (Q604): the pin's `Updaters`
    /// dictionary (70), bounded by
    /// [`crate::dynamic_texture::MAX_DYNAMIC_UPDATERS`] with the oldest
    /// registration evicted.
    pub(super) dynamic_updaters: HashMap<Uuid, DynamicUpdaterEntry>,
    /// The registration order of [`Self::dynamic_updaters`], the eviction
    /// key when the map is full.
    pub(super) dynamic_seq: u64,
    /// `Scene.m_useFlySlow`, `[Startup] enableflyslow`.
    pub(super) fly_slow: bool,
    /// `PhloxEngine.AllowGodFunctions` (`PhloxEngine.cs` 164-165, read at
    /// 294-298 from `[InWorldz.Phlox]` then `[YEngine]`), the god-function
    /// switch `llSetObjectPermMask` gates on (D222). False until the region
    /// installs it, as the engine's own default is false and the shipped ini
    /// carries neither key uncommented.
    pub(super) allow_god_functions: bool,
    /// `ScenePresence.LegacySitOffsets` (182), read from the scene at 1205: the
    /// legacy sit pose lifts the seat by a fixed 0.05, the other by the avatar's
    /// height. The pin reads `[Startup] LegacySitOffsets` into its scene field
    /// (`Scene.cs` 985) over a true default (236), and the region installs the
    /// configured value here before logins (`set_legacy_sit_offsets`), the
    /// shape the `fly_slow` flag rides; `seat_avatar` reads it at the seat.
    pub(super) legacy_sit_offsets: bool,
    /// Each part UUID whose sit target an avatar claimed
    /// (`SceneObjectPart.SitTargetAvatar`, set by `AddSittingAvatar`
    /// 5867-5868), mapped to the claiming agent, so
    /// `FindNextAvailableSitTarget` skips a full target. Cleared on a stand.
    /// Both sit pipelines record and release through this one map (Q629):
    /// the viewer's `seat_avatar`, and the NPC door's `AddSittingAvatar`
    /// (5863–5875) when the target is set and free and its
    /// `RemoveSittingAvatar` (5892–5901), read by the availability tests
    /// at 3445, 3463, 3503 and 3819.
    ///
    /// The pin stores it on the part. Ferroan's admitted parts are one `Arc`
    /// shared with the simulation service, so a write there would copy every
    /// group in the region per sit, as [docs/found/Q608.md] records for the
    /// media read; the scene holds the map instead and the part stays read-only.
    /// A claim whose owner is no longer a presence reads free (D203), the
    /// read-side guard the removal paths that do not evict rely on.
    ///
    /// [docs/found/Q608.md]: ../../../../docs/found/Q608.md
    pub(super) sit_claims: HashMap<Uuid, Uuid>,
    /// `Scene.m_useTrashOnDelete`, `[Startup] UseTrashOnDelete`, true by
    /// default (`Scene.cs` 272). A `Delete` joins the deleter queue with
    /// trash on, or when a god deletes another owner's object
    /// (`Scene.Inventory.cs` 2962); with the key off and neither holding,
    /// `DeleteSceneObject(g, false)` removes the group at once.
    pub(super) use_trash_on_delete: bool,
    /// `[InterestManagement]`. Off unless the ini turns culling on.
    pub(super) interest: CullSettings,
    /// `RegionInfo.RegionSettings.WaterHeight`. Twenty until a stored row is installed.
    pub(super) water_height: f32,
    /// `RegionInfo.RegionSettings.TelehubObject` (Q658b), which the set-home
    /// chain's group arm resolves to a group before it tests whether that group
    /// stands on the parcel (`LandManagementModule.cs` 2659-2660, 2673). Nil
    /// until a stored row is installed, so a region with no telehub answers no
    /// group allow, as the pin's `IsNotZero` guard does.
    pub(super) telehub_object: Uuid,
    /// `RegionInfo.RegionSettings.l_SpawnPoints` (Q743), the connected
    /// telehub's spawn points, in the order the store returned them and the
    /// order `spawnpoint remove` addresses. Each is a yaw, a pitch and a
    /// distance relative to the telehub object, not a region coordinate
    /// (`RegionSettings.cs` 32–55, 486–517), and `SendTelehubInfo` (2424–2427)
    /// turns each into a world direction with `GetLocation(Vector3.Zero,
    /// Quaternion.Identity)` before the packet carries it.
    ///
    /// Empty while [`Self::telehub_object`] is nil, which is the pin's state
    /// after `Disconnect` (TelehubManager.cs 57–65) and before any `Connect`
    /// (48–54): `Connect` clears the list first and then sets the object, so
    /// the two fields are never half-applied by a command that ran. The region
    /// installs the stored row's list once at startup, beside the object.
    ///
    /// The pin's `AddSpawnPoint` (495–498) has no cap; Ferroan bounds this list
    /// at [`crate::settings::MAX_SPAWN_POINTS`] and reports
    /// `region.spawn-points`, the id the store load and the settings writer
    /// already bound, and refuses the add past it (docs/limits/
    /// region.spawn-points.md).
    pub(super) spawn_points: Vec<crate::settings::SpawnPoint>,
    /// `RegionInfo.RegionSettings.AllowLandResell`, which
    /// `LandObject.CanResell` (737-742) reads on every sale edit. True until
    /// a stored row is installed: the pin's field initializer is true
    /// (`RegionSettings.cs` 162).
    pub(super) allow_land_resell: bool,
    /// `RegionInfo.RegionSettings.AllowLandJoinDivide`, which
    /// `JoinDivideAllowed` (LandManagementModule.cs 1331-1336) reads before
    /// `Subdivide` (1230) and `Join` (1348) do anything else. True until a
    /// stored row is installed: the pin's field initializer is true
    /// (`RegionSettings.cs` 169).
    pub(super) allow_land_join_divide: bool,
    /// The permissions module's mode the parcel edit gate reads (Q647), which
    /// the region installs from `StaffPermissions`: enforcement keeps the
    /// folded rules, bypass and no module answer through the edit's mode arms
    /// (`PermissionsModule.cs` 1407-1408, 641-643; the handler-less
    /// `Scene.Permissions.cs` 911-923, 942-953). Enforcement is the default,
    /// as the module's own initializer is.
    pub(super) permission_mode: PermissionMode,
    /// The group-service copies the object-permission facts' service slot
    /// reads, one per agent the region has pushed for (Q876). The pin asks the
    /// group service at the moment of the check
    /// (`PermissionsModule.GroupMemberPowers` 546–560 at Pin10 `7dbaf74dd6`,
    /// `GroupsModule.GetMembershipData` at 552) and this frame does no I/O
    /// (D39), so the region pushes the answer through
    /// `Inbound::DeleteRights` and `GROUP_POWERS_MAX_AGE` in
    /// `scene_permission_facts` bounds how long one push stands in for a
    /// check-time read. An entry dies
    /// with its viewer, as the sit claims do (D203).
    /// [D-Q876](../../../../docs/decisions/D-Q876-group-powers-copy-age.md)
    /// carries the age, the refresh triggers and the two gaps.
    pub(super) group_powers: HashMap<Uuid, crate::frame::scene_permission_facts::GroupPowersCopy>,
    /// How many group-service copies this scene has written, one more than the
    /// highest generation any of them carries (Q876).
    ///
    /// The stand-in for the pin's cache-key hold: `m_ActiveRequests`
    /// (`RemoteConnectorCacheWrapper.cs` 52) keeps one fetch per key in flight,
    /// so an older answer can never `Put` over a newer one, while Ferroan's
    /// frame posts the ask and the region's (386) handler fetches on its own and
    /// the two post independently. Every write stamps the copy with the next
    /// generation and a revalidation job carries the copy's, so an answer lands
    /// only on the copy that asked for it.
    ///
    /// Scene-wide and **never reset**, which is what makes the tie hold across a
    /// relog: a departure drops the copy (`frame.rs`'s `Remove` arm) and the
    /// re-attach stamps a generation above every one already issued, so a fetch
    /// that was in flight when the viewer left cannot land on the new copy. A
    /// per-copy counter would restart at one and match. `0` is reserved for "no
    /// copy", so the counter starts at zero and the first copy carries one.
    ///
    /// A plain `u64` incremented on the frame thread and never read from another
    /// one, so it needs no atomics. Its bound is the number of writes this scene
    /// makes over its life — one per push and per landing refresh, against a
    /// region that lives for weeks — and 2^64 of them is unreachable; the
    /// overflow profiles are the witness that a wrap would not be silent, since
    /// debug and `-C overflow-checks=on` both panic rather than letting a stale
    /// generation match a fresh copy.
    pub(super) group_powers_generation: u64,
    /// A water height a `WaterHeight` request stored that the worker has not
    /// taken yet. The hand-off pushes it, as `SetWaterLevel`
    /// (`JoltScene.cs` 3691-3695) pushes the backend.
    pub(super) water_pending: Option<f32>,
    /// Inertia overrides a `SetInertiaData` post stored that the worker has
    /// not taken yet, as `(root, data)` pairs. The hand-off pushes them to
    /// `Physics::set_inertia_data`, where the Jolt module's empty virtual
    /// writes nothing. Q530's `osSetInertia*` and `osClearInertia` handlers
    /// feed this queue from the frame's own request loop, as the Q573 posts
    /// do.
    pub(super) inertia_pending: Vec<(u32, ferroan_physics::InertiaData)>,
    /// The `llModifyLand` brushes waiting for the loop's map (Q458), as
    /// `(owner, input)` pairs in post order: the handler posts and the
    /// loop's `drain_script_brushes` takes, right after the answer that
    /// posted it (`frame/run.rs`). The `Scene`'s own field and not a
    /// thread-local: the answer and the drain belong to one scene by
    /// construction, no brush can reach another scene's drain, and the
    /// queue dies with the scene when the loop leaves. The cap is
    /// `script.modify-land-brushes`.
    pub(super) pending_script_brushes: Vec<(Uuid, crate::terrain_brush::BrushInput)>,
    /// Tests only: every `(root, data)` pair [`submit_inertia`] has forwarded
    /// to the worker, in hand-off order. The worker accepts each value and
    /// writes nothing, so this record is the only observation that the
    /// hand-off ran.
    #[cfg(test)]
    pub(super) inertia_forwarded: Vec<(u32, ferroan_physics::InertiaData)>,
    /// Tests only: every `(root, on)` pair the `osSetPrimFloatOnWater` handler
    /// (Q533) has forwarded to the worker's
    /// [`ferroan_physics::Physics::set_scene_prim_float_on_water`], in call
    /// order, `on` carrying the pin's `floatYN == 1` conversion. The seam
    /// stores the flag nowhere (P3.88, Q575), so like [`submit_inertia`]'s
    /// record this is the only observation that the handler ran the forward —
    /// the pin's own backend command, the actor's set-only no-op setter
    /// (`PhysicsActor.cs` 541), leaves nothing to read.
    #[cfg(test)]
    pub(super) float_on_water_forwarded: Vec<(u32, bool)>,
    /// Tests only: every `(root, call)` pair the Q472 vehicle handlers
    /// forwarded to the worker through [`Scene::forward_vehicle`], in call
    /// order, refusals included. The worker's controller keeps the record the
    /// pin's `PhysActor` keeps and nothing in a scene reads it back, so like
    /// [`submit_inertia`]'s and [`Scene::float_on_water_forwarded`]'s records
    /// this is the only observation that the forward ran.
    #[cfg(test)]
    pub(super) vehicle_forwarded: Vec<(u32, VehicleForward)>,
    /// Tests only: every `(root, write)` pair the `llMoveToTarget` and
    /// `llStopMoveToTarget` handlers (Q466a) forwarded to the worker's move
    /// seam, in call order. The worker's seam keeps the stored request until
    /// the region's drive reads it, and nothing in a scene reads it back, so
    /// like [`Scene::float_on_water_forwarded`]'s record this is the
    /// observation that the handler ran the forward the pin's body runs.
    #[cfg(test)]
    pub(super) move_forwarded: Vec<(u32, MoveWrite)>,
    /// Tests only: every `(root, write)` pair the `llSetHoverHeight`,
    /// `llGroundRepel` and `llStopHover` handlers (Q466a) forwarded to the
    /// worker's hover seam, in call order — the same standing as
    /// [`Scene::move_forwarded`]'s, for the hover writes.
    #[cfg(test)]
    pub(super) hover_forwarded: Vec<(u32, HoverWrite)>,
    /// Tests only: every `(root, value)` pair the `llSetBuoyancy` handler
    /// (Q466a) forwarded to the worker's buoyancy seam, in call order — the
    /// same standing as [`Scene::move_forwarded`]'s, for the actor writes.
    #[cfg(test)]
    pub(super) buoyancy_forwarded: Vec<(u32, f32)>,
    /// Tests only: every push the Q468 `llPushObject` handler
    /// (`scene_push.rs`) forwarded to the worker through
    /// [`Scene::send_push`], in call order, ones the worker refused to take
    /// included, as [`Scene::vehicle_forwarded`]'s are. The pin's own rule
    /// refusals forward nothing, and the replays prove those by the absence
    /// of a record. The worker's controller keeps the push and the step
    /// consumes it, and nothing in a scene reads either back, so like
    /// [`submit_inertia`]'s and [`Scene::forward_vehicle`]'s records this is
    /// the only observation that the forward ran — the pin's own recorder
    /// (`PushObjectTests.cs`'s `Recorder` actor) keeps what the handler's
    /// counterpart would hand it, and the replay compares the two.
    #[cfg(test)]
    pub(super) push_forwarded: Vec<super::scene_push::PushForward>,
    /// `RegionInfo.RegionSettings.AllowDamage`. False until the region installs
    /// the stored row, as `RegionSettings.cs` 148–152 defaults it.
    pub(super) allow_damage: bool,
    /// The installed damage delivery, or `None` for the pin's null-handler case.
    pub(super) damage_listener: Option<Arc<dyn DamageListener>>,
    /// The remote-data door the five remote-data scene-call handlers and the
    /// frame's pump reach the region's XML-RPC module through (Q443). `None`
    /// is the pin's null-module case — `RequestModuleInterface<IXMLRPC>`
    /// answers null and every body runs its absent-module path
    /// (`LSLSystemAPI.cs` 15489-15490, 15515-15517, 15540-15542,
    /// 15555-15557 at Pin10). Nothing installs one until the transport row
    /// mounts the module and its listener (`docs/found/Q568.md`).
    pub(super) remote_data: Option<Arc<dyn RemoteDataDoor>>,
    /// The region's listens (P4.F3.3, Q366): `PhloxEngine`'s
    /// `ListenManager`, which the pin's script API reaches as
    /// `m_ScriptEngine.ListenManager` (`LSLSystemAPI.cs` 5326, 5355, 5357 and
    /// 14059 at Pin10) and the scene's chat hook reaches as the delivering
    /// side. The frame owns it because the four listen calls are scene calls
    /// (D39) and the registration is scene state; the caps and the chat ranges
    /// come from the region's config the way `PhloxEngine.Initialise` reads
    /// them (`PhloxEngine.cs` 279-290). This is the region's one registration
    /// store and the only one (Q836): every kind of chat runs the match here,
    /// on the frame thread, where the line is computed — a script's own say,
    /// whisper and shout, a region say, a region say to, an owner say, an
    /// avatar's words and the region's own NPC line. A matched event leaves
    /// through [`ferroan_scripting::ListenSink`] to
    /// [`ferroan_scripting::ScriptThread::post_listen`], which never waits, so
    /// the frame never waits for the script thread. The handlers are in
    /// `scene_listen.rs`.
    pub(super) listens: ListenManager,
    /// The HTTP-request door the `llHTTPRequest` handler and the frame's
    /// response pump reach the region's HTTP request module through (Q372).
    /// `None` is the pin's null-module case —
    /// `World.RequestModuleInterface<IHttpRequestModule>()` answers null and
    /// the body returns the all-zeros key text with no sleep
    /// (`LSLSystemAPI.cs` 15053-15054 at Pin10). The region's door installs
    /// one once the transport row mounts the module and its wire
    /// (`docs/found/Q372.md`).
    pub(super) http_request: Option<Arc<dyn HttpRequestDoor>>,
    /// `[Network] shard`, default "OpenSim" (Q372): the pin's
    /// `AddSimulatorHeaders` reads it once per call from the resolved config
    /// (`LSLSystemAPI.cs` 15317 at Pin10, `Configs["Network"].GetString`),
    /// and Ferroan resolves it once per scene open like every other config
    /// value here. `Config::get` answers `Some("")` for a present-empty
    /// value and `None` for an absent one; the pin's Nini `GetString` with a
    /// default answers the default only for an absent key, so an empty value
    /// stays empty.
    pub(super) http_shard: String,
    /// `[InWorldz.Phlox] HttpInFlightThrottle`, default true (Q372): the
    /// back-pressure `llHTTPRequest` runs under — the queue-pressure sleep,
    /// the caps' 80 ms and the throttle refusal's 80 ms all sit behind it
    /// (`LSLSystemAPI.cs` 15056-15057, 15065, 15179;
    /// `PhloxEngine.cs` 311). The script thread's engine state has no third
    /// switch, so the frame holds this reading itself.
    pub(super) http_in_flight_throttle: bool,
    /// `[InWorldz.Phlox] LinkMessageThrottle`, default true (P4.23/Q275): the
    /// switch `LinkMessageBackPressure` tests before it walks the receivers
    /// (`LSLSystemAPI.cs` 312 at Pin10, `PhloxEngine.cs` 190-191, 307). The
    /// frame holds this reading itself for the same reason as the one above:
    /// the script thread's engine state carries no copy of it, and the walk is
    /// the frame's.
    pub(super) link_message_throttle: bool,
    /// The instant-message door `llInstantMessage`'s scene-call handler reaches
    /// the region's transfer module through (Q369). `None` is the pin's
    /// null-module case — `RequestModuleInterface<IMessageTransferModule>`
    /// answers null and the body returns (`LSLSystemAPI.cs` 1684-1685 at Pin10)
    /// — and nothing installs one until a row mounts the module and the transport
    /// that puts its message on the wire (P4.30 leaves both pending, and
    /// `docs/found/Q369.md` records the deferral).
    pub(super) instant_message: Option<Arc<dyn InstantMessageDoor>>,
    /// The door the give's off-region branch hands a stored copy's message to
    /// (Q666, `InventoryTransferModule.cs` 260-271). `None` is the pin's
    /// null-module case at 263: the branch sends nothing and raises no alert,
    /// because the copy is already stored and nothing can tell the giver
    /// otherwise. It wraps the same region transfer module
    /// [`Self::instant_message`] reaches, and the region installs it through
    /// [`TerrainFrame::set_off_region_send_door`]; nothing installs one until a
    /// row mounts a region-wide transfer module (Q331 left both pending, and
    /// `docs/found/Q666.md` records the gap).
    pub(super) off_region_send: Option<Arc<dyn OffRegionSendDoor>>,
    /// The region's door over one queued estate Experience request (Q720),
    /// asked when the frame **consumes** the request and not when the circuit
    /// posted it. The pin's worker asks its two questions at dequeue
    /// (`EstateManagementModule.cs` 1359–1360 and 1376–1382 at Pin10
    /// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) because its queue is a queue
    /// of its own and a request can wait in it long enough for the client to go
    /// and for the rights to move; this frame's request channel is a queue of its
    /// own for the same reason. `None` is the pre-Q720 shape — every request read
    /// as active and entitled, and no place bounded — which is what a frame with
    /// no region installed runs, and the region installs one through
    /// [`TerrainFrame::set_experience_door`].
    pub(super) experience_door: Option<Arc<dyn EstateExperienceDoor>>,
    /// What the pin's estate Experience delta worker has recorded for its idle
    /// flush and not yet run (Q720): the estate whose settings moved, the reply
    /// each client is owed with the invoice it last named, the one
    /// `sentAllowedFull` the run shares, and the 500 ms deadline
    /// [`TerrainFrame`]'s tick reads. The pin's worker is a thread-pool task the
    /// first request of a burst starts and a `TryTake` that comes back empty ends
    /// (`EstateManagementModule.cs` 1281–1299, 1329, 1352–1355 at Pin10
    /// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`); this frame's loop is that
    /// worker, so the batch lives here and [`Scene::experience_flush_due`] is the
    /// timeout. A batch with no deadline is the idle worker and a flush does
    /// nothing.
    pub(super) experience_batch: super::scene_estate_experiences::ExperienceBatch,
    /// The region's experience permission cache, as the revocation walk reads it
    /// (Q721). The pin's `ExperienceModule` owns
    /// `m_ExperiencePermissions` (25 at Pin10
    /// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) and reads the agent's `true`
    /// rows inside every `UpdateScriptExperiencePerms` call (664); Ferroan's
    /// counterpart lives one crate up, so the walk reaches it through
    /// [`ExperienceAllowed`](crate::ExperienceAllowed) and not through a copy —
    /// [`crate::experience_revoke`]'s doc records why a mirror would drift.
    ///
    /// `None` is the pre-Q721 shape and the pin's own
    /// `m_ExperiencePermissions.ContainsKey(avatar.UUID) == false` branch at
    /// 664: an empty allowed set, so 666's intersection fails for every id and
    /// the next parcel entry revokes every grant the avatar gave. A frame with no
    /// region installed runs that way, and the region installs the cache through
    /// [`TerrainFrame::set_experience_allowed`].
    pub(super) experience_allowed: Option<Arc<dyn crate::ExperienceAllowed>>,
    /// Whether the region's `[Experience]` module is on (Q721's review FIX 1), the
    /// pin's `m_Enabled` (`ExperienceModule.cs` 35 at Pin10
    /// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, read at 51-57 and tested at
    /// 70, 85 and 95). `AddRegion` returns at 71 when it is off, so the
    /// `OnAvatarEnteringNewParcel` subscription at 75 is never made and no parcel
    /// entry raises the walk; `RegionLoaded` returns at 96 before it registers the
    /// caps, resolves the service or subscribes `OnNewClient`, so the permission
    /// cache is never filled either.
    ///
    /// `false` is the pin's own initial value and the state a region with no
    /// `[Experience]` section reaches, so the frame starts unsubscribed and
    /// [`TerrainFrame::set_experience_module`] installs the subscription the way
    /// the region installs the cache. Without it a disabled region would still run
    /// the walk on every parcel entry, read the pin's 664 false branch because no
    /// cache was ever installed, and clear every persisted grant the avatar gave
    /// with the module switched off.
    pub(super) experience_module: bool,
    /// Denials the script thread's command queue refused temporarily (Q721's
    /// review FIX 5), oldest first, each one the three arguments 712-715's post
    /// carries. **Nothing is refused off it** (Q721's review FIX on the denial
    /// bound): it grows past
    /// [`EXPERIENCE_DENIED_PENDING`](super::scene_experience_revoke::EXPERIENCE_DENIED_PENDING),
    /// which is the figure a walk reports when the frame is holding more denials
    /// than one full command queue can take, and its own bound is the one denial
    /// per item [`Self::experience_denial_items`] keeps. It is re-offered on the
    /// frame's tick by
    /// [`Scene::experience_denials_due`](super::scene_experience_revoke::Scene::experience_denials_due).
    ///
    /// The pin cannot meet this state and so has no counterpart list: its
    /// `PostEvent` (`PhloxExecutionScheduler.cs` 754-759 at the same revision)
    /// enqueues on an unbounded `Queue<PendingEvent>` and never fails, and the
    /// only depth it tests is the *recipient script's own* runtime queue at
    /// dequeue -- the count read at 1819 and the test at 1828, against
    /// `MAX_EVENT_QUEUE_DEPTH` 64 at 75, and again at 1792 on the crossing-wait
    /// hold -- which drops the event and counts the drop (1830-1832) into the run
    /// `LogQueueFullRuns` 1938 writes a line for, and never retries. Ferroan's
    /// frame-to-thread channel is bounded at `COMMAND_QUEUE` 64
    /// (`ferroan-scripting`), so a post can be refused there for a reason the
    /// pin's queue never has — and the item was already zeroed at 707-708, so
    /// nothing would re-qualify it on a later walk. The list is Ferroan's own
    /// bound and holds the event the pin would have accepted.
    pub(super) experience_denials:
        std::collections::VecDeque<super::scene_experience_revoke::DeniedPost>,
    /// The item ids [`Self::experience_denials`] holds, so the list carries **at
    /// most one denial per item** (Q721's review FIX on the denial bound).
    ///
    /// This is the owed mark the review names, and it is what bounds the list. The
    /// walk cannot reach a cleared item twice — 707-708 zero the two words 675's
    /// mask equality and 682's `PermsMask != 0` both read — so a second hold for
    /// one id can only come from a grant re-established while the script thread's
    /// queue was still full. Without the mark the list would be as long as the
    /// number of times that happened; with it the list is as long as the number of
    /// task-inventory rows the region holds, which `region.objects` (100,000 prims)
    /// and `object.task-items` (10,000 rows in one part) bound and which report
    /// under their own ids. The two collections are written in exactly two places,
    /// [`Scene::hold_experience_denial`] and
    /// [`Scene::experience_denials_due`](super::scene_experience_revoke::Scene::experience_denials_due),
    /// and never anywhere else.
    ///
    /// The pin has no counterpart: its `PostEvent`
    /// (`PhloxExecutionScheduler.cs` 757 at Pin10) enqueues on an unbounded
    /// `Queue<PendingEvent>`, so it holds two denials for one item when it holds
    /// any, and the mark is a Ferroan bound on Ferroan's own state.
    pub(super) experience_denial_items: std::collections::HashSet<Uuid>,
    /// The frame's own request channel (Q666), so the off-region hand-off can
    /// give the door a completion that posts back onto this frame from whatever
    /// thread the pin's callback runs on (`MessageTransferModule.cs` 183,
    /// 455-464). Nothing else here answers on it: the seat
    /// [`Self::hand_off_region`] builds is the only caller, and a scene built by
    /// hand holds a channel nobody drains.
    pub(super) frame_tx: Sender<Request>,
    /// The dialog door the `llDialog`, `llTextBox`, `llLoadURL` and
    /// `llMapDestination` handlers reach the region's dialog module and the
    /// avatar circuits through (Q367). `None` is the pin's null-module case
    /// for the two module calls — `RequestModuleInterface<IDialogModule>`
    /// answers null (`LSLSystemAPI.cs` 1779-1780, 17541-17545 at Pin10) —
    /// and the pin's absent-client case for the two direct sends, whose
    /// presence gate still passes and whose sleeps still ride. Q368 installs
    /// the production door, [`crate::dialog_seats::ViewerDoor`], at scene open
    /// over [`Self::dialog_seats`]; `None` is what a scene that took the door
    /// back out runs, and the two replay tests' moduleless sections are that
    /// case.
    pub(super) dialog_door: Option<Arc<dyn DialogDoor>>,
    /// The feeds of the region's attached viewers, keyed by the avatar the
    /// dialog family's handlers name (Q368). The frame seats one as
    /// `Request::Attach` inserts the viewer and unseats it as `Request::Remove`
    /// takes the viewer out, so the map holds one entry per attached agent;
    /// [`crate::dialog_seats::ViewerDoor`] reads it per send and writes to the
    /// seated viewer's own feed, the route every other packet addressed to one
    /// viewer takes.
    pub(super) dialog_seats: Arc<crate::dialog_seats::ViewerSeats>,
    /// The scene-chat sink the `llWhisper` and `llShout` handlers hand the
    /// chat they computed to (Q364). `None` is the pin's null-delivery case:
    /// the cut line is computed and dropped, as `HostSimChat` drops a chat the
    /// scene never raises. The region installs one over the viewer audience
    /// and the listen manager.
    pub(super) chat_sink: Option<Arc<dyn ScriptChatSink>>,
    /// Rezzed prims whose one follow-up is not yet offered. The instant is
    /// the earliest frame that may send it, so the rez's own tick does not
    /// merge it into the block still waiting.
    pub(super) rez_follow: Mutex<Vec<(u32, Instant)>>,
    /// While set, only an explicit schedule sends the follow-up.
    #[cfg(test)]
    pub(super) rez_follow_hold: bool,
    /// `Scene.PhysicsEnabled`. The constructor default is true. The estate
    /// and console keys change it through [`console_physics`].
    pub(super) physics_enabled: bool,
    /// Script rays waiting for the next simulate (`JoltScene.cs` 2802–2811).
    /// A disabled frame leaves them. A failed heartbeat puts them back.
    pub(super) held_rays: Vec<oneshot::Sender<Result<RayReply, Refusal>>>,
    /// Bodies inserted before that simulate. The reply is the post-step view.
    pub(super) held_bodies: Vec<(PlacedBody, oneshot::Sender<Result<StepView, Refusal>>)>,
    /// `PhysicsScene.SupportsRayCast()`, read from the worker when it starts.
    pub(super) camera_supported: bool,
    /// Camera rays `checkCameraCollision` made since the last submit. Each
    /// viewer has at most one ray in flight (`m_doingCamRayCast`).
    pub(super) camera_out: Vec<(Uuid, u32, ferroan_physics::CameraRay)>,
    /// Submitted camera rays the worker has not answered yet. At most
    /// [`ferroan_physics::CAMERA_RAY_BACKLOG`]: a ray the worker answers at
    /// once is delivered at once, and the worker queues no more than that.
    pub(super) camera_waiting: Vec<CameraWait>,
    /// Sit queries the viewer's route queued for the worker and the loop has not
    /// posted yet (Q199a). `JoltScene.SitAvatar`'s `FireAndForget` delegate has
    /// no queue of its own; this is the frame's, drained by
    /// [`super::physics_sit::submit_sit_rays`] on the loop's next turn.
    pub(super) sit_out: Vec<super::physics_sit::SitRequest>,
    /// Posted sit queries the worker has not answered yet. With [`Self::sit_out`]
    /// bounded at [`super::physics_sit::SIT_INFLIGHT`] (`region.sit-inflight`):
    /// the pin caps nothing, Ferroan does because the frame thread owns the
    /// record and the answers arrive on a later turn.
    pub(super) sit_waiting: Vec<super::physics_sit::SitWait>,
    /// `[Jolt] PhysicsSit`, read from the worker's loaded config at start
    /// (`JoltScene.cs` 2483–2484 at Pin10 gates the dispatch on it). False is
    /// the base `PhysicsScene.SitAvatar`'s 0, and core then seats the avatar at
    /// the clicked point itself.
    pub(super) physics_sit_gate: bool,
    /// The prims placed in the worker's region scene, by root, as they were
    /// placed and corrected to the worker's own answer after every sync that
    /// placed fewer than it asked for, or that it did not answer because the
    /// worker is gone (`run.rs`'s `reconcile_placed` and `worker_is_gone`,
    /// Q199a): the sit route reads the record as the pin reads
    /// `PhysActor != null` (`ScenePresence.cs` 3681–3692), so a claim the
    /// worker refused must not survive in it, and an error a live worker
    /// gave keeps the batch's claims — the worker may still hold those
    /// bodies — until the next correction.
    pub(super) physics_placed: HashMap<u32, Vec<ferroan_physics::ScenePrim>>,
    /// Q932 review FIX 5: of the parts [`Self::physics_placed`] names, the
    /// locals whose contact-event gate the worker **may** have taken and the
    /// frame has not since confirmed either way. A short batch answers a count
    /// and not a list, so `run.rs`'s sync asks the worker which locals it holds
    /// ([`Physics::scene_prim_states`] through the seam); the setter has already
    /// run over every entry by then, so a read that post is refused confirms
    /// **none** of the writes that landed and the record keeps the gate the
    /// worker was placed with for every part of the batch. That record is wrong
    /// in a way the next pass's diff cannot see: a script whose word returns to
    /// its previous value puts the descriptor back at the gate the record holds,
    /// the equality test at the top of that loop skips the root, and the part
    /// the worker moved is never sent again — and
    /// `JoltScene.IsSubscribedPrim` (`JoltScene.cs` 3428-3429 at Pin9
    /// `41f18f983b`) asks the struck part's own `SubscribedEvents()`
    /// (`JoltPrim.cs` 2296), so the worker reports no delivery for a contact it
    /// did see. Pin10 has no such test: `SceneObjectGroup.aggregateScriptEvents`
    /// (3118-3125) walks **every** part when the root's masked events change and
    /// `SceneObjectPart.UpdatePhysicsSubscribedEvents` (5415-5449) re-derives
    /// and re-applies each one, subtracting the handler before it adds it, with
    /// no skip for standing at the value asked for (5439) — so a retry has to
    /// send a part whose gate stands where the record says it does.
    ///
    /// A local leaves the set only on an answer of the worker, or when the worker
    /// is gone, or when the part has left the scene — **never** when a request is
    /// merely built or submitted. `gate_became_unconfirmed` and
    /// `gate_became_confirmed` (`frame/run.rs`) are the two doors every path goes
    /// through, each carrying the rule in its own comment, and this is the field's
    /// half of it.
    ///
    /// Four answers put a local in. The confirmation read the worker refused,
    /// which is FIX 5 above and leaves every local of the batch in it, the read
    /// being the only place that says which of the writes landed. A per-part
    /// probe the worker refused, which leaves that one in, the setter having run
    /// over it while nothing says it landed. And a body replacement the **live**
    /// worker refused, which leaves in every local both of the sync's lists names
    /// — the parts being re-created — because the recreate is a request and a
    /// request the request queue is full for runs no setter: the old body
    /// survives at the gate it was placed with while the record already claims
    /// the descriptor's, and the equality test then skips the root from the next
    /// frame on however live the worker is. That last is the review's own
    /// measurement, taken by turning the struck prim 180 degrees on the retry,
    /// which matches none of the four in-place tests and so takes the
    /// body-replacement path instead of the gate's. And a **chunk** the live
    /// worker refused before its first setter, which is the eighth round's: the
    /// admission and the post both answer before any entry is written, so no
    /// local of it is vouched, and the blend below writes the record back to the
    /// gate the worker was placed with. Record and worker agree there and
    /// nothing is in doubt about the *record*; what is in doubt is the ask, a
    /// gate the script wanted reaching a body nobody confirms, and a root
    /// nothing put in the set is a root nothing visits.
    ///
    /// Seven answers take a local out, the eighth round's the gone worker's
    /// refused chunk. The part having left the scene, by the `departed` route or
    /// by the schedule finding no owner for it — on every answer and on every
    /// refusal alike, the record being rewritten without it, so nothing claims
    /// a gate for it and no descriptor asks for one again. A short placement
    /// whose correction read confirmed it. A placement the sync placed. A gone
    /// worker's placement, taking the batch's locals out with the claims it
    /// retracts, the bodies having gone with its thread — and, since the eighth
    /// round, the same worker's refused chunk, whose entries leave with it
    /// because its thread cannot answer anything, and a set naming them would
    /// spend a frame, a chunk and an error line per handoff for the life of
    /// the region. The worker's own confirmation of the write: a chunk answered
    /// whole, or a per-part probe answering `1`. And a read answering nothing
    /// for a local the scene holds neither as a part nor as a welded child: the
    /// setter wrote nothing for it, so no write of it is left to confirm, and
    /// that arm is what keeps a phantom out of the set for good rather than
    /// resent for the life of the region.
    ///
    /// The set is the retry's whole drive, and the only record of one. An earlier
    /// form kept a second fact beside it — the roots the refusal replaced —
    /// written on the way out of the refusal and read on the next handoff, and
    /// the two drifted: a child detached through the script delink path owns its
    /// own placement entry from the handoff that refuses, its body survives under
    /// the same local id, and the retry visited only the root it used to sit
    /// under, so a falling prim settled on it at 1.5 m with zero deliveries in
    /// 120 heartbeats while the frame recorded it subscribed and uncertain.
    /// [`schedule_uncertain_roots`] (`frame/run.rs`) reads the set at the head of
    /// every pass that is not the startup rebuild, asks [`StoredScene::describe`]
    /// which root owns each of its locals **now**, and marks those roots for a
    /// subscription refresh, each root once. A part that was detached, linked
    /// into another object, or became a root of its own between the refusal and
    /// the retry is found by itself, and a local whose part has left the scene
    /// leaves here — the headline rule's third exit, and the only one the
    /// schedule makes.
    ///
    /// Bounded by the placed set for the reason and under the id [`Self::physics_placed`]
    /// gives: every local in here is a local of a root the record holds, and the
    /// record is what `physics.scene-bodies` caps on bodies. It adds no bound of
    /// its own and no limit id goes with it. The schedule adds none either: it
    /// marks at most one root per distinct owner of an uncertain local, which is
    /// a subset of the roots the record holds, an object with nothing uncertain
    /// in it is not marked at all, and nothing is dropped to fit — a local the
    /// schedule found no root for is either gone from the scene, which takes it
    /// out, or still in the set, which the next handoff looks up again.
    pub(super) physics_gate_uncertain: std::collections::BTreeSet<u32>,
    /// Stand-in rays waiting for simulate. A disabled frame leaves them. Only
    /// a successful heartbeat clears them. This is not a queued simulator ray.
    #[cfg(test)]
    pub(super) pending_rays: u32,
    /// The pose of the last heartbeat that answered a held ray or body.
    /// A test reads which heartbeat answered without racing the next one.
    #[cfg(test)]
    pub(super) held_answered_pose: Option<Pose>,
    /// `Scene.TimeDilation`. The physics window, shared with each viewer's feed.
    pub(super) time_dilation: Arc<AtomicU32>,
    /// `Scene.ScriptRezzedObjectsDieAtEdge` (`Scene.cs` 269), read from
    /// `[EntityTransfer] ScriptRezzedObjectsDieAtEdge` at construction with a
    /// false default (`Scene.cs` 1172) and false in the shipped ini
    /// (`RegionServerDefaults.ini` 1023). Ferroan's config reads no
    /// `[EntityTransfer]` section, so a script rez keeps the pin's default
    /// until a row supplies the section; the field is the seam that row sets.
    pub(super) script_rez_die_at_edge: AtomicBool,
    /// A clone of the handle [`TerrainFrame::script_rez`] sends on: the frame
    /// thread admits a script rez job into the region's script-rez queue from
    /// here, because the checks that decide whether to admit it run here (Q450d).
    pub(super) script_rez_tx: tokio::sync::mpsc::Sender<ScriptRezSlot>,
    /// A clone of the handle the frame's script-driven settings save sends on
    /// (Q803): the frame thread admits one into the queue the region's write
    /// worker drains from here, because the admit runs here and the worker must
    /// not be the frame thread. The sender lives on the scene and the handle
    /// keeps only the receiver, to hand the worker once, as Q450d's script rez
    /// does for the same reason. Bounded by
    /// [`SETTINGS_SAVE_JOBS`](crate::environment_door::SETTINGS_SAVE_JOBS) and
    /// reporting `region.settings-saves` when it is full.
    pub(super) settings_save_tx:
        tokio::sync::mpsc::Sender<crate::environment_door::SettingsSaveJob>,
    /// Script-driven environment stores [`Scene`] has admitted and the region's
    /// environment worker has not taken yet (Q462), bounded by
    /// [`ENVIRONMENT_STORE_JOBS`](crate::environment_door::ENVIRONMENT_STORE_JOBS)
    /// and reporting `region.environment-stores` when it is full. A second queue
    /// and not a second job on the settings-save sender above, because the two
    /// workers hold different handles: the row writer holds an `ObjectStore` and
    /// a region uuid, while this one holds the environment's own `Pool` and the
    /// region's `CapsRegistry`, which the light-share walk needs. The sender
    /// lives on the scene and the handle keeps only the receiver, for the same
    /// reason the settings save's does.
    pub(super) environment_store_tx:
        tokio::sync::mpsc::Sender<crate::environment_door::EnvironmentStoreJob>,
    /// A clone of the handle the estate write sends on (Q723): the frame thread
    /// admits a whole [`StoredEstate`](crate::estate_store::StoredEstate) row
    /// into the queue the region's estate writer drains from here, because all
    /// three admitting callers — the two flag handlers and the delta worker's
    /// flush — run here and the writer must not be the frame thread. The sender
    /// lives on the scene and the handle keeps only the receiver, to hand the
    /// writer once through
    /// [`TerrainFrame::estate_write_inbox`](super::TerrainFrame::estate_write_inbox),
    /// as Q803's settings save does for the same reason. Bounded by
    /// [`ESTATE_WRITE_JOBS`](crate::estate_write::ESTATE_WRITE_JOBS) and
    /// reporting `estate.write-queue` when it is full.
    pub(super) estate_write_tx: tokio::sync::mpsc::Sender<crate::estate_write::EstateWriteJob>,
    /// The frame's half of an OAR object load's two queues (Q219b): the job
    /// queue's writer, the event queue's reader, the load being drained and the
    /// shared summary. One per scene and one load at a time, which is what
    /// `oar.objects-concurrent` bounds; the handle keeps the job queue's other
    /// end and the event queue's writer, to hand the region's reader once.
    pub(super) oar_objects: oar_objects::OarObjectDriver,
    /// Installed by the region. Off until then, so a bare scene does not back up.
    pub(super) backup: crate::persist::BackupPolicy,
    pub(super) backup_tx: tokio::sync::mpsc::Sender<crate::persist::QueuedBackup>,
    /// Keeps the channel open when no region task has taken the receiver.
    /// The value is held for its drop, so nothing reads it.
    pub(super) _backup_hold: Option<tokio::sync::mpsc::Receiver<crate::persist::QueuedBackup>>,
    /// Set by the shutdown backup so a later tick does not queue an older batch.
    pub(super) backup_stopped: bool,
    /// The default parcel's pending store write (Q648): the latest queued edit
    /// while the writer's channel is full, and whether its drop on a closed
    /// channel was already reported. The frame never runs the SQL (D39, Q74).
    pub(super) land_queue: crate::persist::LandQueue,
    /// The local ids an OAR load installed and has not stored yet (Q221), each
    /// beside the `GlobalID` it named when the load installed it, in install
    /// order. [`crate::persist::MAX_PENDING_LAND_STORES`] bounds
    /// [`Scene::land_queue`]'s pending list and a load can install more parcels
    /// than that, so the stores go out a bounded number at a time from
    /// `Scene::oar_parcels_tick` in the frame loop and the rest wait here. Empty
    /// between loads, and the pair is what makes a slot a join renumbered
    /// (`parcels/join.rs` 493) skip rather than store another parcel's row under
    /// this one's key.
    pub(super) oar_parcels: VecDeque<(i32, Uuid)>,
    /// `TerrainModule._modifyLock` (`TerrainModule.cs` 69 at Pin10, the same
    /// at the Pin8 this row cites). The pin's terrain check and tick handlers
    /// gate on `Monitor.TryEnter` (898, 951), as does the only other holder,
    /// `client_OnModifyTerrain` (1371–1541): a handler that finds the lock
    /// held is skipped, and its taint or save flag stays for the next due
    /// frame. Ferroan's scene state lives on the frame thread (D39) and every
    /// map mutation would run there, so no other holder exists today; the
    /// gate keeps the pin's shape for the row that adds a terrain editor
    /// (P5.18k, Q624). The `Arc` is the pin's reachability: the lock outlives
    /// any one handler's borrow of the scene, which is what a holder outside
    /// the frame's own calls needs.
    pub(super) terrain_modify: Arc<Mutex<()>>,
    /// `TerrainModule.NextModifyTerrainTime` (`TerrainModule.cs` 1363, Q624):
    /// the 20 ms cooldown the brush handler's `finally` (1537-1541) stamps
    /// after every block it took the lock for. A brush that arrives before
    /// the stamp returns without touching the map (1369-1370), and the stamp
    /// is a monotonic reading — the pin's `Util.GetTimeStamp` is
    /// `Stopwatch.GetTimestamp` (Util.cs 3678-3681), so `Instant` is its
    /// counterpart. `None` before the first brush, as the pin's
    /// `double.MinValue` leaves every first brush admitted.
    pub(super) next_modify_terrain: Option<Instant>,
    /// `TerrainModule.m_baked` (`TerrainModule.cs` 80, Q624): the pin's
    /// `Scene.Bakedmap`, the estate-limit baseline (`LimitChannelChanges`
    /// 1078-1114) and the `Revert` brush's revert map (714). The region
    /// installs the store's `bakedterrain` row through
    /// [`TerrainFrame::set_baked_terrain`]; until it lands, and when the
    /// store has no row, the frame thread holds the startup map's copy — the
    /// pin's `AddRegion` fallback (`UpdateBakedMap`, 752-758:
    /// `m_baked = m_channel.MakeCopy()` when `Scene.Bakedmap` is null).
    pub(super) baked: Option<Heightmap>,
    /// One heightmap mutation a scene call answered and the frame loop has
    /// not yet applied (Q519): `osSetTerrainHeight`/`osTerrainSetHeight`'s
    /// cell write or `osTerrainFlush`'s taint of every patch. The running map
    /// is a local of the frame loop and `scene_call` holds it immutably, so
    /// the mutation waits here and [`super::run`] applies it after `answer`
    /// and before the next request is answered — the same iteration, so a
    /// script's next call reads what this one wrote.
    pub(super) pending_height_mutation: Option<super::scene_os_terrain_height::HeightMutation>,
    /// One admin heightmap install that a gated request answered and the
    /// frame loop has not yet applied (Q734): `XmlRpcLoadHeightmapMethod`'s
    /// replace or merge — the channel assignment and the merge
    /// (`TerrainModule.cs` 373-374 and 462). The running map is a local of
    /// the frame loop and `answer` holds it immutably, so the install waits
    /// here and [`super::run`] applies it after `answer` and after a queued
    /// height mutation — the same iteration, and one slot is enough because
    /// the loop answers one request per iteration.
    pub(super) pending_terrain_install: Option<super::scene_admin_heightmap::HeightmapInstall>,
    /// `LSLSystemAPI.m_lastOsTerrainFlush` (`LSLSystemAPI.cs` 13484, Q519):
    /// the last flush stamp per running script session, the 60-second
    /// throttle the pin's `osTerrainFlush` runs before its gate. Every stamp
    /// prunes the expired entries and the cap
    /// (`region.terrain-flush-stamps`) evicts the oldest, so only sessions
    /// that flushed inside the window are kept.
    pub(super) terrain_flush_stamps: Vec<(SessionId, Instant)>,
    /// `Scene.m_update_terrain` (`Scene.cs` 388, 1158): the terrain tick's
    /// period in frames, read from `[Startup] UpdateTerrainEveryNFrames` at
    /// open, default 1000.
    pub(super) update_terrain_every_n_frames: u64,
    /// `Scene.m_update_temp_cleaning` (`Scene.cs` 391, 1159 at Pin10): the
    /// temporary-object sweep's period in frames, read from
    /// `[Startup] UpdateTempCleaningEveryNSeconds` at open, default 180. The
    /// key's name says seconds and its value counts frames; a configured value
    /// outside 1..=`MAX_UPDATE_TEMP_CLEANING_FRAMES` stops the open and reports
    /// `region.temp-cleaning-frames` (Q849).
    pub(super) update_temp_cleaning_every_n_frames: u64,
    /// Heightmaps bound for the region's store worker: one per due tick
    /// that found the save flag set, and one baked copy per bake (Q739).
    pub(super) terrain_tx: tokio::sync::mpsc::Sender<TerrainSaveJob>,
    /// Keeps the terrain channel open when no region task has taken the
    /// receiver. The value is held for its drop, so nothing reads it.
    pub(super) _terrain_hold: Option<tokio::sync::mpsc::Receiver<TerrainSaveJob>>,
    /// `EstateManagementModule.TerrainUploader` (63, Q738): the one terrain
    /// upload the region is taking, or `None` while the place is free. The
    /// place is freed on the viewer's departure or two minutes of nothing
    /// (`HandleUploadTerrain` 1831-1836, checked when the next upload asks),
    /// on an abort whose id is the upload's (1721-1731), on a refusal
    /// (1815-1824) and when the file is complete (1737-1739). The decode
    /// worker's answer carries no place of its own: by then the place is gone,
    /// as 1737-1739 makes it, and the answer merges into the live map and tells
    /// that viewer which outcome it reached.
    pub(super) terrain_upload: Option<super::scene_terrain_upload::TerrainUploadPlace>,
    /// `Util.GetNextXferID` (`Util.cs` 691-700) as the region's own counter
    /// (Q738): the ids the region's uploads are begun with, from
    /// [`crate::xfer_upload::FIRST_XFER_ID`]. The pin keeps one for the whole
    /// process and the asset uploader draws from the same counter; no asset
    /// upload exists here, so the region keeps its own.
    pub(super) terrain_xfer_ids: crate::xfer_upload::XferIdSource,
    /// Assembled upload files bound for the region's decode worker (Q738),
    /// bounded by [`TERRAIN_DECODE_JOBS`]. A full queue refuses the hand-off and
    /// reports `region.terrain-decode-jobs`; a closed one — no worker, the region
    /// having stopped one — abandons the file with its own log line.
    pub(super) terrain_decode_tx: tokio::sync::mpsc::Sender<TerrainDecodeJob>,
    /// Keeps the decode channel open when no region task has taken the
    /// receiver. The value is held for its drop, so nothing reads it.
    pub(super) _terrain_decode_hold: Option<tokio::sync::mpsc::Receiver<TerrainDecodeJob>>,
    /// Admitted Take and TakeCopy jobs bound for the region's copy worker.
    pub(super) take_tx: tokio::sync::mpsc::Sender<crate::take::TakeJob>,
    /// Keeps the take channel open when no region task has taken the receiver.
    /// The value is held for its drop, so nothing reads it.
    pub(super) _take_hold: Option<tokio::sync::mpsc::Receiver<crate::take::TakeJob>>,
    /// Take jobs accepted and not yet taken by the copy worker — the
    /// `region.take-jobs` count. A [`TakeSlot`] is reserved before the frame
    /// copies any group; [`crate::take::TakeInbox`] frees one as the worker
    /// takes the job.
    pub(super) take_waiting: Arc<AtomicUsize>,
    /// Attachment copies the frame named an item for and the region's copy
    /// worker has not answered yet (Q512), keyed by that item id, each holding
    /// the wearer and the ground drop's delete while it waits. The pin's wear
    /// copy is synchronous — `AttachmentsModule.cs` 1198–1205 takes the item
    /// out of `CopyToInventory`'s returned list before it writes `FromItemID`,
    /// so the drop's `DeleteItems` at 891 always runs after the add — while
    /// Ferroan's copy and delete ride to two workers, so the frame holds the
    /// delete until the copy's own reply says the row is in. Bounded by
    /// [`ATTACH_COPY_WAITS`].
    pub(super) attach_copy_waits: HashMap<Uuid, AttachCopyWait>,
    /// Admitted Copy and Contents buy jobs bound for the region's buy worker.
    pub(super) buy_tx: tokio::sync::mpsc::Sender<crate::buy::BuyJob>,
    /// Keeps the buy channel open when no region task has taken the
    /// receiver. The value is held for its drop, so nothing reads it.
    pub(super) _buy_hold: Option<tokio::sync::mpsc::Receiver<crate::buy::BuyJob>>,
    /// Buy jobs accepted and not yet taken by the buy worker — the
    /// `region.buy-jobs` count. A [`BuySlot`] is reserved before the frame
    /// snapshots anything; [`crate::buy::BuyInbox`] frees one as the worker
    /// takes the job.
    pub(super) buy_waiting: Arc<AtomicUsize>,
    /// Admitted set-home requests bound for the region's set-home worker
    /// (Q658b).
    pub(super) set_home_tx: tokio::sync::mpsc::Sender<crate::set_home::SetHomeJob>,
    /// Keeps the set-home channel open when no region task has taken the
    /// receiver. The value is held for its drop, so nothing reads it.
    pub(super) _set_home_hold: Option<tokio::sync::mpsc::Receiver<crate::set_home::SetHomeJob>>,
    /// Set-home requests accepted and not yet taken by the set-home worker —
    /// the `region.set-home-jobs` count. A [`SetHomeSlot`] is reserved *after*
    /// the frame has read the parcel at the request's position and tested for
    /// a telehub, so a request the pin turns away spends none;
    /// [`crate::set_home::SetHomeInbox`] frees one as the worker takes the job.
    pub(super) set_home_waiting: Arc<AtomicUsize>,
    /// Admitted Q912 edit, copy and link jobs bound for the region's inventory
    /// worker (P5.118). These three are the only admissions that run on this
    /// thread rather than on the circuit task's, and the reason is the circuit
    /// they carry: `viewers` is this thread's state, so the viewer attached to
    /// the agent *at admission* is resolved here and stamped into the job as an
    /// [`crate::terse::ViewerFeed`]. The pin does the same, passing its
    /// `remoteClient` to both of `CreateNewInventoryItem`'s sends
    /// (`Scene.Inventory.cs` 1777 and 1781) rather than an avatar id the
    /// delivery looks up again. [`crate::frame::TerrainFrame`] holds the same
    /// sender, so no receiver is held here to keep the channel open. Nor is the
    /// bound these jobs are counted against: the three doors reserve a place on
    /// the circuit task's own thread before they post, the frame's request
    /// channel being unbounded and a place taken only here leaving the queue in
    /// front of `admit_inventory_edit` unbilled (`region.inventory-op-jobs`,
    /// Q854's count extended by Q912 and not a second bound). Q915's task
    /// move is admitted here too, once its gate has run — the gate reads the
    /// viewer's own rights and the parcel's administrator rule, and both live
    /// on the scene — and reserves its place out of the counter
    /// [`Self::inventory_op_waiting`] holds, the admit running on this thread
    /// for the reason the take, buy, set-home and notecard admits do.
    pub(super) inventory_op_tx: tokio::sync::mpsc::Sender<crate::inventory_ops::OpJob>,
    /// Cache-missed notecard fetches bound for the region's notecard worker
    /// (Q375).
    pub(super) notecard_tx: tokio::sync::mpsc::Sender<NotecardJob>,
    /// Keeps the notecard channel open when no region task has taken the
    /// receiver. The value is held for its drop, so nothing reads it.
    pub(super) _notecard_hold: Option<tokio::sync::mpsc::Receiver<NotecardJob>>,
    /// Notecard fetch jobs accepted and not yet taken by the worker — the
    /// `region.notecard-fetch-jobs` count. A [`NotecardSlot`] is reserved
    /// before the frame queues the job; [`NotecardInbox`] frees one as the
    /// worker takes it.
    pub(super) notecard_waiting: Arc<AtomicUsize>,
    /// Operations accepted and not yet answered — the `region.inventory-op-jobs`
    /// count, the same [`Arc`] the frame's own copy counts. A
    /// [`MoveSlot`](crate::inventory_ops::MoveSlot) is reserved before the job
    /// is built and freed when the frame applies the job's last delivery, or by
    /// the worker itself where the job answers nothing.
    pub(super) inventory_op_waiting: Arc<AtomicUsize>,
    /// Task moves one viewer has deferred while an earlier move of theirs is
    /// still out (Q915, `region.task-move-queued`). The pin serializes a viewer's
    /// 288 on the circuit's `JobEngine` (concurrency one, `JobEngine.cs` 75),
    /// finishing 2069's removal before the next queued packet's handler looks the
    /// row up at 2098; Ferroan posts the job to the region's worker and the removal
    /// lands on a later frame turn, so a second drag for the same viewer while the
    /// first is out is held here and re-run when that completion drains it. An
    /// entry exists exactly while the seated viewer has a move out or drags queued,
    /// and one agent holds at most one: the queue belongs to a circuit generation
    /// ([`TaskMoveWait::generation`]), a generation that has been replaced or
    /// removed has no queue (Q915's design, point 3 — `frame.rs`'s `Pose` and
    /// `ViewChild` arms drop it at the moment the seat changes, and `Remove` drops
    /// it with the viewer), and a drag from any other generation is refused at
    /// admission. That is what gives each circuit its own bound of 16, so one
    /// circuit's queue cannot use up another's (point 2).
    pub(super) task_move_waits: HashMap<Uuid, TaskMoveWait>,
    /// Asset-transfer reads bound for the region's transfer worker (Q939): the
    /// item read `HandleSimInventoryTransferRequestWithPermsCheck` runs off its
    /// own thread (10203-10207, the item read at 1345) and `MakeAssetRequest`'s
    /// `m_assetService.Get` (13307).
    pub(super) transfer_tx: tokio::sync::mpsc::Sender<TransferJob>,
    /// Keeps the transfer channel open when no region task has taken the
    /// receiver. The value is held for its drop, so nothing reads it.
    pub(super) _transfer_hold: Option<tokio::sync::mpsc::Receiver<TransferJob>>,
    /// Transfer jobs accepted and not yet taken by the worker — the
    /// `region.transfer-jobs` count. A [`TransferSlot`] is reserved before the
    /// frame queues the job, beside the viewer's own `transfer.inflight` slot;
    /// [`TransferInbox`] frees one as the worker takes it.
    pub(super) transfer_waiting: Arc<AtomicUsize>,
    /// The reads one viewer holds open, `transfer.inflight`
    /// (`docs/limits/transfer.inflight.md`). The map holds one entry per viewer
    /// that holds a read, and a departure removes the last
    /// (`frame.rs` 18158, beside the group-service copy). `transfer.bytes` is
    /// not here: it is the viewer's feed's own figure, measured against what the
    /// circuit has not taken
    /// (`docs/limits/transfer.bytes.md`).
    pub(super) transfers: HashMap<Uuid, TransferTally>,
    /// The four `[InWorldz.Phlox]` notecard knobs (Q375), resolved once at
    /// the scene open as the pin's `PhloxEngine.Initialise` reads them.
    pub(super) notecard_cfg: NotecardConfig,
    /// `[InWorldz.Phlox] ChatThrottle` (Q375, Q372): the 15 ms gate the
    /// `ChatSleep` runs under — the notecard miss shouts' and the
    /// `llHTTPRequest` refusals' `ScriptShoutError` alike. One engine value,
    /// one reading; the field carried the notecard row's name until Q372's
    /// handler met the same key.
    pub(super) chat_throttle: bool,
    /// The region's parsed-notecard cache (Q375): the pin's
    /// `PhloxNotecardCache`, with Ferroan's entry and byte bounds.
    pub(super) notecard_cache: NotecardCache,
    /// The reply channel of the scene call the frame is answering (Q376). The
    /// frame's [`Request::ScriptScene`] arm sets it before the call and takes
    /// it back after, answering with whatever the call returned; the one
    /// handler that defers its answer — a synchronous notecard read whose card
    /// the cache does not hold — takes it out and hands it to the fetch job,
    /// so the script thread's wait ends when the fetch lands instead of when
    /// the call returns. `None` outside a scene call, and `None` again after a
    /// handler took it, which is how the arm knows not to answer.
    pub(super) scene_reply_slot: Option<Sender<SceneAnswer>>,
    /// The reply of the one synchronous notecard read whose fetch is in flight
    /// (Q376), with the asker's part and the asker's item it belongs to. At
    /// most one entry: the script thread blocks for a deferred answer, so a
    /// second synchronous read cannot start while the first waits, and the
    /// pin's own deferral has the same one-at-a-time shape (`Defer` parks the
    /// script in `Syscall`, `SyscallShim.cs` 1145-1150 at Pin10).
    pub(super) pending_sync_reply: Option<(u32, Uuid, Sender<SceneAnswer>)>,
    /// The reply of the one `llName2Key` call whose account lookup is in flight
    /// (Q484b), parked the way Q376's synchronous notecard read parks one: the
    /// handler takes the arm's sender out of the scene reply slot, so the
    /// arm has nothing to answer with and the script thread waits for the
    /// region's account worker instead of for the call. At most one entry, for
    /// the bridge's one-call-in-flight rule, and `None` again once the answer
    /// lands or the frame drops it.
    pub(super) pending_name_reply: Option<Sender<SceneAnswer>>,
    /// The one `llTextBox` call whose owner-name lookup is in flight (Q368),
    /// parked the way Q376's synchronous notecard read parks one: the handler
    /// takes the arm's sender out of the scene reply slot and holds it here with
    /// the target's session, so the script thread waits for the region's
    /// owner-name worker instead of for the call and takes its 1 s after the
    /// send — or the lookup miss — has run, which is `LSLSystemAPI.cs` 1786-1787
    /// at Pin10 `7dbaf74dd6`.
    ///
    /// The session is the feed `DialogModule.SendTextBoxToUser`'s presence gate
    /// (169 at Pin10) found at the call, and the answer writes through it rather
    /// than through a seat looked up again: a uuid resolved on the answer names
    /// whichever viewer holds the key then, so a target seated while the lookup
    /// ran would be sent a box the pin sends to no one.
    ///
    /// At most one entry, for the bridge's one-call-in-flight rule and the
    /// region's one script thread, and `None` again once the answer lands or the
    /// frame drops it. A second call that arrives while one is parked is answered
    /// with the pin's false branch and queues no job — the same one-deferral rule
    /// [`Self::pending_sync_reply`] takes, for the same reason.
    pub(super) pending_text_box: Option<(Arc<crate::terse::ViewerFeed>, Sender<SceneAnswer>)>,
    /// The region's user-account reach (Q484b), installed before the region's
    /// scripts start: `Option<Arc<dyn AccountNames>>`, `None` for a region with
    /// no `[UserAccountService] UserAccountServerURI`, which answers the pin's
    /// own null-service answer — no account, and so the owed silence at
    /// `LSLSystemAPI.cs` 4924-4925 for the two requests and the zero key for
    /// `llName2Key`.
    pub(super) account_names: Option<Arc<dyn crate::name_requests::AccountNames>>,
    /// Cache-missed account lookups bound for the region's account worker
    /// (Q484b).
    pub(super) account_tx: tokio::sync::mpsc::Sender<crate::name_requests::AccountJob>,
    /// Keeps the account channel open when no region task has taken the
    /// receiver. The value is held for its drop, so nothing reads it.
    pub(super) _account_hold: Option<tokio::sync::mpsc::Receiver<crate::name_requests::AccountJob>>,
    /// The region's owner-identity reach (Q368), installed before the region's
    /// scripts start: `Option<Arc<dyn OwnerNames>>`, `None` for a region with
    /// neither a `[UserAccountService] UserAccountServerURI` nor a groups
    /// client, which answers the pin's false branch at
    /// `DialogModule.cs` 172 — no text box, and the 1 s at
    /// `LSLSystemAPI.cs` 1787 still due.
    pub(super) owner_names: Option<Arc<dyn crate::owner_names::OwnerNames>>,
    /// The owner identities `llTextBox`'s sends are gated on, bound for the
    /// region's owner-name worker (Q368), each job carrying the send it defers.
    pub(super) owner_name_tx: tokio::sync::mpsc::Sender<crate::owner_names::OwnerNameJob>,
    /// Keeps the owner-name channel open when no region task has taken the
    /// receiver. The value is held for its drop, so nothing reads it.
    pub(super) _owner_name_hold:
        Option<tokio::sync::mpsc::Receiver<crate::owner_names::OwnerNameJob>>,
    /// Group-service revalidations the frame has asked the region for and the
    /// region's group-powers worker has not taken yet (Q876), bounded by
    /// [`GROUP_POWERS_JOBS`](crate::group_powers::GROUP_POWERS_JOBS). The
    /// sender lives here and not on the frame's handle side, because the read
    /// that posts one runs on the frame thread beside the copy it is asking to
    /// have refreshed.
    pub(super) group_powers_tx: tokio::sync::mpsc::Sender<crate::group_powers::GroupPowersJob>,
    /// Keeps the group-powers channel open when no region task has taken the
    /// receiver. The value is held for its drop, so nothing reads it.
    pub(super) _group_powers_hold:
        Option<tokio::sync::mpsc::Receiver<crate::group_powers::GroupPowersJob>>,
    /// The places Q484b's two requests hold for their outstanding account
    /// lookups, of at most [`NAME_REQUEST_PLACES`](crate::name_requests::NAME_REQUEST_PLACES) —
    /// the pin's `MAX_ASYNC_WORKERS`. A request takes a place when the frame
    /// accepts its lookup and gives it back when the answer lands; the requests
    /// past the cap wait in [`Self::name_queue`]. Shared with the frame's handle
    /// side, as `buy_waiting` and `notecard_waiting` are, so a reader can watch
    /// the cap fill and drain without a round trip through the request loop.
    pub(super) name_places: Arc<AtomicUsize>,
    /// The count of requests waiting for a place. [`Self::name_queue`] holds the
    /// jobs and the two move together at its only two ends, the push in
    /// `name_request_enqueue` and the pop in `name_fill`.
    pub(super) name_waiters: Arc<AtomicUsize>,
    /// The lookups handed to the region's account worker since the frame opened,
    /// the count the recording's `entered` line reads.
    pub(super) name_entered: Arc<AtomicUsize>,
    /// The jobs waiting for a place, in the FIFO order the pin's async queue
    /// drains (`DrainAsyncQueue` 3503-3523), bounded by
    /// [`NAME_REQUEST_WAITING`](crate::name_requests::NAME_REQUEST_WAITING).
    pub(super) name_queue: VecDeque<crate::name_requests::AccountJob>,
    /// The agent-data and user-key requests one script holds open (Q485): the
    /// asking script's item to the query ids it has drawn and no answer has
    /// landed for, bounded by
    /// [`OPEN_AGENT_REQUESTS_PER_SCRIPT`](crate::name_requests::OPEN_AGENT_REQUESTS_PER_SCRIPT)
    /// entries per item. The frame's half of the pin's `m_PendingDataserver`
    /// (`LSLSystemAPI.cs` 840-853 at Pin10), scoped to the two requests'
    /// queries: an answer that lands while its entry is present finds the asker
    /// still owed it, and one that lands while it is absent finds the asker
    /// reset or changed state, which the fan-out answers by skipping the asker
    /// (`PostDataserverEvent` 19538-19546). A reset or a state change drops the
    /// whole entry (`Scene::scene_listen_release`), an answer drops its own, and
    /// a job the queue did not take is dropped where it is refused. Frame-thread
    /// only — every touchpoint runs on the frame's thread, so it carries no
    /// atomics.
    pub(super) open_agent_requests: HashMap<Uuid, Vec<[u8; 16]>>,
    /// Admitted `osMakeNotecard` assets bound for the region's asset worker,
    /// bounded by [`NOTECARD_ASSET_JOBS`].
    pub(super) notecard_asset_tx: tokio::sync::mpsc::Sender<crate::notecard::NotecardAsset>,
    /// Keeps the notecard-asset channel open when no region task has taken
    /// the receiver. The value is held for its drop, so nothing reads it.
    pub(super) _notecard_asset_hold:
        Option<tokio::sync::mpsc::Receiver<crate::notecard::NotecardAsset>>,
    /// Landmark assets `llRequestInventoryData` admitted, bound for the
    /// region's landmark worker (Q448), bounded by
    /// [`crate::inventory_edits::LANDMARK_JOBS`].
    pub(super) landmark_tx: tokio::sync::mpsc::Sender<crate::inventory_edits::LandmarkJob>,
    /// Keeps the landmark channel open when no region task has taken the
    /// receiver. The value is held for its drop, so nothing reads it.
    pub(super) _landmark_hold:
        Option<tokio::sync::mpsc::Receiver<crate::inventory_edits::LandmarkJob>>,
    /// Q451: the parked three-argument transfers whose copy leg is on the
    /// region's copy worker, keyed by the frame's identifier of the **call**
    /// and not of its root — the key the worker's verdict carries. Two calls
    /// on one root are two entries, each answered by its own verdict, as the
    /// pin answers each call's own returned items (10642-10649). An entry
    /// holds the lane's reply from the call until [`Scene::take_verdict`]
    /// answers it, and stays past the verdict when the answer's own post met a
    /// command queue that refused it.
    ///
    /// No limit id of its own is owed, and the argument stands here because the
    /// field's shape does not show it. An entry is inserted only where the copy
    /// job is **in** the worker's channel: [`Scene::ll_transfer_ownership`]
    /// answers `TransferVerdict::Pending` on `enqueue_derez_copies`'s `Ok(())`
    /// alone (642-657) and every refusal answers the call inside the call, so a
    /// refused enqueue parks nothing. The worker then posts a verdict for every
    /// job carrying an identifier **whether its copy ran or not** —
    /// `ferroan-region`'s `take_drive.rs` 123-131 posts on both arms of
    /// `copied` — and `take_verdict` removes the entry before it reads it, so an
    /// entry leaves when its verdict arrives however late the call was answered:
    /// a lane deadline that freed the script leaves its entry only until that
    /// verdict is late, and not for the scene's life. The post fails where the
    /// frame is stopped or its channel is gone, which is a region stop and the
    /// scene goes with it. What is left is bounded twice over by ids that
    /// already report: the calls whose verdict is outstanding are jobs the queue
    /// admits
    /// ([`region.take-jobs`](../../../../docs/limits/region.take-jobs.md)), and
    /// a parked call is one per held session, a script parking in one lane call
    /// at a time
    /// ([`script.region-held`](../../../../docs/limits/script.region-held.md));
    /// and the entries a refused answer post leaves are retried on the frame
    /// loop every iteration by [`Scene::publish_deferred_transfers`].
    pub(super) pending_transfers: HashMap<u64, PendingTransfer>,
    /// The next identifier [`Scene::ll_transfer_ownership`] gives a parked
    /// three-argument call (Q451). The frame thread is the only writer, and the
    /// counter advances once per parked call: an identifier is a key between
    /// two posts on one channel, never leaves the frame, and `u64` is past any
    /// number of calls a region makes, so the arithmetic is unchecked and no
    /// bound of its own is needed.
    pub(super) next_transfer_call: u64,
    /// `AvatarFactoryModule.m_sendqueue` and `m_savequeue`: one entry per agent
    /// with an `AgentSetAppearance` change still awaiting its deferred broadcast
    /// or row write. An entry leaves when both its instants have fired.
    pub(super) appearance: HashMap<Uuid, AppearanceTiming>,
    /// Appearance save jobs bound for the region's save worker. `None` until the
    /// region installs it, so a bare scene queues the broadcast and drops the row.
    pub(super) save_tx: Option<tokio::sync::mpsc::Sender<AppearanceSave>>,
    /// How many of each agent's row writes are queued or in flight (Q917 FIX 6),
    /// raised by [`Self::queue_save`] and lowered by the region's save worker.
    /// The region's login reads wait on it through
    /// [`TerrainFrame::pending_writes`](crate::TerrainFrame::pending_writes),
    /// which hands out the same count the frame thread raises.
    pub(super) pending_writes: crate::pending_writes::PendingWrites,
    /// Inventory item deletes bound for the region's delete worker (Q571d):
    /// `AttachmentsModule.DetachSingleAttachmentToGround`'s
    /// `InventoryService.DeleteItems` (891 at Pin10 `7dbaf74dd6`). `None`
    /// until the region installs it, so a bare scene logs the loss and drops
    /// the job, the shape [`Self::save_tx`]'s closed channel takes.
    pub(super) delete_tx: Option<tokio::sync::mpsc::Sender<crate::item_delete::ItemDelete>>,
    /// Inventory saves of worn attachments bound for the region's save worker
    /// (Q571h): `AttachmentsModule.UpdateDetachedObject`'s `UpdateKnownItem`
    /// (1271 at Pin10 `7dbaf74dd6`), reached from the logout derez (546) and the
    /// inventory detach (916). The moved-away delete (576) reaches no
    /// `UpdateDetachedObject` at all and so posts nothing, as the pin's own
    /// 586–591 loop does. `None` until the region installs it, so a bare scene
    /// logs the loss and drops the job, the shape [`Self::delete_tx`]'s
    /// no-worker arm takes. Bounded by
    /// [`crate::attachment_save::ATTACHMENT_SAVE_JOBS`].
    pub(super) attachment_save_tx:
        Option<tokio::sync::mpsc::Sender<crate::attachment_save::AttachmentSave>>,
    /// Crossings bound for the region's crossing worker.
    pub(super) cross_tx: tokio::sync::mpsc::Sender<crate::crossing::CrossJob>,
    /// Keeps the crossing channel open when no region task has taken the
    /// receiver, so a crossing the frame cannot hand on stays here. The value
    /// is held for its drop, so nothing reads it.
    pub(super) _cross_hold: Option<tokio::sync::mpsc::Receiver<crate::crossing::CrossJob>>,
    /// Crossings in transit, by root local id: the root uuid and every part's
    /// local id. At most [`crate::crossing::CROSS_JOBS`].
    pub(super) crossings: HashMap<u32, (Uuid, Vec<u32>)>,
    /// `SoundModule.MaxDistance`, `[Sounds] MaxDistance`. A triggered sound
    /// with no part, or a part whose `SoundRadius` is 0, uses this and the
    /// part keeps what it was given (`SoundModule.cs` 175, 191–196).
    /// [`crate::sound::DEFAULT_MAX_DISTANCE`] until the region installs the
    /// ini value.
    pub(super) sound_max_distance: f32,
    /// `SoundModule.Enabled`, the `[Sounds] Module` gate
    /// (`SoundModule.cs` 75–78: the key, defaulting to
    /// `OpenSim.Region.CoreModules.dll:SoundModule`, equals the assembly file
    /// name plus the type name). A module whose name does not match never
    /// registers — `RegionLoaded` 89–98 returns before the interface
    /// registration and the `OnNewClient` subscription — so the module's own
    /// doors here answer the pin's null-module case and do nothing; the gain
    /// change is the pin's one exception — `llAdjustSoundVolume`
    /// (`LSL_Api.cs` 7379–7383) calls the part's `AdjustSoundGain` with no
    /// module check — and rides past a closed gate (docs/found/Q613.md F7).
    /// True until the region installs the ini's answer, the shipped file's
    /// name matching (`RegionServerDefaults.ini` 2957–2962). (Q613)
    pub(super) sound_enabled: bool,
    /// The reporter's frame sums and the script thread they reach.
    pub(super) script_clock: FrameScriptClock,
    /// The permission questions an `llRequestPermissions` has left open against
    /// a granter's viewer (Q809, P4.12a), keyed by the asking script's
    /// inventory item — the pin's one `m_waitingForScriptAnswer` and one
    /// `m_requestedPerms` per script instance (`LSLSystemAPI.cs` 3166-3168 at
    /// Pin10 `7dbaf74dd6`), which die with that instance and which
    /// `CancelPermissionRequests` (3177-3194) ends on a reset, an unload and an
    /// owner change. Ferroan's registry is scene state, so an entry outlives a
    /// stopped script until that script's answer arrives or the request that
    /// opened it is replaced; [`ferroan_diag::REGION_PERMS_OPEN_QUESTIONS`] is
    /// the bound and a request that would open one more is refused with a
    /// readout. The frame thread owns the map alone (D39): an answer arrives on
    /// the inbound queue and is applied in frame order, and the question it
    /// matches is the one this map held when the answer was applied.
    pub(super) perms_questions: HashMap<Uuid, PermsQuestion>,
    /// The `Control` records the region's `llTakeControls` calls left
    /// (Q799's review FIX 3), keyed by the calling script's inventory item.
    /// [`ControlTake`] states what the record is, why it is here rather than on
    /// the presence, what bounds its count and what drops an entry: the call
    /// writes one, a stop's release keeps it, the start's retake reads it back
    /// without spending it, an `EndPermissions` that forgets drops it, the
    /// item's leaving a group that stays drops it and the restart's prune drops
    /// one for an item the walk passed over. The frame thread owns the map alone
    /// (D39), as it owns [`Self::perms_questions`].
    pub(super) control_records: HashMap<Uuid, ControlTake>,
    /// Remote-load starts bound for the region's remote-load worker (Q452),
    /// bounded by [`REMOTE_LOAD_JOBS`]. The frame's `llRemoteLoadScriptPin`
    /// handler posts one per admitted start, after the copied item has
    /// landed; the receiver goes to the region once through
    /// [`TerrainFrame::remote_load_inbox`].
    pub(super) remote_load_tx: tokio::sync::mpsc::Sender<crate::remote_load::RemoteLoadRez>,
    /// The script thread's run-time state (Q510): the shared clock
    /// [`ScriptThread::set_region_clock`] freezes and the per-session
    /// run-time marks the thread publishes, which the Time row's scene
    /// calls are answered from — the thread is blocked inside the call, so
    /// the frame computes the answer from what the thread published (D181).
    /// `None` until the worker starts the thread, and `None` after a thread
    /// that failed to start: its scene calls are refused as every scene
    /// call of a thread without a bridge is.
    pub(super) script_runtime: Option<Arc<SharedRuntime>>,
    /// The zone `llGetWallclock` reports in: `GetWallclockTimeZone` from
    /// `[InWorldz.Phlox]`, else the same key from `[YEngine]`, resolved once
    /// at open (`LSLSystemAPI.cs` 1895-1910 at Pin10). `None` is UTC — the
    /// key absent, or an unknown id, which the pin answers with its warning
    /// (`WallclockZone.cs` 38-40) logged here at open.
    pub(super) wallclock_zone: Option<WallclockZone>,
    /// The wall-clock verification cell (Q510): a fixed instant, Unix
    /// nanos, the four "now" getters read when a test injects one — the
    /// pin's `WallclockUtcNow` seam (`LSLSystemAPI.cs` 1886) — and `None`
    /// reads the host clock. Shared with [`TerrainFrame::wall_override`],
    /// as `time_dilation` is shared with the region.
    pub(super) wall_override: Arc<Mutex<Option<i64>>>,
    /// The collision-sound clock cell (Q611): a fixed millisecond instant
    /// [`Scene::collision_now_ms`] reads when a test injects one, and `None`
    /// reads the scene clock. The pin reads two boot-based clocks through
    /// this behaviour — `Util.GetTimeStampMS` for the group windows and
    /// `Util.EnvironmentTickCount` for the part window — and one millisecond
    /// clock feeds both, the tick mask and the subtract rule
    /// ([`crate::collision_sounds`]) reproducing the pin's arithmetic on it.
    /// Shared with [`TerrainFrame::collision_clock`] the way
    /// `wall_override` is; the frame never writes it from the handle side.
    pub(super) collision_clock: Arc<Mutex<Option<i64>>>,
    /// The attached-sound seam's record sink (Q612's first-pass review,
    /// check 4): the six arguments [`Self::send_sound`]'s attached branch
    /// passes to [`Self::play_attached_sound`], recorded by the seam's
    /// test-only write so [`TerrainFrame::attached_sound_seam_records`] can
    /// pin them — the record is the call site's proof for `position`, which
    /// the ported body never reads and the wire never carries (Q613). The
    /// same [`Arc`] the frame's handle holds, as `wall_override` is shared.
    /// Tests only: the production build carries no field and no write, so
    /// nothing bounds the sink from outside — its bound is the test's own
    /// post count.
    #[cfg(test)]
    pub(super) attached_seam: Arc<Mutex<Vec<AttachedSoundSeamRecord>>>,
    /// The land-sale seam's record sink (Q713's first-pass review, check 4):
    /// the ordered [`SaleSeamRecord`]s the three test-only writes push —
    /// [`Self::buy_sell_object`]'s entry, the overlay chunks
    /// [`Self::send_parcel_overlay`] sends and the parcel elements
    /// [`Self::emit_parcel`] sends — so the sale's arguments and the sends'
    /// positions ride one channel a test can read, the frame side of the one
    /// the rig records the pin's on. A test installs it through the record
    /// sink it holds; `None` carries nothing, and the production build
    /// carries neither the field nor a write. As with `attached_seam`,
    /// nothing bounds the record from outside — its bound is the test's own
    /// post count.
    #[cfg(test)]
    pub(super) sale_seam: Option<Arc<Mutex<Vec<SaleSeamRecord>>>>,
    /// The target walk's hold (Q466's replay seam): `true` keeps
    /// [`Scene::check_targets`] out of the tick, so a replay raises the walk by
    /// hand through `Request::TargetWalk` the way the pin's own harness does —
    /// `YEngineTargetsStateChangeTests.cs` 133, 147 and 179 call
    /// `SceneObjectGroup.CheckAtTargets` itself. The pin's oracle harness never
    /// runs `Scene.Update`, so its recordings carry the posts one raise
    /// answers; Ferroan's frame loop does run, and an automatic walk at every
    /// tick would post to the same 64-deep queues the hand raise fills.
    /// Tests only, as the two seams above are: the production build carries no
    /// field and no gate, and the walk runs every tick.
    #[cfg(test)]
    pub(super) targets_walk_held: bool,
    /// `WindModule` for this region (`[Wind]` and `[Weather]`), built from the
    /// region ini at open and ticked with the frame. The frame thread owns it.
    pub(super) wind: crate::wind::WindModule,
    /// The cast-refusal log's throttle state, by the session that made the
    /// call (Q471): the pin's `CountRefusedCastRay` counters
    /// (`LSLSystemAPI.cs` 17743-17764 at Pin10), which bound the log a
    /// script casting in a loop can force to one line per script per
    /// `CastRayRefusedLineIntervalMs`. Shared with [`TerrainFrame`] for the
    /// tests' read side, as `wall_override` is, and bounded by
    /// [`CAST_REFUSED_LOGS`] (`script.cast-refused-logs`): the pin's counters
    /// die with their script's API object and the frame's map has no such
    /// owner, so a past-the-bound session clears the state rather than let
    /// retired sessions accumulate.
    pub(super) cast_refused_logs: Arc<Mutex<HashMap<SessionId, CastRefusedLog>>>,
    /// The region's rolling-hour return charge (Q456): the pin's
    /// `ReturnThrottle`, which `ConditionalWeakTable<Scene, ReturnThrottle>`
    /// keys by the scene (`LSLSystemAPI.cs` 14662-14668, 14687 at Pin10), so
    /// it lives and dies with this region exactly as the pin's does. The two
    /// scripted returns charge it through
    /// [`crate::frame::scene_return_objects::Scene::return_groups_to_owners`];
    /// nothing else reads it, and the parcel return and the autoreturn sweep
    /// Q657 and Q707 built do not charge it — the pin's throttle is the
    /// Phlox API's own, reached only from these two bodies.
    pub(super) return_throttle: Mutex<crate::frame::scene_return_objects::ReturnThrottle>,
    /// Who writes an avatar's position on this frame (Q153c). Decided once when
    /// the scene opens, from the region's ini and from nothing that changes
    /// later, so the stand-in and the character cannot both write one presence:
    /// the owner says whether the character leg runs at all, and the seats say
    /// which presence it runs for. `run` never re-resolves it.
    pub(super) pose_owner: super::character::PoseOwner,
    /// The characters this region's frame thread holds, by the presence that
    /// owns each — the frame thread's half of `JoltScene._avatars`
    /// (`JoltScene.cs` 1196-1197), and empty on every frame the stand-in owns.
    /// Bounded by [`Self::presences`]: a seat is inserted for a stepping
    /// presence, and only the post's answer lets one go, either arm.
    pub(super) characters: HashMap<Uuid, super::character::CharacterSeat>,
    /// The region's extent in metres, which `KeepInRegion` clamps an arrived
    /// pose to (`JoltCharacter.cs` 221-234) and the stand-in's border fail reads.
    /// Set once from the heightmap when the frame thread starts, because `run`
    /// never replaces its map; the default extent stands for a region with no
    /// terrain, as [`crate::walk::DEFAULT_EXTENT`] does for the stand-in.
    pub(super) character_extent: (f32, f32),
    /// Whether this region writes the per-step physics record (Q909, row
    /// P3.15j). Resolved once when the scene opens from `[Startup]
    /// PhysicsStepLog` on the region's own ini, and false on every frame that
    /// did not open from one, so the record is a diagnostic and not a behaviour:
    /// nothing reads it back and no field of a pose depends on it. The live
    /// harness writes the key into both regions' ini for the physics course and
    /// into no other run's, which is what makes the two sides' logs comparable.
    pub(super) physics_step_log: bool,
    /// How many character drains [`super::character::apply`] has run, which is
    /// the `step=` number each record line carries. Counted on every drain that
    /// carried a character state and not on every call, so a frame whose answer
    /// was only a collision plane spends no number and every line of one drain
    /// carries the same one; and counted whether or not the record is on, so the
    /// number a switched-on run starts at is the number of drains this region
    /// ran before it, and a reader pairing two sides' logs is pairing two
    /// regions' own counts and not one shared clock. Bounded by nothing because
    /// nothing comes from outside: it is a `u64` of drain-rate increments on one
    /// region's lifetime, and it wraps rather than panicking so a diagnostic
    /// cannot be the reason a frame stops.
    pub(super) physics_steps: u64,
}

/// One agent's deferred appearance broadcast and row write
/// (`m_sendqueue` / `m_savequeue`). An instant of `None` has fired or was never
/// queued; `QueueAppearanceSend` overwrites `send`, `QueueAppearanceSave` sets
/// `save` only when something changed.
#[derive(Clone, Copy, Debug)]
pub(super) struct AppearanceTiming {
    pub(super) send: Option<Instant>,
    pub(super) save: Option<Instant>,
}

/// One `script.rez-requests` slot. Dropping it, when the frame has handled
/// the request or the channel is gone, frees the slot. `pub(crate)`: the
/// `Request::RezScript` variant carries it, and the request enum is
/// crate-visible for the simulator-data lane body's facts request (Q460).
pub(crate) struct RezTicket(Arc<AtomicUsize>);

impl RezTicket {
    /// Take a slot, or refuse and report when [`REZ_REQUESTS`] are waiting.
    pub(super) fn take(waiting: &Arc<AtomicUsize>) -> Option<Self> {
        let held = waiting.fetch_add(1, Ordering::AcqRel);
        if held < REZ_REQUESTS {
            return Some(Self(Arc::clone(waiting)));
        }
        waiting.fetch_sub(1, Ordering::AcqRel);
        refuse(
            SCRIPT_REZ_REQUESTS,
            Kind::Hard,
            REZ_REQUESTS as u64,
            held as u64 + 1,
            "script rez",
        );
        None
    }
}

impl Drop for RezTicket {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Q451: a parked `llTransferOwnership` whose TAKE or COPY leg is on the
/// region's copy worker. The pin's `CopyToInventory` (10642) is synchronous,
/// so its body holds the items' answer before it decides anything; Ferroan's
/// copy runs on another thread, and the frame holds the lane's reply until the
/// worker reports the verdict. A TAKE then deletes the group and ends the
/// caller's scripts (10650) before the reply goes out, so the session that
/// made the call cannot run the statement after it.
pub(super) struct PendingTransfer {
    /// The group the call parked on, which a successful TAKE deletes when the
    /// verdict lands. The map's key is the call's own identifier and not this,
    /// so two calls on one root each carry their own.
    pub(super) root: u32,
    /// The script's own inventory item: the session the pin's two failure
    /// shouts (10638, 10647) post to.
    pub(super) item: Uuid,
    /// Whether the leg is the TAKE, which deletes the group once the copy ran
    /// and ends the caller's scripts with it. A COPY leaves the group in the
    /// region under its own owner either way.
    pub(super) take: bool,
    /// Whether the verdict has already run the delete, so that what is left
    /// holding the answer is the script thread's command queue and nothing
    /// else. False while the copy worker's verdict is still out: the frame
    /// loop's retry ([`Scene::publish_deferred_transfers`]) reads this to tell
    /// a teardown it can finish from a call still parked on the region, and
    /// publishing the second would answer the call before its copy ran.
    pub(super) deleted: bool,
    /// The lane's reply: the pin's answer code.
    pub(super) reply: Sender<i32>,
}

/// One `region.take-jobs` slot. The frame reserves it before it snapshots any
/// admitted group, so a call the queue refuses allocates nothing. Dropping it
/// — the call sent nothing, or the queue dropped the job — frees the slot;
/// [`TakeSlot::keep`] hands it to the queued job, whose
/// [`crate::take::TakeInbox`] frees it when the copy worker takes the job.
pub(super) struct TakeSlot(Option<Arc<AtomicUsize>>);

impl TakeSlot {
    /// Take a slot, or refuse and report when [`TAKE_JOBS`] jobs are already
    /// accepted and untaken.
    pub(super) fn take(waiting: &Arc<AtomicUsize>) -> Option<Self> {
        let held = waiting.fetch_add(1, Ordering::AcqRel);
        if held < TAKE_JOBS {
            return Some(Self(Some(Arc::clone(waiting))));
        }
        waiting.fetch_sub(1, Ordering::AcqRel);
        refuse(
            REGION_TAKE_JOBS,
            Kind::Hard,
            TAKE_JOBS as u64,
            held as u64 + 1,
            "take",
        );
        None
    }

    /// Hand the slot to the queued job: the copy worker's inbox frees it on
    /// receipt, so the frame keeps nothing.
    pub(super) fn keep(mut self) {
        self.0 = None;
    }
}

impl Drop for TakeSlot {
    fn drop(&mut self) {
        if let Some(waiting) = self.0.as_ref() {
            waiting.fetch_sub(1, Ordering::AcqRel);
        }
    }
}

/// One attachment copy the frame named an item for and the region's copy worker
/// has not answered yet (Q512). The frame publishes the wear's item id as the
/// pin's 1205 does and holds the ground drop's delete here until the copy's own
/// reply says the inventory row is in, because the pin's copy is synchronous
/// (`AttachmentsModule.cs` 1198–1205) and its `DeleteItems` at 891 therefore
/// always follows its add, while Ferroan's two workers can cross. The entry
/// leaves on that reply, or on the copy worker's notice that the job made no
/// item and so will make no reply.
pub(super) struct AttachCopyWait {
    /// The wearer: the copy fills their inventory and their drop asked for the
    /// delete, so both halves of the hand-off name them.
    pub(super) agent: Uuid,
    /// True once a ground drop has asked for this item's delete while the copy
    /// was in flight, so the reply posts the delete instead of dropping it.
    pub(super) drop_asked: bool,
}

/// One deferred task-inventory operation of a seated circuit's queue (Q938).
/// The pin's per-circuit `JobEngine` is one engine per view (`LLClientView.cs`
/// 555) and every one of the four task-inventory handlers is registered on it
/// (8610-8613), so a drag out (288), a delete (287), a request (289) and an
/// update (286) of the same viewer share one serialized queue and one buffer.
/// Ferroan gives the frame thread that serialization for every packet and gives
/// the queue below to the two handlers whose work leaves the frame for the
/// region's inventory worker, and the two of them share it: a delete deferred
/// behind a drag re-runs against the row as the drag's completion left it, and a
/// drag deferred behind a delete likewise. `Remove` therefore carries no folder —
/// the pin reads the destination at `Scene.Inventory.cs` 1916 and not off the
/// packet, which carries only `LocalID` and `ItemID`.
pub(super) enum TaskWait {
    /// A `MoveTaskInventory` (288, Q915): the part's local id, the row's item id
    /// and the folder `AgentData.FolderID` named. Re-runs
    /// [`Scene::apply_move_task_inventory`].
    Move {
        local_id: u32,
        item_id: Uuid,
        folder: Uuid,
    },
    /// A `RemoveTaskInventory` (287, Q938): the part's local id and the row's
    /// item id. Re-runs [`Scene::apply_remove_task_inventory`].
    Remove { local_id: u32, item_id: Uuid },
}

/// One seated circuit's deferred task moves while an earlier move of theirs is
/// still out (Q915, and Q938's deletes beside them). The pin's per-circuit
/// `JobEngine` (`JobEngine.cs` 75, concurrency one) runs one `MoveTaskInventory`
/// handler to 2069's removal before the next queued packet's handler looks the row
/// up at 2098, so a second drag out of the same prim cannot build a second item
/// from a row the first has not yet taken. Ferroan posts the job to the region's
/// worker and the removal lands on a later frame turn, so the second drag is held
/// in `pending` and re-run, in arrival order, when the first's completion drains
/// it — the re-run finding the row gone and answering 2098-2106's silence, as the
/// pin's serialized handler would.
///
/// The entry is the queue of **one** circuit generation, and not of the agent
/// across its circuits (Q915's design, points 2 and 3): one agent holds at most one
/// entry, a generation that has been replaced or removed has none, and a drag that
/// arrives under any other generation is refused at admission rather than queued.
pub(super) struct TaskMoveWait {
    /// The admission generation of the circuit this queue belongs to — the `Uuid`
    /// the region's admission made for that circuit (`simulation.rs` 1279-1345),
    /// stamped into the 288 by the receiving circuit before the post leaves it
    /// (`circuit.rs`'s `HandleMoveTaskInventory` arm) and carried through to the
    /// frame, which compares it against the generation it seated. This is the pin's
    /// per-circuit `JobEngine` identity: closing a circuit stops its packet
    /// processor and disposes its waiting queue (`LLClientView.cs` 637,
    /// `JobEngine.cs` 107, 123, 221), so the queue of a generation that has closed
    /// or been replaced must not be drained by a completion of the circuit that is,
    /// and must not stand between the seated circuit's first drag and the bound.
    /// [`Scene::drain_queued_task_moves`] re-runs this queue only while the
    /// completion carries this same generation (point 4), and `frame.rs`'s `Pose`
    /// and `ViewChild` arms drop the entry the moment the seat moves to another.
    pub(super) generation: Uuid,
    /// True while one of this circuit's task-move jobs is out with the region's
    /// worker and the frame has not yet applied its completion. A drag that
    /// arrives while this is true is deferred into `pending` rather than admitted,
    /// because the row it names is still in the part until that completion removes
    /// it. Set only when the job's post actually landed: a post the channel refuses
    /// leaves no move out, so the next drag admits.
    pub(super) in_flight: bool,
    /// The operations this circuit deferred while `in_flight`, in arrival order,
    /// each a [`TaskWait`] naming the part's local id, the row's item id and — for
    /// a drag — the folder the packet named. They re-run their own handler, under
    /// this entry's own generation which the drain passes back, when the completion
    /// drains. No operation carries a circuit of its own: the whole queue belongs
    /// to one, so a seat change drops them all at once and a re-run cannot be
    /// attributed to a circuit other than the one that asked for it. Bounded by
    /// `TASK_MOVE_QUEUED`; an operation past the bound is refused and reported
    /// (`region.task-move-queued`), as the pin's queue is the circuit's own packet
    /// buffer and not a Ferroan one. The bound counts the queue and not the two
    /// handlers' worth of it: the pin's buffer holds packets of every kind and
    /// Ferroan's holds only the two that leave the frame, which is the narrower of
    /// the two and the one a viewer can reach.
    pub(super) pending: VecDeque<TaskWait>,
}

/// One `region.buy-jobs` slot, the [`TakeSlot`] pattern for the buy queue.
/// The frame reserves it before it snapshots a copy group or an item list,
/// so a refused caller allocates nothing. Dropping it — the block sent
/// nothing, or the queue dropped the job — frees the slot;
/// [`BuySlot::keep`] hands it to the queued job, whose
/// [`crate::buy::BuyInbox`] frees it when the buy worker takes the job.
pub(super) struct BuySlot(Option<Arc<AtomicUsize>>);

impl BuySlot {
    /// Take a slot, or refuse and report when [`BUY_JOBS`] jobs are already
    /// accepted and untaken.
    pub(super) fn take(waiting: &Arc<AtomicUsize>) -> Option<Self> {
        let held = waiting.fetch_add(1, Ordering::AcqRel);
        if held < BUY_JOBS {
            return Some(Self(Some(Arc::clone(waiting))));
        }
        waiting.fetch_sub(1, Ordering::AcqRel);
        refuse(
            REGION_BUY_JOBS,
            Kind::Hard,
            BUY_JOBS as u64,
            held as u64 + 1,
            "buy",
        );
        None
    }

    /// Hand the slot to the queued job: the buy worker's inbox frees it on
    /// receipt, so the frame keeps nothing.
    pub(super) fn keep(mut self) {
        self.0 = None;
    }
}

impl Drop for BuySlot {
    fn drop(&mut self) {
        if let Some(waiting) = self.0.as_ref() {
            waiting.fetch_sub(1, Ordering::AcqRel);
        }
    }
}

/// One `region.set-home-jobs` slot, the [`BuySlot`] pattern for the set-home
/// queue (Q658b). The frame reserves it after the parcel lookup and the
/// telehub test at the request's position, so a request the pin turns away
/// allocates nothing and spends no slot. Dropping it — the request refused, or
/// the queue dropped the job — frees the slot;
/// [`SetHomeSlot::keep`] hands it to the queued job, whose
/// [`crate::set_home::SetHomeInbox`] frees it when the set-home worker takes
/// the job.
pub(super) struct SetHomeSlot(Option<Arc<AtomicUsize>>);

impl SetHomeSlot {
    /// Take a slot, or refuse and report when [`SET_HOME_JOBS`] requests are
    /// already accepted and untaken.
    pub(super) fn take(waiting: &Arc<AtomicUsize>) -> Option<Self> {
        let held = waiting.fetch_add(1, Ordering::AcqRel);
        if held < SET_HOME_JOBS {
            return Some(Self(Some(Arc::clone(waiting))));
        }
        waiting.fetch_sub(1, Ordering::AcqRel);
        refuse(
            REGION_SET_HOME_JOBS,
            Kind::Hard,
            SET_HOME_JOBS as u64,
            held as u64 + 1,
            "set home",
        );
        None
    }

    /// Hand the slot to the queued job: the set-home worker's inbox frees it on
    /// receipt, so the frame keeps nothing.
    pub(super) fn keep(mut self) {
        self.0 = None;
    }
}

impl Drop for SetHomeSlot {
    fn drop(&mut self) {
        if let Some(waiting) = self.0.as_ref() {
            waiting.fetch_sub(1, Ordering::AcqRel);
        }
    }
}

/// One `region.notecard-fetch-jobs` slot, the [`BuySlot`] pattern for the
/// notecard queue (Q375). The frame reserves it before it queues the fetch
/// job, so a refused read allocates nothing. Dropping it — the job sent
/// nothing, or the queue dropped the job — frees the slot;
/// [`NotecardSlot::keep`] hands it to the queued job, whose region-side
/// notecard worker's inbox frees it on receipt.
pub(super) struct NotecardSlot(Option<Arc<AtomicUsize>>);

impl NotecardSlot {
    /// Take a slot, or refuse and report when [`NOTECARD_JOBS`] jobs are
    /// already accepted and untaken.
    pub(super) fn take(waiting: &Arc<AtomicUsize>) -> Option<Self> {
        let held = waiting.fetch_add(1, Ordering::AcqRel);
        if held < NOTECARD_JOBS {
            return Some(Self(Some(Arc::clone(waiting))));
        }
        waiting.fetch_sub(1, Ordering::AcqRel);
        refuse(
            REGION_NOTECARD_FETCH_JOBS,
            Kind::Hard,
            NOTECARD_JOBS as u64,
            held as u64 + 1,
            "notecard-fetch",
        );
        None
    }

    /// Hand the slot to the queued job: the notecard worker's inbox frees it
    /// on receipt, so the frame keeps nothing.
    pub(super) fn keep(mut self) {
        self.0 = None;
    }
}

impl Drop for NotecardSlot {
    fn drop(&mut self) {
        if let Some(waiting) = self.0.as_ref() {
            waiting.fetch_sub(1, Ordering::AcqRel);
        }
    }
}

/// The figure one viewer's `transfer.inflight` bound keeps, (Q939). It is taken
/// per request before the shared queue slot and released when the read lands or
/// the queue refuses it, so it counts reads **open** and not requests seen, and
/// it is not a rate.
///
/// `transfer.bytes` is **not** here. It is the bytes of transfer answer the
/// viewer's feed still carries, charged as a chunk is queued and given back as
/// the circuit takes it, and the queue is the only place that knows what has
/// left (`crates/ferroan-scene/src/avatars.rs` 1025-1195,
/// `docs/limits/transfer.bytes.md`). A figure kept here instead would be a
/// session total: it never comes down, so a viewer who opens 128 notecards and
/// reads every one of them is refused the 129th, with silence, forever.
///
/// The pin has neither figure. It spawns a thread per gated request
/// (10203-10207) with no bound on how many a viewer may hold open, and it reads
/// an asset of any size `m_assetService.Get` will return. Both are the
/// residual the two rows name.
#[derive(Debug, Default)]
pub(super) struct TransferTally {
    /// Reads this viewer holds open, `transfer.inflight`.
    pub(super) inflight: usize,
}

/// One `region.transfer-jobs` slot, the [`NotecardSlot`] pattern for the
/// transfer queue (Q939). The frame reserves it after the viewer's own
/// `transfer.inflight` slot and before it queues the job, so a viewer refused
/// at either bound spends neither and allocates nothing. Dropping it — the job
/// sent nothing, or the queue dropped the job — frees the slot;
/// [`TransferSlot::keep`] hands it to the queued job, whose region-side
/// transfer worker's inbox frees it on receipt.
pub(super) struct TransferSlot(Option<Arc<AtomicUsize>>);

impl TransferSlot {
    /// Take a slot, or refuse and report when [`TRANSFER_JOBS`] jobs are
    /// already accepted and untaken.
    pub(super) fn take(waiting: &Arc<AtomicUsize>) -> Option<Self> {
        let held = waiting.fetch_add(1, Ordering::AcqRel);
        if held < TRANSFER_JOBS {
            return Some(Self(Some(Arc::clone(waiting))));
        }
        waiting.fetch_sub(1, Ordering::AcqRel);
        refuse(
            REGION_TRANSFER_JOBS,
            Kind::Hard,
            TRANSFER_JOBS as u64,
            held as u64 + 1,
            "transfer",
        );
        None
    }

    /// Hand the slot to the queued job: the transfer worker's inbox frees it on
    /// receipt, so the frame keeps nothing.
    pub(super) fn keep(mut self) {
        self.0 = None;
    }
}

impl Drop for TransferSlot {
    fn drop(&mut self) {
        if let Some(waiting) = self.0.as_ref() {
            waiting.fetch_sub(1, Ordering::AcqRel);
        }
    }
}

/// The script thread, the stats reporter's shared sums, and its timer.
/// `llGetRegionFPS` reads the unrounded FPS of the last closed interval, and
/// `llGetRegionTimeDilation` reads the physics dilation of the last frame.
/// The frame does not compute a second dilation.
pub(super) struct FrameScriptClock {
    /// The reporter's timer. It holds its own handle on the script thread.
    pub(super) reporter: Option<Reporter>,
    pub(super) thread: Option<Arc<ScriptThread>>,
    pub(super) stats: Arc<Mutex<StatsShared>>,
    /// `RegionInfo.RegionLocX` and `RegionLocY`, installed by the region.
    pub(super) location: [u32; 2],
    /// The region's saved-script store (Q802), installed by the region
    /// before the first start: the run loop's exit hook writes the stop's
    /// save here, and the next start's walk reads the entries back through
    /// the frame. `None` when the region runs no store — the frame's own
    /// tests and any start that holds scripts without a restart — and the
    /// exit hook then saves nowhere.
    pub(super) store: Option<Arc<ScriptStore>>,
}

impl FrameScriptClock {
    pub(super) fn idle() -> Self {
        Self {
            reporter: None,
            thread: None,
            stats: Arc::new(Mutex::new(StatsShared::new(
                statistics_fps_factor(true, FRAME_TIME),
                Instant::now(),
            ))),
            location: [0, 0],
            store: None,
        }
    }
}

/// The scene-call bridge the region frame installs on the script thread at
/// startup (Q432c): every call a script makes inline goes on the frame's own
/// request channel and the answer comes back on the script thread's wait —
/// the `object_say` shape, run from the other side. One call is in flight:
/// the script thread is one, so a second concurrent caller is a misuse the
/// bridge refuses rather than queues, the one-in-flight rule
/// (`TerrainError::SayInFlight`) states for the object say. The refusal
/// answers `Failed`, which stops the script with the text the way the pin's
/// kill stops it; a frame that stopped answers the same.
pub(super) struct FrameBridge {
    pub(super) tx: Sender<Request>,
    pub(super) in_flight: AtomicBool,
}

impl SceneBridge for FrameBridge {
    fn call(&self, call: SceneCall) -> SceneAnswer {
        if self.in_flight.swap(true, Ordering::AcqRel) {
            return SceneAnswer::Failed("a scene call is already in flight".into());
        }
        let answer = self.deliver(call);
        self.in_flight.store(false, Ordering::Release);
        answer
    }

    fn release_listens(&self, item: Option<Uuid>, forget: bool) {
        self.deliver_release(item, forget);
    }

    fn end_permissions(&self, owner: SceneOwner, item: Option<Uuid>) {
        self.deliver_end_permissions(owner, item);
    }

    fn release_controls(&self, item: Option<Uuid>) {
        self.deliver_controls_release(item);
    }

    fn retake_controls(&self, owner: SceneOwner, item: Option<Uuid>) {
        self.deliver_controls_retake(owner, item);
    }

    fn set_item_running(&self, local: Option<u32>, item: Uuid, running: bool) {
        self.deliver_set_item_running(local, item, running);
    }
}

/// The scene-call refusal for a session with no run-time mark (Q510): the
/// thread's admission and retirement rules make the shape unreachable —
/// every session whose scene calls reach the frame holds a mark — so the
/// frame refuses the internal mismatch rather than answer a guess from.
/// The refusal stops the script with its text, as a scene refusal does.
pub(super) const NO_RUNTIME_MARK: &str = "the calling session holds no run-time mark";

impl FrameBridge {
    /// One call on the frame's request channel, blocked for the answer. The
    /// frame answers every request on its own loop and never waits on the
    /// script thread while a scene call is in flight (the fresh-start,
    /// derez and clock handlers answer by completion, Q432c), so the wait
    /// ends: an answer, or the frame's drop of the reply when it stopped.
    pub(super) fn deliver(&self, call: SceneCall) -> SceneAnswer {
        let (reply_tx, reply_rx) = mpsc::channel();
        if self
            .tx
            .send(Request::ScriptScene {
                call,
                reply: reply_tx,
            })
            .is_err()
        {
            return SceneAnswer::Failed("the region frame has stopped".into());
        }
        match reply_rx.recv() {
            Ok(answer) => answer,
            Err(_) => {
                SceneAnswer::Failed("the frame dropped the scene call without an answer".into())
            }
        }
    }

    /// One listen release on the frame's request channel, blocked until it has
    /// landed (Q366's review FIX). The wait is what makes the drive's ordering a
    /// fact rather than an argument about the channel: the frame applies the
    /// release here, on the thread that owns the registrations, and answers, so
    /// the drive's next slice arms the fresh state's listens against an empty
    /// item.
    ///
    /// A closed channel or a dropped reply is not an answer the script can act
    /// on and not a failure the script caused: both mean the frame has stopped,
    /// the region is closing and the session goes with it, so there is no
    /// manager left to release from. The pin's release cannot fail and its
    /// script carries on either way (`PhloxListenManager.Remove` 415–423 and
    /// `Forget` 429–439 return void), so this returns nothing and reports
    /// nothing. It takes no part in the one-in-flight rule [`SceneBridge::call`]
    /// keeps: the release is the same thread's, made between two of its own
    /// calls and never beside one.
    pub(super) fn deliver_release(&self, item: Option<Uuid>, forget: bool) {
        let (reply_tx, reply_rx) = mpsc::channel();
        if self
            .tx
            .send(Request::ListenRelease {
                item,
                forget,
                reply: reply_tx,
            })
            .is_err()
        {
            return;
        }
        let _ = reply_rx.recv();
    }

    /// One permission end on the frame's request channel, blocked until it has
    /// landed (Q809's review FIX). The shape is [`Self::deliver_release`]'s and
    /// for the same reason: the grant, the open question and the control
    /// registrations are scene state the frame thread owns alone (D39), and the
    /// reset's ordering is a fact rather than an argument about the channel only
    /// once the script thread has waited for the answer — the drive's next slice
    /// runs the fresh `state_entry`, whose own `llGetPermissions` has to read the
    /// zeroed grant.
    ///
    /// It takes no part in the one-in-flight rule [`SceneBridge::call`] keeps,
    /// for the reason that rule's refusal states: the end is the same thread's,
    /// made between two of its own calls and never beside one, the drive's reset
    /// arm running it straight after the listen release above.
    ///
    /// A closed channel or a dropped reply means the frame has stopped and the
    /// region is closing, as it does for the release: there is no grant left to
    /// end and no manager to end it from, so this returns nothing and reports
    /// nothing. The pin's `EndPermissions` answers void too.
    pub(super) fn deliver_end_permissions(&self, owner: SceneOwner, item: Option<Uuid>) {
        let (reply_tx, reply_rx) = mpsc::channel();
        if self
            .tx
            .send(Request::PermsEnd {
                owner,
                item,
                reply: reply_tx,
            })
            .is_err()
        {
            return;
        }
        let _ = reply_rx.recv();
    }

    /// One control release on the frame's request channel, blocked until it has
    /// landed (Q799's review FIX 3). The shape is [`Self::deliver_release`]'s and
    /// the reason is the holder's registration and the ignore union being scene
    /// state the frame thread owns alone (D39); the wait is also what keeps a
    /// stop and a start in the same tick in the pin's order, the release landing
    /// before the retake that reads the record it kept.
    ///
    /// Unlike the permission end above this leaves the grant alone: the pin's
    /// `ReleaseControlsOnUnload` unregisters and keeps `MiscAttributes[Control]`,
    /// and dropping either the words or the permission would make the start's
    /// retake take nothing.
    ///
    /// It takes no part in the one-in-flight rule [`SceneBridge::call`] keeps,
    /// for the reason that rule's refusal states. A closed channel or a dropped
    /// reply means the frame has stopped and the region is closing, so this
    /// returns nothing and reports nothing, as [`Self::deliver_release`] does; the
    /// pin's `ReleaseControlsOnUnload` answers void too.
    pub(super) fn deliver_controls_release(&self, item: Option<Uuid>) {
        let (reply_tx, reply_rx) = mpsc::channel();
        if self
            .tx
            .send(Request::ControlsRelease {
                item,
                reply: reply_tx,
            })
            .is_err()
        {
            return;
        }
        let _ = reply_rx.recv();
    }

    /// One control retake on the frame's request channel, blocked until it has
    /// landed (Q799's review FIX 3): the words the stop's release kept, taken
    /// again for the started script. Everything above applies, the record and the
    /// grant's gates being the two things the frame reads here.
    pub(super) fn deliver_controls_retake(&self, owner: SceneOwner, item: Option<Uuid>) {
        let (reply_tx, reply_rx) = mpsc::channel();
        if self
            .tx
            .send(Request::ControlsRetake {
                owner,
                item,
                reply: reply_tx,
            })
            .is_err()
        {
            return;
        }
        let _ = reply_rx.recv();
    }

    /// One running-flag write on the frame's request channel, blocked until it
    /// has landed (Q878). Everything above applies and for the same reason: the
    /// item's row is scene state the frame thread owns alone (D39), and the
    /// wait is also what makes the act's own ordering a fact — a save the act
    /// raises behind it (`StateManager.ScriptChanged`, which the pin calls at
    /// `PhloxExecutionScheduler.cs` 3469 after the write at 3463) reads the
    /// flag the act wrote and not the one it is about to write.
    ///
    /// It takes no part in the one-in-flight rule [`SceneBridge::call`] keeps,
    /// for the reason that rule's refusal states. A closed channel or a dropped
    /// reply means the frame has stopped and the region is closing, so this
    /// returns nothing and reports nothing, as [`Self::deliver_release`] does;
    /// the pin's `SetItemRunningFlag` answers void too (1000-1008).
    pub(super) fn deliver_set_item_running(&self, local: Option<u32>, item: Uuid, running: bool) {
        let (reply_tx, reply_rx) = mpsc::channel();
        if self
            .tx
            .send(Request::SetItemRunningFlag {
                local,
                item,
                running,
                reply: reply_tx,
            })
            .is_err()
        {
            return;
        }
        let _ = reply_rx.recv();
    }
}

impl Scene {
    /// The frame thread's half of the departure retention (Q917 finding 6): mark
    /// the entry with the count the hand-over raised, or take it with the viewer,
    /// and take it again if the worker's tail settled in the gap.
    ///
    /// `in_flight` is the count read *before* the mark, because the read and the
    /// mark are two locks and the worker's tail is the mirror image of this — it
    /// lowers the count, reads it back, and only then calls `settled`. A last
    /// settle landing between the two therefore finds no mark to take, and the
    /// mark lands on an entry whose count has already reached zero: nothing will
    /// ever call `settled` for that agent again, so the entry stands retained with
    /// no write in flight until that agent logs in again and `seed` replaces it.
    /// That is an entry the retention's own bound does not cover —
    /// `region.appearance-saves` holds 64 jobs and the invariant is one retained
    /// entry per queued job — so the count is read a second time once the mark is
    /// on, and an entry whose write has already settled goes here. One whose
    /// settle is still to come is left for `settled` to take.
    ///
    /// The count is a parameter and not read here because the two locks are never
    /// apart from outside `answer`, and the interleaving this closes has to be
    /// driven.
    ///
    /// The method is defined here and not beside `answer`, its only caller, for
    /// the two reasons this file's own header gives for the split: both fields it
    /// reads are `Scene`'s and declared here, and `frame.rs` is cited by line from
    /// entries and guides across the tree, where an item inserted above those
    /// lines moves every one of them. Appending to the end of this file moves
    /// none.
    pub(super) fn take_or_hold_departed_outfit(&self, agent: Uuid, in_flight: bool) {
        self.now_wearing.depart(agent, in_flight);
        if in_flight && self.pending_writes.queued(agent) == 0 {
            self.now_wearing.depart(agent, false);
        }
    }
}
