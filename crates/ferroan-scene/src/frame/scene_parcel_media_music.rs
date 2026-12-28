// Copyright (c) InWorldz Halcyon Developers
// Copyright (c) Contributors, http://opensimulator.org/
//
// Ported from LSL_Api.cs
// Massively adapted by InWorldz, LLC in March 2011
//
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
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//     (llSetParcelMusicURL 10886-10894, llGetParcelMusicURL 10896-10902,
//       llParcelMediaCommandList 10904-11060 and llParcelMediaQuery
//       11062-11098, the HasParcelPowers gate 11149-11164 the first three ask
//       through, and the HasGroupPower leg 11167-11172 that gate calls)
//   OpenSim-NGC/OpenSim-Tranquillity @
//     7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: the four bodies keep the pin's order, its nine
// argument-type refusals and its `parameter do not supported yet` grammar rule
// by rule, with the pin's lines cited at every step, and the shout texts are
// the strings `fixtures/script-oracle/parcel-media-music.txt` records from the
// pin's own engine rather than a transcription. Three divergences are
// Ferroan's and not the pin's, and `docs/found/Q491.md` records each: the
// write replaces the in-memory parcel and posts no land-update event, where
// the pin's `TriggerLandObjectUpdated` (11047) fires `OnLandObjectAdded` and
// three modules subscribe; one shout is kept per call where the pin shouts
// once per element; and a refusal on the code element's conversion answers
// `SceneAnswer::Failed` and drops the shouts already accumulated. The element
// read calls this repository's own probed ports of the pin's two conversions
// (`crates/ferroan-scripting/src/functions/net.rs`, the ports of
// `Util.Encoding.CastToInt` and `Util.LslConvert.FloatToInteger` that
// `Types.LSLList.GetLSLIntegerItem` 414-435 reaches), and those carry their
// own source notices in that crate, so no second origin enters this header.
// YEngine's four copies at
// `Source/OpenSim.Region.ScriptEngine.Shared/Api/LSL_Api.cs` were read and are
// not followed: they differ on the gate, the URL validation, the stored writes
// and the query's Size arm.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q491's four parcel media and music calls (P4.G10.5): `llSetParcelMusicURL`,
//! `llGetParcelMusicURL`, `llParcelMediaCommandList` and `llParcelMediaQuery`.
//!
//! The pin's bodies are the Phlox engine's own, at
//! `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` 10886-10894, 10896-10902,
//! 10904-11060 and 11062-11098 at Pin10 `7dbaf74dd6`, because Phlox is the
//! reference for script results (D124) and the row's recording is the
//! script-oracle's, which runs that engine. YEngine's copies
//! (`Source/OpenSim.Region.ScriptEngine.Shared/Api/LSL_Api.cs` 11853-11864,
//! 11866-11875, 14021-14287 and 14289-14338) differ on every one of the four —
//! the gate, the URL validation, the stored writes, the query's Size arm and
//! the command packet's flags — and [docs/found/Q491.md] records each
//! difference rather than following it.
//!
//! Two halves meet here. The land is P5.1b's stored parcel
//! ([`crate::parcels::Parcel`]'s eight media fields and `music_url`), which
//! Q661 (P5.71) left readable and unwritten; the packets are Q661's
//! [`crate::parcel_media`], whose two builders and recipient walk this row
//! calls for the first time. The write is the frame's own: the map is replaced
//! through [`crate::parcels::ParcelMap::replaced`] the way
//! [`Scene::apply_parcel_properties`] replaces it, so the stored field moves
//! and every later read of it — a viewer's parcel info, this row's own
//! `llGetParcelMusicURL` — sees the new value. Ferroan persists nothing: the
//! write replaces the in-memory map and posts no land-update event. The pin
//! does, and the reason is the one this file must not blur — its
//! `TriggerLandObjectUpdated` (11047) is one line calling
//! `TriggerLandObjectAdded` (`EventManager.cs` 2057-2060), which fires
//! `OnLandObjectAdded`, and three modules in the pin's tree subscribe to it:
//! `Scene.cs` 953 binds `simDataService.StoreLandObject`, so a media write
//! there is stored and survives a reload; `PrimCountModule.cs` 90 taints the
//! parcel's prim count; and `PhloxEngine.cs` 479 re-asks the scheduler for a
//! parcel check. [docs/found/Q491.md] records the divergence and what the
//! recording cannot show of it.
//!
//! The gate is Phlox's own `HasParcelPowers` (11149-11164), not the
//! `PermissionsModule.CanEditParcelProperties` the parcel edit paths port: it
//! answers false for no land and for the nil agent, then the owner, then the
//! group-owned parcel's group, then the estate manager or owner, then
//! `World.Permissions.IsGod`. [`Scene::parcel_owner_permission`] is a
//! different rule and is not this row's.
//!
//! [docs/found/Q491.md]: ../../../../docs/found/Q491.md

use super::*;
use ferroan_scripting::{cast_to_int, float_to_integer};

/// `GroupPowers.ChangeMedia` (OpenMetaverse `GroupPowers`, the
/// `UtopiaSkye.OpenMetaverse` 1.2.9 assembly the pin links), the power all
/// three gated calls ask for (`LSLSystemAPI.cs` 10890, 10909 and 11067).
/// [`crate::parcels::edit::powers::CHANGE_MEDIA`] carries the same value for
/// the parcel edit paths; this row names it beside its own citation because
/// the gate it feeds is Phlox's and not the module's.
const PARCEL_MEDIA_POWER: u64 = 1_048_576;

/// `GroupPowers.AllowSetHome` (268435456 in the same assembly, read by
/// reflection over its net10.0 library), the one power
/// `HasParcelPowers`'s non-group-owned arm tests (11159-11161). No call in
/// this row asks for it — all three pass `ChangeMedia` — so the arm is
/// unreachable here and is carried for the shape of the port, not for a
/// reading.
const ALLOW_SET_HOME_POWER: u64 = 268_435_456;

/// The wake the three sleeping calls leave: `ScriptSleep(2000)` at
/// `LSLSystemAPI.cs` 10893, 11059 and 11096. The fourth,
/// `llGetParcelMusicURL` (10896-10902), runs none, and neither does any
/// refusal, which answers before its sleep.
const PARCEL_MEDIA_SLEEP_MS: u32 = 2_000;

/// `ParcelMediaCommandEnum` (`OpenSim.Framework/ParcelMediaCommandEnum.cs`
/// 30-45), the thirteen names the command walk switches on.
/// [`crate::parcel_media::command`] carries the same thirteen as the packet's
/// `uint`; this table adds the names, which the pin's `default` arm prints
/// through `command.ToString()` (11018) and the query's does at 11090.
fn command_name(code: i32) -> String {
    let name = match code {
        0 => "Stop",
        1 => "Pause",
        2 => "Play",
        3 => "Loop",
        4 => "Texture",
        5 => "Url",
        6 => "Time",
        7 => "Agent",
        8 => "Unload",
        9 => "AutoAlign",
        10 => "Type",
        11 => "Size",
        12 => "Desc",
        _ => return code.to_string(),
    };
    name.to_owned()
}

/// The calling part's own two fields the four bodies read, and the parcel the
/// lookup answers under them.
pub(super) struct ParcelMediaHost {
    /// `m_host.AbsolutePosition` (`SceneObjectPart.cs` 1367), the position the
    /// pin truncates to integer metres for `GetLandObject(float, float)`.
    pub(super) position: [f32; 3],
    /// `m_host.OwnerID`, the agent every gate asks about.
    pub(super) owner: Uuid,
}

impl Scene {
    /// Q491's four ids, dispatched from [`Scene::scene_call`]'s one arm. The
    /// row's own file holds the walk so `frame.rs` carries the module line and
    /// the arm and no body (Q795c's split is in flight over that file).
    pub(super) fn scene_parcel_media_music(&mut self, call: &SceneCall) -> SceneAnswer {
        match call.func {
            SCENE_SET_PARCEL_MUSIC_URL => self.scene_set_parcel_music_url(call),
            SCENE_GET_PARCEL_MUSIC_URL => self.scene_get_parcel_music_url(call),
            SCENE_PARCEL_MEDIA_COMMAND_LIST => self.scene_parcel_media_command_list(call),
            SCENE_PARCEL_MEDIA_QUERY => self.scene_parcel_media_query(call),
            other => SceneAnswer::Failed(
                format!("the parcel media dispatch was called with id {other}").into(),
            ),
        }
    }

    /// The pin's null host: `m_host` is the part the drive runs in, and a scene
    /// call whose owner names no live part is the shape Q432c documents. The
    /// pin's four bodies would throw on `m_host.AbsolutePosition`; Ferroan
    /// answers each call's neutral — nothing spoken, no stored write, no sleep
    /// — and [docs/found/Q491.md] records the difference.
    pub(super) fn parcel_media_host(&self, call: &SceneCall) -> Option<ParcelMediaHost> {
        let local_id = self.scene_owner_local(&call.owner)?;
        let part = self.objects.script_part(local_id)?;
        let pose = self.objects.part_pose(local_id)?;
        Some(ParcelMediaHost {
            position: pose.world_position,
            owner: part.owner_id,
        })
    }

    /// `World.LandChannel.GetLandObject(m_host.AbsolutePosition.X,
    /// m_host.AbsolutePosition.Y)` (10888-10889, 10898-10899, 10906-10907 and
    /// 11065-11066): the lookup truncates to the integer metre and answers nothing
    /// outside the region or outside every band, which
    /// [`crate::parcels::ParcelMap::at_metres`] does the same way.
    pub(super) fn parcel_media_land(
        &self,
        host: &ParcelMediaHost,
    ) -> Option<&crate::parcels::Parcel> {
        self.parcels
            .as_ref()?
            .at_metres(host.position[0], host.position[1])
    }

    /// `HasParcelPowers(UUID user, ILandObject parcel, ulong? powers)`
    /// (`LSLSystemAPI.cs` 11149-11164), in its own order.
    ///
    /// The pin's `powers` is nullable and every one of this row's three call
    /// sites passes `(ulong)GroupPowers.ChangeMedia`, so the
    /// `powers.HasValue` test at 11157 is always true here and the arm at
    /// 11159-11161 is always false; both are carried as the shape of the port
    /// reads, and the second's power is [`ALLOW_SET_HOME_POWER`].
    ///
    /// `World.GetScenePresence`'s two group legs read the groups module
    /// through [`HasGroupPower`] (11167-11172), which Ferroan answers from the
    /// login membership cache [`Scene::login_groups`] reads — the same mapping
    /// [`Scene::apply_parcel_properties`] makes, and so blind to an owner who
    /// is not a logged-in viewer. [docs/found/Q491.md] records that.
    fn parcel_has_powers(&self, user: Uuid, land: Option<&crate::parcels::Parcel>) -> bool {
        // `LandData land = parcel?.LandData; if (land == null || user.IsZero())
        // return false;` (11151-11152).
        let Some(land) = land else { return false };
        if user.is_nil() {
            return false;
        }
        // `if (land.OwnerID == user) return true;` (11153).
        if land.owner == user {
            return true;
        }
        if land.group_owned {
            // `if (land.GroupID == user) return true;` (11156), then the
            // membership leg at 11157.
            if land.group == user {
                return true;
            }
            if !land.group.is_nil() && self.parcel_has_group_power(land.group, user) {
                return true;
            }
        } else if !land.group.is_nil()
            && PARCEL_MEDIA_POWER == ALLOW_SET_HOME_POWER
            && self.parcel_has_group_power(land.group, user)
        {
            // 11159-11161. Unreachable at `ChangeMedia`; the comparison above
            // is the pin's `powers == (ulong)GroupPowers.AllowSetHome`.
            return true;
        }
        // `if (World.RegionInfo.EstateSettings.IsEstateManagerOrOwner(user))
        // return true;` (11162), which [`ParcelMap::is_estate_staff`] ports.
        if self
            .parcels
            .as_ref()
            .is_some_and(|map| map.is_estate_staff(user))
        {
            return true;
        }
        // `return World.Permissions.IsGod(user);` (11163).
        self.is_god(user)
    }

    /// `HasGroupPower(UUID group, UUID user, ulong powers)` (11167-11172): no
    /// membership answers false, a request whose `powers` is 0 is answered by
    /// any membership at all, and otherwise any requested bit held is. The
    /// middle arm's power is not a parameter here — both call sites ask for
    /// [`PARCEL_MEDIA_POWER`], which is the row's one power and never 0 — so
    /// the comparison is carried as the shape of the port reads and the
    /// compiler folds it away, the same decision `parcel_has_powers`'s doc
    /// records for the pin's 11159-11161 arm.
    fn parcel_has_group_power(&self, group: Uuid, user: Uuid) -> bool {
        let groups = self.login_groups(user);
        let Some(held) = groups.get(&group).copied() else {
            return false;
        };
        PARCEL_MEDIA_POWER == 0 || (held & PARCEL_MEDIA_POWER) != 0
    }

    /// The stored parcel as an owned value, for the command walk to read its
    /// eight starting fields from and the write to replace.
    fn parcel_media_stored(&self, host: &ParcelMediaHost) -> Option<crate::parcels::Parcel> {
        self.parcel_media_land(host).cloned()
    }

    /// One stored field write: the map replaced through
    /// [`crate::parcels::ParcelMap::replaced`], the way
    /// [`Scene::apply_parcel_properties`] replaces it, and the land store write
    /// [`Scene::stored_land_write`] builds for that replacement. `None` when the
    /// frame holds no parcel map or the parcel is no longer in it, which answers
    /// the call's neutral rather than a guess.
    ///
    /// The write is handed back and not queued here, because the two rows that
    /// write through this helper differ on it: Q491's bodies drop it as they did
    /// before, and Q521's [`Scene::land_set_parcel_url`] queues it, the pin's
    /// `UpdateLandObject` (2039 / 2064) raising the store through the event
    /// chain from that one body.
    pub(super) fn parcel_media_store(
        &mut self,
        local_id: i32,
        write: impl FnOnce(&mut crate::parcels::Parcel),
    ) -> Option<crate::persist::StoredLand> {
        let Some(map) = self.parcels.clone() else {
            return None;
        };
        let Some(current) = map.by_local_id(local_id) else {
            return None;
        };
        let mut updated = current.clone();
        write(&mut updated);
        let Some(next) = map.replaced(local_id, updated) else {
            return None;
        };
        let queued = Self::stored_land_write(&next, local_id);
        self.parcels = Some(Arc::new(next));
        queued
    }

    /// `llSetParcelMusicURL` (10886-10894): the gate, then
    /// `LandData.MusicURL = url ?? string.Empty`, then
    /// `TriggerLandObjectUpdated`, then `ScriptSleep(2000)`.
    ///
    /// The gate's refusal answers at 10890 **before** the sleep, so a refused
    /// call leaves the script running and the wake untouched; the pin's
    /// `SetMusicUrl` URI validation is YEngine's and is not here, so a URL the
    /// pin would refuse is stored as it is written.
    fn scene_set_parcel_music_url(&mut self, call: &SceneCall) -> SceneAnswer {
        let Some(host) = self.parcel_media_host(call) else {
            return SceneAnswer::Value(SceneValue::Void);
        };
        let local_id = self.parcel_media_land(&host).map(|parcel| parcel.local_id);
        let Some(local_id) = local_id else {
            // No land: `HasParcelPowers` answers false at 11151-11152.
            return SceneAnswer::Value(SceneValue::Void);
        };
        if !self.parcel_has_powers(host.owner, self.parcel_media_land(&host)) {
            return SceneAnswer::Value(SceneValue::Void);
        }
        let Some(url) = call.args.texts.first() else {
            return SceneAnswer::Failed("llSetParcelMusicURL arrived without its url".into());
        };
        let url = strict_text(url);
        self.parcel_media_store(local_id, |parcel| {
            // `LandData.MusicURL = url ?? string.Empty` (10891): an LSL string
            // is never null here, and the empty text is the empty field. The
            // field is an `Arc<str>` since Q696's retype, so the text is shared
            // into it rather than moved as a `String`.
            parcel.music_url = Arc::from(url);
        });
        SceneAnswer::ValueDelayed {
            value: SceneValue::Void,
            sleep_ms: PARCEL_MEDIA_SLEEP_MS,
            shout: None,
        }
    }

    /// `llGetParcelMusicURL` (10896-10902): the lookup, `land == null` answering
    /// the empty text, then `LandData.MusicURL ?? string.Empty`. **No gate and
    /// no sleep**, so a part on a parcel it does not own reads the stored URL
    /// and the call leaves the script running.
    fn scene_get_parcel_music_url(&self, call: &SceneCall) -> SceneAnswer {
        let text = self
            .parcel_media_host(call)
            .and_then(|host| {
                self.parcel_media_land(&host)
                    // `Arc<str>` since Q696's retype: the read hands the frame's
                    // own text to the answer, so it takes an owned copy of the
                    // shared field rather than cloning the `Arc`.
                    .map(|land| land.music_url.as_ref().to_owned())
            })
            .unwrap_or_default();
        SceneAnswer::Value(SceneValue::Text(text.into_bytes()))
    }

    /// `llParcelMediaCommandList` (11027-11034): the pin's receiver list. With
    /// a named agent it is that one presence, and only when it is a root that
    /// is neither deleted nor in transit and is stamped on the parcel's
    /// `GlobalID`; without one it is every presence the same way.
    ///
    /// Ferroan holds no deleted-presence state — a departure removes the
    /// presence, so liveness is the membership test, as
    /// [`Scene::parcel_media_recipients`] records — and represents no
    /// `IsInTransit`, so neither term can refuse here; the stamp is the whole
    /// of the filter this row can read.
    fn parcel_media_receivers(&self, presence: Option<Uuid>, parcel: Uuid) -> Vec<Uuid> {
        let candidates: Vec<Uuid> = match presence {
            Some(agent) => vec![agent],
            None => self.parcel_media_recipients(parcel),
        };
        candidates
            .into_iter()
            .filter(|agent| {
                self.presences
                    .get(agent)
                    .is_some_and(|avatar| !avatar.body.is_child() && avatar.parcel == Some(parcel))
            })
            .collect()
    }

    /// One `ParcelMediaUpdate` (420) to one presence, the pin's
    /// `agent.ControllingClient.SendParcelMediaUpdate(...)` at 11049-11051 for
    /// the named-agent receiver. [`Scene::send_parcel_media_update`] is the
    /// walk's own copy of the same packet.
    fn send_parcel_media_update_to(
        &self,
        agent: Uuid,
        args: &crate::parcel_media::ParcelMediaUpdateArgs,
    ) {
        let packet = AvatarPacket::ParcelMediaUpdate(Box::new(
            crate::parcel_media::parcel_media_update(args),
        ));
        self.send(&agent, packet);
    }

    /// One `ParcelMediaCommandMessage` (419) to one presence, the pin's
    /// `SendParcelMediaCommand(0x4, command, time)` at 11057. The flags are the
    /// pin's hardcoded `0x4` (11057), not YEngine's accumulated `cmndFlags`.
    fn send_parcel_media_command_to(&self, agent: Uuid, command: u32, time: f32) {
        let packet = AvatarPacket::ParcelMediaCommandMessage(Box::new(
            crate::parcel_media::parcel_media_command(PARCEL_MEDIA_COMMAND_FLAGS, command, time),
        ));
        self.send(&agent, packet);
    }

    /// `llParcelMediaCommandList` (10904-11060), in the pin's order: the gate,
    /// the walk, the receivers, the update branch's seven stored writes and its
    /// `ParcelMediaUpdate`, the command branch's `ParcelMediaCommand`, and the
    /// sleep.
    ///
    /// The walk's argument arms read the list's own element kinds the way the
    /// pin's `is string`, `is int` and `is float` do, and a key element counts
    /// as the pin's `string`. Phlox's `commandList` is its own `LSLList`
    /// (`LSLList.cs` 35 and 46), whose `Data` is an `object[]` over
    /// `List<object>` filled by `Op_BuildList` from the operand stack
    /// (`Interpreter.Actions.cs` 1539-1551), and no file under
    /// `Source/InWorldz.Phlox/` names `LSL_Types.key` — zero references,
    /// measured, against the `public struct key` that `LSL_Types.cs` 2258 does
    /// declare. A quoted uuid arrives as a `string`, and the recording says so:
    /// `cmd-agent-one` names one and carries no DEBUG shout, so 10933's
    /// `is string` was true and 10938 did not fire, while `cmd-agent-bad-arg`
    /// passes `5` and 10938 fires. The engine this crate links stores a key
    /// under its own type, so [`ListValue::Key`] is accepted beside
    /// [`ListValue::Text`] at every arm the pin spells `is string`.
    ///
    /// One shout rides the answer. The pin shouts once per bad argument
    /// (`ScriptShoutError`, 10938 and the eight arms beside it — nine in all:
    /// the seven one-argument arms at 10938, 10954, 10967, 10975, 10983, 10991
    /// and 10999, and the two SIZE arms at 11010 and 11012), and
    /// [`SceneAnswer::ValueDelayed`] carries one; a list carrying two bad
    /// arguments therefore speaks two lines on the pin and one here, and
    /// [docs/found/Q491.md] records the gap and the row that would have to
    /// widen the bridge to close it. The first is the one carried, in the
    /// order the walk meets it.
    ///
    /// And a refusal drops it: the pin spoke each `ScriptShoutError` the
    /// moment the walk met it (`ShoutError` simchats it at once, 658-663),
    /// and the `CastToInt` `FormatException` stops the script after them —
    /// while [`SceneAnswer::Failed`] carries no shout, so the accumulated
    /// text is lost on that path alone, and that path alone. Bullet 42 of
    /// [docs/found/Q491.md] records the divergence.
    fn scene_parcel_media_command_list(&mut self, call: &SceneCall) -> SceneAnswer {
        let Some(host) = self.parcel_media_host(call) else {
            return SceneAnswer::Value(SceneValue::Void);
        };
        let Some(stored) = self.parcel_media_stored(&host) else {
            // No land: the gate answers false at 11151-11152 and the body
            // returns before the sleep (10909).
            return SceneAnswer::Value(SceneValue::Void);
        };
        if !self.parcel_has_powers(host.owner, Some(&stored)) {
            return SceneAnswer::Value(SceneValue::Void);
        }
        let local_id = stored.local_id;
        let parcel_id = stored.id;

        // 10911-10923: the walk's starting state, read off the stored land.
        let mut update = false;
        let mut loop_byte: u8 = 0;
        let mut url = stored.media_url.clone();
        let mut texture_id = stored.media_id;
        let mut auto_align = stored.media_auto_scale != 0;
        let mut media_type = stored.media_type.clone();
        let mut width = stored.media_size[0];
        let mut height = stored.media_size[1];
        let mut description = stored.media_description.clone();
        let mut command_to_send: Option<u32> = None;
        let mut time: f32 = 0.0;
        let mut presence: Option<Uuid> = None;
        let mut shout: Option<String> = None;

        let items: &[ListValue] = call.args.lists.first().map_or(&[], Vec::as_slice);
        let mut index = 0usize;
        while index < items.len() {
            // 10927: `(ParcelMediaCommandEnum)commandList.GetLSLIntegerItem(i)`.
            let code = match list_code(&items[index]) {
                Ok(code) => code,
                Err(fault) => {
                    // The read's one throw, and what the refusal loses with
                    // it: the pin spoke the walk's shouts as it met them and
                    // stops the script after them, while this answer carries
                    // none. [docs/found/Q491.md] bullet 42 records the
                    // divergence; the other refusals above rode
                    // [`SceneAnswer::ValueDelayed`].
                    return SceneAnswer::Failed(
                        format!("llParcelMediaCommandList's command element {fault}").into(),
                    );
                }
            };
            match code {
                // 10930-10941: the named agent. A key the pin's `UUID.TryParse`
                // refuses leaves `presence` null, so the walk branch runs and
                // the land is written; a non-string argument shouts and skips.
                7 => {
                    if let Some(argument) = list_argument(items, index) {
                        match argument {
                            ListValue::Text(text) | ListValue::Key(text) => {
                                // `presence = World.GetScenePresence(agentID)`
                                // (10936), with no null test of its own: an id
                                // the scene holds no presence for leaves
                                // `presence` null and the walk branch runs.
                                if let Some(agent) = inventory_key(text)
                                    && self.presences.contains_key(&agent)
                                {
                                    presence = Some(agent);
                                }
                            }
                            _ => {
                                shout = shout.or(Some(script_error_shout(
                                    "The argument of PARCEL_MEDIA_COMMAND_AGENT must be a key",
                                )));
                            }
                        }
                        index += 1;
                    }
                }
                // 10942-10945: loop and play. Both set the loop byte and ask
                // for the update; play clears it so the parcel does not loop.
                3 => {
                    loop_byte = 1;
                    command_to_send = Some(3);
                    update = true;
                }
                2 => {
                    loop_byte = 0;
                    command_to_send = Some(2);
                    update = true;
                }
                // 10946-10949: pause, stop and unload send a command and change
                // nothing else, and leave the loop byte as the walk found it.
                1 | 0 | 8 => {
                    command_to_send = Some(code as u32);
                }
                // 10950-10957: the URL. Phlox stores whatever string it is given
                // and validates nothing; YEngine's `Uri` check is not here.
                5 => {
                    if let Some(argument) = list_argument(items, index) {
                        match argument {
                            ListValue::Text(text) | ListValue::Key(text) => {
                                url = strict_text(text);
                                update = true;
                            }
                            _ => {
                                shout = shout.or(Some(script_error_shout(
                                    "The argument of PARCEL_MEDIA_COMMAND_URL must be a string.",
                                )));
                            }
                        }
                        index += 1;
                    }
                }
                // 10958-10970: the texture. An unparseable key is the zero key,
                // not a refusal.
                4 => {
                    if let Some(argument) = list_argument(items, index) {
                        match argument {
                            ListValue::Text(text) | ListValue::Key(text) => {
                                texture_id = inventory_key(text).unwrap_or_else(Uuid::nil);
                                update = true;
                            }
                            _ => {
                                shout = shout.or(Some(script_error_shout(
                                    "The argument of PARCEL_MEDIA_COMMAND_TEXTURE must be a string or key.",
                                )));
                            }
                        }
                        index += 1;
                    }
                }
                // 10971-10978: the time. It sets no `update`, so a list carrying
                // only this stores nothing and sends no update.
                6 => {
                    if let Some(argument) = list_argument(items, index) {
                        match argument {
                            ListValue::Float(value) => {
                                time = *value;
                            }
                            _ => {
                                shout = shout.or(Some(script_error_shout(
                                    "The argument of PARCEL_MEDIA_COMMAND_TIME must be a float.",
                                )));
                            }
                        }
                        index += 1;
                    }
                }
                // 10979-10986: auto align. The pin asks for an integer and takes
                // `== 1`, so any other integer clears it.
                9 => {
                    if let Some(argument) = list_argument(items, index) {
                        match argument {
                            ListValue::Int(value) => {
                                auto_align = *value == 1;
                                update = true;
                            }
                            _ => {
                                shout = shout.or(Some(script_error_shout(
                                    "The argument of PARCEL_MEDIA_COMMAND_AUTO_ALIGN must be an integer.",
                                )));
                            }
                        }
                        index += 1;
                    }
                }
                // 10987-11015: type, description and size. Size reads two
                // integers and skips both whatever it found.
                10 => {
                    if let Some(argument) = list_argument(items, index) {
                        match argument {
                            ListValue::Text(text) | ListValue::Key(text) => {
                                media_type = strict_text(text);
                                update = true;
                            }
                            _ => {
                                shout = shout.or(Some(script_error_shout(
                                    "The argument of PARCEL_MEDIA_COMMAND_TYPE must be a string.",
                                )));
                            }
                        }
                        index += 1;
                    }
                }
                12 => {
                    if let Some(argument) = list_argument(items, index) {
                        match argument {
                            ListValue::Text(text) | ListValue::Key(text) => {
                                description = strict_text(text);
                                update = true;
                            }
                            _ => {
                                shout = shout.or(Some(script_error_shout(
                                    "The argument of PARCEL_MEDIA_COMMAND_DESC must be a string.",
                                )));
                            }
                        }
                        index += 1;
                    }
                }
                11 => {
                    if index + 2 < items.len() {
                        match (&items[index + 1], &items[index + 2]) {
                            (ListValue::Int(w), ListValue::Int(h)) => {
                                width = *w;
                                height = *h;
                                update = true;
                            }
                            (ListValue::Int(_), _) => {
                                shout = shout.or(Some(script_error_shout(
                                    "The second argument of PARCEL_MEDIA_COMMAND_SIZE must be an integer.",
                                )));
                            }
                            _ => {
                                shout = shout.or(Some(script_error_shout(
                                    "The first argument of PARCEL_MEDIA_COMMAND_SIZE must be an integer.",
                                )));
                            }
                        }
                        index += 2;
                    }
                }
                // 11016-11019: the pin's `default` arm, naming the command the
                // way `Enum.Parse(...).ToString()` did — the name for one of the
                // thirteen and the number for anything else.
                _ => {
                    shout = shout.or(Some(script_error_shout(&format!(
                        "Command not implemented: llParcelMediaCommandList parameter not supported yet: {}",
                        command_name(code)
                    ))));
                }
            }
            index += 1;
        }

        // 11027-11034: the receivers, computed once and read by both sends.
        let receivers = self.parcel_media_receivers(presence, parcel_id);

        // 11036-11052: the update branch. With no named agent the seven fields
        // are written onto the land first and the packet carries the stored URL
        // beside the arguments' other five; with one, nothing is written and the
        // packet carries the arguments alone.
        let args = crate::parcel_media::ParcelMediaUpdateArgs {
            media_url: url.clone(),
            media_id: texture_id,
            media_auto_scale: u8::from(auto_align),
            media_type: media_type.clone(),
            media_desc: description.clone(),
            media_width: width,
            media_height: height,
            media_loop: loop_byte != 0,
        };
        if update {
            if presence.is_none() {
                self.parcel_media_store(local_id, |parcel| {
                    parcel.media_id = texture_id;
                    parcel.media_auto_scale = u8::from(auto_align);
                    parcel.media_description = description.clone();
                    parcel.media_size = [width, height];
                    parcel.media_type = media_type.clone();
                    parcel.media_url = url.clone();
                });
            }
            for agent in &receivers {
                self.send_parcel_media_update_to(*agent, &args);
            }
        }

        // 11054-11058: the command branch, over the same receivers.
        if let Some(command) = command_to_send {
            for agent in &receivers {
                self.send_parcel_media_command_to(*agent, command, time);
            }
        }

        SceneAnswer::ValueDelayed {
            value: SceneValue::Void,
            sleep_ms: PARCEL_MEDIA_SLEEP_MS,
            shout,
        }
    }

    /// `llParcelMediaQuery` (11062-11098): the gate, which answers the empty
    /// list and runs **no sleep**, then one arm per code over the argument's
    /// elements, then `ScriptSleep(2000)`.
    ///
    /// An element the pin skips (`aList.Data[i] != null`, 11071) leaves no
    /// answer, so the list is not always as long as the argument, and the
    /// size arm adds two **integers** (11085-11086) where YEngine's adds two
    /// strings. The land is re-read inside the loop as the pin re-reads it at
    /// 11073, which for one call answers the same parcel every time.
    fn scene_parcel_media_query(&self, call: &SceneCall) -> SceneAnswer {
        let mut out: Vec<ListValue> = Vec::new();
        let Some(host) = self.parcel_media_host(call) else {
            return SceneAnswer::Value(SceneValue::List(out));
        };
        if !self.parcel_has_powers(host.owner, self.parcel_media_land(&host)) {
            return SceneAnswer::Value(SceneValue::List(out));
        }
        let mut shout: Option<String> = None;
        let items: &[ListValue] = call.args.lists.first().map_or(&[], Vec::as_slice);
        for item in items {
            if matches!(item, ListValue::Null) {
                // 11071: `if (aList.Data[i] != null)`.
                continue;
            }
            // 11074: `switch ((ParcelMediaCommandEnum)aList.GetLSLIntegerItem(i))`.
            let code = match list_code(item) {
                Ok(code) => code,
                Err(fault) => {
                    // As the command walk's: the read's one throw, and the
                    // shouts the walk already spoke are lost with the answer
                    // that carries none. [docs/found/Q491.md] bullet 42.
                    return SceneAnswer::Failed(
                        format!("llParcelMediaQuery's query element {fault}").into(),
                    );
                }
            };
            // 11073: `World.GetLandData(x, y)` inside the loop.
            let land = self.parcel_media_land(&host);
            match code {
                5 => out.push(ListValue::Text(
                    land.map(|l| l.media_url.clone())
                        .unwrap_or_default()
                        .into_bytes(),
                )),
                12 => out.push(ListValue::Text(
                    land.map(|l| l.media_description.clone())
                        .unwrap_or_default()
                        .into_bytes(),
                )),
                4 => out.push(ListValue::Text(
                    land.map(|l| l.media_id.to_string())
                        .unwrap_or_else(|| Uuid::nil().to_string())
                        .into_bytes(),
                )),
                10 => out.push(ListValue::Text(
                    land.map(|l| l.media_type.clone())
                        .unwrap_or_default()
                        .into_bytes(),
                )),
                11 => {
                    out.push(ListValue::Int(land.map(|l| l.media_size[0]).unwrap_or(0)));
                    out.push(ListValue::Int(land.map(|l| l.media_size[1]).unwrap_or(0)));
                }
                _ => {
                    shout = shout.or(Some(script_error_shout(&format!(
                        "Command not implemented: llParcelMediaQuery parameter do not supported yet: {}",
                        command_name(code)
                    ))));
                }
            }
        }
        SceneAnswer::ValueDelayed {
            value: SceneValue::List(out),
            sleep_ms: PARCEL_MEDIA_SLEEP_MS,
            shout,
        }
    }
}

/// `SendParcelMediaCommand`'s hardcoded flags word: `0x4` at
/// `LSLSystemAPI.cs` 11057. YEngine accumulates a `cmndFlags` bit per command
/// (`LSL_Api.cs` 14042 and 14077-14103) and Phlox does not; this row carries
/// the pin's.
const PARCEL_MEDIA_COMMAND_FLAGS: u32 = 0x4;

/// The element after the command at `at`, when the list carries one: the
/// pin's `(i + 1) < commandList.Length` test (10931, 10951, 10959, 10972,
/// 10980, 10988 and 10996) and its `(i + 2)` for size (11004).
fn list_argument(items: &[ListValue], at: usize) -> Option<&ListValue> {
    items.get(at + 1)
}

/// The two shapes the element read refuses, and the fragment each refusal
/// text carries after the call's own name.
enum ElementFault {
    /// The pin's `Util.Encoding.CastToInt` let `int.Parse`'s `FormatException`
    /// escape: `Encoding.cs` 76-79 catches only `OverflowException`, and the
    /// hex arm's leading spaces shift `v.Substring(2)` onto the `x` itself —
    /// TB257, which docs/found/Q362.md records and probes. The shim's `Call`
    /// rethrows whatever escapes it (SyscallShim.cs 1218-1228) and the
    /// scheduler's `TerminateWithError` (PhloxExecutionScheduler.cs
    /// 3452-3476) stops the script, which Ferroan's bridge answers as a
    /// refusal the way D181's kill does.
    Parse,
    /// Text the engine handed the body as bytes no .NET `string` holds. The
    /// pin's engine cannot produce the shape — its strings are .NET strings —
    /// so the refusal is the bridge's own, as the dispatch arm's is.
    NotText,
}

impl std::fmt::Display for ElementFault {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Parse => write!(formatter, "threw the pin's CastToInt FormatException"),
            Self::NotText => write!(formatter, "is text the engine cannot speak as a string"),
        }
    }
}

/// One list element as the pin's `LSLList.GetLSLIntegerItem` reads it
/// (`InWorldz.Phlox/Types/LSLList.cs` 414-435), the read both walks make at
/// 10927 and 11074:
///
/// * an `int` element is itself (421-423);
/// * a `float` element goes through `Util.LslConvert.FloatToInteger`
///   (425-427): NaN, a magnitude at or past 2^31 and one at or past
///   -(2^31)-1 answer `int.MinValue` and the rest truncate —
///   [`float_to_integer`], the port Q354's list accessors read through and
///   `executor.cpp` 3429-3450 has carried engine-side since Q336;
///   `LslConvert.cs` 12-19 records why a plain cast is not the rule: from
///   .NET 9 on x64 the cast saturates, and the SL rule is `int.MinValue`);
/// * a `string` or key element goes through `Util.Encoding.CastToInt`
///   (429-431), whose hex arm's uncaught `FormatException` is the read's one
///   throw and whose hex parse reinterprets the 32 bits, the high half
///   wrapping — [`cast_to_int`], Q362's port, its probe table corrected at
///   the high half when this row's recording contradicted it
///   (docs/found/Q491.md bullet 42); the throw is TB257;
/// * anything else — a nested list, a vector, a rotation, the null the bridge
///   can name and the pin's VM cannot push — falls through to `return 0`
///   (434). A code 0 is `PARCEL_MEDIA_COMMAND_STOP`, so a nested-list element
///   is a Stop the pin sends and not a fault.
///
/// The first draft of this row read the element through
/// `LSL_Types.list`'s own `GetLSLIntegerItem` (`LSL_Types.cs` 1012-1032) — a
/// different class these four bodies never touch. The bodies' parameter is
/// `InWorldz.Phlox.Types.LSLList`, the only class of that name in the pin's
/// tree, which `Op_BuildList` builds (`Interpreter.Actions.cs` 1539-1551) and
/// the shim's `ConvToLSLList` casts through untouched (SyscallShim.cs 75).
/// The draft's three divergences — the saturating cast for `FloatToInteger`,
/// the `LSLInteger` constructor's scanner for `CastToInt`, and a refusal where
/// the pin falls through to 0 — are measured in [docs/found/Q491.md]'s bullet
/// 42, and the two conversions are this repo's own probed ports rather than a
/// third transcription.
fn list_code(item: &ListValue) -> Result<i32, ElementFault> {
    match item {
        ListValue::Int(value) => Ok(*value),
        ListValue::Float(value) => Ok(float_to_integer(*value)),
        ListValue::Text(bytes) | ListValue::Key(bytes) => match std::str::from_utf8(bytes) {
            Ok(text) => cast_to_int(text).map_err(|_| ElementFault::Parse),
            Err(_) => Err(ElementFault::NotText),
        },
        _ => Ok(0),
    }
}
