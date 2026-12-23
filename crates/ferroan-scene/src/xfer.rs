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
// Ported to Rust for Ferroan from:
//   Source/OpenSim.Region.CoreModules/Agent/Xfer/XferModule.cs
//       XferModule 39, Initialise 68-72, OnTimeTick 111-144, AddNewFile
//       155-176, expireFiles 179-197, NewClient 199-204,
//       RemoveOrDecrementFile 213-224, transfersTimeTick 226-250, RequestXfer
//       258-288 (the burst 269-273), AckPacket 290-300, AbortXfer 302-312,
//       and XferDownLoad 316-487: PacketPayload 337, done 352-359, StartSend
//       365-393, SendBurst 395-404, SendPacket 406-427, AckPacket 434-455,
//       checkTime 457-486
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//       SendXferPacket 2991-3038, the framing of one datagram
//       HandleRequestXfer 10348-10352 and HandleConfirmXferPacket
//       10360-10364, HandleAbortXfer 10366-10370, the dispatch rows 8521 and
//       8590-8592
//   Source/OpenSim.Framework/ThrottleOutPacketType.cs 30-48 (Task = 4)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! `XferModule` — the download half of the Xfer file transfer (P5.18j, Q735).
//!
//! A producer registers a file with [`XferModule::add_new_file`] (`AddNewFile`
//! 155) and tells the viewer its name. The viewer then sends `RequestXfer`
//! (Low 156), [`XferModule::request_xfer`] answers it by sending numbered
//! `SendXferPacket` datagrams (High 18), and the viewer acks each one with
//! `ConfirmXferPacket` (High 19), which [`XferModule::ack_packet`] applies.
//! `AbortXfer` (Low 157) ends a transfer ([`XferModule::abort_xfer`]). The
//! region tick drives the resend and the expiry
//! ([`XferModule::on_time_tick`]).
//!
//! # What the pin does, and where this port departs from it
//!
//! Each packet carries [`PACKET_PAYLOAD`] data bytes (337, LL's
//! `LL_XFER_CHUNK_SIZE`). Packet `N` carries the file's bytes from
//! `N * PacketPayload`; packet 0 also starts with the file's total length as a
//! four-byte signed integer, and the last packet's number carries
//! `0x80000000` (413-422). A file whose length is an exact multiple of the
//! payload has no empty trailing packet (379-383). An empty file is still one
//! packet, whose payload is the four zero length bytes alone (369-374 with
//! `LLClientView.SendXferPacket` 3011-3027).
//!
//! The burst is the task throttle times the ping, shifted, and capped at 32
//! (269-273). With the pin's default task rate of 18500 bytes per second and
//! the 20 ms initial ping that is `(18500 >> 10) * 20 >> 10 = 0`, so a
//! default-circuit transfer is strict stop-and-wait: one packet per round trip.
//! The cap of 32 is reachable only at a high ping or a raised task rate.
//!
//! A resend fires when the wait past the last ack exceeds five ping times
//! clamped to 1-10 seconds, and a transfer is dropped after more than four
//! resends (`checkTime` 457-486). A file with no references is removed once it
//! is older than 120 seconds, and the scan runs at most every 120 seconds
//! (184-195).
//!
//! Four departures, each recorded in [docs/found/Q735.md](../../../docs/found/Q735.md):
//!
//! * `OnTimeTick` (111-144) hands its work to `WorkManager.RunInThreadPool`,
//!   which is the .NET thread pool. Ferroan runs the same work on the region
//!   frame thread, so no thread is created per tick and the resend order stays
//!   the frame's. The `inTimeTick` flag and the `Monitor.TryEnter` guard exist
//!   only to keep two heartbeats from running the work twice; one frame thread
//!   cannot re-enter, so both are gone and the 750 ms gate (119) and the
//!   empty-dictionary skip (121-122) are kept.
//! * `checkTime` (464) reads `remoteClient.PingTimeMS` live. The frame thread
//!   cannot read the circuit's ping, so a transfer carries the ping its
//!   `RequestXfer` arrived with and resends on that bound for its whole life.
//! * `RequestXfer` (258-288), `AckPacket` (290-300) and `AbortXfer` (302-312)
//!   never check that the xfer id belongs to the client that sent the packet:
//!   `AckPacket` and `AbortXfer` take the `remoteClient` argument and ignore
//!   it. This port keeps that, because a viewer depends on the ack path and an
//!   ownership check would change which client can end a transfer. The found
//!   entry records it: [docs/found/Q735.md](../../../docs/found/Q735.md).
//! * The pin has no bound on the size of a registered file, on how many files
//!   or transfers a region holds, or on a name. Ferroan refuses past the six
//!   bounds in [docs/LIMITS.md](../../../docs/LIMITS.md) — `xfer.files`,
//!   `xfer.file-bytes`, `xfer.files-bytes`, `xfer.transfers`,
//!   `xfer.transfers-bytes` and `xfer.name-bytes` — and reports each refusal
//!   through `ferroan-diag`.
//!
//! # What this module does not do
//!
//! It sends nothing. Every method returns the chunks the pin would have put on
//! the wire and the caller frames them, as the region's other module decisions
//! do. The upload half — `SendXferPacket` inbound, `HandleSendXferPacket`
//! 10354-10358 and `OnXferReceive` — is P5.18q (Q736), and the terrain caller
//! is P5.18e (Q737).

use std::{
    collections::{BTreeMap, HashSet},
    sync::Arc,
};

use ferroan_diag::{
    Kind, XFER_FILE_BYTES, XFER_FILES, XFER_FILES_BYTES, XFER_NAME_BYTES, XFER_TRANSFERS,
    XFER_TRANSFERS_BYTES,
};
use uuid::Uuid;

use ferroan_protocol::msgs;

/// `XferDownLoad.PacketPayload` (337): the data bytes in each
/// `SendXferPacket`, as LL's sender uses (`llxfer.cpp`, `LL_XFER_CHUNK_SIZE`).
pub const PACKET_PAYLOAD: i64 = 1000;

/// `XferDownLoad.SendPacket` (416): the bit the last packet's number carries.
pub const LAST_PACKET_BIT: u32 = 0x8000_0000;

/// Ferroan bound, `xfer.file-bytes`: the bytes one registered file may hold.
///
/// The largest file a caller registers is a terrain save, and the pin caps a
/// terrain upload at `MaxTerrainFileSize()` (`EstateManagementModule.cs`
/// 1799-1803), `max(13 * points, 16 MiB) + 64 KiB`. The `.raw` stream a 256 m
/// region saves is a 65536-cell heightmap plus a header, well under 1 MiB.
pub const MAX_FILE_BYTES: usize = 16 * 1024 * 1024;

/// Ferroan bound, `xfer.files-bytes`: the bytes every registered file may hold
/// together. The pin's `NewFiles` grows with whatever producers register.
pub const MAX_FILES_BYTES: usize = 64 * 1024 * 1024;

/// Ferroan bound, `xfer.files`: the registered files a region may hold.
pub const MAX_FILES: usize = 256;

/// Ferroan bound, `xfer.transfers`: the concurrent transfers a region may hold.
///
/// `RequestXfer` (258) starts one per unknown-to-`Transfers` id, and
/// `RemoveOrDecrementFile` (281) makes a file single-use, so the count is
/// bounded by what producers registered. The bound is the backstop for a
/// producer that registers more than this.
pub const MAX_TRANSFERS: usize = 256;

/// Ferroan bound, `xfer.transfers-bytes`: the bytes the live transfers hold
/// together.
///
/// [`MAX_TRANSFERS`] counts the transfers and not their buffers. A request
/// spends its registered file at refs 1 (`RemoveOrDecrementFile` 213-224,
/// called at 281), so the buffer leaves the total `xfer.files-bytes`
/// measures while the transfer still owns it, and the registered bound
/// charges nothing for it. Without this one the transfers alone hold
/// [`MAX_TRANSFERS`] times [`MAX_FILE_BYTES`] — 4 GiB at the two caps — with
/// every registered bound reporting nothing. The figure is
/// [`MAX_FILES_BYTES`]'s: the pin's own callers move a terrain save, a mute
/// list and a task inventory, so 64 MiB is sixty-four concurrent terrain
/// downloads and not a working cap.
pub const MAX_TRANSFERS_BYTES: usize = 64 * 1024 * 1024;

/// Ferroan bound, `xfer.name-bytes`: the bytes a file name may carry.
///
/// The wire's own `Filename` field is `Variable 1`, so a requested name is
/// already at most 255 bytes; the bound is on the names a producer registers,
/// which the pin does not check. Every name the pin's callers build is shorter:
/// a terrain save is a random UUID, 36 bytes
/// (`EstateManagementModule.cs` 1886), a mute list is `mutes` plus an agent
/// id, 41 bytes (`MuteListModule.cs` 193), and a task inventory is
/// `inventory_` plus a UUID plus `.tmp`, 50 bytes
/// (`SceneObjectPartInventory.cs` 1671).
pub const MAX_NAME_BYTES: usize = 255;

/// `OnTimeTick` (119): a tick runs only when this many milliseconds passed.
const TICK_GATE_MS: i64 = 750;

/// `expireFiles` (184): the expiry scan runs at most this often, in ms.
const EXPIRE_GATE_MS: i64 = 120_000;

/// `expireFiles` (190): an unreferenced file this old, in ms, is removed.
const EXPIRE_AFTER_MS: i64 = 120_000;

/// `SendBurst` (403): the slack added to the resend deadline, in ms.
const BURST_SLACK_MS: i64 = 1_000;

/// `Initialise` (70): the first tick waits this long after the region opens.
const INITIAL_TICK_OFFSET_MS: i64 = 30_000;

/// `Initialise` (71): the first expiry sweep waits this long past the first
/// tick gate, which is 210 s after the region opens and 330 s to its first
/// sweep.
const INITIAL_EXPIRE_OFFSET_MS: i64 = 180_000;

/// `checkTime` (472): `++retries > 4` drops the transfer, so four resends go
/// out and the fifth expired wait ends it.
const MAX_RETRIES: i64 = 4;

/// `LLUDPClient.PingTimeMS` (170-183) clamps the round trip it reports.
const PING_MIN_MS: i64 = 10;
const PING_MAX_MS: i64 = 2_000;

/// `checkTime` (465-468) clamps the resend timeout to this range, in ms.
const TIMEOUT_MIN_MS: i64 = 1_000;
const TIMEOUT_MAX_MS: i64 = 10_000;

/// `RequestXfer` (272-273): the burst cap, in packets past the first.
const BURST_CAP: i64 = 32;

/// `ThrottleOutPacketType.Task` (`ThrottleOutPacketType.cs` 42), the bucket
/// `GetAgentThrottleSilent` reads (269) and the one `SendXferPacket` writes on
/// (`LLClientView.cs` 3037, with `isTaskInventory` true from 424).
pub const THROTTLE_TASK: usize = 4;

/// One registered file: `XferModule.FileData` (59-64).
#[derive(Debug)]
struct FileData {
    data: Arc<[u8]>,
    /// `refsCount` (62). `AddNewFile` (162, 169) sets it to 1 or increments
    /// it; `RemoveOrDecrementFile` (219-222) removes the file at 1 and
    /// decrements above it.
    refs: u32,
    /// `timeStampMS` (63), the millisecond reading of the last `AddNewFile`.
    time_ms: i64,
}

/// One `SendXferPacket` the pin would put on the wire: `XferDownLoad`'s
/// `remoteClient.SendXferPacket(XferID, pktid, Data, pkt * PacketPayload,
/// pktsize, true)` call (424), with the arguments that call takes.
///
/// `data` is the whole file and `[offset..offset + len]` is the slice this
/// packet carries, so a burst of 33 packets holds 33 references to one buffer
/// and not 33 copies of it. `total_len` is the file's length, which packet 0
/// writes ahead of its chunk (`LLClientView.cs` 3024-3027).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XferChunk {
    /// The viewer the transfer belongs to. `XferDownLoad.remoteClient` (318).
    pub agent: Uuid,
    /// `XferID` (321), already carrying `LAST_PACKET_BIT` on the last packet.
    pub xfer_id: u64,
    /// `pktid` (412): the packet number, or that number or'd with
    /// `LAST_PACKET_BIT` when it is the last one (413-422).
    pub packet: u32,
    /// `pkt * PacketPayload` (424). Zero on the first packet, which is the one
    /// that carries the total length.
    pub offset: usize,
    /// `pktsize` (411-421): `PACKET_PAYLOAD`, or `last_bytes` on the last
    /// packet, or 0 for an empty file.
    pub len: usize,
    /// The file's whole buffer.
    pub data: Arc<[u8]>,
    /// `Data.Length` (`LLClientView.cs` 3026), the total the first packet
    /// writes.
    pub total_len: i32,
}

impl XferChunk {
    /// The bytes this chunk's `SendXferPacket` carries in `DataPacket.Data`.
    ///
    /// `LLClientView.SendXferPacket` (3011-3031): a first packet
    /// (`XferDataOffset == 0`) writes the file's total length as a four-byte
    /// little-endian signed integer ahead of the chunk, and the two-byte
    /// variable length counts those four bytes; every other packet carries the
    /// chunk alone. The pin clamps that length to `LLUDPServer.MAXPAYLOAD`
    /// (1200, `LLUDPServer.cs` 239) at 3014-3015 and would then write a
    /// datagram whose declared length and copied bytes disagree.
    /// `SendPacket` (411-421) never declares more than `PACKET_PAYLOAD` plus
    /// those four bytes, so the largest a chunk can be is 1004 and the clamp
    /// cannot fire; this port does not reproduce it, because a truncated chunk
    /// is a corrupt file and the pin cannot produce one. The circuit's own
    /// `UDP_DATAGRAM` refusal is the backstop for a payload past 4096 bytes.
    pub fn payload(&self) -> Vec<u8> {
        let end = self.offset.saturating_add(self.len).min(self.data.len());
        let slice = &self.data[self.offset.min(self.data.len())..end];
        if self.offset == 0 {
            let mut out = Vec::with_capacity(4 + slice.len());
            out.extend_from_slice(&self.total_len.to_le_bytes());
            out.extend_from_slice(slice);
            out
        } else {
            slice.to_vec()
        }
    }
}

/// The body of one `SendXferPacket` datagram.
///
/// The seven header bytes are the circuit's: flag 0, sequence 0, extra 0, and
/// the message id 18 (`SendXferPacketHeader`, `LLClientView.cs` 2991-2996).
/// The flag byte carries no `MSG_RELIABLE` even though the comment beside it
/// names the constant, and the comment says why: "Xfer control must provide
/// reliabialty". Reliability is this module's own ack and resend, so
/// `LLUDPServer.SendUDPPacket` (912-922) sees the flag clear and tracks no
/// unacked packet for it. The circuit therefore sends the message with
/// `reliable: false`.
pub fn send_xfer_packet(chunk: &XferChunk) -> msgs::SendXferPacket {
    let mut message = msgs::SendXferPacket::default();
    message.xfer_id.id = chunk.xfer_id;
    message.xfer_id.packet = chunk.packet;
    message.data_packet.data = chunk.payload();
    message
}

/// What `RequestXfer` (258-288) did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RequestOutcome {
    /// 274-281: a transfer started and `chunks` are the packets `StartSend`
    /// sent. The file's references were removed or decremented (281).
    Started { chunks: Vec<XferChunk> },
    /// 266: `Transfers` already holds this id, so nothing happens and nothing
    /// is logged.
    AlreadyTransferring,
    /// 286: `m_log.LogWarning("[Xfer]: {0} not found", fileName)`. The name is
    /// the caller's, cut to [`MAX_NAME_BYTES`] so a long one cannot flood the
    /// log.
    NotFound { name: String },
    /// Ferroan bound `xfer.transfers`, which the pin does not have.
    RefusedTransfers,
    /// Ferroan bound `xfer.transfers-bytes`, which the pin does not have:
    /// the live transfers already hold as much as the bound allows, so this
    /// request would cross it. The file is left registered, as
    /// [`RequestOutcome::RefusedTransfers`] leaves its own.
    RefusedTransferBytes,
}

/// What `AckPacket` (290-300) did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AckOutcome {
    /// 294: no transfer holds this id, so nothing happens.
    Unknown,
    /// 452-453: the next packet went out and the transfer is not complete. The
    /// ack reset the resend deadline and the retry count (450-451).
    Sent { chunks: Vec<XferChunk> },
    /// 444-448: the last packet was acked, `done()` ran (352-359) and
    /// `AckPacket` (296-297) removed the transfer.
    Complete,
}

/// What one `OnTimeTick` (111-144) did.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TickOutcome {
    /// True when the 750 ms gate (119) let this tick run.
    pub ran: bool,
    /// True when both dictionaries were empty (121-122), so only the gate
    /// moved and no work ran.
    pub idle: bool,
    /// The packets the resends put on the wire.
    pub chunks: Vec<XferChunk>,
    /// The transfer ids `transfersTimeTick` (240-247) removed.
    pub dropped: Vec<u64>,
    /// The file names `expireFiles` (193-194) removed.
    pub expired: Vec<String>,
}

/// `XferModule` (39): the region's download machine. One instance per region,
/// as `INonSharedRegionModule` makes it (finding 9 of the port note), so the
/// two dictionaries are per region and not per process.
#[derive(Debug, Default)]
pub struct XferModule {
    /// `NewFiles` (42), keyed by the name the viewer will request.
    files: BTreeMap<String, FileData>,
    /// `Transfers` (43), keyed by the viewer's xfer id.
    transfers: BTreeMap<u64, Transfer>,
    /// `lastTimeTick` (47).
    last_time_tick: i64,
    /// `lastFilesExpire` (48).
    last_files_expire: i64,
    /// False until [`XferModule::initialise`] has run, as the pin's two
    /// fields start at 0 (47-48) and only `Initialise` (68-72) sets them.
    initialised: bool,
    /// Tests only (Q735): the milliseconds [`XferModule::on_time_tick`] adds
    /// to the reading the frame loop hands it, so a frame-driven test can put
    /// the tick past its gates without waiting out the pin's wall clock. Zero
    /// wherever the field exists, and a production build does not carry it at
    /// all.
    #[cfg(test)]
    clock_shift_ms: i64,
}

/// `XferDownLoad` (316-487): one transfer.
#[derive(Debug)]
struct Transfer {
    /// `remoteClient` (318), as the agent id this region knows the viewer by.
    agent: Uuid,
    /// `FileName` (320). Kept for the readout only; nothing reads it back.
    file_name: String,
    /// `Data` (319). `done()` (352-359) sets it to null; here the buffer goes
    /// with `is_deleted` and the transfer leaves `Transfers` at the same time.
    data: Arc<[u8]>,
    /// `XferID` (321).
    xfer_id: u64,
    /// `isDeleted` (322).
    is_deleted: bool,
    /// `lastACKTimeMS` (325): the deadline the resend compares against.
    last_ack_time_ms: i64,
    /// `LastPacket` (326): the number of the last packet, which is one less
    /// than the packet count when the file is an exact multiple of the payload.
    last_packet: i64,
    /// `lastBytes` (327): the bytes the last packet carries.
    last_bytes: i64,
    /// `lastSentPacket` (328), -1 before the first send.
    last_sent_packet: i64,
    /// `lastAckPacket` (329), -1 before the first ack.
    last_ack_packet: i64,
    /// `burstSize` (330): additional packets, so it can be zero.
    burst_size: i64,
    /// `retries` (331).
    retries: i64,
    /// The ping this transfer resends against. `checkTime` (464) reads
    /// `remoteClient.PingTimeMS` live; the frame thread cannot, so this is the
    /// reading its `RequestXfer` arrived with. See the module note.
    ping_ms: i64,
}

impl XferModule {
    /// An uninitialised module, as the pin's fields stand before `Initialise`
    /// (68-72) runs: both clocks at 0 (47-48).
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// `Initialise` (68-72): `lastTimeTick` is the current reading plus 30 s
    /// and `lastFilesExpire` is that plus 180 s, so the first tick is about
    /// 30.75 s after the region opens and the first expiry sweep about 330 s
    /// after it.
    pub fn initialise(&mut self, now_ms: i64) {
        self.last_time_tick = now_ms.saturating_add(INITIAL_TICK_OFFSET_MS);
        self.last_files_expire = self.last_time_tick.saturating_add(INITIAL_EXPIRE_OFFSET_MS);
        self.initialised = true;
    }

    /// `AddNewFile` (155-176): let the module know about a file the client is
    /// about to request. The caller is responsible for making sure the file is
    /// here before the client starts the request (147-154).
    ///
    /// An existing name has its references incremented, its data replaced and
    /// its timestamp refreshed (160-165); a new name is added with one
    /// reference (166-173). The pin returns `true` unconditionally (175). This
    /// port returns `false` and reports the refusal when a Ferroan bound stops
    /// it, so a caller that registers more than [`MAX_FILES`] files, more than
    /// [`MAX_FILE_BYTES`] in one, more than [`MAX_FILES_BYTES`] in all of them,
    /// or a name longer than [`MAX_NAME_BYTES`] learns that its file is not
    /// there.
    pub fn add_new_file(&mut self, file_name: &str, data: Vec<u8>, now_ms: i64) -> bool {
        if file_name.len() > MAX_NAME_BYTES {
            ferroan_diag::refuse(
                XFER_NAME_BYTES,
                Kind::Hard,
                MAX_NAME_BYTES as u64,
                file_name.len() as u64,
                "xfer",
            );
            return false;
        }
        if data.len() > MAX_FILE_BYTES {
            ferroan_diag::refuse(
                XFER_FILE_BYTES,
                Kind::Hard,
                MAX_FILE_BYTES as u64,
                data.len() as u64,
                "xfer",
            );
            return false;
        }
        // 160-173. An existing name has its references incremented, its data
        // replaced and its timestamp refreshed; a new name is added with one
        // reference.
        let existing = self.files.get(file_name);
        let replacing = existing.is_some();
        let refs = existing.map_or(1, |file| file.refs + 1);
        if !replacing && self.files.len() >= MAX_FILES {
            ferroan_diag::refuse(
                XFER_FILES,
                Kind::Hard,
                MAX_FILES as u64,
                (self.files.len() + 1) as u64,
                "xfer",
            );
            return false;
        }
        // A replacement overwrites `Data` at 163, so it swaps one buffer for
        // another and the held total moves by the difference rather than by the
        // whole new size.
        let held: usize = self
            .files
            .values()
            .map(|file| file.data.len())
            .sum::<usize>()
            .saturating_sub(existing.map_or(0, |file| file.data.len()));
        let total = held.saturating_add(data.len());
        if total > MAX_FILES_BYTES {
            ferroan_diag::refuse(
                XFER_FILES_BYTES,
                Kind::Hard,
                MAX_FILES_BYTES as u64,
                total as u64,
                "xfer",
            );
            return false;
        }
        self.files.insert(
            file_name.to_owned(),
            FileData {
                data: Arc::from(data),
                refs,
                time_ms: now_ms,
            },
        );
        true
    }

    /// `expireFiles` (179-197): remove the files no transfer holds once they
    /// are older than 120 seconds. The scan runs at most every 120 seconds
    /// (184) and returns the names it removed.
    pub fn expire_files(&mut self, now_ms: i64) -> Vec<String> {
        let mut expired = Vec::new();
        if !self.expired_due(now_ms) {
            return expired;
        }
        self.last_files_expire = now_ms;
        // 187-194: collect, then remove. The pin's comment at 183 is that it
        // hopes there are not many files, so it does the nasty loop.
        for (name, file) in &self.files {
            if file.refs == 0 && now_ms.saturating_sub(file.time_ms) > EXPIRE_AFTER_MS {
                expired.push(name.clone());
            }
        }
        for name in &expired {
            self.files.remove(name);
        }
        expired
    }

    /// `RemoveOrDecrementFile` (213-224): drop the file at one reference, and
    /// decrement it above one.
    fn remove_or_decrement_file(&mut self, file_name: &str) {
        if let Some(file) = self.files.get_mut(file_name) {
            if file.refs == 1 {
                self.files.remove(file_name);
            } else {
                file.refs -= 1;
            }
        }
    }

    /// `RequestXfer` (258-288): the viewer asks for a file by name.
    ///
    /// `task_throttle` is `GetAgentThrottleSilent((int)ThrottleOutPacketType.Task)`
    /// (269), the task bucket's requested drip in bytes per second, and
    /// `ping_ms` is `remoteClient.PingTimeMS` (270). Together they size the
    /// burst (269-273): the throttle shifted right by ten, times the ping,
    /// shifted right by ten again, and capped at [`BURST_CAP`].
    ///
    /// A name `NewFiles` does not hold is logged as not found (286) and sends
    /// nothing. An id `Transfers` already holds does nothing at all (266).
    pub fn request_xfer(
        &mut self,
        agent: Uuid,
        xfer_id: u64,
        file_name: &str,
        task_throttle: i64,
        ping_ms: i64,
        now_ms: i64,
    ) -> RequestOutcome {
        // 260-287. The pin holds `NewFiles` across the whole setup, including
        // `StartSend`; one frame thread cannot interleave, so the lookup and
        // the start are one step here.
        let Some(file) = self.files.get(file_name) else {
            // 286: m_log.LogWarning("[Xfer]: {0} not found", fileName)
            log::warn!("[Xfer]: {} not found", cut_name(file_name));
            return RequestOutcome::NotFound {
                name: cut_name(file_name),
            };
        };
        if self.transfers.contains_key(&xfer_id) {
            // 266: the id is already transferring.
            return RequestOutcome::AlreadyTransferring;
        }
        if self.transfers.len() >= MAX_TRANSFERS {
            ferroan_diag::refuse(
                XFER_TRANSFERS,
                Kind::Hard,
                MAX_TRANSFERS as u64,
                (self.transfers.len() + 1) as u64,
                "xfer",
            );
            return RequestOutcome::RefusedTransfers;
        }
        // The bytes the transfers hold are their own bound, because the
        // registered one stops charging this file the moment 281 spends it.
        // The check is before the transfer is built, so a refusal leaves the
        // file registered exactly as the count bound above does.
        let held = self.transfers_held_bytes();
        let would_hold = held.saturating_add(file.data.len());
        if would_hold > MAX_TRANSFERS_BYTES {
            ferroan_diag::refuse(
                XFER_TRANSFERS_BYTES,
                Kind::Hard,
                MAX_TRANSFERS_BYTES as u64,
                would_hold as u64,
                "xfer",
            );
            return RequestOutcome::RefusedTransferBytes;
        }
        // 268-273. The shift is right by ten twice: once for the kilobytes in
        // the drip, once because the ping is milliseconds and one round trip is
        // 1000 ms. The product cannot overflow: the pin clamps the task drip to
        // [1000, m_maxRate] with m_maxRate at most 1,000,000
        // (`LLUDPClient.cs` 399-405, `ThrottleRates.cs` 82-86) and
        // `PingTimeMS` to [10, 2000] (`LLUDPClient.cs` 170-183), so the largest
        // product is 976 * 2000.
        let mut burst_size = task_throttle.max(0) >> 10;
        burst_size = burst_size.saturating_mul(clamp_ping(ping_ms));
        burst_size >>= 10;
        if burst_size > BURST_CAP {
            burst_size = BURST_CAP;
        }
        // 274-278. The file's bytes are read at request time, as 268 does, so a
        // replacement registered between two requests gives the second one the
        // new buffer.
        let data = Arc::clone(&file.data);
        let mut transfer = Transfer {
            agent,
            file_name: file_name.to_owned(),
            data: Arc::clone(&data),
            xfer_id,
            is_deleted: false,
            last_ack_time_ms: 0,
            last_packet: 0,
            last_bytes: 0,
            last_sent_packet: -1,
            last_ack_packet: -1,
            burst_size,
            retries: 0,
            ping_ms: clamp_ping(ping_ms),
        };
        let chunks = transfer.start_send(now_ms);
        self.transfers.insert(xfer_id, transfer);
        // 281: the transaction for this file is on its way.
        self.remove_or_decrement_file(file_name);
        RequestOutcome::Started { chunks }
    }

    /// `AckPacket` (290-300): the viewer confirmed a packet. A transfer whose
    /// ack completes it is removed here (296-297).
    ///
    /// `packet` is `confirmXfer.XferID.Packet` (`LLClientView.cs` 10363) with
    /// its `0x80000000` bit still on when the viewer acked the last packet;
    /// `XferDownLoad.AckPacket` (441) masks it.
    pub fn ack_packet(&mut self, xfer_id: u64, packet: u32, now_ms: i64) -> AckOutcome {
        let Some(transfer) = self.transfers.get_mut(&xfer_id) else {
            // 294: no transfer holds this id.
            return AckOutcome::Unknown;
        };
        let (complete, chunks) = transfer.ack_packet(packet, now_ms);
        if complete {
            self.transfers.remove(&xfer_id);
            AckOutcome::Complete
        } else {
            AckOutcome::Sent { chunks }
        }
    }

    /// `AbortXfer` (302-312): the viewer ended the transfer. `done()` (352-359)
    /// runs and the transfer is removed (308-309).
    pub fn abort_xfer(&mut self, xfer_id: u64) -> bool {
        let Some(transfer) = self.transfers.get_mut(&xfer_id) else {
            return false;
        };
        transfer.done();
        self.transfers.remove(&xfer_id);
        true
    }

    /// `OnTimeTick` (111-144): the region heartbeat's end. The pin gates on 750
    /// ms since the last tick (119), skips the work entirely when both
    /// dictionaries are empty (121-122), and otherwise runs `transfersTimeTick`
    /// and `expireFiles` with the `now` it read before the work (131-132),
    /// advancing the gate after it (134).
    ///
    /// The pin hands that work to `WorkManager.RunInThreadPool` (128-138), the
    /// .NET thread pool, so a slow tick delays the next one and the heartbeat
    /// thread is never held. Ferroan runs it on the frame thread: no thread per
    /// tick, and the resend order is the frame's. The `inTimeTick` flag and the
    /// `Monitor.TryEnter` guard (114-116) exist only to keep two heartbeats from
    /// running the work twice, which one frame thread cannot do, so both are
    /// gone.
    ///
    /// Tests only: [`XferModule::shift_tick_clock`] shifts the reading this
    /// sweeps against, and the frame-driven wiring test posts it through
    /// `TerrainFrame::xfer_clock_shift`. A production build carries neither.
    pub fn on_time_tick(&mut self, now_ms: i64) -> TickOutcome {
        #[cfg(test)]
        let now_ms = now_ms.saturating_add(self.clock_shift_ms);
        let mut outcome = TickOutcome::default();
        if !self.initialised {
            return outcome;
        }
        // 119
        if now_ms.saturating_sub(self.last_time_tick) <= TICK_GATE_MS {
            return outcome;
        }
        outcome.ran = true;
        // 121-122
        if self.transfers.is_empty() && self.files.is_empty() {
            self.last_time_tick = now_ms;
            outcome.idle = true;
            return outcome;
        }
        // 131-134, in the pin's order.
        let (chunks, dropped) = self.transfers_time_tick(now_ms);
        outcome.chunks = chunks;
        outcome.dropped = dropped;
        outcome.expired = self.expire_files(now_ms);
        self.last_time_tick = now_ms;
        outcome
    }

    /// Tests only (Q735): shift the clock [`XferModule::on_time_tick`] reads
    /// forward by `ms`. The frame-driven wiring test posts this through
    /// `TerrainFrame::xfer_clock_shift`, so the module's 750 ms tick gate
    /// (119), the pin's 30 s first tick (70) and a stalled transfer's resend
    /// deadline — `checkTime` (457-486) against the real-time stamp
    /// `SendBurst` (403) left it — all open on the very next frame, instead
    /// of a test racing the host's clock against a fixed wall-clock budget.
    /// The gate math is the module's; only the reading moves, and the
    /// request's own stamps stay at real time, which is what puts the shifted
    /// reading past them. A shift must stay under the expiry sweep's 330 s
    /// (71 plus the 120 s gate, 184) or that sweep opens with it; the
    /// wiring test's 60 s does not.
    #[cfg(test)]
    pub fn shift_tick_clock(&mut self, ms: i64) {
        self.clock_shift_ms = ms;
    }

    /// `expireFiles` (184): whether the 120-second sweep gate is open.
    fn expired_due(&self, now_ms: i64) -> bool {
        now_ms.saturating_sub(self.last_files_expire) > EXPIRE_GATE_MS
    }

    /// `transfersTimeTick` (226-250): the resend sweep. It snapshots the
    /// transfers (229-236), runs `checkTime` on each outside the snapshot lock
    /// (238-240) and removes the ones that came back deleted, re-checking that
    /// the id is still there (245-246) because an ack can have removed it
    /// between the snapshot and the call.
    pub fn transfers_time_tick(&mut self, now_ms: i64) -> (Vec<XferChunk>, Vec<u64>) {
        let mut chunks = Vec::new();
        let mut dropped = Vec::new();
        if self.transfers.is_empty() {
            // 231-232
            return (chunks, dropped);
        }
        // 234-235: the snapshot. `BTreeMap` iterates in xfer-id order, so a
        // tick's resends go out in a fixed order.
        let ids: Vec<u64> = self.transfers.keys().copied().collect();
        for id in ids {
            let Some(transfer) = self.transfers.get_mut(&id) else {
                continue;
            };
            let (deleted, sent) = transfer.check_time(now_ms);
            chunks.extend(sent);
            // 240-247: remove a dropped transfer, re-checking the id.
            if deleted && self.transfers.contains_key(&id) {
                self.transfers.remove(&id);
                dropped.push(id);
            }
        }
        (chunks, dropped)
    }

    /// The bytes the live transfers hold, a buffer two transfers share
    /// counted once. These are bytes no registered file is charged for:
    /// `remove_or_decrement_file` has spent the file that registered them.
    fn transfers_held_bytes(&self) -> usize {
        let mut seen: HashSet<usize> = HashSet::new();
        let mut total = 0usize;
        for transfer in self.transfers.values() {
            if seen.insert(transfer.data.as_ptr() as usize) {
                total = total.saturating_add(transfer.data.len());
            }
        }
        total
    }

    /// Number of registered files, for a test and for the readout.
    #[must_use]
    pub fn file_count(&self) -> usize {
        self.files.len()
    }

    /// Number of live transfers, for a test and for the readout.
    #[must_use]
    pub fn transfer_count(&self) -> usize {
        self.transfers.len()
    }

    /// The references `NewFiles` holds for a name, or `None` when it holds no
    /// such file. `AddNewFile` (162, 169) and `RemoveOrDecrementFile` (219-222)
    /// are the only writers.
    #[must_use]
    pub fn refs_of(&self, file_name: &str) -> Option<u32> {
        self.files.get(file_name).map(|file| file.refs)
    }

    /// Every registered file in name order, with its references and data
    /// length, for the fixture's state dump to compare. `NewFiles` (42) is
    /// the pin's dictionary the oracle reads through; the `BTreeMap`
    /// iteration is already in name order, which is the order the fixture
    /// records it in.
    #[must_use]
    pub fn files_readout(&self) -> Vec<FileReadout> {
        self.files
            .iter()
            .map(|(name, file)| FileReadout {
                name: name.clone(),
                refs: file.refs,
                data_len: file.data.len(),
            })
            .collect()
    }

    /// Whether a transfer is live for this id.
    #[must_use]
    pub fn is_transferring(&self, xfer_id: u64) -> bool {
        self.transfers.contains_key(&xfer_id)
    }

    /// The file name a live transfer carries, or `None` when no transfer holds
    /// this id. `XferDownLoad.FileName` (320) is a public field the pin keeps
    /// for the readout; this is that readout.
    #[must_use]
    pub fn file_name_of(&self, xfer_id: u64) -> Option<&str> {
        self.transfers
            .get(&xfer_id)
            .map(|transfer| transfer.file_name.as_str())
    }

    /// The walk state a live transfer carries, or `None` when no transfer
    /// holds this id. The oracle fixture compares every one of these per
    /// step: the resend burst is the span `last_sent_packet - last_ack_packet`
    /// (452-453), the retry count decides the drop (470-472), and a port that
    /// moved one of them without the other would send the same packets on the
    /// walk but differ here. The wall-clock deadline (`lastACKTimeMS`, 325)
    /// and the arrival ping are not in the readout: the fixture drives the
    /// clock itself.
    #[must_use]
    pub fn transfer_readout(&self, xfer_id: u64) -> Option<TransferReadout> {
        self.transfers
            .get(&xfer_id)
            .map(|transfer| TransferReadout {
                file_name: transfer.file_name.clone(),
                is_deleted: transfer.is_deleted,
                last_packet: transfer.last_packet,
                last_bytes: transfer.last_bytes,
                last_sent_packet: transfer.last_sent_packet,
                last_ack_packet: transfer.last_ack_packet,
                burst_size: transfer.burst_size,
                retries: transfer.retries,
            })
    }
}

/// One live transfer's walk state, as [`XferModule::transfer_readout`] reads
/// it. The fields are the pin's own (320-331), under the names the fixture
/// records them by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferReadout {
    /// `FileName` (320).
    pub file_name: String,
    /// `isDeleted` (322): always false while the table holds the transfer,
    /// because every path that sets it removes the transfer with it (352-359,
    /// 296-297, 245-246, 302-312).
    pub is_deleted: bool,
    /// `LastPacket` (326).
    pub last_packet: i64,
    /// `lastBytes` (327).
    pub last_bytes: i64,
    /// `lastSentPacket` (328).
    pub last_sent_packet: i64,
    /// `lastAckPacket` (329).
    pub last_ack_packet: i64,
    /// `burstSize` (330).
    pub burst_size: i64,
    /// `retries` (331).
    pub retries: i64,
}

/// One registered file as [`XferModule::files_readout`] reads it: the
/// `FileData` fields (60-63) the fixture's state dump records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileReadout {
    /// The `NewFiles` key (42), the name the viewer requests.
    pub name: String,
    /// `refsCount` (62).
    pub refs: u32,
    /// `Data.Length`: the registered buffer's length in bytes.
    pub data_len: usize,
}

impl Transfer {
    /// `StartSend` (365-393): work out the packet layout, then send the first
    /// burst.
    ///
    /// An empty file gets `LastPacket` 0, `lastBytes` 0 and a burst of zero
    /// (369-374), which still sends one packet whose payload is the four zero
    /// total-length bytes (3011-3027). Otherwise the last packet is
    /// `Data.Length / PacketPayload` and the remainder its bytes; an exact
    /// multiple has no empty trailing packet, so the remainder becomes a whole
    /// payload and the last packet number steps back (377-383).
    fn start_send(&mut self, now_ms: i64) -> Vec<XferChunk> {
        // 369-384
        if self.data.is_empty() {
            self.last_packet = 0;
            self.last_bytes = 0;
            self.burst_size = 0;
        } else {
            let length = self.data.len() as i64;
            self.last_packet = length / PACKET_PAYLOAD;
            self.last_bytes = length % PACKET_PAYLOAD;
            if self.last_bytes == 0 {
                self.last_bytes = PACKET_PAYLOAD;
                self.last_packet -= 1;
            }
        }
        // 386-388
        self.last_ack_packet = -1;
        self.last_sent_packet = -1;
        self.retries = 0;
        // 390
        self.send_burst(now_ms)
    }

    /// `SendBurst` (395-404): send from the packet after the last ack through
    /// the burst, then move the resend deadline out by a second of slack for
    /// queue delays (403).
    fn send_burst(&mut self, now_ms: i64) -> Vec<XferChunk> {
        let mut chunks = Vec::new();
        // 397-400
        let start = self.last_ack_packet + 1;
        let mut end = start.saturating_add(self.burst_size);
        if end > self.last_packet {
            end = self.last_packet;
        }
        // 401-402
        let mut pkt = start;
        while pkt <= end {
            chunks.extend(self.send_packet(pkt));
            pkt += 1;
        }
        // 403
        self.last_ack_time_ms = now_ms.saturating_add(BURST_SLACK_MS);
        chunks
    }

    /// `SendPacket` (406-427): one packet, or nothing when its number is past
    /// the last one (408-409). The last packet carries `lastBytes` and the
    /// `0x80000000` bit (413-417); every other carries a whole payload (418-422).
    fn send_packet(&mut self, pkt: i64) -> Vec<XferChunk> {
        // 408-409
        if pkt > self.last_packet {
            return Vec::new();
        }
        // 411-422
        let (pktsize, pktid) = if pkt == self.last_packet {
            (self.last_bytes, (pkt as u32) | LAST_PACKET_BIT)
        } else {
            (PACKET_PAYLOAD, pkt as u32)
        };
        let chunk = if pktsize <= 0 {
            // An empty file's one packet: `SendXferPacket` (3011-3027) still
            // writes the four total-length bytes, so the chunk is there with a
            // zero length and the framing adds them.
            self.chunk(pkt, pktid, 0)
        } else {
            self.chunk(pkt, pktid, pktsize as usize)
        };
        // 425: the packet that went out is the resend's baseline, on every
        // path past the 408 clamp — the empty file's zero-length packet
        // included, which C# sends and records the same way.
        self.last_sent_packet = pkt;
        vec![chunk]
    }

    /// The chunk `SendPacket` (424) hands `remoteClient.SendXferPacket`.
    fn chunk(&self, pkt: i64, pktid: u32, len: usize) -> XferChunk {
        XferChunk {
            agent: self.agent,
            xfer_id: self.xfer_id,
            packet: pktid,
            offset: (pkt * PACKET_PAYLOAD).max(0) as usize,
            len,
            data: Arc::clone(&self.data),
            total_len: i64_to_i32(self.data.len() as i64),
        }
    }

    /// `XferDownLoad.AckPacket` (434-455): the viewer confirmed a packet.
    /// Returns whether the transfer is complete and the packets the ack sent.
    ///
    /// The pin's `else if` (444) is load-bearing: an ack that does not advance
    /// `lastAckPacket` is treated as the completion only when the last packet
    /// was already acked, and otherwise falls through to send one more packet,
    /// which is a no-op only because `SendPacket` clamps at 408. A deleted
    /// transfer answers complete without sending (438-439).
    fn ack_packet(&mut self, packet: u32, now_ms: i64) -> (bool, Vec<XferChunk>) {
        // 438-439
        if self.is_deleted {
            return (true, Vec::new());
        }
        // 441
        let packet = (packet & 0x7fff_ffff) as i64;
        let mut chunks = Vec::new();
        // 442-448
        if self.last_ack_packet < packet {
            self.last_ack_packet = packet;
        } else if self.last_ack_packet == self.last_packet {
            self.done();
            return (true, chunks);
        }
        // 450-453
        self.last_ack_time_ms = now_ms;
        self.retries = 0;
        chunks.extend(self.send_packet(self.last_sent_packet + 1));
        (false, chunks)
    }

    /// `checkTime` (457-486): the resend sweep for one transfer. Returns
    /// whether the transfer is deleted and the packets the resend sent.
    ///
    /// The pin takes `myLock` with `Monitor.TryEnter` and answers `false` when
    /// it cannot (459, 485), so a contended transfer is skipped this tick. One
    /// frame thread cannot contend, so the guard is gone and the skip cannot
    /// happen.
    ///
    /// The timeout is five ping times clamped to 1-10 seconds (464-468). Past
    /// it, the fourth retry resends with the burst reset to the packets still
    /// unacked (476-477) and the fifth ends the transfer (472-473).
    fn check_time(&mut self, now_ms: i64) -> (bool, Vec<XferChunk>) {
        let mut chunks = Vec::new();
        // 461-480
        if !self.is_deleted {
            let time_ms = now_ms.saturating_sub(self.last_ack_time_ms);
            let tout = 5_i64
                .saturating_mul(self.ping_ms)
                .clamp(TIMEOUT_MIN_MS, TIMEOUT_MAX_MS);
            if time_ms > tout {
                self.retries += 1;
                if self.retries > MAX_RETRIES {
                    // 472-473
                    self.done();
                } else {
                    // 476-477
                    self.burst_size = self.last_sent_packet - self.last_ack_packet;
                    chunks.extend(self.send_burst(now_ms));
                }
            }
        }
        // 481-483
        (self.is_deleted, chunks)
    }

    /// `done` (352-359): let the buffer go. `FileName` and `XferID` stay, and
    /// `isDeleted` keeps a second call from doing it again.
    fn done(&mut self) {
        if !self.is_deleted {
            self.is_deleted = true;
        }
    }
}

/// `LLUDPClient.PingTimeMS` (170-183): the round trip clamped to [10, 2000] ms.
fn clamp_ping(ping_ms: i64) -> i64 {
    ping_ms.clamp(PING_MIN_MS, PING_MAX_MS)
}

/// The C# `int` cast at `XferModule.cs` 159, 403, 450 and 118 truncates a
/// millisecond reading to 32 bits. A Ferroan reading is an `i64` and cannot
/// overflow, so the cast only matters where a value crosses into a field the
/// pin types as `int`; past `i32::MAX` it saturates rather than wrapping, which
/// no clock reading in a region's life reaches.
fn i64_to_i32(value: i64) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

/// The name a not-found warning carries, cut to [`MAX_NAME_BYTES`] on a
/// character boundary. `Util.FieldToString` (`LLClientView.cs` 10351) has
/// already dropped the wire's trailing NUL by the time the name arrives.
fn cut_name(file_name: &str) -> String {
    if file_name.len() <= MAX_NAME_BYTES {
        return file_name.to_owned();
    }
    let mut end = MAX_NAME_BYTES;
    while !file_name.is_char_boundary(end) {
        end -= 1;
    }
    file_name[..end].to_owned()
}

#[cfg(test)]
mod tests;
