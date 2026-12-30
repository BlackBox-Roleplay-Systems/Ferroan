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
//   Source/OpenSim.Region.CoreModules/Avatar/UserProfiles/UserProfileModule.cs
//     (RequestAvatarProperties 1629-1748, its NPC arm 1647-1655 and
//       FindPresence 1957-1964)
//   Source/OpenSim.Region.OptionalModules/World/NPC/NPCAvatar.cs
//     (profileAbout 101-111, profileImage 113-117, Born 631-635)
//   OpenSim-NGC/OpenSim-Tranquillity @
//     7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The three fields a viewer's (169) gets for a bot (Q885, row P5.47d). The
//! circuit posts the request through `TerrainFrame::avatar_properties` behind
//! `HandleAvatarPropertiesRequest` (`LLClientView.cs` 9060-9064), which reads
//! the packet's `AgentData.AvatarID` and nothing else and raises
//! `OnRequestAvatarProperties`; `UserProfileModule` subscribes and its
//! `RequestAvatarProperties` (1629) answers. This file is the frame's half of
//! that handler's NPC arm, and only of that arm.
//!
//! The arm (1647-1655) is `FindPresence(avatarID)` — 1957-1964, the scene's own
//! presence and not a child of it — then `p.IsNPC`, and then three reads off
//! `((INPC)(p.ControllingClient))`: `profileAbout`, `Born` and `profileImage`.
//! Those three are [`crate::npc::NpcAvatarProfile`] and they are all this method
//! answers. The eleven arguments the arm passes beside them are literals of the
//! arm and not of the bot — the six of the (171), the membership text, the other
//! text, the flags, the two zero ids and the empty profile URL, and the five of
//! the (172), two zero masks and three texts — and they live in
//! `ferroan-client`'s `circuit_avatar_properties`, which builds the two packets.
//! A request the frame answers with nothing sends nothing, which is what the pin
//! does past 1655 for an id that is not a root NPC here: it goes on to the
//! profile-service cache and the `AsyncPropsRequest` (1657 and after), and
//! Ferroan has no such call on this route.
//!
//! Three parts of the handler have no counterpart here and each is a decision
//! rather than an omission. The zero-id early return (1631-1636) is not written
//! because a zero id is never a presence, so the lookup below answers nothing
//! for it either way and a branch that cannot be told apart from its absence
//! would only invite a test that proves nothing. The `Constants.m_MrOpenSimID`
//! arm (1638-1646) is another row's: it answers one hardcoded id with its own
//! text and the same interests reply, it is not the bot arm, and
//! [docs/found/Q885.md](../../../../docs/found/Q885.md) proposes it. And the
//! cache, the `AsyncPropsRequest` and the `IsLocalGridUser` test (1657 onward,
//! 1708) are the profile service's, which is Q860's
//! `crates/ferroan-region/src/profile_bridge.rs` and not this row's.
//!
//! The frame does no I/O here (D39): the two map lookups and one format are all
//! of it, and [`crate::npc::born_text`] is a pure function of the record's
//! instant.

use super::*;

impl Scene {
    /// `UserProfileModule.RequestAvatarProperties`'s NPC arm (1647-1655) read
    /// from the frame, and `FindPresence` (1957-1964) in front of it.
    ///
    /// The arm's two tests are the two `?` and the two `return None` below, in
    /// the pin's order: the presence first — `GetScenePresence` and then
    /// `!IsChildAgent`, which is [`crate::motion::Body::child_agent`] and not
    /// [`crate::motion::Body::is_child`], because `FindPresence` reads the flag
    /// alone and not the "not yet arrived" half `ScenePresence.Update` uses — and
    /// `IsNPC` second, which is [`crate::npc::PresenceType::Npc`], the flag
    /// `ScenePresence.cs` 137 sets from `PresenceType.Npc` (property at 118).
    ///
    /// [`crate::npc::NpcRecord`]'s three fields are then the arm's three reads.
    /// `profileAbout`
    /// is the string `NPCAvatar`'s setter (101-111) already cut, so no second cut
    /// runs here; `profileImage` is what 113-117 stored and is the zero id until
    /// a write gives it one; and `Born` is formatted from the record's instant,
    /// because the pin stores the text at create (`NPCModule.cs` 179, 232) and
    /// Ferroan stores the instant and formats it on the way out.
    ///
    /// The last `?` is Ferroan's and has no counterpart at the pin: an NPC
    /// presence always has a controlling client, so `p.ControllingClient` is
    /// never null there, while a Ferroan bot holds its two fields on the record
    /// and a presence whose record is gone has nothing to read. That answers
    /// nothing rather than empty fields, the shape [`Self::get_bot_profile`]
    /// gives for the same missing map entry — no packet, and the viewer's request
    /// simply goes unanswered. No production door reaches it: `NPCModule.cs` 228
    /// seats the presence and 236 the record in one `CreateNPC`, and
    /// `DeleteNPC` removes both at 435 and 438.
    pub(super) fn npc_avatar_profile(&self, target: Uuid) -> Option<crate::npc::NpcAvatarProfile> {
        // `FindPresence`'s `GetScenePresence` (1959) and `!IsChildAgent` (1960).
        let avatar = self.presences.get(&target)?;
        if avatar.body.child_agent() {
            return None;
        }
        // `p.IsNPC` (1648).
        if avatar.presence != crate::npc::PresenceType::Npc {
            return None;
        }
        let record = self.npcs.get(&target)?;
        Some(crate::npc::NpcAvatarProfile {
            about: record.profile_about.clone(),
            born: crate::npc::born_text(record.born_ms),
            image: record.profile_image,
        })
    }
}
