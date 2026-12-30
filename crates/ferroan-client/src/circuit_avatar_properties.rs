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
//     (SendAvatarProperties 3380-3397, SendAvatarInterestsReply 13422-13436,
//       HandleAvatarPropertiesRequest 9060-9064, and the async registration at
//       8542 over m_asyncPacketProcess at 555)
//   Source/OpenSim.Region.CoreModules/Avatar/UserProfiles/UserProfileModule.cs
//     (RequestAvatarProperties 1629, its NPC arm 1647-1655)
//   Source/OpenSim.Framework/Util.cs (2880, 2913)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The two replies are written field for field in the pin's order and through
// its two `StringToBytes` widths — `StringToBytes1024` for `AboutText` (3387),
// `StringToBytes256` for the arm's other three strings, `BornOn`, `FLAboutText`
// and `ProfileURL` (3388, 3390 and 3394) — and the one-argument
// `Utils.StringToBytes` for the (172)'s three texts (13430, 13432 and 13433)
// and, in the arm, for the membership literal (1651), which reaches the packet
// as a byte array (3389) and is cut by nothing. The one-argument overload caps
// nothing and its whole shape is [TB298](../../../docs/tranquillity-bugs/tb298-utils-stringtobytes-in-its.md),
// captured at a second call site by
// [TB354](../../../docs/tranquillity-bugs/tb354-tb298s-shape-at-a-second-call-site.md)
// and recorded at `fixtures/dialog-bytes/dialog-bytes.txt`; `Util.cs`'s two
// methods above are thin wrappers over libopenmetaverse's and are not where that
// rule is read. What is Ferroan's own — the four-per-circuit cap, the spawn and
// the channel — is in [`MAX_AVATAR_PROPERTIES`]'s doc and in
// [docs/limits/client.avatar-properties.md](../../../docs/limits/client.avatar-properties.md).
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The circuit's avatar-properties bridge (Q885, row P5.47d): the viewer's (169)
//! for a bot, spawned off the circuit's own loop and answered on a bounded
//! channel the serve loop reads, and the two packets that answer turns into —
//! the (171) properties and the (172) interests.
//!
//! C# registers the (169) async (`LLClientView.cs` 8542,
//! `new(HandleAvatarPropertiesRequest, true)`) and
//! `ProcessPacketMethod` (777-791) puts the whole handler on the client's
//! `m_asyncPacketProcess` engine (555), so the loop keeps answering pings,
//! resends, ACKs and `AgentUpdate`s while the request is answered; this file is
//! that half of the shape, and [`super::circuit_groups`] is the one it copies.
//! It is not [`super::AsyncEngine`]'s queue, and the difference is where the
//! answer comes from: the (169) is registered on the pin's same engine as the
//! (261) methods, but `RequestAvatarProperties`'s NPC arm (1647-1655) reads three
//! fields off a presence this region holds and calls no service, so there is no
//! call whose ordering with a classifieds POST matters.
//!
//! The arm's eleven fixed arguments live here and not in the frame, because
//! they are literals of the arm and not of the bot: the six of the (171) — the
//! membership text, the other text, the flags, the two zero ids and the empty
//! profile URL — and the five of the (172), two zero masks and three texts. The
//! frame answers with the three that are the bot's — `profileAbout`,
//! `Born` and `profileImage` — and
//! [`super::SceneReply::NpcProfile`] carries them.
//!
//! Both packets go to the circuit that posted the (169). The arm's two sends take
//! `remoteClient`, the client that asked, and the serve loop's arm is the only
//! place that knows it, so a request that arrived on another circuit is never
//! answered from here.

use super::*;

use ferroan_protocol::string_to_bytes_uncapped;

impl State {
    /// `HandleAvatarPropertiesRequest` (`LLClientView.cs` 9060-9064) posted to the
    /// frame: a spawned task that never touches this circuit's loop, the
    /// in-flight count against [`MAX_AVATAR_PROPERTIES`], and the finished answer
    /// back on the bounded channel the serve loop reads. [`Self::request_group`]
    /// carried this same shape until Q759's first FIX gave the seven group
    /// requests one worker per circuit instead of one task per request, so the
    /// two agree on the channel and no longer on the task.
    ///
    /// The handler reads the packet's `AgentData.AvatarID` and nothing else, so
    /// that id is the whole of the post and the `AgentID` beside it is left to
    /// the same-agent check the decode chain already ran. A [`SceneReply::Missing`]
    /// — every id the NPC arm does not answer — maps to no answer at all and sends
    /// nothing, which is the pin's fall-through past 1655 to the profile-service
    /// cache and Ferroan's nothing on this route.
    pub(super) fn request_avatar_properties(
        &mut self,
        expect: &CircuitExpect,
        request: &AvatarPropertiesRequest,
    ) -> Result<(), CircuitError> {
        let Some(scene) = self.login_scene.clone() else {
            return Ok(());
        };
        let Some(bridges) = self.avatar_properties.clone() else {
            return Ok(());
        };
        let waiting = bridges.inflight.fetch_add(1, Ordering::AcqRel);
        if waiting >= MAX_AVATAR_PROPERTIES {
            bridges.inflight.fetch_sub(1, Ordering::AcqRel);
            ferroan_diag::drop_bound(
                ferroan_diag::CLIENT_AVATAR_PROPERTIES,
                Kind::Hard,
                MAX_AVATAR_PROPERTIES as u64,
                waiting as u64 + 1,
                "avatar-properties",
            );
            return Ok(());
        }
        let agent = expect.agent_id;
        let target = request.agent_data.avatar_id;
        tokio::spawn(async move {
            // A closed circuit is not answered for; its serve loop has gone.
            if !bridges.tx.is_closed()
                && let Some(answer) = Self::npc_avatar_answer(
                    scene(agent, SceneCall::AvatarProperties { target })
                        .reply()
                        .await,
                )
            {
                match bridges.tx.try_send(answer) {
                    Ok(()) => {}
                    // The serve loop has stopped draining the channel.
                    Err(mpsc::error::TrySendError::Full(_)) => {
                        ferroan_diag::drop_bound(
                            ferroan_diag::CLIENT_AVATAR_PROPERTIES,
                            Kind::Hard,
                            MAX_AVATAR_PROPERTIES as u64,
                            MAX_AVATAR_PROPERTIES as u64 + 1,
                            "avatar-properties",
                        );
                    }
                    Err(mpsc::error::TrySendError::Closed(_)) => {}
                }
            }
            bridges.inflight.fetch_sub(1, Ordering::AcqRel);
        });
        Ok(())
    }

    /// The arm's answer, or nothing: [`SceneReply::Missing`] is the pin's
    /// fall-through past 1655 and posts no packet, as Q758's four group requests
    /// map theirs.
    fn npc_avatar_answer(result: SceneResult) -> Option<AvatarPropertiesAnswer> {
        match result {
            Ok(SceneReply::NpcProfile {
                target,
                about,
                born,
                image,
            }) => Some(AvatarPropertiesAnswer::NpcProfile {
                target,
                about,
                born,
                image,
            }),
            _ => None,
        }
    }

    /// The pair the arm raises (`UserProfileModule.cs` 1650-1654), with the
    /// outbound room for both reserved before either packet is queued. This is
    /// the serve loop's one door onto the two builders below, and the only place
    /// the reservation can live: it has to be taken before the first append,
    /// because the second append is what would otherwise push the queue past the
    /// room the first one measured.
    ///
    /// [`Self::request_avatar_properties`] gives its in-flight slot back the
    /// moment the answer lands on the channel, so by the time the serve loop
    /// reads an answer the request holds no bridge and the
    /// `client.avatar-properties` cap says nothing about it. What follows is two
    /// appends to `pending_task`, which [`State::enqueue_task`] makes with no
    /// capacity check, and the only thing that removes from that queue is
    /// `drain_task` — which holds while the unacked feed is past `ACK_STALL` and
    /// while the task throttle refuses. A viewer that stops acknowledging, or a
    /// throttle starved by heavier traffic, would therefore let finished profile
    /// answers accumulate without bound, two packets per (169) it was asked.
    ///
    /// So the pair reserves the reliable window's own headroom first, the measure
    /// `take_avatar_packets` and `take_entity_updates` already take before they
    /// queue: `MAX_UNACKED` less the task queue and the unacked feed. Two slots
    /// are [`NPC_PROFILE_PAIR`], the pair's width, and the reservation is
    /// all-or-nothing — a half pair would leave the viewer with a (171) and no
    /// (172), which the pin's two sends in a row never produce. A refusal drops
    /// the pair under `client.avatar-properties-outbound`
    /// ([docs/limits/client.avatar-properties-outbound.md](../../../docs/limits/client.avatar-properties-outbound.md))
    /// and the (169) goes unanswered, which is the shape the pin's own drops have
    /// from the viewer: a (171) the window cannot carry is no better than no
    /// (171). C# has no queue on this path to bound — `OutPacket`
    /// (`LLClientView.cs` 12928-12971) hands the packet to
    /// `LLUDPServer.SendPacket` (687-709) on the calling thread — so `pending_task`
    /// is Ferroan's and the figure is Ferroan's.
    pub(super) fn send_npc_avatar_profile(
        &mut self,
        expect: &CircuitExpect,
        target: Uuid,
        about: String,
        born: String,
        image: Uuid,
    ) -> Result<(), CircuitError> {
        let room = MAX_UNACKED.saturating_sub(self.pending_task.len() + self.unacked.len());
        if room < NPC_PROFILE_PAIR {
            ferroan_diag::drop_bound(
                ferroan_diag::CLIENT_AVATAR_PROPERTIES_OUTBOUND,
                Kind::Hard,
                NPC_PROFILE_PAIR as u64,
                room as u64,
                "avatar-properties",
            );
            return Ok(());
        }
        self.send_npc_avatar_properties(expect, target, about, born, image)?;
        self.send_npc_avatar_interests(expect, target)
    }

    /// `LLClientView.SendAvatarProperties` (3380-3397), the (171) the NPC arm
    /// (`UserProfileModule.cs` 1650-1652) raises, written field for field in the
    /// pin's order. Queued by [`Self::send_npc_avatar_profile`] and by nothing
    /// else, so that the room for the pair is measured before this append.
    ///
    /// `AgentID` is the viewer's own (3385) and `AvatarID` the asked-about bot's
    /// (3386) — not the other way round, and not the requester's for the bot's.
    /// `AboutText` is the bot's own text through `Util.StringToBytes1024` (3387),
    /// which is `Utils.StringToBytes(str, 1024)` at `Util.cs` 2913; `BornOn` is
    /// the birth text through `StringToBytes256` (3388) at `Util.cs` 2880.
    /// `CharterMember` is the arm's literal and reaches the packet as the byte
    /// array `Utils.StringToBytes("Non Player Character (NPC)")` built at
    /// `UserProfileModule.cs` 1651, so it goes through the **one-argument**
    /// overload and is cut by nothing (3389). `FLAboutText` is the arm's second
    /// literal through `StringToBytes256` (3390), `Flags` the arm's `0x10`
    /// (3391), `FLImageID` and `PartnerID` the arm's `UUID.Zero` (3392, 3395),
    /// `ImageID` the bot's own picture (3393), and `ProfileURL` the arm's empty
    /// string through `StringToBytes256` (3394), which is no bytes at all.
    ///
    /// Only `about` is outside input, and it is bounded twice over: `NPCAvatar`'s
    /// setter (`NPCAvatar.cs` 101-111) already cut it to the first 255 UTF-16 code
    /// units, which is at most 765 UTF-8 bytes — three per code unit, the width
    /// `crates/ferroan-scene/src/npc.rs`'s own bound already records — and
    /// `string_to_bytes`'s 1024 holds that whole with room for the terminator.
    /// `born` is `born_text` of an instant and holds fewer than 40 bytes by
    /// construction, and the other three texts are literals of the arm; none of
    /// the four can reach a width the packet does not carry, so none reports a cut
    /// and none needs a limit id.
    fn send_npc_avatar_properties(
        &mut self,
        expect: &CircuitExpect,
        target: Uuid,
        about: String,
        born: String,
        image: Uuid,
    ) -> Result<(), CircuitError> {
        let mut reply = AvatarPropertiesReply::default();
        reply.agent_data.agent_id = expect.agent_id;
        reply.agent_data.avatar_id = target;
        reply.properties_data = avatar_properties_reply::PropertiesData {
            image_id: image,
            fl_image_id: Uuid::nil(),
            partner_id: Uuid::nil(),
            // `Util.StringToBytes1024` (3387) and `Util.cs` 2913.
            about_text: string_to_bytes(&about, 1024),
            // `Util.StringToBytes256` (3390) and `Util.cs` 2880.
            fl_about_text: string_to_bytes(NPC_FL_ABOUT, 255),
            born_on: string_to_bytes(&born, 255),
            profile_url: string_to_bytes(NPC_PROFILE_URL, 255),
            // The arm's own array (`UserProfileModule.cs` 1651), through the
            // one-argument overload and cut by nothing (3389).
            charter_member: string_to_bytes_uncapped(NPC_MEMBERSHIP),
            flags: NPC_FLAGS,
        };
        if let Err(error) = self.enqueue_task(&reply)
            && !matches!(error, CircuitError::TooLarge)
        {
            return Err(error);
        }
        Ok(())
    }

    /// `LLClientView.SendAvatarInterestsReply` (13422-13436), the (172) the NPC
    /// arm raises at `UserProfileModule.cs` 1653-1654, and the one packet of the
    /// two whose every field is a literal: the arm passes `0`, `""`, `0`,
    /// `"Getting into trouble"` and `"Droidspeak"`, and nothing about the bot
    /// reaches it.
    ///
    /// `AgentID` is the viewer's own (13426) and `AvatarID` the asked-about bot's
    /// (13427). The three texts go through the **one-argument**
    /// `Utils.StringToBytes`, which caps nothing (13430, 13432, 13433) — the shape
    /// [TB298](../../../docs/tranquillity-bugs/tb298-utils-stringtobytes-in-its.md)
    /// records and TB354 captured at a second call site — and all three are
    /// literals here, so the missing cap bounds nothing this row can send.
    /// `WantToMask` and `SkillsMask` are the arm's two zeros (13429, 13431).
    /// Queued by [`Self::send_npc_avatar_profile`] and by nothing else, as the
    /// (171) is.
    fn send_npc_avatar_interests(
        &mut self,
        expect: &CircuitExpect,
        target: Uuid,
    ) -> Result<(), CircuitError> {
        let mut reply = AvatarInterestsReply::default();
        reply.agent_data.agent_id = expect.agent_id;
        reply.agent_data.avatar_id = target;
        reply.properties_data = avatar_interests_reply::PropertiesData {
            want_to_mask: 0,
            want_to_text: string_to_bytes_uncapped(NPC_WANT_TO),
            skills_mask: 0,
            skills_text: string_to_bytes_uncapped(NPC_SKILLS),
            languages_text: string_to_bytes_uncapped(NPC_LANGUAGES),
        };
        if let Err(error) = self.enqueue_task(&reply)
            && !matches!(error, CircuitError::TooLarge)
        {
            return Err(error);
        }
        Ok(())
    }
}

/// The arm's eleven fixed literals, seven of them named here. The eleven are what
/// `UserProfileModule.RequestAvatarProperties`'s NPC arm passes to the two senders
/// (`UserProfileModule.cs` 1650-1654) and that
/// [`State::send_npc_avatar_profile`] writes through its two builders. The other
/// four are the two zero ids and the two zero masks, each written
/// where its own packet takes it and needing no name. They are the arm's and not
/// the bot's: the same eleven go out for every bot the arm answers, and the four
/// scenarios of `fixtures/profiles/botprofile.json` that answer each carry all
/// eleven unchanged beside the three fields that do differ.
///
/// `NPC_MEMBERSHIP` is the `charter_member` byte array the arm builds at 1651 and
/// hands to `SendAvatarProperties` as its `membershipType`; `NPC_FLAGS` is the
/// arm's `0x10` at the same line; and the other five are strings each sender
/// cuts, or does not cut, on its own rule.
const NPC_MEMBERSHIP: &str = "Non Player Character (NPC)";
const NPC_FL_ABOUT: &str = "NPCs have no life";
const NPC_FLAGS: u32 = 0x10;
const NPC_PROFILE_URL: &str = "";
const NPC_WANT_TO: &str = "";
const NPC_SKILLS: &str = "Getting into trouble";
const NPC_LANGUAGES: &str = "Droidspeak";
/// The width of the pair [`State::send_npc_avatar_profile`] reserves, and its
/// bound: two packets, the (171) and the (172), which are the whole of what
/// `UserProfileModule.RequestAvatarProperties`'s NPC arm raises
/// (`UserProfileModule.cs` 1650-1654). The room it reserves out of is the
/// reliable window's own headroom — `MAX_UNACKED` less the task queue and the
/// unacked feed, the measure `take_avatar_packets` and `take_entity_updates`
/// take — so this is a reservation on an existing bound and not a queue of its
/// own, and the refusal it leaves under
/// `client.avatar-properties-outbound`
/// ([docs/limits/client.avatar-properties-outbound.md](../../../docs/limits/client.avatar-properties-outbound.md))
/// reports the window's free slots against it. Two and not more: the reservation
/// reserves the room the arm needs and no room for traffic that never came.
const NPC_PROFILE_PAIR: usize = 2;

#[cfg(test)]
mod tests {
    use super::*;

    use ferroan_protocol::{MsgId, packet::PacketFlags};

    /// The framing every recorded packet carries: the hex of the whole datagram
    /// the pin's sender wrote, in both forms, each with the length
    /// `SendPacketFinal` reported for it.
    #[derive(Debug, serde::Deserialize)]
    struct Framing {
        #[serde(rename = "type")]
        kind: String,
        zerocoded: bool,
        plain_hex: String,
        plain_len: usize,
        zero_hex: String,
        zero_len: usize,
    }

    #[derive(Debug, serde::Deserialize)]
    struct Properties {
        #[serde(flatten)]
        framing: Framing,
        agent_id: String,
        avatar_id: String,
        image_id: String,
        fl_image_id: String,
        partner_id: String,
        flags: u32,
        about_text_hex: String,
        fl_about_text_hex: String,
        born_on_hex: String,
        profile_url_hex: String,
        charter_member_hex: String,
    }

    #[derive(Debug, serde::Deserialize)]
    struct Interests {
        #[serde(flatten)]
        framing: Framing,
        agent_id: String,
        avatar_id: String,
        want_to_mask: u32,
        skills_mask: u32,
        want_to_text_hex: String,
        skills_text_hex: String,
        languages_text_hex: String,
    }

    /// One recorded scenario. The recording's four controls — a zero id, a child
    /// presence, a presence that is not an NPC and no presence at all — send
    /// nothing, so their packets and their three bot fields are absent and this
    /// reads only the four that answer.
    #[derive(Debug, serde::Deserialize)]
    struct Scenario {
        name: String,
        presence: String,
        #[serde(default)]
        about_kept: String,
        #[serde(default)]
        about_kept_units: usize,
        #[serde(default)]
        about_kept_hex: String,
        #[serde(default)]
        about_kept_bytes: usize,
        #[serde(default)]
        image_kept: String,
        #[serde(default)]
        born_kept: String,
        properties: Option<Properties>,
        interests: Option<Interests>,
    }

    /// One recorded `Utils.StringToBytes` cut. `width` is the C# overload's own
    /// name — `StringToBytes256` and `StringToBytes1024` — and the `maxlen`
    /// argument Ferroan passes is one less than it, because the C# argument is the
    /// buffer's size and the NUL is inside it.
    #[derive(Debug, serde::Deserialize)]
    struct Cut {
        name: String,
        width: usize,
        fill_hex: String,
        text_units: usize,
        text_bytes: usize,
        out_hex: String,
        out_len: usize,
    }

    #[derive(Debug, serde::Deserialize)]
    struct Born {
        unix_ms: i64,
        text: String,
        text_hex: String,
        text_units: usize,
        cut_hex: String,
        cut_len: usize,
    }

    #[derive(Debug, serde::Deserialize)]
    struct Recording {
        pin: String,
        viewer: String,
        bot: String,
        scenarios: Vec<Scenario>,
        cuts: Vec<Cut>,
        born: Vec<Born>,
    }

    fn recording() -> Recording {
        serde_json::from_str(include_str!("../../../fixtures/profiles/botprofile.json"))
            .expect("fixtures/profiles/botprofile.json parses")
    }

    /// A circuit with a seated viewer and nothing else. These two builders touch
    /// the outbound queue and the framing and no scene, so no login scene is set
    /// and the bridges the request side of this module owns stay absent.
    fn state(agent: Uuid) -> State {
        let mut state = State::new(
            HandshakeConfig::for_region(Uuid::nil()),
            ArrivalConfig::default(),
        );
        state.viewer_agent = agent;
        state
    }

    fn unhex(text: &str) -> Vec<u8> {
        assert!(text.len().is_multiple_of(2), "an odd hex width: {text}");
        (0..text.len() / 2)
            .map(|index| {
                u8::from_str_radix(&text[2 * index..2 * index + 2], 16)
                    .expect("a recorded hex pair")
            })
            .collect()
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    /// The two replies the arm raises, byte for byte against the recording, for
    /// all four bots it answers.
    ///
    /// This is the packet half of the row's evidence and it is not circular: the
    /// recording is the pinned assembly's own output, taken through
    /// `LLClientView.SendAvatarProperties` (3380-3397) and
    /// `SendAvatarInterestsReply` (13422-13436) at Pin10, and nothing here reads
    /// it back through Ferroan's encoder to compare. The three fields the bot owns
    /// come from the recording's `about_kept`, `born_kept` and `image_kept` — what
    /// `NPCAvatar`'s setters stored — and the sequence is the recording's own zero,
    /// which is what the pin's fresh client view wrote, so the whole datagram is
    /// compared and not only its body.
    ///
    /// What this does **not** witness is the route: that the (169) reaches the
    /// frame, that the frame reads the three fields off the bot it holds, and that
    /// both packets go to the viewer that asked and to nobody else. That is
    /// `a_169_for_a_bot_answers_both_packets_to_the_viewer_that_asked` in
    /// `crates/ferroan-region/src/main.rs`, which drives these same two builders
    /// through the production route and compares against this same recording.
    #[test]
    fn the_two_replies_are_the_recorded_bytes_for_every_bot_case() {
        let recording = recording();
        assert_eq!(
            recording.pin, "7dbaf74dd6d4c520d31875b7e37a31fade29323a",
            "the recording is from the pin this module's header names"
        );
        let viewer = Uuid::parse_str(&recording.viewer).expect("the recorded viewer id");
        let bot = Uuid::parse_str(&recording.bot).expect("the recorded bot id");
        let expect = CircuitExpect {
            agent_id: viewer,
            session_id: Uuid::from_u128(0x51),
            // Q720's field, and nothing this arm reads: the (169)'s handler
            // takes `AgentData.AvatarID` and the two replies go back on the
            // circuit that asked, so the generation is not carried into the
            // frame's post. `nil` is what the other circuit tests that need no
            // admission carry.
            generation: Uuid::nil(),
            circuit_code: 1,
            region_id: Uuid::nil(),
        };
        let answering: Vec<&Scenario> = recording
            .scenarios
            .iter()
            .filter(|scenario| scenario.properties.is_some() && scenario.interests.is_some())
            .collect();
        assert_eq!(answering.len(), 4, "the recording answers four bots");
        assert_eq!(
            recording.scenarios.len(),
            8,
            "and holds four controls beside them, which send nothing"
        );
        for scenario in answering {
            assert_eq!(scenario.presence, "npc-root", "{}", scenario.name);
            let properties = scenario.properties.as_ref().expect("read above");
            let interests = scenario.interests.as_ref().expect("read above");
            assert_eq!(properties.framing.kind, "AvatarPropertiesReply");
            assert_eq!(interests.framing.kind, "AvatarInterestsReply");
            // The bot's own two counts, which differ: the fourth scenario holds
            // 255 units of a two-byte character and 455 bytes of it, and the third
            // holds 255 of one-byte characters. A bound written against the units
            // alone would let the bytes through.
            assert_eq!(
                scenario.about_kept.chars().count(),
                scenario.about_kept_units,
                "{}: the units the setter kept",
                scenario.name
            );
            assert_eq!(
                scenario.about_kept.len(),
                scenario.about_kept_bytes,
                "{}: the bytes the setter kept",
                scenario.name
            );
            assert_eq!(
                scenario.about_kept_hex.len() / 2,
                scenario.about_kept_bytes,
                "{}: the hex the recording holds",
                scenario.name
            );
            let image = Uuid::parse_str(&scenario.image_kept).expect("the recorded picture id");
            assert_eq!(
                image.to_string(),
                properties.image_id,
                "{}: the recording's two views of the picture",
                scenario.name
            );
            let mut state = state(viewer);
            state
                .send_npc_avatar_properties(
                    &expect,
                    bot,
                    scenario.about_kept.clone(),
                    scenario.born_kept.clone(),
                    image,
                )
                .expect("the (171) queued");
            state
                .send_npc_avatar_interests(&expect, bot)
                .expect("the (172) queued");
            assert_eq!(
                state.pending_task.len(),
                2,
                "{}: the arm raises one post and two packets",
                scenario.name
            );
            // The pin's order: `UserProfileModule.cs` 1650 sends the properties
            // and 1653 the interests, and the circuit queues them the same way.
            assert_framed(
                &state.pending_task[0],
                &properties.framing,
                scenario,
                "the (171)",
            );
            assert_framed(
                &state.pending_task[1],
                &interests.framing,
                scenario,
                "the (172)",
            );

            // The same two packets read back field by field, so a failure says
            // which field moved and not only that a byte did. Every value compared
            // here is the recording's own, which is requirement 2's "byte for
            // byte" for the fields a bot has no value for.
            let reply: AvatarPropertiesReply =
                decoded(&state.pending_task[0], AvatarPropertiesReply::ID);
            assert_eq!(
                reply.agent_data.agent_id.to_string(),
                properties.agent_id,
                "3385"
            );
            assert_eq!(
                reply.agent_data.avatar_id.to_string(),
                properties.avatar_id,
                "3386"
            );
            assert_eq!(
                reply.properties_data.image_id.to_string(),
                properties.image_id,
                "3393"
            );
            assert_eq!(
                reply.properties_data.fl_image_id.to_string(),
                properties.fl_image_id,
                "3392"
            );
            assert_eq!(
                reply.properties_data.partner_id.to_string(),
                properties.partner_id,
                "3395"
            );
            assert_eq!(reply.properties_data.flags, properties.flags, "3391");
            assert_eq!(
                NPC_FLAGS, properties.flags,
                "the arm's literal is the recorded one"
            );
            assert_eq!(
                hex(&reply.properties_data.about_text),
                properties.about_text_hex,
                "3387"
            );
            // The bot's own kept text and the NUL `string_to_bytes` appends, which
            // is what makes the comparison above a binding of the argument to the
            // wire and not a restatement of it. An empty text keeps no NUL:
            // `Util.StringToBytes` returns an empty array for it, and the
            // recording's second scenario holds exactly that.
            assert_eq!(
                hex(&reply.properties_data.about_text),
                if scenario.about_kept_hex.is_empty() {
                    String::new()
                } else {
                    format!("{}00", scenario.about_kept_hex)
                },
                "{}: the text the bot's setter kept",
                scenario.name
            );
            assert_eq!(
                hex(&reply.properties_data.fl_about_text),
                properties.fl_about_text_hex,
                "3390"
            );
            assert_eq!(
                hex(&reply.properties_data.born_on),
                properties.born_on_hex,
                "3388"
            );
            assert_eq!(
                hex(&reply.properties_data.profile_url),
                properties.profile_url_hex,
                "3394"
            );
            assert_eq!(
                hex(&reply.properties_data.charter_member),
                properties.charter_member_hex,
                "3389"
            );

            let reply: AvatarInterestsReply =
                decoded(&state.pending_task[1], AvatarInterestsReply::ID);
            assert_eq!(
                reply.agent_data.agent_id.to_string(),
                interests.agent_id,
                "13426"
            );
            assert_eq!(
                reply.agent_data.avatar_id.to_string(),
                interests.avatar_id,
                "13427"
            );
            assert_eq!(
                reply.properties_data.want_to_mask, interests.want_to_mask,
                "13429"
            );
            assert_eq!(
                reply.properties_data.skills_mask, interests.skills_mask,
                "13431"
            );
            assert_eq!(
                hex(&reply.properties_data.want_to_text),
                interests.want_to_text_hex,
                "13430"
            );
            assert_eq!(
                hex(&reply.properties_data.skills_text),
                interests.skills_text_hex,
                "13432"
            );
            assert_eq!(
                hex(&reply.properties_data.languages_text),
                interests.languages_text_hex,
                "13433"
            );
        }
    }

    /// One queued packet, framed the way the serve loop frames it and compared
    /// whole against both forms the recording holds.
    ///
    /// `encode_payload` writes the packet id and the body and no header, so the
    /// framing is done here with the same call the send path makes and the
    /// recording's own zero sequence, which is what the pin's fresh client view
    /// wrote. Both forms are compared because the pin's sender chooses between
    /// them: `build_raw` codes only when the coded form is not longer, and the
    /// recording's `zerocoded` flag is what it chose. The recording holds the wire
    /// header on both of its forms — its plain form is the zero-coded datagram with
    /// the body expanded and the header left as it was — so the plain comparison is
    /// on the body and on the flags less the zerocode bit, and the coded one, which
    /// is the form that goes out, is compared whole.
    fn assert_framed(payload: &Payload, framing: &Framing, scenario: &Scenario, what: &str) {
        assert!(
            framing.zerocoded,
            "{}: {} was not sent zero-coded",
            scenario.name, what
        );
        let forms = [
            (
                &framing.plain_hex,
                framing.plain_len,
                false,
                PacketFlags::RELIABLE,
            ),
            (
                &framing.zero_hex,
                framing.zero_len,
                true,
                PacketFlags::ZEROCODED | PacketFlags::RELIABLE,
            ),
        ];
        for (recorded, length, zerocoded, flags) in forms {
            let want = unhex(recorded);
            let mut framed = Vec::new();
            packet::build_raw(
                &payload.bytes,
                zerocoded,
                0,
                payload.reliable,
                false,
                &[],
                &mut framed,
            );
            let at = format!("{} of {}", scenario.name, what);
            assert_eq!(
                framed[packet::HEADER_SIZE..],
                want[packet::HEADER_SIZE..],
                "{at} is not the recorded body"
            );
            assert_eq!(
                framed[1..packet::HEADER_SIZE],
                want[1..packet::HEADER_SIZE],
                "{at} is not on the recording's sequence"
            );
            assert_eq!(
                framed.len(),
                length,
                "{at} is not the length the pin's writer reported"
            );
            assert_eq!(framed[5], 0, "{at} carried acks the pin did not");
            if zerocoded {
                // The form that goes out, header and all.
                assert_eq!(framed, want, "{at} is not the recorded bytes");
                assert_eq!(framed[0], flags, "{at} is not framed with those flags");
            } else {
                // The recording keeps the wire header on both of its forms, so its
                // plain form still carries the zerocode flag the pin sent with;
                // Ferroan clears it when it does not code, as `SendPacketData`
                // does. Everything else about the header is the same.
                assert_eq!(
                    framed[0],
                    want[0] & !PacketFlags::ZEROCODED,
                    "{at} is not framed with those flags"
                );
            }
        }
        assert!(
            framing.zero_len <= framing.plain_len,
            "{}: {} coded longer than the plain form, which would have lost the \
             zerocode flag at the pin and not here",
            scenario.name,
            what
        );
    }

    /// One queued packet read back as `T`, after checking the id the sender wrote.
    fn decoded<T: Msg>(payload: &Payload, id: MsgId) -> T {
        let (found, len) = MsgId::decode(&payload.bytes).expect("the packet id parses");
        assert_eq!(found, id, "the packet the builder queued is not this one");
        T::decode(&payload.bytes[len..]).expect("the queued packet decodes")
    }

    /// The two text widths this route uses, against the recording's own cut rows:
    /// `AboutText` goes through `Util.StringToBytes1024` (`LLClientView.cs` 3387)
    /// and `BornOn`, `FLAboutText` and `ProfileURL` through `StringToBytes256`
    /// (3388, 3390 and 3394), which are `Utils.StringToBytes(text, 1024)` and
    /// `Utils.StringToBytes(text, 255)` at `Util.cs` 2913 and 2880. The (172)'s
    /// three texts take the one-argument overload and neither width (13430, 13432
    /// and 13433), and are literals here. The last row is the longest text the arm
    /// can hold: 255 units of a two-byte character, 510 bytes, under the 1024
    /// width and over the 255 one.
    #[test]
    fn the_text_widths_this_route_uses_are_the_recorded_ones() {
        let recording = recording();
        assert_eq!(recording.cuts.len(), 7, "the recording holds seven cuts");
        for row in &recording.cuts {
            let maxlen = match row.width {
                256 => 255,
                1024 => 1024,
                other => panic!("{}: an unrecorded width of {other}", row.name),
            };
            let text = String::from_utf8(unhex(&row.fill_hex).repeat(row.text_units))
                .expect("the recorded fill is one character");
            assert_eq!(
                text.chars().count(),
                row.text_units,
                "{}: the units",
                row.name
            );
            assert_eq!(text.len(), row.text_bytes, "{}: the bytes", row.name);
            let out = string_to_bytes(&text, maxlen);
            assert_eq!(hex(&out), row.out_hex, "{}: the cut", row.name);
            assert_eq!(out.len(), row.out_len, "{}: the recorded length", row.name);
            assert!(
                out.len() <= maxlen,
                "{}: the cut ran past the width",
                row.name
            );
        }
    }

    /// The birth text's own cut. `BornOn` is a 256-width field (3388), and the six
    /// recorded instants are the ones `crates/ferroan-scene/src/npc.rs`'s formatter
    /// test holds, so this binds the cut to the same rows the formatter is pinned
    /// against — and shows the two counts differ: the narrow no-break space
    /// `DateTimeFormat` writes is three UTF-8 bytes and one unit.
    #[test]
    fn the_birth_text_goes_through_the_256_width_unchanged() {
        let recording = recording();
        assert_eq!(recording.born.len(), 6, "the recording holds six instants");
        for row in &recording.born {
            let at = row.unix_ms.to_string();
            assert_eq!(hex(row.text.as_bytes()), row.text_hex, "{at}: the text");
            assert_eq!(row.text.chars().count(), row.text_units, "{at}: the units");
            let cut = string_to_bytes(&row.text, 255);
            assert_eq!(hex(&cut), row.cut_hex, "{at}: the cut");
            assert_eq!(cut.len(), row.cut_len, "{at}: the recorded length");
        }
    }

    /// The pair never queues into a window without room for both, and a refusal
    /// leaves the readout this row documents.
    ///
    /// What the bound reddens on is accumulation and not a wrong byte, so the
    /// unfixed shape is worth naming: [`State::request_avatar_properties`] hands
    /// its in-flight slot back the moment the answer lands on the channel, so a
    /// finished answer holds no bridge and the four-slot cap says nothing about
    /// it, while the two appends go through [`State::enqueue_task`], which checks
    /// no capacity. A viewer that stops acknowledging leaves `drain_task` holding
    /// past `ACK_STALL`, and every further (169) it had asked put two more
    /// packets on `pending_task` with nothing to remove them — unbounded, one
    /// pair per request. Filling the window to its width is that end state, and
    /// the pair must leave the queue where it was.
    ///
    /// The reservation is all-or-nothing, because a half pair would leave the
    /// viewer a (171) and no (172) and the pin's two sends in a row never do.
    /// The counter is read as a delta and not as an absolute: it is
    /// process-global and every test here shares one.
    #[test]
    fn a_profile_pair_never_queues_into_a_window_without_room_for_both() {
        let recording = recording();
        let viewer = Uuid::parse_str(&recording.viewer).expect("the recorded viewer id");
        let bot = Uuid::parse_str(&recording.bot).expect("the recorded bot id");
        let expect = CircuitExpect {
            agent_id: viewer,
            session_id: Uuid::from_u128(0x51),
            generation: Uuid::nil(),
            circuit_code: 1,
            region_id: Uuid::nil(),
        };
        let mut state = state(viewer);
        // A stalled drain's end state: `drain_task` sends nothing while the
        // unacked feed is past `ACK_STALL`, so the task queue keeps everything
        // it is given and the window is full.
        let mut ping = CompletePingCheck::default();
        ping.ping_id.ping_id = 1;
        for _ in 0..MAX_UNACKED {
            state.enqueue_task(&ping).expect("the fill queues");
        }
        assert_eq!(state.pending_task.len(), MAX_UNACKED, "the window is full");

        let hits = || {
            ferroan_diag::metrics()
                .lines()
                .find_map(|line| {
                    line.strip_prefix(
                        "ferroan_limit_hits_total\
                         {limit=\"client.avatar-properties-outbound\",action=\"drop\"} ",
                    )
                    .and_then(|count| count.parse::<u64>().ok())
                })
                .unwrap_or(0)
        };
        let pair = |state: &mut State| {
            state
                .send_npc_avatar_profile(
                    &expect,
                    bot,
                    "Bot of the lane: it gives money and it waves.".to_owned(),
                    recording.born[0].text.clone(),
                    Uuid::nil(),
                )
                .expect("a refused pair is a drop and not an error")
        };

        // No room at all: neither packet queues, and the drop is reported with
        // the pair's width as the bound and the window's free slots as the value.
        // The ring is read here and not at the end of the test because the second
        // refusal below is rate-limited out of it (`ferroan-diag` logs one line
        // per id per minute and counts the rest), so this is the one whose line
        // is guaranteed to be there.
        let before = hits();
        pair(&mut state);
        assert_eq!(
            state.pending_task.len(),
            MAX_UNACKED,
            "the pair queued into a window with no room for it"
        );
        assert!(
            hits() > before,
            "the refusal at a full window reported no bound"
        );
        let report = ferroan_diag::render();
        assert!(
            report.contains(
                "limit client.avatar-properties-outbound hard drop \
                 configured=2 observed=0 route=avatar-properties"
            ),
            "the refusal did not report the pair's width against the window's \
             free slots: {report}"
        );

        // One slot free is not the pair's width.
        state.pending_task.pop_back();
        let one = hits();
        pair(&mut state);
        assert_eq!(
            state.pending_task.len(),
            MAX_UNACKED - 1,
            "a one-slot window took the pair"
        );
        assert!(
            hits() > one,
            "the refusal at one free slot reported no bound"
        );

        // Two free is the pair's width, and both packets queue in the pin's
        // order: the (171) first, then the (172).
        state.pending_task.pop_back();
        state
            .send_npc_avatar_profile(
                &expect,
                bot,
                "Bot of the lane: it gives money and it waves.".to_owned(),
                recording.born[0].text.clone(),
                Uuid::nil(),
            )
            .expect("the pair queues into the room it reserved");
        assert_eq!(
            state.pending_task.len(),
            MAX_UNACKED - 2 + NPC_PROFILE_PAIR,
            "the pair did not take the room it reserved"
        );
        let properties: AvatarPropertiesReply = decoded(
            &state.pending_task[MAX_UNACKED - 2],
            AvatarPropertiesReply::ID,
        );
        assert_eq!(
            properties.agent_data.avatar_id, bot,
            "the (171) is the bot's"
        );
        let interests: AvatarInterestsReply = decoded(
            &state.pending_task[MAX_UNACKED - 1],
            AvatarInterestsReply::ID,
        );
        assert_eq!(
            interests.agent_data.avatar_id, bot,
            "the (172) is the bot's, and it followed the (171)"
        );
    }

    /// The four-bridge cap (`client.avatar-properties`) refuses a fifth
    /// concurrent (169) on one circuit and reports the refusal under its own id
    /// with the cap as the bound.
    ///
    /// The scene never answers, so every bridge the cap admits holds its post to
    /// the frame and the four slots stay full for the whole of the test: the
    /// count is measured and not raced. The fifth call is the one this test is
    /// about, and it is refused before it spawns, so it costs the frame nothing —
    /// which is the whole of what the cap is for, the pin running these one at a
    /// time on an engine of 5000 jobs (`JobEngine.cs` 66, 182-215) at a
    /// concurrency of one (71, 75-81) where Ferroan spawns each bridge off the
    /// circuit loop.
    ///
    /// Both figures are literals and not [`MAX_AVATAR_PROPERTIES`]: a test that
    /// counts in terms of the constant it witnesses passes for any value of it,
    /// and four is the recorded bound
    /// ([docs/limits/client.avatar-properties.md](../../../docs/limits/client.avatar-properties.md))
    /// this test exists to hold. With the constant driven to five every call is
    /// admitted and nothing is ever refused; with it driven to three the fourth
    /// call is refused and the frame hears three. Both redden here, on the posts
    /// that reached the frame, on the count in flight and on the readout.
    ///
    /// The counter is read as a delta and not as an absolute: `ferroan-diag` is
    /// process-global and every test in this binary shares one. The datagram
    /// path to this method is witnessed by
    /// `a_169_for_a_bot_answers_both_packets_to_the_viewer_that_asked` in
    /// `crates/ferroan-region/src/main.rs`; what is witnessed here is the cap
    /// itself, which no socket-level test reaches because no socket-level test
    /// holds five answers open at once.
    #[tokio::test]
    async fn a_fifth_concurrent_profile_request_on_one_circuit_is_refused_under_its_own_id() {
        let recording = recording();
        let viewer = Uuid::parse_str(&recording.viewer).expect("the recorded viewer id");
        let bot = Uuid::parse_str(&recording.bot).expect("the recorded bot id");
        let expect = CircuitExpect {
            agent_id: viewer,
            session_id: Uuid::from_u128(0x51),
            generation: Uuid::nil(),
            circuit_code: 1,
            region_id: Uuid::nil(),
        };
        let mut state = state(viewer);
        // A scene that never answers, so an admitted bridge stays in flight.
        let posted = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&posted);
        state.login_scene = Some(Arc::new(move |_agent, _call| {
            counted.fetch_add(1, Ordering::AcqRel);
            SceneAnswer::wait(std::future::pending())
        }));
        // The two figures this test is about, as literals and for the reason its
        // doc comment gives: four is the recorded cap and five is one past it.
        // Neither is read from `MAX_AVATAR_PROPERTIES`, and the channel width
        // mirrors the serve loop's own without being part of what is witnessed.
        const ADMITTED: usize = 4;
        const ASKED: usize = 5;

        let (tx, _answers) = mpsc::channel(ADMITTED);
        let inflight = Arc::new(AtomicUsize::new(0));
        state.avatar_properties = Some(AvatarPropertiesBridges {
            tx,
            inflight: Arc::clone(&inflight),
        });
        let mut request = AvatarPropertiesRequest::default();
        request.agent_data.avatar_id = bot;

        let hits = || {
            ferroan_diag::metrics()
                .lines()
                .find_map(|line| {
                    line.strip_prefix(
                        "ferroan_limit_hits_total\
                         {limit=\"client.avatar-properties\",action=\"drop\"} ",
                    )
                    .and_then(|count| count.parse::<u64>().ok())
                })
                .unwrap_or(0)
        };

        // The first four are admitted. The cap counts bridges in flight and takes
        // that count before it spawns anything, so it already stands at four here;
        // the yields below then let those four bridges run far enough to post, and
        // each parks on a scene that never answers, so neither count moves again
        // for the rest of the test.
        let before = hits();
        for _ in 0..ADMITTED {
            state
                .request_avatar_properties(&expect, &request)
                .expect("an admitted request is not an error");
        }
        assert_eq!(
            inflight.load(Ordering::Acquire),
            ADMITTED,
            "the cap did not hold the recorded four in flight"
        );
        for _ in 0..16 {
            tokio::task::yield_now().await;
        }
        assert_eq!(
            posted.load(Ordering::Acquire),
            ADMITTED,
            "the cap did not admit the recorded four to the frame"
        );

        // Every call past the four is refused before it spawns, so the frame
        // hears nothing from it and the readout names the cap and the count the
        // request saw.
        for _ in ADMITTED..ASKED {
            state
                .request_avatar_properties(&expect, &request)
                .expect("a refused request is a drop and not an error");
        }
        assert_eq!(
            inflight.load(Ordering::Acquire),
            ADMITTED,
            "the request past the cap took a bridge it had no room for"
        );
        for _ in 0..16 {
            tokio::task::yield_now().await;
        }
        assert_eq!(
            posted.load(Ordering::Acquire),
            ADMITTED,
            "the request past the cap reached the frame"
        );
        assert!(hits() > before, "the refusal at the cap reported no bound");
        let report = ferroan_diag::render();
        assert!(
            report.contains(
                "limit client.avatar-properties hard drop \
                 configured=4 observed=5 route=avatar-properties"
            ),
            "the refusal did not report the cap against the count it saw: {report}"
        );
    }
}
