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
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateManagementModule.cs
//   Source/OpenSim.Region.CoreModules/Avatar/Dialog/DialogModule.cs
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateModule.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The estate and region blue-box messages (Q664, P5.13e): the region half
//! of the (260) `EstateOwnerMessage` methods `simulatormessage`
//! (`LLClientView.cs` 11165–11174 at Pin10 `7dbaf74dd6`) and
//! `instantmessage` (11175–11201), and of the two module handlers they raise
//! in the pin — `SendSimulatorBlueBoxMessage` and `SendEstateBlueBoxMessage`
//! (`EstateManagementModule.cs` 1618–1625 and 1627–1631, subscribed per
//! client at 2347–2348).
//!
//! The circuit decodes and converts the two cases
//! (`ferroan-client`'s `estate_owner_message`), and this module runs what
//! happens next, in the pin's order:
//!
//! - **`simulatormessage`.** The packet's gate is the pin's
//!   `CanIssueEstateCommand(c.m_agentId, false)` at 11166, which runs here
//!   where the staff state lives, and a refusal is the case's silent return:
//!   no alert, no event, the connection lives. Past the gate the pin's
//!   handler asks the scene for its `IDialogModule` (1620–1621) and, when
//!   the module is loaded, calls `SendNotificationToUsersInRegion`
//!   (`DialogModule.cs` 189–195) — the `ForEachRootClient` walk that sends
//!   every root client `SendAgentAlertMessage(message, false)`
//!   (`LLClientView.cs` 3232–3244). Ferroan's frame carries the walk as
//!   [`ferroan_scene::TerrainFrame::estate_alert`] (Q663), the builder
//!   stamps each receiver's own agent id, applies the slash rule and cuts
//!   the text at the pin's 255-byte bound
//!   ([`fixtures/alert-bytes`](../../../fixtures/alert-bytes/README.md)),
//!   and the module-existence check is degenerate here: the frame is the
//!   scene's dialog capability and nothing registers or unregisters it. The
//!   sender id and name the case converts (11168–11169) reach the pin's
//!   method and are dropped by the walk (189–195), so the delivery is the
//!   message text alone.
//!
//! - **`instantmessage`.** The same packet gate at 11176, then the pin's
//!   handler is one line — `TriggerEstateMessage(senderID, senderName,
//!   message)` (1630) — which raises `OnEstateMessage` with the scene's own
//!   region id (2407–2410). The event's one subscriber is `EstateModule`'s
//!   local half (`EstateModule.cs` 216–237), subscribed per scene in
//!   `RegionLoaded` (127) **only while the module is enabled** (117–118):
//!   a region whose `[Estates]` section names another handler never
//!   subscribed, its raise meets an empty delegate chain, and the silence is
//!   this module's `None` handler. The subscriber itself is
//!   [`EstateHandler::on_estate_message`] (Q663), whose local half reads the
//!   message alone and delivers it through the same frame walk; the estate
//!   filter and `FindScene` around it are degenerate in one process per
//!   region, as the found doc records. The connector's post to the estate's
//!   other regions (`EstateModule.cs` 235–236) is Q725's, and the handler
//!   runs it after the local half — this module raises the event and posts
//!   nothing itself.
//!
//! The raise is awaited on the circuit's task, as Q741's `setregiondebug`
//! is: the delivery runs on the frame thread and the handler's warn log is
//! part of the raise, so `post_scene` — which drops the answer's future
//! before it ran — would silently skip both. The answer is
//! `SceneReply::Applied` either way: the pin's delegates return void and no
//! packet goes back to the viewer on either path.
//!
//! No bound is new here. The text rides a (260) parameter block inside a
//! datagram `udp.datagram` already bounds at 4096 bytes, the frame's inbound
//! queue reports its own bound on a full one, and the alert's wire field is
//! cut at the pin's own 255-byte `StringToBytes256` rule the
//! `fixtures/alert-bytes` recording carries — a truncation, not a refusal,
//! and not a Ferroan bound.

use std::sync::Arc;

use uuid::Uuid;

use ferroan_client::EstateBlueBoxMessage;
use ferroan_client::SceneAnswer;
use ferroan_client::SceneReply;
use ferroan_client::SimulatorBlueBoxMessage;
use ferroan_scene::TerrainFrame;

use crate::estate::EstateHandler;
use crate::staff::StaffGate;

/// The (260) `simulatormessage` post (Q664): the packet's gate, then
/// `SendSimulatorBlueBoxMessage`'s dialog-module walk — the non-modal alert
/// of the blue-box text to every root client, the two from-fields dropped by
/// the pin's method (`DialogModule.cs` 189–195).
///
/// A gate failure is the pin's silent return (11166): no alert, and the
/// connection lives, exactly as a post the region refuses. A stopped or full
/// frame warns and drops the walk, as the estate delta's frame hand-off
/// does; the circuit still gets its `Applied`, because the (260) message has
/// no error reply in the pin. The answer counts nothing the circuit reads.
pub fn simulator_blue_box(
    frame: &TerrainFrame,
    staff: StaffGate,
    agent: Uuid,
    bluebox: SimulatorBlueBoxMessage,
) -> SceneAnswer {
    // LLClientView.cs 11166: the packet's gate, before the parameter reads
    // the circuit already ran.
    if !staff.can_issue_estate_command(agent) {
        return SceneAnswer::Ready(Ok(SceneReply::Applied));
    }
    // EstateManagementModule.cs 1618–1625: the dialog module's walk. The
    // `dm != null` check has no Ferroan arm — the frame is the scene's
    // dialog capability — and the post is the walk's frame half (Q663's
    // `estate_alert`), which runs on the frame thread.
    match frame.estate_alert(bluebox.message) {
        Ok(_) => {}
        Err(error) => {
            tracing::warn!("ferroan-region: the simulator blue box was not queued: {error}");
        }
    }
    SceneAnswer::Ready(Ok(SceneReply::Applied))
}

/// The (260) `instantmessage` post (Q664): the packet's gate, then
/// `SendEstateBlueBoxMessage`'s raise — `TriggerEstateMessage`
/// (`EstateManagementModule.cs` 1627–1631, 2407–2410) fires
/// `OnEstateMessage` with the scene's own region id, and the one subscriber
/// is the estate handler's local half, [`EstateHandler::on_estate_message`]
/// (Q663), which delivers the text through the frame's root walk.
///
/// `handler` is `None` when `[Estates]` names another handler: the pin's
/// `RegionLoaded` never subscribed the local half (`EstateModule.cs`
/// 117–127), the raise meets an empty delegate chain, and the answer is the
/// pin's silence. The event's region is the config's region id, the value
/// `TriggerEstateMessage` reads off `Scene.RegionInfo.RegionID` — the same
/// id the handler holds, so the `FindScene` leg never short-circuits in one
/// process per region, as the found doc records.
///
/// The raise is awaited on the circuit's task (the module doc's reason), and
/// the answer is `Applied` whatever the delivery found: the pin's delegate
/// returns void, and a stopped frame warns inside the handler instead.
pub fn estate_blue_box(
    handler: Option<Arc<EstateHandler>>,
    region_id: Uuid,
    staff: StaffGate,
    agent: Uuid,
    bluebox: EstateBlueBoxMessage,
) -> SceneAnswer {
    // LLClientView.cs 11176: the packet's gate, before the raise.
    if !staff.can_issue_estate_command(agent) {
        return SceneAnswer::Ready(Ok(SceneReply::Applied));
    }
    // The subscription's existence: `EstateModule.RegionLoaded` (117–127)
    // subscribed the local half only while the module was enabled, and the
    // disabled module's `None` handler is that state.
    let Some(handler) = handler else {
        return SceneAnswer::Ready(Ok(SceneReply::Applied));
    };
    SceneAnswer::wait(async move {
        // EstateManagementModule.cs 1630 → 2407–2410 → EstateModule.cs
        // 216–237: the raise and its one subscriber. The bool says whether
        // the notification ran; the pin's method is void and nothing reads
        // it here, as nothing reads it in the handler's HTTP leg either.
        let _ran = handler
            .on_estate_message(
                region_id,
                bluebox.sender_id,
                &bluebox.sender_name,
                &bluebox.message,
            )
            .await;
        Ok(SceneReply::Applied)
    })
}
