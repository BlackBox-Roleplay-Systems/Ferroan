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
//   Source/OpenSim.Region.OptionalModules/World/NPC/NPCModule.cs,
//   Source/OpenSim.Region.OptionalModules/World/NPC/NPCAvatar.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/InWorldz.Phlox/Types/Defaults.cs
//   Source/Phlox.ScriptEngine/PhloxExecutionScheduler.cs
//   Source/OpenSim.Region.OptionalModules/World/NPC/NPCModule.cs
//   Source/OpenSim.Region.OptionalModules/World/NPC/BotManager.cs
//   Source/OpenSim.Region.OptionalModules/World/NPC/NPCAvatar.cs
//   Source/Phlox.ScriptEngine/PhloxEngine.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q549's bot create, remove and identity: the nine `bot*` calls P4.G26.1
//! binds, each one the pin's Phlox body over the bot session this crate's
//! [`crate::bot::BotSession`] port carries.
//!
//! The nine bodies are `LSLSystemAPI.cs` 18558-18655 and 18936-18945 at Pin10
//! `7dbaf74dd6`, over the two helpers at 18535-18544 (`ParseBotID` and
//! `GetBotManager`), the persistence read at 18546-18555 this row does not
//! reach, and the compiler table `Defaults.cs` 3024-3219, whose return and
//! parameter types are the ones a script sees. The manager the bodies ask for
//! is `IBotManager`; the region side of it is Q631's session and Q628's NPC seat,
//! and the doors below run the frame's own ports of `BotManager.CreateBot`
//! (423-431, 434-446, 486-556), `RemoveBot` (558-574), `IsBot` (576-580),
//! `GetBotName` (582-588), `GetBotOwner` (590-594), `GetAllBots` (601-605),
//! `GetAllOwnedBots` (607-614) and `GetBotPosition` (1375-1382).
//!
//! Two of the nine are deferred returns: `botCreateBot` posts its value with
//! `SysReturn(m_itemID, retVal, 2000)` in the body's `finally`
//! (18558-18582) and `botRemoveBot` posts `null` with a 1000 ms delay
//! (18584-18601), so both park the script and wake it with the value the
//! pin's `ProcessSyscallReturns` (`PhloxExecutionScheduler.cs` 3033-3079)
//! pushes — the [`SceneAnswer::ValueDelayed`] shape the notecard reads run,
//! which the shim speaks as the shout, then the sleep, then the value, the
//! order the pin's bodies run in. The other seven answer inline.
//!
//! The two list bodies answer the ids as the pin's `ConvertAll<object>(o =>
//! o.ToString())` writes them — strings, not keys — and Ferroan answers them
//! sorted: the pin's `m_bots.Keys.ToList()` is a .NET dictionary's enumeration,
//! insertion order while nothing is removed and undefined by contract, and
//! Ferroan's session is a hash map, so the handler answers the deterministic
//! order Q631's outfit listing chose for the same undefined pin order
//! (`frame.rs`'s `bot_outfit_names`). The recording's seeds are drawn so the
//! pin's insertion order and the sorted order coincide;
//! [docs/found/Q549.md](../../../../docs/found/Q549.md) records the choice.
//!
//! `botChangeOwner` is the pin's one-line `NotImplemented("botChangeOwner")`
//! (18637): the refusal shout, then the `ChatSleep` (258-261) behind
//! `ScriptShoutError` (269-273 over 278) — the engine's chat throttle's 15 ms,
//! which this handler carries as `Scene::chat_throttle` reads it, the one reading
//! Q375's notecard misses and Q372's `llHTTPRequest` refusals share. The pin's
//! two wrappers divide on that pause and so do these handlers': a
//! `ScriptShoutError` carries it (`llGetInventoryCreator`'s miss, 5469) and the
//! plain `ShoutError` does not (`llGetInventoryDesc`'s and
//! `llGetInventoryAcquireTime`'s, 5478 and 5492). The create's two refusals are
//! the only other shout among the nine, both through the body's plain
//! `ShoutError(reason)` (18575), so no other body here carries the `ChatSleep`.
//!
//! A gone host — the part the script belongs to no longer stored — is the
//! pin's `NullReferenceException` on `m_host.OwnerID` (the bodies read it
//! without the null test most LSL bodies carry), and Ferroan answers the zero
//! id for it as every scene read and write has since Q432c; the two deferred
//! bodies' `finally` posts the return on the exception's way out at the pin
//! (18578-18581, 18597-18600), and the found doc records the divergence.

use super::*;

impl Scene {
    // ── Q549 (P4.G26.1): the bot create, remove and identity doors ─────────

    /// `m_host.OwnerID` for one call: the calling part's owner, or the zero id
    /// for a part the store no longer holds — the gone-host rule every scene
    /// read and write runs since Q432c — and the value the create, remove,
    /// position and my-bots bodies hand the session.
    fn bot_host_owner(&self, call: &SceneCall) -> Uuid {
        self.scene_owner_local(&call.owner)
            .and_then(|local_id| self.with_target(local_id, |target| target.part.owner_id))
            .unwrap_or_else(Uuid::nil)
    }

    /// `ParseBotID` (`LSLSystemAPI.cs` 18535-18539): `UUID.TryParse(botID,
    /// out id) && id != UUID.Zero`, or the zero id. The zero id is every
    /// body's "no such bot" answer, and the one text a script can hand a `key`
    /// parameter and fail the parse with is `NULL_KEY`; any other text the
    /// engine's strict parse refuses never reaches the frame, and the
    /// defensive branch here is the same one Q515's `scene_agent_save_appearance`
    /// rides, on the libomv parse behind the animation and parcel-key reads.
    fn bot_call_id(raw: &[u8]) -> Option<Uuid> {
        let id = crate::descendents::try_parse_uuid(&String::from_utf8_lossy(raw))?;
        (!id.is_nil()).then_some(id)
    }

    /// The all-zeros key's text: OpenMetaverse's `UUID.Zero.ToString()`, the
    /// canonical thirty-six-character form the pin's own ids carry, which the
    /// create body's `retVal` starts as (18561) and keeps on every refusal
    /// path, delivered as the declared key the compiler table names
    /// (`Defaults.cs` 3026).
    fn bot_zero_key() -> SceneValue {
        SceneValue::Key(Uuid::nil().to_string().into_bytes())
    }

    /// `botCreateBot` (Q549): `LSLSystemAPI.cs` 18558-18582. The body reads
    /// the three strings and the position, never the `options` integer (the
    /// six-door `CreateBot` takes no options, 423-431), and hands them with
    /// `m_itemID` and `m_host.OwnerID` to `IBotManager.CreateBot`. A null
    /// reason posts the bot's key (555) and the script wakes on the body's
    /// 2000 ms with it; a reason shouts it (658-663, `"Script error: "` in
    /// front, cut to the chat's 1024 bytes, on DEBUG_CHANNEL) and the script
    /// wakes on the same 2000 ms with the all-zeros key. The `finally` posts
    /// the return on every path, the null manager's included (18578-18581) —
    /// and Ferroan's frame always holds the session, so the pin's
    /// `GetBotManager() == null` branch has no counterpart here, as Q515's
    /// save-appearance entry records for the module's absence on that side.
    ///
    /// The create is the frame's `BotManager.CreateBot` port (Q631): the
    /// owned, sense-as-agent door (426) with the `bot_update` registration
    /// (427-429), and the refusals answer `None` — the NPC module off (438),
    /// the create's own bounds and the cap (`NPCModule.cs` 162-166 and the two
    /// Ferroan bounds Q628 charges). The handler maps the module-off refusal
    /// to the pin's own reason (438) and every other refusal to the pin's one
    /// create failure reason (535-539); the found doc records that mapping
    /// for the Ferroan-only bound refusals, which report their limit id and
    /// have no pin reason of their own.
    pub(super) fn scene_bot_create_bot(&mut self, call: &SceneCall) -> SceneAnswer {
        let Some(first) = call.args.texts.first() else {
            return SceneAnswer::Failed("botCreateBot arrived without its first name".into());
        };
        let Some(last) = call.args.texts.get(1) else {
            return SceneAnswer::Failed("botCreateBot arrived without its last name".into());
        };
        let Some(outfit) = call.args.texts.get(2) else {
            return SceneAnswer::Failed("botCreateBot arrived without its outfit name".into());
        };
        let Some(position) = call.args.vectors.first() else {
            return SceneAnswer::Failed("botCreateBot arrived without its position".into());
        };
        // `m_npcModule == null` (438): Ferroan's frame holds the NPC module,
        // and the section off means no create path (Q631's create door), which
        // is the pin's one module-absence reason.
        if !self.npc.enabled() {
            return SceneAnswer::ValueDelayed {
                value: Self::bot_zero_key(),
                sleep_ms: 2000,
                shout: Some(script_error_shout("NPC module not available")),
            };
        }
        let input = crate::bot::BotCreate {
            first_name: String::from_utf8_lossy(first).into_owned(),
            last_name: String::from_utf8_lossy(last).into_owned(),
            position: *position,
            outfit_name: String::from_utf8_lossy(outfit).into_owned(),
            // The pin's `m_itemID` (18569): the item the drive's context
            // carries, and the zero id for the drive without one — the door's
            // registration test reads it zero (428), and the record stores it
            // as given (545).
            script_item: call.item.unwrap_or_else(Uuid::nil),
            owner: self.bot_host_owner(call),
            // The `bot*` door is always owned and always senses as agent
            // (426, 435).
            owned: true,
            sense_as_agent: true,
            // The door registers the creating script for `bot_update`
            // (427-429); the `osNpcCreate` door does not.
            bot_door: true,
        };
        match self.create_bot(&input) {
            // 555: the created bot's id, posted with the body's 2000 ms.
            Some(bot) => SceneAnswer::ValueDelayed {
                value: SceneValue::Key(bot.to_string().into_bytes()),
                sleep_ms: 2000,
                shout: None,
            },
            // 535-539: the pin's one create failure reason, shouted and
            // answered as the all-zeros key on the same 2000 ms.
            None => SceneAnswer::ValueDelayed {
                value: Self::bot_zero_key(),
                sleep_ms: 2000,
                shout: Some(script_error_shout(
                    "Failed to create NPC (max NPC limit may be reached)",
                )),
            },
        }
    }

    /// `botRemoveBot` (Q549): `LSLSystemAPI.cs` 18584-18601. The body parses
    /// the key with `ParseBotID` and returns on the zero id before it reads
    /// `m_host.OwnerID`; an admitted id goes to `IBotManager.RemoveBot` with
    /// the calling prim's owner as its caller — the session's
    /// `GetBotWithPermission` gate (276-282 over `NPCModule.cs` 451-467 and
    /// 482-486) refuses a caller with no permission and the bot stands. The
    /// `finally` posts the return with the body's 1000 ms on every path, the
    /// zero id's included, and the posted value is null: the script wakes on
    /// one second with no value, the function declared `void`
    /// (`Defaults.cs` 3061).
    ///
    /// The remove is the frame's `BotManager.RemoveBot` port (Q631): the gate,
    /// `StopAllMovement` (560), `DeleteNPC` (565-567) and the record's drop
    /// (569-570), in the pin's order. The method answers void to the script
    /// whatever the gate decided — a refused remove is invisible to it, and
    /// the recording reads the session to tell an admitted remove from a
    /// refused one.
    pub(super) fn scene_bot_remove_bot(&mut self, call: &SceneCall) -> SceneAnswer {
        let Some(raw) = call.args.texts.first() else {
            return SceneAnswer::Failed("botRemoveBot arrived without its key".into());
        };
        // 18590-18591: the zero id returns before the manager is read, and
        // the `finally` still posts the return.
        if let Some(id) = Self::bot_call_id(raw) {
            let owner = self.bot_host_owner(call);
            // The record the drop took is the frame's to read (Q639); the
            // script's answer is void whatever the gate decided.
            let _ = self.remove_bot(id, owner);
        }
        SceneAnswer::ValueDelayed {
            value: SceneValue::Void,
            sleep_ms: 1000,
            shout: None,
        }
    }

    /// `botGetOwner` (Q549): `LSLSystemAPI.cs` 18603-18612. The body parses
    /// the id and answers `string.Empty` for the zero id — which the engine
    /// delivers as the declared key (`Defaults.cs` 3138), the empty key and
    /// not the all-zeros text — and otherwise
    /// `IBotManager.GetBotOwner(id).ToString()`: the session record's owner,
    /// or the all-zeros id's text for an id the session does not hold
    /// (`BotManager.cs` 590-594 over `GetBot` 267-274). No permission gate:
    /// the read is open to every caller, and the recording keeps the empty
    /// key, the all-zeros text and a real owner apart.
    ///
    /// The parameter is the one the compiler table declares, a string
    /// (`Defaults.cs` 3139), so the id crosses as text and the parse is the
    /// pin's `UUID.TryParse`.
    pub(super) fn scene_bot_get_owner(&self, call: &SceneCall) -> SceneAnswer {
        let Some(raw) = call.args.texts.first() else {
            return SceneAnswer::Failed("botGetOwner arrived without its id".into());
        };
        let Some(id) = Self::bot_call_id(raw) else {
            // 18606-18607: the zero id answers the empty string, delivered
            // as the declared key.
            return SceneAnswer::Value(SceneValue::Key(Vec::new()));
        };
        SceneAnswer::Value(SceneValue::Key(
            self.bots.owner(id).to_string().into_bytes(),
        ))
    }

    /// `botIsBot` (Q549): `LSLSystemAPI.cs` 18614-18623. The body parses the
    /// id and answers 0 for the zero id, otherwise
    /// `IBotManager.IsBot(id) ? 1 : 0` — whether the session holds a record
    /// under the id (`BotManager.cs` 576-580). No permission gate and no
    /// NPC-membership test: a bot the NPC door deleted keeps its record and
    /// still answers 1, as Q631's session fixture records.
    pub(super) fn scene_bot_is_bot(&self, call: &SceneCall) -> SceneAnswer {
        let Some(raw) = call.args.texts.first() else {
            return SceneAnswer::Failed("botIsBot arrived without its id".into());
        };
        let is_bot = Self::bot_call_id(raw).is_some_and(|id| self.bots.is_bot(id));
        SceneAnswer::Value(SceneValue::Int(i32::from(is_bot)))
    }

    /// `botGetPos` (Q549): `LSLSystemAPI.cs` 18936-18945. The body parses the
    /// id and answers `Vector3.Zero` for the zero id, otherwise
    /// `IBotManager.GetBotPosition(id, m_host.OwnerID)` — `BotManager.cs`
    /// 1375-1382: the `GetBotWithPermission` gate first (276-282), so a bot
    /// the session does not hold, an NPC the module does not hold or a caller
    /// the predicate refuses all answer the zero vector, and an admitted read
    /// answers the seat's own position (`GetBotSP` 317-321 over
    /// `ScenePresence.AbsolutePosition`), or the zero vector for a record
    /// whose presence is gone. Unlike the owner, membership and name reads,
    /// this one is permission-gated: the calling prim's owner is the caller.
    pub(super) fn scene_bot_get_pos(&self, call: &SceneCall) -> SceneAnswer {
        let Some(raw) = call.args.texts.first() else {
            return SceneAnswer::Failed("botGetPos arrived without its key".into());
        };
        let Some(id) = Self::bot_call_id(raw) else {
            return SceneAnswer::Value(SceneValue::Vector([0.0; 3]));
        };
        let owner = self.bot_host_owner(call);
        if !self.bot_door_gate(id, owner) {
            return SceneAnswer::Value(SceneValue::Vector([0.0; 3]));
        }
        let position = self
            .presences
            .get(&id)
            .map_or([0.0; 3], |avatar| avatar.pose.position);
        SceneAnswer::Value(SceneValue::Vector(position))
    }

    /// `botGetName` (Q549): `LSLSystemAPI.cs` 18625-18634. The body parses
    /// the id and answers `string.Empty` for the zero id, otherwise
    /// `IBotManager.GetBotName(id)` — `BotManager.cs` 582-588: `GetBot`
    /// (267-274, no permission gate) then `GetBotSP` (317-321), the bot's own
    /// presence, whose `Name` is the NPC's `FirstName + " " + LastName`
    /// (`NPCAvatar.cs` 597-599) — or `string.Empty` for a record whose
    /// presence is gone, a state the NPC door's delete leaves (Q631).
    pub(super) fn scene_bot_get_name(&self, call: &SceneCall) -> SceneAnswer {
        let Some(raw) = call.args.texts.first() else {
            return SceneAnswer::Failed("botGetName arrived without its key".into());
        };
        let Some(id) = Self::bot_call_id(raw) else {
            return SceneAnswer::Value(SceneValue::Text(Vec::new()));
        };
        let name = self
            .bots
            .record(id)
            .and_then(|_| self.presences.get(&id))
            .map(|avatar| self.presence_name(id, avatar))
            .unwrap_or_default();
        SceneAnswer::Value(SceneValue::Text(name.into_bytes()))
    }

    /// `botChangeOwner` (Q549): `LSLSystemAPI.cs` 18637, the pin's one line
    /// `NotImplemented("botChangeOwner")` — "NotImplemented in Halcyon - kept
    /// as no-op". The wrapper is `ScriptShoutError("Command not implemented:
    /// botChangeOwner")` (278 over 269-273): `ShoutError` (658-663) speaks
    /// `Script error: Command not implemented: botChangeOwner` on
    /// DEBUG_CHANNEL, then `ChatSleep` (258-261), the 15 ms the engine's chat
    /// throttle leaves under `ChatThrottle` (default true,
    /// `PhloxEngine.cs` 185). Neither argument is read and no `SysReturn`
    /// follows: the call answers void.
    ///
    /// The 15 ms is carried as the engine's chat throttle leaves it, the reading
    /// `llGetInventoryCreator`'s miss carries behind the pin's
    /// `ScriptShoutError` (5469, `scene_inventory_getters.rs`'s
    /// `scene_get_inventory_creator`) and `llGetInventoryDesc`'s and
    /// `llGetInventoryAcquireTime`'s misses carry none behind (their plain
    /// `ShoutError`, 5478 and 5492). The recording's config turns the throttle
    /// off, as the oracle's own does, so its `change-owner` section carries no
    /// wake and the replay runs the same stance. The two keys cross the bridge
    /// and the handler reads neither, as the body does.
    pub(super) fn scene_bot_change_owner(&self, _call: &SceneCall) -> SceneAnswer {
        // The marker's `args=kk` is checked before this runs and not here: the
        // generated arm hands `scene_arm` the counts tuple the marker names
        // (`bindings_gen.rs` 1049 and 1069) and `scene_arm` refuses a block
        // whose six counts differ (`executor.rs` 7305-7314), so the two keys are
        // counted and bounded on the way in. Nothing here reads them, as the
        // pin's body reads neither (18637), and the parameter is the crate's
        // `_call` for a handler that reads none — the shape
        // `scene_remote_load_script` and the five `scene_region_identity`
        // handlers take.
        SceneAnswer::ValueDelayed {
            value: SceneValue::Void,
            // `NotImplemented` (278) is a `ScriptShoutError` (269-273), and its
            // `ChatSleep` (258-261) is the engine's 15 ms under `ChatThrottle`
            // and nothing without it.
            sleep_ms: if self.chat_throttle { 15 } else { 0 },
            shout: Some(script_error_shout(
                "Command not implemented: botChangeOwner",
            )),
        }
    }

    /// `botGetAllBotsInRegion` (Q549): `LSLSystemAPI.cs` 18639-18646. The body
    /// asks `IBotManager.GetAllBots()` — `BotManager.cs` 601-605, the session's
    /// keys under its lock — and wraps each id in its `ToString()`, so the
    /// list the script reads holds the region's every bot as a string, with no
    /// permission filter; the no-manager answer is the empty list, and
    /// Ferroan's frame always holds the session, so the empty list is the
    /// empty session's. The ids answer sorted, as the module doc records.
    pub(super) fn scene_bot_get_all_bots(&self, _call: &SceneCall) -> SceneAnswer {
        let mut ids = self.bots.ids();
        ids.sort();
        SceneAnswer::Value(SceneValue::List(
            ids.into_iter()
                .map(|id| ListValue::Text(id.to_string().into_bytes()))
                .collect(),
        ))
    }

    /// `botGetAllMyBotsInRegion` (Q549): `LSLSystemAPI.cs` 18648-18655. The
    /// body asks `IBotManager.GetAllOwnedBots(m_host.OwnerID)` —
    /// `BotManager.cs` 607-614: the session's records filtered to the ones
    /// whose `OwnerID` equals the calling prim's owner, each id in its
    /// `ToString()`. The filter is the record's owner against the host's, with
    /// no permission predicate: a bot the region holds under another owner is
    /// absent from this list and present in the region list's. The ids answer
    /// sorted, as the module doc records.
    pub(super) fn scene_bot_get_all_my_bots(&self, call: &SceneCall) -> SceneAnswer {
        let owner = self.bot_host_owner(call);
        let mut ids = self
            .bots
            .ids()
            .into_iter()
            .filter(|id| {
                self.bots
                    .record(*id)
                    .is_some_and(|record| record.owner == owner)
            })
            .collect::<Vec<Uuid>>();
        ids.sort();
        SceneAnswer::Value(SceneValue::List(
            ids.into_iter()
                .map(|id| ListValue::Text(id.to_string().into_bytes()))
                .collect(),
        ))
    }
}
