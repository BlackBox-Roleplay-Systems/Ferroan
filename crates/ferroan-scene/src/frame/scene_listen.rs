// Copyright (c) 2026 Ferroan contributors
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
use ferroan_scripting::{OS_LISTEN_REGEX_MESSAGE, OS_LISTEN_REGEX_NAME, uuid_try_parse};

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
    /// bitfield (14063).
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
        SceneAnswer::Value(SceneValue::Int(self.listens.add_regex(
            item, host, *channel, &name, key, &msg, *bits, name_regex, msg_regex,
        )))
    }
}
