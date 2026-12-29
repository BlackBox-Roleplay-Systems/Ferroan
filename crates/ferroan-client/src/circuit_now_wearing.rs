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
//! `OnAvatarNowWearing`. Unlike `HandlerAgentSetAppearance` (9332) it has no
//! `try`/`catch`, so a row that cannot be read would leave the handler; the
//! generated decoder reads every row or fails the whole packet, and a failed
//! decode posts nothing, which is the same observable result.
//!
//! The frame holds the outfit this folds into
//! (`ferroan_scene::now_wearing::merge_now_wearing`), so the circuit posts and
//! moves on. One inbound slot, no answer, and a refused post keeps the latest
//! the way it keeps [`State::pending_set_appearance`]: a viewer sends the list
//! once per outfit change and does not resend (D39).

use super::*;

impl State {
    /// `HandlerAgentIsNowWearing` (`LLClientView.cs` 9364-9380): read the
    /// `WearableData` rows in packet order and hold them as the post the frame
    /// takes. `AgentData` is not read here — the circuit's own agent id stands
    /// for it, as it does for every packet on this chain, and
    /// `valid_packet_ids` has already checked the two ids the template names
    /// against this circuit.
    ///
    /// The row count needs no bound of its own. It arrives inside a datagram,
    /// and the inbound path refuses a datagram past `MAX_DATAGRAM` with
    /// `udp.datagram`; the wearable type is a `U8`, so the slots the fold can
    /// name are 256 however many rows arrive, and the frame's own slot count
    /// (`ferroan_scene::now_wearing::merge_now_wearing`) is bounded by the
    /// template rather than by the packet.
    pub(super) fn forward_now_wearing(
        &mut self,
        expect: &CircuitExpect,
        packet: &AgentIsNowWearing,
    ) {
        if self.login_scene.is_none() {
            return;
        }
        let rows = packet
            .wearable_data
            .iter()
            .map(|row| ferroan_scene::now_wearing::Wearing {
                item: row.item_id,
                slot: row.wearable_type,
            })
            .collect();
        self.pending_now_wearing = Some((expect.agent_id, rows));
        self.flush_motion();
    }
}
