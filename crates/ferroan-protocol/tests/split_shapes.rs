// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The two ways a message keeps the one datagram when its list outgrows it.
//!
//! `build.rs` generates the `Packet.ToBytesMultiple` packing for the messages
//! the pin auto-splits and leaves the default, which answers the single
//! datagram, for everyone else. Two groups are the rest for a reason a
//! recorded fixture cannot show, because neither group is in the split family:
//! the messages the pin never splits, whose senders hand-build the buffer or
//! have no packet class at all, and the messages whose template puts a Single
//! or Multiple block after the first Variable, a shape the packing cannot
//! represent and whose classes at the pin override it with `ToBytes()`.
//!
//! Each test carrying a whole message has a list past the trigger and under the
//! 255 count byte, so a message that took the packing would answer several
//! datagrams and one that kept the default answers a single datagram past
//! `Packet.MTU` that decodes back to the whole message. Dropping either clause
//! in `build.rs` reddens one of them.
//!
//! Two tests carry a list past the bounds the splitter holds. The first is the
//! count byte, which is where the default splitter's own bound is: a message
//! with no packing to answer it refuses instead of writing the count wrapped,
//! and the circuit reports that refusal as `udp.count-byte`
//! (`crates/ferroan-client/src/circuit.rs`, `split_refusal`). The last is the
//! parcel access reply, whose rows the datagram budget bounds and, above that,
//! the section count bounds: both are reachable from a stored row rather than
//! being shapes no region can produce, and a section is now encoded as the
//! packing takes its blocks, so a refusal costs what the budget carries and not
//! the whole section (Q884).

// Integration tests are a test crate; the production lints stay on the library.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use ferroan_protocol::msgs::{SimStats, TransferInventory, sim_stats, transfer_inventory};
use ferroan_protocol::{Msg, MsgId, split};

/// The message leaves as one datagram, and that datagram is the whole message.
fn one_whole_datagram<T>(message: &T)
where
    T: Msg + PartialEq + std::fmt::Debug,
{
    let datagrams = message
        .split_datagrams()
        .expect("a list under the count byte is not refused");
    assert_eq!(
        datagrams.len(),
        1,
        "{} left as {} datagrams: the packing took a message the pin does not split",
        T::NAME,
        datagrams.len()
    );
    let only = &datagrams[0];
    assert!(
        only.len() > split::PACKET_MTU,
        "{} left as one datagram of {} bytes, inside the {}-byte split size, so the assertion did not reach the packing",
        T::NAME,
        only.len(),
        split::PACKET_MTU
    );
    let (id, width) = MsgId::decode(only).expect("the message number is the first field");
    assert_eq!(id, T::ID, "{}'s number is not the first field", T::NAME);
    assert_eq!(
        &T::decode(&only[width..]).expect("the whole list re-decodes"),
        message,
        "{}'s one datagram is not the whole message",
        T::NAME
    );
}

/// `SimStats` is `Region` Single, `Stat` Variable and `PidStat` Single, so the
/// packing has no prefix that leaves the tail where `ToBytes()` writes it.
#[test]
fn a_block_after_the_first_variable_is_not_split() {
    let stat: Vec<sim_stats::Stat> = (0..200_u32)
        .map(|i| sim_stats::Stat {
            stat_id: i,
            stat_value: i as f32,
        })
        .collect();
    let message = SimStats {
        region: Default::default(),
        stat,
        pid_stat: Default::default(),
        region_info: Vec::new(),
        omitted_trailing_blocks: 0,
    };
    one_whole_datagram(&message);
}

/// `TransferInventory` has the shape the pin splits and no packet class at the
/// pin, so `Packet.ToBytesMultiple` is abstract for it and there is nothing to
/// mirror: the 255 blocks below are the most one datagram's count byte carries,
/// and they leave whole rather than in the four datagrams the packing writes.
#[test]
fn a_message_the_pin_never_splits_keeps_the_default() {
    let message = transfer_inventory_with(255);
    one_whole_datagram(&message);
}

/// A `TransferInventory` carrying `count` inventory blocks, each block varying
/// with its index as the split family's own cases do.
fn transfer_inventory_with(count: u32) -> TransferInventory {
    let blocks: Vec<transfer_inventory::InventoryBlock> = (0..count)
        .map(|i| transfer_inventory::InventoryBlock {
            type_: (i % 200) as i8,
            ..Default::default()
        })
        .collect();
    TransferInventory {
        info_block: Default::default(),
        inventory_block: blocks,
        omitted_trailing_blocks: 0,
    }
}

/// The count byte is the default splitter's own bound, and past it the splitter
/// refuses rather than cutting. `TransferInventory` has the shape the pin splits
/// and no packet class at the pin, so it keeps the default: there is no packing
/// to answer a 256th block, `Writer::mark_cut` records the cut, and
/// [`split::SplitError::ListTooLong`] carries the field's own name and the
/// list's own length. C# writes `(byte)Count` and wraps instead
/// ([TB455](../../../docs/tranquillity-bugs/tb455-the-count-byte-wraps.md));
/// the circuit reports this refusal as `udp.count-byte`.
///
/// The 255 above is the control: the same message one block shorter answers the
/// one datagram, so the refusal below is the count and not the message's shape.
#[test]
fn a_list_past_the_count_byte_is_refused_on_the_default_splitter() {
    assert_eq!(
        transfer_inventory_with(255)
            .split_datagrams()
            .expect("255 blocks are the most the count byte carries")
            .len(),
        1,
        "the control: one block under the count leaves whole"
    );
    assert_eq!(
        transfer_inventory_with(256)
            .split_datagrams()
            .expect_err("256 blocks are past the count byte"),
        split::SplitError::ListTooLong {
            field: "inventory_block",
            count: 256,
        },
        "the default splitter refuses the list instead of writing the wrapped count"
    );
}

/// The parcel access reply's rows are bounded twice, and the review's input
/// reaches the second bound (Q884).
///
/// The rule is the pin's own, applied to the pin's own constants.
/// `ParcelAccessListReplyPacket.ToBytesMultiple` packs while
/// `fixedLength + variableLength + blockLength + acksLength <= Packet.MTU`
/// (`_Packets_.cs` 38687-38747, `Packet.MTU` at 693), so a datagram carries
/// `Packet.MTU` (1200) less the fixed part — the header, the message number,
/// the 28-byte `Data` Single and the section's count byte, which `split::pack`
/// counts as `crate::packet::HEADER_SIZE + prefix.len() + sections.len()` and
/// the pin builds as `fixedLength = 10`, `+= Data.Length`, `+= 1`
/// (38691, 38702 and 38706) — and a row of the template's layout
/// (`parcel_access_list_reply::List`: a `UUID` and two 4-byte fields) is 24
/// bytes. The message number is `MsgId::Low(216)`, which writes **four** bytes,
/// `FF FF` and a big-endian `u16` (`MsgId::encode`, `src/lib.rs` 71-83), so the
/// fixed part is 6 + 4 + 28 + 1 = 39. That is 48 rows a datagram, 39 + 48 × 24
/// = 1191 under the MTU where the 49th reaches 1215, and at the 256-datagram
/// budget 12,288 rows. Both bounds are reachable from a stored row rather than
/// being shapes no region can produce, and the stored parcel cap sits past
/// **both** of them: `MAX_PARCEL_ACCESS` is 65,536
/// (`crates/ferroan-scene/src/parcels/access.rs`), so a parcel at the cap is
/// refused by the section bound first — 65,280 is `split::MAX_SECTION_BLOCKS`,
/// 256 × 255, and the section is refused before a block is copied at all, under
/// `udp.split-section` — while a bucket between the 12,288 the budget carries
/// and that 65,280 is refused by the datagram bound instead, under
/// `udp.split-datagrams`.
///
/// The review's 65,000 rows sit between them, and that is the case the eager
/// copy got wrong: the generated splitter materialised every section before
/// packing it, so all 65,000 rows were encoded into separate buffers —
/// 1,560,000 payload bytes — and only then did the packing refuse the message.
/// The section is now encoded as the packing takes its blocks, so the refusal
/// costs what 256 datagrams carry and no more; the count of blocks a refusal
/// encodes is witnessed on the same `pack` the generated code calls, with a
/// counting section, by `a_refusal_encodes_only_what_the_budget_carries` in
/// `crates/ferroan-protocol/src/split.rs`. What is witnessed here is the
/// boundary on the real message: the rows that leave, the row that refuses, and
/// the count bound above them.
#[test]
fn the_access_reply_is_bounded_before_it_encodes_what_it_cannot_send() {
    let reply = |count: usize| {
        let mut message = ferroan_protocol::msgs::ParcelAccessListReply::default();
        message.list.extend((0..count).map(|index| {
            ferroan_protocol::msgs::parcel_access_list_reply::List {
                id: Default::default(),
                time: index as i32,
                flags: 1,
            }
        }));
        message
    };

    // The budget's own arithmetic, so the constant below is the pin's rule and
    // not a figure read off a run. The fixed part is derived and not written
    // down, because writing it down is how it went wrong twice: the message
    // number is measured from `Msg::ID` through the same `MsgId::encode` the
    // generated splitter calls, so its width is the wire's and not a reading
    // (`docs/found/Q651.md`, 16 December, records the two-byte one). The 28 is
    // the template's `Data` Single and the 1 the section's count byte, the two
    // figures no encoder call here states.
    let mut id = Vec::new();
    ferroan_protocol::msgs::ParcelAccessListReply::ID.encode(&mut id);
    assert_eq!(id.len(), 4, "`Low(216)` writes four bytes, not two");
    let fixed = ferroan_protocol::packet::HEADER_SIZE + id.len() + 28 + 1;
    assert_eq!(fixed, 39, "the pin's `fixedLength = 10 + Data.Length + 1`");
    let per_datagram = (split::PACKET_MTU - fixed) / 24;
    assert_eq!(per_datagram, 48, "48 rows a datagram, as the rule gives");
    assert_eq!(
        fixed + per_datagram * 24,
        1191,
        "the fullest datagram the packing writes for this message"
    );
    assert_eq!(
        fixed + (per_datagram + 1) * 24,
        1215,
        "the 49th row would reach past `Packet.MTU`, which is why 48 is the count"
    );
    let budget = per_datagram * split::MAX_DATAGRAMS;
    assert_eq!(budget, 12_288, "256 datagrams carry this many rows");

    let under = reply(budget)
        .split_datagrams()
        .expect("12,288 rows are exactly what the budget carries");
    assert_eq!(
        under.len(),
        split::MAX_DATAGRAMS,
        "the budget's rows leave as the budget's datagrams, not fewer"
    );
    for (index, datagram) in under.iter().enumerate() {
        assert!(
            datagram.len() <= split::PACKET_MTU,
            "datagram {index} is {} bytes, past the {} the packing packs to",
            datagram.len(),
            split::PACKET_MTU
        );
    }

    assert_eq!(
        reply(budget + 1)
            .split_datagrams()
            .expect_err("one row past the budget needs a 257th datagram"),
        split::SplitError::TooManyDatagrams {
            max: split::MAX_DATAGRAMS
        },
        "the row the budget cannot carry refuses the message"
    );

    // The review's own input, inside the section bound and past the datagram
    // budget: the rows the eager copy encoded before refusing.
    assert_eq!(
        reply(65_000)
            .split_datagrams()
            .expect_err("65,000 rows are past the 256-datagram budget"),
        split::SplitError::TooManyDatagrams {
            max: split::MAX_DATAGRAMS
        },
        "the input the finding names refuses, as it did before"
    );

    // And the bound above it, which the generated splitter checks on the count
    // alone: 65,281 rows are past `split::MAX_SECTION_BLOCKS`, so no block is
    // encoded at all and the whole-body fast path never runs on them.
    assert_eq!(
        reply(65_281)
            .split_datagrams()
            .expect_err("65,281 rows are past the section bound"),
        split::SplitError::SectionTooLong {
            count: 65_281,
            max: split::MAX_SECTION_BLOCKS,
        },
        "the count bound refuses on the count, ahead of any encoding"
    );
}
