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
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs (4360-4372,
//     4374-4409 with the sort at 4387, the cut at 4389 and the name width at
//     4390-4392, 4411-4435, 4520-4544, and the dispatch the four methods are
//     reached from at 380, 555, 765-770, 777-791, 8536 and 8983-9014)
//   Source/OpenSim.Region.CoreModules/Avatar/UserProfiles/UserProfileModule.cs
//     (425-451 with the four registrations at 433, 439, 440 and 445)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLUDPServer.cs (238, 1327-1331)
//   Source/OpenSim.Framework.Monitoring/JobEngine.cs (66, 71, 75-81, 182-215)
//   Source/OpenSim.Framework.Servers.HttpServer/JsonRpcRequestManager.cs (90)
//   Source/OpenSim.Framework/Constants.cs (41)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
//   OpenMetaverse.Types/UtilsConversions.cs (1976-1987, 1990-2001)
//   OpenSim-NGC/libopenmetaverse @ a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b
// The four replies are written field for field in the pin's order and through
// its two `Utils.StringToBytes` overloads, six of them two-argument and two
// one-argument; the one-argument form's missing cap is TB298's reading and TB354
// captured the same shape at a second call site. `JobEngine.cs`,
// `LLUDPServer.cs` and the dispatch ranges of `LLClientView.cs` are read for
// comparison and are not transcribed. What is Ferroan's own, and both bridge
// files' limits, are recorded in `notice/q860-profile-bridges.md`.
// Ferroan changes:
// Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The circuit's profiles bridge (Q860, row P5.107): the four generic-message
//! methods `UserProfileModule` registers — `avatarclassifiedsrequest`,
//! `avatarnotesrequest`, `avatarpicksrequest` and `pickinforequest` — each one
//! spawned off the circuit's own loop and answered on a bounded channel the serve
//! loop reads, and the four reply packets those answers turn into: the (42)
//! classifieds, the (176) notes, the (178) picks and the (184) pick record.
//!
//! C# registers the *packet*, not the handler, and the two halves are separate.
//! `UserProfileModule.OnNewClient` (`UserProfileModule.cs` 433, 439, 440 and 445
//! at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) calls
//! `AddGenericPacketHandler`, which stores the handler in the client's
//! `m_genericPacketHandlers` dictionary (380, 765-770) and starts nothing. The
//! dispatch belongs to `LLClientView.HandleGenericMessage` (8983-9014), and
//! `PacketType.GenericMessage` sits in the static table as
//! `new(HandleGenericMessage, true)` (8536) — the `true` being `doAsync` — so
//! `ProcessPacketMethod` (777) queues the whole handler onto the client's
//! `m_asyncPacketProcess` job engine (786) instead of running it where the packet
//! arrived. That engine is `new JobEngine(name, name, 5000)` (555), whose third
//! argument is the idle timeout in milliseconds and leaves `m_concurrency` at its
//! default of 1 (`JobEngine.cs` 71 and 75-81, never reassigned), over a
//! `BlockingCollection<Job>` of bounded capacity 5000 (66) that `QueueJob`
//! (182-215) refuses past with a warning the caller at 786 discards. So the pin
//! runs **one** generic message at a time per client and drops the 5001st, while
//! the packet thread goes on answering pings, ACKs, movement and `AgentUpdate`s;
//! inside the job, the handler the lookup at 8992 found is invoked synchronously
//! at 9006 inside a `try` whose `catch` (9008-9012) logs and continues, so one
//! handler's JSON-RPC call — up to the ten seconds `JsonRpcRequestManager.cs` 90
//! allows — holds that single worker for its length and every message behind it
//! waits.
//!
//! Ferroan has no job engine for a circuit, so it gives one:
//! [`super::spawn_async_engine`] starts a single task per circuit over a queue
//! bounded at [`super::ASYNC_QUEUE`], which runs the jobs one at a time in the
//! order they arrived and holds every one off the frame thread.
//! [`MAX_PROFILE_REQUESTS`] is how many of these the circuit may have admitted and
//! not yet finished — the worker's one among them — where the pin's queue is 5000,
//! and Q861's four profile writes count in the same eight rather than in a ninth,
//! the pin registering all eight write events on that one engine too.
//! The bound, its readout and the reason this count is never added to the groups'
//! two are in
//! [docs/limits/client.profile-requests.md](../../../../docs/limits/client.profile-requests.md).
//!
//! One worker and not a task per request is what keeps two reads of one avatar from
//! overlapping. The second call is not made until the first has answered, so an
//! older service response cannot land after a newer one and leave the region's
//! cache holding the stale list for every viewer after it. That is the pin's own
//! order and not a Ferroan invention — its engine runs one job at a time.
//! [`super::GroupRequests`] diverged from it until Q759's first FIX, which moved
//! the seven group requests onto one worker per circuit as well, in the order the
//! viewer posted them.
//!
//! That engine is **shared with Q862's presence method**, and not merely shared in
//! the pin's sense of the two being registered on one queue: `client.generic-requests`
//! counts the other half of the same `m_genericPacketHandlers` dictionary, and a
//! worker per row let a later `requestonlinenotification` start while an earlier
//! classifieds call was pending at `UserProfileModule.cs` 563 and reach the viewer
//! ahead of the (42) that was asked for first. The pin cannot do that, since
//! `HandleGenericMessage` (9006) invokes the handler inside the one job
//! `ProcessPacketMethod` (786) queued. Each row keeps its own count and its own
//! readout; [`super::AsyncJob`] is what says which row a job came from.
//!
//! What the pin runs in the client stack and not in the module stays here, so the
//! two halves keep the pin's split: the method name's `ToLower().Trim()` and the
//! parameters' `Util.FieldToString` run in [`State::request_profile_message`]
//! below, which the decode arm of `circuit.rs` calls once the packet's ids have
//! been checked, and the (178)'s sort, its twenty-pick cut and its
//! per-pick name width run in [`State::send_picks_reply`] below, where
//! `SendAvatarPicksReply` (4374-4409) runs them. Everything the module itself
//! decides — the cache, the service call and the rows the call answers — is the
//! region's, in `crates/ferroan-region/src/profile_bridge.rs`.
//!
//! Every item is `pub(super)`, which is the visibility a private member of
//! `circuit` had before the move, by the rule the comment at the top of
//! `circuit_groups.rs` gives. The text widths are the pin's own and are not
//! bounds: the two fields written through the one-argument
//! `Utils.StringToBytes` are cut to the width the template gives and reported
//! under `client.profile-text-bytes`
//! ([docs/limits/client.profile-text-bytes.md](../../../../docs/limits/client.profile-text-bytes.md)),
//! and the other six go through the two-argument overload at the width the pin
//! passes, where the cut is the pin's and reports nothing.

use super::*;

use crate::entity_feed::agent_alert;
use ferroan_protocol::msgs::{
    AgentAlertMessage, AvatarClassifiedReply, AvatarNotesReply, AvatarPicksReply,
    ClassifiedInfoReply, PickInfoReply, avatar_classified_reply, avatar_picks_reply,
    classified_info_reply, pick_info_reply,
};
use ferroan_protocol::string_to_bytes_utils_within;

/// `LLUDPServer.MTU` (`LLUDPServer.cs` 238), the number
/// `SendAvatarPicksReply` divides by when it works out how wide each pick name
/// may be (4390).
const MTU: usize = 1400;
/// `Constants.MaxProfilePicks` (`Constants.cs` 41), the (178)'s block count
/// (4389).
const MAX_PROFILE_PICKS: usize = 20;
/// The width the two-argument `Utils.StringToBytes` is called with for the notes
/// (`LLClientView.cs` 4368) and the pick description (4533).
const NOTES_TEXT_MAX: usize = 1022;
/// The width it is called with for the pick's `Name`, `User` and `OriginalName`
/// (4532, 4535 and 4536).
const PICK_TEXT_MAX: usize = 128;
/// The per-pick name width is capped at 128 whatever `npicks` is (4391-4392), so
/// nine or fewer picks all take the cap; from ten on the derived width is below
/// it and decides — `(1400 - 128) / 10 - 1` is 126, and 20 picks take 62.
const PICK_NAME_CAP: usize = 128;
/// The one-argument `Utils.StringToBytes(str)` has no width of its own — TB298
/// read both overloads out of libopenmetaverse `OpenMetaverse.Types/
/// UtilsConversions.cs` (1976-1987 and 1990-2001) and TB354 captured the shape at
/// a second call site — so Ferroan cuts the field to the width the template gives
/// it, a `Variable 1` one-byte length and its NUL, and reports the cut under
/// `client.profile-text-bytes`. Five fields reach it: the (42) `Name` (4430),
/// the (184) `SimName` (4537) and, from Q921, the (44) `Name` (4332), `SimName`
/// (4337) and `ParcelName` (4339). `string_to_bytes` in
/// `crates/ferroan-scene/src/region_info.rs` and `sim_name_field` in
/// `crates/ferroan-scene/src/parcels/info.rs` are the same cut in
/// the other crates, each under its own id; this one carries the client's
/// own, because the packet is built here.
const PROFILE_TEXT_MAX: usize = 255;
/// The rows one (42) carries. The `Data` block count is one byte on the wire, so
/// 255 is the most a packet can name truthfully, and it is also every row the
/// generated encoder writes — `build.rs` 840-842 counts with
/// `len().min(255)` and then slices `[..count]` — so cutting here makes the cut
/// the bridge's, reported under `client.classifieds-rows`, instead of the
/// encoder's, silent. The pin cuts nothing: `SendAvatarClassifiedReply` builds
/// `new DataBlock[classifieds.Count]` (4425) and its writer writes `count % 256`
/// over a list it serialises whole, so a viewer reads a short list of the wrong
/// rows. A list longer than the datagram carries never reaches the wire at all —
/// `udp.datagram` refuses it, as every variable-block packet in this crate is —
/// so the two bounds compose and at most one of them decides what goes out.
const MAX_CLASSIFIEDS_ROWS: usize = 255;
/// The (44) `Desc` field's own width, Q921. `ClassifiedInfoReply`'s
/// `Data.Desc` is `Variable 2` in `message_template.msg` (921-947), so
/// `Writer::var2` writes a little-endian u16 length and the field carries at
/// most 65535 bytes whatever the array behind it holds — the same shape as
/// [`super::circuit_user_info::USER_INFO_EMAIL_MAX`] and for the same reason.
/// `SendClassifiedInfoReply` writes it through the one-argument
/// `Utils.StringToBytes(description)` (`LLClientView.cs` 4333 at Pin10
/// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`), which caps nothing.
const CLASSIFIED_DESC_MAX: usize = 65535;
/// `SendClassifiedInfoReply`'s maturity test (`LLClientView.cs` 4317 at Pin10
/// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`): the bits its `// if none`
/// comment reads for a classified carrying no maturity bit at all.
const CLASSIFIED_MATURITY_MASK: u8 = 0x4e;
/// The bit 4318 adds when the mask above finds none, the pin's own `// pg`.
const CLASSIFIED_MATURITY_PG: u8 = 0x04;

/// The four methods `UserProfileModule.OnNewClient` registers
/// (`UserProfileModule.cs` 433, 439, 440 and 445 at Pin10
/// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`), each in the lower-case and
/// trimmed form `AddGenericPacketHandler` (`LLClientView.cs` 765-770) stores it
/// under and `HandleGenericMessage` (8990) looks the packet's name up by. This
/// is this bridge's part of the pin's one dictionary: Q862's
/// `requestonlinenotification` is the other part (`circuit_presence.rs`) and no
/// name is in both, so the (261) arm of `circuit.rs` asks each in turn and a
/// message reaches at most one of them. `autopilot`, the fifth method the pin
/// registers (8759), is in neither and is not ported.
const PROFILE_METHODS: [&str; 4] = [
    "avatarclassifiedsrequest",
    "avatarnotesrequest",
    "avatarpicksrequest",
    "pickinforequest",
];

/// The per-pick name width `SendAvatarPicksReply` derives (4390-4392):
/// `(MTU - 128) / npicks - 1`, capped at 128. `npicks` is never zero here — the
/// pin's `if (picks.Count > 0)` guards the whole branch (4384) and `npicks` is
/// that count cut to [`MAX_PROFILE_PICKS`] (4389) — so the division cannot divide
/// by zero.
fn pick_name_width(npicks: usize) -> usize {
    ((MTU - 128) / npicks - 1).min(PICK_NAME_CAP)
}

/// The content of one uncapped profile field: the text up to its first U+0000,
/// cut to [`PROFILE_TEXT_MAX`] less one on a character boundary, and the flag
/// saying whether either of those happened.
///
/// The NUL the pin's one-argument overload leaves on the end is appended by each
/// caller and not here, because [`profile_bytes`]'s field arrives with one already
/// on it and reading it back off would report a cut that never happened.
fn cut_profile_content(text: &str) -> (Vec<u8>, bool) {
    let room = PROFILE_TEXT_MAX - 1;
    let mut out = Vec::new();
    let mut changed = false;
    for ch in text.chars() {
        if ch == '\0' {
            changed = true;
            break;
        }
        let mut buf = [0_u8; 4];
        let encoded = ch.encode_utf8(&mut buf);
        if out.len() + encoded.len() > room {
            changed = true;
            break;
        }
        out.extend_from_slice(encoded.as_bytes());
    }
    (out, changed)
}

/// The cut's one readout, shared by the two fields' doors so that a limit id has
/// one shape and one route whatever wrote through it.
fn report_profile_text(observed: usize) {
    ferroan_diag::hit(&ferroan_diag::Hit {
        id: ferroan_diag::CLIENT_PROFILE_TEXT_BYTES,
        kind: ferroan_diag::Kind::Hard,
        configured: PROFILE_TEXT_MAX as u64,
        observed: u64::try_from(observed).unwrap_or(u64::MAX),
        action: ferroan_diag::Action::Truncate,
        route: "profiles",
        agent_id: None,
    });
}

/// The NUL the pin's one-argument overload leaves on the end of every field it
/// writes, and no NUL on an empty one.
fn terminated(mut out: Vec<u8>) -> Vec<u8> {
    if !out.is_empty() {
        out.push(0);
    }
    out
}

/// The (42) `Name` (4430), the (184) `SimName` (4537) and the (44) `Name`
/// (4332), `SimName` (4337) and `ParcelName` (4339): the one-argument
/// `Utils.StringToBytes(str)`, which has no cap, cut to the field's own width and
/// reported.
///
/// A field that holds no U+0000 and no more than 254 bytes of UTF-8 encodes
/// exactly as the pin does; a longer one loses its tail on a character boundary,
/// and a NUL ends the text where the pin's `CleanString` would end it.
///
/// The (172)'s three texts (`WantToText` 13430, `SkillsText` 13432 and
/// `LanguagesText` 13433) and the (171)'s `CharterMember` (3389) go through the
/// same overload and are written through [`profile_bytes`] and
/// [`super::circuit_avatar_properties`], which is why this is `pub(super)`.
pub(super) fn profile_text(text: &str) -> Vec<u8> {
    if text.is_empty() {
        return Vec::new();
    }
    let (out, cut) = cut_profile_content(text);
    if cut {
        report_profile_text(text.len());
    }
    terminated(out)
}

/// The (44) `Desc` (4333), Q921: the one of `SendClassifiedInfoReply`'s four
/// texts whose field is not `Variable 1`, and the one that needs a bound of its
/// own rather than [`profile_text`]'s.
///
/// The rule is [`ferroan_protocol::string_to_bytes_utils_within`]'s, the same one
/// [`super::circuit_user_info::user_info_email`] states for the (400)'s `EMail`:
/// both are `Variable 2` fields written through the one-argument overload that
/// caps nothing, and both take their text from a profile service. So is the
/// reason for the cut — `Writer::var2` writes `min(len, 65535)` as the count and
/// then that many bytes, so the array the pin allocates is as long as the
/// description the profile service answered and the count cannot hold it past
/// 65535. Ferroan narrows the array to that width before allocating it and
/// reports the narrowing under `client.classified-desc-bytes`
/// ([docs/limits/client.classified-desc-bytes.md](../../../../docs/limits/client.classified-desc-bytes.md)),
/// and the wire is the same either way, so the bound's observable effect is the
/// capped allocation and its own readout and not a different packet.
///
/// The cut is on a byte boundary and not a character one, as
/// [`ferroan_protocol::string_to_bytes_utils_within`] makes it: a `Variable 2`
/// count is exact, so no multi-byte sequence is ever split in a way the reader
/// cannot see, which is not true of the 254-byte `Variable 1` fields
/// [`profile_text`] cuts on a boundary.
fn classified_desc(text: &str) -> Vec<u8> {
    // The array the pin would allocate is `count + 1` (1984), and a text whose
    // count is zero allocates nothing at all (1982-1983) — an empty description
    // and one of a single U+0000 — so neither is a cut and neither is reported.
    // A description whose first code unit is a U+0000 *does* allocate that array,
    // seven zero bytes for `"\0after"`, and is cut and reported like any other.
    let count = ferroan_protocol::string_to_bytes_count(text);
    if count + 1 > CLASSIFIED_DESC_MAX {
        ferroan_diag::hit(&ferroan_diag::Hit {
            id: ferroan_diag::CLIENT_CLASSIFIED_DESC_BYTES,
            kind: ferroan_diag::Kind::Hard,
            configured: CLASSIFIED_DESC_MAX as u64,
            observed: u64::try_from(text.len()).unwrap_or(u64::MAX),
            action: ferroan_diag::Action::Truncate,
            route: "profiles",
            agent_id: None,
        });
    }
    string_to_bytes_utils_within(text, CLASSIFIED_DESC_MAX)
}

/// `SendAvatarProperties`'s `CharterMember` (3389): the one field of the two
/// profile replies the pin hands on as a `Byte[]` and not a string, built by its
/// caller through the uncapped one-argument overload — `UserProfileModule.cs` 130
/// from the account service's `UserTitle`, and 1651 from the NPC arm's literal —
/// and so cut by nothing there either.
///
/// The array already carries the terminator the overload appended, so this reads
/// the content off its end, cuts it to the width [`profile_text`] cuts to and puts
/// the terminator back. An array of [`PROFILE_TEXT_MAX`] bytes or fewer — 254 of
/// text and the NUL, which is every title the account service holds in practice —
/// goes through byte for byte, which is what Q885's bot's 26-byte literal is and
/// why that recording is unchanged by the bound.
///
/// A NUL anywhere in the content ends the text where the pin's `CleanString`
/// would end it, and the lossy read is the no-panic form of the fact that the
/// content came out of a `&str`; it changes nothing while that holds.
pub(super) fn profile_bytes(bytes: &[u8]) -> Vec<u8> {
    let content = match bytes.last() {
        Some(&0) => &bytes[..bytes.len() - 1],
        _ => bytes,
    };
    if content.len() < PROFILE_TEXT_MAX {
        return bytes.to_vec();
    }
    report_profile_text(bytes.len());
    terminated(cut_profile_content(&String::from_utf8_lossy(content)).0)
}

impl State {
    /// One (261) message this bridge answers (Q860): the decode arm of
    /// `circuit.rs` hands every `GenericMessage` here and to
    /// [`State::request_generic`] beside it, and this one takes the four
    /// [`PROFILE_METHODS`] names and leaves every other alone, as the pin's
    /// dictionary lookup that misses (8992) does — nothing is posted and nothing
    /// is sent.
    ///
    /// The method name's `ToLower().Trim()` and the parameters'
    /// `Util.FieldToString` run here and not on the region side, because the pin
    /// runs both in the client stack before its lookup (`LLClientView.cs`
    /// 8990, 8997-9001). `ToLower` is culture-sensitive; the four keys are ASCII
    /// and none of them carries an `I`, so the one culture where the two differ —
    /// a special-I locale, where .NET maps `I` to a dotless `ı` — cannot reach a
    /// key this table holds. [docs/found/Q860.md](../../../docs/found/Q860.md)
    /// records it.
    ///
    /// The packet's ids already matched this circuit: 261 carries both ids in its
    /// `AgentData` block and `valid_packet_ids` is generated for it
    /// (`GenericMessage::ID_CHECK`), so a packet whose ids do not match this
    /// circuit never reaches here, as the pin's `NeedValidateIDs` check
    /// (`LLUDPServer.cs` 1327-1331) never lets it reach `HandleGenericMessage`.
    pub(super) fn request_profile_message(
        &mut self,
        message: &GenericMessage,
    ) -> Result<(), CircuitError> {
        let method = field_to_string(&message.method_data.method);
        let method = method.to_lowercase();
        let method = method.trim();
        if !PROFILE_METHODS.contains(&method) {
            return Ok(());
        }
        // The text and nothing more, each parameter one entry of the list the
        // handler is handed (8997-9001); the region's bridge is what parses it.
        let args = message
            .param_list
            .iter()
            .map(|block| field_to_string(&block.parameter))
            .collect();
        self.request_profile(method.to_owned(), args)
    }

    /// One profile request (Q860): the method and its arguments onto this
    /// circuit's queue, for [`super::spawn_async_engine`]'s one worker to take to
    /// the region. Nothing here touches the circuit's loop, nothing here blocks it
    /// and nothing here starts a task.
    ///
    /// The pin runs one generic message at a time per client, on the
    /// `m_asyncPacketProcess` engine and not on the packet thread
    /// (`LLClientView.cs` 8536 and 786, `JobEngine.cs` 71), and so does this: the
    /// queue is that engine's `BlockingCollection` in all but its bound, the worker
    /// is its concurrency of one, and a request past this row's count is dropped
    /// the way `QueueJob` (182-215) drops one past 5000, with a warning the caller
    /// discards there and a readout here. Both are recorded in
    /// [docs/limits/client.profile-requests.md](../../../../docs/limits/client.profile-requests.md).
    /// The queue itself is [`super::AsyncEngine`]'s and shared with Q862's presence
    /// method, which is the pin's arrangement: one dictionary, one engine, one job
    /// at a time across both halves.
    /// The same-agent check every one of the four needs has already run: 261
    /// carries both ids in its `AgentData` block and `valid_packet_ids` is
    /// generated for it (`GenericMessage::ID_CHECK`), so a packet whose ids do not
    /// match this circuit never reaches here, as the pin's `NeedValidateIDs` check
    /// (`LLUDPServer.cs` 1327-1331) never lets it reach `HandleGenericMessage`.
    pub(super) fn request_profile(
        &mut self,
        method: String,
        args: Vec<String>,
    ) -> Result<(), CircuitError> {
        self.enqueue_profile_job(SceneCall::GenericMessage { method, args })
    }

    /// One profile write (Q861): the scene call its packet decoded to, onto this
    /// circuit's queue for the one worker. The four writes are on the pin's one
    /// `m_asyncPacketProcess` engine beside the four (261) reads
    /// (`LLClientView.cs` 8544, 8570, 8713, 8714, 8723, 8725, 8727, 8728;
    /// `JobEngine.cs` 71), so they share this queue, its bound and its
    /// one-at-a-time order, and a flood of one cannot overtake the other.
    pub(super) fn request_profile_write(&mut self, call: SceneCall) -> Result<(), CircuitError> {
        self.enqueue_profile_job(call)
    }

    /// The one admission all three go through, since the pin puts every one of
    /// one engine and counts them against one another: a circuit may have
    /// [`MAX_PROFILE_REQUESTS`] of the reads, the writes and the (399) **together** out at
    /// once, and [`MAX_GENERIC_REQUESTS`] of Q862's presence jobs out beside
    /// them, each under its own id, and the queue is deep enough for both.
    pub(super) fn enqueue_profile_job(&mut self, call: SceneCall) -> Result<(), CircuitError> {
        // The engine and its queue are created together with the login scene, so
        // a circuit without one has no bridges and no count, and this is the
        // whole of the test for both.
        let Some(engine) = self.async_engine.clone() else {
            return Ok(());
        };
        // The count is this row's own and not the shared queue's.
        let waiting = engine.profile.fetch_add(1, Ordering::AcqRel);
        if waiting >= MAX_PROFILE_REQUESTS {
            engine.profile.fetch_sub(1, Ordering::AcqRel);
            ferroan_diag::drop_bound(
                ferroan_diag::CLIENT_PROFILE_REQUESTS,
                Kind::Hard,
                MAX_PROFILE_REQUESTS as u64,
                waiting as u64 + 1,
                "profiles",
            );
            return Ok(());
        }
        match engine
            .jobs
            .try_send(AsyncJob::Profile(Box::new(ProfileJob { call })))
        {
            Ok(()) => {}
            // Unreachable while the count above holds, since the shared queue is
            // [`ASYNC_QUEUE`] deep and this row admits at most
            // [`MAX_PROFILE_REQUESTS`] of it. Lowered and reported rather than
            // swallowed, so a cap that moves without its queue still leaves a
            // readout naming this row; the request gets no reply either way, as
            // the pin's own failure paths answer.
            Err(mpsc::error::TrySendError::Full(_)) => {
                engine.profile.fetch_sub(1, Ordering::AcqRel);
                ferroan_diag::drop_bound(
                    ferroan_diag::CLIENT_PROFILE_REQUESTS,
                    Kind::Hard,
                    MAX_PROFILE_REQUESTS as u64,
                    MAX_PROFILE_REQUESTS as u64 + 1,
                    "profiles",
                );
            }
            // The serve loop has gone and with it the circuit.
            Err(mpsc::error::TrySendError::Closed(_)) => {
                engine.profile.fetch_sub(1, Ordering::AcqRel);
            }
        }
        Ok(())
    }

    /// `LLClientView.SendAvatarClassifiedReply` (4411-4435): one (42) carrying
    /// the viewer's own `AgentID` (4418), the avatar the request asked about as
    /// `TargetID` (4419) and one `Data` block per classified in the dictionary's
    /// own insertion order (4425-4432), each name through the one-argument
    /// `Utils.StringToBytes` and so cut to the field's width and reported.
    ///
    /// The dictionary overload is the one the module calls (512, 544, 565, 572 and 606);
    /// the `UUID[]`/`string[]` overload beside it (4289-4312) belongs to the
    /// classifieds management path and is not one of these four. An empty list
    /// still answers a packet, with no `Data` block, which is what every failure
    /// past an unparseable argument sends.
    ///
    /// The one thing the pin does not do and this does: a list longer than the
    /// count byte can name is cut to [`MAX_CLASSIFIEDS_ROWS`] and reported under
    /// `client.classifieds-rows`, because the (42) `Data` count is a single byte
    /// and the pin's writer wraps it.
    pub(super) fn send_classifieds_reply(
        &mut self,
        expect: &CircuitExpect,
        target: Uuid,
        classifieds: Vec<(Uuid, String)>,
    ) -> Result<(), CircuitError> {
        let mut reply = AvatarClassifiedReply::default();
        reply.agent_data.agent_id = expect.agent_id;
        reply.agent_data.target_id = target;
        let answered = classifieds.len();
        let kept: Vec<(Uuid, String)> =
            classifieds.into_iter().take(MAX_CLASSIFIEDS_ROWS).collect();
        for (id, name) in kept {
            reply.data.push(avatar_classified_reply::Data {
                classified_id: id,
                name: profile_text(&name),
            });
        }
        // The condition reads the blocks that were built, so the readout is caused
        // by the cut above and not by the length beside it: a bridge that forgot
        // the cut reports nothing and the silent `min(255)` in the generated
        // encoder is the only thing standing between a long list and a lying
        // count byte.
        if reply.data.len() < answered {
            ferroan_diag::hit(&ferroan_diag::Hit {
                id: ferroan_diag::CLIENT_CLASSIFIEDS_ROWS,
                kind: ferroan_diag::Kind::Hard,
                configured: MAX_CLASSIFIEDS_ROWS as u64,
                observed: u64::try_from(answered).unwrap_or(u64::MAX),
                action: ferroan_diag::Action::Truncate,
                route: "profiles",
                agent_id: None,
            });
        }
        if let Err(error) = self.enqueue_task(&reply)
            && !matches!(error, CircuitError::TooLarge)
        {
            return Err(error);
        }
        Ok(())
    }

    /// `LLClientView.SendAvatarNotesReply` (4360-4372): one (176) carrying the
    /// viewer's own `AgentID` (4364), the asked-about avatar as `TargetID` and its
    /// notes through `Utils.StringToBytes(text, 1022)` (4368). A null note is no
    /// bytes at all, which is what every failure past an unparseable argument
    /// sends.
    pub(super) fn send_notes_reply(
        &mut self,
        expect: &CircuitExpect,
        target: Uuid,
        notes: Option<String>,
    ) -> Result<(), CircuitError> {
        let mut reply = AvatarNotesReply::default();
        reply.agent_data.agent_id = expect.agent_id;
        reply.data.target_id = target;
        if let Some(text) = notes {
            reply.data.notes = string_to_bytes(&text, NOTES_TEXT_MAX);
        }
        if let Err(error) = self.enqueue_task(&reply)
            && !matches!(error, CircuitError::TooLarge)
        {
            return Err(error);
        }
        Ok(())
    }

    /// `LLClientView.SendAvatarPicksReply` (4374-4409), and with it the three
    /// things the pin does in the client stack rather than in the module: the
    /// sort on the name (4387), the cut to [`MAX_PROFILE_PICKS`] (4389) and the
    /// per-pick name width [`pick_name_width`] (4390-4392). An empty list still
    /// answers a packet, with no `Data` block, which is the pin's `else`
    /// (4405-4406) and what every failure past an unparseable argument sends.
    ///
    /// Divergence, recorded rather than left to the reader: the pin's sort is
    /// `List.Sort((a, b) => string.Compare(a.Value, b.Value))`, which is an
    /// **unstable** introsort under the host's **current culture** — en-US, which
    /// `Culture.cs` 84 builds and `ProcessSetupService.cs` 31-35 installs before a
    /// region serves a pick — so two names the culture calls equal may come out in
    /// either order and the whole order depends on the host. Ferroan sorts stably on
    /// [`super::pick_order::compare`], which weighs each whole name with the en-US
    /// Unicode collation the pin's own `string.Compare` was measured against over
    /// 586 recorded pairs, so the order is the culture's and the unstable sort has
    /// nothing to act on. Where the collation calls two *different* names equal —
    /// nine rows of the recording: the two spellings of one accented letter, and
    /// the characters the culture weighs as having no weight at all — Ferroan keeps
    /// the order they came in and the pin has no single answer for them, which is
    /// this side being more definite rather than differing.
    /// `docs/decisions/D-Q860-the-twenty-pick-cut-reads-the-recorded-culture-order.md`
    /// names the measurement and what still differs, and the six cuts the probe
    /// recorded are reproduced through this method by
    /// `the_picks_leave_in_the_pins_order` below.
    pub(super) fn send_picks_reply(
        &mut self,
        expect: &CircuitExpect,
        target: Uuid,
        picks: Vec<(Uuid, String)>,
    ) -> Result<(), CircuitError> {
        let mut reply = AvatarPicksReply::default();
        reply.agent_data.agent_id = expect.agent_id;
        reply.agent_data.target_id = target;
        if !picks.is_empty() {
            let mut sorted = picks;
            sorted.sort_by(|left, right| super::pick_order::compare(&left.1, &right.1));
            let npicks = sorted.len().min(MAX_PROFILE_PICKS);
            let width = pick_name_width(npicks);
            for (id, name) in sorted.iter().take(npicks) {
                reply.data.push(avatar_picks_reply::Data {
                    pick_id: *id,
                    pick_name: string_to_bytes(name, width),
                });
            }
        }
        if let Err(error) = self.enqueue_task(&reply)
            && !matches!(error, CircuitError::TooLarge)
        {
            return Err(error);
        }
        Ok(())
    }

    /// `LLClientView.SendPickInfoReply` (4520-4544): one (184) carrying the
    /// viewer's own `AgentID` (4524) and the thirteen arguments in the order the
    /// pin passes them (4526-4541). Five of them are text and cut at three widths
    /// — `Name`, `User` and `OriginalName` at 128, `Desc` at 1022, all through
    /// the two-argument overload — and `SimName` through the one-argument one, so
    /// it is cut to the field's width and reported.
    ///
    /// `PosGlobal` is the parsed `Vector3d` the region handed over: the handler
    /// refuses the request when the record's `GlobalPos` text does not parse
    /// (`UserProfileModule.cs` 1068-1069), so a reply that reaches here always
    /// carries one.
    pub(super) fn send_pick_info_reply(
        &mut self,
        expect: &CircuitExpect,
        info: ScenePickInfo,
    ) -> Result<(), CircuitError> {
        let mut reply = PickInfoReply::default();
        reply.agent_data.agent_id = expect.agent_id;
        reply.data = pick_info_reply::Data {
            pick_id: info.pick_id,
            creator_id: info.creator_id,
            top_pick: info.top_pick,
            parcel_id: info.parcel_id,
            name: string_to_bytes(&info.name, PICK_TEXT_MAX),
            desc: string_to_bytes(&info.description, NOTES_TEXT_MAX),
            snapshot_id: info.snapshot_id,
            user: string_to_bytes(&info.user, PICK_TEXT_MAX),
            original_name: string_to_bytes(&info.original_name, PICK_TEXT_MAX),
            sim_name: profile_text(&info.sim_name),
            pos_global: glam::DVec3::from(info.global_pos),
            sort_order: info.sort_order,
            enabled: info.enabled,
        };
        if let Err(error) = self.enqueue_task(&reply)
            && !matches!(error, CircuitError::TooLarge)
        {
            return Err(error);
        }
        Ok(())
    }

    /// `LLClientView.SendClassifiedInfoReply` (4314-4345), Q921: one (44)
    /// carrying the viewer's own `AgentID` (4323) and the record's cells in the
    /// order the pin passes them (4326-4342).
    ///
    /// Three of the four texts are `Variable 1` and go through [`profile_text`]
    /// — `Name` (4332), `SimName` (4337) and `ParcelName` (4339) — and the
    /// fourth, `Desc` (4333), is `Variable 2` and goes through
    /// [`classified_desc`]. All four reach the one-argument
    /// `Utils.StringToBytes`, which caps nothing at the pin.
    ///
    /// The maturity rule runs before any field is written (4316-4318) and is
    /// here and not on the region side because both of the module's sends
    /// (`UserProfileModule.cs` 640-643 and 682-684) reach this one sender and
    /// the rule is a property of the packet and not of the record.
    ///
    /// The five `int` model fields are the pin's `(uint)` casts, at 642 and
    /// 683 for four of them and at 4326-4342's own parameter list for the
    /// fifth: `creationDate`, `expirationDate`, `category` and `parentEstate`
    /// are parameters the sender already receives as `uint`, and `price` is an
    /// `int` it writes as one (`PriceForListing` is `S32`). An unchecked
    /// `int` to `uint` conversion is the same wrap in both languages, so a
    /// negative date lands on the same large count here as there.
    ///
    /// `PosGlobal` is the `double` the region already widened from the `float`
    /// `Vector3.TryParse` produced (4338's `new Vector3d(globalPos)`), so no
    /// parse runs here and neither does a refusal: 638 and 681's `if` have
    /// already answered nothing when the text would not parse.
    pub(super) fn send_classified_info_reply(
        &mut self,
        expect: &CircuitExpect,
        info: SceneClassifiedInfo,
    ) -> Result<(), CircuitError> {
        let flags = if info.classified_flags & CLASSIFIED_MATURITY_MASK == 0 {
            info.classified_flags | CLASSIFIED_MATURITY_PG
        } else {
            info.classified_flags
        };
        let mut reply = ClassifiedInfoReply::default();
        reply.agent_data.agent_id = expect.agent_id;
        reply.data = classified_info_reply::Data {
            classified_id: info.classified_id,
            creator_id: info.creator_id,
            creation_date: info.creation_date as u32,
            expiration_date: info.expiration_date as u32,
            category: info.category as u32,
            name: profile_text(&info.name),
            desc: classified_desc(&info.description),
            parcel_id: info.parcel_id,
            parent_estate: info.parent_estate as u32,
            snapshot_id: info.snapshot_id,
            sim_name: profile_text(&info.sim_name),
            pos_global: glam::DVec3::from(info.global_pos),
            parcel_name: profile_text(&info.parcel_name),
            classified_flags: flags,
            price_for_listing: info.price,
        };
        if let Err(error) = self.enqueue_task(&reply)
            && !matches!(error, CircuitError::TooLarge)
        {
            return Err(error);
        }
        Ok(())
    }

    /// `LLClientView.SendAgentAlertMessage` (3232-3244): the alert the profile
    /// writes raise, on the service's `false` return and on two guards that are
    /// not on one — the note write's root-NPC test at `UserProfileModule.cs`
    /// 1445-1450, whose alert is 1448, and the classified delete's foreign
    /// branch at 834-838, whose alert is 836. The six sites of the pin reach this
    /// one through [`SceneReply::Alert`] and five pass `modal` false, so they take
    /// the "/" branch (3237-3238), while 836 passes true and takes the other side
    /// of it. The slash is therefore decided per call on the flag this method is
    /// handed, and the whole rule lives in [`agent_alert`], which the rez path
    /// already reads; this only puts the receiving viewer's own id on it and
    /// queues the packet. The text is the pin's and is not cut here a second
    /// time — the 255-byte field is `agent_alert`'s, and a message that does not
    /// fit loses its tail there exactly as `StringToBytes256` loses it at the
    /// pin.
    pub(super) fn send_agent_alert(
        &mut self,
        expect: &CircuitExpect,
        message: &str,
        modal: bool,
    ) -> Result<(), CircuitError> {
        let alert: AgentAlertMessage = agent_alert(expect.agent_id, message, modal);
        if let Err(error) = self.enqueue_task(&alert)
            && !matches!(error, CircuitError::TooLarge)
        {
            return Err(error);
        }
        Ok(())
    }
}

/// The one mapping Q860's four methods and Q861's four writes share, and the
/// only place a [`SceneReply`] is read for either of those two rows: the region
/// decides what it answered and the circuit turns that answer into the packet the
/// serve loop queues. Anything else — [`SceneReply::Missing`], a refusal, or a
/// reply another row added —
/// maps to no answer and sends nothing. That is what three of the four writes
/// reach when the service takes the call — the pin sends them no packet at all
/// (`UserProfileModule.cs` 1470, 860 and 1507) — and on the read side the same
/// silence is what each of those failure paths does at the pin: a region with no
/// `[UserProfiles] ProfileServiceURL`, an unparseable argument and a pick whose
/// position does not parse all send nothing at all.
///
/// Q921 reads two answers this table did not carry before: the (174)'s refreshed
/// page and the (43)'s one classified record, both of which the region reaches
/// through [`State::request_profile_write`] and therefore land here.
///
/// [`super::spawn_async_engine`] calls it, since the one worker now carries Q862's
/// presence jobs beside these eight and the mapping is this row's half of that
/// worker's two arms.
pub(super) fn answer_profile(result: SceneResult) -> Option<ProfileRequest> {
    match result {
        Ok(SceneReply::Classifieds {
            target,
            classifieds,
        }) => Some(ProfileRequest::Classifieds {
            target,
            classifieds,
        }),
        Ok(SceneReply::Notes { target, notes }) => Some(ProfileRequest::Notes { target, notes }),
        Ok(SceneReply::Picks { target, picks }) => Some(ProfileRequest::Picks { target, picks }),
        Ok(SceneReply::PickInfo(info)) => Some(ProfileRequest::PickInfo(info)),
        Ok(SceneReply::ClassifiedInfo(info)) => Some(ProfileRequest::ClassifiedInfo(info)),
        Ok(SceneReply::Alert { message, modal }) => Some(ProfileRequest::Alert { message, modal }),
        Ok(SceneReply::UserInfo {
            im_via_email,
            visible,
            email,
        }) => Some(ProfileRequest::UserInfo {
            im_via_email,
            visible,
            email,
        }),
        // Q921: the (174) `AvatarPropertiesUpdate`'s job ends with the (169) the
        // pin re-enters at 1785, so its answer is the refreshed page and not one of
        // the four reads' replies. Nothing else on this route produces an
        // `AvatarProfile`: the (169) itself is posted by
        // [`super::State::request_avatar_properties`], which reads its own answer
        // through `npc_avatar_answer` and never reaches this table.
        Ok(SceneReply::AvatarProfile(profile)) => Some(ProfileRequest::AvatarProfile(profile)),
        _ => None,
    }
}

// The worker this row's queue needed is no longer this row's. Q860's fix put the
// two halves of the pin's one generic-message dictionary on one queue and one
// worker, because that is what `m_asyncPacketProcess` is: one per client
// (`LLClientView.cs` 555), a concurrency of one (`JobEngine.cs` 71 and 75-81), a
// bounded queue behind it (66) and the handler invoked inside the job (9006). A
// profile worker beside a presence worker let a later `requestonlinenotification`
// start while an earlier classifieds call was still pending at
// `UserProfileModule.cs` 563 and reach the viewer before the reply asked for
// first. The engine is `super::spawn_async_engine`, its queue is
// [`super::AsyncEngine`], and this row's jobs arrive on it as
// [`super::AsyncJob::Profile`]; what stays here is this row's own half — the
// table lookup, [`State::request_profile`]'s and [`State::request_profile_write`]'s
// shared admission in `enqueue_profile_job`, and [`answer_profile`], which since
// Q861 maps the eight methods' replies and not the four reads' alone, and which
// Q921 added two more to: the (174) `AvatarPropertiesUpdate`'s job ends with the
// (169) the pin re-enters at 1785, so its answer is a page and not one of the
// four replies, and the (43) `ClassifiedInfoRequest` answers one classified's
// record, which is neither a list nor a page.

#[cfg(test)]
mod tests {
    use super::*;

    use std::net::SocketAddr;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use crate::circuit::CircuitServer;
    use ferroan_protocol::msgs::{
        AvatarClassifiedReply, AvatarNotesReply, AvatarPicksReply, GenericMessage, LogoutRequest,
        PickInfoReply, RegionHandshake, UseCircuitCode, UserInfoReply, UserInfoRequest,
        generic_message,
    };
    use ferroan_protocol::{MsgId, build_packet, parse_packet};
    use tokio::net::UdpSocket;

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

    /// The one packet a builder queued, decoded as `T`. `encode_payload` writes
    /// the packet id and the body and no header, so the id comes off the front and
    /// the body off the back, exactly as the reliability layer reads it.
    fn queued<T: Msg>(state: &super::super::State) -> T {
        assert_eq!(state.pending_task.len(), 1, "more than one packet went out");
        let (id, len) = MsgId::decode(&state.pending_task[0].bytes).unwrap();
        assert_eq!(id, T::ID, "the packet is not the one this builder sends");
        T::decode(&state.pending_task[0].bytes[len..]).unwrap()
    }

    /// Every datagram a builder queued, decoded as `T`, each with the body length
    /// it carries. [`queued`] is the one-datagram case of this: a message the pin
    /// splits joins the outbox one entry per datagram (Q884), each repeating the
    /// Singles and carrying one section of the Variable blocks
    /// (`ferroan_protocol::split::pack`), so the row count each decodes to **is**
    /// the count byte that datagram carries — a wrapped one would decode a
    /// different number of rows — and `len + HEADER_SIZE` is what the packing was
    /// allowed to spend against `split::PACKET_MTU`.
    fn queued_split<T: Msg>(state: &super::super::State) -> Vec<(usize, T)> {
        state
            .pending_task
            .iter()
            .map(|payload| {
                let (id, len) = MsgId::decode(&payload.bytes).unwrap();
                assert_eq!(
                    id,
                    T::ID,
                    "every datagram carries the message this builder sends"
                );
                (
                    payload.bytes.len(),
                    T::decode(&payload.bytes[len..]).unwrap(),
                )
            })
            .collect()
    }

    /// [`ferroan_diag`]'s counter for one limit id and action, read the way
    /// `circuit.rs`'s own bound probes read theirs.
    fn limit_hits(id: &str, action: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"{action}\"}} ");
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
            .unwrap_or(0)
    }

    /// The two bound probes below read process-global counters, and `cargo test`
    /// runs one binary's tests on parallel threads, so a sibling's refusal landing
    /// between two reads would redden either. The two hold this for their whole
    /// bodies, the way `DEREZ_SERIAL` in `circuit.rs` and `BOUNDS_SERIAL` in
    /// `crates/ferroan-services/src/groups/tests.rs` do.
    static BOUNDS_SERIAL: Mutex<()> = Mutex::new(());

    fn lock_bounds() -> std::sync::MutexGuard<'static, ()> {
        BOUNDS_SERIAL
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    /// The (42) carries the viewer's own `AgentID` (4418), the asked-about avatar
    /// as `TargetID` (4419) and one block per classified in the dictionary's order
    /// (4425-4432).
    #[test]
    fn the_classifieds_reply_carries_the_viewer_the_target_and_every_row() {
        let agent = Uuid::from_u128(0x01);
        let target = Uuid::from_u128(0x02);
        let east = Uuid::from_u128(0x0a);
        let west = Uuid::from_u128(0x0b);
        let mut state = state(agent);
        state
            .send_classifieds_reply(
                &expect(agent),
                target,
                vec![(east, "East Ad".to_owned()), (west, String::new())],
            )
            .unwrap();
        let packet = queued::<AvatarClassifiedReply>(&state);
        assert_eq!(packet.agent_data.agent_id, agent);
        assert_eq!(packet.agent_data.target_id, target);
        assert_eq!(packet.data.len(), 2);
        assert_eq!(packet.data[0].classified_id, east);
        assert_eq!(field_str(&packet.data[0].name), "East Ad");
        assert_eq!(packet.data[1].classified_id, west);
        assert_eq!(packet.data[1].name, Vec::<u8>::new());
    }

    /// The (42) `Data` count is one byte on the wire, so the bridge cuts a longer
    /// list to the count byte's reach and reports it under `client.classifieds-rows`
    /// instead of letting the generated encoder's `len().min(255)` do the same
    /// silently. The pin does neither: its writer serialises every row and writes
    /// `count % 256`, measured against the pinned assembly at 256 rows under a
    /// count of 0 and 300 under 44, so a viewer reads a short list of the wrong
    /// rows.
    ///
    /// What happens to the cut reply is Q884's, and it is the pin's. 255 rows with
    /// no name at all are 4378 bytes, and the (42) carries a variable block, which
    /// is the shape `LLUDPServer.SendPacket` (691-706 at Pin10 `7dbaf74dd6`)
    /// splits whenever splitting is allowed — and `OutPacket(ac,
    /// ThrottleOutPacketType.Task)` at 4434 takes the two-argument overload, which
    /// passes `true` (12901) — so the pin packs the reply into several datagrams
    /// instead of dropping it. Before Q884 this side had no splitter and refused
    /// the reply past `udp.datagram`, leaving the circuit up with nothing sent,
    /// which is what this test used to witness; it witnesses the other half now.
    /// The cut still reports once, the size bound does **not** fire — nothing is
    /// past `MAX_DATAGRAM` once the message is packed — and the 255 kept rows
    /// leave as four datagrams carrying 68, 68, 68 and 51 of them in the list's
    /// own order, each repeating both AgentData ids, each inside the split size,
    /// and each with a count byte the byte can hold. The refusal counter is not
    /// read here: a sibling test in this binary can fire `udp.datagram` between
    /// two reads of a process-global, and the four datagrams below are the
    /// witness that nothing refused this one.
    #[test]
    fn a_classifieds_list_past_the_count_byte_is_cut_and_reported() {
        let _serial = lock_bounds();
        let agent = Uuid::from_u128(0x01);
        let target = Uuid::from_u128(0x02);
        let rows: Vec<(Uuid, String)> = (0..256_u16)
            .map(|n| (Uuid::from_u128(0x1000 + u128::from(n)), String::new()))
            .collect();
        let counted = limit_hits(ferroan_diag::CLIENT_CLASSIFIEDS_ROWS, "truncate");
        let mut state = state(agent);
        state
            .send_classifieds_reply(&expect(agent), target, rows)
            .expect("an oversized (42) must not fail the circuit");
        assert_eq!(
            limit_hits(ferroan_diag::CLIENT_CLASSIFIEDS_ROWS, "truncate"),
            counted + 1,
            "the cut reports once"
        );
        let datagrams = queued_split::<AvatarClassifiedReply>(&state);
        assert_eq!(
            datagrams
                .iter()
                .map(|(len, reply)| (*len, reply.data.len()))
                .collect::<Vec<_>>(),
            vec![(1193, 68), (1193, 68), (1193, 68), (904, 51)],
            "255 rows over four datagrams, the share `split::pack` gives them"
        );
        let carried: Vec<Uuid> = datagrams
            .iter()
            .flat_map(|(_, reply)| reply.data.iter().map(|row| row.classified_id))
            .collect();
        assert_eq!(
            carried,
            (0..255_u16)
                .map(|n| Uuid::from_u128(0x1000 + u128::from(n)))
                .collect::<Vec<_>>(),
            "every kept row, in the list's own order, none lost across the split"
        );
        for (len, reply) in &datagrams {
            assert_eq!(
                reply.agent_data.agent_id, agent,
                "each datagram repeats the Singles"
            );
            assert_eq!(reply.agent_data.target_id, target);
            assert!(
                len + ferroan_protocol::packet::HEADER_SIZE <= ferroan_protocol::split::PACKET_MTU,
                "no datagram is past the split size"
            );
            assert!(
                reply.data.len() <= ferroan_protocol::split::COUNT_MAX,
                "no datagram's count byte wraps, which is TB455"
            );
        }
    }

    /// The control for the cut: a list the count byte can hold leaves with every
    /// row in it, in the list's own order, and reports nothing under the count's
    /// id. What "leaves" means is Q884's. 200 rows with no name at all are 3437
    /// bytes, over the pin's split trigger of `Length + 20 > MTU` with `MTU` 1400,
    /// so the pin packs them and this side packs them too: three datagrams
    /// carrying 68, 68 and 64 rows. This test was written to witness the cut's
    /// other half — that a list short enough not to be cut sends all of it — and
    /// that still holds; what changed is that "all of it" is now three datagrams
    /// rather than the one `queued` reads, which is why it no longer uses that
    /// helper and why its name says what it measures.
    #[test]
    fn a_classifieds_list_inside_the_count_byte_leaves_every_row_in_order() {
        let _serial = lock_bounds();
        let agent = Uuid::from_u128(0x01);
        let target = Uuid::from_u128(0x02);
        let rows: Vec<(Uuid, String)> = (0..200_u16)
            .map(|n| (Uuid::from_u128(0x2000 + u128::from(n)), String::new()))
            .collect();
        let counted = limit_hits(ferroan_diag::CLIENT_CLASSIFIEDS_ROWS, "truncate");
        let mut state = state(agent);
        state
            .send_classifieds_reply(&expect(agent), target, rows)
            .expect("200 rows with no name are inside MAX_DATAGRAM");
        let datagrams = queued_split::<AvatarClassifiedReply>(&state);
        assert_eq!(
            datagrams
                .iter()
                .map(|(len, reply)| (*len, reply.data.len()))
                .collect::<Vec<_>>(),
            vec![(1193, 68), (1193, 68), (1125, 64)],
            "200 rows over three datagrams, the share `split::pack` gives them"
        );
        let carried: Vec<Uuid> = datagrams
            .iter()
            .flat_map(|(_, reply)| reply.data.iter().map(|row| row.classified_id))
            .collect();
        assert_eq!(
            carried,
            (0..200_u16)
                .map(|n| Uuid::from_u128(0x2000 + u128::from(n)))
                .collect::<Vec<_>>(),
            "the list's own order reaches the wire across the datagrams"
        );
        for (len, reply) in &datagrams {
            assert_eq!(
                reply.agent_data.agent_id, agent,
                "each datagram repeats the Singles"
            );
            assert_eq!(reply.agent_data.target_id, target);
            assert!(
                len + ferroan_protocol::packet::HEADER_SIZE <= ferroan_protocol::split::PACKET_MTU,
                "no datagram is past the split size"
            );
        }
        assert_eq!(
            limit_hits(ferroan_diag::CLIENT_CLASSIFIEDS_ROWS, "truncate"),
            counted,
            "a list inside the count byte reports nothing"
        );
    }

    /// The (176) carries the viewer's own `AgentID` (4364), the target and the
    /// notes through `Utils.StringToBytes(text, 1022)` (4368). A null note is no
    /// bytes, which is the shape every failure past an unparseable argument
    /// answers.
    #[test]
    fn the_notes_reply_carries_the_notes_and_answers_an_empty_pair() {
        let agent = Uuid::from_u128(0x01);
        let target = Uuid::from_u128(0x02);
        let mut filled = state(agent);
        filled
            .send_notes_reply(&expect(agent), target, Some("a note".to_owned()))
            .unwrap();
        let packet = queued::<AvatarNotesReply>(&filled);
        assert_eq!(packet.agent_data.agent_id, agent);
        assert_eq!(packet.data.target_id, target);
        assert_eq!(field_str(&packet.data.notes), "a note");

        let mut bare = state(agent);
        bare.send_notes_reply(&expect(agent), target, None).unwrap();
        let packet = queued::<AvatarNotesReply>(&bare);
        assert_eq!(packet.data.notes, Vec::<u8>::new());
    }

    /// The (178)'s sort on the pick name (4387), the cut at 4389 and the per-pick
    /// name width (4390-4392), over the six cuts the Q860 probe recorded from the
    /// pin's own runtime: each case's names go in unsorted, in the order the probe
    /// gave them, and leave in the order the runtime answered, twenty of them where
    /// the case holds more. Five of the six answer a different order, or a different
    /// twenty, than UTF-8 byte order does, and the first is the one with no cut at
    /// all: bytes put `Zoo` first on its 0x5A and the culture puts it last. The
    /// second and third keep `apple` and `p01` to `p19` and cut `zebra`, `Zebra` and
    /// `Zoo`, where bytes keep `Zebra`, `Zoo` and `apple` and cut `p18`, `p19` and
    /// `zebra`, the third also cutting `p20`. The fourth is the mixed-case one: the
    /// culture keeps `Zebra`, the name differing from `zebra` only in its first
    /// letter's case, at the twentieth position and cuts `Zoo`, while bytes cut
    /// `zebra` and keep `Zoo`. Those are the measurement the sort's divergence turns
    /// on and not a restatement of it. The fifth answers the same twenty under bytes
    /// and under the culture, and what it turns on is the case weight: each name
    /// leaves with the id it came in with, so the case is witnessed as an id and not
    /// only as a name. The sixth answers a different twenty under bytes: U+00C9 is
    /// 0xC3 0x89 in UTF-8 and so sorts after `Elm`'s 0x45, while the culture sorts it
    /// before, deciding on the `c` against the `l` and not on the initial at all.
    ///
    /// The widths come with it: nine names take the cap's 128, which is
    /// `(1400 - 128) / 9 - 1 = 140` taken down by the cap at 4392, and twenty take
    /// the derived 62.
    #[test]
    fn the_picks_leave_in_the_pins_order() {
        let agent = Uuid::from_u128(0x01);
        let target = Uuid::from_u128(0x02);
        assert_eq!(
            pick_name_width(9),
            128,
            "nine picks take the width the cap sets"
        );
        assert_eq!(
            pick_name_width(20),
            62,
            "twenty picks take the derived width"
        );

        let recording: serde_json::Value =
            serde_json::from_str(include_str!("../../../fixtures/profiles/reads.json"))
                .expect("the recording");
        for case in recording["order"].as_array().expect("the order array") {
            let label = case["label"].as_str().expect("the label");
            let input: Vec<String> = case["input"]
                .as_array()
                .expect("the input")
                .iter()
                .map(|name| name.as_str().expect("a name").to_owned())
                .collect();
            let want: Vec<String> = case["sorted"]
                .as_array()
                .expect("the sorted")
                .iter()
                .map(|name| name.as_str().expect("a name").to_owned())
                .collect();
            let npicks = case["npicks"].as_u64().expect("the count") as usize;
            // One text per name, so the recorded permutation is one answer and the
            // id a name leaves with is one id. The pin's sort is unstable and a case
            // holding two names of one text would record either order of them.
            let mut texts: Vec<&str> = input.iter().map(String::as_str).collect();
            texts.sort();
            texts.dedup();
            assert_eq!(
                texts.len(),
                input.len(),
                "{label}: the case holds two names of one text"
            );

            let picks: Vec<(Uuid, String)> = input
                .iter()
                .enumerate()
                .map(|(n, name)| (Uuid::from_u128(0x100 + n as u128), name.clone()))
                .collect();
            let mut state = state(agent);
            state
                .send_picks_reply(&expect(agent), target, picks.clone())
                .unwrap();
            let packet = queued::<AvatarPicksReply>(&state);
            assert_eq!(packet.agent_data.agent_id, agent, "{label}");
            assert_eq!(packet.agent_data.target_id, target, "{label}");
            assert_eq!(
                packet.data.len(),
                npicks,
                "{label}: the cut is the cap's worth, or the list's own length \
                 where the list is shorter"
            );
            let names: Vec<String> = packet
                .data
                .iter()
                .map(|row| field_str(&row.pick_name))
                .collect();
            assert_eq!(
                names,
                want[..npicks],
                "{label}: the order the pin's runtime answered"
            );
            for (row, name) in packet.data.iter().zip(&names) {
                let came_in = picks
                    .iter()
                    .find(|(_, came_in)| came_in == name)
                    .map(|(id, _)| *id);
                assert_eq!(
                    came_in,
                    Some(row.pick_id),
                    "{label}: {name} left with an id it did not come in with"
                );
            }
        }
    }

    /// The two boundaries the reviews of Q860 named, and the ids they asked to have
    /// asserted: twenty-one stored picks each, `01` to `19` and a pair of names the
    /// cut at 4389 lands between, so the question is which pick id a viewer is still
    /// shown and not merely which twenty names leave.
    ///
    /// The first is the second review's. `Alpine` against `azalea` is -1 measured in
    /// the recording's `pairs`, decided by the `l` against the `z` at the second
    /// position, so `Alpine` leaves in the twentieth place with the id it came in
    /// with and `azalea`, the twenty-first, does not leave at all. A comparator that
    /// answered at the first unequal code point ranks `A` above `a`, puts `azalea` in
    /// the twentieth place and cuts `Alpine`.
    ///
    /// The second is the third review's, and it is the case the two rank tables this
    /// file used to hold got wrong: `Éclair` against `Elm` is -1 measured too, and it
    /// is decided by the `c` against the `l`, the accented initial not being the
    /// difference that decides. A rank per character tells U+00C9 apart from `E` and
    /// answers at the initial, which puts `Elm` in the twentieth place and cuts the
    /// id the pin keeps. The accented name is written as an escape rather than a
    /// literal so that the file cannot depend on how its own source is normalised:
    /// U+00C9 and `e` followed by the combining acute are the two spellings the
    /// recording compares, and a literal would settle that question by accident.
    ///
    /// Each case runs twice, over two input orders that answer the same twenty in
    /// the same order: the numbered names then the pair, which is the order the
    /// recording gives, and the pair then the numbered names. The second is the one
    /// the id assertions bite on. Under the first, the sorted prefix *is* the input
    /// prefix — `01` to `19` sort first and the kept name is next in both — so an
    /// implementation that paired each leaving name with the id it found at that
    /// position rather than with the id that came in with it sends the same packet,
    /// and measured with only that order it reddens
    /// `the_picks_leave_in_the_pins_order` and not this test. With the pair in front
    /// the two orders part company at the first row, the twentieth place carries that
    /// name and that id together or not at all, and that mutation reddens here too.
    #[test]
    fn the_reviewed_boundary_cases_leave_the_ids_the_pin_leaves() {
        let cases = [("Alpine", "azalea"), ("\u{c9}clair", "Elm")];
        for (kept, cut) in cases {
            for pair_first in [false, true] {
                let agent = Uuid::from_u128(0x01);
                // Ids of their own and none of them the numbered names': `0x100 +
                // 19` is 0x113, so a pair sharing that value would leave the
                // twentieth place answered by two different picks.
                let kept_id = Uuid::from_u128(0x120);
                let cut_id = Uuid::from_u128(0x121);
                let numbered: Vec<(Uuid, String)> = (1..=19)
                    .map(|index| {
                        (
                            Uuid::from_u128(0x100 + index as u128),
                            format!("{index:02}"),
                        )
                    })
                    .collect();
                let pair: Vec<(Uuid, String)> =
                    vec![(kept_id, kept.to_owned()), (cut_id, cut.to_owned())];
                let picks: Vec<(Uuid, String)> = if pair_first {
                    pair.iter().chain(&numbered).cloned().collect()
                } else {
                    numbered.iter().chain(&pair).cloned().collect()
                };
                let mut state = state(agent);
                state
                    .send_picks_reply(&expect(agent), Uuid::from_u128(0x02), picks)
                    .unwrap();
                let packet = queued::<AvatarPicksReply>(&state);
                let label = format!("{kept} against {cut}, pair first: {pair_first}");
                assert_eq!(packet.data.len(), MAX_PROFILE_PICKS, "{label}");
                let names: Vec<String> = packet
                    .data
                    .iter()
                    .map(|row| field_str(&row.pick_name))
                    .collect();
                assert_eq!(
                    packet.data.last().map(|row| row.pick_id),
                    Some(kept_id),
                    "{label}: the twentieth place carries the id that name came in \
                     with"
                );
                assert_eq!(
                    names.last().map(String::as_str),
                    Some(kept),
                    "{label}: the twentieth name"
                );
                assert!(
                    !packet.data.iter().any(|row| row.pick_id == cut_id),
                    "{label}: the twenty-first pick does not leave"
                );
                assert!(
                    names.iter().all(|name| name != cut),
                    "{label}: and its name does not either"
                );
                // Every leaving row carries the id its own name came in with, so the
                // four assertions above are about the twentieth place and not about a
                // pairing that holds for nineteen rows and fails for the last.
                for row in &packet.data {
                    let came_in = numbered
                        .iter()
                        .chain(pair.iter())
                        .find(|(id, _)| *id == row.pick_id)
                        .map(|(_, name)| name.clone());
                    assert_eq!(
                        came_in,
                        Some(field_str(&row.pick_name)),
                        "{label}: a row left with an id a different name came in with"
                    );
                }
            }
        }
    }

    /// The cut at 4389: `Constants.MaxProfilePicks` names leave and no more, so a
    /// dictionary of twenty-one answers with the twenty the sort puts first and
    /// the twenty-first is gone. The name width follows the cut, not the count. The
    /// six cuts the probe recorded are the tests above; this one is the cap alone,
    /// over twenty-one names whose order byte order and the recorded culture agree
    /// on, so what it witnesses is the count and not the sort.
    #[test]
    fn more_picks_than_the_cap_lets_only_the_cap_leave() {
        let agent = Uuid::from_u128(0x01);
        let target = Uuid::from_u128(0x02);
        let picks: Vec<(Uuid, String)> = (0..21_u16)
            .rev()
            .map(|n| (Uuid::from_u128(0x40 + u128::from(n)), format!("{n:02}")))
            .collect();
        let mut state = state(agent);
        state
            .send_picks_reply(&expect(agent), target, picks)
            .unwrap();
        let packet = queued::<AvatarPicksReply>(&state);
        assert_eq!(
            packet.data.len(),
            MAX_PROFILE_PICKS,
            "twenty-one in, the cap's worth out"
        );
        let names: Vec<String> = packet
            .data
            .iter()
            .map(|row| field_str(&row.pick_name))
            .collect();
        assert_eq!(names.first().map(String::as_str), Some("00"));
        assert_eq!(names.last().map(String::as_str), Some("19"));
        assert!(
            names.iter().all(|name| name != "20"),
            "the twenty-first name does not leave"
        );
    }

    /// A tie keeps the dictionary's insertion order, which is the order the
    /// region's rows arrived in. Two names of one text are the only tie
    /// [`super::pick_order::compare`] answers, and the pin's collation answers the
    /// same pair equal, so this is a tie both sides have; the pin's `List.Sort` is
    /// an unstable introsort and may order them either way, and Ferroan is
    /// deterministic. `docs/found/Q860.md` records the difference.
    #[test]
    fn two_picks_of_one_name_keep_the_order_they_came_in() {
        let agent = Uuid::from_u128(0x01);
        let first = Uuid::from_u128(0x21);
        let second = Uuid::from_u128(0x22);
        let mut state = state(agent);
        state
            .send_picks_reply(
                &expect(agent),
                Uuid::from_u128(0x02),
                vec![(first, "same".to_owned()), (second, "same".to_owned())],
            )
            .unwrap();
        let packet = queued::<AvatarPicksReply>(&state);
        assert_eq!(packet.data.len(), 2);
        assert_eq!(packet.data[0].pick_id, first);
        assert_eq!(packet.data[1].pick_id, second);
    }

    /// An empty list still answers a packet, with no `Data` block, which is the
    /// pin's `else` (4405-4406).
    #[test]
    fn an_empty_picks_list_still_answers_a_packet() {
        let agent = Uuid::from_u128(0x01);
        let mut state = state(agent);
        state
            .send_picks_reply(&expect(agent), Uuid::from_u128(0x02), Vec::new())
            .unwrap();
        let packet = queued::<AvatarPicksReply>(&state);
        assert!(packet.data.is_empty());
    }

    /// The (184)'s thirteen arguments in the order the pin passes them
    /// (4526-4541), with the five text fields at their three widths.
    #[test]
    fn the_pick_info_reply_carries_every_argument_at_its_own_width() {
        let agent = Uuid::from_u128(0x01);
        let mut state = state(agent);
        state
            .send_pick_info_reply(
                &expect(agent),
                ScenePickInfo {
                    pick_id: Uuid::from_u128(0x31),
                    creator_id: Uuid::from_u128(0x32),
                    top_pick: true,
                    parcel_id: Uuid::from_u128(0x33),
                    name: "a pick".to_owned(),
                    description: "a description".to_owned(),
                    snapshot_id: Uuid::from_u128(0x34),
                    user: "Chat Bot".to_owned(),
                    original_name: "Chat.System".to_owned(),
                    sim_name: "Test Region".to_owned(),
                    global_pos: [256.5, 128.0, 23.25],
                    sort_order: 7,
                    enabled: true,
                },
            )
            .unwrap();
        let packet = queued::<PickInfoReply>(&state);
        assert_eq!(packet.agent_data.agent_id, agent);
        assert_eq!(packet.data.pick_id, Uuid::from_u128(0x31));
        assert_eq!(packet.data.creator_id, Uuid::from_u128(0x32));
        assert!(packet.data.top_pick);
        assert_eq!(packet.data.parcel_id, Uuid::from_u128(0x33));
        assert_eq!(field_str(&packet.data.name), "a pick");
        assert_eq!(field_str(&packet.data.desc), "a description");
        assert_eq!(packet.data.snapshot_id, Uuid::from_u128(0x34));
        assert_eq!(field_str(&packet.data.user), "Chat Bot");
        assert_eq!(field_str(&packet.data.original_name), "Chat.System");
        assert_eq!(field_str(&packet.data.sim_name), "Test Region");
        assert_eq!(packet.data.pos_global.to_array(), [256.5, 128.0, 23.25]);
        assert_eq!(packet.data.sort_order, 7);
        assert!(packet.data.enabled);
    }

    /// The two one-argument fields are cut to the width the template gives and
    /// reported; a field the pin writes whole reports nothing, because the cut is
    /// the pin's.
    #[test]
    fn a_one_argument_field_is_cut_to_the_template_and_reported() {
        let _serial = lock_bounds();
        let before = limit_hits(ferroan_diag::CLIENT_PROFILE_TEXT_BYTES, "truncate");
        let long = "a".repeat(300);
        let cut = profile_text(&long);
        assert_eq!(cut.len(), PROFILE_TEXT_MAX, "254 text bytes and the NUL");
        assert_eq!(cut.last(), Some(&0));
        assert_eq!(
            limit_hits(ferroan_diag::CLIENT_PROFILE_TEXT_BYTES, "truncate"),
            before + 1,
            "the cut reports once"
        );

        // A NUL ends the text where `CleanString` would, and still reports.
        let before = limit_hits(ferroan_diag::CLIENT_PROFILE_TEXT_BYTES, "truncate");
        assert_eq!(profile_text("ab\0ignored"), b"ab\0");
        assert_eq!(
            limit_hits(ferroan_diag::CLIENT_PROFILE_TEXT_BYTES, "truncate"),
            before + 1
        );

        // Within the width and free of U+0000: exactly the pin's bytes.
        let before = limit_hits(ferroan_diag::CLIENT_PROFILE_TEXT_BYTES, "truncate");
        assert_eq!(profile_text(""), Vec::<u8>::new());
        assert_eq!(profile_text("short"), b"short\0");
        let wide = "é".repeat(127);
        assert_eq!(
            profile_text(&wide).len(),
            PROFILE_TEXT_MAX,
            "cut on a character boundary"
        );
        assert_eq!(
            limit_hits(ferroan_diag::CLIENT_PROFILE_TEXT_BYTES, "truncate"),
            before,
            "a field the pin writes whole reports nothing"
        );
    }

    /// [`ferroan_diag::CLIENT_CLASSIFIED_DESC_BYTES`] is the one bound this item
    /// adds with no recording behind it — the (44) has no oracle command of its
    /// own at this pin and the byte-level `SendClassifiedInfoReply` row is
    /// pending — so the cut, the fill and the readout are witnessed here and
    /// nowhere else, and without this probe the row would be a claim.
    ///
    /// The two U+0000 rows below are the ones the rule turned on. The (44)'s
    /// `Desc` and the (400)'s `EMail` go through the same
    /// [`ferroan_protocol::string_to_bytes_utils_within`], and
    /// `circuit_user_info.rs`'s fifteen recorded rows bind that function for the
    /// `EMail`; these two shapes are what binds it for the `Desc`, where no
    /// recording reaches.
    #[test]
    fn the_classified_description_is_cut_at_the_width_and_reported() {
        let _serial = lock_bounds();
        let id = ferroan_diag::CLIENT_CLASSIFIED_DESC_BYTES;

        // Nothing below the width is a cut, and the pin's own bytes come back:
        // an empty description and one of a single U+0000 both allocate nothing
        // (1982-1983), and `"short"` is the text with the terminator 1986 puts at
        // `[count]`.
        let before = limit_hits(id, "truncate");
        assert_eq!(classified_desc(""), Vec::<u8>::new(), "an empty text");
        assert_eq!(
            classified_desc("\0"),
            Vec::<u8>::new(),
            "one NUL counts zero"
        );
        assert_eq!(classified_desc("short"), b"short\0", "the text and its NUL");
        assert_eq!(
            limit_hits(id, "truncate"),
            before,
            "a description the pin writes whole reports nothing"
        );

        // The two shapes the two rules part on. `"\0after"` counts six and
        // allocates seven — all of them zeros, since the copy 2050-2052 stops at
        // the text's first NUL and 1986's terminator is the seventh byte — where
        // the earlier reading answered the empty array. `"abc\0"` counts three
        // and allocates four, where the earlier reading sized from the whole
        // length and put down a fifth zero.
        assert_eq!(
            classified_desc("\0after"),
            vec![0u8; 7],
            "a leading U+0000 allocates the array and fills it with zeros"
        );
        assert_eq!(
            classified_desc("abc\0"),
            b"abc\0",
            "a trailing U+0000 is counted one less than the text's length"
        );
        assert_eq!(
            classified_desc("ab\0cd"),
            b"ab\0\0\0\0",
            "an embedded U+0000 ends the copy and the rest is the array's zeros"
        );

        // Above the width: the array is cut to the width the declaration gives,
        // the cut is the fill and not a garbled tail, and the readout carries the
        // text's whole length and not the array's. The ring is read here and not
        // at the end of the test because `ferroan-diag` logs one line per id per
        // minute and counts the rest, so this first hit is the one whose line is
        // guaranteed to be there.
        let long = "d".repeat(CLASSIFIED_DESC_MAX + 1);
        let before = limit_hits(id, "truncate");
        let cut = classified_desc(&long);
        assert_eq!(
            cut.len(),
            CLASSIFIED_DESC_MAX,
            "cut at the width the field's declaration gives it"
        );
        assert!(
            cut.iter().all(|&byte| byte == b'd'),
            "and the cut is the fill and not a garbled tail"
        );
        assert_eq!(
            limit_hits(id, "truncate"),
            before + 1,
            "the cut reports once"
        );
        let report = ferroan_diag::render();
        assert!(
            report.contains(&format!(
                "limit {id} hard truncate configured={CLASSIFIED_DESC_MAX} \
                 observed={} route=profiles",
                long.len()
            )),
            "the readout did not carry the text's whole length against the \
             bound: {report}"
        );

        // The boundary, which is where the trailing U+0000 earns its place: 65535
        // bytes carrying none allocate 65536 and are reported, the same length
        // whose last byte is a U+0000 counts 65534, allocates exactly the width
        // and reports nothing, and 65536 bytes ending in one are reported.
        let before = limit_hits(id, "truncate");
        assert_eq!(
            classified_desc(&"x".repeat(CLASSIFIED_DESC_MAX)).len(),
            CLASSIFIED_DESC_MAX
        );
        assert_eq!(
            limit_hits(id, "truncate"),
            before + 1,
            "a text of the width and no U+0000 allocates one byte more"
        );
        let before = limit_hits(id, "truncate");
        let whole = classified_desc(&format!("{}\0", "e".repeat(CLASSIFIED_DESC_MAX - 1)));
        assert_eq!(whole.len(), CLASSIFIED_DESC_MAX, "count + 1 is the width");
        assert_eq!(
            whole[CLASSIFIED_DESC_MAX - 1],
            0,
            "and the terminator is the array's last byte"
        );
        assert_eq!(
            limit_hits(id, "truncate"),
            before,
            "the trailing U+0000 is what keeps it under the bound"
        );
        let before = limit_hits(id, "truncate");
        classified_desc(&format!("{}\0", "e".repeat(CLASSIFIED_DESC_MAX)));
        assert_eq!(
            limit_hits(id, "truncate"),
            before + 1,
            "one byte more, ending in a U+0000, is over it"
        );
    }

    /// [`profile_bytes`]'s three shapes, over arrays the pinned assembly itself
    /// allocated.
    ///
    /// Every array this door is handed comes out of `Utils.StringToBytes(str)`, the
    /// uncapped one-argument overload, and `fixtures/region-write/cases/
    /// stringtobytes.txt` records that function's own output at Pin10 — so the
    /// arrays below are rows read out of the recording and not bytes written to
    /// suit the cut. `CharterMember` (3389) is the field they stand for:
    /// `UserProfileModule.cs` 130 turns the account service's `UserTitle` through
    /// that overload, which `crates/ferroan-region/src/avatar_properties.rs` 680
    /// ports as `string_to_bytes_uncapped`, and 668 and 868 turn the two literals
    /// through it too.
    ///
    /// What decides is the byte read off the end and not the array's length:
    /// `two-fifty-four` is 255 bytes — 254 letters and the terminator — and goes
    /// through byte for byte, where `two-fifty-five` is 256 and is cut to 255.
    /// Both are recorded rows and the one byte between them is the whole of the
    /// boundary, which is why this door needs a probe of its own and
    /// [`profile_text`]'s does not answer for it: a `&str` has no terminator to
    /// read off the end, so the two doors part on the one shape.
    ///
    /// The readout's `observed` number is not witnessed here, and the reason is the
    /// id's sharing rather than the shape. `ferroan-diag` logs one line per id per
    /// minute — `take_log`'s slot — and two sibling probes on
    /// `client.profile-text-bytes`, `a_one_argument_field_is_cut_to_the_template_and_reported`
    /// and `the_one_argument_cut_matches_the_recorded_overload_row_by_row`, run in
    /// this same binary inside the same minute, so whichever of the three wins the
    /// slot is the only one whose line reaches the ring. The counters are not
    /// throttled and are what this file can witness; that the number is the array's
    /// whole length and not the content's is the claim
    /// `docs/limits/client.profile-text-bytes.md` carries, and it is stated there.
    #[test]
    fn the_charter_member_array_is_cut_at_the_width_and_reported() {
        let _serial = lock_bounds();
        let id = ferroan_diag::CLIENT_PROFILE_TEXT_BYTES;

        // At or under the width: the array the pin allocated is the array that goes
        // out, and nothing reports. The last of the five is the width itself, which
        // is the shape every real `UserTitle` has and the one Q885's 26-byte NPC
        // literal is a smaller case of.
        let before = limit_hits(id, "truncate");
        for (row, input) in [
            ("empty", ""),
            ("ascii", "Estate Name"),
            ("trailing-nul", "ab\0"),
            ("utf8", "éü"),
            ("two-fifty-four", &"x".repeat(PROFILE_TEXT_MAX - 1)),
        ] {
            let recorded = stringtobytes_case(row, input);
            assert_eq!(
                profile_bytes(&recorded),
                recorded,
                "{row}: the array the pin allocated goes through unchanged"
            );
        }
        assert_eq!(
            limit_hits(id, "truncate"),
            before,
            "an array the overload already terminated reports nothing"
        );

        // One past it. The content read off the end is the whole 255, so the cut
        // runs, the array comes back as 254 letters under the terminator the
        // template gives, and the report fires once.
        let at_width = stringtobytes_case("two-fifty-four", &"x".repeat(PROFILE_TEXT_MAX - 1));
        let over = stringtobytes_case("two-fifty-five", &"x".repeat(PROFILE_TEXT_MAX));
        let before = limit_hits(id, "truncate");
        let cut = profile_bytes(&over);
        assert_eq!(cut, at_width, "cut to the width the declaration gives");
        assert_eq!(
            limit_hits(id, "truncate"),
            before + 1,
            "the cut reports once"
        );

        // The same 255 bytes with the terminator taken off the end: the content
        // read off the end is now the whole array, so this one is cut where the row
        // above went through, and the two together are the witness that the end and
        // not the length decides. No producer at the pin hands this door such an
        // array — the overload always appends the terminator, and the one Ferroan
        // producer that can leave it off is `avatar_properties.rs` 682's
        // middle-nibble byte, which is one byte and never reaches the cut — so the
        // arm is defensive, and a defensive arm is worth more witnessed than left to
        // be found by whoever first hands it something.
        let bare = b"x".repeat(PROFILE_TEXT_MAX);
        let before = limit_hits(id, "truncate");
        assert_eq!(
            profile_bytes(&bare),
            at_width,
            "the byte read off the end decides, not the array's length"
        );
        assert_eq!(
            limit_hits(id, "truncate"),
            before + 1,
            "and it reports the same way"
        );
    }

    /// Yields until `condition` holds or `budget` has gone by, and says which. The
    /// crate's bound probes wait the same way, and the second form — waiting for
    /// something *not* to happen — is the one a per-request spawn would fail.
    async fn within(budget: Duration, mut condition: impl FnMut() -> bool) -> bool {
        let start = Instant::now();
        while !condition() {
            if start.elapsed() >= budget {
                return false;
            }
            tokio::task::yield_now().await;
        }
        true
    }

    /// A ninth request past the depth is refused and reported, and the eight the
    /// circuit already has out keep their places. The worker's scene answer never
    /// resolves, so the place it holds is held for the whole probe and the eight
    /// behind it fill **this row's** bound and not the queue's, which Q920 widened
    /// to the three rows' caps added and which the eight here never fill.
    #[tokio::test]
    // The ninth request's refusal moves the process-global
    // `client.profile-requests` counter that every bound test in the crate reads,
    // so it runs under `BOUNDS_SERIAL`, the convention `circuit.rs`'s own bound
    // probes and `crates/ferroan-services/src/groups/tests.rs` follow. The probe
    // waits for the worker to take the first request and the refusal happens after
    // that wait, so the guard spans an await: the hazard the lint names — blocking
    // an executor thread on a mutex — does not apply to a test-only mutex on this
    // runtime, and nothing the worker runs takes the lock.
    // `crates/ferroan-scene/src/objects.rs`'s bound tests carry the same allow for
    // the same reason.
    #[allow(clippy::await_holding_lock)]
    async fn a_ninth_profile_request_is_refused_and_reported() {
        let _serial = lock_bounds();
        let agent = Uuid::from_u128(0x01);
        let mut state = state(agent);
        let started = Arc::new(AtomicUsize::new(0));
        let counting = Arc::clone(&started);
        let scene: LoginScene = Arc::new(move |_agent, _call| {
            counting.fetch_add(1, Ordering::AcqRel);
            SceneAnswer::wait(std::future::pending::<SceneResult>())
        });
        let (engine, _answers) = spawn_async_engine(scene, agent);
        state.async_engine = Some(engine);

        // The figures the probe drives are written out and not read from the consts
        // they stand for, so a const that moves without its limits row fails here
        // rather than passing green: the loop below counts this row's own share of
        // the queue and would follow it anywhere.
        assert_eq!(MAX_PROFILE_REQUESTS, 8, "the limits row's bound");
        assert_eq!(MAX_GENERIC_REQUESTS, 8, "the sibling row's bound");
        assert_eq!(MAX_AVATAR_PICKERS, 4, "Q920's row on the same queue");
        assert_eq!(
            ASYNC_QUEUE, 20,
            "the one queue holds all three rows' caps, and this row's eight of them"
        );

        let before = limit_hits(ferroan_diag::CLIENT_PROFILE_REQUESTS, "drop");
        state
            .request_profile("avatarpicksrequest".to_owned(), Vec::new())
            .unwrap();
        // The worker takes the first and holds it, so the seven behind it fill
        // this row's own bound and the ninth meets it.
        let took_one = || started.load(Ordering::Acquire) > 0;
        assert!(
            within(Duration::from_secs(5), took_one).await,
            "the worker never took the first request"
        );
        for _ in 0..7 {
            state
                .request_profile("avatarpicksrequest".to_owned(), Vec::new())
                .unwrap();
        }
        state
            .request_profile("avatarnotesrequest".to_owned(), Vec::new())
            .unwrap();
        // The worker holds one place and runs one job at a time, so the eight
        // behind it have not started even after the runtime has had its turn. A
        // task per request starts them all here, and a probe that only counted the
        // queue would pass a bound it does not hold.
        let started_a_second = || started.load(Ordering::Acquire) > 1;
        let second_started = within(Duration::from_millis(200), started_a_second).await;
        assert!(
            !second_started,
            "the worker started a second request while it was still holding the first"
        );
        assert_eq!(
            limit_hits(ferroan_diag::CLIENT_PROFILE_REQUESTS, "drop"),
            before + 1,
            "the ninth request reports once"
        );
    }

    /// Two reads of one avatar do not overlap on one circuit, and the older answer
    /// does not land after the newer one. The scene holds the first call's answer
    /// until the test fires its gate and answers the two behind it at once, so a
    /// circuit that spawned a task per request would issue all three together and
    /// the two quick answers would reach the serve loop before the slow one — the
    /// stale list overwriting the newer. Here the worker is still holding the first
    /// call when the other two are queued, the second is not issued at all until
    /// the gate fires, and the three answers leave in the order the requests
    /// arrived.
    #[tokio::test]
    async fn an_older_read_does_not_overtake_a_newer_one_on_its_circuit() {
        let agent = Uuid::from_u128(0x01);
        let mut state = state(agent);
        let gates: Arc<Mutex<Vec<oneshot::Sender<()>>>> = Arc::default();
        let held = Arc::clone(&gates);
        let calls = Arc::new(AtomicUsize::new(0));
        let counting = Arc::clone(&calls);
        let scene: LoginScene = Arc::new(move |_agent, _call| {
            let ordinal = counting.fetch_add(1, Ordering::AcqRel);
            let name = match ordinal {
                0 => "old",
                1 => "new",
                _ => "newest",
            };
            let answer = SceneReply::Picks {
                target: agent,
                picks: vec![(agent, name.to_owned())],
            };
            let (gate, held_answer) = oneshot::channel::<()>();
            held.lock().expect("the gates").push(gate);
            if ordinal == 0 {
                SceneAnswer::wait(async move {
                    let _ = held_answer.await;
                    Ok(answer)
                })
            } else {
                SceneAnswer::Ready(Ok(answer))
            }
        });
        let (engine, mut answers) = spawn_async_engine(scene, agent);
        state.async_engine = Some(engine);

        for method in ["avatarpicksrequest"; 3] {
            state
                .request_profile(method.to_owned(), Vec::new())
                .unwrap();
        }
        let took_one = || calls.load(Ordering::Acquire) > 0;
        assert!(
            within(Duration::from_secs(5), took_one).await,
            "the worker never took the first request"
        );
        let issued_a_second = || calls.load(Ordering::Acquire) > 1;
        let second_issued = within(Duration::from_millis(500), issued_a_second).await;
        assert!(
            !second_issued,
            "the worker issued a second request while the first was still out"
        );
        assert_eq!(
            gates.lock().expect("the gates").len(),
            1,
            "one call is out and two are queued behind it"
        );

        let gate = gates.lock().expect("the gates").remove(0);
        let _ = gate.send(());

        let mut order = Vec::new();
        for _ in 0..3 {
            let request = tokio::time::timeout(Duration::from_secs(5), answers.recv())
                .await
                .expect("the answer arrives")
                .expect("the worker is still holding the queue");
            match request {
                AsyncAnswer::Profile(ProfileRequest::Picks { picks, .. }) => {
                    order.push(picks[0].1.clone())
                }
                other => panic!("the worker answered {other:?}"),
            }
        }
        assert_eq!(
            order,
            ["old", "new", "newest"],
            "the answers left in the order the three requests arrived"
        );
    }

    /// A circuit the region has not armed has no queue and no worker, so the
    /// request is dropped where the pin's `m_genericPacketHandlers.Count == 0`
    /// return (8985-8986) drops it.
    #[test]
    fn an_unarmed_circuit_sends_nothing() {
        let agent = Uuid::from_u128(0x01);
        let mut state = state(agent);
        state
            .request_profile("avatarpicksrequest".to_owned(), Vec::new())
            .unwrap();
        assert!(state.pending_task.is_empty());
        assert!(state.async_engine.is_none());
    }

    fn use_circuit(agent: Uuid, session: Uuid, code: u32) -> UseCircuitCode {
        let mut message = UseCircuitCode::default();
        message.circuit_code.code = code;
        message.circuit_code.id = agent;
        message.circuit_code.session_id = session;
        message
    }

    async fn send<M: Msg>(sock: &UdpSocket, to: SocketAddr, seq: u32, message: &M, reliable: bool) {
        let mut bytes = Vec::new();
        build_packet(message, seq, reliable, false, &[], &mut bytes).unwrap();
        sock.send_to(&bytes, to).await.unwrap();
    }

    async fn recv(
        sock: &UdpSocket,
        buf: &mut [u8],
        budget: Duration,
    ) -> Option<ferroan_protocol::IncomingPacket> {
        let Ok(Ok((len, _))) = tokio::time::timeout(budget, sock.recv_from(buf)).await else {
            return None;
        };
        parse_packet(&buf[..len]).ok()
    }

    /// Every packet of one id the socket delivers inside `budget`, decoded, with
    /// the resends removed.
    ///
    /// The circuit resends every unacked reliable packet once its hundred
    /// milliseconds have passed (`RESEND_INTERVAL`, `circuit.rs` 167 and
    /// `State::maintain`) and this viewer never acks, so one packet can arrive
    /// several times inside one window. A resend carries the sequence the first
    /// delivery carried, so a sequence already in `seen` is the same packet and
    /// not a second one. `seen` is shared by every leg of the test, which is what
    /// lets a resend that lands inside a later window be removed there rather than
    /// counted as that leg's answer.
    async fn collect<M: Msg>(
        sock: &UdpSocket,
        buf: &mut [u8],
        budget: Duration,
        seen: &mut Vec<u32>,
    ) -> Vec<M> {
        let mut found = Vec::new();
        let start = Instant::now();
        while start.elapsed() < budget {
            let Some(packet) = recv(sock, buf, Duration::from_millis(100)).await else {
                continue;
            };
            if packet.id != M::ID || seen.contains(&packet.sequence) {
                continue;
            }
            seen.push(packet.sequence);
            found.push(packet.decode::<M>().unwrap());
        }
        found
    }

    /// One (261) with a method name and the parameters the viewer would send,
    /// each field NUL-terminated the way the viewer writes it.
    fn generic(agent: Uuid, session: Uuid, method: &str, params: &[&str]) -> GenericMessage {
        let mut message = GenericMessage::default();
        message.agent_data.agent_id = agent;
        message.agent_data.session_id = session;
        let mut name = method.as_bytes().to_vec();
        name.push(0);
        message.method_data.method = name;
        for param in params {
            let mut field = param.as_bytes().to_vec();
            field.push(0);
            message
                .param_list
                .push(generic_message::ParamList { parameter: field });
        }
        message
    }

    /// The whole door, from the packet to the answer: a (261) on a live circuit
    /// leaves as the reply packet the region's answer names, for each of the four
    /// methods, and the method arrives with the case and the surrounding space
    /// `HandleGenericMessage` (8990) strips before its lookup. A method the
    /// table does not hold leaves nothing, as a dictionary miss does (8992).
    #[tokio::test]
    async fn a_generic_message_leaves_as_the_reply_its_method_asks_for() {
        let server = CircuitServer::bind().await.unwrap();
        let agent = Uuid::from_u128(0x01);
        let target = Uuid::from_u128(0x02);
        let pick = Uuid::from_u128(0x03);
        let classified = Uuid::from_u128(0x04);
        server.set_login_scene(Arc::new(move |_agent, call| {
            let result: crate::circuit::SceneResult = match call {
                SceneCall::GenericMessage { method, .. } => match method.as_str() {
                    "avatarclassifiedsrequest" => Ok(SceneReply::Classifieds {
                        target,
                        classifieds: vec![(classified, "East Ad".to_owned())],
                    }),
                    "avatarnotesrequest" => Ok(SceneReply::Notes {
                        target,
                        notes: Some("a note".to_owned()),
                    }),
                    "avatarpicksrequest" => Ok(SceneReply::Picks {
                        target,
                        picks: vec![(pick, "A Pick".to_owned())],
                    }),
                    "pickinforequest" => Ok(SceneReply::PickInfo(ScenePickInfo {
                        pick_id: pick,
                        creator_id: target,
                        top_pick: false,
                        parcel_id: Uuid::nil(),
                        name: "A Pick".to_owned(),
                        description: String::new(),
                        snapshot_id: Uuid::nil(),
                        user: "Chat Bot".to_owned(),
                        original_name: String::new(),
                        sim_name: "Test Region".to_owned(),
                        global_pos: [1.5, 2.5, 3.5],
                        sort_order: 0,
                        enabled: true,
                    })),
                    _ => Ok(SceneReply::Missing),
                },
                _ => Ok(SceneReply::Missing),
            };
            result.into()
        }));
        let addr = server.local_addr().unwrap();
        let expect = expect(agent);
        let serving = server.clone();
        let task =
            tokio::spawn(async move { serving.serve_one(expect, Duration::from_secs(20)).await });
        let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        send(
            &sock,
            addr,
            1,
            &use_circuit(agent, expect.session_id, expect.circuit_code),
            true,
        )
        .await;
        let mut buf = [0u8; 4096];
        let mut seen = false;
        // Every reliable sequence this viewer has been delivered, so `collect` can
        // drop a resend. Shared by all five legs below.
        let mut sequences: Vec<u32> = Vec::new();
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(2) && !seen {
            seen = recv(&sock, &mut buf, Duration::from_millis(100))
                .await
                .is_some_and(|packet| packet.id == RegionHandshake::ID);
        }
        assert!(seen, "the handshake never arrived");

        // A method the table does not hold answers nothing, as a dictionary miss
        // does (8992). This runs before any reply has been sent, because the
        // circuit resends an unacked reliable packet and the viewer here never
        // acks: once a (178) has gone out it can come back inside a later window,
        // and "no packet of this id arrived" would then witness the resend rather
        // than the miss.
        let mut request = generic(agent, expect.session_id, "autopilot", &[]);
        request.agent_data.session_id = expect.session_id;
        send(&sock, addr, 2, &request, true).await;
        let unexpected = collect::<AvatarPicksReply>(
            &sock,
            &mut buf,
            Duration::from_millis(600),
            &mut sequences,
        )
        .await;
        assert!(
            unexpected.is_empty(),
            "a method the table does not hold answers nothing (8992): {unexpected:?}"
        );

        // The method arrives with the case and the surrounding space; the
        // lower-cased, trimmed name is what reaches the scene, so the (178) below
        // proves the circuit's transformation and not only its routing.
        let mut request = generic(
            agent,
            expect.session_id,
            "  AvatarPicksRequest ",
            &[&pick.to_string()],
        );
        request.agent_data.session_id = expect.session_id;
        send(&sock, addr, 3, &request, true).await;
        let replies =
            collect::<AvatarPicksReply>(&sock, &mut buf, Duration::from_secs(1), &mut sequences)
                .await;
        assert_eq!(replies.len(), 1, "{replies:?}");
        assert_eq!(replies[0].agent_data.agent_id, agent);
        assert_eq!(replies[0].agent_data.target_id, target);
        assert_eq!(replies[0].data.len(), 1);
        assert_eq!(replies[0].data[0].pick_id, pick);
        assert_eq!(field_str(&replies[0].data[0].pick_name), "A Pick");

        let mut request = generic(agent, expect.session_id, "avatarnotesrequest", &[]);
        request.agent_data.session_id = expect.session_id;
        send(&sock, addr, 4, &request, true).await;
        let replies =
            collect::<AvatarNotesReply>(&sock, &mut buf, Duration::from_secs(1), &mut sequences)
                .await;
        assert_eq!(replies.len(), 1, "{replies:?}");
        assert_eq!(replies[0].data.target_id, target);
        assert_eq!(field_str(&replies[0].data.notes), "a note");

        let mut request = generic(agent, expect.session_id, "avatarclassifiedsrequest", &[]);
        request.agent_data.session_id = expect.session_id;
        send(&sock, addr, 5, &request, true).await;
        let replies = collect::<AvatarClassifiedReply>(
            &sock,
            &mut buf,
            Duration::from_secs(1),
            &mut sequences,
        )
        .await;
        assert_eq!(replies.len(), 1, "{replies:?}");
        assert_eq!(replies[0].agent_data.target_id, target);
        assert_eq!(replies[0].data.len(), 1);
        assert_eq!(replies[0].data[0].classified_id, classified);
        assert_eq!(field_str(&replies[0].data[0].name), "East Ad");

        let mut request = generic(agent, expect.session_id, "pickinforequest", &[]);
        request.agent_data.session_id = expect.session_id;
        send(&sock, addr, 6, &request, true).await;
        let replies =
            collect::<PickInfoReply>(&sock, &mut buf, Duration::from_secs(1), &mut sequences).await;
        assert_eq!(replies.len(), 1, "{replies:?}");
        assert_eq!(replies[0].data.pick_id, pick);
        assert_eq!(replies[0].data.pos_global.to_array(), [1.5, 2.5, 3.5]);

        let mut logout = LogoutRequest::default();
        logout.agent_data.agent_id = agent;
        logout.agent_data.session_id = expect.session_id;
        send(&sock, addr, 7, &logout, true).await;
        task.await.unwrap().unwrap();
    }

    /// One (177) with the target and the notes a viewer writes, the notes
    /// NUL-terminated the way `Utils.StringToBytes` leaves them.
    fn notes_update(agent: Uuid, session: Uuid, target: Uuid, notes: &str) -> AvatarNotesUpdate {
        let mut message = AvatarNotesUpdate::default();
        message.agent_data.agent_id = agent;
        message.agent_data.session_id = session;
        message.data.target_id = target;
        message.data.notes = terminated(notes);
        message
    }

    /// One (46) with the classified a viewer deletes.
    fn classified_delete(agent: Uuid, session: Uuid, classified: Uuid) -> ClassifiedDelete {
        let mut message = ClassifiedDelete::default();
        message.agent_data.agent_id = agent;
        message.agent_data.session_id = session;
        message.data.classified_id = classified;
        message
    }

    /// One (186) with the pick a viewer deletes.
    fn pick_delete(agent: Uuid, session: Uuid, pick: Uuid) -> PickDelete {
        let mut message = PickDelete::default();
        message.agent_data.agent_id = agent;
        message.agent_data.session_id = session;
        message.data.pick_id = pick;
        message
    }

    /// One (401) with the two preferences a viewer writes, the directory
    /// visibility NUL-terminated.
    fn update_user_info(
        agent: Uuid,
        session: Uuid,
        email: bool,
        visibility: &str,
    ) -> UpdateUserInfo {
        let mut message = UpdateUserInfo::default();
        message.agent_data.agent_id = agent;
        message.agent_data.session_id = session;
        message.user_data.im_via_e_mail = email;
        message.user_data.directory_visibility = terminated(visibility);
        message
    }

    fn terminated(text: &str) -> Vec<u8> {
        let mut field = text.as_bytes().to_vec();
        field.push(0);
        field
    }

    /// The four Q861 calls as text, naming the variant and every field its decode
    /// arm fills. `SceneCall` carries no `PartialEq` and this crate's public enum
    /// does not grow one for a test, so the leg below compares these strings; the
    /// field order is the arm's own, so a swapped target and notes or an inverted
    /// `visible` reddens on the string and not only on a count.
    fn render_profile_call(call: &SceneCall) -> String {
        match call {
            SceneCall::AvatarNotesUpdate(notes) => format!(
                "AvatarNotesUpdate target={} notes={:?}",
                notes.target, notes.notes
            ),
            SceneCall::ClassifiedDelete(id) => format!("ClassifiedDelete {id}"),
            SceneCall::PickDelete(id) => format!("PickDelete {id}"),
            SceneCall::UpdateUserInfo(info) => format!(
                "UpdateUserInfo im_via_email={} visible={}",
                info.im_via_email, info.visible
            ),
            other => format!("{other:?}"),
        }
    }

    /// The whole door for Q861's four writes, from the packet to what the module
    /// leaves: each one reaches the scene as the call its packet decodes to, and
    /// three of them answer **nothing** while the fourth answers a (178) and a
    /// failed one an alert.
    ///
    /// This is the leg [`a_generic_message_leaves_as_the_reply_its_method_asks_for`]
    /// runs for the (261), over the four packet ids: the scene's recorded calls
    /// are what witnesses the decode arm's own work — the notes' text through
    /// [`message_str`], and `DirectoryVisibility` compared with the literal
    /// `"hidden"` at `LLClientView.cs` 9564 — because a scene that only counted
    /// calls would stay green under an arm that passed the packet's raw bytes or
    /// inverted the comparison. The three silent legs run **before** the (178)
    /// leg, for the resend reason that test's first leg gives: the circuit resends
    /// an unacked reliable packet and this viewer never acks, so a (178) or an
    /// alert sent earlier could come back inside a later window and witness the
    /// resend rather than the silence.
    #[tokio::test]
    async fn four_profile_writes_leave_what_the_module_leaves() {
        let server = CircuitServer::bind().await.unwrap();
        let agent = Uuid::from_u128(0x01);
        let target = Uuid::from_u128(0x02);
        let pick = Uuid::from_u128(0x03);
        let classified = Uuid::from_u128(0x04);
        let stranger = Uuid::from_u128(0x05);
        let calls: Arc<Mutex<Vec<String>>> = Arc::default();
        let recorded = Arc::clone(&calls);
        server.set_login_scene(Arc::new(move |agent, call| {
            recorded
                .lock()
                .expect("the calls")
                .push(render_profile_call(&call));
            let result: crate::circuit::SceneResult = match &call {
                // 1379-1382: a delete that landed answers the sender's remaining
                // picks, and one the service refused answers 1364-1365's alert.
                SceneCall::PickDelete(id) if *id == pick => Ok(SceneReply::Picks {
                    target: agent,
                    picks: vec![(pick, "A Pick".to_owned())],
                }),
                SceneCall::PickDelete(_) => Ok(SceneReply::Alert {
                    message: "Error picks delete".to_owned(),
                    modal: false,
                }),
                // 1470, 860 and 1507: three methods that end with no packet.
                _ => Ok(SceneReply::Missing),
            };
            result.into()
        }));
        let addr = server.local_addr().unwrap();
        let expect = expect(agent);
        let serving = server.clone();
        let task =
            tokio::spawn(async move { serving.serve_one(expect, Duration::from_secs(20)).await });
        let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        send(
            &sock,
            addr,
            1,
            &use_circuit(agent, expect.session_id, expect.circuit_code),
            true,
        )
        .await;
        let mut buf = [0u8; 4096];
        let mut seen = false;
        let mut sequences: Vec<u32> = Vec::new();
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(2) && !seen {
            seen = recv(&sock, &mut buf, Duration::from_millis(100))
                .await
                .is_some_and(|packet| packet.id == RegionHandshake::ID);
        }
        assert!(seen, "the handshake never arrived");

        // The (177): the target and the notes as the packet carried them, and no
        // packet back — 1470 is the end of a method that sends nothing.
        send(
            &sock,
            addr,
            2,
            &notes_update(agent, expect.session_id, target, "a note"),
            true,
        )
        .await;
        assert!(
            collect::<AgentAlertMessage>(
                &sock,
                &mut buf,
                Duration::from_millis(600),
                &mut sequences
            )
            .await
            .is_empty(),
            "1470 sends no packet"
        );

        // The (46): the classified id, and no packet back — 860.
        send(
            &sock,
            addr,
            3,
            &classified_delete(agent, expect.session_id, classified),
            true,
        )
        .await;
        assert!(
            collect::<AgentAlertMessage>(
                &sock,
                &mut buf,
                Duration::from_millis(600),
                &mut sequences
            )
            .await
            .is_empty(),
            "860 sends no packet"
        );

        // The (401), twice: `"hidden"` is the one text 9564 turns into `false`,
        // and every other one — including an empty field — is visible.
        send(
            &sock,
            addr,
            4,
            &update_user_info(agent, expect.session_id, true, "hidden"),
            true,
        )
        .await;
        send(
            &sock,
            addr,
            5,
            &update_user_info(agent, expect.session_id, false, ""),
            true,
        )
        .await;
        assert!(
            collect::<AgentAlertMessage>(
                &sock,
                &mut buf,
                Duration::from_millis(600),
                &mut sequences
            )
            .await
            .is_empty(),
            "1507 sends no packet on either"
        );

        // The (186) that lands: one (178), 1379-1380.
        send(
            &sock,
            addr,
            6,
            &pick_delete(agent, expect.session_id, pick),
            true,
        )
        .await;
        let replies =
            collect::<AvatarPicksReply>(&sock, &mut buf, Duration::from_secs(1), &mut sequences)
                .await;
        assert_eq!(replies.len(), 1, "{replies:?}");
        assert_eq!(
            replies[0].agent_data.agent_id, agent,
            "4374-4409 carries the sender's own id"
        );
        assert_eq!(replies[0].agent_data.target_id, agent, "1380's target");
        assert_eq!(replies[0].data.len(), 1);
        assert_eq!(replies[0].data[0].pick_id, pick);
        assert_eq!(field_str(&replies[0].data[0].pick_name), "A Pick");

        // The (186) the service refused: 1364-1365's alert, non-modal, and the
        // "/" 3237-3238 puts on it.
        send(
            &sock,
            addr,
            7,
            &pick_delete(agent, expect.session_id, stranger),
            true,
        )
        .await;
        let alerts =
            collect::<AgentAlertMessage>(&sock, &mut buf, Duration::from_secs(1), &mut sequences)
                .await;
        assert_eq!(alerts.len(), 1, "{alerts:?}");
        assert_eq!(alerts[0].agent_data.agent_id, agent, "3232-3243");
        assert!(!alerts[0].alert_data.modal, "1365 passes false");
        assert_eq!(
            field_str(&alerts[0].alert_data.message),
            "/Error picks delete",
            "3237-3238's slash on a non-modal message"
        );

        let logged = calls.lock().expect("the calls").clone();
        assert_eq!(
            logged,
            vec![
                format!("AvatarNotesUpdate target={target} notes={:?}", "a note"),
                format!("ClassifiedDelete {classified}"),
                "UpdateUserInfo im_via_email=true visible=false".to_owned(),
                "UpdateUserInfo im_via_email=false visible=true".to_owned(),
                format!("PickDelete {pick}"),
                format!("PickDelete {stranger}"),
            ],
            "the six packets reached the scene as the calls they decode to, in order"
        );

        let mut logout = LogoutRequest::default();
        logout.agent_data.agent_id = agent;
        logout.agent_data.session_id = expect.session_id;
        send(&sock, addr, 8, &logout, true).await;
        task.await.unwrap().unwrap();
    }

    /// The whole door for Q921's (399), from the packet to what leaves: a
    /// `UserInfoRequest` on a live circuit comes back as the (400) the region's
    /// answer names, and the scene is handed `SceneCall::UserInfoRequest` twice
    /// and nothing else.
    ///
    /// This is the leg `four_profile_writes_leave_what_the_module_leaves` runs
    /// for Q861's four, over the one profile id whose handler reads neither of
    /// the packet's two fields — `HandleUserInfoRequest` (`LLClientView.cs`
    /// 9544-9554) takes `Packet _` and passes the client alone — so the packet's
    /// bytes witness nothing and only the door's own routing can. It is the
    /// crate's one test that reaches the decode arm in `circuit.rs` and
    /// `State::request_user_info` together: the four writes above post through
    /// `request_profile_write` and this posts through the other, so deleting
    /// either arm leaves the rest of the crate's suite green.
    ///
    /// Sent **twice**, for two reasons. The pin raises `OnUserInfoRequest` on
    /// every one and the module answers every one (1515-1533), so a circuit that
    /// answered the first and dropped the second would pass a test that sent one;
    /// and the second leg is what witnesses the profile count is given back, since
    /// a job that never settled would still hold a slot of
    /// `MAX_PROFILE_REQUESTS` and the count is what
    /// `State::enqueue_profile_job` refuses on. The two answers differ in **both**
    /// of the booleans and not in one, so a reply that swapped `IMViaEMail` with
    /// `visible` reddens here; and the (400) then carries both literals 4461
    /// derives — `Utils.StringToBytes` appends its terminator, so `"hidden\0"` at
    /// seven bytes and `"default\0"` at eight — and the email 1532's third field
    /// put through 4463's overload.
    #[tokio::test]
    async fn a_user_info_request_leaves_as_the_user_info_reply_the_region_answers() {
        let server = CircuitServer::bind().await.unwrap();
        let agent = Uuid::from_u128(0x06);
        let calls: Arc<Mutex<Vec<String>>> = Arc::default();
        let recorded = Arc::clone(&calls);
        // Which request this is, so the two (400)s differ and the order they
        // leave in is the order the two packets arrived in.
        let turn = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&turn);
        server.set_login_scene(Arc::new(move |_agent, call| {
            recorded
                .lock()
                .expect("the calls")
                .push(render_profile_call(&call));
            let nth = counted.fetch_add(1, Ordering::AcqRel);
            let result: crate::circuit::SceneResult = match &call {
                // The profile service's answer, which a test scene stands in for:
                // 1530-1532 hands `SendUserInfoReply` the deserialized model's
                // three fields and no id, so the (400)'s `AgentID` is 4457's
                // `m_agentId` and not anything this sent.
                SceneCall::UserInfoRequest => Ok(SceneReply::UserInfo {
                    im_via_email: nth == 0,
                    visible: nth == 1,
                    email: format!("profile{nth}@example.test"),
                }),
                _ => Ok(SceneReply::Missing),
            };
            result.into()
        }));
        let addr = server.local_addr().unwrap();
        let expect = expect(agent);
        let serving = server.clone();
        let task =
            tokio::spawn(async move { serving.serve_one(expect, Duration::from_secs(20)).await });
        let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        send(
            &sock,
            addr,
            1,
            &use_circuit(agent, expect.session_id, expect.circuit_code),
            true,
        )
        .await;
        let mut buf = [0u8; 4096];
        let mut seen = false;
        let mut sequences: Vec<u32> = Vec::new();
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(2) && !seen {
            seen = recv(&sock, &mut buf, Duration::from_millis(100))
                .await
                .is_some_and(|packet| packet.id == RegionHandshake::ID);
        }
        assert!(seen, "the handshake never arrived");

        let mut request = UserInfoRequest::default();
        request.agent_data.agent_id = agent;
        request.agent_data.session_id = expect.session_id;
        send(&sock, addr, 2, &request, true).await;
        let first =
            collect::<UserInfoReply>(&sock, &mut buf, Duration::from_secs(1), &mut sequences).await;
        assert_eq!(
            first.len(),
            1,
            "the first (399) earned one (400): {first:?}"
        );
        assert_eq!(
            first[0].agent_data.agent_id, agent,
            "4457 writes `m_agentId`, the circuit's own agent and not a field of \
             the packet: the (399) carries no target to answer about"
        );
        assert!(
            first[0].user_data.im_via_e_mail,
            "the first answer's `IMViaEMail`, off 1530's model"
        );
        assert_eq!(
            first[0].user_data.directory_visibility,
            b"hidden\0".to_vec(),
            "4461's `visible ? \"default\" : \"hidden\"` put through the \
             one-argument `Utils.StringToBytes`, which appends the terminator: the \
             six-byte text and a seventh byte, under a `Variable 1` count of seven"
        );

        send(&sock, addr, 3, &request, true).await;
        let second =
            collect::<UserInfoReply>(&sock, &mut buf, Duration::from_secs(1), &mut sequences).await;
        assert_eq!(
            second.len(),
            1,
            "the second (399) earned one (400) of its own, so no job held a slot \
             the first left: {second:?}"
        );
        assert!(
            !second[0].user_data.im_via_e_mail,
            "the second answer's `IMViaEMail` differs, so the two replies are the \
             two requests' and not one packet twice"
        );
        assert_eq!(
            second[0].user_data.directory_visibility,
            b"default\0".to_vec(),
            "4461's other literal, eight bytes under the same `Variable 1` count \
             field, so the two legs differ in `visible` and not only in the bool"
        );
        assert_eq!(
            (
                &first[0].user_data.e_mail[..],
                &second[0].user_data.e_mail[..]
            ),
            (
                &b"profile0@example.test\0"[..],
                &b"profile1@example.test\0"[..]
            ),
            "1532's third field, through 4463's `Utils.StringToBytes(email)`, whose \
             array is the text and its terminator: the answer each request was \
             handed and not one request's twice"
        );

        let logged = calls.lock().expect("the calls").clone();
        assert_eq!(
            logged,
            vec!["UserInfoRequest".to_owned(), "UserInfoRequest".to_owned()],
            "the two packets reached the scene as the one call each decodes to, \
             in order, and no other call between them"
        );

        let mut logout = LogoutRequest::default();
        logout.agent_data.agent_id = agent;
        logout.agent_data.session_id = expect.session_id;
        send(&sock, addr, 4, &logout, true).await;
        task.await.unwrap().unwrap();
    }

    /// The recorded datagram re-encodes byte for byte through Ferroan's framer.
    /// `40` is [`ferroan_protocol::PacketFlags::RELIABLE`] and the four bytes
    /// behind it the sequence, zero in all five recordings; no acks were appended
    /// to any of them, so the extra length byte is zero too.
    fn assert_reencoded<M: Msg>(raw: &[u8], message: &M, what: &str) {
        assert_eq!(raw[0], 0x40, "{what} is not a reliable datagram");
        let mut framed = Vec::new();
        build_packet(message, 0, true, false, &[], &mut framed).unwrap();
        assert_eq!(framed, raw, "{what} re-encodes byte for byte");
    }

    /// The five recordings under [fixtures/oracle/packet](../../../fixtures/oracle/packet),
    /// decoded through Ferroan's own typed structs and tied to the handler that
    /// answers them.
    ///
    /// `crates/ferroan-protocol/tests/oracle_fixtures.rs` already re-encodes
    /// every packet fixture byte for byte, which witnesses the framing and the
    /// field widths but not the positions Q860's handlers read. This reads those
    /// positions off the committed bytes instead of off Ferroan's own encoder, so
    /// a field the pin's writer puts somewhere else reddens here rather than on a
    /// grid, and the (261) leg is the same two fields
    /// [`State::request_profile_message`] reads off the decoded packet:
    /// `MethodData.Method` and each `ParamList.Parameter`.
    ///
    /// Every text field holds `11 22 33` under a length of three and **no NUL**,
    /// because the template pass recorded the layout the pin's reader takes and
    /// not a sender's output — all four senders write through `Utils.StringToBytes`,
    /// which appends one. The sender's own bytes are
    /// [`the_one_argument_cut_matches_the_recorded_overload_row_by_row`] below,
    /// and the (261) is driven end to end by
    /// [`a_generic_message_leaves_as_the_reply_its_method_asks_for`].
    #[test]
    fn the_five_recordings_carry_the_fields_the_four_handlers_read() {
        let deterministic = Uuid::from_bytes([
            0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd,
            0xee, 0xff,
        ]);
        let text = vec![0x11, 0x22, 0x33];

        // The (42), `SendAvatarClassifiedReply` (LLClientView.cs 4411-4435): the
        // viewer's own id at 10 (4418), the avatar asked about at 26 (4419), one
        // block count byte at 42 and inside it the row's id and its `Variable 1`
        // name at 59 (4430).
        let raw: &[u8] =
            include_bytes!("../../../fixtures/oracle/packet/AvatarClassifiedReply.bin");
        assert_eq!(raw.len(), 63);
        let parsed = parse_packet(raw).expect("the (42) recording parses");
        assert_eq!(parsed.id, MsgId::Low(42));
        let reply: AvatarClassifiedReply = parsed
            .decode()
            .expect("the (42) recording decodes as an AvatarClassifiedReply");
        assert_eq!(reply.agent_data.agent_id, deterministic);
        assert_eq!(reply.agent_data.target_id, deterministic);
        assert_eq!(reply.data.len(), 1, "the block count byte at 42");
        assert_eq!(reply.data[0].classified_id, deterministic);
        assert_eq!(&raw[59..60], &[0x03], "the name's one-byte length");
        assert_eq!(reply.data[0].name, text);
        assert_reencoded(raw, &reply, "the (42)");

        // The (176), `SendAvatarNotesReply` (4360-4372): the viewer's id at 10
        // (4364), the asked-about avatar at 26 (4367) and the notes behind a
        // `Variable 2` length at 42 — `03 00`, little-endian — which is the width
        // `Utils.StringToBytes(text, 1022)` (4368) writes into.
        let raw: &[u8] = include_bytes!("../../../fixtures/oracle/packet/AvatarNotesReply.bin");
        assert_eq!(raw.len(), 47);
        let parsed = parse_packet(raw).expect("the (176) recording parses");
        assert_eq!(parsed.id, MsgId::Low(176));
        let reply: AvatarNotesReply = parsed
            .decode()
            .expect("the (176) recording decodes as an AvatarNotesReply");
        assert_eq!(reply.agent_data.agent_id, deterministic);
        assert_eq!(reply.data.target_id, deterministic);
        assert_eq!(
            &raw[42..44],
            &[0x03, 0x00],
            "the notes' little-endian length"
        );
        assert_eq!(reply.data.notes, text);
        assert_reencoded(raw, &reply, "the (176)");

        // The (178), `SendAvatarPicksReply` (4374-4409): the same shape as the
        // (42) with the row's id at 43 and its name behind a `Variable 1` length
        // at 59, the width `pick_name_width` derives (4390-4392).
        let raw: &[u8] = include_bytes!("../../../fixtures/oracle/packet/AvatarPicksReply.bin");
        assert_eq!(raw.len(), 63);
        let parsed = parse_packet(raw).expect("the (178) recording parses");
        assert_eq!(parsed.id, MsgId::Low(178));
        let reply: AvatarPicksReply = parsed
            .decode()
            .expect("the (178) recording decodes as an AvatarPicksReply");
        assert_eq!(reply.agent_data.agent_id, deterministic);
        assert_eq!(reply.agent_data.target_id, deterministic);
        assert_eq!(reply.data.len(), 1, "the block count byte at 42");
        assert_eq!(reply.data[0].pick_id, deterministic);
        assert_eq!(reply.data[0].pick_name, text);
        assert_reencoded(raw, &reply, "the (178)");

        // The (184), `SendPickInfoReply` (4520-4544): the viewer's id at 10
        // (4524) and the thirteen arguments in the order the pin passes them
        // (4526-4541). `top_pick` is the one byte at 58, `Desc` the one `Variable
        // 2` of the packet at 79, `SimName` the last of the five text fields at
        // 108, `PosGlobal` three little-endian `f64`s at 112, `SortOrder` four
        // little-endian bytes at 136 and `Enabled` the last byte at 140.
        let raw: &[u8] = include_bytes!("../../../fixtures/oracle/packet/PickInfoReply.bin");
        assert_eq!(raw.len(), 141);
        let parsed = parse_packet(raw).expect("the (184) recording parses");
        assert_eq!(parsed.id, MsgId::Low(184));
        let reply: PickInfoReply = parsed
            .decode()
            .expect("the (184) recording decodes as a PickInfoReply");
        let data = &reply.data;
        assert_eq!(reply.agent_data.agent_id, deterministic);
        assert_eq!(data.pick_id, deterministic, "4528");
        assert_eq!(data.creator_id, deterministic, "4529");
        assert!(data.top_pick, "4530, the byte at 58 is one");
        assert_eq!(data.parcel_id, deterministic, "4531");
        assert_eq!(&raw[75..76], &[0x03], "the name's one-byte length, 4532");
        assert_eq!(data.name, text, "4532");
        assert_eq!(
            &raw[79..81],
            &[0x03, 0x00],
            "the description's length, 4533"
        );
        assert_eq!(data.desc, text, "4533");
        assert_eq!(data.snapshot_id, deterministic, "4534");
        assert_eq!(data.user, text, "4535, the parcel's name");
        assert_eq!(data.original_name, text, "4536");
        assert_eq!(&raw[108..109], &[0x03], "the sim name's length, 4537");
        assert_eq!(data.sim_name, text, "4537");
        assert_eq!(data.pos_global.to_array(), [1.0, 2.0, 3.0], "4538");
        assert_eq!(
            data.sort_order, 0x0102_0304,
            "4539, the bytes at 136 read little-endian"
        );
        assert!(data.enabled, "4540, the byte at 140 is one");
        assert_reencoded(raw, &reply, "the (184)");

        // The (261), the packet the four requests arrive in: three ids at 10,
        // 26 and 42, the method behind a `Variable 1` length at 58, the invoice at
        // 62, one block count byte at 78 and the one parameter behind a `Variable
        // 1` length at 79.
        let raw: &[u8] = include_bytes!("../../../fixtures/oracle/packet/GenericMessage.bin");
        assert_eq!(raw.len(), 83);
        let parsed = parse_packet(raw).expect("the (261) recording parses");
        assert_eq!(parsed.id, MsgId::Low(261));
        let message: GenericMessage = parsed
            .decode()
            .expect("the (261) recording decodes as a GenericMessage");
        assert_eq!(message.agent_data.agent_id, deterministic);
        assert_eq!(message.agent_data.session_id, deterministic);
        assert_eq!(message.agent_data.transaction_id, deterministic);
        assert_eq!(&raw[58..59], &[0x03], "the method's one-byte length");
        assert_eq!(message.method_data.method, text);
        assert_eq!(message.method_data.invoice, deterministic);
        assert_eq!(message.param_list.len(), 1, "the block count byte at 78");
        assert_eq!(&raw[79..80], &[0x03], "the parameter's one-byte length");
        assert_eq!(message.param_list[0].parameter, text);
        assert_reencoded(raw, &message, "the (261)");
    }

    /// Q861's four **inbound** recordings — the packets a viewer writes a profile
    /// with — read at the offsets the four decode arms in `circuit.rs` take.
    ///
    /// [`the_five_recordings_carry_the_fields_the_four_handlers_read`] covers the
    /// five packets the region *sends*, and
    /// `crates/ferroan-protocol/tests/oracle_fixtures.rs` re-encodes all 478
    /// fixtures byte for byte, which witnesses framing and widths but not where a
    /// field sits. These four are the other direction: every one of them is a
    /// packet whose `AgentData` the circuit reads only to check the session, and
    /// whose payload block is what reaches the module.
    ///
    /// In the (177), the (46) and the (186) the three ids at 10, 26 and 42 are
    /// the same deterministic UUID, so a reader that took the target from
    /// `AgentData.AgentID` instead of `Data` — the mistake
    /// `LLClientView.HandleAvatarNotesUpdate` (12411) is careful to avoid — would
    /// decode these to the same bytes and stay green here; what reddens is the
    /// offset. The (401) is not like those three and needs no such reasoning: it
    /// carries no payload UUID at all, its `UserData` opening with the one-byte
    /// `IMViaEmail` bool at 42 and the visibility's `Variable 1` length at 43, so
    /// a reader that took the wrong offset reddens on the bool and the length
    /// byte directly. 42 is where the payload block starts in all four, and 58
    /// and 43 are where the two text fields' lengths are.
    #[test]
    fn the_four_write_recordings_carry_the_fields_the_four_decode_arms_read() {
        let deterministic = Uuid::from_bytes([
            0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd,
            0xee, 0xff,
        ]);
        let text = vec![0x11, 0x22, 0x33];

        // The (177): `AgentData.AgentID` at 10, `AgentData.SessionID` at 26, then
        // `Data.TargetID` at 42 and the notes behind a `Variable 2` length at 58
        // — `03 00`, little-endian, the width `Utils.StringToBytes(text, 1022)`
        // writes into. `Data` is the block the module reads; `AgentData` is not.
        let raw: &[u8] = include_bytes!("../../../fixtures/oracle/packet/AvatarNotesUpdate.bin");
        assert_eq!(raw.len(), 63);
        let parsed = parse_packet(raw).expect("the (177) recording parses");
        assert_eq!(parsed.id, MsgId::Low(177));
        let message: AvatarNotesUpdate = parsed
            .decode()
            .expect("the (177) recording decodes as an AvatarNotesUpdate");
        assert_eq!(message.agent_data.agent_id, deterministic);
        assert_eq!(message.agent_data.session_id, deterministic);
        assert_eq!(message.data.target_id, deterministic, "the offset at 42");
        assert_eq!(
            &raw[58..60],
            &[0x03, 0x00],
            "the notes' little-endian length at 58"
        );
        assert_eq!(message.data.notes, text);
        assert_reencoded(raw, &message, "the (177)");

        // The (46) and the (186): both are `AgentData` plus one UUID, so the
        // classified and the pick sit at 42 and the packet ends at 58.
        let raw: &[u8] = include_bytes!("../../../fixtures/oracle/packet/ClassifiedDelete.bin");
        assert_eq!(raw.len(), 58);
        let parsed = parse_packet(raw).expect("the (46) recording parses");
        assert_eq!(parsed.id, MsgId::Low(46));
        let message: ClassifiedDelete = parsed
            .decode()
            .expect("the (46) recording decodes as a ClassifiedDelete");
        assert_eq!(message.agent_data.agent_id, deterministic);
        assert_eq!(message.agent_data.session_id, deterministic);
        assert_eq!(
            message.data.classified_id, deterministic,
            "the offset at 42"
        );
        assert_reencoded(raw, &message, "the (46)");

        let raw: &[u8] = include_bytes!("../../../fixtures/oracle/packet/PickDelete.bin");
        assert_eq!(raw.len(), 58);
        let parsed = parse_packet(raw).expect("the (186) recording parses");
        assert_eq!(parsed.id, MsgId::Low(186));
        let message: PickDelete = parsed
            .decode()
            .expect("the (186) recording decodes as a PickDelete");
        assert_eq!(message.agent_data.agent_id, deterministic);
        assert_eq!(message.agent_data.session_id, deterministic);
        assert_eq!(message.data.pick_id, deterministic, "the offset at 42");
        assert_reencoded(raw, &message, "the (186)");

        // The (401), the one of the four whose payload block holds a bool beside
        // its text: `IMViaEmail` is the single byte at 42 and `DirectoryVisibility`
        // follows behind a `Variable 1` length at 43. The bool is the byte the
        // circuit's arm passes straight through to
        // `UserProfileModule.UpdateUserPreferences` (1490), and the text is the one
        // `LLClientView.cs` 9564 compares with the literal `"hidden"` — so both
        // offsets are load-bearing and a wrong one here is a wrong preference on a
        // grid.
        let raw: &[u8] = include_bytes!("../../../fixtures/oracle/packet/UpdateUserInfo.bin");
        assert_eq!(raw.len(), 47);
        let parsed = parse_packet(raw).expect("the (401) recording parses");
        assert_eq!(parsed.id, MsgId::Low(401));
        let message: UpdateUserInfo = parsed
            .decode()
            .expect("the (401) recording decodes as an UpdateUserInfo");
        assert_eq!(message.agent_data.agent_id, deterministic);
        assert_eq!(message.agent_data.session_id, deterministic);
        assert!(message.user_data.im_via_e_mail, "the byte at 42 is one");
        assert_eq!(&raw[43..44], &[0x03], "the visibility's length at 43");
        assert_eq!(message.user_data.directory_visibility, text);
        assert_reencoded(raw, &message, "the (401)");
    }

    /// One row of
    /// [fixtures/region-write/cases/stringtobytes.txt](../../../fixtures/region-write/cases/stringtobytes.txt),
    /// written by `tools/region-write-oracle` from the OpenMetaverse assembly the
    /// pin references: the **one-argument** `Utils.StringToBytes`, uncapped, over
    /// the empty field, the trailing and embedded NULs, a UTF-8 pair and the three
    /// widths around the 255 the template gives a `Variable 1` field.
    ///
    /// The row carries no input field to guard on the way
    /// `fixtures/alert-bytes/str2bytes.txt` does, so the guard is that the row's
    /// own `len=` is the length of the bytes behind it and that those bytes begin
    /// with the input the caller feeds, stopped at its first NUL — what the
    /// assembly copies. Two rows of three x's runs differ only in their length, so
    /// the length check is what tells `wide` from `two-fifty-four` from
    /// `two-fifty-five`.
    fn stringtobytes_case(name: &str, input: &str) -> Vec<u8> {
        let recording = include_str!("../../../fixtures/region-write/cases/stringtobytes.txt");
        assert!(
            recording.contains("# pin 7dbaf74dd6d4c520d31875b7e37a31fade29323a\n"),
            "the recording is not the pin's"
        );
        let row = recording
            .lines()
            .filter_map(|line| line.strip_prefix("stringtobytes "))
            .find(|row| row.starts_with(&format!("{name} -> ")))
            .unwrap_or_else(|| panic!("the recording carries no stringtobytes {name} row"))
            .to_owned();
        let (_, fields) = row.split_once(" -> ").expect("a row without the separator");
        let (length, body) = fields
            .split_once(' ')
            .expect("a row without a length field");
        assert!(
            length.starts_with("len="),
            "{name}'s row has no length field: {fields}"
        );
        let recorded: u64 = length[4..]
            .parse()
            .unwrap_or_else(|error| panic!("{name}'s row length: {error}"));
        let out = if let Some(hex) = body.strip_prefix("hex=") {
            (0..hex.len())
                .step_by(2)
                .map(|i| {
                    u8::from_str_radix(&hex[i..i + 2], 16)
                        .unwrap_or_else(|error| panic!("{name}'s row hex: {error}"))
                })
                .collect::<Vec<u8>>()
        } else if let Some(text) = body.strip_prefix("text=") {
            // The empty row: the oracle writes the field's text rather than its
            // hex, and an empty field has no text and no bytes.
            assert!(
                text.is_empty(),
                "{name}'s row holds text, not an empty field: {text}"
            );
            Vec::new()
        } else {
            panic!("{name}'s row has neither hex nor text: {body}");
        };
        assert_eq!(
            out.len() as u64,
            recorded,
            "the {name} row's length is not the bytes behind it"
        );
        let stopped = input.split('\0').next().unwrap_or_default();
        assert!(
            out.starts_with(stopped.as_bytes()),
            "the {name} row does not begin with the test's input"
        );
        out
    }

    /// [`profile_text`] against that recording, row by row: the four rows the pin
    /// writes whole and the three where it does not.
    ///
    /// The one-argument overload has no cap of its own — `wide` is 301 bytes, 300
    /// x's and the terminator — and it copies the whole text without stopping at
    /// an embedded NUL, leaving the allocation's zero initialiser behind it. Ferroan
    /// cuts the field to the width the template gives it and stops at the NUL,
    /// because a `Variable 1` field cannot hold 301 bytes and because a packet is
    /// built here rather than in a fixed allocation; `client.profile-text-bytes`
    /// ([docs/limits/client.profile-text-bytes.md](../../../../docs/limits/client.profile-text-bytes.md))
    /// carries a readout for both, and
    /// [`a_one_argument_field_is_cut_to_the_template_and_reported`] holds the same
    /// two rules off the recording. What the recording adds is the agreement where
    /// there is none to argue about: an empty field, a short ASCII name, a UTF-8
    /// pair, 254 x's and — exactly, though it reports — `ab` plus a trailing NUL.
    #[test]
    fn the_one_argument_cut_matches_the_recorded_overload_row_by_row() {
        let _serial = lock_bounds();

        // The pin writes these whole and Ferroan's cut agrees byte for byte, so
        // nothing reports.
        for (row, input) in [
            ("empty", ""),
            ("ascii", "Estate Name"),
            ("utf8", "éü"),
            ("two-fifty-four", &"x".repeat(254)),
        ] {
            let recorded = stringtobytes_case(row, input);
            let before = limit_hits(ferroan_diag::CLIENT_PROFILE_TEXT_BYTES, "truncate");
            assert_eq!(
                profile_text(input),
                recorded,
                "{row}: the cut is not the pinned overload's"
            );
            assert_eq!(
                limit_hits(ferroan_diag::CLIENT_PROFILE_TEXT_BYTES, "truncate"),
                before,
                "{row} is a field the pin writes whole, so it reports nothing"
            );
        }

        // A trailing NUL is the one row where the stop and the recording agree on
        // every byte and the bound still reports: the pin's copy ends at the NUL
        // because nothing follows it, Ferroan's does because it stopped there.
        let before = limit_hits(ferroan_diag::CLIENT_PROFILE_TEXT_BYTES, "truncate");
        assert_eq!(
            profile_text("ab\0"),
            stringtobytes_case("trailing-nul", "ab\0")
        );
        assert_eq!(
            limit_hits(ferroan_diag::CLIENT_PROFILE_TEXT_BYTES, "truncate"),
            before + 1,
            "the NUL stop reports once"
        );

        // An embedded NUL is where the two differ in length: the pin answers six
        // bytes and keeps `cd`'s place as the allocation's zeros, Ferroan answers
        // the three its text holds. Both report, and the divergence is recorded in
        // `profile_text`'s own doc and in `docs/found/Q860.md`.
        let before = limit_hits(ferroan_diag::CLIENT_PROFILE_TEXT_BYTES, "truncate");
        assert_eq!(profile_text("ab\0cd"), b"ab\0");
        assert_eq!(stringtobytes_case("embedded-nul", "ab\0cd").len(), 6);
        assert_eq!(
            limit_hits(ferroan_diag::CLIENT_PROFILE_TEXT_BYTES, "truncate"),
            before + 1
        );

        // The two rows past the template's width. 255 x's is one byte over what a
        // `Variable 1` field and its terminator can hold, so the pin's 256 does not
        // fit the packet and Ferroan keeps 254 and the terminator; 300 is the same
        // cut. Each reports once.
        for (row, count) in [("two-fifty-five", 255_usize), ("wide", 300)] {
            let input = "x".repeat(count);
            let before = limit_hits(ferroan_diag::CLIENT_PROFILE_TEXT_BYTES, "truncate");
            let cut = profile_text(&input);
            assert_eq!(cut.len(), PROFILE_TEXT_MAX, "{row}");
            assert_eq!(cut.last(), Some(&0), "{row}");
            assert!(
                stringtobytes_case(row, &input).len() > cut.len(),
                "{row}: the pinned overload is the longer of the two"
            );
            assert_eq!(
                limit_hits(ferroan_diag::CLIENT_PROFILE_TEXT_BYTES, "truncate"),
                before + 1,
                "{row} reports once"
            );
        }
    }
}
