// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The circuit's groups bridge (Q758, row P5.24a): the four group requests a
//! viewer posts — the (368) activate, the (237) names, the (375) titles and the
//! (351) profile — each one spawned off the circuit's own loop and answered on a
//! bounded channel the serve loop reads, and the packets those answers turn
//! into. C# registers all four async (`LLClientView.cs` 8534 and 8680-8683) and
//! runs them on the client's `m_asyncPacketProcess` job queue, so the loop keeps
//! answering pings, resends, ACKs and `AgentUpdate`s while the group service is
//! asked; this file is that half of the shape, and
//! [`super::State::request_agent_data_update`] — Q745's (386) bridge — is the
//! one it copies.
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
//! and the profile's quiet window is [`GROUP_PROFILE_QUIET`] and [`GROUP_PROFILE_REWIND`].

use super::*;

impl State {
    /// One group request bridge (Q758), the [`Self::request_agent_data_update`]
    /// shape for the 368, 237, 375 and 351: a spawned task that never touches
    /// this circuit's loop, the in-flight count against [`MAX_GROUP_REQUESTS`],
    /// and the finished answer back on the bounded channel the serve loop reads.
    /// C# registers all four async (`LLClientView.cs` 8534 and 8680-8683) and
    /// runs them on the client's `m_asyncPacketProcess` job queue, so the loop
    /// keeps answering pings, resends, ACKs and `AgentUpdate`s while the group
    /// service is asked. The same-agent check the three packets with an
    /// `AgentData` block need already ran: `valid_packet_ids` is generated from
    /// the template for every message whose block carries both ids, as it is for
    /// these, and a 237 carries no ids at all and the pin checks none
    /// (`LLClientView.cs` 8967-8981 reads the module and the presence, not the
    /// packet's agent).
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
    /// (4216-4247): the rows as packet 389. The 387 goes out first, from
    /// [`Self::send_agent_data_update`], and the frame post between the two
    /// happens in the select arm that receives the answer.
    ///
    /// The pin's first branch — the event queue's `AgentGroupDataUpdate` LLSD
    /// event (`EventQueueGetHandlers.cs` 307-348), taken while
    /// `Scene.RequestModuleInterface<IEventQueue>()` is not null — has no
    /// Ferroan counterpart on this path. The region makes no event-queue module
    /// lookup for groups; the caps registry's per-viewer queue serves the cap
    /// routes and the light-share refresh, and `enqueue_for` answers `Closed`
    /// for a viewer whose seed was never fetched, so the two branches would not
    /// agree on one client the way the pin's single region-module test does.
    /// `docs/found/Q758.md` records the difference and the report lists it as
    /// open.
    pub(super) fn send_group_memberships(
        &mut self,
        expect: &CircuitExpect,
        memberships: Vec<SceneGroupMembership>,
    ) -> Result<(), CircuitError> {
        let mut reply = AgentGroupDataUpdate::default();
        reply.agent_data.agent_id = expect.agent_id;
        for row in memberships {
            reply.group_data.push(agent_group_data_update::GroupData {
                group_id: row.group_id,
                group_powers: row.group_powers,
                accept_notices: row.accept_notices,
                group_insignia_id: row.group_insignia_id,
                contribution: row.contribution,
                // `Util.StringToBytes256` at 4243.
                group_name: string_to_bytes(&row.group_name, 255),
            });
        }
        if let Err(error) = self.enqueue_task(&reply)
            && !matches!(error, CircuitError::TooLarge)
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
            if let Err(error) = self.enqueue_task(&reply)
                && !matches!(error, CircuitError::TooLarge)
            {
                return Err(error);
            }
        }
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
        if let Err(error) = self.enqueue_task(&reply)
            && !matches!(error, CircuitError::TooLarge)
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
