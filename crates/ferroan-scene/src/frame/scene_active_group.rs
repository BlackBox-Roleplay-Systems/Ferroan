// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The active group the region's circuit names in the 387 it sends an agent —
//! the frame half of the write `LLClientView.SendAgentDataUpdate` makes to its
//! own client view (`LLClientView.cs` 3162–3180 at Pin10 `7dbaf74dd6`), and
//! Q451's review FIX B.
//!
//! The pin's client view keeps `ActiveGroupId` as a field, written at
//! 3165–3168 for an update whose `agentid` equals the view's own `m_agentId` —
//! the guard at 3164 — and read back by `GiveToTempWearer`
//! (`LSLSystemAPI.cs` 3981) as the second argument of `SetOwner`, which
//! `SceneObjectGroup.SetOwner` (3918–3929) writes to **every** part's
//! `GroupID` (3928). A flags-0 `llTransferOwnership` therefore deeds the
//! object to the group its recipient is in, and to no group at all for a
//! recipient whose view was never told one.
//!
//! Ferroan's frame holds no client view, so the field lives on the presence
//! instead: `Avatar.active_group` (`frame/inbound.rs`), runtime state the pin
//! never persists and that leaves with the presence, a fresh presence starting
//! at the zero id as a fresh client view's does. The writer is the circuit's
//! one 387 builder — `State::send_agent_data_update` is the only place in
//! `ferroan-client` that builds an `AgentDataUpdate`, so the (368) activate's
//! and the (386) request's both pass through it, and `group_bridge.rs` 79 is
//! where the viewer's chosen group is resolved before it does. That posts
//! `SceneCall::ActiveGroup` beside the packet, the region dispatches it to
//! `TerrainFrame::active_group`, and this row stores it. The reader is
//! `Scene::recipient_active_group`
//! (`frame/scene_derez_transfer_ownership.rs`), which the flags-0 leg hands
//! `give_to_temp_wearer` in place of 3981's second argument.
//!
//! A second writer arrived with Q451's review FIX A, and it is not this row.
//! The pin reads the membership inside the presence's own constructor
//! (`ScenePresence.cs` 1253) and publishes the presence only after it
//! (`SceneGraph.cs` 732), so a 387 alone leaves the window between an arrival
//! and the first update open: `Request::Arrive` carries an
//! `active_group: Option<Uuid>` (`frame.rs` 2985–3003) and the arrival's handler
//! writes the same field between `presences.entry(agent)` and
//! `scene.announce(agent)` (11558–11574), the region's seat having read the
//! membership before it posted. `None` names nothing and leaves what a 387 or an
//! earlier arrival named, which is the module-off and the no-active-membership
//! case and the one departure this carrier makes from the constructor's zeroing
//! branch; `crates/ferroan-region/entries/arrival-active-group-q451.md` records
//! it and the rest.
//!
//! # What this row does not carry
//!
//! The pin's guard at 3164 is the caller's and not this method's: the circuit
//! posts only for `expect.agent_id`, the same id the packet it built names, so
//! there is no other agent's update to refuse and no second view to write on.
//! Nothing bounds the field either. What writes it is the presence's own circuit,
//! through the 387's post or through the arrival that seated it, and what reads
//! it is a transfer to it, and it is one `Uuid` on a presence the frame already
//! holds, so it dies with the presence and no limit id is owed (`AGENTS.md` §6).
//!
//! A backlog can leave the stored group stale rather than lost. The post that
//! feeds it drops where the pin's write has no queue: the circuit's `post_scene`
//! drops it when the inbound queue is full, and the frame's own request channel
//! refuses one, so the flags-0 leg would deed to the group an earlier 387
//! named. `SceneCall::GroupTitle` rides the same door and carries the same
//! acceptance (Q758). Neither accumulates: a refused post costs one stale
//! `Uuid` on one presence, and the count of those presences is a bound the
//! frame already carries.
//!
//! `Scene::active_group_of` (`frame/scene_agent_queries.rs` 117–121), the read
//! `iwActiveGroup` answers through (`LSLSystemAPI.cs` 5068–5079), still takes
//! the group from `Scene.npcs` alone and so still answers the zero id for a
//! viewer. That is the divergence [docs/found/Q562.md](../../../../docs/found/Q562.md)
//! records and its own witness pins, and carrying the stored group into it
//! would change that item's recorded answer rather than this one's, so it is
//! left as it is and raised rather than applied.

use super::*;

impl Scene {
    /// Store the group the region's circuit named in the 387 it just sent this
    /// agent — the frame half of `SendAgentDataUpdate`'s write at
    /// `LLClientView.cs` 3165–3168.
    ///
    /// The pin's guard (3164) is the caller's: the circuit posts for the agent
    /// its own packet names, so there is no other agent's update to refuse
    /// here. A presence the frame no longer holds does nothing, in the shape
    /// `SendScenePresenceUpdate`'s null check has (`GroupsModule.cs`
    /// 1515–1516) — there is no client view left to write on once the presence
    /// is gone, and the post is dropped with it. No child check, because the
    /// pin's write has none.
    ///
    /// The store is the whole of it: no broadcast, no packet and no event,
    /// because the pin's method writes a field on the view the 387 is already
    /// going to and raises nothing. The frame does no I/O here either (D39).
    pub(super) fn active_group(&mut self, agent: Uuid, group: Uuid) {
        // The null check's shape (`GroupsModule.cs` 1515–1516).
        let Some(avatar) = self.presences.get_mut(&agent) else {
            return;
        };
        avatar.active_group = group;
    }
}
