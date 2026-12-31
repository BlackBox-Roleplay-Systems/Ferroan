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
//     (SendAvatarPickerReply 3096-3160, AvatarPickerReplyHeader 3089-3094,
//       HandleAvatarPickerRequest 9527-9537, and the async registration at
//       8567 over m_asyncPacketProcess at 555)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLUDPServer.cs (MAXPAYLOAD 239)
//   Source/OpenSim.Region.CoreModules/Framework/UserManagement/UserManagementModule.cs
//     (EventManager_OnNewClient 190-195, HandleAvatarPickerRequest 240-247)
//   OpenMetaverse.Types/UtilsConversions.cs (BytesToString 1894-1902,
//     StringToBytes 1976-1988) in libopenmetaverse
//     @ a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The (28) is written field for field in the pin's order and through its own
// flush rule at 3137, `pos >= LLUDPServer.MAXPAYLOAD - 120`, and not through
// `Packet.ToBytesMultiple`'s packing: `SendUDPPacket` does not split a buffer it
// is handed, so the pin's datagram boundaries are the method's own and the two
// rules disagree for the same user list. What is Ferroan's own — the four-per-
// circuit cap, the queue the job rides and the 256-datagram backstop — is in
// `MAX_AVATAR_PICKERS`'s and `MAX_AVATAR_PICKER_DATAGRAMS`'s docs and in
// docs/limits/client.avatar-pickers.md and
// docs/limits/client.avatar-picker-datagrams.md. The query text is read through
// `Utils.BytesToString`, which `message_str` in `circuit.rs` already ports and
// which is not `ferroan_protocol::field_str`.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The circuit's avatar-picker door (Q920, row P6.46): the viewer's (26) people
//! search, the job it puts on this circuit's one async engine, and the (28)
//! `AvatarPickerReply` the region's answer becomes.
//!
//! C# registers the (26) async (`LLClientView.cs` 8567,
//! `new(HandleAvatarPickerRequest, true)`) and `ProcessPacketMethod` (777-791)
//! puts the whole handler on the client's `m_asyncPacketProcess` engine (555), so
//! the loop keeps answering pings, resends, ACKs and `AgentUpdate`s while the
//! account service is asked; this file is that half of the shape, and
//! [`super::circuit_presence`]'s bridge is the one it copies. Unlike
//! [`super::circuit_avatar_properties`]'s — which spawns a task per request
//! because the (169)'s NPC arm calls no service — the (26) joins
//! [`super::AsyncEngine`]'s queue, because `UserManagementModule.GetUserData`
//! holds an HTTP post and the pin runs it one at a time on the engine the (261)
//! methods share.
//!
//! The region answers with the users and nothing else. The `QueryID` the (28)
//! echoes rides the job ([`super::PickerJob`]) because
//! `HandleAvatarPickerRequest` (`LLClientView.cs` 9527-9537) reads it off the
//! packet and hands it to `OnAvatarPickerRequest`, and the circuit does not hold
//! the packet by the time the region answers.

use super::*;

use ferroan_protocol::{Writer, string_to_bytes_uncapped_len, string_to_bytes_uncapped_within};

/// The pin's `pos` at which the first row starts, in `UDPPacketBuffer.Data`
/// offsets: 43 (`LLClientView.cs` 3114, `int pos = 43`). A Ferroan [`Payload`] holds the
/// datagram without its 6-byte LLUDP header
/// (`crates/ferroan-protocol/src/packet.rs` 90, added by
/// [`ferroan_protocol::packet::raw_len`]), so the same point here is 37: 4 for
/// the message number and 32 for `AgentData`'s two ids.
const PICKER_ROWS_AT: usize = 37;

/// The pin's flush test, `pos >= LLUDPServer.MAXPAYLOAD - 120`
/// (`LLClientView.cs` 3137 over `LLUDPServer.cs` 239): 1080 in `Data` offsets,
/// 1074 in `Payload` offsets.
const PICKER_FLUSH: usize = 1074;

/// The (28)'s one-byte name field: `Utils.StringToBytes(name)` answers the text's
/// whole UTF-8 length plus one for the terminator
/// (`UtilsConversions.cs` 1976-1988 at the libopenmetaverse pin), and the pin
/// writes that length through `(byte)tmp.Length` (`LLClientView.cs` 3122 and
/// 3129), so a name of 255 UTF-8 bytes makes a 256-byte array and a length byte
/// of **0** with 256 bytes copied after it. Ferroan cuts the array to the field's
/// width first and reports the cut, under `client.avatar-picker-name-bytes`; the
/// divergence and why the stricter figure is the right one are in
/// [docs/limits/client.avatar-picker-name-bytes.md](../../../docs/limits/client.avatar-picker-name-bytes.md).
const PICKER_NAME_BYTES: usize = 255;

impl State {
    /// `HandleAvatarPickerRequest` (`LLClientView.cs` 9527-9537 at Pin10
    /// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) queued on this circuit's one
    /// async engine: the count against [`MAX_AVATAR_PICKERS`], the job on
    /// [`AsyncEngine::jobs`], and nothing else on the circuit's own loop.
    ///
    /// The handler reads `AgentData.AgentID`, `AgentData.QueryID` and
    /// `Utils.BytesToString(querydata.Name)` and nothing else. The `AgentID` is
    /// this circuit's own and is not carried — the worker posts to the agent it
    /// was started with, as [`super::GenericJob`] does — and the same-agent check
    /// the decode chain already ran covers it.
    ///
    /// The query is [`message_str`]'s text, `Utils.BytesToString`
    /// (`UtilsConversions.cs` 1894-1902 at the libopenmetaverse pin): the UTF-8
    /// with **one trailing** NUL dropped and an embedded one kept. It is not
    /// [`ferroan_protocol::field_str`], which stops at the *first* NUL and would
    /// answer a different string for a query the viewer wrote with one inside,
    /// and that string is what reaches both the account service and the region's
    /// cache prefix match. The text is then handed to the region **raw**:
    /// `GetUserData` passes its `query` argument straight to `GetUserAccounts`
    /// (`UserManagementModule.cs` 287) and trims nothing, and the lower-cased
    /// form the cache leg matches with (310) is the region's own.
    ///
    /// The query's own width needs no bound of its own, and the bound is
    /// structural rather than a limit id. The template's field is
    /// `Variable 1` (`crates/ferroan-protocol/message_template.msg`,
    /// `AvatarPickerRequest.Data.Name`), so the decoder cannot hand back more
    /// than 255 bytes whatever the packet carried, and the inbound path refuses a
    /// datagram past [`MAX_DATAGRAM`] with `udp.datagram` before the decode runs;
    /// `docs/limits/client.generic-requests.md`'s closing paragraph is the
    /// precedent for declining an id on exactly those two grounds, and
    /// [docs/found/Q920.md](../../../docs/found/Q920.md) names the decline.
    /// Nothing in the HTTP layer bounds what is *posted* —
    /// [`ferroan_http`]'s `FormOptions` carries a timeout and a reply bound and
    /// no request size — so the two bounds on the post are the 255 bytes the
    /// field cannot exceed and the deadline the region gives the call. What comes
    /// back is bounded separately by the region's own `MAX_SERVICE_REPLY`, 1 MiB.
    pub(super) fn request_avatar_picker(
        &mut self,
        expect: &CircuitExpect,
        request: &AvatarPickerRequest,
    ) -> Result<(), CircuitError> {
        // The engine and its queue are created together with the login scene, so
        // a circuit without one has no bridges and no count, and this is the
        // whole of the test for both.
        let Some(engine) = self.async_engine.clone() else {
            return Ok(());
        };
        let query_id = request.agent_data.query_id;
        let query = message_str(&request.data.name);
        let waiting = engine.picker.fetch_add(1, Ordering::AcqRel);
        if waiting >= MAX_AVATAR_PICKERS {
            engine.picker.fetch_sub(1, Ordering::AcqRel);
            ferroan_diag::drop_bound(
                ferroan_diag::CLIENT_AVATAR_PICKERS,
                Kind::Hard,
                MAX_AVATAR_PICKERS as u64,
                waiting as u64 + 1,
                "avatar-picker",
            );
            return Ok(());
        }
        let job = AsyncJob::Picker(Box::new(PickerJob {
            agent: expect.agent_id,
            query_id,
            call: SceneCall::AvatarPicker { query },
        }));
        match engine.jobs.try_send(job) {
            Ok(()) => Ok(()),
            // The worker is gone, which is the circuit's: its serve loop has
            // dropped the answer channel and nothing is answered for.
            Err(mpsc::error::TrySendError::Closed(_)) => {
                engine.picker.fetch_sub(1, Ordering::AcqRel);
                Ok(())
            }
            // Unreachable while the count holds: every admitted job occupies a
            // slot of the same depth until the worker finishes it. Reported
            // rather than swallowed, as the answer channel's own full arm is.
            Err(mpsc::error::TrySendError::Full(_)) => {
                engine.picker.fetch_sub(1, Ordering::AcqRel);
                ferroan_diag::drop_bound(
                    ferroan_diag::CLIENT_AVATAR_PICKERS,
                    Kind::Hard,
                    MAX_AVATAR_PICKERS as u64,
                    MAX_AVATAR_PICKERS as u64 + 1,
                    "avatar-picker",
                );
                Ok(())
            }
        }
    }

    /// The serve loop's arm for one finished answer.
    ///
    /// `LLClientView.SendAvatarPickerReply` (3096-3160 at Pin10
    /// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) writes the whole reply into
    /// one `UDPPacketBuffer` by hand and flushes it every time `pos` reaches
    /// `LLUDPServer.MAXPAYLOAD - 120`, 1080 (3137 over `LLUDPServer.cs` 239),
    /// each flush leaving through `SendUDPPacket` on the Task category (3110,
    /// 3141 and 3158) and the buffer's own header carrying
    /// `Helpers.MSG_RELIABLE` (3090). `SendUDPPacket` does not split a buffer it
    /// is handed, so the pin's datagram boundaries are this method's own and not
    /// `LLUDPServer.SendPacket`'s `ToBytesMultiple` packing: Ferroan's generated
    /// splitter would cut the same list at a different place
    /// (`crates/ferroan-protocol/src/split.rs` 96 and 100, the 1400-byte MTU
    /// trigger and the 1200-byte pack size), so the framing is written here and
    /// the template supplies only the field encoders.
    ///
    /// An empty list is its own branch and not the tail of an empty loop: 3106-3112
    /// writes `data[42] = 0`, sets `DataLength = 43` and returns, so a search that
    /// found nobody — and a region with no account service, whose guard
    /// (`UserManagementModule.cs` 278-279) answers an empty list before either
    /// pass runs — still sends one 43-byte (28).
    pub(super) fn send_avatar_picker_reply(
        &mut self,
        expect: &CircuitExpect,
        query_id: Uuid,
        users: Vec<ScenePickerUser>,
    ) -> Result<(), CircuitError> {
        let agent_id = expect.agent_id;
        let mut datagrams: Vec<Vec<u8>> = Vec::new();
        if users.is_empty() {
            datagrams.push(picker_datagram(agent_id, query_id, &[]));
        } else {
            // The pin's walk (3114-3159): write the row, count it, and flush when
            // `pos` has reached the threshold. A flush that lands on the last user
            // does not re-arm — 3142's `u < users.Count - 1` is false, so `count`
            // is zeroed at 3151 and the tail send at 3154-3159 does not fire — and
            // the same holds here, because the batch is cleared with the flush.
            let mut batch: Vec<(Uuid, Vec<u8>, Vec<u8>)> = Vec::new();
            let mut pos = PICKER_ROWS_AT;
            for user in &users {
                let first = picker_name(&user.first);
                let last = picker_name(&user.last);
                pos += 16 + 1 + first.len() + 1 + last.len();
                batch.push((user.id, first, last));
                if pos >= PICKER_FLUSH {
                    datagrams.push(picker_datagram(agent_id, query_id, &batch));
                    batch.clear();
                    pos = PICKER_ROWS_AT;
                }
            }
            if !batch.is_empty() {
                datagrams.push(picker_datagram(agent_id, query_id, &batch));
            }
        }
        // The pin bounds a segment and not their number, so this backstop is
        // Ferroan's own; `MAX_AVATAR_PICKER_DATAGRAMS` carries the arithmetic and
        // a legal reply cannot reach it.
        if datagrams.len() > MAX_AVATAR_PICKER_DATAGRAMS {
            ferroan_diag::drop_bound(
                ferroan_diag::CLIENT_AVATAR_PICKER_DATAGRAMS,
                Kind::Hard,
                MAX_AVATAR_PICKER_DATAGRAMS as u64,
                datagrams.len() as u64,
                "avatar-picker",
            );
            datagrams.truncate(MAX_AVATAR_PICKER_DATAGRAMS);
        }
        // The whole reply joins the task outbox whole or not at all, as
        // [`State::enqueue_task`] puts a message that splits, and the outbox's own
        // 1024 (`udp.task-outbox`) is the outer bound. A refused reply leaves
        // nothing queued and the readout has already gone out, so the serve loop
        // must not stop for it.
        if let Err(bound) = self.admits_whole(datagrams.len()) {
            self.refuse_whole_message(bound);
            return Ok(());
        }
        for bytes in datagrams {
            self.pending_task.push_back(Payload {
                bytes,
                // `AvatarPickerReply` is `Unencoded` in the template, and
                // `Helpers.MSG_RELIABLE` (3090) is what the header's own flag
                // byte carries, so every flush is reliable and plain.
                coding: Coding::Plain,
                reliable: true,
            });
        }
        Ok(())
    }
}

/// One finished (26) search's answer, or nothing when the region refused the post
/// or answered [`SceneReply::Missing`]. An empty list is **not** nothing: the pin
/// sends the count=0 (28) for it (3106-3112), and so does a region with no
/// account service, whose guard returns before either pass runs
/// (`UserManagementModule.cs` 278-279).
pub(super) fn answer_picker(result: SceneResult, query_id: Uuid) -> Option<PickerAnswer> {
    match result {
        Ok(SceneReply::AvatarPicker(users)) => Some(PickerAnswer { query_id, users }),
        _ => None,
    }
}

/// One row of one datagram: the id and the two names already cut to the field's
/// width. The pin's own walk copies `Utils.StringToBytes(name)` whole after a
/// `(byte)` length (3121-3134), which is this shape wherever the name is inside
/// the field.
fn picker_datagram(agent_id: Uuid, query_id: Uuid, rows: &[(Uuid, Vec<u8>, Vec<u8>)]) -> Vec<u8> {
    let mut payload = Vec::new();
    // `FF FF 00 1C`, the pin's `0xff, 0xff, 0, 28` at 3093, written by the
    // template's own message-number encoder (`Header.ToBytes`).
    AvatarPickerReply::ID.encode(&mut payload);
    let mut w = Writer::new();
    // `m_agentId.ToBytes(data, 10)` and `QueryID.ToBytes(data, 26)` (3103-3104).
    w.uuid(agent_id);
    w.uuid(query_id);
    // `data[42] = (byte)count` (3139 and 3156), the rows in *this* datagram.
    // Every flush holds far fewer than 255 — the widest row is 528 bytes and the
    // threshold fires after two — so the cap is a backstop and not a cut.
    let count = rows.len().min(split::COUNT_MAX);
    w.u8(count as u8);
    for (id, first, last) in rows.iter().take(count) {
        // `user.Id.ToBytes(data, pos)` (3119) and the two `var1` fields beside
        // it, which is what the template's own `Data::encode` writes.
        w.uuid(*id);
        w.var1(first);
        w.var1(last);
    }
    payload.extend_from_slice(&w.buf);
    payload
}

/// One name field, cut to the (28)'s one-byte width before it is allocated, and
/// the cut reported. [`string_to_bytes_uncapped_within`] is the pin's own
/// uncapped rule narrowed to that width and answers the same encoded field for
/// every input the pin writes well-formed; past it the pin wraps its length byte
/// to 0 and copies 256 bytes, misaligning every field after it in the datagram.
/// [TB471](../../../docs/tranquillity-bugs/tb471-the-picker-writes-a-name-with-an-uncapped-length-byte.md)
/// records that write and the `Buffer.BlockCopy` throw past the 4096-byte buffer
/// beside it; the uncapped overload itself is [TB298](../../../docs/tranquillity-bugs/tb298-utils-stringtobytes-in-its.md)
/// and the cut is Ferroan's and not the reference's in both.
fn picker_name(text: &str) -> Vec<u8> {
    // The array the pin's own count sizes, terminator included, which is what
    // `tmp.Length` casts at 3122 and 3129 (`UtilsConversions.cs` 1981). It is
    // the text's UTF-8 length **less one more when the text ends in a NUL**, the
    // rule at 2439-2443 that takes the terminator out of the byte count and out
    // of the source length: `a\0` is counted as one byte and answers two, so its
    // length byte is 2 and not 3, and `\0` is counted as nothing and answers the
    // empty array at 1982-1983. The recording's `trailing-nul`, `two-nuls` and
    // `trailing-nul-name` rows are the witness, and
    // [`ferroan_protocol::string_to_bytes_uncapped_len`] is the count itself.
    let whole = string_to_bytes_uncapped_len(text);
    // Zero is the empty array the rule answers, which is not a cut and reports
    // nothing, as `dialog_wire::teleport_name`'s leading-NUL arm does for the
    // same reason.
    if whole != 0 {
        let length = whole + 1;
        if length > PICKER_NAME_BYTES {
            ferroan_diag::drop_bound(
                ferroan_diag::CLIENT_AVATAR_PICKER_NAME_BYTES,
                Kind::Hard,
                PICKER_NAME_BYTES as u64,
                length as u64,
                "avatar-picker",
            );
        }
    }
    string_to_bytes_uncapped_within(text, PICKER_NAME_BYTES)
}

#[cfg(test)]
mod tests {
    use super::*;

    use ferroan_protocol::packet;
    use std::str::from_utf8;

    /// The one case whose recorded bytes Ferroan deliberately does not
    /// reproduce. The pin writes the whole 256-byte array `Utils.StringToBytes`
    /// answers after a length byte that `(byte)tmp.Length` at 3122 has cast to
    /// **0**, so `LastName` and every row after it start one byte off and the
    /// viewer reads the rest of the datagram as garbage.
    /// [TB471](../../../docs/tranquillity-bugs/tb471-the-picker-writes-a-name-with-an-uncapped-length-byte.md)
    /// records the write, [docs/limits/client.avatar-picker-name-bytes.md](../../../docs/limits/client.avatar-picker-name-bytes.md)
    /// the cut, and `docs/found/Q920.md` §3 carries the divergence. The fixture's
    /// own `array-256-count-wraps` row is the witness: `out_len` 256 against a
    /// `count_byte` of 0.
    const WRAPPED_LENGTH_BYTE: &str = "name-array-256-count-wraps";

    /// The one case the pinned sender raised in, and so answered with **nothing
    /// at all** rather than with an empty reply: `Buffer.BlockCopy` at 3125 runs
    /// past the 4096-byte pooled buffer and throws before the send at 3141.
    /// Ferroan's bounded answer is a different behaviour on purpose, so this case
    /// witnesses a refusal and not a match.
    const THREW: &str = "name-wider-than-the-buffer";

    /// The two `name_arrays` rows past the (28)'s one-byte width, which are a cut
    /// and not a match.
    const CUTS: [&str; 2] = ["array-256-count-wraps", "array-2001-count-wraps"];

    /// The two `name_arrays` rows a Rust `String` cannot hold. The fixture stores
    /// each as U+FFFD (`efbfbd`) because that is what a lossy UTF-8 decode
    /// answers, so the input Ferroan can be given is not the input the pinned
    /// encoder saw and its answer differs for that reason and not for a rule.
    const SURROGATES: [&str; 2] = ["lone-high-surrogate", "text-then-lone-high-surrogate"];

    /// The recording of the pinned sender, `fixtures/avatar-picker/picker.json`.
    /// Generate-only: there is no `verify` mode, so the sha256 its README carries
    /// is a check a reader runs and not one the oracle runs for them, and nothing
    /// here claims one.
    #[derive(Debug, serde::Deserialize)]
    struct Recording {
        pin: String,
        header_literal_hex: String,
        viewer: String,
        constants: Constants,
        cases: Vec<Case>,
        name_arrays: Vec<NameArray>,
    }

    /// The widths and the flush threshold, each with the line of the pin it came
    /// from in the fixture's own `split_threshold_source`.
    #[derive(Debug, serde::Deserialize)]
    struct Constants {
        header_bytes: usize,
        agent_id_offset: usize,
        query_id_offset: usize,
        count_offset: usize,
        record_start: usize,
        maxpayload: usize,
        split_margin: usize,
        split_threshold: usize,
        pooled_buffer_size: usize,
    }

    #[derive(Debug, serde::Deserialize)]
    struct Case {
        name: String,
        query_id: String,
        user_count: usize,
        users: Vec<User>,
        datagram_count: usize,
        datagrams: Vec<Datagram>,
        threw: Option<String>,
    }

    /// One row of the pin's `List<UserData>`. `users` is the sender's **input**
    /// and `datagrams` is its **answer**; the two are fed and compared separately.
    #[derive(Debug, serde::Deserialize)]
    struct User {
        id: String,
        first: String,
        last: String,
    }

    #[derive(Debug, serde::Deserialize)]
    struct Datagram {
        index: usize,
        len: usize,
        hex: String,
        count: usize,
        zerocoded: bool,
        flags_reliable: bool,
        flags_zerocoded: bool,
        type_id_hex: String,
        agent_id_hex: String,
        query_id_hex: String,
        agent_id_matches: bool,
        query_id_matches: bool,
        prefix42_hex: String,
        header_literal_matches: bool,
    }

    #[derive(Debug, serde::Deserialize)]
    struct NameArray {
        name: String,
        input_utf8_hex: String,
        out_hex: Option<String>,
        out_len: Option<usize>,
        count_byte: Option<usize>,
        threw: Option<String>,
    }

    fn recording() -> Recording {
        serde_json::from_str(include_str!("../../../fixtures/avatar-picker/picker.json"))
            .expect("the recording")
    }

    fn id(text: &str) -> Uuid {
        Uuid::parse_str(text).expect("a recorded id")
    }

    fn expect(agent: Uuid) -> CircuitExpect {
        CircuitExpect {
            agent_id: agent,
            session_id: Uuid::from_u128(2),
            generation: Uuid::nil(),
            circuit_code: 1,
            region_id: Uuid::nil(),
        }
    }

    fn state(agent: Uuid) -> State {
        let mut state = State::new(
            HandshakeConfig::for_region(Uuid::nil()),
            ArrivalConfig::default(),
        );
        state.viewer_agent = agent;
        state
    }

    /// The recording's input rows as the scene's answer shape, which is what the
    /// region hands [`State::send_avatar_picker_reply`].
    fn rows(case: &Case) -> Vec<ScenePickerUser> {
        case.users
            .iter()
            .map(|user| ScenePickerUser {
                id: id(&user.id),
                first: user.first.clone(),
                last: user.last.clone(),
            })
            .collect()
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

    /// How many times one limit has been reported. `ferroan-diag` logs one line
    /// per id per minute and counts the rest, so this reads the counter and not
    /// the report; every test in this binary shares it, so a caller compares
    /// before and after and asserts a strict increase rather than an equality.
    fn hits(limit: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"drop\"}} ");
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(&prefix))
            .and_then(|count| count.parse().ok())
            .unwrap_or(0)
    }

    /// One recorded datagram against the `Payload` Ferroan queued for it.
    ///
    /// Two traps the recording sets, both taken from its own fields rather than
    /// from a slice cut by hand:
    ///
    /// * the recorded `hex` is the **whole** datagram and so carries the 6-byte
    ///   LLUDP header `crates/ferroan-protocol/src/packet.rs` 90 documents and a
    ///   [`Payload`] does not hold. `len` is that whole width, so the payload is
    ///   `hex[HEADER_SIZE..]`;
    /// * bytes 1-4 of that header are the sequence number, and the recording's are
    ///   zero because the oracle called the sender directly and no send path
    ///   assigned one. They are **not** compared. Reliability is read out of
    ///   `flags_reliable` and `flags_zerocoded` instead, which is what the header
    ///   byte the oracle did record carries (`Helpers.MSG_RELIABLE`,
    ///   `LLClientView.cs` 3090).
    fn assert_datagram(payload: &Payload, dg: &Datagram, recording: &Recording, case: &str) {
        let what = format!("{case} datagram {}", dg.index);
        let whole = unhex(&dg.hex);
        assert_eq!(
            whole.len(),
            dg.len,
            "{what}: the recorded hex and the recorded length disagree"
        );
        assert_eq!(
            payload.bytes.len(),
            dg.len - packet::HEADER_SIZE,
            "{what}: Ferroan's payload is the recording minus the LLUDP header"
        );
        assert_eq!(
            payload.bytes,
            whole[packet::HEADER_SIZE..],
            "{what}: the bytes"
        );
        // The message number the template's own encoder writes, the pin's
        // `0xff, 0xff, 0, 28` at 3093.
        assert_eq!(
            hex(&payload.bytes[..4]),
            dg.type_id_hex,
            "{what}: the message number"
        );
        // `m_agentId.ToBytes(data, 10)` and `QueryID.ToBytes(data, 26)`
        // (3103-3104), which inside a payload that has no header are at 4 and 20.
        assert_eq!(
            hex(&payload.bytes[4..20]),
            dg.agent_id_hex,
            "{what}: the agent id"
        );
        assert_eq!(
            hex(&payload.bytes[20..36]),
            dg.query_id_hex,
            "{what}: the query id"
        );
        assert!(
            dg.agent_id_matches && dg.query_id_matches,
            "{what}: the ids"
        );
        // The fixture's own self-checks, asserted rather than trusted.
        // `prefix42_hex` is the recording's first 42 bytes -- header, literal,
        // agent and query -- and `header_literal_matches` says the literal is the
        // one the pin's `AvatarPickerReplyHeader` holds (3089-3094).
        assert!(
            dg.header_literal_matches,
            "{what}: the literal is not the recorded one"
        );
        let literal = unhex(&recording.header_literal_hex);
        assert_eq!(
            literal.len(),
            recording.constants.header_bytes,
            "{what}: the recorded literal is the pin's whole header, not the message number alone"
        );
        assert_eq!(
            &whole[6..10],
            &literal[6..],
            "{what}: the literal's message-number bytes. Bytes 1-4 of the header are \
             the sequence number and are not compared."
        );
        assert_eq!(
            &whole[..42],
            unhex(&dg.prefix42_hex).as_slice(),
            "{what}: prefix42"
        );
        assert_eq!(
            payload.bytes[..36],
            unhex(&dg.prefix42_hex)[6..],
            "{what}: the payload's first 36 bytes are prefix42 minus the header"
        );
        // `data[42] = (byte)count` (3139 and 3156), which inside a payload is 36:
        // the rows in *this* datagram, and not the rows in the reply.
        assert_eq!(
            usize::from(payload.bytes[36]),
            dg.count,
            "{what}: the row count"
        );
        // `Helpers.MSG_RELIABLE` (3090), and `Unencoded` in the template, which
        // is why the fixture carries no zero-coded form for any row.
        assert_eq!(
            dg.zerocoded, dg.flags_zerocoded,
            "{what}: its own two flags"
        );
        assert!(dg.flags_reliable, "{what}: the pin sent it reliable");
        assert_eq!(payload.reliable, dg.flags_reliable, "{what}: reliability");
        assert_eq!(
            payload.coding,
            if dg.zerocoded {
                Coding::Zero
            } else {
                Coding::Plain
            },
            "{what}: coding"
        );
    }

    /// Fourteen of the recording's sixteen cases are the bytes Ferroan sends: the
    /// same datagrams in the same order, the same widths, the same per-datagram row
    /// counts, the same two ids, the same message number, and the same reliability.
    ///
    /// The two left out are `THREW`, where the pin raised and sent nothing, and
    /// `WRAPPED_LENGTH_BYTE`, where the pin's length byte wrapped; each has its own
    /// test and each is a divergence and not a match.
    ///
    /// Every expectation comes from the fixture and from nothing Ferroan
    /// computes, including the split boundaries: the flush at
    /// `split-after-the-twenty-sixth-user`, the flush on the last user at
    /// `split-on-the-last-user`, and the five 58-row datagrams plus the ten-row
    /// tail at `three-hundred-users` are the recording's, and
    /// `send_avatar_picker_reply`'s own `pos` arithmetic is what is being checked
    /// against them.
    #[test]
    fn the_pin_s_answer_is_the_bytes_ferroan_sends_for_every_case_it_answered_well() {
        let recording = recording();
        assert_eq!(
            recording.pin, "7dbaf74dd6d4c520d31875b7e37a31fade29323a",
            "the recording is not of the pin this port cites"
        );
        let agent = id(&recording.viewer);
        let expect = expect(agent);
        let mut matched = 0;
        for case in &recording.cases {
            if case.threw.is_some() || case.name == WRAPPED_LENGTH_BYTE {
                continue;
            }
            matched += 1;
            let users = rows(case);
            assert_eq!(
                users.len(),
                case.user_count,
                "{}: the input rows",
                case.name
            );
            let mut state = state(agent);
            state
                .send_avatar_picker_reply(&expect, id(&case.query_id), users)
                .expect("a reply queues or refuses and is never an error");
            assert_eq!(
                state.pending_task.len(),
                case.datagram_count,
                "{}: the pin flushed {} datagram(s)",
                case.name,
                case.datagram_count
            );
            assert_eq!(
                state.pending_task.len(),
                case.datagrams.len(),
                "{}: the two lists of datagrams",
                case.name
            );
            for (payload, dg) in state.pending_task.iter().zip(&case.datagrams) {
                assert_datagram(payload, dg, &recording, &case.name);
            }
        }
        assert_eq!(
            matched,
            14,
            "the fixture stopped carrying cases: {} answered well, {} raised, {} wrapped",
            matched,
            recording
                .cases
                .iter()
                .filter(|case| case.threw.is_some())
                .count(),
            recording
                .cases
                .iter()
                .filter(|case| case.name == WRAPPED_LENGTH_BYTE)
                .count()
        );
    }

    /// The empty-list shape, which is the pin's own branch at 3106-3112 and not
    /// the tail of an empty loop: one 43-byte datagram, count 0, and the query id
    /// echoed. This is also what a region with no account service answers, whose
    /// guard (`UserManagementModule.cs` 278-279) returns an empty list before
    /// either pass runs, so the region half carries the same shape as a test of
    /// its own.
    #[test]
    fn a_reply_with_no_users_is_one_short_datagram_and_not_the_tail_of_an_empty_loop() {
        let recording = recording();
        let case = recording
            .cases
            .iter()
            .find(|case| case.name == "zero-users")
            .expect("the recording carries the empty list");
        assert_eq!(case.user_count, 0);
        assert_eq!(case.threw, None, "the pin answered this one");
        let agent = id(&recording.viewer);
        let mut state = state(agent);
        state
            .send_avatar_picker_reply(&expect(agent), id(&case.query_id), Vec::new())
            .expect("an empty list is an answer and not an error");
        assert_eq!(
            state.pending_task.len(),
            1,
            "the branch at 3106-3112 sends one"
        );
        let payload = &state.pending_task[0];
        assert_eq!(
            payload.bytes.len(),
            case.datagrams[0].len - packet::HEADER_SIZE,
            "the recorded width"
        );
        assert_eq!(
            payload.bytes.len(),
            37,
            "43 on the wire, and 37 without the header"
        );
        assert_eq!(payload.bytes[36], 0, "`data[42] = 0` at 3108");
        assert_datagram(payload, &case.datagrams[0], &recording, &case.name);
    }

    /// The two constants the flush rule rests on, read off the recording rather
    /// than recomputed from `LLUDPServer.cs` 238-239. The pin measures `pos` over
    /// `UDPPacketBuffer.Data`, header included, and a [`Payload`] excludes it, so
    /// both are the recording's figure less [`packet::HEADER_SIZE`].
    #[test]
    fn the_flush_constants_are_the_recording_s_own_less_the_lludp_header() {
        let constants = &recording().constants;
        assert_eq!(
            constants.header_bytes,
            packet::HEADER_SIZE + 4,
            "the pin's 10-byte literal is Ferroan's 6-byte header plus the 4-byte message number"
        );
        assert_eq!(
            constants.record_start - packet::HEADER_SIZE,
            PICKER_ROWS_AT,
            "`int pos = 43` at 3114"
        );
        assert_eq!(
            constants.count_offset - packet::HEADER_SIZE,
            36,
            "`data[42]` at 3139 is the payload's count byte"
        );
        assert_eq!(
            constants.agent_id_offset - packet::HEADER_SIZE,
            4,
            "`m_agentId.ToBytes(data, 10)` at 3103"
        );
        assert_eq!(
            constants.query_id_offset - packet::HEADER_SIZE,
            20,
            "`QueryID.ToBytes(data, 26)` at 3104"
        );
        assert_eq!(
            constants.split_threshold,
            constants.maxpayload - constants.split_margin,
            "`pos >= LLUDPServer.MAXPAYLOAD - 120` at 3137 over `LLUDPServer.cs` 239"
        );
        assert_eq!(
            constants.split_threshold - packet::HEADER_SIZE,
            PICKER_FLUSH
        );
    }

    /// The case whose length byte wrapped, and the cut Ferroan makes instead. The
    /// pin's datagram is 317 bytes holding a 256-byte array under a length byte of
    /// 0; Ferroan's is 310 holding 255 under a length byte of 255, with the cut
    /// reported. The two are **not** equal and the test says so rather than
    /// comparing them.
    #[test]
    fn the_case_whose_length_byte_wrapped_is_a_cut_and_not_a_match() {
        let recording = recording();
        let case = recording
            .cases
            .iter()
            .find(|case| case.name == WRAPPED_LENGTH_BYTE)
            .expect("the recording carries the wrap");
        assert_eq!(case.threw, None, "the pin answered this one, wrongly");
        let dg = &case.datagrams[0];
        let row = recording
            .name_arrays
            .iter()
            .find(|row| row.name == "array-256-count-wraps")
            .expect("the fixture's own witness for the wrap");
        assert_eq!(row.out_len, Some(256), "the array the pin allocated");
        assert_eq!(row.count_byte, Some(0), "`(byte)256` at 3122");
        assert_eq!(dg.count, 1, "one row, misaligned after it");

        let agent = id(&recording.viewer);
        let before = hits(ferroan_diag::CLIENT_AVATAR_PICKER_NAME_BYTES);
        let mut state = state(agent);
        state
            .send_avatar_picker_reply(&expect(agent), id(&case.query_id), rows(case))
            .expect("a cut name is an answer and not an error");
        assert!(
            hits(ferroan_diag::CLIENT_AVATAR_PICKER_NAME_BYTES) > before,
            "the cut reported nothing under {}",
            ferroan_diag::CLIENT_AVATAR_PICKER_NAME_BYTES
        );
        assert_eq!(state.pending_task.len(), 1);
        let payload = &state.pending_task[0];
        assert_eq!(
            payload.bytes.len(),
            dg.len - packet::HEADER_SIZE - 1,
            "one byte shorter than the pin's: the array the pin copied was 256 and \
             the field holds 255"
        );
        assert_eq!(payload.bytes[36], 1, "the row count still says one");
        // The name field starts at the row's id plus its 16 bytes.
        let name_at = PICKER_ROWS_AT + 16;
        assert_eq!(
            payload.bytes[name_at], PICKER_NAME_BYTES as u8,
            "the length byte says 255"
        );
        assert!(
            payload.bytes[name_at + 1..name_at + 1 + PICKER_NAME_BYTES]
                .iter()
                .all(|&byte| byte == b'a'),
            "the 255 bytes that fit are the name's own"
        );
        assert_eq!(
            payload.bytes[name_at + 1 + PICKER_NAME_BYTES],
            0,
            "the empty last name follows at the field's own width and not one byte off"
        );
    }

    /// The case the pin raised in. It witnessed a refusal and not a reply: the
    /// viewer got no (28) at all, because `Buffer.BlockCopy` at 3125 ran past the
    /// pooled buffer and threw before the send at 3141. Ferroan's answer is
    /// deliberately different — a cut name, one datagram and a readout — so this
    /// test asserts what the pin did **not** send and what Ferroan sent instead,
    /// and does not claim the two agree.
    #[test]
    fn the_case_the_pin_threw_in_witnesses_a_refusal_and_ferroan_answers_a_cut() {
        let recording = recording();
        let case = recording
            .cases
            .iter()
            .find(|case| case.name == THREW)
            .expect("the recording carries the throw");
        let threw = case.threw.as_deref().expect("the pin raised in this case");
        assert!(
            threw.starts_with("ArgumentException"),
            "the throw the fixture records: {threw}"
        );
        assert_eq!(case.datagram_count, 0, "the send at 3141 was never reached");
        assert!(case.datagrams.is_empty());
        let name = case.users[0].first.chars().count();
        assert!(
            name > recording.constants.pooled_buffer_size,
            "the name is {} units against the {}-byte buffer it was copied into",
            name,
            recording.constants.pooled_buffer_size
        );

        let agent = id(&recording.viewer);
        let before = hits(ferroan_diag::CLIENT_AVATAR_PICKER_NAME_BYTES);
        let mut state = state(agent);
        state
            .send_avatar_picker_reply(&expect(agent), id(&case.query_id), rows(case))
            .expect("a cut name is an answer and not an error");
        assert_eq!(
            state.pending_task.len(),
            1,
            "Ferroan answers where the pin sent nothing"
        );
        let payload = &state.pending_task[0];
        assert_eq!(payload.bytes.len(), 37 + 16 + 1 + PICKER_NAME_BYTES + 1);
        assert_eq!(payload.bytes[36], 1);
        let name_at = PICKER_ROWS_AT + 16;
        assert_eq!(payload.bytes[name_at], PICKER_NAME_BYTES as u8);
        assert!(
            hits(ferroan_diag::CLIENT_AVATAR_PICKER_NAME_BYTES) > before,
            "the cut reported nothing"
        );
    }

    /// The name array the pinned encoder answers, for every row it answered
    /// without throwing, wrapping or needing a surrogate a Rust `String` cannot
    /// hold: ten of the fixture's fourteen. [`picker_name`]'s bytes are the
    /// recording's `out_hex` and its length is `out_len`, which is also the length
    /// byte the pin casts at 3122 and so the `count_byte` the row records.
    ///
    /// Three of the ten are the trailing-NUL rule at `UtilsConversions.cs`
    /// 2439-2443 that the port did not used to carry: `trailing-nul` answers 2
    /// bytes and not 3, `two-nuls` answers 2 and not 0, and `nul-only` answers the
    /// empty array. `embedded-nul` is the fourth a NUL-bearing row, and the one the
    /// copy stops at the *first* NUL rather than the last.
    #[test]
    fn the_name_array_is_the_recorded_one_for_every_row_the_encoder_answered_well() {
        let recording = recording();
        let mut matched = 0;
        for row in &recording.name_arrays {
            if CUTS.contains(&row.name.as_str()) || SURROGATES.contains(&row.name.as_str()) {
                continue;
            }
            matched += 1;
            let stored = unhex(&row.input_utf8_hex);
            let input =
                from_utf8(&stored).expect("the fixture stores every input it can hold as UTF-8");
            let got = picker_name(input);
            assert_eq!(
                got.len(),
                row.out_len.expect("a row the pinned encoder answered"),
                "{}: the array's width",
                row.name
            );
            assert_eq!(
                hex(&got),
                row.out_hex
                    .clone()
                    .expect("a row the pinned encoder answered"),
                "{}: the array",
                row.name
            );
            assert_eq!(
                row.count_byte,
                Some(got.len()),
                "{}: `(byte)tmp.Length` at 3122 is the array's own width here",
                row.name
            );
        }
        assert_eq!(
            matched,
            10,
            "the fixture stopped carrying name-array rows: {} matched, {} cut, {} witness-only",
            matched,
            CUTS.len(),
            SURROGATES.len()
        );
    }

    /// The four `name_arrays` rows Ferroan does not reproduce, and why each is not
    /// one. Two are past the field's one-byte width and are the cut; two are lone
    /// high surrogates, which cannot be held in a `String` at all, and the fixture
    /// stores each as U+FFFD so the input Ferroan can be given is not the one the
    /// pinned encoder saw.
    #[test]
    fn the_four_name_array_rows_ferroan_does_not_reproduce_are_a_cut_or_a_witness() {
        let recording = recording();
        let mut matched = 0;
        let mut cuts = 0;
        let mut witnesses = 0;
        for row in &recording.name_arrays {
            let stored = unhex(&row.input_utf8_hex);
            let input = from_utf8(&stored).expect("UTF-8 as stored");
            if CUTS.contains(&row.name.as_str()) {
                cuts += 1;
                let before = hits(ferroan_diag::CLIENT_AVATAR_PICKER_NAME_BYTES);
                let got = picker_name(input);
                assert_eq!(
                    got.len(),
                    PICKER_NAME_BYTES,
                    "{}: the field holds one byte's width and no more",
                    row.name
                );
                assert!(
                    got.len() < row.out_len.expect("the pin's own width"),
                    "{}: the pin allocated {} and the cut is shorter",
                    row.name,
                    row.out_len.expect("the pin's own width")
                );
                assert!(
                    hits(ferroan_diag::CLIENT_AVATAR_PICKER_NAME_BYTES) > before,
                    "{}: the cut reported nothing",
                    row.name
                );
                continue;
            }
            if SURROGATES.contains(&row.name.as_str()) {
                witnesses += 1;
                let got = picker_name(input);
                // `lone-high-surrogate` is the row that threw: the pinned encoder
                // walked out of its count loop with `nbytes` still 0, the
                // trailing-NUL rule at 2439-2443 took it to -1 and
                // `dstarray[nbytes]` at 1986 indexed out of bounds.
                // `text-then-lone-high-surrogate` did not: `lastc` was no longer 0,
                // so the count was not decremented, the copy loop stopped at the
                // surrogate and the pin answered the letter and its terminator,
                // dropping the surrogate without a trace. Ferroan answers the whole
                // character U+FFFD stands for, which is why neither row is matched.
                if let Some(threw) = row.threw.as_deref() {
                    assert!(
                        threw.starts_with("IndexOutOfRangeException"),
                        "{}: the throw the fixture records",
                        row.name
                    );
                }
                assert_eq!(
                    got.len(),
                    input.len() + 1,
                    "{}: Ferroan keeps the replacement character the pin dropped",
                    row.name
                );
                continue;
            }
            matched += 1;
        }
        assert_eq!(cuts, CUTS.len(), "the cut rows");
        assert_eq!(witnesses, SURROGATES.len(), "the witness-only rows");
        assert_eq!(
            matched,
            10,
            "the four rows above are not the whole fixture: {} matched in the other \
             test, {cuts} cut, {witnesses} witness-only, {} rows in all",
            matched,
            recording.name_arrays.len()
        );
        assert_eq!(matched + cuts + witnesses, recording.name_arrays.len());
    }

    /// This row's cap is at most half the depth of the one queue it shares with the
    /// presence and profile rows, which is what makes the test below a witness of
    /// the cap and not of the queue. The four admitted jobs each take a slot of
    /// `ASYNC_QUEUE`, and the fifth is refused at this row's own count before it
    /// reaches `engine.jobs` at all, so the readout the test requires names
    /// `client.avatar-pickers` and not `client.async-answers`, the depth's own id.
    /// The factor of two is the margin and not the requirement: what the `Full` arm
    /// in `request_avatar_picker` rests on is that a row at its cap cannot fill a
    /// queue whose depth is the three rows' caps added, and this row is the
    /// smallest of the three.
    ///
    /// A module-level const item and not an `assert!` inside the test, for the
    /// reason `crates/ferroan-scene/src/frame/tests/velocity_mass_replay.rs`
    /// 247-260 records there by measurement rather than by taste: clippy refuses
    /// `assert!` on a value the compiler can fold -- `assertions_on_constants`, an
    /// error here because the workspace denies warnings -- and the same relation
    /// written as a const item is a fact of the build, refused by `cargo check` and
    /// not only once a test binary exists.
    const _: () = assert!(
        ASYNC_QUEUE >= 2 * MAX_AVATAR_PICKERS,
        "this row's cap is at most half the depth of the queue it shares, so the \
         five jobs below reach it as four admitted and one refused by the cap"
    );

    /// The cap itself, driven: four searches admitted on one circuit, a fifth
    /// refused before it queues and reported under its own id. Without this the
    /// bound could be deleted or moved and every test here would stay green, since
    /// the seven above are about the (28)'s bytes and not about how many searches
    /// a circuit may have out.
    ///
    /// The scene never answers, and that is the point and not a shortcut:
    /// [`spawn_async_engine`] runs **one** job at a time (`JobEngine.cs` 71,
    /// 75-81, the pin's own concurrency), so a scene that answered at once would
    /// let the worker drain the queue between the five calls and the count fall
    /// back to zero before the fifth arrived — a probe that only counted the queue
    /// would pass a bound it does not hold. `a_ninth_profile_request_is_refused_and_reported`
    /// in `circuit_profiles.rs` is the same shape on the sibling row, and carries
    /// the same figure written out rather than read from the const.
    ///
    /// No serial guard there: the refusal moves `client.avatar-pickers` and no
    /// other test in the crate reads that counter, and the readout assertion below
    /// looks for one named line rather than at a total.
    #[tokio::test]
    async fn a_fifth_concurrent_picker_search_on_one_circuit_is_refused_under_its_own_id() {
        let agent = Uuid::from_u128(0x920);
        let mut state = state(agent);
        let posted = Arc::new(AtomicUsize::new(0));
        let counting = Arc::clone(&posted);
        let scene: LoginScene = Arc::new(move |_agent, _call| {
            counting.fetch_add(1, Ordering::AcqRel);
            SceneAnswer::wait(std::future::pending::<SceneResult>())
        });
        // `_answers` stays bound: the worker does not call the scene at all once
        // the answer channel has no receiver, and `posted` would then read 0.
        let (engine, _answers) = spawn_async_engine(scene, agent);
        state.async_engine = Some(engine);
        let installed = state
            .async_engine
            .as_ref()
            .expect("the engine is installed");
        let in_flight = Arc::clone(&installed.picker);
        let expect = expect(agent);
        let a_request = || {
            let mut request = AvatarPickerRequest::default();
            request.agent_data.agent_id = agent;
            request.data.name = b"someone\0".to_vec();
            request
        };

        assert_eq!(MAX_AVATAR_PICKERS, 4, "the limits row's bound");

        let before = hits(ferroan_diag::CLIENT_AVATAR_PICKERS);
        for _ in 0..MAX_AVATAR_PICKERS {
            state.request_avatar_picker(&expect, &a_request()).unwrap();
        }
        assert_eq!(
            in_flight.load(Ordering::Acquire),
            MAX_AVATAR_PICKERS,
            "all four are admitted and none has finished"
        );

        // The worker takes the first and holds it, so the three behind it wait.
        for _ in 0..4096 {
            if posted.load(Ordering::Acquire) > 0 {
                break;
            }
            tokio::task::yield_now().await;
        }
        assert_eq!(
            posted.load(Ordering::Acquire),
            1,
            "the worker took the first search and is still holding it"
        );

        state.request_avatar_picker(&expect, &a_request()).unwrap();
        assert_eq!(
            in_flight.load(Ordering::Acquire),
            MAX_AVATAR_PICKERS,
            "the fifth search took no place"
        );
        assert_eq!(
            posted.load(Ordering::Acquire),
            1,
            "and never reached the scene"
        );
        assert_eq!(
            hits(ferroan_diag::CLIENT_AVATAR_PICKERS),
            before + 1,
            "the fifth search reports once"
        );
        assert!(
            ferroan_diag::render().contains(
                "limit client.avatar-pickers hard drop configured=4 observed=5 \
                 route=avatar-picker"
            ),
            "the readout names the bound, the figure it was crossed at and the route"
        );
    }
}
