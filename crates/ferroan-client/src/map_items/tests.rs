// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The item reply's bytes, against `LLClientView.SendMapItemReply`
//! (`LLClientView.cs` 2037-2110) at Pin10.
//!
//! Every expectation here is a number the C# computes, walked by hand from the
//! lines cited below and checked against the shape the pinned writer produces:
//! the ten-byte header at 2030-2035, the agent id at 10 (2044), the flag at 26
//! (2045), the item type at 30 (2048), the count at 34 (2050) and the rows from
//! 35 (2064-2073). The cut is the pin's own arm arithmetic (2054, 2075, 2096).
//! A Ferroan value that only agreed with another Ferroan value would not match,
//! so the numbers are written out rather than derived from [`item_replies`].
//!
//! `tools/world-map-oracle`'s `items` group records the pinned writer's own
//! datagrams for the same batches, and `fixtures/world-map/items.json` holds
//! them; `the_pin_s_datagrams_are_reproduced_byte_for_byte` below compares the
//! two, and `the_recording_s_cut_is_the_cut_the_arm_says` decodes the cut off
//! the recording rather than recomputing it here.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use ferroan_protocol::packet::build_packet;
use serde_json::Value;
use std::path::PathBuf;

/// `MapBlockItemHeader` (LLClientView.cs 2030-2035) with a zero sequence
/// number: `Helpers.MSG_RELIABLE`, four zero sequence bytes, a zero extra, then
/// `FF FF 01 9B` — ID 411 big-endian, which is what `MsgId::Low(411)` writes.
/// `Helpers.MSG_RELIABLE` is `0x40`, as the pinned writer's own
/// `MapBlockReply` datagrams in `fixtures/world-map/blocks.json` show: they
/// begin `40 00 00 00 01 00 ff ff 01 99`, the same ten bytes with a sequence
/// number the send path had stamped.
const HEADER: [u8; 10] = [
    0x40, 0, 0, 0, 0, 0, // reliable, sequence number, extra
    0xFF, 0xFF, 0x01, 0x9B, // ID 411
];

/// The agent every case answers for, and a flag word and an item type that are
/// not zero so a field the writer drops is visible.
const AGENT: Uuid = Uuid::from_u128(0x0744_0000_0000_0000_0000_0000_0000_0000);
const FLAGS: u32 = 0x0001_FFFF;
const TYPE: u32 = item_type::AGENT_LOCATIONS;

/// One datagram as the circuit would send it: the packet the serve loop builds
/// for a `MapItemReply` on the Land category.
fn datagram(message: &MapItemReply) -> Vec<u8> {
    let mut out = Vec::new();
    // The writer is fallible since Q884: a variable block list past the 255
    // count byte is refused whole rather than sent with a wrapped count
    // (`build_packet`, TB455). Every batch here is cut by the arm at most one
    // datagram's worth of rows, so the refusal is unreachable and a case that
    // ever grows past it should say so rather than compare a truncated
    // datagram.
    build_packet(message, 0, true, false, &[], &mut out)
        .expect("the batch is cut to one datagram, so its item list is past no count byte");
    out
}

/// The u32 the pin's `Utils.UIntToBytesSafepos` writes at `pos`, little-endian.
fn word(bytes: &[u8], pos: usize) -> u32 {
    u32::from_le_bytes(bytes[pos..pos + 4].try_into().unwrap())
}

/// `n` items whose name field is exactly `field` bytes long on the wire, so a
/// case can be sized by arithmetic rather than by running the port.
fn items(n: usize, name: &str) -> Vec<MapItem> {
    (0..n)
        .map(|index| MapItem {
            x: 100 + index as u32,
            y: 200 + index as u32,
            id: Uuid::from_u128(index as u128),
            name: name.to_owned(),
            extra: index as i32,
            extra2: -(index as i32),
        })
        .collect()
}

/// The length one item occupies: 32 fixed bytes, the length byte and the name
/// field. LLClientView.cs 2064-2073.
fn row_size(name: &str) -> usize {
    ROW_FIXED + 1 + name_field(name, NAME_FIELD).len()
}

#[test]
fn an_empty_batch_sends_nothing_at_all() {
    // 2103: `if (count > 0)`. A region with no green dots and no land for sale
    // answers a `MapItemRequest` with silence, not with an empty reply.
    assert!(item_replies(AGENT, FLAGS, TYPE, &[]).is_empty());
}

#[test]
fn one_item_lays_the_header_the_agent_the_flag_and_the_type() {
    let messages = item_replies(AGENT, FLAGS, TYPE, &items(1, "Home"));
    assert_eq!(messages.len(), 1);
    let bytes = datagram(&messages[0]);

    assert_eq!(&bytes[..HEADER.len()], &HEADER[..]);
    // `m_agentId.ToBytes(data, 10)` (2044).
    assert_eq!(&bytes[10..26], AGENT.as_bytes());
    // `Utils.UIntToBytesSafepos(flags, data, 26)` (2045) — raw, no mask.
    assert_eq!(word(&bytes, 26), FLAGS);
    // `Utils.UIntToBytesSafepos(mapitemtype, data, 30)` (2048).
    assert_eq!(word(&bytes, 30), TYPE);
    // `data[countpos] = (byte)count` (2105), `countpos` 34.
    assert_eq!(bytes[34], 1);
    // The row: x, y, id, Extra, Extra2, then the length byte and the name.
    assert_eq!(word(&bytes, 35), 100);
    assert_eq!(word(&bytes, 39), 200);
    assert_eq!(&bytes[43..59], Uuid::from_u128(0).as_bytes());
    assert_eq!(i32::from_le_bytes(bytes[59..63].try_into().unwrap()), 0);
    assert_eq!(i32::from_le_bytes(bytes[63..67].try_into().unwrap()), 0);
    assert_eq!(bytes[67], 5);
    assert_eq!(&bytes[68..73], b"Home\0");
    // `buf.DataLength = pos` (2107): 35 plus the row.
    assert_eq!(bytes.len(), 35 + row_size("Home"));
}

#[test]
fn an_empty_name_is_an_empty_field_with_no_terminator() {
    // `if (srcstr.Length == 0) return 0;` (Util.cs 2976-2977), so the length
    // byte is 0 and no NUL follows (2072-2073).
    let messages = item_replies(AGENT, FLAGS, TYPE, &items(1, ""));
    let bytes = datagram(&messages[0]);
    assert_eq!(bytes[67], 0);
    assert_eq!(bytes.len(), 35 + ROW_FIXED + 1);
}

#[test]
fn the_name_field_carries_its_terminator_inside_its_length() {
    // `int len = Util.osUTF8Getbytes(mr.name, data, pos + 1, 255, true);
    // data[pos++] = (byte)len;` (2070-2071) with `Util.cs` 3062-3067 adding the
    // NUL to the count. The name starts at `pos + 1`, one byte past the length.
    let messages = item_replies(
        AGENT,
        FLAGS,
        TYPE,
        &items(1, "A very long parcel name indeed"),
    );
    let bytes = datagram(&messages[0]);
    let len = bytes[67] as usize;
    assert_eq!(len, b"A very long parcel name indeed".len() + 1);
    assert_eq!(&bytes[68..68 + len], b"A very long parcel name indeed\0");
}

#[test]
fn a_name_over_the_bound_is_cut_to_254_bytes_and_a_terminator() {
    // `dstlen = maxdstlen - 1` = 254 (Util.cs 2993) and the loop runs while
    // `dst < dstend` (3002), so 300 ASCII characters write 254 and the
    // terminator makes 255 — `NAME_FIELD`'s whole field.
    let long = "a".repeat(300);
    let messages = item_replies(AGENT, FLAGS, TYPE, &items(1, &long));
    let bytes = datagram(&messages[0]);
    assert_eq!(bytes[67], 255);
    assert_eq!(&bytes[68..68 + 254], &b"a".repeat(254)[..]);
    assert_eq!(bytes[68 + 254], 0);
    assert_eq!(bytes.len(), 35 + ROW_FIXED + 256);
}

#[test]
fn a_multibyte_name_is_cut_on_the_byte_bound_not_the_character_bound() {
    // The loop's stop is `dst < dstend` in bytes (Util.cs 3000-3002) while the
    // source stop is 254 UTF-16 code units (2993-2994), so 200 two-byte
    // characters write 127 of them and no more.
    let accents = "é".repeat(200);
    let messages = item_replies(AGENT, FLAGS, TYPE, &items(1, &accents));
    let bytes = datagram(&messages[0]);
    assert_eq!(bytes[67], 255);
    let mut want = Vec::new();
    for _ in 0..127 {
        want.extend_from_slice("é".as_bytes());
    }
    want.push(0);
    assert_eq!(&bytes[68..68 + want.len()], &want[..]);
}

#[test]
fn a_name_ending_in_a_nul_gets_no_second_terminator() {
    // The tail is `if (NullTerm && ret > 0 && *(dst - 1) != 0)` (Util.cs 3063):
    // the terminator is added only when the last byte written is not already a
    // NUL, and `ret` counts the bytes written, not the field. A name whose last
    // character is U+0000 writes that NUL as its own byte (3009), so the
    // field ends on one and no second is appended. A port that pushed the
    // terminator unconditionally would write three bytes here and read the
    // length byte as 3, and the recording's cases would not show it — none of
    // their names ends in a NUL — so it is pinned here instead.
    let messages = item_replies(AGENT, FLAGS, TYPE, &items(1, "A\0"));
    let bytes = datagram(&messages[0]);
    assert_eq!(bytes[67], 2);
    assert_eq!(&bytes[68..70], b"A\0");
    assert_eq!(bytes.len(), 35 + ROW_FIXED + 1 + 2);
}

#[test]
fn a_batch_is_cut_where_the_arm_says_and_the_crossing_row_carries() {
    // 33 rows of 35 bytes. The arm is `MAXPAYLOAD - 35` = 1165 (2054) and a row
    // is taken while `pos < capacity` (2075), so `35 + 35n < 1165` holds to
    // n = 32 and fails at n = 33: 32 rows in the first datagram, and the 33rd
    // copied to the head of the second (2084-2096).
    let all = items(33, "A");
    assert_eq!(row_size("A"), 35);
    let messages = item_replies(AGENT, FLAGS, TYPE, &all);
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[0].data.len(), 32);
    assert_eq!(messages[1].data.len(), 1);
    assert_eq!(messages[1].data[0], row(&all[32]));
    let first = datagram(&messages[0]);
    assert_eq!(first[34], 32);
    assert_eq!(first.len(), 35 + 32 * 35);
    assert_eq!(datagram(&messages[1]).len(), 35 + 35);
}

#[test]
fn the_arm_is_not_the_whole_payload() {
    // A datagram ends below `MAXPAYLOAD - 35`, not below `MAXPAYLOAD`: the arm
    // is armed once at 2054 and never re-charged per row, so the last 35 bytes
    // of the payload go unused. An arm read as `pos < MAXPAYLOAD` would take a
    // 33rd row here.
    let all = items(34, "A");
    let messages = item_replies(AGENT, FLAGS, TYPE, &all);
    assert_eq!(messages[0].data.len(), 32);
    // The room an arm read as `pos < MAXPAYLOAD` would have left is 35 bytes,
    // exactly one short row, and it goes unused.
    assert_eq!(datagram(&messages[0]).len(), 35 + 32 * row_size("A"));
    assert_eq!(MAX_PAYLOAD - datagram(&messages[0]).len(), 1200 - 1155);
}

#[test]
fn a_row_landing_exactly_on_the_arm_is_not_taken() {
    // The arm's value to the byte, which 35-byte and 38-byte rows cannot show:
    // their positions pass 1165 and 1166 alike without landing on either, so a
    // header read as 34 arms at 1166 and cuts them at the same row. Five
    // 226-byte rows put the fifth at `35 + 5 × 226` = 1165 exactly, and the
    // test is `pos < capacity` (2075), so it is not taken.
    let name = "a".repeat(192);
    let all = items(5, &name);
    assert_eq!(row_size(&name), 226);
    assert_eq!(ITEM_HEADER + 5 * 226, MAX_PAYLOAD - ITEM_HEADER);
    let messages = item_replies(AGENT, FLAGS, TYPE, &all);
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[0].data.len(), 4);
    assert_eq!(messages[1].data.len(), 1);
    assert_eq!(messages[1].data[0], row(&all[4]));
    assert_eq!(datagram(&messages[0]).len(), 35 + 4 * 226);
    // The crossing row leaves alone. A header read as 34 would arm at 1166,
    // take this row and send a single datagram of exactly the arm's own length.
    assert_eq!(datagram(&messages[1]).len(), 35 + 226);
}

#[test]
fn a_cut_datagram_that_carries_a_long_row_re_arms_lower() {
    // 288-byte rows (a 255-byte name field) and six of them. The first arm is
    // 1165, so `35 + 288n < 1165` holds to n = 3 and the fourth row cuts; the
    // new arm is `MAXPAYLOAD - (288 + 35)` = 877 (2096-2097), which is lower
    // than the first because the carried row now sits inside the datagram. That
    // arm takes the carried row and one more and no more, so the sixth cuts too
    // and the batch leaves as three datagrams. Five rows would leave as two and
    // would witness nothing: at five the second arm takes the same two rows
    // whether it is 877 or the first datagram's 1165, so a charge that forgot
    // the carried row's own bytes would pass. Six is the fewest that tells them
    // apart.
    let long = "a".repeat(300);
    let all = items(6, &long);
    assert_eq!(row_size(&long), 288);
    let messages = item_replies(AGENT, FLAGS, TYPE, &all);
    assert_eq!(messages.len(), 3);
    assert_eq!(messages[0].data.len(), 3);
    assert_eq!(messages[1].data.len(), 2);
    assert_eq!(messages[2].data.len(), 1);
    assert_eq!(messages[1].data[0], row(&all[3]));
    assert_eq!(datagram(&messages[0]).len(), 35 + 3 * 288);
    assert_eq!(datagram(&messages[1]).len(), 35 + 2 * 288);
    assert_eq!(datagram(&messages[2]).len(), 35 + 288);
    // Every datagram stays inside the payload the pin's own `MAXPAYLOAD` names.
    for message in &messages {
        assert!(datagram(message).len() <= MAX_PAYLOAD);
    }
}

#[test]
fn the_datagrams_share_everything_but_the_count() {
    // 2081 copies `data[0..34]` into the new buffer, so the agent, the flag and
    // the item type are the same in every datagram of a batch and only the
    // count byte at 34 differs.
    let all = items(40, "Home");
    let messages = item_replies(AGENT, FLAGS, TYPE, &all);
    assert!(messages.len() > 1);
    let first = datagram(&messages[0]);
    for message in &messages {
        let bytes = datagram(message);
        assert_eq!(&bytes[..34], &first[..34]);
        assert_eq!(bytes[34] as usize, message.data.len());
        assert!(bytes[34] > 0);
    }
    let taken: usize = messages.iter().map(|message| message.data.len()).sum();
    assert_eq!(taken, 40);
}

#[test]
fn the_flag_is_written_raw_and_not_masked_to_16_bits() {
    // `SendMapItemReply` never masks the flag (2045): the low 16 bits are taken
    // by the module's remote-fetch path, once at `WorldMapModule.cs` 866 and
    // again on a cached answer's re-send at 676, and its local paths hand the
    // word over raw (444, 462, 513, 567, 584, 625). The writer passes the whole
    // word through, so a caller that did not mask gets the high bits out.
    let messages = item_replies(AGENT, 0xFFFF_FFFF, TYPE, &items(1, "A"));
    let bytes = datagram(&messages[0]);
    assert_eq!(word(&bytes, 26), 0xFFFF_FFFF);
}

#[test]
fn the_item_type_is_echoed_from_the_call() {
    // The pin's own callers name the type they answer with: green dots go out
    // as 6, a telehub as 1, and land for sale as 7 or 10 by maturity
    // (WorldMapModule.cs 567, 584, 590-592 and 625), which need not be the
    // type the request asked for.
    for kind in [
        item_type::TELEHUB,
        item_type::AGENT_LOCATIONS,
        item_type::LAND_FOR_SALE,
        item_type::ADULT_LAND_FOR_SALE,
    ] {
        let messages = item_replies(AGENT, FLAGS, kind, &items(1, "A"));
        assert_eq!(word(&datagram(&messages[0]), 30), kind);
    }
}

#[test]
fn a_row_keeps_its_own_fields_and_the_negative_extras() {
    // `Utils.IntToBytesSafepos` writes `Extra` and `Extra2` as signed words
    // (2067-2068), so a negative area or price goes out as its two's complement.
    let one = MapItem {
        x: u32::MAX,
        y: 0,
        id: Uuid::from_u128(u128::MAX),
        name: "Sold".to_owned(),
        extra: i32::MIN,
        extra2: -1,
    };
    let messages = item_replies(
        AGENT,
        FLAGS,
        item_type::LAND_FOR_SALE,
        std::slice::from_ref(&one),
    );
    let bytes = datagram(&messages[0]);
    assert_eq!(word(&bytes, 35), u32::MAX);
    assert_eq!(word(&bytes, 39), 0);
    assert_eq!(&bytes[43..59], Uuid::from_u128(u128::MAX).as_bytes());
    assert_eq!(
        i32::from_le_bytes(bytes[59..63].try_into().unwrap()),
        i32::MIN
    );
    assert_eq!(i32::from_le_bytes(bytes[63..67].try_into().unwrap()), -1);
    assert_eq!(&bytes[68..73], b"Sold\0");
    assert_eq!(messages[0].data[0], row(&one));
}
// ------------------------------------------------------- the pin's datagrams ----

/// The recording `cargo xtask world-map generate` writes from the pinned
/// `SendMapItemReply`, repeated by `cargo xtask world-map verify`.
fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/world-map")
        .join(name)
}

fn unhex(text: &str) -> Vec<u8> {
    let text = text.as_bytes();
    assert!(
        text.len().is_multiple_of(2),
        "an odd hex length is not bytes"
    );
    text.chunks(2)
        .map(|pair| {
            let high = (pair[0] as char).to_digit(16).expect("a hex digit");
            let low = (pair[1] as char).to_digit(16).expect("a hex digit");
            (high * 16 + low) as u8
        })
        .collect()
}

/// The datagram `build_packet` frames for one reply, with the sequence number
/// the pin's own harness left on its captured datagrams.
fn sent(message: &MapItemReply) -> Vec<u8> {
    let mut out = Vec::new();
    build_packet(message, 1, true, false, &[], &mut out)
        .expect("the batch is cut to one datagram, so its item list is past no count byte");
    out
}

/// Every datagram the pinned writer produced for every case, reproduced byte
/// for byte.
///
/// The first six bytes are the LLUDP header the send path stamps — the flags,
/// this circuit's sequence number and the extra byte — so they are compared
/// field by field as `world_map`'s block comparison does, and everything from
/// the packet number on is compared whole. That is bytes 6 onward: `FF FF 01 9B`
/// for ID 411, the agent id, the flag, the item type, the count and the rows,
/// which is all `SendMapItemReply` writes (LLClientView.cs 2043-2073).
#[test]
fn the_pin_s_datagrams_are_reproduced_byte_for_byte() {
    let text =
        std::fs::read_to_string(fixture("items.json")).expect("fixtures/world-map/items.json");
    let recorded: Value = serde_json::from_str(&text).expect("items.json");
    let cases = recorded["cases"].as_array().expect("cases");
    assert_eq!(
        cases.len(),
        15,
        "ItemCases.cs records {} cases",
        cases.len()
    );
    let mut checked = 0;
    for case in cases {
        let name = case["name"].as_str().expect("a name");
        let agent = Uuid::parse_str(case["agent"].as_str().expect("an agent")).expect("an agent");
        let flags = case["flags"].as_u64().expect("flags") as u32;
        let item_type = case["item_type"].as_u64().expect("an item type") as u32;
        let rows: Vec<MapItem> = case["items"]
            .as_array()
            .unwrap_or_else(|| panic!("{name} has no items"))
            .iter()
            .map(|row| MapItem {
                x: row["x"].as_u64().expect("x") as u32,
                y: row["y"].as_u64().expect("y") as u32,
                id: Uuid::parse_str(row["id"].as_str().expect("an id")).expect("an id"),
                name: row["name"].as_str().expect("a name").to_owned(),
                extra: row["extra"].as_i64().expect("extra") as i32,
                extra2: row["extra2"].as_i64().expect("extra2") as i32,
            })
            .collect();
        assert_eq!(
            case["item_count"].as_u64().expect("an item count") as usize,
            rows.len(),
            "{name}: the recording's own count"
        );
        let made: Vec<Vec<u8>> = item_replies(agent, flags, item_type, &rows)
            .iter()
            .map(sent)
            .collect();
        let theirs: Vec<Vec<u8>> = case["datagrams"]
            .as_array()
            .unwrap_or_else(|| panic!("{name} has no datagrams"))
            .iter()
            .map(|datagram| {
                let bytes = unhex(datagram["hex"].as_str().expect("hex"));
                assert_eq!(
                    datagram["length"].as_u64().expect("a length") as usize,
                    bytes.len(),
                    "{name}: the recording's own length"
                );
                bytes
            })
            .collect();
        assert_eq!(
            made.len(),
            theirs.len(),
            "{name}: Ferroan cut {} datagrams, the pin cut {}",
            made.len(),
            theirs.len()
        );
        for (index, (ours, recorded)) in made.iter().zip(&theirs).enumerate() {
            assert_eq!(ours.len(), recorded.len(), "{name} datagram {index} length");
            assert_eq!(ours[0], 0x40, "{name} datagram {index} is not reliable");
            assert_eq!(ours[5], 0, "{name} datagram {index} has an extra header");
            assert_eq!(
                &ours[6..],
                &recorded[6..],
                "{name} datagram {index} differs from the recording"
            );
        }
        checked += theirs.len();
    }
    // Twenty, counted off the recording rather than assumed: the ten
    // one-datagram cases, `empty`'s zero, `arm-cut`'s two (33 rows of 35 bytes
    // against the arm of 1165), `arm-boundary`'s two (five 226-byte rows, the
    // fifth landing on 1165 exactly and so not taken), `carry-long-row`'s three
    // (six 288-byte rows: three, then the carried one and one more at the
    // re-armed 877, then the last) and `many-short`'s three (60 rows of 38
    // bytes, 29 then 28 then 3). A case the writer stopped cutting for, or one
    // the recording lost, moves this number.
    assert_eq!(checked, 20, "only {checked} datagrams were checked");
}

/// The empty case is the pin's own silence: `if (count > 0)` (2103) means a
/// region with nothing to answer sends no datagram at all, and the recording
/// shows it rather than an empty packet.
#[test]
fn the_empty_case_records_no_datagram() {
    let text =
        std::fs::read_to_string(fixture("items.json")).expect("fixtures/world-map/items.json");
    let recorded: Value = serde_json::from_str(&text).expect("items.json");
    let empty = recorded["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .find(|case| case["name"].as_str() == Some("empty"))
        .expect("an empty case");
    assert_eq!(empty["item_count"].as_u64().expect("an item count"), 0);
    assert_eq!(empty["datagrams"].as_array().expect("datagrams").len(), 0);
}

/// The cut the recording names, decoded off the datagrams the pin sent rather
/// than computed here: `arm-cut`'s 33 rows of 35 bytes cross the arm of 1165
/// once, and the row that crossed starts the second datagram.
#[test]
fn the_recording_s_cut_is_the_cut_the_arm_says() {
    let text =
        std::fs::read_to_string(fixture("items.json")).expect("fixtures/world-map/items.json");
    let recorded: Value = serde_json::from_str(&text).expect("items.json");
    let case = recorded["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .find(|case| case["name"].as_str() == Some("arm-cut"))
        .expect("an arm-cut case");
    let lengths: Vec<usize> = case["datagrams"]
        .as_array()
        .expect("datagrams")
        .iter()
        .map(|datagram| datagram["length"].as_u64().expect("a length") as usize)
        .collect();
    assert_eq!(lengths, vec![35 + 32 * 35, 35 + 35]);
    let counts: Vec<u64> = case["datagrams"]
        .as_array()
        .expect("datagrams")
        .iter()
        .map(|datagram| {
            let bytes = unhex(datagram["hex"].as_str().expect("hex"));
            u64::from(bytes[34])
        })
        .collect();
    assert_eq!(counts, vec![32, 1]);
}

/// The nine numbers `map_items::item_type` writes are `GridItemType`'s, and the
/// recording reads them off the assembly the pin links rather than repeating what
/// this module asserts.
#[test]
fn the_item_type_numbers_are_the_pinned_enum_s() {
    let text =
        std::fs::read_to_string(fixture("items.json")).expect("fixtures/world-map/items.json");
    let recorded: Value = serde_json::from_str(&text).expect("items.json");
    let grid = &recorded["grid_item_type"];
    // The enum ships in the package, not in the Tranquillity source tree, so the
    // recording names the assembly and its version: a pin that moves the package
    // moves this file and the numbers with it.
    assert_eq!(
        grid["assembly"].as_str().expect("an assembly"),
        "OpenMetaverse"
    );
    assert_eq!(
        grid["type"].as_str().expect("a type"),
        "OpenMetaverse.GridItemType"
    );
    let values: Vec<(String, u64)> = grid["values"]
        .as_array()
        .expect("values")
        .iter()
        .map(|pair| {
            (
                pair["name"].as_str().expect("a name").to_owned(),
                pair["value"].as_u64().expect("a value"),
            )
        })
        .collect();
    // All nine, in the enum's own value order, and no value between 4 and 6.
    assert_eq!(
        values
            .iter()
            .map(|(name, value)| (name.as_str(), *value))
            .collect::<Vec<(&str, u64)>>(),
        vec![
            ("Telehub", 1),
            ("PgEvent", 2),
            ("MatureEvent", 3),
            ("Popular", 4),
            ("AgentLocations", 6),
            ("LandForSale", 7),
            ("Classified", 8),
            ("AdultEvent", 9),
            ("AdultLandForSale", 10),
        ]
    );
    let number = |name: &str| {
        values
            .iter()
            .find(|(recorded_name, _)| recorded_name == name)
            .map(|(_, value)| *value as u32)
            .expect("the enum names it")
    };
    assert_eq!(number("Telehub"), item_type::TELEHUB);
    assert_eq!(number("PgEvent"), item_type::PG_EVENT);
    assert_eq!(number("MatureEvent"), item_type::MATURE_EVENT);
    assert_eq!(number("Popular"), item_type::POPULAR);
    assert_eq!(number("AgentLocations"), item_type::AGENT_LOCATIONS);
    assert_eq!(number("LandForSale"), item_type::LAND_FOR_SALE);
    assert_eq!(number("Classified"), item_type::CLASSIFIED);
    assert_eq!(number("AdultEvent"), item_type::ADULT_EVENT);
    assert_eq!(number("AdultLandForSale"), item_type::ADULT_LAND_FOR_SALE);
}
