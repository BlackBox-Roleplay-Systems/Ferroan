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
// Cite PhloxExecutionScheduler.cs 1-2 and 4-28. The full Halcyon terms are
// also in licenses/Halcyon.txt.
//
// The one passage of C# this file reproduces is that source's own
// `m_PendingEnable` comment at PhloxExecutionScheduler.cs 135-137, quoted in
// the module document below; `LSLSystemAPI.cs` and `PhloxEngine.cs` are named
// for the behaviour each body follows and none of their text is copied, which
// is why no OpenSimulator notice rides here beside the Halcyon one.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs 2837-2853, 2863-2887,
//     2922-2939, 2941-2960, 19519-19527, 258-261, 269-273 and 658-663
//   Source/Phlox.ScriptEngine/PhloxEngine.cs 999-1008, 2185-2192,
//     2383-2393 and 2401-2405
//   Source/Phlox.ScriptEngine/PhloxExecutionScheduler.cs 134-138, 774-783,
//     841-903, 924-960 and 2010-2075
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q509a's three name-taking script calls (P4.G12.12b, `TASKS.md` 739): the
//! three that name a script in the calling script's own prim instead of taking
//! the engine's item id, which is how a script stops, starts and restarts
//! another one. Every body here is `Source/Phlox.ScriptEngine/LSLSystemAPI.cs`
//! at Pin10 `7dbaf74dd6` — `llResetOtherScript` 2837-2853,
//! `ResetScriptOfAnyEngine` 2863-2887, `llGetScriptState` 2922-2939 and
//! `llSetScriptState` 2941-2960 — over `FindInventoryItem` 19519-19527, the
//! shout pair `ScriptShoutError` 269-273 and `ShoutError` 658-663 with its
//! `ChatSleep` 258-261, and the engine's own `PhloxEngine.cs` 999-1008
//! (`SetItemRunningFlag`), 2185-2192 (`HasScript`), 2383-2393 (the other
//! engine's `SetScriptState`) and 2401-2405 (`ApiResetScript`). The three
//! signatures are the pinned engine's own `builtins.txt` at secondlife/slua
//! `a02d459aa0cb64a4c2b3dd4d841e67ba4a01d9b1` — 375 `void
//! llResetOtherScript( string script )`, 207 `integer llGetScriptState( string
//! script )`, 457 `void llSetScriptState( string script, integer running )` —
//! and the grammar carries the same (`funcs.txt` 250, 251 and 149,
//! `Defaults.cs` 1763-1769, 1770-1776 and 1063-1069).
//!
//! The frame thread answers all three (D39), and two of them need a figure the
//! script thread holds. `llGetScriptState` answers what the engine's scheduler
//! says about the item — `GetScriptRunning`
//! (`PhloxExecutionScheduler.cs` 924-939), a pending start or stop answering
//! ahead of the owner's flag — and `llResetOtherScript` gates on that same
//! answer, because the SL wiki's caveat "If the script is not running, this
//! call has no effect, even after the script is set running again" is a gate on
//! `llGetScriptState` and not on anything else (`LSLSystemAPI.cs` 2846-2851,
//! held by `StoppedScriptResetTests.cs` 181-206). The thread is blocked inside
//! the call and cannot be asked, so the thread publishes the four figures into
//! `SharedRuntime` (D181, the route Q510's run-time marks and Q494's detect
//! arrays take) and this module reads them; where it publishes none, the
//! pin's own no-engine arm answers the item's stored `ScriptRunning`
//! (`LSLSystemAPI.cs` 2936-2938).
//!
//! Two of the pin's three calls are synchronous where Ferroan's doors are
//! queued, and each gap is closed by the frame writing the figure the call
//! leaves rather than by the frame waiting. `llSetScriptState`'s is the
//! `m_PendingEnable` window below. `llResetOtherScript`'s is the reset itself:
//! the pin runs `ResetNow` inside the call, so a crash monitor that reads a
//! script, resets it and reads again in the same handler sees `0/1` and not
//! `0/0` (`PhloxExecutionScheduler.cs` 841-903 over `PhloxEngine.cs`
//! 2401-2405), and [`SharedRuntime::publish_reset`] is the frame's half of
//! that. Neither waits: a reset runs the engine's listen release and
//! permission end back through this same bridge, so a frame that blocked would
//! wait behind its own answer.
//!
//! The immediacy is the pin's `m_PendingEnable`
//! (`PhloxExecutionScheduler.cs` 134-138), whose comment states the window:
//! "Once llSetScriptState returns, the script is in the state it set
//! (llGetScriptState answers it, and llResetOtherScript ignores a script it
//! just stopped), though this thread applies the request later." Ferroan's
//! queued door cannot open that window on the thread's side, so
//! [`Scene::script_enabled`] publishes the requested figure when the queue
//! takes the request and the thread's apply republishes the applied one, which
//! is the pin's `finally` retiring the entry on its own `Seq` (2030-2034).
//! `StoppedScriptResetTests.cs` 291-318, 325-343 and 347-368 are the three
//! tests that window carries at the pin, and the oracle's recording of this row
//! is its deterministic witness here: `tests/script_state_replay.rs` fails
//! `ss_pending_stop` in five runs of five with the publication cut, because one
//! drive on a frozen clock leaves no gap for the thread to apply the request in,
//! where the hand-built case in `tests/script_state.rs` settles between the two
//! calls and was caught in one run of five.
//!
//! The name scan is the pin's own and already ported:
//! [`crate::remote_load::src_script_item`] is the `FindInventoryItem` walk over
//! the task inventory, matching the name and `AssetType.LSLText` (10), and
//! Q452's `llRemoteLoadScriptPin` already reaches it from a scene handler. It
//! now runs inside [`StoredScene::script_state_row`], which resolves the part
//! and scans it under one read and answers [`ScriptNameScan`]'s three shapes —
//! the null host, the null item, and the row's two figures — so no body here
//! holds a part to scan one row of it (the review's NIT: `llGetScriptState` is
//! what a crash monitor polls, and the part it used to clone is the whole
//! stored part with every inventory row of it).
//! Ferroan runs one engine, so `ResetScriptOfAnyEngine`'s three arms collapse
//! to the first: [`ScriptThread::queue_region_reset`] is
//! `ApiResetScript` → `ResetNow` (`PhloxEngine.cs` 2401-2405,
//! `PhloxExecutionScheduler.cs` 841-903), and an item the thread holds no
//! session for is the pin's "an engine ignores an item it does not know".
//!
//! None of the three carries a gate, a permission test or a throttle at the
//! pin — each body opens with the null-host test and nothing else — so no arm
//! here runs `scene_gate` and every marker carries no `gate` key. The `ll`
//! table carries no master-switch test either, so the generated arms run none.
//!
//! That null-host test is the pin's first line and it is ported as an answer
//! and not as a refusal: `return;` from both void bodies and `return 0;` from
//! the getter (`LSLSystemAPI.cs` 2839, 2924 and 2943), with no shout, because
//! it sits ahead of `FindInventoryItem`. Ferroan reaches it twice in each
//! body — an owner the stored map does not name, and a local id
//! [`StoredScene::script_state_row`] answers [`ScriptNameScan::NoHost`] for —
//! and both exits answer the call's own value. A refusal
//! would not be a smaller difference: [`SceneAnswer::Failed`] is a script
//! exception, and `executor.rs` 8725 turns it into `SCENE_THROW`, so a caller
//! whose part the region had let go would die on the first of the three calls
//! where the pin's caller answers zero and carries on.
//!
//! `frame.rs` holds the declaration, the three dispatch arms in name order and
//! no body: the row's scene methods live here and nowhere else. The stored
//! flag's writer is `StoredScene::set_item_running`
//! (`crates/ferroan-scene/src/stored_scene.rs`), the door
//! `crates/ferroan-scene/src/objects.rs` 362-390 records as the pin's own
//! "used ONLY during copy" bool that no store keeps; the pin's other three
//! writers of it — the reset reviving a crash (866), `TerminateWithError` (3463)
//! and the restore's push-off (483-489) — all run on the script thread, and
//! Q878 (P4.G12.12a1) gave that thread a door of its own,
//! `SceneBridge::set_item_running`, which waits on the frame's reply, so all
//! four write through `StoredScene::set_item_running` and none is left
//! standing; `docs/found/Q509a.md` records the three and the door.

use super::*;
use crate::stored_scene::ScriptNameScan;

/// The shout's text for a name the scan missed: the pin's
/// `"<call>: script '<name>' not found"` at 2845, 2931 and 2949, cut and
/// prefixed by [`script_error_shout`] the way `ShoutError` (658-663) cuts it.
fn script_not_found_body(call: &str, name: &[u8]) -> String {
    format!(
        "{call}: script '{}' not found",
        String::from_utf8_lossy(name)
    )
}

/// The pause the shout rides: the pin's `ChatSleep` (258-261),
/// `if (m_ScriptEngine != null && m_ScriptEngine.ChatThrottle) ScriptSleep(15)`,
/// which is `Scene::chat_throttle` — the same key the notecard misses take,
/// reached through the same [`script_error_shout`] family.
fn script_state_miss_sleep(chat_throttle: bool) -> u32 {
    if chat_throttle { 15 } else { 0 }
}

impl Scene {
    /// The miss all three bodies raise for a name the scan did not answer
    /// (Q509a): the pin's `ScriptShoutError("<call>: script '<name>' not
    /// found")` at 2845, 2931 and 2949, cut by `ShoutError` (658-663) and
    /// spoken on DEBUG_CHANNEL inside the call, behind the 15 ms `ChatSleep`
    /// (258-261) that [`script_state_miss_sleep`] carries. `value` is what the
    /// call answers beside it — void from both setters and zero from the
    /// getter, which is the pin's own figure at each of the three sites.
    ///
    /// The shout stands where the call that raised it stood, which is why the
    /// generated shim speaks it before it pushes the value: the recording
    /// carries the three misses in the order the script raises them.
    fn script_state_miss(&self, call: &str, name: &[u8], value: SceneValue) -> SceneAnswer {
        SceneAnswer::ValueDelayed {
            value,
            sleep_ms: script_state_miss_sleep(self.chat_throttle),
            shout: Some(script_error_shout(&script_not_found_body(call, name))),
        }
    }
    /// `llResetOtherScript` (`LSLSystemAPI.cs` 2837-2853 at Pin10), the row's
    /// reset: name a script in the caller's own prim and restart it, whatever
    /// state it is in — with one exception the SL wiki's caveat draws and the
    /// pin's body carries at 2851.
    ///
    /// The gate is `llGetScriptState(name) == 0 && !IsScriptTerminated(item)`:
    /// a script its owner stopped is left alone, and a script the engine ended
    /// with an error is restarted, because `llResetOtherScript` is how the SL
    /// wiki's crash monitor restarts one while `llSetScriptState` "Cannot be
    /// used to restart a script that has encountered a run-time error"
    /// (2951-2953). Ferroan reads the same two figures from the published
    /// lifecycle, and falls back to the stored flag for an item the thread
    /// holds no session for, which answers `IsScriptTerminated` false
    /// (`PhloxExecutionScheduler.cs` 942-946, the scheduler's own no-entry
    /// arm) and leaves the gate on the flag alone.
    ///
    /// This gate is the pin's first line and `ResetNow`'s own `wasStopped` arm
    /// (`PhloxExecutionScheduler.cs` 860, 884 and 890, ported at `reset_held`'s
    /// `was_stopped` and the `general_enable` write beside it) is its second,
    /// and in Ferroan the two decline for different reasons that turn on whether
    /// the drive settles between the calls. A stop and any reset that follows
    /// ride one FIFO command channel (`ScriptThread::submit`), and while a batch
    /// of start and stop requests stands the loop takes the channel's own
    /// commands and skips the drive that would apply the batch. A settling drive
    /// has the thread apply the stop first, so `wasStopped` is true, the arm
    /// keeps the flag off and `apply_reset`'s `joined` is false: the fresh
    /// `state_entry` stays queued and the session off the lists. That is the
    /// rig's shape and its cases pass with the gate cut. One drive with no gap
    /// is the recording's shape, and there the reset reaches the thread behind a
    /// standing stop request with the owner's flag still on, so neither arm runs,
    /// `joined` is true and the entry is re-queued; the stop is applied next and
    /// takes the session off the lists with that entry queued, and the start the
    /// caller makes then puts it back and runs it. Cutting the gate says sixteen
    /// lines where the pin says fifteen, the extra a third `up 1` between
    /// `ss_pending_start 1` and `ss_applied_start 1`, so the gate is installed on
    /// the recording's witness and not on the C# alone.
    ///
    /// The reset itself rides [`ScriptThread::queue_region_reset`], the queued
    /// door Q846's reset packet rides, and not the answering
    /// [`ScriptThread::region_reset`]: a reset runs the engine's listen release
    /// and permission end back through this same bridge (`LSLSystemAPI.cs`
    /// 691-697), and a frame that waited for it would wait behind its own
    /// answer. A refusal is a warning and nothing else, as Q846's is and as the
    /// pin's enqueue-then-wake is.
    pub(super) fn scene_reset_other_script(&self, call: &SceneCall) -> SceneAnswer {
        // The pin's first line, `if (m_host == null) return;` (2839). Both
        // exits that reach it answer the call's own void and not a refusal:
        // `Failed` is a script exception (`executor.rs` 8725), and the pin's
        // caller carries on with none.
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return SceneAnswer::Value(SceneValue::Void);
        };
        // The generated arm admitted the block's counts against the marker's
        // `s`, so a missing slot is the internal mismatch the tests hold out and
        // not a state the region can reach. It stays a refusal for that reason.
        let Some(name) = call.args.texts.first() else {
            return SceneAnswer::Failed(
                "llResetOtherScript arrived without its script name".into(),
            );
        };
        // The pin's two lookups in its own order: the null host at 2839, ahead
        // of the name scan, and the null item at 2845. One read answers both
        // and copies neither the part nor its rows, so this body holds the two
        // figures it needs and nothing else (the review's NIT).
        let (item_id, stored_running) = match self.objects.script_state_row(local_id, name) {
            ScriptNameScan::NoHost => return SceneAnswer::Value(SceneValue::Void),
            ScriptNameScan::NoItem => {
                return self.script_state_miss("llResetOtherScript", name, SceneValue::Void);
            }
            ScriptNameScan::Row(item_id, stored_running) => (item_id, stored_running),
        };
        let published = self
            .script_runtime
            .as_ref()
            .and_then(|runtime| runtime.lifecycle(SessionId::Item(item_id)));
        // The gate (2851): a stopped script is not restarted, and a crashed one
        // is. A script running needs neither figure.
        let running = published
            .as_ref()
            .map_or(stored_running, |lifecycle| lifecycle.running);
        if !running && !published.is_some_and(|lifecycle| lifecycle.terminated) {
            return SceneAnswer::Value(SceneValue::Void);
        }
        let Some(thread) = self.script_thread() else {
            return SceneAnswer::Value(SceneValue::Void);
        };
        match thread.queue_region_reset(item_id) {
            Ok(()) => {
                // Q509a's review FIX 2: the pin runs `ResetNow` inside the call
                // and clears the termination before returning
                // (`LSLSystemAPI.cs` 2852 → `PhloxEngine.cs` 2401-2405 →
                // `PhloxExecutionScheduler.cs` 861-867), so a crash monitor that
                // reads a script, resets it and reads again in the same handler
                // sees `0/1`. This door is queued and the frame cannot wait for
                // the apply, so the figures the reset leaves are published here
                // and the thread's own apply republishes them. A refusal writes
                // nothing, as `publish_pending_running`'s does.
                if let Some(runtime) = &self.script_runtime {
                    runtime.publish_reset(SessionId::Item(item_id));
                }
            }
            Err(error) => {
                tracing::warn!("[PHLOX ENGINE]: ResetScript({item_id}) refused: {error:?}");
            }
        }
        SceneAnswer::Value(SceneValue::Void)
    }

    /// `llGetScriptState` (`LSLSystemAPI.cs` 2922-2939 at Pin10), the row's
    /// read: name a script in the caller's own prim and answer whether it is
    /// running, the figure the SL wiki's crash monitor polls.
    ///
    /// The pin's three arms are the engine's reading of the item
    /// (`HasScript` → `GetScriptRunning`, `PhloxEngine.cs` 2185-2192 over
    /// `PhloxExecutionScheduler.cs` 924-939), another engine's reading of it,
    /// and the stored `ScriptRunning` where no engine holds it. Ferroan runs one
    /// engine, so the second arm has no counterpart and the third is the
    /// fallback for an item the script thread publishes no lifecycle for.
    ///
    /// A miss is the pin's: `0` with `llGetScriptState: script '<name>' not
    /// found` spoken on DEBUG_CHANNEL inside the call and the 15 ms chat
    /// throttle behind it, which [`SceneAnswer::ValueDelayed`] carries and the
    /// generated shim speaks before it pushes the value.
    pub(super) fn scene_get_script_state(&self, call: &SceneCall) -> SceneAnswer {
        // The pin's first line, `if (m_host == null) return 0;` (2924), at both
        // exits that reach it. A crash monitor polls this call, and `Failed`
        // would end it where the pin's caller answers zero and carries on.
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return SceneAnswer::Value(SceneValue::Int(0));
        };
        // The generated arm admitted the block's counts against the marker's
        // `s`, so a missing slot is the internal mismatch the tests hold out and
        // not a state the region can reach. It stays a refusal for that reason.
        let Some(name) = call.args.texts.first() else {
            return SceneAnswer::Failed("llGetScriptState arrived without its script name".into());
        };
        // The null host at 2924 and the null item at 2931, one read and no
        // clone (the review's NIT: this is the call a crash monitor polls).
        let (item_id, stored_running) = match self.objects.script_state_row(local_id, name) {
            ScriptNameScan::NoHost => return SceneAnswer::Value(SceneValue::Int(0)),
            ScriptNameScan::NoItem => {
                return self.script_state_miss("llGetScriptState", name, SceneValue::Int(0));
            }
            ScriptNameScan::Row(item_id, stored_running) => (item_id, stored_running),
        };
        // The engine's own reading (2934-2935), or the stored flag where the
        // thread holds no session for the item (2938).
        let running = self
            .script_runtime
            .as_ref()
            .and_then(|runtime| runtime.lifecycle(SessionId::Item(item_id)))
            .map_or(stored_running, |lifecycle| lifecycle.running);
        SceneAnswer::Value(SceneValue::Int(i32::from(running)))
    }

    /// `llSetScriptState` (`LSLSystemAPI.cs` 2941-2960 at Pin10), the row's
    /// write: name a script in the caller's own prim and start or stop it.
    ///
    /// A hit takes the two routes the pin takes in the pin's order. The trigger
    /// is `World.EventManager.TriggerStartScript` or `TriggerStopScript`
    /// (2954-2957), which is [`Scene::script_started`] and
    /// [`Scene::script_stopped`] — the same two Q846's viewer packet raises,
    /// and the doc on [`Scene::script_started`] already names this call as the
    /// region's own route to them. The stored flag is
    /// `SetItemRunningFlag` (2959, `PhloxEngine.cs` 999-1008), which the pin's
    /// other-engine route reaches beside its `ChangeEnabledStatus`
    /// (`PhloxEngine.cs` 2391-2392) and which the viewer's checkbox does not
    /// write; `StoredScene::set_item_running` is its port, short-circuit
    /// included.
    ///
    /// The start of a script the engine ended does nothing at all — no trigger
    /// and no flag — which is the SL wiki's caveat the pin carries at 2951-2953
    /// and `StoppedScriptResetTests.cs` 261-283 holds, asserting the script says
    /// `"start sent 0"` and stays killed. A stop of a crashed script is not
    /// gated either, and the gate's own text is what says so: 2952 asks
    /// `IsScriptTerminated` only behind `run != 0`, so the refusal is the
    /// start's and the stop rides through. No pin test covers that stop —
    /// 291-318 stops `Target` (35-40), a script that is running and has said
    /// `up 1`, and asserts the reset that follows it has no effect, which is
    /// the gate at 2851 declining it and not this body; the crash the file
    /// carries is 234-253's, and its start is refused at 261-283.
    pub(super) fn scene_set_script_state(&self, call: &SceneCall) -> SceneAnswer {
        // The pin's first line, `if (m_host == null) return;` (2943), at both
        // exits that reach it. The two argument exits below stay refusals: the
        // generated arm admitted the block's counts against the marker's `s` and
        // `i`, so a missing slot is the internal mismatch the tests hold out and
        // not a state the region can reach.
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return SceneAnswer::Value(SceneValue::Void);
        };
        let Some(name) = call.args.texts.first() else {
            return SceneAnswer::Failed("llSetScriptState arrived without its script name".into());
        };
        let Some(&run) = call.args.ints.first() else {
            return SceneAnswer::Failed("llSetScriptState arrived without its running flag".into());
        };
        // The null host at 2943 and the null item at 2949. This body reads the
        // row's id and nothing else: the flag it writes is the call's own
        // `run`, not the row's (2959).
        let item_id = match self.objects.script_state_row(local_id, name) {
            ScriptNameScan::NoHost => return SceneAnswer::Value(SceneValue::Void),
            ScriptNameScan::NoItem => {
                return self.script_state_miss("llSetScriptState", name, SceneValue::Void);
            }
            ScriptNameScan::Row(item_id, _) => item_id,
        };
        let running = run != 0;
        if running
            && self
                .script_runtime
                .as_ref()
                .and_then(|runtime| runtime.lifecycle(SessionId::Item(item_id)))
                .is_some_and(|lifecycle| lifecycle.terminated)
        {
            return SceneAnswer::Value(SceneValue::Void);
        }
        if running {
            self.script_started(local_id, item_id);
        } else {
            self.script_stopped(local_id, item_id);
        }
        self.objects.set_item_running(local_id, item_id, running);
        SceneAnswer::Value(SceneValue::Void)
    }
}
