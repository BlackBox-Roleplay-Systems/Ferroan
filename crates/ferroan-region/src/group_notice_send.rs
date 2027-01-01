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

// Ported to Rust for Ferroan from
//   Addons/OpenSim.Addons.Groups/GroupsModule.cs
//     (`OnInstantMessage` 342-355 and its `GroupNotice` arm 427-533,
//      `CreateGroupNoticeIM` 1153-1207 as Q767 ported it in
//      `crates/ferroan-region/src/group_notices.rs`, `GetActiveRootClient`
//      1466-1477 as `crates/ferroan-region/src/group_notice_delivery.rs` ports
//      it, and the `m_groupNoticesEnabled` field 55 with its config read 87)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (`HandlerImprovedInstantMessage` 9126-9149)
//   OpenSim-NGC/OpenSim-Tranquillity
//    7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: 528's away list is a `Vec` this call holds and 530-531 hands
//   it to `crate::group_notice_away::GroupNoticeAway` (Q768's row P5.28b) rather
//   than to the pin's `m_noticeSender`, which the port in
//   `crates/ferroan-region/src/group_notice_away.rs` carries and which takes the
//   messages onward through the route Q944's grid send builds;
//   `HoldNoticeAttachment` (685-719) is not ported either, Q771 owning the
//   group's copy, and the notice carries the sender's item, which is what the
//   pin's own `?? item` at 501 answers when the hold returns null and what
//   case 6 of `fixtures/group-notices/group-notices.txt` records
//   (`stored_item_is_the_sender_item=1`) because the rig's inventory answers
//   `AddItem` false; 515's member list is cut at 1024 under
//   `region.group-notice-fanout` and the create paths at eight per region under
//   `region.group-notice-posts`, neither of which the pin bounds; a region with
//   no `[InventoryService] InventoryServerURI` has no service to ask at 485 and
//   answers that read with the pin's null item, which 486 admits and 495 still
//   marks as an attachment, the pin's `scene.InventoryService` never being null
//   on a loaded scene; a read that fails on the wire is logged and answered the
//   same way, 485 having no `try` of its own; 517's `member.AgentID` is stored as
//   text and narrowed by `group_chat::member_avatar`, the pin's implicit
//   conversion answering the zero id for a text that names no agent and 524
//   finding no root for it, which drops the member either way; 465's
//   `Substring(15)` counts UTF-16 units in the pin and cuts at byte 15 here,
//   taking 471-475's catch when that is not a character boundary, the recorded
//   prefix being fifteen ASCII bytes; the stored attachment name is `null` in the
//   pin when no item is attached and a `&str` here, so an empty string is stored,
//   the read answering the same empty name either way; and 508's
//   `attached.Owner.ToString()` is the owner's text, which for the sender's own
//   item is the id 480 compared and not a second field.
// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q942 (row P5.28a): the region's answer to an inbound group notice — the
//! create path `GroupsModule.OnInstantMessage`'s `GroupNotice` arm is, and the
//! fan-out that arm ends in.
//!
//! A notice is sent as an instant message and not as a capability call, so it
//! arrives on the packet the group chat session's four already ride: the viewer
//! packs an `ImprovedInstantMessage` whose `MessageBlock.Dialog` is
//! `InstantMessageDialog.GroupNotice`, 32, `HandlerImprovedInstantMessage`
//! (`LLClientView.cs` 9126-9149) builds a `GridInstantMessage` from it and raises
//! `OnInstantMessage`, and 427's `else if` is the arm this file ports. The
//! circuit's dialog switch is `crates/ferroan-client/src/circuit.rs`, the dialog
//! and the post's decoded shape `crates/ferroan-client/src/group_notice_send.rs`,
//! and the region's half is here.
//!
//! The arm is the sender's four tests and then the work: 429-430's
//! `m_groupNoticesEnabled`, 433-438's membership read with its alert, 440-444's
//! `SendNotices` test with its alert, 446-448's `IndexOf('|')` — which returns
//! silently and is the only one of the four with no alert — and then 453's minted
//! notice id, 458-497's bucket, 501's attached item, 503-508's `AddGroupNotice`
//! and 515-531's fan-out. Each of the four refusals answers an
//! `AgentAlertMessage` to the sender at 436, 442, 482 and 491, and 430, 448 and
//! 474 answer nothing at all; the fixture records all four alert texts verbatim
//! and the three silent returns as `notice_stored=0`, `delivered=0` and
//! `wire_datagrams=0`.
//!
//! The fan-out is the row's other half, and the reason it comes ahead of the rest
//! of the maintainer's list: 515-531 walks every member of the group, skips the
//! ones who do not accept notices or whose agent powers carry no
//! `ReceiveNotices` (518), builds a `CreateGroupNoticeIM` for the rest (522), and
//! sends it to the agent's active root client (524-526). `CreateGroupNoticeIM` is
//! Q767's, ported as `notice_im` in `group_notices.rs`, and 523 then overwrites
//! the destination that build stamped with the zero id. The root read and the send
//! are [`GroupNoticeDelivery`], which the grid arm at 738-748 reaches through too.
//!
//! [`GroupNoticeDelivery`]: ferroan_region::group_notice_delivery::GroupNoticeDelivery
//!
//! # The away queue (Q768, row P5.28b)
//!
//! 524's `GetActiveRootClient` answers null for a member who is in the group,
//! takes notices and holds the power, but holds no root in this process: the
//! member is in another region, or in none. 526 sends the message to the client
//! the read answers, and 527-528 collects it into `away`, 514's list, otherwise,
//! and 530-531 hands the whole list to `m_noticeSender` when the list holds
//! anything. Q768 is that last part. This file collects into a list of its own and
//! hands it to [`GroupNoticeAway`], which
//! [`ferroan_region::group_notice_away`] ports — the queue, the hand-overs and the
//! readouts are there, and the onward leg is the route Q944's grid send builds
//! from the message transfer module Q331's core decides with.
//!
//! A member who passes 518 and holds no root here therefore reaches their viewer
//! through the away queue and a member who holds one reaches it through
//! [`GroupNoticeDelivery`], and the two paths report separately: `delivered`
//! counts the second only, so a notice to a group of one region reads
//! `delivered=1 away_count=0` and one to a group split across two reads
//! `delivered=1 away_count=1`. `away_count` is this walk's own figure and the
//! queue's `handed` is the route's, so the pair tells the reader whether the
//! message left.
//!
//! [`GroupNoticeAway`]: ferroan_region::group_notice_away::GroupNoticeAway
//!
//! # What is not here
//! `HoldNoticeAttachment` (685-719), the group's own copy of the attachment in a
//! folder whose id is the group's. Q771 (P5.29) owns the copy and the two dialogs
//! that accept or decline it, 33 and 34, which are the next arm after this one at
//! 535. Without it the notice carries the sender's item, which is the pin's own
//! fallback at 501 — `HoldNoticeAttachment(scene, GroupID, item) ?? item` — and
//! the branch its comment at 682-684 describes as "Null when the inventory
//! service would not take it; the notice then carries the sender's item, as
//! before." Case 6 is that branch: the rig's inventory answers `AddItem` false,
//! so the pin stored the sender's item and so does this, field for field
//! (`stored_attachment_item_id` the rig's item, `stored_attachment_owner_id` the
//! sender, `stored_attachment_name` and `stored_attachment_type` the item's own).
//! The divergence is the three calls the hold would have made — `GetFolder`,
//! `AddFolder` and `AddItem`, which case 6 records and which nothing here asks —
//! and a member who opens the notice after the sender has deleted or changed their
//! item gets the change, which is what 499-500's comment says the copy exists to
//! prevent.
//!
//! The bounds. 515's answer is cut at [`MAX_NOTICE_FANOUT`] before the walk and
//! the create paths at [`MAX_NOTICE_POSTS`] per region, each reporting under its
//! own id; the pin bounds neither, and the reasons are in the two files under
//! `docs/limits/`. The deliveries the walk makes take a place from Q754's
//! `region.group-chat-deliveries` budget and this row gives them no second
//! counter.
//!
//! [`MAX_NOTICE_FANOUT`]: MAX_NOTICE_FANOUT
//! [`MAX_NOTICE_POSTS`]: MAX_NOTICE_POSTS

use super::group_notices::notice_im;
use super::*;
use ferroan_client::{DIALOG_GROUP_NOTICE, SceneResult, WriteHold, WriteHoldRelease};
use ferroan_region::group_chat::{Delivery, member_avatar};
use ferroan_region::group_notice_away::GroupNoticeAway;
use ferroan_region::group_notice_delivery::{FrameRoots, GroupNoticeDelivery};
use ferroan_region::inventory::{InvItem, InventoryClient};
use ferroan_scene::ViewerAlert;
use ferroan_services::groups::{RECEIVE_NOTICES, SEND_NOTICES};
use tokio::sync::OwnedSemaphorePermit;

/// The route name [`ferroan_diag::REGION_GROUP_NOTICE_FANOUT`] reports under,
/// beside `group_chat`'s own `ROUTE_FANOUT`.
const ROUTE_FANOUT: &str = "group-notice-fanout";

/// The route name [`ferroan_diag::REGION_GROUP_NOTICE_POSTS`] reports under.
const ROUTE_POSTS: &str = "group-notice-posts";

/// Members one fan-out walks (Q942). The figure is Q754's
/// [`ferroan_region::group_chat::MAX_FANOUT`] and for the same reason: 515's
/// `GetGroupMembers` carries no cap of the service's own, the store's
/// `groups.store-rows` is 100,000, and 522's `CreateGroupNoticeIM` reads the
/// stored notice back through 1169 for **every** member who passes 518, so an
/// uncapped list is up to 100,000 reads of one row before any of them reaches a
/// viewer. The cut is before the walk and not after 518, because the member list
/// is the outside size and a bound that ran after the filter would count members
/// nobody would have reached. `docs/limits/region.group-notice-fanout.md` holds
/// the row.
const MAX_NOTICE_FANOUT: usize = 1024;

/// Group notice create paths one region holds in flight (Q942), the same eight
/// and for the same reason as `MAX_GROUP_CHAT_POSTS` in `main.rs`: both hold one
/// viewer packet against a walk of the group's members, and the pin runs both
/// handlers on the client's one async job queue. A notice's work is heavier than a
/// session packet's — one membership read, one write and one read per delivered
/// member against the session's two — which is a reason for the same figure and
/// not against it, because the pin's own queue bound is one count of jobs and not
/// a weight. `docs/limits/region.group-notice-posts.md` holds the row.
///
/// `pub(super)` and not private because the semaphore is built in
/// `circuit_dispatch.rs` beside the group chat session's, where the login-scene
/// closure is written, and the ceiling and the place it holds must be one figure
/// and not two.
pub(super) const MAX_NOTICE_POSTS: usize = 8;

/// `PermissionMask.Transfer | PermissionMask.Copy`, the two bits 487-489 require
/// of an attached item, tested as one mask so that an item carrying `Transfer`
/// alone is refused exactly as one carrying neither is. Measured on the pin's own
/// `UtopiaSkye.OpenMetaverse` 1.2.9 assembly and recorded in
/// [fixtures/group-notices/group-notices.txt](../../../fixtures/group-notices/group-notices.txt)
/// as `env permission_transfer=8192` and `env permission_copy=32768`, whose sum is
/// case 6's `item_current_permissions=40960` and whose first alone is case 1d's
/// `item_current_permissions=8192` with `item_lacks_copy=1`.
const PERMISSION_TRANSFER: u32 = 1 << 13;

/// `PermissionMask.Copy`, the half of 487-489's pair case 1d's item lacks.
const PERMISSION_COPY: u32 = 1 << 15;

/// The bucket's LLSD pre-header, 15 units long, which 462 cuts away. The fixture
/// records it as `env bucket_prefix_length=15` and
/// `env bucket_prefix_hex=414141414141414141414141414141`, the fifteen `A` bytes
/// the rig prefixed to the document, and every case that carries a bucket begins
/// with those bytes.
const BUCKET_PREFIX: usize = 15;

/// The arm's four alert texts, at 436, 442, 482 and 491, verbatim. The fixture
/// records each one twice — as the `alert_literal` of the case that reaches it and
/// as the `wire_N_alert_message_text` of the datagram that carries it, the second
/// with the "/" a non-modal agent alert keeps, which
/// `ferroan_client::agent_alert` writes on the circuit's side and not here.
const ALERT_NO_MEMBERSHIP: &str = "Group membership not found";
const ALERT_NO_SEND_NOTICES: &str = "No permission to send notice to group";
const ALERT_FOREIGN_ITEM: &str = "A group notice can only carry an item from your own inventory";
const ALERT_ITEM_NO_RIGHTS: &str =
    "Item must be have Copy and Transfer rights to attach to group notice";

/// What the arm reached, so that a test can say which of the arm's nine exits ran
/// and the region can log the one it does not answer. The pin returns `void` from
/// every one of them and the viewer reads none: the one part the post's driver
/// leaves says `Applied` and the circuit's void answer closure drops it, exactly
/// as the pin's arm answers nothing, and the evidence is the datagrams and the
/// stored row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    /// 429-430, or no connector registered: nothing is read and nothing is sent.
    /// Case 2, which records `connector_calls=-` and `membership_read=0`.
    Off,
    /// 434-438: the sender holds no membership of the group. The alert went out
    /// and nothing else ran. Case 1a.
    NoMembership,
    /// 440-444: the membership carries no `SendNotices`. Case 1b.
    NoPower,
    /// 446-448: the body carries no `|`. The only refusal with no alert, and the
    /// only one that reads the membership first. Case 3.
    NoSeparator,
    /// 458-475: the bucket's first byte claims an item and the document does not
    /// decode. 474's debug line and the return; no alert, nothing stored.
    Undecodable,
    /// 480-483: the bucket names an item owned by someone else. Case 1c, which
    /// records `inventory_calls=-` — 480 answers before 485 asks anything.
    ForeignItem,
    /// 488-491: the item is the sender's but lacks `Copy` or `Transfer`. Case 1d,
    /// which records `inventory_calls=GetItem`.
    NoRights,
    /// 503-508: `AddGroupNotice` answered false, so 510's event and the whole
    /// fan-out are skipped. The connector refuses a requester holding no
    /// `SendNotices` (`GroupsService.cs` 884-895), which 440 has already tested,
    /// so this is the store refusing and not a permission.
    NotStored,
    /// 503-532: the notice is stored and the fan-out ran. The count is the
    /// messages the delivery accepted, which is the fixture's `delivered` and not
    /// the number of members who passed 518.
    Stored { delivered: usize },
}

/// What the arm's bucket block (458-497) resolved to.
///
/// The item is not boxed. `attachment` answers this once per notice and the
/// caller moves the item into the row the arm stores, so a heap allocation on
/// every notice that carries one would cost more than the large variant's bytes
/// on the caller's stack, which is one slot for one notice either way.
#[allow(clippy::large_enum_variant)]
enum Bucket {
    /// No attachment is claimed: 458's test failed, or 477's two identifiers are
    /// not both set. Neither is an error, and the notice is stored without one.
    None,
    /// An attachment is claimed — 495 ran — with the item 485 answered or with
    /// none. The two differ in what 503-508 stores, not in whether the arm goes on.
    Item(Option<InvItem>),
    /// 475, 483 or 492 returned. The alert, where there is one, has gone out and
    /// the arm stores nothing.
    Returned(Outcome),
}

/// The row 503-508 stores: 495's `hasAttachment` and the four fields that come
/// from `attached`, which 501 resolves to the sender's own item because the hold
/// is not ported.
struct Attachment {
    /// 495's `hasAttachment`, which 477's two non-zero identifiers set and which
    /// stays false when either is zero — and which 485's null item does **not**
    /// clear, the pin's 486 `if(item != null)` guarding only the permission test.
    has: bool,
    /// 505's `(byte)(attached == null ? 0 : attached.AssetType)`, and 506's
    /// `attached == null ? null : attached.Name`.
    ///
    /// `AssetType` is an `sbyte` enum whose `Unknown` is -1
    /// (`OpenMetaverse.Types/Enums.cs` 52-55) held in a plain `int`
    /// (`InventoryItemBase.cs` 260-271), and the pin's own inventory create path
    /// puts `(int)AssetType.Unknown` on a non-link item whose create body omits
    /// `type` (`AisHandler.cs` 945, assigned to the item at 956). C#'s explicit cast
    /// from an `int` to a `byte` keeps the low byte, so -1 stores and sends as 255;
    /// Rust's `as u8` is the same truncation and this port now takes it. A checked
    /// conversion is not the same: `u8::try_from(-1)` is an `Err`, and answering 0
    /// for it stores `AssetType.Texture`, a notice claiming a texture it does not
    /// carry. The two agree on every type in `0..=255`, which is every one but
    /// `Unknown`, and on nothing above it — 256 answers 0 both ways.
    kind: u8,
    name: String,
    /// 507's `attached == null ? UUID.Zero : attached.ID`.
    item: Uuid,
    /// 508's `attached == null ? UUID.Zero.ToString() : attached.Owner.ToString()`,
    /// whose two branches are the same text here because the item is the sender's
    /// and 480 has just proved its owner is the sender.
    owner: String,
}

impl Attachment {
    /// 501 and 503-508 with no attachment: `attached` is null, so the type is 0,
    /// the name empty, and the two identifiers the zero id and its text — which is
    /// what case 4 records for a notice that carries none.
    fn none() -> Self {
        Self {
            has: false,
            kind: 0,
            name: String::new(),
            item: Uuid::nil(),
            owner: Uuid::nil().to_string(),
        }
    }

    /// The same four fields with an item attached (495's `hasAttachment = true`
    /// and 503-508 reading it), and with none attached but claimed — 485's null,
    /// which leaves every field at its default and leaves `has` true.
    fn of(item: Option<InvItem>) -> Self {
        match item {
            None => Self {
                has: true,
                ..Self::none()
            },
            Some(item) => Self {
                has: true,
                // 505's `(byte)`, which is Rust's `as u8` and not a checked
                // conversion: -1 keeps its low byte and answers 255.
                kind: item.asset_type as u8,
                name: item.name.clone(),
                item: item.id,
                owner: item.owner.to_string(),
            },
        }
    }
}

/// `IGroupsModule.cs` 33's `public delegate void NewGroupNotice(UUID groupID,
/// UUID noticeID);`, which 37 declares on the interface so that any module holding
/// a groups module may attach, and which
/// `Addons/OpenSim.Addons.Groups/GroupsModule.cs` 759 declares as the module's own
/// event.
///
/// **The pin has no subscriber.** Its declaration is at 759, its two raise sites are
/// 510 in this arm and `Source/OpenSim.Region.OptionalModules/Avatar/XmlRpcGroups/
/// GroupsModule.cs` 581, and the only other mention in the tree is a test double
/// declaring an empty event (`Tests/WebRtcVoiceRegionModule.Tests/
/// GroupRingRootOnlyTests.cs` 42). So what a subscriber *does* is Ferroan's and not
/// a port, and what its timing and its two arguments are is the pin's: 510 raises
/// once per successful store, after 503-508 has written the row and before 515 walks
/// the members.
///
/// The second raise site is the XML-RPC groups module's own create path, which is
/// not ported here — Q767 (P5.28) names the reading half of that module and the
/// write half is nobody's row yet — so one raise site exists in this port and it is
/// 510's.
pub trait NewGroupNotice: Send + Sync + 'static {
    /// 510's `OnNewGroupNotice?.Invoke(GroupID, NoticeID)`, with the two arguments
    /// in the pin's own order: the group the notice was stored in and the id 453
    /// minted and 456 wrote.
    fn on_new_group_notice(&self, group: Uuid, notice: Uuid);
}

/// 759's `public event NewGroupNotice OnNewGroupNotice;` as a list of subscribers.
///
/// One per [`GroupNoticeSend`], which is one per region: the pin's event belongs to
/// the module instance and not to the process, and a second region's notices are a
/// second module's.
#[derive(Default)]
pub struct OnNewGroupNotice {
    subscribers: Mutex<Vec<Arc<dyn NewGroupNotice>>>,
}

impl OnNewGroupNotice {
    /// Attach `subscriber`. 759's `+=`, which the pin's own tree never performs.
    ///
    /// `allow(dead_code)` and not a door with nothing behind it. This is a module of
    /// the region **binary**, which has no external caller for the lint to count,
    /// and the pin attaches no subscriber either — its own tree holds the
    /// declaration at 759, the two invokes at 510 and
    /// `XmlRpcGroups/GroupsModule.cs` 581, and one test double declaring an empty
    /// event. A region module that wants the event reaches it as
    /// `crate::group_notice_send::OnNewGroupNotice`, and the two tests beside
    /// `a_successful_store_raises_the_new_notice_event_once_and_before_the_walk`
    /// open this door and are what keep it honest.
    #[allow(dead_code)]
    pub fn subscribe(&self, subscriber: Arc<dyn NewGroupNotice>) {
        self.subscribers
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(subscriber);
    }

    /// 510's invoke, over every subscriber.
    ///
    /// The list is copied under the lock and the callbacks run outside it, which is
    /// what a C# delegate chain does: a handler attached during a raise is not
    /// called by that raise, and a handler that attaches one cannot deadlock the
    /// raise it is running inside. The pin's `?.Invoke` reads the field once and
    /// calls the chain it read.
    fn raise(&self, group: Uuid, notice: Uuid) {
        let subscribers = self
            .subscribers
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone();
        for subscriber in subscribers {
            subscriber.on_new_group_notice(group, notice);
        }
    }
}

/// The region's group notice create path (Q942, row P5.28a, with Q768's row
/// P5.28b): the five handles the arm needs and nothing else. Built once at
/// dispatch, beside [`ferroan_region::group_chat::GroupChat`], because the two read
/// the same connector and post through the same frame.
#[derive(Clone)]
pub(super) struct GroupNoticeSend {
    groups: GroupsClient,
    frame: Arc<TerrainFrame>,
    /// 524's root read and 526's send, the pair the grid arm at 745-748 reaches
    /// through too.
    delivery: GroupNoticeDelivery,
    /// 485's `scene.InventoryService.GetItem`. `None` is a region with no
    /// `[InventoryService] InventoryServerURI`, which the module doc names.
    inventory: Option<InventoryClient>,
    /// 530-531's `m_noticeSender` (Q768): the away queue the members who hold no
    /// root here are collected into. Built beside this handle in
    /// `circuit_dispatch.rs`, from the route `startup.rs` built, and never
    /// `None` — a region whose `[Messaging]` names no transfer module builds no
    /// route and gets a queue with no route in it, which is 84-85's null transfer
    /// module and not an absent sender.
    away: Arc<GroupNoticeAway>,
    /// 759's event, which 510 raises. Shared with every clone of this handle, so a
    /// subscriber attached to one is attached to all of them and hears every notice
    /// the region stores. Nothing in this port attaches one and the pin attaches
    /// none; the field is the door and [`OnNewGroupNotice::subscribe`] opens it.
    events: Arc<OnNewGroupNotice>,
}

impl GroupNoticeSend {
    /// The connector, the frame the alerts and the deliveries ride, the inventory
    /// client the attachment read asks, **the region's one delivery handle** and
    /// **the away queue** 530-531 hands the members who hold no root here.
    ///
    /// The handle is a parameter and not built here, because Q942's second finding
    /// is that building it here made a second budget: `FrameDelivery::new` spends
    /// from a fresh `DeliveryBudget` of `MAX_DELIVERIES` places, so a path that
    /// constructs its own has the region's whole aggregate to itself, while
    /// `docs/limits/region.group-chat-deliveries.md` registers one figure for the
    /// region and not one per path. `circuit_dispatch.rs` builds one from the frame
    /// and clones it into group chat and into this, and a clone shares the budget's
    /// `Arc` where a construction does not.
    ///
    /// The away queue is a parameter for the same reason and a different one: it is
    /// built from the route `startup.rs` holds, and this module is in the binary and
    /// the route is in the library, so `circuit_dispatch.rs` is where the two meet.
    /// `GroupNoticeAway::new(None)` is the shape a test takes, and it is also what
    /// the dispatch passes for a region whose `[Messaging]` section names no message
    /// transfer module — 84-85's null transfer module and not an absent sender, as
    /// the pin's `Initialise` 90 builds one whatever the scene holds.
    pub(super) fn new(
        groups: GroupsClient,
        frame: Arc<TerrainFrame>,
        inventory: Option<InventoryClient>,
        delivery: Arc<dyn Delivery>,
        away: Arc<GroupNoticeAway>,
    ) -> Self {
        let delivery =
            GroupNoticeDelivery::new(Arc::new(FrameRoots::new(Arc::clone(&frame))), delivery);
        Self {
            groups,
            frame,
            delivery,
            inventory,
            away,
            events: Arc::new(OnNewGroupNotice::default()),
        }
    }

    /// The arm's gate and the connector's: 429-430's `!m_groupNoticesEnabled` and
    /// the `m_GroupsModule is null` test every handler in the module makes first,
    /// which [`GroupsClient::registered`] answers. The post reads this before it
    /// takes a place, so a region with notices off starts no task at all.
    fn enabled(&self) -> bool {
        self.groups.registered() && self.groups.notices_enabled()
    }

    /// `GroupsModule.OnInstantMessage`'s `GroupNotice` arm (427-533) for one
    /// inbound packet.
    ///
    /// 342-355's head is not here and its three tests are answered before this is
    /// called: `remoteClient == null` is a circuit with no agent, which posts
    /// nothing; `!remoteClient.IsActive` is a closed registration; and
    /// `AgentId.IsZero()` is a circuit whose agent never logged in — and the
    /// packet's sender is [`ferroan_client::GroupNoticeSendPacket::from_agent`],
    /// the id the circuit matched against this connection and not a field a sender
    /// could put in the block. `scene == null` at 350-352 is the frame, which the
    /// dispatch closure holds and which is why this takes one.
    pub(super) async fn on_instant_message(
        &self,
        agent: Uuid,
        packet: &ferroan_client::GroupNoticeSendPacket,
    ) -> Outcome {
        // 429-430.
        if !self.enabled() {
            return Outcome::Off;
        }
        // 432: `UUID GroupID = new UUID(im.toAgentID);`. The viewer addresses the
        // group where a chat session's packet addresses the session, and the
        // circuit decoded that text into the `Uuid` already.
        let group = packet.to_group;
        // 433: `GetAgentGroupMembership(remoteAgentIDstr, remoteAgentIDstr,
        // GroupID)` — the sender's own text twice, as the requesting agent and as
        // the member being looked up, which is what makes this a read of the
        // sender's own membership and not of anyone else's.
        let membership = match self
            .groups
            .group_membership(agent, &agent.to_string(), group)
            .await
        {
            Ok(membership) => membership,
            Err(error) => {
                // The pin's connector call is synchronous and throws out of the
                // handler; Ferroan logs it and answers the arm's own
                // unregistered-connector exit, so a region whose store is down
                // neither stores a notice nor tells the sender.
                tracing::error!(
                    "ferroan-region: the group notice membership read for {agent} in {group} failed: {error}"
                );
                return Outcome::Off;
            }
        };
        // 434-438.
        let Some(membership) = membership else {
            self.alert(agent, ALERT_NO_MEMBERSHIP);
            return Outcome::NoMembership;
        };
        // 440-444.
        if membership.group_powers & SEND_NOTICES == 0 {
            self.alert(agent, ALERT_NO_SEND_NOTICES);
            return Outcome::NoPower;
        }
        // 446-451: the body splits at its **first** `|`, the subject taking
        // everything before it and the message everything after, so a message that
        // carries a second `|` keeps it — case 4's `Subject One|Message|still
        // message` stores as `Subject One` and `Message|still message` and is
        // delivered rejoined, which is the same pair 1175 joins again on the read.
        let Some((subject, message)) = packet.message.split_once('|') else {
            // 446-448: the only refusal that answers nothing.
            return Outcome::NoSeparator;
        };
        // 453: `UUID NoticeID = UUID.Random();`. The package gives no way to seed
        // it, so the fixture masks it out of every datagram and records where the
        // mask was; every message the fan-out builds carries the one id this minted.
        let notice_id = Uuid::new_v4();
        // 458-497: the bucket, the sender's own item, and the two tests either side
        // of the read.
        let attachment = match self.attachment(agent, &packet.bucket).await {
            Bucket::None => Attachment::none(),
            Bucket::Item(item) => Attachment::of(item),
            Bucket::Returned(outcome) => return outcome,
        };
        // 501's `?? item` with the hold un-ported is the sender's item itself, so
        // the four fields above already carry it and 503-508 need nothing else.
        let stored = self
            .groups
            .add_group_notice(
                agent,
                group,
                notice_id,
                &packet.from_agent_name,
                subject,
                message,
                attachment.has,
                attachment.kind,
                &attachment.name,
                attachment.item,
                &attachment.owner,
            )
            .await;
        let stored = match stored {
            Ok(stored) => stored,
            Err(error) => {
                tracing::error!(
                    "ferroan-region: the group notice from {agent} in {group} was not stored: {error}"
                );
                return Outcome::NotStored;
            }
        };
        if !stored {
            // 503's false: 510's `OnNewGroupNotice` and the whole fan-out are
            // inside the `if`, so a notice the store refused reaches nobody.
            return Outcome::NotStored;
        }
        // 510: `OnNewGroupNotice?.Invoke(GroupID, NoticeID);`. The first statement
        // inside 509's `if`, so a store that answered false reaches nothing above,
        // and before 515's member walk, so a subscriber reads the row 503-508 has
        // just written and no message the walk is about to build. The pin raises
        // into an empty list here; so does this, and the list is a door and not a
        // queue — 510's invoke is synchronous and on this task's stack, exactly as
        // the delegate's is.
        self.events.raise(group, notice_id);
        let delivered = self.fan_out(agent, group, notice_id).await;
        Outcome::Stored { delivered }
    }

    /// 458-497: the bucket's attachment block, whole.
    async fn attachment(&self, agent: Uuid, bucket: &[u8]) -> Bucket {
        // 458: `if (im.binaryBucket.Length >= 1 && im.binaryBucket[0] > 0)`. The
        // first byte is the attachment flag the fixture records as
        // `env bucket_attachment_flag_offset=0`, and a bucket that carries no claim
        // — case 4's, which is nineteen bytes of group id and nothing more — starts
        // with a zero and takes no attachment.
        if bucket.is_empty() || bucket[0] == 0 {
            return Bucket::None;
        }
        // 462-475, whose `try` catches everything the five statements inside it can
        // throw and answers 473's debug line and 474's return.
        let Some((item_id, owner_id)) = decode_bucket(bucket) else {
            tracing::debug!(
                "ferroan-region: the group notice bucket from {agent} did not decode, as \
                 GroupsModule.cs 471-475 does"
            );
            return Bucket::Returned(Outcome::Undecodable);
        };
        // 477: `if (!itemID.IsZero() && !ownerID.IsZero())`. Either id zero leaves
        // 495's `hasAttachment` false and the notice is stored without one, with no
        // alert and no read. 460-461 declare both ids the zero id before the `try`,
        // and two things land them here rather than at 474: an absent key, which
        // `OSDMap`'s indexer answers undef for, and a value none of the three
        // `AsUUID` overrides reads — a uri, a binary value, an integer.
        if item_id.is_nil() || owner_id.is_nil() {
            return Bucket::None;
        }
        // 480-483: the owner the bucket names must be the sender. `remoteClient` is
        // the circuit's own agent and not a field of the packet, so a sender cannot
        // attach an item it does not own by naming itself in the bucket.
        if owner_id != agent {
            self.alert(agent, ALERT_FOREIGN_ITEM);
            return Bucket::Returned(Outcome::ForeignItem);
        }
        // 485: `scene.InventoryService.GetItem(ownerID, itemID)`, the principal
        // being the owner 480 has just proved is the sender.
        let Some(inventory) = self.inventory.as_ref() else {
            // The pin's `scene.InventoryService` is never null on a loaded scene, so
            // this is a Ferroan region with no `[InventoryService]
            // InventoryServerURI`. The read is answered with the null item 486
            // admits rather than thrown out of the handler: the notice is stored
            // with 495's claim and the four defaults, which is case 4's row with an
            // attachment flag the store records as one.
            tracing::debug!(
                "ferroan-region: the group notice attachment {item_id} was not read, this region naming no inventory service"
            );
            return Bucket::Item(None);
        };
        match inventory.get_item(owner_id, item_id).await {
            Ok(None) => Bucket::Item(None),
            Ok(Some(item)) => {
                // 488-491: both bits, tested as one mask.
                if item.current_permissions & (PERMISSION_TRANSFER | PERMISSION_COPY)
                    != (PERMISSION_TRANSFER | PERMISSION_COPY)
                {
                    self.alert(agent, ALERT_ITEM_NO_RIGHTS);
                    return Bucket::Returned(Outcome::NoRights);
                }
                Bucket::Item(Some(item))
            }
            Err(error) => {
                // A transport failure is not the pin's null: 485 has no `try`, so
                // the pin's call would throw out of the handler and the viewer would
                // hear nothing. Ferroan logs it and answers the caller's null branch,
                // which stores the notice without an attachment rather than losing
                // the notice altogether.
                tracing::warn!(
                    "ferroan-region: the group notice attachment read for {agent} failed: {error}"
                );
                Bucket::Item(None)
            }
        }
    }

    /// 515-531: the fan-out. The count is the messages the delivery accepted, which
    /// is the fixture's `delivered` and not the number of members who passed 518:
    /// the ones 524 answers no root for are collected into 514's list and handed to
    /// [`GroupNoticeAway`] at 530-531, and `delivered` does not count them.
    async fn fan_out(&self, sender: Uuid, group: Uuid, notice_id: Uuid) -> usize {
        // 515: `m_groupData.GetGroupMembers(remoteAgentIDstr, GroupID)`. The
        // requesting agent is the sender's and not the zero id, which is the
        // difference from Q754's member read at `GroupsMessagingModule.cs` 298: the
        // sender passed 433-438 and is a member, so the service's visibility rule
        // (`GroupsService.cs` 326-330, which narrows the role list only when the
        // requester is not the zero agent *and* is in no membership row) answers full
        // rows for them either way, and the pin's own text is the faithful one.
        let asked = match self.groups.group_members(sender, group).await {
            Ok(members) => members,
            Err(error) => {
                tracing::error!(
                    "ferroan-region: the group notice member list for {group} failed: {error}"
                );
                return 0;
            }
        };
        // `region.group-notice-fanout`. The cut is before the walk and reports the
        // count the list held, which is what the pin's uncapped list would have
        // walked.
        if asked.len() > MAX_NOTICE_FANOUT {
            ferroan_diag::drop_bound(
                ferroan_diag::REGION_GROUP_NOTICE_FANOUT,
                ferroan_diag::Kind::Hard,
                MAX_NOTICE_FANOUT as u64,
                asked.len() as u64,
                ROUTE_FANOUT,
            );
        }
        // 514: `List<GridInstantMessage> away = new List<GridInstantMessage>();`,
        // declared ahead of the walk because 528 collects into it from inside. The
        // pin's list is unbounded and this one is bounded by the cut above it
        // before the walk starts, so one notice's list always fits the queue it is
        // handed to; `region.group-notice-away-queue` is the same figure.
        let mut away = Vec::new();
        let mut delivered = 0usize;
        for member in asked.iter().take(MAX_NOTICE_FANOUT) {
            // 518: the member's own choice and the power its role gives. Both tests
            // are the pin's and in this order, and a member who fails either is
            // skipped and the walk goes on. Case 5 records the two skips with their
            // own verdicts, `skipped_accept_notices_false` and
            // `skipped_agent_powers_lack_receive_notices`.
            if !member.accept_notices || member.agent_powers & RECEIVE_NOTICES == 0 {
                continue;
            }
            // 517's `member.AgentID`, which the store holds as text because a
            // hypergrid member is stored under their universal identifier. One whose
            // text narrows to no agent names nobody this region could address, and
            // the pin's implicit conversion would have answered the zero id, which
            // 524's walk finds no root for; both drop the member, and this says so.
            let Some(agent) = member_avatar(&member.agent_id) else {
                tracing::warn!(
                    "ferroan-region: group notice member of {group} is stored under an identifier that narrows to no agent: {}",
                    member.agent_id
                );
                continue;
            };
            // 522: `CreateGroupNoticeIM(UUID.Zero, NoticeID, GroupNotice)`, whose
            // read at 1169 names the zero agent — case 6 records it as
            // `get_group_notice_requests=requesting_agent=00000000-0000-0000-0000-000000000000`
            // — and which Q767 ported as `notice_im`. One read per member who passes
            // 518, as the pin's is and not one for the whole walk: case 5 records
            // three `GetGroupNotice` calls for its three delivered members. An error
            // answers the not-found branch at 1196-1204, the pin's own answer when
            // the read returns null.
            let info = match self.groups.group_notice(Uuid::nil(), notice_id).await {
                Ok(info) => info,
                Err(error) => {
                    tracing::error!(
                        "ferroan-region: the group notice {notice_id} read back for the fan-out failed: {error}"
                    );
                    None
                }
            };
            // 522's build stamps the destination with the zero id and 523 then
            // overwrites it with the member's, so the message is built per member
            // and addressed to that member.
            let mut message = notice_im(Uuid::nil(), notice_id, DIALOG_GROUP_NOTICE, info.as_ref());
            message.to_agent_id = agent;
            // 524: `GetActiveRootClient(member.AgentID)`.
            if !self.delivery.is_root(agent).await {
                // 527-528's `else away.Add(msg)`: the member takes notices, holds
                // the power, and is not a root in this process, so the message goes
                // to 514's list and the walk goes on. Nothing is logged here and no
                // figure is counted, because 528 is neither — the pin's own answer
                // for this member is a message sitting in a list, and the queue
                // 530-531 takes it to is where `handed` and `dropped` are counted.
                away.push(message);
                continue;
            }
            // 526: `local.SendInstantMessage(msg)`. The pin has no failure to log
            // here and `SendInstantMessage` returns void, so an `Err` is Ferroan's
            // and comes from one of two places — the frame's request channel being
            // closed, which it does for one reason only, the region is stopping, or
            // every place in the region's delivery budget being held (Q754). Either
            // way the walk goes on to the next member and the refusal is logged, as
            // Q754's fan-out and this row's grid arm both log theirs.
            if let Err(error) = self.delivery.send(agent, &message) {
                tracing::warn!(
                    "ferroan-region: a group notice could not be delivered to {agent}: {error:?}"
                );
            } else {
                delivered += 1;
            }
        }
        // 530-531: `if (away.Count > 0) m_noticeSender.Send(away);`. The guard is
        // the pin's and stays, though `send` takes an iterator and would take an
        // empty one for nothing; what it buys is that a fan-out where every member
        // holds a root here never reaches the queue at all and never holds its
        // worker, which is the whole of case 5 of the fixture.
        if !away.is_empty() {
            self.away.send(away);
        }
        delivered
    }

    /// One of the arm's four alerts: `remoteClient.SendAgentAlertMessage(text,
    /// false)` at 436, 442, 482 and 491, every one of them non-modal.
    ///
    /// A region with no frame to queue it on drops the alert and carries on, as the
    /// pin's own send to a client whose circuit is closed reaches nobody and neither
    /// call's answer is read. The "/" a non-modal alert keeps is written on the
    /// circuit's side, not here.
    fn alert(&self, agent: Uuid, text: &str) {
        if let Err(error) = self
            .frame
            .viewer_alert(agent, ViewerAlert::Dialog(text.to_owned(), false))
        {
            tracing::warn!(
                "ferroan-region: the group notice alert for {agent} was not queued: {error}"
            );
        }
    }
}

/// 464-469: the bucket's text, its 15-unit pre-header, the LLSD document and the
/// two identifiers. `None` is 471-475's catch, and after the two reads at 468-469
/// were made to match the pin only two of the five statements inside the `try` can
/// end it: 465's `Substring` past the end of the text, and 467, whose decoder answers
/// undef on a parse failure and whose `(OSDMap)` cast then throws on anything that is
/// not a map. `Utils.BytesToString` does not throw, and neither do the two reads —
/// the indexer answers undef for an absent key and [`osd_uuid`] answers the nil id
/// for any type but a uuid or a string.
///
/// `Utils.BytesToString` is UTF-8 dropping one trailing NUL and keeping an embedded
/// one, as the five other ports of it in the tree read it
/// (`crates/ferroan-scene/src/payloads.rs` is the nearest and is the shape
/// followed here). It is **not** `Util.FieldToString`, which the sender's name goes
/// through at 9132 and which would eat the document's last byte: a bucket of
/// printable ASCII takes that helper's printable branch, and the port drops one byte
/// whatever it is.
fn decode_bucket(bucket: &[u8]) -> Option<(Uuid, Uuid)> {
    let text = bytes_to_string(bucket);
    // 465: `binBucket.Substring(15)`, which throws past the end of the text and is
    // caught. The cut is at byte 15 and not at the 15th UTF-16 unit as the pin's is,
    // and a byte that is not a character boundary is the same throw; the recorded
    // prefix is fifteen ASCII bytes, so the two agree on every input a viewer writes.
    let document = text.get(BUCKET_PREFIX..)?;
    // 467: `OSDParser.DeserializeLLSDXml`. The decoder catches its own parse
    // failures and answers undef, which is not an `OSDMap`, so 467's cast throws and
    // 471 catches it; an error here is the same case.
    let value = ferroan_llsd::from_xml(document.as_bytes()).ok()?;
    // 467's `(OSDMap)` cast, which throws on anything that is not a map.
    let ferroan_llsd::Llsd::Map(map) = value else {
        return None;
    };
    // 468-469: `binBucketMAP["item_id"]` and `["owner_id"]`. The indexer does not
    // throw on a key the map does not hold — `OSDMap`'s answers a fresh `OSD`, whose
    // `Type` field initialiser at `StructuredData.cs` 92 is `OSDType.Unknown`, and the
    // base `AsUUID`'s default arm answers `UUID.Zero` for it — so an absent key reaches
    // 477's zero test and the notice is stored without an attachment. 474's return is
    // reserved for the four statements above it throwing, and a missing key is not one
    // of them: 460-461 declare both ids as the zero id before the `try`.
    let item_id = map.get("item_id").map(osd_uuid).unwrap_or_default();
    let owner_id = map.get("owner_id").map(osd_uuid).unwrap_or_default();
    Some((item_id, owner_id))
}

/// `OSD.AsUUID()` (`StructuredData.cs` 478), the conversion 468-469's two reads go
/// through.
///
/// Its own switch answers a uuid its own value, a string or a utf8 a `UUID.TryParse`
/// of its text, and **every other type the zero id**. `OSDUUID` (1571), `OSDString`
/// (1524) and `OSDUTF8` (1430) each override it with those same three answers, and
/// `OSDUri` (1635) and `OSDBinary` (1666) do not override it at all, so a uri and a
/// 16-byte binary value take the base's zero id rather than being read as bytes. That
/// last pair is the difference from [`ferroan_llsd::Llsd::as_uuid`], whose own doc at
/// `crates/ferroan-llsd/src/lib.rs` 603-606 names it and keeps the binary rule for the
/// crate's other callers; this is the pinned conversion and not that one, so the bucket
/// decode carries its own rather than changing a helper other ports read.
///
/// `UUID.TryParse` (`OpenMetaverse.Types/UUID.cs` 851) is this arm's rule, and
/// [`ferroan_region::xmlrpc::try_parse_uuid`] is it: U+0020 trimmed at both ends,
/// then 36 hyphenated or 32 plain characters, case insensitive, and nothing after
/// them. [`Uuid::parse_str`] is **not** that rule — it also reads a braced `{…}` and
/// a `urn:uuid:` text, and `str::trim` takes a tab or a no-break space where the pin
/// takes U+0020 alone — so the arm answers the port the lib already proves against
/// the pin's own spellings rather than the parser's generic one. The record is
/// `fixtures/remote-admin/reset-land.json`'s `uuid_probes`, the eighteen spellings
/// taken from the pinned OpenMetaverse, where a brace, a `urn:uuid:` and a tab at
/// either end all answer false; the tests hold this arm to all eighteen, and four
/// of them decode to a real id here where the pin answers `UUID.Zero`. What that
/// costs is 477's pair test and not this arm's: one divergent key leaves the other
/// nil and both sides store an ordinary notice, so the end-to-end figure lives in
/// the seventh document of the corpus test, which puts the shape in both keys.
fn osd_uuid(value: &ferroan_llsd::Llsd) -> Uuid {
    match value {
        ferroan_llsd::Llsd::Uuid(id) => *id,
        ferroan_llsd::Llsd::String(text) => {
            ferroan_region::xmlrpc::try_parse_uuid(text).unwrap_or_default()
        }
        // A uri, a binary value, an integer, a real, a date, an array, a map and undef:
        // none of them one of the three overriding subclasses, so the base's default.
        _ => Uuid::nil(),
    }
}

/// `Utils.BytesToString`: UTF-8, dropping one trailing NUL and keeping an embedded
/// one.
fn bytes_to_string(bytes: &[u8]) -> String {
    let bytes = match bytes.last() {
        Some(0) => &bytes[..bytes.len() - 1],
        _ => bytes,
    };
    String::from_utf8_lossy(bytes).into_owned()
}

/// `GroupsModule.OnInstantMessage`'s `GroupNotice` arm for one viewer packet: the
/// gate, the place, and the marked parts answer the work rides.
///
/// The pin raises the arm from `HandlerImprovedInstantMessage`
/// (`LLClientView.cs` 9126-9149) on the client's one async job queue — its
/// concurrency is 1 (`JobEngine.cs` 71, 75) and one action runs to completion
/// before the next is taken (225, 246) — so a (58) list request the viewer sends
/// just after a notice always reads the group with that notice stored. Q942's FIX 1
/// gives the same order here: the circuit queues this post on the one group worker
/// the (58) and (60) already ride (`circuit_groups.rs`'s
/// `request_group_notice_send`), and the region answers only when the work is done
/// — a [`SceneAnswer::Parts`] whose driver [`notice_arm`] runs the arm to its end
/// and leaves one part behind it. The worker finishes one job before it takes the
/// next (`spawn_group_requests`), so the list cannot be asked before the notice is
/// stored, and the part the driver leaves passes through the post's void answer
/// closure and reaches no packet, as the pin's `void` arm reaches none.
///
/// The hold is marked here and not in the driver, and the mark spans the whole
/// arm. The worker's Parts branch polls the circuit-gone arm first (biased), so a
/// circuit that went between the job being taken and the driver's first poll would
/// find an unmarked hold and cancel the notice before it started; the pin has no
/// such window, because a dequeued action runs on with no cancellation point inside
/// it. The caution the fix carries is the viewer who sends a notice and logs out:
/// the mark is what the worker waits on when the circuit goes, so the store write
/// and the member walk finish even then, exactly as the pin's engine lets a running
/// action finish when `Stop()` cancels its token and disposes the collection
/// (`JobEngine.cs` 110-124, 225, 246). A post queued behind one that has not
/// started is still released when the circuit goes — the pin's `Stop()` disposes
/// the queued jobs and they never run — and that half the fix does not widen.
///
/// What the mark retains across departed circuits is bounded by the places, not by
/// the drivers: the permit below is held for the whole arm, exactly as the spawned
/// task held it before this fix, so at most [`MAX_NOTICE_POSTS`] drivers are
/// retained for the whole region and not one per departed circuit — the same
/// aggregate the create driver's write slots give
/// (`group_bridge.rs`'s `group_create`).
///
/// A region with no connector or with notices off spends no place and answers
/// `Ready` at once, which is 429-430's return and the module's unregistered-connector
/// case: the pin builds the message and raises `OnInstantMessage` on a module that is
/// not there, and 430 returns before 433 asks anything, which case 2 records as
/// `connector_calls=-`. A post that cannot get a place answers the same and reports
/// the bound, as before.
pub(super) fn group_notice_post(
    notices: &GroupNoticeSend,
    posts: &Arc<Semaphore>,
    agent: Uuid,
    packet: ferroan_client::GroupNoticeSendPacket,
) -> SceneAnswer {
    if !notices.enabled() {
        return SceneAnswer::Ready(Ok(SceneReply::Applied));
    }
    let Ok(place) = posts.clone().try_acquire_owned() else {
        ferroan_diag::drop_bound(
            ferroan_diag::REGION_GROUP_NOTICE_POSTS,
            ferroan_diag::Kind::Hard,
            MAX_NOTICE_POSTS as u64,
            (MAX_NOTICE_POSTS + 1) as u64,
            ROUTE_POSTS,
        );
        return SceneAnswer::Ready(Ok(SceneReply::Applied));
    };
    // One part: the pin's arm is `void` and the viewer reads no packet for it, so
    // the part carries the arm's end and nothing else. The channel is bounded at
    // the one part the driver can leave, so it never waits for room and no readout
    // is due — as `group_create`'s bound is, for the same reason.
    let (parts, answers) = mpsc::channel(1);
    let (hold_release, hold) = WriteHold::channel();
    // The mark is taken here and not inside the driver: the worker's Parts branch
    // polls the gone arm first, and a circuit that goes between the job being taken
    // and the driver's first poll must find the arm marked, as the pin's dequeued
    // action is marked by its own running.
    hold_release.begin();
    let notices = notices.clone();
    let driver = notice_arm(parts, notices, place, agent, packet, hold_release);
    SceneAnswer::parts_holding_writes(driver, answers, hold)
}

/// The driver behind [`group_notice_post`]: the arm's work, then the place back,
/// then the one part, then the hold given up. The pin's action runs the store write
/// and the member walk to their end with no cancellation point inside it
/// (`JobEngine.cs` 225, 246), and this driver is what the circuit's worker waits on
/// when the viewer's circuit goes: the hold is released after the work and not
/// before, so a notice is never lost halfway through the store or the walk. The
/// place goes back before the part, as `create_parts` gives its write slot back
/// before the hold: the figure the retention is bounded by sees the arm over at the
/// same moment the wait does.
async fn notice_arm(
    parts: mpsc::Sender<SceneResult>,
    notices: GroupNoticeSend,
    place: OwnedSemaphorePermit,
    agent: Uuid,
    packet: ferroan_client::GroupNoticeSendPacket,
    hold: WriteHoldRelease,
) {
    let _outcome = notices.on_instant_message(agent, &packet).await;
    drop(place);
    let _ = parts.send(Ok(SceneReply::Applied)).await;
    hold.release();
}

#[cfg(test)]
mod tests;
