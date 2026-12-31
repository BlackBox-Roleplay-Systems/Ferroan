// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The circuit's groups bridge (Q758, row P5.24a; Q762, row P5.24b; Q763, row
//! P5.25): the seven group requests a viewer posts — the (368) activate, the
//! (237) names, the (366) members, the (371) role data, the (373) role members,
//! the (375) titles and the (351) profile — each one spawned off the circuit's own
//! loop and answered on a bounded channel the serve loop reads, the packets those
//! answers turn into, and the one caps event the (368)'s membership rows leave as
//! while the viewing agent's event queue is open. C# registers all seven async
//! (`LLClientView.cs` 8534, 8680-8683 and 8684-8685) and runs them on the client's
//! `m_asyncPacketProcess` job queue, so the loop keeps answering pings, resends,
//! ACKs and `AgentUpdate`s while the group service is asked; this file is that
//! half of the shape, and [`super::State::request_agent_data_update`] — Q745's
//! (386) bridge — is the one it copies.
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
    /// One group request bridge (Q758), the [`Self::request_agent_data_update`]
    /// shape for the 368, 237, 366, 375 and 351: a spawned task that never
    /// touches this circuit's loop, the in-flight count against
    /// [`MAX_GROUP_REQUESTS`], and the finished answer back on the bounded
    /// channel the serve loop reads. C# registers all five async
    /// (`LLClientView.cs` 8534 and 8680-8683) and runs them on the client's
    /// `m_asyncPacketProcess` job queue, so the loop keeps answering pings,
    /// resends, ACKs and `AgentUpdate`s while the group service is asked. The
    /// same-agent check the four packets with an `AgentData` block need already
    /// ran: `valid_packet_ids` is generated from the template for every message
    /// whose block carries both ids, as it is for these, and a 237 carries no
    /// ids at all and the pin checks none (`LLClientView.cs` 8967-8981 reads the
    /// module and the presence, not the packet's agent).
    ///
    /// `answer` turns the region's reply into the packets the serve loop queues;
    /// a [`SceneReply::Missing`] — the shipped configuration's unregistered
    /// groups module — maps to no answer at all and sends nothing.
    fn request_group(
        &mut self,
        expect: &CircuitExpect,
        call: SceneCall,
        answer: impl FnOnce(SceneResult) -> Option<GroupRequest> + Send + 'static,
    ) -> Result<(), CircuitError> {
        let Some(scene) = self.login_scene.clone() else {
            return Ok(());
        };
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
        let agent = expect.agent_id;
        tokio::spawn(async move {
            // A closed circuit is not answered for; its serve loop has gone.
            if !group.tx.is_closed()
                && let Some(request) = answer(scene(agent, call).reply().await)
            {
                match group.tx.try_send(request) {
                    Ok(()) => {}
                    // The serve loop has stopped draining the channel.
                    Err(mpsc::error::TrySendError::Full(_)) => {
                        ferroan_diag::drop_bound(
                            ferroan_diag::CLIENT_GROUP_REQUESTS,
                            Kind::Hard,
                            MAX_GROUP_REQUESTS as u64,
                            MAX_GROUP_REQUESTS as u64 + 1,
                            "groups",
                        );
                    }
                    Err(mpsc::error::TrySendError::Closed(_)) => {}
                }
            }
            group.inflight.fetch_sub(1, Ordering::AcqRel);
        });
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

    /// `HandleGroupProfileRequest` (`LLClientView.cs` 11881-11939): the
    /// ten-second rule is this circuit's own state, read and written here
    /// before the bridge is spawned, as the pin reads and writes it in its
    /// handler. The two writes sit together with no await between them, so
    /// unlike the pin's job queue — which can run two of a client's handlers on
    /// two threads — a second request for the same group inside the window is
    /// always suppressed.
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
    /// 254 characters where the pin's own length byte is still honest — and a row
    /// past that could not be compared at all, the pin writing its whole payload
    /// under a wrapped length. [TB471](../../../docs/tranquillity-bugs/tb471-a-role-description-longer-than-its-one-length-byte.md)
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
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::caps::CapsRegistry;
    use ferroan_llsd::to_xml_builder;
    use ferroan_protocol::MsgId;
    use ferroan_protocol::msgs::{
        AgentGroupDataUpdate, GroupMembersReply, GroupMembersRequest, GroupRoleDataReply,
        GroupRoleDataRequest, GroupRoleMembersReply, GroupRoleMembersRequest,
    };
    use ferroan_protocol::packet;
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
