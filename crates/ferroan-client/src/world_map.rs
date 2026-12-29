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
//   Source/OpenSim.Region.CoreModules/World/WorldMap/WorldMapModule.cs
//     (RequestMapBlocks 911-984, MapBlocksProcess 986-1054,
//      GetAndSendBlocksInternal 1056-1108, MapBlockFromGridRegion 1110-1140,
//      ClientLoggedOut 330-340)
//   Source/OpenSim.Region.CoreModules/World/WorldMap/MapSearchModule.cs
//     (OnMapNameRequestHandler 96-163, MapBlockFromGridRegion 165-192,
//      AddFinalBlock 194-209)
//   Source/OpenSim.Framework/MapBlockData.cs (33-48)
//   Source/OpenSim.Framework/Util.cs (osUTF8Getbytes 2958-3070)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (SendMapBlock 2119-2240: the reply's field order, the name field and the
//      Size block; HandleMapNameRequest 10700-10707: the name field's decode;
//      SendAlertMessage 3186-3192 and SendAgentAlertMessage 3232-3244: the
//      two alerts the search sends, built by the entity feed's helpers)
//   Source/OpenSim.Services.Interfaces/IGridService.cs (GridRegion 134-500,
//     its dictionary constructor 326-409 and ToKeyValuePairs 411-439)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// OpenMetaverse SimAccess.NonExistent (255) is the pin's own
// UtopiaSkye.OpenMetaverse 1.2.9 assembly, which Directory.Build.props 30 pins.
// The per-agent queue bound and its two readouts, the insertion order that
// stands in for .NET's dictionary enumeration, and the closed-circuit prune are
// new Rust: C# bounds the queue at 150 with no diagnostic and relies on
// `ClientLoggedOut` to drop an agent's queue.
// The name search's queue and its bound, `udp.map-name-queue`, are new Rust
// too: the pin's handler runs on the client's own thread and blocks it on the
// grid call, so no region structure holds a search and none bounds one.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! World-map blocks for `MapBlockRequest` (Low 407) and the map name search
//! of `MapNameRequest` (Low 408).
//!
//! A viewer asking for the map around a point gets one `MapBlockReply` (Low
//! 409) per ten grid regions on the Land category, exactly as `SendMapBlock`
//! queues them. This is not the offline tile the source hop sends for an
//! unknown teleport destination ([`crate::source_hop::offline_map_block`]);
//! that one is a single block with `SimAccess.Down`, no name and no size.
//!
//! `RequestMapBlocks` only queues. One region-wide worker takes one request per
//! agent per pass, asks the grid service for the rectangle and answers, which
//! is what `MapBlocksProcess` does on its own thread (D6): the grid query never
//! runs on a circuit task or on the frame thread.
//!
//! A viewer searching the map by name gets the same reply shape from
//! `MapSearchModule.OnMapNameRequestHandler` (MapSearchModule.cs 96-163): the
//! grid's matches, at most 20, a closing block, and one of the two alerts. The
//! pin runs that handler on the client's own thread and its grid call blocks
//! it; Ferroan's second worker answers the search off the circuit task, through
//! the same per-circuit channel, so the grid query never runs there either.
//!
//! The recording is [fixtures/world-map](../../../fixtures/world-map), written
//! by `cargo xtask world-map generate` from the pinned `WorldMapModule`,
//! `MapSearchModule` and `LLClientView`.

use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use ferroan_diag::{
    Action, Hit, Kind, REGION_MAP_BLOCK_REPLIES, UDP_MAP_BLOCK_QUEUE, UDP_MAP_BLOCK_SPAM,
    UDP_MAP_NAME_QUEUE, hit,
};
use ferroan_protocol::msgs::{MapBlockReply, map_block_reply};
use tokio::sync::{mpsc, watch};
use uuid::Uuid;

/// `Constants.RegionSize` (Constants.cs 46): the divisor of the cell and the
/// multiplier of the rectangle (WorldMapModule.cs 1135-1136 and 1059-1063).
pub const REGION_SIZE: i32 = 256;
/// `SPAMBLOCKTIMEms` (901): an agent past the queue bound is blocked for
/// 30 seconds.
pub const SPAM_BLOCK_TIME: Duration = Duration::from_millis(30_000);
/// `agentq.Count < 150` (975): at most 150 queued requests per agent.
pub const MAX_MAP_BLOCK_QUEUE: usize = 150;
/// `GetRegionsByName(m_stupidScope, mapName, 20)` (MapSearchModule.cs 122):
/// the name search asks the grid for at most 20 regions.
pub const MAX_NAME_SEARCH: usize = 20;
/// Queued name searches the region holds at once. The pin has no queue:
/// `OnMapNameRequestHandler` runs on the client's own thread and its grid
/// call blocks that thread (MapSearchModule.cs 96-163), so one client's
/// searches serialize behind it and no region structure bounds them.
/// Ferroan's grid call must not run on the circuit task, so the search
/// waits on the region's one name worker instead, and this bound is what
/// keeps a slow grid from growing the queue without end; a past-cap search
/// is refused and reports `udp.map-name-queue`.
pub const MAX_MAP_NAME_QUEUE: usize = 64;
/// `mapBlocks.Count >= 10` (1095): ten blocks in one `MapBlockReply`.
pub const BLOCKS_PER_REPLY: usize = 10;
/// `Thread.Sleep(50)` between batches (1099) and between passes (1049).
pub const BATCH_PAUSE: Duration = Duration::from_millis(50);
/// `m_mapBlockRequestEvent.WaitOne(4900)` (994): an idle pass waits this long
/// for a request.
pub const PASS_WAIT: Duration = Duration::from_millis(4_900);
/// `flag & 0x10000` (1070): a single-cell click, the only request that gets a
/// negative answer when the range holds no region.
pub const SINGLE_CELL: u32 = 0x10000;
/// `flag &= 0xffff` (1084): the reply carries the low 16 bits.
pub const FLAG_MASK: u32 = 0xffff;
/// `SimAccess.NonExistent`, the access a missing region answers (1076, 1116).
pub const SIM_ACCESS_NON_EXISTENT: u8 = 255;
/// `Util.osUTF8Getbytes(md.Name, data, pos + 1, 255, true)`
/// (LLClientView.cs 2172): the name field, terminator included.
pub const NAME_FIELD: usize = 255;
/// A size above this turns on the reply's Size block (LLClientView.cs 2135 and
/// 2141).
pub const SIZE_BLOCK_ABOVE: u16 = 256;
/// `LLUDPServer.MAXPAYLOAD` (LLUDPServer.cs 239): one datagram's payload bound,
/// which is what cuts a batch of long-named blocks (LLClientView.cs 2155).
pub(crate) const MAX_PAYLOAD: usize = 1200;
/// What `SendMapBlock` writes before the first block (LLClientView.cs
/// 2147-2152): the 10-byte LLUDP header, the agent id, the flag and the block
/// count. `pos` starts here.
const REPLY_HEADER: usize = 31;
/// What `SendMapBlock` takes off the capacity for every entry while the Size
/// block is on (LLClientView.cs 2178-2179), the pin's own comment reading
/// "2 shorts per entry": per entry, not once per datagram.
const SIZE_OVERHEAD: usize = 4;
/// Wake permits held. One stands in for `m_mapBlockRequestEvent`'s set state,
/// so a request that arrives while a pass runs is not lost.
const WAKE_PERMITS: usize = 1;
/// Replies one circuit may hold. One slot is one request's whole reply set, so
/// this counts requests in flight and not the packets inside one; what bounds a
/// set's size is the grid read's byte bound, [D183](../../../docs/DECISIONS.md).
/// The worker sends to a circuit that has stopped reading; the channel then
/// refuses the set, and the refusal reports `region.map-block-replies` rather
/// than passing silently. The agent's entry goes on the next pass once the
/// circuit's receiver is gone, which is what `ClientLoggedOut` (330-340) stands
/// in for; a circuit that is merely slow keeps its entry and keeps its bound
/// until it reads again.
const REPLY_DEPTH: usize = 16;

/// One grid region row, as `GetAndSendBlocksInternal` reads it (1059-1063 and
/// 1110-1140). `GridRegion`'s dictionary constructor (IGridService.cs 326-409)
/// fills these from the keys `ToKeyValuePairs` (411-439) writes; the parse that
/// reads them back lives in the region's grid client.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MapBlockRow {
    pub region_name: String,
    pub loc_x: i32,
    pub loc_y: i32,
    pub size_x: i32,
    pub size_y: i32,
    pub access: u8,
    pub terrain_image: Uuid,
    pub parcel_image: Uuid,
}

/// The grid service's rectangle query. The four bounds are metres, already
/// multiplied by `Constants.RegionSize` (1059-1063). An empty answer is what
/// `GridServicesConnector.GetRegionRange` returns on a failure (468-473).
pub trait MapBlockSource: Send + Sync + 'static {
    fn range(
        &self,
        scope: Uuid,
        min_x: i32,
        max_x: i32,
        min_y: i32,
        max_y: i32,
    ) -> Pin<Box<dyn Future<Output = Vec<MapBlockRow>> + Send + '_>>;
}

/// The grid service's name search, behind the same shape as
/// [`MapBlockSource`]: `MapSearchModule.OnMapNameRequestHandler` asks
/// `m_gridservice.GetRegionsByName(scope, mapName, 20)` (MapSearchModule.cs
/// 122), and `GridServicesConnector.GetRegionsByName` answers an empty list
/// when the call fails or one row cannot be read (GridServicesConnector.cs
/// 384, 412-417), so a failed search is an empty answer here too and the
/// module turns that into its closing block alone.
pub trait MapNameSource: Send + Sync + 'static {
    fn names(
        &self,
        scope: Uuid,
        name: &str,
        max: usize,
    ) -> Pin<Box<dyn Future<Output = Vec<MapBlockRow>> + Send + '_>>;
}

/// One queued request: `MapBlockRequestData` (959-967) with the client replaced
/// by the agent id its replies go back to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MapBlockRequestData {
    pub min_x: u16,
    pub max_x: u16,
    pub min_y: u16,
    pub max_y: u16,
    pub flags: u32,
}

/// What one `MapBlockRequest` became.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapBlockRequested {
    /// Queued for the worker.
    Queued,
    /// The agent is inside its 30 second block, or the queue is full and the
    /// block now starts. Nothing is sent for it.
    Blocked,
}

/// One queued name search: the name `HandleMapNameRequest` decoded
/// (LLClientView.cs 10700-10707) and the agent flags the reply and the two
/// alerts carry (MapSearchModule.cs 96).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MapNameRequestData {
    pub name: String,
    pub flags: u32,
}

/// What one `MapNameRequest` became.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapNameRequested {
    /// Queued for the name worker.
    Queued,
    /// The region's name queue is full. Nothing is sent for it, and the
    /// refusal reports `udp.map-name-queue`.
    QueueFull,
}

/// The alert one name search made beside its blocks, which the circuit turns
/// into the packet `MapSearchModule` sent: `SendAlertMessage` writes an
/// `AlertMessage` and `SendAgentAlertMessage` an `AgentAlertMessage`, both on
/// the Task category (LLClientView.cs 3186-3192 and 3232-3243).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapSearchAlert {
    /// `SendAlertMessage("Use a search string with at least 3 characters")`
    /// (MapSearchModule.cs 112), the short name's closing alert.
    ShortName,
    /// `SendAgentAlertMessage("No regions found with that name.", true)`
    /// (159), the modal alert a `flags == 2` search with no match sends.
    NoMatches,
}

/// `SendAlertMessage`'s text for the short name (MapSearchModule.cs 112).
pub const SHORT_NAME_ALERT: &str = "Use a search string with at least 3 characters";
/// `SendAgentAlertMessage`'s text for an empty search (159).
pub const NO_MATCHES_ALERT: &str = "No regions found with that name.";

/// The replies one request made, for one circuit: the `MapBlockReply`
/// datagrams `SendMapBlock` wrote on the Land category, and — for a name
/// search only — the alert(s) `SendAlertMessage` or `SendAgentAlertMessage`
/// wrote on the Task category after them.
pub struct Replies {
    pub agent: Uuid,
    pub messages: Vec<MapBlockReply>,
    pub alerts: Vec<MapSearchAlert>,
}

/// `MapBlockFromGridRegion` (1110-1140). A null row answers `NonExistent` and
/// the zero id and leaves the rest of the block alone; a row answers its access,
/// the image its flag names, its name, the cell and the region's own sizes.
/// `RegionFlags`, `WaterHeight` and `Agents` are never written, so they stay at
/// zero as `MapBlockData`'s fields do.
///
/// The two cell casts and the two size casts are C#'s unchecked `(ushort)`
/// conversions (1135-1138): a negative position or a size past 65535 keeps its
/// low 16 bits, which is what the fixture's `negative-loc` row records.
pub fn map_block_from_grid_region(row: Option<&MapBlockRow>, flag: u32) -> map_block_reply::Data {
    let Some(row) = row else {
        return map_block_reply::Data {
            access: SIM_ACCESS_NON_EXISTENT,
            map_image_id: Uuid::nil(),
            ..Default::default()
        };
    };
    map_block_reply::Data {
        x: cell(row.loc_x),
        y: cell(row.loc_y),
        name: name_field(&row.region_name, NAME_FIELD),
        access: row.access,
        region_flags: 0,
        water_height: 0,
        agents: 0,
        map_image_id: match flag {
            0 => row.terrain_image,
            2 => row.parcel_image,
            _ => Uuid::nil(),
        },
    }
}

/// The region's own size pair for one block, `MapBlockData.SizeX` and
/// `SizeY` (1137-1138). `SendMapBlock` collects these into the reply's Size
/// block, and writes that block only when one of them is above 256.
pub fn map_block_size(row: Option<&MapBlockRow>) -> map_block_reply::Size {
    let Some(row) = row else {
        return map_block_reply::Size::default();
    };
    map_block_reply::Size {
        size_x: short(row.size_x),
        size_y: short(row.size_y),
    }
}

/// `(ushort)(value / Constants.RegionSize)` (1135-1136).
fn cell(value: i32) -> u16 {
    (value / REGION_SIZE) as u16
}

/// `(ushort)value` (1137-1138).
fn short(value: i32) -> u16 {
    value as u16
}

/// `Util.osUTF8Getbytes` with a terminator and a destination of
/// `max_with_nul` bytes (Util.cs 2991-3070), code unit for code unit:
///
/// * `dstlen = maxdstlen - 1` and `srclen = min(srclength, dstlen)`, so at most
///   `dstlen` UTF-16 code units are read (2993-2994).
/// * A code unit at or below `0x7f` writes one byte; below `0x800` writes two
///   and stops when one byte of room is left; `0xD800..0xE000` is a surrogate
///   pair, and an unpaired half is skipped without writing (3007-3050).
/// * Anything else writes three bytes and stops when two bytes of room are left.
/// * The returned length is the bytes written, plus one for a NUL when the
///   result is nonempty and does not already end in one (3062-3067). An empty
///   name is an empty field with no terminator (2976-2977).
///
/// A Rust `str` holds no unpaired surrogate, so the two `continue` paths that
/// discard one are unreachable here; the pair path is kept because a well-formed
/// astral character reaches it as two code units.
pub(crate) fn name_field(text: &str, max_with_nul: usize) -> Vec<u8> {
    if text.is_empty() || max_with_nul == 0 {
        return Vec::new();
    }
    let dst_len = max_with_nul - 1;
    // `srclen = srclength >= dstlen ? dstlen : srclength`, in code units.
    let units: Vec<u16> = text.encode_utf16().take(dst_len).collect();
    let mut out: Vec<u8> = Vec::new();
    let mut index = 0;
    while index < units.len() && out.len() < dst_len {
        let unit = units[index];
        index += 1;
        if unit <= 0x7f {
            out.push(unit as u8);
            continue;
        }
        if unit < 0x800 {
            if out.len() + 1 >= dst_len {
                break;
            }
            out.push(0xC0 | (unit >> 6) as u8);
            out.push(0x80 | (unit & 0x3f) as u8);
            continue;
        }
        if (0xD800..0xE000).contains(&unit) {
            if unit >= 0xDC00 {
                // A low surrogate on its own is ignored (3027).
                continue;
            }
            if index >= units.len() || out.len() + 3 >= dst_len {
                break;
            }
            let high = u32::from(unit);
            let low = units[index];
            index += 1;
            if !(0xDC00..=0xDFFF).contains(&low) {
                // Not a pair after all: both units are dropped (3036-3037).
                continue;
            }
            let point = (high << 10) + u32::from(low) - 0x35fdc00;
            out.push(0xF0 | (point >> 18) as u8);
            out.push(0x80 | ((point >> 12) & 0x3f) as u8);
            out.push(0x80 | ((point >> 6) & 0x3f) as u8);
            out.push(0x80 | (point & 0x3f) as u8);
            continue;
        }
        if out.len() + 2 >= dst_len {
            break;
        }
        out.push(0xE0 | (unit >> 12) as u8);
        out.push(0x80 | ((unit >> 6) & 0x3f) as u8);
        out.push(0x80 | (unit & 0x3f) as u8);
    }
    if out.is_empty() {
        return Vec::new();
    }
    if out.last().is_some_and(|byte| *byte != 0) {
        out.push(0);
    }
    out
}

/// `GetAndSendBlocksInternal` (1056-1108): the replies one request makes. An
/// empty range answers one `NonExistent` block only for a single-cell click
/// that asked for it (1068-1081); otherwise every region in the rectangle gets
/// a block, ten to a `SendMapBlock` call with the batch pause between them, and
/// a call whose blocks would pass `MAXPAYLOAD` becomes several datagrams.
///
/// The pin sends each batch as it finishes it and holds one; this returns the
/// whole set, because the channel it travels on refuses a batch a circuit has
/// not read and blocking the one worker on a viewer that stopped reading would
/// stall every other agent's map requests. The row count comes from outside and
/// is bounded before use by the grid read's byte bound, not by a cap of its
/// own; [D183](../../../docs/DECISIONS.md) records the measurement and why.
pub async fn replies_for(
    source: &(dyn MapBlockSource + Send + Sync),
    scope: Uuid,
    agent: Uuid,
    request: &MapBlockRequestData,
) -> Vec<MapBlockReply> {
    let rows = source
        .range(
            scope,
            i32::from(request.min_x) * REGION_SIZE,
            i32::from(request.max_x) * REGION_SIZE,
            i32::from(request.min_y) * REGION_SIZE,
            i32::from(request.max_y) * REGION_SIZE,
        )
        .await;

    if rows.is_empty() {
        // Only send a negative answer for a single region request corresponding
        // to a click on the map. Current viewers keep displaying "loading.."
        // without this (1065-1067).
        if request.flags & SINGLE_CELL != 0
            && request.min_x == request.max_x
            && request.min_y == request.max_y
        {
            return reply(
                agent,
                request.flags & FLAG_MASK,
                vec![(
                    map_block_reply::Data {
                        x: request.min_x,
                        y: request.min_y,
                        access: SIM_ACCESS_NON_EXISTENT,
                        map_image_id: Uuid::nil(),
                        ..Default::default()
                    },
                    map_block_reply::Size::default(),
                )],
            );
        }
        return Vec::new();
    }

    let flag = request.flags & FLAG_MASK;
    let mut replies = Vec::new();
    let mut batch: Vec<(map_block_reply::Data, map_block_reply::Size)> = Vec::new();
    for row in &rows {
        let row = Some(row);
        batch.push((map_block_from_grid_region(row, flag), map_block_size(row)));
        if batch.len() >= BLOCKS_PER_REPLY {
            replies.extend(reply(agent, flag, std::mem::take(&mut batch)));
            tokio::time::sleep(BATCH_PAUSE).await;
        }
    }
    if !batch.is_empty() {
        replies.extend(reply(agent, flag, batch));
    }
    replies
}

/// `AddFinalBlock` (MapSearchModule.cs 194-209): the block that closes a
/// search result. `NonExistent` access, the zero image id, the searched name
/// itself, and the zero cell. `SizeX` and `SizeY` are never written, so they
/// stay at zero as `MapBlockData`'s fields do and the reply carries no Size
/// block for it.
fn final_block(name: &str) -> map_block_reply::Data {
    map_block_reply::Data {
        x: 0,
        y: 0,
        name: name_field(name, NAME_FIELD),
        access: SIM_ACCESS_NON_EXISTENT,
        region_flags: 0,
        water_height: 0,
        agents: 0,
        map_image_id: Uuid::nil(),
    }
}

/// `OnMapNameRequestHandler` (MapSearchModule.cs 96-163): the replies one
/// name search makes. A name shorter than three characters, or shorter than
/// four when it ends in `#`, answers the closing block and the alert alone
/// (104-113) and never asks the grid. Any other name asks for at most
/// [`MAX_NAME_SEARCH`] regions (122) and answers one block per match plus
/// the closing block (129-151); the block's name is the searched name itself
/// when the name carries one of `. ! + | : %` (118-119), the flags are exactly
/// 2 and the search returned a single match (140-141). A `flags == 2` search
/// with no match answers the modal alert beside the closing block (156-160).
///
/// The flags go to `SendMapBlock` unmasked, unlike the block path's
/// `flags &= 0xffff` (WorldMapModule.cs 1084): `MapSearchModule` never masks
/// them (111 and 151).
///
/// The C# handler runs on the client's own thread, so its grid call blocks
/// that thread and its `!remoteClient.IsActive` test (124-125) re-reads the
/// client after the call. The worker here answers through the circuit's
/// channel, and a closed channel is the stand-in: the search is answered to
/// nobody and nothing is reported, which is what the pin's early return does.
///
/// The pin's `try`/`catch { }` (101 and 162) swallows anything the handler
/// throws. With the region's real connector nothing reaches it: the connector
/// answers an empty list instead (GridServicesConnector.cs 403-417), which is
/// the zero-match answer above, and [`MapNameSource`] is that answer's shape.
pub async fn name_replies_for(
    source: &(dyn MapNameSource + Send + Sync),
    scope: Uuid,
    agent: Uuid,
    request: &MapNameRequestData,
) -> Replies {
    // `mapName.Length < 3 || (mapName.EndsWith("#") && mapName.Length < 4)`
    // (104). `Length` counts UTF-16 code units, so an astral character is
    // two of them: "🦊" is short and "🦊🦊" is not, while a byte count would
    // call the first long. The pin's `EndsWith` is the culture-sensitive
    // overload and this is the ordinal one; the recording ran under en-US,
    // the culture the oracle's runner sets, where the two agree for `#`.
    let units = request.name.encode_utf16().count();
    if units < 3 || (request.name.ends_with('#') && units < 4) {
        // final block, closing the search result (106-107), and the alert
        // (112). The flags are agent flags sent from the viewer; they have
        // different values depending on different viewers (109-110).
        return Replies {
            agent,
            messages: reply(
                agent,
                request.flags,
                vec![(final_block(&request.name), map_block_reply::Size::default())],
            ),
            alerts: vec![MapSearchAlert::ShortName],
        };
    }

    let map_name_orig = &request.name; // 117
    // `mapName.IndexOfAny(new char[] {'.', '!','+','|',':','%'})` (118).
    let need_original_name = request
        .name
        .chars()
        .any(|character| matches!(character, '.' | '!' | '+' | '|' | ':' | '%'));

    // try to fetch from GridServer (121)
    let rows = source.names(scope, map_name_orig, MAX_NAME_SEARCH).await;

    let mut blocks = Vec::new();
    // `regionInfos != null && regionInfos.Count > 0` (130). A Rust `Vec`
    // cannot be the null the pin's connector never answers either: both the
    // null and the empty list reach the closing block and the alert below.
    for info in &rows {
        // The pin builds a second `MapBlockData` here and discards it
        // (134-136, `data.Agents = 0; data.Access = info.Access;`), so
        // nothing observable hangs on it.
        let mut block = map_block_from_grid_region(Some(info), request.flags);
        if need_original_name && request.flags == 2 && rows.len() == 1 {
            block.name = name_field(map_name_orig, NAME_FIELD);
        }
        blocks.push((block, map_block_size(Some(info))));
    }

    // final block, closing the search result (146-147)
    blocks.push((final_block(map_name_orig), map_block_reply::Size::default()));

    let messages = reply(agent, request.flags, blocks);

    // send extra user messages for V3, because the UI is very confusing
    // while we don't fix the hard-coded urls (153-155)
    let alerts = if request.flags == 2 && rows.is_empty() {
        vec![MapSearchAlert::NoMatches]
    } else {
        Vec::new()
    };
    Replies {
        agent,
        messages,
        alerts,
    }
}

/// One `MapBlockReply` per datagram `SendMapBlock` writes for this batch.
///
/// `needSizes` is decided over the whole batch before any of it is written
/// (LLClientView.cs 2121-2141), so one size above 256 writes every block's pair
/// and no size writes the Size block at all (2222-2239). Then each block is
/// written in turn and the running position compared with the payload capacity
/// (2155-2220): a datagram arms at `MAXPAYLOAD` less its header, and while the
/// Size block is on every entry written takes its own four Size bytes off that
/// arm (2178-2179), so the block that crossed the room left by its own entry's
/// reserve is cut and starts the next datagram, whose arm re-charges the
/// carried entry's four (2213-2216). A viewer asking for ten long-named
/// regions therefore gets several replies, not one.
fn reply(
    agent: Uuid,
    flags: u32,
    blocks: Vec<(map_block_reply::Data, map_block_reply::Size)>,
) -> Vec<MapBlockReply> {
    let need_sizes = blocks
        .iter()
        .any(|(_, extent)| extent.size_x > SIZE_BLOCK_ABOVE || extent.size_y > SIZE_BLOCK_ABOVE);
    let mut replies = Vec::new();
    let mut data: Vec<map_block_reply::Data> = Vec::new();
    let mut size: Vec<map_block_reply::Size> = Vec::new();
    let mut pos = REPLY_HEADER;
    // The pin arms a datagram at `MAXPAYLOAD - pos` and takes nothing off it
    // yet (2155): the Size block's reserve is per entry, charged as each block
    // is written (2178-2179), so the arm carries no four of its own.
    let mut capacity = MAX_PAYLOAD.saturating_sub(pos);
    for (block, extent) in blocks {
        let last = pos;
        pos += block_bytes(&block);
        if need_sizes {
            capacity = capacity.saturating_sub(SIZE_OVERHEAD);
        }
        if pos < capacity {
            data.push(block);
            size.push(extent);
            continue;
        }
        // The block that crossed belongs to the next datagram (2184-2219). C#
        // sends the cut packet even with nothing in it; one block is at most
        // 283 bytes against a capacity of 1165, so that packet cannot happen.
        if !data.is_empty() {
            replies.push(message(agent, flags, data, size, need_sizes));
            data = Vec::new();
            size = Vec::new();
        }
        let carried = pos - last;
        data.push(block);
        size.push(extent);
        pos = carried + REPLY_HEADER;
        capacity = capacity_for(pos, need_sizes);
    }
    if !data.is_empty() {
        replies.push(message(agent, flags, data, size, need_sizes));
    }
    replies
}

/// One datagram's worth of blocks. The Size block is written only when the
/// whole batch asked for it, and then for every block in this packet.
fn message(
    agent: Uuid,
    flags: u32,
    data: Vec<map_block_reply::Data>,
    size: Vec<map_block_reply::Size>,
    need_sizes: bool,
) -> MapBlockReply {
    MapBlockReply {
        agent_data: map_block_reply::AgentData {
            agent_id: agent,
            flags,
        },
        data,
        size: if need_sizes { size } else { Vec::new() },
        omitted_trailing_blocks: 0,
    }
}

/// The capacity a cut datagram re-arms at (LLClientView.cs 2213-2216):
/// `MAXPAYLOAD` less the carried entry's new position, less the carried
/// entry's own four Size bytes when the batch asked for them. The first
/// datagram arms without that four — the pin charges the entry's reserve as
/// it writes the block (2155 and 2178-2179) — so this is the re-arm, not
/// the arm.
fn capacity_for(pos: usize, need_sizes: bool) -> usize {
    let room = MAX_PAYLOAD.saturating_sub(pos);
    if need_sizes {
        room.saturating_sub(SIZE_OVERHEAD)
    } else {
        room
    }
}

/// One block's bytes on the wire (LLClientView.cs 2164-2176): X and Y, the
/// length byte and the name it counts, Access, RegionFlags, WaterHeight,
/// Agents, and the image id.
fn block_bytes(block: &map_block_reply::Data) -> usize {
    2 + 2 + 1 + block.name.len() + 1 + 4 + 1 + 1 + 16
}

struct Agent {
    queue: VecDeque<MapBlockRequestData>,
    /// The circuit's reply channel. Absent, or closed because the circuit's
    /// receiver is gone, removes the agent on the next pass. A channel that is
    /// full but open removes nothing: the reply set is refused and reported.
    replies: Option<mpsc::Sender<Replies>>,
}

/// One queued name search. The sender rides the job rather than an agent
/// entry, because the block pass retires entries whose queue has drained and
/// a name search never enrolls one.
struct NameJob {
    agent: Uuid,
    sender: mpsc::Sender<Replies>,
    request: MapNameRequestData,
}

struct State {
    /// Agents with a queue, in insertion order.
    order: VecDeque<Uuid>,
    /// Blocked agents, in insertion order. The slow expire pass examines the
    /// first one only, as .NET's `Dictionary<UUID, double>` enumeration does.
    blocked_order: VecDeque<Uuid>,
    agents: HashMap<Uuid, Agent>,
    blocked: HashMap<Uuid, Instant>,
    /// Queued name searches, region-wide, in arrival order. Bounded by
    /// [`MAX_MAP_NAME_QUEUE`] at the door; the pin has no counterpart, its
    /// handler running on each client's own thread.
    names: VecDeque<NameJob>,
}

struct Inner {
    state: Mutex<State>,
    wake: mpsc::Sender<()>,
    name_wake: mpsc::Sender<()>,
    /// `true` once the worker is to end. The worker holds its own reference to
    /// this state, so a map that is dropped without ever being installed would
    /// otherwise leave its worker running for the life of the process.
    stop: watch::Sender<bool>,
    source: Arc<dyn MapBlockSource>,
    names: Arc<dyn MapNameSource>,
    scope: Uuid,
    /// `Scene.RegionInfo.RegionName`, the name `HandleMapNameRequest`
    /// (LLClientView.cs 10700-10707) puts in place of an empty search field.
    region_name: String,
}

/// The region's world map: one queue per agent, the 30 second spam block, and
/// the worker that answers them. Clones share all three. A map that is never
/// installed has its worker ended where it is discarded, because the worker
/// holds its own reference to the shared state and dropping the map does not
/// stop it.
#[derive(Clone)]
pub struct WorldMap {
    inner: Arc<Inner>,
}

impl WorldMap {
    /// Start the worker on the current tokio runtime, as `RegionNames::start`
    /// does for the name lookups. The worker runs until [`Self::stop`] ends
    /// it: dropping the map does not, because the worker holds its own
    /// reference to the shared state.
    pub fn start(
        source: Arc<dyn MapBlockSource>,
        names: Arc<dyn MapNameSource>,
        scope: Uuid,
        region_name: String,
    ) -> Self {
        let (wake, rx) = mpsc::channel(WAKE_PERMITS);
        let (name_wake, name_rx) = mpsc::channel(WAKE_PERMITS);
        let (stop, stop_rx) = watch::channel(false);
        let inner = Arc::new(Inner {
            state: Mutex::new(State {
                order: VecDeque::new(),
                blocked_order: VecDeque::new(),
                agents: HashMap::new(),
                blocked: HashMap::new(),
                names: VecDeque::new(),
            }),
            wake,
            name_wake,
            stop,
            source,
            names,
            scope,
            region_name,
        });
        // Two workers, because the pin has two execution contexts for the two
        // surfaces: the block worker is `MapBlocksProcess`'s own thread
        // (WorldMapModule.cs 986-1050), and a name search runs on the client's
        // own thread inside `OnMapNameRequestHandler` (MapSearchModule.cs
        // 96-163). Neither stalls the other's queue here, as neither stalls
        // the other's there.
        tokio::spawn(serve(Arc::clone(&inner), rx, stop_rx.clone()));
        tokio::spawn(serve_names(Arc::clone(&inner), name_rx, stop_rx));
        Self { inner }
    }

    /// End this map's worker. A watch send cannot block and cannot fail while
    /// the worker holds the state the sender lives in, so the result is
    /// discarded.
    pub(crate) fn stop(&self) {
        let _ = self.inner.stop.send(true);
    }

    /// Called on the map an install is discarding because `kept` holds the
    /// slot: end this map's worker, unless `kept` is a clone of this same map
    /// sharing the one worker the slot serves, which the discard leaves
    /// running.
    pub(crate) fn displaced(&self, kept: &WorldMap) {
        if !Arc::ptr_eq(&self.inner, &kept.inner) {
            self.stop();
        }
    }

    /// The agent's queue and reply channel. A queue an earlier circuit left
    /// stays, as C#'s does until `ClientLoggedOut`; the channel is replaced,
    /// because the circuit that held it has gone.
    pub fn attach(&self, agent: Uuid, replies: mpsc::Sender<Replies>) {
        let mut state = lock(&self.inner.state);
        enrolled(&mut state, agent).replies = Some(replies);
    }

    /// `RequestMapBlocks` (911-984). A blocked agent's request is dropped, and
    /// an agent whose block has expired and whose queue has drained is
    /// released. Past the queue bound the agent is blocked for
    /// [`SPAM_BLOCK_TIME`] instead (979).
    pub fn request(&self, agent: Uuid, request: MapBlockRequestData) -> MapBlockRequested {
        let now = Instant::now();
        let admitted = {
            let mut state = lock(&self.inner.state);
            admit(&mut state, agent, request, now)
        };
        self.announced(agent, admitted, now)
    }

    /// `RequestMapBlocks` for an attached circuit: the agent is re-enrolled
    /// with the circuit's channel and the request is queued inside the one
    /// critical section. The pin does both under its one lock (919-983) and
    /// carries the client on the request itself (959-966); splitting the two
    /// acquisitions opens a window in which a pass retires the agent's entry
    /// as an empty-queue one (1017-1018), the re-enrolled entry carries no
    /// sender, and the next pass drops the queued request without a grid call
    /// or a readout — the map click answered with nothing.
    pub fn request_with_sender(
        &self,
        agent: Uuid,
        replies: mpsc::Sender<Replies>,
        request: MapBlockRequestData,
    ) -> MapBlockRequested {
        let now = Instant::now();
        let admitted = {
            let mut state = lock(&self.inner.state);
            enrolled(&mut state, agent).replies = Some(replies);
            admit(&mut state, agent, request, now)
        };
        self.announced(agent, admitted, now)
    }

    /// `HandleMapNameRequest` (LLClientView.cs 10700-10707) into
    /// `OnMapNameRequestHandler` (MapSearchModule.cs 96-163): the viewer's
    /// name field bytes and the flags, queued for the region's name worker.
    /// The pin runs the handler on the client's own thread; the grid call
    /// must not run on the circuit task here, so the search waits on the
    /// queue and the worker answers. The agent's entry is not enrolled — the
    /// job carries the circuit's channel itself, because the block pass
    /// retires entries whose queue has drained.
    pub fn request_name(
        &self,
        agent: Uuid,
        replies: mpsc::Sender<Replies>,
        field: &[u8],
        flags: u32,
    ) -> MapNameRequested {
        let name = search_name(&self.inner.region_name, field);
        {
            let mut state = lock(&self.inner.state);
            if state.names.len() >= MAX_MAP_NAME_QUEUE {
                report(
                    UDP_MAP_NAME_QUEUE,
                    MAX_MAP_NAME_QUEUE as u64,
                    (MAX_MAP_NAME_QUEUE + 1) as u64,
                    agent,
                    "MapNameRequest",
                );
                return MapNameRequested::QueueFull;
            }
            state.names.push_back(NameJob {
                agent,
                sender: replies,
                request: MapNameRequestData { name, flags },
            });
        }
        // The block worker's event `Set()` (982) has no counterpart here —
        // the pin's handler is called, not queued — but the same lost-wake
        // reasoning holds: a permit held stands for an arrival the idle wait
        // has not consumed, and every pass re-reads the queue after it.
        let _ = self.inner.name_wake.try_send(());
        MapNameRequested::Queued
    }

    /// The wake and the two readouts one `admit` decision carries: the event
    /// `Set()` (982), and the two refusals that report their own id (979, and
    /// the block a past-cap request starts).
    fn announced(&self, agent: Uuid, admitted: Admitted, now: Instant) -> MapBlockRequested {
        match admitted {
            Admitted::Queued => {
                // `m_mapBlockRequestEvent.Set()` (982).
                let _ = self.inner.wake.try_send(());
                MapBlockRequested::Queued
            }
            Admitted::SpamBlocked(until) => {
                report(
                    UDP_MAP_BLOCK_SPAM,
                    SPAM_BLOCK_TIME.as_millis() as u64,
                    until.saturating_duration_since(now).as_millis() as u64,
                    agent,
                    "MapBlockRequest",
                );
                MapBlockRequested::Blocked
            }
            Admitted::QueueFull => {
                report(
                    UDP_MAP_BLOCK_QUEUE,
                    MAX_MAP_BLOCK_QUEUE as u64,
                    (MAX_MAP_BLOCK_QUEUE + 1) as u64,
                    agent,
                    "MapBlockRequest",
                );
                MapBlockRequested::Blocked
            }
        }
    }
}

/// What one [`RequestMapBlocks`](WorldMap::request) call decided. Split out of
/// it so a test can move the clock instead of waiting out the 30 seconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Admitted {
    Queued,
    /// The agent was blocked and this request did not release it (921-932).
    SpamBlocked(Instant),
    /// The queue was full, so the agent is blocked from now (979-981).
    QueueFull,
}

fn admit(state: &mut State, agent: Uuid, request: MapBlockRequestData, now: Instant) -> Admitted {
    if let Some(&until) = state.blocked.get(&agent) {
        if until < now && drained(state, agent) {
            // "RequestMapBlocks release spammer" (923-929).
            release(state, agent);
        } else {
            return Admitted::SpamBlocked(until);
        }
    } else if let Some(first) = state.blocked_order.front().copied()
        && state.blocked.get(&first).is_some_and(|until| *until < now)
        && drained(state, first)
    {
        // "ugly slow expire spammers" (936-953). The loop breaks after the
        // first key it examines, so at most one blocked agent is released per
        // request, and only when that one is first.
        release(state, first);
    }

    let agent_state = enrolled(state, agent);
    if agent_state.queue.len() < MAX_MAP_BLOCK_QUEUE {
        agent_state.queue.push_back(request);
        return Admitted::Queued;
    }
    // 979 assigns unconditionally; the test keeps the enumeration order free of
    // a second entry for an agent already blocked.
    if state.blocked.insert(agent, now + SPAM_BLOCK_TIME).is_none() {
        state.blocked_order.push_back(agent);
    }
    Admitted::QueueFull
}

/// The agent's entry, and its place in the enumeration order. C# keeps both in
/// one `Dictionary<UUID, Queue<MapBlockRequestData>>` (970-974), so an agent
/// that asks without ever having been attached is still enumerated by the next
/// pass; the insertion order stands in for .NET's, which is insertion order
/// until something is removed.
fn enrolled(state: &mut State, agent: Uuid) -> &mut Agent {
    if !state.agents.contains_key(&agent) {
        state.order.push_back(agent);
    }
    state.agents.entry(agent).or_insert_with(|| Agent {
        queue: VecDeque::new(),
        replies: None,
    })
}

fn drained(state: &State, agent: Uuid) -> bool {
    state
        .agents
        .get(&agent)
        .is_none_or(|agent| agent.queue.is_empty())
}

fn release(state: &mut State, agent: Uuid) {
    state.blocked.remove(&agent);
    state.blocked_order.retain(|kept| kept != &agent);
}

impl State {
    /// One pass of `MapBlocksProcess` (992-1050): one request per agent, in
    /// order, and the pass retires every agent it does not dequeue for. The
    /// pin removes an agent twice over: when its queue has drained (1017-1018,
    /// removed at 1030-1031), whether or not its circuit is open, and when its
    /// client logs out (`ClientLoggedOut` 330-340, which takes
    /// `m_mapBlockRequests` with it). A circuit whose receiver is gone is the
    /// second, so its queue goes with it on that pass rather than after it.
    fn drain_pass(&mut self) -> Vec<(Uuid, MapBlockRequestData)> {
        let mut run = Vec::new();
        let mut remove = Vec::new();
        for agent in self.order.clone() {
            let Some(agent_state) = self.agents.get_mut(&agent) else {
                remove.push(agent);
                continue;
            };
            // Before the queue and not after it. Popping first would spend one
            // grid range call and one refused send on every request the agent
            // still holds, up to the 150 the queue admits, all serialised on
            // this one worker, before the closed receiver was ever looked at.
            if agent_state
                .replies
                .as_ref()
                .is_none_or(|sender| sender.is_closed())
            {
                remove.push(agent);
                continue;
            }
            if let Some(request) = agent_state.queue.pop_front() {
                run.push((agent, request));
            } else {
                // The pin's `toRemove` takes every agent whose queue is empty,
                // circuit open or not (1017-1018, removed at 1030-1031), so the
                // entry cycles with the requests: an agent that asks again is
                // enrolled at the end afresh, as a re-added dictionary key is.
                remove.push(agent);
            }
        }
        for agent in remove {
            self.agents.remove(&agent);
            // Not `release`: `ClientLoggedOut` (330-340) removes the agent from
            // `m_rootAgents` and `m_mapBlockRequests` and leaves `spamBlocked`
            // alone, so an agent that logs out inside its block is still blocked
            // when it logs back in. The block is released by a later request,
            // which is the only thing the pin releases it with.
            self.order.retain(|kept| kept != &agent);
        }
        run
    }
}

async fn serve(inner: Arc<Inner>, mut wake: mpsc::Receiver<()>, mut stop: watch::Receiver<bool>) {
    loop {
        if *stop.borrow_and_update() {
            // A discarded map's worker ends here instead of running for the
            // life of the process holding state nothing reads.
            return;
        }
        let run = lock(&inner.state).drain_pass();
        if run.is_empty() {
            // `WaitOne(4900)` on a reset event: an idle pass waits for a
            // request, and the wait ends on its own so a lost wake cannot
            // strand a queue. A stop ends the wait at once instead.
            tokio::select! {
                _ = tokio::time::sleep(PASS_WAIT) => {}
                _ = wake.recv() => {}
                changed = stop.changed() => {
                    if changed.is_err() {
                        // The sender lives in the state this worker holds a
                        // reference to, so this cannot happen; end rather
                        // than spin on a channel that cannot change again.
                        return;
                    }
                }
            }
            continue;
        }
        for (agent, request) in run {
            let messages = replies_for(inner.source.as_ref(), inner.scope, agent, &request).await;
            if messages.is_empty() {
                continue;
            }
            let sender = lock(&inner.state)
                .agents
                .get(&agent)
                .and_then(|agent_state| agent_state.replies.clone());
            if let Some(sender) = sender {
                // A reply set the channel refused is a bound this crate put on
                // it, so it reports rather than passing silently. The entry goes
                // on the next pass only once the circuit's receiver is gone; a
                // circuit that is merely slow keeps its entry, and keeps being
                // reported against, until it reads again.
                if let Err(mpsc::error::TrySendError::Full(_)) = sender.try_send(Replies {
                    agent,
                    messages,
                    alerts: Vec::new(),
                }) {
                    drop_report(
                        REGION_MAP_BLOCK_REPLIES,
                        REPLY_DEPTH as u64,
                        (REPLY_DEPTH + 1) as u64,
                        agent,
                    );
                }
            }
        }
        tokio::time::sleep(BATCH_PAUSE).await;
    }
}

fn report(id: &'static str, configured: u64, observed: u64, agent: Uuid, route: &'static str) {
    let agent = agent.to_string();
    hit(&Hit {
        id,
        kind: Kind::Hard,
        configured,
        observed,
        action: Action::Refuse,
        route,
        agent_id: Some(&agent),
    });
}

/// The region's name worker: `OnMapNameRequestHandler`'s half that waits on
/// no thread in the pin. The pin calls the handler from the client's own
/// packet loop, so a search runs as it arrives and a slow grid blocks that
/// one client; Ferroan's circuit task must not run the grid call, so the
/// search waits on this queue and the worker answers one at a time. A closed
/// channel is the `!remoteClient.IsActive` early return (124-125) with one
/// difference the pin does not have: the check comes before the grid call,
/// so the worker does not pay for a call whose answer reaches nobody, where
/// the pin's re-read follows its call. The search is answered to nobody and
/// nothing is reported, as the pin's return reports nothing.
async fn serve_names(
    inner: Arc<Inner>,
    mut wake: mpsc::Receiver<()>,
    mut stop: watch::Receiver<bool>,
) {
    loop {
        if *stop.borrow_and_update() {
            return;
        }
        let jobs: Vec<NameJob> = lock(&inner.state).names.drain(..).collect();
        if jobs.is_empty() {
            tokio::select! {
                _ = tokio::time::sleep(PASS_WAIT) => {}
                _ = wake.recv() => {}
                changed = stop.changed() => {
                    if changed.is_err() {
                        return;
                    }
                }
            }
            continue;
        }
        for job in jobs {
            if job.sender.is_closed() {
                continue;
            }
            let replies =
                name_replies_for(inner.names.as_ref(), inner.scope, job.agent, &job.request).await;
            // The reply set shares the block path's channel and its bound:
            // one finished search is one `MapBlockReply` set the circuit
            // holds, reported against `region.map-block-replies` when the
            // circuit has stopped reading.
            if let Err(mpsc::error::TrySendError::Full(_)) = job.sender.try_send(replies) {
                drop_report(
                    REGION_MAP_BLOCK_REPLIES,
                    REPLY_DEPTH as u64,
                    (REPLY_DEPTH + 1) as u64,
                    job.agent,
                );
            }
        }
    }
}

/// `HandleMapNameRequest` (LLClientView.cs 10700-10707): an empty name field
/// is the region's own name, and any other field loses its last byte — the
/// viewer's terminator, whether it is a NUL or not — before
/// `Util.UTF8.GetString` decodes it, replacing invalid bytes. A packet's
/// field is at most 255 bytes (`Variable 1`), so a search never exceeds 254;
/// the clamp holds callers that did not come from a packet to the same shape.
fn search_name(region_name: &str, field: &[u8]) -> String {
    if field.is_empty() {
        return region_name.to_owned();
    }
    let end = field.len().min(255) - 1;
    String::from_utf8_lossy(&field[..end]).into_owned()
}

/// A finished reply the circuit's channel refused. Nothing is answered for it,
/// so the readout is a drop and not a refusal.
fn drop_report(id: &'static str, configured: u64, observed: u64, agent: Uuid) {
    let agent = agent.to_string();
    hit(&Hit {
        id,
        kind: Kind::Hard,
        configured,
        observed,
        action: Action::Drop,
        route: "MapBlockReply",
        agent_id: Some(&agent),
    });
}

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    // A panic while the lock is held leaves the state usable: every field is
    // plain data and no invariant spans two agents.
    state.lock().unwrap_or_else(|poison| poison.into_inner())
}

/// A circuit's hold on the region's world map: the agent it answers for and
/// the channel its replies arrive on. The sender half is kept beside the
/// receiver, because a pass retires an agent whose queue has drained (as the
/// pin's `toRemove` retires a drained key, 1017-1018) and the pin's next
/// `RequestMapBlocks` re-registers the agent with its client (970-974): the
/// sender has to survive that retirement or the reply is fetched and dropped.
pub struct CircuitWorldMap {
    world: WorldMap,
    agent: Uuid,
    sender: mpsc::Sender<Replies>,
    replies: mpsc::Receiver<Replies>,
}

impl CircuitWorldMap {
    pub fn new(world: WorldMap, agent: Uuid) -> Self {
        let (tx, rx) = mpsc::channel(REPLY_DEPTH);
        world.attach(agent, tx.clone());
        Self {
            world,
            agent,
            sender: tx,
            replies: rx,
        }
    }

    pub fn agent(&self) -> Uuid {
        self.agent
    }

    /// `RequestMapBlocks` for one decoded packet. The sender rides the request
    /// inside the one critical section, so a request that arrives after the
    /// pass retired the agent's entry re-enrolls the agent with this circuit's
    /// channel and queues in the same step, as the pin's re-registered one
    /// does (970-981); there is no window between the two in which a pass can
    /// retire the entry and leave the re-enrolled one without a sender.
    pub fn request(&self, request: MapBlockRequestData) -> MapBlockRequested {
        self.world
            .request_with_sender(self.agent, self.sender.clone(), request)
    }

    /// `HandleMapNameRequest` for one decoded packet: the name field's raw
    /// bytes and the flags. The region name substitution and the queue bound
    /// live in [`WorldMap::request_name`], which the name worker answers on
    /// its own pass through this circuit's channel.
    pub fn request_name(&self, field: &[u8], flags: u32) -> MapNameRequested {
        self.world
            .request_name(self.agent, self.sender.clone(), field, flags)
    }

    /// The next reply set the worker has finished, oldest first, or `None` when
    /// the channel holds nothing.
    ///
    /// One set at a time and not the whole channel: the circuit holds the tail
    /// of a set the land bucket could not carry
    /// ([`crate::circuit::State::drain_map_blocks`], `udp.map-hold`), so a
    /// second set taken past it would put that set's replies ahead of the held
    /// ones and break the order `WorldMapModule.cs` 1095-1105 wrote them in.
    /// The channel stays the bounded waiting room [`REPLY_DEPTH`] and
    /// `region.map-block-replies` describe.
    pub fn next_set(&mut self) -> Option<Replies> {
        self.replies.try_recv().ok()
    }
}

#[cfg(test)]
mod tests;
