/*
 * Copyright (c) Contributors, http://opensimulator.org/
 * See CONTRIBUTORS.TXT for a full list of copyright holders.
 *
 * Redistribution and use in source and binary forms, with or without
 * modification, are permitted provided that the following conditions are met:
 *     * Redistributions of source code must retain the above copyright
 *       notice, this list of conditions and the following disclaimer.
 *     * Redistributions in binary form must reproduce the above copyright
 *       notice, this list of conditions and the following disclaimer in the
 *       documentation and/or other materials provided with the distribution.
 *     * Neither the name of the OpenSimulator Project nor the
 *       names of its contributors may be used to endorse or promote products
 *       derived from this software without specific prior written permission.
 *
 * THIS SOFTWARE IS PROVIDED BY THE DEVELOPERS ``AS IS'' AND ANY
 * EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
 * WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
 * DISCLAIMED. IN NO EVENT SHALL THE CONTRIBUTORS BE LIABLE FOR ANY
 * DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
 * (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
 * LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
 * ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
 * (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
 * SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
 */

/*
 * Copyright (c) 2006-2016, openmetaverse.co
 * All rights reserved.
 *
 * - Redistribution and use in source and binary forms, with or without
 *   modification, are permitted provided that the following conditions are met:
 *
 * - Redistributions of source code must retain the above copyright notice, this
 *   list of conditions and the following disclaimer.
 * - Neither the name of the openmetaverse.co nor the names
 *   of its contributors may be used to endorse or promote products derived from
 *   this software without specific prior written permission.
 *
 * THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
 * AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
 * IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
 * ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE
 * LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR
 * CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF
 * SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS
 * INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN
 * CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE)
 * ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE
 * POSSIBILITY OF SUCH DAMAGE.
 */

// Ported from
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateManagementModule.cs
//     (ClientSendDetailedEstateData 495-499, SendDetailedEstateData 501-516,
//      SendEstateLists 518-538)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (SendEstateList 6501-6565, SendBannedUserList 6621-6633,
//      SendDetailedEstateData 6691-6725)
//   Source/OpenSim.Framework/Constants.cs (EstateAccessCodex 91-96),
//     EstateSettings.cs (45-278), EstateBan.cs, RegionSettings.cs
//     (Covenant 409-415, CovenantChangedDateTime 417-423)
//   at OpenSim-NGC/OpenSim-Tranquillity
//    7dbaf74dd6d4c520d31875b7e37a31fade29323a
//   OpenMetaverse.Types/UtilsConversions.cs (StringToBytes 1976-2001),
//     OpenMetaverse/UUID.cs (ToString, GetBytes, Random)
//   at OpenSim-NGC/libopenmetaverse
//    a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b
// The bytes each packet carries are measured, not read off the source: the
// `floater` rows of fixtures/region-write/cases/floater.txt run the pin's own
// LLClientView send path and its own packet classes and record the datagrams,
// and docs/found/Q715.md records every departure this port makes from them.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The estate floater's `getinfo` reply: the `estateupdateinfo` packet and
//! the four `setaccess` lists one client gets when it opens the region's
//! estate tab.
//!
//! `HandleEstateOwnerMessage`'s `getinfo` case (`LLClientView.cs` 11024-11029)
//! gates on `CanIssueEstateCommand` and then raises
//! `OnDetailedEstateDataRequest` with the packet's invoice; the gate is the
//! region's (`crates/ferroan-region`'s `StaffGate`), and the subscription is
//! `EstateManagementModule.EventManager_OnNewClient` (2335).
//! `ClientSendDetailedEstateData` (495-499) is the handler:
//! `SendDetailedEstateData` (501-516) then `SendEstateLists` (518-538),
//! which is [`estate_floater`] here — five packets or more, in that order, to
//! the one client that asked.
//!
//! Two things the pin does that a port can easily get wrong, both recorded by
//! the oracle:
//!
//! - `SendDetailedEstateData` (6698-6701) writes only `MethodData.Invoice`,
//!   `AgentData.TransactionID` and `MethodData.Method`. It never touches
//!   `AgentData.AgentID` or `AgentData.SessionID`, so the `estateupdateinfo`
//!   packet carries two nil ids. `SendEstateList` (6517-6519) sets all three.
//! - `SendEstateList` is a `do`/`while` (6507-6564), so an empty list still
//!   sends one packet whose four count parameters are `"0"`, and a list past
//!   63 ids is cut into packets of 63 and then the remainder.
//!
//! The transaction id is `UUID.Random()` per packet (6517 and 6700), so every
//! packet in one reply carries a different one and no two runs agree on it.
//! [`Uuid::new_v4`] is that; the fixture's rows normalize the field and
//! `the_transaction_ids_are_distinct_and_not_derived` pins that it is random
//! rather than copied from the invoice or shared between the packets.
//!
//! `UUID.ToString` is the hyphenated lower-case form and `UUID.GetBytes` the
//! same sixteen bytes in network order, which `Uuid::to_string` and
//! [`Uuid::as_bytes`] give. The decimal parameters are `uint.ToString()` and
//! `int.ToString()` under the run's culture; both formats carry no group
//! separators, so the culture does not reach them, and the covenant-changed
//! parameter is `(uint)` of an `int` (513), an unchecked cast.
//!
//! The two text parameters go through `crate::region_info::string_to_bytes`,
//! the `Utils.StringToBytes` cut: the (260) template gives every `ParamList`
//! parameter a one-byte length (`message_template.msg` 5761-5780), so a
//! parameter wider than 255 bytes cannot be carried. The pin's one-argument
//! overload has no limit and writes a count the field cannot hold; Ferroan
//! cuts at the same 255 and reports `estate.floater-text`. `docs/found/Q715.md`
//! records the measurement.

use ferroan_diag::ESTATE_FLOATER_TEXT;
use ferroan_protocol::msgs::{self, estate_owner_message};
use uuid::Uuid;

use crate::region_info::{RegionInfoModel, string_to_bytes};

/// `Constants.EstateAccessCodex.AllowedAccess` (`Constants.cs` 92), the second
/// list `SendEstateLists` sends (525-528).
pub const CODE_ALLOWED: u32 = 1;
/// `Constants.EstateAccessCodex.AllowedGroups` (93), the third list (530-533).
pub const CODE_GROUPS: u32 = 2;
/// `Constants.EstateAccessCodex.EstateBans` (94). `SendBannedUserList` writes
/// the literal `4` (6632) rather than the enum name.
pub const CODE_BANS: u32 = 4;
/// `Constants.EstateAccessCodex.EstateManagers` (95), the first list (520-523).
pub const CODE_MANAGERS: u32 = 8;

/// `SendEstateList`'s chunk (6509-6512): at most this many ids per packet.
pub const LIST_IDS_PER_PACKET: usize = 63;

/// The method names `LLClientView` writes, each with the terminator its own
/// encoder appends: 6521 and 6701 assign `Utils.StringToBytes("setaccess")`
/// and `Utils.StringToBytes("estateupdateinfo")`, and that overload writes the
/// text plus one NUL (`fixtures/region-write/cases/stringtobytes.txt`,
/// `stringtobytes ascii -> len=12 hex=457374617465204e616d6500`). The encoder
/// counts each into its one-byte `Variable 1` length, so the pin's packets
/// carry `11` over seventeen bytes and `0a` over ten and their decoded rows
/// read `method=estateupdateinfo\u0000` and `method=setaccess\u0000`. The bare
/// words are one byte short of both.
///
/// [`METHOD_SET_ACCESS`] is also the discriminator the circuit encodes with:
/// `SendEstateList` writes the viewer's agent id and session into
/// `AgentData` (6518-6519) and `SendDetailedEstateData` writes neither
/// (6698-6701), so only a `setaccess` packet gets the circuit's own session
/// stamped into it. The inbound side drops one trailing NUL before it compares,
/// as `Utils.BytesToString` does (`param260 bytes [a\0] -> "a"`), so the two
/// halves of the same name meet on the same bytes.
pub const METHOD_ESTATE_UPDATE_INFO: &[u8] = b"estateupdateinfo\0";
pub const METHOD_SET_ACCESS: &[u8] = b"setaccess\0";

/// `ClientSendDetailedEstateData` (`EstateManagementModule.cs` 495-499): the
/// `estateupdateinfo` packet followed by the four `setaccess` lists, in the
/// source's order — managers, allowed agents, allowed groups, banned users.
///
/// Every packet carries a fresh random transaction id, as the pin's
/// `UUID.Random()` does (6517 and 6700). `agent` is stamped into the four
/// `setaccess` packets, which `SendEstateList` writes from `m_agentId`
/// (6518); the `estateupdateinfo` packet leaves both of its ids nil (6698),
/// and the session is the circuit's to stamp, which it does for
/// `setaccess` only.
pub fn estate_floater(
    model: &RegionInfoModel,
    agent: Uuid,
    invoice: Uuid,
) -> Vec<msgs::EstateOwnerMessage> {
    let estate = &model.estate;
    let mut packets = vec![estate_update_info(model, invoice)];
    packets.extend(estate_list(
        model,
        agent,
        invoice,
        CODE_MANAGERS,
        &estate.managers,
    ));
    packets.extend(estate_list(
        model,
        agent,
        invoice,
        CODE_ALLOWED,
        &estate.allowed,
    ));
    packets.extend(estate_list(
        model,
        agent,
        invoice,
        CODE_GROUPS,
        &estate.groups,
    ));
    // `SendBannedUserList` (6621-6633): a null row and a zero `BannedUserID`
    // are skipped and the rest go as code 4. A Rust `EstateBan` is never
    // null, so the zero test is the whole of what is left, and the store's
    // order is the order sent.
    let banned: Vec<Uuid> = estate
        .bans
        .iter()
        .map(|ban| ban.banned)
        .filter(|banned| !banned.is_nil())
        .collect();
    packets.extend(estate_list(model, agent, invoice, CODE_BANS, &banned));
    packets
}

/// `SendDetailedEstateData` (`EstateManagementModule.cs` 501-516) alone: the
/// one `estateupdateinfo` packet and none of the four `setaccess` lists.
///
/// The two call sites differ and the difference is Q716's. `getinfo` reaches
/// `ClientSendDetailedEstateData` (495-499), which sends the detail packet
/// **and** [`estate_floater`]'s four lists; `HandleEstateChangeInfo` (2277)
/// calls `SendDetailedEstateData` directly, so the estate flag write's reply
/// is the detail packet and no list at all — TASKS.md P5.13f, "The detailed
/// packet stays on the UDP path". The build is the same one either way, so
/// this carries the flags word the write has just moved
/// ([`RegionInfoModel::estate_flags`], 511) and a write's reply reads the new
/// estate back off the wire.
pub fn estate_detail_packet(model: &RegionInfoModel, invoice: Uuid) -> msgs::EstateOwnerMessage {
    estate_update_info(model, invoice)
}

/// `SendDetailedEstateData` (`LLClientView.cs` 6691-6725) with the arguments
/// `EstateManagementModule.SendDetailedEstateData` (501-516) passes: the
/// estate name, owner, id and parent id, the flags word
/// [`RegionInfoModel::estate_flags`], the literal `0` the module passes for
/// `sunPosition` (511), the covenant and its change stamp, the literal `"1"`
/// at 6719 and the abuse email.
fn estate_update_info(model: &RegionInfoModel, invoice: Uuid) -> msgs::EstateOwnerMessage {
    let estate = &model.estate;
    let settings = &model.settings;
    let mut message = msgs::EstateOwnerMessage::default();
    // 6700: `UUID.Random()`. Neither id below is written (6698-6701), so both
    // stay nil and the circuit must not stamp this packet's session.
    message.agent_data.transaction_id = Uuid::new_v4();
    message.method_data.invoice = invoice;
    message.method_data.method = METHOD_ESTATE_UPDATE_INFO.to_vec();
    message.param_list = vec![
        parameter(&estate.estate_name),
        parameter(&estate.owner.to_string()),
        parameter(&estate.estate_id.to_string()),
        // 6713: `GetEstateFlags`, not `GetRegionFlags`. The two read different
        // objects and set different bits; `RegionInfoModel::estate_flags` is
        // this one and `region_flags` the other.
        parameter(&model.estate_flags().to_string()),
        // 511 passes the literal `0` for `sunPosition`; 6715 writes it.
        parameter("0"),
        parameter(&estate.parent_estate_id.to_string()),
        parameter(&settings.covenant.to_string()),
        // 513: `(uint) Scene.RegionInfo.RegionSettings.CovenantChangedDateTime`.
        parameter(&(settings.covenant_changed as u32).to_string()),
        // 6719: `Utils.StringToBytes("1"); // what is this?`
        parameter("1"),
        parameter(&estate.abuse_email),
    ];
    message
}

/// `SendEstateList` (`LLClientView.cs` 6501-6565) for one list: the `do`/`while`
/// over `Data`, so an empty list still sends one packet and a longer one is cut
/// into packets of [`LIST_IDS_PER_PACKET`] and then the remainder.
///
/// The four count parameters each carry `numberIDs` only when the code's own
/// bit is set (6533-6551), so a managers packet reads `"0" "0" "0" "3"` and a
/// bans packet reads `"0" "0" "2" "0"`. The ids themselves are written as raw
/// bytes from index 6 (6553-6560).
fn estate_list(
    model: &RegionInfoModel,
    agent: Uuid,
    invoice: Uuid,
    code: u32,
    ids: &[Uuid],
) -> Vec<msgs::EstateOwnerMessage> {
    let estate_id = model.estate.estate_id;
    let mut packets = Vec::new();
    let mut index = 0;
    loop {
        let number = LIST_IDS_PER_PACKET.min(ids.len() - index);
        packets.push(estate_list_packet(
            agent,
            invoice,
            estate_id,
            code,
            number,
            &ids[index..index + number],
        ));
        index += number;
        if ids.len() - index == 0 {
            return packets;
        }
    }
}

/// One `setaccess` packet. `number` is this packet's own id count, which is
/// what the four count parameters carry when the code's bit is set.
fn estate_list_packet(
    agent: Uuid,
    invoice: Uuid,
    estate_id: u32,
    code: u32,
    number: usize,
    chunk: &[Uuid],
) -> msgs::EstateOwnerMessage {
    let mut message = msgs::EstateOwnerMessage::default();
    // 6517-6521: all three agent ids and the method. `SessionId` is the
    // circuit's, which it stamps from `UseCircuitCode` as it does for
    // `RegionInfo`; the frame does not hold a viewer's session.
    message.agent_data.agent_id = agent;
    message.agent_data.transaction_id = Uuid::new_v4();
    message.method_data.invoice = invoice;
    message.method_data.method = METHOD_SET_ACCESS.to_vec();
    let count = |bit: u32| {
        if code & bit != 0 {
            number.to_string()
        } else {
            "0".to_owned()
        }
    };
    let mut params = vec![
        parameter(&estate_id.to_string()),
        parameter(&code.to_string()),
        parameter(&count(1)),
        parameter(&count(2)),
        parameter(&count(4)),
        parameter(&count(8)),
    ];
    params.extend(chunk.iter().map(|id| estate_owner_message::ParamList {
        parameter: id.as_bytes().to_vec(),
    }));
    message.param_list = params;
    message
}

/// One `ParamList` block: `Utils.StringToBytes` over the text, cut to the
/// one-byte length the (260) template gives the field.
fn parameter(text: &str) -> estate_owner_message::ParamList {
    estate_owner_message::ParamList {
        parameter: string_to_bytes(text, ESTATE_FLOATER_TEXT, "estate-floater"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The transaction id is `UUID.Random()` per packet (6517 and 6700), so
    /// no two packets in one reply share it and neither is derived from the
    /// invoice. A port that copied the invoice, or reused one id for the whole
    /// reply, would still build five well-formed packets.
    ///
    /// The fixture measures the same three facts on the pin's own packets:
    /// `floater transaction distinct in one fire -> 5 of 5`,
    /// `floater transaction is the invoice -> False`, and
    /// `floater transaction fields same -> True`, which is the two fires
    /// compared with the random id left out — so the id is the only thing they
    /// differ in, and replacing it with a sentinel is what lets those rows be
    /// recorded at all.
    #[test]
    fn the_transaction_ids_are_distinct_and_not_derived() {
        let invoice = Uuid::from_u128(0x1234);
        let packets = estate_floater(&RegionInfoModel::default(), Uuid::nil(), invoice);
        assert_eq!(packets.len(), 5, "one detail packet and four lists");
        let mut ids: Vec<Uuid> = packets
            .iter()
            .map(|packet| packet.agent_data.transaction_id)
            .collect();
        let distinct = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), distinct, "every packet carries its own id");
        for id in &ids {
            assert_ne!(*id, invoice, "the invoice is not the transaction");
            // The fixture masks every drawn id, so this one fact is cited
            // and measured rather than read off a row: the pin's
            // `UUID.Random()` is `Guid.NewGuid()` reinterpreted
            // (`OpenMetaverse.Types/UUID.cs` 1080-1084 at the libopenmetaverse
            // pin REFERENCES.md names, which sets no nibble of its own), and
            // `Guid.NewGuid` is .NET's version 4 generator, measured on the
            // pin's runtime; the Q715 record carries both steps.
            assert_eq!(id.get_version_num(), 4, "UUID.Random is a version 4");
        }
    }

    /// The `estateupdateinfo` packet's ten parameters, in the order
    /// `SendDetailedEstateData` writes them (6710-6720), from a model whose
    /// every field differs from the next so a swap cannot pass.
    #[test]
    fn the_ten_parameters_are_the_estate_in_the_pins_order() {
        let mut model = RegionInfoModel::default();
        model.estate.estate_name = "Estate Name".to_owned();
        model.estate.owner = Uuid::from_u128(0xAA);
        model.estate.estate_id = 120;
        model.estate.parent_estate_id = 7;
        model.estate.abuse_email = "abuse@example.test".to_owned();
        model.settings.covenant = Uuid::from_u128(0xBB);
        model.settings.covenant_changed = -1;
        let packets = estate_floater(&model, Uuid::nil(), Uuid::nil());
        let params = &packets[0].param_list;
        assert_eq!(params.len(), 10);
        assert_eq!(text(params, 0), "Estate Name");
        assert_eq!(text(params, 1), "00000000-0000-0000-0000-0000000000aa");
        assert_eq!(text(params, 2), "120");
        // The flags word is `GetEstateFlags` (2360–2405), not `GetRegionFlags`,
        // and the literal is the fixture's own: `floater owner packet 0 param 3
        // hex=33333637353637373400` is the `estateflags fresh` word 336756774
        // the pin's method answers for an estate at its sixteen defaults, which
        // this model is — `fixture_estate()` below moves no bool either, so both
        // tests read the same word. Recomputing it with `model.estate_flags()`
        // would compare the builder against itself and could not see a wrong
        // word; `the_fixture_estate_replays_the_measured_rows` is the test that
        // carries the hex row.
        assert_eq!(text(params, 3), "336756774");
        // 511 passes the literal 0 for sunPosition.
        assert_eq!(text(params, 4), "0");
        assert_eq!(text(params, 5), "7");
        assert_eq!(text(params, 6), "00000000-0000-0000-0000-0000000000bb");
        // `(uint)` of -1 (513) is 4294967295, not -1.
        assert_eq!(text(params, 7), "4294967295");
        assert_eq!(text(params, 8), "1");
        assert_eq!(text(params, 9), "abuse@example.test");
        assert_eq!(packets[0].method_data.method, METHOD_ESTATE_UPDATE_INFO);
    }

    /// `SendDetailedEstateData` never writes `AgentData.AgentID` or
    /// `AgentData.SessionID` (6698-6701), while `SendEstateList` writes both
    /// (6518-6519). A port that stamped the client into every packet, or into
    /// neither, would still build the same parameters.
    #[test]
    fn only_the_set_access_packets_carry_the_agent() {
        let agent = Uuid::from_u128(0x99);
        let packets = estate_floater(&RegionInfoModel::default(), agent, Uuid::nil());
        assert_eq!(packets[0].agent_data.agent_id, Uuid::nil());
        assert_eq!(packets[0].agent_data.session_id, Uuid::nil());
        for packet in &packets[1..] {
            assert_eq!(packet.agent_data.agent_id, agent);
            // The session is the circuit's to stamp; the frame leaves it nil.
            assert_eq!(packet.agent_data.session_id, Uuid::nil());
        }
    }

    /// The two method names as the wire carries them, against the bytes the
    /// fixture measured and not against the constants this module writes. Every
    /// other test here compares `method_data.method` with
    /// [`METHOD_ESTATE_UPDATE_INFO`] or [`METHOD_SET_ACCESS`], which is the
    /// value the builder put there, so a constant that dropped the NUL
    /// `Utils.StringToBytes` appends (6521 and 6701) would keep all of them
    /// green while the packet carried a length the pin's does not.
    ///
    /// `AgentData` is three `LLUUID`s, so byte 48 of the encoded body is
    /// `MethodData`'s `Variable 1` length (`message_template.msg` 5766-5770),
    /// and the two strings are the fixture's own `reencoded` rows read at that
    /// offset: `floater owner packet 0` and `floater owner packet 1`.
    #[test]
    fn the_method_names_are_the_measured_bytes_on_the_wire() {
        use ferroan_protocol::{Msg, Writer};
        let packets = estate_floater(&RegionInfoModel::default(), Uuid::nil(), Uuid::nil());
        let measured = [
            (0usize, "11657374617465757064617465696e666f00"),
            (1, "0a73657461636365737300"),
        ];
        for (index, expected) in measured {
            let mut writer = Writer::new();
            packets[index].encode_body(&mut writer);
            assert_eq!(
                hex(&writer.buf[48..48 + expected.len() / 2]),
                expected,
                "packet {index}'s method field"
            );
        }
    }

    /// The four lists in `SendEstateLists`' order (520-537): managers code 8,
    /// allowed agents code 1, allowed groups code 2, banned users code 4.
    #[test]
    fn the_four_lists_come_in_the_pins_order_with_their_own_codes() {
        let mut model = RegionInfoModel::default();
        model.estate.managers = vec![Uuid::from_u128(1)];
        model.estate.allowed = vec![Uuid::from_u128(2), Uuid::from_u128(3)];
        model.estate.groups = vec![Uuid::from_u128(4)];
        model.estate.bans = vec![ban(Uuid::from_u128(5))];
        let packets = estate_floater(&model, Uuid::nil(), Uuid::nil());
        let codes: Vec<String> = packets[1..]
            .iter()
            .map(|packet| text(&packet.param_list, 1))
            .collect();
        assert_eq!(codes, ["8", "1", "2", "4"]);
        // One id each, so one packet per list, and the id is the list's own.
        // The four expected blocks are the `floater many` capture's own `uuid=`
        // rows for ids 1, 2, 4 and 5: the sixteen bytes the pin wrote, and not
        // `Uuid::as_bytes`, which is the conversion the builder fills the
        // parameter with and would answer a reversed order too.
        let ids: Vec<String> = packets[1..]
            .iter()
            .map(|packet| hex(&packet.param_list[6].parameter))
            .collect();
        assert_eq!(
            ids[0], "00000000000000000000000000000001",
            "id 1, `many packet 1 param 7`"
        );
        assert_eq!(
            ids[1], "00000000000000000000000000000002",
            "id 2, `many packet 1 param 8`"
        );
        assert_eq!(
            ids[2], "00000000000000000000000000000004",
            "id 4, `many packet 1 param 10`"
        );
        assert_eq!(
            ids[3], "00000000000000000000000000000005",
            "id 5, `many packet 1 param 11`"
        );
        // The managers packet is the only one whose fifth count is not "0".
        assert_eq!(text(&packets[1].param_list, 5), "1");
        assert_eq!(text(&packets[2].param_list, 2), "2");
        assert_eq!(text(&packets[3].param_list, 3), "1");
        assert_eq!(text(&packets[4].param_list, 4), "1");
        for packet in &packets[1..] {
            assert_eq!(packet.method_data.method, METHOD_SET_ACCESS);
        }
    }

    /// `SendEstateList` is a `do`/`while` (6507-6564): an empty list still
    /// sends one packet with four `"0"` counts, and 64 ids send 63 and then 1.
    /// A port that skipped an empty list, or that cut at 64, would send a
    /// different number of packets.
    #[test]
    fn an_empty_list_still_sends_one_packet_and_a_long_one_is_cut_at_63() {
        let empty = estate_floater(&RegionInfoModel::default(), Uuid::nil(), Uuid::nil());
        assert_eq!(empty.len(), 5, "the detail packet and four empty lists");
        for packet in &empty[1..] {
            assert_eq!(packet.param_list.len(), 6, "no id blocks");
            for index in 2..6 {
                assert_eq!(text(&packet.param_list, index), "0");
            }
        }
        let mut model = RegionInfoModel::default();
        model.estate.managers = (0..64_u128).map(Uuid::from_u128).collect();
        let packets = estate_floater(&model, Uuid::nil(), Uuid::nil());
        let lists: Vec<&msgs::EstateOwnerMessage> = packets
            .iter()
            .filter(|packet| packet.method_data.method == METHOD_SET_ACCESS)
            .collect();
        // The managers list is cut in two and the three empty lists each send
        // the one packet their `do`/`while` writes anyway.
        assert_eq!(
            lists.len(),
            5,
            "63 and the remainder, then three empty lists"
        );
        assert_eq!(lists[0].param_list.len(), 6 + 63);
        assert_eq!(text(&lists[0].param_list, 5), "63");
        assert_eq!(lists[1].param_list.len(), 6 + 1);
        assert_eq!(text(&lists[1].param_list, 5), "1");
        // The order is the store's order, cut in two, and the two blocks are
        // the `floater many` capture's own `uuid=` rows for the first id and
        // for the remainder's.
        assert_eq!(
            hex(&lists[0].param_list[6].parameter),
            "00000000000000000000000000000000",
            "the first id, `many packet 1 param 6`"
        );
        assert_eq!(
            hex(&lists[1].param_list[6].parameter),
            "0000000000000000000000000000003f",
            "the remainder's id, `many packet 2 param 6`"
        );
    }

    /// `SendBannedUserList` (6621-6633) skips a zero `BannedUserID` and keeps
    /// the rest in the store's order. A port that sent every row, or that
    /// sorted them, would send a different list.
    #[test]
    fn a_zero_ban_is_dropped_and_the_rest_keep_the_store_order() {
        let mut model = RegionInfoModel::default();
        model.estate.bans = vec![
            ban(Uuid::from_u128(9)),
            ban(Uuid::nil()),
            ban(Uuid::from_u128(7)),
        ];
        let packets = estate_floater(&model, Uuid::nil(), Uuid::nil());
        let bans = packets.last().expect("the bans list");
        assert_eq!(text(&bans.param_list, 1), "4");
        assert_eq!(
            text(&bans.param_list, 4),
            "2",
            "the zero row is not counted"
        );
        assert_eq!(bans.param_list.len(), 8);
        // The two kept rows in the store's order, the blocks the `floater many`
        // capture's `uuid=` rows record for ids 9 and 7.
        assert_eq!(
            hex(&bans.param_list[6].parameter),
            "00000000000000000000000000000009",
            "id 9, `many packet 1 param 15`"
        );
        assert_eq!(
            hex(&bans.param_list[7].parameter),
            "00000000000000000000000000000007",
            "id 7, `many packet 1 param 13`"
        );
    }

    /// A text parameter wider than the one-byte length the template gives is
    /// cut at 255 bytes and reported, the way [`crate::region_info`]'s two
    /// text fields are. The estate name and the abuse email both reach this.
    #[test]
    fn a_long_text_parameter_is_cut_and_reported() {
        // Held for the whole test: `ferroan_limit_hits_total` is
        // process-global and cargo runs one binary's tests in parallel, so the
        // count below is only this test's while the lock held is.
        let _limits = crate::parcels::limits_lock();
        let mut model = RegionInfoModel::default();
        model.estate.estate_name = "x".repeat(400);
        model.estate.abuse_email = String::new();
        let before = crate::parcels::limit_hits(ESTATE_FLOATER_TEXT, "truncate");
        let packets = estate_floater(&model, Uuid::nil(), Uuid::nil());
        let after = crate::parcels::limit_hits(ESTATE_FLOATER_TEXT, "truncate");
        assert_eq!(
            after,
            before + 1,
            "the cut reports estate.floater-text once"
        );
        let parameter = &packets[0].param_list[0].parameter;
        assert_eq!(parameter.len(), 255);
        assert_eq!(parameter[254], 0, "the NUL terminator is the last byte");
        assert!(parameter[..254].iter().all(|byte| *byte == b'x'));
    }

    /// The fixture's estate replayed. `FloaterEstate` in
    /// `tools/region-write-oracle/Program.cs` installs these nine
    /// `EstateSettings` fields and the two `RegionSettings` covenant fields on
    /// the pin's own scene and leaves the other sixteen bools at the pin's
    /// initialisers, which is what [`RegionInfoModel::default`] mirrors. The
    /// rows are `floater owner` in `fixtures/region-write/cases/floater.txt`, taken
    /// through the pin's own `getinfo` case (11024–11029), its own private
    /// handler, its own scene and its own packet classes: the detail packet's
    /// ten `hex=` parameter rows and the four lists' six count rows each, and
    /// the eight `uuid=` rows the pin's decoder read off the id parameters.
    #[test]
    fn the_fixture_estate_replays_the_measured_rows() {
        let invoice =
            Uuid::parse_str("00000000-0000-0000-0000-0000000000e1").expect("a fixture id");
        let packets = estate_floater(&fixture_estate(), id(0xd1), invoice);

        // `floater owner datagrams -> 5`.
        assert_eq!(packets.len(), 5, "the detail packet and the four lists");

        // Packet 0: `method=estateupdateinfo`, both ids nil (6698–6701 write
        // neither), ten parameters, and the ten hex rows in order. Parameter 3
        // is the `estateflags fresh` word, 336756774.
        let detail = &packets[0];
        assert_eq!(detail.method_data.method, METHOD_ESTATE_UPDATE_INFO);
        assert_eq!(detail.method_data.invoice, invoice);
        assert_eq!(detail.agent_data.agent_id, Uuid::nil());
        assert_eq!(detail.agent_data.session_id, Uuid::nil());
        assert_eq!(detail.param_list.len(), 10);
        let measured = [
            "466572726f616e20466c6f617465722045737461746500",
            "30303030303030302d303030302d303030302d303030302d30303030303030303030643100",
            "31323000",
            "33333637353637373400",
            "3000",
            "3700",
            "30303030303030302d303030302d303030302d303030302d30303030303030303030643200",
            "3137363437323030303000",
            "3100",
            "616275736540666c6f617465722e6578616d706c652e7465737400",
        ];
        for (index, row) in measured.iter().enumerate() {
            assert_eq!(
                hex(&detail.param_list[index].parameter),
                *row,
                "param {index}"
            );
        }

        // Packets 1 to 4: the four lists in `SendEstateLists`' order, each
        // carrying the agent and the session `SendEstateList` writes (6518–6519)
        // and the counts its own code selects (6533–6551). The session is the
        // circuit's here, so it stays nil in the frame and the circuit stamps it.
        // The six count rows and the id blocks are the capture's own: each id
        // is the `uuid=` row the pin's decoder read off that packet's parameter,
        // the sixteen bytes it wrote and not `Uuid::as_bytes`, which is the
        // conversion the builder fills the parameter with.
        let lists: [(u32, [&str; 6], &[&str]); 4] = [
            (
                8,
                ["31323000", "3800", "3000", "3000", "3000", "3200"],
                &[
                    "000000000000000000000000000000d3",
                    "000000000000000000000000000000d4",
                ],
            ),
            (
                1,
                ["31323000", "3100", "3300", "3000", "3000", "3000"],
                &[
                    "000000000000000000000000000000d5",
                    "000000000000000000000000000000d6",
                    "000000000000000000000000000000d7",
                ],
            ),
            (
                2,
                ["31323000", "3200", "3000", "3100", "3000", "3000"],
                &["000000000000000000000000000000d8"],
            ),
            (
                4,
                ["31323000", "3400", "3000", "3000", "3200", "3000"],
                &[
                    "000000000000000000000000000000d9",
                    "000000000000000000000000000000da",
                ],
            ),
        ];
        for (index, (code, counts, ids)) in lists.into_iter().enumerate() {
            let packet = &packets[index + 1];
            assert_eq!(
                packet.method_data.method,
                METHOD_SET_ACCESS,
                "packet {}",
                index + 1
            );
            assert_eq!(packet.method_data.invoice, invoice);
            assert_eq!(packet.agent_data.agent_id, id(0xd1), "packet {}", index + 1);
            assert_eq!(
                packet.param_list.len(),
                6 + ids.len(),
                "packet {}",
                index + 1
            );
            assert_eq!(hex(&packet.param_list[0].parameter), counts[0]);
            // The code's own text and the NUL `Utils.StringToBytes` appends.
            let mut code_field = code.to_string().into_bytes();
            code_field.push(0);
            assert_eq!(
                hex(&packet.param_list[1].parameter),
                hex(&code_field),
                "packet {} code",
                index + 1
            );
            for slot in 2..6 {
                assert_eq!(
                    hex(&packet.param_list[slot].parameter),
                    counts[slot],
                    "packet {} count {}",
                    index + 1,
                    slot
                );
            }
            for (offset, expected) in ids.iter().copied().enumerate() {
                assert_eq!(
                    hex(&packet.param_list[6 + offset].parameter),
                    expected,
                    "packet {} id {}",
                    index + 1,
                    offset
                );
            }
        }
    }

    /// The fixture's other two captures. `floater fresh` is a region with no
    /// estate row, whose ten parameters are the `EstateSettings` and
    /// `RegionSettings` initialisers this model mirrors — including the empty
    /// abuse email, which `Utils.StringToBytes` answers with an empty field and
    /// not a NUL, and the flags word, which is the fresh one again because the
    /// sixteen bools are the pin's. `floater many` is 64 managers, cut into 63
    /// and then 1, so the reply is six packets.
    #[test]
    fn the_fresh_and_the_many_estates_replay_their_rows() {
        let invoice =
            Uuid::parse_str("00000000-0000-0000-0000-0000000000e1").expect("a fixture id");

        // `floater fresh datagrams -> 5` and its ten parameter rows. The owner
        // is the viewer here: the row puts the viewer in `EstateSettings`'
        // `EstateOwner` to reach the send path, whose initializer is the nil
        // UUID the gate refuses (`floater fresh owner-initializer`).
        let mut fresh = RegionInfoModel::default();
        fresh.estate.owner = id(0xe2);
        let packets = estate_floater(&fresh, id(0xe2), invoice);
        assert_eq!(packets.len(), 5, "floater fresh datagrams");
        let measured = [
            "4d792045737461746500", // "My Estate", the name's initializer
            "30303030303030302d303030302d303030302d303030302d30303030303030303030653200",
            "3000",                 // the estate id, 0
            "33333637353637373400", // the fresh flags word
            "3000",                 // sunPosition, the literal 0
            "3100",                 // the parent estate, 1
            "30303030303030302d303030302d303030302d303030302d30303030303030303030303000",
            "3000", // the covenant's change stamp, 0
            "3100", // the literal "1" at 6719
            "",     // the empty abuse email
        ];
        let detail = &packets[0].param_list;
        assert_eq!(detail.len(), 10);
        for (index, row) in measured.iter().enumerate() {
            assert_eq!(hex(&detail[index].parameter), *row, "fresh param {index}");
        }

        // `floater many datagrams -> 6`: 63 managers and then the remainder.
        let mut many = RegionInfoModel::default();
        many.estate.managers = (0..64_u128).map(Uuid::from_u128).collect();
        let packets = estate_floater(&many, id(0xd1), invoice);
        assert_eq!(packets.len(), 6, "floater many datagrams");
        assert_eq!(packets[1].param_list.len(), 6 + 63, "the first chunk");
        assert_eq!(
            text(&packets[1].param_list, 5),
            "63",
            "the first chunk's count"
        );
        assert_eq!(
            hex(&packets[1].param_list[6].parameter),
            "00000000000000000000000000000000",
            "the first id, `many packet 1 param 6`"
        );
        assert_eq!(
            hex(&packets[1].param_list[68].parameter),
            "0000000000000000000000000000003e",
            "the last of the first chunk, `many packet 1 param 68`"
        );
        assert_eq!(packets[2].param_list.len(), 6 + 1, "the remainder");
        assert_eq!(
            text(&packets[2].param_list, 5),
            "1",
            "the remainder's count"
        );
        assert_eq!(
            hex(&packets[2].param_list[6].parameter),
            "0000000000000000000000000000003f",
            "the remainder's id, `many packet 2 param 6`"
        );
        // The three empty lists still each send the one packet their
        // `do`/`while` writes anyway.
        for (index, packet) in packets.iter().enumerate().skip(3) {
            assert_eq!(packet.param_list.len(), 6, "packet {index}");
        }
    }

    /// The fixture's estate: `FloaterEstate`'s defaults, whose ids are the last
    /// byte of the `…00d1` to `…00da` the rows carry.
    fn fixture_estate() -> RegionInfoModel {
        let mut model = RegionInfoModel::default();
        model.estate.estate_id = 120;
        model.estate.estate_name = "Ferroan Floater Estate".to_owned();
        model.estate.owner = id(0xd1);
        model.estate.abuse_email = "abuse@floater.example.test".to_owned();
        model.estate.parent_estate_id = 7;
        model.settings.covenant = id(0xd2);
        model.settings.covenant_changed = 1764720000;
        model.estate.managers = vec![id(0xd3), id(0xd4)];
        model.estate.allowed = vec![id(0xd5), id(0xd6), id(0xd7)];
        model.estate.groups = vec![id(0xd8)];
        // The zero row `SendBannedUserList` skips (6628–6629) sits between the
        // two the list keeps, so the order is the store's and not sorted.
        model.estate.bans = vec![ban(id(0xd9)), ban(Uuid::nil()), ban(id(0xda))];
        model
    }

    fn id(low: u128) -> Uuid {
        Uuid::from_u128(low)
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    fn ban(banned: Uuid) -> crate::estate_store::EstateBan {
        crate::estate_store::EstateBan {
            banned,
            banner: Uuid::nil(),
            time: 0,
        }
    }

    /// One parameter's text, the inverse of [`parameter`]: the cut helper's
    /// NUL dropped, as the pin's `Utils.BytesToString` reads it back.
    fn text(params: &[estate_owner_message::ParamList], index: usize) -> String {
        let field = &params[index].parameter;
        let field = field.strip_suffix(&[0]).unwrap_or(field);
        String::from_utf8_lossy(field).into_owned()
    }
}
