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
//   Addons/OpenSim.Addons.Groups/GroupsMessagingModule.cs
//     (the config gate `Initialise` 83-127, which builds the online cache at
//      112, and `Name` 227, `AddRegion` 129-150, `RegionLoaded` 152-191 with
//      the message transfer module at 169-175 and the presence service at
//      189-190, `MayChat` 261-265,
//      `SendMessageToGroup` 284-287 and 289-427 with the cache read at
//      309-314, the fields the sender's own client stamps at 328-332 and the
//      grid forward at 389-411,
//      `GetActiveClient` 774-809, `ProcessMessageFromGroupSession` 550-597,
//      `AddAgentToSession` 599-643, `OnInstantMessage` 649-725,
//      `ChatterBoxSessionStartReplyViaCaps` 729-750, the two session
//      dictionaries 78-79 and their two readers and four writers, 813-876)
//   Source/OpenSim.Framework/GridInstantMessage.cs
//     (the copy constructor 55-72 and the scene constructor 74-103, whose 97
//      and 98 stamp the estate's parent and the region id)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (`HandlerImprovedInstantMessage` 9126-9149: the ten fields read at
//      9132-9145, the `GridInstantMessage` built at 9135-9146 and the
//      `OnInstantMessage` raise at 9148)
//   Source/OpenSim.Region.ClientStack.LindenCaps/EventQueue/EventQueueGetHandlers.cs
//     (`StartEvent` 48-56, `EndEventToBytes` 68-73,
//      `ChatterBoxSessionAgentListUpdates` 232-257, `BuildEvent` 583-590,
//      `InstantMessageBody` 174-212, `ChatterboxInvitation` 214-230)
//   Source/OpenSim.Region.Framework/Interfaces/IEventQueue.cs
//     (`GroupChatListAgentUpdateData` 35-69, the five fields a list update
//      carries and the defaults its one-argument constructor sets at 43-50)
//   OpenSim-NGC/OpenSim-Tranquillity
//    7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: what the pin leaves unbounded reports through
//   `ferroan-diag` — the two session dictionaries, the fan-out's member list,
//   cut at 1024 before the presence ask at 311 would carry every id into one
//   request, the online cache's keys (256) and the bucket's bytes (255);
//   the grid forward at 389-411 is ported and hands one copy per region to the
//   region's instant-message sender, which Q331 built and which a running region
//   supplies with no scene seat and no grid behind it, so every forward answers
//   undeliverable and `TransferSender::lost` counts it until the outbound
//   transport Q868 owns lands; the pin's `First` at 397 throws where Ferroan's
//   `find` answers `None`, and that arm hands the copy over rather than dropping
//   the line; the lists are keyed by `Uuid` and not by the agent's text; the invitation's bucket, which 634 takes from
//   `Utils.StringToBytes` and not from 338's `StringToBytes256`, is bounded by
//   the viewer's event queue and not by `region.group-chat-bucket`, which the
//   module doc records; and the packet the circuit posts carries the ten fields
//   9132-9145 reads, the three `GridInstantMessage`'s constructors stamp coming
//   off the region's own `Identity` and not off the viewer's packet.
// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q753 (P5.23c), Q754 (P5.23g) and Q755 (P5.23h): the region's group chat
//! session, the fan-out its `SessionSend` ends in, and the half of that fan-out
//! which reaches a member on another region.
//!
//! The pin's module is `GroupsMessagingModule`
//! (`Addons/OpenSim.Addons.Groups/GroupsMessagingModule.cs`), an
//! `ISharedRegionModule` whose `Name` (227) is `Groups Messaging Module V2`.
//! It does not start unless `[Groups] MessagingModule` equals that name (94),
//! and the shipped region leaves the key commented out
//! (`RegionServerDefaults.ini` 2732-2734 at this pin, the range
//! `TASKS.md`'s P5.23c row names; the Phase 5 plan's 2713-2715 is the same
//! block at Pin9, which that plan declares, and read against Pin10 it lands on
//! `Module  = Default`, a blank line and the Flotsam comment). The commented
//! value the ini shows is
//! `GroupsMessagingModule`, the Flotsam module's name and not this one's, so
//! uncommenting it would not start V2 either. [`Gate::from_config`] reads the
//! same three keys, and the module stays off while the key is unset, which is
//! the shipped default and the answer the maintainer gave on 10 December 2026
//! to question 4 of [the plan's section 5](../../../docs/plans/PHASE5-LAND-ESTATES-GROUPS.md).
//!
//! # What a session costs the viewer
//!
//! Three event-queue elements, and none is a packet. [`start_reply`] is
//! `ChatterBoxSessionStartReplyViaCaps` (729-750), which builds an `OSDMap`
//! and hands it to `BuildEvent` (583-590); [`agent_list_updates`] is
//! `ChatterBoxSessionAgentListUpdates` (232-257), which the queue module's own
//! handler builds with the `LLSDxmlEncode2` Add* family; [`invitation`] is
//! `ChatterBoxInvitation` (214-230), that same family with `InstantMessageBody`
//! (174-212) appended raw at 225-227. All three write the same envelope,
//! `<map><key>message</key>…<key>body</key><map>…</map></map>`, and so does the
//! captured `ParcelProperties` element in
//! `fixtures/parcel-properties/walk.bin`, which also witnesses the two element
//! forms this module writes and the serializers would write differently: a
//! boolean as `<boolean>1</boolean>` and not `<boolean>True</boolean>`.
//!
//! **The two encoders do not write the same bytes, and the recorded elements
//! are the witness.** `BuildEvent` serializes with
//! `OSDParser.SerializeLLSDInnerXmlString` (589), so the start reply's
//! `OSD.FromInteger(0)` (739) is `<integer>0</integer>` on the wire, where
//! `LLSDxmlEncode2`'s int overload writes `<integer />` for the same value and
//! that is the form [`ferroan_client`]'s queue and `walk.bin` carry. The agent
//! list differs the other way on one key: 253's `AddEmptyMap("updates", sb)`
//! wrote `<key>updates</key><map />`, and [`ferroan_llsd`]'s writer has no
//! marker for which C# call produced an empty map and writes `<map></map>` for
//! every one. The invitation carries no empty map, so that one key never occurs
//! in it and its document is the pin's byte for byte with no substitution.
//! `tools/group-chat-oracle` records all three messages' bytes from the pin's
//! own encoders, and `crates/ferroan-region/tests/group_chat_session.rs`
//! compares them against what this module writes and names the one key that
//! differs.
//!
//! The third is the one 582's branch queues, for the member the fan-out reached
//! who has not opened the session: 582's branch and 584's are an `if` and an
//! `else`, so for that member the invitation is the line's only carrier —
//! 580-581's claim that `AddAgentToSession` "actually sends the message too"
//! reduces to the invitation carrying `msg.message` at 623, and 623 is what 192
//! writes. [`invitation`] builds it, `add_agent_to_session` queues it in the
//! order the pin writes them, 619-635 before 637-639, and no packet goes out.
//! Two additions and one measurement went into it and each is recorded at
//! [`invitation`]: [`ferroan_llsd::Llsd::uint`] for 195's four big-endian bytes,
//! the builder form's `<binary />` for an empty byte array, and 634's bucket
//! conversion measured against the pinned assembly rather than read, because the
//! pin's tree holds 338's `Util.StringToBytes256` and not the
//! `OpenMetaverse.Utils.StringToBytes` 634 calls, which arrives as a NuGet
//! package (`Directory.Build.props` 30).
//!
//! # The four points the row says to check and not to assume
//!
//! **Who may open a session.** A group record that exists *and* a membership
//! whose `GroupPowers` carry `JoinChat` (668, through [`MayChat`] at 261-265) —
//! not merely any member. `JoinChat` is bit 16 of OpenMetaverse's
//! `GroupPowers`, one of the seven bits `GroupsService.DefaultEveryonePowers`
//! (44-51) gives every member, so a member opened by the usual path may chat
//! until a role takes the bit back.
//!
//! **What a non-member gets back.** Nothing at all. 668's `if` has no `else`:
//! no packet, no event and no error. [`Outcome::Refused`] is that, and it
//! queues nothing. No pin test measures the answer: `GroupsMessagingSessionSendTests.cs`
//! does not reach 668, its four tests all sending `SessionSend` (124) through
//! the 685-724 arm and asserting on the received-message list (91, 113) —
//! three that it stays empty (140, 169, 181) and the fourth that it carries
//! one message (153-155) — rather than on a queue.
//!
//! **The order of the start reply and the first agent list.** The reply first
//! (672), then the list update (679), both to the same agent. Ferroan enqueues
//! them in that order and the queue keeps it.
//!
//! **A session when the avatar logs out or crosses.** Neither is handled by
//! this module. There is no `OnClientClosed` hook — `AddRegion` (137-141)
//! subscribes five events and none of them is a logout — so logging out leaves
//! the agent in both dictionaries. What clears it is `OnNewClient` (436-441),
//! which calls [`GroupChat::reset_agent`] on the *next* login. A crossing is
//! different again: `OnMakeChildAgent` (448-451) unsubscribes `OnInstantMessage`
//! and `OnMakeRootAgent` (443-446) subscribes it again, so a crossing neither
//! drops the agent from a session nor re-invites them. [`GroupChat::reset_agent`]
//! is ported and tested and is not wired: the pin raises it from
//! `EventManager.TriggerOnNewClient` (`EventManager.cs` 1317) at `Scene.cs`
//! 3466, inside `AddNewAgent` (3382-3470) under `if (reallyNew)` at 3465, and
//! the user path reaches `AddNewAgent` from `LLClientView.cs` 819 — the frame's
//! login path and not this module's, and the region's own arrival seat is not
//! the same moment: a crossing re-arrives there and the pin does not reset.
//!
//! # What this row does not build
//!
//! `ProcessMessageFromGroupSession` (550-597) is ported with its three dialog
//! cases, and two of them cannot run at this pin. Its three call sites are 344
//! and 418, both inside `SendMessageToGroup` (289-427), and 541, inside
//! `OnGridInstantMessage` (454-548); and the four-argument
//! `SendMessageToGroup` (289-427) is reached from one place outside itself,
//! 286, which the two-argument overload (284-287) runs on behalf of its only
//! caller, 723, the `SessionSend` arm of `OnInstantMessage` (649-725).
//! Nothing anywhere in the file assigns `im.dialog` or `msg.dialog` — every
//! mention of the field is a read, a `case` label, a log string or a comment —
//! and 472 filters the grid path to `SessionSend`, so all three sites carry
//! dialog 17 and the `SessionAdd`
//! (560) and `SessionDrop` (564) cases never run. A viewer's chat-session
//! `LEAVE` therefore matches neither of `OnInstantMessage`'s two arms, which
//! have no `else` between them and no third, and is dropped there: the agent
//! stays in the invited dictionary, `hasAgentDroppedGroupChatSession` stays
//! false, and a later `SessionSend` re-invites at 582 instead of handing the
//! line over at 584. The Flotsam variant of the same file has both cases and
//! reaches both — its `OnInstantMessage` (536-588) rewrites `im.dialog` to
//! `SessionAdd` at 562 before fanning out at 563, takes `SessionDrop` at
//! 579-587, and its grid filter (426-429) admits all three — so V2 carries the
//! two cases with no way into them. That is
//! [TB444](../../../docs/tranquillity-bugs/tb444-v2-group-chat-has-two-cases-no-packet-reaches.md)
//! and not a Ferroan change: fixing it changes what the pin does.
//!
//! The grid forward at 389-411 — the half of `SendMessageToGroup` (289-427) that
//! reaches a member on another region — is Q755 (P5.23h) and is ported: a member
//! this region holds no client for is deduped by the region their presence row
//! names (394-403), copied with a fresh timestamp (405-408), and handed once per
//! region to the sender Q331 built through [`GridSender`]. What that hand-off
//! meets today is recorded on [`TransferSender`]: the sender's grid walk needs a
//! region table and an XML-RPC client, and both are the outbound send Q868's row
//! owns, so every forward answers undeliverable and is counted. The hand-off is
//! the row's closing clause and the transport will find it waiting; it is not yet
//! a line another region's viewer sees, and [Q755's
//! report](../../../docs/found/Q755.md) says so.
//!
//! Q754 (P5.23g) ports the local half: [`Outcome::Line`] is the fan-out's own
//! result, and [`Outcome::Taken`] and [`Outcome::Ready`] are what each delivery
//! inside it answers.
//!
//! # Bounds
//!
//! The pin's two dictionaries are unbounded, and their keys never leave:
//! [`GroupChat::reset_agent`] (815-822) removes an agent from every list and
//! leaves every group key behind, so the session count grows with every
//! distinct group any agent in the region ever opened a session in, until the
//! process restarts. Ferroan bounds both dictionaries and reports each stop:
//! `region.group-chat-sessions` for the group keys and
//! `region.group-chat-members` for the agents in one. Both are soft, and the
//! viewer-visible events still go out when a write is refused — the bound bounds
//! memory, not behaviour. One consequence is recorded and not hidden: a
//! refused *membership* write leaves `hasAgentBeenInvitedToGroupChatSession`
//! (824-829) false, so a later `SessionSend` to that agent takes 579-582 and
//! re-invites instead of 583-584 sending the line.

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use uuid::Uuid;

use ferroan_client::{
    CapsRegistry, DIALOG_SESSION_ADD, DIALOG_SESSION_DROP, DIALOG_SESSION_GROUP_START,
    DIALOG_SESSION_SEND, GroupChatPacket,
};
use ferroan_config::Config;
use ferroan_diag::Kind;
use ferroan_llsd::Llsd;
use ferroan_scene::TerrainFrame;
use ferroan_scene::instant_message::OutboundMessage;
use ferroan_services::groups::{JOIN_CHAT, omv_uuid_parsed};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::config::{RegionConfigError, boolean, boolean_or};
use crate::grid::PresenceRow;
use crate::groups::GroupsClient;
// `Delivery` is not imported from here: this module has a seam of that name of
// its own (584's), and the one Q331's sender answers is named in full where it is
// read.
use crate::instant_message::{GridInstantMessage, MessageTransfer};

/// `[Groups] MessagingModule`, the value `Name` (227) must equal for the
/// module to start (94). The key defaults to `""`, so an unset key is not this
/// name and the module stays off.
pub const MESSAGING_MODULE: &str = "Groups Messaging Module V2";

/// Group ids the two session dictionaries hold (Q753). The pin has no bound
/// and its keys never leave (815-822, 867-875).
const MAX_SESSIONS: usize = 256;
/// Agents one group's session dictionaries hold (Q753). The pin has no bound.
/// Both lists hold only agents who opened or sent in a session *in this
/// region*, which the region's own `MaxAgents` — 100 by default
/// (`RegionInfo.cs` 698) — bounds in practice.
const MAX_SESSION_MEMBERS: usize = 256;
/// The route a limit readout shows for a session-key stop.
const ROUTE_SESSIONS: &str = "group-chat-sessions";
/// The route a limit readout shows for a member-list stop.
const ROUTE_MEMBERS: &str = "group-chat-members";
/// Online members one fan-out walks (Q754). `SendMessageToGroup`'s member list
/// comes from `GETGROUPMEMBERS`, which carries no cap of the service's own
/// (`docs/limits/groups.reply-rows.md`, Q824), and the pin walks all of it,
/// sending one packet per member. Ferroan walks this many and reports the rest:
/// the frame's request channel is unbounded (`frame.rs` 12977-12979), so without
/// this one viewer packet could put 100,000 sends on the wire.
const MAX_FANOUT: usize = 1024;
/// The places one region holds for deliveries it has taken and not yet handed on
/// (Q754). [`MAX_FANOUT`] bounds one fan-out's members and not the number of
/// deliveries the region can have in flight: the frame's request channel is
/// unbounded (`frame.rs` 12977-12979) and a delivery carries no reply to wait
/// on, so eight session packets in flight ([`ferroan_diag::REGION_GROUP_CHAT_POSTS`],
/// eight per region) each walking 1024 members is 8192 requests with nothing
/// reading them. Four times the fan-out bound is four lines' worth, and past this
/// region's `MaxAgents` (100 by default, `RegionInfo.cs` 698) by a factor of
/// forty, so the bound is for the amplification and no group a real region holds
/// is refused.
const MAX_DELIVERIES: usize = 4 * MAX_FANOUT;
/// Group keys the online-members cache holds (Q754). `m_usersOnlineCache`
/// (74-76) is unbounded in its keys.
const MAX_PRESENCE_CACHE: usize = 256;
/// `m_usersOnlineCacheExpirySeconds` (76): how long one group's online members
/// stay answered without asking presence again. 306-308 records what that costs
/// a member who comes online.
const PRESENCE_CACHE_SECONDS: u64 = 20;
/// The route a limit readout shows for a fan-out cut.
const ROUTE_FANOUT: &str = "group-chat-fanout";
/// The route a limit readout shows for a refused delivery.
const ROUTE_DELIVERIES: &str = "group-chat-deliveries";
/// The route a limit readout shows for an uncached group.
const ROUTE_PRESENCE_CACHE: &str = "group-chat-presence-cache";
/// The route a limit readout shows for a cut group name.
const ROUTE_BUCKET: &str = "group-chat-bucket";

/// `[Groups] Enabled`, `[Groups] MessagingModule`, `[Groups] MessagingEnabled`
/// and the two debug keys: `Initialise` (83-127).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gate {
    enabled: bool,
    debug: bool,
}

impl Gate {
    /// `Initialise` (83-127). Every key is read from `[Groups]`, and a missing
    /// section is a missing key: `ferroan_config` answers the absent section
    /// the same way, so the pin's early `return` at 87-89 needs no branch here.
    pub fn from_config(config: &Config) -> Result<Self, RegionConfigError> {
        // 93-98: `Enabled` defaults false and `MessagingModule` defaults "", and
        // either miss leaves the module off. The shipped region sets
        // `Enabled = false` (`RegionServerDefaults.ini` 2709) and leaves
        // `MessagingModule` commented out (2733).
        if !boolean(config, "Groups", "Enabled")?
            || config.get("Groups", "MessagingModule") != Some(MESSAGING_MODULE)
        {
            return Ok(Self::default());
        }
        // 100-103: `MessagingEnabled` then defaults true.
        let enabled = boolean_or(config, "Groups", "MessagingEnabled", true)?;
        if !enabled {
            return Ok(Self {
                enabled,
                debug: false,
            });
        }
        // 105-119: `m_messageOnlineAgentsOnly` is assigned true unconditionally,
        // so the `else` at 114-119 — which logs and disables the module — is
        // dead at this pin, and `MessageOnlineUsersOnly` is read only by the
        // Flotsam module. The presence cache at 112 belongs to `SendMessageToGroup`'s
        // online-only filter (309-319), which Q754 ports.
        //
        // 122: `MessagingDebugEnabled` falls back to `DebugMessagingEnabled`,
        // which falls back to the field's own false. The fallback is the
        // *argument* of the outer call, so C# evaluates the inner read first and
        // an outer key that is present wins whatever the inner one says; the
        // two-branch form below is that order, and not `a || b`.
        let debug = if config.get("Groups", "MessagingDebugEnabled").is_some() {
            boolean(config, "Groups", "MessagingDebugEnabled")?
        } else {
            boolean_or(config, "Groups", "DebugMessagingEnabled", false)?
        };
        Ok(Self { enabled, debug })
    }

    /// `m_groupMessagingEnabled`: the module runs.
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// `m_debugEnabled` (122), which only adds log lines at this pin.
    pub fn debug(&self) -> bool {
        self.debug
    }
}

/// What the pin did with one packet. Every variant is the arm that produced it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// `Initialise`'s gate is closed or `RegionLoaded`'s connector is missing
    /// (131-132, 154-167). Nothing is read, nothing is queued.
    Off,
    /// `SessionGroupStart` past both of 668's tests: the agent is invited, and
    /// the start reply (672) and the first list update (679) are queued to it,
    /// in that order.
    Started,
    /// The agent is in the invited list and nothing else ran — 561's `SessionAdd`
    /// arm.
    Invited,
    /// 685-724 ran to its end: the group record answered at 705-710, `MayChat`
    /// answered at 713-718, 721 invited the sender, and 723's
    /// `SendMessageToGroup` (289-427) ran the fan-out — the sender first at
    /// 341-344, then the loop at 350-421 over the online members. Both of those
    /// sites, 344 and 418, reach [`GroupChat::process_line`], which carries the
    /// stamp into the port of `ProcessMessageFromGroupSession` (550-597), so what
    /// each member gets is 579's answer: one already in the session takes 584 and
    /// the line leaves as an [`OutboundMessage`], and one who has not opened it
    /// takes 582 and gets [`Outcome::Taken`]'s two elements — the invitation that
    /// carries the line at 623 and the list update at 637-639 — and no packet,
    /// 582 and 584 being an `if` and an `else`. The loop drops that answer at
    /// 418, so the queue can be written and the caller still reads `Line`.
    Line,
    /// The agent is in the dropped list — and only when the group was already
    /// tracked (841), so a drop for a group nobody was ever invited to is
    /// recorded nowhere.
    Dropped,
    /// 582 ran: [`GroupChat::add_agent_to_session`] invited the recipient,
    /// queued the invitation (619-635) that carries the line's text at 623, and
    /// queued its list update (637-639), in that order. No packet went out:
    /// 580-581's claim that `AddAgentToSession` sends the message too holds only
    /// through that invitation, which is an event-queue element and not an
    /// [`OutboundMessage`].
    Taken,
    /// 583-584's branch with the delivery run: the recipient is present and
    /// already invited, so 584 sent the line through the client.
    Ready,
    /// 587-590: no active client for the recipient, which the pin answers with
    /// a warning and nothing else.
    Absent,
    /// 668's tests, 692-697's chat gate, 705-710's "not a group session" or
    /// 713-718's `MayChat` refused. The pin answers nothing at all.
    Refused,
    /// The frame did not answer the estate parent, which
    /// [`TerrainFrame::region_info_state`] refuses for one reason only: the
    /// region is stopping. The line is dropped and logged, and nothing is queued
    /// and nothing is delivered. The pin has no such case, because it reads the
    /// scene it is standing in.
    Stopping,
    /// A dialog neither entry point has an arm for (593-595), or one
    /// `OnInstantMessage` does not read — `SessionAdd` (13) and `SessionDrop`
    /// (18), which the module's own viewer path leaves to the fan-out.
    Unhandled,
}

/// One agent's session state, the two dictionaries at 78-79.
#[derive(Default)]
struct Sessions {
    /// `m_groupsAgentsInvitedToChatSession`. The pin keys each list by
    /// `agentID.ToString()`; a `Uuid` is the same identity without the text
    /// round trip, and `Uuid`'s `Display` is the lowercase hyphenated form the
    /// pin's `UUID.ToString()` prints, so a fixture keyed either way agrees.
    invited: HashMap<Uuid, Vec<Uuid>>,
    /// `m_groupsAgentsDroppedFromChatSession`.
    dropped: HashMap<Uuid, Vec<Uuid>>,
}

/// The one value the pin's `GridInstantMessage` scene constructor stamps off the
/// scene (`GridInstantMessage.cs` 98 at Pin10) and that neither the circuit nor
/// this module's own code carries, because the circuit holds the viewer's packet
/// and not the region's `RegionInfo`. The constructor's other two stamps are
/// held nowhere: `ParentEstateID` (97) is read off the frame once per line by
/// [`EstateAsk`], because the pin reads it per message and not per region, and
/// the `timestamp` (101-102, through the handler's `addTimestamp` at
/// `LLClientView.cs` 9146) is read off the clock once per line and carried by
/// [`Stamp`], because 9135 builds one message per line and both of the loop's
/// delivery sites hand out that one object.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Identity {
    /// `RegionID` (98). 331 re-stamps it from
    /// `thisClient.Scene.RegionInfo.RegionID` — `RegionInfo.cs` 64, parsed from
    /// the `regionUUID` key at 508 and written back to that same key at 820, so
    /// the two agree in a normal region.
    pub region_id: Uuid,
}

/// The two values a line carries that are stamped when the message is built and
/// not when it is delivered: `ParentEstateID` (`GridInstantMessage.cs` 96) and
/// the `timestamp` (101-102, through the handler's `addTimestamp` at
/// `LLClientView.cs` 9146).
///
/// The pin builds one `GridInstantMessage` per line at `LLClientView.cs` 9135,
/// before `OnInstantMessage` dispatches, and hands that same object to both
/// local delivery sites — 344 for the sender and 418 for each member — so every
/// viewer a fan-out reaches is told the line was written at one instant. Ferroan's
/// [`GroupChatPacket`] is the viewer's wire shape and carries neither value
/// (`crates/ferroan-client/src/group_chat.rs` 71-86 says why), so the stamp is a
/// separate value threaded from the line's receipt into each delivery rather than
/// read at each one; `GroupChat::send_line` takes it once, ahead of the two
/// connector asks at 298 and 312, and `GroupChat::send_message_to_group` hands
/// it to both of the loop's delivery sites.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    /// The estate parent the frame answered for this line, read once per line by
    /// [`EstateAsk`] and not once per region start, because 97 stamps it per
    /// message.
    pub parent_estate_id: u32,
    /// The clock at the line's receipt, in the wire's seconds.
    pub timestamp: u32,
}

/// `IPresenceService.GetAgents` (312), through the module's own
/// `m_presenceService` (47), which `RegionLoaded` sets from
/// `scene.PresenceService` at 189-190 (`Scene.cs` 722-727). The pin's only
/// registrant of `IPresenceService` is `BasePresenceServiceConnector`, whose
/// `GetAgents` (121-128) short-circuits an empty parameter list to an empty
/// answer; `presence_bridge` records the difference between that connector and
/// the `PresenceServicesConnector` one. It is named and not linked because it is
/// the region binary's own module (`src/presence_bridge.rs`, declared at
/// `src/main.rs` 106) and this library cannot reach it.
pub trait Presence: Send + Sync {
    /// `GetAgents(string[] userIDs)` (`IPresenceService.cs` 104), answered with
    /// the rows 317 reads `UserID` off and 398 reads `RegionID` off. `None` is
    /// Ferroan's own: the call failed. The pin's connector throws and the module
    /// does not catch, so the packet is lost there; Ferroan logs, answers nobody
    /// online — 316-319 filters every member out — and still delivers to the
    /// sender at 341-344, which is the row's closing clause and what the pin's
    /// own test measures (`GroupsMessagingSessionSendTests.cs` 144-157, whose
    /// fake connector answers `GetGroupMembers` with an empty list at 72-73).
    fn get_agents(
        &self,
        agents: &[Uuid],
    ) -> Pin<Box<dyn Future<Output = Option<Vec<PresenceRow>>> + Send + '_>>;
}

/// [`Presence`] over the presence connector the region builds for Q862's
/// `requestonlinenotification` — the same `IPresenceService` the pin's module
/// holds, reached the same way.
pub struct RegionPresence {
    client: crate::grid::PresenceClient,
}

impl RegionPresence {
    /// The connector `circuit_dispatch.rs` builds from
    /// `[PresenceService] PresenceServerURI`.
    pub fn new(client: crate::grid::PresenceClient) -> Self {
        Self { client }
    }
}

impl Presence for RegionPresence {
    fn get_agents(
        &self,
        agents: &[Uuid],
    ) -> Pin<Box<dyn Future<Output = Option<Vec<PresenceRow>>> + Send + '_>> {
        // The pin asks by the member's text (311), which is `UUID.ToString()`'s
        // lowercase hyphenated form and what the connector's query carries.
        let asked: Vec<String> = agents.iter().map(ToString::to_string).collect();
        Box::pin(async move { self.client.get_agents(&asked).await })
    }
}

/// What the frame can answer a delivery with. The pin has no such answer:
/// `GetActiveClient` answered non-null at 388 and 571, and
/// `LLClientView.SendInstantMessage` (1167-1256) returns void, so the client
/// exists and the send cannot fail.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeliveryError {
    /// The frame's request channel is closed, which `frame.rs` 12977-12979
    /// refuses for one reason only: the region is stopping.
    Stopped,
    /// Every place in the region's delivery budget was held, so this delivery
    /// was refused without being posted (Q754). The frame is not involved:
    /// nothing was asked of it, nothing is waited for, and the place is not
    /// spent — the next delivery takes it.
    NoPermit,
}

/// `client.SendInstantMessage(im)` (584) — the one delivery the pin makes to an
/// agent holding a client in this region.
///
/// `GetActiveClient` (774-809), the test at 328, 388 and 571, is
/// [`CapsRegistry::present`], as it already is at 571: a registration is removed
/// and its queue closed in the same step, so an agent with one is an agent this
/// region is serving. What is left for this seam is the send, which needs the
/// frame and not the registry.
pub trait Delivery: Send + Sync {
    /// Hand one message to one agent. `Err` is logged and the fan-out goes on to
    /// the next member, which is what 418's `ProcessMessageFromGroupSession`
    /// does with whatever it finds.
    fn send(&self, to: Uuid, message: &OutboundMessage) -> Result<(), DeliveryError>;
}

/// [`Delivery`] over the region's frame.
#[derive(Clone)]
pub struct FrameDelivery {
    frame: Arc<TerrainFrame>,
    budget: Arc<DeliveryBudget>,
}

impl FrameDelivery {
    /// The frame the login-scene closure is installed on. Held as an `Arc` and
    /// not a `Weak` because the frame holds no handle back on the module: the
    /// closure that reaches it is stored on the circuit, and
    /// `estate_connector.rs` 219 holds the frame the same way.
    ///
    /// The budget comes with it, and a **clone** shares that one `Arc`: the counter
    /// is the region's and not the delivery's. Two **calls** do not. Every
    /// construction builds its own [`DeliveryBudget`], so a region that builds one
    /// handle per path has one budget per path and each path's bound is
    /// [`MAX_DELIVERIES`] on its own — which is what Q942's second finding measured:
    /// group chat and the group notice create path each called this, so a region
    /// whose chat had spent all 4,096 places could still deliver 4,096 notices.
    /// A region builds **one** handle and clones it into every path
    /// (`crates/ferroan-region/src/circuit_dispatch.rs` does so for the two of
    /// them), and [`FrameDelivery::with_budget`] is the door that does the same at
    /// a count a test can reach.
    pub fn new(frame: Arc<TerrainFrame>) -> Self {
        Self {
            frame,
            budget: Arc::new(DeliveryBudget::new()),
        }
    }

    /// The frame and one budget a caller brings, for a test whose bound has to
    /// bite at a count it can post rather than at [`MAX_DELIVERIES`].
    pub fn with_budget(frame: Arc<TerrainFrame>, budget: DeliveryBudget) -> Self {
        Self {
            frame,
            budget: Arc::new(budget),
        }
    }
}

impl Delivery for FrameDelivery {
    fn send(&self, to: Uuid, message: &OutboundMessage) -> Result<(), DeliveryError> {
        // One place for this delivery, taken and not waited for (Q754). The
        // frame's channel refuses nothing while the loop lives, so this bound
        // (`region.group-chat-deliveries`) is the only thing between a fan-out
        // and the requests it names, and a refusal is the pin's own outcome at
        // 418 for a member it could not reach: logged and skipped.
        let Some(place) = self.budget.take() else {
            ferroan_diag::refuse(
                ferroan_diag::REGION_GROUP_CHAT_DELIVERIES,
                Kind::Hard,
                self.budget.total as u64,
                (self.budget.total + 1) as u64,
                ROUTE_DELIVERIES,
            );
            return Err(DeliveryError::NoPermit);
        };
        // `LLClientView.SendInstantMessage` (1167-1256), whose bytes a C#
        // standalone's own 191-byte datagram witnesses:
        // `fixtures/trailing/improved-instant-message.bin`, rebuilt from
        // `viewer_message` by `ferroan_client`'s
        // `the_captured_csharp_instant_message_is_the_packet_the_door_builds`,
        // and `docs/found/Q409.md`'s first entry records the encoder as
        // identical at that capture's revision and at Pin10.
        let packet = ferroan_scene::instant_message::viewer_message(message);
        // The place rides the request as an opaque guard and the frame's loop
        // gives it back once the packet is on the recipient's feed. An `Err`
        // here consumes the request and so gives it back at once, which is the
        // closed frame's case: nothing is left held by a region that is stopping.
        self.frame
            .send_instant_message(to, Box::new(packet), Some(Box::new(place)))
            .map_err(|_| DeliveryError::Stopped)
    }
}

/// One region's places for instant-message deliveries it has taken and not yet
/// handed on (Q754).
///
/// A delivery is a request on the frame's unbounded channel and carries no
/// reply, so nothing else in the system says when one has left: the fan-out
/// posts and moves to the next member. This is that count. It is a semaphore
/// rather than a counter of its own because the region already bounds a
/// similar window the same way — `main.rs` 1561's eight session packets in
/// flight — and an owned permit returns its place on every exit path, a panic's
/// unwind included, without a `Drop` impl to keep correct.
///
/// A clone is the same budget and not a second one: the places live behind the
/// `Arc`, so every handle a caller holds spends from the same counter.
#[derive(Clone)]
pub struct DeliveryBudget {
    places: Arc<Semaphore>,
    total: usize,
}

impl DeliveryBudget {
    /// The region's budget: [`MAX_DELIVERIES`] places.
    pub fn new() -> Self {
        Self::with_total(MAX_DELIVERIES)
    }

    /// A budget of `total` places. The test door [`FrameDelivery::with_budget`]
    /// takes, and the only reason `total` is a field and not read off the
    /// semaphore: the refusal reports the bound it was given, and a semaphore
    /// does not answer with the number it started at.
    pub fn with_total(total: usize) -> Self {
        Self {
            places: Arc::new(Semaphore::new(total)),
            total,
        }
    }

    /// One place, or `None` when every place is held. Never waits, and never
    /// takes more than one.
    fn take(&self) -> Option<OwnedSemaphorePermit> {
        self.places.clone().try_acquire_owned().ok()
    }
}

impl Default for DeliveryBudget {
    fn default() -> Self {
        Self::new()
    }
}

/// The estate parent one line carries, asked of the region's frame.
///
/// `GridInstantMessage.cs` 97 stamps `ParentEstateID` off
/// `scene.RegionInfo.EstateSettings.ParentEstateID` in the constructor, and
/// `LLClientView.cs` 9135 builds one message per line before
/// `OnInstantMessage` dispatches at 9148, so the pin reads the estate's parent as
/// often as a line arrives: an estate whose parent changes is followed on the
/// next line, and a line already in flight carries the parent that stood when it
/// was built. [`TerrainFrame::region_info_state`] is the frame's own answer, read
/// on its thread because that is where the model lives (`frame.rs` 8254-8278),
/// and it is the read the estate handler's transport already makes.
pub trait EstateAsk: Send + Sync {
    /// The region's estate parent, or `None` when the frame does not answer.
    ///
    /// There is one reason and the pin has no case for it, because the pin reads
    /// the scene it is standing in: the frame's request channel is closed, which
    /// `frame.rs` 12977-12979 refuses for one reason only — the region is
    /// stopping. The caller drops the line and logs it.
    fn parent_estate(&self) -> Pin<Box<dyn Future<Output = Option<u32>> + Send + '_>>;
}

/// [`EstateAsk`] over the region's frame.
pub struct FrameEstate {
    frame: Arc<TerrainFrame>,
}

impl FrameEstate {
    /// The same frame [`FrameDelivery`] posts to, and held the same way: as an
    /// `Arc` and not a `Weak`, because the frame holds no handle back on the
    /// module.
    pub fn new(frame: Arc<TerrainFrame>) -> Self {
        Self { frame }
    }
}

impl EstateAsk for FrameEstate {
    fn parent_estate(&self) -> Pin<Box<dyn Future<Output = Option<u32>> + Send + '_>> {
        Box::pin(async move {
            // Both refusals are the one case: a channel that cannot be written
            // to and a frame that stopped before it answered are the same region
            // stopping, and the caller's log names it.
            let (model, _) = self.frame.region_info_state().ok()?.wait().await.ok()?;
            Some(model.estate.parent_estate_id)
        })
    }
}

/// `m_msgTransferModule.SendInstantMessage(msg, delegate(bool success) { })`
/// (410) — the region's instant-message sender, and the one 389-411's forward
/// hands the copy to.
///
/// This is Q331's [`MessageTransfer`], the port of `IMessageTransferModule`,
/// reached through a seam and not rewritten: the pin holds the module the scene
/// answers at `RegionLoaded` 169-172 and calls it at 410, and so does this. The
/// pin's callback ignores the send's answer, so nothing here acts on one either.
pub trait GridSender: Send + Sync {
    /// Hand one message to the sender, the way 410 does.
    fn send(&self, message: &GridInstantMessage);
}

/// [`GridSender`] over Q331's [`MessageTransfer`], the region's
/// `IMessageTransferModule`.
///
/// # What the sender can answer today, and why that is recorded
///
/// [`MessageTransfer::send`] walks the scenes it is handed and then the grid, and
/// its grid walk reads the presence pages, the region ids and the answering
/// regions its caller supplies (`instant_message.rs` 377-396 and 572-620). A
/// running region hands it one scene holding no seat and no grid at all: it holds
/// no region table to resolve a member's region id into an address, and no XML-RPC
/// client to post to. Both are the outbound send — `SendInstantMessage` 140,
/// `SendGridInstantMessageViaXMLRPC` 183 and `SendGridInstantMessageViaXMLRPCAsync`
/// 489-602 with their presence and region lookups — which Q868's row (P5.114)
/// names as its own rest, and which `crate::instant_message_door` records as
/// arm 2 not installed.
///
/// So every forward this module makes answers `Delivery::None`, [`Self::lost`]
/// counts it, and the log names the recipient. The count is not a bound — the
/// pin's module bounds nothing on this path either — and it is not yet an
/// operator readout: the seam hands the sender over as an `Arc<dyn GridSender>`
/// and nothing keeps the concrete one, so [`Self::lost`] is readable from a test,
/// the per-forward log line is the only readout of a missing forward, and a
/// surface for the count comes with the transport that makes it a number worth
/// reading. What Q755 does add is the hand-off itself — the once-per-region
/// dedup at 394-403, the copy at 405-408 and the call at 410 — which is the row's
/// closing clause, and which the outbound transport will find waiting for it.
///
/// The scene carries no seat and is not the frame's. The pin's 140-184 re-walks
/// its scenes before it reaches the grid, and a Ferroan region's own presence is
/// an async read on the frame while this call is synchronous inside the fan-out.
/// The recipient was just tested at 388 by [`CapsRegistry::present`] and found
/// absent, so a re-walk would have nothing to find. Divergence recorded, and what
/// 388 measured is what the fan-out went on with.
#[derive(Debug, Default)]
pub struct TransferSender {
    /// The sender itself, held for the region's life as `RegionLoaded` 169-172
    /// holds the module it asks for, and not built per forward.
    ///
    /// What the hold carries is the allocation and no state. [`GridSender`] fills
    /// an empty scene list, an empty region table and an empty success set on
    /// every forward, because the region has no region table to fill them from
    /// until the outbound send Q868's row owns lands, and a snapshot left over
    /// from the previous forward would be this fan-out's answer to a different
    /// line. So nothing survives between forwards, and the pin's long-lived
    /// module does keep its region cache and its `success == "TRUE"` set across
    /// messages: that is a divergence, and the one this row cannot close is the
    /// transport, not the cache. Whoever installs a real region table fills these
    /// per forward and reads [`Self::lost`] as the count of what the empty one
    /// costs; that reader is the installer and not an operator, because no
    /// surface today reaches the concrete sender.
    transfer: Mutex<MessageTransfer>,
    lost: AtomicU64,
}

impl TransferSender {
    pub fn new() -> Self {
        Self::default()
    }

    /// Forwards the sender found nobody to take, since the region started.
    ///
    /// No surface in a running region reads it: `GroupChat` holds the sender as
    /// an `Arc<dyn GridSender>` and keeps no concrete handle, so this is the unit
    /// test's and the future installer's readout, and the per-forward log line
    /// `send` writes is the only one an operator sees until the outbound
    /// transport Q868 owns lands.
    pub fn lost(&self) -> u64 {
        self.lost.load(Ordering::Relaxed)
    }
}

impl GridSender for TransferSender {
    fn send(&self, message: &GridInstantMessage) {
        // 140-184. A zero recipient is the pin's own first return (142-143) and
        // never reaches here, because 386 has just set it to a member's id. No
        // mute service is supplied, so nothing is muted, which is what Q331's
        // core answers for a caller with no hook.
        let mut transfer = self
            .transfer
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        // One scene, holding no seat: 140-184's local walk finds nobody and falls
        // through to the grid walk at 183.
        transfer.scenes = vec![Vec::new()];
        transfer.presence_pages.clear();
        transfer.regions.clear();
        transfer.send_ok.clear();
        match transfer.send(message, false) {
            Ok(report) => {
                if report.delivery == crate::instant_message::Delivery::None {
                    self.lost.fetch_add(1, Ordering::Relaxed);
                    tracing::debug!(
                        "ferroan-region: the group chat line from {} to {} was handed to the region \
                         instant-message sender, which found no scene and no region to post it to",
                        message.from_agent_id,
                        message.to_agent_id
                    );
                } else {
                    tracing::debug!(
                        "ferroan-region: the group chat line from {} to {} was handed to the region \
                         instant-message sender, which answered {:?}",
                        message.from_agent_id,
                        message.to_agent_id,
                        report.delivery
                    );
                }
            }
            Err(error) => {
                // A Ferroan cap and not the pin's: the pin hands whatever it is
                // given. The line is dropped here and the fan-out goes on to the
                // next member, which is what 389-427 does with one it cannot
                // place. The caps are Q331's and are reported by the sender
                // itself through `ferroan-diag`.
                tracing::warn!(
                    "ferroan-region: the group chat line from {} to {} was refused by the region \
                     instant-message sender: {error:?}",
                    message.from_agent_id,
                    message.to_agent_id
                );
            }
        }
    }
}

/// Every seam with nothing behind it: an ask answers no rows without going out, a
/// delivery is dropped, a forward is dropped, and the estate answers the stock
/// default.
///
/// Nothing in the region builds a module with this — `circuit_dispatch.rs` wires
/// [`RegionPresence`], [`FrameDelivery`], [`TransferSender`] and [`FrameEstate`] —
/// and it exists for
/// the one caller that builds a module to test a bound the fan-out never reaches,
/// the region's own posts cap in `crates/ferroan-region/src/main.rs`, and for the
/// tests in `tests` that predate the fan-out and drive dialogs 13, 15 and 18 or
/// [`GroupChat::from_group_session`] directly. A module wired this way still
/// delivers to its sender: 341-344 does not read the presence answer, so 316-319
/// filtering every member out leaves the self delivery at 344 exactly where the
/// pin puts it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NoSeams;

impl Presence for NoSeams {
    fn get_agents(
        &self,
        _agents: &[Uuid],
    ) -> Pin<Box<dyn Future<Output = Option<Vec<PresenceRow>>> + Send + '_>> {
        // 311-312's answer for a group whose members are all offline: an empty
        // array, which 316-319 filters to nobody. `BasePresenceServiceConnector`
        // 121-128 answers the same for an empty parameter list.
        Box::pin(async { Some(Vec::new()) })
    }
}

impl Delivery for NoSeams {
    fn send(&self, _to: Uuid, _message: &OutboundMessage) -> Result<(), DeliveryError> {
        // Loud rather than silent, so a module wired this way in a region that
        // serves chat cannot pass unnoticed: the log says what was dropped.
        tracing::debug!(
            "ferroan-region: a group chat session message for {} was dropped, this module has no delivery seam",
            _to
        );
        Ok(())
    }
}

impl GridSender for NoSeams {
    fn send(&self, message: &GridInstantMessage) {
        // Loud rather than silent, as [`Delivery for NoSeams`] is, so a module
        // wired this way in a region that serves chat cannot pass a forward
        // unnoticed: the log names the recipient 410 would have handed it to.
        tracing::debug!(
            "ferroan-region: a group chat grid forward for {} was dropped, this module has no sender seam",
            message.to_agent_id
        );
    }
}

impl EstateAsk for NoSeams {
    fn parent_estate(&self) -> Pin<Box<dyn Future<Output = Option<u32>> + Send + '_>> {
        // Nothing behind it, so nothing to ask and no frame to stop: the estate a
        // stock region carries (`crates/ferroan-scene/src/region_info.rs` 448 and
        // its default at 527), which is the value a frame answers before any
        // estate write lands. `None` here would drop every line, and a module
        // wired this way is wired to test a bound the fan-out never reaches.
        Box::pin(async { Some(ferroan_scene::region_info::EstateInfo::default().parent_estate_id) })
    }
}

/// `m_usersOnlineCache` (74-76): each group's online members for
/// `PRESENCE_CACHE_SECONDS`, pruned of expired entries before every read so the
/// key bound counts live groups and not ones the pin would have re-asked.
#[derive(Default)]
struct OnlineCache {
    entries: HashMap<Uuid, (Instant, Vec<PresenceRow>)>,
}

impl OnlineCache {
    /// Drops every entry past its 20 seconds, and every caller reads first, so
    /// the first read at or after the deadline is the expiry.
    ///
    /// The pin's deadline and its removal are two different clocks. `Add` at 313
    /// is handed `m_usersOnlineCacheExpirySeconds` (76) as a **per-entry**
    /// deadline, while the cache itself is constructed at 112 with **no argument
    /// at all** — `new ExpiringCache<UUID, PresenceInfo[]>()` — so the period is
    /// not the module's to set: removal runs on a purge the cache owns, and the
    /// read at 309 answers from that cache's index and not from the entry's own
    /// deadline. A group's answer can therefore stay visible past its 20 seconds
    /// until the next purge lands, and the pin re-asks presence later than this
    /// does; [`PRESENCE_CACHE_SECONDS`] is the deadline, and the pin serves an
    /// answer for that deadline plus at most one second of purge.
    ///
    /// The purge's own lines are read here, and they settle the half above.
    /// `ExpiringCache` is declared in no line of the pin's tree under any file
    /// type and by no alias — the token appears only as a used type, at this
    /// file's 74 and 112 and at fifteen lines in ten other files — and the module
    /// reaches it through `using OpenMetaverse;` (30) or
    /// `using OpenMetaverse.StructuredData;` (31), neither of which is in the
    /// tree either. Its class is in the OpenMetaverse build `docs/REFERENCES.md`
    /// 14 pins at `a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b`, a porting source
    /// which an earlier pass of this doc recorded as a revision this host does
    /// not carry; `docs/REFERENCES.md` 5 provides for a task-owned clone of it,
    /// and the answer is `OpenMetaverse.Types/ExpiringCache.cs` at that revision.
    /// `TryGetValue` (268-291) removes the entry's key, calls `Accessed()`
    /// at 281 and re-adds it, but `Accessed()` (62-66) slides only when
    /// `slidingExpiration` is set, and the `Add` 313 uses builds that key at
    /// 119 through the `DateTime` constructor (47-52), which sets it false at
    /// 50. So the read does **not** refresh the deadline, and the pin's answer
    /// does not outlive its 20 seconds however often a group keeps being read —
    /// unlike `ExpiringCacheOS`'s `TryGetValue` for the caches the pin does
    /// declare (`notice/q825-login-endpoint-resolution.md`). What ends it is
    /// `PurgeCache` (394-419) on the timer `CACHE_PURGE_HZ = 1.0` (78) arms at
    /// 90, which marks a key once `ExpirationDate < signalTime` (415). Expiring
    /// an entry on the first read at or after the deadline is therefore this
    /// port's own and a divergence from the pin, taken because a read that only
    /// reads serves a room that keeps talking a snapshot frozen at its first
    /// line, and not recorded as a match.
    fn prune(&mut self) {
        let now = Instant::now();
        let ttl = Duration::from_secs(PRESENCE_CACHE_SECONDS);
        self.entries
            .retain(|_, (seen, _)| now.saturating_duration_since(*seen) < ttl);
    }
}

/// One row of `GetGroupMembers`' answer (298), narrowed to the two fields the
/// member loop reads: `AgentID` at 311, 319 and 386, and `AgentPowers` at 372.
/// `GroupMembersData` is a struct at `Source/OpenSim.Framework/GroupData.cs` 99
/// with more fields than these, and the fan-out reads none of the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Member {
    /// `gmd.AgentID` (298).
    agent: Uuid,
    /// `member.AgentPowers` (350, 372): the member's own `GroupPowers`, not the
    /// group's.
    powers: u64,
}

/// The avatar id the pin's connector leaves in a member's `AgentID`, read from
/// the text the store holds.
///
/// `GroupsServiceLocalConnectorModule.GetGroupMembers` (175-185) maps every row
/// through `ForeignImporter.ConvertGroupMembersData`, whose 52 calls the
/// six-argument `Util.ParseUniversalUserIdentifier` (`Util.cs` 3928-4009 at
/// Pin10) and keeps only its `out uuid`. The remote connector maps the same
/// converter over the same rows (`RemoteConnectorCacheWrapper.cs` 446), so both
/// arms answer one id and a visitor stored under their universal identifier —
/// `<uuid>;https://away.example/;Visitor Resident` — is reached like any other
/// member. The region's own connector carries the service's rows unchanged
/// (`crates/ferroan-region/src/groups.rs` 2844-2853, and
/// `docs/found/Q751.md`'s ninth entry), so the narrowing happens here and not
/// above it.
///
/// A bare text is `UUID.TryParse`'s whole; a longer one is that same parse of
/// its first 36 **code units**, which is the Hypergrid form's head and what
/// `value[..36]` cuts in C#. [`omv_uuid_parsed`] is that parse's acceptance and
/// the one place it is written.
///
/// Three of the six-argument form's refusals leave no uuid to route. A text
/// under 38 units and not the 36 above (3940-3947) sets `UUID.Zero` at 3945; a
/// head that does not parse refuses at 3949-3955; and a longer text carrying
/// fewer than two `;` after unit 36 (3965-3972) sets it at 3970 — that last
/// being the form's own test that a realm url came back, so an id with neither a
/// url nor a name reads as no uuid at all. This answers `None` for all three.
/// For the first and the third the pin agrees by a different route: it keeps the
/// member and 319's filter drops it, because no presence answer names the zero
/// id. The second is the one an earlier pass of this doc called unreadable, on
/// the ground that `UUID.TryParse` is `UUID`'s and `struct UUID` is declared in
/// no C# line of the pin's tree. Both are true and neither is an obstacle:
/// `OpenMetaverse.Types/UUID.cs` at the revision `docs/REFERENCES.md` 14 pins
/// carries it. `TryParse` sets `result = new UUID()` at 853, its first statement
/// and before any test, and every failure path returns false after it; 3949-3955
/// assigns nothing itself, so that default is what 52's `out` holds — and
/// `UUID.Zero` is declared `new()` at 1259, the same expression. The second
/// refusal therefore leaves the zero id too, and all three take this route
/// rather than two of them.
///
/// Q942's notice fan-out (`crates/ferroan-region/src/group_notice_send.rs`)
/// narrows the same column of the same store with this function rather than with a
/// copy of it: 515's `GetGroupMembers` answers `GroupMembersData.AgentID`, which
/// the pin hands to `UUID` implicitly and which arrives here as text, and a
/// hypergrid member is stored in the `<uuid>;https://…/;` form 3940-3955 admits.
/// Two copies of that rule would drift, and the one that drifts would be the
/// second.
///
/// The form's **bool** is not what the converter reads, and the difference is
/// one refusal this answers `Some` for. `ForeignImporter.cs` 52 discards the
/// return and keeps the `out uuid`, so the two refusals past the separator test
/// — 3979-3984's text that ends at its second `;`, and 3997-4003's text whose
/// name splits to nothing — leave `uuid` holding the parsed head and only report
/// false. A member stored `<uuid>;https://away.example/;` is therefore routed to
/// that head here as it is there, and not dropped.
///
/// This is **not** the two-argument form at 4333-4341 that `ferroan_services`
/// ports as `parse_universal_uuid`. That one cuts the head for **any** text of
/// 36 units or more and answers it — 4340's `value[..36]` with no separator test
/// at all — so it routes `<uuid>;https://away.example/` where the six-argument
/// form refuses. The member list does not go through it.
pub fn member_avatar(stored: &str) -> Option<Uuid> {
    let units = stored.encode_utf16().count();
    if units == 36 {
        // 3932-3938: a 36-unit text is parsed whole. The branch also takes a
        // null text, which cannot reach here — `stored` is a `&str` — and which
        // `UUID.TryParse` answers false for.
        return omv_uuid_parsed(stored);
    }
    // 3940-3947: shorter than 38 units and not the 36 above sets `UUID.Zero`.
    if units < 38 {
        return None;
    }
    // 3949-3955: the head must parse. The cut is by code unit as `value[..36]`
    // is, and a cut through a surrogate pair decodes to text no hex parse
    // accepts, as the pin's lone-surrogate head does.
    let head: Vec<u16> = stored.encode_utf16().take(36).collect();
    let agent = omv_uuid_parsed(&String::from_utf16_lossy(&head))?;
    // 3957-3972: at most three `;` are looked for after unit 36, and fewer than
    // two leaves `UUID.Zero`.
    let seps = stored
        .encode_utf16()
        .enumerate()
        .skip(36)
        .filter(|(_, unit)| *unit == u16::from(b';'))
        .take(3)
        .count();
    if seps < 2 {
        return None;
    }
    Some(agent)
}

/// The region's group chat session module (Q753), and the fan-out its
/// `SessionSend` arm ends in (Q754).
#[derive(Clone)]
pub struct GroupChat {
    gate: Gate,
    groups: GroupsClient,
    caps: CapsRegistry,
    sessions: Arc<Mutex<Sessions>>,
    /// Q754's three seams: who is online (312), how a line reaches an agent who
    /// is (584), and the estate parent 97 stamps per message. Q755 adds the
    /// fourth the pin asks for at `RegionLoaded` 169-172 and uses at 410: the
    /// region's instant-message sender, for a member this region holds no client
    /// for.
    presence: Arc<dyn Presence>,
    delivery: Arc<dyn Delivery>,
    estate: Arc<dyn EstateAsk>,
    sender: Arc<dyn GridSender>,
    /// The one value the pin's scene constructor stamps (98) that the module
    /// holds for the region's life.
    identity: Identity,
    online: Arc<Mutex<OnlineCache>>,
}

impl GroupChat {
    /// Built once at dispatch, from the handles the region's other group work
    /// reads: the config gate, the groups connector, the caps registry whose
    /// event queues carry the three elements, Q754's three seams — the presence
    /// connector, the frame's delivery and the frame's estate — Q755's fourth,
    /// the region's instant-message sender, and the region's own id.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        gate: Gate,
        groups: GroupsClient,
        caps: CapsRegistry,
        presence: Arc<dyn Presence>,
        delivery: Arc<dyn Delivery>,
        estate: Arc<dyn EstateAsk>,
        sender: Arc<dyn GridSender>,
        identity: Identity,
    ) -> Self {
        Self {
            gate,
            groups,
            caps,
            sessions: Arc::new(Mutex::new(Sessions::default())),
            presence,
            delivery,
            estate,
            sender,
            identity,
            online: Arc::new(Mutex::new(OnlineCache::default())),
        }
    }

    /// Whether the module runs: `AddRegion`'s `m_groupMessagingEnabled` test
    /// (131-132) and `RegionLoaded`'s first interface test (154-167), which
    /// disables the module when no `IGroupsServicesConnector` is registered.
    ///
    /// `RegionLoaded`'s other two tests (169-187) are not this one's. The
    /// `IMessageTransferModule` it asks for is used at one place only, 410,
    /// inside `SendMessageToGroup`'s grid forward, and Q755 is that place; its
    /// other three mentions are the declaration at 49, the null test at 172 and
    /// `Close`'s nulling at 217. The null test has no Ferroan counterpart, and
    /// not by omission: the seam is a trait object the region always installs —
    /// [`TransferSender`] from `circuit_dispatch.rs`, [`NoSeams`] in a test — so
    /// there is no state in which it is absent, and a region that had no sender at
    /// all is the outbound transport Q868 owns. [`NoSeams`] drops the forward with
    /// a log rather than removing the region, which is the one place this diverges
    /// from 172-175, and it diverges towards the caller that built it knowing.
    /// The `IUserManagement` it asks for is never used at all: declared at 50,
    /// assigned at 179 and null-tested at 182, which is its last mention in the
    /// file.
    pub fn active(&self) -> bool {
        self.gate.enabled() && self.groups.registered()
    }

    /// `m_debugEnabled` (122).
    pub fn debug(&self) -> bool {
        self.gate.debug()
    }

    /// The stamp one line carries: the clock, read **first**, and the estate
    /// parent the frame answers, read after it. The pin reads both off the scene
    /// when it builds the message at `LLClientView.cs` 9135, so a fan-out of any
    /// width tells every viewer the line was written at one instant and carries
    /// the estate that stood when the line arrived; reading the clock inside
    /// `GroupChat::deliver` instead told each recipient a different one, and read
    /// it after the connector calls at 298 and 312 had already run.
    ///
    /// The clock is taken before the estate ask and not after it, because the ask
    /// is a round trip on the frame's own channel while 9135 builds the message
    /// before `OnInstantMessage` dispatches at 9148: a line's instant is its
    /// receipt, and the round trip must not move it.
    ///
    /// `None` is the frame not answering, which is a region that is stopping, and
    /// the caller drops the line and says so.
    async fn stamp(&self, agent: Uuid, group: Uuid) -> Option<Stamp> {
        let timestamp = unix_seconds();
        match self.estate.parent_estate().await {
            Some(parent_estate_id) => Some(Stamp {
                parent_estate_id,
                timestamp,
            }),
            None => {
                tracing::warn!(
                    "ferroan-region: the group chat line from {agent} in {group} was dropped: \
                     the frame did not answer the estate parent, which it refuses only when the \
                     region is stopping"
                );
                None
            }
        }
    }

    /// `OnInstantMessage` (649-725), the module's viewer path. `agent` is the
    /// circuit's own agent id, which is what the pin's `remoteClient.AgentId`
    /// is at 672 and 679 and what `im.fromAgentID` is built from at
    /// `LLClientView.cs` 9136.
    pub async fn on_instant_message(&self, agent: Uuid, packet: &GroupChatPacket) -> Outcome {
        if !self.active() {
            return Outcome::Off;
        }
        // 659-682 and 685-724 are two independent `if`s, not an `else if`, and
        // the dialog is one byte, so at most one can fire.
        if packet.dialog == DIALOG_SESSION_GROUP_START {
            return self.start_session(agent, packet).await;
        }
        if packet.dialog == DIALOG_SESSION_SEND {
            return self.send_line(agent, packet).await;
        }
        // 13 and 18 have no arm here. `OnInstantMessage` reads neither: the
        // module's only reader of them is `ProcessMessageFromGroupSession`, and
        // at this pin the grid fan-out is the only caller.
        Outcome::Unhandled
    }

    /// `ProcessMessageFromGroupSession` (550-597), the grid fan-out's reader.
    /// Its three call sites at this pin are 344 and 418 inside
    /// `SendMessageToGroup` (289-427) and 541 inside `OnGridInstantMessage`
    /// (454-548), which is P5.23h's; all three carry dialog 17, so neither of
    /// this method's cases for 13 and 18 can run from a viewer's packet.
    pub async fn from_group_session(&self, packet: &GroupChatPacket) -> Outcome {
        // The gate first, because the stamp below is a round trip on the frame's
        // own channel and a module that is off must not spend one.
        if !self.active() {
            return Outcome::Off;
        }
        // One message arrives here, so one stamp: the grid path at 541 and
        // every caller outside the file. The fan-out takes its stamp once for
        // the whole line and reaches [`Self::process_line`] instead, so that
        // its two delivery sites cannot disagree about when the line was
        // written.
        let Some(stamp) = self.stamp(packet.from_agent, packet.session).await else {
            return Outcome::Stopping;
        };
        self.process_line(packet, &stamp).await
    }

    /// [`Self::from_group_session`] over a stamp its caller took, which is what
    /// lets every delivery of one line carry one `timestamp` and one
    /// `parent_estate_id` as the pin's one `GridInstantMessage` does.
    ///
    /// Named `process_*` and not `from_*`: it handles a packet that arrived, it
    /// does not build a [`GroupChatPacket`] out of one, and clippy's
    /// `wrong_self_convention` reads a `from_*` name that takes `self` as the
    /// mistake it is not. The public entry keeps the pin's own name.
    async fn process_line(&self, packet: &GroupChatPacket, stamp: &Stamp) -> Outcome {
        if !self.active() {
            return Outcome::Off;
        }
        let agent = packet.from_agent;
        let group = packet.session;
        let to = packet.to_agent;
        match packet.dialog {
            DIALOG_SESSION_ADD => {
                self.invite(agent, group);
                Outcome::Invited
            }
            DIALOG_SESSION_DROP => {
                self.drop(agent, group);
                Outcome::Dropped
            }
            DIALOG_SESSION_SEND => {
                // 571: `GetActiveClient(new UUID(msg.toAgentID))`. The
                // recipient must be present in this region process.
                if !self.caps.present(to) {
                    tracing::warn!(
                        "ferroan-region: a group chat session message arrived for an agent that is not in this region: {to}"
                    );
                    return Outcome::Absent;
                }
                if self.dropped(to, group) {
                    // 577: the recipient dropped, so the line is neither
                    // delivered nor sent back into the session for them.
                    return Outcome::Dropped;
                }
                if !self.invited(to, group) {
                    // 579-582: "this actually sends the message too, so no need
                    // to resend it with client.SendInstantMessage". 582 invites,
                    // queues the invitation and queues the list update, and the
                    // invitation is the carrier: 623's `msg.message` rides it into
                    // the element at 192. 584 below is the other half of the same
                    // `if`, and the two cannot both run.
                    return self.add_agent_to_session(packet, group, stamp).await;
                }
                // 583-584: already in the session, so the pin hands the line to
                // the client. This is the delivery the row closes on.
                self.deliver(packet, stamp);
                Outcome::Ready
            }
            // 593-595: the pin warns and does nothing.
            _ => {
                tracing::warn!(
                    "ferroan-region: a group chat session message arrived with a dialog this module does not process: {}",
                    packet.dialog
                );
                Outcome::Unhandled
            }
        }
    }

    /// 584: `client.SendInstantMessage(msg)` — the one delivery the pin makes to
    /// an agent holding a client in this region, and the row's closing clause.
    ///
    /// `msg` is the packet [`GroupChat::send_message_to_group`] wrote into: the
    /// session is the group (326), `fromGroup` is true (327, 343), `toAgentID` is
    /// the recipient (344 for the sender and 386 for each member) and the bucket
    /// is the group's name when the viewer carried none (334-339). [`Identity`]
    /// supplies the region id the pin's scene constructor stamps
    /// (`GridInstantMessage.cs` 98) and [`Stamp`] supplies the other two it
    /// stamps (96 and 101-102), the timestamp this delivery re-stamps at 409 on
    /// the grid path this row does not port.
    ///
    /// The bytes are the pin's and not Ferroan's own round trip:
    /// `LLClientView.SendInstantMessage` (1167-1256) builds the
    /// `ImprovedInstantMessage`, [`FrameDelivery`] encodes it through
    /// `viewer_message`, and that encoder's output is witnessed by a C#
    /// standalone's own 191-byte datagram —
    /// `fixtures/trailing/improved-instant-message.bin` — with
    /// `docs/found/Q409.md`'s first entry recording the encoder as identical at
    /// that capture's revision and at Pin10.
    fn deliver(&self, packet: &GroupChatPacket, stamp: &Stamp) {
        let message = OutboundMessage {
            from_agent_id: packet.from_agent,
            from_agent_name: packet.from_agent_name.clone(),
            to_agent_id: packet.to_agent,
            dialog: packet.dialog,
            from_group: packet.from_group,
            message: packet.message.clone(),
            im_session_id: packet.session,
            offline: packet.offline,
            position: packet.position,
            binary_bucket: packet.bucket.clone(),
            parent_estate_id: stamp.parent_estate_id,
            region_id: self.identity.region_id,
            timestamp: stamp.timestamp,
        };
        // The pin has no failure to log here: `GetActiveClient` answered non-null
        // at 571 and `SendInstantMessage` returns void. `Err` is Ferroan's and
        // comes from one of two places — the frame's request channel being
        // closed, which it does for one reason only, the region is stopping, or
        // every place in the region's delivery budget being held (Q754) — and
        // either way the fan-out goes on to the next member, which is what 418
        // does with whatever it finds.
        if let Err(error) = self.delivery.send(packet.to_agent, &message) {
            tracing::warn!(
                "ferroan-region: a group chat session message could not be delivered to {}: {error:?}",
                packet.to_agent
            );
        }
    }

    /// `new GridInstantMessage(im, true)` (`GridInstantMessage.cs` 55-72), the
    /// copy 405-408 builds for one member this region holds no client for.
    ///
    /// The copy constructor names its twelve fields and then sets
    /// `timestamp = (uint)Util.UnixTimeSinceEpoch()` when its second argument is
    /// true, which 405 passes; [`Self::deliver`] builds the same twelve from the
    /// same two values and takes the timestamp from [`Stamp`] instead, because
    /// 344 and 418 hand every viewer the one object the pin built once. So the
    /// two builders differ in exactly one field and in where that field comes
    /// from, and both are here rather than one calling the other: the shapes are
    /// the region's `GridInstantMessage` and the frame's `OutboundMessage`, which
    /// `crates/ferroan-scene/src/instant_message.rs` 176-182 and 398-401 record
    /// as field for field the same but as two types the two crates each own.
    fn grid_copy(
        &self,
        packet: &GroupChatPacket,
        stamp: &Stamp,
        timestamp: u32,
    ) -> GridInstantMessage {
        GridInstantMessage {
            from_agent_id: packet.from_agent,
            from_agent_name: packet.from_agent_name.clone(),
            to_agent_id: packet.to_agent,
            dialog: packet.dialog,
            from_group: packet.from_group,
            message: packet.message.clone(),
            im_session_id: packet.session,
            offline: packet.offline,
            position: packet.position,
            binary_bucket: packet.bucket.clone(),
            parent_estate_id: stamp.parent_estate_id,
            region_id: self.identity.region_id,
            timestamp,
        }
    }

    /// `OnInstantMessage`'s `SessionGroupStart` arm (659-682).
    async fn start_session(&self, agent: Uuid, packet: &GroupChatPacket) -> Outcome {
        let group = packet.session;
        // 666: `GetGroupRecord(UUID.Zero.ToString(), GroupID, null)`. The
        // requesting principal is the zero id and no name is asked for, which
        // is what [`GroupsClient::group_record`] takes.
        let name = match self.record(group).await {
            Some(name) => name,
            None => return Outcome::Refused,
        };
        // 668's second test, `MayChat` (261-265).
        if !self.may_chat(agent, group).await {
            self.refused(agent, group, "may not join group chat");
            return Outcome::Refused;
        }
        // 670. The pin does not test the result, so neither does this: a
        // refused membership write below still answers the viewer, because the
        // bound bounds memory and not what the viewer sees.
        self.invite(agent, group);
        // 672 then 674-679, both to `remoteClient.AgentId`. The reply goes
        // through `BuildEvent`'s encoder and the list update through the
        // queue's own; see the module doc.
        self.enqueue_inner(agent, start_reply(group, &name), "start-reply");
        self.enqueue(
            agent,
            agent_list_updates(group, &[(agent, true)]),
            "agent-list-updates",
        );
        Outcome::Started
    }

    /// `OnInstantMessage`'s `SessionSend` arm (685-724), 723's fan-out included.
    async fn send_line(&self, agent: Uuid, packet: &GroupChatPacket) -> Outcome {
        let group = packet.session;
        // The pin stamps the message at `LLClientView.cs` 9135, before
        // `OnInstantMessage` dispatches at 685. This is the earliest point
        // Ferroan knows the packet is a line, so the stamp is taken here — ahead
        // of 705-710's record ask and 713-718's `may_chat` ask rather than after
        // them — and one stamp serves the whole fan-out at 344 and 418. The
        // estate parent 97 stamps is read in the same breath, once for this line
        // and not once for the region.
        let Some(stamp) = self.stamp(agent, group).await else {
            return Outcome::Stopping;
        };
        // 691-697: a module that moderates group chat may refuse the line.
        // Ferroan registers no `IGroupChatGate`, so the ask at 691 has no
        // answer and nothing is refused here; the pin's own comment records
        // that ("Without one, nothing changes").
        // 705-710: only a group's session is handled here. Any other session
        // id — an ad-hoc conference's — is no group.
        if self.record(group).await.is_none() {
            self.refused(agent, group, "is not a group session");
            return Outcome::Refused;
        }
        // 713-718.
        if !self.may_chat(agent, group).await {
            self.refused(agent, group, "may not join group chat");
            return Outcome::Refused;
        }
        // 721.
        self.invite(agent, group);
        // 723: `SendMessageToGroup(im, GroupID)`, which is the two-argument
        // overload at 284-287 and so runs the four-argument form at 289-427 with
        // a zero principal and no send condition.
        self.send_message_to_group(packet, group, &stamp).await;
        Outcome::Line
    }

    /// `SendMessageToGroup` (289-427), the four-argument form. Its one caller
    /// outside the file is the two-argument overload at 284-287, which 723 runs,
    /// so `sendingAgentForGroupCalls` is `UUID.Zero` and `sendCondition` is
    /// null: 360-371's branch never runs here and 372's `JoinChat` test does,
    /// which is the row's closing clause.
    ///
    /// `im` is one object the pin mutates in place and hands to
    /// `ProcessMessageFromGroupSession` twice — at 344 for the sender and at 418
    /// for each member — so 326-339 and 386 write into a copy this method owns
    /// and each delivery sees the writes made before it. The two values that
    /// object was built with are one value too: [`Stamp`] is taken by
    /// [`Self::send_line`] before this runs and handed to both sites, so the
    /// clock is not read again per delivery and the two cannot disagree.
    ///
    /// The grid forward at 389-411 is Q755's and is ported below: a member with
    /// no client in this region is handed one copy per region that holds them to
    /// the region's instant-message sender, and the pin's own witness for the
    /// local path — `ASessionSendForAGroupIsStillDeliveredToTheSender`
    /// (`GroupsMessagingSessionSendTests.cs` 143-157), which answers
    /// `GetGroupMembers` with an empty list (72-73) and still measures one
    /// delivery, to the sender at 344 — is unaffected by it, because an empty
    /// member list reaches no forward at all.
    async fn send_message_to_group(&self, packet: &GroupChatPacket, group: Uuid, stamp: &Stamp) {
        // 294: the sender, which 723's own `im` already carries.
        let mut line = packet.clone();
        // 298: every member of the group, asked with the zero principal as
        // 296-297's comment records V2 does.
        let members = self.members(group).await;
        // 300: the cut list's count. The pin's is the store's whole one, and its
        // only reader is the debug line at 423-426, ported below without its
        // elapsed figure and with this count in place of the store's.
        let member_count = members.len();
        // 301-319: the online ones. 303-304 records that V2 has no other mode,
        // and 306-308 what the cache costs a member who comes online.
        let asked: Vec<Uuid> = members.iter().map(|member| member.agent).collect();
        let online = self.online_agents(group, &asked).await;
        // 316-317: the online members, by text as the pin keys them.
        let online_ids: HashSet<String> = online
            .iter()
            .flatten()
            .map(|row| row.user_id.clone())
            .collect();
        // 319.
        let visible: Vec<Member> = members
            .into_iter()
            .filter(|member| online_ids.contains(&member.agent.to_string()))
            .collect();

        // 326-327.
        line.session = group;
        line.from_group = true;
        // 328-332 needs no branch here. The pin reads the sender's client and
        // stamps `im.RegionID` off its scene, but a packet that already carries
        // that value — the scene constructor does it at `GridInstantMessage.cs`
        // 98 — comes back the same either way, so the null test chooses between
        // two copies of the region's own id. Ferroan holds that id as the
        // configured one, which `crates/ferroan-region/src/main.rs` 283-295
        // proves is the same value the frame stamps.
        // 334-339: an empty or lone-zero-byte bucket is the group's name.
        if (line.bucket.is_empty() || (line.bucket.len() == 1 && line.bucket[0] == 0))
            && let Some(name) = self.record(group).await
        {
            line.bucket = group_bucket(&name);
        }

        // 341-344: send to self first of all. 343 assigns `fromGroup` a second
        // time, after 327, and the pin's own test measures this delivery
        // (`GroupsMessagingSessionSendTests.cs` 144-157).
        line.to_agent = line.from_agent;
        self.process_line(&line, stamp).await;

        // 346-348: the two lists the member loop reads. `clientsAlreadySent`
        // (347) is the one every member passes through; `regions` (346) is the
        // grid forward's own dedup key (394-403), one entry per region an online
        // member has already been handed a copy for, and it is what makes 410's
        // hand-off once per region and not once per member. Both are bounded by
        // [`MAX_FANOUT`], which [`Self::members`] cut the list to at 1583-1615,
        // and `regions` by the number of distinct region ids in one presence
        // answer, which cannot exceed that. The pin bounds neither; neither grows
        // past a fan-out and both die with it.
        let mut already_sent: Vec<Uuid> = Vec::new();
        let mut regions: Vec<Uuid> = Vec::new();
        // 350-421: then send to everybody else.
        for member in &visible {
            // 352-353.
            if member.agent == line.from_agent {
                continue;
            }
            // 355-358.
            if already_sent.contains(&member.agent) {
                continue;
            }
            already_sent.push(member.agent);
            // 360-371 never runs: `sendCondition` is null on this path.
            // 372-376: group chat reaches only the members whose roles give
            // `JoinChat`. This is the row's own refusal.
            if member.powers & JOIN_CHAT == 0 {
                continue;
            }
            // 377-384: nobody who has dropped this session.
            if self.dropped(member.agent, group) {
                if self.debug() {
                    tracing::debug!(
                        "ferroan-region: [Groups.Messaging]: {} has dropped session, not delivering to them",
                        member.agent
                    );
                }
                continue;
            }

            // 386.
            line.to_agent = member.agent;

            // 388: `GetActiveClient(member.AgentID)`, which
            // [`CapsRegistry::present`] answers as it does at 571 and 605.
            if !self.caps.present(member.agent) {
                // 389-411: not local, so the pin builds a new
                // `GridInstantMessage` — its own comment at 404-406 says why,
                // "because the transfer module uses async send" — and hands it
                // to the region's instant-message sender.
                if self.debug() {
                    tracing::debug!(
                        "ferroan-region: [Groups.Messaging]: Delivering to {} via Grid",
                        member.agent
                    );
                }
                // 395-403: one copy per region, and the row's own clause. A
                // member whose presence row puts them in a region already handed
                // a copy is not handed another; a member whose row puts them
                // somewhere new adds that region and is handed one. The pin's
                // `First` (397) throws when no row matches, which 316-319's
                // filter has already made impossible — every member in `visible`
                // is in `online_ids`, built from this same array at 1423-1427 —
                // so Ferroan's `find` answers `None` where the pin throws, and
                // `None` hands the copy over: `reallySend` keeps its 396 default,
                // because a member with no row cannot be shown to be in a region
                // already served. Unreachable today, and the unreachable arm
                // takes the pin's other branch rather than dropping the line.
                let mut really_send = true;
                if let Some(rows) = &online
                    && let Some(row) = rows
                        .iter()
                        .find(|row| row.user_id == member.agent.to_string())
                {
                    if regions.contains(&row.region_id) {
                        really_send = false;
                    } else {
                        regions.push(row.region_id);
                    }
                }
                if !really_send {
                    continue;
                }
                // 405-408. The re-stamped timestamp is the one difference between
                // this copy and the line the loop has been carrying, and it is
                // not an oversight in the port: `GridInstantMessage.cs` 68-71
                // sets `timestamp` to the clock inside the copy constructor, so
                // every forward a fan-out makes carries its own instant and not
                // [`Stamp`]'s. That is the opposite of 344 and 418, which hand
                // both members the one object the pin built at
                // `LLClientView.cs` 9135 and so tell every viewer the line was
                // written at one moment — and the reason this reads the clock
                // again where [`Self::send_line`] reads it once. The other twelve
                // fields are copied from the line as it stands, 386's
                // `toAgentID` included.
                let forward = self.grid_copy(&line, stamp, unix_seconds());
                // 410: the hand-off, with the pin's empty callback.
                self.sender.send(&forward);
                continue;
            }
            // 413-419: deliver locally, directly, which is 584's
            // `client.SendInstantMessage(msg)` reached through 582's
            // `AddAgentToSession`.
            if self.debug() {
                tracing::debug!(
                    "ferroan-region: [Groups.Messaging]: Passing to ProcessMessageFromGroupSession to deliver to {} locally",
                    member.agent
                );
            }
            self.process_line(&line, stamp).await;
        }
        // 423-426: the debug line, without its elapsed figure. Its two counts are
        // the cut list's — the store's own unless `MAX_FANOUT` cut it, which is
        // 300's `groupMembersCount` taken before the filter — and the ones the
        // presence filter left, which is 319's `groupMembers.Count()` and which
        // 425 calls **online**. The second is not a delivery count: 372's
        // `JoinChat` test, 377's dropped test and 388's client test all run after
        // it and each can skip a member, so the pin names what it measured and
        // not what reached a viewer.
        if self.debug() {
            tracing::debug!(
                "ferroan-region: [Groups.Messaging]: SendMessageToGroup for group {group} with {member_count} members, {} online",
                visible.len()
            );
        }
    }

    /// `AddAgentToSession` (599-643).
    ///
    /// The recipient is present: the only caller tested it at 571, which is 605's
    /// `GetActiveClient` and 606's null test. Both elements go to the agent 582
    /// passed as `toAgentID` — 639 reads `msg.toAgentID` and the invitation reads
    /// 624's `AgentID`, the same id.
    ///
    /// The sender and the recipient are different ids in the element: 613 builds
    /// `fromAgent` from `msg.fromAgentID` and it rides `from_id` at 223 and 199
    /// and `agent_id` at 204, while 624's `AgentID` rides `to_id` at 185. On the
    /// pin's own self-delivery at 344 the two are the same agent and the element
    /// says so twice.
    async fn add_agent_to_session(
        &self,
        packet: &GroupChatPacket,
        group: Uuid,
        stamp: &Stamp,
    ) -> Outcome {
        let agent = packet.to_agent;
        // 603.
        self.invite(agent, group);
        // 608-609: the group record must exist, and the whole element block sits
        // inside that test. Its name is 621's `session_name` and 634's bucket.
        let name = match self.record(group).await {
            Some(name) => name,
            None => return Outcome::Refused,
        };
        // 616: the event queue, held here as the caps registry. 619-635 then
        // 637-639, in that order — the invitation carries the line and the list
        // update says who is now in the session.
        self.enqueue(
            agent,
            invitation(packet, stamp, group, &name),
            "chatterbox-invitation",
        );
        self.enqueue(
            agent,
            agent_list_updates(group, &[(agent, true)]),
            "agent-list-updates",
        );
        Outcome::Taken
    }

    /// `IGroupsServicesConnector.GetGroupMembers` (298), narrowed to
    /// [`Member`]. The principal is the zero id and no name is asked for, as
    /// 296-297's comment records V2 does: "Groups V2 can accept UUID.Zero when a
    /// perms check for the requesting agent is not necessary."
    ///
    /// The list is cut to [`MAX_FANOUT`] here and not at 350, because the cut the
    /// pin does not make has to happen before the presence ask at 311-312 would
    /// put every id into one request. `GETGROUPMEMBERS` carries no cap of the
    /// service's own (`docs/limits/groups.reply-rows.md`, Q824), so the only
    /// bound above is the store's `groups.store-rows` — 100,000 rows in one read
    /// — and the frame's request channel is unbounded (`frame.rs` 12977-12979),
    /// refusing only when the region is stopping.
    ///
    /// A failed call answers nobody, which is the same answer a group with no
    /// members gets: the loop at 350 walks nothing and the sender still hears
    /// their own line at 344.
    async fn members(&self, group: Uuid) -> Vec<Member> {
        let asked = match self.groups.group_members(Uuid::nil(), group).await {
            Ok(members) => members,
            Err(error) => {
                tracing::error!(
                    "ferroan-region: group chat session member lookup failed for {group}: {error}"
                );
                return Vec::new();
            }
        };
        if asked.len() > MAX_FANOUT {
            ferroan_diag::drop_bound(
                ferroan_diag::REGION_GROUP_CHAT_FANOUT,
                Kind::Hard,
                MAX_FANOUT as u64,
                asked.len() as u64,
                ROUTE_FANOUT,
            );
        }
        asked
            .iter()
            .take(MAX_FANOUT)
            .filter_map(|member| {
                // The pin's `GroupMembersData.AgentID` is a `UUID` the connector
                // already narrowed; the store's is text, because a hypergrid
                // member is stored under their universal identifier. One whose
                // text narrows to no agent names nobody this region could
                // address, so it is dropped here rather than turned into the nil
                // id, which 319 would filter out anyway.
                match member_avatar(&member.agent_id) {
                    Some(agent) => Some(Member {
                        agent,
                        powers: member.agent_powers,
                    }),
                    None => {
                        tracing::warn!(
                            "ferroan-region: group chat session member of {group} is stored under an identifier that narrows to no agent: {}",
                            member.agent_id
                        );
                        None
                    }
                }
            })
            .collect()
    }

    /// `m_presenceService.GetAgents` (311-312), behind `m_usersOnlineCache`
    /// (309-314). `None` is the call's own failure, which [`Presence`] documents;
    /// 316-319 then answers nobody online, and the sender still hears their own
    /// line at 344 — which is the row's closing clause and what the pin's own
    /// test measures.
    ///
    /// 306-308 records what the cache costs: "members coming online will not see
    /// all group members until after `m_usersOnlineCacheExpirySeconds` has
    /// elapsed." Ferroan's bound is [`MAX_PRESENCE_CACHE`] keys where the pin's is
    /// unbounded; a group past it is not cached and asks again next line, which is
    /// what the pin does on a miss, so nothing a viewer sees changes.
    async fn online_agents(&self, group: Uuid, asked: &[Uuid]) -> Option<Vec<PresenceRow>> {
        // 121-128: the pin's connector does not make "a useless network call" for
        // an empty parameter list. Ferroan's client would post one, so the
        // short-circuit stays here.
        if asked.is_empty() {
            return Some(Vec::new());
        }
        if let Some(rows) = self.online_lookup(group) {
            return Some(rows);
        }
        let rows = self.presence.get_agents(asked).await?;
        self.online_store(group, &rows);
        Some(rows.clone())
    }

    /// 309-310: the cache read. [`OnlineCache::prune`] ran on the last insert and
    /// runs again here, so an entry past [`PRESENCE_CACHE_SECONDS`] is gone before
    /// it is read and the line asks again. The prune on a read is what makes the
    /// twenty seconds mean what 306-308 says they mean: a room that keeps talking
    /// hits this branch every line and never reaches [`Self::online_store`], so an
    /// entry nothing expires is served forever and the wait 307 names never
    /// elapses. No line of the cache itself is cited here — `ExpiringCache`, the
    /// type 309 reads and 313 fills, is declared nowhere in the pin's source tree
    /// and the token is in the `OpenMetaverse.Types` assembly the pin references —
    /// so the witness is 76's twenty and 313's request for it, and not an inside.
    /// `Mutex::lock` takes `&self`, so the read can rewrite through it.
    fn online_lookup(&self, group: Uuid) -> Option<Vec<PresenceRow>> {
        let mut online = self
            .online
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        online.prune();
        online.entries.get(&group).map(|(_, rows)| rows.clone())
    }

    /// 313: `m_usersOnlineCache.Add(groupID, onlineAgents, expiry)`, with the
    /// prune before it so the key bound counts live groups and not ones the pin
    /// would have re-asked.
    ///
    /// `Add` is **first-write-wins**, and the entry already there stays: the
    /// pin's `ExpiringCache.Add` answers false and leaves the stored value when
    /// the key is live (`OpenMetaverse.Types/ExpiringCache.cs` 113), so two
    /// posts whose cache misses overlap install the first answer and drop the
    /// second. This matters because the two answers can disagree — a member who
    /// logged in between the two reads is online in one and not the other — and
    /// a late reply that overwrote the first would change who receives every
    /// later line for the rest of the cache's twenty seconds. The lookup at
    /// [`Self::online_lookup`] prunes too, so an entry still present here is a
    /// live one and not an expired one waiting to be collected.
    fn online_store(&self, group: Uuid, rows: &[PresenceRow]) {
        let mut online = self
            .online
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        online.prune();
        if online.entries.contains_key(&group) {
            // 313's `Add` answered false: the first lookup's answer stands.
            return;
        }
        if online.entries.len() >= MAX_PRESENCE_CACHE {
            ferroan_diag::refuse(
                ferroan_diag::REGION_GROUP_CHAT_PRESENCE_CACHE,
                Kind::Soft,
                MAX_PRESENCE_CACHE as u64,
                (MAX_PRESENCE_CACHE as u64) + 1,
                ROUTE_PRESENCE_CACHE,
            );
            return;
        }
        online
            .entries
            .insert(group, (Instant::now(), rows.to_vec()));
    }

    /// `IGroupsServicesConnector.GetGroupRecord` (666, 705, 336, 608), as the
    /// group name or `None` when no record answers or the call failed. A failed call
    /// is a refusal, not a panic: the pin's connector throws and the module
    /// does not catch, so the packet is lost either way.
    async fn record(&self, group: Uuid) -> Option<String> {
        match self.groups.group_record(Uuid::nil(), group, None).await {
            Ok(Some(record)) => Some(record.group_name),
            Ok(None) => None,
            Err(error) => {
                tracing::error!(
                    "ferroan-region: group chat session group record lookup failed for {group}: {error}"
                );
                None
            }
        }
    }

    /// `MayChat` (261-265): the membership exists and its `GroupPowers` carry
    /// `GroupPowers.JoinChat`. The requesting principal is the zero id, as at
    /// 263, and the agent is asked by its text, which is what the connector's
    /// principal column holds.
    async fn may_chat(&self, agent: Uuid, group: Uuid) -> bool {
        match self
            .groups
            .group_membership(Uuid::nil(), &agent.to_string(), group)
            .await
        {
            Ok(Some(membership)) => membership.group_powers & JOIN_CHAT != 0,
            Ok(None) => false,
            Err(error) => {
                tracing::error!(
                    "ferroan-region: group chat session membership lookup failed for {agent} in {group}: {error}"
                );
                false
            }
        }
    }

    /// The debug line 661, 695, 700, 708 and 716 write. Nothing is queued for a
    /// refusal, which is the whole of it: the pin's answer to a non-member is
    /// silence.
    fn refused(&self, agent: Uuid, group: Uuid, reason: &str) {
        if self.debug() {
            tracing::debug!(
                "ferroan-region: [Groups.Messaging]: {agent} {reason} {group}; dropped"
            );
        }
    }

    /// `AgentInvitedToGroupChatSession` (851-865): create the tracking keys if
    /// the group is not tracked (867-875), remove the agent from the dropped
    /// list (856-860) and add them to the invited list (862-864). `true` when
    /// the agent is in the invited list afterwards.
    fn invite(&self, agent: Uuid, group: Uuid) -> bool {
        let mut sessions = self.lock();
        if !sessions.dropped.contains_key(&group) {
            if sessions.dropped.len() >= MAX_SESSIONS {
                ferroan_diag::refuse(
                    ferroan_diag::REGION_GROUP_CHAT_SESSIONS,
                    Kind::Soft,
                    MAX_SESSIONS as u64,
                    (MAX_SESSIONS as u64) + 1,
                    ROUTE_SESSIONS,
                );
                return false;
            }
            sessions.dropped.insert(group, Vec::new());
            sessions.invited.insert(group, Vec::new());
        }
        if let Some(list) = sessions.dropped.get_mut(&group) {
            list.retain(|seen| *seen != agent);
        }
        let Some(list) = sessions.invited.get_mut(&group) else {
            return false;
        };
        if list.contains(&agent) {
            return true;
        }
        if list.len() >= MAX_SESSION_MEMBERS {
            ferroan_diag::refuse(
                ferroan_diag::REGION_GROUP_CHAT_MEMBERS,
                Kind::Soft,
                MAX_SESSION_MEMBERS as u64,
                (MAX_SESSION_MEMBERS as u64) + 1,
                ROUTE_MEMBERS,
            );
            return false;
        }
        list.push(agent);
        true
    }

    /// `AgentDroppedFromGroupChatSession` (839-849). The group key is created
    /// only by `CreateGroupChatSessionTracking` (867-875), which runs only from
    /// `AgentInvitedToGroupChatSession` (854) — so a group nobody was ever
    /// invited to has no key here and this records nothing at all. That is the
    /// pin's behaviour and not a Ferroan one: `hasAgentDroppedGroupChatSession`
    /// (831-837) reads the same missing key and answers false.
    fn drop(&self, agent: Uuid, group: Uuid) -> bool {
        let mut sessions = self.lock();
        let Some(list) = sessions.dropped.get_mut(&group) else {
            return false;
        };
        if list.contains(&agent) {
            return true;
        }
        if list.len() >= MAX_SESSION_MEMBERS {
            ferroan_diag::refuse(
                ferroan_diag::REGION_GROUP_CHAT_MEMBERS,
                Kind::Soft,
                MAX_SESSION_MEMBERS as u64,
                (MAX_SESSION_MEMBERS as u64) + 1,
                ROUTE_MEMBERS,
            );
            return false;
        }
        list.push(agent);
        true
    }

    /// `hasAgentBeenInvitedToGroupChatSession` (824-829).
    pub fn invited(&self, agent: Uuid, group: Uuid) -> bool {
        self.lock()
            .invited
            .get(&group)
            .is_some_and(|list| list.contains(&agent))
    }

    /// `hasAgentDroppedGroupChatSession` (831-837).
    pub fn dropped(&self, agent: Uuid, group: Uuid) -> bool {
        self.lock()
            .dropped
            .get(&group)
            .is_some_and(|list| list.contains(&agent))
    }

    /// `ResetAgentGroupChatSessions` (815-822): the agent is removed from every
    /// list in both dictionaries and every key stays. `OnNewClient` (436-441)
    /// calls it on the next login. Not wired here — see the module doc.
    pub fn reset_agent(&self, agent: Uuid) {
        let mut sessions = self.lock();
        for list in sessions.dropped.values_mut() {
            list.retain(|seen| *seen != agent);
        }
        for list in sessions.invited.values_mut() {
            list.retain(|seen| *seen != agent);
        }
    }

    /// How many group ids the dictionaries track. The count a bound stops.
    pub fn tracked_sessions(&self) -> usize {
        self.lock().dropped.len()
    }

    /// `queue?.Enqueue(...)` at 672, 679 and 639. The pin ignores the result,
    /// and so does this: the state is already written and a closed queue costs
    /// the viewer the element and nothing else.
    /// The queue's own encoder, the `LLSDxmlEncode2` family:
    /// [`CapsRegistry::enqueue_for`] stores `to_xml_builder`'s document.
    fn enqueue(&self, agent: Uuid, event: Llsd, caller: &'static str) {
        if let Err(error) = self.caps.enqueue_for(agent, event) {
            tracing::warn!(
                "ferroan-region: the group chat session {caller} event could not be queued for {agent}: {error}"
            );
        }
    }

    /// The pin's `BuildEvent` encoder. 583-590 serializes the event with
    /// `OSDParser.SerializeLLSDInnerXmlString` and hands
    /// `Enqueue(byte[], UUID)` (`EventQueueGetModule.cs` 231-256) the document
    /// without the `<llsd>` wrapper, which is stored as it is. The queue's own
    /// encoder is the other family and would write this event's `type` as
    /// `<integer />`, so the bytes are made here.
    fn enqueue_inner(&self, agent: Uuid, event: Llsd, caller: &'static str) {
        let element = ferroan_llsd::to_xml_inner_string(&event).into_bytes();
        if let Err(error) = self.caps.enqueue_raw_for(agent, &element, caller) {
            tracing::warn!(
                "ferroan-region: the group chat session {caller} event could not be queued for {agent}: {error}"
            );
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Sessions> {
        self.sessions
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }
}

/// `ChatterBoxSessionStartReplyViaCaps` (729-750), built as
/// `queue.BuildEvent("ChatterBoxSessionStartReply", bodyMap)` and enqueued at
/// 749. The four maps are in the pin's own `Add` order: `moderated_mode`,
/// `session_name`, `type`, `voice_enabled` inside `session_info`, and
/// `session_id`, `temp_session_id`, `success`, `session_info` inside the body.
///
/// `type` is `0` and both session ids are the group's: the pin passes
/// `groupID` twice (743-744) and hard-codes the type, so a start reply for a
/// group is the same shape as one for anything else.
///
/// That `OSD.FromInteger(0)` (739) reaches the wire as the serializer's
/// `<integer>0</integer>` and not as the builder family's `<integer />`,
/// because 749 goes through `BuildEvent` and not through the queue module's
/// own `ChatterBoxSessionStartReply` handler (`EventQueueGetHandlers.cs`
/// 272-296), which does build the event with `LLSDxmlEncode2` and which this
/// module never calls. The module's own `enqueue_inner` is the encoder that
/// matches, and the recorded bytes carry `<integer>0</integer>`.
pub fn start_reply(group: Uuid, group_name: &str) -> Llsd {
    let mut moderated = Llsd::new_map();
    moderated.insert("voice", false);

    let mut session = Llsd::new_map();
    session.insert("moderated_mode", moderated);
    session.insert("session_name", group_name);
    // 739's `OSD.FromInteger(0)`, spelled as an `i32` because `Llsd` takes both
    // `i32` and `u32` and a bare literal would leave the choice to inference.
    session.insert("type", 0i32);
    session.insert("voice_enabled", false);

    let mut body = Llsd::new_map();
    body.insert("session_id", group);
    body.insert("temp_session_id", group);
    body.insert("success", true);
    body.insert("session_info", session);

    build_event("ChatterBoxSessionStartReply", body)
}

/// One `GroupChatListAgentUpdateData` (35-69): the agent, and whether they
/// entered or left.
pub type Update = (Uuid, bool);

/// `ChatterBoxSessionAgentListUpdates` (232-257), enqueued at 679 and 639.
///
/// The body holds three keys in the pin's order — `agent_updates`, then the
/// empty `updates` map its `AddEmptyMap` (253) writes, then `session_id` — and
/// each agent's map holds `info` and then `transition`. Inside `info` the three
/// keys are `can_voice_chat`, `is_moderator` and `mutes`, and `mutes` holds one
/// key, `text`.
///
/// `text` is a **boolean**, not a string. `GroupChatListAgentUpdateData.mutedText`
/// is declared `bool` (`IEventQueue.cs` 40) and the one constructor the
/// module uses, at 637 and 677, sets it `false` (48), so `AddElem("text", up.mutedText, sb)`
/// at 243 writes `<boolean>0</boolean>`. The field's name says otherwise and
/// the encoder does not care.
///
/// `can_voice_chat` and `is_moderator` are `false` for every update the module
/// sends: 677 and 637 both use the one-argument constructor (43-50), which sets
/// all three. Neither groups module uses the five-argument form (61-68); the
/// pin's voice module does, at `A2AAgentListDelivery.cs` 47 and 63 and
/// `CallModerationDelivery.cs` 39, which is not this module's path.
pub fn agent_list_updates(group: Uuid, updates: &[Update]) -> Llsd {
    let mut agent_updates = Llsd::new_map();
    for (agent, enter) in updates {
        let mut info = Llsd::new_map();
        info.insert("can_voice_chat", false);
        info.insert("is_moderator", false);
        let mut mutes = Llsd::new_map();
        mutes.insert("text", false);
        info.insert("mutes", mutes);

        let mut one = Llsd::new_map();
        one.insert("info", info);
        one.insert("transition", if *enter { "ENTER" } else { "LEAVE" });
        agent_updates.insert(agent.to_string(), one);
    }

    let mut body = Llsd::new_map();
    body.insert("agent_updates", agent_updates);
    // 253: `AddEmptyMap("updates", sb)`, which the pin's builder family wrote
    // `<key>updates</key><map />` and which the recorded bytes carry. This
    // writer holds no marker for the call that produced an empty map and
    // writes `<map></map>` for every one, so this is the one key on which the
    // two documents differ; the integration test names it.
    body.insert("updates", Llsd::new_map());
    body.insert("session_id", group);

    build_event("ChatterBoxSessionAgentListUpdates", body)
}

/// One component of 183's `Vector3`, as the pinned encoder writes it.
///
/// `AddElem(string, Vector3, osUTF8)` writes each component with that component's
/// own `ToString` and special-cases a zero. Measured at
/// `UtopiaSkye.OpenMetaverse.StructuredData` 1.2.9 — the package
/// `Directory.Build.props` 30 pins and the group chat oracle builds against — by
/// calling that overload the way 183 calls it and reading the buffer back the way
/// `InstantMessageBody` does: `96.1f` comes back `<real>96.1</real>`, `0.1f`
/// `<real>0.1</real>`, `1234.5678f` `<real>1234.5677</real>`, `-0f`
/// `<real>0</real>`, `1e-5f` `<real>1E-05</real>` and the smallest positive
/// subnormal — `float.Epsilon` in the assembly's own spelling, and not
/// `f32::EPSILON`, which is 2^-23 and a different value — `<real>1E-45</real>`,
/// the same text under the invariant, `de-DE` and `en-US` cultures. The same
/// encoder's `Double` overload over the widened value answers
/// `<real>96.0999984741211</real>` for that `96.1f`, which is what widening a
/// component to an `f64` here and letting [`ferroan_llsd::format_real`] render the
/// double produced: the digits of the exact widening and not the digits of the
/// single, seventeen of them where the pin writes at most nine.
///
/// [`crate::instant_message::format_single`] is the single's rule already ported
/// for the XML-RPC position fields, so a component goes through its text and back
/// as the double nearest it, and that double renders as the same text:
/// `format_single` never emits more than nine significant digits, and a double's
/// rounding interval at one magnitude is narrower than the gap between two
/// decimals of nine digits or fewer.
///
/// Three components the round trip does not carry. Each is measured, none is
/// witnessed by a recording, and `docs/found/Q754.md` carries all three with the
/// measurement behind them.
///
/// A component at or above 1e9 keeps the pin's nine digits and loses its
/// notation: .NET's general format turns scientific at an exponent of 9 for a
/// `Single` and at 17 for a `Double`, so the pin writes `1.234568E+09` for
/// `1234567890f` where this writes `1234568000`.
///
/// Any component the pin writes in scientific notation loses the case of its
/// exponent marker, above 1e9 and below 1e-4 alike, because `LLSDxmlEncode2`
/// writes `E` and [`ferroan_llsd::format_real`] writes `e`. That one is the
/// builder writer's own pre-existing difference and not this round trip's: the
/// same package's `OSDParser.SerializeLLSDXmlToBytes`, which wrote
/// `fixtures/oracle/llsd/xml/real-max.bin`, writes `e` too. Correcting it would
/// change every scientific real in every builder-form element, so it is a finding
/// of its own and not a line of a review fix.
///
/// A non-finite component writes [`ferroan_llsd::format_real`]'s infinity, which
/// the writer reduces to the single byte 0x1E, where the pin writes the ASCII
/// `Infinity`. That one **is** reachable from the wire: the position arrives as an
/// `LLVector3`, three raw little-endian `f32`s and no bit pattern one the reader
/// refuses, while `crates/ferroan-llsd/src/dotnet.rs` 60-72 is an LLSD document
/// reader and a channel this field never takes. It is not closed here: the byte
/// rule is `ferroan-llsd`'s and every caller of its XML writer moves with it, so
/// `docs/decisions/D-Q754-the-queued-real-infinity-diverges.md` records the
/// deferral, what the pin answers and what a fix would move.
///
/// The one non-finite shape the round trip does carry is `NaN`, and it is carried
/// for a stated reason and not by luck: [`crate::instant_message::format_single`]
/// writes the ASCII word, `f64::from_str` reads it back as a NaN, and
/// [`ferroan_llsd::format_real`] answers `NaN` for a NaN double, so the assembly
/// and this writer spell it the same. `src/group_chat/tests.rs` asserts that row
/// beside the infinity above it, so the count of three stays witnessed rather
/// than assumed.
///
/// None of the three is a digit loss and no region coordinate reaches any of
/// them.
fn position_component(value: f32) -> Llsd {
    // Every text `format_single` writes — a decimal, a scientific form, `0`,
    // `NaN`, `Infinity` or `-Infinity` — `f64::from_str` reads, so the fallback
    // is unreachable; that was checked against the toolchain rather than assumed,
    // all six spellings parsing. It is a fallback and not an `unwrap` because the
    // component came off a packet, and what it falls back to is the widening this
    // row used before the round trip.
    let text = crate::instant_message::format_single(value);
    Llsd::Real(text.parse::<f64>().unwrap_or(f64::from(value)))
}

/// `ChatterBoxInvitation` (`EventQueueGetHandlers.cs` 214-230), enqueued at 229
/// to the agent 619-635 names as `AgentID` — the member the fan-out reached at
/// 579 who has not opened the session yet. For that member the invitation is the
/// line's only carrier: 582 and 584 are an `if` and an `else`, and
/// `AddAgentToSession` sends nothing of its own.
///
/// # The name and the event
///
/// The handler is `ChatterboxInvitation`, lowercase `b`, and the name it writes
/// into the element at 219 is `ChatterBoxInvitation`, capital `B`. The recorded
/// case carries the capital, and `EventName` in `tools/group-chat-oracle` reads it
/// back out of the bytes for the same reason.
///
/// # The three encoders, and which one this is
///
/// This is the queue module's own handler, so it is built with `LLSDxmlEncode2`
/// and reaches the wire through `GroupChat::enqueue`, the `to_xml_builder`
/// family — the same one [`agent_list_updates`] uses. [`start_reply`] is not: it
/// goes through `BuildEvent` and `SerializeLLSDInnerXmlString`, and the two
/// families disagree on a zero integer, a nil uuid, an empty string and an empty
/// byte array. The two shapes this element carries that the other two never do
/// are the nil uuid at 184 (`<uuid />`) and the `uint` at 195.
///
/// # The `uint` timestamp
///
/// 195 passes `msg.timestamp`, a `uint`, to `AddElem(string, uint)`
/// (LLSDxmlEncode.cs 535-538), which writes no number: it calls
/// `uintToByteArray` (961-969) for four bytes most significant first and hands
/// those to the `byte[]` overload (484-498), so the wire carries
/// `<binary>` + base64 + `</binary>`. [`ferroan_llsd::Llsd::uint`] is that
/// conversion and not [`ferroan_llsd::Llsd::Integer`], which the same value would
/// have written as `<integer>1234567890</integer>`. Which of the two a queued
/// element carries is decided by the C# parameter's type at the call, and here it
/// is `uint` — the same field 584's packet carries as a `uint` too, and the two
/// are not the same bytes.
///
/// # What the bucket is, and what bounds it
///
/// 634 passes `OpenMetaverse.Utils.StringToBytes(groupInfo.GroupName)`: the
/// **group's** name, as UTF-8, and not the viewer's own bucket. The viewer's
/// bucket was tested at 334 and cut to 255 bytes at 338, which is a different
/// conversion (`Util.StringToBytes256`, reported under
/// `region.group-chat-bucket`) and a different element; reusing
/// `group_bucket` here would cut bytes the pin does not cut.
///
/// So this one copies the whole name, like the name it comes from: the groups
/// service answers `GetGroupRecord` (608) with no cap of its own
/// (`docs/limits/groups.reply-rows.md`), and 634 takes the whole of it — 300
/// characters came back as 301 bytes from the pinned assembly.
///
/// What holds the name before this copies it is the read under the service.
/// `groups.store-row-bytes` measures every text cell of every row against 64 MiB
/// and refuses the read past it
/// (`docs/limits/groups.store-row-bytes.md`), and `Name` is one of those cells,
/// so a longer name reaches no Rust `String`. PostgreSQL and MySQL declare the
/// column `character varying(255)` and `varchar(255)`; SQLite enforces neither,
/// so on that store the row bound is the only one. One fan-out multiplies what
/// survives by `region.group-chat-fanout`'s 1024, and the pin multiplies the
/// same name by a member list nothing bounds at all.
///
/// The viewer's event queue holds the element and not the name, and sits behind
/// this copy. It carries three limits: `event.bytes` refuses an element past
/// 256 KiB, `EventQueue::enqueue` counts the element's own text and bytes with
/// `check_size` before it calls `to_xml_builder` so one past that bound costs no
/// encode, and `EventQueue::push` holds `event.queue` and `event.queue-bytes`
/// behind those two. What `check_size`'s refusals do not carry is a limit id —
/// they answer `EventQueueError::EventLimit` and no diagnostic call runs with
/// them — which is a gap in `crates/ferroan-client/src/event_queue.rs` and not a
/// fourth bound this element needs, and `docs/found/Q754.md` puts it to the
/// manager. This module's `enqueue` logs the refusal the pin ignores at 672, 679
/// and 639.
///
/// The conversion is `invitation_bucket`, not `group_bucket`: 634 is
/// `Utils.StringToBytes`, the one-argument OpenMetaverse overload, and 338 is
/// `Util.StringToBytes256`, a different function with a 255-byte cut and a limit
/// id of its own. Reusing the second here would cut bytes the pin does not cut
/// and report a limit the pin never reaches.
///
/// # The order, and the keys 219-228 write
///
/// `StartEvent` (48-56) writes `{message, body}`, then 220-223 write four keys in
/// the handler's own order — `session_id`, `from_name`, `session_name`, `from_id`
/// — and 225-228 append `InstantMessageBody` (174-212) raw: `AddLLSD(string,
/// osUTF8)` (LLSDxmlEncode.cs 786-789) is a bare `sb.Append(e)`, and what it
/// appends is one keyed map, `<key>instantmessage</key><map>…</map>`. Building
/// that map here and inserting it under `instantmessage` writes the same bytes,
/// so no raw text is carried across the seam.
///
/// `from_name` (221) is the **sender's** display name, 625's `msg.fromAgentName`,
/// and `session_name` (222) is the group's. Two of the four keys appear a second
/// time inside `message_params` — `from_name`, 221's, at 194, and `from_id`,
/// 223's, at 199 — which is the pin's own repetition and not a mistake to tidy.
/// `id` (193) and `session_id` (220) are both the group: 632
/// passes `new UUID(msg.imSessionID)` as the transaction id, and `imSessionID`
/// has been the group's id since 326.
///
/// Two values are hard-coded and not read off anything: `region_id` at 184 is
/// `UUID.Zero`, not this region's, and the three the 225-228 call passes to
/// `InstantMessageBody`'s last three parameters are `true`, `0` and `true` —
/// `check_estate`, `god_level` and `limited_to_estate`. The region id 98 stamps
/// on the packet is therefore not in the invitation at all.
pub fn invitation(packet: &GroupChatPacket, stamp: &Stamp, group: Uuid, group_name: &str) -> Llsd {
    let mut body = Llsd::new_map();
    // 220-223.
    body.insert("session_id", group);
    body.insert("from_name", packet.from_agent_name.as_str());
    body.insert("session_name", group_name);
    body.insert("from_id", packet.from_agent);

    // 181-201: `message_params`.
    let mut params = Llsd::new_map();
    // 182, a `byte`. The pin's byte overload writes `<integer />` over zero and
    // `<integer>N</integer>` otherwise, which is this family's integer rule.
    params.insert("type", i32::from(packet.dialog));
    // 183, a `Vector3`. The overload (585-616) special-cases each zero component
    // and always closes the array after Z, which lands on the same bytes as three
    // reals in an array: its `<real>0</real>` is what this writer writes for a
    // zero, including the `-0` a widened component would otherwise carry. Each
    // component is written with that component's own single-precision rule and
    // not with the widened double's, which is [`position_component`] and not
    // `f64::from`.
    params.insert("position", packet.position.map(position_component).to_vec());
    // 184: hard-coded `UUID.Zero`, which the builder family writes `<uuid />`.
    params.insert("region_id", Uuid::nil());
    params.insert("to_id", packet.to_agent);
    // 186: the literal `0`, an `int`, over the same zero rule.
    params.insert("source", 0i32);

    // 188-190: `data`, and 634's bucket — the group's name, uncut, terminated.
    let mut data = Llsd::new_map();
    data.insert("binary_bucket", invitation_bucket(group_name));
    params.insert("data", data);

    // 192-200.
    params.insert("message", packet.message.as_str());
    params.insert("id", group);
    params.insert("from_name", packet.from_agent_name.as_str());
    // 195: the `uint`, as four big-endian bytes.
    params.insert("timestamp", Llsd::uint(stamp.timestamp));
    // 196 and 198: `(offline ? 1 : 0)` and `(int)ttl`, both `int`s, and the
    // literal `1` 631 passes for the ttl.
    params.insert("offline", i32::from(packet.offline == 1));
    // 197: `(int)msg.ParentEstateID`. The cast is unchecked in C# as it is here,
    // so a parent at or above 2^31 goes negative in both.
    params.insert("parent_estate_id", stamp.parent_estate_id as i32);
    params.insert("ttl", 1i32);
    params.insert("from_id", packet.from_agent);
    params.insert("from_group", packet.from_group);

    // 180's open and 201's close: `message_params` is one keyed map, and 203
    // opens `agent_params` **after** it, not inside it — 208 and 209 close the
    // two and then the outer one, which is why the element ends in three
    // `</map>` and not two.
    let mut instant_message = Llsd::new_map();
    instant_message.insert("message_params", params);

    // 203-207, and the three literals 225-228 passes for them.
    let mut agent_params = Llsd::new_map();
    agent_params.insert("agent_id", packet.from_agent);
    agent_params.insert("check_estate", true);
    agent_params.insert("god_level", 0i32);
    agent_params.insert("limited_to_estate", true);
    instant_message.insert("agent_params", agent_params);

    // The whole of it appended raw by 225-228 as one keyed map.
    body.insert("instantmessage", instant_message);

    build_event("ChatterBoxInvitation", body)
}

/// `BuildEvent` (583-590): the `{message, body}` map both elements are built
/// as. The two are serialized by different encoders — [`start_reply`] by
/// `SerializeLLSDInnerXmlString` at 589 through
/// [`ferroan_llsd::to_xml_inner_string`], [`agent_list_updates`] by
/// `LLSDxmlEncode2` through [`ferroan_client`]'s queue — because they do not
/// write the same bytes for the same value. See the module doc.
fn build_event(name: &str, body: Llsd) -> Llsd {
    let mut event = Llsd::new_map();
    event.insert("message", name);
    event.insert("body", body);
    event
}

/// `Util.StringToBytes256(groupInfo.GroupName)` (338), as the create-update text
/// field: 254 bytes of text cut on a character boundary, a U+0000 ending the text
/// before it is encoded, and one NUL appended. `Util.StringToBytes256`
/// (`Util.cs` 2880-2883) is OpenMetaverse's `Utils.StringToBytes(str, 255)`, which
/// the pin does not carry in its source; the conversion is the one
/// `tools/object-say-oracle` recorded from the pinned C# at
/// `fixtures/object-say/bucket-long.bin` (255 bytes) and `bucket-nul.bin` (2), and
/// [`ferroan_scene::create_update::text_field_with`] is that port.
///
/// The name is outside input: it arrives from the groups service's
/// `GetGroupRecord` (336) and no cap of the service's own bounds it, so the cut
/// reports here under its own id and route. The viewer's own bucket is not passed
/// through this and inherits the packet's bound, `udp.datagram`.
fn group_bucket(name: &str) -> Vec<u8> {
    ferroan_scene::create_update::text_field_with(
        name,
        ferroan_diag::REGION_GROUP_CHAT_BUCKET,
        ROUTE_BUCKET,
    )
}

/// `OpenMetaverse.Utils.StringToBytes(groupInfo.GroupName)` (634): the name's
/// UTF-8 bytes and one NUL, and **nothing at all** for an empty name.
///
/// Measured, not read. The assembly is on this host as the NuGet package
/// `UtopiaSkye.OpenMetaverse` 1.2.9, which the pin's `Directory.Build.props` 30
/// names, and its source is not checked out anywhere here — the only
/// `StringToBytes` in the pin's own tree is `Util.cs` 2866-2883, the 255-byte
/// overload 338 uses. So the rule came from calling the pinned assembly: a
/// 17-character name came back as 18 bytes ending `00`, a name with Latin-1 and
/// CJK characters came back as 27 bytes of UTF-8 and a NUL rather than 18 of
/// ASCII, an empty name came back as **zero** bytes and not one, and a name
/// carrying a NUL came back padded rather than terminated. The recorded
/// invitation in `fixtures/group-chat/session.json` is the shape that matters and
/// it agrees: `Q2hhdHRlciBHcm91cCBPbmUA` is 18 bytes, "Chatter Group One" and a
/// NUL.
///
/// The NUL-bearing names are the gap and are not reproduced. A group name comes
/// from the groups service's stored text and carries no NUL, and the pin's own
/// behaviour there is not one rule but three (a leading NUL pads to the length
/// plus one, a trailing one does not), so encoding a guess would put a wrong
/// byte on the wire where this puts a documented one.
fn invitation_bucket(name: &str) -> Vec<u8> {
    if name.is_empty() {
        // Zero bytes, so the encoder writes `<binary />` (LLSDxmlEncode.cs
        // 484-498 over OSUTF8Constants.cs 59) and not `<binary>AA==</binary>`.
        return Vec::new();
    }
    let mut bytes = name.as_bytes().to_vec();
    bytes.push(0);
    bytes
}

/// `(uint)Util.UnixTimeSinceEpoch()` (`GridInstantMessage.cs` 101-102 at Pin10),
/// the seconds since the epoch truncated the way the C# `int` is and then cast to
/// the wire's `uint`. The pin stamps this in the scene constructor through the
/// handler's `addTimestamp` at `LLClientView.cs` 9146, so it is the moment the
/// line is built and not the moment the viewer sent it.
fn unix_seconds() -> u32 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as u32
}

#[cfg(test)]
mod tests;
