// Copyright (c) 2026 Ferroan contributors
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
struct ParcelMediaHost {
    /// `m_host.AbsolutePosition` (`SceneObjectPart.cs` 1367), the position the
    /// pin truncates to integer metres for `GetLandObject(float, float)`.
    position: [f32; 3],
    /// `m_host.OwnerID`, the agent every gate asks about.
    owner: Uuid,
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
    fn parcel_media_host(&self, call: &SceneCall) -> Option<ParcelMediaHost> {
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
    fn parcel_media_land(&self, host: &ParcelMediaHost) -> Option<&crate::parcels::Parcel> {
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
    /// [`Scene::apply_parcel_properties`] replaces it. `None` when the frame
    /// holds no parcel map or the parcel is no longer in it, which answers the
    /// call's neutral rather than a guess.
    fn parcel_media_store(
        &mut self,
        local_id: i32,
        write: impl FnOnce(&mut crate::parcels::Parcel),
    ) {
        let Some(map) = self.parcels.clone() else {
            return;
        };
        let Some(current) = map.by_local_id(local_id) else {
            return;
        };
        let mut updated = current.clone();
        write(&mut updated);
        let Some(next) = map.replaced(local_id, updated) else {
            return;
        };
        self.parcels = Some(Arc::new(next));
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
            let Some(code) = list_integer(&items[index]) else {
                // `GetLSLIntegerItem` throws `InvalidCastException` on an
                // element it cannot read as an integer (LSL_Types.cs
                // 1028-1032); the engine turns that into the script's own
                // fault, which Ferroan's bridge answers as a refusal.
                return SceneAnswer::Failed(
                    "llParcelMediaCommandList's command element is not an integer".into(),
                );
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
            let Some(code) = list_integer(item) else {
                return SceneAnswer::Failed(
                    "llParcelMediaQuery's query element is not an integer".into(),
                );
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

/// One list element as the pin's `GetLSLIntegerItem` reads it
/// (`LSL_Types.cs` 1012-1032): an integer as it is, a float truncated toward
/// zero, and a text or key handed to `new LSLInteger(lso.m_string)` at 1026 —
/// which is [`lsl_integer_text`], and which **never throws**. The constructor's
/// own `try` has no path out of it but its two catches, both of which answer a
/// number, and the only element `GetLSLIntegerItem` throws on (1028-1032) is one
/// that is not an integer, an `int`, an `LSLFloat`, a `float`, a `double` or an
/// `LSLString`. So `None` here is an element the pin would not have as text at
/// all — a vector, a rotation, a null — which the handlers refuse, and not a
/// string one.
fn list_integer(item: &ListValue) -> Option<i32> {
    match item {
        ListValue::Int(value) => Some(*value),
        ListValue::Float(value) => {
            // The pin casts: `new LSLInteger((int)lfo.value)` and
            // `new LSLInteger((int)fo)` (`LSL_Types.cs` 1020 and 1022). That
            // cast truncates toward zero and **saturates** at both ends of the
            // int range and answers 0 for a NaN, on the pinned runtime — so the
            // row goes through the crate's one measured helper rather than a
            // second spelling of the rule: [`crate::wind::cast_int`], whose doc
            // comment carries the measurement and the folklore rule
            // (`int.MinValue` for an out-of-range magnitude and for a NaN) that
            // [docs/found/Q570.md] records as wrong here. A port that restored
            // it would read a NaN command element as -2147483648, find no arm
            // and shout, where the pin reads 0 — `PARCEL_MEDIA_COMMAND_STOP` —
            // and sends one command packet.
            Some(crate::wind::cast_int(*value))
        }
        ListValue::Text(bytes) | ListValue::Key(bytes) => {
            Some(lsl_integer_text(std::str::from_utf8(bytes).ok()?))
        }
        _ => None,
    }
}

/// The pin's `LSLInteger(ReadOnlySpan<char>)` (`LSL_Types.cs` 2574-2658), the
/// scanner `GetLSLIntegerItem` hands a string element to at 1026.
///
/// It is hand-written. It is not `int.Parse`, and it is not a trim: Rust's
/// `str::trim` strips the whole Unicode `White_Space` property from both ends,
/// which is the divergence [docs/found/Q248.md] measured against the pin's XML
/// reader and the same mistake in a different parser. Six rules, each with its
/// lines:
///
/// * an empty string answers 0 (2576-2578), and so does one that is all U+0020,
///   because the skip loop at 2586-2592 leaves `c` on the last space and no
///   branch names it;
/// * **only U+0020** is skipped at the front (2589), so a tab, a newline, a NUL
///   or a U+00A0 is not whitespace here and a string starting with one answers
///   0 — which is the rule a `trim` gets wrong in both directions at once, since
///   it also strips a tab the pin keeps and refuses nothing the pin accepts;
/// * a leading `0` followed by `x` or `X` takes a hexadecimal run (2594-2617),
///   accumulated in a `uint` under `checked` (2608-2612) and then cast to `int`
///   **unchecked** (2614), so `"0xFFFFFFFF"` answers -1 and `"0x80000000"`
///   -2147483648. A leading `0` that is not followed by `x`/`X` falls into the
///   decimal loop already standing on the next character (2598-2617), so `"07"`
///   answers 7 and `"0x"` answers 0;
/// * one optional sign (2618-2631), and a sign with nothing after it answers 0;
/// * decimal digits accumulate under `checked` (2636-2640) until the first
///   character that is not one, and **whatever follows is ignored** (2633-2644),
///   so `"7 "` and `"7x"` both answer 7;
/// * an overflowing run answers **-1** and not the wrapped value and not an
///   error: the `checked` blocks throw, the catch at 2650-2652 sets -1, and it
///   discards both the digits already accumulated and the sign — so
///   `"-99999999999999"` answers -1 and not 1, and `"-2147483648"` answers -1
///   because the accumulation overflows before the negation at 2646-2647 can
///   run.
///
/// The general catch at 2654-2656 answers 0 for anything else, and nothing in
/// the scanner reaches it: every read is guarded at 2596, 2602, 2620, 2626 and
/// 2641.
///
/// One symbol in it is not readable in the pin's tree. `Utils.HexNibbleWithChk`
/// at 2605 has no definition anywhere under `Source/` at Pin10 — the call site
/// is its only occurrence in the whole checkout, and the built assembly carries
/// the name — so the predicate is read from its use: a non-negative hex nibble,
/// and a negative code for anything else, which is all the `rc < 0` test at
/// 2606-2607 needs. That is [`hex_nibble`].
///
/// Seven of these rows are recorded. `fixtures/script-oracle`'s `q-code-*` cases
/// ask the query for `"0x1F"`, `"2147483648"`, `"0xFFFFFFFF"`, `"abc"`, `""`,
/// `"7x"` and a real tab, and the pin's own engine answers them 31, -1, -1,
/// `Stop`, `Stop`, `Agent` and `Stop` — the query answers only five of the
/// thirteen codes and shouts the rest by name or number, so each row is
/// readable from its own line. The last is the one that decides the skip: a tab
/// is not U+0020, so the scanner stops on it and answers 0 where a `trim` would
/// have read 7 and shouted `Agent` in its place. A NUL and a U+00A0 at the front
/// are the same rule at the same line and are not recorded.
fn lsl_integer_text(text: &str) -> i32 {
    let chars: Vec<char> = text.chars().collect();
    // 2586-2592. A string of nothing but spaces leaves `current` on the sentinel
    // below, which no branch names and the decimal loop does not take, so it
    // answers 0 exactly as 2576-2578 answers an empty string.
    let mut index = 0usize;
    while index < chars.len() && chars[index] == ' ' {
        index += 1;
    }
    let mut current = chars.get(index).copied().unwrap_or('\0');
    let mut negative = false;
    if current == '0' {
        index += 1;
        if index >= chars.len() {
            return 0; // 2596-2597: a lone `0`
        }
        current = chars[index];
        if current == 'x' || current == 'X' {
            let mut value: u32 = 0;
            index += 1;
            while index < chars.len() {
                let Some(nibble) = hex_nibble(chars[index]) else {
                    break; // 2606-2607: the negative code ends the run
                };
                match value
                    .checked_mul(16)
                    .and_then(|accumulated| accumulated.checked_add(nibble))
                {
                    Some(next) => value = next,
                    // 2608-2612 throws and 2650-2652 answers -1.
                    None => return -1,
                }
                index += 1;
            }
            return value as i32; // 2614: the unchecked cast
        }
    } else if current == '+' {
        index += 1;
        if index >= chars.len() {
            return 0; // 2620-2621
        }
        current = chars[index];
    } else if current == '-' {
        index += 1;
        if index >= chars.len() {
            return 0; // 2626-2627
        }
        negative = true; // 2629-2630
        current = chars[index];
    }

    let mut value: i32 = 0;
    while current.is_ascii_digit() {
        let digit = current as i32 - '0' as i32;
        match value
            .checked_mul(10)
            .and_then(|accumulated| accumulated.checked_add(digit))
        {
            Some(next) => value = next,
            // 2636-2640 throws and 2650-2652 answers -1.
            None => return -1,
        }
        index += 1;
        if index >= chars.len() {
            break; // 2641-2642
        }
        current = chars[index];
    }
    if negative {
        -value // 2646-2647
    } else {
        value
    }
}

/// `Utils.HexNibbleWithChk` (`LSL_Types.cs` 2605), whose definition is not in
/// the pin's tree: the nibble a hex character carries, or `None` for the
/// negative code the call site tests at 2606.
fn hex_nibble(c: char) -> Option<u32> {
    match c {
        '0'..='9' => Some(u32::from(c) - u32::from('0')),
        'a'..='f' => Some(u32::from(c) - u32::from('a') + 10),
        'A'..='F' => Some(u32::from(c) - u32::from('A') + 10),
        _ => None,
    }
}
