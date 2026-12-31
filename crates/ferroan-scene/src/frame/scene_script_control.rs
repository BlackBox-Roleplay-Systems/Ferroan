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
// Cite Source/Phlox.ScriptEngine/PhloxEngine.cs 1–29,
// Source/Phlox.ScriptEngine/PhloxExecutionScheduler.cs 1–29 and
// Source/Phlox.ScriptEngine/LSLSystemAPI.cs 1–37. The full Halcyon terms are
// also in licenses/Halcyon.txt.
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
// Cite the eight OpenSimulator files in the block below. The full terms are
// also in licenses/OpenSimulator-BSD-3-Clause.txt.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.ClientStack.LindenCaps/EventQueue/EventQueueGetHandlers.cs
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//   Source/OpenSim.Region.CoreModules/Avatar/Attachments/AttachmentsModule.cs
//   Source/OpenSim.Region.CoreModules/World/Permissions/PermissionsModule.cs
//   Source/OpenSim.Region.Framework/Scenes/EventManager.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.PacketHandlers.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.Permissions.cs
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/Phlox.ScriptEngine/PhloxEngine.cs
//   Source/Phlox.ScriptEngine/PhloxExecutionScheduler.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The three packet handlers and the client-view actors behind them follow
// `LLClientView.cs` 11482–11498, 8653–8655 and 3694–3724; the two `Scene`
// routes follow `Scene.Inventory.cs` 3561–3579 and `Scene.PacketHandlers.cs`
// 480–491; the two triggers and their four subscribers follow `EventManager.cs`
// 1191, 1786, 1852–1871 and 1873–1892 with `PhloxEngine.cs` 936–940,
// 1000–1008, 1010–1021 and 1022–1034, `PhloxExecutionScheduler.cs` 774–788 and
// 924–939, and `AttachmentsModule.cs` 88–89 and 290–309; the two permission
// gates follow `PermissionsModule.cs` 933–963, 1421–1433 and 2540–2553 with the
// handler-less defaults in `Scene.Permissions.cs` 675–687 and 814–826; the
// region's own `llSetScriptState` route follows `LSLSystemAPI.cs` 2954–2957,
// and the element a read is answered with where the region holds an event
// queue follows `EventQueueGetHandlers.cs` 409–435.
// The C# sources are not copied.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The viewer's three script-control packets (Q846, P4.11a): the (243)
//! `GetScriptRunning` the Running checkbox reads, the (245) `SetScriptRunning`
//! it writes and the (246) `ScriptReset` the script editor's reset sends.
//!
//! All three arrive at the circuit with the circuit's own authenticated agent
//! as the actor and not with the packet's `AgentData`, which the pin never
//! reads: `HandleGetScriptRunning`, `HandleSetScriptRunning` and
//! `HandleScriptReset` (`LLClientView.cs` 11481–11497 at Pin10) pass `c` — the
//! client view — and the write and the reset take the agent off it
//! (`remoteClient.AgentId`, `Scene.Inventory.cs` 3563 and
//! `Scene.PacketHandlers.cs` 487), while the read forwards the client view on
//! to the engine and reads no agent id at all (`Scene.Inventory.cs`
//! 3576–3579), so the two `AgentData` blocks on 245 and 246 are carried and
//! ignored. `GetScriptRunning` and `ScriptRunningReply` carry no `AgentData`
//! at all.
//!
//! The actor is one agent, so the two permission gates are
//! [`ActionPermissions::can_reset_script`] and
//! [`ActionPermissions::can_edit_script`], and the lifecycle behind them is
//! Q799's: the general enable the checkbox writes and the reset. The answer to
//! a `GetScriptRunning` goes back to that one viewer as the
//! `IEventQueue.ScriptRunningEvent` element where the region installed a sink
//! and as an [`AvatarPacket::ScriptRunningReply`] where it installed none
//! (below).
//!
//! All three reach the script thread through its queued doors —
//! [`ScriptThread::queue_region_reset`], [`ScriptThread::queue_region_set_enabled`]
//! and [`ScriptThread::ask_region_lifecycle`] — and not through the blocking
//! `region_reset`, `region_set_enabled` and `region_lifecycle` beside them.
//! This frame thread owns scene state and answers every script scene call on
//! its own loop (D39), and a reset runs the engine's listen release and
//! permission end through that bridge, each of the two waiting for this frame
//! to acknowledge it (`FrameBridge::deliver_release` at `scene_state.rs` 1562,
//! `deliver_end_permissions` at 1596). A frame that blocked on the script
//! thread for one of these commands therefore waited behind a command whose
//! own frame calls waited behind it, a cycle neither side could close, and the
//! read and the checkbox write waited behind the same thread for a drive that
//! may itself have been inside a frame call. The pin has no such cycle because
//! none of its three handlers waits: `ResetScript` enqueues the id on
//! `m_PendingResets`, wakes the scheduler and returns void
//! (`PhloxExecutionScheduler.cs` 785-790), `ChangeEnabledStatus` does the same
//! on its own queue (774-783), and `GetScriptRunning` is a lock read on the
//! calling thread with no hop at all (924-939). The queued doors are that
//! shape: the command runs between two drives, the answer goes where the pin's
//! would have gone, and this frame stays free to answer callbacks while it
//! does. The cost the hop adds to the read — the reply can arrive a frame or
//! two after the pin's would — is recorded at
//! [`ScriptThread::ask_region_lifecycle`].
//!
//! The pin's other answer form — `IEventQueue.ScriptRunningEvent`, which
//! `SendScriptRunningReply` (`LLClientView.cs` 3697–3717) takes whenever the
//! region holds an event-queue module, and so is the form a default region
//! sends — is the one [`Scene::get_script_running`] sends when the region has
//! installed an event sink, and the packet above it is the branch the pin takes
//! with no module. Ferroan does have a per-viewer LLSD queue: `ferroan_client`'s
//! `CapsRegistry`, which Q569d's light-share push and Q625's give path each
//! reach through a sink the region installs on the frame. The running-state
//! sink is [`Scene::script_out`], installed the same way with the caller name
//! `script-running-reply`, and its absence is the pin's `IEventQueue` null
//! rather than a mis-wired region, so it logs nothing.
//!
//! The event's last two fields ride a viewer's own caps, and the region answers
//! that question through a second install. `Engine` and `EngineChoice`
//! (`EventQueueGetHandlers.cs` 427–431) are sent only where
//! `WantsScriptEngines` (`LLClientView.cs` 3719–3724) sees
//! `Caps.CapsFlags.ScriptEngineChoice` on the viewer's caps, and the pin sets
//! that bit from one seed name — `SetScriptEngine`, through
//! `FlagForRequestedCap` (`BunchOfCaps.cs` 322–323) applied by the seed loop's
//! `default:` arm (410). `ferroan-client`'s seed handler latches the name into
//! `CapsState::script_engine_choice` and `CapsRegistry::seed_flags` hands it to
//! the region, which installs a probe over it on the frame through
//! [`TerrainFrame::set_script_engines_wanted`] beside the sink; the pin asks its
//! caps module per viewer at the moment it builds the reply, and so does this
//! crate. A frame with no probe answers the pin's `CapsModule?` null and sends
//! the five-argument element its `else` branch builds. The bit is not part of
//! the viewer's caps *word* — `GetViewerCaps` (13760–13786) folds no such
//! `ViewerFlags` bit, and [`crate::light_share::ViewerCapsBits`] says so at
//! 112–119 — so the light-share push is untouched by it.
//!
//! The two names are the pin's two scene reads and not a Ferroan invention.
//! `Engine` is `Scene.GetScriptEngineRunning` (321–331), the `ScriptEngineName`
//! of the first loaded `IScriptModule` whose `HasScript` answers, and a Ferroan
//! region loads one engine: the executor links Phlox's VM and Ferroan does not
//! port YEngine (D123, D125), so a script the thread holds a session for is held
//! on [`Engine::Phlox`] and the answer is its name. `""` is keyed on the stored
//! item not being there and not on the thread holding no session — the sink
//! answers `None` for that case and sends nothing, below — so the empty pair is
//! the pin's answer for an item no loaded engine holds, `Scene.Inventory.cs`
//! 318–319 naming "while it compiles" as one such state in the method's doc, and
//! Ferroan's own path does not reach it: the recording carries it and no reply
//! does.
//! `EngineChoice` is `Scene.GetScriptEngineChoice` (334–338),
//! `ScriptEngineChoices.NameFor` over `FromFlags` of the item's flags
//! (`ScriptCompileTarget.cs` 190, 193, 215–223, 245–249), which
//! [`ferroan_scripting::choice_from_flags`] already ports. The compile-target
//! fields beside them are portable and were sent before:
//! [`crate::script_compile_target`] is the pin's `ScriptCompileTargets.FromFlags`
//! (`ScriptCompileTarget.cs` 148–153), reading the item's flags the way
//! `Scene.GetScriptCompileTarget` does (`Scene.Inventory.cs` 271–275).
//! [docs/found/Q846.md](../../../../docs/found/Q846.md) records the engine's
//! Ferroan answer and its ini caveat, and the bytes are checked against the
//! pin's own encoder rather than against a capture: `script_running_event`
//! below names the emitter for every field it writes.

use super::*;
use crate::script_compile_target::ScriptCompileTarget;
use ferroan_scripting::{Engine, choice_from_flags};

impl Scene {
    /// `Scene.GetScriptRunning` (`Scene.Inventory.cs` 3576–3579 at Pin10): no
    /// permission check and no part lookup — the handler goes straight to
    /// `EventManager.TriggerGetScriptRunning`, a broadcast every engine
    /// answers.
    ///
    /// `PhloxEngine.OnGetScriptRunning` (1022–1034) replies only for a script
    /// its own scheduler holds: `HasScript` is the ownership check, and a
    /// script the engine does not hold gets **no reply at all**, not a false
    /// one, so that a second engine cannot answer for a script it knows
    /// nothing about. The sink below answers `None` for the same case — an
    /// item the script thread holds no session for — and sends nothing.
    ///
    /// The answer takes its form from the sink, as the pin's takes it from the
    /// event-queue module: an element on the viewer's own queue when the region
    /// installed one, and the UDP packet when it did not. Both echo the object id
    /// the viewer asked about rather than one Ferroan resolved, as the pin passes
    /// `objectID` through to `SendScriptRunningReply` without reading it.
    ///
    /// The packet carries no engine fields and neither form's is conditional on
    /// the script: `SendScriptRunningReply` (3697–3717) reads
    /// `WantsScriptEngines` only inside its `else if`, so the packet branch above
    /// it and the five-argument element below it are both told nothing about
    /// engines. The probe is asked once per read, as the pin asks its caps module
    /// once per reply, and not latched at login.
    pub(super) fn get_script_running(&self, agent: Uuid, object_id: Uuid, item_id: Uuid) {
        let Some(thread) = self.script_thread() else {
            return;
        };
        // The viewer's feed is the only scene state the packet form needs and it
        // is an `Arc`, the half [`Scene::send`] reaches at `frame.rs`
        // 17989-17993, so the sink carries that and not this frame: holding
        // `&self` across the hop is the cycle the module doc describes. A
        // viewer whose circuit is gone between the ask and the answer leaves
        // the reply with its feed, as every other packet here does. The event
        // sink is an `Arc` over a `Fn` too, for the same reason.
        let Some(feed) = self
            .viewers
            .get(&agent)
            .map(|viewer| viewer.link.feed.clone())
        else {
            return;
        };
        let script_out = self.script_out.clone();
        // `Scene.GetScriptCompileTarget` (`Scene.Inventory.cs` 271–275) reads the
        // target off the item's flags on the calling thread, before the reply is
        // built, and so does this: the part resolves here, where the stored scene
        // is reachable, and an item the region holds no part for takes the pin's
        // `item is null` arm and answers `Unspecified`, which the event spells
        // `Mono`. The flags are read and not the running bool, which comes from
        // the engine below.
        let item = self
            .objects
            .local_id_of_uuid(object_id)
            .and_then(|local_id| self.objects.script_part(local_id))
            .and_then(|part| part.items.into_iter().find(|item| item.item_id == item_id));
        let target = item
            .as_ref()
            .map(|item| ScriptCompileTarget::from_flags(item.flags))
            .unwrap_or_default();
        // The two engine fields, which `Scene.GetScriptEngineRunning` (321-331)
        // and `GetScriptEngineChoice` (334-338) each resolve from the part and
        // the item and answer `string.Empty` for one that is not there. Both read
        // the one resolution the compile target above already needed, so they are
        // empty together and neither re-walks the stored scene.
        let engine = item
            .as_ref()
            .map(|_| Engine::Phlox.name())
            .unwrap_or_default();
        let engine_choice = item
            .as_ref()
            .map(|item| {
                choice_from_flags(item.flags)
                    .map(Engine::name)
                    .unwrap_or_default()
            })
            .unwrap_or_default();
        // `LLClientView.WantsScriptEngines` (3719-3724), asked of the region's
        // caps registry through the probe it installs over
        // `CapsRegistry::seed_flags`. `None` is the pin's `CapsModule?` null and
        // answers false, so no viewer is told a script's engines.
        let wants_engines = self
            .script_engines_wanted
            .as_ref()
            .is_some_and(|probe| probe(agent));
        if let Err(error) = thread.ask_region_lifecycle(item_id, move |lifecycle| {
            let Some(lifecycle) = lifecycle else {
                return;
            };
            match &script_out {
                Some(send) => send(
                    agent,
                    &script_running_event(
                        object_id,
                        item_id,
                        lifecycle.running,
                        target,
                        wants_engines,
                        engine,
                        engine_choice,
                    ),
                ),
                None => feed.send_avatar_packet(AvatarPacket::ScriptRunningReply(Box::new(
                    ferroan_protocol::msgs::ScriptRunningReply {
                        script: ferroan_protocol::msgs::script_running_reply::Script {
                            object_id,
                            item_id,
                            running: lifecycle.running,
                        },
                    },
                ))),
            }
        }) {
            tracing::warn!("[PHLOX ENGINE]: GetScriptState({item_id}) refused: {error:?}");
        }
    }

    /// `Scene.SetScriptRunning` (`Scene.Inventory.cs` 3561–3574 at Pin10), the
    /// viewer's Running checkbox: `CanEditScript` first, then
    /// `GetSceneObjectPart`, then `EventManager.TriggerStartScript` or
    /// `TriggerStopScript`. A denial and a missing part are both a silent
    /// return — the packet answers nothing either way, and the checkbox does
    /// not learn of a refusal.
    ///
    /// This resolves the part first and asks second, the reverse of the
    /// pin's order, and the two are unobservable: `CanEditScript` reaches
    /// `CanViewScript`'s prim branch (2083–2164), which resolves the same part
    /// and answers false for a null one (2130–2131), so neither order can
    /// reach the trigger with a part missing or a denial standing.
    pub(super) fn set_script_running(
        &self,
        agent: Uuid,
        object_id: Uuid,
        item_id: Uuid,
        running: bool,
    ) {
        let Some(local_id) = self.objects.local_of_uuid(object_id) else {
            return;
        };
        if !self.allows_script_edit(agent, local_id, item_id) {
            return;
        }
        if running {
            self.script_started(local_id, item_id);
        } else {
            self.script_stopped(local_id, item_id);
        }
    }

    /// `EventManager.TriggerStartScript` (`EventManager.cs` 1852–1871 at
    /// Pin10): the broadcast one trigger site raises and the two subscribers
    /// it reaches. The engine's is `PhloxEngine.OnStartScript` (1010–1015),
    /// which calls `NoteScriptState` and then `ChangeEnabledStatus(itemID,
    /// true)` — Q799's [`ScriptThread::queue_region_set_enabled`], the
    /// general-enable door, and the one Q799's TB454 settled as what the
    /// checkbox writes. The other is `AttachmentsModule.OnScriptStarted`
    /// (290–295), which [`Scene::script_note`] runs.
    ///
    /// Both routes to the trigger run this body: the viewer's `SetScriptRunning`
    /// packet above, and the region's own [`TerrainFrame::script_started`]
    /// door, which is the route Q509a's `llSetScriptState` takes
    /// (`LSLSystemAPI.cs` 2954–2957 raises these same two triggers for the
    /// script's own item). The item id is what the engine half reads; the note
    /// half reads the local id alone, as the pin's two handlers do.
    ///
    /// An item the script thread holds no session for changes nothing, as the
    /// pin's no-op does — the queued door returns nothing to read — and the
    /// note still runs: the pin's broadcast does not wait on the engine.
    pub(super) fn script_started(&self, local_id: u32, item_id: Uuid) {
        self.script_enabled(item_id, true);
        self.script_note(local_id, true);
    }

    /// [`Scene::script_started`] for the stop trigger, `TriggerStopScript`
    /// (1873–1892) and `PhloxEngine.OnStopScript` (1016–1021), which asks for
    /// the same general enable with `false`.
    pub(super) fn script_stopped(&self, local_id: u32, item_id: Uuid) {
        self.script_enabled(item_id, false);
        self.script_note(local_id, false);
    }

    /// `PhloxExecutionScheduler.ChangeEnabledStatus`
    /// (`PhloxExecutionScheduler.cs` 774–783 at Pin10), the request half
    /// Q799's [`ScriptThread::queue_region_set_enabled`] carries. A refusal is
    /// a warning and nothing else, as the pin's enqueue-then-drop is: the
    /// packet raises no error and the checkbox learns nothing.
    fn script_enabled(&self, item_id: Uuid, running: bool) {
        let Some(thread) = self.script_thread() else {
            return;
        };
        match thread.queue_region_set_enabled(item_id, running) {
            Ok(()) => {
                // Q509a: the pin records the request under the same lock as the
                // enqueue (`PhloxExecutionScheduler.cs` 774-783,
                // `m_PendingEnable[itemId] = (enable, seq)`), so a
                // `llGetScriptState` made by the caller that asked answers the
                // state it asked for — and `llResetOtherScript`'s gate, which
                // reads that same call (`LSLSystemAPI.cs` 2851), ignores a
                // script the caller just stopped. The thread holds the request
                // in its own channel until `ProcessEnableDisable` takes it up,
                // which is after this call answers, so the published copy is
                // what the frame's read sees until the apply republishes the
                // applied figure. A refusal publishes nothing: the pin's
                // enqueue cannot fail and a dropped request leaves no entry.
                if let Some(runtime) = &self.script_runtime {
                    runtime.publish_pending_running(SessionId::Item(item_id), running);
                }
            }
            Err(error) => {
                tracing::warn!(
                    "[PHLOX ENGINE]: ChangeEnabledStatus({item_id}, {running}) refused: {error:?}"
                );
            }
        }
    }

    /// `Scene.PacketHandlers.ProcessScriptReset` (`Scene.PacketHandlers.cs`
    /// 480–491 at Pin10), the script editor's reset: `GetSceneObjectPart`
    /// first — a null part returns **before** the permission check, the
    /// reverse of `SetScriptRunning`'s order — then `CanResetScript`, then
    /// `EventManager.TriggerScriptReset(part.LocalId, itemID)`.
    ///
    /// `EventManager.TriggerScriptReset` (1786–1810) has one subscriber,
    /// `PhloxEngine.OnScriptReset` (936–940), which notes the reset with the
    /// script loader and calls `ResetScript(itemID)` — Q799's
    /// [`ScriptThread::queue_region_reset`], which resets a running script and
    /// starts a crashed one again. No attachments-module handler subscribes
    /// the reset, so no note rides it.
    pub(super) fn reset_script(&self, agent: Uuid, object_id: Uuid, item_id: Uuid) {
        let Some(local_id) = self.objects.local_of_uuid(object_id) else {
            return;
        };
        if !self.allows_script_reset(agent, local_id) {
            return;
        }
        let Some(thread) = self.script_thread() else {
            return;
        };
        if let Err(error) = thread.queue_region_reset(item_id) {
            tracing::warn!("[PHLOX ENGINE]: ResetScript({item_id}) refused: {error:?}");
        }
    }

    /// `AttachmentsModule.OnScriptStarted` (290–295) and
    /// `OnScriptStopped` (297–309) at Pin10: the group the prim belongs to,
    /// marked changed when it is worn. `HasGroupChanged` is the flag P2.13d's
    /// `UpdateKnownItem` (1030) gates on, so the mark is what makes the viewer
    /// re-read the group.
    ///
    /// The trigger carries the item id beside the local id and neither handler
    /// reads it — both take `(uint localID, UUID itemID)` and use only the
    /// first — so the note takes the local id alone. Its two callers,
    /// [`Scene::script_started`] and [`Scene::script_stopped`], read the item
    /// id for the engine half beside them, and [`Inbound::ScriptStarted`] and
    /// [`Inbound::ScriptStopped`] carry it from Q846 on for those callers.
    ///
    /// `started` is the one difference the pin draws between the two: the
    /// start mark has no wearer check, and the stop mark runs behind the
    /// wearer's presence and its client's active flag (305–307), because the
    /// detach path stops the scripts of a group whose wearer is already gone.
    /// The pin's FIXME above that lookup (301–303) notes the stop's cause is
    /// tangled there too, and the mark reads no cause either way.
    pub(super) fn script_note(&self, local_id: u32, started: bool) {
        if !self.attachments.registered() {
            return;
        }
        if started {
            if self.objects.is_attachment(local_id) {
                self.objects.mark_changed(local_id);
            }
            return;
        }
        let Some(root) = self.objects.root_local(local_id) else {
            return;
        };
        if !self.objects.is_attachment(root) {
            return;
        }
        if self
            .wearer_of(root)
            .is_some_and(|wearer| self.wearer_active(wearer))
        {
            self.objects.mark_changed(root);
        }
    }

    /// The scene's script thread, or `None` where no region frame drives one.
    ///
    /// `pub(super)` since Q509a (P4.G12.12b): [`Self::scene_reset_other_script`]
    /// in `frame/scene_script_state.rs` reaches the queued reset door,
    /// [`ferroan_scripting::ScriptThread::queue_region_reset`], through this same
    /// accessor for the item a name resolved to, so the row adds no second door
    /// and this one keeps its one body.
    pub(super) fn script_thread(&self) -> Option<Arc<ferroan_scripting::ScriptThread>> {
        self.script_clock.thread.clone()
    }

    /// `CanResetScript` (`PermissionsModule.cs` 2540–2553 at Pin10) on the
    /// group the part belongs to, in the presence route's reading: the
    /// administrator rule and the group services, and no friendship service —
    /// Ferroan wires none, as every other by-id gate here does.
    ///
    /// The mode is the scene's own, not enforcement (Q846's review FIX): the
    /// pin's first statement in the method is `if (m_bypassPermissions) return
    /// m_bypassPermissionsValue;` (2543), and with no permissions module at all
    /// the scene's handler-less `CanResetScript` answers true
    /// (`Scene.Permissions.cs` 814–826). [`ActionPermissions::can_reset_script`]
    /// now runs both arms, as [`Self::lsl_can_edit`] reads the same mode for
    /// the LSL edit gate (`frame.rs` 25534–25551).
    ///
    /// The target carries the group's live worn flag, because the pin denies a
    /// worn object before it weighs group and everyone rights (961–962) and a
    /// viewer can stand inside the object it is asking about.
    fn allows_script_reset(&self, agent: Uuid, local_id: u32) -> bool {
        let groups = self.login_groups(agent);
        let actor = ActionPermissions {
            agent,
            is_god: false,
            mode: self.permission_mode,
            // Both client-cache slots stay empty: with `by_id: true` the masks
            // read the group service and never the viewer's cache
            // (`object_permissions.rs` 494–504). Two of this actor's fields read
            // somewhere else than the Q876 door reads them — the service slot is
            // the login map rather than the revalidated copy, and `is_god` above
            // is `false` rather than the live flag — which the merge onto main
            // left as Q846 wrote it. Both are recorded at
            // [docs/found/Q876.md](../../../docs/found/Q876.md).
            membership: None,
            part_membership: None,
            presence: self.presence_state(agent),
            administrator: self.is_administrator(agent),
            // `m_bypassPermissionsValue` (`PermissionsModule.cs` 82), whose
            // initializer is true and whose only writer in the pin is the
            // permissions console's `HandleForcePermissions` (464), which sets it
            // at 483 behind `m_bypassPermissions` already true (472–476) and
            // inside `#region Console command handlers` (441–508). No
            // configuration key moves it — contrast `m_bypassPermissions`, which
            // 158 reads from `serverside_object_permissions` and which
            // `ferroan-region/src/main.rs` 937 does wire — so no region this
            // server can start holds a false one, and the console setter is not
            // ported. The same reading `frame/scene_object_owner.rs` 190–193
            // gives, and every other gate in the crate takes it;
            // `object_permissions.rs` 1169–1186 holds both values at the gate
            // itself.
            bypass_value: true,
            // The region's `allowed_script_editors` value. `CanResetScript`
            // (2540–2553) reads no such field, so this gate ignores it; it is
            // carried so both gates see the same region.
            script_editors_admins_only: self.objects.script_editors_admins_only(),
            service_group_powers: &|group| groups.get(&group).copied(),
            friend_grant: &no_friend_grant,
        };
        self.with_target_attachment(local_id, self.objects.is_attachment(local_id), |target| {
            actor.can_reset_script(target)
        })
        .unwrap_or(false)
    }

    /// `CanEditScript` (`PermissionsModule.cs` 1421–1433) over
    /// `CanViewScript`'s prim-inventory branch (2083–2164), with the item the
    /// packet names: `Scene.SetScriptRunning` passes the item id straight to
    /// `CanEditScript` (3563), and `CanViewScript` reads the item's own
    /// Modify and Copy bits off it (2141–2160). A part with no such item
    /// answers the pin's null (2142–2143) and refuses.
    ///
    /// The mode is the scene's own, as [`Self::allows_script_reset`] gives for
    /// the reset: the pin's bypass arm is this method's first statement
    /// (1424), and the handler-less scene answers true with no module installed
    /// (`Scene.Permissions.cs` 675–687).
    ///
    /// The pin's second rule, `m_allowedScriptEditors == UserSet.Administrators
    /// && !IsAdministrator(userID)` (1426–1427), reaches the gate through
    /// [`ActionPermissions::script_editors_admins_only`], which the region fills
    /// from the `allowed_script_editors` key (177–178) with its `gods` alias
    /// (590–593) and installs on the scene once at startup
    /// (`ferroan-region/src/main.rs`, beside `set_bypass_permissions`). An
    /// ordinary resident who owns a modifiable object with a copyable,
    /// modifiable script is therefore refused under `gods`, and an
    /// administrator is not. The sibling key `allowed_script_creators`
    /// (175–176) is read, but by the inventory side's gate and not by this one:
    /// it moves `m_allowedScriptCreators`, which only `CanCreateUserInventory`
    /// (2478–2488) tests, and that is the create's and the link's gate in
    /// `ferroan-region` (Q911 finding 2). The `GrantLSL` compile gate (185–194)
    /// is read nowhere in the workspace and stays unapplied, recorded at
    /// [docs/found/Q846.md](../../../../docs/found/Q846.md).
    fn allows_script_edit(&self, agent: Uuid, local_id: u32, item_id: Uuid) -> bool {
        let groups = self.login_groups(agent);
        let actor = ActionPermissions {
            agent,
            is_god: false,
            mode: self.permission_mode,
            // The two client-cache slots, empty for the reason
            // [`Self::allows_script_reset`] gives, and the same two fields that
            // read somewhere else than the Q876 door reads them.
            membership: None,
            part_membership: None,
            presence: self.presence_state(agent),
            administrator: self.is_administrator(agent),
            // The same `m_bypassPermissionsValue` and the same reason
            // [`Self::allows_script_reset`] gives for it, because 1424 and 2543
            // are the same line in two methods and the field has one writer.
            bypass_value: true,
            // The region's `allowed_script_editors` value, which 1426–1427
            // tests here and `CanResetScript` does not (2540–2553).
            script_editors_admins_only: self.objects.script_editors_admins_only(),
            service_group_powers: &|group| groups.get(&group).copied(),
            friend_grant: &no_friend_grant,
        };
        let item = self
            .objects
            .script_part(local_id)
            .and_then(|part| part.items.into_iter().find(|item| item.item_id == item_id));
        self.with_target_attachment(local_id, self.objects.is_attachment(local_id), |target| {
            actor.can_edit_script(target, item.as_ref())
        })
        .unwrap_or(false)
    }
}

/// One `ScriptRunningReply` element, the bytes `EndEventToBytes` returns.
///
/// `EventQueueGetHandlers.ScriptRunningEvent` (`EventQueueGetHandlers.cs`
/// 409–435 at Pin10) builds it in four moves: `StartEvent("ScriptRunningReply")`
/// (48–56) opens the closed map with `AddMap`, `AddElem("message", …)` and
/// `AddMap("body", …)`; `AddArrayAndMap("Script", sb)` (413) opens the one
/// element's array and map; the fields go in as `AddElem` calls, four for an
/// `Unspecified` target and six for a Luau one; and `AddEndMapAndArray` (432)
/// closes the map and the array before `EndEventToBytes` (68–73) closes body and
/// event.
///
/// Every emitter below is the pin's and is named at the field it writes, and
/// they are **not all in one repository**. `EventQueueGetHandlers.cs` writes the
/// `Add*` family as `LLSDxmlEncode2`, which is libopenmetaverse's class —
/// `OpenMetaverse.StructuredData/LLSD/LLSDxmlEncode.cs` 40 at `a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b`, the libopenmetaverse pin `docs/REFERENCES.md` 14 records — and not this repository's own `Source/OpenSim.Framework/LLSDxmlEncode.cs`, whose `LLSDxmlEncode` at 38 shares the four names, takes a `StringBuilder` where `LLSDxmlEncode2` takes an `osUTF8`, and numbers every method differently: `AddArrayAndMap` 440–445 and not 412–417, `AddElem(string, bool)` 456–466 and not 434–445, `AddElem(string, UUID)` 675–689 and not 656–670, `AddEndMapAndArray` 113–116 and not 107–110. Citing the second file's numbers for the first is what this paragraph did until the sixth self-review pass, and [docs/found/Q846.md](../../../../docs/found/Q846.md) records the correction.
///
/// Each of those methods writes through a named `osUTF8Const` byte array
/// (`OpenMetaverse.Types/OSUTF8Constants.cs`, the class at 31), and the constant
/// is where the bytes are decided, so each is named with the method that reads
/// it: `XMLmapStart` 61 and `XMLmapEnd` 63 from `AddMap` 88–91 and `AddEndMap`
/// 93–96; `XMLkeyStart` 64, `XMLkeyEnd` 66 and `XMLkeyEndmapStart` 68 from
/// `AddMap(string, osUTF8)` 411–416 and `AddElem(string, string)` 691–705;
/// `XMLkeyEndarrayStartmapStart` 72 from `AddArrayAndMap`; `XMLfullbooleanOne`
/// 35 and `XMLfullbooleanZero` 36 from `AddElem(string, bool)`; `XMLuuidStart`
/// 48, `XMLuuidEmpty` 49 and `XMLuuidEnd` 50 from `AddElem(string, UUID)`; and
/// `XMLmapEndarrayEnd` 90 from `AddEndMapAndArray`. No field of this element
/// takes a string but `message`, so the only escaping rule that reaches the rest
/// is the uuid's, and `AppendUUID` (`OpenMetaverse.Types/OSUTF8.cs` 632–638)
/// reaches `Utils.UUIDToByteDashString` (`OpenMetaverse.Types/UtilsConversions.cs`
/// 3549), which writes 36 bytes of lowercase hyphenated text.
///
/// Those bytes were run and not only read, and the run is committed.
/// `tools/script-control-oracle/` renders this element from
/// `EventQueueGetHandlers.cs`'s own three method bodies through the
/// `UtopiaSkye.OpenMetaverse` 1.2.9 assemblies the pin's
/// `Directory.Build.props` 30–34 inject tree-wide — the umbrella package
/// carrying the two named `tools/parcel-id-oracle/ParcelIdOracle.csproj` 20–21
/// references — and writes `fixtures/script-control/cases.txt`: ten cases over
/// the pin's three compile targets, the stopped state, one and two zero ids and
/// the four engine states, each tagged with the ids, the target byte, the running
/// state and — where the case carried an engine, and only there — the two names
/// it was rendered from. `the_event_element_matches_the_pins_encoder_field_for_field`
/// in `frame/tests/script_control.rs` compares the builder against each
/// recorded case's own bytes and requires the two sets to be the same size, and
/// `the_element_fixture_is_the_pinned_recording` holds the file's sha256 and its
/// header's pin line, so a case edited by hand fails. The tool checks the
/// informational version of both assemblies that produce bytes before it runs,
/// `1.2.9+a3596616c1`, so a package move fails the run instead of quietly
/// re-recording it. [docs/testing/oracles/script-control-oracle.md](../../../../docs/testing/oracles/script-control-oracle.md)
/// carries the provenance line by line, and the recording also holds the three
/// inbound datagrams under two ids that differ, which is what
/// `crates/ferroan-client`'s witness reads.
///
/// No outside size reaches the builder: the two ids are fixed-width, the message
/// name is a literal, the four fields are booleans and the two engine names come
/// from [`Engine`]'s fixed table. The element is therefore one bounded length and
/// no limit id is added for it.
///
/// The `Engine` and `EngineChoice` pair (427–431) is built for a viewer that
/// asked for it. `wants_engines` is the pin's `WantsScriptEngines`
/// (`LLClientView.cs` 3719–3724) and the two names are what
/// `Scene.GetScriptEngineRunning` (321–331) and `GetScriptEngineChoice`
/// (334–338) answer, so `engine` is a name or `""` and never absent: the pin's
/// `engine is not null` (427) is therefore true on every path that reaches it,
/// and a viewer that asked is told both fields and one that did not is told
/// neither. `Engine::Phlox` is the engine a Ferroan region holds a script on —
/// the executor links Phlox's VM and Ferroan does not port YEngine (D123, D125)
/// — and `choice_from_flags` is `ScriptEngineChoices.NameFor` over
/// `FromFlags` (`ScriptCompileTarget.cs` 215–223 and 245–249), which answers
/// `None` for no choice and for a number the two-row table does not know.
pub(super) fn script_running_event(
    object_id: Uuid,
    item_id: Uuid,
    running: bool,
    target: ScriptCompileTarget,
    wants_engines: bool,
    engine: &str,
    engine_choice: &str,
) -> Vec<u8> {
    let mut out = String::new();
    // StartEvent: AddMap, AddElem("message", …), AddMap("body").
    out.push_str("<map><key>message</key><string>ScriptRunningReply</string>");
    out.push_str("<key>body</key><map>");
    // AddArrayAndMap("Script", sb).
    out.push_str("<key>Script</key><array><map>");
    uuid_field(&mut out, "ObjectID", object_id);
    uuid_field(&mut out, "ItemID", item_id);
    bool_field(&mut out, "Running", running);
    // The compile target's fields, 417–426: `Unspecified` sends `Mono` alone,
    // and each Luau target sends `Mono` false with `Luau` true and
    // `LuauLanguage` true for `Luau` and false for `LslOnLuau`.
    match target {
        ScriptCompileTarget::Unspecified => bool_field(&mut out, "Mono", true),
        ScriptCompileTarget::Luau | ScriptCompileTarget::LslOnLuau => {
            bool_field(&mut out, "Mono", false);
            bool_field(&mut out, "Luau", true);
            bool_field(
                &mut out,
                "LuauLanguage",
                target == ScriptCompileTarget::Luau,
            );
        }
    }
    // `if (engine is not null)` (427–431), which the pin's caller always
    // satisfies: the two names are a name or `string.Empty` and never null
    // (321–331, 334–338), so the test is the viewer's and not the script's.
    if wants_engines {
        string_field(&mut out, "Engine", engine);
        string_field(&mut out, "EngineChoice", engine_choice);
    }
    // AddEndMapAndArray, then EndEventToBytes' two AddEndMap.
    out.push_str("</map></array></map></map>");
    out.into_bytes()
}

/// `AddElem(string, UUID)` (libopenmetaverse
/// `OpenMetaverse.StructuredData/LLSD/LLSDxmlEncode.cs` 675–689): the key, then
/// `<uuid />` for a zero uuid (`osUTF8Const.XMLuuidEmpty`, `OSUTF8Constants.cs`
/// 49) and `<uuid>` … `</uuid>` otherwise, the text from `AppendUUID`
/// (`OpenMetaverse.Types/OSUTF8.cs` 632–638) into `Utils.UUIDToByteDashString`
/// (`OpenMetaverse.Types/UtilsConversions.cs` 3549), which writes 36 bytes of
/// lowercase hyphenated text and so holds nothing for an escaper to change. The
/// pin's own copy of this method — `LLSDxmlEncode.AddElem(string, UUID)` at
/// `Source/OpenSim.Framework/LLSDxmlEncode.cs` 656–670, taking a `StringBuilder`
/// and running `EscapeToXML` over the text at 667 — is not what
/// `EventQueueGetHandlers.cs` calls, and the two agree on every byte this element
/// can reach.
fn uuid_field(out: &mut String, name: &str, value: Uuid) {
    out.push_str("<key>");
    out.push_str(name);
    out.push_str("</key>");
    if value.is_nil() {
        out.push_str("<uuid />");
    } else {
        out.push_str("<uuid>");
        out.push_str(&pin_uuid_text(value));
        out.push_str("</uuid>");
    }
}

/// `AddElem(string, bool)` (libopenmetaverse
/// `OpenMetaverse.StructuredData/LLSD/LLSDxmlEncode.cs` 456–466): the key, then
/// `<boolean>1</boolean>` and `<boolean>0</boolean>`, which are
/// `osUTF8Const.XMLfullbooleanOne` and `XMLfullbooleanZero`
/// (`OpenMetaverse.Types/OSUTF8Constants.cs` 35 and 36) and not a formatted
/// number. The pin's own copy at `Source/OpenSim.Framework/LLSDxmlEncode.cs`
/// 434–445 writes the same two literals.
fn bool_field(out: &mut String, name: &str, value: bool) {
    out.push_str("<key>");
    out.push_str(name);
    out.push_str("</key>");
    out.push_str(if value {
        "<boolean>1</boolean>"
    } else {
        "<boolean>0</boolean>"
    });
}

/// `AddElem(string, string)` (libopenmetaverse
/// `OpenMetaverse.StructuredData/LLSD/LLSDxmlEncode.cs` 691–705): the key, then
/// `<string />` for an empty value and `<string>` … `</string>` otherwise. The
/// pin's own copy — `Source/OpenSim.Framework/LLSDxmlEncode.cs` 672–686, taking a
/// `StringBuilder` — writes the same two forms, and `ferroan-region`'s
/// `push_string_elem` (`environment_caps.rs` 1150–1160) is the same rule at the
/// same two line numbers.
///
/// The value is **not** escaped here, and the reason is the same one
/// [`uuid_field`] gives for its text: nothing outside the process reaches these
/// two fields. `Engine` is [`Engine::name`] or `""` and `EngineChoice` is
/// [`Engine::name`] or `""`, so neither can carry a character `EscapeToXML`
/// would change, and the pin runs its escaper over a fixed table too. The key is
/// appended raw at 693–695 and so is never escaped there either; both names are
/// literals.
fn string_field(out: &mut String, name: &str, value: &str) {
    out.push_str("<key>");
    out.push_str(name);
    out.push_str("</key>");
    if value.is_empty() {
        out.push_str("<string />");
    } else {
        out.push_str("<string>");
        out.push_str(value);
        out.push_str("</string>");
    }
}
