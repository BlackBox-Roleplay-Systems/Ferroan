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

// Ported to Rust for Ferroan from
//   Source/OpenSim.Framework/MapItemReplyStruct.cs
//     (the `mapItemReply` struct 33-73, its constructor 42-50 and its `ToOSD`
//     52-62, the field order the HTTP surface reads)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (`MapBlockItemHeader` 2030-2035 and `SendMapItemReply` 2037-2110)
//   Source/OpenSim.Framework/Util.cs (`osUTF8Getbytes` 2958-3070)
//   Source/OpenSim.Region.CoreModules/World/WorldMap/WorldMapModule.cs
//     (`HandleMapItemRequest` 369-629 and its six local call sites at 444, 462,
//     513, 567, 584 and 625, the remote answer's mask at 866 and its re-send at
//     676, `itemTypesForcedSend` at 733 and `RequestMapItemsAsync` 749-898,
//     whose re-send loop is 861-895)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLUDPServer.cs (`MAXPAYLOAD` 239)
// at Tranquillity `7dbaf74dd6d4c520d31875b7e37a31fade29323a` (Pin10).
// The item-type numbers are `GridItemType`'s, read off the `OpenMetaverse.dll`
// the pin links. The splitter below follows the C# line for
// line; the packet itself is the generated `MapItemReply`, whose body writes
// the same bytes the pin's hand-rolled writer does.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! World-map items on the wire (Q744, P5.56): [`MapItemRequest`] (410) in and
//! [`MapItemReply`] (411) out.
//!
//! The pin does not send a `MapItemReply` through the packet pool.
//! `LLClientView.SendMapItemReply` (2037-2110) hand-rolls the datagram: a
//! ten-byte header built from a static array, the agent id at 10, the flag at
//! 26 and the item type at 30, then the item count at 34 and the items from 35.
//! The generated `MapItemReply` writes exactly those bytes — agent data (16 +
//! 4), request data (4), the count and the rows — so [`item_replies`] only has to
//! cut a batch into the packets the pin would have cut, and the encoding is
//! the protocol crate's.
//!
//! Two of the pin's behaviours are load bearing and are kept here:
//!
//! * An empty batch sends **nothing at all** (2103: the closing send is inside
//!   `if (count > 0)`). A region with no green dots and no land for sale
//!   answers a `MapItemRequest` with silence, not with an empty reply.
//! * The capacity is armed once per datagram, not once per item (2054 and
//!   2097): `capacity = MAXPAYLOAD - pos` where `pos` is where this datagram's
//!   items began. An item is taken while `pos` after writing it is *below*
//!   that arm, so a datagram ends before `MAXPAYLOAD - 35` rather than before
//!   `MAXPAYLOAD`, and a cut datagram that carries a long row re-arms lower.
//!   [`item_replies`] charges the same arm the pin charges.

use ferroan_protocol::msgs::{MapItemReply, map_item_reply};
use uuid::Uuid;

use crate::world_map::{MAX_PAYLOAD, NAME_FIELD, name_field};

/// `GridItemType`'s numbers at Pin10. There is no value 5. A viewer asks for one
/// of these in a `MapItemRequest`'s `ItemType` and the reply names the type it
/// answered, so the two agree on the wire.
///
/// The enum is not in the Tranquillity source tree: it ships in `OpenMetaverse.dll`
/// from the `UtopiaSkye.OpenMetaverse` package the pin references, at assembly
/// version 1.2.0.0, and `WorldMapModule`'s `case (int)GridItemType.X` arms prove
/// the names and not the values. The oracle therefore reads the nine off that
/// assembly by reflection into `fixtures/world-map/items.json`, and
/// `the_item_type_numbers_are_the_pinned_enum_s` compares them here, so a number
/// in this module is measured and not copied.
///
/// `WorldMapModule.HandleMapItemRequest` (369-629) answers only four of the
/// nine: [`AGENT_LOCATIONS`], [`TELEHUB`], [`LAND_FOR_SALE`] and
/// [`ADULT_LAND_FOR_SALE`]. Types 2, 3, 4, 8 and 9 are the five `case` labels at
/// 516-520, which fall through to the `// TODO` and `break` at 521-523, and
/// `default` at 525-528 logs and sends nothing.
pub mod item_type {
    /// `GridItemType.Telehub` — the region's telehub prim. Its `case` is at 447
    /// and the arm sends at 462.
    pub const TELEHUB: u32 = 1;
    /// `GridItemType.PgEvent`. The pin answers it with nothing: its `case` is at
    /// 516 and the arm the five unanswered types share is 521-523.
    pub const PG_EVENT: u32 = 2;
    /// `GridItemType.MatureEvent`. The pin answers it with nothing (`case` 517,
    /// the shared arm 521-523).
    pub const MATURE_EVENT: u32 = 3;
    /// `GridItemType.Popular`. The pin answers it with nothing (`case` 520, the
    /// shared arm 521-523).
    pub const POPULAR: u32 = 4;
    /// `GridItemType.AgentLocations` — the green dots. Its `case` is at 411 and
    /// the arm sends at 444.
    pub const AGENT_LOCATIONS: u32 = 6;
    /// `GridItemType.LandForSale`. Its `case` is at 467, sharing the arm
    /// 466-513 with [`ADULT_LAND_FOR_SALE`], which sends at 513.
    pub const LAND_FOR_SALE: u32 = 7;
    /// `GridItemType.Classified`. The pin answers it with nothing (`case` 519,
    /// the shared arm 521-523).
    pub const CLASSIFIED: u32 = 8;
    /// `GridItemType.AdultEvent`. The pin answers it with nothing (`case` 518,
    /// the shared arm 521-523).
    pub const ADULT_EVENT: u32 = 9;
    /// `GridItemType.AdultLandForSale` — land for sale in a mature region. Its
    /// `case` is at 466, sharing the arm 466-513 with [`LAND_FOR_SALE`], which
    /// sends at 513.
    pub const ADULT_LAND_FOR_SALE: u32 = 10;
}

/// What `SendMapItemReply` writes before the first item (LLClientView.cs
/// 2043-2051): the ten-byte LLUDP header (`MapBlockItemHeader`), the agent id
/// at 10, the flag at 26, the item type at 30 and the item count at 34, which
/// is `countpos`. `pos` starts at 35.
const ITEM_HEADER: usize = 35;

/// The fixed part of one item row (LLClientView.cs 2064-2068): x, y, the id,
/// `Extra` and `Extra2`. The name field is `NAME_FIELD`'s share and is counted
/// from the row's own bytes.
const ROW_FIXED: usize = 4 + 4 + 16 + 4 + 4;

/// One item a region answers with — the pin's `mapItemReply` struct
/// (`MapItemReplyStruct.cs` 33-73), field for field and in the struct's own
/// order. Its constructor takes the name before the two extras
/// (`mapItemReply(uint, uint, UUID, string, int, int)`, 42-50), which is the
/// one order a caller reading the C# write side expects.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MapItem {
    /// Global x: the pin's `m_regionGlobalX + (uint)<local x>` for a green dot
    /// and a telehub, and `land.CenterPoint.X + m_regionGlobalX` for a parcel.
    pub x: u32,
    /// Global y, the same three ways.
    pub y: u32,
    /// `UUID.Zero` for a green dot and for a telehub on the UDP surface, the
    /// parcel's global id for land for sale, and the telehub prim's id on the
    /// HTTP surface.
    pub id: Uuid,
    /// The pin's `mapItemReply.name`: a hash for a green dot, the prim's name
    /// for a telehub, the parcel's name for land for sale.
    pub name: String,
    /// `Extra`: 1 for a green dot, 0 for a telehub, the parcel's area for land
    /// for sale.
    pub extra: i32,
    /// `Extra2`: 0 for a green dot and a telehub, the parcel's sale price for
    /// land for sale.
    pub extra2: i32,
}

/// The rows for one datagram, as the generated packet's own block.
fn row(item: &MapItem) -> map_item_reply::Data {
    map_item_reply::Data {
        x: item.x,
        y: item.y,
        id: item.id,
        extra: item.extra,
        extra2: item.extra2,
        // `Util.osUTF8Getbytes(mr.name, data, pos + 1, 255, true)` (2070): the
        // terminator is inside the length byte the writer puts at `pos`, so the
        // field carries the NUL and the packet's own length byte counts it.
        name: name_field(&item.name, NAME_FIELD),
    }
}

/// One `MapItemReply` per datagram `SendMapItemReply` writes for this batch.
///
/// The walk is the pin's (LLClientView.cs 2050-2109): arm a datagram at
/// `MAXPAYLOAD` less the position its items began at, take each row while the
/// position after writing it stays below that arm, and on the row that crosses,
/// finish this datagram at the position *before* the row, copy the row to the
/// head of the next one and re-arm there (2088-2099). The count written into a
/// finished datagram is the rows taken, not the rows seen (2088).
///
/// An empty batch answers with no packet at all (2103-2109), and so does a
/// batch whose every row was cut — which cannot happen: a row is at most
/// [`ROW_FIXED`] plus a 255-byte name field, 288 bytes, against a first arm of
/// 1165, so the pin's own `count > 0` guard never has to send an empty
/// datagram and neither does this. The cut branch is written as the pin writes
/// it and the guard records why the empty case is unreachable rather than
/// papering over it.
pub fn item_replies(
    agent: Uuid,
    flags: u32,
    item_type: u32,
    items: &[MapItem],
) -> Vec<MapItemReply> {
    let mut replies = Vec::new();
    let mut data: Vec<map_item_reply::Data> = Vec::new();
    let mut pos = ITEM_HEADER;
    // `int capacity = LLUDPServer.MAXPAYLOAD - pos;` (2054), with `pos` still
    // at 35. Nothing takes a per-row reserve off it, unlike the block path's
    // Size block, so the arm carries no charge of its own.
    let mut capacity = MAX_PAYLOAD.saturating_sub(pos);
    for item in items {
        let last = pos;
        let block = row(item);
        pos += ROW_FIXED + 1 + block.name.len();
        if pos < capacity {
            data.push(block);
            continue;
        }
        // The row that crossed belongs to the next datagram (2080-2096). The
        // pin sends the finished one here even at a zero count; the guard above
        // is why that packet cannot arise.
        if !data.is_empty() {
            replies.push(message(agent, flags, item_type, std::mem::take(&mut data)));
        }
        let carried = pos - last;
        data.push(block);
        pos = carried + ITEM_HEADER;
        capacity = MAX_PAYLOAD.saturating_sub(pos);
    }
    if !data.is_empty() {
        replies.push(message(agent, flags, item_type, data));
    }
    replies
}

/// One datagram's worth of items. `flags` goes out raw, as the pin writes the
/// packet's own word at 26 with no mask (LLClientView.cs 2045). The low-16-bit
/// cut belongs to the caller and not here: the module takes it once on the
/// remote-fetch path (`WorldMapModule.cs` 866) and hands the masked value over
/// at 892, re-masks a cached answer's on its re-send at 676, and its six local
/// call sites pass the word raw (444, 462, 513, 567, 584, 625).
fn message(
    agent: Uuid,
    flags: u32,
    item_type: u32,
    data: Vec<map_item_reply::Data>,
) -> MapItemReply {
    MapItemReply {
        agent_data: map_item_reply::AgentData {
            agent_id: agent,
            flags,
        },
        request_data: map_item_reply::RequestData { item_type },
        data,
        omitted_trailing_blocks: 0,
    }
}

#[cfg(test)]
mod tests;
