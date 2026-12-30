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
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs (4453-4468
//     `SendUserInfoReply`, whose three field choices are at 4460-4464 and whose
//     `AgentID` at 4457 is the client's own `m_agentId`; 8569 the registration
//     `UserInfoRequest, new(HandleUserInfoRequest, true)`, the `true` being what
//     puts the handler on `m_asyncPacketProcess` at 555; 9544-9554
//     `HandleUserInfoRequest`, read for the one field it does not read)
//   Source/OpenSim.Region.CoreModules/Avatar/UserProfiles/UserProfileModule.cs
//     (1515-1533 `UserPreferencesRequest`, the caller of the reply above)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
//   OpenMetaverse.Types/UtilsConversions.cs (the two `StringToBytes` overloads;
//     the one argument this file's `EMail` goes through caps nothing)
//   OpenSim-NGC/libopenmetaverse @ a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b
// The reply is written field for field in the pin's order, and the two strings
// through the same overload the pin calls: `DirectoryVisibility` from the
// six- or seven-byte literal 4461 derives from `visible`, and `EMail` from the
// one-argument `Utils.StringToBytes(email)` at 4463. What is Ferroan's own is
// the email's bound and its readout, recorded under
// `docs/limits/client.user-info-email-bytes.md` and in `docs/found/Q921.md`.
// SPDX-License-Identifier: MIT

use super::*;

use ferroan_protocol::string_to_bytes_uncapped;

/// The `EMail` field's own width. `UserInfoReply`'s `UserData.EMail` is
/// `Variable 2` in `message_template.msg` (8630-8633), so `Writer::var2` writes a
/// little-endian u16 length and the field carries at most 65535 bytes whatever
/// the array behind it holds.
const USER_INFO_EMAIL_MAX: usize = 65535;

impl State {
    /// One (399) `UserInfoRequest`: the scene call its packet decoded to, onto
    /// this circuit's queue for the one worker. The pin registers the packet
    /// async at `LLClientView.cs` 8569, so `HandleUserInfoRequest` (9544-9554)
    /// runs on the client's `m_asyncPacketProcess` engine (555) and not on the
    /// packet thread — the same queue Q860's four (261) reads and Q861's four
    /// writes ride, with the same bound and the same one-at-a-time order, and a
    /// flood of one cannot overtake the other.
    ///
    /// The packet's two ids are not read here. `HandleUserInfoRequest` takes
    /// `Packet _` and passes the client alone, and the region's handler asks for
    /// the circuit's own agent, so nothing in this row compares two ids; the
    /// same-agent check `Packet.ValidIDs` runs for the packet still applies and
    /// still happens before the decode arm.
    pub(super) fn request_user_info(&mut self) -> Result<(), CircuitError> {
        self.enqueue_profile_job(SceneCall::UserInfoRequest)
    }

    /// `LLClientView.SendUserInfoReply` (4453-4468): one (400) carrying the
    /// viewer's own `AgentID` (4457) and the three preferences
    /// `UserProfileModule.UserPreferencesRequest` (1532) hands it.
    ///
    /// `AgentID` is the circuit's agent and not a field of the answer: the pin
    /// writes `m_agentId`, the id the circuit logged in with, and the module
    /// passes no id at all. A profile window therefore always shows the asker's
    /// own three preferences, and the (399) carries no target to ask about.
    ///
    /// `DirectoryVisibility` is `Variable 1` and the two literals 4461 can
    /// produce are six and seven bytes, so the one-argument overload cannot
    /// overflow it and no bound is owed: the cut would never fire, and a bound
    /// whose report can never be reached is a bound that proves nothing.
    /// `EMail` is `Variable 2` and its text comes from the profile service, so
    /// it is bounded and reported under [`ferroan_diag::CLIENT_USER_INFO_EMAIL_BYTES`].
    ///
    /// A reply the circuit refuses is not an error here: `TooLarge` comes back
    /// from `enqueue_task` with its own readout already reported, and this
    /// answers `Ok` so the caller's profile queue carries on.
    pub(super) fn send_user_info_reply(
        &mut self,
        expect: &CircuitExpect,
        im_via_email: bool,
        visible: bool,
        email: &str,
    ) -> Result<(), CircuitError> {
        let reply = user_info_reply(expect, im_via_email, visible, email);
        if let Err(error) = self.enqueue_task(&reply)
            && !matches!(error, CircuitError::TooLarge)
        {
            return Err(error);
        }
        Ok(())
    }
}

/// The four fields [`State::send_user_info_reply`] writes, in the pin's order at
/// 4457-4464, before the circuit decides whether to admit the datagram.
///
/// Split out so the one recorded case the circuit refuses can have those four
/// read off the reply the sender built: nothing is queued there, so there are no
/// bytes to decode, and the fills run before the refusal and not after it.
fn user_info_reply(
    expect: &CircuitExpect,
    im_via_email: bool,
    visible: bool,
    email: &str,
) -> UserInfoReply {
    let mut reply = UserInfoReply::default();
    reply.agent_data.agent_id = expect.agent_id;
    reply.user_data.im_via_e_mail = im_via_email;
    reply.user_data.directory_visibility =
        string_to_bytes_uncapped(if visible { "default" } else { "hidden" });
    reply.user_data.e_mail = user_info_email(email);
    reply
}

/// The `EMail` of 4463: the one-argument `Utils.StringToBytes`, narrowed to the
/// width `Variable 2` gives the field and reported when the narrowing bites.
///
/// The rule is read out of the pinned source and not fitted to the recording.
/// [docs/REFERENCES.md](../../../docs/REFERENCES.md) line 14 names
/// `OpenSim-NGC/libopenmetaverse` at `a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b`,
/// and there `OpenMetaverse.Types/UtilsConversions.cs` states it whole:
/// `StringToBytes(ReadOnlySpan<char>)` 1976-1988 takes the count from
/// `osUTF8GetBytesCount` 2398-2446, answers the empty array when that count is
/// zero (1982-1983), allocates **`count + 1`** bytes (1984), fills them by
/// copying the text and stopping at its first NUL (`osUTF8Getbytes` 2050-2052),
/// and writes one zero at `[count]` (1986). The count itself is the whole
/// text's UTF-8 length **less one when the text's last code unit is a NUL**
/// (2439-2443) — so `"trailing\0"` counts 8 and allocates 9, and `"\0"` counts
/// zero and allocates nothing. A NUL is the only byte that can stop the copy:
/// every UTF-8 continuation byte is at or above `0x80`, so the last code unit is
/// a NUL if and only if the last byte is, which is what lets the count be read
/// off `ends_with('\0')` rather than off a character walk.
///
/// The narrowing changes the allocation, and what it allocates never reaches the
/// wire. Below the width the bytes are the pin's bytes and the cut never fires.
/// At or above it the cut caps the allocation and reports, and the framed reply —
/// 65573 bytes for the recorded 70000-unit text — is past `udp.datagram`'s 4096,
/// so `encode_payload` answers `TooLarge` with that limit already reported,
/// `send_user_info_reply` lets it through and the circuit queues nothing: the
/// viewer receives no (400) at all and not a truncated field. `udp.datagram`
/// refuses the reply for any email long enough to push the framed packet past
/// 4096 bytes, which is far below this width, so the bound's observable effect
/// is the capped allocation and its own readout and not a different packet. The
/// pin instead casts a length past u16 and writes a truncated count over a
/// longer array — the same class of mismatch TB354 records for `Variable 1` and
/// `RegionInfo.SimName` — and this row cuts and reports rather than reproducing
/// it, which is the decision AGENTS.md §1 asks to be recorded, and no account's
/// email is measured in tens of kilobytes.
fn user_info_email(email: &str) -> Vec<u8> {
    let bytes = email.as_bytes();
    // 2439-2443: the count the pin allocates from, one less than the text's whole
    // UTF-8 length when the text ends with a NUL.
    let count = bytes.len() - usize::from(email.ends_with('\0'));
    // 1982-1983: a count of zero allocates nothing, and an empty text and a
    // text of one NUL both land here.
    if count == 0 {
        return Vec::new();
    }
    // The array the pin would allocate is `count + 1` (1984). A text whose first
    // code unit is a NUL allocates that array too — seven zero bytes for
    // `"\0after"` — so it is not the empty answer 1982-1983 gives and it is cut
    // and reported like any other text past the width.
    if count + 1 > USER_INFO_EMAIL_MAX {
        ferroan_diag::hit(&ferroan_diag::Hit {
            id: ferroan_diag::CLIENT_USER_INFO_EMAIL_BYTES,
            kind: ferroan_diag::Kind::Hard,
            configured: USER_INFO_EMAIL_MAX as u64,
            observed: u64::try_from(bytes.len()).unwrap_or(u64::MAX),
            action: ferroan_diag::Action::Truncate,
            route: "profiles",
            agent_id: None,
        });
    }
    // 2050-2052 stops the copy at the first NUL and 1986 puts one zero at
    // `[count]`, so the array is the text up to its first NUL and then zeros.
    // `stop` never passes `count`: a text with no NUL counts its whole length and
    // one that ends with a NUL counts one less than the index of that NUL.
    let stop = bytes
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(count)
        .min(count);
    // The narrowing cuts the array's tail, the terminator at `[count]` included.
    let length = (count + 1).min(USER_INFO_EMAIL_MAX);
    let copy = stop.min(length);
    let mut out = vec![0u8; length];
    out[..copy].copy_from_slice(&bytes[..copy]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    use ferroan_protocol::{
        Msg, MsgId,
        packet::{HEADER_SIZE, MAX_DATAGRAM, PacketFlags},
    };

    /// The pin the recording was taken at, which is the pin this module's header
    /// names. Checked rather than assumed: a recording from another revision would
    /// pass every test below and witness nothing about this one.
    const PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

    /// `fixtures/profiles/userinfo.json`, the packets
    /// `LLClientView.SendUserInfoReply` (`LLClientView.cs` 4453-4468) writes at
    /// Pin10, read in.
    #[derive(Debug, serde::Deserialize)]
    struct Recording {
        pin: String,
        agent_id: String,
        cases: Vec<Case>,
        strings: Vec<Strings>,
    }

    /// One call to the pinned sender and the (400) it put on the wire.
    #[derive(Debug, serde::Deserialize)]
    struct Case {
        name: String,
        im_via_email: bool,
        visible: bool,
        email_units: usize,
        email_bytes: usize,
        sent: usize,
        threw: Option<String>,
        /// The email's text, verbatim up to 256 code units and as one repeated
        /// character plus its count above that. `System.Text.Json` escaped the
        /// U+0000 the NUL rows carry, so the text reads back with its NULs.
        #[serde(default)]
        email: Option<String>,
        #[serde(default)]
        email_repeat_hex: Option<String>,
        #[serde(default)]
        email_repeat_units: Option<usize>,
        reply: Option<Reply>,
    }

    /// The (400) exactly as the pin's sender filled it. `email_hex` and `plain_hex`
    /// are absent on the one row past the field's width, where the fixture holds the
    /// two ends of the array and its length instead of all 70001 bytes.
    #[derive(Debug, serde::Deserialize)]
    struct Reply {
        #[serde(rename = "type")]
        kind: String,
        zerocoded: bool,
        agent_id: String,
        im_via_email: bool,
        directory_visibility_hex: String,
        directory_visibility_len: usize,
        email_units_of_input: usize,
        #[serde(default)]
        email_hex: Option<String>,
        email_len: usize,
        plain_len: usize,
        #[serde(default)]
        plain_hex: Option<String>,
        zero_len: usize,
        #[serde(default)]
        wire_threw: Option<String>,
    }

    /// One text through `Utils.StringToBytes` on its own, apart from any packet.
    #[derive(Debug, serde::Deserialize)]
    struct Strings {
        name: String,
        text_units: usize,
        text_bytes: usize,
        nul_at_units: i64,
        out_len: usize,
        #[serde(default)]
        text: Option<String>,
        #[serde(default)]
        text_repeat_hex: Option<String>,
        #[serde(default)]
        text_repeat_units: Option<usize>,
        #[serde(default)]
        out_hex: Option<String>,
    }

    fn recording() -> Recording {
        serde_json::from_str(include_str!("../../../fixtures/profiles/userinfo.json"))
            .expect("fixtures/profiles/userinfo.json parses")
    }

    /// A circuit with a seated viewer and nothing else, as
    /// `circuit_avatar_properties.rs`'s makes it: `send_user_info_reply` touches the
    /// outbound queue and the framing and no scene.
    fn state(agent: Uuid) -> State {
        let mut state = State::new(
            HandshakeConfig::for_region(Uuid::nil()),
            ArrivalConfig::default(),
        );
        state.viewer_agent = agent;
        state
    }

    /// The asker the recording used, and the circuit expectation a (400) is queued
    /// under. `session_id` and `generation` are Q720's fields and nothing this row
    /// reads; `circuit_code` and `region_id` are what `State::new` needs seated.
    fn expect_for(recording: &Recording) -> CircuitExpect {
        CircuitExpect {
            agent_id: Uuid::parse_str(&recording.agent_id).expect("the recorded asker"),
            session_id: Uuid::from_u128(0x51),
            generation: Uuid::nil(),
            circuit_code: 1,
            region_id: Uuid::nil(),
        }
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

    /// The datagram the serve loop will put on the socket for one queued payload,
    /// against the datagram the pin's sender wrote: the emitted flags byte and the
    /// extra length, the live sequence excepted.
    ///
    /// `wire` is the framing the serve loop itself calls (`circuit.rs`
    /// 9467-9482), so the flags compared are the ones [`Payload::coding`] and
    /// [`Payload::reliable`] produced and not a second opinion about them. Bytes
    /// 1-4 are the sequence and are deliberately not compared: the recording was
    /// taken with a fresh client view's counter and a live circuit's moves. Byte 5
    /// is the extra length, which the pin writes 0 and so does this.
    ///
    /// This is the assertion the review's mutation lands on. Forcing zero coding
    /// for the (400) alone leaves `assert!(!reply.zerocoded)` above, the body
    /// comparison below and every field comparison green, because each of them
    /// reads the recording or the decoded body and none of them reads the byte the
    /// socket gets: `build_raw` keeps the coded form whenever it is not longer,
    /// and the (400)'s coded form is shorter on all ten admitted cases, so a
    /// sender that coded it would still be within `plain_len` and still decode to
    /// the same fields. The flags byte is the one place the two forms differ, and
    /// it is recorded — `UserInfoReply` is `Unencoded` at `message_template.msg`
    /// 8632 and the fixture holds `zerocoded: false` on every one of the eleven.
    fn assert_header_is_the_recorded_header(payload: &Payload, recorded: &[u8], what: &str) {
        let framed = wire(payload, 0, payload.reliable, false);
        // The same four bits `packet.rs` 100-102 calls `FLAG_BITS`, spelled out
        // because that constant is private: everything else in the byte is
        // defined as zero and is not compared.
        let bits =
            PacketFlags::ZEROCODED | PacketFlags::RELIABLE | PacketFlags::RESENT | PacketFlags::ACK;
        assert_eq!(
            framed[0] & bits,
            recorded[0] & bits,
            "{what}: the emitted flags are not the recorded ones, so the (400) \
             went out coded or unreliable where the pin sent it reliable and \
             unencoded"
        );
        assert_eq!(
            framed[HEADER_SIZE - 1],
            recorded[HEADER_SIZE - 1],
            "{what}: the extra length, which the pin writes 0"
        );
    }

    /// The text a row measured, from whichever of the two forms the fixture holds it.
    fn text(verbatim: Option<&str>, fill: Option<&str>, units: Option<usize>) -> String {
        match (verbatim, fill, units) {
            (Some(text), None, None) => text.to_owned(),
            (None, Some(fill), Some(units)) => {
                let byte = unhex(fill);
                assert!(
                    !byte.is_empty(),
                    "a repeated text with no character to repeat it"
                );
                let mut out = Vec::with_capacity(byte.len() * units);
                for _ in 0..units {
                    out.extend_from_slice(&byte);
                }
                String::from_utf8(out).expect("the repeated fill is UTF-8")
            }
            _ => panic!("the row carries neither a verbatim text nor a repeat"),
        }
    }

    /// The (400) against the recording, for all eleven cases.
    ///
    /// This is not a round trip. The recording is the pinned assembly's own output —
    /// `LLClientView.SendUserInfoReply` at Pin10, collected at `LLUDPServer.SendPacket`
    /// (687-709) and serialised with OpenMetaverse's own `ToBytes` and
    /// `Helpers.ZeroEncode` — and nothing here produces the expected bytes; it reads
    /// them out of the fixture and asks Ferroan's sender for the same three arguments.
    ///
    /// What it witnesses is the three field choices at 4460-4464 and the one-argument
    /// `Utils.StringToBytes` at 4463: `DirectoryVisibility`'s two literals and their
    /// terminator, `IMViaEMail` as a bool byte, `AgentID` as the circuit's own id and
    /// not a parameter, and the email's bytes including the NUL the rule appends. A
    /// sender that swapped the two literals, dropped the terminator, wrote the email
    /// as the text's raw UTF-8 or wrote the bot's id instead of the asker's goes red
    /// here and not in a comment. The four fields that never part company — the id,
    /// the bool, the literal and its length — are asserted on all eleven cases: off
    /// the bytes the circuit queued for the ten it admits, and off the reply the
    /// sender built for the one it refuses, since nothing is queued there to decode.
    /// The body and the email are asserted on those same ten, whole: the three NUL
    /// cases among them are compared byte for byte like the rest, because the rule
    /// [`user_info_email`] now follows is the one the pinned source states and the
    /// recording agrees with it on all three.
    #[test]
    fn the_forty_hundred_is_the_recorded_bytes_for_every_case() {
        let recording = recording();
        assert_eq!(
            recording.pin, PIN,
            "the recording is from this module's pin"
        );
        assert_eq!(
            recording.cases.len(),
            11,
            "ten under the width and one past it"
        );
        let expect = expect_for(&recording);
        let mut compared = 0;
        for case in &recording.cases {
            let email = text(
                case.email.as_deref(),
                case.email_repeat_hex.as_deref(),
                case.email_repeat_units,
            );
            assert_eq!(
                email.chars().count(),
                case.email_units,
                "{}: units",
                case.name
            );
            assert_eq!(email.len(), case.email_bytes, "{}: bytes", case.name);
            let reply = case
                .reply
                .as_ref()
                .unwrap_or_else(|| panic!("{}: the pin sent nothing", case.name));
            assert_eq!(case.sent, 1, "{}: the sender raised one packet", case.name);
            assert_eq!(case.threw, None, "{}: the sender threw", case.name);
            assert_eq!(reply.wire_threw, None, "{}: the wire threw", case.name);
            assert_eq!(reply.kind, "UserInfoReply", "{}: the packet", case.name);
            assert_eq!(
                reply.email_units_of_input, case.email_units,
                "{}",
                case.name
            );
            // The header the pin's packet carried: none of the eleven is coded, which
            // is unlike the (171) and (172) `botprofile.json` records and agrees with
            // `UserInfoReply`'s `Unencoded` declaration (`message_template.msg`
            // 8632-8643, carried in the fixture's own `template` field). Ferroan's
            // framing takes this flag from the template and not from a length
            // estimate, so the two agree. The recorded `zero_len` is what the coded
            // form would have been, and it is shorter than the plain form on every one
            // of the eleven — so a reader comparing sizes alone would conclude the pin
            // coded these and not the template did.
            //
            // This reads the *recording*, and on its own it witnesses nothing about
            // Ferroan: it would stay green with the circuit coding the (400) anyway.
            // The emitted half is `assert_header_is_the_recorded_header` below, which
            // compares the byte the socket gets against this one.
            assert!(!reply.zerocoded, "{}: the packet header", case.name);
            assert!(
                reply.zero_len <= reply.plain_len,
                "{}: the coded form is the shorter one",
                case.name
            );
            let mut state = state(expect.agent_id);
            state
                .send_user_info_reply(&expect, case.im_via_email, case.visible, &email)
                .expect("the (400) queued");
            // The one case the circuit refuses, and the reason it is the only one.
            // The cut email leaves a 65573-byte datagram against `udp.datagram`'s
            // 4096, so `encode_payload` answers `TooLarge` with that limit already
            // reported, `send_user_info_reply` lets it through and nothing is
            // queued: the viewer gets no (400) at all, and not a truncated field.
            // The pin instead sends its 70039-byte body under a `Variable 2` count
            // that cannot hold it. It is not the reliable window and not
            // `udp.unacked`, neither of which `enqueue_task` reads.
            let refused = case.name == "email-past-the-width";
            assert_eq!(
                state.pending_task.len(),
                if refused { 0 } else { 1 },
                "{}: the (400) is queued whole, or refused whole and not sent short",
                case.name
            );
            // The four fields that never part company. On the ten the circuit
            // admits they come off the bytes it queued, which is the wire form; on
            // the refused eleventh there are no bytes to decode, so they come off
            // the reply the sender built and the same four fills are what is
            // compared against the recording.
            //
            // Every right-hand side below is the *recording's* — `reply.agent_id`,
            // `reply.im_via_email`, `reply.directory_visibility_hex` and
            // `reply.directory_visibility_len` — and the fixture carries all four
            // whole for the refused row, cutting only `email_hex`, `plain_hex` and
            // `zero_hex`. The left-hand side is the only part that cannot be the
            // recording's, because nothing was queued to read it from, and the one
            // call that can produce it is the call `send_user_info_reply` itself
            // makes at 102 with these same three arguments. So the rebuild is not a
            // second opinion that could disagree with the sender: it is the sender's
            // own fill, and what the four assertions witness is that those fills are
            // the ones the pin wrote. What they cannot witness is a divergence
            // *inside* the fill, and the ten admitted cases cover that, decoding the
            // same four fields off bytes that went through the queue.
            let queued = state.pending_task.front();
            // The header before the body, and before anything is decoded: the
            // flags byte the circuit emitted against the one the pin wrote. The
            // refused eleventh has no payload and no `plain_hex`, so there is
            // nothing to compare and the four fills below carry that case.
            if let Some(payload) = queued {
                let recorded = unhex(reply.plain_hex.as_deref().expect("recorded whole"));
                assert_header_is_the_recorded_header(payload, &recorded, &case.name);
            }
            let decoded = match queued {
                Some(payload) => {
                    let (id, len) = MsgId::decode(&payload.bytes).expect("the packet id parses");
                    assert_eq!(id, UserInfoReply::ID, "{}: the packet id", case.name);
                    UserInfoReply::decode(&payload.bytes[len..]).expect("the queued packet decodes")
                }
                None => user_info_reply(&expect, case.im_via_email, case.visible, &email),
            };
            assert_eq!(
                decoded.agent_data.agent_id.to_string(),
                reply.agent_id,
                "{}: the asker's own id",
                case.name
            );
            assert_eq!(
                decoded.user_data.im_via_e_mail, reply.im_via_email,
                "{}: IMViaEMail",
                case.name
            );
            assert_eq!(
                hex(&decoded.user_data.directory_visibility),
                reply.directory_visibility_hex,
                "{}: DirectoryVisibility",
                case.name
            );
            assert_eq!(
                decoded.user_data.directory_visibility.len(),
                reply.directory_visibility_len,
                "{}: DirectoryVisibility's length",
                case.name
            );
            if refused {
                // The body and the email stay out for this case: the fixture holds
                // the two ends of the pin's 70001-byte array and not all of it, so
                // there is no recorded body to compare, and what the case witnesses
                // is the refusal and not a wire form.
                continue;
            }
            let payload = queued.expect("the ten the circuit admits carry one datagram");
            let want = unhex(reply.plain_hex.as_deref().expect("recorded whole"));
            assert_eq!(
                payload.bytes,
                want[HEADER_SIZE..],
                "{}: the body is not the recorded body",
                case.name
            );
            assert_eq!(
                payload.bytes.len() + HEADER_SIZE,
                reply.plain_len,
                "{}: the length the pin's writer reported",
                case.name
            );
            assert_eq!(
                hex(&decoded.user_data.e_mail),
                reply.email_hex.as_deref().unwrap_or_default(),
                "{}: EMail",
                case.name
            );
            assert_eq!(
                decoded.user_data.e_mail.len(),
                reply.email_len,
                "{}: EMail's length",
                case.name
            );
            compared += 1;
        }
        assert_eq!(compared, 10, "the ten cases the circuit admits, whole");
    }

    /// The case the row is named for: a region with no subscriber still answers a
    /// (399), and answers these three and not nothing
    /// (`LLClientView.cs` 9552, the `else` of `HandleUserInfoRequest`).
    #[test]
    fn the_no_subscriber_answer_is_the_recorded_one() {
        let recording = recording();
        let case = recording
            .cases
            .iter()
            .find(|case| case.name == "no-subscriber")
            .expect("the recording holds the no-subscriber case");
        assert!(!case.im_via_email, "IMViaEMail is false at 9552");
        assert!(case.visible, "DirectoryVisibility is true at 9552");
        assert_eq!(case.email, Some(String::new()), "and the email is empty");
        let reply = case.reply.as_ref().expect("and the packet went out");
        // 4461's `"default"`, through the one-argument rule: seven bytes and the
        // terminator the rule appends, and `Variable 1`'s count is that eight.
        assert_eq!(reply.directory_visibility_hex, "64656661756c7400");
        assert_eq!(reply.directory_visibility_len, 8);
        assert_eq!(reply.email_len, 0, "and the email field carries nothing");
    }

    /// `Utils.StringToBytes`'s one-argument rule, row by row, against the field this
    /// module's `EMail` goes through.
    ///
    /// Fourteen of the fifteen rows agree and one does not, and the one is named here
    /// so that it stays named: `past-the-width` is the row past the bound, where
    /// [`user_info_email`] cuts at 65535 and reports under
    /// `client.user-info-email-bytes` while the pin allocates 70001 and writes a u16
    /// count that cannot hold it.
    /// `the_email_past_the_width_is_cut_here_and_truncated_at_the_pin` is the
    /// decision that records that parting, and this test is what keeps it measured —
    /// it fails if Ferroan's rule changes and it fails if the pin's does, because
    /// either move changes the set below.
    ///
    /// The rule itself is read out of the pinned source and not fitted to these rows.
    /// [docs/REFERENCES.md](../../../docs/REFERENCES.md) line 14 names the
    /// `libopenmetaverse` checkout at
    /// `a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b`, and there
    /// `OpenMetaverse.Types/UtilsConversions.cs` states the count (2398-2446, less
    /// one at 2439-2443 when the text's last code unit is a NUL), the allocation of
    /// `count + 1` (1984), the copy that stops at the first NUL (2050-2052) and the
    /// terminator the writer puts at `[count]` (1986). The five rows that rule turned
    /// on — `nul-leading`, `nul-trailing`, `nul-only-twice`, `wide-then-nul` and
    /// `two-nuls-ending` — are the ones no rule fitted to the fixture could explain,
    /// and they now agree with the source and with the recording together, which is
    /// the pair of witnesses the rule needed.
    #[test]
    fn the_email_field_agrees_with_the_recorded_rule_on_fourteen_rows_and_parts_on_one() {
        let recording = recording();
        let mut parting: Vec<&str> = Vec::new();
        let mut agreed = 0;
        for row in &recording.strings {
            let email = text(
                row.text.as_deref(),
                row.text_repeat_hex.as_deref(),
                row.text_repeat_units,
            );
            assert_eq!(email.chars().count(), row.text_units, "{}: units", row.name);
            assert_eq!(email.len(), row.text_bytes, "{}: bytes", row.name);
            // Where the text's first U+0000 is, which is what makes the row's name
            // true rather than asserted: a row called `nul-leading` whose text carried
            // no NUL would measure nothing and still pass every line below.
            // Counted in code units, as the fixture names the field, and not in
            // bytes: `wide-then-nul` puts its NUL at unit 2 and byte 3, and a byte
            // search would part on that one row alone.
            let found = email
                .chars()
                .position(|character| character == '\0')
                .and_then(|at| i64::try_from(at).ok());
            let named = (row.nul_at_units >= 0).then_some(row.nul_at_units);
            assert_eq!(found, named, "{}: the NUL the row is named for", row.name);
            let got = user_info_email(&email);
            let same = match row.out_hex.as_deref() {
                // The two rows past 4096 bytes: the fixture holds their ends and
                // their length, so the length is all that can be compared.
                None => got.len() == row.out_len,
                Some(hex) => got == unhex(hex),
            };
            if same {
                agreed += 1;
            } else {
                parting.push(row.name.as_str());
            }
        }
        assert_eq!(recording.strings.len(), 15, "fifteen texts were measured");
        assert_eq!(
            parting,
            vec!["past-the-width"],
            "the one row past the bound, where the cut is the decision and not a divergence"
        );
        assert_eq!(agreed, 14, "and the fourteen the rule answers whole");
    }

    /// The one row where Ferroan's bound and the pin's uncapped array part company,
    /// and the reason the parting is a decision and not an oversight.
    ///
    /// `UserInfoReply`'s `UserData.EMail` is `Variable 2`
    /// (`message_template.msg` 8641), so the count the packet writes is a u16. The
    /// pin sizes its array from the caller's whole text and caps nothing
    /// (`UserProfileModule` hands `SendUserInfoReply` a string the profile service
    /// answered), so at 70000 bytes it writes a count of 4465 over a 70001-byte
    /// body — the TB354 class. [`user_info_email`] cuts at 65535 and reports under
    /// `client.user-info-email-bytes`, which is the divergence
    /// AGENTS.md §1 asks to be recorded; the recording is what says the pin really
    /// does write the long body.
    #[test]
    fn the_email_past_the_width_is_cut_here_and_truncated_at_the_pin() {
        let recording = recording();
        let case = recording
            .cases
            .iter()
            .find(|case| case.name == "email-past-the-width")
            .expect("the recording holds the row past the width");
        let reply = case.reply.as_ref().expect("and the pin sent it");
        assert_eq!(case.email_units, 70_000, "the text is 70000 units of 'n'");
        assert_eq!(
            reply.email_len, 70_001,
            "the array is the whole text plus one"
        );
        assert_eq!(
            reply.plain_len, 70_039,
            "and the packet carries all of it, so the u16 count truncated"
        );
        // A constant frame over the array: every other row's `plain_len` is 38 plus
        // its `email_len`, and this one is too, which is what says the writer put the
        // whole array down and wrote a count that could not hold it. 70001 leaves
        // 4465, so a viewer reading the field gets 4465 bytes of a 70001-byte body.
        assert_eq!(
            reply.plain_len,
            38 + reply.email_len,
            "over a constant frame"
        );

        // Ferroan's side of the same input, measured on the field and not on the
        // circuit: the cut is at the width the declaration gives, the cut is the fill
        // and not a garbled tail, and the datagram it would have framed is 4466 bytes
        // shorter than the pin's — which is why `the_forty_hundred_is_the_recorded_
        // bytes_for_every_case` finds the circuit refusing it whole rather than
        // sending it short.
        let email = text(
            case.email.as_deref(),
            case.email_repeat_hex.as_deref(),
            case.email_repeat_units,
        );
        let cut = user_info_email(&email);
        assert_eq!(
            cut.len(),
            USER_INFO_EMAIL_MAX,
            "cut at the width the field's declaration gives it"
        );
        assert!(
            cut.iter().all(|&byte| byte == b'n'),
            "and the cut is the fill and not a garbled tail"
        );
        assert_eq!(
            reply.plain_len - (38 + USER_INFO_EMAIL_MAX),
            4466,
            "so the pin's body is 4466 bytes longer than the one Ferroan would frame"
        );
        // And the number that puts it past the datagram bound, measured on the
        // message rather than argued: the reply this sender builds for that input
        // frames to 65573 bytes against `udp.datagram`'s 4096, so `encode_payload`
        // answers `TooLarge`, the circuit queues nothing and the viewer receives no
        // (400). The refusal itself is witnessed in
        // `the_forty_hundred_is_the_recorded_bytes_for_every_case`, which is the one
        // place it happens.
        let expect = expect_for(&recording);
        let datagrams = user_info_reply(&expect, case.im_via_email, case.visible, &email)
            .split_datagrams()
            .expect("the pin does not split this message");
        assert_eq!(
            datagrams.len(),
            1,
            "one datagram carrying the whole message, as the pin's sender sends it"
        );
        assert_eq!(
            datagrams[0].len() + HEADER_SIZE,
            38 + USER_INFO_EMAIL_MAX,
            "the cut reply frames to 65573 bytes"
        );
        assert!(
            datagrams[0].len() + HEADER_SIZE > MAX_DATAGRAM,
            "which is past `udp.datagram`'s 4096, so the circuit refuses it whole"
        );
    }
}
