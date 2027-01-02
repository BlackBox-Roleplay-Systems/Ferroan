// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The inbound queue and its application: the posts the region's
//! workers and its circuits queue, the match that applies one to the
//! scene, a presence's attachment list and the avatar body state the
//! frame steps.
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
//! descendants, and no one else. The measurement behind the split and
//! the rest of the map are in
//! [docs/found/Q795.md](../../../../docs/found/Q795.md).

use super::*;

/// Posts with no answer. These share the bounded inbound queue.
pub(super) enum Inbound {
    /// The avatar is away, or has come back, for the physics tick.
    Child {
        agent: Uuid,
        child: bool,
    },
    /// `EventManager.OnStartScript` for one prim (Q571b): the frame runs
    /// [`Scene::script_started`], the broadcast's two subscribers — the
    /// engine's general enable and `AttachmentsModule.OnScriptStarted`
    /// (290–295). The pin's attachments handler takes the item id beside the
    /// local id and never reads it; Q846 supplies the item id from the
    /// viewer's `SetScriptRunning`, which is one of the trigger sites Q571b
    /// left to a later row, and the engine half reads it.
    ScriptStarted {
        local_id: u32,
        item_id: Uuid,
    },
    /// `EventManager.OnStopScript` for one prim (Q571b): the frame runs
    /// [`Scene::script_stopped`], whose attachments half is
    /// `AttachmentsModule.OnScriptStopped` (297–309), behind the wearer's
    /// active-client check. As [`Self::ScriptStarted`], the item id rides from
    /// Q846's `SetScriptRunning` and the engine half reads it.
    ScriptStopped {
        local_id: u32,
        item_id: Uuid,
    },
    /// `GetScriptRunning` (243), the viewer's Running checkbox asking (Q846).
    /// The circuit's authenticated agent is the actor and not the packet's,
    /// which carries no `AgentData` at all. The body is
    /// [`Scene::get_script_running`] in `scene_script_control`.
    GetScriptRunning {
        agent: Uuid,
        object_id: Uuid,
        item_id: Uuid,
    },
    /// `SetScriptRunning` (245), the viewer's Running checkbox written (Q846).
    /// The packet's own `AgentData` is carried and not read, as at the pin;
    /// the body is [`Scene::set_script_running`] in `scene_script_control`.
    SetScriptRunning {
        agent: Uuid,
        object_id: Uuid,
        item_id: Uuid,
        running: bool,
    },
    /// `ForceScriptControlRelease` (192), the viewer's "Release Keys" button
    /// (Q930). The packet's own `AgentData` is carried and not read, as at the
    /// pin, whose handler takes the packet as `_` and acts on the client's own
    /// agent (`LLClientView.cs` 9614-9617); the body is
    /// [`Scene::force_script_control_release`] in `scene_force_release`, which
    /// runs `ScenePresence.HandleForceReleaseControls` (6542-6576).
    ForceScriptControlRelease {
        agent: Uuid,
    },
    /// `ScriptReset` (246), the script editor's reset (Q846). As
    /// [`Self::SetScriptRunning`], the packet's `AgentData` is carried and not
    /// read; the body is [`Scene::reset_script`] in `scene_script_control`.
    ScriptReset {
        agent: Uuid,
        object_id: Uuid,
        item_id: Uuid,
    },
    /// A permission question the granter's viewer answered (Q809, P4.12a): the
    /// `ScriptAnswerYes` (132) the circuit decoded, carrying the task and item
    /// ids and the `Questions` word, with the answering agent the circuit's
    /// authenticated one and not the packet's own `AgentData`, which the pin
    /// never reads (`LLClientView.cs` 10121-10125 at Pin10). The frame matches
    /// the three against the question it holds for that item and writes the
    /// grant; one post, no answer, as the pin's handler is void.
    ScriptAnswer {
        agent: Uuid,
        task_id: Uuid,
        item_id: Uuid,
        questions: i32,
    },
    Agent {
        agent: Uuid,
        update: MotionUpdate,
    },
    /// `AgentAnimation`: each block's id and `StartAnim`, in packet order.
    Animations {
        agent: Uuid,
        changes: Vec<(Uuid, bool)>,
    },
    AlwaysRun {
        agent: Uuid,
        always_run: bool,
    },
    /// The region's own crossing state for one avatar, raised when the hop
    /// starts and cleared when it settles (Q511c). Neither event is a viewer's
    /// packet: the pin raises `IsInTransit` inside
    /// `EntityTransferModule.DoTeleportInternal` (926) at 1007 and clears it at
    /// every exit of that transfer (1103-1494), and `osLocalTeleportAgent` reads
    /// the flag at `LSLSystemAPI.cs` 13127 in the window between the two. A
    /// viewer that stops moving leaves that window open, so the word cannot ride
    /// the movement update alone. (The citation here named
    /// `TeleportAgentWithinRegion` until Q762: that method at 703 is the
    /// within-region path and never writes either word.)
    ///
    /// `local_transit` is `ScenePresence.IsInLocalTransit` (1137), the second
    /// half of the guard `BunchOfCaps.GroupMemberData` reads at 2188-2189 and
    /// the only reader the frame has of that word (Q762). The two travel on one
    /// post because 1006-1007 is the only raise that can separate them, and the
    /// writers after it either set both (`Cross`, 1851-1852) or clear
    /// `IsInTransit` alone and leave `IsInLocalTransit` where that raise put it
    /// (1866, 2164, and the settle paths). A guard needs `IsInTransit` to hold
    /// before the second word is read at all, so the two agree on every guard
    /// the frame has. A forwarded `AgentUpdate` carries `IsInTransit` and not
    /// this: the wire packet has no field for it, and the pin's
    /// `HandleAgentUpdate` reads the flag off the presence, not off the update
    /// (8833-8835).
    InTransit {
        agent: Uuid,
        transit: bool,
        local_transit: bool,
    },
    /// `LLClientView.SendAgentDataUpdate` (3164-3168) caching the active group
    /// into `m_activeGroupID` on its way out (Q762). The region posts this when
    /// it builds a (386) for the agent, and the cap's zero-id fallback at
    /// `BunchOfCaps.cs` 2210 reads it back through [`Seat::active_group`]. The
    /// value is the store's active membership's group and `Uuid::nil()` when the
    /// store holds none, which is what `SendDataUpdate` computes before it calls
    /// the send (`GroupsModule.cs` 1658-1672). A missing avatar is left alone, as
    /// the pin's `agentid.Equals(m_agentId)` test leaves a different agent's
    /// cache alone.
    ActiveGroup {
        agent: Uuid,
        group: Uuid,
    },
    /// `AgentSetAppearance`: the visual parameters, baked texture entry and size
    /// the viewer asks for. Applied to the look, then the deferred broadcast and
    /// row write are queued.
    Appearance {
        agent: Uuid,
        input: SetAppearanceInput,
    },
    /// `AgentIsNowWearing`: the outfit the viewer says it is wearing, one row
    /// per `WearableData` entry in packet order. Folded into the stored rows the
    /// region seeded, then the deferred row write is queued when the fold moved
    /// anything (Q917).
    NowWearing {
        agent: Uuid,
        rows: Vec<crate::now_wearing::Wearing>,
    },
    /// `RegionHandshakeReply`. `flags` is `RegionInfo.Flags`.
    HandshakeReply {
        agent: Uuid,
        flags: u32,
    },
    /// `RequestObjectPropertiesFamily`. The frame queues the root.
    PropertiesFamily {
        agent: Uuid,
        object_id: Uuid,
        request_flags: u32,
    },
    /// `ObjectSelect`. The frame queues a property reply for each live part.
    ObjectSelect {
        agent: Uuid,
        local_ids: Vec<u32>,
    },
    /// `DeRezObject` Delete. Owner, root, and not an attachment.
    /// `destination_id` is the packet's `DestinationID`, which a delete's
    /// folder decision reads twice (`CreateItemForObject` 813–818 and
    /// 869–871); a delete with no destination carries the zero uuid.
    DeRezDelete {
        agent: Uuid,
        destination_id: Uuid,
        local_ids: Vec<u32>,
    },
    /// `DeRezObject` Take or TakeCopy. `destination_id` is the packet's
    /// `DestinationID`; a take uses it as the item's folder when nonzero.
    DeRezTake {
        agent: Uuid,
        take_copy: bool,
        destination_id: Uuid,
        local_ids: Vec<u32>,
    },
    /// Replace `CanDeleteObject` inputs captured for this viewer.
    DeleteRights {
        agent: Uuid,
        rights: DeleteRights,
    },
    /// `ObjectAdd`. The frame places the prim and offers a full update.
    /// The next frame schedules one later full update for every viewer.
    ObjectAdd {
        agent: Uuid,
        request: RezRequest,
    },
    /// `ObjectName`. A later properties reply carries the text.
    ObjectName {
        agent: Uuid,
        edits: Vec<(u32, String)>,
    },
    /// `ParcelPropertiesUpdate` (Q647). The frame stores the edit's fields,
    /// sends the parcel's properties to every presence and re-sends the
    /// overlay when SoundLocal moved (`LandManagementModule.cs` 1648-1695).
    ParcelPropertiesUpdate {
        agent: Uuid,
        local_id: i32,
        args: crate::parcels::edit::LandUpdateArgs,
    },
    /// `LLClientView.SendParcelMediaUpdate` (Q661, 13081-13097): the
    /// `ParcelMediaUpdate` (420) for every root viewer stamped on `parcel`.
    /// The script row that calls it is P4.G10.5 (Q491),
    /// `llParcelMediaCommandList` (`LSL_Api.cs` 14242 and 14255).
    ParcelMediaUpdate(crate::parcel_media::SendParcelMediaUpdate),
    /// `LLClientView.SendParcelMediaCommand` (Q661, 13071-13079): the
    /// `ParcelMediaCommandMessage` (419) for every root viewer stamped on
    /// `parcel`. The script row that calls it is P4.G10.5 (Q491),
    /// `llParcelMediaCommandList` (`LSL_Api.cs` 14275 and 14282).
    ParcelMediaCommand(crate::parcel_media::SendParcelMediaCommand),
    /// `ParcelBuy` (Q659). The args are the packet's as
    /// `HandleParcelBuyRequest` (LLClientView.cs 8958-8966) passes them,
    /// with the circuit's own agent id. The frame runs
    /// `Scene.ProcessParcelBuy` (Scene.PacketHandlers.cs 301-313): the
    /// validate trigger, the buy phase's listeners, then the transfer handler
    /// (`LandManagementModule.cs` 1806-1864). The transfer's sends
    /// (1818-1819) and `SellLandObjects` are P5.38's, so a stored parcel goes
    /// out with no packet from this row.
    ParcelBuy {
        args: crate::parcels::buy::LandBuyArgs,
    },
    /// `ParcelSetOtherCleanTime` (Q647): the one field, behind the
    /// LandOptions gate, with no send (`LandManagementModule.cs` 2375-2390).
    ParcelCleanTime {
        agent: Uuid,
        local_id: i32,
        seconds: i32,
    },
    /// `ParcelObjectOwnersRequest` (Q655): the parcel's local id. The gate, the
    /// recount and the reply all run on the frame thread
    /// (`LandManagementModule.cs` 1711-1727).
    ParcelObjectOwners {
        agent: Uuid,
        local_id: i32,
    },
    /// `ParcelDwellRequest` (Q654): the `ParcelDwellReply` for the addressed
    /// parcel, or silence when the parcel is missing, its `LandData` is null
    /// or the `[Dwell]` module is off (`DwellModule.cs` 92-106).
    ParcelDwellRequest {
        agent: Uuid,
        local_id: i32,
    },
    /// `ParcelDivide` (Q649): chop a proper subset of one parcel out. The four
    /// bounds are whole metres, as `HandleParcelDivide` (LLClientView.cs
    /// 10883-10890) rounds them. The frame stores the parent and the new
    /// parcel, sends each one's properties to the avatars over it and the
    /// overlay to every client (`LandManagementModule.cs` 1320-1322).
    ParcelDivide {
        agent: Uuid,
        west: i32,
        south: i32,
        east: i32,
        north: i32,
    },
    /// `ParcelJoin` (Q650): merge every parcel the selection samples into the
    /// largest of them. The four bounds are whole metres, as `HandleParcelJoin`
    /// (LLClientView.cs 10892-10899) rounds them. The frame stores the union
    /// on the master and sends the master's properties to the avatars over the
    /// result and the overlay to every client
    /// (`LandManagementModule.cs` 1412-1413).
    ParcelJoin {
        agent: Uuid,
        west: i32,
        south: i32,
        east: i32,
        north: i32,
    },
    /// `ParcelFreeze` (Q658a): the packet's `Data.Flags` and `Data.TargetID`,
    /// as `LLClientView.HandleFreezeUser` (8922-8932) reads them beside the
    /// circuit's own agent. The lowest bit picks the branch (2567): the frame
    /// writes `AllowMovement`, sends the two alerts and starts or ends the
    /// thirty-second deadline (`LandManagementModule.cs` 2553-2593). One post,
    /// no answer — a refusal sends nothing either.
    ParcelFreeze {
        agent: Uuid,
        flags: u32,
        target: Uuid,
    },
    /// `ParcelEject` (Q658a): the same two fields, as
    /// `LLClientView.HandleEjectUser` (8934-8944) reads them. The frame refuses
    /// an administrator target (2603), walks the nearest allowed parcel
    /// excluding the one the target stands on (2612), moves the target (2614),
    /// sends the two alerts (2615-2616) and, on the lowest bit (2618), bans the
    /// target from the parcel it stood on (2627)
    /// (`LandManagementModule.cs` 2595-2629). One post, no answer.
    ParcelEject {
        agent: Uuid,
        flags: u32,
        target: Uuid,
    },
    /// `ParcelInfoRequest` (Q701b): the requested parcel id, answered by a
    /// `ParcelInfoReply` from the 30-second cache or a fresh lookup
    /// (`LandManagementModule.cs` 2296-2373). The zero id, a failed parse, a
    /// foreign handle and an unmarked cell each answer nothing; two of them
    /// cache the pin's null — the failed parse and the foreign handle — while
    /// the zero id returns before the cache is touched (2298-2299) and the
    /// unmarked cell throws before the `Add` (2339).
    ParcelInfoRequest {
        agent: Uuid,
        parcel_id: Uuid,
    },
    /// `ParcelReturnObjects` (Q657): the parcel branch's local id and return
    /// type, the packet's owner list and task id list (`LLClientView.cs`
    /// 10975-10990). Each list rides at most 255 ids, the wire format's own
    /// u8 count. One post, no answer.
    ParcelReturnObjects {
        agent: Uuid,
        local_id: i32,
        return_type: u32,
        owner_ids: Vec<Uuid>,
        task_ids: Vec<Uuid>,
    },
    /// `ParcelRelease` (Q746): the parcel's abandon. The gate and the stored
    /// fields are `ClientOnParcelAbandonRequest` (`LandManagementModule.cs`
    /// 1750-1772); the sends are the overlay to every client and
    /// `SendLandUpdateToAvatars` (LandObject.cs 1028-1052). One post, no
    /// answer; a refused gate stores and sends nothing.
    ParcelRelease {
        agent: Uuid,
        local_id: i32,
    },
    /// `ParcelReclaim` (Q746): the parcel's reclaim, `ClientOnParcelReclaim`
    /// (1774-1799): the abandon reset plus the claim time and the three
    /// avatar fields, and the same sends. One post, no answer.
    ParcelReclaim {
        agent: Uuid,
        local_id: i32,
    },
    /// `ParcelDeedToGroup` (Q746): the parcel's deed to its own group,
    /// `ClientOnParcelDeedToGroup` (1884-1901) into `LandObject.DeedToGroup`
    /// (772-784), with the same sends. The circuit drops the packet before it
    /// posts while no groups module is registered (LLClientView.cs
    /// 12126-12128). One post, no answer.
    ParcelDeedToGroup {
        agent: Uuid,
        local_id: i32,
        group_id: Uuid,
    },
    /// `ParcelAccessListUpdate` (Q651): the access and ban lists, as
    /// `ClientOnParcelAccessListUpdateRequest` (LandManagementModule.cs
    /// 683-730) reads them. One post, no answer: the pin's update path sends
    /// no packet. Each entry is the block's `(ID, Time)`; the block's own
    /// flags never reach a stored entry (LandObject.cs 1157-1162).
    ParcelAccessUpdate {
        agent: Uuid,
        flags: u32,
        transaction_id: Uuid,
        local_id: i32,
        entries: Vec<(Uuid, i32)>,
    },
    /// `ParcelBuyPass` (Q712): the parcel's local id, as
    /// `ClientParcelBuyPass` (LandManagementModule.cs 556-669) reads it. One
    /// post, no answer: the handler's alerts ride the buyer's own feed, and
    /// the grant stores through the parcel map.
    ParcelBuyPass {
        agent: Uuid,
        local_id: i32,
    },
    /// `ParcelSelectObjects` (Q705). The parcel's local id, the request type
    /// and the owner list (`LLClientView.cs` 10935-10949). The frame forces the
    /// matching prims onto the requester
    /// (`LandObject.SendForceObjectSelect` 1743-1780). One post, no answer.
    ParcelSelectObjects {
        agent: Uuid,
        local_id: i32,
        request_type: u32,
        return_ids: Vec<Uuid>,
    },
    /// `ParcelGodForceOwner` (Q706). The frame checks
    /// `Permissions.IsGod`, stores the new owner and sends the overlay to every
    /// client and the properties to the god
    /// (`LandManagementModule.cs` 1729-1747).
    ParcelGodForceOwner {
        agent: Uuid,
        local_id: i32,
        owner: Uuid,
    },
    /// `ParcelGodMarkAsContent` (Q706). `config` is the region's resolved
    /// `[LandManagement]` section and the two booleans are the region's answers
    /// to `GetUserAccount` (2417) and `GetGroupRecord` (2422), which only the
    /// region can make: the account service is an HTTP call and the frame thread
    /// does not block on one (`LandManagementModule.cs` 2392-2488).
    ParcelGodMark {
        agent: Uuid,
        local_id: i32,
        config: crate::parcels::god::LandManagementConfig,
        owner_exists: bool,
        group_exists: bool,
    },
    /// `RequestGodlikePowers` (Q858), the (257) a viewer sends to toggle its
    /// own god mode. `godlike` is the packet's `RequestBlock.Godlike`; the
    /// circuit's `NeedValidateIDs` gate has proved both of the packet's ids,
    /// which is the only id check the pin's method makes that this side has a
    /// counterpart for (`GodsModule.cs` 164-165). The frame moves the viewer's
    /// `GodController` and answers on its feed
    /// (`frame::scene_god_mode::Scene::apply_request_godlike_powers`). One
    /// post, no answer.
    RequestGodlikePowers {
        agent: Uuid,
        godlike: bool,
    },
    /// `ObjectDescription`. A later properties reply carries the text.
    ObjectDescription {
        agent: Uuid,
        edits: Vec<(u32, String)>,
    },
    /// `ObjectSaleInfo`. Every block in packet order: the addressed local id,
    /// the sale type and the price. The frame writes the root's sale fields,
    /// marks `HasGroupChanged`, and sends the root's properties back to the
    /// client that asked. A refused block gets the alert instead.
    ObjectSaleInfo {
        agent: Uuid,
        blocks: Vec<(u32, u8, i32)>,
    },
    /// `ObjectBuy`. Every block in packet order: the addressed local id, the
    /// sale type and the price, with the packet's `CategoryID` — where a
    /// bought copy lands. The frame runs the money module's gates, the
    /// module's sale checks and `BuySellModule.BuyObject`'s branch per block:
    /// the original branch commits here, and the copy and contents branches
    /// send a job to the region's buy worker, which runs the asset store, the
    /// inventory writes and the task move. A refused block gets the alert the
    /// pin sends, and the module ignores `BuyObject`'s answer (861).
    ObjectBuy {
        agent: Uuid,
        category: Uuid,
        blocks: Vec<(u32, u8, i32)>,
    },
    /// `ObjectAttach` (112, Q571c): the local id the viewer asked to wear, the
    /// packet's `AttachmentPoint` with its `0x80` append bit still on, and the
    /// circuit's own agent as the wearer. The frame runs
    /// `AttachmentsModule.Client_OnObjectAttach` (1454–1503) into `AttachObject`
    /// (594–601) over `AttachObjectInternal` (613–746). The pin's
    /// `HandleObjectAttach` (`LLClientView.cs` 9414–9422) reads `ObjectData[0]`
    /// and no later block, so one post carries one object however many the
    /// packet holds — unlike `ObjectDrop` (114), whose handler loops.
    ObjectAttach {
        agent: Uuid,
        local_id: u32,
        point: u8,
    },
    /// `ObjectDeselect`. A still prim sends no terse update.
    ObjectDeselect {
        local_ids: Vec<u32>,
    },
    /// `ObjectDrop` (114, Q571d): the dropped local id and the circuit's own
    /// agent as the wearer. The frame runs
    /// `AttachmentsModule.Client_OnObjectDrop` (1537–1546) into
    /// `DetachSingleAttachmentToGround`'s no-position form (818–824).
    ObjectDrop {
        agent: Uuid,
        local_id: u32,
    },
    /// `ObjectDetach` (113, Q571h): the detached local id and the circuit's own
    /// agent as the wearer. The frame runs `AttachmentsModule.Client_OnObjectDetach`
    /// (1505–1516) into `DetachSingleAttachmentToInv` (916–977). The pin's
    /// `HandleObjectDetach` (`LLClientView.cs` 9424–9435) loops the packet's
    /// variable `ObjectData`, so the circuit posts one of these per block, as it
    /// does for `ObjectDrop` (114) and unlike `ObjectAttach` (112).
    ObjectDetach {
        agent: Uuid,
        local_id: u32,
    },
    /// `DetachAttachmentIntoInv` (397, Q571h): the item the viewer asked to
    /// detach into the inventory and the circuit's own agent as the wearer. The
    /// frame runs `AttachmentsModule.Client_OnDetachAttachmentIntoInv`
    /// (1518–1534) into `DetachSingleAttachmentToInv` (916–977), matching the
    /// item against the presence's worn groups. 397's `ObjectData` is a
    /// `Single` block, so one post carries one item.
    DetachAttachmentIntoInv {
        agent: Uuid,
        item: Uuid,
    },
    /// `MultipleObjectUpdate`. One block is one edit.
    ObjectChange {
        agent: Uuid,
        edits: Vec<PrimEdit>,
    },
    /// Texture, shape, extra parameters, click action or material.
    PrimAppearance {
        agent: Uuid,
        edits: Vec<crate::AppearanceEdit>,
    },
    /// `ObjectFlagUpdate`. One object. Dynamics stay on the later physics row.
    PrimFlags {
        agent: Uuid,
        edit: crate::PrimFlagEdit,
    },
    /// `ObjectPermissions`. One post carries every block. A spoofed agent was dropped.
    PrimPermissions {
        agent: Uuid,
        edits: Vec<crate::PrimFlagEdit>,
    },
    /// `SceneObjectGroup.SetInertiaData` for one part (`SceneObjectGroup.cs`
    /// 6573–6590). The frame stores the override on the group's root and the
    /// next hand-off forwards it to the worker, where the Jolt module's empty
    /// virtual writes nothing. Tests only: Q530's OSSL bodies are what call
    /// it in a region.
    #[cfg(test)]
    SetInertiaData {
        local_id: u32,
        data: crate::PhysicsInertia,
    },
    /// `ObjectLink`. The parent part, then the child parts in packet order.
    ObjectLink {
        agent: Uuid,
        parent: u32,
        children: Vec<u32>,
    },
    /// `ObjectDelink`. The requested part ids in packet order.
    ObjectDelink {
        agent: Uuid,
        local_ids: Vec<u32>,
    },
    /// `ObjectGrab` (117, Q837): the viewer's hand on the object — the
    /// touched part's local id and the packet's first `SurfaceInfo` block.
    /// `HandleObjectGrab` (`LLClientView.cs` 9890–9915) converts every block
    /// and `ProcessObjectGrab` (`Scene.PacketHandlers.cs` 315–353) takes
    /// `surfaceArgs[0]` only, so the post carries the first. The packet's
    /// grab offset is not carried: the pin's `OnObjectGrab`
    /// (`PhloxEngine.cs` 1115–1126) builds the detect params with
    /// `Vector3.Zero` anyway (1123), and the movement that reads an offset is
    /// another row's, owned by none. One post, no answer.
    ObjectGrab {
        agent: Uuid,
        local_id: u32,
        surface: Option<GrabSurface>,
    },
    /// `ObjectGrabUpdate` (118, Q837): the held drag's position update — the
    /// touched part's uuid, the position the packet names and its first
    /// surface block. The pin's `ProcessObjectGrabUpdate`
    /// (`Scene.PacketHandlers.cs` 355–398) computes the detect's grab offset
    /// as `pos - part.AbsolutePosition` (381), so the frame needs the
    /// position and resolves the part by the uuid. `GrabOffsetInitial` and
    /// `TimeSinceLast` are not carried: the pin's `GrabMovement` takes its
    /// offset from the first update of a drag and not from either field
    /// (`SceneObjectGroup.cs` 4878), so neither handler reads them. One post,
    /// no answer.
    ObjectGrabUpdate {
        agent: Uuid,
        object_id: Uuid,
        grab_position: [f32; 3],
        surface: Option<GrabSurface>,
    },
    /// `ObjectDeGrab` (119, Q837): the viewer let go — the touched part's
    /// local id and the packet's first surface block. `HandleObjectDeGrab`
    /// (`LLClientView.cs` 9946–9971) and `ProcessObjectDeGrab`
    /// (`Scene.PacketHandlers.cs` 400–429) read nothing else. The hold's own
    /// release (`ReleaseGrab`/`ReleaseSpin`, 408–409) needs no field the post
    /// does not carry: it is the agent's, and a non-physical group holds no
    /// drag for either to end (Q859). One post, no answer.
    ObjectDeGrab {
        agent: Uuid,
        local_id: u32,
        surface: Option<GrabSurface>,
    },
    /// `ObjectSpinStart` (120, Q859): the viewer's rotate-drag landing on the
    /// object — the grabbed part's uuid. `HandleObjectSpinStart`
    /// (`LLClientView.cs` 9973–9979) and `ProcessSpinStart`
    /// (`Scene.PacketHandlers.cs` 437–447) read nothing else. One post, no
    /// answer.
    ObjectSpinStart {
        agent: Uuid,
        object_id: Uuid,
    },
    /// `ObjectSpinUpdate` (121, Q859): the held turn's rotation — the grabbed
    /// part's uuid and the absolute rotation the viewer wants, in the wire's
    /// own order. `ProcessSpinObject` (`Scene.PacketHandlers.cs` 455–470) reads
    /// nothing else. One post, no answer.
    ObjectSpinUpdate {
        agent: Uuid,
        object_id: Uuid,
        rotation: [f32; 4],
    },
    /// `ObjectSpinStop` (122, Q859): the viewer let go of a rotate-drag — the
    /// grabbed part's uuid. `ProcessSpinObjectStop`
    /// (`Scene.PacketHandlers.cs` 475–478) reads nothing else. One post, no
    /// answer.
    ObjectSpinStop {
        agent: Uuid,
        object_id: Uuid,
    },
    /// `ObjectDuplicate`. One post carries every block; `group_id` is the
    /// packet's raw group, folded through the membership cache here as
    /// `IsGroupMember` does in the client.
    ObjectDuplicate {
        agent: Uuid,
        group_id: Uuid,
        offset: [f32; 3],
        flags: u32,
        local_ids: Vec<u32>,
    },
    /// `ObjectDuplicateOnRay` (91, Q864). One post carries every block;
    /// `group_id` is the packet's raw group, folded through the membership
    /// cache here as `IsGroupMember` does in the client (10085–10086). The
    /// ray's two ends, the target prim's uuid and the packet's two copy flags
    /// ride it; `BypassRaycast` and `RayEndIsIntersection` do not, because
    /// `doObjectDuplicateOnRay` reads neither.
    ObjectDuplicateOnRay {
        agent: Uuid,
        group_id: Uuid,
        flags: u32,
        ray_start: [f32; 3],
        ray_end: [f32; 3],
        ray_target: Uuid,
        copy_centers: bool,
        copy_rotates: bool,
        local_ids: Vec<u32>,
    },
    /// `ObjectOwner` (Q757): the header's `OwnerID` and `GroupID` and every
    /// `ObjectData.ObjectLocalID`, in packet order with the duplicates kept.
    /// `HandleObjectOwner` (`LLClientView.cs` 11536–11547) collects the list
    /// the same way and hands the three to `Scene.ObjectOwner`
    /// (`Scene.Inventory.cs` 3581–3653), which deduplicates the linksets in
    /// its own first walk and then sends the asker properties over the raw
    /// list a second time. `HeaderData.Override` rides the packet and no
    /// handler reads it, so the post does not carry it.
    ObjectOwner {
        agent: Uuid,
        owner_id: Uuid,
        group_id: Uuid,
        local_ids: Vec<u32>,
    },
    /// `EconomyDataRequest`. `HandleEconomyDataRequest`
    /// (`LLClientView.cs` 11432–11435) reads no field of the packet and fires
    /// the event with the client alone. The frame answers with `EconomyData`
    /// only while the region registered the money module (Q614).
    EconomyDataRequest {
        agent: Uuid,
    },
    /// `MoneyBalanceRequest` with the circuit's client session and the ids the
    /// packet claims. `HandleMoneyBalanceRequest` (11426–11430) passes the
    /// packet's `AgentData` and `TransactionID` on; `LLUDPServer` has already
    /// dropped a packet whose ids disagree with the circuit's
    /// (1327–1330, `NeedValidateIDs`), and the module still compares and
    /// alerts on a mismatch (`SampleMoneyModule.cs` 329–347) (Q614).
    MoneyBalanceRequest {
        agent: Uuid,
        client_session: Uuid,
        request_agent: Uuid,
        request_session: Uuid,
        transaction_id: Uuid,
    },
    /// `RequestPayPrice` with the packet's `ObjectData.ObjectID` — the part's
    /// full id, which the viewer writes as the object's own uuid
    /// (`HandleRequestPayPrice`, `LLClientView.cs` 11437–11441, fires the
    /// event with that field alone). The packet carries no agent ids and
    /// sets no `NeedValidateIDs` (libopenmetaverse `_Packets_.cs`
    /// 28597–28608), so the circuit's id check does not touch it.
    /// `requestPayPrice` (`SampleMoneyModule.cs` 667–680) answers with the
    /// root part's pay price, or nothing when the agent is not a live root
    /// here or the part is absent (Q615).
    RequestPayPrice {
        agent: Uuid,
        object_id: Uuid,
    },
    /// `AgentRequestSit`: the viewer asks to sit on the part `target` at
    /// `offset`. The frame runs `HandleAgentRequestSit` (3569-3605),
    /// `SendSitResponse` (3483-3567) and the `HandleAgentSit` (3795-3941) that
    /// call ends with (Q198a).
    SitRequest {
        agent: Uuid,
        target: Uuid,
        offset: [f32; 3],
    },
    /// `AgentSit`: the viewer confirms the sit. `SendSitResponse` already
    /// seated the avatar inline, so this is the child and already-seated guards
    /// and nothing else (`HandleAgentSit` 3797-3801).
    AgentSit {
        agent: Uuid,
    },
    /// `ISoundModule.TriggerSound` (`SoundModule.cs` 163–209) with its own
    /// seven arguments. A viewer's `SoundTrigger` reaches this through
    /// `HandleSoundTrigger` (`LLClientView.cs` 9516–9525), which replaces the
    /// packet's owner, object and parent with the circuit's agent id, so the
    /// circuit posts the agent for all three.
    SoundTrigger(crate::sound::TriggerSound),
    /// `ISoundModule.TriggerSoundLimited` (`SoundModule.cs` 427–454). The
    /// script rows that call it are P4.G10.2 (Q488) and P4.G20.2 (Q539).
    SoundTriggerLimited(crate::sound::TriggerSoundLimited),
    /// P3.18a's dispatch delivery for one struck part (Q611): the collision
    /// event `SceneObjectPart.PhysicsCollision` (2982-3129) runs on, with the
    /// dispatcher's own collider set and contact data. One inbound slot, no
    /// answer: the pin's dispatch to a part replies to nothing, so a refused
    /// post is lost. The production producer is the region's physics
    /// hand-off, which no row has wired yet; the tests drive the real
    /// `ActorSets::dispatch` output through this post.
    CollisionSound(ferroan_physics::Delivery),
    /// `SceneObjectPart.SendCollisionEvent` (2937-2961) for one struck part and
    /// one collider list (Q928, P4.20d3d): the detect array `CreateColliderArgs`
    /// builds for the struck part and for its root, posted to the scripts of
    /// both through the route `ferroan-scripting`'s `SendCollisionEvent` rule
    /// runs. One inbound slot, no answer, as the delivery above.
    ///
    /// Q932's raise does not post it. `PhysicsCollision`'s five lists and its
    /// three calls per delivery live in `super::scene_collision_raise`, which
    /// runs on the frame thread beside the delivery and reaches
    /// `Scene::send_collision_event` directly, in the pin's order, instead of
    /// through a second inbound hop that would apply the three events on a
    /// later drain and after the state commit. The production producer of this
    /// variant is therefore still [`super::TerrainFrame::collision_events`],
    /// the door a caller outside the frame asks through, and the tests drive it
    /// directly.
    CollisionEvents {
        event: ObjectEvent,
        prim: u32,
        colliders: Vec<u32>,
    },
    /// `ISoundModule.LoopSound` (`SoundModule.cs` 323–346 and 348–368). The
    /// script rows that call it are P4.S10 and P4.S20 (`llLoopSound`,
    /// `osLoopSound`).
    LoopSound(crate::sound::LoopSound),
    /// `ISoundModule.SendSound` (`SoundModule.cs` 370–425). The script rows
    /// that call it are P4.S10 and P4.S20 (`llPlaySounds`, `llTriggerSound`,
    /// `osPlaySound` and their link forms).
    SendSound(crate::sound::SendSound),
    /// `SceneObjectPart.AdjustSoundGain` (`SceneObjectPart.cs` 2209–2220), the
    /// gain change `llAdjustSoundVolume` and `osAdjustSoundVolume` reach
    /// (P4.S10 and P4.S20).
    AdjustSoundGain(crate::sound::GainChange),
    /// `ISoundModule.PreloadSound` (`SoundModule.cs` 275–293 and 295–313).
    /// The script rows that call it are P4.S10 and P4.S20 (`llPreloadSound`,
    /// `osPreloadSound`). One inbound slot, no answer. (Q613)
    PreloadSound(crate::sound::PreloadSound),
    /// `ISoundModule.StopSound` (`SoundModule.cs` 260–264, the id overload
    /// over the part overload at 266–273). The script rows that call it are
    /// P4.G10.1 (Q487), P4.S10 (`llStopSound`) and P4.S20 (`osStopSound`).
    /// One inbound slot, no answer. (Q613)
    StopSound(Uuid),
    /// `ISoundModule.SetSoundQueueing` (`SoundModule.cs` 456–460). The script
    /// rows that call it are P4.S10 (`llSetSoundQueueing`) and P4.S20. One
    /// inbound slot, no answer. (Q613)
    SetSoundQueueing {
        object_id: Uuid,
        queueing: bool,
    },
    /// The (260) `refreshmapvisibility` estate command (Q740):
    /// `HandleEstateOwnerMessage`'s case at LLClientView.cs 11290-11316,
    /// past the estate gate the region's dispatch closure runs. The frame
    /// runs the case's own checks — the world map module, the shared
    /// cooldown static — the regeneration and the alert to `agent`. One
    /// inbound slot, no answer: the case replies to nothing but the alert,
    /// so a refused post is lost.
    RefreshMapVisibility {
        agent: Uuid,
    },
    /// The (203) `EstateCovenantRequest` (Q724):
    /// `HandleEstateCovenantRequest` (EstateManagementModule.cs 1922-1924)
    /// answers it with `SendEstateCovenantInformation`
    /// (LLClientView.cs 6679-6689), reading the live model and sending the
    /// reply to the requesting client only. No gate: the pin's case reads no
    /// permission and the packet's own `NeedValidateIDs` check ran at the
    /// circuit. One inbound slot, no answer: the reply rides the agent's
    /// feed, so a refused post is lost.
    EstateCovenantRequest {
        agent: Uuid,
    },
    /// A viewer's `ModifyLand` packet (Q624), one post per packet carrying
    /// every `ParcelData` block in packet order:
    /// `HandlerModifyLand` (`LLClientView.cs` 9283-9307) fires
    /// `OnModifyTerrain` once per block, and the circuit has already applied
    /// the pin's brush-size rule (the extended block's `BrushSize`, or
    /// `1 << min(ModifyBlock.BrushSize, 2)` when the packet carries none) and
    /// its empty-`ParcelData` return. The frame runs each block through
    /// `client_OnModifyTerrain`'s own cooldown, lock and point branch
    /// (`TerrainModule.cs` 1365-1431, 1537-1541). One inbound slot, no
    /// answer: the pin's handler replies to nothing but the viewer's terrain
    /// patches, which the check frame sends.
    ModifyTerrain {
        agent: Uuid,
        blocks: Vec<crate::terrain_brush::BrushInput>,
    },
    /// The viewer's terrain `bake` (Q739): an `EstateOwnerMessage` (260)
    /// whose method is `terrain` and whose first parameter block is `bake`
    /// (`LLClientView.cs` 11235-11247). One post, no answer: the pin's
    /// delegate returns nothing to the viewer. Both gates have already run
    /// on the region side — the packet's estate-command gate (11236) and
    /// `client_OnBakeTerrain`'s owner gate (`TerrainModule.cs` 1551) — so
    /// the frame thread runs `UpdateBakedMap` (752-759) and nothing else.
    BakeTerrain,
    /// A viewer's `terrain`/`download filename` (Q737, P5.18e): the `terrain`
    /// method whose first parameter block is `download filename` and whose
    /// second is the viewer's own file name (`LLClientView.cs` 11247-11250).
    /// One post, no answer: `HandleTerrainRequest`
    /// (`EstateManagementModule.cs` 1858-1891) returns nothing to its caller.
    /// The packet's estate-command gate (11236) has already run on the region
    /// side and there is no owner gate, unlike the bake, so the frame thread
    /// saves the region's terrain, registers it with the Xfer engine under a
    /// fresh key and sends the viewer the two alerts and the opening packet.
    /// `client_filename` is the viewer's text; the frame cuts it against
    /// `terrain.download-name-bytes` when it frames the opening packet.
    RequestTerrain {
        agent: Uuid,
        client_filename: String,
    },
    /// A viewer's `terrain`/`upload filename` (Q738, P5.18g): the `terrain`
    /// method whose first parameter block is `upload filename` and whose second
    /// is the viewer's own file name (`LLClientView.cs` 11252-11255). One post,
    /// no answer: `HandleUploadTerrain` (`EstateManagementModule.cs`
    /// 1826-1856) returns nothing to its caller. The packet's estate-command
    /// gate (11236) and the estate owner's own rights check have already run on
    /// the region side — the same one the download's arm runs — so the frame
    /// thread frees a stale place, begins the upload and sends the viewer the
    /// `RequestXfer` that opens it.
    UploadTerrain {
        agent: Uuid,
        client_filename: String,
    },
    /// A viewer's `RequestRegionInfo` (141), the Region tab's read (Q714):
    /// `HandleRequestRegionInfo` (`LLClientView.cs` 11352-11356) invokes
    /// `OnRegionInfoRequest`, which `EstateManagementModule`'s
    /// `EventManager_OnNewClient` (2333, wired at 2355) binds to
    /// `HandleRegionInfoRequest` (1894-1920). That builds one
    /// `RegionInfoForEstateMenuArgs` from `Scene.RegionInfo` and calls
    /// `remote_client.SendRegionInfoToEstateMenu(args)` (6635-6677), so the
    /// reply is one packet to the client that asked and to no one else. No
    /// estate gate runs on this path, unlike the (260) `getinfo` of P5.13c:
    /// the packet handler at 8527 registers for every UDP client and the
    /// handler reads no permission. One inbound slot, no answer: the packet
    /// is the reply, so a refused post is lost.
    RequestRegionInfo {
        agent: Uuid,
    },
    /// `IXfer.Initialise` (Q735): the region opens the download machine's
    /// two clocks, as the pin's module load does (`XferModule.cs` 68-72).
    /// The handler reads the scene's own clock, so no reading rides the post.
    XferInitialise,
    /// `IXfer.AddNewFile` (`XferModule.cs` 155, Q735): a producer registered
    /// a file for viewer download. The pin's callers are the terrain download
    /// (P5.18e), the mute list and the task inventory; this is the producer
    /// seam those rows call. A Ferroan bound refusal answers through the
    /// diagnostics, as the module's doc records.
    XferAddFile {
        file_name: String,
        data: Vec<u8>,
    },
    /// `RequestXfer` (`XferModule.cs` 258, Q735): the viewer asked for a
    /// registered file by name. `task_throttle` and `ping_ms` are the
    /// circuit's readings at arrival — `GetAgentThrottleSilent(Task)` and
    /// `PingTimeMS` (269-270), which the frame thread cannot read — and the
    /// chunks the request started ride the agent's viewer feed.
    XferRequest {
        agent: Uuid,
        xfer_id: u64,
        file_name: String,
        task_throttle: i64,
        ping_ms: i64,
    },
    /// `ConfirmXferPacket` (`XferModule.cs` 290, Q735): the viewer acked a
    /// packet. `packet` still carries the high bit when the ack was for the
    /// last one, as `AckPacket` (441) masks it. The chunks the ack sent ride
    /// the feed of the transfer's own agent, not the acker's: the pin's
    /// handler ignores which client acked ([docs/found/Q735.md](../../../../docs/found/Q735.md)
    /// records it).
    XferConfirm {
        xfer_id: u64,
        packet: u32,
    },
    /// `AbortXfer` (`XferModule.cs` 302, Q735): the viewer ended a transfer.
    /// `agent` is the client the circuit received it on: the download machine's
    /// subscription is on every client (`XferModule.NewClient` 201-203) and so
    /// answers any, while the upload's is on the one that asked
    /// (`EstateManagementModule.cs` 1846) and carries the agent for it to
    /// compare (Q738).
    XferAbort {
        agent: Uuid,
        xfer_id: u64,
    },
    /// One `SendXferPacket` (High 18) of an upload (Q738): the viewer is sending
    /// the region a terrain file. `HandleSendXferPacket` (`LLClientView.cs`
    /// 10354-10358) routes the packet's `ID` to the handler the region
    /// subscribed, which is `EstateTerrainXferHandler.XferReceive` (87-151)
    /// when the `ID` is the region's upload. `packet` still carries the viewer's
    /// high bit, as 10357 passes it, and `data` is one of the circuit's own
    /// packet-sized chunks, never the whole file, which the machine assembles
    /// against the size the first packet declared. One post, no answer, and only
    /// for `agent`: the pin's handler is subscribed per client (1845).
    XferUploadPacket {
        agent: Uuid,
        xfer_id: u64,
        packet: u32,
        data: Vec<u8>,
    },
    /// The viewer's `RequestTaskInventory` (289, Q856): the contents of one
    /// prim. `HandleRequestTaskInventory` (`LLClientView.cs` 10592-10596)
    /// invokes `OnRequestTaskInventory` with the client and the packet's
    /// `InventoryData.LocalID`, `Scene.cs` 3686 wires that to
    /// `Scene.RequestTaskInventory` (`Scene.Inventory.cs` 1882-1890), and that
    /// resolves the local id and calls `RequestInventoryFile`
    /// (`SceneObjectPartInventory.cs` 1521-1680). One post, and the answer is
    /// the `ReplyTaskInventory` plus the file's registration with the download
    /// machine; the chunks the viewer's own `RequestXfer` then earns ride the
    /// feed as [`AvatarPacket::Xfer`]. `agent` is the client the packet arrived
    /// on and the only one answered, as the pin's event carries one client.
    RequestTaskInventory {
        agent: Uuid,
        local_id: u32,
    },
    /// The viewer's `MoveTaskInventory` (288, Q915): one item out of one prim's
    /// contents into the folder the packet named.
    /// `HandleMoveTaskInventory` (`LLClientView.cs` 10643-10650) reads
    /// `AgentData.FolderID` — 288 carries it inside `AgentData` and not in
    /// `InventoryData`, where of the siblings only 286 carries a folder and
    /// carries one in its own `InventoryData`, while 287 and 289 carry none —
    /// `InventoryData.LocalID` and `InventoryData.ItemID`, and invokes
    /// `OnMoveTaskItem`; `Scene.cs` 3689 wires that to
    /// `Scene.ClientMoveTaskInventoryItem` (`Scene.Inventory.cs` 2082-2114).
    /// One post, and the answer is the inventory worker's
    /// `UpdateCreateInventoryItem` rather than anything posted here; the only
    /// direct reply a viewer can get is the alert 2113 sends on a refused
    /// build. `agent` is the client the packet arrived on and the one the gate
    /// reads its rights from and the one every service call carries, as the
    /// pin's `remoteClient.AgentId` is.
    ///
    /// `generation` is the circuit's own admission generation, stamped by the
    /// circuit before the post left it and not derived here (Q915's design,
    /// point 1): the pin queues this handler on the *receiving* client's own
    /// `JobEngine` (`LLClientView.cs` 786, one engine per view at 555), and a
    /// receive loop told to stop can still handle one buffered datagram before
    /// it polls the stop again, so the frame has to be told which circuit the
    /// drag came from rather than infer it from the seat.
    MoveTaskInventory {
        agent: Uuid,
        local_id: u32,
        item_id: Uuid,
        folder_id: Uuid,
        generation: Uuid,
    },
    /// The viewer's `TransferRequest` (153, Q939): the viewer opened a notecard
    /// or a script and asked for the asset behind it. `HandleTransferRequest`
    /// (`LLClientView.cs` 10192-10221 at Pin10) is registered at 8520 and reads
    /// `TransferInfo.SourceType` off the packet, branching on the three sources
    /// it names; the circuit hands over the packet's own four fields and the
    /// frame reads the ids out of `params` at the offsets 10225-10227 names.
    /// One post, and the answer is a `TransferInfo` and one or more
    /// `TransferPacket`s on the asking viewer's feed, or silence — every refusal
    /// in `HandleSimInventoryTransferRequestWithPermsCheck` (10223-10332) is a
    /// bare `return`, and the one that answers is
    /// `CanGetAgentInventoryItem`'s agent alert (1366, 1374). `agent` is the
    /// client the packet arrived on and the only one answered.
    TransferRequest {
        agent: Uuid,
        transfer_id: Uuid,
        channel_type: i32,
        source_type: i32,
        params: Vec<u8>,
    },
    /// The viewer's `TransferAbort` (155, Q939). `HandleTransferAbort`
    /// (`LLClientView.cs` 11586-11588 at Pin10) is registered at 8530 and is
    /// **empty**, and `SendTransferAbort` (3318-3325) — the one method that
    /// builds a `TransferAbortPacket` — has no caller anywhere in the tree, a
    /// missing asset going through `SendAssetNotFound` (3810-3821) instead. This
    /// post exists so that emptiness is a fact the frame answers rather than an
    /// absence to be read as an oversight; [`Scene::apply_transfer_abort`]
    /// sends nothing, logs nothing and changes nothing.
    TransferAbort {
        agent: Uuid,
        transfer_id: Uuid,
        channel_type: i32,
    },
    /// The viewer's `RemoveTaskInventory` (287, Q938): one item out of one prim's
    /// contents, given to the viewer's Trash.
    /// `HandleRemoveTaskInventory` (`LLClientView.cs` 10637-10641) reads
    /// `InventoryData.ItemID` and `InventoryData.LocalID` — the whole of the one
    /// block, and no field of `AgentData` beyond the ids the circuit checked — and
    /// invokes `OnRemoveTaskItem`; `Scene.cs` 3687 wires that to
    /// `Scene.RemoveTaskInventory` (`Scene.Inventory.cs` 1899-1944). One post, and
    /// the answer is the inventory worker's `UpdateCreateInventoryItem` rather than
    /// anything posted here; the only other thing a viewer can hear is the alert
    /// 1927 sends on a refused build. `agent` is the client the packet arrived on
    /// and the one the gate reads its rights from and the one every service call
    /// carries, as the pin's `remoteClient.AgentId` is.
    ///
    /// `generation` is the circuit's own admission generation, for the reason
    /// [`Self::MoveTaskInventory`] gives, and the two posts share one queue per
    /// circuit because the pin registers the two handlers on one per-view
    /// `JobEngine` (`LLClientView.cs` 555, 8612-8613).
    RemoveTaskInventory {
        agent: Uuid,
        local_id: u32,
        item_id: Uuid,
        generation: Uuid,
    },
    /// The region's decode worker's answer to a
    /// [`crate::TerrainDecodeJob`] (Q738): `TerrainModule.LoadFromStream`'s load
    /// half, run off the frame thread, as the decoded channel or as the loader's
    /// own refusal. The frame thread merges it into the live map — the merge
    /// half, `TerrainModule.cs` 462 — and tells the viewer which of
    /// `HandleTerrainApplication`'s alerts its body reached (1733-1787). This is
    /// a post and not a reply because only an `Inbound` arm borrows the map
    /// mutably, and the merge is the one writer the frame thread has.
    TerrainDecoded {
        agent: Uuid,
        name: String,
        decoded: Result<Heightmap, TerrainError>,
    },
    /// Tests only (Q735): shift the clock the frame loop's `xfer_tick` hands
    /// the module forward, so a short test reaches the frame loop's own resend
    /// instead of waiting out the pin's wall-clock waits — the 30.75 s first
    /// tick (70), the 750 ms gate (119) and the resend's two seconds
    /// (403, 457-486). The gate math is the module's; this only moves its
    /// reading.
    #[cfg(test)]
    XferClockShift {
        ms: i64,
    },
    /// `SetStartLocationRequest` (packet 324, Q658b): the viewer asked for the
    /// parcel it stands on to be its home. The circuit decoded the position and
    /// the look-at and authenticated the agent, so the post carries those three
    /// and nothing else. `Scene::apply_set_home` freezes the parcel and the
    /// telehub and queues the job; the pin's own handler
    /// (`LandManagementModule.cs` 2646-2696) runs on the viewer's thread and
    /// makes three service calls, which is why the frame does not answer it.
    SetHome {
        agent: Uuid,
        position: [f32; 3],
        look_at: [f32; 3],
    },
    /// `ViewerEffect` (packet 17, Q865): one viewer's effect blocks, and the
    /// frame walks the presences to decide who sees them.
    /// `Scene.ProcessViewerEffect` (`Scene.PacketHandlers.cs` 493-529) is the
    /// pin's walk and `frame/scene_viewer_effect.rs` is the port;
    /// the sender is excluded and a discardable packet is limited to the
    /// viewers whose camera is near the sender's body. One post, no answer, as
    /// `LLClientView.HandleViewerEffect` (9026-9048) returns void.
    ViewerEffect {
        agent: Uuid,
        effects: Vec<crate::viewer_effect::Block>,
    },
}

/// `m_reprioritizationBusy` and the last position, draw and tick
/// `checkRePrioritization` compares (`ScenePresence.cs` 1226–1233).
pub(super) struct Interest {
    pub(super) busy: bool,
    pub(super) last_position: [f32; 3],
    pub(super) last_draw: f32,
    pub(super) last_ms: i64,
}

/// `ScenePresence.m_attachments` (300) and its `AttachmentsSyncLock` (302, made
/// in the constructor at 1183). The frame loop owns the scene, so the lock is
/// structural: it mirrors the C# `lock (m_attachments)` and keeps the list safe
/// if a later part reaches a presence off the frame thread. Its bound is one id,
/// `region.attachments` — 38 per presence, the pin's
/// `Constants.MaxAgentAttachments` (`OpenSim.Framework/Constants.cs` 33). P2.13c
/// adds the refusal; this part names the id, and `Scene::add_attachment` is the
/// list's only writer, so no restore, copy or load path can append behind it.
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Default)]
pub(super) struct AttachmentList {
    pub(super) inner: Mutex<Vec<PresenceAttachment>>,
}

#[cfg_attr(not(test), allow(dead_code))]
impl AttachmentList {
    pub(super) fn lock(&self) -> std::sync::MutexGuard<'_, Vec<PresenceAttachment>> {
        self.inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    /// `ScenePresence.AddAttachment` (5858) on the list: append in insertion
    /// order. The C# also clears `gobj.IsDeleted` here, for an attachment that
    /// comes back from serialization after login; Ferroan has no attachment
    /// serialization at this part, so there is nothing to clear yet.
    pub(super) fn add(&self, attachment: PresenceAttachment) {
        self.lock().push(attachment);
    }

    /// The append behind the bound's re-test (Q571c, P2.13c). The pin tests
    /// `attachments.Count - toRemove.Count >= Constants.MaxAgentAttachments`
    /// (`AttachmentsModule.cs` 703) on the copy `sp.GetAttachments()` took at
    /// 677, and takes `sp.AttachmentsSyncLock` only at 714, so on the pin's
    /// single-threaded frame the count it reads and the append at 1152 are the
    /// same moment and the window between them cannot open. Ferroan cannot rest
    /// on that: P2.13f's crossing receiver calls the same writer from the
    /// inbound `PUT /agent/{id}/` handler and its `apply_agent_data`, which is
    /// not the region frame loop (`Scene.cs` 3292 through
    /// `EntityTransferModule.HandleIncomingAttachments` 3147). So this re-reads
    /// the list and re-tests it under one hold of the list's lock, immediately
    /// before the append, and the bound holds whichever thread calls.
    ///
    /// This is **not** a cap in [`Self::add`], which stays the unbound append
    /// the pin's 5858 is and keeps its one test caller: the row decides the
    /// enforcement point, and a cap inside `add` would test the count the
    /// caller already read rather than the one the list holds at the append
    /// (`crates/ferroan-scene/entries/child-agents-and-culling.md`). The
    /// answer is `Err` with the count the lock found, so the caller reports
    /// `region.attachments` with an observed value it read inside the lock and
    /// not one it inferred, and appends nothing.
    pub(super) fn add_within(
        &self,
        attachment: PresenceAttachment,
        max: usize,
    ) -> Result<(), usize> {
        let mut list = self.lock();
        if list.len() >= max {
            return Err(list.len());
        }
        list.push(attachment);
        Ok(())
    }

    /// The same bound read without the append (Q571c): `Ok(())` while the list
    /// holds fewer than `max`, `Err` with the count the lock found when it does
    /// not.
    ///
    /// [`Self::add_within`] is the test that **holds**, because it reads and
    /// appends under one hold of the lock and no other thread can seat between
    /// the two. This is that read taken earlier, for a caller with a side
    /// effect it cannot take back: `AttachObjectInternal`'s 725–726 leg posts a
    /// take-copy job for a group with no item id and writes an appearance row
    /// and arms the save for one with, and it runs before the seat, so a refusal
    /// at the seat would leave both behind. It cannot be the only test — P2.13f's
    /// crossing receiver can seat between this read and the append — and the
    /// seat's own refusal answers false through `attach_to_agent`, so no save is
    /// armed behind that one either. (Q571c)
    pub(super) fn room(&self, max: usize) -> Result<(), usize> {
        let list = self.lock();
        if list.len() >= max {
            return Err(list.len());
        }
        Ok(())
    }

    /// `ScenePresence.GetAttachmentsCount` (5873). The C# reads `Count` outside
    /// the lock; the frame loop is single-threaded, so the lock is unobservable.
    pub(super) fn count(&self) -> usize {
        self.lock().len()
    }

    /// `ScenePresence.GetAttachments()` (5882): a copy in insertion order.
    pub(super) fn snapshot(&self) -> Vec<PresenceAttachment> {
        self.lock().clone()
    }

    /// `ScenePresence.GetAttachments(uint attachmentPoint)` (5893): the groups
    /// at one point, in insertion order, empty when none match. The C# guard
    /// `if (attachmentPoint >= 0)` is a tautology for a `uint`; the point is a
    /// byte here, so every value is in range and the filter always runs.
    pub(super) fn at_point(&self, point: u8) -> Vec<PresenceAttachment> {
        self.lock()
            .iter()
            .copied()
            .filter(|attachment| attachment.point == point)
            .collect()
    }

    /// Lift the attachment `root` carries, returning whether it was worn. The
    /// C# `RemoveAttachment` (5991) takes the lock at 5993 and does
    /// `m_attachments.Remove(gobj)` at 5994, which drops the first equal entry
    /// of a `List<SceneObjectGroup>` (300) and no others; this drops every
    /// entry carrying the root. The two agree on every state the pin can reach,
    /// because `AddAttachment` (5858) has one caller, `AttachmentsModule.cs`
    /// 1152, reached only behind the duplicate refusal at 681–691, so no root
    /// is ever listed twice — and the all-form is what keeps this list agreeing
    /// with the registry, which is keyed by root alone, so a root seated twice
    /// has one mark and not two. Recorded in `docs/found/Q571a.md`. The C# also
    /// ends with `EndAttachmentPhysics` (5996); the physics half is P2.13c/d, so
    /// this part only lifts the list entry.
    pub(super) fn remove(&self, root: u32) -> bool {
        let mut list = self.lock();
        let before = list.len();
        list.retain(|attachment| attachment.root_local_id != root);
        list.len() != before
    }

    /// `ScenePresence.ClearAttachments` (6002): lift every entry. As with
    /// `remove`, the `EndAttachmentPhysics` tail is P2.13c/d.
    pub(super) fn clear(&self) -> Vec<PresenceAttachment> {
        let mut list = self.lock();
        std::mem::take(&mut *list)
    }

    /// Whether the list carries `root`: the wearer lookup
    /// `OnScriptStopped`'s attached-avatar read stands in for (Q571b). The
    /// pin's `RemoveAttachment` keeps at most one entry per root
    /// (`AttachmentsModule.cs` 681–691's duplicate refusal), so the first
    /// match is the whole answer.
    pub(super) fn holds(&self, root: u32) -> bool {
        self.lock()
            .iter()
            .any(|attachment| attachment.root_local_id == root)
    }
}

pub(super) struct Avatar {
    pub(super) pose: Presence,
    pub(super) body: Body,
    /// The mass of the actor this presence holds right now, and `0` while it
    /// holds none. `ScenePresence.GetMass` (`ScenePresence.cs` 6281-6291 at
    /// Pin10 `7dbaf74dd6`) reads `PhysicsActor.Mass` and returns
    /// [`Self::last_known_mass`] when the actor is null, so the two fields are
    /// the pin's two and [`Self::get_mass`] is the method's two arms.
    ///
    /// The actor's own mass is `JoltCharacter.Mass => _mass`
    /// (`JoltCharacter.cs` 422), and `_mass` is written once, by the
    /// constructor at 108 — `_mass = MassFor(size)` over the appearance's box
    /// size, which `AddToPhysicalScene` hands `AddAvatar` at
    /// `ScenePresence.cs` 5550-5552 — and again only by the `Size` setter
    /// (411), which no path here reaches. [`Self::add_actor`] writes
    /// [`ferroan_physics::mass_for`] of the box the wearer's stored height
    /// builds ([`crate::sit::avatar_box_for_height`], the
    /// `Appearance.AvatarBoxSize` `AddToPhysicalScene` hands `AddAvatar` at
    /// `ScenePresence.cs` 5550-5552), which for the pin's default height is
    /// [`ferroan_physics::DEFAULT_AVATAR_SIZE`] and the default mass, and
    /// [`Self::new`] writes nothing because a fresh presence holds no actor:
    /// the pin answers `0` to it until `AddToPhysicalScene` (1628, 1633) makes
    /// one. Q465a's review round.
    pub(super) mass: f32,
    /// `ScenePresence.m_lastKnownMass` (`ScenePresence.cs` 569 at Pin10): the
    /// last positive mass the actor this presence held carried, and the answer
    /// `GetMass` gives once the actor is gone. Its two writers are
    /// `RemoveFromPhysicalScene` (1821-1836, the write at 1826-1828, taken by
    /// `MakeChildAgent` 1791 and by every sit, crossing and teleport that takes
    /// the actor away) and `GetMass` itself (6288-6289, which reads the actor's
    /// mass and keeps it when it is positive).
    ///
    /// This port writes it in [`Self::remove_actor`] alone. The second writer is
    /// the same number in every path that reaches it: an actor's mass does not
    /// change between two reads (`_mass` is written by the constructor and the
    /// `Size` setter alone, and no path here reaches the setter), and every path
    /// that takes the actor away goes through `RemoveFromPhysicalScene`, which
    /// writes what [`Self::get_mass`] would have written on the read before it.
    /// `docs/found/Q465a.md` records the narrowing. Q465a's review round.
    pub(super) last_known_mass: f32,
    /// `ScenePresence.CollisionPlane` (`ScenePresence.cs` 311 at both pins), the
    /// plane the viewer's terse and full avatar blocks carry (`LLClientView.cs`
    /// 7300-7304 and 7429 at Pin10). Its field initialiser is `Vector4.UnitW`,
    /// which is what [`crate::terse::UNIT_W`] is, and the pin's writers are
    /// `PhysicsCollisionUpdate` — the lowest `CharacterFeet` contact of the
    /// frame's set, its normal reversed, W the position dotted with it (5718-5743
    /// at Pin10, 5708-5733 at Pin9) — and `MakeChildAgent`, which puts it back
    /// (1802 at Pin10, 1792 at Pin9).
    ///
    /// Q153e's writer is the character leg: [`super::character::apply`] takes the
    /// plane the worker's dispatch answered for this presence, and
    /// [`super::character::acknowledge`] puts the constant back when the seat
    /// goes. The stand-in owns no character, is answered no plane and keeps the
    /// constant, which is what it wrote before this row and what its own comment
    /// said.
    pub(super) collision_plane: [f32; 4],
    /// `ScenePresence.m_lastColliders` (`ScenePresence.cs` 345 at Pin10): the
    /// local ids of the colliders from the last frame's collision update.
    /// `RaiseCollisionScriptEvents` (7220-7368 at Pin10) reads this to decide
    /// which colliders started, ended, or continued, and sends collision events
    /// to the avatar's attachments. Cleared when the collision set becomes
    /// empty. Q842b2 (P4.20d2b).
    pub(super) last_colliders: Vec<u32>,
    /// `ScenePresence.m_lastLandCollide` (`ScenePresence.cs` 346 at Pin10):
    /// whether the avatar was colliding with land (id 0) in the last frame's
    /// collision update. `RaiseCollisionScriptEvents` reads this to decide
    /// whether to send land collision start, continue, or end events. Q842b2.
    pub(super) last_land_collide: bool,
    /// `ScenePresence.Overrides` (`ScenePresence.cs` 1187-1188 at Pin10,
    /// created beside the animator): the movement-state overrides scripts set
    /// (Q476, P4.G9.2). Runtime presence state like the animator's — the pin
    /// never stores it — and it leaves with the presence.
    pub(super) overrides: AnimationOverrides,
    /// `ScenePresence`'s taken-controls state (Q475, P4.G9.1): the
    /// `scriptedcontrols` dictionary, `IgnoredControls` (305) and
    /// `LastCommands` (306), under the pin's one lock the frame thread owns
    /// alone (D39). Runtime presence state like the overrides: the pin never
    /// stores it, a crossing carries the registrations in the agent's data
    /// (`CopyTo`/`CopyFrom Controllers`, a later row's), and it leaves with
    /// the presence.
    pub(super) controls: ControlState,
    /// `ScenePresence`'s health, heal rate and invulnerability (Q572): 391–393,
    /// 598 and 1316. The heal tick reads it every frame and the door writes it.
    pub(super) health: AvatarHealth,
    pub(super) gate: ChildGate,
    /// `ScenePresence.PresenceType` (`ScenePresence.cs` 130–137), whose setter
    /// sets `IsNPC`. `Avatar::new` leaves it at [`PresenceType::User`], which is
    /// every presence the admission, hop and view-child paths seat, and `AddNpc`
    /// and the create are the only writers of [`PresenceType::Npc`] (Q627,
    /// Q628), and both go through [`Self::set_presence`], which writes the
    /// animator's sequence source beside the kind (Q637). An NPC has no viewer
    /// circuit, so no hop or child of it can carry the kind.
    pub(super) presence: crate::npc::PresenceType,
    /// The NPC seat state (Q628): the look and the local id a created NPC
    /// carries on its presence, as `ScenePresence.Appearance` (set by
    /// `AddNewAgent` from the circuit data, `Scene.cs` 3436) and
    /// `ScenePresence.LocalId` (`ScenePresence.cs` 1204) do for every
    /// presence. `None` for every presence the admission, hop and view-child
    /// paths seat; [`Scene::create_npc`] is the only writer.
    pub(super) npc: Option<NpcSeat>,
    /// `ScenePresence.currentParcelUUID`. Stamped at `CompleteMovement`
    /// from the parcel under the avatar, and again when a land update or a
    /// move of more than half a metre names a different parcel. Absent when
    /// no land is loaded, the position has none, or `MakeChildAgent` has
    /// zeroed it.
    pub(super) parcel: Option<Uuid>,
    /// `ScenePresence.m_currentParcelHide`, set with the parcel id.
    /// `ParcelHideThisAvatar` reads this and does not scan the land.
    pub(super) parcel_hide: bool,
    /// `ScenePresence.posLastMove`. Starts at the pose this avatar was built with.
    pub(super) last_move: [f32; 3],
    /// `ScenePresence.posLastSignificantMove` (506), the 16 m squared
    /// significant-movement anchor `CheckForSignificantMovement` (4747-4751)
    /// reads beside `posLastMove`. Starts with the constructor's three
    /// position writes (1226), at the pose this avatar was built with. Q653.
    pub(super) pos_last_significant_move: [f32; 3],
    /// `ScenePresence.lastKnownAllowedPosition` (308), the position the ban
    /// enforcement's forced branch reads and writes
    /// (`LandManagementModule.cs` 366, 390, 408-423, 442). The field carries
    /// no initialiser and the constructor's chain (1226) does not reach it,
    /// so a fresh presence starts at the zero position, as the pin's does.
    /// Q653.
    pub(super) last_known_allowed: [f32; 3],
    /// `LandManagementModule.forcedPosition`'s (104) membership for this
    /// avatar: the pin's module-level `HashSet<UUID>` read at 387 and 397
    /// and written at 365, 389, 414, 428 and 446. A per-presence flag leaves
    /// with the presence; the pin's set outlives it and would answer on a
    /// relogin's fresh presence, the divergence docs/found/Q653.md records. Q653.
    pub(super) forced: bool,
    /// The position the ban enforcement moved this avatar from, the pin's
    /// `pos` — [`CheckForSignificantMovement`]'s one read at 4738, which
    /// 4743 writes to `posLastMove` *ahead of* the trigger that may force the
    /// avatar. `note_parcel_crossings` runs after the ban pass and would
    /// otherwise write the post-force pose into [`Self::last_move`], closing
    /// the next frame's 0.5 m gate on an avatar standing still where the
    /// pin's opens and re-enters `EnforceBans`. The crossing pass takes this
    /// and drops it, so the anchor stays the pre-force position across the
    /// tick; `None` while no enforcement has moved the avatar. Q653.
    pub(super) forced_from: Option<[f32; 3]>,
    /// `LandManagementModule.Timers`'s (2551) entry for this avatar: the instant
    /// its thirty-second freeze deadline falls (2573), `Some` while a freeze runs
    /// and `None` otherwise. [`Scene::freeze_due`] drains it.
    ///
    /// The pin's dictionary is module-level and keyed by the target's UUID, so
    /// its timer outlives the presence: an avatar that logs out while frozen
    /// leaves a timer that fires on the abandoned presence and alerts its
    /// disconnected client (2592), and one that sits or crosses a border keeps
    /// its deadline, which then releases movement it never took away and sends an
    /// alert nobody asked for. A per-presence deadline leaves with the presence,
    /// so the logout needs no leg of its own, and [`Scene::freeze_due`] drops
    /// one whose avatar has sat or gone to another region. Both divergences are
    /// recorded in docs/found/Q658a.md. Q658a.
    pub(super) frozen_until: Option<Instant>,
    /// `ScenePresence.IsInTransit` (`ScenePresence.cs` 1120 at Pin10
    /// `7dbaf74dd6`), the entity-transfer module's mark on a presence for the
    /// length of a transfer: raised at `EntityTransferModule.cs` 1007 beside the
    /// `SendTeleportStart` 1015 sends, and cleared on every exit of that transfer
    /// (1103, 1115, 1125, 1186, 1203, 1212, 1225, 1262, 1271, 1306, 1347, 1360,
    /// 1371, 1443, 1452 and 1494). Two of its readers decide what a script is
    /// told: `osLocalTeleportAgent` returns on it before the permission check and
    /// before the move (`LSLSystemAPI.cs` 13127), and `HandleAgentUpdate` returns
    /// with no scene call for a presence carrying it (`LLClientView.cs`
    /// 8833-8844), which is the drop `Body::apply` already makes from the same
    /// word on the update.
    ///
    /// The pin holds the flag on the presence and writes it from the transfer
    /// module; Ferroan's circuit holds it and delivers **both** of its
    /// transitions here — raised when the hop starts, cleared when it settles
    /// whichever way the hop ends — as [`Inbound::InTransit`] and not as a
    /// viewer's packet (Q511c). A forwarded `AgentUpdate` carries the same word
    /// as well, read off the circuit when it posts and not when the packet
    /// arrived, and the circuit posts a transition behind any update it is still
    /// holding, so the two agree and the region's own transition is the later of
    /// them; neither direction waits on a packet the viewer may never send. The
    /// update's copy is written on **every** update and not only when true,
    /// which is what keeps a transfer that ends without a settle from
    /// outliving itself. Q511c.
    pub(super) in_transit: bool,
    /// `ScenePresence.IsInLocalTransit` (1137), under the pin's own three-line
    /// comment: "this is is only valid if IsInTransit is true", "only false on
    /// HG tps" and "used work arounf viewers asking source region about
    /// destination user". One guard reads it, and it reads the two together:
    /// `BunchOfCaps.GroupMemberData` refuses a member list for an agent that is
    /// `IsInTransit && !IsInLocalTransit` (2188-2189, Q762).
    ///
    /// The constructor sets it at 1206, so a fresh presence starts at `true`
    /// where `m_inTransit` carries no initialiser and starts at `false`. The
    /// circuit is the only writer, as the pin's transfer module is, and it posts
    /// both words together: the one raise that can separate them reads the
    /// *destination* region's `RegionLocY` (`EntityTransferModule.cs` 1006), and
    /// every writer after it either sets both (`Cross` at 1851-1852) or clears
    /// `IsInTransit` alone and leaves this where that raise put it (1866, 2164,
    /// and the settle paths at 1103-1494). A forwarded `AgentUpdate` does not
    /// touch it, the wire packet carrying no field for it.
    pub(super) in_local_transit: bool,
    /// `LLClientView.m_activeGroupID`, the session's cached active group, which
    /// the pin's `GroupMemberData` cap reads at 2210 as
    /// `sp.ControllingClient.ActiveGroupId` when the request names no group
    /// (Q762). It lives on the client and not on the presence, and Ferroan's
    /// frame holds no client, so the word rides on the presence record here and
    /// [`TerrainFrame::set_active_group`] writes it: the two readers the cap has
    /// -- the presence guard at 2186-2189 and this cache -- then come off one
    /// record, as `sp.ControllingClient` reaches one from the other.
    ///
    /// The field carries no initialiser at `LLClientView.cs` 418 and so starts
    /// at `UUID.Zero`, which is what this does. Three writers fill it and all
    /// three are the pin's: `SendAgentDataUpdate` (3164-3168) writes the store's
    /// active membership into it on every (386) it sends for this agent, zero
    /// included when the store holds none; the constructor's
    /// `RefreshGroupMembership` (`ScenePresence.cs` 1253, whose
    /// active-membership leg is `LLClientView.cs` 13218-13237) resolves it at
    /// the arrival; and the crossing arrival at `ScenePresence.cs` 5468 restores
    /// it from the arriving agent's crossing record when the client is a member
    /// of it. Ferroan carries all three (Q762). The first goes through
    /// [`TerrainFrame::set_active_group`] on the circuit's send. The other two
    /// are the region's, because only it reads the group store: the arrival
    /// posts `ferroan_client::ArrivalConfig::active_group` after the `Arrive`
    /// that builds this record, and a crossing rides
    /// [`HopReturn::active_group`] into the frame's `Complete` arm, which
    /// overwrites this only when the hop carried a group. `docs/found/Q762.md`
    /// records the three.
    pub(super) active_group: Uuid,
    pub(super) interest: Interest,
    /// Circuit generation that seated this presence. A later generation's
    /// remove leaves it in place.
    pub(super) owner: Uuid,
    /// `ScenePresence.ParentPart`, `ParentID` and the seat offset `m_pos`, when
    /// the avatar sits on a prim's sit target (Q198a). `None` stands, or sits
    /// on the ground (`Body::seated`), which is not an object seat.
    pub(super) seat: Option<crate::sit::ObjectSeat>,
    #[cfg_attr(not(test), allow(dead_code))]
    /// `ScenePresence.m_attachments`, the groups this presence wears (Q571a).
    pub(super) attachments: AttachmentList,
    /// `ScenePresence.Appearance`'s attachment half — `AvatarAppearance
    /// .m_attachments` (`Source/OpenSim.Framework/AvatarAppearance.cs`
    /// 566–773 at Pin10 `7dbaf74dd6`), the item/asset records this presence
    /// wears by point (Q571d), and the live one: P2.13c's attach form and the
    /// login replay write it, the stored `_ap_` rows an arriving avatar carries
    /// drain into it (Q571e), and the lift is the ground detach's
    /// `DetachAttachment` (`AttachmentsModule.cs` 859).
    ///
    /// The look this presence's seat holds carries the same half as a snapshot,
    /// `AvatarLook.outfit.attachments` (Q899), and the two are not kept in step:
    /// the pin has one dictionary on one appearance and Ferroan has the model
    /// here plus the copy the look was built with, so a wear or a take-off after
    /// the arrival moves this field and not the snapshot.
    ///
    /// The snapshot is the base this model starts from, on the leg no read
    /// answered: [`Request::Arrive`]'s seed lays those records in here as
    /// `Scene.cs` 3436 seats the circuit's appearance into the presence it
    /// creates (Q899 FIX 1). Both owner doors read this model rather than the
    /// snapshot, because the pin's `BotManager.cs` 1610 and 507–514 copy the
    /// presence's own appearance and the viewer's own packets have since written
    /// into it — a hat the viewer attached is attached here and not in the
    /// snapshot, and a hat the viewer took off is still in the snapshot (Q899
    /// FIX 3). A presence that is not a viewer answers the snapshot instead,
    /// because nothing rezzes or writes an NPC's records until Q899b.
    /// [`crate::outfit::worn_attachments`] builds the snapshot from these same
    /// rows through this model's `load`, so the clear rule has one
    /// implementation.
    pub(super) appearance_attachments: super::scene_detach::AppearanceAttachments,
    /// Whether this presence's stored `_ap_` rows were never read (Q571g). The
    /// region posts them between the attach and the arrival
    /// (`TerrainFrame::stored_attachments`), and two legs answer `None` rather
    /// than an empty list: a login `getavatar` that failed, and a grid that
    /// configures no avatar service for the URI to fetch (Q899 FIX 1). The rows
    /// are unknown either way, and [`Scene::queue_save`] then sends the
    /// save with `None` so the worker keeps the stored rows instead of replacing
    /// them with a list this presence never saw — `AvatarService.SetAvatar`
    /// deletes every stored row the written appearance does not carry
    /// (`AvatarService.cs` 112 at Pin10 `7dbaf74dd6`).
    ///
    /// Since Q899 it decides that write-back and the recording below, and not
    /// the attachment model: [`Scene::note_attachment_change`] records none once
    /// the rows are read, because the model carries the change and the save
    /// writes it, and [`Scene::admits_attachment_change`]'s bound stands in front
    /// of the three doors that change an unread presence's outfit. It used to
    /// stand in front of the attachment model at [`Scene::owned_appearance`] too,
    /// and the arrival's seed is what replaced it: the model now starts from the
    /// records the look carries on the leg no read answered at all, the one of
    /// the three answers `login_attachments` makes that falls through to the
    /// admission, so both owner doors read the live list whatever it holds and a
    /// wear or take-off the session makes survives it (FIX 3). A read that
    /// answered and carried no rows is an answer of its own: the model holds
    /// nothing there and the save carries the empty list. A successful post
    /// clears it, so a re-arrival that reads the rows wears them and saves them.
    pub(super) attachments_unread: bool,
    /// The explicit attachment changes this presence made while
    /// `attachments_unread` held (Q887): one record per wear and per take-off,
    /// in the order the wearer made them, which the save job carries so the
    /// region's worker can merge them into the rows it read back before it
    /// writes. A presence whose rows were read records nothing, because its own
    /// appearance model already carries the change and its save writes the
    /// model. The record, its bound and the refusal the bound reports are
    /// `super::attachment_changes`.
    pub(super) attachment_changes: super::attachment_changes::AttachmentChanges,
    #[cfg_attr(not(test), allow(dead_code))]
    /// `ScenePresence.GotAttachmentsData` (88). P2.13f's receiver sets it and
    /// nothing reads it at Pin10 — its one read, `if(!GotAttachmentsData)` at
    /// 4291, sits inside the block comment at 4290–4298 — so no arrival waits on
    /// it and this part only declares the field.
    pub(super) got_attachments_data: bool,
    /// The owner viewer's own circuit address, the one
    /// `IsFromOwnersViewerInRegion` reads at `LSLSystemAPI.cs` 15387 as
    /// `agent.ControllingClient?.RemoteEndPoint?.Address` — the UDP peer the
    /// viewer's circuit opened from, held whole so the port the circuit saw is
    /// not lost on the way; the pin's read is the `.Address` half alone, as a
    /// string. Q374a carries it from the circuit into the presence at the arrival
    /// (`Request::SetViewerAddress`); it follows the presence through crossing
    /// and goes with it at logout. The pin's `llSetContentType` HTML case
    /// re-stores `text/html` only when this equals the request's trimmed
    /// `x-remote-ip` (15389–15390), and reads no forwarded-for header, so the
    /// address is the circuit's peer and nothing else. Q844b's
    /// `url_from_owners_viewer` is the first reader of it for a decision
    /// (`crates/ferroan-scene/src/frame/scene_url_response.rs`), and it reads
    /// the address in the form it is held: neither side un-maps an IPv4-mapped
    /// address before comparing, which `docs/found/Q374a.md` records against
    /// the pin's own `IPAddress.ToString()` on both sides of the test.
    pub(super) viewer_address: Option<std::net::SocketAddr>,
}

/// The tests' two-argument entry: a post with no heightmap, as every post
/// but Q624's `ModifyTerrain` takes. A test that writes terrain goes through
/// [`apply_inbound`] with the map.
#[cfg(test)]
pub(super) fn apply(post: Inbound, scene: &mut Scene) {
    apply_inbound(post, scene, None);
}

/// One inbound post, with or without the frame's heightmap. The map rides
/// only the posts that write terrain (Q624's `ModifyTerrain`); the tests'
/// posts do not, and [`apply`] is their two-argument entry.
///
/// No worker rides this entry. The two posts that read one are
/// [`Inbound::CollisionEvents`], whose detect records take the colliders'
/// actor values from the region's worker (Q928's first finding), and
/// [`Inbound::CollisionSound`], whose prim door raises the three collision
/// events through the same detect array since Q932; a post a test applies on
/// its own has no region's worker to ask. The frame's own drain goes through
/// [`apply_inbound_with_physics`], the entry that carries it; a test that wants
/// the actor leg places a worker and asks through the door instead.
#[cfg(test)]
pub(super) fn apply_inbound(post: Inbound, scene: &mut Scene, map: Option<&mut Heightmap>) {
    apply_inbound_with_physics(post, scene, map, None);
}

/// `apply_inbound` with the region's physics worker, which is what the
/// frame's drain has and the tests' posts do not. The worker reaches two arms,
/// [`Inbound::CollisionEvents`] and [`Inbound::CollisionSound`], and the one
/// method the second reaches with it. The plain
/// code span and not a link is deliberate: `apply_inbound` is a test entry and
/// a doc build without `cfg(test)` would resolve no target for it.
pub(super) fn apply_inbound_with_physics(
    post: Inbound,
    scene: &mut Scene,
    map: Option<&mut Heightmap>,
    physics: Option<&ferroan_physics::Physics>,
) {
    let presences = &mut scene.presences;
    match post {
        Inbound::Child { agent, child } => {
            // Provisional `IsChildAgent` (`EntityTransferModule.cs` 1418).
            // The parcel stays: `HasMovedAway` still reads it (1461), and a
            // failed hop restores the flag (1435). `MakeChildAgent` is what
            // zeroes it (`ScenePresence.cs` 1787–1790), after that check.
            if let Some(avatar) = presences.get_mut(&agent) {
                avatar.body.set_child(child);
            }
            if child && let Some(viewer) = scene.viewers.get_mut(&agent) {
                viewer.initial.made_child();
            }
        }
        // Both posts are `EventManager.TriggerStartScript` (1852–1871) and
        // `TriggerStopScript` (1873–1892), the two triggers Q846's viewer
        // packet raises from inside the frame; this is the region's own route
        // to the same two bodies, and the item id is what the engine half
        // reads.
        Inbound::ScriptStarted { local_id, item_id } => scene.script_started(local_id, item_id),
        Inbound::ScriptStopped { local_id, item_id } => scene.script_stopped(local_id, item_id),
        Inbound::GetScriptRunning {
            agent,
            object_id,
            item_id,
        } => scene.get_script_running(agent, object_id, item_id),
        Inbound::SetScriptRunning {
            agent,
            object_id,
            item_id,
            running,
        } => scene.set_script_running(agent, object_id, item_id, running),
        Inbound::ForceScriptControlRelease { agent } => scene.force_script_control_release(agent),
        Inbound::ScriptReset {
            agent,
            object_id,
            item_id,
        } => scene.reset_script(agent, object_id, item_id),
        Inbound::ScriptAnswer {
            agent,
            task_id,
            item_id,
            questions,
        } => scene.script_answer(agent, task_id, item_id, questions),
        Inbound::HandshakeReply { agent, flags } => {
            if let Some(viewer) = scene.viewers.get_mut(&agent) {
                viewer.cache_empty = flags & CACHE_EMPTY != 0;
                // `HandlerRegionHandshakeReply` (`LLClientView.cs`
                // 9311–9323): the viewer keeps the region's flags only while
                // the region object cache is on, and reads 0 otherwise.
                let handshake = if scene.interest.viewer_cache {
                    flags
                } else {
                    0
                };
                viewer.link.feed.set_handshake_flags(handshake);
                viewer.initial.handshake_reply();
            }
        }
        Inbound::Agent { agent, update } => {
            // The pin's call-site order, which the significance gate and the
            // control-event send both hang on (Q475's call-site round).
            // `LLClientView.HandleAgentUpdate` (8833-8844) returns with no
            // scene call for a child, an agent in transit, or a sequence that
            // is not newer, and its movement significance
            // (`CheckAgentMovementUpdateSignificance` 8784-8790 — the 20 ms
            // held-key rule and the stored-word comparison, stored raw at
            // 8872) reads the raw `ControlFlags`. `OnAgentUpdate` runs only
            // when that movement half is significant (8867-8880); a
            // camera-only update runs `OnAgentCameraUpdate` (8884-8893)
            // alone. `ScenePresence.HandleAgentUpdate` then reads STAND_UP
            // and SIT_ON_GROUND off the raw word (2833, 2844), filters with
            // `RemoveIgnoredControls` for the flags the movement half reads
            // (2847-2848), and sends the raw word to the scripts at both its
            // exits (2859, 3027). So the raw update goes to `apply`, the
            // ignore word rides beside it for the movement half's reads, and
            // the send is gated on the movement half having run. Gating the
            // send while the filter sat in front of the significance gate
            // would drop the events of a script that took the only held
            // direction bit: the filtered word stops changing, the raw
            // held-key rule keeps the half running, and the pin posts on
            // every such call (6722-6733).
            let ignored = scene
                .presences
                .get(&agent)
                .map(|avatar| avatar.controls.ignored_controls)
                .unwrap_or(0);
            // The pin gathers the stand pose inside `StandUp` (2831-2843),
            // ahead of the rotation write at 2871: while the avatar sits,
            // `m_bodyRot` is the sit's value — `HandleAgentUpdate` returns at
            // the actor check (2856-2860) before 2871 on every seated update —
            // and the stand steps off that value, not the packet's.
            // `Body::apply` is the 2871 write for Ferroan's body half: its
            // CONTROL_STAND_UP branch clears the seat flag and then replaces
            // both rotation stores with the packet's, so the gather runs ahead
            // of `apply` here, in the order the pin's two statements are in,
            // and rides to the reconcile beside it. A gather the gates below
            // discard — a dropped or movement-quiet update leaves the body
            // seated — costs one lookup and changes nothing.
            let stand_pose = if update.control_flags & crate::motion::CONTROL_STAND_UP != 0 {
                scene.stand_pose_for(agent)
            } else {
                None
            };
            let applied = scene.presences.get_mut(&agent).map(|avatar| {
                // The transfer's word, stored before the significance gate below
                // decides anything about the packet. The pin reads `IsInTransit`
                // off the presence at both of its readers and not off the
                // update, so a dropped update still says where the avatar stands
                // in its transfer, and `osLocalTeleportAgent`'s leg at 13127
                // reads the same flag the next time the frame sees this agent.
                // Written on every update, true or not. The region's own
                // transition arrives beside it as `Inbound::InTransit`, posted
                // behind any update the circuit is still holding and carrying
                // the same word read at post time, so the two agree, the
                // region's own is the later of them, and the flag does not wait
                // on an update the viewer may never send (Q511c). `IsInLocalTransit`
                // is not written here: the packet has no field for it, so the
                // presence keeps the word the region's own transition posted.
                avatar.in_transit = update.in_transit;
                avatar.body.apply(&update, ignored, &mut avatar.pose)
            });
            // `HandleAgentUpdate` (2831-2843): the STAND_UP control runs the
            // pin's full `StandUp`, which releases the object seat and its
            // claim and broadcasts the corrected block (3420-3426). The body's
            // CONTROL_STAND_UP branch clears only the body's flags, so a
            // stand-up that left the seat reference bound is reconciled here —
            // after `apply`, whose drop and movement-significance gates decide
            // whether the branch ran at all. A ground sitter, a dropped
            // update and a standing avatar all match the seat state, and the
            // reconciliation does nothing for them. The seat release the pin's
            // `StandUp` runs beside it (3344-3357: `UnRegisterSeatControls`
            // and `RemoveScriptsPermissions`) is the core-release lifecycle's,
            // a later row's (docs/found/Q475.md).
            if update.control_flags & crate::motion::CONTROL_STAND_UP != 0 {
                scene.release_object_seat_after_stand(agent, stand_pose);
            }
            // `HandleAgentUpdate` (2842–2843) checks when only the movement
            // half was kept, and `HandleAgentCameraUpdate` (3053–3054) when
            // the camera half was: `NeedsCameraCollision` is set on both
            // (`LLClientView.cs` 8879 and 8892). Neither half reaches either
            // handler for a child or an agent in transit.
            if applied.is_some_and(|applied| applied.movement || applied.camera) {
                scene.check_camera_collision(agent);
            }
            // `SendControlsToScripts((uint)allFlags)` at both exits (2859
            // and 3027): the raw word, and only for an update whose movement
            // half ran — `OnAgentUpdate` is invoked under `if (movement)`
            // (8867), so a dropped child, in-transit or old-sequence packet,
            // or a camera-only update, reaches neither exit and moves no
            // `LastCommands`.
            if applied.is_some_and(|applied| applied.movement) {
                scene.send_controls_to_scripts(&agent, update.control_flags);
            }
        }
        Inbound::Animations { agent, changes } => {
            if let Some(avatar) = presences.get_mut(&agent) {
                avatar.body.viewer_animations(&changes);
            }
        }
        Inbound::AlwaysRun { agent, always_run } => {
            if let Some(avatar) = presences.get_mut(&agent) {
                avatar.body.set_always_run(always_run);
            }
        }
        Inbound::InTransit {
            agent,
            transit,
            local_transit,
        } => {
            if let Some(avatar) = presences.get_mut(&agent) {
                avatar.in_transit = transit;
                avatar.in_local_transit = local_transit;
            }
        }
        Inbound::ActiveGroup { agent, group } => {
            if let Some(avatar) = presences.get_mut(&agent) {
                avatar.active_group = group;
            }
        }
        Inbound::Appearance { agent, input } => scene.set_appearance(agent, input, Instant::now()),
        Inbound::NowWearing { agent, rows } => scene.now_wearing(agent, rows, Instant::now()),
        Inbound::PropertiesFamily {
            agent,
            object_id,
            request_flags,
        } => scene.enqueue_family(agent, object_id, request_flags),
        Inbound::ObjectSelect { agent, local_ids } => scene.enqueue_selected(&agent, &local_ids),
        Inbound::DeRezDelete {
            agent,
            destination_id,
            local_ids,
        } => {
            // A packet's take or delete names no item id: the worker mints it
            // (`CreateItemForObject` 881), as it does for every admission but
            // the attachment copy. Nothing waits on a reply for an id the frame
            // never named, so the answer is discarded here and read only by
            // `scene_attachments.rs` (Q512). The gate is the packet's own: 2960
            // tests `CanDeleteObject` on every group before the enqueue.
            let _ = scene.derez_objects(
                agent,
                crate::take::DerezAction::Delete,
                destination_id,
                &local_ids,
                None,
                crate::take::DerezGate::Rights,
            );
        }
        Inbound::DeRezTake {
            agent,
            take_copy,
            destination_id,
            local_ids,
        } => {
            let action = if take_copy {
                crate::take::DerezAction::TakeCopy
            } else {
                crate::take::DerezAction::Take
            };
            // As the delete arm above: no named item, so no one reads the
            // answer (Q512), and the packet's gate — `CanTakeCopyObject` at 2937
            // on the TakeCopy arm and `CanTakeObject` at 2946 on the Take one
            // (Q571g).
            let _ = scene.derez_objects(
                agent,
                action,
                destination_id,
                &local_ids,
                None,
                crate::take::DerezGate::Rights,
            );
        }
        Inbound::DeleteRights { agent, rights } => {
            // Q876: this push carries the group service's answer for the
            // viewer, so it refreshes the copy the object-permission facts'
            // service slot reads and not only the rights the delete and take
            // gates read. The note keeps the push's own guard — an agent with
            // no open viewer stores nothing, and so drops the rights below.
            scene.note_group_powers(agent, &rights.groups);
            if let Some(viewer) = scene.viewers.get_mut(&agent) {
                viewer.link.rights = rights;
            }
        }
        Inbound::ObjectAdd { agent, request } => scene.add_prim(agent, &request),
        Inbound::ObjectName { agent, edits } => scene.rename_parts(agent, &edits),
        Inbound::ObjectDescription { agent, edits } => scene.describe_parts(agent, &edits),
        Inbound::ObjectSaleInfo { agent, blocks } => scene.set_sale_info(agent, &blocks),
        Inbound::ObjectBuy {
            agent,
            category,
            blocks,
        } => scene.buy_object(agent, category, &blocks),
        Inbound::ParcelPropertiesUpdate {
            agent,
            local_id,
            args,
        } => scene.apply_parcel_properties(agent, local_id, &args),
        Inbound::ParcelMediaUpdate(request) => scene.send_parcel_media_update(&request),
        Inbound::ParcelMediaCommand(request) => scene.send_parcel_media_command(&request),
        Inbound::ParcelBuy { args } => scene.apply_parcel_buy(args),
        Inbound::ParcelCleanTime {
            agent,
            local_id,
            seconds,
        } => scene.apply_parcel_clean_time(agent, local_id, seconds),
        Inbound::ParcelObjectOwners { agent, local_id } => {
            scene.apply_parcel_object_owners(agent, local_id)
        }
        Inbound::ParcelDwellRequest { agent, local_id } => {
            scene.answer_parcel_dwell(agent, local_id)
        }
        Inbound::ParcelDivide {
            agent,
            west,
            south,
            east,
            north,
        } => scene.apply_parcel_divide(agent, west, south, east, north),
        Inbound::ParcelJoin {
            agent,
            west,
            south,
            east,
            north,
        } => scene.apply_parcel_join(agent, west, south, east, north),
        Inbound::ParcelFreeze {
            agent,
            flags,
            target,
        } => scene.apply_parcel_freeze(agent, flags, target, Instant::now()),
        Inbound::ParcelEject {
            agent,
            flags,
            target,
        } => scene.apply_parcel_eject(agent, flags, target, map.as_deref()),
        Inbound::ParcelInfoRequest { agent, parcel_id } => {
            scene.apply_parcel_info_request(agent, parcel_id, Instant::now())
        }
        Inbound::ParcelReturnObjects {
            agent,
            local_id,
            return_type,
            owner_ids,
            task_ids,
        } => scene.return_objects_in_parcel(agent, local_id, return_type, &owner_ids, &task_ids),
        Inbound::ParcelAccessUpdate {
            agent,
            flags,
            transaction_id,
            local_id,
            entries,
        } => scene.apply_access_list_update(agent, flags, transaction_id, local_id, &entries),
        Inbound::ParcelBuyPass { agent, local_id } => scene.apply_parcel_buy_pass(agent, local_id),
        Inbound::SetHome {
            agent,
            position,
            look_at,
        } => scene.apply_set_home(agent, position, look_at),
        Inbound::ModifyTerrain { agent, blocks } => scene.apply_modify_terrain(agent, &blocks, map),
        Inbound::BakeTerrain => scene.apply_bake_terrain(map.as_deref()),
        Inbound::RequestTerrain {
            agent,
            client_filename,
        } => scene.apply_request_terrain(agent, client_filename, map.as_deref()),
        Inbound::UploadTerrain {
            agent,
            client_filename,
        } => scene.apply_upload_terrain(agent, client_filename),
        Inbound::ParcelSelectObjects {
            agent,
            local_id,
            request_type,
            return_ids,
        } => scene.apply_parcel_select_objects(agent, local_id, request_type, &return_ids),
        Inbound::ParcelGodForceOwner {
            agent,
            local_id,
            owner,
        } => scene.apply_god_force_owner(agent, local_id, owner),
        Inbound::ParcelGodMark {
            agent,
            local_id,
            config,
            owner_exists,
            group_exists,
        } => scene.apply_god_mark(agent, local_id, &config, owner_exists, group_exists),
        Inbound::RequestGodlikePowers { agent, godlike } => {
            scene.apply_request_godlike_powers(agent, godlike)
        }
        Inbound::ParcelRelease { agent, local_id } => scene.apply_parcel_release(agent, local_id),
        Inbound::ParcelReclaim { agent, local_id } => scene.apply_parcel_reclaim(agent, local_id),
        Inbound::ParcelDeedToGroup {
            agent,
            local_id,
            group_id,
        } => scene.apply_parcel_deed(agent, local_id, group_id),
        Inbound::ObjectAttach {
            agent,
            local_id,
            point,
        } => scene.client_on_object_attach(agent, local_id, point),
        Inbound::ObjectDeselect { local_ids } => scene.deselect_prims(&local_ids),
        Inbound::ObjectDrop { agent, local_id } => {
            scene.detach_single_attachment_to_ground(agent, local_id, Instant::now())
        }
        Inbound::ObjectDetach { agent, local_id } => {
            scene.client_on_object_detach(agent, local_id, Instant::now())
        }
        Inbound::DetachAttachmentIntoInv { agent, item } => {
            scene.client_on_detach_attachment_into_inv(agent, item, Instant::now())
        }
        Inbound::ObjectChange { agent, edits } => scene.change_objects(agent, &edits),
        Inbound::PrimAppearance { agent, edits } => scene.apply_appearances(agent, &edits),
        Inbound::PrimFlags { agent, edit } => scene.apply_flag_packet(agent, &edit),
        Inbound::PrimPermissions { agent, edits } => scene.apply_permission_packet(agent, &edits),
        #[cfg(test)]
        Inbound::SetInertiaData { local_id, data } => {
            // `SetInertiaData` writes the root's stored override and forwards
            // the value to the worker's actor at the next hand-off. It does
            // not dirty the group: the C# method leaves `HasGroupChanged`
            // false (the probe in `fixtures/regionstore/inertia.json`), so
            // the stored value reaches a backup only after another edit.
            if let Some(root) = scene.objects.set_inertia_data(local_id, &data) {
                scene.inertia_pending.push((
                    root,
                    ferroan_physics::InertiaData {
                        mass: data.mass,
                        center: data.center,
                        inertia: data.inertia,
                        rotation: data.rotation,
                    },
                ));
            }
        }
        Inbound::SoundTrigger(sound) => scene.trigger_sound(&sound),
        Inbound::SoundTriggerLimited(limited) => scene.trigger_sound_limited(&limited),
        Inbound::CollisionSound(delivery) => scene.apply_collision_delivery(&delivery, physics),
        Inbound::CollisionEvents {
            event,
            prim,
            colliders,
        } => scene.send_collision_event(event, prim, &colliders, physics),
        Inbound::LoopSound(sound) => scene.loop_sound(&sound),
        Inbound::SendSound(sound) => scene.send_sound(&sound),
        Inbound::AdjustSoundGain(change) => scene.adjust_sound_gain(&change),
        Inbound::PreloadSound(sound) => scene.preload_sound(&sound),
        Inbound::StopSound(object_id) => scene.stop_sound(object_id),
        Inbound::SetSoundQueueing {
            object_id,
            queueing,
        } => scene.set_sound_queueing(object_id, queueing),
        Inbound::RefreshMapVisibility { agent } => scene.refresh_map_visibility(agent),
        Inbound::EstateCovenantRequest { agent } => scene.estate_covenant_request(agent),
        Inbound::RequestRegionInfo { agent } => scene.send_region_info_to_client(agent),
        Inbound::ViewerEffect { agent, effects } => scene.process_viewer_effect(agent, &effects),
        Inbound::ObjectLink {
            agent,
            parent,
            children,
        } => scene.link_objects(agent, parent, &children),
        Inbound::ObjectDelink { agent, local_ids } => scene.delink_objects(agent, &local_ids),
        Inbound::ObjectGrab {
            agent,
            local_id,
            surface,
        } => scene.apply_object_grab(agent, local_id, surface),
        Inbound::ObjectGrabUpdate {
            agent,
            object_id,
            grab_position,
            surface,
        } => scene.apply_object_grab_update(agent, object_id, grab_position, surface),
        Inbound::ObjectDeGrab {
            agent,
            local_id,
            surface,
        } => scene.apply_object_de_grab(agent, local_id, surface),
        Inbound::ObjectSpinStart { agent, object_id } => {
            scene.apply_object_spin_start(agent, object_id)
        }
        Inbound::ObjectSpinUpdate {
            agent,
            object_id,
            rotation,
        } => scene.apply_object_spin_update(agent, object_id, rotation),
        Inbound::ObjectSpinStop { agent, object_id } => {
            scene.apply_object_spin_stop(agent, object_id)
        }
        Inbound::ObjectDuplicate {
            agent,
            group_id,
            offset,
            flags,
            local_ids,
        } => scene.duplicate_objects(agent, group_id, offset, flags, &local_ids),
        Inbound::ObjectDuplicateOnRay {
            agent,
            group_id,
            flags,
            ray_start,
            ray_end,
            ray_target,
            copy_centers,
            copy_rotates,
            local_ids,
        } => scene.duplicate_on_ray(
            agent,
            group_id,
            flags,
            ray_start,
            ray_end,
            ray_target,
            copy_centers,
            copy_rotates,
            &local_ids,
        ),
        Inbound::ObjectOwner {
            agent,
            owner_id,
            group_id,
            local_ids,
        } => scene.apply_object_owner(agent, owner_id, group_id, &local_ids),
        Inbound::EconomyDataRequest { agent } => {
            // `EconomyDataRequestHandler` (698–706) reads the module's fields
            // and `RegionInfo.ObjectCapacity`. An unregistered module left no
            // subscriber (`OnNewClient` 295–305 runs only inside `AddRegion`'s
            // guard), so nothing goes out.
            if let Some(data) = scene
                .money
                .economy_data(scene.parcel_region.object_capacity)
            {
                scene.send(&agent, AvatarPacket::EconomyData(data));
            }
        }
        Inbound::MoneyBalanceRequest {
            agent,
            client_session,
            request_agent,
            request_session,
            transaction_id,
        } => match scene.money.send_money_balance(
            agent,
            client_session,
            request_agent,
            request_session,
            transaction_id,
        ) {
            MoneyAction::Reply(reply) => {
                scene.send(&agent, AvatarPacket::MoneyBalanceReply(reply));
            }
            MoneyAction::Alert(text) => {
                scene.send(&agent, AvatarPacket::Alert(text.to_owned()));
            }
            MoneyAction::None => {}
        },
        Inbound::RequestPayPrice { agent, object_id } => {
            // `LocateSceneClientIn` (615–627): the answer comes from the
            // scene where the agent is a live root presence — not deleted,
            // not a child. A departure removes the presence, so membership
            // is the liveness half; the frame is the agent's scene here,
            // the circuit's own region, so the search collapses to this.
            let rooted = presences
                .get(&agent)
                .is_some_and(|avatar| !avatar.body.is_child());
            // `GetSceneObjectPart(objectID)` (Scene.cs 5894) matches the
            // part by its full id and drops a deleted group (SceneGraph.cs
            // 1316–1334). `root_of_uuid` resolves the root whichever part
            // was asked, as `enqueue_family` does for the properties
            // family, and `parts_of` hides a removed one the same way.
            if rooted
                && let Some(root) = scene
                    .objects
                    .root_of_uuid(object_id)
                    .and_then(|root| scene.objects.parts_of(root).map(|(_, root)| root))
            {
                match scene.money.request_pay_price(object_id, root.pay_price) {
                    PayPriceAction::Reply(reply) => {
                        scene.send(&agent, AvatarPacket::PayPriceReply(reply));
                    }
                    PayPriceAction::None => {}
                }
            }
        }
        Inbound::SitRequest {
            agent,
            target,
            offset,
        } => scene.sit_request(agent, target, offset),
        Inbound::AgentSit { agent } => scene.agent_sit(agent),
        // Q735's Xfer machine: the posts below are the pin's event handlers
        // (`NewClient` 199-204 wires the three viewer events, and the frame
        // tick stands in for `OnRegionHeartbeatEnd` 79). Every chunk the
        // module answers with rides the feed of the transfer's own agent.
        Inbound::XferInitialise => scene.xfer.initialise(scene_now_ms()),
        Inbound::XferAddFile { file_name, data } => {
            // 159: the pin reads its own clock inside `AddNewFile`.
            let now = scene_now_ms();
            scene.xfer.add_new_file(&file_name, data, now);
        }
        Inbound::XferRequest {
            agent,
            xfer_id,
            file_name,
            task_throttle,
            ping_ms,
        } => {
            let now = scene_now_ms();
            if let crate::xfer::RequestOutcome::Started { chunks } =
                scene
                    .xfer
                    .request_xfer(agent, xfer_id, &file_name, task_throttle, ping_ms, now)
            {
                scene.deliver_xfer_chunks(chunks);
            }
        }
        Inbound::XferConfirm { xfer_id, packet } => {
            let now = scene_now_ms();
            if let crate::xfer::AckOutcome::Sent { chunks } =
                scene.xfer.ack_packet(xfer_id, packet, now)
            {
                scene.deliver_xfer_chunks(chunks);
            }
        }
        Inbound::XferAbort { agent, xfer_id } => {
            scene.xfer.abort_xfer(xfer_id);
            // Q738: `AbortXfer` reaches the download machine and the upload's
            // place through the same packet — the pin's `HandleAbortXfer`
            // (`LLClientView.cs` 10366-10370) raises `OnAbortXfer` on the client
            // the packet arrived on, which the xfer module subscribes on every
            // client (`XferModule.cs` 203) and the estate module subscribes only
            // on the one that asked (`EstateManagementModule.cs` 1846,
            // unsubscribed at 1809) — so the download answers any client's id
            // (`XferModule.cs` 306) and the upload answers one client's, and only
            // on its own id (`EstateManagementModule.cs` 1725).
            scene.abort_terrain_upload(agent, xfer_id);
        }
        Inbound::XferUploadPacket {
            agent,
            xfer_id,
            packet,
            data,
        } => scene.apply_xfer_upload_packet(agent, xfer_id, packet, &data, map.is_some()),
        // Q856's task-inventory file: the viewer asked for one prim's contents.
        Inbound::RequestTaskInventory { agent, local_id } => {
            scene.apply_request_task_inventory(agent, local_id)
        }
        // Q915's task-inventory move: the viewer dragged one item out of one
        // prim's contents.
        Inbound::MoveTaskInventory {
            agent,
            local_id,
            item_id,
            folder_id,
            generation,
        } => scene.apply_move_task_inventory(agent, local_id, item_id, folder_id, generation),
        // Q939's asset transfer: the viewer opened a notecard or a script and
        // asked for the asset behind it, or sent the (155) packet the pin
        // registers an empty handler for.
        Inbound::TransferRequest {
            agent,
            transfer_id,
            channel_type,
            source_type,
            params,
        } => scene.apply_transfer_request(agent, transfer_id, channel_type, source_type, params),
        Inbound::TransferAbort {
            agent,
            transfer_id,
            channel_type,
        } => scene.apply_transfer_abort(agent, transfer_id, channel_type),
        // Q938's task-inventory delete: the viewer took one item out of one prim's
        // contents.
        Inbound::RemoveTaskInventory {
            agent,
            local_id,
            item_id,
            generation,
        } => scene.apply_remove_task_inventory(agent, local_id, item_id, generation),
        Inbound::TerrainDecoded {
            agent,
            name,
            decoded,
        } => scene.apply_terrain_decoded(agent, name, decoded, map),
        #[cfg(test)]
        Inbound::XferClockShift { ms } => {
            // The first tick waits 30 s past the open (70), the gate is
            // 750 ms (119), and a stalled transfer's resend waits out its own
            // deadline against the stamp `SendBurst` left in real time (403,
            // 457-486): shifting the tick's reading forward opens all three on
            // the next frame. The expiry sweep's gate stays shut for a shift
            // under its 330 s (71 plus the 120 s gate, 184).
            scene.xfer.shift_tick_clock(ms);
        }
    }
}

impl Avatar {
    /// A presence, and its first actor drawn from the region's counter.
    ///
    /// `serials` is the region's one [`ActorSerials`] and the same handle the
    /// scene holds, so the number this presence's actor carries and the number
    /// a seat built for it is stamped with come from one counter and agree
    /// before either is written (Q981's fix round). Every route that builds a
    /// presence goes through here, which is what makes the draw region-wide and
    /// not per presence.
    pub(super) fn new(
        agent: Uuid,
        pose: Presence,
        fly_slow: bool,
        serials: Arc<ActorSerials>,
    ) -> Self {
        let mut body = Body::new(&pose, serials);
        body.set_agent(agent);
        body.set_fly_slow(fly_slow);
        let interest = Interest {
            busy: true,
            last_position: pose.position,
            last_draw: -1000.0,
            last_ms: 0,
        };
        Self {
            body,
            pose,
            // `GetMass` (6281-6291) over a presence the pin has not made an
            // actor for: `PhysicsActor` is null, so it answers
            // `m_lastKnownMass`, whose field initialiser is the default `0f`.
            // [`Self::add_actor`] writes both from the moment the actor exists.
            // Q465a's review round.
            mass: 0.0,
            last_known_mass: 0.0,
            // `ScenePresence.cs` 311: `public Vector4 CollisionPlane =
            // Vector4.UnitW;`. Only the character leg writes anything else.
            collision_plane: crate::terse::UNIT_W,
            // `ScenePresence.cs` 345-346: `private List<uint> m_lastColliders =
            // new();` and `private bool m_lastLandCollide;`. A fresh presence
            // has no collision state. Q842b2 (P4.20d2b).
            last_colliders: Vec::new(),
            last_land_collide: false,
            overrides: AnimationOverrides::default(),
            controls: ControlState::default(),
            // 1243: the constructor's `HealRate = 0.5f`, with the frame's own
            // `FrameTime` as `Scene.FrameTime` (1047–1048).
            health: AvatarHealth::new(FRAME_TIME),
            gate: ChildGate::default(),
            presence: crate::npc::PresenceType::default(),
            npc: None,
            parcel: None,
            parcel_hide: false,
            last_move: pose.position,
            // 1226: `AbsolutePosition = posLastMove = posLastSignificantMove =
            // CameraPosition =` the spawn pose. `lastKnownAllowedPosition`
            // (308) is not in that chain and keeps its zero.
            pos_last_significant_move: pose.position,
            last_known_allowed: [0.0; 3],
            forced: false,
            forced_from: None,
            // 1184 leaves a fresh presence movable, and no freeze has run.
            frozen_until: None,
            // 1112's `m_inTransit` carries no initialiser, so a fresh presence
            // starts at `false` as the pin's does, and the first update this
            // presence receives is what writes it.
            in_transit: false,
            // 1206 sets `IsInLocalTransit = true` in the constructor, so a fresh
            // presence starts at the opposite of the `false` above: the word the
            // cap's guard needs to be false is the one the pin's constructor
            // turns on. Q762.
            in_local_transit: true,
            // `LLClientView.m_activeGroupID` has no initialiser at 418, so a
            // fresh session's cached active group is `UUID.Zero` and the cap's
            // zero-id fallback at 2210 breaks rather than reading the store.
            // The region posts the constructor's `RefreshGroupMembership`
            // result (`ScenePresence.cs` 1253) right after this `Arrive`, so the
            // fallback reads the resolved group from the first request on. A
            // zero posts nothing, which leaves this the value a region with no
            // active group — or one whose lookup failed — leaves it (Q762).
            active_group: Uuid::nil(),
            interest,
            owner: Uuid::nil(),
            seat: None,
            attachments: AttachmentList::default(),
            appearance_attachments: super::scene_detach::AppearanceAttachments::default(),
            attachments_unread: false,
            attachment_changes: super::attachment_changes::AttachmentChanges::default(),
            got_attachments_data: false,
            viewer_address: None,
        }
    }

    /// `ScenePresence.PresenceType`'s setter (`ScenePresence.cs` 130–137),
    /// whose setter also sets `IsNPC`. It writes the animator's sequence source
    /// beside the kind and not the kind alone (Q637): the pin's animator reads
    /// `ControllingClient.NextAnimationSequenceNumber` at every site that takes
    /// a sequence number, and an `IsNPC` presence's controlling client is the
    /// `NPCAvatar`, which answers 1 and spends nothing (`NPCAvatar.cs`
    /// 654–658) where a viewer's `LLClientView` counter climbs from a
    /// clock-masked start. Seating an NPC through the field alone would leave
    /// the animator taking from the wrong client, so the seat's two entries —
    /// `Request::AddNpc` and `Scene::create_npc` — go through here, and a test
    /// that seats an NPC to measure an animation does too.
    pub(super) fn set_presence(&mut self, presence: crate::npc::PresenceType) {
        self.presence = presence;
        self.body
            .set_bot_client(presence == crate::npc::PresenceType::Npc);
    }

    /// `AddToPhysicalScene` (`ScenePresence.cs` 5527-5561 at Pin10): the actor
    /// this presence holds, and the mass it carries. `MakeRootAgent` (1435, the
    /// call `CompleteMovement` makes at 2375) reaches it twice, at 1628 and
    /// 1633, and so do the sit and fly paths at 1888, 1905, 2789, 3418, 4981
    /// and 5359; the actor's own `JoltCharacter` constructor (108) writes
    /// `_mass = MassFor(size)` over the box `AddToPhysicalScene` hands
    /// `AddAvatar` at 5550-5552.
    ///
    /// `stored_height` is the wearer's `AvatarAppearance.AvatarHeight` (the Z of
    /// `AvatarSize`, carried by [`crate::avatars::AvatarLook::height`]). The pin
    /// passes `Appearance.AvatarBoxSize` to `AddAvatar`; that box is built by
    /// `AvatarAppearance.SetSize` (488-514): the height clamps to 0.1..32, gains
    /// `AVBOXAJUST` 0.2, and floors at `AVBOXMINZ` 1.2. [`crate::sit::
    /// avatar_box_for_height`] reproduces that computation, and
    /// [`ferroan_physics::mass_for`] of the resulting box is the pin's `MassFor`
    /// (134-138) over `DefaultAvatarMass` (125). A zero or non-finite height
    /// takes the 1.9 default the pin takes at 5540-5542 (D210 for non-finite),
    /// producing the default box `[0.45, 0.6, 2.1]` and the default mass
    /// 1.954922.
    ///
    /// The box sizes the mass here and nothing else. The actor is still created
    /// at [`ferroan_physics::DEFAULT_AVATAR_SIZE`], the size
    /// `frame/character.rs`'s `MarkerRequest` passes at 663 and the character
    /// descriptor derives the capsule from
    /// (`crates/ferroan-physics/src/character.rs` 351-352), so a wearer shaped
    /// off the default answers a height-scaled mass and a default capsule where
    /// the pin's one box sizes both — `_size = size` (102) and
    /// `CapsuleFromSize(size, …)` (107, 115-121) beside the `_mass` at 108. The
    /// capsule is `crates/ferroan-physics`'s port of that constructor and not
    /// this file's; `docs/found/Q465a.md` records what that leaves.
    ///
    /// The pin's error branch — an actor already held is logged and overwritten
    /// (5533-5538) — has no counterpart: [`Body::new_actor`] writes the same
    /// flag twice and clears the contact, as a new actor's does.
    /// Q465a's review round, FIX 1.
    pub(super) fn add_actor(&mut self, stored_height: f32) {
        // `AddToPhysicalScene` (1628, 1633) calls `scene.AddAvatar` (5550) for a
        // fresh actor, and a fresh `CharacterVirtual`'s `_jumpLatched` starts
        // false (`JoltCharacter.cs` 56): any press the animator still holds
        // belonged to the actor this one replaces and dies here (Q981).
        self.body.drop_jump_press();
        self.body.new_actor();
        let box_size = crate::sit::avatar_box_for_height(stored_height);
        self.mass = ferroan_physics::mass_for(box_size);
    }

    /// `RemoveFromPhysicalScene` (`ScenePresence.cs` 1821-1836 at Pin10): the
    /// actor goes, and a positive mass stays behind as
    /// [`Self::last_known_mass`]. `MakeChildAgent` (1744, whose `RemoveFromPhysicalScene`
    /// call is at 1791) is the call this port reaches; the sit, crossing and
    /// teleport paths reach the same method at the pin (1289, 1885, 1901, 2776,
    /// 3520, 3738, 3817, 3950, 4961, 5358) and Ferroan takes no actor away on
    /// any of them, so nothing is lost by writing it here and not there — except
    /// the jump press, which belonged to the actor each of those ten took away
    /// and would have been written onto the next one (Q981). Seven of the ten
    /// clear it through the same `Body::drop_jump_press` — 1885, 1901, 2776,
    /// 3520, 3738, 3817 and 3950 — and three need nothing: 1289, where the
    /// presence itself goes, 4961, which has no counterpart here, and 5358,
    /// whose call sits inside the pin's own comment block at 5353-5361.
    /// docs/found/Q981.md has the row for each.
    ///
    /// A presence that holds no actor keeps what it remembered: the pin's
    /// `Interlocked.Exchange` finds null and the `if (pa != null)` body does not
    /// run (1823-1824). Q465a's review round.
    pub(super) fn remove_actor(&mut self) {
        // 1821-1836's `Interlocked.Exchange` nulls `m_physActor` and the scene
        // destroys the `CharacterVirtual` and the query marker with it
        // (`JoltScene.cs` 1000-1003), so the latch the removed actor took goes
        // too and is not carried to the next one (Q981). Ungated as the pin's is:
        // only the mass below remembers a presence that holds none.
        self.body.drop_jump_press();
        if self.body.has_actor() && self.mass > 0.0 {
            self.last_known_mass = self.mass;
        }
        self.body.set_actor(false);
        self.mass = 0.0;
    }

    /// `ScenePresence.GetMass` (`ScenePresence.cs` 6281-6291 at Pin10): "The
    /// mass of the physics actor; while the avatar has no actor, the last mass
    /// it had (0 if it never had one)." The two arms are [`Self::mass`] and
    /// [`Self::last_known_mass`], and [`Body::has_actor`] is the pin's
    /// `PhysicsActor is null`.
    ///
    /// The pin's own positive-mass write on read (6288-6289) is not here; the
    /// field's comment says why that is the same number in every path this port
    /// reaches. Q465a's review round.
    #[must_use]
    pub(super) fn get_mass(&self) -> f32 {
        if self.body.has_actor() {
            self.mass
        } else {
            self.last_known_mass
        }
    }
}
