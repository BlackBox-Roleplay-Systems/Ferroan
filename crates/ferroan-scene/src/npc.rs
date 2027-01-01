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
//   Source/OpenSim.Region.OptionalModules/World/NPC/NPCModule.cs
//     (the cap field initial 48, `Initialise` 54–76, `AddRegion`'s enabled
//      gate 78–82, the cap test inside `CreateNPC` 162–166, `CreateNPC`'s
//      body 151–244 with the avatar-id collision refusal 171–176,
//      `SetNPCAppearance` 121–149, `DeleteNPC` 417–449, `IsNPC` 108–119,
//      `GetNPC` 406–415, `GetOwner` 394–404, `Say`'s two overloads
//      294–312, `Shout` 314–327, `Whisper` 348–362, `Sit` 329–340, `Stand`
//      364–375 and `Touch` 383–392)
//   Source/OpenSim.Region.OptionalModules/World/NPC/NPCAvatar.cs
//     (the two constructors 74–99, `AgentId` 571–575, `Name` 597–600,
//      `Born`/`ActiveGroupId`/`CircuitCode`/`OwnerID`/`SenseAsAgent`, the
//      five chat methods 138–161, `Touch` 168–194 with `hasTouchEvents`
//      196–199, `InstantMessage` 202–207, `Position` 242–246,
//      `SendOnChatFromClient` 255–278, the `OnChatFromClient` event 294 and
//      the three grab events 336–338)
//   Source/OpenSim.Region.Framework/Scenes/AgentCircuitData.cs and
//     Source/OpenSim.Framework/AgentCircuitManager.cs (`AddNewCircuit` 85–96,
//      `GetAgentCircuitData` 142–157, `RemoveCircuit` 111–140)
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs (`AddNewAgent` 3382 with
//      its `SubscribeToClientEvents` call 3434, `CloseAgent` 5286–5355,
//      `RemoveClient` 4009–4129, `SubscribeToClientEvents` 3600–3603 and
//      `SubscribeToClientPrimEvents` 3618 with the three grab subscriptions
//      3650–3652)
//   Source/OpenSim.Region.Framework/Scenes/Scene.PacketHandlers.cs
//     (`ProcessObjectGrab` 315–353, `ProcessObjectGrabUpdate` 355–398 and
//      `ProcessObjectDeGrab` 400–429, the three handlers an NPC's grab events
//      reach)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs and
//     SceneObjectGroup.cs (`SceneObjectPart.ScriptEvents` 1384–1387 and its
//      `aggregateScriptEvents` 5451–5465, the `scriptEvents` flags
//      `SceneObjectGroup.cs` 101–159 whose `anytouch` (155) the touch test
//      masks with)
//   Source/OpenSim.Framework/GridInstantMessage.cs (the twelve-argument
//     constructor 74–103, which fills the estate and region from a non-null
//     scene, maps `offline` to a byte and stamps the time)
//   Source/OpenSim.Framework/SurfaceTouchEventArgs.cs (32–40, the six fields
//     the avatar's touch builds)
//   Source/OpenSim.Region.CoreModules/Avatar/InstantMessage/
//     InstantMessageModule.cs (`OnClientConnect` 110–113, which subscribes the
//     avatar's `OnInstantMessage`, and `OnInstantMessage` 141–190, the handler
//     the message reaches: the null transfer-module guard 143–144, the dialog
//     switch 146–156 that admits `MessageFromAgent`, `offline = 0` at 158–159
//     and the transfer call 165–189)
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//     (`CompleteMovement` 2325, the NPC attachment rez 2531–2546,
//      `LocalId = m_scene.AllocateLocalId()` 1204, `Grouptitle` 704–709)
//   Source/OpenSim.Region.Framework/Interfaces/INPCModule.cs
//     (`NPCOptionsFlags` 35–43, the `INPCModule` surface 100–200, `Say`
//      216 and 229, `Shout` 242 and `Whisper` 255)
//   Source/OpenSim.Region.Framework/Interfaces/IAttachmentsModule.cs
//     (`RezAttachments` 60, `DeleteAttachmentsFromScene`)
//   Source/OpenSim.Framework/PresenceType.cs (`PresenceType` 32–36)
//   Source/OpenSim.Region.OptionalModules/World/NPC/BotManager.cs
//     (`Initialise` 184–197, the same `[NPC]` test the bot module takes,
//      `GetBotWithPermission` 276–282, `GetBotScene` 285–288, `GetBotName`
//      582–588 and the five doors of Q636: `BotChat` 1411–1447,
//      `SendInstantMessageForBot` 1449–1467, `SitBotOnObject` 1470–1477,
//      `StandBotUp` 1479–1486 and `BotTouchObject` 1488–1493)
//   Source/OpenSim.Server.RegionServer/AppData/RegionServerDefaults.ini
//     (the shipped `[NPC]` section 2829–2850, every key commented)
//   KanikaBreed/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The bot module's session is P5.45 and the NPC's permissions are P5.44;
// neither is ported here. The move, sit and stand are (P5.42, Q629) and the
// say, shout, whisper and broadcast chat is (P5.43, Q630). The bot's own five
// doors are (P5.47, Q636): their bodies are
// `frame/scene_bot_actions.rs`, and this file holds what they read — the
// avatar's instant-message and touch contracts, the chat gate's verdicts and
// the touchability test. The presence's
// absence from the grid presence and grid-user reports is structural in
// Ferroan: a seated NPC gets no viewer circuit, so neither detector's
// `OnMakeRootAgent` path is reached (`PresenceDetector.cs` 64–87 and
// `ActivityDetector.cs` 67–93, each returning on `sp.IsNPC` before it reports).
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's NPC module: which `[NPC]` section enables it, the per-scene
//! creation cap, the presence kind an NPC seats as (Q627), the create,
//! appearance-change and delete paths an NPC's life runs through (Q628), and
//! the say, shout, whisper and broadcast line an NPC sends (Q630).
//!
//! Tranquillity's [`NPCModule`] turns on only when a `[NPC]` section exists
//! and its `Enabled` key is true, and that key defaults to true
//! (`NPCModule.cs` 54–58). The shipped `RegionServerDefaults.ini` carries the
//! section with every key commented (2829–2850), so a stock region runs the
//! module with the Nini defaults: the four option flags true and the cap at
//! its field initial, 40 (48). A region with no `[NPC]` section runs neither
//! this module nor `BotManager`, which takes the same test
//! (`BotManager.cs` 184–189); the bot module itself is P5.45.
//!
//! The cap gate is `m_MaxNumberNPCperScene > 0` (162–166), so a configured 0
//! and a negative value are both unlimited, as the shipped ini comment says
//! (2833–2835). The count the gate compares is the pin's
//! `Scene.GetRootNPCCount`, which at this pin delegates to the root-*agent*
//! count (`Scene.cs` 5708–5711, TB308); [`NpcModule::cap_allows`] takes that
//! count from its caller, and the create supplies it: every root presence,
//! viewers and created NPCs included.
//!
//! [`NpcCreate`] is the door input the frame's create runs: the cap gate,
//! the agent-id collision refusal (171–176), the seat `AddNewAgent` makes
//! (228), the arrival `CompleteMovement` gives it (234 — root promotion and
//! the announcement every other viewer gets), the attachments rez the arrival
//! runs through the [`NpcAttachments`] door (2531–2546, `None` until the
//! attachments rows P2.13a–g install one), and the in-memory record the
//! module keeps (232–236). The frame's delete door is the close:
//! `CloseAgent` and the record's removal (417–449). Nothing either writes
//! goes to the region store: the pin's `CreateNPC`, `DeleteNPC`, `CloseAgent`
//! and `RemoveClient` contain no persistence call, and the frame's create and
//! delete touch no store channel.
//!
//! The chat doors are Q630's. `Say`'s two overloads (294–312), `Shout` (314–327)
//! and `Whisper` (348–362) each read the `m_avatars` record and nothing else —
//! none of the three has a `TryGetScenePresence`, unlike the move (251, 254),
//! the sit (333–336) and the stand (366–371) — so an id the record holds
//! answers `true` and hands the avatar its channel and text even when the
//! presence is gone, and that asymmetry is what `fixtures/npc/say.txt`'s
//! `say-record-without-presence` records. What the avatar then runs is
//! `SendOnChatFromClient` (255–278): the trim (260), the empty channel-0 drop
//! (261–262) and the line's fields, the channel, the NPC's name (597–600), the
//! trimmed text, its agent id (`SenderUUID`, 273) and its position (242–246).
//! `NPCAvatar.cs` is compiled by no oracle here, so those three are cited lines
//! and not recordings, pinned by `send_on_chat_from_client` and the tests
//! beside it. [`NpcChatKind`] is the `ChatTypeEnum` byte each of the four
//! avatar methods names (138–161); `Broadcast` (158–161) has no module route,
//! and neither compiled pin type declares one, which the fixture records by
//! reflection. What the raised line does next is the caller's step,
//! `ferroan_client::deliver_npc_chat`: Ferroan holds no event fan-out, and the
//! pin's handler is `ChatModule`'s subscription installed through
//! `Scene.AddNewAgent` (`Scene.cs` 3466, `ChatModule.cs` 155–158). The one bound
//! is `region.npc-chat-bytes`, 4,096 bytes
//! ([LIMITS.md](../../../docs/LIMITS.md)), charged in the door on the caller's
//! thread before the text is copied into the request. It sits above the longest
//! line the pin can deliver. The module reads no cap and its cut keeps the
//! first 1000 UTF-16 code units past 1100 (`ChatModule.cs` 260–261), and the
//! cut only runs past 1100, so what it emits is at most 1100 code units — a
//! line of 1100 or fewer arrives whole — and one code unit carries at most
//! three UTF-8 bytes (a BMP code point above U+07FF is three; an astral pair
//! is two units for four), so at most 3300. The viewer's packet writer
//! truncates further still, to 1024 bytes (`LLClientView.cs` 1137). 4096 sits
//! above all of it, so the bound never shortens a line it admits. A line past
//! it is one the pin would have cut and delivered, and refusing it is the
//! divergence [`NpcChatRaised::PastBound`] records.
//!
//! The bot's five doors are Q636's (P5.47), and they sit above these bodies
//! rather than beside them: `BotManager` gates each one with
//! `GetBotWithPermission` (276–282) and then calls the module method Q629 and
//! Q630 already ported, so the chat line, the seat and the stand are one path
//! and not two. What Q636 adds is the gate, the instant message and the touch.
//! [`BotChatVerdict`] is `BotChat`'s own switch over `ChatTypeEnum`, whose
//! three cases reach the module and whose absence of a `default` leaves
//! `Broadcast` and every other type doing nothing here; [`NpcTouchVerdict`] and
//! [`NpcTouch`] are `NPCAvatar.Touch`'s (168–194), which at the pin raises three
//! grab events the scene subscribed at `Scene.cs` 3650–3652 and which Ferroan
//! raises as a value the caller delivers, the shape the chat line takes; and
//! [`NpcInstantMessageVerdict`] is `NPCAvatar.InstantMessage`'s (202–207), which
//! builds a `GridInstantMessage` from the bot's name and position and raises it
//! to `InstantMessageModule.OnInstantMessage` (141–190) and so to the region's
//! transfer module — the door the frame installs. No bound is new: the chat text
//! is Q630's `region.npc-chat-bytes` under the same route, and the message text
//! is `script.instant-message-bytes`'s cut, which `instant_message::cap_message`
//! already runs on character borders.

use chrono::{Datelike, Timelike};
use ferroan_diag::{Kind, NPC_CAP};
use uuid::Uuid;

use crate::outfit::Outfit;

/// `NPCModule.cs` 48: the field initial, and the `GetInt` default at 74.
pub const DEFAULT_MAX_NPCS_PER_SCENE: i32 = 40;

/// The route the create door reports under: the cap refusal
/// (`NPCModule.cs` 162–166, the pin's `return UUID.Zero`), and the two input
/// bounds the door charges (Q628).
pub(crate) const CREATE_ROUTE: &str = "npc.create";

/// `PresenceType.cs` 32–36. `ScenePresence.PresenceType` sets `IsNPC` from it
/// (`ScenePresence.cs` 131–137); a Ferroan presence carries the kind beside
/// its pose, and the frame seats an NPC with no viewer circuit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PresenceType {
    /// A viewer login. The default: every presence the admission path seats.
    #[default]
    User,
    /// `PresenceType.Npc`. An NPC seats with no viewer circuit, no caps and no
    /// grid presence or grid-user report, and becomes a root presence when its
    /// create completes the movement: `CompleteMovement` calls `MakeRootAgent`,
    /// which swaps the root count carrying `IsNPC` and fires `OnMakeRootAgent`,
    /// the event both grid detectors answer by returning on `sp.IsNPC`
    /// (`ScenePresence.cs` 2375, 1435, 1650 and 1659). P5.41.
    Npc,
}

/// The resolved `[NPC]` section: [`NpcModuleConfig::default`] is the shipped
/// region, the master ini's section with every key commented, so the Nini
/// defaults apply. A region that names no `[NPC]` section is
/// [`NpcModuleConfig::disabled`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NpcModuleConfig {
    /// `config != null && config.GetBoolean("Enabled", true)` (58). False for
    /// a missing section and for `Enabled = false`; a value that is neither
    /// `true` nor `false` stops startup, as Nini's `GetBoolean` throwing
    /// `ArgumentException` out of `Initialise` does.
    pub enabled: bool,
    /// `AllowNotOwned` (62–63), default true. Read only while enabled, so a
    /// disabled module keeps every flag at `NPCOptionsFlags.None` (59).
    pub allow_not_owned: bool,
    /// `AllowSenseAsAvatar` (65–66), default true. Read only while enabled.
    pub allow_sense_as_avatar: bool,
    /// `AllowCloneOtherAvatars` (68–69), default true. Read only while
    /// enabled.
    pub allow_clone_other_avatars: bool,
    /// `NoNPCGroup` (71–72), default true. True means the module does not
    /// force the `- NPC -` title. Read only while enabled.
    pub no_npc_group: bool,
    /// `MaxNumberNPCsPerScene` (74), the field initial 40 (48) as the default.
    /// Read only while enabled, so a disabled module keeps 40 whatever the
    /// section sets. A value that is not a signed 32-bit integer stops
    /// startup, as `GetInt` throwing does; the pin throws `OverflowException`
    /// past the i32 range where Rust's parse fails, and both stop the region.
    pub max_npcs_per_scene: i32,
}

impl Default for NpcModuleConfig {
    /// The shipped region: the `[NPC]` section exists (2829–2850) with every
    /// key commented, so `GetBoolean` answers its default true for `Enabled`
    /// and the four flags, and `GetInt` answers 40 for the cap.
    fn default() -> Self {
        Self {
            enabled: true,
            allow_not_owned: true,
            allow_sense_as_avatar: true,
            allow_clone_other_avatars: true,
            no_npc_group: true,
            max_npcs_per_scene: DEFAULT_MAX_NPCS_PER_SCENE,
        }
    }
}

impl NpcModuleConfig {
    /// A missing `[NPC]` section, or one with `Enabled` false: `Initialise`
    /// sets `Enabled` false (58), leaves the flags at `None` (59) and never
    /// reaches the four flag reads or the cap read (60–75), so the cap field
    /// keeps its initial 40 (48) whatever the section sets.
    pub fn disabled() -> Self {
        Self {
            enabled: false,
            allow_not_owned: false,
            allow_sense_as_avatar: false,
            allow_clone_other_avatars: false,
            no_npc_group: false,
            max_npcs_per_scene: DEFAULT_MAX_NPCS_PER_SCENE,
        }
    }
}

/// The region's NPC module, installed from the resolved `[NPC]` section
/// before logins as the pin's `Initialise` runs before the first client
/// (`NPCModule.cs` 54). The default is the shipped region.
#[derive(Clone, Debug)]
pub struct NpcModule {
    config: NpcModuleConfig,
}

impl Default for NpcModule {
    fn default() -> Self {
        Self::new(NpcModuleConfig::default())
    }
}

impl NpcModule {
    pub fn new(config: NpcModuleConfig) -> Self {
        Self { config }
    }

    /// `Enabled` (52, 58). `AddRegion` registers `INPCModule` only while it is
    /// true (78–82), so a disabled module is never reached by a scene.
    pub fn enabled(&self) -> bool {
        self.config.enabled
    }

    /// The resolved section: the four option flags and the cap.
    pub fn config(&self) -> &NpcModuleConfig {
        &self.config
    }

    /// `m_MaxNumberNPCperScene` (48, 74).
    pub fn max_npcs_per_scene(&self) -> i32 {
        self.config.max_npcs_per_scene
    }

    /// The cap test of `CreateNPC` (162–166): the gate is
    /// `m_MaxNumberNPCperScene > 0`, so a configured 0 and a negative value
    /// are both unlimited, and past the gate a scene that already holds
    /// `current` root presences refuses one more at or above the cap. The pin
    /// compares `scene.GetRootNPCCount()`, which at this pin is the root-agent
    /// count (`Scene.cs` 5708–5711, TB308); the count is the caller's, and
    /// the frame's create supplies it as every root presence, viewers and
    /// created NPCs included (Q628). A refusal reports `region.npc-cap`.
    pub fn cap_allows(&self, current: usize) -> bool {
        let max = self.config.max_npcs_per_scene;
        // The gate is `> 0`, so `max` fits a `u64` here without a cast that
        // could wrap.
        if max > 0 && current as i64 >= i64::from(max) {
            ferroan_diag::refuse(
                NPC_CAP,
                Kind::Hard,
                max as u64,
                current as u64,
                CREATE_ROUTE,
            );
            return false;
        }
        true
    }
}

/// The door route an appearance-change refusal reports under.
pub(crate) const SET_APPEARANCE_ROUTE: &str = "npc.set-appearance";

/// The visual-parameter and baked-texture bytes and the two legs' id bytes
/// (Q899) one NPC appearance may carry in total, the bound
/// [`appearance_within_bound`] charges before any of it is kept (Q628,
/// `region.npc-appearance-bytes`).
pub(crate) const APPEARANCE_BYTES: u64 = 1024 * 1024;

/// The bytes one NPC name or group title may carry at the create door (Q628,
/// `region.npc-name-bytes`).
pub(crate) const NAME_BYTES: usize = 255;

/// The appearance an [`NpcCreate`] or an appearance change carries: the fields
/// `CreateAvatarUpdateBlock` and `SendAppearanceToAgentNF` read off
/// `ScenePresence.Appearance` (`LLClientView.cs` 7524,
/// `ScenePresence.cs` 4571–4600). The pin copies the whole `AvatarAppearance`
/// (`new AvatarAppearance(appearance, true)`, `NPCModule.cs` 137–139,
/// 204–212); Ferroan's stand-in carries those four appearance fields the
/// packets read, the two legs the pin's wide copy rides beside them
/// ([`Outfit`], Q899), and the name and the title the presence carries beside
/// those.
#[derive(Clone, Debug, PartialEq)]
pub struct NpcAppearance {
    /// `AvatarAppearance.VisualParams`, as the look's parameter bytes.
    pub visual_params: Vec<u8>,
    /// `AvatarAppearance.Texture.GetBakesBytes`, the baked texture entry.
    pub texture: Vec<u8>,
    /// `AvatarAppearance.AvatarSize`, the Z of the size — the look's height.
    pub height: f32,
    /// `AvatarAppearance.AvatarPreferencesHoverZ`, the look's hover.
    pub hover: f32,
    /// `AvatarAppearance.m_wearables` and `m_attachments` (Q899,
    /// `AvatarAppearance.cs` 259–275 and 291–294): the two legs of the pin's
    /// wide copy that the four fields above do not reach. The empty pair is
    /// what an appearance built before an arrival read carried them.
    pub outfit: Outfit,
}

/// The door input of the frame's create: one `NPCModule.CreateNPC` call
/// (`NPCModule.cs` 158–160, the ten-argument overload the seven-argument one
/// at 151–156 delegates to with a zero agent id, an empty group title and a
/// zero group id).
#[derive(Clone, Debug)]
pub struct NpcCreate {
    /// The caller-chosen agent id, or `None` to draw one: `UUID.Random()`
    /// (`NPCAvatar.cs` 80) on the pin's zero-id path. A chosen id that a
    /// presence already holds is refused (171–176); a drawn id is never
    /// checked, as the pin's comment at 168–170 says it never collides.
    pub agent_id: Option<Uuid>,
    /// `firstname` (159): the record's and the presence's first name.
    pub first_name: String,
    /// `lastname` (159).
    pub last_name: String,
    /// `position` (159): the pose the seat is built with, before the arrival's
    /// `CompleteMovement` landing-point rule runs on it.
    pub position: [f32; 3],
    /// `owner` (159): stored on the record (`NPCAvatar.cs` 88, 96).
    pub owner: Uuid,
    /// `senseAsAgent` (160): stored on the record (`NPCAvatar.cs` 89, 97).
    pub sense_as_agent: bool,
    /// `groupTitle` (159): the group title the presence carries, set on it
    /// after the arrival announces (`NPCModule.cs` 235 — the arrival's block
    /// goes out before the title is stored, so it reads empty).
    pub group_title: String,
    /// `groupID` (159): the record's active group (`NPCModule.cs` 233).
    pub group_id: Uuid,
    /// `appearance` (160): copied onto the circuit data and the presence
    /// (204–212), and replaced as a whole by an appearance change (137–139).
    pub appearance: NpcAppearance,
}

/// The module's in-memory record for one NPC: the `m_avatars` entry
/// (`NPCModule.cs` 45, 236) and the fields `NPCAvatar` carries for the
/// module's own reads — `OwnerID` (`NPCAvatar.cs` 88, 96, read by `GetOwner`
/// at 394–404 and `CheckPermissions` at 482–486), `SenseAsAgent` (89, 97),
/// `Born` (`NPCModule.cs` 232), `CircuitCode` (198) and `ActiveGroupId`
/// (233), and the two `INPC` profile fields Q637 adds (`NPCAvatar.cs` 101–117,
/// read by `BotManager.GetBotProfile` at 1584–1585). The appearance and the
/// local id ride the presence instead, as
/// `ScenePresence.Appearance` and `ScenePresence.LocalId` do
/// (`ScenePresence.cs` 1204 and `Scene.cs` 3436's
/// `CreateAndAddChildScenePresence(client, aCircuit.Appearance, type)`); the
/// frame keeps that seat beside this record.
#[derive(Clone, Debug)]
pub struct NpcRecord {
    pub first_name: String,
    pub last_name: String,
    pub owner: Uuid,
    pub sense_as_agent: bool,
    /// `NPCAvatar.Born` (`NPCModule.cs` 179 takes it, 232 assigns it): the pin
    /// stores `DateTime.UtcNow.ToString()`, a culture-dependent string. P5.45
    /// read that as a string only the bot module reads; Q885 (row P5.47d) puts it
    /// on the wire, because `UserProfileModule.RequestAvatarProperties`'s NPC arm
    /// (1650-1652) hands it to `SendAvatarProperties` as the (171)'s `BornOn`
    /// field, so [`born_text`] is the format it goes out in. Ferroan keeps the
    /// instant rather than the text and formats it there, which answers the same
    /// string the pin's stored one holds for every instant a create can produce.
    pub born_ms: i64,
    /// `npcAvatar.CircuitCode` and `acd.circuitcode` (198, 206): the pin draws
    /// `(uint)Random.Shared.Next(0, int.MaxValue)` (197), whose upper bound is
    /// exclusive — the value is below `int.MaxValue`, never at it. Ferroan
    /// masks the low 31 bits of a random v4 UUID and redraws the one value the
    /// mask can still return, `int.MaxValue` itself, so the range is the pin's;
    /// nothing on the wire reads it.
    pub circuit_code: u32,
    /// `npcAvatar.ActiveGroupId` (233).
    pub active_group_id: Uuid,
    // ── Q637 (P5.47a): the two `INPC` profile fields ────────────────────────
    /// `INPC.profileAbout` (`INPCModule.cs` 50–70), whose `NPCAvatar` property
    /// (`NPCAvatar.cs` 101–111) cuts what it is given to the first 255 UTF-16
    /// code units and starts empty (69). `BotManager.SetBotProfile` (1559) is
    /// its only writer on this row's route and `GetBotProfile` (1584) its only
    /// reader, over the session record's own uncapped copy; the LSL
    /// `osNpcSetProfileAbout` (14473) writes it too and is a script binding
    /// row's, not this one's. [`cap_profile_about`] is the cut.
    pub profile_about: String,
    /// `INPC.profileImage`, whose `NPCAvatar` property (`NPCAvatar.cs` 113–117)
    /// stores what it is given and starts at the zero id (70). `SetBotProfile`
    /// (1560) writes it when its argument has a value and `GetBotProfile`
    /// (1585) reads it over the session record's; the LSL
    /// `osNpcSetProfileImage` (14483) writes it too and is a script binding
    /// row's. What the bot's own client sends is nothing:
    /// `NPCAvatar.SendAvatarProperties` (1001–1005) is empty. That is not the
    /// same as nothing sending it, and the recipient is not the bot. A viewer
    /// that opens the bot's profile is answered at Pin10: the request arrives at
    /// `LLClientView.cs` 9060–9064 with the requested avatar's id,
    /// `UserProfileModule.RequestAvatarProperties` (1629) finds the NPC
    /// (1647–1648) and hands its about text and image to the **requesting**
    /// client (1650–1652) with the interests reply after it (1653–1654), and
    /// `LLClientView.SendAvatarProperties` (3380–3397) writes those two fields at
    /// 3387 and 3393 into a reply addressed to `m_agentId` (3385) and carrying
    /// the bot's id as its subject (3386). Q885 (row P5.47d) is that request:
    /// [`NpcAvatarProfile`] is what the frame answers it with, and the two
    /// packets the arm sends are built in `ferroan-client`'s
    /// `circuit_avatar_properties`, which is also where the arm's six fixed
    /// literals live.
    pub profile_image: Uuid,
}

/// The attachments door the NPC paths reach through, as
/// `SetNPCAppearance` reaches `scene.AttachmentsModule`
/// (`NPCModule.cs` 132–133, 142–143) and the arrival rez's an NPC's
/// attachments through `Scene.AttachmentsModule.RezAttachments`
/// (`ScenePresence.cs` 2531–2546). The pin gates both on the module's
/// presence; Ferroan's frame holds `None` until the attachments rows
/// (P2.13a–g, Q571) install one, and both paths then run the pin's
/// null-module case: no attachment is rezzed or removed, and the create and
/// the appearance change still complete. The damage listener's door is the
/// same shape for the same reason (`docs/found/Q572.md`). One difference is
/// recorded, not reproduced: the pin rez's a create's attachments on a
/// thread-pool thread (`Util.FireAndForget`, 2536–2541) so `CreateNPC`
/// returns before they exist, while the frame thread would call this door
/// inline. With no door installed nothing observes the difference, and
/// P2.13's row settles it.
pub trait NpcAttachments: Send + Sync {
    /// `IAttachmentsModule.RezAttachments` (`IAttachmentsModule.cs` 52–60):
    /// rez the presence's attachments from its appearance. The create's
    /// arrival calls it (`ScenePresence.cs` 2531–2546) and an appearance
    /// change calls it after the replacement (`NPCModule.cs` 142–143).
    fn rez_attachments(&self, agent: Uuid);
    /// `IAttachmentsModule.DeRezAttachments` (`IAttachmentsModule.cs` 62–71):
    /// the closing presence's attachments, changes saved. `RemoveClient`
    /// calls it for a leaving root (`Scene.cs` 4083) while the presence is
    /// still seated — the removals follow (4110–4111). Ferroan's frame keeps
    /// that order, but the door takes the agent id, not a live
    /// `IScenePresence`, so an implementation cannot resolve the presence
    /// itself.
    fn derez_attachments(&self, agent: Uuid);
    /// `IAttachmentsModule.DeleteAttachmentsFromScene` (`IAttachmentsModule.cs`
    /// 73–84): every attachment out of the scene. `SetNPCAppearance` calls it
    /// with `silent: false` before the replacement (`NPCModule.cs` 132–133).
    fn delete_attachments_from_scene(&self, agent: Uuid, silent: bool);
}

/// Charge the appearance bound before any of `appearance` is kept: the total
/// of the visual-parameter and texture bytes and the two legs' id bytes
/// ([`Outfit::bytes`], Q899) against [`APPEARANCE_BYTES`], reporting
/// `region.npc-appearance-bytes` under `route` and answering false past it.
/// The pin's module reads no cap; the bound is Ferroan's (Q628,
/// `docs/LIMITS.md`).
pub(crate) fn appearance_within_bound(appearance: &NpcAppearance, route: &str) -> bool {
    // The lengths are added as u64; each alone already fits it.
    let total = u64::try_from(appearance.visual_params.len())
        .unwrap_or(u64::MAX)
        .saturating_add(u64::try_from(appearance.texture.len()).unwrap_or(u64::MAX))
        .saturating_add(appearance.outfit.bytes());
    if total > APPEARANCE_BYTES {
        ferroan_diag::refuse(
            ferroan_diag::NPC_APPEARANCE_BYTES,
            Kind::Hard,
            APPEARANCE_BYTES,
            total,
            route,
        );
        return false;
    }
    true
}

/// Charge the name bound before any of the three strings is kept: each of
/// `first_name`, `last_name` and `group_title` against [`NAME_BYTES`],
/// reporting `region.npc-name-bytes` under `route` and answering false on the
/// first string past it. Only the create door takes names; the pin's module
/// reads no cap (Q628, `docs/LIMITS.md`).
pub(crate) fn names_within_bound(
    first_name: &str,
    last_name: &str,
    group_title: &str,
    route: &str,
) -> bool {
    for text in [first_name, last_name, group_title] {
        if text.len() > NAME_BYTES {
            ferroan_diag::refuse(
                ferroan_diag::NPC_NAME_BYTES,
                Kind::Hard,
                NAME_BYTES as u64,
                text.len() as u64,
                route,
            );
            return false;
        }
    }
    true
}

/// `ChatTypeEnum` (`ChatTypeEnum.cs` 30–43): the four types an NPC's chat
/// raises, one per `NPCAvatar` method — `Say` with `ChatTypeEnum.Say`
/// (`NPCAvatar.cs` 143–146), `Shout` with `Shout` (148–151), `Whisper` with
/// `Whisper` (153–156) and `Broadcast` with `ChatTypeEnum.Broadcast` (158–161)
/// — carried on the message `SendOnChatFromClient` raises (274).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NpcChatKind {
    /// `ChatTypeEnum.Whisper`, 0.
    Whisper,
    /// `ChatTypeEnum.Say`, 1.
    Say,
    /// `ChatTypeEnum.Shout`, 2.
    Shout,
    /// `ChatTypeEnum.Broadcast`, 0xFF (255). Neither distance switch has a case
    /// for it: `ChatModule`'s leaves `maxDistSQ` at `-1f` (440–443), so the line
    /// reaches every viewer with no distance test, and `PhloxListenManager`'s
    /// `default: return` (508) means no listen hears it either.
    Broadcast,
}

impl NpcChatKind {
    /// The byte the type travels as. The viewer packet's `chat_type` and the
    /// listen manager's [`Chat`](ferroan_scripting::Chat)'s `kind` both read a
    /// `ChatTypeEnum` value, so this is the byte both take.
    pub const fn chat_type(self) -> u8 {
        match self {
            Self::Whisper => 0,
            Self::Say => 1,
            Self::Shout => 2,
            Self::Broadcast => 0xFF,
        }
    }
}

/// The tie so the three types both crates read cannot drift
/// (`ChatTypeEnum.cs` 32–34). `Broadcast` has no twin: no listen hears it, so
/// `listens.rs`'s `default: return` is its whole counterpart.
const _: () = assert!(
    NpcChatKind::Whisper.chat_type() == ferroan_scripting::CHAT_WHISPER
        && NpcChatKind::Say.chat_type() == ferroan_scripting::CHAT_SAY
        && NpcChatKind::Shout.chat_type() == ferroan_scripting::CHAT_SHOUT
);

/// The bytes one NPC chat line may carry at a chat door (Q630,
/// `region.npc-chat-bytes`).
pub(crate) const CHAT_BYTES: usize = 4096;

/// The bound's two ties, compile-time so neither can lapse silently, beside the
/// `NpcChatKind` tie above. The first is the value `docs/LIMITS.md`'s
/// `region.npc-chat-bytes` row documents: the bound test and the door test both
/// size their lines from `CHAT_BYTES` itself, so both stay green if the
/// constant drifts from the row, and this is what does not. The second is the
/// arithmetic that row is justified by — the pin's cut leaves at most 1100
/// UTF-16 code units (`ChatModule.cs` 260–261 cuts past 1100 to 1000, and a
/// line of 1100 or fewer arrives whole) and one code unit carries at most three
/// UTF-8 bytes, so at most 3300. Every line of 1100 units or fewer is one the
/// pin delivers without cutting, so a bound under that refuses a line the pin
/// delivers whole and not merely one it cuts; equality still admits it, hence
/// `>=`. Neither clause is redundant: the first makes a change of the bound be
/// made against the row, and the second still bites once that change has been
/// written into both, refusing a row rewritten below the pin's ceiling.
const _: () = assert!(
    CHAT_BYTES == 4096 && CHAT_BYTES >= 3 * 1100,
    "CHAT_BYTES must stay the documented 4096 and not below the pin's 3300"
);

/// The route the four chat doors report under (Q630).
pub(crate) const CHAT_ROUTE: &str = "npc.chat";

/// The line `NPCAvatar.SendOnChatFromClient` raises
/// (`NPCAvatar.cs` 264–277), as the `OSChatMessage` it builds carries it.
#[derive(Clone, Debug, PartialEq)]
pub struct NpcChat {
    /// `OSChatMessage.Channel` (266): the channel the module was called with.
    /// `NPCModule.Say`'s three-argument overload passes 0 (294–297).
    pub channel: i32,
    /// `OSChatMessage.Message` (268): the text after `message.Trim()` (260).
    pub message: String,
    /// `OSChatMessage.Type` (274).
    pub kind: NpcChatKind,
    /// `OSChatMessage.From` (267): `NPCAvatar.Name`, which is
    /// `FirstName + " " + LastName` (`NPCAvatar.cs` 597–600) — the same
    /// spelling the pin's `ScenePresence.Name` carries
    /// (`ScenePresence.cs` 1202), so the viewer's `from_name` and the listen's
    /// speaker name read alike.
    pub name: String,
    /// `OSChatMessage.SenderUUID` (273): `NPCAvatar.AgentId` (571–575). A
    /// script listen reads it as the speaker's key, and `DeliverSceneChat`
    /// falls back to `Sender.AgentId` only when it is zero
    /// (`PhloxEngine.cs` 1064–1066), which an NPC's never is.
    pub agent: Uuid,
    /// `OSChatMessage.Position` (270): `NPCAvatar.Position` (242–246), the
    /// presence's absolute position.
    pub position: [f32; 3],
}

/// What a chat door answers: the module's own verdict, and what
/// `SendOnChatFromClient` raised.
#[derive(Clone, Debug, PartialEq)]
pub enum NpcChatVerdict {
    /// `m_avatars` holds no record for the id (`NPCModule.cs` 303, 318, 353):
    /// the module answers `false` and calls nothing. Unlike the move, the sit
    /// and the stand, the three chat methods read the dictionary alone and
    /// never the scene.
    Unknown,
    /// The record exists, so the module answers `true` (307, 322, 357) whatever
    /// the send decided. [`NpcChatRaised::PastBound`] is the one variant the
    /// frame thread never raises: the door refuses a past-bound line before it
    /// reads the record, so that answer carries no verdict about the id.
    Raised(NpcChatRaised),
}

/// What `SendOnChatFromClient` (`NPCAvatar.cs` 255–278) did with the line.
#[derive(Clone, Debug, PartialEq)]
pub enum NpcChatRaised {
    /// 261–262: channel 0 and a message that is empty after the trim. The pin
    /// returns and raises nothing; the module still answers `true`. A non-zero
    /// channel is never dropped for being empty (261 tests the channel first).
    EmptyChannelZero,
    /// The line is past `CHAT_BYTES` (Q630, `region.npc-chat-bytes`), so the
    /// door refused it on the caller's thread before the text was copied and
    /// the frame thread never ran. The pin reads no cap: past 1100 UTF-16 code
    /// units it cuts the line to its first 1000 (`ChatModule.cs` 260–261) and
    /// delivers that, so refusing is a divergence — and a line past 4096 bytes
    /// is past 1100 code units too, so the cut always runs here. The bound sits
    /// above what the cut can leave: 1100 code units arrive uncut at most, one
    /// code unit carries at most three UTF-8 bytes, so at most 3300 — a line
    /// the bound admits is never shortened by it. The refusal happens before
    /// the record is read, so this carries neither the module's `true` nor its
    /// `false`. Recorded, not reproduced
    /// ([docs/found/Q630.md](../../../docs/found/Q630.md)).
    PastBound,
    /// 242–246 with 270: `Position` reads `m_scene.Entities[m_uuid]`, and
    /// Ferroan holds no entity for an id whose presence the frame has already
    /// removed. The pin throws `KeyNotFoundException` there, so its `true` never
    /// comes back; Ferroan raises nothing and still answers `true`. Recorded,
    /// not reproduced ([docs/found/Q630.md](../../../docs/found/Q630.md)).
    NoEntity,
    /// 264–277: the line, trimmed and ready to raise.
    Line(NpcChat),
}

/// Charge the chat bound before any of `text` is trimmed, copied or kept
/// (Q630, `region.npc-chat-bytes`).
pub(crate) fn chat_within_bound(text: &str, route: &str) -> bool {
    // The length fits a u64; the saturating add is not needed for one string,
    // but the conversion keeps the comparison free of a cast that could wrap.
    let len = u64::try_from(text.len()).unwrap_or(u64::MAX);
    if len > CHAT_BYTES as u64 {
        ferroan_diag::refuse(
            ferroan_diag::NPC_CHAT_BYTES,
            Kind::Hard,
            CHAT_BYTES as u64,
            len,
            route,
        );
        return false;
    }
    true
}

/// `NPCAvatar.SendOnChatFromClient` (`NPCAvatar.cs` 255–278), with the trim
/// and the two returns the row names.
///
/// The pin's first line, `if (OnChatFromClient == null) return;` (257–258), has
/// no Ferroan counterpart and is recorded rather than reproduced: at the pin the
/// handler is `ChatModule`'s subscription, installed through
/// `Scene.AddNewAgent`'s `TriggerOnNewClient` (`Scene.cs` 3466) into
/// `ChatModule.OnNewClient` (`ChatModule.cs` 155–158), and Ferroan holds no
/// event fan-out — the delivery is the caller's step, the shape
/// `ferroan_client::deliver_npc_chat` takes (Q630). A region with no audience
/// and no listens delivers nothing and the door still answers `true`, which is
/// the same observable outcome the pin's null return has.
pub(crate) fn send_on_chat_from_client(
    channel: i32,
    text: &str,
    kind: NpcChatKind,
    name: &str,
    agent: Uuid,
    position: [f32; 3],
) -> NpcChatRaised {
    // 260: `message = message.Trim()`. C# `String.Trim` and Rust `str::trim`
    // both remove every code point with the Unicode `White_Space` property, so
    // the two agree on the set; they differ only on what each counts as one
    // code point, and neither counts a byte.
    let message = text.trim();
    // 261–262: `if (channel == 0 && message.Length == 0) return;`. The channel
    // is tested first, so an empty message on a non-zero channel is kept and
    // raised — `PhloxListenManager.DeliverChat` delivers an empty line too
    // (`PhloxListenManager.cs` 488–490).
    if channel == 0 && message.is_empty() {
        return NpcChatRaised::EmptyChannelZero;
    }
    NpcChatRaised::Line(NpcChat {
        channel,
        message: message.to_owned(),
        kind,
        name: name.to_owned(),
        agent,
        position,
    })
}

// ── Q636 (P5.47): the bot's chat gate, instant message, sit, stand and touch ─

/// What `BotManager.BotChat` (`BotManager.cs` 1411–1447) answers (Q636): the
/// door runs the gate at 1414–1417 and then switches on the chat type at
/// 1419, and the pin's method answers void, so this is the observation of which
/// of the three the door took.
#[derive(Clone, Debug, PartialEq)]
pub enum BotChatVerdict {
    /// 1414–1417: `GetBotWithPermission` (276–282) answered null — the session
    /// holds no record for the bot, the NPC the module holds is gone, or
    /// `CheckPermissions` refuses the caller — or `GetBotScene(data)` (285–288)
    /// was null. Nothing is sent. The scene read is the pin's cross-region case
    /// and Ferroan's frame holds no bot but its own, so the second refusal is
    /// recorded and not reachable here; the first is
    /// [`crate::frame`]'s `bot_door_gate`, which Q634 and Q635's doors run too.
    Gate,
    /// The line is past `region.npc-chat-bytes`, so the door refused it on the
    /// caller's thread before the text was copied and the frame thread never
    /// ran. The bound is Q630's and the route is the one
    /// [`CHAT_ROUTE`] names, since one bound and one cut serve both doors and a
    /// second route for it would say less than the readout does. As in Q630 the
    /// refusal happens before the gate is read, so this carries neither the
    /// gate's verdict nor the module's.
    PastBound,
    /// 1421–1429: the type is one of the switch's three cases, so the module's
    /// `Whisper`, `Say` or `Shout` ran and the verdict is the one Q630's chat
    /// doors answer — the module's own, and the line
    /// `NPCAvatar.SendOnChatFromClient` raised.
    Chat(NpcChatVerdict),
    /// 1419–1447 with no `default`: the type is one the switch has no case for,
    /// so the door ran and did nothing. `Broadcast` (0xFF) is one —
    /// `NPCAvatar.Broadcast` (158–161) has no module route, and Q630's
    /// `npc_broadcast` door is that method and not this one, which the Q630
    /// fixture records by reflection. The two typing types (`ChatTypeEnum` 4
    /// and 5, `ChatTypeEnum.cs` 35–36) are cases at 1430–1446 and are not
    /// ported here: they build an `OSChatMessage` and raise
    /// `EventManager.TriggerOnChatBroadcast`, which Ferroan has no counterpart
    /// for, and the console commands that reach them are Q554's.
    NoCase,
}

/// What the bot's instant-message door answers (Q636): the gate's verdict and,
/// past it, what `NPCAvatar.InstantMessage` (`NPCAvatar.cs` 202–207) built and
/// what the module it raised did with the message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NpcInstantMessageVerdict {
    /// `BotManager.GetBotWithPermission` (`BotManager.cs` 276–282) answered
    /// null: the session holds no record for the bot, the NPC the module holds
    /// is gone — the state Q628's delete door leaves — or `CheckPermissions`
    /// refuses the caller (`NPCModule.cs` 451–467 and 482–486, through
    /// [`crate::bot::permits`]). Nothing is built and nothing is raised.
    Gate,
    /// 202–207 passes `Position`, which is `NPCAvatar.Position` (242–246):
    /// `m_scene.Entities[m_uuid].AbsolutePosition`. Ferroan holds no entity for
    /// an id whose presence the frame has already removed, where the pin throws
    /// `KeyNotFoundException` and the message never leaves the avatar. Nothing
    /// is sent, the divergence [`NpcChatRaised::NoEntity`] records for the chat
    /// line and for the same reason.
    NoEntity,
    /// The avatar raised the message and `InstantMessageModule.OnInstantMessage`
    /// (`InstantMessageModule.cs` 141–190) found no transfer module: its null
    /// guard at 143–144 returns, and nothing is sent and no alert is raised.
    /// This is the region's stock state — the frame installs no instant-message
    /// door until a row mounts the transfer module — and the same case the
    /// frame's door setter documents.
    NoModule,
    /// 202–207's message, built and handed to the installed door: the bot's id
    /// and name, the target the caller named, dialog
    /// `instant_message::DIALOG_MESSAGE_FROM_AGENT`, no group, the text cut to
    /// `instant_message::MESSAGE_BYTES`, a zero session id, `offline` 0, the
    /// bot's position, an empty bucket and the frame's own clock. `Sent` says
    /// the door took it; what the module then does with it is the door's and not
    /// this row's.
    Sent,
    /// The door refused the message on a bound. Ferroan's own
    /// (`instant_message::DoorError::Bound`) and not the pin's —
    /// `MessageTransferModule.SendInstantMessage` bounds nothing — so the
    /// refusal is reported through the frame's established shape. Nothing the
    /// body builds reaches one: the text is cut before the door runs and the
    /// bucket is empty.
    Bound,
}

/// `NPCAvatar.Touch`'s surface arguments (`NPCAvatar.cs` 178–185, Q636): the
/// one element the pin builds and puts in a one-element list at 185, "as if the
/// touch is from a client that does not support this". Ferroan carries the
/// element, since the list has one.
///
/// Three of `SurfaceTouchEventArgs`'s six fields are not carried, because each
/// is a constant the detect record has no field for and a constant carries
/// nothing: `Binormal` and `Normal` are both `Vector3.Zero`, which the pin's
/// own comment names `TOUCH_INVALID_VECTOR` (181–182), and `Position` is never
/// assigned, so it stays at the class default.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NpcTouchSurface {
    /// `FaceIndex = -1` (180), `TOUCH_INVALID_FACE`, which
    /// [`ferroan_scripting::TOUCH_INVALID_FACE`] carries.
    pub face_index: i32,
    /// `STCoord = new Vector3(-1.0f, -1.0f, 0.0f)` (183), `TOUCH_INVALID_TEXCOORD`.
    pub st_coord: [f32; 3],
    /// `UVCoord = new Vector3(-1.0f, -1.0f, 0.0f)` (184), also
    /// `TOUCH_INVALID_TEXCOORD`.
    pub uv_coord: [f32; 3],
}

impl NpcTouchSurface {
    /// The one element the pin's list holds (178–185).
    pub const fn invalid() -> Self {
        Self {
            face_index: ferroan_scripting::TOUCH_INVALID_FACE,
            st_coord: ferroan_scripting::TOUCH_INVALID_TEXCOORD,
            uv_coord: ferroan_scripting::TOUCH_INVALID_TEXCOORD,
        }
    }
}

/// The grab `NPCAvatar.Touch` raises for one part (`NPCAvatar.cs` 186–194,
/// Q636): the three handler calls with the arguments each carries, in the
/// pin's order.
///
/// Ferroan holds no event fan-out, so raising the grab is this row's whole
/// answer and delivering it is the caller's step — the shape
/// [`NpcChatRaised::Line`] and `ferroan_client::deliver_npc_chat` take. At the
/// pin the three handlers are `Scene.ProcessObjectGrab`, `ProcessObjectGrabUpdate`
/// and `ProcessObjectDeGrab`, subscribed to the avatar at
/// `Scene.SubscribeToClientPrimEvents` (`Scene.cs` 3650–3652) from
/// `SubscribeToClientEvents` (3600–3603) inside `AddNewAgent` (3434), so an NPC
/// gets them exactly as a viewer does; `Scene.PacketHandlers.cs` 315–429 is
/// what they do, and the touch post that follows is P4.20a's (Q837), which this
/// row adds no second path beside.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NpcTouch {
    /// `part.LocalId` (188, 193): the first and third calls' part, and the key
    /// `ProcessObjectGrab` and `ProcessObjectDeGrab` resolve by.
    pub local_id: u32,
    /// `part.UUID` (191): the second call's part, and the key
    /// `ProcessObjectGrabUpdate` resolves by.
    pub part: Uuid,
    /// `offset` (186), `part.OffsetPosition * -1.0f`, which all three calls
    /// carry.
    pub offset: [f32; 3],
    /// `part.ParentGroup.RootPart.GroupPosition` (191): the second call's
    /// position, which `ProcessObjectGrabUpdate` measures its grab offset from
    /// against the touched part's absolute position (381).
    pub root_position: [f32; 3],
    /// The surface arguments all three calls carry (178–185).
    pub surface: NpcTouchSurface,
    /// `part.PassTouches`, which `ProcessObjectGrab` reads after the touched
    /// part's own `touch_start` test and before the root's
    /// (`Scene.PacketHandlers.cs` 315–353), so a child that passes touches lets
    /// the root's scripts hear the touch as well.
    pub pass_touches: bool,
}

/// What a bot touch door answers (Q636): `NPCModule.Touch`'s own `bool`
/// (`NPCModule.cs` 383–392) as the verdict behind it, since the avatar's
/// `Touch` (168–194) answers `true` past 191 and `false` at every return
/// before. [`NpcTouchVerdict::answered`] is that mapping.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NpcTouchVerdict {
    /// The session holds no record for the id: `NPCModule.Touch` reads its
    /// dictionary and nothing else (387), with no scene lookup — unlike the sit
    /// (333–336) and the stand (368–371) — so the module answers `false` and
    /// the avatar is never called. `fixtures/npc/bot-actions.txt`'s
    /// `touch-module-unknown-agent` records it.
    Unknown,
    /// 170–172: `m_scene.GetSceneObjectPart(target)` answered null, so the
    /// avatar answers `false` and raises nothing. An unknown uuid, a removed
    /// part and a group the store no longer holds all answer here.
    NoPart,
    /// 174–178 with 196–199: neither the part nor, when it is a child, its
    /// group root has a touch event, so the avatar answers `false` before it
    /// builds the surface arguments. [`touchable`] is the pin's two steps over
    /// Ferroan's coarsening of the mask.
    NotTouchable,
    /// 186–194: the grab, raised. The pin's own `false` at 189–190,
    /// `if (OnGrabObject == null) return false;`, has no Ferroan counterpart and
    /// is recorded rather than reproduced, for the reason
    /// [`send_on_chat_from_client`] records for the chat send's null check: the
    /// pin's handler is the scene's own subscription installed at
    /// `Scene.cs` 3650–3652, Ferroan holds no event fan-out, and the delivery is
    /// the caller's step. A region with no one to deliver to and no scripts
    /// raises nothing and the door still answers `true`, which is the same
    /// observable outcome the pin's null return has.
    Grabbed(NpcTouch),
}

impl NpcTouchVerdict {
    /// The pin's `bool`: `NPCModule.Touch` answers the avatar's answer
    /// (388–391), and the avatar's is `true` only past 191.
    pub const fn answered(self) -> bool {
        matches!(self, Self::Grabbed(_))
    }
}

/// `NPCAvatar.hasTouchEvents` (196–199) and the second step at 174–178, over
/// Ferroan's answer to the mask (Q636).
///
/// The pin tests `part.ScriptEvents & scriptEvents.anytouch`, where
/// `SceneObjectPart.ScriptEvents` (`SceneObjectPart.cs` 1384–1387) is the
/// part's own `AggregatedScriptEvents`, which `SceneObjectPart`'s own
/// `aggregateScriptEvents` (5451–5465) ORs over the masks the part's scripts
/// registered with the engine, and `anytouch` is `touch | touch_end |
/// touch_start` (`SceneObjectGroup.cs` 101–159, at 155). Ferroan holds no such
/// mask on the frame
/// thread — `docs/found/Q466.md` records the gap — so a part answers
/// `scripted` when it holds an LSL script item, which is the list the pin's own
/// fan-out walk posts to (`PhloxEngine.cs` 2036–2044); which of the three
/// events a script declares, and so whether the post is dropped, is the engine's
/// gate at delivery, `session_handles_target`.
///
/// The two steps are the pin's and not folded: 174 tests the part, 175–176
/// tests the group root only when the part is not one, and 177–178 answers
/// `false` for both failures. A root that is not touchable therefore answers
/// `false` without a second test, and a child whose root is touchable answers
/// `true` while the child itself is not.
pub(crate) fn touchable(scripted: bool, root_scripted: bool, is_root: bool) -> bool {
    scripted || (!is_root && root_scripted)
}

// ── Q637 (P5.47a): the bot's give, its animation and its profile ────────────

/// Bytes one profile text field may carry at the two profile doors (Q637,
/// `region.bot-profile-bytes`).
pub(crate) const BOT_PROFILE_BYTES: usize = 1024;

/// The about text's own cut, in UTF-16 code units (Q637). C# `string.Length`
/// counts code units and not characters, so an astral pair counts two here and
/// two at the pin; a Rust `chars().count()` would count it one.
pub(crate) const PROFILE_ABOUT_CHARACTERS: usize = 255;

/// The bound's three ties, compile-time so none can lapse silently, beside
/// Q630's chat tie above. The first is the value the limit's own file documents;
/// the second is the pin's cut itself, `NPCAvatar.cs` 101–111 taking
/// `value.Substring(0, 255)` behind a `value.Length > 255` — a tie and not a
/// test's expected value, because every cut assertion in the suite reads this
/// constant and a wrong one therefore cannot go red; the third is the arithmetic
/// the limit's file is justified by — the pin's cut leaves at most 255 code units
/// and one code unit carries at most three UTF-8 bytes, so at most 765. A bound
/// under that refuses a text the pin's own setter keeps whole, which is the
/// divergence this row would then be introducing rather than bounding.
const _: () = assert!(
    BOT_PROFILE_BYTES == 1024
        && PROFILE_ABOUT_CHARACTERS == 255
        && BOT_PROFILE_BYTES >= 3 * PROFILE_ABOUT_CHARACTERS,
    "BOT_PROFILE_BYTES must stay 1024, the cut the pin's 255 and the bound not below 765"
);

/// The route the two profile doors report under (Q637). One bound and one route
/// serve all three text fields, as one bound and one route serve Q630's four
/// chat doors: the fields arrive together from one caller and a second route for
/// them would say less than the readout does.
pub(crate) const BOT_PROFILE_ROUTE: &str = "bot.profile";

/// Charge the profile bound before any of `text` is copied or kept (Q637,
/// `region.bot-profile-bytes`), the shape [`chat_within_bound`] gives and for
/// the same reason: a refusal has to precede the copy it refuses.
pub(crate) fn profile_within_bound(text: &str, route: &str) -> bool {
    // The length fits a u64; the saturating add is not needed for one string,
    // but the conversion keeps the comparison free of a cast that could wrap.
    let len = u64::try_from(text.len()).unwrap_or(u64::MAX);
    if len > BOT_PROFILE_BYTES as u64 {
        ferroan_diag::refuse(
            ferroan_diag::BOT_PROFILE_BYTES,
            Kind::Hard,
            BOT_PROFILE_BYTES as u64,
            len,
            route,
        );
        return false;
    }
    true
}

/// `NPCAvatar.profileAbout`'s setter (`NPCAvatar.cs` 101–111): the first 255
/// UTF-16 code units of what it is given, and the whole text when it is shorter.
///
/// The cut runs on a character border and not on a code-unit one, which is the
/// one divergence here and the reason it is a function and not a `truncate`: a
/// text whose 255th code unit is the high half of an astral pair keeps 254 units
/// here, where the pin's `Substring(0, 255)` keeps a lone surrogate in a string
/// .NET permits and no encoder renders. Every text of 255 code units or fewer is
/// returned whole, so the border is reached only by a text the pin cuts too.
///
/// The setter also reads `value.Length` with no null test (106), so a null
/// arrives as a `NullReferenceException` at the pin; `SetBotProfile` (1559)
/// tests for null before it calls, so the throw is unreachable from the door
/// this row ports and the LSL `osNpcSetProfileAbout` route (14473) passes
/// `about ?? string.Empty`. Ferroan's argument is an `Option` and cannot be
/// null.
pub(crate) fn cap_profile_about(text: &str) -> String {
    let mut units = 0usize;
    for (byte, ch) in text.char_indices() {
        // Every code point is at least one UTF-16 code unit, and one above
        // U+FFFF is a surrogate pair and so two.
        let width = 1 + usize::from(u32::from(ch) > 0xFFFF);
        if units + width > PROFILE_ABOUT_CHARACTERS {
            return text[..byte].to_owned();
        }
        units += width;
    }
    text.to_owned()
}

// ── Q885 (P5.47d): the three fields the viewer's (169) answers with ──────────

/// The narrow no-break space .NET's `en-US` culture puts between the time and
/// the `AM`/`PM` designator of a general date and time, and not a plain space.
/// [`born_text`] is the only writer of it here; the two formatters beside it in
/// the tree answer something else and neither is this — `ferroan_http::xmlrpc`'s
/// is private and takes a text rather than an instant, and
/// `ferroan_services::griduser::wire::en_us_general` is test-only and writes a
/// plain space, its own comment naming the difference.
pub(crate) const NARROW_NO_BREAK_SPACE: char = '\u{202F}';

/// The three `INPC` members `UserProfileModule.RequestAvatarProperties`'s NPC
/// arm reads off the presence it found (Q885, row P5.47d).
///
/// `UserProfileModule.cs` 1647-1655: `FindPresence(avatarID)` — 1957-1964, the
/// scene's own presence and not a child of it — and `p.IsNPC`, then the arm hands
/// `((INPC)(p.ControllingClient)).profileAbout`, `.Born` and `.profileImage` to
/// `remoteClient.SendAvatarProperties` (1650-1652) and three fixed literals to
/// the rest of that call and to `SendAvatarInterestsReply` (1653-1654). The
/// literals are the circuit's, because they belong to the arm and not to the bot;
/// these three belong to the bot, and the frame is the only place that holds
/// them. [`NpcRecord`] is where they are stored and [`frame::TerrainFrame`] is
/// the door that answers with them.
///
/// `about` is the string `NPCAvatar`'s setter (101-111) already cut to the first
/// 255 UTF-16 code units — [`cap_profile_about`] is that cut — and `image` is
/// what the setter at 113-117 stored, the zero id when nothing was ever set.
/// `born` is [`born_text`] of the record's [`NpcRecord::born_ms`], because the
/// pin stores the formatted string at create (179, 232) and Ferroan stores the
/// instant.
#[derive(Clone, Debug, PartialEq)]
pub struct NpcAvatarProfile {
    /// `NPCAvatar.profileAbout` (101-111), read at `UserProfileModule.cs` 1650
    /// and written to the (171)'s `AboutText` at `LLClientView.cs` 3387.
    pub about: String,
    /// `NPCAvatar.Born` (631-635), read at 1650, through [`born_text`], and
    /// written to the `BornOn` field at 3388.
    pub born: String,
    /// `NPCAvatar.profileImage` (113-117), read at 1652 and written to the
    /// `ImageID` field at 3393. The arm passes `UUID.Zero` for `FLImageID`
    /// (3392) and for `PartnerID` (3395), and neither is a bot field.
    pub image: Uuid,
}

/// `NPCModule.cs` 179's `DateTime.UtcNow.ToString()` for one instant, in the
/// culture the recording was taken under (`fixtures/profiles/botprofile.json`'s
/// `culture` key: `en-US`, .NET 10.0.15).
///
/// That culture's general date and time pattern is `M/d/yyyy h:mm:ss` with a
/// space between the date and the time and the designator after it: the month and
/// the day unpadded, the year at least four digits, the hour in twelve without a
/// leading zero and folding 0 to `12 AM` and 12 to `12 PM`, the minute and the
/// second padded, and U+202F rather than a plain space before `AM` or `PM`
/// ([`NARROW_NO_BREAK_SPACE`]). The recording's six `born` rows witness all of it
/// — the epoch, noon, the next midnight, a leap day, and two instants whose hours
/// differ only in the designator — and the fixture is the pin's own assembly
/// answering, not a transcription of a pattern string.
///
/// The instant is UTC because the pin formats `UtcNow`, and no zone conversion
/// runs on either side.
///
/// Q921's second caller is `Constants.m_MrOpenSimBorn.ToString()`
/// (`Constants.cs` 86, read at `UserProfileModule.cs` 1640), the same
/// no-format `ToString()` on a `DateTime` and so the same pattern: `1/1/2007
/// 12:00:00 AM` at 1167609600000 milliseconds, the fixed system person's birth
/// text. The account's own birth field is **not** this rendering — 138-139 passes
/// the explicit `"M/d/yyyy"` format and `CultureInfo.InvariantCulture`, which
/// carries no time and no designator — and `crates/ferroan-region/src/avatar_properties.rs`
/// renders that one beside it.
///
/// An instant outside the range chrono's `Date` holds answers the epoch's text
/// rather than panicking: [`NpcRecord::born_ms`] is written from
/// `SystemTime::now()` and so never is one, but a record a store hands back is
/// outside input and AGENTS.md section 6 asks for a refusal and not an
/// `unwrap`.
pub fn born_text(born_ms: i64) -> String {
    let mut instant = chrono::DateTime::<chrono::Utc>::from_timestamp_millis(born_ms);
    if instant.is_none() {
        instant = chrono::DateTime::<chrono::Utc>::from_timestamp_millis(0);
    }
    let Some(instant) = instant else {
        // Only reachable if chrono's own epoch is outside its own range, which
        // it is not, and an empty text is what the sender writes for an empty
        // one anyway (`LLClientView.cs` 3388 through `Util.StringToBytes256`).
        return String::new();
    };
    let hour = instant.hour();
    // .NET's `h` folds both ends of the day to 12 and `tt` reads the half from
    // the hour alone, so 0 is `12 AM` and 12 is `12 PM`.
    let hour12 = if hour % 12 == 0 { 12 } else { hour % 12 };
    let designator = if hour < 12 { "AM" } else { "PM" };
    format!(
        "{month}/{day}/{year:04} {hour12}:{minute:02}:{second:02}{sep}{designator}",
        month = instant.month(),
        day = instant.day(),
        year = instant.year(),
        hour12 = hour12,
        minute = instant.minute(),
        second = instant.second(),
        sep = NARROW_NO_BREAK_SPACE,
        designator = designator,
    )
}

/// The money transfer `NPCAvatar.GiveMoney` (`NPCAvatar.cs` 163–166) raises, as
/// its five arguments carry them (Q637).
#[derive(Clone, Debug, PartialEq)]
pub struct BotMoneyTransfer {
    /// 165: `m_uuid`, the avatar's own id. The avatar raises itself as the
    /// source whatever the caller named, so a give out of a bot is always from
    /// that bot.
    pub source: Uuid,
    /// 165: `target`, the avatar the give names. The pin tests nothing about
    /// it — not the region, not the target's presence, not that it is not the
    /// source — and raises it as given.
    pub destination: Uuid,
    /// 165: `amount`, as given. An `int` at both ends, so no bound and no
    /// narrowing; a negative amount is one the module would refuse and this
    /// raises the same.
    pub amount: i32,
    /// 165: the fixed `1`. `EventManager.MoneyTransferArgs` (`EventManager.cs`
    /// 1083–1100) carries it and `authenticated` is false always, with the
    /// comment saying so; the object-pays path passes `2`
    /// (`SampleMoneyModule.cs` 212–222) and this is not that path.
    pub transaction_type: i32,
    /// 165: the fixed `"Payment"`, the description the args carry.
    pub description: &'static str,
}

/// The transaction type `NPCAvatar.GiveMoney` passes (`NPCAvatar.cs` 165,
/// Q637). The object-give twin passes `2` (`SampleMoneyModule.cs` 217) and the
/// land-pass twin passes `LandPassSale` (5006, `parcels::buy_pass`), so the
/// three are told apart by this one field and nothing else.
pub const BOT_GIVE_TRANSACTION_TYPE: i32 = 1;

/// The description `NPCAvatar.GiveMoney` passes (`NPCAvatar.cs` 165, Q637).
pub const BOT_GIVE_DESCRIPTION: &str = "Payment";

/// What a give door answers (Q637).
///
/// The pin's `GiveMoney` (163–166) answers void and raises
/// `OnMoneyTransferRequest`. The subscription is the scene's own, installed at
/// `Scene.cs` 3714, and its handler `Scene.ProcessMoneyTransferRequest`
/// (`Scene.PacketHandlers.cs` 292–299) builds the args and calls
/// `EventManager.TriggerMoneyTransfer` (`EventManager.cs` 1468). The tree ships
/// two subscribers to it and neither posts from a give: `SampleMoneyModule`'s
/// `MoneyTransferAction` (736–739, subscribed at 164) has an empty body, and
/// `DTLNSLMoneyModule` subscribes its own at 487 with a handler (1098–1144)
/// that reaches the currency module's `TransferMoney` (1740) at 1142 once
/// selling is enabled (1102) and the sender and the receiver differ
/// (1105–1108) — another module and another money path, a balance query against
/// a money server (1755) and an XML-RPC transfer request in place of it, and one
/// a region registers only when `[Economy]` names it, as
/// [`crate::money::MoneyModule`]'s own doc records at length. So with no money
/// module loaded and with `SampleMoneyModule` the observable outcome is the same
/// one: nothing moves, no packet goes out and no alert is raised. That is what this row ports, and the
/// transfer through a module is left open as Q38b's (P1.15a–h): Ferroan holds no
/// `MoneyTransferRequest` handler and no money server, as
/// `crates/ferroan-scene/src/money.rs`'s header records, and this row builds
/// neither. [`crate::money::MoneyModule::do_money_transfer`] is **not** this
/// path: the pin's give reaches it only through `ObjectGiveMoney` (212–222),
/// which is the object-pays route and passes transaction type 2.
#[derive(Clone, Debug, PartialEq)]
pub enum BotGiveVerdict {
    /// The gate refused: `GetBotWithPermission` (`BotManager.cs` 276–282) would
    /// have answered null, so nothing is raised.
    ///
    /// A divergence, recorded and not reproduced. The pin's `GiveMoney` has no
    /// gate and no caller at all: `IBotManager.cs` declares no give door, and
    /// nothing in the tree calls `NPCAvatar.GiveMoney` — a viewer's own give
    /// arrives as a `MoneyTransferRequest` packet instead
    /// (`LLClientView.cs` 8901–8909), a route this row does not touch. Ferroan's
    /// bot doors are the region's permission surface, so an ungated one would
    /// let any caller raise a transfer out of a bot it does not own; the door
    /// runs the gate Q636's five run and
    /// [docs/found/Q637.md](../../../docs/found/Q637.md) names the difference.
    Gate,
    /// The door ran and the avatar raised the request. No module subscribed, so
    /// nothing moved and no packet went out — the pin's outcome with the shipped
    /// module too, for the reason above.
    Raised(BotMoneyTransfer),
}

/// The four profile fields `BotManager.GetBotProfile` (`BotManager.cs`
/// 1565–1588) answers with (Q637): `BotData`'s four (69–72), with the NPC's two
/// over them while the module holds an NPC for the id.
#[derive(Clone, Debug, PartialEq)]
pub struct BotProfile {
    /// 1575, then 1584 over it: `data.AboutText`, then `npc.profileAbout`. The
    /// record's copy is the uncapped one (1547) and the NPC's is the cut one
    /// (1559 through the setter at 101–111), so the two differ for a text past
    /// 255 code units and only the record's survives the NPC's removal.
    pub about_text: String,
    /// 1573: `data.Email`. `INPC` carries no email field, so nothing overwrites
    /// it and 1547 is its only writer.
    pub email: String,
    /// 1576, then 1585 over it: `data.ImageID`, then `npc.profileImage`.
    pub image_id: Uuid,
    /// 1574: `data.ProfileURL`. `INPC` carries no profile-url field either, so
    /// 1550 is its only writer.
    pub profile_url: String,
}

/// What a profile read answers (Q637): the pin's `bool` with its four `out`
/// arguments as one value.
#[derive(Clone, Debug, PartialEq)]
pub enum BotProfileRead {
    /// 1568–1571: `GetBot` (267–274) answered null, so the door returns false
    /// and the four outs hold what 1568–1569 already put there — the three
    /// strings empty and the id zero.
    ///
    /// **No gate runs on this one.** 1570 reads `GetBot` and not
    /// `GetBotWithPermission`, so the pin lets any caller read any bot's profile
    /// in the region, and Ferroan's door does the same. The write beside it
    /// (1544) does gate, and the two doors therefore disagree about who may
    /// touch a profile; that is the pin's own asymmetry and this row reproduces
    /// it rather than settling it.
    Unknown,
    /// 1573–1586: the four fields, the NPC's two over the record's while the
    /// module holds an NPC for the id. The pin's own comment at 1578–1579 gives
    /// the reason — the LSL profile setters write only the NPC's fields — and
    /// the overwrite is unconditional, so a record holding an about text and an
    /// NPC holding an empty one answers empty.
    ///
    /// The four outs 1568–1569 put there before the read — three empty strings
    /// and the zero id — are what this variant's absence leaves the caller with,
    /// and [`BotProfileRead::Unknown`] is that case.
    Found(BotProfile),
}

// ── Q638 (P5.47c): the outfit save and the change ────────────────────────────

/// What `BotManager.SaveBotOutfit` (`BotManager.cs` 1628–1650) answers (Q638):
/// the pin's `UUID` return with its `out reason` as one value, the shape
/// [`BotProfileRead`] gives the profile read beside it. The reason strings the
/// pin's three refusals carry are the variant's docs, and the test beside the
/// fixture maps them; the production wording stays in the bodies.
#[derive(Clone, Debug, PartialEq)]
pub enum BotSaveOutfitVerdict {
    /// 1631: `string.IsNullOrWhiteSpace(outfitName)` — the reason
    /// "No outfit name" and the zero key. The test runs before the gate, so a
    /// stranger asking for a blank name is refused on the name and not on the
    /// permission. Ferroan's `&str` is never null, and `trim().is_empty()` is
    /// the counterpart of the whitespace half of the pin's test. The two agree
    /// at every code unit the dump over U+0000 to U+3000 settled: twenty-five
    /// each, U+001C to U+001F not among them, so a name of U+001C alone passes
    /// the name test at the pin and passes it here
    /// (`linkset_store::is_blank`, `docs/found/Q600.md`).
    NoName,
    /// 1632–1633: `GetBotWithPermission` (276–282) answered null — the reason
    /// "Bot not found or no permission" and the zero key. The gate is the one
    /// Q634's through Q637's doors run: the session's record, the module's
    /// dictionary and [`crate::bot::permits`].
    Gate,
    /// 1634–1635: `GetBotSP` (317–321) found no presence — the reason
    /// "Bot has no presence" and the zero key. The pin asks only that the
    /// presence exists: no child test runs on the bot, where the owner's save
    /// (1601–1606) refuses a child owner, and the recording carries the pair
    /// as `save-outfit-child-presence`.
    NoPresence,
    /// Ferroan's own gap with no counterpart at the pin: 1638's `sp.Appearance`
    /// is a property and never null there, while a Ferroan bot presence carries
    /// its look on the NPC seat, and a presence holding neither seat nor viewer
    /// has no look to copy. No production door creates that state — the create
    /// seats every bot it stores — so the body answers this, leaves a
    /// `log_boundary` readout under the save route, and the zero key answers,
    /// the same shape Q515's look-less owner arm takes.
    NoLook,
    /// A bound the pin reads no cap for, refused with the zero key and no pin
    /// reason: the name's bytes at the door's own bound, and in the body the
    /// owner's entry count and the copied look's bytes, under
    /// `region.bot-outfit-name-bytes`, `region.bot-outfit-entries` and
    /// `region.bot-outfit-appearance-bytes` and the route `bot.save-outfit`.
    /// The name bound runs before the post, so a past-bound name never reaches
    /// the frame thread.
    PastBound,
    /// 1636–1649: the seat's look copied (1638) and both maps written under
    /// the **caller's** owner argument's entry — 1636 keys on
    /// `ownerID.ToString()`, the argument and not the record's owner, which
    /// `save-outfit-nil-caller` separates — under one lock (1639–1647). The
    /// reason stays null (1630) and the answer is the key 1649 returns.
    Saved(Uuid),
}

/// What `BotManager.ChangeBotOutfit` (`BotManager.cs` 1666–1691) answers
/// (Q638): the pin's void with its `out reason` as one value, and the module's
/// dropped answer with it.
#[derive(Clone, Debug, PartialEq)]
pub enum BotChangeOutfitVerdict {
    /// 1669–1670: `GetBotWithPermission` (276–282) answered null — the reason
    /// "Bot not found or no permission", and no lookup runs.
    Gate,
    /// 1676–1684: the saved map holds no entry under the folded key, and the
    /// lookup is keyed on the **caller's** owner argument too (1672–1673), so
    /// the outfit an owner saved is not found under a nil caller. The variant
    /// carries the door's own name, and the reason the pin builds at 1684 is
    /// `"Outfit '" + outfitName + "' not found"` — the name verbatim, unfolded,
    /// as the concatenation carries it. Q638 charges the door's name bound
    /// before the post, so the copy this variant owns is at most
    /// `region.bot-outfit-name-bytes` and the reply the frame enqueues for a
    /// miss is bounded with it.
    NotFound(String),
    /// A bound the pin reads no cap for, with no pin reason: the name's bytes at
    /// the door, under `region.bot-outfit-name-bytes` and the route
    /// `bot.change-outfit`. The shape [`BotSaveOutfitVerdict::PastBound`] takes,
    /// and for the same reason — the pin's reason vocabulary carries none for a
    /// refusal it never made. A past-bound name never reaches the frame thread,
    /// so the miss reply at [`crate::frame::SceneFrame::change_bot_outfit`]'s
    /// body cannot carry an unbounded name.
    PastBound,
    /// 1688–1690: the module's call ran or refused, and the refusal was
    /// dropped. 1690 discards `SetNPCAppearance`'s `bool`
    /// (`NPCModule.cs` 121–149), which answers false for a missing presence, a
    /// child presence, an id the module does not hold and a look past the
    /// module's bound, so the reason stays null across all four and the door
    /// cannot tell them; the recording carries the drop as
    /// `change-outfit-without-presence` and `change-outfit-child-presence`.
    Applied,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shipped region: the section exists with every key commented, so
    /// every read answers its default (`NPCModule.cs` 58–74).
    #[test]
    fn the_shipped_section_enables_the_module_at_the_default_cap() {
        let module = NpcModule::default();
        assert!(module.enabled());
        let config = module.config();
        assert!(config.allow_not_owned);
        assert!(config.allow_sense_as_avatar);
        assert!(config.allow_clone_other_avatars);
        assert!(config.no_npc_group);
        assert_eq!(module.max_npcs_per_scene(), DEFAULT_MAX_NPCS_PER_SCENE);
        assert_eq!(module.max_npcs_per_scene(), 40);
    }

    /// A missing section, and a section with `Enabled` false, both leave the
    /// flags at `None` and the cap at its field initial (58–60, 74).
    #[test]
    fn a_disabled_module_keeps_none_flags_and_the_initial_cap() {
        let config = NpcModuleConfig::disabled();
        assert!(!config.enabled);
        assert!(!config.allow_not_owned);
        assert!(!config.allow_sense_as_avatar);
        assert!(!config.allow_clone_other_avatars);
        assert!(!config.no_npc_group);
        assert_eq!(config.max_npcs_per_scene, 40);
        assert!(!NpcModule::new(config).enabled());
    }

    /// `m_MaxNumberNPCperScene > 0` (162): 0 and every negative value are
    /// unlimited, as the shipped ini comment says (2833–2835). The unlimited
    /// branch reports nothing, so this test never touches the counter.
    #[test]
    fn a_zero_or_negative_cap_is_unlimited() {
        for max in [0, -1, -7, i32::MIN] {
            let module = NpcModule::new(NpcModuleConfig {
                max_npcs_per_scene: max,
                ..NpcModuleConfig::default()
            });
            assert!(module.cap_allows(0), "cap {max} admits none");
            assert!(module.cap_allows(usize::MAX), "cap {max} must be unlimited");
        }
    }

    /// The whole cap gate, in one test because the refusals move a
    /// process-global counter: past the `> 0` gate the test is
    /// `count >= cap` (164), so the cap is reached at the cap and not past
    /// it, and every refusal reports `region.npc-cap` once while an admitted
    /// create is silent.
    #[test]
    fn the_cap_gate_refuses_at_the_cap_and_reports_it() {
        // The counter is process-global and Q628's frame-thread create gate
        // moves it too, so the before/after readings hold the lock every
        // counter-reading test takes (`crate::parcels::limits_lock`).
        let _lock = crate::parcels::limits_lock();
        let before = limit_hits(NPC_CAP);
        let module = NpcModule::new(NpcModuleConfig {
            max_npcs_per_scene: 7,
            ..NpcModuleConfig::default()
        });
        assert!(module.cap_allows(6));
        assert_eq!(limit_hits(NPC_CAP), before, "an admitted create is silent");
        assert!(!module.cap_allows(7));
        assert_eq!(limit_hits(NPC_CAP), before + 1, "the refusal reports once");
        assert!(!module.cap_allows(8));
        assert_eq!(limit_hits(NPC_CAP), before + 2);
        // The shipped cap is the field initial, not unlimited.
        let shipped = NpcModule::default();
        assert!(shipped.cap_allows(39));
        assert!(!shipped.cap_allows(40));
        assert_eq!(limit_hits(NPC_CAP), before + 3);
    }

    /// `ferroan_limit_hits_total{limit="region.npc-cap",action="refuse"}`.
    fn limit_hits(id: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"refuse\"}} ");
        for line in ferroan_diag::metrics().lines() {
            if let Some(rest) = line.strip_prefix(&prefix) {
                return rest.parse().expect("the counter is a number");
            }
        }
        0
    }

    /// The id and position every chat line this module's tests carries:
    /// `NPCAvatar.Name` and `NPCAvatar.AgentId` (`NPCAvatar.cs` 597–600,
    /// 571–575) and `NPCAvatar.Position` (242–246).
    const CHAT_AGENT: Uuid = Uuid::from_u128(63020);
    const CHAT_NAME: &str = "Speaker Npc";
    const CHAT_POSITION: [f32; 3] = [128.0, 128.0, 25.0];

    fn raised(channel: i32, text: &str, kind: NpcChatKind) -> NpcChatRaised {
        send_on_chat_from_client(channel, text, kind, CHAT_NAME, CHAT_AGENT, CHAT_POSITION)
    }

    /// `NPCAvatar.cs` 260: `message = message.Trim()`. Both languages trim the
    /// Unicode whitespace set, so the leading and trailing spaces, tabs and
    /// newlines the pin removes are the ones Rust removes, and the interior is
    /// untouched.
    #[test]
    fn the_line_is_trimmed_at_both_ends() {
        let NpcChatRaised::Line(line) = raised(1, "  hello  ", NpcChatKind::Say) else {
            panic!("a non-empty line is raised");
        };
        assert_eq!(line.message, "hello");
        // Tabs and newlines are whitespace to `String.Trim` too.
        let NpcChatRaised::Line(line) = raised(1, "\t\nhello\r\n", NpcChatKind::Say) else {
            panic!("a non-empty line is raised");
        };
        assert_eq!(line.message, "hello");
        // The interior is kept: only the ends are trimmed.
        let NpcChatRaised::Line(line) = raised(1, " a  b ", NpcChatKind::Say) else {
            panic!("a non-empty line is raised");
        };
        assert_eq!(line.message, "a  b");
        // A non-breaking space is whitespace to both languages: `Char.IsWhiteSpace`
        // answers true for U+00A0, whose Unicode category is `SpaceSeparator`,
        // and `char::is_whitespace` reads the same `White_Space` property. So
        // the pin's `Trim` removes it and so does this, and the test pins Rust's
        // side of that agreement — the one place the two languages could
        // part, since neither counts a byte and both count a code point.
        let NpcChatRaised::Line(line) = raised(1, "\u{a0}hello\u{a0}", NpcChatKind::Say) else {
            panic!("a non-empty line is raised");
        };
        assert_eq!(line.message, "hello", "U+00A0 is whitespace to both");
        // An interior non-breaking space is not at an end, so it stays.
        let NpcChatRaised::Line(line) = raised(1, "a\u{a0}b", NpcChatKind::Say) else {
            panic!("a non-empty line is raised");
        };
        assert_eq!(line.message, "a\u{a0}b");
    }

    /// `NPCAvatar.cs` 261–262: `if (channel == 0 && message.Length == 0)
    /// return;`. The channel is tested first, so an empty message on a non-zero
    /// channel is kept and raised, and a whitespace-only message on channel 0 is
    /// dropped once the trim has emptied it.
    #[test]
    fn an_empty_channel_zero_message_is_dropped_and_no_other_channel_is() {
        assert_eq!(
            raised(0, "", NpcChatKind::Say),
            NpcChatRaised::EmptyChannelZero,
            "an empty channel-0 message is dropped"
        );
        assert_eq!(
            raised(0, "   ", NpcChatKind::Say),
            NpcChatRaised::EmptyChannelZero,
            "a whitespace-only channel-0 message trims to empty and is dropped"
        );
        // Every type drops on channel 0: the test is the channel, not the type.
        for kind in [
            NpcChatKind::Whisper,
            NpcChatKind::Say,
            NpcChatKind::Shout,
            NpcChatKind::Broadcast,
        ] {
            assert_eq!(
                raised(0, "", kind),
                NpcChatRaised::EmptyChannelZero,
                "{kind:?} drops on channel 0"
            );
        }
        // A non-zero channel is never dropped for being empty (261), and
        // `PhloxListenManager.DeliverChat` delivers an empty line too
        // (`PhloxListenManager.cs` 488–490).
        for channel in [1, -1, i32::MAX] {
            let NpcChatRaised::Line(line) = raised(channel, "", NpcChatKind::Say) else {
                panic!("channel {channel} keeps an empty message");
            };
            assert_eq!(line.message, "");
            assert_eq!(line.channel, channel);
        }
    }

    /// The raised line carries the five fields `SendOnChatFromClient` sets
    /// (`NPCAvatar.cs` 264–277), and the type byte is the `ChatTypeEnum` value
    /// (`ChatTypeEnum.cs` 32–34, 42).
    #[test]
    fn the_raised_line_carries_the_message_fields() {
        let NpcChatRaised::Line(line) = raised(7, "loud", NpcChatKind::Shout) else {
            panic!("the line is raised");
        };
        assert_eq!(line.channel, 7, "OSChatMessage.Channel (266)");
        assert_eq!(line.message, "loud", "OSChatMessage.Message (268)");
        assert_eq!(line.kind, NpcChatKind::Shout, "OSChatMessage.Type (274)");
        assert_eq!(line.name, CHAT_NAME, "OSChatMessage.From (267)");
        assert_eq!(line.agent, CHAT_AGENT, "OSChatMessage.SenderUUID (273)");
        assert_eq!(line.position, CHAT_POSITION, "OSChatMessage.Position (270)");
        assert_eq!(NpcChatKind::Whisper.chat_type(), 0);
        assert_eq!(NpcChatKind::Say.chat_type(), 1);
        assert_eq!(NpcChatKind::Shout.chat_type(), 2);
        assert_eq!(NpcChatKind::Broadcast.chat_type(), 0xFF);
    }

    /// `region.npc-chat-bytes`: the bound is charged before the text is trimmed,
    /// copied or kept, at 4096 bytes — above the 3300 UTF-8 bytes the pin's own
    /// cut can leave (`ChatModule.cs` 260–261 cuts past 1100 UTF-16 code units
    /// to 1000, a line of 1100 or fewer arrives whole, and one code unit
    /// carries at most three UTF-8 bytes), so the two agree on every line the
    /// pin can deliver — and it reports the size that breached it. The counter
    /// is process-global, so the readings hold the lock every counter-reading
    /// test takes (`crate::parcels::limits_lock`).
    #[test]
    fn the_chat_bound_refuses_past_4096_bytes_and_reports_it() {
        let _lock = crate::parcels::limits_lock();
        let before = limit_hits(ferroan_diag::NPC_CHAT_BYTES);

        // One byte under is admitted, and reports nothing.
        assert!(chat_within_bound(&"a".repeat(CHAT_BYTES - 1), CHAT_ROUTE));
        assert_eq!(limit_hits(ferroan_diag::NPC_CHAT_BYTES), before);
        // The bound itself is admitted: the test is `> CHAT_BYTES`.
        assert!(chat_within_bound(&"a".repeat(CHAT_BYTES), CHAT_ROUTE));
        assert_eq!(limit_hits(ferroan_diag::NPC_CHAT_BYTES), before);
        // One byte over refuses, once.
        assert!(!chat_within_bound(&"a".repeat(CHAT_BYTES + 1), CHAT_ROUTE));
        assert_eq!(
            limit_hits(ferroan_diag::NPC_CHAT_BYTES),
            before + 1,
            "the refusal reports once"
        );

        // Bytes, not characters: a multibyte line is charged in UTF-8 bytes,
        // so 4096 two-byte characters are 8192 bytes and refuse.
        assert!(!chat_within_bound(&"é".repeat(2049), CHAT_ROUTE));
        assert!(chat_within_bound(&"é".repeat(2048), CHAT_ROUTE));
        assert_eq!(
            limit_hits(ferroan_diag::NPC_CHAT_BYTES),
            before + 2,
            "each refusal reports once"
        );

        // The trim cannot rescue an over-bound line: the bound is charged
        // before it, so padding past the bound refuses even when the trimmed
        // text would fit.
        let padded = format!("{}{}", "a".repeat(CHAT_BYTES - 1), " ".repeat(64));
        assert!(!chat_within_bound(&padded, CHAT_ROUTE));
        assert_eq!(
            limit_hits(ferroan_diag::NPC_CHAT_BYTES),
            before + 3,
            "the padded line refuses before the trim"
        );
    }

    /// Q637: the profile bound is charged in UTF-8 bytes under
    /// [`BOT_PROFILE_ROUTE`], as Q630's chat bound is under its own route, and
    /// the bound itself is admitted because the test is `> BOT_PROFILE_BYTES`.
    ///
    /// The counter is process-global, so the readings hold the lock every
    /// counter-reading test takes (`crate::parcels::limits_lock`).
    #[test]
    fn the_profile_bound_refuses_past_1024_bytes_and_reports_it() {
        let _lock = crate::parcels::limits_lock();
        let before = limit_hits(ferroan_diag::BOT_PROFILE_BYTES);

        assert!(profile_within_bound(
            &"a".repeat(BOT_PROFILE_BYTES - 1),
            BOT_PROFILE_ROUTE
        ));
        assert_eq!(limit_hits(ferroan_diag::BOT_PROFILE_BYTES), before);
        // The bound itself is admitted: the test is `> BOT_PROFILE_BYTES`, and
        // the bound is not below the pin's own 765-byte cut (the `const _: ()`
        // above ties the two).
        assert!(profile_within_bound(
            &"a".repeat(BOT_PROFILE_BYTES),
            BOT_PROFILE_ROUTE
        ));
        assert_eq!(limit_hits(ferroan_diag::BOT_PROFILE_BYTES), before);
        assert!(!profile_within_bound(
            &"a".repeat(BOT_PROFILE_BYTES + 1),
            BOT_PROFILE_ROUTE
        ));
        assert_eq!(
            limit_hits(ferroan_diag::BOT_PROFILE_BYTES),
            before + 1,
            "the refusal reports once"
        );

        // Bytes and not characters, so a multibyte field is refused for its
        // bytes: 513 two-byte characters are 1026.
        assert!(!profile_within_bound(
            &"é".repeat(BOT_PROFILE_BYTES / 2 + 1),
            BOT_PROFILE_ROUTE
        ));
        assert!(profile_within_bound(
            &"é".repeat(BOT_PROFILE_BYTES / 2),
            BOT_PROFILE_ROUTE
        ));
        assert_eq!(
            limit_hits(ferroan_diag::BOT_PROFILE_BYTES),
            before + 2,
            "each refusal reports once"
        );

        // The three fields are charged one at a time and not short-circuiting,
        // so a call past the bound in all three reports three times.
        assert!(!profile_within_bound(
            &"a".repeat(BOT_PROFILE_BYTES + 1),
            BOT_PROFILE_ROUTE
        ));
        assert!(!profile_within_bound(
            &"a".repeat(BOT_PROFILE_BYTES + 1),
            BOT_PROFILE_ROUTE
        ));
        assert!(!profile_within_bound(
            &"a".repeat(BOT_PROFILE_BYTES + 1),
            BOT_PROFILE_ROUTE
        ));
        assert_eq!(
            limit_hits(ferroan_diag::BOT_PROFILE_BYTES),
            before + 5,
            "every past-bound field reports"
        );
    }

    /// Q885: the birth text the (171)'s `BornOn` field carries, against the six
    /// rows `fixtures/profiles/botprofile.json` records under `born`.
    ///
    /// Each row is the pinned assembly's own answer — `NPCModule.cs` 179's
    /// `DateTime.UtcNow.ToString()` under the culture the fixture names — for one
    /// instant, and the six together carry every shape the format has: the epoch,
    /// noon as `12` with `PM`, the midnight after it, a leap day, and two instants
    /// that differ only in the designator. A formatter that pads the month or the
    /// day, folds midnight to `00`, puts a plain space before the designator,
    /// reads the hour in 24-hour form or drops the year's padding answers
    /// something else here, and the replay test beside the circuit reads the same
    /// text back out of a whole packet.
    #[test]
    fn the_birth_text_is_the_en_us_general_form_of_the_instant() {
        const ROWS: [(i64, &str); 6] = [
            (0, "1/1/1970 12:00:00\u{202f}AM"),
            (43_200_000, "1/1/1970 12:00:00\u{202f}PM"),
            (86_400_000, "1/2/1970 12:00:00\u{202f}AM"),
            (1_700_000_000_000, "11/14/2023 10:13:20\u{202f}PM"),
            (1_709_164_800_000, "2/29/2024 12:00:00\u{202f}AM"),
            (1_798_521_731_000, "12/29/2026 5:22:11\u{202f}AM"),
        ];
        for (instant, text) in ROWS {
            assert_eq!(born_text(instant), text, "the instant {instant}");
        }
        // An instant outside chrono's range answers the epoch's text and not a
        // panic. A record a store hands back is outside input, and the fallback is
        // the only thing between such an instant and an `unwrap`.
        assert_eq!(born_text(i64::MIN), born_text(0));
        assert_eq!(born_text(i64::MAX), born_text(0));
    }

    /// Q637: the about text's cut, in UTF-16 code units, measured on its own and
    /// not only through the two doors.
    ///
    /// `NPCAvatar.profileAbout`'s setter (`NPCAvatar.cs` 101–111) is
    /// `if (value.Length > 255) m_profileAbout = value.Substring(0, 255); else
    /// m_profileAbout = value;`, and both `Length` and `Substring` count code
    /// units — so every code point is worth one here and one above U+FFFF is
    /// worth two. This one holds the arithmetic alone, which is where a width
    /// computed as "is it astral" rather than "one, plus two if astral" would
    /// pass every text below the cut and cut nothing above it; the frame's own
    /// test reads the same cut through the two stores and the two doors.
    #[test]
    fn the_about_cut_counts_code_units_and_not_characters_or_bytes() {
        // Nothing to cut: at the cut, and under it.
        let exact = "a".repeat(PROFILE_ABOUT_CHARACTERS);
        assert_eq!(cap_profile_about(&exact), exact);
        assert_eq!(cap_profile_about(""), "");
        assert_eq!(cap_profile_about("about"), "about");

        // One code unit over: cut to 255.
        let over = "a".repeat(PROFILE_ABOUT_CHARACTERS + 1);
        assert_eq!(cap_profile_about(&over).len(), PROFILE_ABOUT_CHARACTERS);
        // Far over: still 255, and not the whole text.
        let far = "a".repeat(10 * PROFILE_ABOUT_CHARACTERS);
        assert_eq!(cap_profile_about(&far).len(), PROFILE_ABOUT_CHARACTERS);

        // Code units and not bytes: 300 two-byte characters are 600 bytes and
        // 300 code units, so the cut leaves 255 of them and 510 bytes.
        let wide = "é".repeat(300);
        let cut = cap_profile_about(&wide);
        assert_eq!(cut.chars().count(), PROFILE_ABOUT_CHARACTERS);
        assert_eq!(cut.len(), 2 * PROFILE_ABOUT_CHARACTERS);
        // A three-byte code point counts one unit here too, so 255 of them are
        // 765 bytes — the figure the bound's own justification above is built on.
        let three = "\u{4e2c}".repeat(300);
        let cut = cap_profile_about(&three);
        assert_eq!(cut.chars().count(), PROFILE_ABOUT_CHARACTERS);
        assert_eq!(cut.len(), 3 * PROFILE_ABOUT_CHARACTERS);

        // Code units and not characters: an astral code point is two, so 200 of
        // them are 400 units and the cut leaves 127 whole pairs, which is 254
        // code units and 508 bytes.
        let astral = "\u{1F600}".repeat(200);
        let cut = cap_profile_about(&astral);
        assert_eq!(
            cut.chars().count(),
            PROFILE_ABOUT_CHARACTERS / 2,
            "127 pairs"
        );
        assert_eq!(cut.len(), 4 * (PROFILE_ABOUT_CHARACTERS / 2), "508 bytes");

        // The cut runs on a character border and not on a code-unit one, which
        // is the one divergence: a text whose 255th unit is the first half of an
        // astral pair keeps 254 units here, where the pin's `Substring(0, 255)`
        // keeps a lone surrogate .NET permits and no encoder renders.
        let mixed = format!(
            "{}{}",
            "a".repeat(PROFILE_ABOUT_CHARACTERS - 1),
            "\u{1F600}"
        );
        let cut = cap_profile_about(&mixed);
        assert_eq!(cut.chars().count(), PROFILE_ABOUT_CHARACTERS - 1);
        assert_eq!(cut.len(), PROFILE_ABOUT_CHARACTERS - 1);
        assert!(!cut.contains('\u{1F600}'), "no half of the pair is left");
        // The same text one code unit shorter keeps the whole pair.
        let whole = format!(
            "{}{}",
            "a".repeat(PROFILE_ABOUT_CHARACTERS - 2),
            "\u{1F600}"
        );
        assert_eq!(cap_profile_about(&whole), whole);
    }
}
