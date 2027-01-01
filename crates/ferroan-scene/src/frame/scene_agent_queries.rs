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
// Also cited, under its own notice (Apache-2.0):
//   Source/InWorldz.Phlox/Types/Defaults.cs.
// Also cited, under its own notice (BSD-3-Clause (OpenSimulator)):
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs,
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs,
//   Source/OpenSim.Region.ScriptEngine.Shared/LSL_Types.cs, and 1 more.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/InWorldz.Phlox/Types/Defaults.cs
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs
//   Source/OpenSim.Region.ScriptEngine.Shared/LSL_Types.cs
//   Source/OpenSim.Framework/AvatarAppearance.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q562's agent queries (P4.G27.6, `TASKS.md` 770): the five of the row's nine
//! `iw*` calls whose answer the frame already owns, with their bodies here and
//! nothing else in `frame.rs` but the `mod` line and the one dispatch arm, as
//! the busy-file rule for the Q795c split asks and Q483's, Q484a's and Q485's
//! rows did.
//!
//! Every body is `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, cited per handler below, and
//! every signature is the pinned engine's own `Defaults.cs` RawMethods entry,
//! which is the table that decides what crosses and in which type.
//!
//! The frame thread answers all five (D39). None carries a gate, a permission
//! test or a throttle at the pin, and none of the five is one of the row's two
//! deferred calls, so no arm here runs `scene_gate` and no marker carries a
//! `gate` key.
//!
//! The reuse this row is built on, measured rather than assumed:
//!
//! * [`Self::scene_get_agent_list`] (Q483, `llGetAgentList`) already holds the
//!   scope test, the `INVALID_SCOPE` answer, the parcel reference-land
//!   resolution and the deterministic walk order, and this module's
//!   [`Self::query_agent_list`] takes the same four constants from it rather
//!   than restating them;
//! * [`Self::avatar_object_details`] (Q496, `llGetObjectDetails`) is the
//!   complete port of the pin's `AvatarDetails`, which `iwGetAgentList` calls
//!   for its non-empty parameter list, so the details leg is a call and not a
//!   second port;
//! * [`Self::scene_get_visual_params`] (Q483, `llGetVisualParams`) reads the
//!   same `presence_look` chain [`Self::query_appearance_param`] reads, and the
//!   two differ only in the `which == -1` length arm;
//! * [`StoredScene::link_parts`] is the complete port of the pin's
//!   `GetLinkParts`, which [`Self::query_avatar_on_link`] walks;
//! * [`Self::scene_is_friend`] (Q483) is the row's precedent for a call whose
//!   pin body reads no module the region registers.
//!
//! What the row leaves and why is `docs/found/Q562.md`: the four calls whose
//! answer does not come from the scene alone — `iwAvatarName2Key` and
//! `iwGetAgentData` ask an account, friend or profile service,
//! `iwRequestAnimationData` asks for an asset and needs a BVH parser the
//! workspace does not hold, and `iwDetectedBot` reads a detect field the frame's
//! detect record does not carry.

// The answer's own charge, which the boundary runs over what it copies and
// this row's list walk runs per agent as it appends. Imported here and not
// added to `frame.rs`'s block, as the busy-file rule asks and
// `scene_camera_params.rs` and `run.rs` already do.
use super::*;
use ferroan_scripting::charge_answer_items;

impl Scene {
    // ── The Q562 agent queries ─────────────────────────────────────────────

    /// The Q562 dispatch: the five scene bindings of the row the frame answers.
    ///
    /// `frame.rs` reaches this through one arm naming the five constants in
    /// name order, which is the smallest hook the busy-file rule allows; every
    /// body is here. The four calls the row leaves are not in this arm, so an
    /// id that arrives here is the internal mismatch the bridge's own
    /// catch-all answers.
    pub(super) fn scene_agent_queries(&self, call: &SceneCall) -> SceneAnswer {
        match call.func {
            SCENE_ACTIVE_GROUP => self.query_active_group(call),
            SCENE_AVATAR_ON_LINK => self.query_avatar_on_link(call),
            SCENE_GET_AGENT_LIST_IW => self.query_agent_list(call),
            SCENE_GET_APPEARANCE_PARAM => self.query_appearance_param(call),
            SCENE_IS_PLUS_USER => self.query_is_plus_user(call),
            other => SceneAnswer::Failed(
                format!("scene call {other} has no agent-queries handler").into(),
            ),
        }
    }

    /// `iwIsPlusUser` (`LSLSystemAPI.cs` 5067 at Pin10), and the whole of it:
    /// `public int iwIsPlusUser(string id) { return 0; /* InWorldz-specific,
    /// not applicable */ }`. The body reads no scene state, no account and no
    /// presence, so every path answers 0 — an unparsable key, the zero key, a
    /// key the region holds and a key that is a part all answer the same. The
    /// key is read only to keep the dispatch's counts at the marker's `args=k`;
    /// nothing here looks at it, as nothing at the pin does.
    ///
    /// The call is a scene binding because the `iw` table has no generated pure
    /// registration (`executor.cpp` calls `register_scene(L, "iw")` and no
    /// `register_pure(L, "iw")`), so all 18 `iw` markers already on main carry
    /// a `scene=` key. The observable answer is the pin's on every path; the
    /// boundary crossing is the table's and not this row's choice.
    fn query_is_plus_user(&self, call: &SceneCall) -> SceneAnswer {
        if call.args.texts.is_empty() {
            return SceneAnswer::Failed("iwIsPlusUser arrived without its key".into());
        }
        SceneAnswer::Value(SceneValue::Int(0))
    }

    /// The presence's active group, which is what [`Self::query_active_group`]'s
    /// first leg compares.
    ///
    /// Ferroan's frame tracks no active group on a viewer presence: the field
    /// crosses the wire as `AgentData.active_group_id`
    /// (`crates/ferroan-region/src/simulation_client.rs` 320) and the frame
    /// does not store it, which `stored_scene.rs` 9981-9982 records in words
    /// ("zero by default — Ferroan's frame tracks no active group") and which
    /// `crates/ferroan-scene/src/buy.rs` 261 and
    /// `crates/ferroan-scene/src/parcels/owners.rs` 710 repeat — both spellings
    /// needed, because `parcels/buy.rs` is a second `buy.rs` in the same crate
    /// and the line it names is blank. A viewer therefore
    /// answers the zero id the pin's own field initial is, and the divergence
    /// `docs/found/Q562.md` records is that a viewer with a group active on the
    /// region answers 0 here where the pin answers 1.
    ///
    /// An NPC's does not diverge, and the map is why: `create_npc` (`frame.rs`
    /// 20282) writes `NpcRecord.active_group_id` from the input's group at 20479
    /// and `Scene.npcs` holds the record beside the presence, keyed by the same
    /// agent id. The row's recording carries a bot, so this leg is exercised
    /// for the one kind of presence Ferroan can answer faithfully.
    ///
    /// Q928's fourth finding made this the detect record's own reader too:
    /// `CreateDetObject(ScenePresence av)`'s `groupUUID` (2876 at Pin10
    /// `7dbaf74dd6`) is the same field, and [`super::scene_collision_detect`]
    /// now asks it of every avatar a collider list names rather than writing the
    /// nil UUID for all of them.
    pub(super) fn active_group_of(&self, agent: Uuid) -> Uuid {
        self.npcs
            .get(&agent)
            .map_or(Uuid::nil(), |record| record.active_group_id)
    }

    /// `iwActiveGroup` (`LSLSystemAPI.cs` 5068-5079 at Pin10): two keys and
    /// whether the first holds the second. A target that does not parse answers
    /// 0 (5070) and so does a group that does not (5071); a presence the region
    /// holds and that is not a child agent answers whether its active group
    /// equals the given one (5072-5074); else a part the region holds answers
    /// whether its `GroupID` equals the given one (5075-5077); and anything
    /// else answers 0 (5078).
    ///
    /// Both parses are the pin's `UUID.TryParse` and not Rust's, through
    /// [`crate::objects::omv_uuid_parsed`] — the same helper Q484a's
    /// `llKey2Name` and Q493's `llDetectedGroup` run for the same call — and
    /// neither carries the zero-key test Q484a's body has: this pin body
    /// compares the parsed id and nothing else, so the zero key parses, and a
    /// zero group against a viewer's absent active group answers 1. That is the
    /// pin's own answer for the same two arguments.
    ///
    /// The order is the pin's: the presence is looked for first and returns
    /// unconditionally when it is held and not a child, so a key that is both a
    /// presence and a part would answer the presence. The two maps are disjoint
    /// in a region, so no key is.
    fn query_active_group(&self, call: &SceneCall) -> SceneAnswer {
        let absent = SceneAnswer::Value(SceneValue::Int(0));
        let Some(target) = call.args.texts.first() else {
            return SceneAnswer::Failed("iwActiveGroup arrived without its target".into());
        };
        let Some(group) = call.args.texts.get(1) else {
            return SceneAnswer::Failed("iwActiveGroup arrived without its group".into());
        };
        let Ok(target) = std::str::from_utf8(target) else {
            return absent;
        };
        let Some(target) = crate::omv_uuid_parsed(target) else {
            return absent;
        };
        let Ok(group) = std::str::from_utf8(group) else {
            return absent;
        };
        let Some(group) = crate::omv_uuid_parsed(group) else {
            return absent;
        };
        // 5072-5074: the presence leg. The pin's `IsChildAgent` runs from the
        // constructor (`ScenePresence.cs` 1185) to `MakeRootAgent` (1484),
        // which the frame models as `is_child()` — the child flag, or no actor
        // yet — as in [`Self::scene_get_agent_info`] and
        // [`Self::scene_get_agent_list`].
        if let Some(avatar) = self.presences.get(&target)
            && !avatar.body.is_child()
        {
            return SceneAnswer::Value(SceneValue::Int(i32::from(
                self.active_group_of(target) == group,
            )));
        }
        // 5075-5077: the part leg, `World.GetSceneObjectPart(targetId)` and its
        // `GroupID`. The lookup is the frame's `local_id_of_uuid` plus
        // `script_part`, the same pair Q484a's `llKey2Name` runs at 4314, and
        // the group is the part's own stored id — the field Q493's
        // `llDetectedGroup` reads off its host at 5228.
        let Some(local) = self.objects.local_id_of_uuid(target) else {
            return absent;
        };
        let Some(part) = self.objects.script_part(local) else {
            return absent;
        };
        SceneAnswer::Value(SceneValue::Int(i32::from(part.group_id == group)))
    }

    /// The avatars seated on one part, sorted by agent id.
    ///
    /// [`Self::identity_sitters`] answers the group's sitters and
    /// [`Self::sitters_of_group`] the viewer pipeline's alone; this body needs
    /// the parts the link walk selects, so it reads the same two seat fields
    /// [`Self::identity_sitters`] reads — the viewer's `avatar.seat` and the
    /// NPC door's body seat — and keeps the ones naming this part rather than
    /// this part's group's root, child agents excepted exactly as
    /// [`Self::identity_sitters`] excepts them. That exception is Ferroan's and
    /// not the pin's: `GetSittingAvatars` is a plain copy of the part's set and
    /// `iwAvatarOnLink` answers its first sitter whatever the flag, so a
    /// presence made child while seated is answered there and dropped here.
    /// `docs/found/Q562.md` records the difference and why this walk keeps the
    /// filter. A ground sit names no part and passes over, as the pin's
    /// `ParentID == 0` does.
    ///
    /// The order is Ferroan's own. The pin answers a `HashSet<ScenePresence>`
    /// copy (`SceneObjectPart.cs` 5921-5930), whose enumeration order is the
    /// hash set's and not the sit order, and Ferroan's frame keeps no sit order
    /// at all; sorting by agent id is the deterministic stand-in
    /// [`Self::identity_sitters`] already records, and the two agree wherever
    /// one part holds one sitter, which is what the row's recording seats.
    fn part_sitters(&self, part: u32) -> Vec<Uuid> {
        let mut sitters: Vec<Uuid> = Vec::new();
        for (agent, avatar) in &self.presences {
            if avatar.body.child_agent() {
                continue;
            }
            let seated = avatar
                .seat
                .as_ref()
                .map(|seat| seat.part)
                .or_else(|| avatar.body.sitting_on().map(|sitting| sitting.part));
            // The seat names the part by its UUID and the link walk answers
            // local ids, so the two meet at `local_id_of_uuid` — the read
            // [`StoredScene::root_of_uuid`] runs under to answer a group's root,
            // and the one this body needs for the part itself.
            let Some(seated) = seated.and_then(|uuid| self.objects.local_id_of_uuid(uuid)) else {
                continue;
            };
            if seated == part {
                sitters.push(*agent);
            }
        }
        sitters.sort_unstable();
        sitters
    }

    /// `iwAvatarOnLink` (`LSLSystemAPI.cs` 5080-5089 at Pin10): the key of the
    /// first avatar the first part of the link selection holds. The walk is
    /// [`StoredScene::link_parts`], the complete port of the pin's
    /// `GetLinkParts` (7050-7080) in its own order — link order root-first for
    /// the three whole-group selectors, the script's own prim for `LINK_THIS`,
    /// the root for 0 and `LINK_ROOT`, and one part inside the `1 < n <=
    /// PrimCount` guard for a positive number — and each part is asked for its
    /// sitters by [`Self::part_sitters`], the pin's `GetSittingAvatars`. The
    /// answer is the first sitter's `UUID.ToString()`, which is the dashed text
    /// the engine holds as a key, and the zero key's text when no part in the
    /// walk holds one (5088).
    ///
    /// This is the walk `GetLinkSitters` (7090-7112) is not: that body answers
    /// every sitter a selector names after the sit order, and this one answers
    /// the first sitter of the first part that holds one. The two share the
    /// part selection and nothing else.
    ///
    /// A call with no host context answers the zero key. The pin has no
    /// null-host arm of its own — `GetLinkParts` yields nothing for a null
    /// `m_host.ParentGroup` (7052-7053), so its walk is empty and it answers
    /// `UUID.Zero.ToString()` at 5088 — and the zero key is what this answers,
    /// the reading Q557's `iwGetLastOwner` records for the same shape.
    fn query_avatar_on_link(&self, call: &SceneCall) -> SceneAnswer {
        let Some(link_number) = call.args.ints.first() else {
            return SceneAnswer::Failed("iwAvatarOnLink arrived without its link number".into());
        };
        let Some(host) = self.scene_owner_local(&call.owner) else {
            return Self::nil_key_answer();
        };
        for part in self.objects.link_parts(host, *link_number) {
            let sitters = self.part_sitters(part);
            if let Some(first) = sitters.first() {
                return SceneAnswer::Value(SceneValue::Key(first.to_string().into_bytes()));
            }
        }
        Self::nil_key_answer()
    }

    /// One axis of the pin's box test (`InRange`, `LSLSystemAPI.cs` 11721-11722
    /// at Pin10): both corners zero admits any value, and otherwise the value
    /// lies between the two corners in either order. The zero test is the
    /// caller's `useBBox` and not this one's — a single zero corner with a
    /// non-zero other is an ordinary half-open box, and `a == 0.0 && b == 0.0`
    /// is false for it, so the range test runs.
    ///
    /// A NaN corner excludes the presence, because the pin's `Math.Min` and
    /// `Math.Max` propagate a NaN operand: measured under .NET 10.0.15,
    /// `Math.Min(NaN, 0f)` and `Math.Max(NaN, 0f)` are both NaN, and every
    /// comparison against NaN is false, so the whole second disjunct is false
    /// whichever corner carries it. Rust's `f32::min` and `f32::max` do the
    /// opposite — each returns the *other* operand when one is NaN — so the
    /// borrowed pair would answer the range test on the one non-NaN corner
    /// alone and include a presence the pin excludes. The guard is written out
    /// rather than left to `min`/`max`, and the caller's own `use_box` needs no
    /// guard of its own: `[NaN, 0, 0] != [0.0; 3]` is true, as the pin's
    /// field-wise `Vector3` inequality (`LSL_Types.cs` 227-235) makes it too.
    fn agent_in_range(value: f32, low: f32, high: f32) -> bool {
        if low == 0.0 && high == 0.0 {
            return true;
        }
        if low.is_nan() || high.is_nan() {
            return false;
        }
        value >= low.min(high) && value <= low.max(high)
    }

    /// `iwGetAgentList` (`LSLSystemAPI.cs` 11713-11740 at Pin10), with the
    /// scope as [`AgentListScope`] (11680-11704) and the per-agent values as
    /// [`AvatarDetails`] (11492-11542). A scope the pin does not know answers
    /// the one-element list holding the text `INVALID_SCOPE` (11715-11716);
    /// otherwise every presence that is neither a viewer UI god nor in transit,
    /// that is not a child agent or deleted, that the NPC flag admits and that
    /// the scope's land keeps, and that lies in the box when both corners are
    /// non-zero, answers its details when the parameter list is non-empty and
    /// its `UUID.ToString()` when it is empty (11736-11737).
    ///
    /// The scope machinery, the `INVALID_SCOPE` answer, the parcel reference
    /// land and the walk order are [`Self::scene_get_agent_list`]'s, and the
    /// four scope constants are that handler's own rather than restated here:
    /// they are `pub(super)` for this row's sake, because a private associated
    /// const is visible in its own module and that module's descendants only,
    /// and a sibling module restating the pin's four numbers would give the row
    /// a second copy to drift from. That handler's `AGENT_LIST_CAP` stays
    /// private and this row owes no cap of its own — `llGetAgentList` breaks at
    /// 100 (11669) and the pin's `iwGetAgentList` breaks nowhere.
    /// Two of the pin's presence-state filters have no Ferroan source and are
    /// recorded as gaps rather than guessed. `IsDeleted` (11697) is the one
    /// [`Self::scene_get_agent_list`] already records, at
    /// `scene_agent_information.rs` 284 and 344-346: the frame's map drops a
    /// presence when it dies, so no deleted presence reaches the walk.
    /// `IsInTransit` (`ScenePresence.cs` 1120, set at 684 for the length of a
    /// crossing) is this row's gap and not Q483's — `llGetAgentList` never
    /// tests it, 11667 testing the scope alone — and the frame's `Avatar`
    /// carries no per-presence field for it either. A god presence is skipped
    /// here (11727) where that handler substitutes the zero key in its place
    /// (11668), which is the difference between the two pin bodies and not a
    /// difference in what the frame can read.
    ///
    /// The list carries no cap of its own, unlike `llGetAgentList`'s 100
    /// (11669): the pin's `iwGetAgentList` breaks nowhere in its loop, so the
    /// bound is the scene codec's answer charge — 64 bytes per element against
    /// `script.scene-list-bytes` (`docs/LIMITS.md`), reached at 16,384 elements
    /// — and no new bound is owed here. A details leg multiplies that charge by
    /// the converted parameter count and both counts come from outside, so the
    /// walk runs the same charge over what it appends rather than leaving the
    /// product to the boundary that copies the answer: each agent's own entries
    /// go through `charge_answer_items` before the next agent's are built, and
    /// an agent that carries the answer past the budget ends the walk on a
    /// refusal reported on that one id and on no other. That is Q501's
    /// prim-params getter walk's own shape (`prim_params.rs` 443-449 and
    /// 505-516, answered in `frame.rs`'s `prim_params_get`): an answer past the
    /// budget is refused before the frame builds the rest of it, where the
    /// bridge's encoder would have refused it after building the whole list.
    fn query_agent_list(&self, call: &SceneCall) -> SceneAnswer {
        let Some(scope) = call.args.ints.first() else {
            return SceneAnswer::Failed("iwGetAgentList arrived without its scope".into());
        };
        let Some(corners) = call.args.vectors.first() else {
            return SceneAnswer::Failed("iwGetAgentList arrived without its box".into());
        };
        let Some(other) = call.args.vectors.get(1) else {
            return SceneAnswer::Failed("iwGetAgentList arrived without its box".into());
        };
        let Some(params) = call.args.lists.first() else {
            return SceneAnswer::Failed("iwGetAgentList arrived without its parameters".into());
        };
        let invalid = || {
            SceneAnswer::Value(SceneValue::List(vec![ListValue::Text(
                b"INVALID_SCOPE".to_vec(),
            )]))
        };
        // The OpenSim-only flag comes off before the scope test, as at 11683-11684.
        let no_npc = scope & Self::AGENT_LIST_EXCLUDENPC != 0;
        let scope = scope & !Self::AGENT_LIST_EXCLUDENPC;
        if scope != Self::AGENT_LIST_REGION
            && scope != Self::AGENT_LIST_PARCEL
            && scope != Self::AGENT_LIST_PARCEL_OWNER
        {
            return invalid();
        }
        // 11688-11693: the parcel scopes' reference land, the root's world
        // position against the land channel. A root over no land keeps the
        // pin's `UUID.Zero` id, which no stored parcel's own id equals.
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
        // 11723: the box applies only when both corners are non-zero.
        let use_box = *corners != [0.0; 3] && *other != [0.0; 3];
        // 11736 branches on the parameter list's own `Length` and not on the
        // converted count, so a list whose every element refuses conversion takes
        // the details arm and contributes nothing: `AvatarDetails` skips each
        // refused element (11496) and appends no entry, and the agent drops out
        // of the answer. The conversion is Q496's `detail_param`, so a parameter
        // that does not convert to an Int32 answers nothing here as it answers
        // nothing there.
        let wanted: Vec<i32> = params.iter().filter_map(Self::detail_param).collect();
        let mut agents: Vec<Uuid> = self.presences.keys().copied().collect();
        agents.sort();
        let mut out: Vec<ListValue> = Vec::new();
        // The answer's charge, accumulated as the walk appends. The element count
        // is the presences the filters leave times the converted parameter count
        // and both come from outside, so the product is bounded here on
        // `script.scene-list-bytes` and not only where the answer is encoded.
        let mut entries: u64 = 0;
        let mut text: u64 = 0;
        for agent in agents {
            let Some(avatar) = self.presences.get(&agent) else {
                continue;
            };
            if avatar.body.is_child() {
                continue;
            }
            // 11727: the two filters Ferroan cannot read, and the god filter it
            // can — the viewer's own flag, read in `scene_agent_information.rs`
            // 374-382 where Q483's handler substitutes the zero key in its place.
            if self
                .viewers
                .get(&agent)
                .is_some_and(|viewer| viewer.link.god.viewer_ui_god())
            {
                continue;
            }
            if no_npc && avatar.presence == crate::npc::PresenceType::Npc {
                continue;
            }
            if scope != Self::AGENT_LIST_REGION {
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
            if use_box {
                let pos = avatar.pose.position;
                if !Self::agent_in_range(pos[0], corners[0], other[0])
                    || !Self::agent_in_range(pos[1], corners[1], other[1])
                    || !Self::agent_in_range(pos[2], corners[2], other[2])
                {
                    continue;
                }
            }
            // 11736-11737: an empty or null parameter list answers the agent's
            // key text, and a non-empty one the details in place. Ferroan's
            // list argument is never null, so the empty test carries both, and
            // the test is the list's own and not `wanted`'s — a list every one
            // of whose elements refuses conversion is non-empty at the pin and
            // answers no entry for this agent.
            let before = out.len();
            if params.is_empty() {
                // The pin's entries are `UUID.ToString()`s — dashed, lower-case
                // C# text, not keys — so they cross as text elements, as Q496's
                // UUID answers and Q483's agent list do.
                out.push(ListValue::Text(agent.to_string().into_bytes()));
            } else {
                let name = self.presence_name(agent, avatar);
                out.extend(self.avatar_object_details(agent, &name, avatar, &wanted));
            }
            // This agent's batch, charged with the encoder's own accounting
            // before the walk builds another agent's. The charge reports a
            // refusal on `script.scene-list-bytes` itself, so this arm answers
            // and adds no second readout — the prim-params getter walk's shape,
            // and the reason that walk's `Refused` arm is silent too.
            if !charge_answer_items(&out[before..], &mut entries, &mut text, 0) {
                return SceneAnswer::Failed("scene list answer is past its budget".into());
            }
        }
        SceneAnswer::Value(SceneValue::List(out))
    }

    /// `iwGetAppearanceParam` (`LSLSystemAPI.cs` 5037-5047 at Pin10), "Faithful
    /// port from Halcyon": a `who` that does not parse answers -1 (5040), a
    /// presence the region does not hold or whose appearance is null answers -1
    /// (5041-5042), `which == -1` answers the appearance's
    /// `VisualParams.Length` (5043-5044), an index below 0 or past the length
    /// answers -1 (5045) and otherwise the appearance answers its byte at that
    /// index (5046).
    ///
    /// `VisualParams` is `byte[]` (`AvatarAppearance.cs` 83 at Pin10), which is
    /// what makes [`crate::avatars::AvatarLook::visual_params`] the same array
    /// and not a differently typed one, and what makes the widening to the
    /// `int` the body returns free: a byte is 0 to 255 and never negative, so
    /// the out-of-range arm is the only one that answers -1 — the reading
    /// [`Self::scene_get_visual_params`] already records at 447-448. The
    /// presence chain is that handler's too, `presence_look` answering the
    /// viewer link's look or an NPC seat's and `None` being the pin's null
    /// appearance.
    ///
    /// The one difference between the two bodies is the `which == -1` arm,
    /// which `llGetVisualParams` has no counterpart for: it answers the length,
    /// and a length of 0 is therefore 0 and not -1, the pin's own answer for an
    /// appearance with no visual parameters.
    fn query_appearance_param(&self, call: &SceneCall) -> SceneAnswer {
        let refusal = SceneAnswer::Value(SceneValue::Int(-1));
        let Some(key) = call.args.texts.first() else {
            return SceneAnswer::Failed("iwGetAppearanceParam arrived without its key".into());
        };
        let Some(which) = call.args.ints.first() else {
            return SceneAnswer::Failed("iwGetAppearanceParam arrived without its index".into());
        };
        // 5040: the parse, and the -1 a text that is not a key answers. The
        // zero key parses and reaches the presence lookup, which the region
        // holds no presence under, so it answers -1 at 5042 as the pin does.
        let Ok(text) = std::str::from_utf8(key) else {
            return refusal;
        };
        let Some(id) = crate::omv_uuid_parsed(text) else {
            return refusal;
        };
        // 5041-5042: the presence and its appearance. This body reads no child
        // state, so a child answers its own params where `llGetAgentInfo` and
        // `llGetAgentSize` refuse it, as [`Self::scene_get_visual_params`] does.
        let Some(look) = self.presence_look(id) else {
            return refusal;
        };
        let params = &look.visual_params;
        // 5043-5044: the upper limit, and the one arm that answers a length.
        if *which == -1 {
            return SceneAnswer::Value(SceneValue::Int(
                i32::try_from(params.len()).unwrap_or(i32::MAX),
            ));
        }
        // 5045-5046: the index inside the array and its byte, else -1.
        let Ok(index) = usize::try_from(*which) else {
            return refusal;
        };
        match params.get(index) {
            Some(byte) => SceneAnswer::Value(SceneValue::Int(i32::from(*byte))),
            None => refusal,
        }
    }
}
