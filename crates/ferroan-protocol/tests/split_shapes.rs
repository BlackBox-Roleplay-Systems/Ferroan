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
//! The last test carries the list past the count byte, which is where the
//! default splitter's own bound is: a message with no packing to answer it
//! refuses instead of writing the count wrapped, and the circuit reports that
//! refusal as `udp.count-byte`
//! (`crates/ferroan-client/src/circuit.rs`, `split_refusal`).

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
