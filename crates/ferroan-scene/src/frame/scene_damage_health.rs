// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q474 (P4.G8.11), the damage and health row: the two scene calls
//! `llSetDamage` and `llGetHealth`, the two lane calls `llDamage` and
//! `llSetHealth`, and the per-call delivery that posts `on_damage` and
//! `final_damage` to every script on every worn attachment.
//!
//! The row lands here and not in `frame.rs` because that file is busy: this
//! module is one `impl Scene` block beside the others Q795c split out, and
//! `frame.rs` carries only the one `mod` line, the two `SCENE_*` import names,
//! the three `Request` variants and the dispatch arms that reach it.
//!
//! The pin's bodies are `LSLSystemAPI.cs` 6696-6714 (`llSetDamage` and
//! `PrimSetDamage`), 20124-20132 (`llGetHealth`), 20157-20171 (`llSetHealth`)
//! and 21735-21750 (`llDamage`) at Pin10 `7dbaf74dd6`; the delivery is
//! `PhloxEngine.cs` 1871-1956 (`OnAvatarDamage`, `OnAvatarDamageApplied`,
//! `DamageDetectParams` and `AttachmentScripts`); and the door the last two
//! reach is `ScenePresence.ApplyDamage` (`ScenePresence.cs` 5813-5855), which
//! [`crate::health::apply_damage`] already ports.
//!
//! `llAdjustDamage` is not here: it is script-local, because the frame thread
//! is the one blocked in the door's `on_damage` wait exactly when a legitimate
//! adjust runs. Its half of the row is the adjust hook [`BatchHook`] carries
//! into the post and the C entry in `ferroan-scripting`'s executor, which reads
//! the handoff the drive published for the session running it.

use super::*;

use crate::health::{DamageDone, DamageEntry, DamagePosted, HEALTH_DEFAULT, TYPE_GENERIC};
use ferroan_scripting::{
    DamageAdjust, DamageEventKind, DamageLaneFactory, DamagePost, LaneAnswer, LaneArg, LaneFault,
    LaneKind, LaneOutcome, LaneRegistration, ServiceHost,
};

/// The value the pin's `llGetHealth` answers for a key it cannot parse, a
/// presence that is not there and a child agent (`LSLSystemAPI.cs` 20125,
/// 20127-20128): `-1f`, the one value no health can hold, so a script can tell
/// the three apart from a presence it read.
const HEALTH_UNRESOLVED: f32 = -1.0;

/// The clamp `llSetDamage` and `llSetHealth` both run: `Math.Clamp(value, 0f,
/// 100f)` — `LSLSystemAPI.cs` 6712 writing `SceneObjectGroup.Damage`, and
/// 20168 clamping the health before it takes the difference. This is .NET's
/// float overload, which compares with the operators and so keeps a signed
/// zero (`-0.0` is neither below `0.0` nor above it and survives) and lets a
/// NaN through both tests, because NaN compares false against everything.
fn math_clamp(value: f32, min: f32, max: f32) -> f32 {
    if value < min {
        min
    } else if value > max {
        max
    } else {
        value
    }
}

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
/// it calls in — the pin's `number >= vars.Length` test (20149) — because the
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

/// One damage delivery, built per call and swapped into [`Scene`]'s
/// `damage_listener` for the length of it.
///
/// The pin's delivery is the engine's own subscriber
/// (`PhloxEngine.cs` 456-457 subscribes all three triggers), which resolves the
/// worn scripts off the `ScenePresence` it is handed. Ferroan's scene state
/// lives behind the frame thread's `&mut Scene`, which a long-lived listener
/// cannot hold, so the delivery carries what the walk resolved *before* the
/// door ran: the script thread and the worn LSL item ids, in the pin's order.
/// [`Scene::apply_damage_worn`] installs one for the call and restores whatever
/// was there, so a delivery the region installed through
/// [`TerrainFrame::set_damage_listener`] survives the swap
/// ([docs/found/Q474.md](../../../../docs/found/Q474.md) records the deviation
/// from Q572's "installs one" wording).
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
            .set_part_damage(local_id, math_clamp(damage, 0.0, HEALTH_DEFAULT));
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

    /// [`Scene::apply_damage`] with this row's delivery installed for the call
    /// (Q474): a [`ScriptDelivery`] over the script thread and the scripts worn
    /// on `agent`, swapped into `damage_listener`, the door run, and the
    /// previous listener put back.
    ///
    /// A thread the region never started posts nothing and runs the door with
    /// the pin's null-handler case — `PhloxEngine.OnAvatarDamage`'s
    /// `m_ExeScheduler == null` return (1872) leaves `posted` at zero and the
    /// damage landing as it stands — which is what no installed listener
    /// answers, so the call is the plain one.
    fn apply_damage_worn(
        &mut self,
        agent: Uuid,
        batch: DamageBatch,
        announce: bool,
        caller: ThreadId,
    ) -> Option<DamageOutcome> {
        let Some(thread) = self.script_clock.thread.clone() else {
            return self.apply_damage(agent, batch, announce, caller);
        };
        let delivery = ScriptDelivery {
            thread,
            items: self.worn_script_items(agent),
        };
        let installed = self
            .damage_listener
            .replace(Arc::new(delivery) as Arc<dyn DamageListener>);
        let outcome = self.apply_damage(agent, batch, announce, caller);
        self.damage_listener = installed;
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
    pub(super) fn ll_damage(
        &mut self,
        host: (Uuid, Uuid),
        target: Uuid,
        amount: f32,
        damage_type: i32,
        caller: ThreadId,
    ) {
        let Some(local_id) = self.objects.local_id_of_uuid(host.0) else {
            return;
        };
        let child = self
            .presences
            .get(&target)
            .map(|avatar| avatar.body.child_agent());
        let Some(child) = child else {
            return;
        };
        if child {
            return;
        }
        if !self.allow_damage {
            return;
        }
        let batch = DamageBatch::new(vec![DamageEntry::new(
            host.0,
            host.1,
            local_id,
            amount,
            damage_type,
        )]);
        let _ = self.apply_damage_worn(target, batch, true, caller);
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
    /// as [`Self::ll_damage`] records.
    pub(super) fn ll_set_health(
        &mut self,
        host: (Uuid, Uuid),
        target: Uuid,
        health: f32,
        caller: ThreadId,
    ) {
        let presence = self
            .presences
            .get(&target)
            .map(|avatar| (avatar.body.child_agent(), avatar.health.health()));
        let Some((child, current)) = presence else {
            return;
        };
        if child {
            return;
        }
        if !self.allow_damage {
            return;
        }
        let Some(local_id) = self.objects.local_id_of_uuid(host.0) else {
            return;
        };
        let wanted = math_clamp(health, 0.0, HEALTH_DEFAULT);
        let batch = DamageBatch::new(vec![DamageEntry::new(
            host.0,
            host.1,
            local_id,
            current - wanted,
            TYPE_GENERIC,
        )]);
        let _ = self.apply_damage_worn(target, batch, true, caller);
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
/// The frame answers once the door has run, so the script resumes after the
/// damage landed — the pin's `CompleteSyscall` follows `ApplyDamage` inside the
/// deferred delegate (7173-7174) — and the `canWait` test the door's wait makes
/// (`PhloxEngine.cs` 1877) reads true here, because the caller is a lane worker
/// and not the script thread the request was raised on.
///
/// A frame that has stopped answers at once with no damage, the pin's
/// `World == null` return (21736): the send fails, or the frame drops the reply
/// without answering, and both read as the guard.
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
    let _ = answered.recv();
    Ok(void_outcome())
}

/// `llSetHealth(key id, float health)`'s body (Q474): the pin's `UUID.TryParse`
/// refusal (20159-20160) and the two arguments the declaration carries
/// (`slua-patch/ll-builtins.txt`, the engine's own key form for the family —
/// `llGetHealth key id` at `builtins.txt` 129).
///
/// The frame answers once the door has run, for the reason [`ll_damage_body`]
/// states, and a frame that has stopped answers at once.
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
    let _ = answered.recv();
    Ok(void_outcome())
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
