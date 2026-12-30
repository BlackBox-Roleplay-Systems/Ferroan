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
//     (EventManager_OnNewClient 190-196, HandleAvatarPickerRequest 240-247)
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

use ferroan_protocol::{Writer, string_to_bytes_uncapped_within};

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
    // `str::len` is the UTF-8 byte count, which is what `osUTF8GetBytesCount`
    // counts and what `tmp.Length` casts (`UtilsConversions.cs` 1981).
    let length = text.len() + 1;
    if length > PICKER_NAME_BYTES {
        ferroan_diag::drop_bound(
            ferroan_diag::CLIENT_AVATAR_PICKER_NAME_BYTES,
            Kind::Hard,
            PICKER_NAME_BYTES as u64,
            length as u64,
            "avatar-picker",
        );
    }
    string_to_bytes_uncapped_within(text, PICKER_NAME_BYTES)
}
