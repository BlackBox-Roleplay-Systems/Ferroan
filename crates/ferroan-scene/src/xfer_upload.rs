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
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateTerrainXferHandler.cs
//       EstateTerrainXferHandler 40, LastPacket 42, the two events 44-48, the
//       fields 50-56, the constructor 59-65, Client 68, LastActivity 71,
//       XferID 73-76, RequestStartXfer 78-82, XferReceive 87-151 and
//       SendCompleteMessage 153-156
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//       SendXferRequest 6047-6057, SendConfirmXfer 6059-6066,
//       SendAbortXferPacket 3047-3060 with the hand-built ten-byte header at
//       3040-3045, HandleSendXferPacket 10354-10358, HandleAbortXfer
//       10366-10370 and the dispatch rows that reach them
//   Source/OpenSim.Framework/Util.cs nextXferID 159, XferLock 164 and
//       GetNextXferID 691-700
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! `EstateTerrainXferHandler` — the upload half of the Xfer file transfer
//! (P5.18q, Q736).
//!
//! A viewer sends a file the estate tools asked for. [`XferUpload::begin`] is
//! the pin's constructor (59-65), [`XferUpload::request_start_xfer`] its
//! `RequestStartXfer` (78-82) — the `RequestXfer` (Low 156) that names the
//! file and starts the transfer — and [`XferUpload::xfer_receive`] its
//! `XferReceive` (87-151), which takes the `SendXferPacket` (High 18)
//! datagrams the viewer sends for it.
//!
//! # What the pin does, and where this port departs from it
//!
//! The numbered packets are appended in the order they arrive. Packet 0 starts
//! with the file's size as a four-byte little-endian signed integer (114-119),
//! and a packet whose number carries `0x80000000` (42) is the last one (130).
//! A packet already taken — its confirm was lost and the viewer sent it again —
//! is confirmed again with the number the viewer sent and **not** appended
//! (99-105), because appending it twice would corrupt the file. A packet ahead
//! of the next one waits: the viewer holds for the confirm of the packet before
//! it, so the region sends nothing and takes nothing (108-109). A packet whose
//! xfer id is not this upload's is dropped without a word (89-90).
//!
//! Three refusals end the upload. The first packet too short for the file's
//! size (115-116), a declared size under zero or over the maximum (117-118),
//! and a file that would grow past the maximum once the packet is added (122).
//! Each sets `m_done` (138), sends the hand-built `AbortXfer` (Low 157, 22
//! bytes; `LLClientView.SendAbortXferPacket` 3047-3060) and fires
//! `TerrainUploadFailed` with the reason the viewer is told (142-146). Once
//! `m_done` is set every later packet takes the 101-105 branch, so a refused
//! upload confirms the rest of the viewer's packets and appends none of them.
//!
//! This port keeps all of that, and adds two bounds the pin does not have. A
//! file name longer than [`MAX_NAME_BYTES`] and a largest file one upload may
//! assemble above [`MAX_UPLOAD_BYTES`] are both refused before the upload
//! begins; both report through `ferroan-diag`
//! under `xfer-upload.name-bytes` and `xfer-upload.max-bytes`
//! ([docs/LIMITS.md](../../../docs/LIMITS.md)). The pin holds whatever size
//! its caller passes with no ceiling, and whatever name the estate tool typed.
//! Everything else — the id check, the order, the deduplication, the three
//! refusals, the confirm of a repeat and the two events — is the pin's.
//!
//! The pin's `LastActivity` (64, 71, 96) is the caller's idle timer, and so
//! are its one-upload-at-a-time place, its alerts and the terrain application:
//! `EstateManagementModule.HandleUploadTerrain` 1826-1856, which the row names
//! as P5.18g (Q738). This module holds no clock and starts nothing.
//!
//! # What this module does not do
//!
//! It sends nothing and it routes nothing. [`XferUploadReply`] says what the
//! pin would have put on the wire for one packet and the caller frames it, as
//! the download half's `XferChunk` does. The inbound dispatch —
//! `HandleSendXferPacket` 10354-10358 and the `OnXferReceive` subscription the
//! caller makes at `EstateManagementModule.cs` 1845 — is the region's, and so
//! is whoever calls [`XferUpload::begin`].

use ferroan_diag::{self, Kind};
use ferroan_protocol::msgs::{AbortXfer, ConfirmXferPacket, RequestXfer};

/// `LastPacket` (42): the high bit of a packet number marks the last one.
pub const LAST_PACKET: u32 = 0x8000_0000;

/// The largest file name one upload carries, in bytes of UTF-8 (Ferroan's own
/// bound; the pin takes any name the estate tool typed).
///
/// 254 and not 255, because the ask's `Filename` field is a `Variable 1`
/// (`message_template.msg`'s `RequestXfer.XferID.Filename`): its one length
/// byte carries the field [`name_field`] fills, which is the name's counted
/// length plus one and at most the name's whole byte length plus one, so a
/// 254-byte name already fills all 255 bytes the length byte can carry and a
/// 255-byte name would not fit in it. The pin puts
/// `Utils.StringToBytes(m_name)` (`RequestStartXfer` 81) into that field with
/// no cap at all, and the name is the viewer's own — the (260) estate message's
/// `upload filename` parameter (`LLClientView.cs` 11252-11255), whose own
/// `Parameter` field is also a `Variable 1`, so 255 bytes is the widest name
/// that can arrive. One of those goes out under a length byte of 0 with all
/// 256 bytes behind it; TB394 records that and Ferroan's refusal instead.
pub const MAX_NAME_BYTES: usize = 254;

/// The largest file one upload may assemble, in bytes (Ferroan's own ceiling
/// on the caller's maximum).
///
/// The ceiling is the largest figure the pin's own caller can produce, so a
/// legitimate upload is never refused by it: `MaxTerrainFileSize()`
/// (`EstateManagementModule.cs` 1799-1803) is
/// `max(13 * RegionSizeX * RegionSizeY, 16L << 20) + 65536`, and `RegionInfo`
/// clamps a region to `Constants.MaximumRegionSize`, 4096 (`Constants.cs` 49,
/// `RegionInfo.cs` 799-805), which gives `13 * 4096 * 4096 + 65536` =
/// 218,169,344. The `16L << 20` term is the floor of that expression, not its
/// ceiling: every square region up to 1136 on a side lands on it, so a ceiling below
/// 16,842,752 would refuse the figure the pin's own caller passes for an
/// ordinary 256-square region and no upload could ever begin. A maximum above
/// this one is refused and reports `xfer-upload.max-bytes` rather than asking
/// for a buffer of that size.
pub const MAX_UPLOAD_BYTES: i64 = 13 * 4096 * 4096 + 65536;

/// The diagnostics route every bound in this module reports on.
const ROUTE: &str = "scene";

/// The first xfer id the pin's counter holds: `Util.cs` 159 declares
/// `private static uint nextXferID = 5000;`, so the first upload a process
/// takes is 5000 and not 0.
pub const FIRST_XFER_ID: u64 = 5000;

/// [`Util.GetNextXferID`] (691-700): the counter the pin's static takes, from
/// [`FIRST_XFER_ID`], handing out the value before the increment under
/// `XferLock` (164) and wrapping as C#'s `uint` does. The pin keeps one for
/// the whole process and the asset uploader draws from the same counter
/// (`AssetXferUploader.cs` 239); Ferroan keeps one per region, because no
/// asset-upload Xfer exists here.
#[derive(Debug, Clone, Copy)]
pub struct XferIdSource(u32);

impl Default for XferIdSource {
    fn default() -> Self {
        Self(FIRST_XFER_ID as u32)
    }
}

impl XferIdSource {
    /// The next xfer id, as the pin's `ulong mXferID` holds it (75, 80).
    ///
    /// Not named `next`: clippy's `should_implement_trait` reads a method of
    /// that name on a type that is not an iterator as a missing
    /// [`Iterator`](std::iter::Iterator) implementation.
    pub fn next_xfer_id(&mut self) -> u64 {
        let id = u64::from(self.0);
        // `nextXferID++` on a C# uint wraps; a wrapped id is still a legal id.
        self.0 = self.0.wrapping_add(1);
        id
    }
}

/// Why [`XferUpload::xfer_receive`] refused the upload (115-123). Each
/// variant's [`Refusal::message`] is the text the pin fires
/// `TerrainUploadFailed` with (145) and its caller alerts (1824).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The first packet carried fewer than the four bytes of the file's size
    /// (115-116).
    NotSentCorrectly,
    /// The first packet declared a size under zero or over the maximum (117).
    /// The text names the size the viewer declared, negative included.
    DeclaredTooLarge {
        /// `Utils.BytesToInt(data, 0)`, a signed little-endian 32-bit read.
        declared: i32,
        /// The maximum the upload was begun with.
        max: i64,
    },
    /// The file would grow past the maximum once this packet's bytes are added
    /// (122-123).
    TooLarge {
        /// The maximum the upload was begun with.
        max: i64,
    },
}

impl Refusal {
    /// The reason the pin hands `TerrainUploadFailed` (145), spelled as its
    /// interpolated strings (116, 118, 123).
    pub fn message(&self) -> String {
        match self {
            Refusal::NotSentCorrectly => "The terrain file was not sent correctly.".to_owned(),
            Refusal::DeclaredTooLarge { declared, max } => {
                format!(
                    "The terrain file is too large for this region ({declared} bytes, {max} at most)."
                )
            }
            Refusal::TooLarge { max } => {
                format!("The terrain file is too large for this region ({max} bytes at most).")
            }
        }
    }
}

/// Why [`XferUpload::begin`] refused, before any packet arrived.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BeginRefusal {
    /// The file name is longer than [`MAX_NAME_BYTES`].
    NameTooLong,
    /// The caller's maximum is above [`MAX_UPLOAD_BYTES`].
    MaxTooLarge,
}

/// The file `TerrainUploadDone` carries (44, 155): the name the upload was
/// begun with and every byte the packets appended, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadedFile {
    /// `m_name` (50), the name the caller began the upload with.
    pub name: String,
    /// `m_data.ToArray()` (155), the assembled file.
    pub data: Vec<u8>,
}

/// What one `SendXferPacket` got (87-151). The variants are the pin's five
/// exits, in the order the method reaches them. `Eq` is not derivable: the two
/// generated message structs the pin's senders build carry `PartialEq` alone.
#[derive(Debug, Clone, PartialEq)]
pub enum XferUploadReply {
    /// `mXferID != xferID` (89-90): the packet is not this upload's. Nothing
    /// is sent and nothing is taken, not even a confirm.
    Foreign,
    /// Taken already, or the upload is done (101-105): confirmed again with
    /// the number the viewer sent, high bit intact, and not appended.
    Reconfirmed {
        /// `SendConfirmXfer(xferID, packetID)` (103).
        confirm: ConfirmXferPacket,
    },
    /// Ahead of the one expected (108-109): the viewer waits for the confirm
    /// of the packet before it, so this one waits. Nothing is sent.
    Awaited,
    /// Taken (125-134): confirmed, and `file` is what `TerrainUploadDone`
    /// would carry when the number the viewer sent had the last-packet bit on
    /// (130-134, 147-150, 153-156).
    Taken {
        /// `SendConfirmXfer(xferID, packetID)` (129).
        confirm: ConfirmXferPacket,
        /// The assembled file, when this packet was the last one.
        file: Option<UploadedFile>,
    },
    /// Refused (115-123): the upload is done (138), the hand-built abort goes
    /// out (144) and `TerrainUploadFailed` fires with this reason (145).
    Refused {
        /// `SendAbortXferPacket(xferID)` (144).
        abort: AbortXfer,
        /// The reason the viewer is told.
        reason: Refusal,
    },
}

impl XferUploadReply {
    /// The confirm the pin sent for this packet, if it sent one (103, 129).
    pub fn confirm(&self) -> Option<&ConfirmXferPacket> {
        match self {
            XferUploadReply::Reconfirmed { confirm } | XferUploadReply::Taken { confirm, .. } => {
                Some(confirm)
            }
            XferUploadReply::Foreign
            | XferUploadReply::Awaited
            | XferUploadReply::Refused { .. } => None,
        }
    }
}

/// One viewer's upload, begun by [`XferUpload::begin`].
///
/// The pin's fields (50-56) and nothing else: the name, the maximum, the
/// bytes so far, the number of the packet expected next, whether the upload is
/// over and the id it was started with. `mXferID` starts at 0 as the pin's
/// does (56); the caller's subscription is what keeps another viewer's packet
/// out (`EstateManagementModule.cs` 1845, under the same lock as 1848).
#[derive(Debug, Clone)]
pub struct XferUpload {
    name: String,
    max_size: i64,
    data: Vec<u8>,
    next_packet: u32,
    done: bool,
    xfer_id: u64,
}

impl XferUpload {
    /// The constructor (59-65) plus Ferroan's two bounds. `max_bytes` is the
    /// caller's largest file, which the pin's caller computes from the region
    /// (`EstateManagementModule.cs` 1799-1803).
    ///
    /// # Errors
    ///
    /// [`BeginRefusal::NameTooLong`] past [`MAX_NAME_BYTES`], reported as
    /// `xfer-upload.name-bytes`; [`BeginRefusal::MaxTooLarge`] past
    /// [`MAX_UPLOAD_BYTES`], reported as `xfer-upload.max-bytes`.
    pub fn begin(file_name: &str, max_bytes: i64) -> Result<Self, BeginRefusal> {
        if file_name.len() > MAX_NAME_BYTES {
            ferroan_diag::refuse(
                ferroan_diag::XFER_UPLOAD_NAME_BYTES,
                Kind::Hard,
                MAX_NAME_BYTES as u64,
                file_name.len() as u64,
                ROUTE,
            );
            return Err(BeginRefusal::NameTooLong);
        }
        if max_bytes > MAX_UPLOAD_BYTES {
            ferroan_diag::refuse(
                ferroan_diag::XFER_UPLOAD_MAX_BYTES,
                Kind::Hard,
                MAX_UPLOAD_BYTES as u64,
                max_bytes as u64,
                ROUTE,
            );
            return Err(BeginRefusal::MaxTooLarge);
        }
        Ok(Self {
            name: file_name.to_owned(),
            max_size: max_bytes,
            data: Vec::new(),
            next_packet: 0,
            done: false,
            xfer_id: 0,
        })
    }

    /// `RequestStartXfer` (78-82): take `xfer_id` — the caller's next id from
    /// [`XferIdSource::next_xfer_id`], as the pin's `Util.GetNextXferID` (80)
    /// does —
    /// and build the `RequestXfer` that asks the viewer to start sending
    /// `file_name`.
    ///
    /// The five fields `SendXferRequest` writes (`LLClientView.cs` 6047-6057)
    /// are the id, `VFileType` 0, `VFileID` zero, `FilePath` 0 and the name's
    /// bytes; `DeleteOnCompletion` and `UseBigPackets` stay at their defaults,
    /// which the pin leaves unset too.
    pub fn request_start_xfer(&mut self, xfer_id: u64) -> RequestXfer {
        self.xfer_id = xfer_id;
        RequestXfer {
            xfer_id: ferroan_protocol::msgs::request_xfer::XferID {
                id: xfer_id,
                filename: name_field(&self.name),
                file_path: 0,
                delete_on_completion: false,
                use_big_packets: false,
                v_file_id: uuid::Uuid::nil(),
                v_file_type: 0,
            },
        }
    }

    /// `XferReceive` (87-151): one `SendXferPacket` datagram the viewer sent
    /// for this upload. `packet_id` is the number the viewer sent with its
    /// high bit still on, as `HandleSendXferPacket` (10354-10358) reads it.
    pub fn xfer_receive(&mut self, xfer_id: u64, packet_id: u32, data: &[u8]) -> XferUploadReply {
        // 89-90: not this upload's id, so nothing at all happens.
        if self.xfer_id != xfer_id {
            return XferUploadReply::Foreign;
        }

        // 97: the number with the last-packet bit cleared.
        let number = packet_id & !LAST_PACKET;
        let last = packet_id & LAST_PACKET != 0;

        // 99-105: taken already, or over. Confirm the number the viewer sent,
        // high bit intact, and append nothing.
        if self.done || number < self.next_packet {
            return XferUploadReply::Reconfirmed {
                confirm: confirm(xfer_id, packet_id),
            };
        }

        // 108-109: ahead of the one expected. The viewer waits for the confirm
        // of the packet before it, so this one waits and nothing is sent.
        if number > self.next_packet {
            return XferUploadReply::Awaited;
        }

        // 111-120: the first packet starts with the file's size. `offset` is
        // set either way, as the pin's is; a short first packet refuses before
        // the offset can be used.
        let mut offset = 0usize;
        let mut refusal = None;
        if number == 0 {
            if data.len() < 4 {
                refusal = Some(Refusal::NotSentCorrectly);
            } else {
                let declared = i32::from_le_bytes([data[0], data[1], data[2], data[3]]);
                // 117 compares the declared `int` with the `long` maximum, so
                // the declared size widens; a negative one is over neither
                // bound and is refused by the `< 0` half alone.
                if declared < 0 || i64::from(declared) > self.max_size {
                    refusal = Some(Refusal::DeclaredTooLarge {
                        declared,
                        max: self.max_size,
                    });
                }
            }
            offset = 4;
        }

        // 122-123: the whole file has to fit. Charged before anything is
        // copied; one packet's own length is already bounded by the datagram
        // cap the circuit enforces (`ferroan_protocol::packet::MAX_DATAGRAM`).
        let growth = (data.len() as i64).saturating_sub(offset as i64);
        if refusal.is_none() && (self.data.len() as i64).saturating_add(growth) > self.max_size {
            refusal = Some(Refusal::TooLarge { max: self.max_size });
        }

        match refusal {
            // 136-139: over, so every later packet takes the 101-105 branch.
            Some(reason) => {
                self.done = true;
                XferUploadReply::Refused {
                    // 144: the hand-built abort, whose 22 bytes are the
                    // ten-byte header, the id and the reason `LLClientView`
                    // writes as 0 (3055).
                    abort: AbortXfer {
                        xfer_id: ferroan_protocol::msgs::abort_xfer::XferID {
                            id: xfer_id,
                            result: 0,
                        },
                    },
                    reason,
                }
            }
            // 125-134: taken, confirmed, and done when the viewer's number
            // carried the last-packet bit. `offset` is 0 here unless this is
            // packet 0 with at least its four size bytes, which the refusal
            // above has already ruled out otherwise.
            None => {
                self.data.extend_from_slice(&data[offset..]);
                self.next_packet = self.next_packet.wrapping_add(1);
                // 129: the confirm carries the number the viewer sent.
                let ack = confirm(xfer_id, packet_id);
                if last {
                    self.done = true;
                    // 147-150 and 153-156: `SendCompleteMessage` hands the
                    // caller the name and every byte so far.
                    XferUploadReply::Taken {
                        confirm: ack,
                        file: Some(self.complete_file()),
                    }
                } else {
                    XferUploadReply::Taken {
                        confirm: ack,
                        file: None,
                    }
                }
            }
        }
    }

    /// `SendCompleteMessage`'s payload (153-156): the name and the assembled
    /// bytes.
    pub fn complete_file(&self) -> UploadedFile {
        UploadedFile {
            name: self.name.clone(),
            data: self.data.clone(),
        }
    }

    /// The assembled bytes so far (`m_data`, 52).
    pub fn assembled(&self) -> &[u8] {
        &self.data
    }

    /// `XferID` (73-76): the id this upload was started with.
    pub fn xfer_id(&self) -> u64 {
        self.xfer_id
    }

    /// `m_nextPacket` (53): the number of the packet expected next.
    pub fn next_packet(&self) -> u32 {
        self.next_packet
    }

    /// `m_done` (54): whether the upload is over, whether it finished or was
    /// refused.
    pub fn is_done(&self) -> bool {
        self.done
    }

    /// The file name the upload carries (`m_name`, 50).
    pub fn name(&self) -> &str {
        &self.name
    }

    /// `AbortTerrainXferHandler`'s guard (`EstateManagementModule.cs`
    /// 1721-1730): an `AbortXfer` (Low 157) ends this upload when its id is
    /// the one `request_start_xfer` took, and leaves any other id's upload
    /// running. `true` means the caller releases the upload, as
    /// `DropTerrainUploader` (1806-1814) does by unsubscribing the handler
    /// (1808-1809); the alert the pin's caller sends at 1728 is P5.18g's
    /// (Q738) and is not this method's.
    pub fn ends_on_abort(&self, xfer_id: u64) -> bool {
        self.xfer_id == xfer_id
    }

    /// The largest file this upload takes (`m_maxSize`, 51).
    pub fn max_size(&self) -> i64 {
        self.max_size
    }
}

/// `Utils.StringToBytes(m_name)` (`EstateTerrainXferHandler.cs` 81), the
/// libopenmetaverse one-argument overload TB298 read at
/// `OpenMetaverse.Types/UtilsConversions.cs` 1976-1987: an empty array for an
/// empty name or a counted length of zero, and otherwise the name's UTF-8
/// bytes up to its first U+0000 in an allocation of the counted length plus
/// one, the rest of the allocation kept at zero and the helper's one trailing
/// 0 among them. The counted length is the whole UTF-8 text and shrinks by
/// the one when the name's last character is U+0000, so this is **not** "the
/// text plus one NUL": `""` and `"\0"` answer the empty array, `"ab\0"` the
/// three bytes `616200`, `"ab\0cd"` the six `616200000000` — a copy that ran
/// past the U+0000 and appended one would answer `616200636400`, the same
/// length with `cd` where the pin writes zeros — and `"a\0\0"` the three
/// `610000`, the shrink being by the one and not by both trailing NULs.
/// The measurement is the pinned code's at both ends:
/// [fixtures/region-write/cases/stringtobytes.txt](../../../fixtures/region-write/cases/stringtobytes.txt)
/// records `Utils.StringToBytes` itself over the pinned assembly, and this
/// row's recording carries the ask the pinned handler puts on the wire for
/// every shape
/// ([fixtures/xfer-upload](../../../fixtures/xfer-upload/README.md), the
/// `name_*` cases). `region_info::string_to_bytes` is not a drop-in for it:
/// that is the stricter cut TB298 recorded at the estate-menu sites, and it
/// does not zero-fill after an embedded U+0000.
fn name_field(name: &str) -> Vec<u8> {
    let bytes = name.as_bytes();
    // The counted length: the whole UTF-8 text, less the one when the last
    // character is U+0000. An empty name and a lone U+0000 both count zero
    // and answer the empty array, the helper's two empty returns.
    let count = bytes.len() - usize::from(bytes.last() == Some(&0));
    if count == 0 {
        return Vec::new();
    }
    // The copy stops at the first U+0000 and the allocation's rest keeps its
    // zero initialiser, the trailing 0 the helper writes among those zeros.
    // The prefix is at most `count` bytes — a name ending in U+0000 has its
    // first U+0000 at or before `count`, and one not ending in it has none
    // past `count` — and the min keeps that a bound rather than an argument.
    let stop = bytes
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(bytes.len())
        .min(count);
    let mut field = vec![0u8; count + 1];
    field[..stop].copy_from_slice(&bytes[..stop]);
    field
}

/// `SendConfirmXfer` (6059-6066): the confirm carries the xfer id and the
/// packet number the viewer sent, high bit intact.
fn confirm(xfer_id: u64, packet_id: u32) -> ConfirmXferPacket {
    ConfirmXferPacket {
        xfer_id: ferroan_protocol::msgs::confirm_xfer_packet::XferID {
            id: xfer_id,
            packet: packet_id,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pin's own `AFileComesInItsPacketsOrder`
    /// (EstateTerrainTests.cs 79-91): three packets, the first with the size,
    /// the last with the high bit.
    #[test]
    fn a_file_comes_in_its_packets_order() {
        let mut upload = XferUpload::begin("terrain.raw", 1000).unwrap();
        let ask = upload.request_start_xfer(7);
        assert_eq!(ask.xfer_id.id, 7);
        // The name holds no U+0000, so the field is its bytes and the one NUL
        // the counted length carries (`name_field`).
        assert_eq!(ask.xfer_id.filename, b"terrain.raw\0");
        assert_eq!(ask.xfer_id.v_file_type, 0);
        assert_eq!(ask.xfer_id.v_file_id, uuid::Uuid::nil());
        assert_eq!(ask.xfer_id.file_path, 0);

        let first = upload.xfer_receive(7, 0, &[6, 0, 0, 0, 1, 2]);
        assert!(matches!(first, XferUploadReply::Taken { file: None, .. }));
        let second = upload.xfer_receive(7, 1, &[3, 4]);
        assert!(matches!(second, XferUploadReply::Taken { file: None, .. }));
        match upload.xfer_receive(7, 2 | LAST_PACKET, &[5, 6]) {
            XferUploadReply::Taken { file, .. } => {
                let file = file.expect("the last packet completes");
                assert_eq!(file.name, "terrain.raw");
                assert_eq!(file.data, vec![1, 2, 3, 4, 5, 6]);
            }
            other => panic!("expected the file, got {other:?}"),
        }
        assert!(upload.is_done());
        assert_eq!(upload.next_packet(), 3);
    }

    /// Every confirm carries the number the viewer sent, high bit intact.
    #[test]
    fn the_confirm_keeps_the_viewers_packet_number() {
        let mut upload = XferUpload::begin("t.raw", 1000).unwrap();
        upload.request_start_xfer(3);
        // A packet ahead of the next one sends nothing at all (108-109), so
        // the number the viewer sent with its high bit on is not confirmed.
        assert_eq!(
            upload.xfer_receive(3, 9 | LAST_PACKET, &[4, 0, 0, 0]),
            XferUploadReply::Awaited
        );
        assert_eq!(
            upload
                .xfer_receive(3, 9 | LAST_PACKET, &[4, 0, 0, 0])
                .confirm(),
            None
        );
        let first = upload.xfer_receive(3, 0, &[4, 0, 0, 0, 1]);
        assert_eq!(first.confirm().expect("a confirm").xfer_id.packet, 0);
        let last = upload.xfer_receive(3, 1 | LAST_PACKET, &[2]);
        let confirm = last.confirm().expect("a confirm");
        assert_eq!(confirm.xfer_id.id, 3);
        assert_eq!(confirm.xfer_id.packet, 1 | LAST_PACKET);
        // 103: a repeat confirms with the number it was sent with, bit intact.
        let again = upload.xfer_receive(3, 1 | LAST_PACKET, &[2]);
        assert_eq!(
            again.confirm().expect("a confirm").xfer_id.packet,
            1 | LAST_PACKET
        );
    }

    /// The pin's `APacketSentAgainIsConfirmedAgainButTakenOnce`
    /// (EstateTerrainTests.cs 95-108): a repeat is confirmed again and taken
    /// once, and a packet ahead of the next one neither is.
    #[test]
    fn a_packet_sent_again_is_confirmed_again_but_taken_once() {
        let mut upload = XferUpload::begin("t.raw", 1000).unwrap();
        upload.request_start_xfer(1);
        upload.xfer_receive(1, 0, &[4, 0, 0, 0, 1, 2]);
        assert_eq!(
            upload.xfer_receive(1, 0, &[4, 0, 0, 0, 1, 2]),
            XferUploadReply::Reconfirmed {
                confirm: confirm(1, 0)
            },
            "the repeat is confirmed with the number it was sent with"
        );
        assert_eq!(
            upload.xfer_receive(1, 2 | LAST_PACKET, &[9]),
            XferUploadReply::Awaited,
            "ahead of the one expected: nothing sent"
        );
        upload.xfer_receive(1, 1 | LAST_PACKET, &[3, 4]);
        assert_eq!(
            upload.xfer_receive(1, 1 | LAST_PACKET, &[3, 4]),
            XferUploadReply::Reconfirmed {
                confirm: confirm(1, 1 | LAST_PACKET)
            },
            "done now, so the repeat confirms and takes nothing"
        );
        assert_eq!(upload.assembled(), &[1, 2, 3, 4]);
    }

    /// 89-90: another upload's packet is dropped without a word.
    #[test]
    fn a_packet_for_another_xfer_is_dropped() {
        let mut upload = XferUpload::begin("t.raw", 1000).unwrap();
        upload.request_start_xfer(5);
        assert_eq!(
            upload.xfer_receive(6, 0, &[4, 0, 0, 0]),
            XferUploadReply::Foreign
        );
        assert!(upload.assembled().is_empty());
        assert!(!upload.is_done());
        // and the right id still works
        assert!(matches!(
            upload.xfer_receive(5, 0, &[4, 0, 0, 0]),
            XferUploadReply::Taken { .. }
        ));
    }

    /// The pin's `AFirstPacketTooShortIsRefused` (EstateTerrainTests.cs
    /// 129-137): a first packet of two bytes is refused, aborted and done.
    #[test]
    fn a_first_packet_too_short_is_refused() {
        let mut upload = XferUpload::begin("t.raw", 1000).unwrap();
        upload.request_start_xfer(1);
        match upload.xfer_receive(1, LAST_PACKET, &[1, 2]) {
            XferUploadReply::Refused { abort, reason } => {
                assert_eq!(abort.xfer_id.id, 1);
                assert_eq!(abort.xfer_id.result, 0);
                assert_eq!(reason, Refusal::NotSentCorrectly);
                assert_eq!(reason.message(), "The terrain file was not sent correctly.");
            }
            other => panic!("expected a refusal, got {other:?}"),
        }
        assert!(upload.is_done());
        assert!(upload.assembled().is_empty());
        // 101-105: over, so the rest of the viewer's packets only confirm.
        assert!(matches!(
            upload.xfer_receive(1, 1, &[7]),
            XferUploadReply::Reconfirmed { .. }
        ));
    }

    /// The pin's `AFileTooLargeForTheRegionIsRefused` (EstateTerrainTests.cs
    /// 111-126), both halves: a declared size over the maximum, and a file
    /// that grows past it.
    #[test]
    fn a_file_too_large_for_the_region_is_refused() {
        let mut declared = XferUpload::begin("t.raw", 10).unwrap();
        declared.request_start_xfer(1);
        match declared.xfer_receive(1, 0, &[11, 0, 0, 0, 1, 2]) {
            XferUploadReply::Refused { reason, .. } => {
                assert_eq!(
                    reason,
                    Refusal::DeclaredTooLarge {
                        declared: 11,
                        max: 10
                    }
                );
                assert_eq!(
                    reason.message(),
                    "The terrain file is too large for this region (11 bytes, 10 at most)."
                );
            }
            other => panic!("expected a refusal, got {other:?}"),
        }

        let mut sent = XferUpload::begin("t.raw", 4).unwrap();
        sent.request_start_xfer(1);
        assert!(matches!(
            sent.xfer_receive(1, 0, &[4, 0, 0, 0, 1, 2]),
            XferUploadReply::Taken { file: None, .. }
        ));
        match sent.xfer_receive(1, 1 | LAST_PACKET, &[3, 4, 5]) {
            XferUploadReply::Refused { reason, .. } => {
                assert_eq!(reason, Refusal::TooLarge { max: 4 });
                assert_eq!(
                    reason.message(),
                    "The terrain file is too large for this region (4 bytes at most)."
                );
            }
            other => panic!("expected a refusal, got {other:?}"),
        }
        assert_eq!(sent.assembled(), &[1, 2], "the refused packet is not added");
    }

    /// A declared size under zero is refused, and the text names the negative
    /// number (117-118).
    #[test]
    fn a_negative_declared_size_is_refused_with_its_number() {
        let mut upload = XferUpload::begin("t.raw", 1000).unwrap();
        upload.request_start_xfer(1);
        let mut data = (-5i32).to_le_bytes().to_vec();
        data.extend_from_slice(&[1, 2]);
        match upload.xfer_receive(1, 0, &data) {
            XferUploadReply::Refused { reason, .. } => {
                assert_eq!(
                    reason.message(),
                    "The terrain file is too large for this region (-5 bytes, 1000 at most)."
                );
            }
            other => panic!("expected a refusal, got {other:?}"),
        }
    }

    /// The size bound is the whole file: declared exactly at the maximum is
    /// taken, one byte over is refused (117, 122).
    #[test]
    fn the_size_bound_is_the_whole_file() {
        let mut exact = XferUpload::begin("t.raw", 6).unwrap();
        exact.request_start_xfer(1);
        assert!(matches!(
            exact.xfer_receive(1, 0, &[6, 0, 0, 0, 1, 2]),
            XferUploadReply::Taken { .. }
        ));
        assert!(matches!(
            exact.xfer_receive(1, 1 | LAST_PACKET, &[3, 4, 5, 6]),
            XferUploadReply::Taken { .. }
        ));
        assert_eq!(exact.assembled().len(), 6);

        let mut over = XferUpload::begin("t.raw", 5).unwrap();
        over.request_start_xfer(1);
        assert!(matches!(
            over.xfer_receive(1, 0, &[6, 0, 0, 0, 1, 2]),
            XferUploadReply::Refused { .. }
        ));
    }

    /// An empty file is one packet: the four size bytes and the last-packet
    /// bit, and nothing appended.
    #[test]
    fn an_empty_file_is_one_packet() {
        let mut upload = XferUpload::begin("t.raw", 16).unwrap();
        upload.request_start_xfer(1);
        match upload.xfer_receive(1, LAST_PACKET, &[0, 0, 0, 0]) {
            XferUploadReply::Taken { file, .. } => {
                let file = file.expect("one packet is the whole file");
                assert!(file.data.is_empty());
                assert_eq!(file.name, "t.raw");
            }
            other => panic!("expected the file, got {other:?}"),
        }
    }

    /// Ferroan's two bounds, which the pin does not have.
    #[test]
    fn ferroans_own_bounds_refuse() {
        let long = "a".repeat(MAX_NAME_BYTES + 1);
        assert_eq!(
            XferUpload::begin(&long, 1000).err(),
            Some(BeginRefusal::NameTooLong)
        );
        assert!(XferUpload::begin(&"a".repeat(MAX_NAME_BYTES), 1000).is_ok());
        assert_eq!(
            XferUpload::begin("t.raw", MAX_UPLOAD_BYTES + 1).err(),
            Some(BeginRefusal::MaxTooLarge)
        );
        assert!(XferUpload::begin("t.raw", MAX_UPLOAD_BYTES).is_ok());
    }

    /// The name field is the pin's `Utils.StringToBytes`, not "the text plus
    /// one NUL". Every literal here is measured from the pinned code, never
    /// read back off [`name_field`]:
    /// [fixtures/region-write/cases/stringtobytes.txt](../../../fixtures/region-write/cases/stringtobytes.txt)
    /// carries the pinned `Utils.StringToBytes` itself over the pinned
    /// assembly (`empty`, `trailing-nul`, `embedded-nul`, `utf8`), and this
    /// row's recording carries the ask the pinned handler puts on the wire
    /// for each shape (`name_empty`, `name_trailing_nul`, `name_embedded_nul`,
    /// `name_lone_nul`, `name_two_trailing_nuls`), which the replay compares
    /// byte for byte. A plain append is red on five of the seven rows.
    #[test]
    fn the_name_field_is_the_pins_string_to_bytes() {
        // The empty name and the lone U+0000 both answer the empty array:
        // the helper's two empty returns, the second reached because the
        // counted length shrinks to zero.
        assert_eq!(name_field(""), Vec::<u8>::new());
        assert_eq!(name_field("\0"), Vec::<u8>::new());
        // The trailing U+0000 is not carried by the counted length: three
        // bytes, where appending one NUL to the whole text answers four
        // (`61620000`).
        assert_eq!(name_field("ab\0"), [0x61, 0x62, 0x00]);
        // The embedded U+0000 stops the copy and the allocation's rest keeps
        // its zero: six bytes, where copying past the NUL and appending one
        // answers `616200636400` — the same length with `cd` in the zeros.
        assert_eq!(name_field("ab\0cd"), [0x61, 0x62, 0x00, 0x00, 0x00, 0x00]);
        // Two trailing U+0000: the counted length shrinks by the one the last
        // character takes and not by both, so the field is three bytes and
        // not the two a trim-every-trailing-NUL count would answer.
        assert_eq!(name_field("a\0\0"), [0x61, 0x00, 0x00]);
        // The two shapes the recording's older names carry, where the helper
        // and a plain append agree: the name's bytes and the one NUL.
        assert_eq!(name_field("terrain.raw"), b"terrain.raw\0");
        assert_eq!(name_field("éü"), [0xc3, 0xa9, 0xc3, 0xbc, 0x00]);
    }

    /// The name bound is the *field's*, not the name's. At [`MAX_NAME_BYTES`]
    /// the `Filename` field is exactly 255 bytes, so `Writer::var1`'s one
    /// length byte carries it whole; `var1` clamps the length and drops the
    /// bytes past it (`crates/ferroan-protocol/src/lib.rs` 567-571), so a
    /// bound one byte too high would truncate silently instead of refusing.
    #[test]
    fn the_name_field_fits_the_one_length_byte_at_the_bound() {
        let at_the_bound = "a".repeat(MAX_NAME_BYTES);
        let field = name_field(&at_the_bound);
        assert_eq!(field.len(), 255, "the field is the name plus its NUL");
        assert_eq!(field.last(), Some(&0));

        let mut upload = XferUpload::begin(&at_the_bound, 1000).unwrap();
        let id = upload.xfer_id();
        let ask = upload.request_start_xfer(id);
        assert_eq!(
            ask.xfer_id.filename.len(),
            255,
            "nothing was cut on the way"
        );

        // One byte more does not fit, which is why the bound refuses it, and
        // what the bound is for: a 256-byte field through `Writer::var1` goes
        // out as a length of 255 and the first 255 bytes, so the byte dropped
        // is the NUL and the field arrives with no terminator and nothing
        // reported. That is the silent truncation `MAX_NAME_BYTES` prevents.
        let over = name_field(&"a".repeat(MAX_NAME_BYTES + 1));
        assert_eq!(over.len(), 256);
        let mut writer = ferroan_protocol::Writer::new();
        writer.var1(&over);
        assert_eq!(writer.buf.len(), 256, "one length byte and 255 of the 256");
        assert_eq!(writer.buf[0], 255, "the length the field's one byte holds");
        assert_eq!(writer.buf[255], b'a', "the NUL is the byte the field lost");
        assert!(XferUpload::begin(&"a".repeat(MAX_NAME_BYTES + 1), 1000).is_err());
    }

    /// The abort guard: only the upload's own id ends it
    /// (`EstateManagementModule.cs` 1722-1727).
    #[test]
    fn only_the_own_id_ends_the_upload_on_an_abort() {
        let mut upload = XferUpload::begin("t.raw", 1000).unwrap();
        upload.request_start_xfer(4);
        assert!(!upload.ends_on_abort(5), "another transfer's abort");
        assert!(!upload.ends_on_abort(0), "not the id it was started with");
        assert!(upload.ends_on_abort(4));
        // Before the ask the id is still the pin's initial 0 (56).
        let fresh = XferUpload::begin("t.raw", 1000).unwrap();
        assert!(fresh.ends_on_abort(0));
        assert!(!fresh.ends_on_abort(4));
    }

    /// `Util.GetNextXferID` counts from the pin's own seed (Util.cs 159) and
    /// wraps as C#'s `uint` does. The recording's nineteen asks carry
    /// 5000 to 5018 in case order
    /// ([fixtures/xfer-upload](../../../fixtures/xfer-upload/README.md)).
    #[test]
    fn the_id_source_counts_from_the_pins_seed_and_wraps() {
        // The literal and not [`FIRST_XFER_ID`]: a test that read the constant
        // back would still pass with the seed changed, and the recording's
        // first ask carries 5000 from `Util.cs` 159.
        let mut source = XferIdSource::default();
        assert_eq!(source.next_xfer_id(), 5000);
        assert_eq!(source.next_xfer_id(), 5001);
        let mut top = XferIdSource(u32::MAX);
        assert_eq!(top.next_xfer_id(), u64::from(u32::MAX));
        assert_eq!(top.next_xfer_id(), 0);
    }

    /// The ceiling is the largest figure the pin's own caller can produce, so
    /// it refuses nothing legitimate and still refuses a mis-read setting.
    /// Both numbers come from the pin, not from [`MAX_UPLOAD_BYTES`]:
    /// `Constants.MaximumRegionSize` 4096 (`Constants.cs` 49, clamped at
    /// `RegionInfo.cs` 799-805), 13 bytes a point and the 65536
    /// `MaxTerrainFileSize()` always adds (`EstateManagementModule.cs`
    /// 1801-1802), and the floor of that expression for an ordinary region.
    #[test]
    fn the_ceiling_is_the_largest_figure_the_pins_caller_produces() {
        const BYTES_PER_POINT: i64 = 13;
        const MAXIMUM_REGION_SIZE: i64 = 4096;
        const ALWAYS_ADDED: i64 = 65536;
        let largest = BYTES_PER_POINT * MAXIMUM_REGION_SIZE * MAXIMUM_REGION_SIZE + ALWAYS_ADDED;
        assert_eq!(largest, 218_169_344);
        assert_eq!(MAX_UPLOAD_BYTES, largest);
        assert!(XferUpload::begin("t.raw", largest).is_ok());
        assert!(XferUpload::begin("t.raw", largest + 1).is_err());
        // The floor of the expression, which is what an ordinary region gets.
        let ordinary = (16 * 1024 * 1024) + ALWAYS_ADDED;
        assert_eq!(ordinary, 16_842_752);
        assert!(XferUpload::begin("t.raw", ordinary).is_ok());
    }

    /// The order is the packet's: a packet 1 that arrives before its packet 0
    /// waits, and is taken once 0 has arrived.
    #[test]
    fn an_out_of_order_packet_waits_for_the_one_before_it() {
        let mut upload = XferUpload::begin("t.raw", 1000).unwrap();
        upload.request_start_xfer(1);
        assert_eq!(
            upload.xfer_receive(1, 1, &[3, 4]),
            XferUploadReply::Awaited,
            "ahead of the one expected"
        );
        assert!(matches!(
            upload.xfer_receive(1, 0, &[4, 0, 0, 0, 1, 2]),
            XferUploadReply::Taken { .. }
        ));
        assert!(matches!(
            upload.xfer_receive(1, 1, &[3, 4]),
            XferUploadReply::Taken { .. }
        ));
        assert_eq!(upload.assembled(), &[1, 2, 3, 4]);
    }
}
