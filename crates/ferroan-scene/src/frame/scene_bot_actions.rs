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
//   Source/OpenSim.Region.OptionalModules/World/NPC/BotManager.cs,
//   Source/Phlox.ScriptEngine/PhloxEngine.cs.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.OptionalModules/World/NPC/BotManager.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//   Source/OpenSim.Region.OptionalModules/World/NPC/NPCAvatar.cs
//   Source/OpenSim.Framework/GridInstantMessage.cs
//   Source/OpenSim.Region.OptionalModules/World/NPC/NPCModule.cs
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//   Source/Phlox.ScriptEngine/PhloxEngine.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.PacketHandlers.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q636's bot actions (P5.47): the five `BotManager` doors over an NPC's
//! chat, instant message, sit, stand and touch.
//!
//! Every door here runs the same gate first — `BotManager.GetBotWithPermission`
//! (`BotManager.cs` 276–282 at Pin10 `7dbaf74dd6`) — which is
//! [`Scene::bot_door_gate`], the gate Q634's and Q635's doors run. Past it the
//! doors call the bodies Q629 and Q630 already ported, so the chat line and the
//! seat are one path and not two, as the row's "chat matches P5.43 for the same
//! text" and "sit and stand match P5.42" ask; what these five add is the gate,
//! and the instant message and the touch, which no row before this one wrote.
//!
//! The two bodies that are new read the scene and answer a verdict, so they
//! live here beside the frame's other `impl Scene` methods and `frame.rs`
//! carries only the `mod` line, the five `Request` variants, the five dispatch
//! arms in name order and the five thin doors, per the busy-file rule.
//! [`crate::npc::NpcTouch`] is raised as a value and not posted, because Ferroan
//! holds no event fan-out: at the pin the avatar's three grab events are the
//! scene's own handlers, subscribed at `Scene.cs` 3650–3652, and the touch post
//! that follows them is P4.20a's (Q837), which this row adds no second path
//! beside.

use super::*;

impl Scene {
    // ── Q636 (P5.47): the bot's chat, instant message, sit, stand and touch ──

    /// `BotManager.BotChat` (`BotManager.cs` 1411–1447): the chat door's body.
    ///
    /// 1414–1417 is the gate and the bot's scene. `GetBotWithPermission` is
    /// [`Self::bot_door_gate`]; `GetBotScene(data)` (285–288) reads
    /// `BotData.BotScene`, the scene the bot was created in, and the pin's null
    /// there is the cross-region bot — one this frame's session does not hold,
    /// since the session is per region and a bot's record is written with the
    /// scene it arrived in. The refusal is recorded and not reachable here.
    ///
    /// 1419–1447 is the switch. Its three cases (1421–1429) call the module's
    /// `Whisper`, `Say` or `Shout`, which is Q630's body and Q630's answer: the
    /// module's dictionary gate, the line `NPCAvatar.SendOnChatFromClient`
    /// raises and the two divergences it records. The switch has no `default`,
    /// so every other `ChatTypeEnum` — `Broadcast` (0xFF) among them, since
    /// `NPCAvatar.Broadcast` has no module route — leaves the door having run
    /// and done nothing, which is [`crate::npc::BotChatVerdict::NoCase`]. The
    /// two typing cases (1430–1446) are not ported: they build an
    /// `OSChatMessage` and raise `EventManager.TriggerOnChatBroadcast`, which
    /// Ferroan has no counterpart for, and the console commands that reach them
    /// are Q554's.
    ///
    /// The bound is charged in the door, on the caller's thread, before the
    /// text is copied — Q630's `region.npc-chat-bytes` under the route
    /// [`crate::npc::CHAT_ROUTE`] names — so [`crate::npc::BotChatVerdict::PastBound`]
    /// is answered before the gate is read and the frame thread never runs.
    pub(super) fn bot_chat(
        &mut self,
        bot: Uuid,
        channel: i32,
        kind: crate::npc::NpcChatKind,
        text: &str,
        owner: Uuid,
    ) -> crate::npc::BotChatVerdict {
        if !self.bot_door_gate(bot, owner) {
            return crate::npc::BotChatVerdict::Gate;
        }
        match kind {
            crate::npc::NpcChatKind::Whisper
            | crate::npc::NpcChatKind::Say
            | crate::npc::NpcChatKind::Shout => {}
            _ => return crate::npc::BotChatVerdict::NoCase,
        }
        // 1421–1429: `m_npcModule.Whisper(botID, scene, message, channel)` and
        // its two siblings, which is Q630's `npc_chat` with the same channel and
        // the same text, and the same name and position reads.
        crate::npc::BotChatVerdict::Chat(self.npc_chat(bot, kind, channel, text))
    }

    /// `NPCAvatar.InstantMessage` (`NPCAvatar.cs` 202–207) behind
    /// `BotManager`'s gate: the bot's instant-message door's body.
    ///
    /// The row names the avatar's method and not
    /// `BotManager.SendInstantMessageForBot` (1449–1467) for the fields, and
    /// the two differ, so the differences are recorded here and not reproduced:
    /// the console route sends `Vector3.Zero` where the avatar sends `Position`,
    /// a `UUID.Random()` session where the avatar sends `UUID.Zero`, and raises
    /// `EventManager.TriggerIncomingInstantMessage` — the region's own inbound
    /// queue — where the avatar raises `OnInstantMessage`, which
    /// `InstantMessageModule.OnClientConnect` (110–113) subscribed to
    /// `OnInstantMessage` (141–190) and which hands the message to the region's
    /// transfer module. Ferroan's door follows the avatar's: the bot's name and
    /// position, as the row's "an IM uses the bot's name and position" says, and
    /// the installed [`InstantMessageDoor`], which is the transfer module
    /// [`crate::instant_message::InstantMessageDoor`] is documented as wrapping.
    /// Which route the console and the script calls take is Q554's to settle.
    ///
    /// The target is not checked. The avatar raises the message to whoever the
    /// caller named and the module's dialog switch (146–156) admits
    /// `MessageFromAgent` and nothing about the recipient, so an IM to an agent
    /// outside the region, to one who is offline and to a nil key is built and
    /// sent the same way; what the transfer module does with it is that module's
    /// and not this row's.
    ///
    /// The text is cut in the door, on the caller's thread, by
    /// [`cap_message`] — the same `script.instant-message-bytes` cut the object
    /// path runs, on a character border — so the copy into the frame's request
    /// carries what will be sent and the bound's readout precedes it.
    pub(super) fn send_instant_message_for_bot(
        &self,
        bot: Uuid,
        target: Uuid,
        text: &str,
        owner: Uuid,
    ) -> crate::npc::NpcInstantMessageVerdict {
        if !self.bot_door_gate(bot, owner) {
            return crate::npc::NpcInstantMessageVerdict::Gate;
        }
        // 202–207 reads the avatar's own two name fields, which are the record
        // the module stored at the create, and not `BotManager.GetBotName`
        // (582–588), which reads the presence's name and answers an empty string
        // without one. The gate has just read the record, so it is here.
        let Some(record) = self.npcs.get(&bot) else {
            return crate::npc::NpcInstantMessageVerdict::Gate;
        };
        // `Position` (242–246) reads `m_scene.Entities[m_uuid].AbsolutePosition`,
        // and Ferroan holds no entity for an id whose presence the frame has
        // already removed: the pin throws `KeyNotFoundException` and the message
        // never leaves the avatar, so nothing is sent here either. The same
        // divergence [`crate::npc::NpcChatRaised::NoEntity`] records for the chat
        // line, for the same read.
        let Some(avatar) = self.presences.get(&bot) else {
            return crate::npc::NpcInstantMessageVerdict::NoEntity;
        };
        // The avatar's `OnInstantMessage` reaches
        // `InstantMessageModule.OnInstantMessage` (141–190), whose first line is
        // the null transfer-module guard at 143–144: it returns, nothing is sent
        // and no alert is raised. A stock region installs no door, so this is the
        // shipped answer.
        let Some(door) = self.instant_message.as_ref() else {
            return crate::npc::NpcInstantMessageVerdict::NoModule;
        };
        let name = format!("{} {}", record.first_name, record.last_name);
        // `GridInstantMessage.cs` 74–103: the twelve-argument constructor fills
        // the estate and the region from the non-null scene it is handed, maps
        // `offline` to a byte and stamps the time when `addTimestamp` is true,
        // which both pinned calls pass. `InstantMessageModule.OnInstantMessage`
        // then forces `im.offline = 0` at 158–159 for a non-null client, and the
        // avatar is one, so the byte is 0 either way; the timestamp the
        // constructor already stamped is not overwritten, since 162 tests it for
        // zero.
        let message = OutboundMessage {
            from_agent_id: bot,
            from_agent_name: name,
            to_agent_id: target,
            dialog: crate::instant_message::DIALOG_MESSAGE_FROM_AGENT,
            from_group: false,
            // Cut in the door, so this is what the caller's thread bounded.
            message: text.to_owned(),
            im_session_id: Uuid::nil(),
            offline: 0,
            position: avatar.pose.position,
            // `Array.Empty<byte>()` at 206 and 1461, and not the object path's
            // bucket: the bucket carries an object's location as a link, and a
            // bot's message carries a bot's position in `position`.
            binary_bucket: Vec::new(),
            parent_estate_id: self.region_info.estate.parent_estate_id,
            region_id: self.im_region_id,
            timestamp: unix_seconds(self.wall_now()) as u32,
        };
        match door.send(&message) {
            Ok(()) => crate::npc::NpcInstantMessageVerdict::Sent,
            // The module's own bound, which the pin's has none; the frame's
            // established shape for a refusal, and unreachable from what this
            // body builds.
            Err(InstantMessageDoorError::Bound) => crate::npc::NpcInstantMessageVerdict::Bound,
        }
    }

    /// `BotManager.SitBotOnObject` (`BotManager.cs` 1470–1477): the sit door's
    /// body.
    ///
    /// 1472–1475 is the gate, the bot's scene and the null test the call sits
    /// behind, read as [`Self::bot_chat`] reads them, and 1476 is
    /// `m_npcModule.Sit(botID, objectID, scene)` — which is Q629's body and its
    /// two refusals, a record the module does not hold (333) and a presence the
    /// scene does not hold (336). The first is `fixtures/npc/move-sit-stand.txt`'s
    /// `sit-unknown`, the second `fixtures/npc/bot-actions.txt`'s
    /// `sit-without-presence`, which runs this door and records the sit not
    /// reaching the presence.
    ///
    /// The answer is whether the door ran, as Q634's and Q635's are, and not the
    /// module's `bool`: the pin's method answers void and throws
    /// `NPCModule.Sit`'s answer away at 1476, so a bot with no presence answers
    /// `true` here exactly as it does at the pin. The module's own answer stays
    /// observable through Q629's door, which is the one that answers it.
    pub(super) fn sit_bot_on_object(&mut self, bot: Uuid, part: Uuid, owner: Uuid) -> bool {
        if !self.bot_door_gate(bot, owner) {
            return false;
        }
        self.npc_sit(bot, part);
        true
    }

    /// `BotManager.StandBotUp` (`BotManager.cs` 1479–1486): the stand door's
    /// body.
    ///
    /// The gate and the scene read as [`Self::sit_bot_on_object`] reads them, and
    /// 1485 is `m_npcModule.Stand(botID, scene)` — Q629's body, whose two
    /// refusals are the sit's at 368 and 371, recorded by
    /// `fixtures/npc/move-sit-stand.txt`'s `stand-unknown` and
    /// `fixtures/npc/bot-actions.txt`'s `stand-without-presence`, and whose
    /// `ScenePresence.StandUp` (3334–3436) is called with the pin's default
    /// `addPhys`.
    /// A bot that is not seated stands up anyway: `StandUp` clears the sit state
    /// it finds and runs its ground half when there is none, which is the pin's
    /// behaviour and the row's "standing when not seated". That half is cited and
    /// not recorded — the oracle compiles `NPCModule.cs` and not
    /// `ScenePresence.cs` — so it is [`Self::stand_up_presence`]'s reading of
    /// 3338–3342 and 3344–3428, and `stand-after-sit` records only that the stand
    /// ran after a sit.
    ///
    /// The answer is whether the door ran, for the reason
    /// [`Self::sit_bot_on_object`] names.
    pub(super) fn stand_bot_up(&mut self, bot: Uuid, owner: Uuid) -> bool {
        if !self.bot_door_gate(bot, owner) {
            return false;
        }
        self.npc_stand(bot);
        true
    }

    /// `NPCAvatar.Touch` (`NPCAvatar.cs` 168–194) behind
    /// `BotManager`'s gate: the touch door's body.
    ///
    /// 1490–1492 is the gate and then `m_npcModule.Touch(botID, objectID)` with
    /// **no** scene lookup — `NPCModule.Touch` (383–392) reads its dictionary and
    /// nothing else, unlike the sit (333–336) and the stand (368–371) — so a
    /// touch names a part and never a region, and the frame's gate has just read
    /// the record the module's dictionary gate reads. [`crate::npc::NpcTouchVerdict::Unknown`]
    /// is therefore the gate's answer and nothing else.
    ///
    /// 170–172 is the part: `m_scene.GetSceneObjectPart(target)`, the same call
    /// the sit reads (`Scene.cs` 3575), so [`StoredScene::touch_facts`] resolves
    /// it the way [`StoredScene::sit_facts`] does and a part the store does not
    /// hold answers [`crate::npc::NpcTouchVerdict::NoPart`].
    ///
    /// 174–178 is the touchability test and [`crate::npc::touchable`] carries its
    /// two steps: the part's own, and the group root's only when the part is a
    /// child. Ferroan has no per-part script-event mask on the frame thread, so
    /// the mask test is the part's and the root's LSL script items — the list the
    /// pin's own fan-out walk posts to (`PhloxEngine.cs` 2036–2044) — and which
    /// of the three touch events a script declares is the engine's gate at
    /// delivery. A child part whose root is scripted is touchable and the
    /// [`crate::npc::NpcTouch`] names the child, so the root's scripts hear the
    /// touch through the pass rule and not through this body.
    ///
    /// 186–194 is the grab: the offset the pin negates, the root's group position
    /// the second call carries, the surface arguments and the part's
    /// `PassTouches`, which `ProcessObjectGrab` reads after the part's own
    /// `touch_start` test (`Scene.PacketHandlers.cs` 315–353). The pin's
    /// `if (OnGrabObject == null) return false;` (189–190) has no Ferroan
    /// counterpart, for the reason [`crate::npc::NpcTouchVerdict::Grabbed`]
    /// records: the handler is the scene's own subscription installed at
    /// `Scene.cs` 3650–3652, and Ferroan raises the grab as a value the caller
    /// delivers instead.
    pub(super) fn bot_touch_object(
        &self,
        bot: Uuid,
        object: Uuid,
        owner: Uuid,
    ) -> crate::npc::NpcTouchVerdict {
        if !self.bot_door_gate(bot, owner) {
            return crate::npc::NpcTouchVerdict::Unknown;
        }
        let Some(facts) = self.objects.touch_facts(object) else {
            return crate::npc::NpcTouchVerdict::NoPart;
        };
        if !crate::npc::touchable(facts.scripted, facts.root_scripted, facts.is_root) {
            return crate::npc::NpcTouchVerdict::NotTouchable;
        }
        crate::npc::NpcTouchVerdict::Grabbed(crate::npc::NpcTouch {
            local_id: facts.local_id,
            part: facts.uuid,
            // 186: `Vector3 offset = part.OffsetPosition * -1.0f;`. Negation is
            // exact in IEEE 754, so `-x` and `x * -1.0f` agree on every finite
            // value, on both zeros and on a NaN's sign bit.
            offset: [-facts.offset[0], -facts.offset[1], -facts.offset[2]],
            root_position: facts.root_group_position,
            surface: crate::npc::NpcTouchSurface::invalid(),
            pass_touches: facts.pass_touches,
        })
    }
}
