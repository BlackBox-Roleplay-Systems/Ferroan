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
//   Source/OpenSim.Region.Framework/Scenes/Scene.PacketHandlers.cs
//     (ProcessViewerEffect 493-529)
//   Source/OpenSim.Region.Framework/Scenes/SceneGraph.cs
//     (ForEachScenePresence 1472-1488)
//   OpenSim-NGC/OpenSim-Tranquillity @
//     7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The frame half of one forwarded `ViewerEffect` (Q865, P5.112): the walk
//! `Scene.ProcessViewerEffect` runs, and nothing else.
//!
//! The circuit posts the sender's decoded blocks through
//! `TerrainFrame::viewer_effect`, `Scene` subscribes the pin's `OnViewerEffect`
//! at `Scene.cs` 3720, and `LLClientView.HandleViewerEffect`
//! (`LLClientView.cs` 9026-9048) fires it once per packet — early when nothing
//! subscribes, and otherwise copying each `EffectBlock`'s six fields into a
//! `ViewerEffectEventHandlerArg` (9036-9044). The reply the walk raises is
//! `LLClientView.SendViewerEffect` (3367-3378), which builds a fresh packet,
//! leaves the two `AgentData` assignments commented out (3371-3372) and sends
//! on the `Task` category.
//!
//! The two rules that decide who is served — the discardable test (496,
//! 509-510) and the ten-metre squared camera test (531-534) — live in
//! [`crate::viewer_effect`] beside their own tests, so this file is the walk
//! and the tests there can be read without a scene. What is here is the part
//! only a frame can do: who the presences are, which of them the frame holds
//! open, and where each one's camera is.
//!
//! The walk is `ForEachScenePresence` (`SceneGraph.cs` 1472-1488): every
//! non-deleted presence, root and child alike — `GetScenePresences` (963) hands
//! it `m_scenePresenceMap.Values` — each delegate body behind its own
//! `try`/`catch` that logs and moves on. Two of the pin's readings have no
//! state here to read them from and are structural. A presence with no
//! `ControllingClient` throws into that catch at 517's
//! `sp.ControllingClient.AgentId`; Ferroan's equivalent of a presence with a
//! client is a viewer the frame holds open, which is what [`Scene::is_open`]
//! asks. The sender's body is read the same way and from the same place: 533's
//! `thisClient.SceneAgent` is null for a sender whose login has not seated a
//! presence, so every discardable packet's iteration throws and is skipped,
//! while 519's `!discardableEffects ||` short circuit means an undiscardable
//! packet never reads it and still reaches every other open viewer. A guard
//! ahead of the loop would serve neither half correctly, so the lookup sits
//! inside the discardable branch where the pin's does.
//!
//! A parcel hide is not a test the pin makes here and is not made:
//! [`Scene::hides_from`] belongs to the appearance and animation walks, and
//! `ProcessViewerEffect` never calls it. The frame does no I/O (D39); the
//! sends are all of it.

use super::*;

impl Scene {
    /// `Scene.ProcessViewerEffect` (`Scene.PacketHandlers.cs` 493-529), the walk
    /// behind one forwarded `ViewerEffect` (Q865): the sender's blocks to every
    /// other presence, the sender excluded at 517 and a discardable packet
    /// further limited to the viewers whose camera is within ten metres squared
    /// of the sender's body (531-534).
    ///
    /// One packet is built and handed to every recipient behind an `Arc`, as
    /// the pin hands one `effectBlockArray` (497) to each `SendViewerEffect`
    /// (523) and the pin's copy of the blocks back out (500-507) is field for
    /// field the array the sender wrote.
    pub(super) fn process_viewer_effect(
        &self,
        sender: Uuid,
        effects: &[crate::viewer_effect::Block],
    ) {
        let discardable = crate::viewer_effect::discardable(effects);
        let packet = Arc::new(crate::viewer_effect::reply(effects));
        for (agent, _) in self.viewer_order() {
            if agent == sender || !self.is_open(&agent) {
                continue;
            }
            // The pin walks presences, so a viewer whose login has not seated
            // one yet is not served however near its camera is; the lookup is
            // before the distance test, not inside it, so an undiscardable
            // packet does not reach a viewer with no presence either.
            let Some(avatar) = self.presences.get(&agent) else {
                continue;
            };
            if discardable {
                // 533 reads the sender's `SceneAgent` *inside* the test, so a
                // sender the frame holds no presence for throws into the
                // graph's per-presence catch and this viewer is skipped —
                // while 519's `!discardableEffects ||` short circuit means an
                // undiscardable packet never reads it and still reaches every
                // other open viewer. The two halves are one row's tests.
                let Some(sender_avatar) = self.presences.get(&sender) else {
                    continue;
                };
                // What 533's second argument is: `AbsolutePosition`
                // (`ScenePresence.cs` 783-822), and for a sender on a seat that
                // is the seat group's root position plus the seat offset turned
                // by the root's rotation, recomposed on the call (812-818) —
                // not the pose, which the sit doors wrote once at boarding and
                // nothing writes again while the avatar sits. A seat that moved
                // six metres towards a camera that had been fourteen out leaves
                // the sender eight metres from it, and reading the boarding
                // point here loses that viewer. [`Scene::seated_land_point`] is
                // the one computation of that getter and the stand's land lookup
                // reads the same one; its `None` is a sender with no seat, where
                // 822 falls through to `m_pos` and the pose is that.
                let sender_position = self
                    .seated_land_point(sender)
                    .unwrap_or(sender_avatar.pose.position);
                if !crate::viewer_effect::within_10_metres_squared(
                    avatar.body.view().camera_center,
                    sender_position,
                ) {
                    continue;
                }
            }
            self.send(&agent, AvatarPacket::ViewerEffect(Arc::clone(&packet)));
        }
    }
}
