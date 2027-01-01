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
//   Source/Phlox.ScriptEngine/PhloxExecutionScheduler.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPartInventory.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs
//   Source/Phlox.ScriptEngine/PhloxExecutionScheduler.cs
//   Source/OpenSim.Region.ScriptEngine.YEngine/XMREngine.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q452's remote-script-load bindings: the access pin, the load
//! it pins, and the deprecated call that reaches no host.
//!
//! Q795c moved this group out of `crate::frame`'s `impl Scene` and edited no
//! body, so a feature that edits one of these methods lands here and not in
//! `frame.rs`, and a merge that changes one lands here too. The banner and the
//! comment under it came with the group. The split command runs only against
//! an unsplit `frame.rs`: once the move has landed, main's `frame.rs` declares
//! this module and the command refuses it, so a later round resolves in the
//! child modules, or restores the `frame.rs` from before the declarations
//! landed and re-runs `banners all`. A method the move took out is
//! `pub(super)`, which is the visibility a private method of `crate::frame`
//! had before the move: the frame module and its descendants, and no one else.
//! The measurement behind the split and the rest of the map are in
//! [docs/found/Q795.md](../../../../docs/found/Q795.md).

use super::*;

impl Scene {
    // ── The Q452 remote-script-load bindings ──────────────────────────────
    //
    // The pin's bodies are `LSLSystemAPI.cs` 2961-2964 (the pin write),
    // 2965-2968 and 2979-3074 (`llRemoteLoadScriptPin` and its shared
    // implementation) and 10520-10524 (the deprecated call) at Pin10
    // 7dbaf74dd6, with the copy and the rez in `Scene.Inventory.cs`
    // 2753-2856 (`RezScriptFromPrim`), the item writes in
    // `SceneObjectPartInventory.cs` 1011-1108 and 1472-1500, and the start
    // in `CreateScriptInstance` 454-564. The load handler runs the pin's
    // refusal chain in the pin's order and answers the code the trampoline
    // turns into the pin's own chat — the texts are the pin's, spoken there,
    // and the sleep is the trampoline's three seconds on every path (3073
    // and the early refusals' own). The passing path writes the copied item
    // here and posts the start to the region's remote-load worker, the frame
    // doing no I/O (D39).

    /// `llSetRemoteScriptAccessPin` (Q452): `LSLSystemAPI.cs` 2961-2964 —
    /// the pin's whole body is `m_host.ScriptAccessPin = pin`, the plain
    /// property the part holds (`SceneObjectPart.cs` 813-816), and the body
    /// has no null-host check of its own (a null `m_host` there is the
    /// exception its caller catches). The write is
    /// [`StoredScene::set_script_access_pin`]'s, on the part the call names —
    /// the calling script's own part, `m_host` — and a gone part answers the
    /// no-write the other scene writes answer: nothing is spoken and nothing
    /// is offered, as the pin's setter schedules nothing.
    pub(super) fn scene_set_remote_script_access_pin(&self, call: &SceneCall) -> SceneAnswer {
        let nothing = SceneAnswer::Value(SceneValue::Void);
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return nothing;
        };
        let Some(&pin) = call.args.ints.first() else {
            return SceneAnswer::Failed(
                "llSetRemoteScriptAccessPin arrived without its pin".into(),
            );
        };
        self.objects.set_script_access_pin(local_id, pin);
        SceneAnswer::Value(SceneValue::Void)
    }

    /// `llRemoteLoadScriptPin` (Q452): `LSLSystemAPI.cs` 2965-2968 hands the
    /// five arguments to the shared `RemoteLoadScriptPin` (2979-3074), whose
    /// refusals this handler runs against the stored scene in the pin's
    /// order, answering the code the trampoline speaks as the pin's own
    /// chat:
    ///
    /// 1. the zero pin (2981-2986), before the parse;
    /// 2. the unparseable target (2988-2993), `UUID.TryParse` as
    ///    [`crate::omv_uuid_parsed`] mirrors it — split from its nil
    ///    collapse so an explicit zero target, which parses, reaches the
    ///    lookup below as the part no scene holds (code 3) rather than the
    ///    parse's refusal;
    /// 3. the target the scene does not resolve (2996-3002), `GetScene-
    ///    ObjectPart` resolving any part by UUID, a child in its own right;
    /// 4. the target owned by someone else (3003-3008), the strict owner
    ///    equality the LSL layer runs — the group-and-transfer branch
    ///    `RezScriptFromPrim` carries (2780-2793) is unreachable from
    ///    `llRemoteLoadScriptPin`, the owners already matching here;
    /// 5. the script's own part (3009-3014), the pin's UUID comparison;
    /// 6. the name the source's task inventory does not hold (3017-3037),
    ///    the first item whose name matches and whose asset type is the
    ///    script's 10 ([`crate::remote_load::src_script_item`]);
    /// 7. the destination without Modify (3044-3048), the owner mask;
    /// 8. the destination with no pin set (3049-3053), the pin's `-2`;
    /// 9. the destination whose pin differs (3054-3058), the pin's `-1`.
    ///
    /// The passing path (3059-3064) copies the source item into the
    /// destination's task inventory (`RezScriptFromPrim`,
    /// `Scene.Inventory.cs` 2753-2856, through
    /// [`StoredScene::add_task_item`]) and, when the running flag is on,
    /// posts the start to the region's remote-load worker — the asset fetch
    /// and the rez ride the worker, the frame doing no I/O (D39), and the
    /// start parameter the pin's `CreateScriptInstance` hands the engine
    /// (`PhloxExecutionScheduler.cs` 368) rides the job. Codes 10 and 11
    /// are Ferroan's own — the start queue full and the part's task
    /// inventory at its cap — the exceptions the pin's `catch` (3065-3070)
    /// cannot reach synchronously, each reported on its limit id and
    /// recorded in docs/found/Q452.md, with the pin's success answer for the
    /// silent no-add the pin's own `AddInventoryItem` answers (the item
    /// never lands, the start finds no item to rez, `SceneObjectPart-
    /// Inventory.cs` 504). The running-off path copies the item with
    /// `ScriptRunning` false; the pin rez's it loaded-held
    /// (`PhloxExecutionScheduler.cs` 395-405) and Ferroan posts no start
    /// here, so no session is held — the divergence docs/found/Q452.md
    /// records, and the one Q878 left when it gave the frame's own
    /// region-start path the pin's hold.
    pub(super) fn scene_remote_load_script_pin(&mut self, call: &SceneCall) -> SceneAnswer {
        // The generated arm admitted the block's counts against the marker's
        // `ksiii`, so a missing slot is the internal mismatch the tests hold
        // out — the shape the Q443 handlers answer for their missing item.
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return SceneAnswer::Failed(
                "llRemoteLoadScriptPin arrived without its source part".into(),
            );
        };
        let Some(&pin) = call.args.ints.first() else {
            return SceneAnswer::Failed("llRemoteLoadScriptPin arrived without its pin".into());
        };
        let Some(&running) = call.args.ints.get(1) else {
            return SceneAnswer::Failed(
                "llRemoteLoadScriptPin arrived without its running flag".into(),
            );
        };
        let Some(&start_param) = call.args.ints.get(2) else {
            return SceneAnswer::Failed(
                "llRemoteLoadScriptPin arrived without its start parameter".into(),
            );
        };
        let Some(target) = call.args.texts.first() else {
            return SceneAnswer::Failed("llRemoteLoadScriptPin arrived without its target".into());
        };
        let Some(name) = call.args.texts.get(1) else {
            return SceneAnswer::Failed(
                "llRemoteLoadScriptPin arrived without its script name".into(),
            );
        };
        // 1: the zero pin (2981-2986).
        if pin == 0 {
            return SceneAnswer::Value(SceneValue::Int(1));
        }
        // 2: the parse (2988-2993). Text the UTF-8 boundary cannot carry is
        // the parse's failure: the pin's string never holds bytes this bad.
        let Ok(text) = std::str::from_utf8(target) else {
            return SceneAnswer::Value(SceneValue::Int(2));
        };
        let Some(dest_id) = crate::omv_uuid_parsed(text) else {
            return SceneAnswer::Value(SceneValue::Int(2));
        };
        // 3: the lookup (2996-3002). A hidden or unknown part is the pin's
        // null, the explicit zero target included.
        let Some(dest_local) = self.objects.local_of_uuid(dest_id) else {
            return SceneAnswer::Value(SceneValue::Int(3));
        };
        // The two parts the chain reads, through the resolution the scene
        // calls read from (Q505/Q506). The source is the calling script's own
        // part, `m_host`; a part the frame cannot resolve here is the
        // internal mismatch, the pin's null-host exception's shape.
        let Some(source) = self.objects.script_part(local_id) else {
            return SceneAnswer::Failed(
                "llRemoteLoadScriptPin arrived without its source part".into(),
            );
        };
        let Some(dest) = self.objects.script_part(dest_local) else {
            return SceneAnswer::Value(SceneValue::Int(3));
        };
        // 4: the ownership (3003-3008), strict equality.
        if source.owner_id != dest.owner_id {
            return SceneAnswer::Value(SceneValue::Int(4));
        }
        // 5: the self-target (3009-3014), the pin's UUID comparison.
        if source.uuid == dest_id {
            return SceneAnswer::Value(SceneValue::Int(5));
        }
        // 6: the source scan (3017-3037). A name the UTF-8 boundary cannot
        // carry matches no item, as the pin's string would not either.
        let src_item = std::str::from_utf8(name)
            .ok()
            .and_then(|name| crate::remote_load::src_script_item(&source.items, name));
        let Some(src_item) = src_item else {
            return SceneAnswer::Value(SceneValue::Int(6));
        };
        // 7: the Modify gate (3044-3048).
        if dest.owner_mask & ferroan_types::PERM_MODIFY == 0 {
            return SceneAnswer::Value(SceneValue::Int(7));
        }
        // 8 and 9: the pin gate (3049-3058), the pin's `-2` and `-1`.
        if dest.script_access_pin == 0 {
            return SceneAnswer::Value(SceneValue::Int(8));
        }
        if dest.script_access_pin != pin {
            return SceneAnswer::Value(SceneValue::Int(9));
        }
        // The passing path (3059-3064): the copy lands as `RezScriptFromPrim`
        // lands it, the running flag riding the item.
        let item = crate::remote_load::copy_item(src_item, &dest, running);
        let item_id = item.item_id;
        let asset_id = item.asset_id;
        match self.objects.add_task_item(dest_local, item) {
            crate::stored_scene::TaskItemAdd::Cap(removed) => {
                // 11: Ferroan's own — the part's task inventory is at its
                // cap. The exclusive removal, if the part held a same-name
                // item, already ran and stands committed as the pin's removal
                // commits before the add's abort (1053 before 1058); the
                // copy is what landed nothing. The record ends with the item
                // the abort left behind, as it does on the other two answers.
                self.retire_exclusive_removal(removed);
                return SceneAnswer::Value(SceneValue::Int(11));
            }
            // The pin's silent no-add (1075-1076, 1098-1099): the item never
            // landed — an exclusive removal that ran stands committed with
            // it — the start the pin's `CreateScriptInstance` would post
            // finds no item to rez (504), and the call still reports the
            // pin's success.
            crate::stored_scene::TaskItemAdd::Silent(removed) => {
                self.retire_exclusive_removal(removed);
                return SceneAnswer::Value(SceneValue::Int(0));
            }
            crate::stored_scene::TaskItemAdd::Added(removed) => {
                self.retire_exclusive_removal(removed);
            }
        }
        if running == 0 {
            // The copy landed with `ScriptRunning` false. The pin rez's it
            // loaded-held — the instance kept without its `state_entry`
            // until the flag or a reset (`PhloxExecutionScheduler.cs`
            // 395-405, the flag read at 397) — and Ferroan posts no start
            // here, so the item lands with no session and no held-fresh
            // membership at all. That is the divergence
            // docs/found/Q452.md records, and Q878 left it: the row carried
            // the hold into the frame's own region-start path, which reads
            // the flag off the stored item, and this path builds no session
            // for the flag to hold.
            return SceneAnswer::Value(SceneValue::Int(0));
        }
        // The start: one job on the region's remote-load worker, naming the
        // destination part and the copied item — the two ids the held door
        // re-reads the stored row by. The worker fetches the asset and posts
        // the start through the region-start door, which parks on a sleep and
        // is driven on by the script thread's scheduler exactly as a rezzed
        // object's start is (Q275's third ruling: the one-shot rez door
        // refused a start over eleven pauses, and a remotely loaded script
        // that speaks more than a few times in `state_entry` would have been
        // refused there).
        let job = crate::remote_load::RemoteLoadRez {
            part: dest.uuid,
            item_id,
            asset_id,
            start_param,
        };
        match self.remote_load_tx.try_send(job) {
            Ok(()) => SceneAnswer::Value(SceneValue::Int(0)),
            // 10: Ferroan's own, the start queue full — the copied item
            // stays, as the pin's item stays when its rez throws, and the
            // script hears the refusal the way the pin's `catch` (3065-3070)
            // hears an exception.
            Err(tokio::sync::mpsc::error::TrySendError::Full(_)) => {
                refuse(
                    REGION_REMOTE_LOAD_JOBS,
                    Kind::Hard,
                    REMOTE_LOAD_JOBS as u64,
                    REMOTE_LOAD_JOBS as u64 + 1,
                    "remote load",
                );
                SceneAnswer::Value(SceneValue::Int(10))
            }
            Err(tokio::sync::mpsc::error::TrySendError::Closed(job)) => {
                // No worker: the frame is stopped or the region never wired
                // one. The drop is the frame's, logged as every worker-less
                // drop is, and the call reports the pin's success over the
                // copy that landed.
                log::warn!(
                    "ferroan-scene: no remote-load worker; item {} of part {} was copied but not started",
                    job.item_id,
                    job.part
                );
                SceneAnswer::Value(SceneValue::Int(0))
            }
        }
    }

    /// The exclusive removal's end at this door (Q799's review FIX, the second
    /// round): the id [`crate::stored_scene::TaskItemAdd`] reports as the item
    /// the store took out of the addressed part before its add, ended here
    /// because the pin ends that item's instance the same way —
    /// `AddInventoryItemExclusive`'s own `RemoveInventoryItem` (1053) is the
    /// method at `SceneObjectPartInventory.cs` 1472-1514, which drops the
    /// instance the `Control` words live on (1482) and raises
    /// `TriggerRemoveScript` for an LSL row (1497) — while the part stays in
    /// the region, so no group door will ever enumerate the item again.
    /// `None` is the store's answer for a part holding no item of the name and
    /// for the four refusals it answers ahead of the removal; neither leaves a
    /// record to end. Ferroan stops no script session here, as it stops none at
    /// the other item doors; the pin's end is `TriggerRemoveScript`, raised
    /// twice over this removal — at 1051 through `RemoveScriptInstance` and at
    /// 1497 inside `RemoveInventoryItem` — and answered by the engine's dispose
    /// (`XMREngine.cs` 1550-1602). The replaced item leaving its inventory while
    /// its script runs on is the divergence docs/found/Q452.md records.
    fn retire_exclusive_removal(&mut self, removed: Option<Uuid>) {
        if let Some(removed) = removed {
            self.retire_control_records(std::slice::from_ref(&removed));
        }
    }

    /// `llRemoteLoadScript` (Q452): the pin's whole body
    /// (`LSLSystemAPI.cs` 10520-10524) is the deprecation shout — the
    /// trampoline speaks it, after this answer — and `ScriptSleep(3000)`. It
    /// reads no state, writes none, parses no target and loads nothing: the
    /// handler answers void reading and writing none, the no-op the pin's
    /// deprecated `llRemoteDataSetRegion` is answered with (Q443), keeping
    /// the row's entries on the one bridge. The pin's body reaches no host at
    /// all, where a context-less Ferroan run stops the script with the
    /// bridge's own text — the divergence docs/found/Q452.md records.
    pub(super) fn scene_remote_load_script(&self, _call: &SceneCall) -> SceneAnswer {
        SceneAnswer::Value(SceneValue::Void)
    }
}
