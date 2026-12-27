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
//     (the config gate `Initialise` 83-127 and `Name` 227, `AddRegion`
//      129-150, `RegionLoaded` 152-191, `MayChat` 261-265,
//      `ProcessMessageFromGroupSession` 550-597, `AddAgentToSession`
//      599-643, `OnInstantMessage` 649-725,
//      `ChatterBoxSessionStartReplyViaCaps` 729-750, the two session
//      dictionaries 78-79 and their two readers and four writers, 813-876)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (`HandlerImprovedInstantMessage` 9126-9149: the `GridInstantMessage`
//      built at 9135-9146 and the `OnInstantMessage` raise at 9148)
//   Source/OpenSim.Region.ClientStack.LindenCaps/EventQueue/EventQueueGetHandlers.cs
//     (`StartEvent` 48-56, `EndEventToBytes` 68-73,
//      `ChatterBoxSessionAgentListUpdates` 232-257, `BuildEvent` 583-590)
//   Source/OpenSim.Region.Framework/Interfaces/IEventQueue.cs
//     (`GroupChatListAgentUpdateData` 35-69, the five fields a list update
//      carries and the defaults its one-argument constructor sets at 43-50)
//   OpenSim-NGC/OpenSim-Tranquillity
//    7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: the two session dictionaries are bounded and report through
//   `ferroan-diag`, where the pin's are not; `ChatterboxInvitation` (619-635)
//   is not built here, which the module doc records; the lists are keyed by
//   `Uuid` and not by the agent's text; and the packet the circuit posts
//   carries the four fields this module reads and nothing else.
// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q753 (P5.23c): the region's group chat session.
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
//! Two event-queue elements, and neither is a packet. [`start_reply`] is
//! `ChatterBoxSessionStartReplyViaCaps` (729-750), which builds an `OSDMap`
//! and hands it to `BuildEvent` (583-590); [`agent_list_updates`] is
//! `ChatterBoxSessionAgentListUpdates` (232-257), which the queue module's own
//! handler builds with the `LLSDxmlEncode2` Add* family. Both write the same
//! envelope, `<map><key>message</key>…<key>body</key><map>…</map></map>`, and
//! so does the captured `ParcelProperties` element in
//! `fixtures/parcel-properties/walk.bin`, which also witnesses the two element
//! forms this module writes and the serializers would write differently: a
//! boolean as `<boolean>1</boolean>` and not `<boolean>True</boolean>`.
//!
//! **The two encoders do not write the same bytes, and the recorded pair is
//! the witness.** `BuildEvent` serializes with
//! `OSDParser.SerializeLLSDInnerXmlString` (589), so the start reply's
//! `OSD.FromInteger(0)` (739) is `<integer>0</integer>` on the wire, where
//! `LLSDxmlEncode2`'s int overload writes `<integer />` for the same value and
//! that is the form [`ferroan_client`]'s queue and `walk.bin` carry. The agent
//! list differs the other way on one key: 253's `AddEmptyMap("updates", sb)`
//! wrote `<key>updates</key><map />`, and [`ferroan_llsd`]'s writer has no
//! marker for which C# call produced an empty map and writes `<map></map>` for
//! every one. [`tools/group-chat-oracle`] records both messages' bytes from
//! the pin's own encoders, and
//! `crates/ferroan-region/tests/group_chat_session.rs` compares them against
//! what this module writes and names the one key that differs.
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
//! `ChatterboxInvitation` (619-635), the third element `AddAgentToSession`
//! enqueues, is not built. The row's closing clause names
//! `ChatterBoxSessionStartReply` and `ChatterBoxSessionAgentListUpdates` and
//! not it; it needs a whole `InstantMessageBody` encoder, which Ferroan does
//! not have; and it is reached from the fan-out that P5.23h owns.
//!
//! `SendMessageToGroup` (289-427), the line's own delivery, is P5.23g, and the
//! grid forward at 389-410 is P5.23h. A `SessionSend` this module accepts ends
//! at [`Outcome::Taken`] or [`Outcome::Ready`], with the line undelivered.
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

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use uuid::Uuid;

use ferroan_client::{
    CapsRegistry, DIALOG_SESSION_ADD, DIALOG_SESSION_DROP, DIALOG_SESSION_GROUP_START,
    DIALOG_SESSION_SEND, GroupChatPacket,
};
use ferroan_config::Config;
use ferroan_diag::Kind;
use ferroan_llsd::Llsd;
use ferroan_services::groups::JOIN_CHAT;

use crate::config::{RegionConfigError, boolean, boolean_or};
use crate::groups::GroupsClient;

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
        // online-only filter (309-319), which is P5.23g's.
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
    /// `SendMessageToGroup` is P5.23g's. Nothing is queued for anyone here,
    /// including the sender: the line is handed on, not answered.
    Line,
    /// The agent is in the dropped list — and only when the group was already
    /// tracked (841), so a drop for a group nobody was ever invited to is
    /// recorded nowhere.
    Dropped,
    /// 582 ran: [`GroupChat::add_agent_to_session`] invited the recipient and
    /// queued its list update. The line itself was not delivered.
    Taken,
    /// 583-584's branch, minus the delivery: the recipient is present and
    /// already invited, so the pin sends the line through the client. That send
    /// is P5.23g's.
    Ready,
    /// 587-590: no active client for the recipient, which the pin answers with
    /// a warning and nothing else.
    Absent,
    /// 668's tests, 692-697's chat gate, 705-710's "not a group session" or
    /// 713-718's `MayChat` refused. The pin answers nothing at all.
    Refused,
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

/// The region's group chat session module (Q753).
#[derive(Clone)]
pub struct GroupChat {
    gate: Gate,
    groups: GroupsClient,
    caps: CapsRegistry,
    sessions: Arc<Mutex<Sessions>>,
}

impl GroupChat {
    /// Built once at dispatch, from the same three handles the region's other
    /// group work reads: the config gate, the groups connector and the caps
    /// registry whose event queues carry the two elements.
    pub fn new(gate: Gate, groups: GroupsClient, caps: CapsRegistry) -> Self {
        Self {
            gate,
            groups,
            caps,
            sessions: Arc::new(Mutex::new(Sessions::default())),
        }
    }

    /// Whether the module runs: `AddRegion`'s `m_groupMessagingEnabled` test
    /// (131-132) and `RegionLoaded`'s first interface test (154-167), which
    /// disables the module when no `IGroupsServicesConnector` is registered.
    ///
    /// `RegionLoaded`'s other two tests (169-187) are not this row's. The
    /// `IMessageTransferModule` it asks for is used at one place only, 410,
    /// inside `SendMessageToGroup`'s grid forward — P5.23h's; its other three
    /// mentions are the declaration at 49, the null test at 172 and `Close`'s
    /// nulling at 217. The `IUserManagement` it asks for is never used at all:
    /// declared at 50, assigned at 179 and null-tested at 182, which is its
    /// last mention in the file.
    pub fn active(&self) -> bool {
        self.gate.enabled() && self.groups.registered()
    }

    /// `m_debugEnabled` (122).
    pub fn debug(&self) -> bool {
        self.gate.debug()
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
                    // to resend it with client.SendInstantMessage". The send is
                    // P5.23g's; what runs here is the invite and the list
                    // update.
                    return self.add_agent_to_session(to, group).await;
                }
                // 583-584: already in the session, so the pin hands the line to
                // the client. That delivery is P5.23g's.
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

    /// `OnInstantMessage`'s `SessionSend` arm (685-724), up to the delivery.
    async fn send_line(&self, agent: Uuid, packet: &GroupChatPacket) -> Outcome {
        let group = packet.session;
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
        // 723: `SendMessageToGroup(im, GroupID)` — P5.23g. The line is not
        // delivered here, to anyone, including the sender.
        Outcome::Line
    }

    /// `AddAgentToSession` (599-643), minus the invitation element.
    ///
    /// The recipient is present: the only caller tested it at 571. The list
    /// update goes to `new UUID(msg.toAgentID)` (639), which is the same agent
    /// the call was made for (582 passes `toAgentID`).
    async fn add_agent_to_session(&self, agent: Uuid, group: Uuid) -> Outcome {
        // 603.
        self.invite(agent, group);
        // 608-609: the group record must exist, and the whole element block
        // sits inside that test.
        if self.record(group).await.is_none() {
            return Outcome::Refused;
        }
        // 611-635: `ChatterboxInvitation`, not built here. See the module doc.
        self.enqueue(
            agent,
            agent_list_updates(group, &[(agent, true)]),
            "agent-list-updates",
        );
        Outcome::Taken
    }

    /// `IGroupsServicesConnector.GetGroupRecord` (666, 705, 608), as the group
    /// name or `None` when no record answers or the call failed. A failed call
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

#[cfg(test)]
mod tests;
