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
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs.
// Also cited, under its own notice (MPL-2.0):
//   Tests/InWorldz.Phlox.Tests/NumbersFormattingTests.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Tests/InWorldz.Phlox.Tests/NumbersFormattingTests.cs
//   Source/OpenSim.Region.ScriptEngine.Shared/Api/LSL_Api.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q541's eight calls (P4.G21.2, "Forced link and counts"): the three
//! `osForce*` link writes and the five group reads of the row's counts half.
//!
//! The pin's eight bodies are `LSLSystemAPI.cs` 12631-12635
//! (`osForceCreateLink`), 12638-12642 (`osForceBreakLink`), 12645-12649
//! (`osForceBreakAllLinks`), 14038-14044 (`osGetLinkNumber`), 14183
//! (`osGetPrimCount()`), 14186-14190 (`osGetPrimCount(key)`), 14193
//! (`osGetSittingAvatarsCount()`) and 14196-14200 (`osGetSittingAvatarsCount(key)`)
//! at Pin10 `7dbaf74dd6`. The three writes are one line each over the three
//! cores Q507's `ll` calls already reach — `CreateLinkCore` 6847-6878,
//! `BreakLinkCore` 6899-6955 and `BreakAllLinksCore` 6985-7000 — and the pin's
//! own comments at 6839-6846, 6898 and 6984 name those cores as the doors the
//! forced calls take. This module is the row's own area, as Q795c's split asks
//! of a feature: `frame.rs` carries the module line, the one dispatch arm
//! naming the eight constants in name order, and no body.
//!
//! # What a forced call skips, and what it keeps
//!
//! The brief for the row is that "a forced call skips the script-permission
//! question and nothing else", and the pin's line numbers say exactly where
//! that question lives. It is **not** in the cores: it is in the three `ll`
//! bodies that wrap them, and every line of it is skipped.
//!
//! Skipped, with the pin's line for each (`llCreateLink` 6797-6837,
//! `llBreakLink` 6880-6896, `llBreakAllLinks` 6957-6982):
//!
//! - the script's own inventory item, `GetInventorySelf()` — 6802-6804,
//!   6886-6887 and 6968-6969. A forced call reads no item, so a call that
//!   names none is not refused for it;
//! - the `PERMISSION_CHANGE_LINKS` mask gate and its shout — 6806-6812
//!   (`"Script trying to link but PERMISSION_CHANGE_LINKS permission not set!"`
//!   plus `ScriptSleep(1000)`), 6888-6893 (`"llBreakLink: PERMISSION_CHANGE_LINKS
//!   not set"` plus `ScriptSleep(1000)`) and 6970-6974
//!   (`"llBreakAllLinks: PERMISSION_CHANGE_LINKS not set"`, no sleep). The
//!   pin's own test states the difference for the last of the three:
//!   `Tests/InWorldz.Phlox.Tests/NumbersFormattingTests.cs` 31 records
//!   "`llBreakAllLinks` needs PERMISSION_CHANGE_LINKS …;
//!   `osForceBreakAllLinks` does not" and 434-442 runs it with
//!   `r.Self.PermsMask = 0` and asserts `Assert.Empty(r.Errors)`;
//! - the granter gate, `item.PermsGranter != m_host.ParentGroup.OwnerID` —
//!   6815-6819 and 6975-6979, whose text is YEngine's
//!   `"llCreateLink: PERMISSION_CHANGE_LINKS not set by script owner"`;
//! - the region's edit right on the script's own object and on the target,
//!   `World.Permissions.CanEditObject` — 6825-6826 and 6827-6833;
//! - the shout wrapper over the core's failure text — 6835-6836,
//!   `"llCreateLink: " + reason`. `CreateLinkCore` **returns** why it did not
//!   link and `osForceCreateLink` drops the string: 6844-6845 says
//!   "llCreateLink shouts it, as SL does; osForceCreateLink stays silent, as
//!   YEngine's CreateLink", and the body at 12634 is the core called as a
//!   statement.
//!
//! Kept, because they are in the cores and not in the permission question.
//! `CreateLinkCore` keeps: the null host and an attached host (6849); the
//! target's UUID parse and the zero key (6851); the target part's existence
//! and its group (6852-6853); the target group's attachment (6854); the shared
//! owner and **both** roots' `RootPart.OwnerMask & Modify` (6857-6860, the
//! two owner and rights checks the pin's core still runs, read off
//! `OwnerMask` as Halcyon and YEngine read it); the already-one-linkset no-op
//! (6865); and the `ScriptSleep(1000)` that follows a link and no other path
//! (6876). `BreakLinkCore` keeps: the null host and an attached host (6901);
//! the `LINK_ROOT` path's delink-every-child-then-relink-under-the-first
//! (6904-6928); `linknum < LINK_THIS` (6934); the three set shapes that name no
//! single prim (6938-6941); `LINK_THIS` as the script's own prim (6942-6944);
//! the group's own `GetLinkNumPart` resolution (6946); the null part (6950);
//! and the root's "can't break root this way" refusal (6951).
//! `BreakAllLinksCore` keeps: the null host and an attached host (6987) and
//! `parentGroup.PrimCount < 2` (6990). Note what the two break cores do
//! **not** carry, and so what the forced calls do not add: neither reads an
//! `OwnerMask` modify bit and neither stands a sitter up, where YEngine's
//! `BreakLink` (`LSL_Api.cs` 5013-5097, the modify check at 5023 and the
//! stand-up at 5045-5047 and 5091-5093) and `BreakAllLinks` (5113-5129) both
//! do. Ferroan follows the Phlox reference where the two engines diverge
//! (D124), so the forced unlink breaks a root's children with no modify check
//! and leaves sitters seated, exactly as `llBreakLink` does.
//!
//! The five reads keep nothing but their own resolution: `osGetLinkNumber`
//! runs the **bare** `OsslCheck()` master switch (14040) and answers -1 for a
//! null or deleted group (14042), and the four count forms run no gate at all
//! — the pin's own comments at 14182, 14185, 14192 and 14195 say "ungated
//! upstream", and the shipped `osslDefaultEnable.ini` carries no
//! `Allow_osGetPrimCount` or `Allow_osGetSittingAvatarsCount` line.
//!
//! # Threat level and the shipped permission line, per function
//!
//! The three writes are `OsslCheck(TlVeryLow, "<name>")` — 12633, 12640 and
//! 12647 — and their shipped lines are estate forms, so with no world every
//! caller is refused (D229, whose found-note half is docs/found/Q546.md):
//!
//! | function | pin line | threat | shipped `Allow_` line |
//! |---|---|---|---|
//! | `osForceCreateLink` | 12631-12635 | `TlVeryLow` | `osslDefaultEnable.ini` 159, `${OSSL\|osslParcelO}ESTATE_MANAGER,ESTATE_OWNER` |
//! | `osForceBreakLink` | 12638-12642 | `TlVeryLow` | `osslDefaultEnable.ini` 99, `${OSSL\|osslParcelOG}ESTATE_MANAGER,ESTATE_OWNER` |
//! | `osForceBreakAllLinks` | 12645-12649 | `TlVeryLow` | `osslDefaultEnable.ini` 98, `${OSSL\|osslParcelOG}ESTATE_MANAGER,ESTATE_OWNER` |
//! | `osGetLinkNumber` | 14038-14044 | none (bare `OsslCheck()`) | no line in the shipped file |
//! | `osGetPrimCount()` | 14183 | none | no line |
//! | `osGetPrimCount(key)` | 14186-14190 | none | no line |
//! | `osGetSittingAvatarsCount()` | 14193 | none | no line |
//! | `osGetSittingAvatarsCount(key)` | 14196-14200 | none | no line |
//!
//! `osslParcelO` is empty at `osslDefaultEnable.ini` 62 and `osslParcelOG` at
//! 63, so all three estate forms expand to `ESTATE_MANAGER,ESTATE_OWNER`; the
//! master switch itself is `AllowOSFunctions = true` at 11 with
//! `OSFunctionThreatLevel = VeryLow` at 33 and `PermissionErrorToOwner = false`
//! at 23. The gate is therefore two tests in the pin's order — the master
//! switch, then the per-function line — and Ferroan runs the first in the
//! generated arm (the marker's `tables=ossl`, Q530's shape, through
//! `executor.rs` 10364-10373) and the second here through
//! [`Scene::scene_gated`], the same split Q546's stamps run.
//!
//! # Divergences this row records
//!
//! - **The cores are re-stated, not shared.** Q507's three handlers in
//!   `crate::frame` carry their own copy of each core's rules, written before
//!   this row and left where they are: the busy-file rule for `frame.rs`
//!   allows a declaration, a dispatch arm and a call site, and rewriting a
//!   landed row's handler to share a core is none of the three. The mutation
//!   half is shared already — [`crate::link::plan_create_link`],
//!   [`crate::link::plan_lsl_break_root`], [`crate::link::plan_lsl_break_part`],
//!   [`crate::link::plan_lsl_break_all`], [`Scene::run_lsl_delink`],
//!   [`Scene::commit_parts`], [`Scene::post_part_changed`] and
//!   [`Scene::offer_scheduled`] — and
//!   `crates/ferroan-scene/src/frame/tests/forced_link_refusals.rs` drives
//!   `llCreateLink`, `llBreakLink` and `llBreakAllLinks` beside their forced
//!   twins over the same layouts, every one of them over an item whose grant
//!   carries no `PERMISSION_CHANGE_LINKS` bit, and compares the two: the `ll`
//!   call refuses at its mask gate and changes nothing while the forced call
//!   acts. That is what witnesses the claim "the forced call skips the
//!   script-permission question and nothing else" rather than asserting it, and
//!   the pin recorded all three refusals at
//!   `fixtures/script-oracle/link-unlink.txt` 44-61, 146-163 and 194-211, the
//!   two break controls pinning the recording's own error text.
//!   `frame/tests/forced_link_replay.rs` beside it drives the recording's seven
//!   forced sections through the region start and the frame's scene-call
//!   channel, which is a different witness and not this one.
//! - **The sit order.** [`Scene::identity_sitters`] sorts by agent id where
//!   the pin orders `m_sittingAvatars` by the order the avatars sat
//!   (`SceneObjectGroup.cs` 6743-6750's remarks); docs/found/Q495.md records
//!   it and this row seats one avatar, for which the two orders agree. A
//!   count is order-free besides, and only `osGetLinkNumber`'s sitting tail
//!   reads an index — `m_parts.Count + 1` for the first sitter — so one sitter
//!   is the whole of what the recording can hold honestly.
//! - **The name map has no cache.** `SceneObjectGroup.GetLinkNumber` keeps
//!   `m_partsNameToLinkMap` and a two-entry memo on the group object
//!   (6873-6875) and clears both in `InvalidatePartsLinkMaps` (6937-6946).
//!   Ferroan holds no map: [`Scene::group_link_number`] reads the stored parts
//!   afresh per call, which is what the map answers after every invalidation
//!   and what the memo answers while it is warm. The map's size is the group's
//!   part count, already bounded by the row's own linkset capacity limit
//!   (`REGION_LINKSET_PRIMS`), so the read adds no unbounded size and this row
//!   adds no limit id.

use std::collections::BTreeMap;

use super::*;

/// What `CreateLinkCore` (6847-6878) answered, in the pin's own three shapes.
///
/// The pin's core returns a `string` — why it did not link — and its two
/// `return null` paths are not the same null: one is "nothing to do" and the
/// other is "already one linkset". `osForceCreateLink` drops the string whole,
/// 12634 calling the core as a statement and the comment at 6844-6845 saying
/// why, so this port's core carries no text and the three shapes are the whole
/// of what the forced call can tell its caller. The two strings stay where the
/// pin keeps them for shouting: `llCreateLink`'s copy of the core in
/// [`Scene::scene_create_link`] returns 6850's "the target is not a prim in
/// this region, or is attached to an avatar" and 6860's "this object and the
/// target must both be modifiable and have the same owner", and shouts each
/// under `"llCreateLink: "` at 6835-6836.
enum LinkCore {
    /// The two groups merged, the event and the schedule ran and the core's
    /// `ScriptSleep(1000)` (6876) is owed.
    Linked,
    /// 6849's null host or attached group, or 6865's `group1 == group2`: the
    /// pin returns `null` with no work and no sleep.
    Silent,
    /// 6851-6860's refusal — the target is not a prim here or is attached, or
    /// the two objects do not share an owner or are not both modifiable.
    Refused,
}

/// The key a count call addresses, or `None` where the pin's guard answers 0.
///
/// The pin carries this guard twice, word for word: 14188 for
/// `osGetPrimCount(string)` and 14198 for `osGetSittingAvatarsCount(string)`,
/// each `!UUID.TryParse(object_id, out UUID id) || id == UUID.Zero || World ==
/// null`. The two bodies differ only in what they count, so the port carries
/// the guard once and the two calls cannot answer one key by two rules.
///
/// The parse is [`crate::objects::omv_uuid_parsed`], OpenMetaverse's
/// `UUID.TryParse` (`OpenMetaverse.Types/UUID.cs` 846-1056) as this crate ports
/// it for a key argument a script supplies: ASCII space padding either side, the
/// dashed or the bare 32-digit form, and nothing else, so a tab, a brace and a
/// `urn:uuid:` prefix fail as the pin's `TryParse` fails them. It is the helper
/// the frame's other key rows run — `scene_name_facts`' `name_fact_key` and
/// `scene_identity_getters`' three — for the same `UUID.TryParse` on the same
/// shape of argument, which is what keeps the key rows from drifting on what a
/// key is.
///
/// [`create_link_core`] resolves its target with [`try_parse_uuid`] instead, and
/// the two are one rule written twice rather than two rules: that one transcribes
/// the C#'s control flow and is the parser `scene_create_link` already runs on
/// this same core's target, so the forced twin has to match it or the two doors
/// onto one core would answer one text differently; this one is the crate's
/// public form of the same parse. `frame/tests/forced_link_refusals.rs` runs both
/// over the nineteen spellings the pinned C# recorded for `UUID.TryParse` and
/// asserts they answer it alike, so neither is free to tighten or loosen alone.
fn counts_key(target: &[u8]) -> Option<Uuid> {
    crate::objects::omv_uuid_parsed(&String::from_utf8_lossy(target))
        .filter(|key| *key != Uuid::nil())
}

impl Scene {
    /// The Q541 dispatch: the eight scene bindings of the row.
    ///
    /// `frame.rs` reaches this through one match arm naming the eight
    /// constants in name order, which is the smallest hook the busy-file rule
    /// allows; every body is here.
    pub(super) fn scene_forced_link_counts(&self, call: &SceneCall) -> SceneAnswer {
        match call.func {
            SCENE_OS_FORCE_BREAK_ALL_LINKS => self.scene_force_break_all_links(call),
            SCENE_OS_FORCE_BREAK_LINK => self.scene_force_break_link(call),
            SCENE_OS_FORCE_CREATE_LINK => self.scene_force_create_link(call),
            SCENE_OS_GET_LINK_NUMBER => self.scene_os_get_link_number(call),
            SCENE_OS_GET_PRIM_COUNT => self.scene_os_get_prim_count(call),
            SCENE_OS_GET_PRIM_COUNT_KEY => self.scene_os_get_prim_count_key(call),
            SCENE_OS_GET_SITTING_AVATARS_COUNT => self.scene_os_get_sitting_avatars_count(call),
            SCENE_OS_GET_SITTING_AVATARS_COUNT_KEY => {
                self.scene_os_get_sitting_avatars_count_key(call)
            }
            // The arm in `frame.rs` names these eight and no others, so an id
            // that arrives here is the internal mismatch the bridge's own
            // catch-all answers.
            other => SceneAnswer::Failed(
                format!("scene call {other} has no forced-link or counts handler").into(),
            ),
        }
    }

    // ── The three forced writes ───────────────────────────────────────────

    /// `osForceCreateLink` (Q541): the pin's body at `LSLSystemAPI.cs`
    /// 12631-12635, `OsslCheck(TlVeryLow, "osForceCreateLink")` and then
    /// `CreateLinkCore(target, parent)`.
    ///
    /// The gate is the pin's two tests in its order: the generated arm ran the
    /// master switch, and [`Scene::scene_gated`] runs the per-function test
    /// against the same nil-host caller and [`NoWorld`] every other scene call
    /// runs, so the shipped estate line at `osslDefaultEnable.ini` 159 refuses
    /// every caller on a region running it (D229). What runs after the gate is
    /// the core and nothing else — no inventory item, no
    /// `PERMISSION_CHANGE_LINKS` mask, no granter, no `CanEditObject` on
    /// either object, and no shout, because 12634 calls the core as a
    /// statement and drops the string it returns (6844-6845).
    ///
    /// The null host and an attached host are the core's own first test
    /// (6849), so they are answered here only through it; a gone part is the
    /// bridge's own, as every scene call's is.
    fn scene_force_create_link(&self, call: &SceneCall) -> SceneAnswer {
        self.scene_gated(ThreatLevel::VeryLow, "osForceCreateLink", || {
            let gone = SceneAnswer::Value(SceneValue::Void);
            let Some(local_id) = self.scene_owner_local(&call.owner) else {
                return gone;
            };
            let Some(target_text) = call.args.texts.first() else {
                // The generated arm checked the marker's counts before the
                // bridge ran; a call without its target is the shape that
                // check cannot produce.
                return SceneAnswer::Failed("osForceCreateLink arrived without its target".into());
            };
            let Some(&parent) = call.args.ints.first() else {
                return SceneAnswer::Failed("osForceCreateLink arrived without its parent".into());
            };
            let target_text = String::from_utf8_lossy(target_text);
            match self.create_link_core(local_id, &target_text, parent) {
                // `ScriptSleep(1000)` (6876) is the core's own and runs on the
                // success path only.
                LinkCore::Linked => SceneAnswer::ValueDelayed {
                    value: SceneValue::Void,
                    sleep_ms: 1000,
                    shout: None,
                },
                // 6844-6845: "osForceCreateLink stays silent, as YEngine's
                // CreateLink". Both other shapes are silent too — the pin
                // returns without shouting on either.
                LinkCore::Silent | LinkCore::Refused => gone,
            }
        })
    }

    /// `osForceBreakLink` (Q541): the pin's body at `LSLSystemAPI.cs`
    /// 12638-12642, `OsslCheck(TlVeryLow, "osForceBreakLink")` and then
    /// `BreakLinkCore(linknum)`.
    ///
    /// The gate is the row's table above: the master switch in the generated
    /// arm, the per-function test here against the shipped estate line at
    /// `osslDefaultEnable.ini` 99. The core then answers the link number with
    /// none of `llBreakLink`'s item or mask checks (6886-6893 — it has no
    /// granter gate, which `llCreateLink` and `llBreakAllLinks` both carry), and
    /// with no modify bit and no sitter stand-up, because
    /// `BreakLinkCore` (6899-6955) carries neither where YEngine's
    /// `LSL_Api.BreakLink` (5013-5097) carries both.
    fn scene_force_break_link(&self, call: &SceneCall) -> SceneAnswer {
        self.scene_gated(ThreatLevel::VeryLow, "osForceBreakLink", || {
            let gone = SceneAnswer::Value(SceneValue::Void);
            let Some(local_id) = self.scene_owner_local(&call.owner) else {
                return gone;
            };
            let Some(&linknum) = call.args.ints.first() else {
                return SceneAnswer::Failed(
                    "osForceBreakLink arrived without its link number".into(),
                );
            };
            self.break_link_core(local_id, linknum)
        })
    }

    /// `osForceBreakAllLinks` (Q541): the pin's body at `LSLSystemAPI.cs`
    /// 12645-12649, `OsslCheck(TlVeryLow, "osForceBreakAllLinks")` and then
    /// `BreakAllLinksCore()`.
    ///
    /// The gate is the row's table above: the master switch in the generated
    /// arm, the per-function test here against the shipped estate line at
    /// `osslDefaultEnable.ini` 98. The core then delinks every child with the
    /// `Changed.LINK` event inside the loop (6995-6999) and runs no
    /// `ScriptSleep`, sets no `HasGroupChanged` and schedules no full update,
    /// so the call carries no pause of its own — which is the difference the
    /// pin's test at `NumbersFormattingTests.cs` 434-442 witnesses with
    /// `PermsMask = 0` and `Assert.Empty(r.Errors)`.
    fn scene_force_break_all_links(&self, call: &SceneCall) -> SceneAnswer {
        self.scene_gated(ThreatLevel::VeryLow, "osForceBreakAllLinks", || {
            let gone = SceneAnswer::Value(SceneValue::Void);
            let Some(local_id) = self.scene_owner_local(&call.owner) else {
                return gone;
            };
            self.break_all_links_core(local_id)
        })
    }

    // ── The cores, as the pin states them ─────────────────────────────────

    /// `CreateLinkCore` (6847-6878): the door `llCreateLink` and
    /// `osForceCreateLink` both take, and the whole of what
    /// [`Self::scene_force_create_link`] runs after its gate.
    ///
    /// The order is the pin's: the null host and the attached group (6849),
    /// the target's parse and zero key (6851), the target part's existence and
    /// its group (6852-6853), the target group's attachment (6854), then the
    /// two owner and rights checks at 6857-6860 — the shared owner and both
    /// roots' `OwnerMask & Modify`, the modify bit read off each root as the
    /// pin reads it — then the already-one-linkset no-op (6865), then the link
    /// itself. `parent != 0` keeps the script's own group and takes the target
    /// into it (6862-6863), as SL documents and YEngine does; zero takes the
    /// target's group and brings the script's into it.
    ///
    /// The core answers no text: the pin's own return value is the refusal
    /// string `llCreateLink` shouts and `osForceCreateLink` drops (6835-6836,
    /// 6844-6845), and this row ports the door that drops it. The commit, the
    /// event and the schedule run in the pin's post order over the plans Q507
    /// established, and the caller owes the `ScriptSleep(1000)` this core's
    /// 6876 runs.
    fn create_link_core(&self, local_id: u32, target_text: &str, parent: i32) -> LinkCore {
        // 6849: `m_host?.ParentGroup == null || m_host.ParentGroup.IsAttachment`.
        if self.objects.is_attachment(local_id) {
            return LinkCore::Silent;
        }
        let Some(root) = self.objects.root_local(local_id) else {
            return LinkCore::Silent;
        };
        let Some(parts) = self.live_group_parts(root) else {
            return LinkCore::Silent;
        };
        // 6851: `!UUID.TryParse(target, out targetUUID) || targetUUID == UUID.Zero`.
        // The parse is [`try_parse_uuid`], the transcription of the pin's
        // `UUID.TryParse` (`UUID.cs` 846-1056): leading and trailing spaces, and
        // the hyphenated or the bare spelling, all carried — as
        // `frame/scene_link_object_message.rs` 215-217 records for the same
        // shape of argument — and it is the parser `scene_create_link` runs on
        // this same core's target, so the forced twin and the `ll` twin answer
        // one text one way. The two count calls below read their key through
        // [`counts_key`], this crate's other port of the same pin call; that
        // function names why one file carries two, and the refusals' spelling
        // table holds both to the answers the pinned C# recorded.
        let Some(target) = try_parse_uuid(target_text).filter(|target| *target != Uuid::nil())
        else {
            return LinkCore::Refused;
        };
        // 6852-6854: the target part, its group, and the group's attachment.
        let Some(target_local) = self.objects.local_id_of_uuid(target) else {
            return LinkCore::Refused;
        };
        let Some(target_root) = self.objects.root_local(target_local) else {
            return LinkCore::Refused;
        };
        if self.objects.is_attachment(target_local) {
            return LinkCore::Refused;
        }
        let Some(target_parts) = self.live_group_parts(target_root) else {
            return LinkCore::Refused;
        };
        // 6857-6860: the two owner and rights checks the core keeps.
        let owner = parts[0].owner_id;
        if owner != target_parts[0].owner_id
            || parts[0].owner_mask & ferroan_types::PERM_MODIFY == 0
            || target_parts[0].owner_mask & ferroan_types::PERM_MODIFY == 0
        {
            return LinkCore::Refused;
        }
        // 6865: `group1 == group2` — already one linkset, no event, no
        // schedule and no sleep.
        if root == target_root {
            return LinkCore::Silent;
        }
        // 6862-6863 and 6870-6874.
        let (mine, theirs, surviving_root) = if parent != 0 {
            (parts, target_parts, root)
        } else {
            (target_parts, parts, target_root)
        };
        let plan = link::plan_create_link(
            mine,
            theirs,
            self.objects.linkset_capacity(),
            !self.viewers.is_empty(),
        );
        // The surviving C# group object keeps its inventory metadata; the
        // commit runs, the LINK event rides the surviving group's parts in the
        // pin's post order, and the group-level full update's offers follow.
        let meta = self.objects.group_meta(surviving_root);
        self.commit_parts(&plan.group.parts, &plan.group.schedules, meta);
        for posted in &plan.changed {
            self.post_part_changed(posted.part, Self::lsl_fire_mask(posted.fire));
        }
        self.offer_scheduled(&plan.group.parts, &plan.group.schedules);
        LinkCore::Linked
    }

    /// `BreakLinkCore` (6899-6955): the door `llBreakLink` and
    /// `osForceBreakLink` both take, and the whole of what
    /// [`Self::scene_force_break_link`] runs after its gate.
    ///
    /// The order is the pin's: the null host and the attached group (6901),
    /// then `LINK_ROOT`, which delinks every child in link order, fires the
    /// event on the root that remains and re-links more than one child under
    /// the first of them (6904-6928); then `linknum < LINK_THIS` (6934), the
    /// three set shapes that name no single prim (6938-6941), `LINK_THIS` as
    /// the script's own prim (6942-6944) and the group's own
    /// `GetLinkNumPart` resolution for any other number (6946); then the
    /// null part (6950) and the root's "can't break root this way" refusal
    /// (6951). Every refusal is the pin's silent return, and the two commits
    /// run through [`Scene::run_lsl_delink`] over the plans Q507 established.
    ///
    /// There is no modify check and no sitter stand-up here, because there is
    /// none in the pin's core: YEngine's `LSL_Api.BreakLink` (5013-5097)
    /// carries both (5023 and 5045-5047, 5091-5093) and Phlox's does not, and
    /// Ferroan follows Phlox (D124).
    fn break_link_core(&self, local_id: u32, linknum: i32) -> SceneAnswer {
        let gone = SceneAnswer::Value(SceneValue::Void);
        // 6901.
        if self.objects.is_attachment(local_id) {
            return gone;
        }
        let Some(root) = self.objects.root_local(local_id) else {
            return gone;
        };
        let Some(parts) = self.live_group_parts(root) else {
            return gone;
        };
        let clients = !self.viewers.is_empty();
        if linknum == LINK_ROOT {
            // 6904-6928: the children delink in link order, the broken group
            // fires on the root that remains, and more than one child
            // re-links under the first.
            let plan = link::plan_lsl_break_root(parts, self.objects.linkset_capacity(), clients);
            return self.run_lsl_delink(root, plan);
        }
        // 6931-6951: the link constants and the invalid numbers. LINK_THIS is
        // the script's own prim; the three set shapes name no single prim;
        // anything below LINK_THIS is invalid. (-1 is LINK_SET, not LINK_THIS.)
        let child = if linknum < LINK_THIS
            || matches!(linknum, LINK_SET | LINK_ALL_OTHERS | LINK_ALL_CHILDREN)
        {
            None
        } else if linknum == LINK_THIS {
            Some(local_id)
        } else {
            // `parentGroup.GetLinkNumPart(linknum)` (6946), the resolution
            // [`Scene::get_link_parts`]'s numeric branch carries.
            self.get_link_parts(local_id, linknum)
                .into_iter()
                .next()
                .map(|part| part.local_id)
        };
        let Some(child) = child else {
            return gone;
        };
        // 6951: the root cannot break this way.
        if child == root {
            return gone;
        }
        let plan = link::plan_lsl_break_part(parts, child, clients);
        self.run_lsl_delink(root, plan)
    }

    /// `BreakAllLinksCore` (6985-7000): the door `llBreakAllLinks` and
    /// `osForceBreakAllLinks` both take, and the whole of what
    /// [`Self::scene_force_break_all_links`] runs after its gate.
    ///
    /// The null host and the attached group (6987), then `PrimCount < 2`
    /// (6990) — a solo runs nothing — then every child delinked with the
    /// `Changed.LINK` event **inside** the loop (6995-6999). No modify check,
    /// no `HasGroupChanged`, no `ScheduleGroupForFullUpdate` and no
    /// `ScriptSleep`, because the pin's core runs none of the four; and no
    /// sitter stand-up, where YEngine's `LSL_Api.BreakAllLinks` (5113-5129)
    /// does.
    fn break_all_links_core(&self, local_id: u32) -> SceneAnswer {
        let gone = SceneAnswer::Value(SceneValue::Void);
        // 6987.
        if self.objects.is_attachment(local_id) {
            return gone;
        }
        let Some(root) = self.objects.root_local(local_id) else {
            return gone;
        };
        let Some(parts) = self.live_group_parts(root) else {
            return gone;
        };
        // 6990.
        if parts.len() < 2 {
            return gone;
        }
        let plan = link::plan_lsl_break_all(parts, !self.viewers.is_empty());
        self.run_lsl_delink(root, plan)
    }

    // ── The five reads ────────────────────────────────────────────────────

    /// `osGetLinkNumber` (Q541): the pin's body at `LSLSystemAPI.cs`
    /// 14038-14044 — the bare `OsslCheck()` master switch, which the generated
    /// arm ran, then `m_host?.ParentGroup`, `-1` for a null or deleted group
    /// and otherwise `sog.GetLinkNumber(name)`.
    ///
    /// There is no per-function test here and no `Allow_osGetLinkNumber` line
    /// in the shipped `osslDefaultEnable.ini`: the pin's comment at 14037 says
    /// "master switch" and the file carries no line for it, so this handler
    /// runs the second gate test no other body in the row does. A gone host and
    /// a gone group both answer -1, as 14041-14042 does.
    fn scene_os_get_link_number(&self, call: &SceneCall) -> SceneAnswer {
        let answered = |link: i32| SceneAnswer::Value(SceneValue::Int(link));
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return answered(-1);
        };
        let Some(root) = self.objects.root_local(local_id) else {
            return answered(-1);
        };
        let Some(parts) = self.live_group_parts(root) else {
            return answered(-1);
        };
        let Some(text) = call.args.texts.first() else {
            // The generated arm checked the marker's counts before the bridge
            // ran; a call without its name is the shape that check cannot
            // produce.
            return SceneAnswer::Failed("osGetLinkNumber arrived without its name".into());
        };
        let name = String::from_utf8_lossy(text);
        answered(self.group_link_number(root, &parts, &name))
    }

    /// `SceneObjectGroup.GetLinkNumber` (`SceneObjectGroup.cs` 6877-6935),
    /// over the group whose root is `root` and whose parts are `parts`.
    ///
    /// The order is the pin's: an empty name and the two default prim names
    /// answer -1 (6879-6880); the name map holds the **lowest** link number of
    /// every named part, skipping the parts whose own name is empty or one of
    /// those two (6887-6907); a name the map holds answers from it (6910-6914);
    /// and a name no part holds takes the sitting avatars' numbers, which start
    /// at `m_parts.Count + 1` and run through `m_sittingAvatars` in its own
    /// order (6918-6931). Anything else answers -1 (6934).
    ///
    /// Ferroan holds no map and no memo — the pin's two fields at 6873-6875,
    /// cleared together by `InvalidatePartsLinkMaps` (6937-6946) — so the read
    /// is fresh per call, which is what the map answers after every
    /// invalidation. The sit order is [`Scene::identity_sitters`]'s, sorted by
    /// agent id where the pin orders by sit order; docs/found/Q495.md records
    /// the divergence and the row's recording seats one avatar.
    fn group_link_number(&self, root: u32, parts: &[ObjectPart], name: &str) -> i32 {
        // 6879-6880.
        if name.is_empty() || name == "Object" || name == "Primitive" {
            return -1;
        }
        // 6887-6907: the lowest link number of every named part. The pin's map
        // is a `Dictionary<string,int>`; a `BTreeMap` answers the same
        // lookups and keeps the build order deterministic where the pin's
        // enumeration order does not matter, because the value kept is the
        // minimum and not the first.
        let mut by_name: BTreeMap<&str, i32> = BTreeMap::new();
        for part in parts {
            let part_name = part.name.as_str();
            if part_name.is_empty() || part_name == "Object" || part_name == "Primitive" {
                continue;
            }
            match by_name.get(part_name) {
                Some(&kept) if kept <= part.link_num => {}
                _ => {
                    by_name.insert(part_name, part.link_num);
                }
            }
        }
        // 6910-6914.
        if let Some(&link) = by_name.get(name) {
            return link;
        }
        // 6918-6931: the sitting avatars take the numbers after the last prim.
        // The pin counts `j` from `m_parts.Count + 1` and advances it with `i`,
        // so the numbers run consecutively through the sit list and the loop
        // ends with the list; zipping the two reads as the pin does.
        let sitters = self.identity_sitters(root);
        for (link, sitter) in (parts.len() as i32 + 1..).zip(sitters.iter()) {
            let avatar = self
                .presences
                .get(sitter)
                .map(|avatar| self.presence_name(*sitter, avatar));
            if avatar.as_deref() == Some(name) {
                return link;
            }
        }
        // 6934.
        -1
    }

    /// `osGetPrimCount()` (Q541): the pin's body at `LSLSystemAPI.cs` 14183,
    /// `m_host?.ParentGroup?.PrimCount ?? 0`, over
    /// `SceneObjectGroup.PrimCount` (`SceneObjectGroup.cs` 620-624,
    /// `m_parts.Count`).
    ///
    /// Ungated: the pin's comment at 14182 says "ungated upstream", the body
    /// runs no `OsslCheck` and the shipped file carries no
    /// `Allow_osGetPrimCount` line, so the marker carries `gate=none` and this
    /// handler runs no test. Seated avatars are **not** added — the difference
    /// from `llGetNumberOfPrims` (1841-1846) — and a gone host and a gone group
    /// both answer 0 through the `?? 0`.
    fn scene_os_get_prim_count(&self, call: &SceneCall) -> SceneAnswer {
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return SceneAnswer::Value(SceneValue::Int(0));
        };
        let Some(root) = self.objects.root_local(local_id) else {
            return SceneAnswer::Value(SceneValue::Int(0));
        };
        let members = self.objects.group_local_ids(root).unwrap_or_default();
        SceneAnswer::Value(SceneValue::Int(members.len() as i32))
    }

    /// `osGetPrimCount(key)` (Q541): the pin's body at `LSLSystemAPI.cs`
    /// 14186-14190 — 0 for a key that does not parse, is the zero key or names
    /// no part here, and otherwise the addressed part's
    /// `ParentGroup.PrimCount`, any part of the scene root or child and the
    /// whole group's count.
    ///
    /// This is `llGetObjectPrimCount`'s body (11369-11374) with the zero key
    /// and a null world added to its guard (14188) and `TryGetSceneObjectPart`'s
    /// ternary in place of that body's `?.` and `?? 0` chain (14189); the pin
    /// carries the two separately, and Ferroan carries them separately too, in
    /// the row that owns each. Ungated as above, and the seated avatars are not
    /// added.
    ///
    /// The key is [`counts_key`]'s, which names the parse and why the create
    /// core's target is resolved by a second port of the same pin call.
    fn scene_os_get_prim_count_key(&self, call: &SceneCall) -> SceneAnswer {
        let answered = |count: usize| SceneAnswer::Value(SceneValue::Int(count as i32));
        let Some(target) = call.args.texts.first() else {
            // The generated arm checked the marker's counts before the bridge
            // ran; a call without its key is the shape that check cannot
            // produce.
            return SceneAnswer::Failed("osGetPrimCount arrived without its key".into());
        };
        // 14188's `!UUID.TryParse(...) || id == UUID.Zero || World == null`.
        let Some(key) = counts_key(target) else {
            return answered(0);
        };
        let Some(local) = self.objects.local_id_of_uuid(key) else {
            return answered(0);
        };
        let Some(root) = self.objects.root_local(local) else {
            return answered(0);
        };
        answered(
            self.objects
                .group_local_ids(root)
                .map_or(0, |members| members.len()),
        )
    }

    /// `osGetSittingAvatarsCount()` (Q541): the pin's body at
    /// `LSLSystemAPI.cs` 14193,
    /// `m_host?.ParentGroup?.GetSittingAvatarsCount() ?? 0`, over
    /// `SceneObjectGroup.GetSittingAvatarsCount` (6777-6781), the length of the
    /// group's sitting list under its own lock. The remarks at 6774 say what it
    /// covers: "This applies to all sitting avatars whether there is a sit
    /// target set or not."
    ///
    /// Ungated as the row's table says, and the answer is the same list
    /// `llGetNumberOfPrims` adds to its prim count, so the two disagree by
    /// exactly the seated avatars — as they do on the pin.
    fn scene_os_get_sitting_avatars_count(&self, call: &SceneCall) -> SceneAnswer {
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return SceneAnswer::Value(SceneValue::Int(0));
        };
        let Some(root) = self.objects.root_local(local_id) else {
            return SceneAnswer::Value(SceneValue::Int(0));
        };
        SceneAnswer::Value(SceneValue::Int(self.identity_sitters(root).len() as i32))
    }

    /// `osGetSittingAvatarsCount(key)` (Q541): the pin's body at
    /// `LSLSystemAPI.cs` 14196-14200 — 0 for a key that does not parse, is the
    /// zero key or names no part here, and otherwise the addressed part's
    /// `ParentGroup.GetSittingAvatarsCount()`. Ungated, and the sit order is
    /// [`Scene::identity_sitters`]'s as in
    /// [`Self::group_link_number`]; a count is order-free besides.
    ///
    /// The key is [`counts_key`]'s, the one the prim count reads, so the two
    /// answer a spelling alike.
    fn scene_os_get_sitting_avatars_count_key(&self, call: &SceneCall) -> SceneAnswer {
        let Some(target) = call.args.texts.first() else {
            // The generated arm checked the marker's counts before the bridge
            // ran; a call without its key is the shape that check cannot
            // produce.
            return SceneAnswer::Failed("osGetSittingAvatarsCount arrived without its key".into());
        };
        // 14198's guard, the same text 14188 carries; [`counts_key`] names why.
        let Some(key) = counts_key(target) else {
            return SceneAnswer::Value(SceneValue::Int(0));
        };
        let Some(local) = self.objects.local_id_of_uuid(key) else {
            return SceneAnswer::Value(SceneValue::Int(0));
        };
        let Some(root) = self.objects.root_local(local) else {
            return SceneAnswer::Value(SceneValue::Int(0));
        };
        SceneAnswer::Value(SceneValue::Int(self.identity_sitters(root).len() as i32))
    }
}
