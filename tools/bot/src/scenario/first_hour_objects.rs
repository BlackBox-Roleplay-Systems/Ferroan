// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The two object steps of the first-hour walk that take an object and rez it
//! back: `take-object` and `rez-object` (Q935).
//!
//! Both doors are read off the pin's own dispatch, but only the take's answer is
//! new to the walk. `UpdateCreateInventoryItem` (267) is in no answer list the
//! walk had before this item and needs a predicate to read it, so the message
//! number, the predicate and the request builder sit in this file, where the
//! three that have to agree are in one place and a test can hold them together.
//! The rez's answer is not new -- it is the `ObjectUpdate` the build and the copy
//! are already answered with, asked by the same [`super::first_hour::Seek::NewPrim`]
//! -- so the rez arm stays in the walk and only its request builder lives here,
//! as the note under `rez-object` says. The walk keeps the two `knock` arms, the
//! two [`answers`] entries and the wait that reads a take.
//!
//! # `take-object`
//!
//! The door is `DeRezObject` (291) with `AgentBlock.Destination` set to
//! `DeRezAction.Take`, which is 4 at `IScene.cs` 47-55. `LLClientView`'s
//! `HandlerDeRezObject` (9217-9275 at Pin10 `7dbaf74dd6`) collects the local ids
//! and invokes `OnDeRezObject` (9273-9274) with `AgentBlock.DestinationID`;
//! `numberPackets` is read at 9226 and a `PacketCount` of one falls to the `else`
//! at 9264 and so needs no transaction id from 9227.
//!
//! `Scene.DeRezObjects` (`Scene.Inventory.cs` 2870) puts a group whose take
//! permission passes into `takeDeleteGroups` (declared 2878, added at 2947, 2963,
//! 2976 and 2984) and hands those to
//! `m_asyncSceneObjectDeleter.DeleteToInventory(action, destinationID,
//! takeDeleteGroups, remoteClient, true)` (3018-3019), the last argument being
//! `permissionToDelete`. `AsyncSceneObjectGroupDeleter.InventoryDeQueueAndDelete`
//! (114) runs that on a background thread: `invAccess.CopyToInventory(...)` at
//! 130, and then, because `permissionToDelete` is true,
//! `m_scene.DeleteSceneObject(g, true)` at 131-135 for every group.
//!
//! `InventoryAccessModule.CopyBundleToInventory` (496, 569-641) is what answers.
//! `CreateItemForObject` (722-889) numbers the item with `ID = UUID.Random()`
//! (879-886, the id at 881) and the bundle's own code stores a real asset for it
//! -- `CreateAsset(name, desc, (sbyte)AssetType.Object, ...)` and
//! `m_Scene.AssetService.Store(asset)` at 605-610, then `item.AssetType` and
//! `item.AssetID` at 614-615 -- so `m_Scene.AddInventoryItem(item)` at 631 and,
//! because the taker is the object's owner, `if (isowner)` at 633 holds and
//! `remoteClient.SendInventoryItemCreateUpdate(item, 0)` runs at 635. That sender
//! (`LLClientView.cs` 2867-2918) is the `UpdateCreateInventoryItem` (267) packet:
//! `AgentData.AgentID` is the recipient's own id (2876), `AgentData.TransactionID`
//! is the zero it was called with (2878), and one `InventoryData` block carries
//! `ItemID = Item.ID` (2883), `AssetID` (2884), `Description` (2887),
//! `FolderID = Item.Folder` (2889), `InvType` (2890), `Name` (2891) and `Type`
//! (2895), and `OutPacket` sends it on the Asset throttle at 2917.
//!
//! **The 267 on the taker's own circuit is the step's answer, and it is the only
//! packet that carries the item's id**, which is what `rez-object` has to ask
//! for. `DeRezAck`, 292 in the message template, has **zero occurrences in the
//! pinned C# tree** -- the symbol is never named there, sent or received -- so
//! it is not a candidate. The second thing the pin sends is the `KillObject` (16) that
//! `DeleteSceneObject` broadcasts, and it is deliberately not the answer: it is
//! a broadcast the standing observer's circuit carries too, it names a local id
//! the walk already holds from the build, and an auto-return sends the same
//! packet, so it cannot say the take stored anything.
//!
//! Two things this leaves in the region, recorded because the brief asks that a
//! second run give the same table. With `Take` the object is deleted, so
//! `Built::first` is stale afterwards; no later step of this walk reads it. And
//! the walk names no destination folder, so `AgentBlock.DestinationID` stays zero
//! and the pin routes the item itself: neither the `Delete` branch at 794 nor the
//! `Return` branch at 807 fires for a `Take`, `folder` is still null at 813, and
//! the take of one's own object reaches the catch-all at 829-833, which puts it in
//! the taker's **Lost and Found** folder. `FolderID = Item.Folder` (2889) carries
//! that folder's id and not a zero, and the `Take` override at 839-867 leaves it
//! alone because a freshly built prim has no `FromFolderID`. Nothing in this walk
//! fetches inventory, so nothing reads that folder and the item stays numbered for
//! the rez. [tools/take-oracle](../../../../tools/take-oracle/README.md) records the
//! same routing from compiled C# and its `FromFolderID` gap is untouched here.
//!
//! # `rez-object`
//!
//! The door is `RezObject` (293). `HandlerRezObject` (`LLClientView.cs`
//! 9197-9208) has **no** session or agent guard -- unlike `HandleRezScript`
//! (10652-10686), which returns silently unless both match -- and hands
//! `InventoryData.ItemID`, `RezData.RayEnd`, `RayStart`, `RayTargetID`,
//! `BypassRaycast`, `RayEndIsIntersection`, `RezSelected`, `RemoveItem` and
//! `FromTaskID` to `OnRezObject`.
//!
//! `Scene.RezObject` (`Scene.Inventory.cs` 3269) takes the user-inventory route
//! when `fromTaskID.IsZero()` (3278), which is what this sends: the call at 3284
//! and not the `GetSceneObjectPart(fromTaskID)` route at 3289.
//! `InventoryAccessModule.RezObject` (902-930) then does
//! `GetItem(remoteClient.AgentId, itemID)` (908), falls back to the script library
//! (912) and returns null -- sending nothing at all -- when the item is absent
//! (914, 921); at 949-950 it returns null on a zero `AssetID`, which is why the
//! take's asset matters.
//! `Scene.GetNewRezLocation` (`Scene.cs` 2517-2675) skips the raycast when
//! `RayEndIsIntersection` is set and takes `pos = RayEnd` (2667), so the prim is
//! created at the place the walk drew.
//!
//! **That is why `rez-object` needs no `Seek` of its own.** Its answer is the
//! `ObjectUpdate` broadcast naming a prim at a drawn place that the walk has not
//! seen before, which is `Seek::NewPrim` already, asked by the build and the
//! copy. The step differs from those only in the packet that goes out.

use super::world;
use crate::session::Agent;
use ferroan_protocol::msgs::{DeRezObject, RezObject, UpdateCreateInventoryItem};
use ferroan_protocol::{IncomingPacket, Msg, MsgId};
use glam::Vec3;
use uuid::Uuid;

/// `DeRezAction.Take` (`IScene.cs` 47-55 at Pin10 `7dbaf74dd6`): the object goes
/// into the taker's inventory *and* out of the region, because
/// `Scene.DeRezObjects` hands it to the deleter with `permissionToDelete` true
/// (`Scene.Inventory.cs` 3018-3019).
///
/// Not `TakeCopy` (1), which `world::take_copy` sends: that one copies and leaves
/// the object standing, and answers with the same 267 but no `KillObject`. "Take
/// an object" in a viewer is the menu item this value is.
const DE_REZ_TAKE: u8 = 4;

/// The message that answers [`take_read`], and the only one that does.
///
/// Held beside the predicate rather than in the walk's own answer lists because
/// the two cannot come apart: a list naming a message the predicate does not read
/// is a step that can never answer, and a predicate reading a message the list
/// does not name is a step whose wait never runs.
pub(super) static TAKE_ANSWERS: [MsgId; 1] = [UpdateCreateInventoryItem::ID];

/// The callback the take's answer carries: the zero
/// `CopyBundleToInventory` passes to `SendInventoryItemCreateUpdate`
/// (`InventoryAccessModule.cs` 635 at Pin10 `7dbaf74dd6`), and the one number of
/// the four this walk's creates carry that belongs to no step of its own.
///
/// A constant, because there is one take and one answer to it. [`take_read`]
/// takes the number as an argument for the same reason
/// [`super::first_hour_inventory::create_read`] does: the caller says which
/// question it asked and the predicate says what came back, so the number lives
/// beside the walk that asks it and not inside the predicate that reads it.
pub(super) const TAKE_CALLBACK: u32 = 0;

/// What the region's answer to a take carries: the inventory item it stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Taken {
    /// `InventoryData.ItemID` -- the id `rez-object` asks for by.
    ///
    /// The asset id is not carried alongside it although the block has one: the
    /// walk never asks for an asset, and a field nothing reads is a field a later
    /// reader takes for a fact.
    pub item: Uuid,
}

/// What an arriving packet is to a take's wait.
///
/// The same three-way split [`super::first_hour::Read`] makes, and for the same
/// reason: a packet that carries the step's message number and is not its answer
/// is a region that answered wrongly, which is a [`super::first_hour::Verdict::Fail`]
/// and not a [`super::first_hour::Verdict::Missing`].
#[derive(Debug, PartialEq, Eq)]
pub(super) enum TakeRead {
    /// The packet is the take's answer.
    Answer(Taken),
    /// The packet is a `UpdateCreateInventoryItem` about the walker's own
    /// inventory and its fields are not the ones a take answers with.
    Wrong(String),
    /// The packet is traffic that happened to be in flight, or a create addressed
    /// to another agent. Kept out of the verdict, which is the whole point.
    Other,
}

/// Read one packet as the answer to a take asked by `who` with `callback`.
///
/// Five questions, in the order the packet can answer them, and the first is the
/// message number rather than the last one: a zero-length body decodes to
/// zero-valued fields rather than failing, which is why the empty body below is
/// [`TakeRead::Other`] and not a wrong answer.
///
/// The agent id is then read as a third thing and not two. A create addressed to
/// nobody -- a nil agent id, which is what an empty or truncated body decodes to
/// -- is traffic and stays [`TakeRead::Other`], while one addressed to another
/// agent is the region answering the walker's take with somebody else's inventory
/// item and is [`TakeRead::Wrong`]. `SendInventoryItemCreateUpdate` writes the
/// recipient's own id into `AgentData.AgentID` (`LLClientView.cs` 2876), so a
/// create on the taker's circuit that names anyone else was written wrong by the
/// region and not misdelivered.
///
/// **The callback is the question this step asked, and a block carrying another
/// question's number is [`TakeRead::Other`] and not [`TakeRead::Wrong`].** The
/// pin passes zero on a take -- `CopyBundleToInventory` ends with
/// `remoteClient.SendInventoryItemCreateUpdate(item, 0)` at
/// `InventoryAccessModule.cs` 635 -- and the three creates of the walk behind it
/// each name their own number (901 to 903, `super::first_hour::{NOTE,SCRIPT,COPY}_CALLBACK`).
/// A create on the taker's circuit carrying one of those numbers is therefore
/// this walk's own answer to a question it already asked and got, and reading it
/// as a wrong answer would put this step's FAIL on a packet that is not this
/// step's.
///
/// The hazard runs both ways, and the second way is the finding this argument is
/// here for: a take whose own answer arrived late would have its 267 read by
/// `copy-item`, whose predicate matched on the message number and the agent id
/// alone. That is what a loopback run did -- the only reply on the circuit was a
/// copy carrying 903, the take recorded a PASS, and the copy's id went to the rez
/// step behind it as an item the walk had never been given. What the callback
/// buys is the absence: a region that answers a take with no block carrying *this*
/// number has not answered it, the wait runs out, and the row records a
/// [`super::first_hour::Verdict::Missing`] a gaps line can excuse.
///
/// **The take reads no more of the block than the number**, and the create reader
/// beside it reads the approval flag and the folder as well. The two are not the
/// same question. `SendInventoryItemCreateUpdate` is called only after
/// `m_Scene.AddInventoryItem(item)` (`InventoryAccessModule.cs` 631 and 635), so a
/// 267 carrying the take's number on the taker's own circuit already says the item
/// is stored; and the walk names no destination folder for a take --
/// `AgentBlock.DestinationID` stays zero and the item goes to Lost and Found by
/// the catch-all at 829-833, as the module documentation above gives -- so there
/// is no folder an answer could be checked against. The create steps name a folder
/// in their request and read it back at `LLClientView.cs` 2889, which is a fact
/// the chain runs on.
///
/// The item id is the last question and the one the step exists for. A take that
/// stored nothing has nothing to rez, and a nil id is what
/// `CreateItemForObject` never produces: it numbers the item with
/// `UUID.Random()` (`InventoryAccessModule.cs` 877-884) before the block is built
/// from it.
pub(super) fn take_read(packet: &IncomingPacket, who: Uuid, callback: u32) -> TakeRead {
    if packet.id != UpdateCreateInventoryItem::ID {
        return TakeRead::Other;
    }
    let Ok(update) = packet.decode::<UpdateCreateInventoryItem>() else {
        return TakeRead::Wrong("an inventory create that would not decode".to_string());
    };
    if update.agent_data.agent_id.is_nil() {
        return TakeRead::Other;
    }
    if update.agent_data.agent_id != who {
        return TakeRead::Wrong(format!(
            "an inventory create for {} on the circuit of {}",
            update.agent_data.agent_id, who
        ));
    }
    let Some(block) = update
        .inventory_data
        .iter()
        .find(|block| block.callback_id == callback)
    else {
        // Not a wrong answer: another question of this walk's, answered, or a take
        // the walk has not heard back from yet. See the paragraph above.
        return TakeRead::Other;
    };
    if block.item_id.is_nil() {
        return TakeRead::Wrong(format!(
            "an inventory create for the walker that numbered no item for callback {callback}"
        ));
    }
    TakeRead::Answer(Taken {
        item: block.item_id,
    })
}

/// The `DeRezObject` the take step sends: one object, taken, in one packet.
///
/// `world::delete_object` builds the message and [`world::take_copy`] changes its
/// destination, and this follows that shape rather than the packet's own: the
/// local id block, the agent block and the `PacketCount` of one are the same in
/// all three, and the action is the only field that differs. `PacketNumber` and
/// `TransactionID` stay zero because `HandlerDeRezObject` (9231-9262) reads them
/// only on the multi-packet branch, which a count of one does not take.
///
/// `AgentBlock.DestinationID` stays zero for the reason the module documentation
/// gives: the walk knows no inventory folder.
pub(super) fn take(agent: Agent, local_id: u32) -> DeRezObject {
    let mut message = world::delete_object(agent, local_id);
    message.agent_block.destination = DE_REZ_TAKE;
    message
}

/// The `RezObject` the rez step sends: the item the take numbered, at the place
/// the walk drew.
///
/// `RayEndIsIntersection` is what puts the prim there. `Scene.GetNewRezLocation`
/// (`Scene.cs` 2667 at Pin10 `7dbaf74dd6`) skips the raycast and takes `RayEnd`
/// as the position when it is set, so the prim lands where the step's answer is
/// looked for and not somewhere the region decided; without it the prim's place
/// is the region's own and [`super::first_hour::Seek::NewPrim`] would be looking
/// for it at a place it never went.
///
/// `FromTaskID` is zero, which is the user-inventory route
/// (`Scene.Inventory.cs` 3269-3287): anything else asks the script engine for a
/// task inventory item this walk has none of. `RemoveItem` is false, so the item
/// the take stored survives the rez; `RezSelected` is false, so the region does
/// not select the new prim on the walker's behalf.
///
/// `InventoryData`'s other fields stay at their defaults. The handler reads only
/// `ItemID` (`LLClientView.cs` 9202-9207) and
/// `InventoryAccessModule.RezObject` re-reads the item from the inventory service
/// (902-931), so the type, the inv type, the name and the permissions a viewer
/// fills in are not read at all on this path.
pub(super) fn rez_object(agent: Agent, item: Uuid, at: Vec3) -> RezObject {
    let mut message = RezObject::default();
    message.agent_data.agent_id = agent.agent_id;
    message.agent_data.session_id = agent.session_id;
    message.rez_data.bypass_raycast = 1;
    message.rez_data.ray_start = at;
    message.rez_data.ray_end = at;
    message.rez_data.ray_end_is_intersection = true;
    message.inventory_data.item_id = item;
    message
}

#[cfg(test)]
mod tests {
    use super::{
        DE_REZ_TAKE, TAKE_ANSWERS, TAKE_CALLBACK, TakeRead, Taken, rez_object, take, take_read,
    };
    use crate::session::Agent;
    use ferroan_protocol::msgs::{
        ObjectUpdate, UpdateCreateInventoryItem, update_create_inventory_item,
    };
    use ferroan_protocol::{IncomingPacket, Msg, MsgId, Writer};
    use glam::Vec3;
    use uuid::Uuid;

    const AGENT: Agent = Agent {
        agent_id: Uuid::from_u128(1),
        session_id: Uuid::from_u128(2),
        circuit_code: 7,
    };
    const OTHER: Uuid = Uuid::from_u128(3);
    const ITEM: Uuid = Uuid::from_u128(4);
    const LOCAL: u32 = 439519862;
    const AT: Vec3 = Vec3::new(131.25, 122.5, 24.0);
    /// `CopyInventoryItem`'s callback: the first-hour walk's copy step, named 903
    /// at `super::first_hour::COPY_CALLBACK`, and one of the three numbers the
    /// walk's creates carry beside the zero a take is answered with.
    const LATE_CALLBACK: u32 = 903;

    /// One packet, encoded the way the region encodes one.
    fn packet_of<M: Msg>(id: MsgId, message: &M) -> IncomingPacket {
        let mut writer = Writer::new();
        message.encode_body(&mut writer);
        IncomingPacket {
            flags: 0,
            sequence: 1,
            id,
            body: writer.buf,
            acks: Vec::new(),
            extra: Vec::new(),
            expanded_len: 0,
        }
    }

    /// A packet carrying this body under the step's message number.
    fn body_packet(id: MsgId, body: Vec<u8>) -> IncomingPacket {
        IncomingPacket {
            flags: 0,
            sequence: 1,
            id,
            body,
            acks: Vec::new(),
            extra: Vec::new(),
            expanded_len: 0,
        }
    }

    /// A packet carrying the step's message number and no body at all.
    fn empty_body(id: MsgId) -> IncomingPacket {
        body_packet(id, Vec::new())
    }

    /// The 267 the pin builds for a take, with only the three fields the predicate
    /// reads filled in.
    fn create(who: Uuid, item: Uuid) -> IncomingPacket {
        create_with(who, item, TAKE_CALLBACK)
    }

    /// The same 267 with the block carrying `callback` rather than the zero a take
    /// is answered with.
    fn create_with(who: Uuid, item: Uuid, callback: u32) -> IncomingPacket {
        let mut message = UpdateCreateInventoryItem::default();
        message.agent_data.agent_id = who;
        message
            .inventory_data
            .push(update_create_inventory_item::InventoryData {
                item_id: item,
                callback_id: callback,
                ..Default::default()
            });
        packet_of(UpdateCreateInventoryItem::ID, &message)
    }

    /// The take asks for the take action and no other, and for the one object the
    /// build rezzed.
    ///
    /// Mutating `DE_REZ_TAKE` to `TakeCopy` (1) reddens this: a take copy leaves
    /// the object standing and sends no `KillObject`, so the step would be
    /// teaching a different exchange from the one the brief names.
    #[test]
    fn the_take_asks_for_a_take_of_one_object() {
        let message = take(AGENT, LOCAL);
        assert_eq!(message.agent_block.destination, DE_REZ_TAKE);
        assert_eq!(message.agent_block.destination, 4);
        assert_eq!(message.agent_block.packet_count, 1);
        assert_eq!(message.object_data.len(), 1);
        assert_eq!(message.object_data[0].object_local_id, LOCAL);
        assert_eq!(message.agent_data.agent_id, AGENT.agent_id);
        assert_eq!(message.agent_data.session_id, AGENT.session_id);
    }

    /// The rez asks for the numbered item and puts it at the drawn place.
    ///
    /// Mutating `ray_end_is_intersection` to false reddens this: the region then
    /// raycasts instead of taking `RayEnd` (`Scene.cs` 2667) and the prim lands
    /// wherever it decides, which is a place the step's answer is not looked for
    /// at. Mutating `from_task_id` reddens it for the other reason: a non-zero
    /// task id asks for a task inventory item this walk has none of
    /// (`Scene.Inventory.cs` 3269-3287).
    #[test]
    fn the_rez_asks_for_the_item_at_the_place_drawn() {
        let message = rez_object(AGENT, ITEM, AT);
        assert_eq!(message.inventory_data.item_id, ITEM);
        assert_eq!(message.rez_data.ray_end, AT);
        assert!(
            message.rez_data.ray_end_is_intersection,
            "the prim would land where the region decided and not where the walk drew"
        );
        assert!(message.rez_data.from_task_id.is_nil());
        assert!(
            !message.rez_data.remove_item,
            "the rez would consume the item the take stored"
        );
        assert!(
            !message.rez_data.rez_selected,
            "the region would select the new prim on the walker's behalf"
        );
        assert_eq!(message.agent_data.agent_id, AGENT.agent_id);
        assert_eq!(message.agent_data.session_id, AGENT.session_id);
    }

    /// A create for the walker that numbers an item is the take's answer, and it
    /// carries the id the rez step asks for by.
    #[test]
    fn a_create_for_the_walker_answers() {
        assert_eq!(
            take_read(&create(AGENT.agent_id, ITEM), AGENT.agent_id, TAKE_CALLBACK),
            TakeRead::Answer(Taken { item: ITEM })
        );
    }

    /// A create carrying **another step's** callback is not the take's answer,
    /// however exactly it is addressed to the walker.
    ///
    /// The take's own call passes zero: `CopyBundleToInventory` ends with
    /// `remoteClient.SendInventoryItemCreateUpdate(item, 0)` at
    /// `InventoryAccessModule.cs` 635 at Pin10 `7dbaf74dd6`, while the three
    /// creates of the first-hour walk each name their own number -- 901, 902 and
    /// 903, `super::first_hour::NOTE_CALLBACK` and its siblings. A predicate that
    /// matched on the message number and the agent id alone reads a copy step's
    /// late answer as this take's and hands the copy's id to the rez.
    ///
    /// The reproduction of the review's first finding, run against the code before
    /// the callback went in: the block below carries 903 and the predicate answered
    /// `Answer(Taken { item: ITEM })`, which is how a loopback run recorded a take
    /// that had answered with a copy.
    #[test]
    fn a_late_create_reply_is_not_the_take() {
        assert_eq!(
            take_read(
                &create_with(AGENT.agent_id, ITEM, LATE_CALLBACK),
                AGENT.agent_id,
                TAKE_CALLBACK
            ),
            TakeRead::Other
        );
    }

    /// The message number is not the whole question: a body of none decodes to
    /// zero-valued fields rather than failing, and must not answer.
    #[test]
    fn an_empty_body_is_not_an_answer() {
        assert_eq!(
            take_read(
                &empty_body(UpdateCreateInventoryItem::ID),
                AGENT.agent_id,
                TAKE_CALLBACK
            ),
            TakeRead::Other
        );
    }

    /// A create the region cut inside the block its own count names is a wrong
    /// answer, and not the traffic an empty body is.
    ///
    /// A field that *starts* at the end of a body reads as zeroes, which is why
    /// the empty body above is [`TakeRead::Other`]; a field that starts part-way
    /// into what is missing is refused, and that is the truncation this arm exists
    /// for. The body here is the walker's own `AgentData`, the count of one block,
    /// and eight of that block's sixteen `ItemID` bytes. Mutating the arm to
    /// `Other` reddens this: a create the region cut short of the item it numbers
    /// cannot answer the take either way.
    #[test]
    fn a_create_cut_inside_its_block_is_wrong() {
        let mut message = UpdateCreateInventoryItem::default();
        message.agent_data.agent_id = AGENT.agent_id;
        let mut agent = Writer::new();
        message.agent_data.encode(&mut agent);
        let mut body = agent.buf;
        body.push(1);
        body.extend_from_slice(&ITEM.as_bytes()[..8]);
        assert!(matches!(
            take_read(
                &body_packet(UpdateCreateInventoryItem::ID, body),
                AGENT.agent_id,
                TAKE_CALLBACK
            ),
            TakeRead::Wrong(_)
        ));
    }

    /// A create addressed to another agent is the region answering the walker's
    /// take with somebody else's item, which is a wrong answer and not traffic.
    #[test]
    fn a_create_for_another_agent_is_wrong() {
        assert!(matches!(
            take_read(&create(OTHER, ITEM), AGENT.agent_id, TAKE_CALLBACK),
            TakeRead::Wrong(_)
        ));
    }

    /// A create for the walker that numbers nothing is the same question answered
    /// wrongly: there is nothing to rez, and the step exists to rez something.
    #[test]
    fn a_create_that_numbers_no_item_is_wrong() {
        assert!(matches!(
            take_read(
                &create(AGENT.agent_id, Uuid::nil()),
                AGENT.agent_id,
                TAKE_CALLBACK
            ),
            TakeRead::Wrong(_)
        ));
    }

    /// A create for the walker that names no block at all has not answered the
    /// take, and the row records a miss and not a failure.
    ///
    /// This was a [`TakeRead::Wrong`] while the predicate read the first block
    /// whatever its number, and it moved with the callback: a block list holding
    /// no entry for the take's number is the same absence as one holding entries
    /// and none of them the take's, and both mean the region has not answered
    /// *this* question. What the walk does with the difference is the reason it
    /// matters -- a wrong answer is a FAIL saying the region answered and not with
    /// what was asked for, while an absence is the wait running out into a
    /// [`super::first_hour::Verdict::Missing`] a gaps line can excuse, which is the
    /// right language for a door the server never opened.
    #[test]
    fn a_create_with_no_block_is_other() {
        let mut message = UpdateCreateInventoryItem::default();
        message.agent_data.agent_id = AGENT.agent_id;
        let packet = packet_of(UpdateCreateInventoryItem::ID, &message);
        assert_eq!(
            take_read(&packet, AGENT.agent_id, TAKE_CALLBACK),
            TakeRead::Other
        );
    }

    /// Another message is traffic, however the take step is being read.
    #[test]
    fn another_message_is_other() {
        let update = ObjectUpdate::default();
        assert_eq!(
            take_read(
                &packet_of(ObjectUpdate::ID, &update),
                AGENT.agent_id,
                TAKE_CALLBACK
            ),
            TakeRead::Other
        );
    }

    /// The answer list and the predicate are one fact. A list naming a message the
    /// predicate does not read is a step that can never answer; a predicate
    /// reading a message the list does not name is a step whose wait never runs.
    ///
    /// The callback is pinned here as a literal and not as the constant, for the
    /// reason [`the_take_asks_for_a_take_of_one_object`] asserts `DE_REZ_TAKE`
    /// beside `4`: zero is the pin's fact at `InventoryAccessModule.cs` 635 and
    /// [`TAKE_CALLBACK`] is this file's reading of it. A predicate that stopped
    /// matching on the number would still pass every test above it if the constant
    /// were allowed to move with the code.
    #[test]
    fn the_answer_list_names_what_the_predicate_reads() {
        assert_eq!(TAKE_ANSWERS, [UpdateCreateInventoryItem::ID]);
        assert_eq!(TAKE_CALLBACK, 0);
        let packet = create(AGENT.agent_id, ITEM);
        assert!(TAKE_ANSWERS.contains(&packet.id));
    }
}
