// Copyright (c) 2015, InWorldz Halcyon Developers
// All rights reserved.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//
//   * Redistributions of source code must retain the above copyright notice, this
//     list of conditions and the following disclaimer.
//
//   * Redistributions in binary form must reproduce the above copyright notice,
//     this list of conditions and the following disclaimer in the documentation
//     and/or other materials provided with the distribution.
//
//   * Neither the name of halcyon nor the names of its
//     contributors may be used to endorse or promote products derived from
//     this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
// AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
// IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
// FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
// DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
// SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
// CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
// OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
// OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Also cited, under its own notice (BSD-3-Clause (OpenSimulator)):
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q482's agent-rotation bindings: `llSetAgentRot` and `llGetAgentRot`, and
//! the immediate terse send the write shares with the frame's due loop.
//!
//! Q482's own module, not a Q795 move: the row added no banner group to
//! `crate::frame`, so the three methods live here from the start and
//! `frame.rs` carries only the `mod` line, the two `scene_ids` names the
//! dispatch matches on and the two arms. A method the frame reaches is
//! `pub(super)`, the visibility a private method of `crate::frame` had; the
//! helper only this module calls stays private.

use super::*;

impl Scene {
    // ── The Q482 agent-rotation row bindings ──────────────────────────────
    //
    // The pin's bodies are `llSetAgentRot` (`LSLSystemAPI.cs` 21144-21167)
    // and `llGetAgentRot` (22314-22325) at Pin10 7dbaf74dd6. The row's three
    // teleport functions moved out to Q482b (P4.G9.8b): Ferroan has no
    // server-initiated teleport, and `docs/found/Q482.md` records the whole
    // reading. The granter gate is the Q476 one — the script's own stored
    // item's `perms_granter` and `perms_mask`, the pin's
    // `TaskInventoryItem.PermsGranter`/`PermsMask` — and the agent is always
    // the granter's, never the calling agent's.

    /// `llSetAgentRot` (`LSLSystemAPI.cs` 21144-21167 at Pin10): the pin's
    /// gate order exactly — the inventory item, then the trigger-permission
    /// mask, then the granter, then the presence — with the mask refusal
    /// shouted on DEBUG_CHANNEL as the pin's `ShoutError` runs (21148-21153)
    /// and the zero granter, the absent presence and the child presence left
    /// as the pin's silent branches (21155-21159).
    ///
    /// The mask is read off the script's own item before the granter, so the
    /// gate does not go through [`Scene::scene_script_grant`]: that helper
    /// collapses the pin's null item and zero granter into one `None`, and
    /// the pin tests the mask at 21148 before the granter at 21155, so a
    /// fresh item — the zero granter with the empty mask the `agent-rot`
    /// recording's `fresh` section writes — still reaches the mask test and
    /// still shouts. The shout rides [`SceneAnswer::ValueDelayed`]'s `shout`,
    /// the DEBUG_CHANNEL text the pin's `ShoutError` cuts and prefixes
    /// (21150-21153 through `CapChatBytes`), with no sleep; the shim speaks
    /// it before the value exactly as the pin does. The `agent-rot` recording
    /// holds the pin's eleven `error` lines per shouting section and
    /// `frame/tests/agent_rot_replay.rs` compares Ferroan's shouted text
    /// against them byte for byte, in emission order.
    ///
    /// `relative != 0` multiplies by `sp.Rotation * rot` — OpenMetaverse's
    /// `operator*`, whose identity short-circuit (`|W| > 0.999999f` answers
    /// the other side) and term order [`quat_mul`] reproduces bit for bit at
    /// the committed `agent-rot` recording's relative products (`r2`'s order,
    /// `r4`'s short circuit, `r11`'s overflow refusal), which
    /// `cargo xtask script-oracle verify` re-runs; the session's wider probe
    /// is recorded in `docs/found/Q482.md`. The write is the presence's
    /// `Rotation` setter (`ScenePresence.cs` 951-983): its `IsUsableRotation`
    /// (965 and 987-991, ported as [`usable_rotation`]) keeps the previous
    /// rotation for a value that is not finite or whose squared length is
    /// under 1e-6, and the accepted value goes to the physics actor through
    /// [`Body::turn_to`], which writes the body rotation and the pose together
    /// as the setter's `m_bodyRot` and `PhysicsActor.Orientation` do.
    ///
    /// `SendTerseUpdateToAllClients` (4234-4245) runs on every call that
    /// reaches the granter — including one whose value the setter refused, as
    /// the pin's runs it — through [`Scene::send_avatar_terse_immediately`].
    pub(super) fn scene_set_agent_rot(&mut self, call: &SceneCall) -> SceneAnswer {
        let silent = || SceneAnswer::Value(SceneValue::Void);
        // The pin's `GetInventorySelf` preamble (21146-21147): the null host,
        // the null item and the item the part does not hold all answer
        // nothing. The granter is read off the same item but is NOT collapsed
        // with it, because the mask is tested first (21148-21153).
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return silent();
        };
        let Some(item_id) = call.item else {
            return silent();
        };
        let Some((granter, mask)) = self.objects.part_item_grant(local_id, item_id) else {
            return silent();
        };
        if mask & PERM_TRIGGER_ANIMATION == 0 {
            // The pin's `ShoutError` on DEBUG_CHANNEL (21150-21153): the
            // text cut and prefixed as `ShoutError` cuts and prefixes it, and
            // no sleep — the pin's shout runs inside the call and the script
            // goes on with the refusal.
            return SceneAnswer::ValueDelayed {
                value: SceneValue::Void,
                sleep_ms: 0,
                shout: Some(script_error_shout(
                    "llSetAgentRot: script does not have PERMISSION_TRIGGER_ANIMATION",
                )),
            };
        }
        // The zero granter is the pin's silent branch (21155-21156): with the
        // mask passed and no granter, there is no presence to turn.
        if granter.is_nil() {
            return silent();
        }
        let Some(rotation) = call.args.rotations.first() else {
            return SceneAnswer::Failed("llSetAgentRot arrived without its rotation".into());
        };
        let Some(relative) = call.args.ints.first() else {
            return SceneAnswer::Failed("llSetAgentRot arrived without its relative flag".into());
        };
        // `World.GetScenePresence(agentID)`: the absent presence (21158) and
        // the child presence (21159) are the pin's silent branches.
        let Some(avatar) = self.presences.get_mut(&granter) else {
            return silent();
        };
        if avatar.body.is_child() {
            return silent();
        }
        let mut target = *rotation;
        if *relative != 0 {
            // `sp.Rotation * rot`: the stored rotation on the left, the
            // argument on the right, as the pin's body writes it.
            target = quat_mul(avatar.pose.rotation, target);
        }
        if usable_rotation(target) {
            avatar.body.turn_to(target, &mut avatar.pose);
        }
        // The setter may have refused the value; the send runs either way.
        self.send_avatar_terse_immediately(granter);
        silent()
    }

    /// `llGetAgentRot` (`LSLSystemAPI.cs` 22314-22325 at Pin10): the
    /// granter's rotation exactly as the setter stored it — no
    /// normalization, no permission bit — and `Quaternion.Identity` on
    /// every refusal the pin answers it with: the null item and the zero
    /// granter (the read tests no mask and runs no shout, so the gate's
    /// collapsed `None` is the pin's two silent refusals), the absent
    /// presence and the child presence.
    pub(super) fn scene_get_agent_rot(&self, call: &SceneCall) -> SceneAnswer {
        let identity = || SceneAnswer::Value(SceneValue::Rotation([0.0, 0.0, 0.0, 1.0]));
        let Some((_, granter, _)) = self.scene_script_grant(call) else {
            return identity();
        };
        let Some(avatar) = self.presences.get(&granter) else {
            return identity();
        };
        if avatar.body.is_child() {
            return identity();
        }
        SceneAnswer::Value(SceneValue::Rotation(avatar.pose.rotation))
    }

    /// `SendTerseUpdateToAllClients` (`ScenePresence.cs` 4234-4245 at Pin10)
    /// for one avatar: the pin resets the moved avatar's `m_last*` values and
    /// sends its terse to every client without a threshold, one agent update
    /// per recipient (`SendTerseUpdateToAgent` 4199-4216, which skips an
    /// inactive client and the parcel-hide rule). Ferroan's gate is per
    /// viewer (`LastSent`), so the reset lands on the granter's own viewer
    /// entry and the offer goes to every open viewer the granter is not
    /// hidden from, with the same priority and the same count
    /// [`Scene::update_presences`]' due loop runs. The board takes the new
    /// state before the offers: a take builds its block from the board
    /// (`terse.rs`), and the pin serialises the moved avatar's current values
    /// at send time.
    ///
    /// The granter's local id resolves from the NPC seat or the viewer entry,
    /// the way [`Scene::kill_hidden`] resolves an NPC subject's. An avatar
    /// with neither has no local id and no board entry in this model — the
    /// pin's `ScenePresence.LocalId` has no counterpart there, and the send
    /// is skipped (`docs/found/Q482.md` records the gap).
    fn send_avatar_terse_immediately(&mut self, agent: Uuid) {
        let local_id = self
            .presences
            .get(&agent)
            .and_then(|avatar| avatar.npc.as_ref())
            .map(|seat| seat.local_id)
            .or_else(|| self.viewers.get(&agent).map(|viewer| viewer.local_id));
        let Some(local_id) = local_id else {
            return;
        };
        let Some(avatar) = self.presences.get(&agent) else {
            return;
        };
        let now = terse_of(local_id, avatar);
        if let Some(viewer) = self.viewers.get_mut(&agent) {
            viewer.last.store(&now);
        }
        self.board.write(now);
        let mut recipients = 0_usize;
        for (viewer_agent, viewer) in &self.viewers {
            if !viewer.link.circuit_open.load(Ordering::Acquire)
                || self.hides_from(agent, *viewer_agent)
            {
                continue;
            }
            recipients = recipients.saturating_add(1);
            let looker = PriorityViewer {
                agent_id: *viewer_agent,
                position: self
                    .presences
                    .get(viewer_agent)
                    .map(|avatar| avatar.pose.position),
                sitting_on: None,
            };
            let entity = PriorityEntity::Avatar { id: agent };
            let priority = best_avatar_responsiveness(&looker, &entity);
            viewer.link.feed.offer_terse(priority, local_id);
        }
        self.count_agent_updates(recipients);
    }
}
