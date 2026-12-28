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
// Copyright (c) 2026 Legion Builds
// Copyright (c) Contributors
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
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.OptionalModules/World/NPC/BotManager.cs
//     (`StartBotAnimation` 1515–1524 with the gate at 1518–1519, the
//      presence read at 1521 and the add at 1523, `StopBotAnimation`
//      1526–1535 with the gate at 1529–1530, the presence read at 1532
//      and the remove at 1534, `SetBotProfile` 1541–1563 with the gate
//      at 1544–1545, the four record writes at 1547–1550, the scene read
//      at 1553 and the two NPC writes at 1559–1560, `GetBotProfile`
//      1565–1588 with its outs at 1568–1569, the ungated `GetBot` at
//      1570, the four reads at 1573–1576, the comment at 1578–1579 and
//      the NPC's unconditional win at 1584–1585, and the gate
//      `GetBotWithPermission` 276–282 over `GetBot` 267–274, `GetBotScene`
//      285–288 and `GetBotSP` 317–321)
//   Source/OpenSim.Region.OptionalModules/World/NPC/NPCAvatar.cs
//     (`GiveMoney` 163–166 with the raise at 165, the `profileAbout`
//      setter 101–111 that cuts the about text to the first 255 code
//      units, `profileImage` 113–117 and `NextAnimationSequenceNumber`
//      654–658, which the add and the two profile doors read through)
//   Source/OpenSim.Region.Framework/Interfaces/IBotManager.cs
//     (the four doors' declarations at 186, 189, 194 and 201, and the
//      absence of a give door among them)
//   Source/OpenSim.Region.Framework/Interfaces/INPCModule.cs
//     (`profileAbout` 61 and `profileImage` 62, the two fields the NPC's
//      own copy keeps)
//   Source/OpenSim.Region.OptionalModules/World/NPC/NPCModule.cs
//     (`GetNPC` 406–415, which hands back the NPC both profile doors
//      read, and `CheckPermissions` 451–467 with 482–486, the predicate
//      the gate reads)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The five bodies follow their C# method step by step, in the pin's order
// of checks and with the pin's branches: the gate, then the presence or
// the record read, then the writes. The recording that witnesses the four
// `BotManager` doors is `fixtures/npc/bot-anim-profile.txt`, which
// `tools/npc-oracle` writes by compiling `BotManager.cs`, `IBotManager.cs`,
// `NPCModule.cs` and `INPCModule.cs`, with the small pin files its project
// compiles beside them, from the reference checkout over the row's doubles,
// and doubling `NPCAvatar.cs` instead: the give is measured by the tests
// beside that comparison. The two notices above are the sources' own
// licence text, kept unchanged as `docs/PORTING.md` asks; no line of C#
// code is copied into this file.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
//   the give's gate, which `IBotManager.cs` declares no door to gate, and
//   the three text fields' bound `region.bot-profile-bytes`, which the
//   pin reads no cap for; both are divergences, named in
//   `docs/found/Q637.md` and in the bodies' own docs.
// SPDX-License-Identifier: MIT

//! Q637's bot give, animation and profile (P5.47a): the give `NPCAvatar`
//! raises, the two `BotManager` animation doors and the two profile doors.
//!
//! Four of the five bodies here run the gate Q634's, Q635's and Q636's run —
//! `BotManager.GetBotWithPermission` (`BotManager.cs` 276–282 at Pin10
//! `7dbaf74dd6`), which is [`Scene::bot_door_gate`] — and answer whether the
//! door ran, as Q636's sit and stand answer, because the pin's three methods
//! answer void and throw the presence's absence away at 1522 and 1533. The
//! fifth does not gate: `GetBotProfile` (1570) calls `GetBot` (267–274) and not
//! `GetBotWithPermission`, so any caller in the region may read any bot's
//! profile, and that asymmetry with the write beside it (1544) is the pin's own
//! and is reproduced rather than settled.
//!
//! The give is the one door here with no `BotManager` twin. The pin's
//! `IBotManager.cs` declares no give door and nothing in the tree calls
//! `NPCAvatar.GiveMoney` (163–166); a viewer's own give arrives as a
//! `MoneyTransferRequest` packet (`LLClientView.cs` 8901–8909), which is not
//! this row. So the gate is a Ferroan addition and [`crate::npc::BotGiveVerdict`]
//! records it as a divergence, and what the door raises is the transfer itself
//! and not a module's answer: the pin's chain is the avatar's event into
//! `Scene.ProcessMoneyTransferRequest` (`Scene.PacketHandlers.cs` 292–299) into
//! `EventManager.TriggerMoneyTransfer` (`EventManager.cs` 1468), and the tree
//! ships two subscribers to it and neither posts from a give:
//! `SampleMoneyModule.MoneyTransferAction` (736–739, subscribed at 164) has an
//! empty body, and `DTLNSLMoneyModule` subscribes its own at 487 with a handler
//! (1098–1144) that reaches the currency module's `TransferMoney` (1740) at
//! 1142 once selling is enabled (1102) and the sender and the receiver differ
//! (1105–1108) — another module and another money path, a balance query against
//! a money server (1755) and an XML-RPC transfer request in place of it, and one
//! a region registers only when `[Economy]` names it. With no money module
//! loaded and with `SampleMoneyModule` the outcome is the same one: nothing
//! moves, no packet goes out and no alert is raised. Ferroan holds no money server, so the transfer is
//! left open as Q38b's (P1.15a–h) and this row builds no module;
//! [`crate::npc::BotGiveVerdict::Raised`] carries the five arguments so a test
//! can hold what the pin would have posted.
//!
//! The two bodies that read the scene and the module's record answer a value,
//! so they live here beside the frame's other `impl Scene` methods and
//! `frame.rs` carries only the `mod` line, the five `Request` variants, the five
//! dispatch arms in name order and the five thin doors, per the busy-file rule.

use super::*;

impl Scene {
    // ── Q637 (P5.47a): the give, the two animations, the two profiles ───────

    /// `NPCAvatar.GiveMoney` (`NPCAvatar.cs` 163–166) behind `BotManager`'s
    /// gate: the give door's body.
    ///
    /// 165 is the whole method: `OnMoneyTransferRequest(m_uuid, target, amount,
    /// 1, "Payment")`. The source is the avatar's own id and not the caller's,
    /// the target is raised whatever it is — the pin tests neither the region,
    /// nor the target's presence, nor that it is not the source — and the
    /// transaction type and the description are the two constants
    /// [`crate::npc::BOT_GIVE_TRANSACTION_TYPE`] and
    /// [`crate::npc::BOT_GIVE_DESCRIPTION`] carry. The amount is an `int` at
    /// both ends, so nothing narrows it and no bound is charged; a negative
    /// amount is one a money module would refuse and this raises the same.
    ///
    /// The raise is a value and not a post, for the reason
    /// [`crate::npc::NpcTouchVerdict::Grabbed`] records for the touch: Ferroan
    /// holds no event fan-out, the pin's subscription is the scene's own at
    /// `Scene.cs` 3714, and the delivery is the caller's step. Nothing in a
    /// stock region delivers it, which is the pin's outcome with
    /// `SampleMoneyModule`'s empty handler too.
    pub(super) fn bot_give_money(
        &self,
        bot: Uuid,
        target: Uuid,
        amount: i32,
        owner: Uuid,
    ) -> crate::npc::BotGiveVerdict {
        if !self.bot_door_gate(bot, owner) {
            return crate::npc::BotGiveVerdict::Gate;
        }
        crate::npc::BotGiveVerdict::Raised(crate::npc::BotMoneyTransfer {
            source: bot,
            destination: target,
            amount,
            transaction_type: crate::npc::BOT_GIVE_TRANSACTION_TYPE,
            description: crate::npc::BOT_GIVE_DESCRIPTION,
        })
    }

    /// `BotManager.StartBotAnimation` (`BotManager.cs` 1515–1524): the start
    /// door's body.
    ///
    /// 1518–1519 is the gate, 1521 is `GetBotSP(data)` (317–321 — the bot's
    /// stored scene's presence, which for a bot this frame's session holds is
    /// its own presence) and 1522–1523 is
    /// `sp.Animator.AddAnimation(animID, hostID)`. The pin's third argument,
    /// `animName`, is declared at 1515 and never read: the door resolves no
    /// name and no packet carries one, so Ferroan's door does not take it and no
    /// bound is charged for it.
    /// [docs/found/Q637.md](../../../../docs/found/Q637.md) names that.
    ///
    /// The add is the animator's and not a second path beside it:
    /// [`crate::motion::Body::add_bot_animation`] is the pin's one
    /// `AddAnimation` (`ScenePresenceAnimator.cs` 81–97) behind this door, and
    /// the sequence number it takes belongs to the presence's controlling client
    /// and not to the door — the `NPCAvatar`, which answers 1 and spends nothing
    /// (`NPCAvatar.cs` 654–658) — so the sit's default and an animation started
    /// here carry the same number in the pack the viewers are sent, which is the
    /// frame's own [`Self::send_animation_packs`] (Q637). The answer is whether
    /// the door ran and not whether the set took the animation, for the reason
    /// [`Self::sit_bot_on_object`] names: the pin answers void, and a bot with
    /// no presence — or a child presence, over the pin's guard at
    /// `ScenePresenceAnimator.cs` 83–84 — answers `true` here exactly as it does
    /// at the pin.
    pub(super) fn start_bot_animation(
        &mut self,
        bot: Uuid,
        animation: Uuid,
        host: Uuid,
        owner: Uuid,
    ) -> bool {
        if !self.bot_door_gate(bot, owner) {
            return false;
        }
        let Some(avatar) = self.presences.get_mut(&bot) else {
            // 1520–1523: `GetBotSP` answered null and the add never runs. The
            // door ran, which is what this answers.
            return true;
        };
        avatar.body.add_bot_animation(animation, host);
        true
    }

    /// `BotManager.StopBotAnimation` (`BotManager.cs` 1526–1535): the stop
    /// door's body.
    ///
    /// The gate and the scene read as [`Self::start_bot_animation`] reads them,
    /// and 1533–1534 is `sp.Animator.RemoveAnimation(animID, false)` — the
    /// pin's default flag, which is
    /// [`crate::motion::Body::remove_scripted_animation`]'s and so needs no
    /// second wrapper.
    /// The flag is the one that tells a wrong port from this one: `false`
    /// resets the default to `STAND` when the stop names it
    /// (`AnimationSet.Remove`, `Animation/AnimationSet.cs`), and `true` would
    /// leave no default at all. `animName` (1526) is unread here too.
    ///
    /// The answer is whether the door ran, for the reason
    /// [`Self::start_bot_animation`] names.
    pub(super) fn stop_bot_animation(&mut self, bot: Uuid, animation: Uuid, owner: Uuid) -> bool {
        if !self.bot_door_gate(bot, owner) {
            return false;
        }
        let Some(avatar) = self.presences.get_mut(&bot) else {
            return true;
        };
        avatar.body.remove_scripted_animation(animation);
        true
    }

    /// `BotManager.SetBotProfile` (`BotManager.cs` 1541–1563): the write door's
    /// body.
    ///
    /// 1543–1544 is the gate. 1547–1550 writes the record's four fields, each
    /// only when its argument is not null or has a value — a null argument
    /// leaves the field as it was, and the pin's field initials are the three
    /// empty strings and the zero id (69–72), which is what
    /// [`crate::bot::BotRecord::new`] stores. 1553–1563 then reads the bot's
    /// scene and the module's record and writes the NPC's two fields, the about
    /// text through `NPCAvatar.profileAbout`'s setter and so cut to the first 255
    /// code units ([`crate::npc::cap_profile_about`]) while the image id is
    /// stored as given. The scene read is the pin's cross-region case and
    /// Ferroan's frame holds no bot but its own, so 1554's null is unreachable
    /// here and [`Self::bot_chat`] records the same for its read; what is
    /// reachable is 1557's null, a session with no record for the id, and the
    /// record's four fields are then the whole of what the door wrote.
    ///
    /// The record's about text is **not** cut. The pin cuts the NPC's copy and
    /// not the `BotData` field beside it, so the two differ for a text past 255
    /// code units and only the record's survives the NPC's removal — which is
    /// what [`Self::get_bot_profile`] then answers.
    ///
    /// The three text fields are bounded here, on the caller's thread, before
    /// any of them is copied: `region.bot-profile-bytes` under
    /// [`crate::npc::BOT_PROFILE_ROUTE`], charged once per field by the door in
    /// `frame.rs` in the order the pin's signature lists them. A field past the
    /// bound refuses the whole door, which then answers `false` and leaves every
    /// field as it was; the pin reads no cap at all and would have stored it, so
    /// this is a divergence and the limit's own file names it.
    pub(super) fn set_bot_profile(
        &mut self,
        bot: Uuid,
        about: Option<&str>,
        email: Option<&str>,
        image: Option<Uuid>,
        url: Option<&str>,
        owner: Uuid,
    ) -> bool {
        if !self.bot_door_gate(bot, owner) {
            return false;
        }
        if let Some(record) = self.bots.record_mut(bot) {
            if let Some(text) = about {
                record.about_text = text.to_owned();
            }
            if let Some(text) = email {
                record.email = text.to_owned();
            }
            if let Some(id) = image {
                record.image_id = id;
            }
            if let Some(text) = url {
                record.profile_url = text.to_owned();
            }
        }
        // 1553–1563: the NPC's two fields, over the ones above and only when
        // their argument was given.
        if let Some(npc) = self.npcs.get_mut(&bot) {
            if let Some(text) = about {
                npc.profile_about = crate::npc::cap_profile_about(text);
            }
            if let Some(id) = image {
                npc.profile_image = id;
            }
        }
        true
    }

    /// `BotManager.GetBotProfile` (`BotManager.cs` 1565–1588): the read door's
    /// body.
    ///
    /// **No gate runs here.** 1570 reads `GetBot` (267–274) and not
    /// `GetBotWithPermission`, so the pin lets any caller read any bot's profile
    /// in the region while its write door (1544) gates, and Ferroan's does the
    /// same. 1568–1569 puts the three empty strings and the zero id in the outs
    /// first and 1571 answers false when there is no record, which is
    /// [`crate::npc::BotProfileRead::Unknown`].
    ///
    /// 1573–1576 reads the record's four, and 1580–1585 then lets the NPC's two
    /// over them while the module holds an NPC for the id. The overwrite is
    /// unconditional, so a record holding an about text and an NPC holding an
    /// empty one answers empty — the pin's own comment at 1578–1579 gives the
    /// reason, that the LSL profile setters write only the NPC's fields. The
    /// scene read at 1580 is the pin's cross-region case and unreachable here,
    /// for the reason [`Self::set_bot_profile`] names; 1581's `m_npcModule?.`
    /// null-conditional is Ferroan's missing map entry, since a region with the
    /// NPC module off holds no record at all and 1571 has already answered.
    pub(super) fn get_bot_profile(&self, bot: Uuid) -> crate::npc::BotProfileRead {
        let Some(record) = self.bots.record(bot) else {
            return crate::npc::BotProfileRead::Unknown;
        };
        let mut profile = crate::npc::BotProfile {
            about_text: record.about_text.clone(),
            email: record.email.clone(),
            image_id: record.image_id,
            profile_url: record.profile_url.clone(),
        };
        if let Some(npc) = self.npcs.get(&bot) {
            profile.about_text = npc.profile_about.clone();
            profile.image_id = npc.profile_image;
        }
        crate::npc::BotProfileRead::Found(profile)
    }
}
