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
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//   Source/OpenSim.Region.ClientStack.LindenCaps/EventQueue/EventQueueGetHandlers.cs
//   Source/OpenSim.Framework/Util.cs
//   Source/OpenSim.Region.ClientStack.LindenCaps/EventQueue/EventQueueGetModule.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The circuit's groups bridge (Q758, row P5.24a; Q762, row P5.24b; Q763, row
//! P5.25): the seven group requests a viewer posts — the (368) activate, the
//! (237) names, the (366) members, the (371) role data, the (373) role members,
//! the (375) titles and the (351) profile — each one handed off the circuit's own
//! loop to the one worker `spawn_group_requests` runs for it, Q759's first FIX
//! having moved all eight group requests onto that worker and none of them onto a
//! task of its own, and answered on a bounded channel the serve loop reads, the
//! packets those answers turn into, and the one caps event the (368)'s membership
//! rows leave as while the viewing agent's event queue is open. C# registers all
//! seven async (`LLClientView.cs` 8534, 8680-8683 and 8684-8685) and runs them on
//! the client's `m_asyncPacketProcess` job queue, so the loop keeps answering
//! pings, resends, ACKs and `AgentUpdate`s while the group service is asked; this
//! file is that half of the shape. The model it copies is [`super::GroupRequests`]
//! and not [`super::State::request_agent_data_update`], Q745's (386) bridge, which
//! still starts a task per request: Q759's first FIX gave the eight group requests
//! the pin's own one engine and left the 386 as Q745 wrote it.
//!
//! Q758 moved these out of `circuit.rs` and edited no body, so a feature that
//! adds one of them lands here and not in `circuit.rs`, which is busy: the
//! declaration, the packet arms in the decode chain and the serve loop's select
//! arm are the whole of its edit there. Every item is `pub(super)`, which is the
//! visibility a private member of `circuit` had before the move — the circuit
//! module and its descendants, and no one outside the crate. The bounds are
//! `client.group-requests` ([`MAX_GROUP_REQUESTS`] and [`MAX_GROUP_NAMES`],
//! [docs/limits/client.group-requests.md](../../../../docs/limits/client.group-requests.md)
//! and
//! [docs/limits/client.group-names.md](../../../../docs/limits/client.group-names.md)),
//! the (59)'s two stored text fields are [`GROUP_NOTICE_TEXT_MAX`] bytes under
//! [docs/limits/client.group-notice-text-bytes.md](../../../../docs/limits/client.group-notice-text-bytes.md),
//! and the profile's quiet window is [`GROUP_PROFILE_QUIET`] and [`GROUP_PROFILE_REWIND`].

use super::*;

use crate::event_queue::EventQueueError;
use ferroan_llsd::Llsd;
use ferroan_protocol::bytes_to_string;

/// The `AgentGroupDataUpdate` event
/// `EventQueueGetHandlers.GroupMembershipData`
/// (`EventQueueGetHandlers.cs` 307-349 at Pin10
/// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) enqueues, and
/// [`State::send_group_memberships`] queues for a viewer whose caps event queue
/// is open. `LLClientView.SendAgentGroupDataUpdate` (4216-4247) asks the scene
/// for `IEventQueue` (4221) and hands the rows to this handler while that is not
/// null (4224), sending no packet; the 389 is its `else` (4228-4246). The
/// handler's body carries the packet's six row fields *and* a `NewGroupData`
/// list of `ListInProfile` (338-344), the one field the packet's `GroupData`
/// block has no room for.
///
/// The element order is the pin's: `AgentData` holding the one agent map
/// (311-313), then `GroupData` (323-336) and `NewGroupData` (338-345), one
/// `ListInProfile` map per row in row order (334). Rows with no members take the
/// zero-length branch (315-318), which writes both lists as an empty
/// `AddEmptyArray` — `<array />` under the builder form
/// `ferroan_llsd::to_xml_builder` serialises through, `<array></array>` under
/// the serializers.
///
/// Two elements are not the packet's. `GroupPowers` is the pin's C# `ulong`, and
/// its `AddElem` overload writes `<binary>` over eight big-endian bytes rather
/// than an integer — measured at `UtopiaSkye.OpenMetaverse.StructuredData` 1.2.9,
/// the assembly the handlers bind to (`Directory.Build.props` 32) — which is the
/// bytes `Llsd::Binary` writes under that form. And `GroupName` is the row's
/// whole name: the packet branch cuts it through `Util.StringToBytes256` (4239),
/// while this handler hands the string to `AddElem` uncut (332).
pub(super) fn agent_group_data_update_event(agent: Uuid, rows: &[SceneGroupMembership]) -> Llsd {
    let mut agent_data = Llsd::new_map();
    agent_data.insert("AgentID", agent);
    let mut group_data = Vec::with_capacity(rows.len());
    let mut new_group_data = Vec::with_capacity(rows.len());
    for row in rows {
        let mut group = Llsd::new_map();
        group.insert("GroupID", row.group_id);
        group.insert("GroupPowers", row.group_powers.to_be_bytes().to_vec());
        group.insert("AcceptNotices", row.accept_notices);
        group.insert("GroupInsigniaID", row.group_insignia_id);
        group.insert("Contribution", row.contribution);
        group.insert("GroupName", row.group_name.as_str());
        group_data.push(group);
        let mut profile = Llsd::new_map();
        profile.insert("ListInProfile", row.list_in_profile);
        new_group_data.push(profile);
    }
    let mut body = Llsd::new_map();
    body.insert("AgentData", vec![agent_data]);
    body.insert("GroupData", group_data);
    body.insert("NewGroupData", new_group_data);
    let mut event = Llsd::new_map();
    event.insert("message", "AgentGroupDataUpdate");
    event.insert("body", body);
    event
}

/// The (59)'s wire allowance for one stored text field: `Util.StringToBytes256`
/// at `LLClientView.cs` 12159-12160, which `Util.cs` 2880-2882 defines over
/// `Utils.StringToBytes(str, 255)`.
const GROUP_NOTICE_TEXT_MAX: usize = 255;

/// `InstantMessageDialog.GroupInvitationAccept`, the dialog
/// `GroupsModule.OnInstantMessage` (358) accepts on, and
/// `GroupInvitationDecline`, the dialog the same test declines on (Q760, row
/// P5.26). Both measured by reflecting the pin's own `UtopiaSkye.OpenMetaverse`
/// 1.2.9 assembly (`OpenMetaverse` 1.2.0.0), whose `InstantMessageDialog` is
/// byte-based and also answers `GroupInvitation` 3 and `MessageBox` 1. The enum
/// is not in the reference source, so the values are recorded in
/// `fixtures/group-notices/group-notices.txt` and not assumed; the region's
/// copies of all four live in `crates/ferroan-region/src/group_invites.rs`,
/// which is the side that builds the messages.
pub(super) const DIALOG_GROUP_INVITATION_ACCEPT: u8 = 35;
pub(super) const DIALOG_GROUP_INVITATION_DECLINE: u8 = 36;

/// [`GROUP_NOTICE_TEXT_MAX`] over one stored notice field, reported when the cut
/// takes something (`client.group-notice-text-bytes`).
///
/// The bytes are `string_to_bytes`'s and stay its: the first U+0000 ends the text,
/// 254 bytes of it fit, a cap landing inside a character floors onto the boundary
/// at or below it, and the terminator is the 255th. A 254-byte field and a
/// 255-byte one therefore answer the same 255 bytes on the wire, which is the
/// pin's and not a reason to skip the readout.
///
/// What reports is the *length* bound and nothing else. A text the stored row's own
/// NUL ended is the pin's rule — `Utils.StringToBytes` stops there, and
/// `fixtures/alert-bytes/str2bytes.txt` and `fixtures/dialog-bytes/dialog-bytes.txt`
/// settle it — and not a bound of Ferroan's, so it does not report; neither does a
/// text at or under the bound, which is not cut.
fn notice_text(text: &str) -> Vec<u8> {
    let bytes = string_to_bytes(text, GROUP_NOTICE_TEXT_MAX);
    if notice_text_cut(text, &bytes) {
        ferroan_diag::hit(&ferroan_diag::Hit {
            id: ferroan_diag::CLIENT_GROUP_NOTICE_TEXT_BYTES,
            kind: Kind::Hard,
            configured: GROUP_NOTICE_TEXT_MAX as u64,
            observed: text.split('\0').next().unwrap_or_default().len() as u64,
            action: ferroan_diag::Action::Truncate,
            route: "groups",
            agent_id: None,
        });
    }
    bytes
}

/// True when the length bound took something from `text`: the stored text up to its
/// first U+0000 is longer than the text bytes `bytes` wrote for it. One terminator
/// is what `string_to_bytes` appends and it appends none to an empty text, so
/// `len - 1` is the text it wrote, and the difference is what the bound took.
///
/// Split from [`notice_text`] so the decision can be read against the pin's own
/// recording without touching the process-global counter:
/// `notice_text_answers_the_bytes_the_pin_recorded_for_every_str2bytes_case` runs
/// all 19 cases of `fixtures/alert-bytes/str2bytes.txt` through it and requires the
/// recorded bytes and this answer to agree case by case, which leaves
/// [`notice_text`] the two lines of wiring between them.
fn notice_text_cut(text: &str, bytes: &[u8]) -> bool {
    let stored = text.split('\0').next().unwrap_or_default();
    stored.len() > bytes.len().saturating_sub(1)
}

impl State {
    /// One group request (Q758), and since Q759's first FIX one job on the
    /// circuit's single queue rather than a task of its own: the worker
    /// `spawn_group_requests` runs takes it without ever touching this
    /// circuit's loop, the count of requests admitted and not finished is held
    /// against [`MAX_GROUP_REQUESTS`], and the finished answer comes back on the
    /// bounded channel the serve loop reads.
    /// C# registers all five async (`LLClientView.cs` 8534 and 8680-8683) and
    /// runs them on the client's `m_asyncPacketProcess` job queue, so the loop
    /// keeps answering pings, resends, ACKs and `AgentUpdate`s while the group
    /// service is asked. The same-agent check the four packets with an
    /// `AgentData` block need already ran: `valid_packet_ids` is generated from
    /// the template for every message whose block carries both ids, as it is for
    /// these, and a 237 carries no ids at all and the pin checks none
    /// (`LLClientView.cs` 8967-8981 reads the module and the presence, not the
    /// packet's agent).
    ///
    /// `answer` turns the region's reply into the packets the serve loop queues;
    /// a [`SceneReply::Missing`] — the shipped configuration's unregistered
    /// groups module — maps to no answer at all and sends nothing. It is [`Fn`]
    /// and not [`FnOnce`] because a create that took answers in three parts
    /// (Q759 FIX 2) and the worker calls it once per part. Every caller here
    /// writes a closure over copied captures, so the stronger bound costs none
    /// of them a change.
    fn request_group(
        &mut self,
        expect: &CircuitExpect,
        call: SceneCall,
        answer: impl Fn(SceneResult) -> Option<GroupRequest> + Send + 'static,
    ) -> Result<(), CircuitError> {
        // A circuit with no login scene has nothing to ask. The worker holds its
        // own copy of the scene, so this is the only place the absence is read.
        if self.login_scene.is_none() {
            return Ok(());
        }
        let Some(group) = self.group_requests.clone() else {
            return Ok(());
        };
        let waiting = group.inflight.fetch_add(1, Ordering::AcqRel);
        if waiting >= MAX_GROUP_REQUESTS {
            group.inflight.fetch_sub(1, Ordering::AcqRel);
            ferroan_diag::drop_bound(
                ferroan_diag::CLIENT_GROUP_REQUESTS,
                Kind::Hard,
                MAX_GROUP_REQUESTS as u64,
                waiting as u64 + 1,
                "groups",
            );
            return Ok(());
        }
        // Q759's first FIX: onto the circuit's one queue rather than into a task
        // of its own. The pin registers these seven async (`LLClientView.cs`
        // 555 and 8686-8688) and its single worker runs one action to completion
        // (`JobEngine.cs` 246) before it takes the next, so a viewer's later
        // edit cannot finish under an earlier one and overwrite it. The bound and
        // its readout are unchanged, and now count what the queue has admitted
        // and not finished — the depth of the queue as well as the number of
        // requests in flight, which is the one figure the pin's 5000-job
        // `BlockingCollection` bounds (`JobEngine.cs` 66, 182-215).
        let job = GroupJob {
            agent: expect.agent_id,
            call,
            answer: Box::new(answer),
        };
        match group.jobs.try_send(job) {
            Ok(()) => {}
            // Unreachable while the count above holds: one worker takes one job
            // at a time and at most `MAX_GROUP_REQUESTS` are admitted, so the
            // queue — sized to the same figure — always has room. Reported
            // rather than dropped silently, and the count lowered, in case the
            // two bounds ever come apart.
            Err(mpsc::error::TrySendError::Full(_)) => {
                group.inflight.fetch_sub(1, Ordering::AcqRel);
                ferroan_diag::drop_bound(
                    ferroan_diag::CLIENT_GROUP_REQUESTS,
                    Kind::Hard,
                    MAX_GROUP_REQUESTS as u64,
                    MAX_GROUP_REQUESTS as u64 + 1,
                    "groups",
                );
            }
            // The worker's queue is gone, which is the serve loop having gone:
            // the circuit ended, so nothing is asked and nothing is reported.
            Err(mpsc::error::TrySendError::Closed(_)) => {
                group.inflight.fetch_sub(1, Ordering::AcqRel);
            }
        }
        Ok(())
    }

    /// `HandleActivateGroup` (`LLClientView.cs` 11806-11813): the module-null
    /// return is the region's, which answers [`SceneReply::Missing`] when no
    /// connector is registered, and the packet's own `GroupID` is all the
    /// handler reads. The bridge runs off this loop, as the registration at
    /// 8680 does.
    pub(super) fn request_group_activate(
        &mut self,
        expect: &CircuitExpect,
        request: &ActivateGroup,
    ) -> Result<(), CircuitError> {
        self.request_group(
            expect,
            SceneCall::ActivateGroup(request.agent_data.group_id),
            |result| match result {
                Ok(SceneReply::GroupUpdate(update)) => Some(GroupRequest::Activate(update)),
                _ => None,
            },
        )
    }

    /// `HandleUUIDGroupNameRequest` (`LLClientView.cs` 8967-8981): one event
    /// per `UUIDNameBlock` entry, and no bound on the count at the pin. Past
    /// [`MAX_GROUP_NAMES`] the whole request is refused with a readout and no
    /// 238 goes out, rather than a prefix being answered: a viewer that asks for
    /// more than the bound gets nothing it can mistake for a complete answer.
    pub(super) fn request_group_names(
        &mut self,
        expect: &CircuitExpect,
        request: &UUIDGroupNameRequest,
    ) -> Result<(), CircuitError> {
        let ids: Vec<Uuid> = request
            .uuid_name_block
            .iter()
            .map(|block| block.id)
            .collect();
        if ids.len() > MAX_GROUP_NAMES {
            ferroan_diag::refuse(
                ferroan_diag::CLIENT_GROUP_NAMES,
                Kind::Hard,
                MAX_GROUP_NAMES as u64,
                ids.len() as u64,
                "groups",
            );
            return Ok(());
        }
        if ids.is_empty() {
            // The pin's `foreach` fires nothing for no blocks, and an event
            // with no block would post nothing either.
            return Ok(());
        }
        self.request_group(expect, SceneCall::GroupNames(ids), |result| match result {
            Ok(SceneReply::GroupNames(names)) => Some(GroupRequest::Names(names)),
            _ => None,
        })
    }

    /// `HandleGroupMembersRequest` (`LLClientView.cs` 11941-11985): the two ids
    /// the blocks echo ride the answer, and the member list comes from the module
    /// with the handler's own null-module return behind it — the region answers
    /// [`SceneReply::Missing`] when no connector is registered, which posts
    /// nothing, as 11943-11944 does. The handler tests no permission: no
    /// membership, no power, no god gate, and no test that the group exists.
    /// Registered async at 8683, so the bridge runs off this loop and the blocks
    /// of 25 are cut where the answer lands.
    pub(super) fn request_group_members(
        &mut self,
        expect: &CircuitExpect,
        request: &GroupMembersRequest,
    ) -> Result<(), CircuitError> {
        let group = request.group_data.group_id;
        let request_id = request.group_data.request_id;
        self.request_group(
            expect,
            SceneCall::GroupMembers(group),
            move |result| match result {
                Ok(SceneReply::GroupMembers(members)) => Some(GroupRequest::Members {
                    group,
                    request_id,
                    members,
                }),
                _ => None,
            },
        )
    }

    /// `HandleGroupRoleDataRequest` (`LLClientView.cs` 11987-12022): the two ids
    /// the (372) echoes ride the answer, and the role list comes from the module
    /// with the handler's own null-module return behind it — the region answers
    /// [`SceneReply::Missing`] when no connector is registered, which posts
    /// nothing, as 11989-11990 does. The handler reads nothing from the packet
    /// beyond `GroupData.GroupID`, and the service call under it
    /// (`GroupsService.cs` 466-470) reads nothing of the requester either, so
    /// the answer is the group's whole role list whatever asked. Registered
    /// async at 8684, so the bridge runs off this loop and the one (372) is
    /// built where the answer lands.
    pub(super) fn request_group_role_data(
        &mut self,
        expect: &CircuitExpect,
        request: &GroupRoleDataRequest,
    ) -> Result<(), CircuitError> {
        let group = request.group_data.group_id;
        let request_id = request.group_data.request_id;
        self.request_group(
            expect,
            SceneCall::GroupRoleData(group),
            move |result| match result {
                Ok(SceneReply::GroupRoles(roles)) => Some(GroupRequest::RoleData {
                    group,
                    request_id,
                    roles,
                }),
                _ => None,
            },
        )
    }

    /// `HandleGroupRoleMembersRequest` (12024-12068): the same shape as the
    /// (371)'s and the same two ids riding the answer, because every (374) the
    /// loop sends echoes the request's own `GroupID` and `RequestID` (12046-12047)
    /// and carries the whole count in each (12049). Registered async at 8685.
    pub(super) fn request_group_role_members(
        &mut self,
        expect: &CircuitExpect,
        request: &GroupRoleMembersRequest,
    ) -> Result<(), CircuitError> {
        let group = request.group_data.group_id;
        let request_id = request.group_data.request_id;
        self.request_group(
            expect,
            SceneCall::GroupRoleMembers(group),
            move |result| match result {
                Ok(SceneReply::GroupRoleMembers(pairs)) => Some(GroupRequest::RoleMembers {
                    group,
                    request_id,
                    pairs,
                }),
                _ => None,
            },
        )
    }

    /// `HandleGroupTitlesRequest` (`LLClientView.cs` 11846-11876): the reply
    /// echoes the packet's own `AgentID`, `GroupID` and `RequestID`, and the
    /// title list comes from the module. The two ids ride the answer so the
    /// serve loop needs no per-request state.
    pub(super) fn request_group_titles(
        &mut self,
        expect: &CircuitExpect,
        request: &GroupTitlesRequest,
    ) -> Result<(), CircuitError> {
        let group = request.agent_data.group_id;
        let request_id = request.agent_data.request_id;
        self.request_group(
            expect,
            SceneCall::GroupTitles(group),
            move |result| match result {
                Ok(SceneReply::GroupTitles(titles)) => Some(GroupRequest::Titles {
                    group,
                    request_id,
                    titles,
                }),
                _ => None,
            },
        )
    }

    /// `HandleGroupNoticesListRequest` (`LLClientView.cs` 12135-12167): the
    /// handler reads `Data.GroupID` alone and answers with one (59) however many
    /// rows the module returned, so the group rides the answer and the serve loop
    /// needs no per-request state. The pin counts nothing; this circuit's own
    /// [`MAX_GROUP_REQUESTS`] bound is what a viewer can have in flight, and the
    /// rows one answer may name are bounded on the region's read by
    /// `groups.notice-list-rows`.
    pub(super) fn request_group_notices_list(
        &mut self,
        expect: &CircuitExpect,
        request: &GroupNoticesListRequest,
    ) -> Result<(), CircuitError> {
        let group = request.data.group_id;
        self.request_group(
            expect,
            SceneCall::GroupNoticesList(group),
            move |result| match result {
                Ok(SceneReply::GroupNotices(notices)) => {
                    Some(GroupRequest::Notices { group, notices })
                }
                _ => None,
            },
        )
    }

    /// `HandleGroupNoticeRequest` (12169-12176): the handler reads
    /// `Data.GroupNoticeID`, invokes the module, and the module's method
    /// (1144-1151) sends the `GroupNoticeRequested` instant message itself
    /// through `OutgoingInstantMessage` (1656-1665). Nothing comes back for this
    /// circuit to queue — the handler is `void` and the pin's own answer to the
    /// (60) is the message, not a packet — so the bridge carries the notice id to
    /// the region and the answer is discarded.
    pub(super) fn request_group_notice(
        &mut self,
        expect: &CircuitExpect,
        request: &GroupNoticeRequest,
    ) -> Result<(), CircuitError> {
        self.request_group(
            expect,
            SceneCall::GroupNotice(request.data.group_notice_id),
            |_| None,
        )
    }

    /// `HandlerImprovedInstantMessage`'s dialog-32 arm (`LLClientView.cs`
    /// 9126-9149): the viewer's group notice, which `GroupsModule.OnInstantMessage`'s
    /// `GroupNotice` arm (427-533) answers. Q942's FIX 1 puts it on this queue:
    /// the pin registers `ImprovedInstantMessage` async at 8546 on the client's
    /// one `m_asyncPacketProcess` (555, 786), whose concurrency is 1
    /// (`JobEngine.cs` 71, 75) and which runs one action to completion before it
    /// takes the next (246), and the (58) and (60) above are registered on that
    /// same queue (8691-8692) — so a list request the viewer sends just after a
    /// notice always reads the group with that notice stored, and the worker is
    /// where that order lives here. The post counts against [`MAX_GROUP_REQUESTS`]
    /// like the rest, as the pin's bounded job queue bounds the engine's whole
    /// load and not one handler's.
    ///
    /// The answer is void, as the pin's arm is: the handler returns nothing, the
    /// alerts 436, 442, 482 and 491 raise and the notice messages 526 send go out
    /// through the region's frame and not through this circuit's post, and the
    /// closure maps every result to no [`GroupRequest`] — the part the region's
    /// driver leaves carries the arm's end so the worker holds the job until the
    /// work is done, and then drops it here, as [`Self::request_group_notice`]
    /// drops its own.
    pub(super) fn request_group_notice_send(
        &mut self,
        expect: &CircuitExpect,
        packet: crate::group_notice_send::Packet,
    ) -> Result<(), CircuitError> {
        self.request_group(expect, SceneCall::GroupNoticeSend(packet), |_| None)
    }

    /// `GroupsModule.OnInstantMessage`'s two attachment arms (`GroupsModule.cs`
    /// 535-587 and 589-648 at Pin10), which the viewer reaches with dialog 33 or 34
    /// on the packet above (Q771). The same post, the same worker and the same void
    /// answer as [`Self::request_group_notice_send`]: the pin's arms are `void`, and
    /// what the viewer reads back — the create-update at 586 and 647, or the refusal
    /// alert at 582 — the region's worker posts to the frame's feed and not through
    /// this call.
    pub(super) fn request_group_notice_attachment(
        &mut self,
        expect: &CircuitExpect,
        packet: crate::group_notice_attachment::Packet,
    ) -> Result<(), CircuitError> {
        self.request_group(expect, SceneCall::GroupNoticeAttachment(packet), |_| None)
    }

    /// `HandleGroupProfileRequest` (`LLClientView.cs` 11881-11939): the
    /// ten-second rule is this circuit's own state, read and written here
    /// before the request is queued, as the pin reads and writes it in its
    /// handler (11888-11893). Ferroan's read, test and write sit together on
    /// the serve loop with no await between them, so a second request for the
    /// same group inside the window is always suppressed. The pin reaches the
    /// same end by another road and not by a lock: its client engine holds
    /// concurrency at its default of 1 (`JobEngine.cs` 71, 75-81, 193;
    /// `LLClientView.cs` 555) and runs one action to completion (246), so two
    /// requests for one group cannot interleave there either.
    ///
    /// The rule's own shape is the pin's: a request for the group the last one
    /// asked for, inside ten seconds of its stamp, answers nothing; anything
    /// else stamps first and goes on. A zero group id stamps too, and a reply
    /// that was sent rewinds the stamp by seven seconds from the instant it was
    /// sent, leaving three from the reply rather than ten from the request
    /// (11937-11938). A zero group returns before the rewind, so a group that
    /// does not exist keeps the full window from the request.
    pub(super) fn request_group_profile(
        &mut self,
        expect: &CircuitExpect,
        request: &GroupProfileRequest,
    ) -> Result<(), CircuitError> {
        let group = request.group_data.group_id;
        let now = Instant::now();
        let (last_id, last_at) = self.last_group_profile_request;
        if group == last_id && now.duration_since(last_at) < GROUP_PROFILE_QUIET {
            return Ok(());
        }
        self.last_group_profile_request = (group, now);
        self.request_group(
            expect,
            SceneCall::GroupProfile(group),
            move |result| match result {
                Ok(SceneReply::GroupProfile(profile)) => {
                    Some(GroupRequest::Profile { group, profile })
                }
                _ => None,
            },
        )
    }

    /// The stamp rewind `HandleGroupProfileRequest` runs after a sent reply
    /// (`LLClientView.cs` 11937-11938): `lastGroupProfileRequestTS =
    /// Util.GetTimeStampMS() - 7000`, which leaves three seconds of the ten
    /// from the reply rather than ten from the request.
    ///
    /// Both halves of that line are the rule. The stamp is taken from *now*,
    /// the instant the reply is sent, and not from the request the reply
    /// answers: a groups call runs until the 30 s timeout, and a reply that
    /// arrives seconds after its request would otherwise leave no quiet time at
    /// all, so the repeat the pin still drops would be answered. And the rewind
    /// runs only while `group` is still the id the stamp holds — the pin's
    /// `grpID.Equals(c.lastGroupProfileRequestID)` — so a late reply for a group
    /// a newer request has replaced leaves that request's stamp alone.
    pub(super) fn rewind_group_profile_quiet(&mut self, group: Uuid) {
        if group != self.last_group_profile_request.0 {
            return;
        }
        let now = Instant::now();
        // A stamp younger than the rewind would put the window in the past, and
        // the stamp is taken from now, so the only way to get there is a
        // monotonic clock younger than the rewind, which a running host never
        // is. The refusal keeps the stamp at now, which is the longer window and
        // the safer one.
        self.last_group_profile_request =
            (group, now.checked_sub(GROUP_PROFILE_REWIND).unwrap_or(now));
    }

    /// `HandleCreateGroupRequest` (`LLClientView.cs` 12070-12086): the eight
    /// `GroupData` fields, with the requester's agent id the circuit's own —
    /// `valid_packet_ids` has already required the packet's `AgentData` to
    /// agree with it — and the two text fields read the way the handler reads
    /// them, `Utils.BytesToString` (`UtilsConversions.cs` 1894-1902 at
    /// libopenmetaverse `a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b`), not
    /// `field_str`'s cut at the first NUL. The module's two checks and its
    /// service call are the region's bridge. Registered async at 8686, so the
    /// bridge runs off this loop.
    ///
    /// Neither text field needs a bound of this circuit's: a `Variable 1` field
    /// carries at most 255 bytes and a `Variable 2` at most 65535, and both are
    /// smaller than the packet that carries them, which `udp.datagram` has
    /// already refused past `MAX_DATAGRAM`. The pin allocates the same lengths
    /// from the same packet.
    pub(super) fn request_group_create(
        &mut self,
        expect: &CircuitExpect,
        request: &CreateGroupRequest,
    ) -> Result<(), CircuitError> {
        let data = &request.group_data;
        self.request_group(
            expect,
            SceneCall::CreateGroup {
                name: bytes_to_string(&data.name),
                settings: SceneGroupSettings {
                    charter: bytes_to_string(&data.charter),
                    show_in_list: data.show_in_list,
                    insignia_id: data.insignia_id,
                    membership_fee: data.membership_fee,
                    open_enrollment: data.open_enrollment,
                    allow_publish: data.allow_publish,
                    mature_publish: data.mature_publish,
                },
            },
            |result| match result {
                Ok(SceneReply::CreateGroup(reply)) => Some(GroupRequest::Create(reply)),
                // The second and third of a create's three points, each its own
                // answer from the region's driver and queued the moment it
                // arrives (Q759 FIX 2). A refusal answers the first and only
                // that, as `GroupsModule.CreateGroup` (974, 987, 999 and 1016)
                // sends the reply and stops.
                Ok(SceneReply::CreateGroupAgentData(agent_data, title)) => {
                    Some(GroupRequest::CreateAgentData(agent_data, title))
                }
                Ok(SceneReply::CreateGroupMemberships(memberships)) => {
                    Some(GroupRequest::CreateMemberships(memberships))
                }
                _ => None,
            },
        )
    }

    /// `HandleUpdateGroupInfo` (12088-12103): the same eight fields with the
    /// `GroupID` in place of the `Name`, registered async at 8687.
    pub(super) fn request_group_update(
        &mut self,
        expect: &CircuitExpect,
        request: &UpdateGroupInfo,
    ) -> Result<(), CircuitError> {
        let data = &request.group_data;
        self.request_group(
            expect,
            SceneCall::UpdateGroupInfo {
                group: data.group_id,
                settings: SceneGroupSettings {
                    charter: bytes_to_string(&data.charter),
                    show_in_list: data.show_in_list,
                    insignia_id: data.insignia_id,
                    membership_fee: data.membership_fee,
                    open_enrollment: data.open_enrollment,
                    allow_publish: data.allow_publish,
                    mature_publish: data.mature_publish,
                },
            },
            |result| match result {
                Ok(SceneReply::UpdateGroup(alert)) => Some(GroupRequest::Update(alert)),
                _ => None,
            },
        )
    }

    /// `HandleSetGroupAcceptNotices` (12105-12115): the group and the two flags
    /// the packet's `Data` and `NewData` blocks carry, which
    /// `GroupsModule.SetGroupAcceptNotices` (960-966) stores through
    /// `UpdateMembership` and answers with no packet. The bridge exists for the
    /// async registration at 8688 and for the in-flight bound, not for an
    /// answer, so no reply produces a `GroupRequest` and the serve loop queues
    /// nothing for it. Registered async, like the other two.
    pub(super) fn request_group_accept_notices(
        &mut self,
        expect: &CircuitExpect,
        request: &SetGroupAcceptNotices,
    ) -> Result<(), CircuitError> {
        self.request_group(
            expect,
            SceneCall::SetGroupAcceptNotices {
                group: request.data.group_id,
                accept_notices: request.data.accept_notices,
                list_in_profile: request.new_data.list_in_profile,
            },
            |_| None,
        )
    }

    /// `HandleInviteGroupRequest` (`LLClientView.cs` 12247-12260) for one (349):
    /// the group and one `(invitee, role)` pair per `InviteData` block, in the
    /// packet's own order. The pin's `foreach` runs
    /// `GroupsModule.InviteGroupRequest` (1403-1406) once per block and bounds
    /// nothing, so past [`MAX_GROUP_INVITES`] the whole request is refused with a
    /// readout and no invite is stored, rather than a prefix being honoured: a
    /// viewer that invites more than the bound gets nothing it can mistake for a
    /// complete answer, as with the (237) above. An empty block list posts
    /// nothing, because the pin's `foreach` fires nothing for it.
    ///
    /// The answer is no packet. The handler is a `void` delegate over the `bool`
    /// `InviteGroup` returns (1408, 1455) and discards it, and the one message
    /// `InviteGroup` can build (1428-1451) leaves on the instant-message door, so
    /// the region answers [`SceneReply::Applied`] and this closure produces
    /// nothing for the serve loop.
    pub(super) fn request_group_invite(
        &mut self,
        expect: &CircuitExpect,
        request: &InviteGroupRequest,
    ) -> Result<(), CircuitError> {
        let invitees: Vec<SceneGroupInvitee> = request
            .invite_data
            .iter()
            .map(|block| SceneGroupInvitee {
                agent: block.invitee_id,
                role: block.role_id,
            })
            .collect();
        if invitees.len() > MAX_GROUP_INVITES {
            ferroan_diag::refuse(
                ferroan_diag::CLIENT_GROUP_INVITES,
                Kind::Hard,
                MAX_GROUP_INVITES as u64,
                invitees.len() as u64,
                "groups",
            );
            return Ok(());
        }
        if invitees.is_empty() {
            // The pin's `foreach` fires nothing for no blocks, and a post with no
            // invitee would store no invite either.
            return Ok(());
        }
        self.request_group(
            expect,
            SceneCall::InviteGroup {
                group: request.group_data.group_id,
                invitees,
            },
            |_| None,
        )
    }

    /// One of the two group invitation dialogs on a (254) (Q760):
    /// `GroupsModule.OnInstantMessage` (342) for one invite the stored row
    /// still names. The invite id is `MessageBlock.ID` (9142), which the pin
    /// reads as `im.imSessionID` at 361. The invitee is **not** carried, because
    /// 375 compares `im.fromAgentID` — the packet's own `AgentData.AgentID`
    /// (9136), which `valid_packet_ids` already matched against this circuit —
    /// with the invitee the stored row names, so the region reads it off the row
    /// and a sender cannot answer another agent's invite by writing an id in the
    /// block.
    ///
    /// A decline answers [`SceneReply::Applied`] and sends nothing, as 415-421
    /// does. An accept answers [`SceneReply::InviteResult`], whose two fields are
    /// the pin's `if`/`else` at 378-411 and of which exactly one is set.
    pub(super) fn request_group_invite_response(
        &mut self,
        expect: &CircuitExpect,
        dialog: u8,
        invite: Uuid,
    ) -> Result<(), CircuitError> {
        self.request_group(
            expect,
            SceneCall::GroupInviteResponse { dialog, invite },
            |result| match result {
                Ok(SceneReply::InviteResult { update, alert }) => {
                    Some(GroupRequest::Invite { update, alert })
                }
                _ => None,
            },
        )
    }

    /// The membership half of `LLClientView.SendAgentGroupDataUpdate`
    /// (4216-4247), in the order the pin takes its two branches.
    ///
    /// The pin asks the scene for `IEventQueue` (4221) and, while that is not
    /// null, hands the rows to `GroupMembershipData` (4224) and sends no packet:
    /// the viewer's own caps queue delivers the
    /// [`agent_group_data_update_event`] on its next poll. The 389 is the `else`
    /// (4228-4246) — the path a region with no event-queue module takes — and
    /// the template marks it `UDPDeprecated`. Its `GroupData` block carries no
    /// `ListInProfile`, so a viewer that only ever sees the packet never learns
    /// which of its groups list in its profile.
    ///
    /// The region's caps registry stands in for the module. A circuit the region
    /// has not given one takes the 389, as the pin's null `IEventQueue` does. A
    /// circuit that has one asks `CapsRegistry::enqueue_for` for the viewing
    /// agent, which answers `EventQueueError::Closed` for a viewer whose seed was
    /// never fetched or whose queue has closed, and that viewer takes the 389
    /// too. The pin sends nothing there: its `Enqueue` finds no queue, logs a
    /// warning and returns (`EventQueueGetModule.cs` 236-248), and its caller
    /// discards the answer (348). `docs/found/Q758.md` records the difference. A
    /// queue that refuses the event for size or depth has already reported it
    /// through its own limit ids and the rows are dropped, where the pin's
    /// unbounded queue never has to choose.
    ///
    /// The 387 goes out first, from [`Self::send_agent_data_update`], and the
    /// frame post between the two happens in the select arm that receives the
    /// answer.
    pub(super) fn send_group_memberships(
        &mut self,
        expect: &CircuitExpect,
        memberships: Vec<SceneGroupMembership>,
    ) -> Result<(), CircuitError> {
        if let Some(caps) = self.caps.as_ref() {
            let event = agent_group_data_update_event(expect.agent_id, &memberships);
            match caps.enqueue_for(expect.agent_id, event) {
                // The event is the viewer's, and the 389 does not go beside it.
                Ok(()) => return Ok(()),
                // Refused for size or depth, which the queue reported through
                // its own limit ids on the way out.
                Err(EventQueueError::Full) | Err(EventQueueError::EventLimit) => return Ok(()),
                // The viewer's queue is not open, so the 389 is the path this
                // circuit still has.
                Err(EventQueueError::Closed) => {}
            }
        }
        let mut reply = AgentGroupDataUpdate::default();
        reply.agent_data.agent_id = expect.agent_id;
        for row in memberships {
            reply.group_data.push(agent_group_data_update::GroupData {
                group_id: row.group_id,
                group_powers: row.group_powers,
                accept_notices: row.accept_notices,
                group_insignia_id: row.group_insignia_id,
                contribution: row.contribution,
                // `Util.StringToBytes256` at 4239.
                group_name: string_to_bytes(&row.group_name, 255),
            });
        }
        // One 389 however many groups the viewer holds, and a list-shaped one:
        // past the splitter's budget the reply is refused whole and the circuit
        // goes on, as [`Self::send_group_notices`] says.
        if let Err(error) = self.enqueue_task(&reply)
            && !matches!(error, CircuitError::TooLarge | CircuitError::Split(_))
        {
            return Err(error);
        }
        Ok(())
    }

    /// `LLClientView.SendGroupNameReply` (3595-3610): one 238 per group, each
    /// carrying the one `UUIDNameBlock` the pin builds and its name through
    /// `Util.StringToBytes256`. Packet 238 has no `AgentData`, so the circuit's
    /// own ids are not read.
    pub(super) fn send_group_names(
        &mut self,
        names: Vec<(Uuid, String)>,
    ) -> Result<(), CircuitError> {
        for (id, name) in names {
            let mut reply = UUIDGroupNameReply::default();
            reply
                .uuid_name_block
                .push(uuid_group_name_reply::UUIDNameBlock {
                    id,
                    group_name: string_to_bytes(&name, 255),
                });
            // No `Split(_)` here, where the three list-shaped senders around it
            // carry it: this loop puts one 238 on the wire per name, and a 238
            // holding the one `UUIDNameBlock` and a 255-byte name is a single
            // datagram at any bound, so no splitter refusal is reachable and a
            // branch for it would be one no test can drive.
            if let Err(error) = self.enqueue_task(&reply)
                && !matches!(error, CircuitError::TooLarge)
            {
                return Err(error);
            }
        }
        Ok(())
    }

    /// `LLClientView.HandleGroupMembersRequest` (11941-11985): one 367 per block
    /// of at most [`GROUP_MEMBERS_BLOCK`] members, each carrying the circuit's own
    /// `AgentID` (11964), the request's own `GroupID` and `RequestID`
    /// (11965-11966), and — at 11967 — the **whole** list's length in
    /// `GroupData.MemberCount` and not the block's. That one number is what a
    /// viewer reads as how many members the group has, so the last block carries
    /// the total beside its remainder and a viewer that counts blocks learns the
    /// same total from both.
    ///
    /// A group with no members answers **no packet at all**, because
    /// `while (indx < memberCount)` (11952) never runs; a group with members
    /// always answers at least one. The two are told apart by the list's length
    /// and not by a flag, which is why [`SceneReply::GroupMembers`] answers an
    /// empty list with an empty list and not with
    /// [`SceneReply::Missing`].
    ///
    /// Both strings go through `Util.StringToBytes256` (11977 and 11979), and the
    /// title's null test at 11979 answers the empty array, which
    /// [`string_to_bytes`] already answers for the empty string, so the row
    /// carries a `String` and not an `Option` ([`SceneGroupMember`]).
    ///
    /// The block count is finite without a bound of this file's: the member list
    /// comes from the groups service, whose reads the store bounds at
    /// `groups.store-rows` (100,000 rows per read), so at most 4,000 blocks one
    /// request can build and the readout for passing that bound is the store's.
    /// Q824's row records why no count of the service's sits on the member lists.
    ///
    /// What the blocks meet on the way out is the task outbox, bounded at 1,024
    /// queued datagrams, and `enqueue_task` answers that bound with success — so
    /// a list crossing it used to lose its tail in silence while every block that
    /// did queue advertised the whole count, on an idle circuit as much as a
    /// stalled one, because a block of 25 short rows is one datagram and
    /// [`super::State::admits_whole`] lets a single datagram past the window
    /// check by design (Q762). The list therefore joins
    /// [`super::State::held_members`] with its rows unencoded and
    /// [`super::State::take_member_blocks`] cuts it one block at a time as the
    /// outbox has room, the tail waiting and resuming instead of vanishing
    /// (`udp.group-member-hold`). The bound that sum carries is the store's own
    /// 100,000 rows across every list a circuit holds at once, and not a count on
    /// one list.
    pub(super) fn send_group_members(
        &mut self,
        expect: &CircuitExpect,
        group: Uuid,
        request_id: Uuid,
        members: Vec<SceneGroupMember>,
    ) -> Result<(), CircuitError> {
        // 11952's `while (indx < memberCount)` never runs on an empty list, so
        // an empty one joins no hold and sends no packet at all — the shape the
        // paragraph above records, and the reason `SceneReply::GroupMembers`
        // answers an empty list with an empty list.
        if members.is_empty() {
            return Ok(());
        }
        // The hold's bound is the sum across the lists a circuit holds at once
        // and not one list, so a lone list is admitted whatever its length:
        // `groups.store-rows` bounds one read at 100,000 rows and a count of
        // this circuit's on a single list would refuse a list the pin answers.
        // What the sum catches is the second and later list arriving while the
        // first still waits, which `client.group-requests` cannot — that id
        // counts bridges in flight and `request_group` releases the slot when
        // the bridge answers, above at 151, before the blocks its answer became
        // have left.
        let held: usize = self.held_members.iter().map(|hold| hold.rows.len()).sum();
        if !self.held_members.is_empty()
            && held.saturating_add(members.len()) > MAX_MEMBER_HELD_ROWS
        {
            ferroan_diag::refuse(
                UDP_GROUP_MEMBER_HOLD,
                Kind::Soft,
                MAX_MEMBER_HELD_ROWS as u64,
                held.saturating_add(members.len()) as u64,
                "udp",
            );
            return Ok(());
        }
        self.held_members.push_back(HeldMembers {
            agent_id: expect.agent_id,
            group,
            request_id,
            // The pin's `memberCount` is a C# `int` (11950) and the block's field
            // is an S32, so a list longer than `i32::MAX` cannot be counted
            // truthfully. The store's bound makes that unreachable; the
            // saturating conversion keeps an unreachable from becoming a panic on
            // a path that reads a list from outside, and a count past the ceiling
            // is the smaller of the two lies rather than a wrapped negative one.
            total: i32::try_from(members.len()).unwrap_or(i32::MAX),
            rows: HeldRows::Members(members.into()),
            reported: false,
        });
        // Admit what the outbox has room for on this call, so a list that fits
        // leaves exactly as it did before the hold and the fifteen recorded
        // cases below are unaffected by the change.
        self.take_member_blocks();
        Ok(())
    }

    /// `LLClientView.HandleGroupRoleDataRequest` (11987-12022): one (372) per
    /// request however many roles the group carries, its `AgentData` the
    /// requester, its `GroupData` the group the request named, the `RequestID` it
    /// echoes and `RoleCount` the whole list's length (12003), and one `RoleData`
    /// block per role in the order the region returned them — the pin's `foreach`
    /// at 12007 sorts nothing, skips nothing and cuts nothing, and a group with no
    /// roles still answers, with `RoleCount` zero and no block, which is what
    /// 12004's `new RoleDataBlock[titles.Count]` builds for a zero.
    ///
    /// `Name` and `Title` go through `Util.StringToBytes256` (12012-12013) and
    /// `Description` through the wider `Util.StringToBytes1024` (12014), the two
    /// widths the pin's own calls name. The 1024 is the pin's argument and not a
    /// width the wire carries: a `Variable 1` field's length is one byte, so the
    /// generated `encode` writes all three through `Writer::var1`, which cuts at
    /// 255 whatever the input held. The two widths therefore reach the same bytes
    /// for every description a recording can hold — the fixture's longest is the
    /// 254 bytes where the pin's own length byte is still honest — and a row
    /// past that could not be compared at all, the pin writing its whole payload
    /// under a wrapped length. [TB481](../../../docs/tranquillity-bugs/tb481-a-role-description-longer-than-its-one-length-byte.md)
    /// records it, and it is why no test here distinguishes the 1024 from a 255:
    /// the constant is for the call it mirrors, and the divergence it would hide
    /// belongs to the protocol crate's writer and not to this row. `Title`'s null
    /// test at 12013 and the
    /// empty text reach the same bytes, which is why [`SceneGroupRole`] carries a
    /// `String` and not an `Option`. `Members` is the pin's `(uint)d.Members`
    /// (12016), a reinterpretation of a C# `int` and not a saturation, so the
    /// cast here is the same one and not a clamp.
    ///
    /// One packet and not a held list, unlike the (374) below: the pin makes one
    /// and `OutPacket` splits it, so a role list past this circuit's reliable
    /// window is refused whole by the splitter and reported under
    /// `udp.split-datagrams` before the circuit drops it. That is the refusal
    /// [`Self::send_group_titles`] and [`Self::send_group_notices`] swallow and
    /// this swallows the same way, for the reason they give — letting it reach
    /// the serve loop would end service over one group's role list. A group's
    /// role count is a handful on any grid this serves, so the refusal is not a
    /// path a viewer reaches; holding a list the pin sends as one packet would
    /// change the wire form, which is the other reason it is not here.
    pub(super) fn send_group_role_data(
        &mut self,
        expect: &CircuitExpect,
        group: Uuid,
        request_id: Uuid,
        roles: Vec<SceneGroupRole>,
    ) -> Result<(), CircuitError> {
        let mut reply = GroupRoleDataReply::default();
        reply.agent_data.agent_id = expect.agent_id;
        reply.group_data.group_id = group;
        reply.group_data.request_id = request_id;
        // `RoleCount = titles.Count` (12003): a C# `int` and the block's field an
        // S32, so a list longer than `i32::MAX` cannot be counted truthfully. The
        // store's bound makes that unreachable and the saturating conversion keeps
        // an unreachable from becoming a panic on a path that reads a list from
        // outside, as the (367)'s total does.
        reply.group_data.role_count = i32::try_from(roles.len()).unwrap_or(i32::MAX);
        for role in roles {
            reply.role_data.push(group_role_data_reply::RoleData {
                role_id: role.role_id,
                name: string_to_bytes(&role.name, 255),
                title: string_to_bytes(&role.title, 255),
                description: string_to_bytes(&role.description, 1024),
                powers: role.powers,
                // `Members = (uint)d.Members` (12016).
                members: role.members as u32,
            });
        }
        if let Err(error) = self.enqueue_task(&reply)
            && !matches!(error, CircuitError::TooLarge | CircuitError::Split(_))
        {
            return Err(error);
        }
        Ok(())
    }

    /// `LLClientView.HandleGroupRoleMembersRequest` (12024-12068): one (374) per
    /// 32 (role, member) pairs — the pin's `if (pairs > 32) pairs = 32;` at
    /// 12039-12040 — each carrying the request's own `AgentID`, `GroupID` and
    /// `RequestID` and `TotalPairs` the **whole** list's length, read once at
    /// 12034 before the loop (12049). An empty list sends no packet at all,
    /// because the pin's `while (mappings.Count > 0)` (12036) never runs: the
    /// shape [`Self::send_group_members`] gives the (366), and the reason
    /// [`SceneReply::GroupRoleMembers`] answers an empty list with an empty list
    /// rather than with [`SceneReply::Missing`].
    ///
    /// The pairs join the (367)'s member rows in [`super::State::held_members`]
    /// rather than going to `enqueue_task` one packet at a time, and for the same
    /// reason Q762 gave them: `enqueue_task` answers the 1,024-datagram outbox
    /// bound with success, so a list crossing it loses its tail in silence while
    /// every packet that did queue advertises the whole count. What binds here is
    /// the count and not the width — a full block leaves as the 1,087-byte
    /// datagram the recording measures, under the packing's 1,200-byte budget,
    /// so `udp.unacked`'s window is not what stops a 3,125-packet list and a
    /// single-datagram message bypasses the window check by design —
    /// and the tail waits and resumes under `udp.group-role-member-hold` instead
    /// of vanishing.
    pub(super) fn send_group_role_members(
        &mut self,
        expect: &CircuitExpect,
        group: Uuid,
        request_id: Uuid,
        pairs: Vec<SceneGroupRoleMember>,
    ) -> Result<(), CircuitError> {
        // 12036's `while (mappings.Count > 0)` never runs on an empty list, so an
        // empty one joins no hold and sends no packet at all.
        if pairs.is_empty() {
            return Ok(());
        }
        // The bound is the sum across the lists a circuit holds at once and not
        // one list, for the reason [`Self::send_group_members`] gives: a lone list
        // is admitted whatever its length, because `groups.store-rows` bounds one
        // read at 100,000 rows and a count of this circuit's on a single list
        // would refuse a list the pin answers.
        let held: usize = self.held_members.iter().map(|hold| hold.rows.len()).sum();
        if !self.held_members.is_empty() && held.saturating_add(pairs.len()) > MAX_MEMBER_HELD_ROWS
        {
            ferroan_diag::refuse(
                UDP_GROUP_ROLE_MEMBER_HOLD,
                Kind::Soft,
                MAX_MEMBER_HELD_ROWS as u64,
                held.saturating_add(pairs.len()) as u64,
                "udp",
            );
            return Ok(());
        }
        self.held_members.push_back(HeldMembers {
            agent_id: expect.agent_id,
            group,
            request_id,
            // `TotalPairs = (uint)mappingsCount` (12049), from the same C# `int`
            // the (367)'s `MemberCount` is and bounded by the same figure.
            total: i32::try_from(pairs.len()).unwrap_or(i32::MAX),
            rows: HeldRows::RoleMembers(pairs.into()),
            reported: false,
        });
        // Admit what the outbox has room for on this call, so a list that fits
        // leaves exactly as it did before the hold existed.
        self.take_member_blocks();
        Ok(())
    }

    /// `LLClientView.HandleGroupTitlesRequest` (11846-11876): one 376 carrying
    /// every title, the packet's own `AgentID` and `GroupID` and the
    /// `RequestID` it echoes, and each title through `Util.StringToBytes256`.
    /// A non-member's empty list still answers a packet, with no `GroupData`
    /// block, as the pin's does.
    pub(super) fn send_group_titles(
        &mut self,
        expect: &CircuitExpect,
        group: Uuid,
        request_id: Uuid,
        titles: Vec<SceneGroupTitle>,
    ) -> Result<(), CircuitError> {
        let mut reply = GroupTitlesReply::default();
        reply.agent_data.agent_id = expect.agent_id;
        reply.agent_data.group_id = group;
        reply.agent_data.request_id = request_id;
        for title in titles {
            reply.group_data.push(group_titles_reply::GroupData {
                title: string_to_bytes(&title.title, 255),
                role_id: title.role_id,
                selected: title.selected,
            });
        }
        // One 376 however many titles the group carries, and list-shaped in the
        // same way as the 389 above and the (59) below.
        if let Err(error) = self.enqueue_task(&reply)
            && !matches!(error, CircuitError::TooLarge | CircuitError::Split(_))
        {
            return Err(error);
        }
        Ok(())
    }

    /// `LLClientView.HandleGroupNoticesListRequest` (12135-12167): one (59) per
    /// request, its `AgentData` the requester and the group the request asked
    /// for, and one `Data` block per row in the order the region returned them —
    /// the pin's `foreach` at 12153 sorts nothing and skips nothing, and a group
    /// with no notices still answers, with no block. `FromName` and `Subject` go
    /// through the same 255-byte rule as the titles', which is
    /// `Util.StringToBytes256` at 12159-12160.
    ///
    /// The reply is list-shaped and its rows are not bounded by this circuit:
    /// `groups.notice-list-rows` admits 4,096 of them on the region's read, and a
    /// `Data` block carrying two 255-byte strings is 534 bytes — 16 for the notice
    /// id, 4 for the timestamp, 256 each for `FromName` and `Subject` with their
    /// length byte, and one each for the flag and the type. Two blocks therefore
    /// share one datagram at the 1,200-byte budget, whose 41 fixed bytes leave
    /// 1,159 for the blocks, so the reliable window's 256 un-acked entries carry
    /// 512 rows and an admitted list can want 2,048 datagrams against a budget of
    /// 256. The splitter refuses a reply past that budget whole and reports it
    /// under `udp.split-datagrams` before the circuit drops it, and the refusal is
    /// swallowed here exactly as [`Self::send_group_memberships`] and
    /// [`Self::send_group_titles`] swallow theirs, and as `circuit.rs` swallows
    /// the same refusal in `take_avatar_packets` (3532), `release_wearables`
    /// (4019), `answer_cached_texture` (4648) and `send_agent_data_update` (4757):
    /// the refused message costs itself, and the viewer keeps the circuit and its
    /// next request. Letting it reach the serve loop would end service over one
    /// group's notice list.
    pub(super) fn send_group_notices(
        &mut self,
        expect: &CircuitExpect,
        group: Uuid,
        notices: Vec<SceneGroupNotice>,
    ) -> Result<(), CircuitError> {
        let mut reply = GroupNoticesListReply::default();
        reply.agent_data.agent_id = expect.agent_id;
        reply.agent_data.group_id = group;
        for notice in notices {
            reply.data.push(group_notices_list_reply::Data {
                notice_id: notice.notice_id,
                timestamp: notice.timestamp,
                from_name: notice_text(&notice.from_name),
                subject: notice_text(&notice.subject),
                has_attachment: notice.has_attachment,
                asset_type: notice.asset_type,
            });
        }
        if let Err(error) = self.enqueue_task(&reply)
            && !matches!(error, CircuitError::TooLarge | CircuitError::Split(_))
        {
            return Err(error);
        }
        Ok(())
    }

    /// `LLClientView.HandleGroupProfileRequest`'s send (11901-11938): the 352,
    /// each string cut to the pin's own length — `Name` and `MemberTitle`
    /// through `StringToBytes256`, `Charter` through `StringToBytes1024`. The
    /// god's open-enrolment override (11923-11933) is the region's, which holds
    /// the staff gate, and so is the "don't send broken data" return at
    /// 11903-11904: a group with no row answers [`SceneReply::Missing`], which
    /// posts nothing and is never rewound, so the request keeps the full ten
    /// seconds its own stamp wrote.
    ///
    /// The answer says whether the 352 was queued. The pin rewinds only after
    /// `OutPacket` (11935-11938), so a profile too large to queue has not gone
    /// out and must not shorten the window; the caller reads this rather than
    /// rewinding on every answer.
    pub(super) fn send_group_profile(
        &mut self,
        expect: &CircuitExpect,
        profile: SceneGroupProfile,
    ) -> Result<bool, CircuitError> {
        let mut reply = GroupProfileReply::default();
        reply.agent_data.agent_id = expect.agent_id;
        reply.group_data = group_profile_reply::GroupData {
            group_id: profile.group_id,
            name: string_to_bytes(&profile.name, 255),
            charter: string_to_bytes(&profile.charter, 1024),
            show_in_list: profile.show_in_list,
            member_title: string_to_bytes(&profile.member_title, 255),
            powers_mask: profile.powers_mask,
            insignia_id: profile.insignia_id,
            founder_id: profile.founder_id,
            membership_fee: profile.membership_fee,
            open_enrollment: profile.open_enrollment,
            money: profile.money,
            group_membership_count: profile.membership_count,
            group_roles_count: profile.roles_count,
            allow_publish: profile.allow_publish,
            mature_publish: profile.mature_publish,
            owner_role: profile.owner_role,
        };
        let queued = match self.enqueue_task(&reply) {
            Ok(()) => true,
            // The packet did not leave, so the pin's rewind never runs.
            Err(CircuitError::TooLarge) => false,
            Err(error) => return Err(error),
        };
        Ok(queued)
    }

    /// `GroupsModule.SendAgentGroupDataUpdate` (1529-1556) in full: the 387,
    /// the title post that lands between the two packets, and the membership
    /// rows. The (368) and a (798) both end here, so the serve loop's arm for
    /// them calls this rather than repeating the three sends in the order the
    /// pin takes them.
    ///
    /// Q759's second FIX took a create that took off this path. The pin's
    /// `CreateGroup` sends the (340) at 1013 and then calls this, so the create
    /// reaches the same three sends in the same order — but it reaches them as
    /// three parts of one request, each sent when it is there and not when the
    /// next read is done, so [`Self::send_group_agent_data`] and
    /// [`Self::send_group_memberships`] serve it instead.
    pub(super) fn send_group_data_update(
        &mut self,
        expect: &CircuitExpect,
        update: SceneGroupUpdate,
    ) -> Result<(), CircuitError> {
        let SceneGroupUpdate {
            agent_data,
            title,
            memberships,
        } = update;
        self.send_group_agent_data(expect, agent_data, title)?;
        self.send_group_memberships(expect, memberships)?;
        Ok(())
    }

    /// The first two of the three `GroupsModule.SendAgentGroupDataUpdate`
    /// (1529-1556) sends: the (387), then the title post that lands between it
    /// and the rows.
    ///
    /// `SendAgentGroupDataUpdate` runs `SendDataUpdate` — the 387 and, inside it
    /// at 1640-1649, `SendAgentDataUpdate` followed by `SendScenePresenceUpdate`
    /// with the active group's title — and then the membership packet. The frame
    /// post is queued rather than run on this loop (D6), so its broadcast can
    /// reach a viewer after the rows; what the order does guarantee, and the
    /// pin's gives too, is that the actor's own (387) never follows the
    /// broadcast of its own title.
    ///
    /// This stops before [`Self::send_group_memberships`] because the rows are a
    /// separate read at the pin (1552) and a create whose rows cannot be read
    /// still owes the viewer the two packets here (Q759 FIX 2).
    pub(super) fn send_group_agent_data(
        &mut self,
        expect: &CircuitExpect,
        agent_data: SceneAgentData,
        title: String,
    ) -> Result<(), CircuitError> {
        self.send_agent_data_update(expect, agent_data)?;
        self.post_scene(expect.agent_id, SceneCall::GroupTitle(title));
        Ok(())
    }

    /// `LLClientView.SendCreateGroupReply` (4469-4481): the (340) carrying the
    /// circuit's own agent id, the group id the module got back — zero on every
    /// refusal, the pin passing `UUID.Zero` with it (974, 987, 999) — the success
    /// flag and the message. Reliable and not zero-coded, on the task category,
    /// as the template marks it.
    ///
    /// The pin writes the message through the one-argument `Utils.StringToBytes`
    /// overload, which caps nothing; Ferroan cuts it to the width the template's
    /// `Variable 1` field gives and reports the cut under
    /// `client.group-reply-bytes`
    /// ([docs/limits/client.group-reply-bytes.md](../../../../docs/limits/client.group-reply-bytes.md)),
    /// the decision `client.profile-text-bytes` records for the two profile
    /// replies whose fields have the same shape.
    pub(super) fn send_create_group_reply(
        &mut self,
        expect: &CircuitExpect,
        reply: SceneGroupReply,
    ) -> Result<(), CircuitError> {
        let mut packet = CreateGroupReply::default();
        packet.agent_data.agent_id = expect.agent_id;
        packet.reply_data.group_id = reply.group_id;
        packet.reply_data.success = reply.success;
        packet.reply_data.message = group_reply_text(&reply.message);
        if let Err(error) = self.enqueue_task(&packet)
            && !matches!(error, CircuitError::TooLarge)
        {
            return Err(error);
        }
        Ok(())
    }
}

/// The (340) `ReplyData.Message`: the one-argument `Utils.StringToBytes(str)`
/// cut to the field's own `Variable 1` width and reported, as
/// `client.group-reply-bytes` records
/// ([docs/limits/client.group-reply-bytes.md](../../../../docs/limits/client.group-reply-bytes.md)).
///
/// A field that holds no U+0000 and no more than 254 bytes of UTF-8 encodes
/// exactly as the pin does, which is every message the module composes itself.
/// A longer one loses its tail on a character boundary, and a NUL ends the field
/// there — where the library's own array would carry on zero-filled to the whole
/// input's UTF-8 length plus one, the array
/// [`ferroan_protocol::string_to_bytes_uncapped`] answers and `teleport_name` in
/// `crates/ferroan-scene`'s `dialog_wire.rs` ports. Ferroan cuts to the field's
/// width instead: the shape `profile_text` in `circuit_profiles.rs` runs for the
/// two profile replies under `client.profile-text-bytes` and
/// `text_field_for_snapshot` in `crates/ferroan-scene`'s `parcels/info.rs` runs
/// for the region's, and this is the third copy of it. One per field family,
/// because each family's bound is reported against its own id.
fn group_reply_text(text: &str) -> Vec<u8> {
    if text.is_empty() {
        return Vec::new();
    }
    let room = GROUP_REPLY_TEXT_MAX - 1;
    let mut out = Vec::new();
    let mut cut = false;
    let mut stopped_at_nul = false;
    for ch in text.chars() {
        if ch == '\0' {
            stopped_at_nul = true;
            break;
        }
        let mut buf = [0_u8; 4];
        let encoded = ch.encode_utf8(&mut buf);
        if out.len() + encoded.len() > room {
            cut = true;
            break;
        }
        out.extend_from_slice(encoded.as_bytes());
    }
    if cut || stopped_at_nul {
        ferroan_diag::hit(&ferroan_diag::Hit {
            id: ferroan_diag::CLIENT_GROUP_REPLY_BYTES,
            kind: ferroan_diag::Kind::Hard,
            configured: GROUP_REPLY_TEXT_MAX as u64,
            observed: u64::try_from(text.len()).unwrap_or(u64::MAX),
            action: ferroan_diag::Action::Truncate,
            route: "groups",
            agent_id: None,
        });
    }
    if out.is_empty() {
        return Vec::new();
    }
    out.push(0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::caps::CapsRegistry;
    use ferroan_llsd::to_xml_builder;
    use ferroan_protocol::{
        MsgId, build_packet,
        msgs::{
            AgentAlertMessage, AgentGroupDataUpdate, GroupMembersReply, GroupMembersRequest,
            GroupRoleDataReply, GroupRoleDataRequest, GroupRoleMembersReply,
            GroupRoleMembersRequest, RegionHandshake,
        },
        packet, parse_packet,
    };
    use std::sync::OnceLock;

    use super::super::Coding;

    /// The five cases `tools/group-event-oracle` records and the rows each one
    /// carries. The seed store is `fixtures/group-memberships/
    /// active-membership.json`, so the recording and the membership rows the
    /// circuit sends describe one set of groups: the non-member's zero-length
    /// branch (315-318), the member's two seeded rows, and the three shapes the
    /// seeded rows do not reach — powers past 32 bits, a name carrying markup,
    /// and a name that is empty.
    fn recorded_cases() -> Vec<(&'static str, Uuid, Vec<SceneGroupMembership>)> {
        let member = Uuid::from_u128(0x01);
        let nonmember = Uuid::from_u128(0x03);
        let east = Uuid::from_u128(0x0a);
        let west = Uuid::from_u128(0x0b);
        let insignia = Uuid::from_u128(0x0c);
        vec![
            ("no-rows", nonmember, Vec::new()),
            (
                "seeded-rows",
                member,
                vec![
                    row(east, 33554440, true, Uuid::nil(), 0, "East", true),
                    row(west, 0, true, Uuid::nil(), 0, "West", true),
                ],
            ),
            (
                "wide-powers",
                member,
                vec![row(
                    east,
                    0x1_0000_0000,
                    true,
                    insignia,
                    42,
                    "Test Group",
                    true,
                )],
            ),
            (
                "markup-name",
                member,
                vec![row(
                    west,
                    7,
                    false,
                    insignia,
                    -42,
                    "A & B <c> \"d\" 'e'",
                    false,
                )],
            ),
            (
                "empty-name",
                member,
                vec![row(west, 0, false, Uuid::nil(), 0, "", false)],
            ),
        ]
    }

    /// The member's two seeded rows, which the `seeded-rows` case records and
    /// the routing tests below send.
    fn seeded_rows() -> Vec<SceneGroupMembership> {
        vec![
            row(
                Uuid::from_u128(0x0a),
                33554440,
                true,
                Uuid::nil(),
                0,
                "East",
                true,
            ),
            row(Uuid::from_u128(0x0b), 0, true, Uuid::nil(), 0, "West", true),
        ]
    }

    fn row(
        group_id: Uuid,
        group_powers: u64,
        accept_notices: bool,
        group_insignia_id: Uuid,
        contribution: i32,
        group_name: &str,
        list_in_profile: bool,
    ) -> SceneGroupMembership {
        SceneGroupMembership {
            group_id,
            group_name: group_name.to_owned(),
            group_powers,
            accept_notices,
            group_insignia_id,
            contribution,
            list_in_profile,
            // Neither the 389's `GroupData` block nor the
            // `AgentGroupDataUpdate` event carries a title, so no row built here
            // has one to record and the (389) comparison below is unchanged by
            // the field's arrival. The (173) does: `circuit_avatar_properties`'s
            // `the_avatar_groups_reply_event_is_the_recorded_event` and
            // `the_avatar_groups_reply_leaves_as_the_event_when_the_viewers_queue_is_open`
            // build rows with one.
            group_title: String::new(),
        }
    }

    /// The recording `tools/group-event-oracle` wrote from the
    /// `UtopiaSkye.OpenMetaverse.StructuredData` 1.2.9 assembly (1.2.0.0) the
    /// pin's `Directory.Build.props` 32 binds: each case's rows in canonical
    /// form and the exact bytes `EventQueueGetHandlers.GroupMembershipData`
    /// (307-349) enqueued for them.
    fn group_events_recording() -> Vec<(String, String, Vec<u8>)> {
        let recording = include_str!("../../../fixtures/group-events/events.txt");
        assert!(
            recording.starts_with("env structured-data=1.2.0.0\n"),
            "the recording is not the 1.2.9 assembly's"
        );
        recording
            .lines()
            .filter_map(|line| line.strip_prefix("case "))
            .map(|rest| {
                let (name, fields) = rest
                    .split_once(" in=")
                    .expect("case line without an input field");
                let (input, out_hex) = fields
                    .split_once(" out=")
                    .unwrap_or_else(|| panic!("case {name} without an output field: {fields}"));
                let out = if out_hex == "-" {
                    Vec::new()
                } else {
                    unhex(name, out_hex)
                };
                (name.to_owned(), input.to_owned(), out)
            })
            .collect()
    }

    /// One case's recorded bytes, with the case's own rows checked against the
    /// rows the caller means to send, so no case answers for a different one.
    fn recorded_bytes(name: &str, input: &str) -> Vec<u8> {
        let (_, recorded_input, out) = group_events_recording()
            .into_iter()
            .find(|(case, _, _)| case == name)
            .unwrap_or_else(|| panic!("the recording carries no case {name}"));
        assert_eq!(
            recorded_input, input,
            "case {name}'s recorded input is not the test's"
        );
        out
    }

    /// One of a case's recorded bytes. The wording stays neutral because the
    /// group-event recording reads its `out` through this and the `str2bytes`
    /// recording reads both fields through it.
    fn unhex(name: &str, hex: &str) -> Vec<u8> {
        assert_eq!(
            hex.len() % 2,
            0,
            "case {name}'s recorded bytes are not whole"
        );
        (0..hex.len())
            .step_by(2)
            .map(|i| {
                u8::from_str_radix(&hex[i..i + 2], 16)
                    .unwrap_or_else(|error| panic!("case {name}: bad hex {hex}: {error}"))
            })
            .collect()
    }

    /// The counter for one limit id and action, read out of
    /// [`ferroan_diag::metrics`]'s render. Only a lower bound is assertable with
    /// it: the store is process-global and the circuit's own witness for the (59)'s
    /// text fields reports the same id from another thread between the two reads.
    /// A race can only add counts, so the assertion below is `> before` and not
    /// `== before + 1`.
    fn hits(limit: &str, action: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"{action}\"}} ");
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
            .unwrap_or(0)
    }

    /// The canonical input form the oracle writes: the agent's 32 hex digits,
    /// then one `|`-separated row of seven comma-separated fields — group,
    /// powers, accept notices, insignia, contribution, the name's UTF-8 hex
    /// (`-` when the name is empty), list in profile.
    fn canonical(agent: Uuid, rows: &[SceneGroupMembership]) -> String {
        let mut text = hex32(agent);
        for row in rows {
            text.push('|');
            text.push_str(&hex32(row.group_id));
            text.push(',');
            text.push_str(&row.group_powers.to_string());
            text.push(',');
            text.push_str(if row.accept_notices { "1" } else { "0" });
            text.push(',');
            text.push_str(&hex32(row.group_insignia_id));
            text.push(',');
            text.push_str(&row.contribution.to_string());
            text.push(',');
            let name = row.group_name.as_bytes();
            if name.is_empty() {
                text.push('-');
            } else {
                for byte in name {
                    text.push_str(&format!("{byte:02X}"));
                }
            }
            text.push(',');
            text.push_str(if row.list_in_profile { "1" } else { "0" });
        }
        text
    }

    fn hex32(value: Uuid) -> String {
        let mut text = String::with_capacity(32);
        for byte in value.as_bytes() {
            text.push_str(&format!("{byte:02X}"));
        }
        text
    }

    /// FIX 1's evidence: the element ferroan queues for a viewer whose caps
    /// event queue is open is the element the pin's handler enqueued, byte for
    /// byte. `to_xml_builder`'s wrapper comes off the way the event queue takes
    /// it (`EventQueue::enqueue`, `event_queue.rs`), because the queue
    /// stores the element and not the document.
    #[test]
    fn the_membership_event_is_the_recorded_event() {
        let recording = group_events_recording();
        let cases = recorded_cases();
        assert_eq!(
            recording
                .iter()
                .map(|(name, _, _)| name.as_str())
                .collect::<Vec<_>>(),
            cases.iter().map(|(name, _, _)| *name).collect::<Vec<_>>(),
            "the recording and the test's cases are not the same list"
        );
        for (name, agent, rows) in &cases {
            let (_, input, out) = recording
                .iter()
                .find(|(case, _, _)| case == name)
                .unwrap_or_else(|| panic!("the recording carries no case {name}"));
            assert_eq!(
                input,
                &canonical(*agent, rows),
                "case {name}'s recorded input is not the rows this test feeds"
            );
            let document = to_xml_builder(&agent_group_data_update_event(*agent, rows));
            assert!(
                document.starts_with(b"<llsd>") && document.ends_with(b"</llsd>"),
                "case {name}'s document carries no wrapper to strip"
            );
            assert_eq!(
                &document[6..document.len() - 7],
                out.as_slice(),
                "case {name}'s event is not the bytes the handler enqueued"
            );
        }
    }

    /// [`notice_text`]'s answer to every input the pin recorded for the two-argument
    /// form, and the report it raises beside it.
    ///
    /// `fixtures/alert-bytes/str2bytes.txt` holds nineteen cases of
    /// `Utils.StringToBytes(str, 255)` — the cap `Util.cs` 2880-2882 passes and
    /// `LLClientView.cs` 12159-12160 applies to the (59)'s `FromName` and
    /// `Subject` — each one `case <name> in=<hex> out=<hex>`, its header naming the
    /// OpenMetaverse 1.2.0.0 assembly. All three comparisons are against the
    /// recording and not against Ferroan: the bytes [`notice_text`] returns are the
    /// `out` the pin wrote; they are also what [`ferroan_protocol::string_to_bytes`]
    /// still answers, so the shared helper cannot drift from the recording without a
    /// test saying so; and [`notice_text_cut`] answers whether the *length* bound
    /// took something, which is `true` for the nine cases whose stored text runs
    /// past the 254 bytes that fit and `false` for the ten it does not.
    ///
    /// Those ten are the half that matters, and four of them are the row's whole
    /// question: `embedded-nul-short` and `-long`, `slash-nul` and
    /// `slash-embedded-nul-short` answer two or three bytes out of three and out of
    /// three hundred and three, and report nothing, because a text the stored row's
    /// own NUL ended is the pin's rule and not a bound of Ferroan's. The nine names
    /// are pinned below so a change to either half of that split fails here rather
    /// than in a readout nobody reads.
    #[test]
    fn notice_text_answers_the_bytes_the_pin_recorded_for_every_str2bytes_case() {
        let recording = include_str!("../../../fixtures/alert-bytes/str2bytes.txt");
        assert!(
            recording.starts_with("env openmetaverse=1.2.0.0\n"),
            "the recording is not the 1.2.9 assembly's"
        );
        let mut cut_cases = Vec::new();
        for line in recording.lines() {
            let Some(rest) = line.strip_prefix("case ") else {
                continue;
            };
            let (name, fields) = rest
                .split_once(" in=")
                .unwrap_or_else(|| panic!("case line without an input field: {line}"));
            let (in_hex, out_hex) = fields
                .split_once(" out=")
                .unwrap_or_else(|| panic!("case {name} without an output field: {fields}"));
            let field = |hex: &str| -> Vec<u8> {
                if hex == "-" {
                    Vec::new()
                } else {
                    unhex(name, hex)
                }
            };
            let stored = field(in_hex);
            let recorded = field(out_hex);
            let text = std::str::from_utf8(&stored).unwrap_or_else(|error| {
                panic!("case {name}: the recording's input is not UTF-8: {error}")
            });

            let before = hits(ferroan_diag::CLIENT_GROUP_NOTICE_TEXT_BYTES, "truncate");
            let bytes = notice_text(text);
            assert_eq!(
                bytes, recorded,
                "case {name} is not the {GROUP_NOTICE_TEXT_MAX}-byte answer the pin recorded"
            );
            assert_eq!(
                bytes,
                ferroan_protocol::string_to_bytes(text, GROUP_NOTICE_TEXT_MAX),
                "case {name} drifted from the helper the (59) is not the only reader of"
            );
            // The report's expectation is read off the recording and not off the
            // implementation: the length bound took something exactly when the
            // stored text up to its own NUL is longer than the text bytes the pin
            // wrote for it, and one terminator is what the pin wrote after them.
            let upto_nul = text.split('\0').next().unwrap_or_default();
            let cut = notice_text_cut(text, &bytes);
            assert_eq!(
                cut,
                upto_nul.len() > recorded.len().saturating_sub(1),
                "case {name}: the cut's answer is not the recording's"
            );
            if cut {
                assert!(
                    hits(ferroan_diag::CLIENT_GROUP_NOTICE_TEXT_BYTES, "truncate") > before,
                    "case {name} cut the text and reported nothing"
                );
                cut_cases.push(name.to_owned());
            }
        }
        assert_eq!(
            cut_cases,
            vec![
                "a255",
                "a256",
                "a300",
                "mb-exact-255",
                "mb-straddle",
                "emoji-straddle",
                "e-plus-254a",
                "slash-mb-long",
                "slash-a-long",
            ],
            "the cases the length bound cuts are not the nine this row names"
        );
    }

    fn state(agent: Uuid) -> super::super::State {
        let mut state = super::super::State::new(
            crate::HandshakeConfig::for_region(Uuid::nil()),
            crate::ArrivalConfig::default(),
        );
        state.viewer_agent = agent;
        state
    }

    fn expect(agent: Uuid) -> CircuitExpect {
        CircuitExpect {
            agent_id: agent,
            session_id: Uuid::from_u128(0x51),
            generation: Uuid::nil(),
            circuit_code: 1,
            region_id: Uuid::nil(),
        }
    }

    /// `LLClientView.SendAgentGroupDataUpdate` (4221-4225): the region's
    /// registry installed and the viewer's seed fetched, so the scene's
    /// `IEventQueue` is not null and the rows leave as the event. The 389 does
    /// not go beside it — the pin's `else` (4228-4246) never runs.
    ///
    /// The registry goes on the state the way the serve loop puts it there, from
    /// the circuit's own copy (`CircuitServer::set_caps_registry` is the
    /// installer and `an_open_viewer_queue_takes_the_membership_rows_as_the_event`
    /// in `circuit.rs` witnesses that whole route).
    #[tokio::test]
    async fn the_membership_rows_leave_as_the_event_when_the_viewers_queue_is_open() {
        let agent = Uuid::from_u128(0x01);
        let mut state = state(agent);
        let caps = CapsRegistry::new("http://127.0.0.1:9").unwrap();
        caps.register_agent(&format!("/CAPS/{agent}0000/"), agent)
            .unwrap();
        state.caps = Some(caps.clone());

        let rows = seeded_rows();
        state
            .send_group_memberships(&expect(agent), rows.clone())
            .unwrap();

        assert!(
            state.pending_task.is_empty(),
            "the 389 went out beside the event the handler would have enqueued"
        );
        let queued = caps.queued_events(agent).unwrap();
        assert_eq!(
            queued.len(),
            1,
            "the event did not reach the viewer's queue"
        );
        assert_eq!(
            queued[0],
            recorded_bytes("seeded-rows", &canonical(agent, &rows)),
            "the queued event is not the one the handler enqueued"
        );
    }

    /// [`CapsRegistry::enqueue_for`] (`caps.rs`) answers `Closed` for a
    /// viewer whose seed was never fetched. The registry is installed and holds
    /// another agent's queue, so this viewer has no event queue of its own and
    /// the 389 is the path this circuit still has.
    #[tokio::test]
    async fn the_membership_rows_leave_as_the_389_when_the_viewers_queue_is_not_open() {
        let agent = Uuid::from_u128(0x01);
        let other = Uuid::from_u128(0x02);
        let mut state = state(agent);
        let caps = CapsRegistry::new("http://127.0.0.1:9").unwrap();
        caps.register_agent(&format!("/CAPS/{other}0000/"), other)
            .unwrap();
        state.caps = Some(caps.clone());

        state
            .send_group_memberships(&expect(agent), seeded_rows())
            .unwrap();

        assert!(
            matches!(caps.queued_events(agent), Err(EventQueueError::Closed)),
            "an event went to a queue the viewer does not hold"
        );
        let packet = decode_rows(&state);
        assert_eq!(packet.agent_data.agent_id, agent);
        assert_eq!(packet.group_data.len(), 2);
        assert_eq!(packet.group_data[0].group_powers, 33554440);
        assert_eq!(packet.group_data[1].group_powers, 0);
    }

    /// A circuit the region has not given a registry keeps the pin's `else`
    /// (4228-4246) for every viewer, the path a region with no event-queue
    /// module takes: `RequestModuleInterface<IEventQueue>()` is null at 4221.
    #[tokio::test]
    async fn the_membership_rows_leave_as_the_389_when_the_region_gave_no_registry() {
        let agent = Uuid::from_u128(0x01);
        let mut state = state(agent);
        state
            .send_group_memberships(&expect(agent), seeded_rows())
            .unwrap();
        let packet = decode_rows(&state);
        assert_eq!(packet.agent_data.agent_id, agent);
        assert_eq!(packet.group_data.len(), 2);
        assert_eq!(packet.group_data[0].group_id, Uuid::from_u128(0x0a));
    }

    /// The one 389 the two fallbacks send, decoded. Its `GroupData` block
    /// carries the six fields (4235-4240) and no `ListInProfile`, which is the
    /// field the event's `NewGroupData` list carries and the packet has no room
    /// for.
    fn decode_rows(state: &super::super::State) -> AgentGroupDataUpdate {
        assert_eq!(state.pending_task.len(), 1, "more than one packet went out");
        let payload = &state.pending_task[0];
        let (id, len) = MsgId::decode(&payload.bytes).unwrap();
        assert_eq!(id, AgentGroupDataUpdate::ID);
        AgentGroupDataUpdate::decode(&payload.bytes[len..]).unwrap()
    }

    /// The recording `tools/group-bytes-oracle` wrote from the
    /// `UtopiaSkye.OpenMetaverse` 1.2.9 assembly (version 1.2.0.0) the pin's
    /// `Directory.Build.props` 30 binds: fifteen `Utils.BytesToString` cases
    /// and the sixteen packet cases behind Q759's three requests, the (340)
    /// and the (135) alert. The package is the whole of it — no Tranquillity
    /// sources and no client stack, as `tools/alert-bytes-oracle` and
    /// `tools/dialog-bytes-oracle` established.
    struct GroupBytes {
        env: String,
        decoder: Vec<(String, Vec<u8>, Vec<u8>)>,
        packets: Vec<GroupPacket>,
    }

    struct GroupPacket {
        name: String,
        inputs: Vec<(String, String)>,
        /// The whole packet `ToBytes()` wrote: the six-byte transport header,
        /// then the message number and the body.
        bytes: Vec<u8>,
    }

    impl GroupPacket {
        fn input(&self, key: &str) -> &str {
            self.inputs
                .iter()
                .find(|(found, _)| found == key)
                .unwrap_or_else(|| panic!("case {} carries no {key} input", self.name))
                .1
                .as_str()
        }

        fn uuid(&self, key: &str) -> Uuid {
            let text: String = self.input(key).chars().filter(|ch| *ch != '-').collect();
            Uuid::from_u128(u128::from_str_radix(&text, 16).unwrap_or_else(|error| {
                panic!("case {}: {key} {text} is not a uuid: {error}", self.name)
            }))
        }

        fn flag(&self, key: &str) -> bool {
            self.input(key) == "1"
        }

        /// One of the packet's own text fields, as the bytes the assembly put
        /// on the wire and not as a string.
        fn field(&self, key: &str) -> Vec<u8> {
            unhex(&self.name, self.input(key))
        }

        /// The body: the message number and everything past it, which is what
        /// [`crate::circuit::encode_payload`] writes and what a circuit queues.
        /// The header in front of it is [`packet::HEADER_SIZE`] bytes — the
        /// flags, the sequence and a zero extra length — and the number itself
        /// is **four** bytes here, `FF FF` then a big-endian u16, because a Low
        /// template number goes on the wire that way (`docs/PROTOCOL.md`,
        /// "Message numbers"). Counting it as two puts every field offset below
        /// it two bytes out.
        fn body(&self) -> &[u8] {
            &self.bytes[packet::HEADER_SIZE..]
        }
    }

    fn group_bytes() -> GroupBytes {
        let recording = include_str!("../../../fixtures/group-bytes/group-bytes.txt");
        let mut env = String::new();
        let mut decoder = Vec::new();
        let mut packets = Vec::new();
        let mut open: Option<(String, Vec<(String, String)>)> = None;
        for line in recording.lines() {
            if let Some(rest) = line.strip_prefix("env ") {
                assert!(env.is_empty(), "the recording carries two env lines");
                env = rest.to_owned();
            } else if let Some(rest) = line.strip_prefix("bs ") {
                let (name, fields) = rest
                    .split_once(" in=")
                    .unwrap_or_else(|| panic!("decoder line without an input field: {rest}"));
                let (input, out) = fields
                    .split_once(" out=")
                    .unwrap_or_else(|| panic!("decoder {name} without an output field"));
                let input = if input.is_empty() {
                    Vec::new()
                } else {
                    unhex(name, input)
                };
                let out = if out == "-" {
                    Vec::new()
                } else {
                    unhex(name, out)
                };
                decoder.push((name.to_owned(), input, out));
            } else if let Some(name) = line.strip_prefix("pkt ") {
                assert!(
                    open.is_none(),
                    "the recording opens case {name} inside another"
                );
                open = Some((name.to_owned(), Vec::new()));
            } else if let Some(rest) = line.strip_prefix("in ") {
                let (name, inputs) = open.as_mut().expect("an in line before any pkt line");
                for pair in rest.split(' ').filter(|pair| !pair.is_empty()) {
                    let (key, value) = pair
                        .split_once('=')
                        .unwrap_or_else(|| panic!("case {name}: input {pair} carries no value"));
                    inputs.push((key.to_owned(), value.to_owned()));
                }
            } else if let Some(rest) = line.strip_prefix("out ") {
                let (name, inputs) = open.take().expect("an out line before any in line");
                let bytes = unhex(&name, rest);
                packets.push(GroupPacket {
                    name,
                    inputs,
                    bytes,
                });
            } else {
                panic!("the recording carries a line this reader does not know: {line}");
            }
        }
        assert!(open.is_none(), "the recording ends inside a packet case");
        GroupBytes {
            env,
            decoder,
            packets,
        }
    }

    fn packet<'a>(recording: &'a GroupBytes, name: &str) -> &'a GroupPacket {
        recording
            .packets
            .iter()
            .find(|case| case.name == name)
            .unwrap_or_else(|| panic!("the recording carries no case {name}"))
    }

    /// The process-global count of one bound's readouts, read before and after
    /// a call so a sibling's refusal landing between the two reads cannot
    /// redden either.
    fn limit_hits(id: &str, action: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"{action}\"}} ");
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
            .unwrap_or(0)
    }

    /// A circuit with the region's bridges armed: a login scene that records
    /// what it was handed and answers the module-off `Missing`, and the request
    /// channel the serve loop would drain.
    ///
    /// The scene goes to [`super::super::spawn_group_requests`], so these tests
    /// run the real one-worker queue and not a hand-built channel: Q759's first
    /// FIX is about what that worker's ordering does, and a test that replaced
    /// it with the old shape would pass whatever the worker did.
    ///
    /// The third element is that channel's receiver, and the caller has to hold
    /// it: the worker checks whether the answers channel is closed before it
    /// asks the scene at all, so a dropped receiver means the scene never runs,
    /// nothing reaches the second element, and a test awaiting it waits for a
    /// post that was never made.
    fn armed(
        agent: Uuid,
    ) -> (
        super::super::State,
        tokio::sync::mpsc::UnboundedReceiver<SceneCall>,
        tokio::sync::mpsc::Receiver<GroupRequest>,
    ) {
        let mut state = state(agent);
        let (calls, rx) = tokio::sync::mpsc::unbounded_channel();
        let scene: LoginScene = Arc::new(move |_agent, call| {
            let _ = calls.send(call);
            SceneAnswer::Ready(Ok(SceneReply::Missing))
        });
        state.login_scene = Some(Arc::clone(&scene));
        let (engine, bridges) = super::super::spawn_group_requests(scene);
        state.group_requests = Some(engine);
        (state, rx, bridges)
    }

    /// A capture whose going away is the witness. A job the queue releases and a
    /// call the worker cancels are both told by this flag and not by a counter
    /// the production code keeps for its own bound, so the test reads the fact
    /// the leak is made of: something was retained.
    struct Released(Arc<AtomicBool>);

    impl Released {
        fn new(flag: Arc<AtomicBool>) -> Self {
            Self(flag)
        }
    }

    impl Drop for Released {
        fn drop(&mut self) {
            self.0.store(true, Ordering::SeqCst);
        }
    }

    /// Polls `condition` every 20 ms for `window` and returns whether it held.
    /// The shape `circuit.rs`'s own worker tests use and for the same reason:
    /// every witness below is a race against a task the test does not own, and a
    /// fixed sleep tuned to be quick is also quick enough to pass on the shape
    /// the test means to fail.
    async fn settles(condition: impl Fn() -> bool + Send, window: Duration) -> bool {
        let start = Instant::now();
        while start.elapsed() < window {
            if condition() {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        condition()
    }

    /// A state with one group worker armed on `scene`, put together the way the
    /// serve loop arms it, and the `CircuitExpect` its requests carry.
    ///
    /// The two tests below go through [`State::request_group`] and not through a
    /// hand-built job on the queue: that is the production entry point, so the
    /// admission the bound counts and the agent the job carries are the
    /// production ones, and a worker that stopped admitting would redden them
    /// rather than be handed a queue that still works.
    fn worker_on(
        scene: LoginScene,
    ) -> (
        State,
        tokio::sync::mpsc::Receiver<GroupRequest>,
        CircuitExpect,
    ) {
        let mut state = state(Uuid::from_u128(0x759));
        state.login_scene = Some(Arc::clone(&scene));
        let (engine, answers) = super::super::spawn_group_requests(Arc::clone(&scene));
        state.group_requests = Some(engine);
        let expect = expect(Uuid::from_u128(0x759));
        (state, answers, expect)
    }

    /// The count the bound reads, off the state's own engine.
    fn admitted(state: &State) -> usize {
        state
            .group_requests
            .as_ref()
            .expect("the worker is armed")
            .inflight
            .load(Ordering::SeqCst)
    }

    /// Q759 FIX 1's open point, the independent review's: a circuit that goes
    /// away ends the worker and releases the queue behind a held request, and
    /// does not wait on the held call.
    ///
    /// The pin's stopped engine cancels its token and disposes the collection it
    /// still holds jobs on (`JobEngine.cs` 110-111 and 121-124, both inside
    /// `Stop()` at 96-128), so a disconnected viewer leaves no worker behind and
    /// no backlog with it. Before this the worker read the answers channel only
    /// between jobs, so a request held inside `reply()` kept the task alive and
    /// every job queued behind it retained: one worker and one backlog per
    /// disconnected viewer whose service call stalled.
    ///
    /// Both witnesses are drops and not counters. The queued request's answer
    /// closure carries a [`Released`] flag, so its rising is the job having been
    /// released and not merely skipped; the held call's future carries one too,
    /// so its rising is the worker having cancelled the call and not the service
    /// having answered it, which it never does here. Neither rises on the shape
    /// this test means to fail, where the worker stays inside the held await.
    #[tokio::test]
    async fn a_circuit_that_goes_away_releases_the_queue_behind_a_held_request() {
        let gate = Arc::new(tokio::sync::Semaphore::new(0));
        let held = Arc::clone(&gate);
        let asked: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&asked);
        // The held call's own witness, which rises when the worker cancels the
        // call rather than when the service answers it.
        let call_released = Arc::new(AtomicBool::new(false));
        let cancelled = Arc::clone(&call_released);
        let scene: LoginScene = Arc::new(move |_agent, _call| {
            recorded.lock().unwrap().push("asked".to_owned());
            let gate = Arc::clone(&held);
            let cancelled = Arc::clone(&cancelled);
            SceneAnswer::wait(async move {
                // The witness rides the future and not its completion, so it
                // rises when the future is dropped and the call never answers.
                let _cancelled = Released::new(cancelled);
                let _permit = gate.acquire().await;
                Ok(SceneReply::Missing)
            })
        });
        let (mut state, answers, expect) = worker_on(scene);

        // The first request, which the scene holds open.
        state
            .request_group(&expect, SceneCall::GroupNames(Vec::new()), |_| None)
            .expect("a circuit with a scene and a worker admits it");
        assert!(
            settles(|| !asked.lock().unwrap().is_empty(), Duration::from_secs(5)).await,
            "the first request reached the scene and is held there"
        );

        // The second, queued behind it, with the witness that says when the
        // queue releases it.
        let queued_released = Arc::new(AtomicBool::new(false));
        let witness = Released::new(Arc::clone(&queued_released));
        state
            .request_group(&expect, SceneCall::GroupNames(Vec::new()), move |_result| {
                // Naming the capture is what keeps the witness in the closure,
                // and the flag rises when the closure goes away with the job.
                let _hold = &witness;
                None
            })
            .expect("the queue has room behind the held request");
        assert_eq!(
            admitted(&state),
            2,
            "both requests are admitted before either is finished"
        );

        // Both circuit-side handles go, as they do when the serve loop returns:
        // the queue's only sender rides in `State` and the answers receiver is
        // the loop's own select arm.
        let GroupRequests { jobs, inflight } =
            state.group_requests.take().expect("the worker is armed");
        drop(jobs);
        drop(answers);

        assert!(
            settles(
                || queued_released.load(Ordering::SeqCst),
                Duration::from_secs(5)
            )
            .await,
            "the request queued behind the held one is released when the circuit goes"
        );
        assert!(
            settles(
                || call_released.load(Ordering::SeqCst),
                Duration::from_secs(5)
            )
            .await,
            "the held call is cancelled with the worker and not left pending behind it"
        );
        assert_eq!(
            inflight.load(Ordering::SeqCst),
            0,
            "every request the queue admitted is released, so the count ends where it began"
        );
    }

    /// The same point for the multipart shape, which the review names beside the
    /// single reply: a create whose driver is still working when the circuit goes
    /// is interrupted *between* its parts and not only before the next request.
    ///
    /// The driver below sends the create's first part and then stalls on the read
    /// behind it, the shape `create_parts` reaches at `group_bridge.rs` 555-587 —
    /// the (340) out at 1013 and the founder's data still being read. The worker
    /// is therefore inside the parts loop when both handles go, and the loop's
    /// own select is what has to notice.
    #[tokio::test]
    async fn a_circuit_that_goes_away_interrupts_the_multipart_loop_between_parts() {
        let gate = Arc::new(tokio::sync::Semaphore::new(0));
        let held = Arc::clone(&gate);
        // The driver's own witness, which rises when the worker cancels the
        // region's work rather than when the driver finishes, which it never does.
        let driver_released = Arc::new(AtomicBool::new(false));
        let cancelled = Arc::clone(&driver_released);
        let scene: LoginScene = Arc::new(move |_agent, _call| {
            let (parts, parts_rx) = tokio::sync::mpsc::channel::<SceneResult>(4);
            let gate = Arc::clone(&held);
            let cancelled = Arc::clone(&cancelled);
            let driver = async move {
                let _cancelled = Released::new(cancelled);
                // One part leaves, as the create's (340) does at 1013, and then
                // the driver stalls on the account read behind it.
                let _ = parts.send(Ok(SceneReply::Applied)).await;
                let _permit = gate.acquire().await;
            };
            SceneAnswer::parts(driver, parts_rx)
        });
        let (mut state, mut answers, expect) = worker_on(scene);

        // The create, which answers in parts and whose driver stalls behind the
        // read that follows the (340). Its answer maps the first part to
        // something the serve loop would queue, so the test can see the worker
        // reach the loop and stall in it.
        let creator = expect.agent_id;
        state
            .request_group(
                &expect,
                SceneCall::CreateGroup {
                    name: "Test".to_owned(),
                    settings: SceneGroupSettings {
                        charter: String::new(),
                        show_in_list: true,
                        insignia_id: Uuid::nil(),
                        membership_fee: 0,
                        open_enrollment: false,
                        allow_publish: false,
                        mature_publish: false,
                    },
                },
                move |result| match result {
                    Ok(SceneReply::Applied) => {
                        Some(GroupRequest::Names(vec![(creator, "Test".to_owned())]))
                    }
                    _ => None,
                },
            )
            .expect("a circuit with a scene and a worker admits it");

        // The first part reached the serve loop's channel, so the worker is back
        // in the loop waiting for the second and the driver is stalled behind it.
        let first = tokio::time::timeout(Duration::from_secs(5), answers.recv())
            .await
            .expect("the create's first part arrives")
            .expect("the answers channel is open");
        assert!(matches!(first, GroupRequest::Names(_)), "{first:?}");

        // The second request, queued behind the create that is still working.
        let queued_released = Arc::new(AtomicBool::new(false));
        let witness = Released::new(Arc::clone(&queued_released));
        state
            .request_group(&expect, SceneCall::GroupNames(Vec::new()), move |_result| {
                let _hold = &witness;
                None
            })
            .expect("the queue has room behind the held create");

        let GroupRequests { jobs, inflight } =
            state.group_requests.take().expect("the worker is armed");
        drop(jobs);
        drop(answers);

        assert!(
            settles(
                || queued_released.load(Ordering::SeqCst),
                Duration::from_secs(5)
            )
            .await,
            "the request queued behind the stalled create is released when the circuit goes"
        );
        assert!(
            settles(
                || driver_released.load(Ordering::SeqCst),
                Duration::from_secs(5)
            )
            .await,
            "the region's driver is cancelled with the loop and not left stalled in it"
        );
        assert_eq!(
            inflight.load(Ordering::SeqCst),
            0,
            "every request the queue admitted is released, so the count ends where it began"
        );
    }

    /// Q759 FIX 5, the review's verification in its two halves: a create whose
    /// writes have begun is held, the circuit goes away, the backlog behind it is
    /// released **while the write is still held**, and then the write is resumed
    /// and the driver finishes what it began.
    ///
    /// The pin's engine has no branch of its own here. `Stop()` cancels the token
    /// its worker waits on and disposes the collection the jobs are on
    /// (`JobEngine.cs` 110-124), and `ProcessRequests` runs `currentJob.Action()`
    /// to completion with no cancellation point inside it (225, 246) — so the
    /// action, which for `GroupsService.CreateGroup` is the group row at 197 and
    /// then the three roles and the founder's membership at 199-212 as five
    /// separate statements, always finishes. A worker that dropped the driver
    /// between two of those statements leaves the name taken with no founder in
    /// it, and the region's own duplicate read refuses every later create of that
    /// name.
    ///
    /// The driver below stands in for that sequence: it records each write in the
    /// pin's order and parks between the group row and the roles, which is the
    /// window the review names. The witnesses are the same two the test above
    /// uses and for the same reason. The queued request's answer closure carries
    /// a [`Released`] flag, so its rising is the job having been released and not
    /// merely skipped; the driver's future carries one too, and while the write
    /// is held its **not** rising is the witness — on the shape this test means to
    /// fail the worker drops the driver at the circuit's going and the flag rises
    /// before the backlog is even read.
    #[tokio::test]
    async fn a_create_already_writing_is_released_from_its_backlog_and_waited_out() {
        let gate = Arc::new(tokio::sync::Semaphore::new(0));
        let held = Arc::clone(&gate);
        // The writes the driver has made, in the pin's order.
        let writes: Arc<Mutex<Vec<&'static str>>> = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&writes);
        // The driver's own witness, which rises when the worker drops it rather
        // than when the writes end.
        let driver_dropped = Arc::new(AtomicBool::new(false));
        let dropped = Arc::clone(&driver_dropped);
        let scene: LoginScene = Arc::new(move |_agent, _call| {
            let (parts, parts_rx) = tokio::sync::mpsc::channel::<SceneResult>(GROUP_ANSWER_PARTS);
            let gate = Arc::clone(&held);
            let writes = Arc::clone(&recorded);
            let dropped = Arc::clone(&dropped);
            // Q759's sixth FIX: the hold the worker waits on, given up by the
            // driver the moment the durable write ends and not when the driver
            // finishes. A circuit that goes away is waited out only across the
            // write. Q759's seventh FIX narrowed the window further: the hold
            // begins in `Pending` and the driver marks itself `Writing` only
            // once it holds one of the region's shared places, so the reads in
            // front of the write are cancellable like an unmarked driver's.
            let (release, hold) = WriteHold::channel();
            let driver = async move {
                // The witness rides the future and not its completion, so it
                // rises when the worker drops the driver and not when the
                // writes are done.
                let _dropped = Released::new(dropped);
                // Q759's seventh FIX: one of the region's shared places was
                // taken before here, with no await between the two, and the
                // driver is marked writing across exactly the span below —
                // `group_bridge.rs` takes the place, marks, runs
                // `GroupsService.CreateGroup`, gives the place back and then
                // gives the hold up.
                release.begin();
                // `GroupsService.cs` 197: the group row is stored.
                writes.lock().unwrap().push("group");
                // 199-212: the three roles and the founder's membership are four
                // further statements, and the circuit goes away between them.
                let _permit = gate.acquire().await;
                writes.lock().unwrap().push("everyone");
                writes.lock().unwrap().push("officers");
                writes.lock().unwrap().push("owners");
                writes.lock().unwrap().push("founder");
                // The durable write — the group row and the three roles and the
                // founder's membership — is over, so the hold is given up here.
                // The parts below only prepare a reply for a viewer who may be
                // gone, and a circuit that went away is waited out only across
                // the write.
                release.release();
                // The three parts, as `create_parts` sends them. The channel is
                // bounded at the count one create raises, so the driver never
                // waits for room and the worker's reading of them is not what
                // lets it finish.
                for _ in 0..GROUP_ANSWER_PARTS {
                    if parts.send(Ok(SceneReply::Applied)).await.is_err() {
                        break;
                    }
                }
            };
            // Marked: the writes above are this region's own store's, which is
            // what `group_bridge.rs` reads off `GroupsClient::create_writes_here`.
            SceneAnswer::parts_holding_writes(driver, parts_rx, hold)
        });
        let (mut state, answers, expect) = worker_on(scene);

        // The create, whose driver stores the group row and is then held.
        state
            .request_group(
                &expect,
                SceneCall::CreateGroup {
                    name: "Test".to_owned(),
                    settings: SceneGroupSettings {
                        charter: String::new(),
                        show_in_list: true,
                        insignia_id: Uuid::nil(),
                        membership_fee: 0,
                        open_enrollment: false,
                        allow_publish: false,
                        mature_publish: false,
                    },
                },
                |_| None,
            )
            .expect("a circuit with a scene and a worker admits it");
        assert!(
            settles(
                || !writes.lock().unwrap().is_empty(),
                Duration::from_secs(5)
            )
            .await,
            "the create stored its group row and is held behind it"
        );

        // The request queued behind the create, with the witness that says when
        // the queue releases it.
        let queued_released = Arc::new(AtomicBool::new(false));
        let witness = Released::new(Arc::clone(&queued_released));
        state
            .request_group(&expect, SceneCall::GroupNames(Vec::new()), move |_result| {
                let _hold = &witness;
                None
            })
            .expect("the queue has room behind the create");
        assert_eq!(
            admitted(&state),
            2,
            "both requests are admitted before either is finished"
        );

        // Both circuit-side handles go, as they do when the serve loop returns.
        let GroupRequests { jobs, inflight } =
            state.group_requests.take().expect("the worker is armed");
        drop(jobs);
        drop(answers);

        // The backlog goes first, and the write is still held when it does.
        assert!(
            settles(
                || queued_released.load(Ordering::SeqCst),
                Duration::from_secs(5)
            )
            .await,
            "the request queued behind the create is released while its write is still held"
        );
        assert!(
            !driver_dropped.load(Ordering::SeqCst),
            "the create that is already writing is not dropped with the backlog behind it"
        );
        assert_eq!(
            writes.lock().unwrap().as_slice(),
            ["group"],
            "no write behind the group row has run while the driver is held"
        );

        // The write is resumed, and the driver finishes what it began.
        gate.add_permits(1);
        assert!(
            settles(|| writes.lock().unwrap().len() == 5, Duration::from_secs(5)).await,
            "the create finishes the three roles and the founder's membership after the circuit went"
        );
        assert_eq!(
            writes.lock().unwrap().as_slice(),
            ["group", "everyone", "officers", "owners", "founder",],
            "the writes are the pin's five and in the pin's order"
        );
        assert!(
            settles(
                || driver_dropped.load(Ordering::SeqCst),
                Duration::from_secs(5)
            )
            .await,
            "the driver is let go once it has finished, and no task is retained"
        );
        assert_eq!(
            inflight.load(Ordering::SeqCst),
            0,
            "every request the queue admitted is released, so the count ends where it began"
        );
    }

    /// Q759's sixth FIX, the review's verification at the worker: a circuit that
    /// goes away while a local create's driver is held in the founder-name
    /// lookup releases that driver — cancelling the read behind it — while the
    /// durable write, which finished before the lookup, stays finished.
    ///
    /// The driver below stands in for `create_parts`'s shape: it records the
    /// durable write's five statements (`GroupsService.cs` 197-212), gives the
    /// hold up the moment the write ends, and then enters the founder-name
    /// lookup — the account read `agent_group_data` reaches and which `grid.rs`'s
    /// `account_name` gives a 30-second timeout — where the gate is never
    /// granted. The circuit goes while the driver is held there. The witness is
    /// the driver's own [`Released`] flag, which rises when the worker drops it.
    /// On the shape the fifth FIX left — a mark waited out to the driver's end —
    /// the driver is retained through the held read and the flag never rises
    /// while the gate stays closed, which is the worker-per-departed-circuit the
    /// sixth FIX removes.
    #[tokio::test]
    async fn a_disconnect_during_the_founder_lookup_releases_the_worker_while_it_is_held() {
        let gate = Arc::new(tokio::sync::Semaphore::new(0));
        let held = Arc::clone(&gate);
        // The writes the driver has made, in the pin's order, plus the marker for
        // entering the lookup and the one the lookup would push had it returned.
        let writes: Arc<Mutex<Vec<&'static str>>> = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&writes);
        // The driver's own witness, which rises when the worker drops it rather
        // than when the driver finishes, which it never does here.
        let driver_dropped = Arc::new(AtomicBool::new(false));
        let dropped = Arc::clone(&driver_dropped);
        let scene: LoginScene = Arc::new(move |_agent, _call| {
            let (parts, parts_rx) = tokio::sync::mpsc::channel::<SceneResult>(GROUP_ANSWER_PARTS);
            let gate = Arc::clone(&held);
            let writes = Arc::clone(&recorded);
            let dropped = Arc::clone(&dropped);
            // The hold the worker waits on, given up by the driver the moment the
            // durable write ends and not when the driver finishes (Q759 FIX 6),
            // and begun only once the driver holds one of the region's shared
            // places (Q759 FIX 7).
            let (release, hold) = WriteHold::channel();
            let driver = async move {
                let _dropped = Released::new(dropped);
                // The place was taken before here with no await between, and the
                // driver is marked writing across the five statements below and
                // nothing else.
                release.begin();
                // `GroupsService.cs` 197-212: the group row, the three roles and
                // the founder's membership, the durable write.
                writes.lock().unwrap().push("group");
                writes.lock().unwrap().push("everyone");
                writes.lock().unwrap().push("officers");
                writes.lock().unwrap().push("owners");
                writes.lock().unwrap().push("founder");
                // The write is over, so the hold is given up here and not after
                // the reply-only reads below.
                release.release();
                // The founder-name lookup, the reply-only read behind the (340),
                // held open the way the configured account service can be. The
                // gate is never granted, so the read ends only by being dropped.
                writes.lock().unwrap().push("lookup");
                let _permit = gate.acquire().await;
                writes.lock().unwrap().push("lookup-returned");
                for _ in 0..GROUP_ANSWER_PARTS {
                    if parts.send(Ok(SceneReply::Applied)).await.is_err() {
                        break;
                    }
                }
            };
            SceneAnswer::parts_holding_writes(driver, parts_rx, hold)
        });
        let (mut state, answers, expect) = worker_on(scene);

        // The create, whose driver finishes the durable write and is then held in
        // the founder-name lookup.
        state
            .request_group(
                &expect,
                SceneCall::CreateGroup {
                    name: "Test".to_owned(),
                    settings: SceneGroupSettings {
                        charter: String::new(),
                        show_in_list: true,
                        insignia_id: Uuid::nil(),
                        membership_fee: 0,
                        open_enrollment: false,
                        allow_publish: false,
                        mature_publish: false,
                    },
                },
                |_| None,
            )
            .expect("a circuit with a scene and a worker admits it");
        assert!(
            settles(
                || writes.lock().unwrap().contains(&"lookup"),
                Duration::from_secs(5)
            )
            .await,
            "the create finished its durable write and is held in the founder-name lookup"
        );

        // Both circuit-side handles go, as they do when the serve loop returns,
        // while the driver is still held in the lookup.
        let GroupRequests { jobs, inflight } =
            state.group_requests.take().expect("the worker is armed");
        drop(jobs);
        drop(answers);

        // The worker is released: the driver is dropped while the lookup is still
        // held, and not retained through it.
        assert!(
            settles(
                || driver_dropped.load(Ordering::SeqCst),
                Duration::from_secs(5)
            )
            .await,
            "the worker is released and the driver dropped while the founder-name \
             lookup is still held"
        );
        let writes = writes.lock().unwrap();
        assert_eq!(
            writes.as_slice(),
            [
                "group", "everyone", "officers", "owners", "founder", "lookup",
            ],
            "the durable write is complete and the lookup was entered but never \
             returned, so the driver was dropped inside it"
        );
        assert_eq!(
            inflight.load(Ordering::SeqCst),
            0,
            "the released request lowers the count, so the figure ends where it began"
        );
    }

    /// Q759's seventh FIX at the worker: a local create's driver is cancellable up
    /// to the moment the durable write begins, and a circuit that goes away during
    /// the reads in front of it drops the driver instead of waiting it out.
    ///
    /// The sixth FIX took the mark before the driver ran, so a create stalled in
    /// the duplicate-name read (`GroupsModule.cs` 972-976) or the level gate
    /// (981-988) — or waiting for one of the region's shared places — was waited
    /// out across a read that had written nothing, and once per departed circuit at
    /// that. The driver below parks in those reads with its hold still in its first
    /// phase; the circuit goes; the witness is the driver's own [`Released`] flag,
    /// which rises when the worker drops it. On the shape the sixth FIX left the
    /// flag never rises while the gate stays closed, which is the
    /// worker-per-departed-circuit the seventh FIX removes.
    #[tokio::test]
    async fn a_create_held_in_its_preliminary_read_is_dropped_when_its_circuit_goes() {
        let gate = Arc::new(tokio::sync::Semaphore::new(0));
        let held = Arc::clone(&gate);
        // What the driver has reached: the preliminary read it is parked in, and
        // the write it has not begun.
        let reached: Arc<Mutex<Vec<&'static str>>> = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&reached);
        // The driver's own witness, which rises when the worker drops it rather
        // than when the driver finishes, which it never does here.
        let driver_dropped = Arc::new(AtomicBool::new(false));
        let dropped = Arc::clone(&driver_dropped);
        // The places this region's store offers. None is taken: the driver is
        // parked in front of the one it would take, and the budget staying empty
        // is the second half of the witness.
        let places = Arc::new(CreateWriteSlots::with_total(1));
        let budget = Arc::clone(&places);
        let scene: LoginScene = Arc::new(move |_agent, _call| {
            let (parts, parts_rx) = tokio::sync::mpsc::channel::<SceneResult>(GROUP_ANSWER_PARTS);
            let gate = Arc::clone(&held);
            let recorded = Arc::clone(&recorded);
            let dropped = Arc::clone(&dropped);
            let budget = Arc::clone(&budget);
            // The hold the worker waits on, which stays in its first phase until
            // the driver holds a place and is about to write (Q759 FIX 7).
            let (release, hold) = WriteHold::channel();
            let driver = async move {
                let _dropped = Released::new(dropped);
                // 972-976's duplicate-name read and 981-988's level gate, both
                // reads and neither a write, held the way a stalled store holds
                // them. The gate is never granted, so the driver ends only by
                // being dropped.
                recorded.lock().unwrap().push("read");
                let _permit = gate.acquire().await;
                // The place, and the mark that says the write has begun. Neither
                // is reached while the read is held, and no await sits between
                // the two.
                let _place = budget.take().await;
                release.begin();
                recorded.lock().unwrap().push("writing");
                release.release();
                for _ in 0..GROUP_ANSWER_PARTS {
                    if parts.send(Ok(SceneReply::Applied)).await.is_err() {
                        break;
                    }
                }
            };
            SceneAnswer::parts_holding_writes(driver, parts_rx, hold)
        });
        let (mut state, answers, expect) = worker_on(scene);

        state
            .request_group(
                &expect,
                SceneCall::CreateGroup {
                    name: "Test".to_owned(),
                    settings: SceneGroupSettings {
                        charter: String::new(),
                        show_in_list: true,
                        insignia_id: Uuid::nil(),
                        membership_fee: 0,
                        open_enrollment: false,
                        allow_publish: false,
                        mature_publish: false,
                    },
                },
                |_| None,
            )
            .expect("a circuit with a scene and a worker admits it");
        assert!(
            settles(
                || reached.lock().unwrap().contains(&"read"),
                Duration::from_secs(5)
            )
            .await,
            "the create is parked in its preliminary read and has written nothing"
        );
        assert_eq!(
            places.held(),
            0,
            "a preliminary read holds no place, which is what makes it cancellable"
        );

        // The circuit goes while the read is still held.
        let GroupRequests { jobs, inflight } =
            state.group_requests.take().expect("the worker is armed");
        drop(jobs);
        drop(answers);

        assert!(
            settles(
                || driver_dropped.load(Ordering::SeqCst),
                Duration::from_secs(5)
            )
            .await,
            "the driver is dropped with the circuit and not waited out across a \
             read that wrote nothing"
        );
        assert_eq!(
            reached.lock().unwrap().as_slice(),
            ["read"],
            "the write was never begun"
        );
        assert_eq!(places.held(), 0, "and no place was taken for it");
        assert_eq!(
            inflight.load(Ordering::SeqCst),
            0,
            "the released request lowers the count, so the figure ends where it began"
        );
    }

    /// Q759's seventh FIX, the review's verification: the shared figure witnessed
    /// with writes held across **several** circuits at once.
    ///
    /// The finding is an aggregate one. Every circuit gets its own worker and its
    /// own in-flight count (`spawn_group_requests`, bounded per circuit by
    /// `client.group-requests` at eight), so a driver waited out per departed
    /// circuit retains one worker and one admitted request each and no figure over
    /// them ever sees their combined total: a busy store could retain one per
    /// circuit that left. The places are that figure.
    ///
    /// Three circuits below ask to write through one budget of two — the `Arc` the
    /// region holds inside its local groups source and clones for every circuit —
    /// with the driver shape `group_bridge.rs` builds: a read that writes nothing,
    /// a shared place taken immediately before the write, the mark, and the write
    /// held inside it. Two are inside the durable write and the third is parked in
    /// front of a place having written nothing. All three circuits then go: the two
    /// inside the write are retained, which is Q759's fifth and sixth FIX unchanged,
    /// and the third is dropped — and its cancelled wait for a place costs the
    /// budget nothing, the two places still held being the two writes. Granting the
    /// first gate gives one place back and the second gives the last.
    #[tokio::test]
    async fn writes_held_across_several_circuits_are_bounded_by_the_shared_places() {
        // One budget for all three, and two places in it.
        let places = Arc::new(CreateWriteSlots::with_total(2));
        // Each circuit's own gate, standing in for the store's own write, its own
        // witness for the driver's going, and its own record of what the driver
        // reached.
        let gates: Vec<Arc<tokio::sync::Semaphore>> = (0..3)
            .map(|_| Arc::new(tokio::sync::Semaphore::new(0)))
            .collect();
        let dropped: Vec<Arc<AtomicBool>> =
            (0..3).map(|_| Arc::new(AtomicBool::new(false))).collect();
        let reached: Vec<Arc<Mutex<Vec<&'static str>>>> =
            (0..3).map(|_| Arc::new(Mutex::new(Vec::new()))).collect();

        // One circuit, put together the way `worker_on` puts one together.
        let circuit = |index: usize| {
            let places = Arc::clone(&places);
            let gate = Arc::clone(&gates[index]);
            let flag = Arc::clone(&dropped[index]);
            let recorded = Arc::clone(&reached[index]);
            let scene: LoginScene = Arc::new(move |_agent, _call| {
                let (parts, parts_rx) =
                    tokio::sync::mpsc::channel::<SceneResult>(GROUP_ANSWER_PARTS);
                let places = Arc::clone(&places);
                let gate = Arc::clone(&gate);
                let flag = Arc::clone(&flag);
                let recorded = Arc::clone(&recorded);
                let (release, hold) = WriteHold::channel();
                let driver = async move {
                    let _dropped = Released::new(flag);
                    // The duplicate-name read and the level gate, which write
                    // nothing and are cancellable.
                    recorded.lock().unwrap().push("read");
                    // One of the region's shared places, taken immediately before
                    // the write with no await between the two.
                    let place = places.take().await.expect("a place is given");
                    release.begin();
                    recorded.lock().unwrap().push("writing");
                    // `GroupsService.cs` 197-212, held inside the write.
                    let _permit = gate.acquire().await;
                    drop(place);
                    release.release();
                    for _ in 0..GROUP_ANSWER_PARTS {
                        if parts.send(Ok(SceneReply::Applied)).await.is_err() {
                            break;
                        }
                    }
                };
                SceneAnswer::parts_holding_writes(driver, parts_rx, hold)
            });
            worker_on(scene)
        };
        // One (339), which is all three circuits ask.
        let create = |name: &'static str| SceneCall::CreateGroup {
            name: name.to_owned(),
            settings: SceneGroupSettings {
                charter: String::new(),
                show_in_list: true,
                insignia_id: Uuid::nil(),
                membership_fee: 0,
                open_enrollment: false,
                allow_publish: false,
                mature_publish: false,
            },
        };

        let (mut first, first_answers, first_expect) = circuit(0);
        let (mut second, second_answers, second_expect) = circuit(1);
        let (mut third, third_answers, third_expect) = circuit(2);

        // The first two circuits ask and are held inside the write, which fills
        // the budget.
        first
            .request_group(&first_expect, create("First"), |_| None)
            .expect("a circuit with a scene and a worker admits it");
        assert!(
            settles(
                || reached[0].lock().unwrap().contains(&"writing"),
                Duration::from_secs(5)
            )
            .await,
            "the first circuit is inside the durable write"
        );
        second
            .request_group(&second_expect, create("Second"), |_| None)
            .expect("a circuit with a scene and a worker admits it");
        assert!(
            settles(
                || reached[1].lock().unwrap().contains(&"writing"),
                Duration::from_secs(5)
            )
            .await,
            "the second circuit is inside the durable write too"
        );
        assert_eq!(places.held(), 2, "the budget is full");

        // The third asks and is parked in front of a place, having written nothing.
        third
            .request_group(&third_expect, create("Third"), |_| None)
            .expect("the queue has room for a third");
        assert!(
            settles(
                || reached[2].lock().unwrap().contains(&"read"),
                Duration::from_secs(5)
            )
            .await,
            "the third circuit reached its preliminary read"
        );
        assert!(
            !reached[2].lock().unwrap().contains(&"writing"),
            "and no place was free for it, so its write has not begun"
        );
        assert_eq!(places.held(), 2, "the budget is still the two writes");

        // All three circuits go, as they do when their serve loops return.
        let GroupRequests {
            jobs: first_jobs,
            inflight: first_count,
        } = first.group_requests.take().expect("the worker is armed");
        let GroupRequests {
            jobs: second_jobs,
            inflight: second_count,
        } = second.group_requests.take().expect("the worker is armed");
        let GroupRequests {
            jobs: third_jobs,
            inflight: third_count,
        } = third.group_requests.take().expect("the worker is armed");
        drop(first_jobs);
        drop(second_jobs);
        drop(third_jobs);
        drop(first_answers);
        drop(second_answers);
        drop(third_answers);

        // The third is dropped: it was waiting for a place and had written nothing.
        // The two inside the write are retained, which is the fifth and sixth FIX
        // and not this one.
        assert!(
            settles(|| dropped[2].load(Ordering::SeqCst), Duration::from_secs(5)).await,
            "the circuit waiting for a place is released and its driver dropped"
        );
        assert!(
            !dropped[0].load(Ordering::SeqCst) && !dropped[1].load(Ordering::SeqCst),
            "the two circuits inside the write are retained across the going"
        );
        assert_eq!(
            places.held(),
            2,
            "the cancelled wait for a place leaked none of the budget"
        );
        assert_eq!(
            third_count.load(Ordering::SeqCst),
            0,
            "the released request lowers the count, so the figure ends where it began"
        );

        // The two writes are finished one at a time, and each gives its place back.
        gates[0].add_permits(1);
        assert!(
            settles(|| places.held() == 1, Duration::from_secs(5)).await,
            "the first write's place is given back when its write returns"
        );
        gates[1].add_permits(1);
        assert!(
            settles(|| places.held() == 0, Duration::from_secs(5)).await,
            "and the second's with it, so the budget ends where it began"
        );
        assert!(
            settles(
                || dropped[0].load(Ordering::SeqCst) && dropped[1].load(Ordering::SeqCst),
                Duration::from_secs(5)
            )
            .await,
            "both retained drivers are let go once their writes are over"
        );
        assert_eq!(
            first_count.load(Ordering::SeqCst),
            0,
            "the first circuit's request is released too"
        );
        assert_eq!(second_count.load(Ordering::SeqCst), 0, "and the second's");
    }

    /// The seven (340) cases whose message the field carries whole: the
    /// success, the module's two refusals, the service's reason, the funds text
    /// the pin cannot reach, and the empty one. `reply-message-past-the-field`
    /// is the eighth and is not comparable — see its own test below.
    const COMPARABLE_REPLIES: [&str; 7] = [
        "reply-created",
        "reply-duplicate-name",
        "reply-level-zero",
        "reply-level-five",
        "reply-insufficient-funds",
        "reply-service-reason",
        "reply-empty-message",
    ];

    /// FIX 1's evidence for the (340): the bytes ferroan queues for each reply
    /// are the bytes `SendCreateGroupReply` (4469-4481) produced from the same
    /// fields. The template marks the packet `Unencoded` (7499), so the
    /// assembly sets no ZEROCODED flag and zero-codes nothing, and the body
    /// compares directly against what the circuit queued.
    #[test]
    fn the_create_reply_is_the_bytes_the_assembly_sends() {
        let recording = group_bytes();
        assert_eq!(
            recording.env, "openmetaverse=1.2.0.0",
            "the recording is not the 1.2.9 assembly's"
        );
        let agent = Uuid::from_u128(0x1111_1111_2222_3333_4444_5555_5555_5555);
        let mut sent = 0;
        for name in COMPARABLE_REPLIES {
            let case = packet(&recording, name);
            assert_eq!(case.uuid("agentid"), agent, "{name}: another agent's reply");
            let mut state = state(agent);
            state
                .send_create_group_reply(
                    &expect(agent),
                    SceneGroupReply {
                        group_id: case.uuid("groupid"),
                        success: case.flag("success"),
                        message: String::from_utf8_lossy(&case.field("message")).into_owned(),
                    },
                )
                .unwrap();
            let payload = &state.pending_task[0];
            assert_eq!(
                payload.bytes.as_slice(),
                case.body(),
                "{name}: the body is not the assembly's"
            );
            assert_eq!(
                case.bytes[0] & 0x80 == 0,
                !matches!(payload.coding, Coding::Zero),
                "{name}: the zero-coded flag and the coding disagree"
            );
            assert_eq!(
                payload.reliable,
                case.bytes[0] & 0x40 != 0,
                "{name}: the reliable flag and the payload disagree"
            );
            sent += 1;
        }
        assert_eq!(sent, COMPARABLE_REPLIES.len());
    }

    /// The (135) the false update raises. `SendAgentAlertMessage` (3232-3244)
    /// with `modal` false and the empty text `UpdateGroupInfo` (955-958) hands
    /// it: the slash rule turns the empty string into "/" and
    /// `Util.StringToBytes256` writes it with its terminator.
    #[test]
    fn the_update_alert_is_the_bytes_the_assembly_sends() {
        let recording = group_bytes();
        let case = packet(&recording, "alert-update-reason");
        let agent = Uuid::from_u128(0x1111_1111_2222_3333_4444_5555_5555_5555);
        assert_eq!(case.uuid("agentid"), agent);
        assert!(
            !case.flag("modal"),
            "the recording is not the non-modal alert"
        );
        let mut state = state(agent);
        state.send_agent_alert(&expect(agent), "", false).unwrap();
        let payload = &state.pending_task[0];
        assert_eq!(
            payload.bytes.as_slice(),
            case.body(),
            "the alert is not the assembly's"
        );
        assert_eq!(payload.reliable, case.bytes[0] & 0x40 != 0);
    }

    /// FIX 2's evidence, and the reason the circuit does not use
    /// [`ferroan_protocol::field_str`] for these two fields: the fifteen rows
    /// `Utils.BytesToString` gives at the edges. The interior NUL and the bytes
    /// after it survive, one trailing NUL is dropped and no more, and a field
    /// that is not UTF-8 decodes lossily to one U+FFFD per undecodable byte.
    #[test]
    fn the_decoder_reads_a_field_the_way_the_handler_reads_it() {
        let recording = group_bytes();
        assert_eq!(
            recording.decoder.len(),
            15,
            "the recording's decoder rows moved: a case was added or dropped"
        );
        for (name, input, out) in &recording.decoder {
            assert_eq!(
                bytes_to_string(input).as_bytes(),
                out.as_slice(),
                "{name}: the decoder is not the assembly's"
            );
        }
        // The three rows the packet cases below reuse, named so a reader can
        // follow the chain from a wire field to a string the bridge is handed.
        for (name, input, out) in &recording.decoder {
            if name == "row-name" || name == "row-charter" || name == "row-charter-nul" {
                assert_eq!(
                    String::from_utf8_lossy(out).as_bytes(),
                    out.as_slice(),
                    "{name}: the recorded reading is not UTF-8"
                );
                assert!(!input.is_empty());
            }
        }
    }

    /// The field's own bound, and the readout it leaves. `GROUP_REPLY_TEXT_MAX`
    /// is the `Variable 1` width the template gives `ReplyData.Message` (7508),
    /// so a text that fits is encoded exactly as the pin does and one that does
    /// not loses its tail on a character boundary under
    /// `client.group-reply-bytes`.
    #[test]
    fn the_reply_text_stops_at_the_field_width_and_reports_it() {
        let before = limit_hits(ferroan_diag::CLIENT_GROUP_REPLY_BYTES, "truncate");
        // The whole field: 254 bytes of text and the terminator.
        let exact = group_reply_text(&"a".repeat(GROUP_REPLY_TEXT_MAX - 1));
        assert_eq!(exact.len(), GROUP_REPLY_TEXT_MAX);
        assert_eq!(exact[GROUP_REPLY_TEXT_MAX - 1], 0);
        // One byte past it, the tail is lost and nothing else changes.
        assert_eq!(group_reply_text(&"a".repeat(GROUP_REPLY_TEXT_MAX)), exact);
        // A NUL ends the text where the pin's copy stops.
        assert_eq!(group_reply_text("abc\0def"), b"abc\0".to_vec());
        // A two-byte character is dropped whole rather than split.
        let wide = format!("{}é", "a".repeat(GROUP_REPLY_TEXT_MAX - 2));
        assert_eq!(group_reply_text(&wide).len(), GROUP_REPLY_TEXT_MAX - 1);
        let fits = format!("{}é", "a".repeat(GROUP_REPLY_TEXT_MAX - 3));
        assert_eq!(group_reply_text(&fits).len(), GROUP_REPLY_TEXT_MAX);
        assert!(
            limit_hits(ferroan_diag::CLIENT_GROUP_REPLY_BYTES, "truncate") > before,
            "the cut left no readout"
        );
    }

    /// TB298 inside a real packet, and Ferroan's departure from it. The
    /// assembly's one-argument `Utils.StringToBytes` is uncapped: 300 characters
    /// go out as 301 bytes and the `Variable 1` count byte wraps to 45. The
    /// circuit cuts at the field's own width and reports it, so the two answers
    /// are held side by side here rather than one being called wrong.
    #[test]
    fn a_reply_past_the_field_is_cut_where_the_pin_overflowed() {
        let recording = group_bytes();
        let case = packet(&recording, "reply-message-past-the-field");
        let text = String::from_utf8_lossy(&case.field("message")).into_owned();
        assert_eq!(text.chars().count(), 300);
        let body = case.body();
        // The four-byte Low message number, the two uuids and the success flag
        // come before the message field's own count byte.
        let count = 4 + 16 + 16 + 1;
        // `Variable 1`'s count is one byte and the assembly wrote 301, so the
        // byte that goes out is that length truncated: 45. TB298 is the
        // truncation, and the truncated byte is what the field really carries.
        let written = text.len() + 1;
        assert_eq!(
            body[count],
            u8::try_from(written % 256).unwrap(),
            "the assembly's count byte is not the length it wrote, truncated"
        );
        let pin = &body[count + 1..];
        assert_eq!(
            pin.len(),
            301,
            "the assembly wrote past the one-byte field's width"
        );
        let ours = group_reply_text(&text);
        assert_eq!(ours.len(), GROUP_REPLY_TEXT_MAX);
        // Ferroan's field is the pin's truncated at the width: the same bytes up
        // to the cut, then the terminator, and none of the overflow.
        assert_eq!(
            &ours[..GROUP_REPLY_TEXT_MAX - 1],
            &pin[..GROUP_REPLY_TEXT_MAX - 1]
        );
        assert_eq!(ours[GROUP_REPLY_TEXT_MAX - 1], 0);
        assert_ne!(
            ours.len(),
            pin.len(),
            "the cut and the overflow agree, so one of them has changed"
        );
    }

    /// The three requests read off the wire the assembly wrote: the recorded
    /// bytes decode, and the `SceneCall` the circuit hands the region carries
    /// the packet's own fields, with the two text fields read the way
    /// `HandleCreateGroupRequest` (12078-12079) reads them and
    /// `HandleUpdateGroupInfo` (12096) reads the charter alone.
    #[tokio::test]
    async fn the_three_requests_carry_what_the_assembly_put_on_the_wire() {
        let recording = group_bytes();
        let agent = Uuid::from_u128(0x1111_1111_2222_3333_4444_5555_5555_5555);
        for (name, id) in [
            ("create-request-basic", CreateGroupRequest::ID),
            ("create-request-empty-texts", CreateGroupRequest::ID),
            ("create-request-utf8-texts", CreateGroupRequest::ID),
        ] {
            let case = packet(&recording, name);
            assert_eq!(case.uuid("agentid"), agent);
            let request = decode::<CreateGroupRequest>(case, id);
            let (mut state, mut rx, _bridges) = armed(agent);
            state
                .request_group_create(&expect(agent), &request)
                .unwrap();
            match rx
                .recv()
                .await
                .expect("the circuit asked the region nothing")
            {
                SceneCall::CreateGroup {
                    name: read,
                    settings,
                } => {
                    assert_eq!(
                        read,
                        match name {
                            "create-request-utf8-texts" => "Grüße",
                            "create-request-empty-texts" => "",
                            _ => "Test Group",
                        },
                        "{name}: the name is not what the handler reads"
                    );
                    assert_eq!(
                        settings.charter,
                        match name {
                            "create-request-utf8-texts" => "Ünicode çharter",
                            "create-request-empty-texts" => "",
                            _ => "A charter for the group",
                        },
                        "{name}: the charter is not what the handler reads"
                    );
                    if name == "create-request-utf8-texts" {
                        // `Variable 1` and `Variable 2` count bytes, not
                        // characters. The name is five characters and seven bytes
                        // of UTF-8, the charter fifteen and seventeen, and the
                        // packet counts each past its terminator: eight, then a
                        // little-endian eighteen.
                        assert_eq!((read.chars().count(), read.len()), (5, 7));
                        assert_eq!(
                            (settings.charter.chars().count(), settings.charter.len()),
                            (15, 17)
                        );
                        assert_eq!(
                            case.body()[36],
                            8,
                            "the name's count is not its byte length"
                        );
                        assert_eq!(
                            case.body()[45],
                            0x12,
                            "the charter's count is not its byte length"
                        );
                        assert_eq!(
                            case.body()[46],
                            0x00,
                            "the charter's count is not little-endian"
                        );
                    }
                    assert_settings(case, &settings);
                }
                other => panic!("{name}: the circuit sent {other:?}"),
            }
        }
        for name in ["update-request-basic", "update-request-empty-charter"] {
            let case = packet(&recording, name);
            let request = decode::<UpdateGroupInfo>(case, UpdateGroupInfo::ID);
            let (mut state, mut rx, _bridges) = armed(agent);
            state
                .request_group_update(&expect(agent), &request)
                .unwrap();
            match rx
                .recv()
                .await
                .expect("the circuit asked the region nothing")
            {
                SceneCall::UpdateGroupInfo { group, settings } => {
                    assert_eq!(group, case.uuid("groupid"), "{name}: the group moved");
                    assert_eq!(
                        settings.charter,
                        if name == "update-request-empty-charter" {
                            ""
                        } else {
                            "An updated charter"
                        },
                        "{name}: the charter is not what the handler reads"
                    );
                    assert_settings(case, &settings);
                }
                other => panic!("{name}: the circuit sent {other:?}"),
            }
        }
        for name in [
            "accept-notices-on",
            "accept-notices-off",
            "accept-notices-on-list-off",
        ] {
            let case = packet(&recording, name);
            let request = decode::<SetGroupAcceptNotices>(case, SetGroupAcceptNotices::ID);
            let (mut state, mut rx, _bridges) = armed(agent);
            state
                .request_group_accept_notices(&expect(agent), &request)
                .unwrap();
            match rx
                .recv()
                .await
                .expect("the circuit asked the region nothing")
            {
                SceneCall::SetGroupAcceptNotices {
                    group,
                    accept_notices,
                    list_in_profile,
                } => {
                    assert_eq!(group, case.uuid("groupid"), "{name}: the group moved");
                    assert_eq!(accept_notices, case.flag("acceptnotices"), "{name}");
                    assert_eq!(list_in_profile, case.flag("listinprofile"), "{name}");
                }
                other => panic!("{name}: the circuit sent {other:?}"),
            }
        }
    }

    /// The seven fields both `GroupData` blocks carry past the one each has
    /// alone, read off the recording's own input lines.
    fn assert_settings(case: &GroupPacket, settings: &SceneGroupSettings) {
        assert_eq!(settings.show_in_list, case.flag("showinlist"));
        assert_eq!(settings.insignia_id, case.uuid("insignia"));
        assert_eq!(
            settings.membership_fee,
            case.input("fee").parse::<i32>().expect("a signed fee")
        );
        assert_eq!(settings.open_enrollment, case.flag("openenrollment"));
        assert_eq!(settings.allow_publish, case.flag("allowpublish"));
        assert_eq!(settings.mature_publish, case.flag("maturepublish"));
    }

    /// One recorded packet decoded through the message number the assembly
    /// wrote, so a case that is not the packet its name claims reddens here.
    fn decode<M: ferroan_protocol::Msg>(case: &GroupPacket, id: MsgId) -> M {
        let body = case.body();
        let (found, len) =
            MsgId::decode(body).expect("the recorded packet carries no message number");
        assert_eq!(
            found, id,
            "{}: the message number is not the case's",
            case.name
        );
        M::decode(&body[len..]).expect("the recorded body does not decode")
    }

    /// A circuit the region has not armed: no login scene and no request
    /// channel, so all three requests answer `Ok` and post nothing. This is the
    /// shipped region's shape — `GroupsClient::default` registers no connector,
    /// and a circuit that never saw `UseCircuitCode`'s scene has neither field.
    #[tokio::test]
    async fn a_circuit_the_region_has_not_armed_sends_nothing() {
        let recording = group_bytes();
        let agent = Uuid::from_u128(0x1111_1111_2222_3333_4444_5555_5555_5555);
        let mut state = state(agent);
        assert!(state.login_scene.is_none());
        assert!(state.group_requests.is_none());
        let create = decode::<CreateGroupRequest>(
            packet(&recording, "create-request-basic"),
            CreateGroupRequest::ID,
        );
        let update = decode::<UpdateGroupInfo>(
            packet(&recording, "update-request-basic"),
            UpdateGroupInfo::ID,
        );
        let notices = decode::<SetGroupAcceptNotices>(
            packet(&recording, "accept-notices-on"),
            SetGroupAcceptNotices::ID,
        );
        state.request_group_create(&expect(agent), &create).unwrap();
        state.request_group_update(&expect(agent), &update).unwrap();
        state
            .request_group_accept_notices(&expect(agent), &notices)
            .unwrap();
        assert!(
            state.pending_task.is_empty(),
            "an unarmed circuit posted a packet"
        );
    }

    /// The interior NUL through the whole door, and the reason the recording
    /// grew its two `*-interior-nul` cases.
    ///
    /// Every other recorded request ends its `Name` or `Charter` with a single
    /// trailing NUL, because `Utils.StringToBytes` cannot carry an interior one,
    /// so for those inputs `bytes_to_string` and `field_str` answer identically
    /// and swapping the two decoders leaves the suite green. The `bs` rows pin
    /// the decoder function alone; these two cases put an interior NUL on the
    /// wire and require the reading past it to reach the region through
    /// `request_group_create` and `request_group_update`, which is what
    /// `HandleCreateGroupRequest` (12078-12079) and `HandleUpdateGroupInfo`
    /// (12096) do with `Utils.BytesToString`.
    #[tokio::test]
    async fn an_interior_nul_reaches_the_region_past_the_first_one() {
        let recording = group_bytes();
        let agent = Uuid::from_u128(0x1111_1111_2222_3333_4444_5555_5555_5555);
        // The two readings `Utils.BytesToString` gives: one trailing NUL
        // dropped, the interior one and the bytes behind it kept. `field_str`,
        // which is `Util.CleanString`'s cut, would answer `"Test"` and `"A"`.
        let name = "Test\0Group";
        let charter = "A\0charter";

        let case = packet(&recording, "create-request-interior-nul");
        // The recording's own `in=` is the text the oracle fed, and the datagram
        // carries it past one terminator. A NUL inside the field with bytes
        // behind it is what separates this case from `abc-nul`.
        assert_eq!(case.field("name"), name.as_bytes());
        assert_eq!(case.field("charter"), charter.as_bytes());
        let request = decode::<CreateGroupRequest>(case, CreateGroupRequest::ID);
        // Ferroan's packet decoder kept both fields whole, terminator included,
        // so the bytes are on the wire and not an artefact of the input line.
        assert_eq!(request.group_data.name, format!("{name}\0").into_bytes());
        assert_eq!(
            request.group_data.charter,
            format!("{charter}\0").into_bytes()
        );
        let (mut state, mut rx, _bridges) = armed(agent);
        state
            .request_group_create(&expect(agent), &request)
            .unwrap();
        match rx
            .recv()
            .await
            .expect("the circuit asked the region nothing")
        {
            SceneCall::CreateGroup {
                name: read,
                settings,
            } => {
                assert_eq!(read, name, "the name stopped at the first NUL");
                assert_eq!(
                    settings.charter, charter,
                    "the charter stopped at the first NUL"
                );
                assert_settings(case, &settings);
            }
            other => panic!("the circuit sent {other:?}"),
        }

        let case = packet(&recording, "update-request-interior-nul");
        assert_eq!(case.field("charter"), charter.as_bytes());
        let request = decode::<UpdateGroupInfo>(case, UpdateGroupInfo::ID);
        assert_eq!(
            request.group_data.charter,
            format!("{charter}\0").into_bytes()
        );
        let (mut state, mut rx, _bridges) = armed(agent);
        state
            .request_group_update(&expect(agent), &request)
            .unwrap();
        match rx
            .recv()
            .await
            .expect("the circuit asked the region nothing")
        {
            SceneCall::UpdateGroupInfo { group, settings } => {
                assert_eq!(group, case.uuid("groupid"), "the update moved its group");
                assert_eq!(
                    settings.charter, charter,
                    "the charter stopped at the first NUL"
                );
                assert_settings(case, &settings);
            }
            other => panic!("the circuit sent {other:?}"),
        }
    }

    /// One armed circuit on a real UDP socket, for the two tests below.
    ///
    /// `circuit.rs`'s `the_three_parcel_ownership_packets_post_with_the_groups_module`
    /// and `circuit_profiles.rs`'s
    /// `a_generic_message_leaves_as_the_reply_its_method_asks_for` run one this
    /// way. The harness is a dozen lines and is repeated rather than exposed,
    /// which keeps these two tests beside the recording they read; the agent and
    /// session are the recording's own, because `valid_packet_ids` requires the
    /// circuit's to agree with the packet's.
    struct Rig {
        addr: SocketAddr,
        sock: UdpSocket,
        serving: tokio::task::JoinHandle<Result<(), CircuitError>>,
    }

    fn rig_agent() -> Uuid {
        Uuid::from_u128(0x1111_1111_2222_3333_4444_5555_5555_5555)
    }

    fn rig_session() -> Uuid {
        Uuid::from_u128(0x6666_6666_7777_8888_9999_aaaa_aaaa_aaaa)
    }

    /// `answer` is the region: handed every post, it answers it. The circuit is
    /// armed with the groups module registered and left to serve until it logs
    /// out, and the handshake is waited for so the first recorded packet is not
    /// racing the circuit's start.
    async fn rig(answer: impl Fn(SceneCall) -> SceneResult + Send + Sync + 'static) -> Rig {
        rig_answer(move |call| answer(call).into()).await
    }

    /// [`rig`] for a region that answers in something other than a finished
    /// result: a create that took answers in three parts (Q759 FIX 2) and the
    /// test for that order has to hand the worker a driver and a channel, which
    /// [`SceneResult`] cannot carry.
    async fn rig_answer(answer: impl Fn(SceneCall) -> SceneAnswer + Send + Sync + 'static) -> Rig {
        let server = CircuitServer::bind().await.unwrap();
        server.set_login_scene(Arc::new(move |_agent, call| answer(call)));
        server.set_groups_module(true);
        let addr = server.local_addr().unwrap();
        let expect = CircuitExpect {
            agent_id: rig_agent(),
            session_id: rig_session(),
            generation: Uuid::nil(),
            circuit_code: 42,
            region_id: Uuid::nil(),
        };
        let serving = server.clone();
        let handle =
            tokio::spawn(async move { serving.serve_one(expect, Duration::from_secs(30)).await });
        let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let mut code = UseCircuitCode::default();
        code.circuit_code.code = expect.circuit_code;
        code.circuit_code.id = expect.agent_id;
        code.circuit_code.session_id = expect.session_id;
        send(&sock, addr, 1, &code, true).await;
        let mut buf = [0u8; 4096];
        let start = Instant::now();
        let mut seen = false;
        while start.elapsed() < Duration::from_secs(5) && !seen {
            seen = recv(&sock, &mut buf, Duration::from_millis(100))
                .await
                .is_some_and(|packet| packet.id == RegionHandshake::ID);
        }
        assert!(seen, "the handshake never arrived");
        Rig {
            addr,
            sock,
            serving: handle,
        }
    }

    async fn send<M: Msg>(sock: &UdpSocket, to: SocketAddr, seq: u32, message: &M, reliable: bool) {
        let mut bytes = Vec::new();
        build_packet(message, seq, reliable, false, &[], &mut bytes).unwrap();
        sock.send_to(&bytes, to).await.unwrap();
    }

    async fn recv(sock: &UdpSocket, buf: &mut [u8], budget: Duration) -> Option<IncomingPacket> {
        let Ok(Ok((len, _))) = tokio::time::timeout(budget, sock.recv_from(buf)).await else {
            return None;
        };
        parse_packet(&buf[..len]).ok()
    }

    /// The recording's own datagram on the wire, with the header's sequence set
    /// to `seq` and its ZEROCODED flag cleared.
    ///
    /// The body is the assembly's `ToBytes()` output byte for byte and is not
    /// touched. The flag is: the oracle sets it from the template's `Zerocoded`
    /// mark without coding the body, because the coding happens later in
    /// `LLUDPServer.ZeroEncode` and the package's `ToBytes()` does not run it,
    /// and `parse_packet` zero-decodes a datagram the flag marks. A viewer that
    /// zero-coded this packet would put the same body on the wire and Ferroan
    /// would zero-decode it back to these bytes, so clearing the flag replays
    /// the recording's body and not the coding step the recording never made.
    async fn replay(sock: &UdpSocket, to: SocketAddr, case: &GroupPacket, seq: u32) {
        let mut bytes = case.bytes.clone();
        bytes[1..5].copy_from_slice(&seq.to_be_bytes());
        bytes[0] &= !ferroan_protocol::PacketFlags::ZEROCODED;
        sock.send_to(&bytes, to).await.unwrap();
    }

    /// The recording's body with its message number taken off, the form an
    /// arrival carries: `IncomingPacket` keeps the number and the body apart.
    fn recorded_body(case: &GroupPacket) -> (MsgId, Vec<u8>) {
        let (id, len) = MsgId::decode(case.body()).expect("a recorded body with no number");
        (id, case.body()[len..].to_vec())
    }

    /// Every packet the socket delivers inside `budget`, in arrival order, with
    /// the circuit's resends removed. The circuit resends an unacked reliable
    /// packet once its hundred milliseconds have passed and this viewer never
    /// acks, so one packet can arrive several times; a resend carries the
    /// sequence the first delivery carried.
    async fn arrivals(
        rig: &Rig,
        buf: &mut [u8],
        budget: Duration,
        seen: &mut Vec<(MsgId, u32)>,
    ) -> Vec<IncomingPacket> {
        arrivals_until(rig, buf, budget, seen, |_| false).await
    }

    /// [`arrivals`], stopping as soon as `stop` holds for what has arrived, so
    /// the budget is a bound and not a wait.
    ///
    /// A create that took answers in three parts (Q759 FIX 2) and its test has
    /// to show the (340) reached the viewer *while the region was still held*.
    /// Reading a whole window instead would hide that fact behind the packets the
    /// remaining parts produced, and the order alone would still come out right.
    async fn arrivals_until(
        rig: &Rig,
        buf: &mut [u8],
        budget: Duration,
        seen: &mut Vec<(MsgId, u32)>,
        stop: impl Fn(&[IncomingPacket]) -> bool,
    ) -> Vec<IncomingPacket> {
        let mut found = Vec::new();
        let start = Instant::now();
        while start.elapsed() < budget && !stop(&found) {
            let Some(packet) = recv(&rig.sock, buf, Duration::from_millis(100)).await else {
                continue;
            };
            if seen.contains(&(packet.id, packet.sequence)) {
                continue;
            }
            seen.push((packet.id, packet.sequence));
            found.push(packet);
        }
        found
    }

    /// Closes the circuit the way every other serve-loop test does, so the
    /// spawned `serve_one` ends inside the test and not on its timeout.
    async fn close(rig: Rig, seq: u32) {
        let mut logout = LogoutRequest::default();
        logout.agent_data.agent_id = rig_agent();
        logout.agent_data.session_id = rig_session();
        send(&rig.sock, rig.addr, seq, &logout, true).await;
        let mut buf = [0u8; 4096];
        let start = Instant::now();
        let mut seen = false;
        while start.elapsed() < Duration::from_secs(5) && !seen {
            seen = recv(&rig.sock, &mut buf, Duration::from_millis(100))
                .await
                .is_some_and(|packet| packet.id == LogoutReply::ID);
        }
        assert!(seen, "the logout reply never arrived");
        rig.serving.await.unwrap().unwrap();
    }

    /// The founder's group data `GroupsService` leaves a create with: the group
    /// just created stored as the agent's active one (`GroupsService.cs`
    /// 997-1001) and the Owners row's title (`GroupsModule.cs` 208, which 212
    /// returns without changing the membership 211 stored). The row's numbers
    /// are not what either test below compares; the order and the two ids are.
    fn founder(group: Uuid) -> SceneGroupUpdate {
        SceneGroupUpdate {
            agent_data: SceneAgentData {
                first_name: "Test".to_owned(),
                last_name: "Viewer".to_owned(),
                group_title: "Owner of Test Group".to_owned(),
                group_name: "Test Group".to_owned(),
                active_group_id: group,
                group_powers: 0,
            },
            title: "Owner of Test Group".to_owned(),
            memberships: vec![SceneGroupMembership {
                group_id: group,
                group_name: "Test Group".to_owned(),
                group_powers: 0,
                accept_notices: true,
                group_insignia_id: Uuid::nil(),
                contribution: 0,
                list_in_profile: true,
                // As in the row builder above: the founder's row comes out of
                // `GroupsModule.CreateGroup` and the (389) reads no title from
                // it, so there is nothing here to record.
                group_title: String::new(),
            }],
        }
    }

    /// The 339 through the serve loop, and the order
    /// `GroupsModule.CreateGroup` (1013-1016) produces: the 340 first, then the
    /// founder's group data — `SendCreateGroupReply` at 1013 and
    /// `SendAgentGroupDataUpdate` at 1016, inside the `!groupID.IsZero()`
    /// branch.
    ///
    /// Q759's second FIX is what makes those three leave as three parts, and the
    /// region's driver is stood in for here by a real one
    /// ([`founder_create`]): the 340 is pushed, the driver is then held on a
    /// barrier the test opens from outside — standing in for the account read the
    /// review held open at `GroupsModule.cs` 1627 — and the other two parts are
    /// pushed after it. So this test shows the 340 reaching the viewer *while the
    /// region was still held*, which the old shape could not: with one result
    /// carrying all three, nothing left the circuit until the last read was
    /// done, and the order alone came out the same either way.
    ///
    /// This is the test the two sender-level ones are not.
    /// `the_create_reply_is_the_bytes_the_assembly_sends` calls
    /// `send_create_group_reply` directly and
    /// `the_three_requests_carry_what_the_assembly_put_on_the_wire` stops at the
    /// `SceneCall`, so before this test nothing drove the serve loop's
    /// `GroupRequest::Create` arm: deleting the arm's body, or the
    /// `CreateGroupRequest` arm that posts the call, left the suite green.
    /// The inbound datagram is the recording's `create-request-basic` and the
    /// 340 that comes back is the recording's `reply-created`, so the loop —
    /// packet in, decoder, bridge, serve loop, packet out — is one recorded path
    /// and not a Ferroan round trip.
    #[tokio::test]
    async fn a_create_that_took_leaves_the_reply_before_the_group_data() {
        let recording = group_bytes();
        let created = Uuid::from_u128(0x1234_5678_1234_5678_1234_5678_1234_5678);
        let asked = Arc::new(Mutex::new(Vec::new()));
        let seen_asked = Arc::clone(&asked);
        let barrier = Arc::new(tokio::sync::Barrier::new(2));
        let seen_barrier = Arc::clone(&barrier);
        let rig = rig_answer(move |call| match call {
            SceneCall::CreateGroup { name, .. } => {
                seen_asked
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .push(name);
                founder_create(created, Arc::clone(&seen_barrier))
            }
            _ => SceneAnswer::Ready(Ok(SceneReply::Missing)),
        })
        .await;

        let case = packet(&recording, "create-request-basic");
        replay(&rig.sock, rig.addr, case, 2).await;
        let mut buf = [0u8; 4096];
        let mut seen: Vec<(MsgId, u32)> = Vec::new();
        // The three a create that took raises, taken out of everything else the
        // circuit sends inside the window. A packet that is not one of them says
        // nothing about this order, and indexing the whole list would let one
        // that arrived in front of the 340 answer for it. The window stops at the
        // 340 rather than running out, so what follows it is read after the
        // barrier opens and not mixed in with what arrived before.
        let raised: Vec<IncomingPacket> =
            arrivals_until(&rig, &mut buf, Duration::from_secs(2), &mut seen, |found| {
                found.iter().any(|packet| packet.id == CreateGroupReply::ID)
            })
            .await
            .into_iter()
            .filter(|packet| {
                packet.id == CreateGroupReply::ID
                    || packet.id == AgentDataUpdate::ID
                    || packet.id == AgentGroupDataUpdate::ID
            })
            .collect();
        let order: Vec<MsgId> = raised.iter().map(|packet| packet.id).collect();
        assert_eq!(
            order,
            [CreateGroupReply::ID],
            "the reply did not leave on its own while the region was still held: \
             {order:?}"
        );

        // The barrier opens, the driver runs to its end, and the two later parts
        // follow it.
        barrier.wait().await;
        let rest: Vec<IncomingPacket> = arrivals(&rig, &mut buf, Duration::from_secs(2), &mut seen)
            .await
            .into_iter()
            .filter(|packet| {
                packet.id == AgentDataUpdate::ID || packet.id == AgentGroupDataUpdate::ID
            })
            .collect();
        let order: Vec<MsgId> = rest.iter().map(|packet| packet.id).collect();
        assert_eq!(
            order,
            [AgentDataUpdate::ID, AgentGroupDataUpdate::ID],
            "the group data did not leave in the order 1640-1649 and 1552 produce: \
             {rest:?}"
        );

        // The region was asked with the name the recording's packet carries. The
        // clone keeps the guard inside this statement.
        let asked: Vec<String> = asked
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone();
        assert_eq!(asked, ["Test Group"], "the create was not posted");

        // And the 340 is the assembly's, field for field.
        let (id, body) = recorded_body(packet(&recording, "reply-created"));
        let reply = &raised[0];
        assert_eq!(reply.id, id, "the first packet is not the (340)");
        assert_eq!(reply.body, body, "the (340) is not the assembly's");
        let decoded: CreateGroupReply = reply.decode().expect("the (340) does not decode");
        assert_eq!(decoded.agent_data.agent_id, rig_agent());
        assert_eq!(decoded.reply_data.group_id, created);
        assert!(decoded.reply_data.success);

        // The 387 carries the group the create made as the agent's active one,
        // and the 389 its one membership row.
        let update: AgentDataUpdate = rest[0].decode().expect("the 387 does not decode");
        assert_eq!(update.agent_data.active_group_id, created);
        assert_eq!(field_str(&update.agent_data.group_name), "Test Group");
        let members: AgentGroupDataUpdate = rest[1].decode().expect("the 389 does not decode");
        assert_eq!(members.group_data.len(), 1, "the founder's row is missing");
        assert_eq!(members.group_data[0].group_id, created);

        close(rig, 3).await;
    }

    /// A create that took, answered the way `GroupsModule.CreateGroup` answers
    /// it: the (340) at 1013, then a hold standing in for the account read the
    /// review held open at 1627, then the 387 and the title at 1640-1649, then
    /// the rows at 1552.
    ///
    /// `barrier` is that hold, and the test holds the other side of it, so the
    /// two later parts cannot be produced before the test has read the first. A
    /// barrier and not a notification: the test reads a window of up to two
    /// seconds before opening it, and a notification sent to a waiter that has
    /// not registered yet is lost.
    fn founder_create(group: Uuid, barrier: Arc<tokio::sync::Barrier>) -> SceneAnswer {
        let (parts, rx) = tokio::sync::mpsc::channel(GROUP_ANSWER_PARTS);
        let founder = founder(group);
        let driver = async move {
            // `GroupsModule.cs` 1013: the reply, and before any read below it.
            // Each send is awaited: an unawaited one is a future dropped on the
            // floor, and the driver then runs to its end without having pushed
            // anything, which closes the channel and leaves the worker nothing
            // to forward.
            let _ = parts
                .send(Ok(SceneReply::CreateGroup(SceneGroupReply {
                    group_id: group,
                    success: true,
                    message: "Group created successfully".to_owned(),
                })))
                .await;
            // 1627, `SendDataUpdate`'s `GetUserAccount`. Nothing here is the
            // viewer's to wait for, which is what FIX 2 is about.
            barrier.wait().await;
            let SceneGroupUpdate {
                agent_data,
                title,
                memberships,
            } = founder;
            // 1640-1649.
            let _ = parts
                .send(Ok(SceneReply::CreateGroupAgentData(agent_data, title)))
                .await;
            // 1552-1555.
            let _ = parts
                .send(Ok(SceneReply::CreateGroupMemberships(memberships)))
                .await;
        };
        SceneAnswer::parts(driver, rx)
    }

    /// A false update leaves the one 135 and no group packet at all.
    /// `GroupsModule.UpdateGroupInfo` (949-958) alerts at 957 and sends nothing
    /// on either return, so an update that took queues nothing and a refused one
    /// queues the alert whose text the slash rule (3237-3238) turns into "/".
    ///
    /// The serve loop's `GroupRequest::Update` arm is the only place that alert
    /// is produced from a packet, and before this test nothing reached it:
    /// `the_update_alert_is_the_bytes_the_assembly_sends` calls
    /// `send_agent_alert` directly. Deleting the arm, or the `UpdateGroupInfo`
    /// arm that posts the call, left the suite green.
    #[tokio::test]
    async fn a_false_update_leaves_one_alert_and_no_group_packet() {
        let recording = group_bytes();
        let asked = Arc::new(Mutex::new(Vec::new()));
        let seen_asked = Arc::clone(&asked);
        let rig = rig(move |call| {
            if let SceneCall::UpdateGroupInfo { group, .. } = call {
                seen_asked
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .push(group);
            }
            // The empty text both connectors leave the out `reason` with
            // (`GroupsServiceRemoteConnectorModule.cs` 171-179).
            Ok(SceneReply::UpdateGroup(String::new()))
        })
        .await;

        let case = packet(&recording, "update-request-basic");
        replay(&rig.sock, rig.addr, case, 2).await;
        let mut buf = [0u8; 4096];
        let mut seen: Vec<(MsgId, u32)> = Vec::new();
        let packets = arrivals(&rig, &mut buf, Duration::from_secs(2), &mut seen).await;

        let asked: Vec<Uuid> = asked
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone();
        assert_eq!(
            asked,
            [Uuid::from_u128(0x1234_5678_1234_5678_1234_5678_1234_5678)],
            "the update was not posted"
        );

        let (id, body) = recorded_body(packet(&recording, "alert-update-reason"));
        let alerts: Vec<&IncomingPacket> = packets
            .iter()
            .filter(|packet| packet.id == AgentAlertMessage::ID)
            .collect();
        assert_eq!(alerts.len(), 1, "the false update left {packets:?}");
        assert_eq!(alerts[0].id, id);
        assert_eq!(alerts[0].body, body, "the (135) is not the assembly's");
        for packet in &packets {
            assert!(
                packet.id != CreateGroupReply::ID
                    && packet.id != AgentDataUpdate::ID
                    && packet.id != AgentGroupDataUpdate::ID,
                "an update sends no group packet: {:?}",
                packet.id
            );
        }

        close(rig, 3).await;
    }

    /// The (367) recording `tools/group-members-oracle` took from the pinned
    /// C#'s own send path: each case's incoming (366) in wire hex, the member
    /// rows the stub module answered `GroupMembersRequest` with, the module
    /// calls it made, and every (367) that went out — header included, and the
    /// body zero-coded the way `LLUDPServer.ZeroEncode` codes it
    /// (`Harness.Wire`, 451-464).
    fn members_recording() -> &'static serde_json::Value {
        static RECORDING: OnceLock<serde_json::Value> = OnceLock::new();
        RECORDING.get_or_init(|| {
            serde_json::from_str(include_str!(
                "../../../fixtures/group-members/observations.json"
            ))
            .expect("fixtures/group-members/observations.json")
        })
    }

    /// One recorded text field. The pin's `Member.OnlineStatus` and
    /// `Member.Title` are C# strings and are null on its own path, and
    /// [`SceneGroupMember`] carries a `String` because the null and the empty
    /// reach the same bytes: [`string_to_bytes`] splits at the first NUL, so the
    /// recording's `nul-title` case — a string of one NUL — lands on the empty
    /// array too and all three answer the same 94-byte packet. The empty text is
    /// that one spelling.
    fn text(field: Option<&serde_json::Value>) -> String {
        match field {
            None | Some(serde_json::Value::Null) => String::new(),
            Some(value) => value.as_str().expect("a recorded text field").to_owned(),
        }
    }

    /// The member rows one recorded case answers, as the region's
    /// [`group_members`](ferroan_region::group_bridge) bridge hands them on.
    fn member_rows(case: &serde_json::Value) -> Vec<SceneGroupMember> {
        case["members"]
            .as_array()
            .expect("members")
            .iter()
            .map(|row| SceneGroupMember {
                agent_id: row["agent_id"]
                    .as_str()
                    .expect("agent_id")
                    .parse()
                    .expect("a recorded uuid"),
                contribution: i32::try_from(row["contribution"].as_i64().expect("contribution"))
                    .expect("a contribution the template's S32 holds"),
                online_status: text(row.get("online_status")),
                agent_powers: row["agent_powers"]
                    .as_str()
                    .expect("agent_powers")
                    .parse()
                    .expect("powers the template's U64 holds"),
                title: text(row.get("title")),
                is_owner: row["is_owner"].as_bool().expect("is_owner"),
            })
            .collect()
    }

    /// The (367) is the only thing a viewer sees of a member list, so every one
    /// of the fifteen recorded cases is replayed through
    /// [`State::send_group_members`] and the whole datagram compared with the
    /// bytes the pin's send path wrote. Four claims are compared separately from
    /// the bytes, because each is a claim the row makes in words and a byte
    /// difference would not say which one broke: the number of packets, which is
    /// the "blocks of 25" and is witnessed by `exactly-25`, `twenty-six` and
    /// `fifty-one`; the block count the list cuts to; `GroupData.MemberCount`,
    /// which is the **whole** list's length and not the block's (11967); and the
    /// packet's own `Length`, which is the header plus the **uncoded** message
    /// and so is not the datagram's size — zero-coding shrinks the datagram and
    /// leaves the packet's length alone, which is why `one-member`'s recorded 113
    /// is not its 89-byte wire form.
    ///
    /// The group and request ids are decoded out of each case's own recorded
    /// (366) and not read off the recording's top-level ids, so a reply that
    /// echoed the wrong one cannot pass. `no-module` and `no-members` answer no
    /// packet at all, because 11952's `while (indx < memberCount)` never runs;
    /// the two are told apart nowhere in the circuit, the module's absence being
    /// the region's answer and reaching this function as an empty list.
    #[tokio::test]
    async fn every_recorded_packet_case_leaves_as_the_pins_datagram() {
        let recording = members_recording();
        let cases = recording["packet_cases"].as_array().expect("packet_cases");
        assert_eq!(
            cases.len(),
            15,
            "the recording is not the size this documents"
        );
        let agent: Uuid = recording["agent"]
            .as_str()
            .expect("agent")
            .parse()
            .expect("a recorded uuid");
        for case in cases {
            let name = case["case"].as_str().expect("case");
            let wire = unhex(name, case["in"].as_str().expect("in"));
            let request_packet = packet::parse_packet(&wire).unwrap_or_else(|error| {
                panic!("case {name}: the recorded 366 does not parse: {error}")
            });
            assert_eq!(request_packet.id, GroupMembersRequest::ID, "case {name}");
            let request = request_packet
                .decode::<GroupMembersRequest>()
                .unwrap_or_else(|error| panic!("case {name}: the 366 does not decode: {error}"));

            let members = member_rows(case);
            let total = i32::try_from(members.len()).unwrap_or(i32::MAX);
            let mut state = state(agent);
            state
                .send_group_members(
                    &expect(agent),
                    request.group_data.group_id,
                    request.group_data.request_id,
                    members.clone(),
                )
                .unwrap();

            let sent = case["sent"].as_array().expect("sent");
            assert_eq!(
                state.pending_task.len(),
                sent.len(),
                "case {name}: the packets that went out are not the number the pin sent"
            );
            assert_eq!(
                sent.len(),
                members.chunks(super::super::GROUP_MEMBERS_BLOCK).count(),
                "case {name}: the list is not cut into blocks of 25 (11954-11956)"
            );
            for (queued, recorded) in state.pending_task.iter().zip(sent) {
                let mut datagram = Vec::new();
                packet::build_raw(
                    &queued.bytes,
                    queued.coding == Coding::Zero,
                    0,
                    queued.reliable,
                    false,
                    &[],
                    &mut datagram,
                );
                let want = unhex(name, recorded["bytes"].as_str().expect("bytes"));
                assert_eq!(
                    datagram, want,
                    "case {name}: the 367 is not the bytes the pin sent"
                );
                assert_eq!(
                    recorded["name"].as_str(),
                    Some("GroupMembersReply"),
                    "case {name}: the pin did not send a 367"
                );
                assert_eq!(
                    recorded["length"].as_u64(),
                    Some((packet::HEADER_SIZE + queued.bytes.len()) as u64),
                    "case {name}: the packet's own length is not the header plus the uncoded message"
                );
                let parsed = packet::parse_packet(&datagram).unwrap_or_else(|error| {
                    panic!("case {name}: the datagram does not parse: {error}")
                });
                assert_eq!(parsed.id, GroupMembersReply::ID, "case {name}");
                let reply = parsed
                    .decode::<GroupMembersReply>()
                    .unwrap_or_else(|error| {
                        panic!("case {name}: the 367 does not decode: {error}")
                    });
                assert_eq!(
                    reply.group_data.member_count, total,
                    "case {name}: MemberCount is not the whole list's length (11967)"
                );
            }
        }
    }

    /// The (372) and (374) recording `tools/group-members-oracle` took from the
    /// pinned C#'s own send path (Q763, row P5.25): each case's incoming (371) or
    /// (373) in wire hex, the rows the stub module answered with, the module calls
    /// it made, and every reply that went out — header included, and the body
    /// coded the way `LLUDPServer.ZeroEncode` codes it (`Harness.Wire`,
    /// 451-464). Both replies are declared `Unencoded` in the message template
    /// where the (367) is `Zerocoded`, so a recorded packet's `length` is its
    /// datagram's size here and was not there.
    fn roles_recording() -> &'static serde_json::Value {
        static RECORDING: OnceLock<serde_json::Value> = OnceLock::new();
        RECORDING.get_or_init(|| {
            serde_json::from_str(include_str!("../../../fixtures/group-roles/roles.json"))
                .expect("fixtures/group-roles/roles.json")
        })
    }

    /// The role rows one recorded case answers, as the region's
    /// [`group_role_data`](ferroan_region::group_bridge) bridge hands them on.
    /// Every text field is ASCII in the recording, so the 255 and 1024 the pin's
    /// two `StringToBytes` calls name narrow the same way here as they narrow
    /// there whether the cap counts characters or bytes; a non-ASCII field would
    /// be the one place the two rules could part and is not a case of this row.
    fn role_rows(case: &serde_json::Value) -> Vec<SceneGroupRole> {
        case["roles"]
            .as_array()
            .expect("roles")
            .iter()
            .map(|row| SceneGroupRole {
                role_id: row["role_id"]
                    .as_str()
                    .expect("role_id")
                    .parse()
                    .expect("a recorded uuid"),
                name: text(row.get("name")),
                title: text(row.get("title")),
                description: text(row.get("description")),
                powers: row["powers"]
                    .as_str()
                    .expect("powers")
                    .parse()
                    .expect("powers the template's U64 holds"),
                members: i32::try_from(row["members"].as_i64().expect("members"))
                    .expect("a member count the template's S32 holds"),
            })
            .collect()
    }

    /// The (role, member) pairs one recorded case answers, narrowed as the
    /// region's bridge narrows them. The `nil-member` case is the one that says
    /// why the narrowing is here and not in the recording: the pin's importer
    /// keeps only the parsed uuid of a stored principal text, and this row is
    /// handed uuids already.
    fn pair_rows(case: &serde_json::Value) -> Vec<SceneGroupRoleMember> {
        case["pairs"]
            .as_array()
            .expect("pairs")
            .iter()
            .map(|row| SceneGroupRoleMember {
                role_id: row["role_id"]
                    .as_str()
                    .expect("role_id")
                    .parse()
                    .expect("a recorded uuid"),
                member_id: row["member_id"]
                    .as_str()
                    .expect("member_id")
                    .parse()
                    .expect("a recorded uuid"),
            })
            .collect()
    }

    /// The whole datagram one queued packet would put on the wire, built the way
    /// the serve loop builds it.
    fn datagram_of(queued: &super::super::Payload) -> Vec<u8> {
        let mut datagram = Vec::new();
        packet::build_raw(
            &queued.bytes,
            queued.coding == Coding::Zero,
            0,
            queued.reliable,
            false,
            &[],
            &mut datagram,
        );
        datagram
    }

    /// Both recorded doors replayed: every case's rows go through
    /// [`State::send_group_role_data`] or [`State::send_group_role_members`] —
    /// whichever the case's own recorded request names, so a label in the fixture
    /// cannot choose the door — and every queued packet is compared with the bytes
    /// the pin's send path wrote.
    ///
    /// Four claims are compared separately from the bytes, because each is a claim
    /// the row makes in words and a byte difference would not say which one broke:
    /// the number of packets, which for the (372) is always one and for the (374)
    /// is the list cut into blocks of 32; `RoleCount` (12003) and `TotalPairs`
    /// (12049), each the **whole** list's length and not the block's; the echoed
    /// `GroupID` and `RequestID`, which the request's own recorded bytes carry and
    /// not the recording's top-level ids; and the packet's own `Length`.
    ///
    /// `no-module-roles` and `no-module-pairs` answer no packet, because the region
    /// answers [`SceneReply::Missing`] for a circuit with no connector and that
    /// posts nothing; `no-roles` answers one packet with `RoleCount` zero and
    /// `no-pairs` answers none, which is the asymmetry between 12021's
    /// unconditional `OutPacket` and 12036's `while`.
    #[tokio::test]
    async fn every_recorded_role_case_leaves_as_the_pins_datagram() {
        let recording = roles_recording();
        let cases = recording["role_cases"].as_array().expect("role_cases");
        assert_eq!(
            cases.len(),
            25,
            "the recording is not the size this documents"
        );
        let agent: Uuid = recording["agent"]
            .as_str()
            .expect("agent")
            .parse()
            .expect("a recorded uuid");
        let mut doors = [0usize; 2];
        for case in cases {
            let name = case["case"].as_str().expect("case");
            let wire = unhex(name, case["in"].as_str().expect("in"));
            let request_packet = packet::parse_packet(&wire).unwrap_or_else(|error| {
                panic!("case {name}: the recorded request does not parse: {error}")
            });
            let sent = case["sent"].as_array().expect("sent");
            // The pin's two null-module returns — 11989-11990 and 12026-12027 —
            // send nothing at all, and the module's absence is the **region's**
            // answer and not this circuit's: Ferroan's bridge answers those two
            // posts with `SceneReply::Missing`, which
            // `a_region_with_no_connector_answers_missing_for_the_two_role_requests`
            // in `group_bridge.rs` witnesses, and the serve loop turns that into
            // no call into this file at all. So the two rows carrying
            // `module: false` are replayed as the circuit meets them — with no
            // packet — and the assertion below is the witness that the recording
            // holds no bytes for them either. A (372) is sent whatever the list
            // holds, so an empty role list is **not** one of these two rows: it is
            // `no-roles`, and it queues the one packet 12021 builds outside the
            // loop with `RoleCount` zero.
            if case["module"].as_bool() == Some(false) {
                if request_packet.id == GroupRoleDataRequest::ID {
                    doors[0] += 1;
                } else {
                    doors[1] += 1;
                }
                assert!(
                    sent.is_empty(),
                    "case {name}: the pin sent a packet with no groups module registered"
                );
                continue;
            }
            let mut state = state(agent);
            if request_packet.id == GroupRoleDataRequest::ID {
                doors[0] += 1;
                let request = request_packet
                    .decode::<GroupRoleDataRequest>()
                    .unwrap_or_else(|error| {
                        panic!("case {name}: the 371 does not decode: {error}")
                    });
                let roles = role_rows(case);
                state
                    .send_group_role_data(
                        &expect(agent),
                        request.group_data.group_id,
                        request.group_data.request_id,
                        roles.clone(),
                    )
                    .unwrap();
                assert_eq!(
                    state.pending_task.len(),
                    sent.len(),
                    "case {name}: the packets that went out are not the number the pin sent"
                );
                let total = i32::try_from(roles.len()).unwrap_or(i32::MAX);
                for (queued, recorded) in state.pending_task.iter().zip(sent) {
                    let datagram = datagram_of(queued);
                    let want = unhex(name, recorded["bytes"].as_str().expect("bytes"));
                    assert_eq!(
                        datagram, want,
                        "case {name}: the 372 is not the bytes the pin sent"
                    );
                    assert_eq!(
                        recorded["name"].as_str(),
                        Some("GroupRoleDataReply"),
                        "case {name}: the pin did not send a 372"
                    );
                    assert_eq!(
                        recorded["length"].as_u64(),
                        Some((packet::HEADER_SIZE + queued.bytes.len()) as u64),
                        "case {name}: the packet's own length is not the header plus the message"
                    );
                    let parsed = packet::parse_packet(&datagram).unwrap_or_else(|error| {
                        panic!("case {name}: the datagram does not parse: {error}")
                    });
                    assert_eq!(parsed.id, GroupRoleDataReply::ID, "case {name}");
                    let reply = parsed
                        .decode::<GroupRoleDataReply>()
                        .unwrap_or_else(|error| {
                            panic!("case {name}: the 372 does not decode: {error}")
                        });
                    assert_eq!(
                        reply.agent_data.agent_id, agent,
                        "case {name}: the 372 does not name the requester (11995)"
                    );
                    assert_eq!(
                        reply.group_data.group_id, request.group_data.group_id,
                        "case {name}: the 372 does not echo the request's group (11998)"
                    );
                    assert_eq!(
                        reply.group_data.request_id, request.group_data.request_id,
                        "case {name}: the 372 does not echo the request's id (11999)"
                    );
                    assert_eq!(
                        reply.group_data.role_count, total,
                        "case {name}: RoleCount is not the whole list's length (12003)"
                    );
                    assert_eq!(
                        reply.role_data.len(),
                        roles.len(),
                        "case {name}: the list is not one block per role (12004)"
                    );
                    for (block, role) in reply.role_data.iter().zip(&roles) {
                        assert_eq!(block.role_id, role.role_id, "case {name}: a role's id");
                        assert_eq!(
                            block.name,
                            string_to_bytes(&role.name, 255),
                            "case {name}: a role's name is not StringToBytes256 of the row (12012)"
                        );
                        assert_eq!(
                            block.title,
                            string_to_bytes(&role.title, 255),
                            "case {name}: a role's title is not StringToBytes256 of the row (12013)"
                        );
                        assert_eq!(
                            block.description,
                            string_to_bytes(&role.description, 1024),
                            "case {name}: a role's description is not StringToBytes1024 of the row (12014)"
                        );
                        assert_eq!(block.powers, role.powers, "case {name}: a role's powers");
                        assert_eq!(
                            block.members, role.members as u32,
                            "case {name}: Members is (uint)d.Members and not a clamp (12016)"
                        );
                    }
                }
            } else {
                doors[1] += 1;
                assert_eq!(
                    request_packet.id,
                    GroupRoleMembersRequest::ID,
                    "case {name}: the recorded request is neither door"
                );
                let request = request_packet
                    .decode::<GroupRoleMembersRequest>()
                    .unwrap_or_else(|error| {
                        panic!("case {name}: the 373 does not decode: {error}")
                    });
                let pairs = pair_rows(case);
                state
                    .send_group_role_members(
                        &expect(agent),
                        request.group_data.group_id,
                        request.group_data.request_id,
                        pairs.clone(),
                    )
                    .unwrap();
                assert_eq!(
                    state.pending_task.len(),
                    sent.len(),
                    "case {name}: the packets that went out are not the number the pin sent"
                );
                assert_eq!(
                    sent.len(),
                    pairs.chunks(super::super::GROUP_ROLE_MEMBERS_BLOCK).count(),
                    "case {name}: the list is not cut into blocks of 32 (12039-12040)"
                );
                let total = i32::try_from(pairs.len()).unwrap_or(i32::MAX);
                let mut seen = Vec::new();
                for (queued, recorded) in state.pending_task.iter().zip(sent) {
                    let datagram = datagram_of(queued);
                    let want = unhex(name, recorded["bytes"].as_str().expect("bytes"));
                    assert_eq!(
                        datagram, want,
                        "case {name}: the 374 is not the bytes the pin sent"
                    );
                    assert_eq!(
                        recorded["name"].as_str(),
                        Some("GroupRoleMembersReply"),
                        "case {name}: the pin did not send a 374"
                    );
                    assert_eq!(
                        recorded["length"].as_u64(),
                        Some((packet::HEADER_SIZE + queued.bytes.len()) as u64),
                        "case {name}: the packet's own length is not the header plus the message"
                    );
                    let parsed = packet::parse_packet(&datagram).unwrap_or_else(|error| {
                        panic!("case {name}: the datagram does not parse: {error}")
                    });
                    assert_eq!(parsed.id, GroupRoleMembersReply::ID, "case {name}");
                    let reply = parsed
                        .decode::<GroupRoleMembersReply>()
                        .unwrap_or_else(|error| {
                            panic!("case {name}: the 374 does not decode: {error}")
                        });
                    assert_eq!(
                        reply.agent_data.agent_id, agent,
                        "case {name}: the 374 does not name the requester (12043)"
                    );
                    assert_eq!(
                        reply.agent_data.group_id, request.group_data.group_id,
                        "case {name}: the 374 does not echo the request's group (12046)"
                    );
                    assert_eq!(
                        reply.agent_data.request_id, request.group_data.request_id,
                        "case {name}: the 374 does not echo the request's id (12047)"
                    );
                    assert_eq!(
                        reply.agent_data.total_pairs, total as u32,
                        "case {name}: TotalPairs is not the whole list's length (12049)"
                    );
                    assert!(
                        !reply.member_data.is_empty(),
                        "case {name}: an empty block went out"
                    );
                    for pair in &reply.member_data {
                        seen.push((pair.role_id, pair.member_id));
                    }
                }
                let want: Vec<(Uuid, Uuid)> = pairs
                    .iter()
                    .map(|pair| (pair.role_id, pair.member_id))
                    .collect();
                assert_eq!(
                    seen, want,
                    "case {name}: the pairs are not the list, in order, across every packet"
                );
            }
        }
        assert_eq!(
            doors,
            [14, 11],
            "the recording is not the two doors this documents"
        );
    }
}
