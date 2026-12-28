// Copyright (c) 2006-2016, openmetaverse.co
// All rights reserved.
//
// - Redistribution and use in source and binary forms, with or without
//   modification, are permitted provided that the following conditions are met:
//
// - Redistributions of source code must retain the above copyright notice, this
//   list of conditions and the following disclaimer.
// - Neither the name of the openmetaverse.co nor the names
//   of its contributors may be used to endorse or promote products derived from
//   this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
// AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
// IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
// ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE
// LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR
// CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF
// SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS
// INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN
// CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE)
// ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE
// POSSIBILITY OF SUCH DAMAGE.
//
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
// EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
// IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
// ARE DISCLAIMED. IN NO EVENT SHALL THE CONTRIBUTORS BE LIABLE FOR ANY
// DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
// (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
// LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
// ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
// SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Written for Ferroan from the C# sources
//   OpenMetaverse/_Packets_.cs (Packet.ToBytesMultiple, Packet.MTU)
//   OpenSim-NGC/libopenmetaverse @ a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLUDPServer.cs (SendPacket,
//     MTU, MAXPAYLOAD)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
//     (Pin10)
// This file is a clean rewrite for the MIT relicense (Q406) and contains no
// Aurora Viewer code.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Message splitting: the datagrams the pin writes for a message it splits.
//!
//! `LLUDPServer.SendPacket` splits a packet with variable blocks when
//! `packet.Length + 20 > LLUDPServer.MTU` (1400) and the packet is not
//! `CoarseLocationUpdate`, then sends each `Packet.ToBytesMultiple` datagram
//! on its own. The packing puts the message number and every Single block in
//! a fixed prefix, then one count byte and as many blocks of each Variable
//! section per datagram as stay under `Packet.MTU` (1200), the first block of
//! a section always taken. `build.rs` overrides [`Msg::split_datagrams`] for
//! the 139 split-capable messages the pin has classes for and sends through
//! this packing; the default answers the single datagram.
//!
//! Four deviations are recorded in `docs/found/Q884.md`: a list past the
//! 255 count byte is capped per datagram instead of C#'s wrapped count, a
//! fixed prefix at or over the split size is [`SplitError::PrefixTooLarge`]
//! instead of C#'s endless zero-count datagrams, a cut list on a message
//! without an override is [`SplitError::ListTooLong`] instead of a silent
//! cut, and the packing stops at [`MAX_DATAGRAMS`] — the reliable window's
//! 256, the most any admission can take — with
//! [`SplitError::TooManyDatagrams`] instead of C#'s as-many-datagrams-as-the-
//! message-needs, so the excess is never allocated (Q884).
//!
//! [`Msg::split_datagrams`]: crate::Msg::split_datagrams

use crate::Writer;

/// The room `LLUDPServer.SendPacket` adds to `packet.Length` before the
/// `LLUDPServer.MTU` (1400) comparison. A message stays in one datagram
/// while `datagram + HEADER_SIZE + TRIGGER_MARGIN <= MTU`.
pub(crate) const TRIGGER_MARGIN: usize = 20;

/// libopenmetaverse's `Packet.MTU`: the split size for variable blocks. A
/// datagram carries a section's blocks while `fixed + variable < PACKET_MTU`.
pub const PACKET_MTU: usize = 1200;

/// The block count one section carries in one datagram. C# writes
/// `(byte)Count` and wraps past 255; Ferroan caps here and continues in the
/// next datagram (Q884).
pub const COUNT_MAX: usize = 255;

/// The most datagrams one message may answer with, and the budget [`pack`]
/// spends. The reliable window is 256 packets
/// ([`crate::reliability::MAX_UNACKED`]), so no admission can ever take a
/// message that leaves as more than this, and packing it whole allocates
/// datagrams nothing can send: C#'s `ToBytesMultiple` loops until every block
/// is written and `SendPacket` sends as many datagrams as that answers, so the
/// pin's own memory for a 2,000,000-block message is 30,770 datagrams
/// (`docs/found/Q884.md`). Ferroan stops at the budget and refuses (Q884).
pub const MAX_DATAGRAMS: usize = crate::reliability::MAX_UNACKED;

/// The most blocks one Variable section may hold for [`MAX_DATAGRAMS`]
/// datagrams to be worth encoding: every datagram writes one count byte per
/// section and caps it at [`COUNT_MAX`], so a section longer than this can
/// never leave in the budget and is refused before a block is copied. The
/// number is the budget's, not a second bound of its own (Q884).
pub const MAX_SECTION_BLOCKS: usize = MAX_DATAGRAMS * COUNT_MAX;

/// Why a message does not become datagrams.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SplitError {
    /// A variable block list past the count byte on a message the default
    /// splitter answers. C# writes the count wrapped; Ferroan refuses.
    #[error("{field} has {count} blocks, past the 255 a datagram counts")]
    ListTooLong { field: &'static str, count: usize },
    /// The fixed part — header, message number, Single blocks and one count
    /// byte per section — alone reaches `Packet.MTU`. C# then repeats
    /// zero-count datagrams for ever; Ferroan refuses.
    #[error("the fixed part is {fixed} bytes, at or over the 1200-byte split size")]
    PrefixTooLarge { fixed: usize },
    /// The packing ran out of budget with blocks left, so the message needs
    /// more datagrams than [`MAX_DATAGRAMS`] and no window can ever carry it.
    /// C# answers as many datagrams as the message needs; Ferroan refuses
    /// instead of allocating the excess (Q884).
    #[error("the message needs more than {max} datagrams")]
    TooManyDatagrams { max: usize },
    /// One Variable section holds more blocks than the budget can carry at
    /// [`COUNT_MAX`] each, so [`TooManyDatagrams`] is certain before any block
    /// is encoded. Refused here, where the copy has not happened yet
    /// (Q884).
    #[error("{count} blocks in one section, past the {max} the budget carries")]
    SectionTooLong { count: usize, max: usize },
}

/// One variable section as C# holds it: each block's bytes, template order.
///
/// `max` is [`MAX_SECTION_BLOCKS`], and a section past it is
/// [`SplitError::SectionTooLong`] before a block is encoded: the copy is the
/// work the budget has to bound, and a section the budget cannot carry would
/// only be refused later by [`pack`], after every block of it had been
/// allocated (Q884).
pub(crate) fn section_bytes<T>(
    blocks: &[T],
    max: usize,
    mut encode: impl FnMut(&T, &mut Writer),
) -> Result<Vec<Vec<u8>>, SplitError> {
    if blocks.len() > max {
        return Err(SplitError::SectionTooLong {
            count: blocks.len(),
            max,
        });
    }
    Ok(blocks
        .iter()
        .map(|block| {
            let mut w = Writer::new();
            encode(block, &mut w);
            w.buf
        })
        .collect())
}

/// `Packet.ToBytesMultiple` for one message. `prefix` is the message number
/// and the Single and Multiple blocks; `sections` are the Variable blocks in
/// template order. Every datagram repeats the prefix, then one count byte
/// and as many blocks per section as fit under [`PACKET_MTU`], sharing one
/// budget, the first block of a section always taken. A datagram leaves
/// empty sections their zero count byte, as C# does.
///
/// C# appends `Header.AckList` acks to the first datagram, and `SendPacketData`
/// appends the circuit's pending acks to every plain reliable one
/// (`LLUDPServer.cs` 1094-1114). Ferroan never sets an ack list on a sent
/// packet and sends its acks as their own message, so no acks are appended here.
///
/// `max` is [`MAX_DATAGRAMS`], the budget the packing spends. C#'s loop runs
/// until every block is written, so a message too long for any window answers
/// as many datagrams as it needs and the caller then allocates all of them;
/// Ferroan stops at the budget with [`SplitError::TooManyDatagrams`] instead,
/// and at most `max` datagrams are ever allocated (Q884).
pub(crate) fn pack(
    prefix: &[u8],
    sections: &[Vec<Vec<u8>>],
    max: usize,
) -> Result<Vec<Vec<u8>>, SplitError> {
    // C# `fixedLength`: the 6-byte header, the message number, the Singles
    // and one count byte per section. At or over the MTU with a block left,
    // C#'s inner loop never runs, its count stays 0 and its zero-count
    // datagrams repeat for ever; Ferroan refuses instead.
    let fixed = crate::packet::HEADER_SIZE + prefix.len() + sections.len();
    if fixed >= PACKET_MTU && sections.iter().any(|section| !section.is_empty()) {
        return Err(SplitError::PrefixTooLarge { fixed });
    }
    let mut starts = vec![0usize; sections.len()];
    let mut out = Vec::new();
    loop {
        let mut packet = Vec::with_capacity(fixed + 64);
        packet.extend_from_slice(prefix);
        let mut variable = 0usize;
        for (section, start) in sections.iter().zip(&mut starts) {
            let mut count = 0usize;
            while fixed + variable < PACKET_MTU && *start + count < section.len() {
                let block = &section[*start + count];
                if fixed + variable + block.len() <= PACKET_MTU || count == 0 {
                    variable += block.len();
                    count += 1;
                } else {
                    break;
                }
            }
            count = count.min(COUNT_MAX);
            packet.push(count as u8);
            for block in &section[*start..*start + count] {
                packet.extend_from_slice(block);
            }
            *start += count;
        }
        out.push(packet);
        if sections
            .iter()
            .zip(&starts)
            .all(|(section, start)| *start >= section.len())
        {
            return Ok(out);
        }
        // The budget is spent and blocks are left, so every further datagram
        // would be one no admission can take. Checked after the push and
        // before the next one, so `out` never holds more than `max` (Q884).
        if out.len() >= max {
            return Err(SplitError::TooManyDatagrams { max });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Msg;

    /// One 12-byte block tagged for the assertions.
    fn block(tag: u8) -> Vec<u8> {
        vec![tag; 12]
    }

    /// The datagram bytes C# `ToBytesMultiple` writes minus the 6-byte
    /// header: prefix, then one count byte and the blocks per section.
    fn datagram(prefix: &[u8], sections: &[Vec<Vec<u8>>]) -> Vec<u8> {
        let mut out = prefix.to_vec();
        for section in sections {
            out.push(section.len().min(255) as u8);
            for block in section {
                out.extend_from_slice(block);
            }
        }
        out
    }

    #[test]
    fn one_datagram_while_the_blocks_fit() {
        let prefix = vec![0xAA; 100];
        let sections = vec![vec![block(1), block(2)]];
        // fixed = 6 + 100 + 1 = 107; 107 + 24 = 131 < 1200.
        let out = pack(&prefix, &sections, MAX_DATAGRAMS).unwrap();
        assert_eq!(out, vec![datagram(&prefix, &sections)]);
        assert_eq!(out[0].len(), 100 + 1 + 24);
    }

    #[test]
    fn the_budget_is_the_packs_and_the_first_block_always_fits() {
        let prefix = vec![0u8; 100];
        // fixed = 107. 91 blocks of 12 = 1092; 107 + 1092 = 1199 < 1200, and
        // the 92nd would reach 1211.
        let section: Vec<Vec<u8>> = (0..92).map(|i| block(i as u8 + 1)).collect();
        let out = pack(&prefix, &[section], MAX_DATAGRAMS).unwrap();
        assert_eq!(out.len(), 2);
        assert_eq!(out[0][100], 91);
        assert_eq!(out[1][100], 1);
        let mut carried = Vec::new();
        for i in 1..=91u8 {
            carried.extend_from_slice(&block(i));
        }
        assert_eq!(out[0][101..], carried[..]);
        assert_eq!(out[1][101..], block(92)[..]);
    }

    #[test]
    fn sections_share_one_budget_in_template_order() {
        let prefix = vec![0u8; 100];
        let first: Vec<Vec<u8>> = (0..91).map(|i| block(i as u8 + 1)).collect();
        let second = vec![block(200), block(201)];
        let out = pack(&prefix, &[first.clone(), second.clone()], MAX_DATAGRAMS).unwrap();
        // fixed = 6 + 100 + 2 = 108. The first section takes 91 blocks
        // (108 + 1092 = 1200, and `not < 1200` stops the next), the second
        // its zero count; the next datagram takes what is left.
        assert_eq!(out.len(), 2);
        assert_eq!(out[0][100], 91);
        assert_eq!(out[0][100 + 1 + 91 * 12], 0);
        assert_eq!(out[1][100], 0);
        assert_eq!(out[1][101], 2);
        let second_blocks: Vec<u8> = second.iter().flatten().copied().collect();
        assert_eq!(out[1][102..], second_blocks[..]);
    }

    #[test]
    fn a_count_past_255_is_capped_not_wrapped() {
        let prefix = vec![0u8; 4];
        // fixed = 6 + 4 + 1 = 11; 300 one-byte blocks all fit the 1200
        // budget (11 + 300 < 1200), so the cap — not the budget — is what
        // splits: C# writes the count wrapped to 44 in one datagram,
        // Ferroan carries 255 and continues.
        let section: Vec<Vec<u8>> = (0..300).map(|i| vec![i as u8]).collect();
        let out = pack(&prefix, &[section], MAX_DATAGRAMS).unwrap();
        assert_eq!(out.len(), 2);
        assert_eq!(out[0][4], 255);
        assert_eq!(out[0].len(), 4 + 1 + 255);
        assert_eq!(out[1][4], 45);
        let carried: usize = out.iter().map(|d| usize::from(d[4])).sum();
        assert_eq!(carried, 300);
    }

    #[test]
    fn an_empty_section_keeps_its_zero_count_in_every_datagram() {
        let prefix = vec![0u8; 100];
        let second: Vec<Vec<u8>> = (0..92).map(|i| block(i as u8 + 1)).collect();
        // fixed = 6 + 100 + 2 = 108. As C# does, the empty first section
        // writes its zero count byte in both datagrams.
        let out = pack(&prefix, &[vec![], second], MAX_DATAGRAMS).unwrap();
        assert_eq!(out.len(), 2);
        assert_eq!(out[0][100], 0);
        assert_eq!(out[0][101], 91);
        assert_eq!(out[1][100], 0);
        assert_eq!(out[1][101], 1);
        // A single empty section ends after its one zero-count datagram.
        let out = pack(&prefix, &[vec![]], MAX_DATAGRAMS).unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0][100], 0);
    }

    #[test]
    fn a_fixed_prefix_at_the_split_size_is_refused() {
        let prefix = vec![0u8; 1193];
        // fixed = 6 + 1193 + 1 = 1200, at the MTU: C# would spin.
        let err = pack(&prefix, &[vec![block(1)]], MAX_DATAGRAMS).unwrap_err();
        assert_eq!(err, SplitError::PrefixTooLarge { fixed: 1200 });
        // All sections empty, the same prefix answers the one datagram C#
        // would write: prefix and the zero count.
        let out = pack(&prefix, &[vec![]], MAX_DATAGRAMS).unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].len(), 1193 + 1);
        assert_eq!(out[0][1193], 0);
    }

    /// An estate message with 258 parameters, filled as the oracle fills it:
    /// the count byte sits after the message number, the 48-byte AgentData and
    /// the 30-byte MethodData carrying the 13-byte "setexperience".
    fn estate_message(parameters: usize) -> crate::msgs::EstateOwnerMessage {
        crate::msgs::EstateOwnerMessage {
            method_data: crate::msgs::estate_owner_message::MethodData {
                method: b"setexperience".to_vec(),
                ..Default::default()
            },
            param_list: (0..parameters)
                .map(|i| crate::msgs::estate_owner_message::ParamList {
                    parameter: vec![(i >> 8) as u8, i as u8, 0x22, 0x33],
                })
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn a_list_past_the_count_byte_splits_below_the_trigger_too() {
        const COUNT: usize = 4 + 48 + 30;
        // 255 parameters stay in the one datagram the pin sends under its
        // trigger, count byte and all.
        let one = estate_message(255).split_datagrams().unwrap();
        assert_eq!(one.len(), 1);
        assert_eq!(one[0][COUNT], 255);

        // 258 parameters are still under the trigger — Length 89 + 5 * 258 =
        // 1379, and 1379 + 20 is not over the 1400 wire MTU — but past the
        // count byte. C# casts the length to a byte and sends that one
        // datagram: a count of 2 carrying 258 blocks
        // (docs/tranquillity-bugs/tb455-the-count-byte-wraps.md). Ferroan refuses
        // the fast path on the marked cut and packs 222 and 36 instead.
        let many = estate_message(258).split_datagrams().unwrap();
        assert_eq!(many.len(), 2);
        assert_eq!(many[0][COUNT], 222);
        assert_eq!(many[1][COUNT], 36);
        let carried: usize = many.iter().map(|d| usize::from(d[COUNT])).sum();
        assert_eq!(carried, 258);
    }

    #[test]
    fn the_packing_stops_at_the_budget_it_is_given() {
        let prefix = vec![0u8; 4];
        // fixed = 6 + 4 + 1 = 11, so each datagram carries 1189 one-byte
        // blocks under the 1200 split size and this section needs three.
        let section: Vec<Vec<u8>> = (0..3 * (PACKET_MTU - 11) + 1)
            .map(|_| vec![0u8])
            .collect();
        let err = pack(&prefix, &[section], 2).unwrap_err();
        assert_eq!(err, SplitError::TooManyDatagrams { max: 2 });
        // The budget is the reliable window's, so nothing the packing
        // allocates past it is a datagram any admission can take.
        assert_eq!(MAX_DATAGRAMS, crate::reliability::MAX_UNACKED);
        assert_eq!(MAX_SECTION_BLOCKS, MAX_DATAGRAMS * COUNT_MAX);
    }

    #[test]
    fn a_section_past_the_budget_is_refused_before_its_blocks_are_copied() {
        // The copy is the work the budget has to bound, so the refusal comes
        // before it rather than after `pack` has allocated the datagrams that
        // would carry the section.
        let blocks = vec![vec![0u8]; MAX_SECTION_BLOCKS + 1];
        let encoded =
            section_bytes(&blocks, MAX_SECTION_BLOCKS, |block, w| w.buf.extend_from_slice(block));
        assert_eq!(
            encoded,
            Err(SplitError::SectionTooLong {
                count: MAX_SECTION_BLOCKS + 1,
                max: MAX_SECTION_BLOCKS,
            })
        );
    }
}
