// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The circuit's `AgentIsNowWearing` (383) door (Q917): the one packet a viewer
//! posts to say what it is wearing, the rows it carries, and the post they
//! become. C# registers the packet in `LLClientView`'s handler table
//! (`LLClientView.cs` 8556 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`)
//! and `AvatarFactoryModule` subscribes to the event it raises
//! (`AvatarFactoryModule.cs` 183), so the packet and the work sit one hop apart;
//! this file is the hop, and [`super::circuit_groups`]'s
//! [`State::request_group`] — Q758's bridge — is the shape it copies. Every
//! item is `pub(super)`.
//!
//! `HandlerAgentIsNowWearing` (`LLClientView.cs` 9364-9380) returns without
//! raising anything when no module subscribed, and otherwise builds one
//! `AvatarWearingArgs.Wearable` per `WearableData` row — the item id and the
//! wearable type, and nothing else — in packet order, then invokes
//! `OnAvatarNowWearing`. Unlike `HandlerAgentSetAppearance` (9331) it has no
//! `try`/`catch`, so a row that cannot be read would leave the handler; the
//! generated decoder reads every row or fails the whole packet, and a failed
//! decode posts nothing, which is the same observable result.
//!
//! The frame holds the outfit this folds into
//! (`ferroan_scene::now_wearing::merge_now_wearing`), so the circuit posts and
//! moves on. One inbound slot, no answer, and a refused post waits on this
//! circuit (D39): a viewer sends the list once per outfit change and does not
//! resend, so what the hold carries has to be every change the viewer made
//! while the frame's queue was full, and [`hold_together`] is the rule that
//! keeps them apart by slot rather than keeping the latest packet alone.

use super::*;
use ferroan_scene::now_wearing::SLOTS;
use ferroan_services::avatar::{AppearanceItem, WearableLayers};

impl State {
    /// `HandlerAgentIsNowWearing` (`LLClientView.cs` 9364-9380): read the
    /// `WearableData` rows in packet order and hold them as the post the frame
    /// takes. `AgentData` is not read here — the circuit's own agent id stands
    /// for it, as it does for every packet on this chain, and
    /// `valid_packet_ids` has already checked the two ids the template names
    /// against this circuit.
    ///
    /// The hold needs no bound of its own to report. The rows one packet carries
    /// arrive inside a datagram the inbound path refuses past `MAX_DATAGRAM`
    /// with `udp.datagram`, and the template's count byte caps them at 255; the
    /// slots the held rows can name are the 256 [`SLOTS`] reaches, whatever the
    /// row count; and a layer keeps five items, the cap `AvatarWearable.Add`
    /// (160-161) enforces and [`WearableLayers::add`] ports. So the hold never
    /// exceeds `SLOTS * 5 + 255` rows, and it refuses, truncates, drops and
    /// delays nothing — which is what `docs/LIMITS.md` ties a limit id to, so
    /// there is no hit here for one to report.
    pub(super) fn forward_now_wearing(
        &mut self,
        expect: &CircuitExpect,
        packet: &AgentIsNowWearing,
    ) {
        if self.login_scene.is_none() {
            return;
        }
        let latest: Vec<ferroan_scene::now_wearing::Wearing> = packet
            .wearable_data
            .iter()
            .map(|row| ferroan_scene::now_wearing::Wearing {
                item: row.item_id,
                slot: row.wearable_type,
            })
            .collect();
        let held = self
            .pending_now_wearing
            .take()
            .map(|(_, rows)| rows)
            .unwrap_or_default();
        self.pending_now_wearing = Some((expect.agent_id, hold_together(&held, &latest)));
        self.flush_motion();
    }
}

/// The rows the hold carries once a packet arrived while the frame's queue was
/// full: the newest packet's rows whole, then one layer for every slot the held
/// rows named that the newest packet did not.
///
/// The pin folds each packet into the presence as it arrives
/// (`AvatarFactoryModule.cs` 1311-1349), so what the frame has to see is those
/// folds in that order, and [`ferroan_scene::now_wearing::merge_now_wearing`]
/// reaches the same presence state from one row list. Three rules of the fold
/// decide the shape of the list:
///
/// * A slot the newest packet names is replaced by exactly its rows (1387 and
///   1399-1405 build an empty layer and add to it), so the held rows for that
///   slot say nothing — including when the newest names it only with a zero
///   item, which is how "clear this slot" is spelled (1328-1329).
/// * A slot the newest packet does not name keeps what the held rows put in it
///   (1391-1396), and that layer is the one `AvatarWearable.Add` would have
///   built from them: a zero item contributes nothing (153-154), an item already
///   in the layer takes the new asset in place (155-159), and a sixth is
///   refused (160-161). That is [`WearableLayers::add`]'s own rule, so the layer
///   is built with it rather than restated here.
/// * A slot the held rows named only with zero items is an empty layer, and an
///   empty layer is emitted as the zero row that clears it. Dropping the slot
///   would not clear anything: the frame's copy keeps what it already had for a
///   slot no row names.
///
/// The rows come out in arrival order, oldest slot first and the newest packet
/// last, because that is the order the pin folds them and the order the frame's
/// copy carries assets over in (1402-1405).
fn hold_together(
    held: &[ferroan_scene::now_wearing::Wearing],
    latest: &[ferroan_scene::now_wearing::Wearing],
) -> Vec<ferroan_scene::now_wearing::Wearing> {
    // The slots this packet names, dense over the byte the template types
    // `WearableType` as — the pin's own `HashSet<int>` (1376-1379).
    let mut named = [false; SLOTS];
    for row in latest {
        named[row.slot as usize] = true;
    }
    // One layer per slot the held rows name, in the order those slots first
    // appear, and where each one sits in `layers`.
    let mut group_of = [usize::MAX; SLOTS];
    let mut layers: Vec<(u8, WearableLayers)> = Vec::new();
    for row in held {
        if named[row.slot as usize] {
            continue;
        }
        let slot = row.slot as usize;
        let index = if group_of[slot] == usize::MAX {
            group_of[slot] = layers.len();
            layers.push((row.slot, WearableLayers::default()));
            layers.len() - 1
        } else {
            group_of[slot]
        };
        layers[index].1.add(AppearanceItem {
            item: row.item,
            asset: Uuid::nil(),
        });
    }
    let mut rows = Vec::with_capacity(latest.len() + held.len());
    for (slot, layer) in &layers {
        if layer.items().is_empty() {
            rows.push(ferroan_scene::now_wearing::Wearing {
                item: Uuid::nil(),
                slot: *slot,
            });
        } else {
            rows.extend(
                layer
                    .items()
                    .iter()
                    .map(|item| ferroan_scene::now_wearing::Wearing {
                        item: item.item,
                        slot: *slot,
                    }),
            );
        }
    }
    rows.extend_from_slice(latest);
    rows
}
