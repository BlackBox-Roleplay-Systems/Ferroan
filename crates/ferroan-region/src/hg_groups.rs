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
//   Addons/OpenSim.Addons.Groups/Hypergrid/GroupsServiceHGConnectorModule.cs
//   Addons/OpenSim.Addons.OfflineIM/Service/OfflineIMService.cs
//   Source/OpenSim.Framework/Constants.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The Hypergrid groups connector's arrival path (P5.23j, Q756).
//!
//! `GroupsServiceHGConnectorModule` is a third `ServicesConnectorModule`
//! name, `Groups HG Service Connector` (86–88): it loads when `[Groups]
//! Enabled` is true and `[Groups] ServicesConnectorModule` equals that name
//! (64–84), and the module loader skips it when
//! `[Modules] Setup_GroupsServiceHGConnectorModule` is `disabled`
//! (`RegionModulesControllerPlugin.cs` 154–158). The shipped region reads the
//! same gate for the arrival wiring
//! ([`HgArrival`](crate::hg_arrival::HgArrival)); the membership side of the
//! pair is not ported, so [`GroupsClient::from_config`]
//! ([`GroupsClient::from_config`](crate::groups::GroupsClient::from_config))
//! starts the region with no membership source on that pair instead of
//! refusing it, and this file ports only the arrival path the row names.
//!
//! On a completed move (`OnCompleteMovementToRegion`, 162–179 — the event
//! `LLClientView.HandleCompleteAgentMovement` raises for a
//! `CompleteAgentMovement` packet whose circuit code matches,
//! `LLClientView.cs` 9456–9463), the handler:
//!
//! 1. takes the client's scene presence and refuses an NPC (167–169),
//! 2. reads the circuit data `GetAgentCircuitData(client.AgentId)` answers and
//!    refuses a null circuit or one whose `teleportFlags` word lacks
//!    `ViaHGLogin` (171–172, `Constants.cs` 152: `1 << 30`),
//! 3. refuses when either module handle is missing — `m_OfflineIM`, the
//!    region's `IOfflineIMService`, or `m_Messaging`, the
//!    `IMessageTransferModule` (173, taken at 125–126),
//! 4. fetches the visitor's stored messages with `GetMessages` (175), which
//!    reads every row for the principal and then deletes them
//!    (`OfflineIMService.cs` 99–117), and
//! 5. forwards each message with `SendInstantMessage` in the list's order
//!    (176–178), the pin's callback ignoring the send's result.
//!
//! A null list, an empty list, or any closed gate forwards nothing, and the
//! fetch does not run when a gate is closed: the pin's `if` at 172–173 wraps
//! the `GetMessages` call at 175, so a closed gate leaves the stored set in
//! place for a later arrival.
//!
//! This is the decision core, the shape P4.30 (Q331) gave
//! `IMessageTransferModule`: the fetch is an input and the forwarding rides
//! Q331's [`MessageTransfer`], whose live transport and viewer packet are
//! later rows. The production caller is the region's arrival wiring
//! ([`HgArrival::on_movement_complete`](crate::hg_arrival::HgArrival::on_movement_complete)):
//! it runs [`reaches_fetch`] before its fetch and this function after, on the
//! circuit's per-packet movement listener — the pin's event scope, every
//! `CompleteAgentMovement` whose circuit code matches, with no root-or-child
//! guard (`LLClientView.cs` 9456–9463) — and with either handle missing that
//! is the pin's null-module case: nothing fetched, nothing forwarded, nothing
//! consumed. While the forward reaches no one the caller does not reach the
//! fetch either (`crate::hg_arrival`'s `FORWARD_DELIVERS`): the fetch is the
//! destructive step and this core answers the pin's decision for a send that
//! encodes no packet, so a set consumed against it would be gone.
//! [docs/found/Q756.md](../../../docs/found/Q756.md) records the chain and
//! what is still missing.
//!
//! The fetch adds no bound of its own. The answer is the store's set, already
//! bounded on the read by `offlineim.get-bytes` and on the write by the pin's
//! `MaxOfflineIMs` cap (`crates/ferroan-services`' offline-IM store), and each
//! message is bounded again by the transfer module's own caps, which report
//! through [`ferroan_diag`](ferroan_diag) when a stored text crosses one.

use crate::instant_message::{BoundError, GridInstantMessage, MessageTransfer, SendReport};
use uuid::Uuid;

/// `Constants.TeleportFlags.ViaHGLogin` (`Source/OpenSim.Framework/Constants.cs`
/// 152). The handler tests the bit, not the word: `(aCircuit.teleportFlags &
/// (uint)Constants.TeleportFlags.ViaHGLogin) != 0` (172).
pub const VIA_HG_LOGIN: u32 = 1 << 30;

/// The connector's `Name` (86–88): the value `[Groups]
/// ServicesConnectorModule` must hold for it to load.
pub const NAME: &str = "Groups HG Service Connector";

/// The circuit data the handler reads (171): `AgentCircuitData`'s agent id and
/// its full `teleportFlags` word. A live caller reads both off the accepted
/// login the region already holds (`AcceptedAgent`), as the pin reads them off
/// `Scene.AuthenticateHandler.GetAgentCircuitData(client.AgentId)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArrivalCircuit {
    /// `aCircuit.AgentID` (175), the principal `GetMessages` is asked for.
    pub agent_id: Uuid,
    /// `aCircuit.teleportFlags` (172), the word the `ViaHGLogin` bit is tested
    /// in. Other bits do not matter to this handler.
    pub teleport_flags: u32,
}

/// One forwarded message (178) and what the transfer module's send reported.
/// The pin's callback `delegate(bool success) { }` ignores the result, so the
/// report is kept for the readout and not acted on.
#[derive(Clone, Debug, PartialEq)]
pub struct Forwarded {
    /// The message the handler passed to `SendInstantMessage`.
    pub message: GridInstantMessage,
    /// `MessageTransfer::send`'s answer. `Err` is a Ferroan cap the transfer
    /// module reports through `ferroan_diag`; the pin has no cap and sends.
    pub send: Result<SendReport, BoundError>,
}

/// The handler's outcome (165–179).
#[derive(Clone, Debug, PartialEq)]
pub struct ArrivalReport {
    /// Whether all four gates (167–173) passed, so the fetch ran (175) and the
    /// stored set is consumed. False leaves every stored row in place.
    pub fetched: bool,
    /// One entry per message forwarded, in the fetch answer's order (176–178).
    /// Empty for a closed gate, a null list and an empty list alike.
    pub forwarded: Vec<Forwarded>,
}

/// The handler's input (165–175): everything it reads before the forwarding,
/// and the fetch answer the caller supplies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arrival<'a> {
    /// `client.SceneAgent is ScenePresence sp` (167). False when the client
    /// carries no scene presence, which forwards nothing and fetches nothing.
    pub scene_agent: bool,
    /// `sp.PresenceType == PresenceType.Npc` (169). A live region seats an NPC
    /// with no viewer circuit (`crates/ferroan-scene`'s `npc.rs`), so a real
    /// arrival cannot carry one; the gate is ported because the row names it.
    pub npc: bool,
    /// `GetAgentCircuitData(client.AgentId)` (171). `None` is the null circuit.
    pub circuit: Option<&'a ArrivalCircuit>,
    /// `m_OfflineIM != null` (173), the region's `IOfflineIMService` handle.
    pub offline_im: bool,
    /// `m_Messaging != null` (173), the `IMessageTransferModule` handle.
    pub messaging: bool,
    /// What `m_OfflineIM.GetMessages(aCircuit.AgentID)` (175) answered: `None`
    /// is the pin's null list, `Some` the fetched set. Both stock services
    /// answer an empty list and never null, so `None` is the interface's case
    /// and not the shipped store's. The fetch has run by the time the handler
    /// is called; [`reaches_fetch`] is the gate the caller tests before it, so
    /// a closed gate never consumes the stored set.
    pub messages: Option<&'a [GridInstantMessage]>,
}

/// The four gates (167–173), in the pin's order: the scene presence, the NPC
/// test, the circuit and its `ViaHGLogin` bit, and the two module handles.
///
/// A live caller fetches only when this is true. The pin's `if` at 172–173
/// wraps the `GetMessages` call at 175, so a closed gate leaves the stored set
/// in place; fetching first and discarding the answer would consume it.
pub fn reaches_fetch(arrival: &Arrival<'_>) -> bool {
    arrival.scene_agent
        && !arrival.npc
        && arrival
            .circuit
            .is_some_and(|circuit| circuit.teleport_flags & VIA_HG_LOGIN != 0)
        && arrival.offline_im
        && arrival.messaging
}

/// `OnCompleteMovementToRegion` (165–179) with the fetch already answered.
///
/// Every message of a non-empty answer is forwarded through the transfer
/// module in the list's order (176–178). The send's `muted` argument is false:
/// the pin's mute check (`MessageTransferModule.cs` 146–151) reads the
/// recipient's mute list through the scene, and a region with no mute service
/// mutes nothing, which is what Q331's core answers for a caller that supplies
/// no hook. A closed gate, a null list and an empty list each forward nothing;
/// only an open gate reports `fetched`.
pub fn on_complete_movement(
    arrival: &Arrival<'_>,
    transfer: &mut MessageTransfer,
) -> ArrivalReport {
    let mut report = ArrivalReport {
        fetched: false,
        forwarded: Vec::new(),
    };
    if !reaches_fetch(arrival) {
        return report;
    }
    report.fetched = true;
    // 176: `ims != null && ims.Count > 0`. An empty list answers the same
    // loop zero times, so the count test carries no behaviour of its own.
    let Some(messages) = arrival.messages else {
        return report;
    };
    for message in messages {
        let send = transfer.send(message, false);
        report.forwarded.push(Forwarded {
            message: message.clone(),
            send,
        });
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instant_message::{Delivery, SceneAgent};

    fn circuit(flags: u32) -> ArrivalCircuit {
        ArrivalCircuit {
            agent_id: Uuid::nil(),
            teleport_flags: flags,
        }
    }

    /// The visitor the stored messages are addressed to, present in the region
    /// as a root: the state a completed move leaves them in, so every forwarded
    /// message delivers to the root the pin's `SendInstantMessage` finds first.
    const VISITOR: u128 = 2;

    fn transfer() -> MessageTransfer {
        MessageTransfer {
            scenes: vec![vec![SceneAgent {
                agent: Uuid::from_u128(VISITOR),
                child: false,
                deleted: false,
            }]],
            ..MessageTransfer::default()
        }
    }

    /// The whole gate table of 167–173 and 175–178, one message per open gate.
    /// `tools/hg-arrival-oracle` records the same table from the pin's source;
    /// `tests/hg_arrival_fixtures.rs` replays that recording.
    #[test]
    fn the_handler_forwards_only_an_hg_arrival_with_both_modules_and_a_set() {
        let message = GridInstantMessage::new(Uuid::from_u128(1), Uuid::from_u128(2));
        let messages = [message.clone()];
        let open = Arrival {
            scene_agent: true,
            npc: false,
            circuit: Some(&circuit(VIA_HG_LOGIN)),
            offline_im: true,
            messaging: true,
            messages: Some(&messages),
        };
        let report = on_complete_movement(&open, &mut transfer());
        assert!(report.fetched);
        assert_eq!(report.forwarded.len(), 1);
        assert_eq!(report.forwarded[0].message, message);

        // 167: no scene presence.
        let no_presence = Arrival {
            scene_agent: false,
            ..open
        };
        let report = on_complete_movement(&no_presence, &mut transfer());
        assert!(!report.fetched && report.forwarded.is_empty());

        // 169: an NPC.
        let npc = Arrival { npc: true, ..open };
        let report = on_complete_movement(&npc, &mut transfer());
        assert!(!report.fetched && report.forwarded.is_empty());

        // 171: a null circuit. The fetch does not run, so the set stays.
        let no_circuit = Arrival {
            circuit: None,
            ..open
        };
        let report = on_complete_movement(&no_circuit, &mut transfer());
        assert!(!report.fetched && report.forwarded.is_empty());

        // 172: the bit test, not the word. Every other bit, alone and with
        // ViaHGLogin, answers as the pin's `&` does.
        for flags in [
            0,
            1 << 7,
            1 << 29,
            u32::MAX,
            VIA_HG_LOGIN | (1 << 7),
            VIA_HG_LOGIN,
        ] {
            let arrival = Arrival {
                circuit: Some(&circuit(flags)),
                ..open
            };
            let report = on_complete_movement(&arrival, &mut transfer());
            let expected = flags & VIA_HG_LOGIN != 0;
            assert_eq!(report.fetched, expected, "flags {flags:#b}");
            assert_eq!(report.forwarded.len(), usize::from(expected));
        }

        // 173: either module missing.
        let no_offline = Arrival {
            offline_im: false,
            ..open
        };
        let report = on_complete_movement(&no_offline, &mut transfer());
        assert!(!report.fetched && report.forwarded.is_empty());
        let no_messaging = Arrival {
            messaging: false,
            ..open
        };
        let report = on_complete_movement(&no_messaging, &mut transfer());
        assert!(!report.fetched && report.forwarded.is_empty());

        // 175–176: a null list and an empty list. The open gate still reports
        // the fetch, which consumed nothing.
        let null_list = Arrival {
            messages: None,
            ..open
        };
        let report = on_complete_movement(&null_list, &mut transfer());
        assert!(report.fetched && report.forwarded.is_empty());
        let empty_list = Arrival {
            messages: Some(&[]),
            ..open
        };
        let report = on_complete_movement(&empty_list, &mut transfer());
        assert!(report.fetched && report.forwarded.is_empty());
    }

    /// 176–178: every message is forwarded, in the list's order, and each one
    /// through the transfer module. A reversed or dropped send fails here.
    #[test]
    fn the_handler_forwards_the_whole_set_in_order() {
        let first = GridInstantMessage::new(Uuid::from_u128(11), Uuid::from_u128(2));
        let second = GridInstantMessage::new(Uuid::from_u128(12), Uuid::from_u128(2));
        let third = GridInstantMessage::new(Uuid::from_u128(13), Uuid::from_u128(2));
        let messages = [first.clone(), second.clone(), third.clone()];
        let circuit = circuit(VIA_HG_LOGIN);
        let arrival = Arrival {
            scene_agent: true,
            npc: false,
            circuit: Some(&circuit),
            offline_im: true,
            messaging: true,
            messages: Some(&messages),
        };
        let report = on_complete_movement(&arrival, &mut transfer());
        assert!(report.fetched);
        assert_eq!(report.forwarded.len(), 3);
        let ids: Vec<Uuid> = report
            .forwarded
            .iter()
            .map(|row| row.message.from_agent_id)
            .collect();
        assert_eq!(
            ids,
            vec![
                Uuid::from_u128(11),
                Uuid::from_u128(12),
                Uuid::from_u128(13)
            ]
        );
        // The pin's callback ignores the result, and the visitor is the root
        // the send finds, so every one reports delivered.
        for row in &report.forwarded {
            let send = row.send.as_ref().unwrap();
            assert_eq!(send.result, Some(true));
            assert_eq!(send.delivery, Delivery::Root);
            assert!(!send.undelivered);
        }
    }

    /// The pin's constants, as the row cites them: `ViaHGLogin` is `1 << 30`
    /// (`Constants.cs` 152) and the connector's name is the string the
    /// `[Groups] ServicesConnectorModule` key carries (86–88).
    #[test]
    fn the_pin_constants_are_the_cited_ones() {
        assert_eq!(VIA_HG_LOGIN, 0x4000_0000);
        assert_eq!(NAME, "Groups HG Service Connector");
    }
}
