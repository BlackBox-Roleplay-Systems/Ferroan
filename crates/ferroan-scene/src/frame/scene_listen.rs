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
//   Source/Phlox.ScriptEngine/PhloxEngine.cs.
// Also cited, under its own notice (MPL-2.0):
//   Source/Phlox.ScriptEngine/ScriptRegex.cs,
//   Source/Phlox.ScriptEngine/PhloxListenManager.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/Phlox.ScriptEngine/PhloxEngine.cs
//   Source/Phlox.ScriptEngine/ScriptRegex.cs
//   Source/Phlox.ScriptEngine/PhloxListenManager.cs
//   Source/OpenSim.Region.CoreModules/Avatar/Chat/ChatModule.cs
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//   Source/OpenSim.Region.OptionalModules/World/NPC/NPCAvatar.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q366's four listen calls (P4.F3.3): `llListen`, `llListenControl`,
//! `llListenRemove` and `osListenRegex`, over the region's `ListenManager`.
//!
//! The pin's four bodies reach the engine's listen manager as
//! `m_ScriptEngine.ListenManager` (`LSLSystemAPI.cs` 5324-5330, 5355-5360 and
//! 14056-14064 at Pin10 `7dbaf74dd6`), and the manager is the region's:
//! `PhloxEngine.Initialise` builds it from the scene, the three chat ranges and
//! the two caps it reads out of the config (`PhloxEngine.cs` 279-290,
//! 434-435). The frame owns it for the reason it owns the rest of the scene
//! state (D39), so each handler is the pin's body over [`Scene::listens`].
//!
//! This is Q366's own module and not an area Q795a to Q795d moved: the four
//! handlers were never in `src/frame.rs` as a banner group, and the row's brief
//! asks for the area in its own file while the frame is being split, the way
//! Q490's `scene_prim_media.rs`, Q528's `scene_npc_movement.rs` and Q458's
//! `scene_ground_textures_modify_land.rs` each are. `src/frame.rs` carries the
//! declaration, the four ids' `use` and the four dispatch arms in
//! `Scene::scene_call`, and nothing else; the tests are
//! `src/frame/tests/listen_handles_replay.rs`.
//!
//! What the pin keeps beside the manager is not here. `AddSavedListen`
//! (5337-5353) also stores an `ActiveListen` on the script's state, and
//! `llListenControl` and `llListenRemove` keep that record in step. Ferroan has
//! no `RuntimeState.ActiveListens` store until P4.13c (Q249), and the plan puts
//! the saved handles across a persist on that row
//! (`docs/plans/PHASE4-FUNCTIONS-COMMS.md` 124), so the manager's own state is
//! the whole of what a control or a removal reads here.
//!
//! The pin's null-manager branch has no Ferroan case: `ListenManager` is null
//! only before `PhloxEngine.Initialise` runs (5326, 14059), and a script the
//! region did not start is refused at `ferroan_scene_call` before any handler
//! runs, as every other scene call is (`ferroan-scripting`'s
//! `tests/time_no_host.rs`).

use super::*;

use ferroan_regex::{MatchBound, MatchClock, PreparedMatch, prepare_match};
use ferroan_scripting::{
    Chat, ListenEvent, ListenHost, ListenSink, OS_LISTEN_REGEX_MESSAGE, OS_LISTEN_REGEX_NAME,
    uuid_try_parse,
};

/// How [`Scene::scene_listen_pattern`] failed (Q366).
enum ListenPattern {
    /// The pin's bare catch took it — a pattern that does not parse, or a match
    /// that timed out — so the call answers the caller's fixed sentence beside
    /// its -1 and the script runs on.
    Invalid,
    /// A Ferroan bound the engine refused, which the pin's `ScriptRegex.Create`
    /// has no cap for and would have compiled. The text is the stop, and the
    /// engine already reported the bound with the observed value
    /// (`ferroan-regex`'s `parse_with`), so it names the id alone as the
    /// `os*` regex calls' stop does.
    Bound(String),
}

impl Scene {
    // ── The four listen calls (P4.F3.3, Q366) ────────────────────────────────

    /// The prim a listen belongs to: the pin's `m_host.UUID`, which
    /// `llListen` and `osListenRegex` hand `Add` as `hostID`
    /// (`LSLSystemAPI.cs` 5329 and 14063 at Pin10), read back through the
    /// stored scene from the drive's owner. `None` is the pin's null host, and
    /// the two callers answer it differently because the pin does:
    /// `osListenRegex` refuses it at 14059 with a kept -1 and no shout, while
    /// `llListen` dereferences `m_host.UUID` at 5329 and so stops the script
    /// the way a `NullReferenceException` does.
    fn scene_listen_host(&self, call: &SceneCall) -> Option<Uuid> {
        let local = self.scene_owner_local(&call.owner)?;
        self.objects.part_uuid(local)
    }

    /// The key filter: the pin's `UUID.TryParse` (`UUID.cs` 846-1056) over the
    /// text the engine rendered for the key argument, normalised as
    /// [`uuid_try_parse`] does and then read as bytes. `None` is the parse's
    /// failure, which `llListen` answers with the zero key (5327-5328) and
    /// `osListenRegex` refuses with -1 and no shout (14060).
    fn scene_listen_key(text: &[u8]) -> Option<Uuid> {
        let canonical = uuid_try_parse(&String::from_utf8_lossy(text))?;
        Uuid::parse_str(&canonical).ok()
    }

    /// The pin's `osListenRegex` pattern check (`LSLSystemAPI.cs` 14061-14062
    /// at Pin10): `ScriptRegex.Create(pattern).IsMatch("")` inside a bare
    /// catch, so the compile and the empty match decide together and any throw
    /// is the caller's fixed sentence — a timeout included, as the pin's bare
    /// catch takes it. The bound is the engine's own: `ScriptRegex.cs` 21-26's
    /// 250 ms and `RegexOptions.None`, which [`MatchBound::DEFAULT`] is (D131).
    ///
    /// A Ferroan bound is not the pin's catch. The pin's `ScriptRegex.Create`
    /// caps no pattern, so a pattern past `regex.pattern-chars` is one it would
    /// have compiled; the refusal carries the bound's own text and no shout, as
    /// the `os*` regex calls give a bound they refused
    /// (`functions/regex.rs`: "A bound the engine refused is Ferroan's own
    /// stop, not the pin's catch").
    fn scene_listen_pattern(pattern: &str) -> Result<PreparedMatch, ListenPattern> {
        let prepared = match prepare_match(pattern) {
            Ok(prepared) => prepared,
            Err(ferroan_regex::MatchError::Limit { id }) => {
                return Err(ListenPattern::Bound(format!("the call was refused: {id}")));
            }
            Err(_) => return Err(ListenPattern::Invalid),
        };
        let mut clock = MatchClock::new(MatchBound::DEFAULT);
        match clock.is_match(&prepared, "") {
            Ok(_) => Ok(prepared),
            Err(ferroan_regex::MatchError::Limit { id }) => {
                Err(ListenPattern::Bound(format!("the call was refused: {id}")))
            }
            Err(_) => Err(ListenPattern::Invalid),
        }
    }

    /// `llListen` (Q366): the pin's body at `LSLSystemAPI.cs` 5324-5330. The
    /// key filter is parsed here and not in the shim — the engine declares the
    /// argument a key (`builtins.txt` 298) and the C# parameter a `string`, so
    /// the text crosses as the engine renders it — and the bitfield is 0, so
    /// `Add` builds no pattern (`PhloxListenManager.cs` 218-227) and both
    /// filters stay ordinal-exact.
    pub(super) fn scene_listen(&mut self, call: &SceneCall) -> SceneAnswer {
        let (Some(channel), Some(name), Some(id), Some(msg)) = (
            call.args.ints.first(),
            call.args.texts.first(),
            call.args.texts.get(1),
            call.args.texts.get(2),
        ) else {
            // The generated arm checked the marker's counts before the bridge
            // ran; a call without its arguments is the shape that check cannot
            // produce.
            return SceneAnswer::Failed("llListen arrived without its arguments".into());
        };
        let (Some(item), Some(host)) = (call.item, self.scene_listen_host(call)) else {
            return SceneAnswer::Failed("llListen arrived without its item or its part".into());
        };
        // The region has let this item go and its unload has not run yet
        // (Q841), so the pin's `AddSavedListen` answers 0 under its `IsOurs()`
        // guard (`LSLSystemAPI.cs` 5344 at Pin10 `7dbaf74dd6`) and so does this
        // door.
        if self.item_is_retired(item) {
            return SceneAnswer::Value(SceneValue::Int(0));
        }
        let key = Self::scene_listen_key(id).unwrap_or_default();
        SceneAnswer::Value(SceneValue::Int(self.listens.add(
            item,
            host,
            *channel,
            &String::from_utf8_lossy(name),
            key,
            &String::from_utf8_lossy(msg),
        )))
    }

    /// Whether the region has let `item` go and its unload has not run yet
    /// (Q841): the mark `frame/script_ends.rs`'s drain sets before it releases
    /// anything, read here from the script thread's own shared cell.
    ///
    /// This is the pin's `IsOurs()` (`LSLSystemAPI.cs` 605 at Pin10
    /// `7dbaf74dd6`), the guard `AddSavedListen` takes before it registers
    /// (5344) and every set-up the core keeps under the item's id takes through
    /// `WhileOurs` (586-599). Without it a script that removed its own item and
    /// then called a listen door on the surviving prim registered a listen after
    /// the drain had already forgotten the item's, and `end_session` never
    /// revisits a registration, so it outlived its session. Both doors that
    /// register go through here, and each takes the guard where the pin takes
    /// it — after the arguments the pin validates first, because a refused
    /// argument answers before `AddSavedListen` is reached (14059-14063).
    fn item_is_retired(&self, item: Uuid) -> bool {
        self.script_runtime
            .as_ref()
            .is_some_and(|runtime| runtime.has_let_go(item))
    }

    /// `llListenControl` (Q366): the pin's whole body is one line
    /// (`LSLSystemAPI.cs` 5355) — `m_ScriptEngine.ListenManager?.SetActive(m_itemID,
    /// number, active != 0)` — so the switch reads `!= 0` and every value but
    /// zero switches on. A handle the script does not hold is a no-op, as the
    /// pin's `TryGetValue` pair is (`PhloxListenManager.cs` 378-390).
    pub(super) fn scene_listen_control(&mut self, call: &SceneCall) -> SceneAnswer {
        let (Some(item), Some(handle), Some(active)) =
            (call.item, call.args.ints.first(), call.args.ints.get(1))
        else {
            return SceneAnswer::Failed(
                "llListenControl arrived without its item or its handle".into(),
            );
        };
        self.listens.set_active(item, *handle, *active != 0);
        SceneAnswer::Value(SceneValue::Void)
    }

    /// `llListenRemove` (Q366): the pin's body at `LSLSystemAPI.cs`
    /// 5356-5360 drops the registration and the script's saved record. The
    /// record is P4.13c (Q249); the registration leaves the manager here, and
    /// the handle is free for the script's next registration
    /// (`PhloxListenManager.cs` 272-276). A handle the script does not hold is
    /// a no-op (402-413).
    pub(super) fn scene_listen_remove(&mut self, call: &SceneCall) -> SceneAnswer {
        let (Some(item), Some(handle)) = (call.item, call.args.ints.first()) else {
            return SceneAnswer::Failed(
                "llListenRemove arrived without its item or its handle".into(),
            );
        };
        self.listens.remove(item, *handle);
        SceneAnswer::Value(SceneValue::Void)
    }

    /// The listen release a script end asks for (Q366's review FIX): the pin's
    /// `PhloxListenManager.Remove(UUID)` (`PhloxListenManager.cs` 415–423) for a
    /// reset, a fresh start and a state change, and `Forget` (429–439) for the
    /// unload, which also frees the item's listen-rate record. The drive reaches
    /// it through [`SceneBridge::release_listens`]
    /// (`ferroan_scripting::SceneBridge`), and the frame's request loop runs it
    /// here so the registrations leave on the thread that owns them (D39) before
    /// the drive's next slice arms the fresh state's own.
    ///
    /// A stop is not one of the ends and neither is a kill or a fault:
    /// `OnScriptStopped` (`LSLSystemAPI.cs` 720–725) leaves the listens
    /// registered, "a stopped script's chat is dropped by the scheduler", and
    /// `TerminateWithError` releases nothing, so the four session-close paths on
    /// the script thread ask for no release. `None` is the pin's null item and
    /// releases nothing, as `RemoveAllOf`'s empty-map guard is
    /// (`PhloxListenManager.cs` 369–374).
    ///
    /// The release also drops the script's open Q485 requests: the pin's
    /// `ReleaseScriptResources` clears `m_PendingDataserver` beside the listens
    /// (`LSLSystemAPI.cs` 813), so a reset or a state change leaves the owed
    /// answers unowed and an answer that lands for one finds its asker skipped
    /// by the fan-out while the prim's other scripts still hear it marked
    /// (19538-19546). The pin also clears on a stop (723) and a crossing hold
    /// (739); Ferroan's drive runs no hook on either end — a held session's
    /// stop drops its listens the same way — and `docs/found/Q485.md` records
    /// the two ends the pin clears that this hook does not reach.
    pub(super) fn scene_listen_release(&mut self, item: Option<Uuid>, forget: bool) {
        let Some(item) = item else {
            return;
        };
        if forget {
            self.listens.forget(item);
        } else {
            self.listens.remove_all(item);
        }
        self.open_agent_drop_item(item);
    }

    /// `osListenRegex` (Q366): the pin's body at `LSLSystemAPI.cs`
    /// 14056-14064, in its own order. The gate runs first — the marker carries
    /// no `gate` key, so the generated arm runs the master switch in front of
    /// the count check, and [`Self::scene_gate`] runs the threat test here as
    /// [`Self::scene_gated`] runs it for a body that takes `&self`, because
    /// this one writes the region's manager and the borrow of a `scene_gated`
    /// closure would not allow it; a denied call stops the script with the
    /// pin's thrown text (D181). Then the refusals: a null host answers -1
    /// (14059), a key that does not parse answers -1 with no shout (14060),
    /// and each pattern its bitfield names answers -1 beside the fixed sentence
    /// when it throws (14061-14062). The registration is `Add` with the
    /// bitfield (14063), and the pin reaches it only while the item is still
    /// the region's own: `AddSavedListen`'s `IsOurs()` guard (5344) answers 0
    /// for a released one, which is [`Self::item_is_retired`] and Q841's mark.
    pub(super) fn scene_os_listen_regex(&mut self, call: &SceneCall) -> SceneAnswer {
        match self.scene_gate(ThreatLevel::Low, "osListenRegex") {
            Ok(()) => self.scene_os_listen_regex_body(call),
            Err(text) => SceneAnswer::Failed(text.into()),
        }
    }

    /// The body of `osListenRegex` behind its gate (Q366). The two shouts are
    /// the pin's `ShoutError` beside a `return -1` (`LSLSystemAPI.cs` 658-663,
    /// 14061-14062), and [`SceneAnswer::ValueDelayed`] carries each with the
    /// answer: `sleep_ms` is zero because the pin's plain `ShoutError` runs no
    /// `ChatSleep` (658-663, where `ScriptShoutError` 269-273 does), and the
    /// text is cut and prefixed by [`script_error_shout`] the way every other
    /// DEBUG_CHANNEL refusal on this frame is. The shim speaks it inside the
    /// call before the result pushes, so the line lands on the drive's outbox
    /// and the script runs on either way.
    fn scene_os_listen_regex_body(&mut self, call: &SceneCall) -> SceneAnswer {
        let (Some(channel), Some(name), Some(id), Some(msg), Some(bits)) = (
            call.args.ints.first(),
            call.args.texts.first(),
            call.args.texts.get(1),
            call.args.texts.get(2),
            call.args.ints.get(1),
        ) else {
            return SceneAnswer::Failed("osListenRegex arrived without its arguments".into());
        };
        // The two halves are not one case. 14059 refuses a null host with a
        // kept -1 and no shout, and the script runs on, so that half answers
        // the -1 and nothing else. A missing item has no pin analogue — every
        // script the pin runs has an item id (Q443) — and `Add` keys the
        // manager's per-item map by it, so that half is the internal mismatch
        // the remote-data handlers refuse rather than a kept -1.
        let Some(item) = call.item else {
            return SceneAnswer::Failed("osListenRegex arrived without its item".into());
        };
        let Some(host) = self.scene_listen_host(call) else {
            return SceneAnswer::Value(SceneValue::Int(-1));
        };
        // 14060: a key that does not parse answers -1 with no shout.
        let Some(key) = Self::scene_listen_key(id) else {
            return SceneAnswer::Value(SceneValue::Int(-1));
        };
        let name = String::from_utf8_lossy(name);
        let msg = String::from_utf8_lossy(msg);
        // 14061-14062: each pattern its bitfield names, in the body's order.
        // The sentences carry no engine message (D131 section 10 item 10).
        let mut name_regex = None;
        if bits & OS_LISTEN_REGEX_NAME != 0 {
            match Self::scene_listen_pattern(&name) {
                Ok(prepared) => name_regex = Some(prepared),
                Err(ListenPattern::Bound(text)) => {
                    return SceneAnswer::Failed(text.into());
                }
                Err(ListenPattern::Invalid) => {
                    return SceneAnswer::ValueDelayed {
                        value: SceneValue::Int(-1),
                        sleep_ms: 0,
                        shout: Some(script_error_shout("Name regex is invalid.")),
                    };
                }
            }
        }
        let mut msg_regex = None;
        if bits & OS_LISTEN_REGEX_MESSAGE != 0 {
            match Self::scene_listen_pattern(&msg) {
                Ok(prepared) => msg_regex = Some(prepared),
                Err(ListenPattern::Bound(text)) => {
                    return SceneAnswer::Failed(text.into());
                }
                Err(ListenPattern::Invalid) => {
                    return SceneAnswer::ValueDelayed {
                        value: SceneValue::Int(-1),
                        sleep_ms: 0,
                        shout: Some(script_error_shout("Message regex is invalid.")),
                    };
                }
            }
        }
        // The region has let this item go and its unload has not run yet
        // (Q841), and the pin reaches that answer only here: `osListenRegex`
        // validates the host, the key and both patterns first (14059-14062 at
        // Pin10 `7dbaf74dd6`) and only then calls the shared registration path
        // at 14063, whose `IsOurs()` guard (5344) answers 0 for a released
        // item. So the check sits after the validations above and not before
        // them — a retired item whose pattern does not compile still gets the
        // pin's shout and -1 — and before the registration, which is the one
        // thing a retired item must not add: the frame released the item's
        // listens at `frame/script_ends.rs` before the post, so a registration
        // landing here would outlive the session `end_session` never revisits.
        if self.item_is_retired(item) {
            return SceneAnswer::Value(SceneValue::Int(0));
        }
        SceneAnswer::Value(SceneValue::Int(self.listens.add_regex(
            item, host, *channel, &name, key, &msg, *bits, name_regex, msg_regex,
        )))
    }

    // ── The delivery every chat runs through (Q836, P4.F3.3a) ────────────────

    /// One chat line the region raised, run through the region's one
    /// registration store (Q836).
    ///
    /// This is the single owner the pin has. `PhloxEngine` subscribes three
    /// events and all three reach the one `ListenManager.DeliverChat`
    /// (`PhloxEngine.cs` 1042-1072 at Pin10): `OnChatFromWorld`, which is what
    /// `Scene.SimChat` raises and so what a script's own chat is;
    /// `OnChatFromClient`, an avatar's words, with a nil destination; and
    /// `OnChatBroadcast`, a region module's line, with the chat's own
    /// destination. Ferroan's counterpart of all three is this frame thread,
    /// because the manager is scene state (D39) and the two resolvers below
    /// read the scene: a delivery anywhere else would have to copy the
    /// registrations across, and two stores that must be kept in step are not
    /// an answer.
    ///
    /// The match runs here and only the event crosses a thread.
    /// [`ScriptThread::post_listen`](ferroan_scripting::ScriptThread::post_listen)
    /// never waits, so the frame posts and returns; a full command queue is
    /// the thread's own readout and the line is dropped, as the pin's
    /// scheduler drops an event for a script that is gone.
    pub(super) fn deliver_listens(&mut self, chat: &Chat<'_>) {
        // The two resolvers borrow the scene's own halves, so the manager's
        // mutable borrow and theirs are disjoint fields and not one `&self`.
        let objects = &self.objects;
        let presences = &self.presences;
        let mut sink = ScriptThreadListenSink {
            thread: self.script_clock.thread.as_ref(),
        };
        self.listens.deliver_chat(
            chat,
            &|key| chat_position(objects, presences, key),
            &|key| chat_host(objects, presences, key),
            &mut sink,
        );
    }

    /// One computed [`ScriptChat`], the form every frame-side chat line takes
    /// before it reaches the sink (Q364) and the form this delivery reads
    /// (Q836). The kind is the pin's `ChatTypeEnum`, so `CHAT_OWNER` reaches
    /// the manager's own `default: return` arm
    /// (`PhloxListenManager.cs` 508 at Pin10) and no listen hears an owner
    /// say — the pin's arm and not a special case here.
    pub(super) fn deliver_script_chat(&mut self, chat: &ScriptChat) {
        let line = Chat {
            kind: chat.kind,
            channel: chat.channel,
            speaker_name: &chat.name,
            speaker_key: chat.speaker,
            message: &chat.message,
            speaker_position: chat.position,
            destination: chat.destination,
        };
        self.deliver_listens(&line);
    }

    /// One `ChatFromViewer` line: an avatar's words, raised for the listens
    /// before the avatars are served, as the pin raises them
    /// (`ChatModule.cs` 160-187 at Pin10, the trigger at 164 ahead of the
    /// channel return at 167 and the fan-out at 185). The speaker is an
    /// avatar, so the position is read off its presence and not off the line:
    /// the pin's `HandleChatFromViewer` reads `c.SceneAgent.AbsolutePosition`
    /// when it builds the message (`LLClientView.cs` 9078 at Pin10) and
    /// `DeliverChat` re-reads the speaker's for a ranged chat anyway
    /// (`PhloxListenManager.cs` 511-521).
    ///
    /// An avatar the scene holds no presence for hears nothing and is heard
    /// nowhere, and the pin splits that case the other way: its avatars are
    /// refused once the seat is gone (`ChatModule.DeliverChatToAvatars`
    /// 224-226 at Pin10), while its listens are served, because the line
    /// already carries the position of the scene agent it was raised for
    /// (`LLClientView.cs` 9078) and `DeliverChat` overwrites the speaker's
    /// position only when a part or a presence resolves
    /// (`PhloxListenManager.cs` 511-521). Ferroan's presence is that agent, so
    /// a line from one the region has already removed is a line with no
    /// speaker, and this side refuses it fail-closed.
    pub(super) fn deliver_viewer_chat(&mut self, chat: &ViewerChat) {
        let Some(position) = chat_position(&self.objects, &self.presences, chat.speaker) else {
            return;
        };
        let line = Chat {
            kind: chat.kind,
            channel: chat.channel,
            speaker_name: &chat.name,
            speaker_key: chat.speaker,
            message: &chat.message,
            speaker_position: position,
            // `DeliverSceneChat(chat, UUID.Zero)` (PhloxEngine.cs 1048): an
            // avatar's line is never addressed, so no listen is filtered by a
            // destination and the chain runs the range test alone.
            destination: Uuid::nil(),
        };
        self.deliver_listens(&line);
    }

    /// One line the region raised for itself — an NPC's words (Q836) — through
    /// the same store. The pin's `NPCAvatar.SendOnChatFromClient` raises
    /// `OnChatFromClient` (`NPCAvatar.cs` 255–278 at Pin10), which
    /// `ChatModule.OnChatFromClient` gives the script engine first and the
    /// avatars after (160–187), so the line is an avatar's words carrying the
    /// NPC's own name and agent id, unaddressed, with the range its
    /// `ChatTypeEnum` carries. `ChatTypeEnum.Broadcast` reaches no listen, as
    /// the manager's own `default: return` arm does
    /// (`PhloxListenManager.cs` 508).
    ///
    /// No production path opens the five doors that raise this line yet, so
    /// this is the owner's half of a delivery whose caller half
    /// (`ferroan_client::deliver_npc_chat`) serves the viewers only.
    pub(super) fn deliver_npc_chat(&mut self, chat: &crate::npc::NpcChat) {
        let line = Chat {
            kind: chat.kind.chat_type(),
            channel: chat.channel,
            speaker_name: &chat.name,
            speaker_key: chat.agent,
            message: &chat.message,
            speaker_position: chat.position,
            destination: Uuid::nil(),
        };
        self.deliver_listens(&line);
    }
}

/// Where a key speaks and listens from (Q836), as the pin's `ChatPosition`
/// does (`PhloxListenManager.cs` 599-608 at Pin10): a worn part's avatar's
/// position, the part's own absolute position, or an avatar's own position,
/// and `None` for a key the scene does not know — which the chain answers by
/// hearing nothing ranged, the pin's `continue` at 553.
///
/// The worn case is the one [D-Q364-chat-resolver-poses](../../../docs/decisions/D-Q364-chat-resolver-poses.md)
/// reserved: a seated avatar's pose answers none of the ranged listens, and an
/// attachment's own position is its attach-point offset. Ferroan's group-side
/// registry carries no wearer (Q571a), so the attachment's avatar is read off
/// the presence-side lists the way [`Scene::wearer_of`] reads it, and the
/// group's own `IsAttachment` flag — which answers for an admitted group a
/// presence query cannot see — is [`StoredScene::is_attachment`].
fn chat_position(
    objects: &StoredScene,
    presences: &HashMap<Uuid, Avatar>,
    key: Uuid,
) -> Option<[f32; 3]> {
    if let Some((position, _, _)) = objects.speaker(key) {
        // The group flag resolves a member to its root, and the wearer is
        // held under that root, so a link member of a worn group answers the
        // avatar's position the way the pin's does.
        if let Some(local) = objects.local_of_uuid(key)
            && objects.is_attachment(local)
        {
            let root = objects.root_local(local).unwrap_or(local);
            if let Some(wearer) = worn_by(presences, root)
                && let Some(avatar) = presences.get(&wearer)
            {
                return Some(avatar.pose.position);
            }
        }
        return Some(position);
    }
    presences.get(&key).map(|avatar| avatar.pose.position)
}

/// What a key's listen host is (Q836), as the pin resolves it per delivery
/// (`PhloxListenManager.cs` 544-556 at Pin10): `GetSceneObjectPart` first and
/// `GetScenePresence` for a key that is no part, so a bot-listen's host is
/// heard only when the destination is that very avatar. The part's two facts
/// are the group's `IsAttachment` and its `OwnerID`, which the pin's
/// `DestIdMatches` reads (589-596); a key that is neither is not heard, the
/// pin's `continue` at 553.
fn chat_host(
    objects: &StoredScene,
    presences: &HashMap<Uuid, Avatar>,
    key: Uuid,
) -> Option<ListenHost> {
    if let Some((_, _, owner)) = objects.speaker(key) {
        return Some(ListenHost::Part {
            attachment: objects
                .local_of_uuid(key)
                .is_some_and(|local| objects.is_attachment(local)),
            owner,
        });
    }
    presences.contains_key(&key).then_some(ListenHost::Agent)
}

/// The presence wearing `root`, from the presence-side lists.
fn worn_by(presences: &HashMap<Uuid, Avatar>, root: u32) -> Option<Uuid> {
    presences
        .iter()
        .find(|(_, avatar)| avatar.attachments.holds(root))
        .map(|(agent, _)| *agent)
}

/// The sink the frame's delivery posts matched listens through (Q836): the
/// pin's `PostListenEvent` → `m_Scheduler.PostEvent`
/// (`PhloxListenManager.cs` 751-789 at Pin10), which queues the four arguments
/// for the listening script and never blocks the caller.
struct ScriptThreadListenSink<'a> {
    /// The region's script thread, or `None` before the region started one.
    thread: Option<&'a Arc<ScriptThread>>,
}

impl ListenSink for ScriptThreadListenSink<'_> {
    fn post(&mut self, event: ListenEvent) {
        let Some(thread) = self.thread else {
            // The pin's null scheduler answers false before the queue
            // (`PhloxEngine.cs` 1779 at Pin10); a region whose script thread
            // never started delivers to nobody.
            return;
        };
        // The event's key argument is the speaker's key as the manager
        // rendered it, and the post carries the engine's own sixteen bytes.
        let key = Uuid::parse_str(&event.key).map_or([0u8; 16], |key| *key.as_bytes());
        if let Err(error) = thread.post_listen(
            event.item,
            event.channel,
            event.name.as_bytes(),
            key,
            event.message.as_bytes(),
        ) {
            log::warn!("ferroan-scene: a listen event did not reach the script thread: {error}");
        }
    }
}
