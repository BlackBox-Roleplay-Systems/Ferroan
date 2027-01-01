// Copyright (c) 2026 Legion Builds
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Also cited, under its own notice (BSD-3-Clause (Halcyon)):
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs.
// Also cited, under its own notice (BSD-3-Clause (OpenSimulator)):
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs.
// Also cited, under its own notice (Apache-2.0):
//   Source/InWorldz.Phlox/Types/LSLList.cs,
//   Source/InWorldz.Phlox/Util/Encoding.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/Phlox.ScriptEngine/SlConst.cs
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//   Source/InWorldz.Phlox/Types/LSLList.cs
//   Source/InWorldz.Phlox/Util/LslConvert.cs
//   Source/InWorldz.Phlox/Util/Encoding.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q483's agent-information bindings: the six scene handlers of P4.G9.9 —
//! `llGetAgentInfo`, `llGetAgentSize`, `llGetAgentLanguage`,
//! `llGetAgentList`, `llIsFriend` and `llGetVisualParams` — with their
//! constants and the visual-parameter index conversion, in their own child
//! module per the busy-file rule: `frame.rs` carries the `mod` line and the
//! six dispatch arms, and every body is here, as the Q795c split asks and
//! Q490's and Q495's rows did before it. The banner and the comment under it
//! came with the group from `frame.rs`; a method this row edits lands here
//! and not in `frame.rs`, and a merge that changes one lands here too.
//!
//! The pin's bodies are `LSLSystemAPI.cs` at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, cited per handler below; the
//! review's FIX — the three readers answering a presence whose movement has
//! not completed as the frame's `is_child()` — and the row's measurements
//! are `docs/found/Q483.md`'s.

use super::*;
use crate::animation::Movement;

impl Scene {
    // ── The Q483 agent-information bindings ────────────────────────────────
    //
    // The pin's bodies are `LSLSystemAPI.cs` 4188-4251
    // (`llGetAgentInfo`), 4252-4259 (`llGetAgentLanguage`), 4261-4268
    // (`llGetAgentSize`), 4287-4294 (`llIsFriend`), 5048-5066
    // (`llGetVisualParams`), 11657-11672 (`llGetAgentList`) and 11680-11704
    // (`AgentListScope`) at Pin10 7dbaf74dd6, the flag values at
    // `SlConst.cs` 22-35 with the body's own three inline consts at 4215,
    // and the list scopes at `SlConst.cs` 28-30.
    //
    // Two of the pin's control-flag tests are stale literals that disagree
    // with the enum their own comments name (4208-4210): 0x00400000 beside a
    // comment claiming `AGENT_CONTROL_AWAY` and 0x00020000 beside one
    // claiming `AGENT_CONTROL_MOUSELOOK`. The measurement of the pin's own
    // OpenMetaverse package (UtopiaSkye.OpenMetaverse 1.2.9, its
    // `Directory.Build.props`) puts AWAY at 0x08000000 and MOUSELOOK at
    // 0x00040000, with 0x00400000 `NUDGE_LEFT_NEG` and 0x00020000
    // `SIT_ON_GROUND`. The handlers read the pin's literals so the same
    // control word answers the same flags on both sides; a viewer's real
    // away and mouselook words do not raise those two flags on the pin, and
    // its ground-sit word does raise the pin's mouselook flag.
    // `docs/found/Q483.md` records the measurement and
    // [TB358](../../../../../docs/tranquillity-bugs/tb358-the-two-tests-read-stale-literals.md)
    // the divergence.
    //
    // Flags with no Ferroan source stay unraised, and the found-note records
    // each: `AGENT_SCRIPTED` (the pin's inner test is
    // `HasScriptedAttachments`, 4204-4205, and Ferroan's attachment list
    // carries no scripted flag), and `AGENT_AWAY` / `AGENT_MOUSELOOK` through
    // a viewer's real control word (0x00020000 is Ferroan's ground-sit bit —
    // the recording's ground-sit case reconciles at 24, sitting plus the
    // pin's mouselook literal — and 0x00400000 is a nudge bit its motion path
    // reads as held left-right intent).
    //
    // `llIsFriend` is the stage-2 plan's module rule
    // (PHASE4-FUNCTIONS-STAGE2.md 59): the pin's body answers 0 when the
    // region holds no `IFriendsModule`, Ferroan registers none, so every path
    // answers 0 until a Phase 5 row supplies the module. The recording holds
    // both stances — the pin's harness with a bare `FriendsModule` registered
    // and without — as two sections whose lines are identical, the harness
    // never priming the friend cache.

    /// The `llGetAgentInfo` flags (`SlConst.cs` 22-35 at Pin10, plus the
    /// body's three inline consts, `LSLSystemAPI.cs` 4215).
    const AGENT_FLYING: i32 = 1;
    const AGENT_ATTACHMENTS: i32 = 2;
    /// Never raised: Ferroan's attachment list carries no scripted flag, and
    /// the section comment above records the missing source.
    #[allow(dead_code)]
    const AGENT_SCRIPTED: i32 = 4;
    const AGENT_MOUSELOOK: i32 = 8;
    const AGENT_SITTING: i32 = 16;
    const AGENT_ON_OBJECT: i32 = 32;
    const AGENT_AWAY: i32 = 64;
    const AGENT_WALKING: i32 = 128;
    const AGENT_IN_AIR: i32 = 256;
    const AGENT_TYPING: i32 = 0x200;
    const AGENT_CROUCHING: i32 = 0x400;
    const AGENT_BUSY: i32 = 0x800;
    const AGENT_ALWAYS_RUN: i32 = 4096;

    /// The two control bits the pin's stale literals test (4208-4210), read
    /// as the pin reads them; the section comment above records the enum they
    /// disagree with.
    const CTRL_LITERAL_AWAY: u32 = 0x00400000;
    const CTRL_LITERAL_MOUSELOOK: u32 = 0x00020000;

    /// `OpenMetaverse.AgentState.Typing`, measured at 4 against the pin's own
    /// package; the pin's `ScenePresence.State` carries the viewer's state
    /// byte (`ScenePresence.cs` 759) and the body tests it at 4216.
    const AGENT_STATE_TYPING: u8 = 4;

    /// The `llGetAgentList` scopes and the OpenSim-only flag (`SlConst.cs`
    /// 28-30; the flag's "OpenSim's flag, not an SL constant" comment is the
    /// pin's own, `LSLSystemAPI.cs` 11682).
    pub(super) const AGENT_LIST_PARCEL: i32 = 1;
    pub(super) const AGENT_LIST_PARCEL_OWNER: i32 = 2;
    pub(super) const AGENT_LIST_REGION: i32 = 4;
    pub(super) const AGENT_LIST_EXCLUDENPC: i32 = 0x4000000;
    /// SL's maximum: the pin breaks after the add that reaches it (11668).
    const AGENT_LIST_CAP: usize = 100;

    /// The fixed footprint of `llGetAgentSize` (4267); the height is the
    /// look's own, defaulting to [`Self::AVATAR_HEIGHT_FALLBACK`] as the
    /// pin's `Appearance?.AvatarHeight ?? 1.8f` does.
    const AGENT_SIZE_X: f32 = 0.45;
    const AGENT_SIZE_Y: f32 = 0.6;

    /// `llGetAgentInfo` (Q483): the pin's body `LSLSystemAPI.cs`
    /// 4188-4251 at Pin10. A key that does not parse, a presence the region
    /// does not hold, or one whose movement has not completed answers 0: the
    /// pin's `IsChildAgent` runs from the presence's constructor
    /// (`ScenePresence.cs` 1185) to `MakeRootAgent` (1484), which
    /// `CompleteMovement` runs, so the test is the frame's `is_child()` —
    /// the child flag, or no actor yet (a login pose and a hop completion
    /// both hold it until the arrival samples). Otherwise the flags assemble
    /// in the pin's order: always-run, attachments, the two stale
    /// control bits, typing from the viewer's state byte, the animator's BUSY
    /// and movement animations, the ground-sit implicit default and the
    /// object seat for sitting, and flying or in-air only when not sitting.
    pub(super) fn scene_get_agent_info(&self, call: &SceneCall) -> SceneAnswer {
        let absent = SceneAnswer::Value(SceneValue::Int(0));
        let Some(key) = call.args.texts.first() else {
            return SceneAnswer::Failed("llGetAgentInfo arrived without its key".into());
        };
        let Ok(text) = std::str::from_utf8(key) else {
            return absent;
        };
        // The pin's `UUID.TryParse` is the grammar [`crate::omv_uuid`] ports
        // (`objects.rs` 1270): dashed or compact hex with ASCII space
        // padding, and nil for what it refuses. An unparsable key answers no
        // presence, and the zero key's `GetScenePresence` is null too — the
        // same 0 the pin answers for both.
        let id = crate::omv_uuid(text);
        let Some(avatar) = self.presences.get(&id) else {
            return absent;
        };
        // The pin's `IsChildAgent` gate (4192): the whole interval from the
        // constructor (1185) to `CompleteMovement`'s `MakeRootAgent` (1484),
        // which the frame models as `is_child()` — the child flag, or no
        // actor yet — not the neighbour flag alone (the review at
        // `98fae62afb`'s FIX).
        if avatar.body.is_child() {
            return absent;
        }
        let motion = avatar.body.view();
        let animator = avatar.body.animator();
        let mut flags = 0;
        // `AGENT_ALWAYS_RUN` has a Ferroan source and no recorded
        // case on either side: the pin's harness runs BasicPhysics,
        // whose actor refuses the request, so a seated case would
        // answer 0 on the pin and 4096 here and break the recording's
        // pass rule. The replay's header and `docs/found/Q483.md`
        // record the gap; the arm is code-parity only.
        if motion.always_run {
            flags |= Self::AGENT_ALWAYS_RUN;
        }
        // `ScenePresence.HasAttachments` is `m_attachments.Count > 0`
        // (`ScenePresence.cs` 5912-5915), and the pin's inner scripted test
        // has no Ferroan source: the section comment above records it.
        if avatar.attachments.count() > 0 {
            flags |= Self::AGENT_ATTACHMENTS;
        }
        if motion.control_flags & Self::CTRL_LITERAL_AWAY != 0 {
            flags |= Self::AGENT_AWAY;
        }
        if motion.control_flags & Self::CTRL_LITERAL_MOUSELOOK != 0 {
            flags |= Self::AGENT_MOUSELOOK;
        }
        if motion.state & Self::AGENT_STATE_TYPING != 0 {
            flags |= Self::AGENT_TYPING;
        }
        // The pin guards the animator section on `sp.Animator != null`
        // (4217); a Ferroan presence always carries one.
        if let Some(busy) = get_default_animation("BUSY")
            && animator.animations().has(busy)
        {
            flags |= Self::AGENT_BUSY;
        }
        // The pin reads the movement animation's name (4221) and compares it
        // exactly: "CROUCH" alone raises crouching (4222), and the walking set
        // is the pin's own `"WALK" || "CROUCHWALK" || "RUN"` (4223) — RUN is
        // the pin's member of the set, not this port's addition.
        // [`Movement::name`] answers the pin's strings, and matching the enum
        // is the port.
        let movement = animator.current();
        if matches!(movement, Movement::Crouch) {
            flags |= Self::AGENT_CROUCHING;
        }
        if matches!(
            movement,
            Movement::Walk | Movement::Run | Movement::CrouchWalk
        ) {
            flags |= Self::AGENT_WALKING;
        }
        // The ground sit: the implicit default animation is the pin's
        // `SIT_GROUND_CONSTRAINED` (4224-4226), with the pin's own guard that
        // the table holds the id.
        if let Some(ground_sit) = get_default_animation("SIT_GROUND_CONSTRAINED")
            && animator.animations().implicit_default().animation == ground_sit
        {
            flags |= Self::AGENT_SITTING;
        }
        // Sitting on an object: the pin's `ParentPart != null` (4230-4234)
        // is Ferroan's seat (Q198a, Q629).
        if avatar.seat.is_some() {
            flags |= Self::AGENT_ON_OBJECT;
            flags |= Self::AGENT_SITTING;
        }
        // Flying and in-air, only when not sitting (4237-4248). The in-air
        // arm reads the actor the way the pin's `IsColliding` does
        // (`ScenePresence.cs` 338-343): a present actor that is not touching
        // the ground.
        if flags & Self::AGENT_SITTING == 0 {
            if avatar.body.flying() {
                flags |= Self::AGENT_FLYING | Self::AGENT_IN_AIR;
            } else if flags & (Self::AGENT_WALKING | Self::AGENT_CROUCHING) == 0
                && avatar.body.has_actor()
                && !avatar.body.is_colliding()
            {
                flags |= Self::AGENT_IN_AIR;
            }
        }
        SceneAnswer::Value(SceneValue::Int(flags))
    }

    /// `llGetAgentSize` (Q483): the pin's body `LSLSystemAPI.cs` 4261-4268 —
    /// a key that does not parse, a presence the region does not hold, or one
    /// whose movement has not completed answers `Vector3.Zero` (the pin's
    /// `IsChildAgent` gate, 4265, the frame's `is_child()` as in
    /// [`Self::scene_get_agent_info`]), and otherwise the fixed footprint
    /// with the look's height, defaulting to
    /// [`Self::AVATAR_HEIGHT_FALLBACK`] as the pin's
    /// `Appearance?.AvatarHeight ?? 1.8f` does.
    pub(super) fn scene_get_agent_size(&self, call: &SceneCall) -> SceneAnswer {
        let zero = SceneAnswer::Value(SceneValue::Vector([0.0; 3]));
        let Some(key) = call.args.texts.first() else {
            return SceneAnswer::Failed("llGetAgentSize arrived without its key".into());
        };
        let Ok(text) = std::str::from_utf8(key) else {
            return zero;
        };
        let id = crate::omv_uuid(text);
        let Some(avatar) = self.presences.get(&id) else {
            return zero;
        };
        // The pin's `IsChildAgent` gate (4265): the interval the frame models
        // as `is_child()`, as in [`Self::scene_get_agent_info`].
        if avatar.body.is_child() {
            return zero;
        }
        let height = self
            .presence_look(id)
            .map_or(Self::AVATAR_HEIGHT_FALLBACK, |look| look.height);
        SceneAnswer::Value(SceneValue::Vector([
            Self::AGENT_SIZE_X,
            Self::AGENT_SIZE_Y,
            height,
        ]))
    }

    /// `llGetAgentLanguage` (Q483): the pin's body `LSLSystemAPI.cs`
    /// 4252-4259 answers `string.Empty` on every path — the parse refusal,
    /// the absent and child presences, and the success path itself, whose
    /// comment reads "This tree doesn't expose AgentPreferences — return
    /// empty (caller must handle)". Ferroan carries no agent preferences
    /// either, so the empty text is the answer and the key needs no read
    /// past its presence.
    pub(super) fn scene_get_agent_language(&self, call: &SceneCall) -> SceneAnswer {
        if call.args.texts.is_empty() {
            return SceneAnswer::Failed("llGetAgentLanguage arrived without its key".into());
        }
        SceneAnswer::Value(SceneValue::Text(Vec::new()))
    }

    /// `llGetAgentList` (Q483): the pin's body `LSLSystemAPI.cs` 11657-11672
    /// with `AgentListScope` 11680-11704. A scope the pin does not know
    /// answers the one-element list holding the text `INVALID_SCOPE`;
    /// otherwise each presence the scope keeps answers its UUID text — a god
    /// presence answering the zero UUID in its own place (11668) — child and
    /// deleted presences filtered (11697; the pin's `IsChildAgent` covers the
    /// whole interval from the constructor, 1185, to `MakeRootAgent`, 1484,
    /// which the frame models as `is_child()` as in
    /// [`Self::scene_get_agent_info`]), NPCs filtered under the flag, the
    /// parcel scopes comparing the land under the calling part's root
    /// (11690-11694) against the land under each presence, and the list
    /// capped at 100 entries after the add (11668).
    ///
    /// The walk order is Ferroan's own choice: the pin walks its presence
    /// dictionary in insertion order, and Ferroan's map carries no arrival
    /// sequence, so this handler sorts by agent id — deterministic, and equal
    /// to the pin's by construction in the recording, which seats its
    /// presences in ascending id order. `docs/found/Q483.md` records the
    /// divergence a live region with out-of-order arrivals would show.
    pub(super) fn scene_get_agent_list(&self, call: &SceneCall) -> SceneAnswer {
        let Some(scope) = call.args.ints.first() else {
            return SceneAnswer::Failed("llGetAgentList arrived without its scope".into());
        };
        // The options list is the pin's second argument (11657), which the
        // body never reads; the trampoline reads it so the dispatch's counts
        // match the marker's, and this handler drops it.
        let invalid = || {
            SceneAnswer::Value(SceneValue::List(vec![ListValue::Text(
                b"INVALID_SCOPE".to_vec(),
            )]))
        };
        let no_npc = scope & Self::AGENT_LIST_EXCLUDENPC != 0;
        let scope = scope & !Self::AGENT_LIST_EXCLUDENPC;
        if scope != Self::AGENT_LIST_REGION
            && scope != Self::AGENT_LIST_PARCEL
            && scope != Self::AGENT_LIST_PARCEL_OWNER
        {
            return invalid();
        }
        // The parcel scopes' reference land: the root's world position is the
        // pin's `m_host.ParentGroup.RootPart.GetWorldPosition()`, and a root
        // over no land keeps the pin's `UUID.Zero` id, which no stored
        // parcel's own id equals.
        let mut land_id = Uuid::nil();
        if scope != Self::AGENT_LIST_REGION
            && let Some(local_id) = self.scene_owner_local(&call.owner)
            && let Some((_part, root)) = self.objects.parts_of(local_id)
            && let Some(parcel) = self
                .parcels
                .as_ref()
                .and_then(|map| map.at_metres(root.group_position[0], root.group_position[1]))
        {
            land_id = if scope == Self::AGENT_LIST_PARCEL_OWNER {
                parcel.owner
            } else {
                parcel.id
            };
        }
        let mut agents: Vec<Uuid> = self.presences.keys().copied().collect();
        agents.sort();
        let mut out: Vec<ListValue> = Vec::new();
        for agent in agents {
            let Some(avatar) = self.presences.get(&agent) else {
                continue;
            };
            // The pin's deleted-presence filter has no counterpart: the
            // frame's map drops a presence when it dies. The child filter
            // (11697) is the pin's `IsChildAgent` over the whole interval
            // from the constructor (1185) to `MakeRootAgent` (1484) — the
            // frame's `is_child()`, as in [`Self::scene_get_agent_info`].
            if avatar.body.is_child() {
                continue;
            }
            if no_npc && avatar.presence == crate::npc::PresenceType::Npc {
                continue;
            }
            if scope != Self::AGENT_LIST_REGION {
                // The land under the presence, the pin's
                // `GetLandObject(sp.AbsolutePosition)` (11700); a presence
                // over no land is never listed.
                let listed = self
                    .parcels
                    .as_ref()
                    .and_then(|map| map.at_metres(avatar.pose.position[0], avatar.pose.position[1]))
                    .is_some_and(|parcel| {
                        if scope == Self::AGENT_LIST_PARCEL_OWNER {
                            parcel.owner == land_id
                        } else {
                            parcel.id == land_id
                        }
                    });
                if !listed {
                    continue;
                }
            }
            let key = if self
                .viewers
                .get(&agent)
                .is_some_and(|viewer| viewer.link.god.viewer_ui_god())
            {
                Uuid::nil()
            } else {
                agent
            };
            // The pin's entries are `UUID.ToString()`s — dashed, lower-case
            // C# text, not keys — so they cross as text elements, as Q496's
            // UUID answers do.
            out.push(ListValue::Text(key.to_string().into_bytes()));
            if out.len() >= Self::AGENT_LIST_CAP {
                break;
            }
        }
        SceneAnswer::Value(SceneValue::List(out))
    }

    /// `llIsFriend` (Q483): the pin's body `LSLSystemAPI.cs` 4287-4294
    /// answers 0 for a key that does not parse or is the zero key, 0 when the
    /// region holds no `IFriendsModule`, and otherwise 1 or 0 whether the
    /// module holds the calling part's owner as a friend of the given agent.
    /// Ferroan registers no friends module — the stage-2 plan's module rule
    /// (PHASE4-FUNCTIONS-STAGE2.md 59) makes the no-module answer the row's
    /// answer until a Phase 5 row supplies the module — so every path answers
    /// 0 and the section comment above records the stances the recording
    /// holds.
    pub(super) fn scene_is_friend(&self, call: &SceneCall) -> SceneAnswer {
        if call.args.texts.is_empty() {
            return SceneAnswer::Failed("llIsFriend arrived without its key".into());
        }
        SceneAnswer::Value(SceneValue::Int(0))
    }

    /// `llGetVisualParams` (Q483): the pin's body `LSLSystemAPI.cs`
    /// 5048-5066 — a key that does not parse, a presence the region does not
    /// hold, or a presence whose appearance is null answers the empty list.
    /// This body reads no child state (5053 tests presence and appearance
    /// only), so a child answers its own params where `llGetAgentInfo` and
    /// `llGetAgentSize` refuse it. Each index answers one entry: the
    /// appearance's byte at the converted index when the index lies in
    /// `0..VisualParams.Length`, and -1 when it does not (5060-5063).
    pub(super) fn scene_get_visual_params(&self, call: &SceneCall) -> SceneAnswer {
        let empty = SceneAnswer::Value(SceneValue::List(Vec::new()));
        let Some(key) = call.args.texts.first() else {
            return SceneAnswer::Failed("llGetVisualParams arrived without its key".into());
        };
        let Some(indices) = call.args.lists.first() else {
            return SceneAnswer::Failed("llGetVisualParams arrived without its indices".into());
        };
        let Ok(text) = std::str::from_utf8(key) else {
            return empty;
        };
        let id = crate::omv_uuid(text);
        if !self.presences.contains_key(&id) {
            return empty;
        }
        // The pin's `sp.Appearance == null`: Ferroan's look is the viewer
        // link's or an NPC seat's, and `None` is the null appearance.
        let Some(look) = self.presence_look(id) else {
            return empty;
        };
        let params = &look.visual_params;
        // Sized from the incoming list, which the scene boundary has already
        // charged before it copies: a 64-byte block per element against
        // `script.scene-list-bytes` (`crates/ferroan-scripting/src/scene.rs`
        // 42 and 64, the walk's charge call at `executor.cpp` 2897), so the
        // count cannot pass 16,384 and no new bound is owed here.
        let mut out: Vec<ListValue> = Vec::with_capacity(indices.len());
        for index in indices {
            let value = Self::visual_param_index(index);
            // A visual-param byte is 0 to 255 and never negative, so the
            // out-of-range arm is the only one that answers -1.
            out.push(ListValue::Int(
                usize::try_from(value)
                    .ok()
                    .and_then(|index| params.get(index).copied())
                    .map_or(-1, i32::from),
            ));
        }
        SceneAnswer::Value(SceneValue::List(out))
    }

    /// One `llGetVisualParams` index: `paramIndices.GetLSLIntegerItem(i)`
    /// (`LSLList.cs` 414-435 at Pin10). An int member answers itself, a
    /// float member the LSL cast, a string member [`Self::cast_to_int`], and
    /// every other member kind — which is what Ferroan's key, vector,
    /// rotation, nested list and null elements are — answers 0, the pin's
    /// fall-through.
    fn visual_param_index(item: &ListValue) -> i32 {
        match item {
            ListValue::Int(value) => *value,
            ListValue::Float(value) => {
                // `Util.LslConvert.FloatToInteger` (`LslConvert.cs` 22-27 at
                // Pin10): NaN and out of range answer `int.MinValue` — the
                // pin's comment names -2147483648, and .NET 9's saturating
                // cast no longer gives it — and the rest drop the fraction.
                // Rust's `as` saturates the low end to the same MinValue, so
                // only NaN and the top end need the test here.
                let value = *value;
                if value.is_nan() || value >= 2147483648.0 {
                    i32::MIN
                } else {
                    value as i32
                }
            }
            ListValue::Text(text) => Self::cast_to_int(text),
            _ => 0,
        }
    }

    /// `Util.Encoding.CastToInt` (`Encoding.cs` 44-84 at Pin10): strip a
    /// leading `+`, take the first run the pin's regex matches — optional
    /// spaces, then either `0x`/`0X` with at least one hex digit or an
    /// optional minus with at least one decimal digit — and parse it; no match
    /// answers 0 and an overflow answers -1, the pin's `OverflowException`
    /// arm. Its decimal alternative is `^[ ]*-?[0-9][0-9]*`, minus-only,
    /// and the `+` strip applies only at position 0 (`Encoding.cs` 50 and
    /// 55), so a text index shaped `" +3"` matches nothing and answers 0
    /// here as it does on the pin; `docs/found/Q483.md` records the shape.
    /// The pin's hex arm parses `v.Substring(2)`, which on a match
    /// carrying one leading space cuts into the `x` and throws a
    /// `FormatException` its catch does not take; Ferroan parses the digits
    /// its own scan matched instead, and `docs/found/Q483.md` records the
    /// divergence. A hex run with no digit after the prefix fails the pin's
    /// hex arm and falls to its decimal arm, which matches the leading `0`
    /// and answers 0 — the value this returns for that shape too.
    pub(super) fn cast_to_int(text: &[u8]) -> i32 {
        let text = text.strip_prefix(b"+").unwrap_or(text);
        let mut start = 0;
        while start < text.len() && text[start] == b' ' {
            start += 1;
        }
        let rest = &text[start..];
        if let Some(digits) = rest
            .strip_prefix(b"0x")
            .or_else(|| rest.strip_prefix(b"0X"))
        {
            let mut end = 0;
            while end < digits.len() && digits[end].is_ascii_hexdigit() {
                end += 1;
            }
            if end == 0 {
                // The pin's decimal arm matches the `0` the hex arm needed
                // a digit after, and answers 0.
                return 0;
            }
            let mut value: u64 = 0;
            for &byte in &digits[..end] {
                let digit = u64::from((byte as char).to_digit(16).unwrap_or(0));
                value = value.saturating_mul(16).saturating_add(digit);
                if value > i32::MAX as u64 {
                    return -1;
                }
            }
            return value as i32;
        }
        // The decimal arm: optional spaces (already skipped), an optional
        // sign, then digits.
        let (sign, digits) = match rest.strip_prefix(b"-") {
            Some(digits) => (-1i64, digits),
            None => (1i64, rest),
        };
        let mut value: i64 = 0;
        let mut saw_digit = false;
        for &byte in digits {
            if !byte.is_ascii_digit() {
                break;
            }
            saw_digit = true;
            value = value
                .saturating_mul(10)
                .saturating_add(i64::from(byte - b'0'));
            if value > i64::from(i32::MAX) + 1 {
                return -1;
            }
        }
        if !saw_digit {
            return 0;
        }
        let value = sign * value;
        i32::try_from(value).unwrap_or(-1)
    }
}
