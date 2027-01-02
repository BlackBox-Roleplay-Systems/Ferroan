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
// Copyright (c) 2026 Legion Builds
// Copyright (c) Contributors
//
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
//   Source/OpenSim.Region.OptionalModules/World/NPC/BotManager.cs
//     (`BotData.CollisionEventHost` 103, `CollisionPhysActor` and
//      `CollisionHandler` 125–126, `RemoveBot` 558–574 whose unsubscribe at
//      564 this crate's `Scene::remove_bot` now runs, the lazy attach
//      823–836 with its collect under `lock (m_bots)` at 825–833 and its
//      subscribe outside at 834–836, `SubscribeBotCollision` 852–862 with its
//      already-bridged answer at 854, the presence read at 855, the actor at
//      856, the null-actor return at 857 and the two field writes with the
//      `+=` at 859–861, `UnsubscribeBotCollision` 864–870 with the `-=` at
//      867 and the two clears at 868–869, `BotRegisterForCollisionEvents`
//      1801–1807 with the host write at 1805 and the subscribe at 1806,
//      `BotDeregisterFromCollisionEvents` 1809–1815 with the host clear at
//      1813 and the unsubscribe at 1814, over the gate
//      `GetBotWithPermission` 276–282 over `GetBot` 267–274 and `GetBotSP`
//      317–321)
//   Source/OpenSim.Region.Framework/Interfaces/IBotManager.cs
//     (the two doors' declarations at 247 and 250, with their docs at 246
//      and 249)
//   Source/OpenSim.Region.OptionalModules/World/NPC/NPCModule.cs
//     (`CheckPermissions` 451–486, the predicate the gate runs, over
//      `CreateNPC`, `DeleteNPC`, `GetNPC` and `GetOwner`)
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//     (`PhysicsActor`, the seat test Ferroan reads off `Body::has_actor`)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The bodies follow their C# methods step by step, in the pin's order of
// checks and with the pin's branches: the gate, then the record's host write
// or clear, then the subscription with its two guards. The recording that
// witnesses the two doors is `fixtures/npc/bot-collision.txt`, which
// `tools/npc-oracle` writes by compiling `BotManager.cs`, `IBotManager.cs`,
// `NPCModule.cs` and `INPCModule.cs`, with the small pin files its project
// compiles beside them, from the reference checkout over the row's doubles.
// The three notices above are the sources' own licence text, kept unchanged
// as `docs/PORTING.md` asks; no line of C# code is copied into this file.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
//   the pin's two fields `CollisionPhysActor` and `CollisionHandler`
//   (125–126) as one `bool`, which the pin sets and clears together
//   (859–861, 868–869) and which has no handler list behind it here, and the
//   seat test read off `Body::has_actor` (`motion.rs` 995–997) rather than
//   `sp?.PhysicsActor`; both are divergences, named in the bodies' own docs
//   and in `docs/found/Q639.md`, and each recorded as a decision of its own
//   under `docs/decisions/` — the first
//   `D-Q639-the-pins-two-collision-fields-are-one-flag-here`, the second
//   `D-Q639-the-seat-test-reads-the-body-actor-and-not-the-presence`.
// SPDX-License-Identifier: MIT

//! Q639's bot collision registration: the prim group a script registers a
//! bot's collision events against, and the bridge that registration attaches.
//!
//! The pin keeps both on `BotData` (103, 125–126) and reaches the host from
//! two public doors (1801–1815) and one private retry. What lands here is the
//! registration: the host write and clear, `SubscribeBotCollision` (852–862)
//! with its two guards, `UnsubscribeBotCollision` (864–870), the lazy attach
//! the navigation poll's last statements run (823–836), and the unsubscribe the
//! remove door already cited at `BotManager.cs` 564.
//!
//! What does not land is the bridge's delivery. The pin's subscription adds a
//! handler to `PhysicsActor.OnCollisionUpdate` and `OnBotCollision` (876–976)
//! turns each update into the host's six collision events behind the
//! `COLLISION_EVENT_MASK` (170–172), with the remembered collider UUIDs
//! (133–134) standing in for a collider the current set no longer names. That
//! is Q842b's and not Q842b1's: Q842b1 is on `origin/main` as the transport
//! this bridge will ride — `COLLISION_DELIVERIES` of 2,048,
//! `drain_collision_deliveries` and `Scene::collision_sound` as its first
//! caller — but its own entry file says the script events are not built and
//! names the mask, the filter, the phase order and the never-waiting post as
//! Q842b's remaining parts, and Q842a's queue row splits the two outright:
//! "Q639 keeps the registration for bots alone". So `collision_bridge` here is
//! the state the bridge will subscribe through and nothing reads it yet, the
//! same standing the record's `path_scripts` list (638) is in.
//!
//! The path-event half of the row is not here either. `FirePathEvent` (366–417)
//! posts `bot_update`, and `path_update` beside it for three of the four flags,
//! to every script the record holds, and Ferroan wires neither: SLua
//! `a02d459a` already declares `path_update` (`builtins.txt` 1649,
//! `LSLBuiltins/include/Luau/LSLBuiltins.h` 93, the 37th of its 43) and
//! Ferroan posts nothing to it, while `bot_update` is in no engine list at all.
//! [found/Q639.md](../../../../docs/found/Q639.md) records the edit list and
//! the two events' standing.
//!
//! The seat the subscription gates on is Ferroan's own: the pin reads
//! `sp?.PhysicsActor` off the bot's `ScenePresence`, and a presence here holds
//! a [`Body`](crate::motion::Body) whose `has_actor` (`motion.rs` 995–997) is
//! that null test. A fresh body has an actor, so a bot the create made is
//! physical and the bridge attaches at the door; the not-yet-physical case the
//! lazy attach exists for is a presence whose actor went away, which sitting
//! and the pose request both do.

use super::*;

impl Scene {
    // ── Q639 (P5.47b): bot collision registration ──────────────────────────

    /// `BotManager.BotRegisterForCollisionEvents` (`BotManager.cs` 1801–1807):
    /// the registration door's body. The gate runs first, as every write door
    /// reads it — `GetBotWithPermission` (267–282) at 1803, which is `GetBot`
    /// (267–274) and then `NPCModule.CheckPermissions` (`NPCModule.cs` 451–486)
    /// — and an id it refuses leaves the record untouched, as the pin's null
    /// answer leaves it.
    ///
    /// The gate's second check reads the **NPC** record's owner and not the
    /// session's: `CheckPermissions` looks `m_avatars[npcID]` up (456) and its
    /// private half compares the caller against `av.OwnerID` (482–486), which
    /// here is [`Self::npc_check_permissions`]. One create writes one owner to
    /// both records, and the two still part: `CreateNPC`'s ten-argument form
    /// (`NPCModule.cs` 158–160) takes the caller's own agent id beside its own
    /// owner, 168–176 refuses a chosen id only against a **live** presence, and
    /// `DeleteNPC` (417–449) touches `m_avatars` alone. A bot deleted through
    /// the NPC door — which leaves `m_bots` standing — and created again under
    /// the same id with a second owner carries the second on its avatar
    /// (`NPCAvatar.cs` 88, 96) and the first on `BotData.OwnerID` (64), and the
    /// pin's gate admits the second. Both collision doors read both records
    /// this way; `bot_door_gate` (`frame.rs` 23543–23548), which twenty doors
    /// read, and `remove_bot`'s gate (`frame.rs` 23478–23497) still read the
    /// session's alone, the same shape reported and not widened here.
    /// [found/Q639.md](../../../../docs/found/Q639.md) records it.
    ///
    /// The admitted door stores the host and then subscribes (1805–1806), in
    /// that order: a bot with no physics actor keeps its host and no bridge,
    /// which is the state [`Self::subscribe_collision_bridges`] exists for. A
    /// second registration replaces the first host, the pin's plain assignment,
    /// and re-runs the subscription, whose first guard (854) answers an
    /// attached bridge without a second write.
    ///
    /// The answer is whether the door ran, which is Ferroan's own: the pin's
    /// method answers void and a refused caller simply gets nothing.
    pub(super) fn bot_register_collision_events(
        &mut self,
        bot: Uuid,
        host: Uuid,
        caller: Uuid,
    ) -> bool {
        // `GetBotWithPermission` (267–282), the pin's two checks in its own
        // order: the session's record (267–274, answered at 278), then the
        // module's predicate (456, 482–486) over the NPC record's owner.
        if self.bots.record(bot).is_none() {
            return false;
        }
        if !self.npc_check_permissions(bot, caller) {
            return false;
        }
        // 1805: `data.CollisionEventHost = hostGroup;`
        if !self.bots.store_collision_host(bot, host) {
            return false;
        }
        // 1806: `SubscribeBotCollision(data);`
        let physical = self.collision_bridge_physical(bot);
        self.bots.subscribe_collision_bridge(bot, physical);
        true
    }

    /// `BotManager.BotDeregisterFromCollisionEvents` (`BotManager.cs`
    /// 1809–1815): the deregistration door's body, behind the same gate at
    /// 1811 and over the same two records, so the owner a reused id's second
    /// create stored is the one this door reads too.
    ///
    /// The pin does not compare the group it was given against the one the
    /// record holds: 1813 clears `CollisionEventHost` whatever the argument
    /// was, so a deregistration from a second script takes the first script's
    /// host with it. `host` is carried for the shape Q556's binding will call
    /// this through and reads nothing here, which is the pin's own behaviour
    /// and not an omission.
    pub(super) fn bot_deregister_collision_events(
        &mut self,
        bot: Uuid,
        host: Option<Uuid>,
        caller: Uuid,
    ) -> bool {
        // 1809–1815: `hostGroup` is not compared against `CollisionEventHost`.
        let _ = host;
        // The same two checks at 1811, over the same two records.
        if self.bots.record(bot).is_none() {
            return false;
        }
        if !self.npc_check_permissions(bot, caller) {
            return false;
        }
        // 1813: `data.CollisionEventHost = null;`
        if !self.bots.clear_collision_host(bot) {
            return false;
        }
        // 1815: `UnsubscribeBotCollision(data);`
        self.bots.unsubscribe_collision_bridge(bot);
        true
    }

    /// `BotManager.UnsubscribeBotCollision` (`BotManager.cs` 864–870), from
    /// the remove door's own call at 564. The pin clears the two bridge fields
    /// and leaves `CollisionEventHost` (103) standing, so a remove leaves a
    /// record with a host and no bridge — a state the session cannot read
    /// afterwards, 569–570 dropping the record two statements later. `Scene::
    /// remove_bot` hands that record back out of the drop instead, the
    /// counterpart of the `BotData` reference the pin's oracle holds past the
    /// removal, and the replay reads the `removed_` block off it.
    pub(super) fn unsubscribe_bot_collision(&mut self, bot: Uuid) {
        self.bots.unsubscribe_collision_bridge(bot);
    }

    /// `BotManager.NavPollTick`'s last statements (`BotManager.cs` 823–836):
    /// the lazy attach. Every record that holds a host and no bridge is
    /// subscribed, in the dictionary's slot order, and the walk is
    /// [`BotSession`](crate::bot::BotSession)'s own
    /// `subscribe_needing_collision_bridges`. The pin's two passes are 826–833's
    /// collect under `m_bots`'s lock and 834–836's subscribe outside it, the
    /// lock's purpose being that a subscription which reaches the module cannot
    /// re-enter the walk; the frame thread holds the session for the whole
    /// poll, so nothing can re-enter here and one walk keeps the pin's order and
    /// its per-record result.
    ///
    /// The pin's storage is 825's list starting `null` and filled by 831's `??=`
    /// on the first eligible record, so what it allocates is the eligible
    /// records and not the region's live bots. That count is the **retained**
    /// records' — an NPC door's delete leaves a record with its host standing
    /// (`bot.rs`'s `bots` note) — so a list of them is one this crate would
    /// allocate at each 500 ms tick and grow with every delete the region ever
    /// made, the live cap never interrupting the sequence. The walk answers one
    /// record at a time, builds nothing, and still visits every eligible record.
    ///
    /// A bot the walk finds and the subscription refuses — no physics actor
    /// yet — stays in the same state and is visited again next tick, which is
    /// what 823–824's comment is for: the host was registered before the bot
    /// was physical, and the poll retries until it is.
    pub(super) fn subscribe_collision_bridges(&mut self) {
        // The presence read is 855–857's `sp?.PhysicsActor != null`, and the
        // walk holds the session's `bots` mutably across every visit, so it is
        // read through the field the closure borrows and not through
        // [`Self::collision_bridge_physical`], which borrows the whole scene.
        let presences = &self.presences;
        self.bots.subscribe_needing_collision_bridges(|bot| {
            presences
                .get(&bot)
                .is_some_and(|avatar| avatar.body.has_actor())
        });
    }

    /// The pin's `sp?.PhysicsActor != null` (`BotManager.cs` 855–857), read off
    /// the bot's presence. A bot with no seat is the pin's null `GetBotSP`,
    /// which answers no actor either; a seat with no actor is a presence whose
    /// physics went away, and both answer false, which leaves the bridge
    /// unattached for the poll to retry.
    fn collision_bridge_physical(&self, bot: Uuid) -> bool {
        self.presences
            .get(&bot)
            .is_some_and(|avatar| avatar.body.has_actor())
    }
}
