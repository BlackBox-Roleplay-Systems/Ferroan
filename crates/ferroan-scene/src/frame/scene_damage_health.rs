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
// Also cited, under its own notice (BSD-3-Clause (Halcyon)):
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs,
//   Source/Phlox.ScriptEngine/PhloxEngine.cs,
//   Source/Phlox.ScriptEngine/PhloxExecutionScheduler.cs.
// Also cited, under its own notice (Apache-2.0):
//   Source/InWorldz.Phlox/Glue/SyscallShim.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/Phlox.ScriptEngine/PhloxEngine.cs
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//   Source/InWorldz.Phlox/Glue/SyscallShim.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs
//   Source/Phlox.ScriptEngine/PhloxExecutionScheduler.cs
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q474 (P4.G8.11), the damage and health row: the two scene calls
//! `llSetDamage` and `llGetHealth`, the two lane calls `llDamage` and
//! `llSetHealth`, and the per-call delivery that posts `on_damage` and
//! `final_damage` to every script on every worn attachment.
//!
//! The row lands here and not in `frame.rs` because that file is busy: this
//! module is one `impl Scene` block beside the others Q795c split out, and
//! `frame.rs` carries only the one `mod` line, the two `SCENE_*` import names,
//! the `Request` variants and the dispatch arms that reach it.
//!
//! The pin's bodies are `LSLSystemAPI.cs` 6696-6713 (`llSetDamage` and
//! `PrimSetDamage`), 20124-20132 (`llGetHealth`), 20157-20171 (`llSetHealth`)
//! and 21735-21750 (`llDamage`) at Pin10 `7dbaf74dd6`; the delivery is
//! `PhloxEngine.cs` 1871-1956 (`OnAvatarDamage`, `OnAvatarDamageApplied`,
//! `DamageDetectParams` and `AttachmentScripts`); and the door the last two
//! reach is `ScenePresence.ApplyDamage` (`ScenePresence.cs` 5813-5855), which
//! [`crate::health::apply_damage`] already ports.
//!
//! `llAdjustDamage` is not here: it is script-local, writing the running
//! handler's own batch through [`BatchHook`] and the C entry in
//! `ferroan-scripting`'s executor, which reads the handoff the drive published
//! for the session running it. The split is the pin's own —
//! `Shim_llAdjustDamage` (`SyscallShim.cs` 6812-6818, table slot 604) pops its
//! float and its integer and calls `LSLSystemAPI.llAdjustDamage` inline, beside
//! the two shims that defer through `RunAsync` — and it is **not** because the
//! frame thread is the one blocked in the door's wait. The pin blocks the thread
//! that raised the damage (`PhloxEngine.cs` 1888), which for `llDamage` and
//! `llSetHealth` is the scheduler's pool worker and not the region's; Ferroan's
//! counterpart is the async lane's drain worker, so that worker owns the wait
//! here and [`DamageWait`] carries the post's remains across the two frame
//! requests, which lets the frame return to its loop between them and answer a
//! handler's own scene call while the batch is still unlanded.

use super::*;

use crate::health::{DamageDone, DamageEntry, DamagePosted, Door, TYPE_GENERIC};
use ferroan_scripting::{
    DamageAdjust, DamageEventKind, DamageLaneFactory, DamagePost, LaneAnswer, LaneArg, LaneFault,
    LaneKind, LaneOutcome, LaneRegistration, ServiceHost,
};

/// The value the pin's `llGetHealth` answers for a key it cannot parse, a
/// presence that is not there and a child agent (`LSLSystemAPI.cs`
/// 20126-20127 and 20129-20130): `-1f`, the one value no health can hold, so
/// a script can tell the three apart from a presence it read.
///
/// Q532's `osGetHealth` answers the same `-1f` for an id it cannot parse, for
/// the zero id and for a presence that is not there (`LSLSystemAPI.cs`
/// 11868-11870), and carries no child-agent test where `llGetHealth` has one, so
/// this row's module imports the value rather than naming a second `-1.0` beside
/// it.
pub(super) const HEALTH_UNRESOLVED: f32 = -1.0;

/// The clamp `llSetDamage` and `llSetHealth` both run: `Math.Clamp(value, 0f,
/// 100f)` — `LSLSystemAPI.cs` 6712 writing `SceneObjectGroup.Damage`, and
/// 20167 clamping the health before it takes the difference. This is .NET's
/// float overload, which compares with the operators and so keeps a signed
/// zero (`-0.0` is neither below `0.0` nor above it and survives) and lets a
/// NaN through both tests, because NaN compares false against everything.
///
/// Q532's `osSetHealth` runs the same overload with a low bound of **1** instead
/// of 0 (`LSLSystemAPI.cs` 13312, `Math.Clamp(health, 1f, 100f)`), so its module
/// imports this function and passes its own bounds rather than writing a second
/// clamp whose only difference is one of the two numbers.
pub(super) fn math_clamp(value: f32, min: f32, max: f32) -> f32 {
    if value < min {
        min
    } else if value > max {
        max
    } else {
        value
    }
}

/// The pin's damage ceiling: the `100f` both of this row's clamps name as a
/// literal — `Math.Clamp(damage, 0f, 100f)` writing `SceneObjectGroup.Damage`
/// in `PrimSetDamage` (`LSLSystemAPI.cs` 6712), and
/// `Math.Clamp(health, 0f, 100f)` in `llSetHealth` (20167) before it turns the
/// health into the difference the door lands.
///
/// This is **not** [`crate::health::HEALTH_DEFAULT`], which is a fresh
/// presence's `m_health` (`ScenePresence.cs` 391): a different fact that
/// happens to carry the same number. Nothing in the pin ties the two together,
/// so binding the damage bound to the presence default would move the clamp if
/// that default ever moved. The replay's clamp-high section compares the
/// recorded line against `100.0` written out rather than against a scene
/// constant, so the recording is bound to the pin's literal and not to
/// whatever constant the code happens to use.
pub(super) const DAMAGE_CLAMP_MAX: f32 = 100.0;

/// The batch as the `on_damage` adjust hook: `PhloxEngine.DamageDetectParams`
/// puts `AdjustDamage = adjustable ? (v => entry.Amount = v) : null` on an
/// adjustable record (`PhloxEngine.cs` 1932 at Pin10), and
/// `LSLSystemAPI.llAdjustDamage` invokes it through the running event's detect
/// record (`LSLSystemAPI.cs` 20154 at Pin10).
///
/// The hook holds a clone of the batch, and [`DamageBatch`] clones over one
/// `Arc<Mutex<Vec>>`, so the write lands on the very entries the door lands
/// from and not on a copy of them. `llAdjustDamage`'s own bounds stay on the
/// scripting side, which checks the index against [`DamageAdjust::len`] before
/// it calls in — the pin's `number >= vars.Length` test (20152) — because the
/// number crosses the C boundary as an `int32`.
/// [`DamageBatch::adjust`] writes nothing for an index past the end anyway,
/// the pin's null-conditional's answer.
#[derive(Clone)]
struct BatchHook {
    batch: DamageBatch,
}

impl DamageAdjust for BatchHook {
    fn len(&self) -> usize {
        self.batch.len()
    }

    fn adjust(&self, index: usize, amount: f32) {
        self.batch.adjust(index, amount);
    }
}

/// One damage delivery, built per call and carried through the door's two halves.
///
/// The pin's delivery is the engine's own subscriber
/// (`PhloxEngine.cs` 456-457 subscribes all three triggers), which resolves the
/// worn scripts off the `ScenePresence` it is handed. Ferroan's scene state
/// lives behind the frame thread's `&mut Scene`, which a long-lived listener
/// cannot hold, so the delivery carries what the walk resolved *before* the
/// door ran: the script thread and the worn LSL item ids, in the pin's order.
/// [`Scene::raise_damage_worn`] builds one for the call and [`DamageWait`] hands
/// it to the lane worker across the wait, so nothing is swapped into
/// [`Scene`]'s `damage_listener` and a delivery the region installed through
/// [`TerrainFrame::set_damage_listener`] is neither displaced for the call nor
/// consulted by a scripted one
/// ([docs/found/Q474.md](../../../../docs/found/Q474.md) records the deviation
/// from Q572's "installs one" wording, and the two divergences carrying the
/// delivery instead of installing it opens).
struct ScriptDelivery {
    /// The script thread the two events post to. Held as an `Arc` because the
    /// frame's own clock holds one; [`ScriptThread::post_damage`] is the
    /// never-wait shape, so the frame never blocks on the thread it posts to.
    thread: Arc<ScriptThread>,
    /// Every LSL script item on every part of every attachment the presence
    /// wears, in [`StoredScene::group_script_items`]'s order — the pin's
    /// `AttachmentScripts` (`PhloxEngine.cs` 1938-1956). Empty for a presence
    /// wearing nothing, which posts nothing and skips the wait, as the pin's
    /// `posted > 0` does (1888).
    items: Vec<Uuid>,
}

impl DamageListener for ScriptDelivery {
    /// `PhloxEngine.OnAvatarDamage` (1871-1897): the batch's count as the
    /// handler's one argument, one adjustable detect record per entry, and the
    /// `CountdownEvent(1)` the door's wait bounds.
    fn avatar_damage(&self, _agent: Uuid, batch: &DamageBatch) -> DamagePosted {
        // The pin's counter starts at one (1880), takes one per post (1884) and
        // gives the initial one back after the loop (1887), so the wait
        // completes when every posted handler has answered.
        let done = DamageDone::new();
        let hook: Arc<dyn DamageAdjust> = Arc::new(BatchHook {
            batch: batch.clone(),
        });
        // `new object[] { batch.Count }` (1882): the batch's length is the
        // handler's one argument. The door bounds the batch at
        // [`crate::health::DAMAGE_BATCH`] before it raises this, so the
        // conversion cannot saturate; the fallback is the shape's own bound
        // and not a value any batch reaches.
        let count = i32::try_from(batch.len()).unwrap_or(i32::MAX);
        let mut posted = 0usize;
        for item in &self.items {
            done.add_count();
            posted += 1;
            let post = DamagePost {
                kind: DamageEventKind::OnDamage,
                count,
                hook: Some(Arc::clone(&hook)),
                done: Some(Arc::new({
                    let done = done.clone();
                    move || done.signal()
                }) as Arc<dyn Fn() + Send + Sync>),
            };
            // `if (!PostScriptEvent(...)) done.Signal();` (1885-1886): a post
            // the thread refused never reached the command loop, so nothing
            // there will signal its completion.
            if self.thread.post_damage(*item, post).is_err() {
                done.signal();
            }
        }
        done.signal();
        DamagePosted::new(posted, done)
    }

    /// `PhloxEngine.OnAvatarDamageApplied` (1899-1911): the same scripts, the
    /// same count, no adjust hook (1932's `adjustable: false`) and no callback
    /// — the pin waits on neither, and [`crate::health::apply_damage`] runs
    /// this after the amounts landed.
    fn avatar_damage_applied(&self, _agent: Uuid, batch: &DamageBatch) {
        let count = i32::try_from(batch.len()).unwrap_or(i32::MAX);
        for item in &self.items {
            let post = DamagePost {
                kind: DamageEventKind::FinalDamage,
                count,
                hook: None,
                done: None,
            };
            // A post the thread refused is dropped: the pin's `PostScriptEvent`
            // answers false here too and `OnAvatarDamageApplied` ignores the
            // answer (1906-1907).
            let _ = self.thread.post_damage(*item, post);
        }
    }

    /// `PhloxEngine.OnAvatarKilled` (1836-1851) posts `on_death` per part with
    /// no arguments. No row of the merged set claims script-level `on_death`
    /// delivery — Q572's kill test is the `EventManager` trigger's, and the
    /// engine's `LSLEvent` carries the member — so this is a no-op and
    /// [docs/found/Q474.md](../../../../docs/found/Q474.md) records the gap
    /// rather than half-porting the post.
    fn avatar_kill(&self, _killer_local_id: u32, _agent: Uuid) {}
}

/// The door's handoff between the frame thread and the lane worker (Q474): what
/// the raise left behind when it returned to its loop, and what the landing half
/// needs after the wait the worker owns has ended.
///
/// The pin needs no such thing. `ApplyDamage` posts `on_damage` and then blocks
/// in `CountdownEvent.Wait` on one thread (`ScenePresence.cs` 5827,
/// `PhloxEngine.cs` 1888), so the batch and the delivery are locals of the frame
/// that ran the door. Ferroan's scene state belongs to the frame thread (D39)
/// and the thread that raised the damage is the async lane's drain worker (D6),
/// so the door is two frame requests and this carries what crosses between them.
///
/// `listener` is the delivery the raise built and not the scene's installed one,
/// for the reason [`Scene::raise_damage_worn`] states: a second damage landing
/// during the wait must not be answered by this batch's scripts.
pub(crate) struct DamageWait {
    /// The `CountdownEvent` the delivery built, at one count per posted handler
    /// and signalled by each of them. The landing half does not read it; the
    /// worker waits on it between the two requests.
    done: DamageDone,
    /// The batch the handlers adjust and the landing reads, shared over one
    /// `Arc<Mutex<Vec>>` — which is what makes an `llAdjustDamage` that runs
    /// during the wait the amount that lands.
    batch: DamageBatch,
    /// Whose health the batch lands on.
    agent: Uuid,
    /// The delivery `final_damage` and the kill go through.
    listener: Arc<dyn DamageListener>,
    /// The door's announce rule, which [`Scene::ll_damage`] and
    /// [`Scene::ll_set_health`] both set to the scripted `true`.
    announce: bool,
}

impl DamageWait {
    /// The worker's first step: bound the posted handlers where the pin bounds
    /// them, through the same [`crate::health::wait_for_damage_handlers`] the
    /// single-threaded door runs.
    ///
    /// The fields are private to this module, so the raw-scene rig — which has
    /// no frame to send [`Request::LlDamageLanded`] to and so cannot run
    /// [`damage_waited`] — reaches the production wait through this rather than
    /// rebuilding a second one beside it.
    pub(crate) fn wait_for_handlers(&self) {
        crate::health::wait_for_damage_handlers(self.agent, &self.done);
    }
}

impl Scene {
    // ── The Q474 damage and health row ────────────────────────────────────

    /// `llSetDamage` (Q474): `if (m_host == null) return;
    /// PrimSetDamage(m_host, damage)` (`LSLSystemAPI.cs` 6696-6700 at Pin10),
    /// and `PrimSetDamage` (6708-6714) takes the part's group and writes
    /// `group.Damage = Math.Clamp(damage, 0f, 100f)`. `SceneObjectGroup.Damage`
    /// is the root part's (`SceneObjectGroup.cs` 2069-2074), so the write lands
    /// on the group's root whichever prim's script named it, and a part with no
    /// group is the pin's null return.
    ///
    /// Nothing is saved: the pin keeps the value on the part and no column
    /// carries it, so a restored part reads `-1.0` again
    /// (`SceneObjectPart.cs` 359). The scene's collision damage reads the same
    /// value; the row that reads it is P4.20's and not this one's.
    pub(super) fn scene_set_damage(&self, call: &SceneCall) -> SceneAnswer {
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            // The pin's null host: a gone part writes nothing.
            return SceneAnswer::Value(SceneValue::Void);
        };
        let Some(damage) = call.args.floats.first().copied() else {
            return SceneAnswer::Failed("llSetDamage arrived without its argument".into());
        };
        // A part whose group is gone refuses, as the pin's `group == null`
        // return does, and `set_part_damage` answers false for one.
        self.objects
            .set_part_damage(local_id, math_clamp(damage, 0.0, DAMAGE_CLAMP_MAX));
        SceneAnswer::Value(SceneValue::Void)
    }

    /// `llGetHealth` (Q474): `if (!UUID.TryParse(id, out agentId)) return -1f;
    /// sp = World?.GetScenePresence(agentId); if (sp == null || sp.IsChildAgent)
    /// return -1f; return sp.Health;` (`LSLSystemAPI.cs` 20124-20132 at Pin10).
    ///
    /// The read carries **no** gate: neither the region's `AllowDamage` nor the
    /// script's permissions nor a parcel rule stops it, which is what makes it
    /// this row's readback of a damage the region refused. The child test is
    /// `IsChildAgent`, the presence's own flag (`ScenePresence.cs` 1001), and
    /// not the root-agent test `Body::is_child` adds an unarrived actor to.
    pub(super) fn scene_get_health(&self, call: &SceneCall) -> SceneAnswer {
        let Some(text) = call.args.texts.first() else {
            return SceneAnswer::Value(SceneValue::Float(HEALTH_UNRESOLVED));
        };
        let Some(agent) = try_parse_uuid(&String::from_utf8_lossy(text)) else {
            return SceneAnswer::Value(SceneValue::Float(HEALTH_UNRESOLVED));
        };
        let health = self
            .presences
            .get(&agent)
            .map_or(HEALTH_UNRESOLVED, |avatar| {
                if avatar.body.child_agent() {
                    HEALTH_UNRESOLVED
                } else {
                    avatar.health.health()
                }
            });
        SceneAnswer::Value(SceneValue::Float(health))
    }

    /// Every LSL script item on every attachment `agent` wears, in the pin's
    /// `AttachmentScripts` order (Q474): the presence's attachments in
    /// insertion order, each group's parts root first, each part's task
    /// inventory in stored order, the `LSLText` rows only.
    fn worn_script_items(&self, agent: Uuid) -> Vec<Uuid> {
        let mut items = Vec::new();
        for attachment in self.attachments_of(agent) {
            items.extend(self.objects.group_script_items(attachment.root_local_id));
        }
        items
    }

    /// The door's raise half with this row's delivery (Q474), and the handoff
    /// its wait leaves behind.
    ///
    /// `None` is the pin's return before it raises anything — an empty batch, a
    /// batch past [`crate::health::DAMAGE_BATCH`], the guard at 5822, a god or
    /// an invulnerable presence taking nothing — and also a raise that owed no
    /// wait and this function landed there: nothing posted, which is
    /// `PhloxEngine.OnAvatarDamage`'s `m_ExeScheduler == null` return (1872) and
    /// what a region that never started a script thread gives, or the raiser
    /// being the script thread the `canWait` test (1877) skips the wait for.
    ///
    /// `Some` is the case the pin runs on the thread that raised the damage and
    /// Ferroan runs on the async lane's worker: `on_damage` is posted, the wait
    /// is owed and the batch is unlanded. [`DamageWait`] carries it to that
    /// worker, which waits and then asks the frame to land it.
    ///
    /// The delivery is built here and carried in the handoff and **not** swapped
    /// into `damage_listener`: that field is what a region-installed delivery
    /// answers with, and a swap would put this batch's scripts in front of a
    /// second damage landing during the wait, which the single-threaded door
    /// could not see and this one now can.
    ///
    /// Q532's `osCauseDamage` and `osSetHealth` reach the door from the frame as
    /// scene calls rather than from the lane, and this is the one place both rows
    /// raise a batch from, so the function is `pub(super)` and their module calls
    /// it rather than writing a second raise. The caller they hand it is the
    /// script thread's own id, the thread `PhloxEngine.cs` 1877's `canWait`
    /// reads false for — that line's `WorkerThreadId` is "the script thread",
    /// `PhloxExecutionScheduler.cs` 1305-1307 — so the batch lands without the
    /// wait; `frame/scene_ossl_health.rs` records what follows from that.
    pub(super) fn raise_damage_worn(
        &mut self,
        agent: Uuid,
        batch: DamageBatch,
        announce: bool,
        caller: ThreadId,
    ) -> Option<DamageWait> {
        let Some(thread) = self.script_clock.thread.clone() else {
            // No thread to post to: the pin's null-handler case, and the whole
            // door on one thread, which is what every non-scripted caller runs.
            let _ = self.apply_damage(agent, batch, announce, caller);
            return None;
        };
        let delivery = Arc::new(ScriptDelivery {
            thread,
            items: self.worn_script_items(agent),
        }) as Arc<dyn DamageListener>;
        // Both guard reads are the frame's own, taken before the presence is
        // borrowed mutably, exactly as `Scene::apply_damage` takes them.
        let viewer_god = self.viewer_is_god(agent);
        let script = self.script_clock.thread.as_ref().map(|thread| thread.id());
        let may_wait = may_wait_for(caller, script);
        let avatar = self.presences.get_mut(&agent)?;
        let posted = crate::health::raise_damage(
            &avatar.health,
            &Door {
                agent,
                viewer_god,
                listener: Some(delivery.as_ref()),
                may_wait,
            },
            &batch,
        )?;
        // `PhloxEngine.cs` 1888's own three conditions, and the same landing
        // either way: the wait runs where it is owed and the batch lands as the
        // handlers left it.
        let owed = if posted.posted() > 0 && may_wait {
            posted.done().cloned()
        } else {
            None
        };
        let Some(done) = owed else {
            let outcome = crate::health::land_damage(
                &mut avatar.health,
                agent,
                Some(delivery.as_ref()),
                &batch,
                announce,
            );
            self.announce_damage(agent, Some(outcome));
            return None;
        };
        Some(DamageWait {
            done,
            batch,
            agent,
            listener: delivery,
            announce,
        })
    }

    /// The door's landing half (Q474), on the second request the lane worker
    /// sends once the wait it owns has ended.
    ///
    /// The [`crate::health::DamageOutcome`] it lands is not handed back, and
    /// that is not a dropped step. The pin's two API methods are `void`, so the
    /// lane body answers nothing whatever the door did; the outcome's one
    /// outside-facing field, `send`, is the `HealthMessage`
    /// [`Self::announce_damage`] writes here exactly as
    /// [`Scene::apply_damage`] writes it; and the kill is not in the outcome at
    /// all but delivered inside [`crate::health::land_damage`] through the
    /// listener this handoff carries. `kill` and `dead` are the report
    /// [`TerrainFrame::apply_damage`] makes to a region caller, and a scripted
    /// damage has none — the region's own damage rows are the collision path,
    /// which is not merged.
    ///
    /// A presence that left during the wait lands nothing. The pin's `sp` is a
    /// live `ScenePresence` the deferred delegate holds, so its batch lands on
    /// an orphan and the `SendHealth` goes to a client that may be gone;
    /// Ferroan's presence is gone from `self.presences` with the viewer, and
    /// [docs/found/Q474.md](../../../../docs/found/Q474.md) records the
    /// divergence rather than inventing an orphan.
    pub(super) fn land_damage_worn(&mut self, wait: DamageWait) {
        let DamageWait {
            batch,
            agent,
            listener,
            announce,
            ..
        } = wait;
        let outcome = {
            let Some(avatar) = self.presences.get_mut(&agent) else {
                tracing::warn!(
                    "ferroan-scene: the damage batch for {agent} landed on no presence: \
                     the on_damage wait outlived it"
                );
                return;
            };
            crate::health::land_damage(
                &mut avatar.health,
                agent,
                Some(listener.as_ref()),
                &batch,
                announce,
            )
        };
        self.announce_damage(agent, Some(outcome));
    }

    /// The `HealthMessage` the door's answer names (Q474): 5848 and 5854's
    /// `ControllingClient.SendHealth`, the `HealthMessage` on the task throttle
    /// (`LLClientView.cs` 3439–3444), and handed the answer back so the caller
    /// still has it. [`Scene::apply_damage`] and [`Self::land_damage_worn`] both
    /// announce through this, so the single-threaded door and the lane's landing
    /// half cannot drift on the one packet a recording compares.
    pub(super) fn announce_damage(
        &mut self,
        agent: Uuid,
        outcome: Option<DamageOutcome>,
    ) -> Option<DamageOutcome> {
        if let Some(DamageOutcome {
            send: Some(health), ..
        }) = &outcome
        {
            self.send(&agent, AvatarPacket::Health(*health));
        }
        outcome
    }

    /// `llDamage` (Q474): the pin's body at `LSLSystemAPI.cs` 21735-21750, in
    /// its own order — the host, the target's presence, the child test, the
    /// region's `AllowDamage`, then the door with `announce: true`. The target
    /// key is parsed on the lane worker, before the request, because the pin's
    /// `UUID.TryParse` refusal (21738) returns before it touches the world.
    ///
    /// The entry the door lands is the one-`DamageEntry` list the pin's
    /// single-entry `ApplyDamage` overload builds
    /// (`ScenePresence.cs` 5813-5814): the host prim's UUID and owner, the
    /// host's local id, the amount and the damage type the script named.
    ///
    /// A host part the scene no longer holds is this row's answer for the
    /// pin's missing host: the pin's `m_host` is a live part whose script stops
    /// with it, so the two cannot be told apart from here and both do nothing.
    ///
    /// The answer is the door's raise half: `None` when the pin returns before
    /// it raises anything or when the frame landed the batch itself, and `Some`
    /// with the post's remains where the wait is owed — see
    /// [`Scene::raise_damage_worn`]. The pin's body is `void` and returns
    /// nothing whatever the gates did; the two are not the same question, and
    /// the lane body answers the void from the second.
    pub(super) fn ll_damage(
        &mut self,
        host: (Uuid, Uuid),
        target: Uuid,
        amount: f32,
        damage_type: i32,
        caller: ThreadId,
    ) -> Option<DamageWait> {
        let local_id = self.objects.local_id_of_uuid(host.0)?;
        let child = self
            .presences
            .get(&target)
            .map(|avatar| avatar.body.child_agent());
        let child = child?;
        if child {
            return None;
        }
        if !self.allow_damage {
            return None;
        }
        let batch = DamageBatch::new(vec![DamageEntry::new(
            host.0,
            host.1,
            local_id,
            amount,
            damage_type,
        )]);
        self.raise_damage_worn(target, batch, true, caller)
    }

    /// `llSetHealth` (Q474): the pin's body at `LSLSystemAPI.cs` 20157-20171,
    /// in its own order — the target's presence, the child test, the region's
    /// `AllowDamage`, then `health = Math.Clamp(health, 0f, 100f)` and the door
    /// with the *difference* `sp.Health - health` as the amount, `TYPE_GENERIC`
    /// as the type and `announce: true`. An absolute set is a damage through
    /// the one door, so a heal is a negative amount and an invulnerable or god
    /// presence keeps its health as the door rules (20166-20167's comment).
    ///
    /// The pin has no host-null test here — unlike `llDamage` (21737) — because
    /// its `m_host` is a live part; the local id this resolves for the entry is
    /// resolved the same way, and a part the scene no longer holds does nothing,
    /// as [`Self::ll_damage`] records. The answer is the door's raise half, for
    /// the reason that records.
    pub(super) fn ll_set_health(
        &mut self,
        host: (Uuid, Uuid),
        target: Uuid,
        health: f32,
        caller: ThreadId,
    ) -> Option<DamageWait> {
        let presence = self
            .presences
            .get(&target)
            .map(|avatar| (avatar.body.child_agent(), avatar.health.health()));
        let (child, current) = presence?;
        if child {
            return None;
        }
        if !self.allow_damage {
            return None;
        }
        let local_id = self.objects.local_id_of_uuid(host.0)?;
        let wanted = math_clamp(health, 0.0, DAMAGE_CLAMP_MAX);
        let batch = DamageBatch::new(vec![DamageEntry::new(
            host.0,
            host.1,
            local_id,
            current - wanted,
            TYPE_GENERIC,
        )]);
        self.raise_damage_worn(target, batch, true, caller)
    }
}

// ── The two lane calls' bodies (Q474) ─────────────────────────────────────

/// The void outcome both bodies answer with: the pin's two shims route through
/// `RunAsync` (`SyscallShim.cs` 6820-6826 and 7168-7175 at Pin10) and both API
/// methods are `void`, so a call answers nothing whatever the gates did.
fn void_outcome() -> LaneOutcome {
    LaneOutcome {
        value: LaneAnswer::Void,
        delay_ms: 0,
        event: None,
        email: None,
    }
}

/// The factory the region frame installs on the script thread at startup
/// (Q474): one body per name, built over the frame's own request channel,
/// because each carries the host the script runs on and the frame thread owns
/// the scene state (D39). `llDamage` and `llSetHealth` are the pin's two
/// `RunAsync` damage calls; a name the row does not register answers `None`,
/// and the thread registers no body for it, so a script calling one faults with
/// the lane's own message.
pub(crate) fn damage_lane_factory(requests: Sender<Request>) -> DamageLaneFactory {
    Arc::new(move |name: &str, host: &ServiceHost| {
        let host = (host.prim, host.owner);
        // One clone of the channel per registration: the factory is an `Fn`, so
        // it cannot move the one it holds, and every body it builds owns a
        // sender of its own.
        match name {
            "llDamage" => {
                let requests = requests.clone();
                Some(LaneRegistration {
                    kind: LaneKind::Async,
                    failure: LaneAnswer::Void,
                    body: Arc::new(move |args: &[LaneArg]| {
                        ll_damage_body(args, "llDamage", &requests, host)
                    }),
                })
            }
            "llSetHealth" => {
                let requests = requests.clone();
                Some(LaneRegistration {
                    kind: LaneKind::Async,
                    failure: LaneAnswer::Void,
                    body: Arc::new(move |args: &[LaneArg]| {
                        ll_set_health_body(args, "llSetHealth", &requests, host)
                    }),
                })
            }
            _ => None,
        }
    })
}

/// `llDamage(key target, float amount, integer damageType)`'s body (Q474): the
/// key the pin's `UUID.TryParse` refuses (21738) answers nothing without
/// reaching the frame, and the three arguments the declared signature gives
/// (`builtins.txt` 44) cross as they are.
///
/// The frame answers with the door's raise half and returns to its loop, so this
/// worker — the async lane's counterpart of the pin's pool worker, and the thread
/// `PhloxEngine.cs` 1888 blocks — owns the bound, and a second request lands the
/// batch once the wait has ended. The script therefore resumes after the
/// adjusted amounts landed, as the pin's `CompleteSyscall` following
/// `ApplyDamage` inside the deferred delegate does (7173-7174), and the `canWait`
/// test the door's wait makes (1877) reads true here: the caller is this worker
/// and not the script thread the request was raised on. [`damage_waited`] is the
/// wait and the landing, and states why the bound is here.
///
/// A frame that has stopped answers at once with no damage, the pin's
/// `World == null` return (21736): the send fails, or the frame drops the reply
/// without answering, or it raises nothing and lands the batch itself, and all
/// three read as the guard.
fn ll_damage_body(
    args: &[LaneArg],
    name: &str,
    requests: &Sender<Request>,
    host: (Uuid, Uuid),
) -> Result<LaneOutcome, LaneFault> {
    // The pin's `UUID.TryParse` refusal (21738) returns before it touches the
    // world, so a key the parser refuses answers nothing and reaches no frame.
    let Some(target) = key_arg(args, name, 0)? else {
        return Ok(void_outcome());
    };
    let amount = float_arg(args, name, 1)?;
    let damage_type = int_arg(args, name, 2)?;
    let caller = std::thread::current().id();
    let (reply, answered) = std::sync::mpsc::channel();
    if requests
        .send(Request::LlDamage {
            host,
            target,
            amount,
            damage_type,
            caller,
            reply,
        })
        .is_err()
    {
        return Ok(void_outcome());
    }
    let Ok(Some(wait)) = answered.recv() else {
        return Ok(void_outcome());
    };
    damage_waited(requests, wait);
    Ok(void_outcome())
}

/// `llSetHealth(key id, float health)`'s body (Q474): the pin's `UUID.TryParse`
/// refusal (20159-20160) and the two arguments the declaration carries
/// (`slua-patch/ll-builtins.txt`, the engine's own key form for the family —
/// `llGetHealth key id` at `builtins.txt` 129).
///
/// The two requests and the wait the worker owns are [`ll_damage_body`]'s, for
/// the reason it states, and a frame that has stopped answers at once.
fn ll_set_health_body(
    args: &[LaneArg],
    name: &str,
    requests: &Sender<Request>,
    host: (Uuid, Uuid),
) -> Result<LaneOutcome, LaneFault> {
    let Some(target) = key_arg(args, name, 0)? else {
        return Ok(void_outcome());
    };
    let health = float_arg(args, name, 1)?;
    let caller = std::thread::current().id();
    let (reply, answered) = std::sync::mpsc::channel();
    if requests
        .send(Request::LlSetHealth {
            host,
            target,
            health,
            caller,
            reply,
        })
        .is_err()
    {
        return Ok(void_outcome());
    }
    let Ok(Some(wait)) = answered.recv() else {
        return Ok(void_outcome());
    };
    damage_waited(requests, wait);
    Ok(void_outcome())
}

/// The wait and the landing (Q474), the two steps both bodies share: bound the
/// posted handlers where the pin bounds them, then ask the frame to land the
/// batch the handlers adjusted.
///
/// The bound is this worker's and not the frame's, and that is the whole of the
/// split. `PhloxEngine.cs` 1888 blocks the thread that raised the damage, and
/// for the pin's two deferred calls that thread is the scheduler's pool worker
/// under `Task.Run(DrainAsyncQueue)` (`PhloxExecutionScheduler.cs` 3480–3497)
/// and not the script thread 1877 skips the wait for; the async lane's drain
/// worker is Ferroan's counterpart. With the bound on the frame instead, a worn
/// handler's own scene call — which only the loop the frame is inside can
/// answer — could not be answered until the bound expired, and the handler's
/// `llAdjustDamage` would land after the batch it was meant to rewrite.
///
/// A frame that has stopped after the raise lands nothing here, and the pin's
/// `CompleteSyscall` in the delegate's `finally` answers the script either way.
fn damage_waited(requests: &Sender<Request>, wait: DamageWait) {
    wait.wait_for_handlers();
    let (reply, landed) = std::sync::mpsc::channel();
    if requests
        .send(Request::LlDamageLanded { wait, reply })
        .is_err()
    {
        return;
    }
    let _ = landed.recv();
}

/// The key argument at `index`, or `None` for a text the pin's parser refuses —
/// which the body answers with nothing, as the pin's `return` does. A missing
/// or wrongly typed argument is the wiring's bug and faults the session with
/// the call's name, the shape [`crate::simulator_data`]'s body takes.
fn key_arg(args: &[LaneArg], name: &str, index: usize) -> Result<Option<Uuid>, LaneFault> {
    match args.get(index) {
        Some(LaneArg::Key(text)) => Ok(std::str::from_utf8(text).ok().and_then(try_parse_uuid)),
        _ => Err(LaneFault {
            message: format!("{name} arrived without its key"),
        }),
    }
}

/// The float argument at `index`, the f32 the engine's own reader narrows to. A
/// missing or wrongly typed argument faults the session: the declared signature
/// fixes it, so one that is not there is the wiring's bug and not the script's.
fn float_arg(args: &[LaneArg], name: &str, index: usize) -> Result<f32, LaneFault> {
    match args.get(index) {
        Some(LaneArg::Float(value)) => Ok(*value),
        _ => Err(LaneFault {
            message: format!("{name} arrived without its float"),
        }),
    }
}

/// The integer argument at `index`. The pin's `ConvToInt` (`SyscallShim.cs`
/// 59-65) answers an `int` for an LSL integer and the engine boxes one as 32
/// bits, while the wire carries the VM's 64-bit reading, so the narrowing is
/// the one a C# `(int)` cast takes — the low 32 bits, wrapping — and the two
/// agree on every value the pin's own box can hold. A missing or wrongly typed
/// argument faults the session.
fn int_arg(args: &[LaneArg], name: &str, index: usize) -> Result<i32, LaneFault> {
    match args.get(index) {
        Some(LaneArg::Int(value)) => Ok(*value as i32),
        _ => Err(LaneFault {
            message: format!("{name} arrived without its integer"),
        }),
    }
}
