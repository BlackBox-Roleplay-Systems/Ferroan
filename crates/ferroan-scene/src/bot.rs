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
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.OptionalModules/World/NPC/BotManager.cs
//     (the bot record `BotData` 58–135, the record map and the two
//      outfit maps 144–151 (`m_bots`, `m_savedOutfits`, `m_outfitNames`),
//      `GetBot`/`GetBotWithPermission` 267–282, `GetBotScene` 285–295,
//      `FindSceneForRootAgent` 298–314, `GetBotSP` 317–321, `OutfitKey`
//      323–327, `StopAllMovement`'s scene call 329–343, the `bot*` create door
//      423–431, the `osNpcCreate` create door 434–446, `CreateBotIn` 486–556,
//      `RemoveBot` 558–574, `IsBot` 576–580, `GetBotOwner` 590–594 and
//      `BotRegisterForPathUpdateEvents`' registration 1782–1791)
//   Source/OpenSim.Region.Framework/Interfaces/IBotManager.cs
//     (the `IBotManager` surface 77–251, `TravelMode` 63–70)
//   Source/OpenSim.Region.OptionalModules/World/NPC/NPCModule.cs
//     (`CheckPermissions` 451–467 and its private overload 482–486, the
//      predicate the remove door's gate reads)
//   the OpenMetaverse build Tranquillity ships — the NuGet packages
//     `UtopiaSkye.OpenMetaverse.Types` 1.2.9 (`Utils.MD5String`, `UUID.Parse`),
//     which `OutfitKey` 326 calls. The pin's own tree holds no `Utils.cs` under
//     `OpenSim.Framework` and no `MD5String` anywhere under `Source/`, so the
//     digest is the package's and not a ported line
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's bot session (Q631, P5.45): the in-memory record a bot carries
//! beside its NPC, the two outfit maps the create reads its appearance from,
//! and the create and remove doors those maps belong to.
//!
//! A bot on the pin is an NPC plus a `BotData` entry (`BotManager.cs` 541–547,
//! stored in `m_bots` at 549–550): the NPC the module seats, and the record the
//! bot module keeps beside it carrying the bot id, the owner the create stored,
//! the script item that asked for it and the scene it was created in. Ferroan's
//! frame is one region, so the record's scene is the frame itself and is not a
//! field; [`BotRecord`] carries the other three and the path-event list.
//!
//! The appearance the create used is resolved in the pin's order
//! (`CreateBotIn` 491–528): a saved outfit from `m_savedOutfits` when the door
//! names one and the owner has it, otherwise a copy of the owner's own
//! appearance when the owner is seated as a root presence, otherwise the avatar
//! service's stored appearance, and otherwise an empty one. Ferroan holds the
//! first and the last; the second is the owner's look where the frame holds one
//! and the third has no door until an avatar-service row installs one, so the
//! pin's null-service case runs and the create still completes.
//!
//! The two outfit maps (`BotManager.cs` 145–151) are keyed by the owner's id as
//! a string and then by [`outfit_key`], the deterministic UUID the pin derives
//! from the owner and the lower-cased outfit name (323–327). The row puts the
//! writes — `SaveOutfitToDatabase` 1594–1625, `SaveBotOutfit` 1628–1650 and
//! `RemoveOutfitFromDatabase` 1652–1664 — on P5.47c, and the persistence of a
//! bot on P5.45a, so this row ports the maps and the create's read of them;
//! until P5.47c lands no production caller writes them and
//! [`BotSession::store_outfit`] is the door that will.
//!
//! Nothing here is persisted. The pin's `CreateBotIn` and `RemoveBot` contain
//! no persistence call either: the remove's one persistence statement
//! (`m_persistence?.OnBotRemoved`, 573) reaches a manager P5.45a builds, and
//! Ferroan's session holds no such manager yet.

use std::collections::HashMap;

use md5::{Digest, Md5};
use uuid::Uuid;

use crate::npc::{NpcAppearance, NpcCreate};

/// The route the bot create door reports its refusals under, beside the NPC
/// create's own (`crate::npc::CREATE_ROUTE`).
pub(crate) const CREATE_ROUTE: &str = "bot.create";

/// Bytes one outfit name may carry at the bot create door (Q631,
/// `region.bot-outfit-name-bytes`). The pin reads no cap: the name is folded
/// and hashed into the outfit key (326) and kept as a map key by the writes
/// P5.47c ports. 255 is the class the pin writes the strings beside it in —
/// `SendAgentDataUpdate` carries a resident's names through
/// `Util.StringToBytes256`, which truncates at 255 (`LLClientView.cs`
/// 3174–3178, `Util.cs` 2880–2883) — and the bound is charged before the name
/// is hashed or kept, as [`crate::npc::NAME_BYTES`] is at the NPC create.
pub(crate) const OUTFIT_NAME_BYTES: usize = 255;

/// `string.ToLowerInvariant()`, written as a per-code-point simple mapping:
/// lower one `char` at a time and keep the character when its lowercase is not
/// exactly one `char`.
///
/// This is the rule [D184](../../../docs/DECISIONS.md) recorded for the draw
/// list's parameter string, and the call it stands in for is not the same API
/// — `ferroan-modules`' `draw::dotnet::to_lower` is the invariant culture's
/// `TextInfo.ToLower`, this is `ToLowerInvariant` — so the rule is written out
/// here rather than shared. That helper is also a private module of its own
/// crate's `draw` and is not re-exported, so sharing it would mean making it
/// public and adding a dependency edge from this crate for a ten-line function.
/// The two agree on every character measured: U+0130 is the only code point in
/// the range whose `char::to_lowercase` is not one code point, and neither call
/// applies the final-sigma context `str::to_lowercase` does. Measured on .NET
/// 10.0.114 against rustc 1.100.0 on 11 December 2026, and recorded by the
/// oracle's `outfit-key` scenarios against the pinned `OutfitKey`.
fn dotnet_lower_invariant(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for c in raw.chars() {
        // The simple mapping, one code point at a time. A character whose
        // lowercase is not exactly one code point — U+0130 is the only one in
        // the range — is kept unchanged, which is what the pin's fold answers
        // for it.
        let mut lowered = c.to_lowercase();
        let first = lowered.next();
        match (first, lowered.next()) {
            (Some(one), None) => out.push(one),
            _ => out.push(c),
        }
    }
    out
}

/// `BotManager.cs` 323–327: `UUID.Parse(Utils.MD5String(ownerID.ToString() +
/// ":" + outfitName.ToLowerInvariant()))`.
///
/// The pin's `Utils.MD5String` is the OpenMetaverse build's, and at Pin10 it is
/// the lowercase hex of MD5 over the UTF-8 bytes of its argument; `UUID.Parse`
/// reads a 32-character hex string as those same bytes in order, in the standard
/// 8-4-4-4-12 grouping. Both facts are recorded by the oracle's `outfit-key`
/// scenarios against the pinned `OutfitKey`, not read off the transcription.
/// The case fold is the pin's `ToLowerInvariant` (326) and not Rust's
/// `str::to_lowercase`: the two part company on U+0130, which the pin leaves
/// alone and `to_lowercase` expands to U+0069 U+0307, and on a final-position
/// U+03A3, which the pin folds to U+03C3 and `to_lowercase` to U+03C2. Either
/// character changes the hashed bytes and would key a different outfit entry on
/// each side, so [`dotnet_lower_invariant`] applies the pin's simple mapping.
/// [D220](../../../docs/DECISIONS.md) records the measurement and the residual
/// Unicode-version skew, and nothing on the wire reads the key until P5.47c's
/// row.
pub fn outfit_key(owner: Uuid, outfit_name: &str) -> Uuid {
    let text = format!("{owner}:{}", dotnet_lower_invariant(outfit_name));
    let digest = Md5::digest(text.as_bytes());
    // `Md5::digest` answers exactly 16 bytes for every input, so the
    // conversion cannot fail; the fallback keeps the door free of an `unwrap`
    // (AGENTS.md §6) on a value no outside input reaches.
    let bytes: [u8; 16] = digest.as_slice().try_into().unwrap_or_default();
    Uuid::from_bytes(bytes)
}

/// The bot record: `BotData`'s session fields (`BotManager.cs` 63–66) as the
/// create stores them (541–547). The navigation, collision, profile, tag and
/// wander fields the same class carries belong to P5.46, P5.47 and P5.47c and
/// are not here.
#[derive(Clone, Debug)]
pub struct BotRecord {
    /// `BotData.BotID` (543): the NPC's agent id, which `CreateNPC` drew or
    /// the door chose. The session's key as well.
    pub bot_id: Uuid,
    /// `BotData.OwnerID` (544): `npcOwner` — the owner the door passed when it
    /// is owned (435, 531), and the zero id when `osNpcCreate` runs unowned.
    /// The remove door's permission gate reads it, as the pin's
    /// `CheckPermissions` reads the NPC avatar's owner (482–486).
    pub owner: Uuid,
    /// `BotData.ScriptItemID` (545): the script item the door was given, the
    /// zero id when the `osNpcCreate` door passes none.
    pub script_item: Uuid,
    /// `BotData.PathEventScripts` (102): the scripts the `bot*` door registered
    /// for `bot_update` (427–429, 1782–1791), each at most once. The event
    /// itself is P5.47b; nothing reads this list until then.
    pub path_scripts: Vec<Uuid>,
}

/// The door input of the frame's bot create: one `BotManager.CreateBot` call,
/// in either of its two forms (`BotManager.cs` 423–431 and 434–446).
#[derive(Clone, Debug)]
pub struct BotCreate {
    /// `firstName` (423): the NPC's first name, charged at the NPC create's
    /// name bound.
    pub first_name: String,
    /// `lastName` (423).
    pub last_name: String,
    /// `startPos` (423): the pose the NPC seat is built with, before the
    /// arrival's landing-point rule runs on it.
    pub position: [f32; 3],
    /// `outfitName` (423): the saved outfit to take the appearance from, or an
    /// empty or null name to take the owner's. Charged at
    /// [`OUTFIT_NAME_BYTES`] before it is folded or looked up.
    pub outfit_name: String,
    /// `scriptItemID` (423): stored on the record, and registered for
    /// `bot_update` by the `bot*` door when it is not the zero id.
    pub script_item: Uuid,
    /// `ownerID` (423): the resident whose scene and appearance the create
    /// reads, and the record's owner when the door is owned.
    pub owner: Uuid,
    /// `owned` (435): the `osNpcCreate` door's `OS_NPC_NOT_OWNED` inverse. The
    /// `bot*` door passes true always (426); the `osNpcCreate` door's script
    /// body chooses, and that body is P4.G17.1.
    pub owned: bool,
    /// `senseAsAgent` (435): `OS_NPC_SENSE_AS_AGENT`. The `bot*` door passes
    /// true always (426).
    pub sense_as_agent: bool,
    /// The `bot*` door (423–431), which registers the creating script for
    /// `bot_update` beside the create; the `osNpcCreate` door (434–446) does
    /// not. Ferroan's two doors differ in this one flag, as the pin's do.
    pub bot_door: bool,
}

/// The session's outfit store: one entry per owner, keyed by the outfit key.
///
/// The pin's two maps are `Dictionary<string, Dictionary<UUID, AvatarAppearance>>`
/// and `Dictionary<string, Dictionary<UUID, string>>` (145–151), the second the
/// name reverse lookup the listing reads. Ferroan keys both by the owner's id
/// rather than its string form: `Uuid`'s display is canonical, so the two agree
/// on which owner an entry belongs to, and the key never crosses a wire here.
#[derive(Clone, Debug, Default)]
pub struct OutfitStore {
    /// `m_savedOutfits` (145–147): the appearance the save took, by outfit key.
    appearances: HashMap<Uuid, HashMap<Uuid, NpcAppearance>>,
    /// `m_outfitNames` (149–151): the name the save was given, by outfit key.
    names: HashMap<Uuid, HashMap<Uuid, String>>,
}

impl OutfitStore {
    /// An empty store: the shipped region, where nothing has been saved.
    pub fn new() -> Self {
        Self::default()
    }

    /// `BotManager.cs` 497–504's read: the appearance saved under this owner
    /// and name, or `None` when the owner has no entries or the name is not
    /// among them. The pin's `lock (m_savedOutfits)` around the lookup is the
    /// frame thread's own turn here, as everywhere in the frame.
    pub fn appearance(&self, owner: Uuid, outfit_name: &str) -> Option<&NpcAppearance> {
        let key = outfit_key(owner, outfit_name);
        self.appearances.get(&owner)?.get(&key)
    }

    /// `BotManager.cs` 1693–1702's read: the names saved under this owner, in
    /// the pin's dictionary order — which .NET does not define, so Ferroan's is
    /// sorted and the row that lists them (P5.47c) compares against the
    /// recording, not against an order.
    pub fn names(&self, owner: Uuid) -> Vec<String> {
        let mut names: Vec<String> = match self.names.get(&owner) {
            Some(entries) => entries.values().cloned().collect(),
            None => Vec::new(),
        };
        names.sort();
        names
    }

    /// The write P5.47c's `SaveOutfitToDatabase` (1594–1625) and
    /// `SaveBotOutfit` (1628–1650) make: the appearance and the name under the
    /// owner's entry for the key, replacing either an earlier save of the same
    /// name. Both maps are written together, as the pin's two `lock` blocks are
    /// (1612–1622, 1639–1647).
    ///
    /// This row ports no caller: the writes are P5.47c's, and until then the
    /// create's outfit branch is reachable only from a test. The answer is
    /// whether the entry was stored, the shape the pin's `out reason` gives;
    /// the bound is the same one the create door charges and reports under the
    /// same route.
    pub fn store_outfit(
        &mut self,
        owner: Uuid,
        outfit_name: &str,
        appearance: NpcAppearance,
    ) -> bool {
        if !outfit_name_within_bound(outfit_name, CREATE_ROUTE) {
            return false;
        }
        let key = outfit_key(owner, outfit_name);
        self.appearances
            .entry(owner)
            .or_default()
            .insert(key, appearance);
        self.names
            .entry(owner)
            .or_default()
            .insert(key, outfit_name.to_string());
        true
    }
}

/// The session the frame keeps: the bot records and the outfit store
/// (`BotManager.cs` 144–151).
#[derive(Clone, Debug, Default)]
pub struct BotSession {
    /// `m_bots` (144), by bot id. A *create* is bounded — the door's
    /// `CreateNPC` refuses at the cap (`NPCModule.cs` 162–166) and the count it
    /// reads is every root presence — but a *record* is not retired by a delete:
    /// the pin's two removals are `RemoveBot` (570) and `RemoveRegion` (244), and
    /// `NPCModule.DeleteNPC` (417–449) touches `m_avatars` alone. So a bot deleted
    /// through the NPC door keeps its record, `IsBot` still answers true for it
    /// and the cap no longer counts it, and repeated create-then-delete cycles
    /// grow the map without bound. Ferroan reproduces that rather than bounding
    /// it, because a Ferroan-only cap would refuse a create the pin admits and
    /// dropping the record on the NPC door would change what `IsBot` answers;
    /// `docs/found/Q631.md` and TB342 record it.
    bots: HashMap<Uuid, BotRecord>,
    /// The two outfit maps (145–151).
    outfits: OutfitStore,
}

impl BotSession {
    /// An empty session: the shipped region, before any create.
    pub fn new() -> Self {
        Self::default()
    }

    /// How many records the session holds — the pin's `m_bots.Count`, which
    /// `IBotManager` (77–251) does not expose. The fixture's `records` verdicts
    /// read it through `session_verdicts_match_the_session_oracle`, and P5.45a's
    /// persistence sweep walks the same count.
    pub fn record_count(&self) -> usize {
        self.bots.len()
    }

    /// `BotManager.cs` 576–580: whether the session holds a bot under this id.
    pub fn is_bot(&self, bot: Uuid) -> bool {
        self.bots.contains_key(&bot)
    }

    /// `BotManager.cs` 590–594: the owner the create stored, or the zero id for
    /// an id the session does not hold.
    pub fn owner(&self, bot: Uuid) -> Uuid {
        self.bots
            .get(&bot)
            .map_or(Uuid::nil(), |record| record.owner)
    }

    /// The record, for the frame's remove door.
    pub(crate) fn record(&self, bot: Uuid) -> Option<&BotRecord> {
        self.bots.get(&bot)
    }

    /// The outfit store the create reads (497–504).
    pub fn outfits(&self) -> &OutfitStore {
        &self.outfits
    }

    /// The outfit store P5.47c's writes go through.
    pub fn outfits_mut(&mut self) -> &mut OutfitStore {
        &mut self.outfits
    }

    /// `BotManager.cs` 549–550: store the record the create built. The pin's
    /// `lock (m_bots)` is the frame thread's own turn here.
    pub(crate) fn store(&mut self, record: BotRecord) {
        self.bots.insert(record.bot_id, record);
    }

    /// `BotManager.cs` 569–570: drop the record the remove took. Answers
    /// whether the session held it.
    pub(crate) fn drop_bot(&mut self, bot: Uuid) -> bool {
        self.bots.remove(&bot).is_some()
    }

    /// `BotManager.cs` 1782–1791's registration, from the `bot*` door: the
    /// creating script joins the record's path-event list, at most once. The
    /// pin's `GetBotWithPermission` gate (276–282) has already run by the time
    /// the create stores the record, so the record is the frame's own.
    pub(crate) fn register_path_script(&mut self, bot: Uuid, script: Uuid) {
        if let Some(record) = self.bots.get_mut(&bot)
            && !record.path_scripts.contains(&script)
        {
            record.path_scripts.push(script);
        }
    }
}

/// `NPCModule.cs` 451–486's predicate, which the remove door's gate reads
/// through `GetBotWithPermission` (276–282): a zero caller, an unowned NPC, the
/// owner, or a caller id equal to the NPC's own id.
///
/// P5.44's row owns the NPC-facing permission surface — the sensor and the
/// world-map skip beside it — and has not landed; the bot session's remove door
/// is the pin's caller of it, so the predicate is ported here for that one call
/// and P5.44 extends it to the rest. The pin's fourth clause
/// (`av.AgentId.Equals(callerID)`, 485) is the same test as the public method's
/// `npcID == callerID` (458–459), so it is written once.
pub fn permits(bot: Uuid, owner: Uuid, caller: Uuid) -> bool {
    bot == caller || caller.is_nil() || owner.is_nil() || owner == caller
}

/// Charge the outfit-name bound before the name is folded, hashed or kept
/// (`BotManager.cs` 424, 491–504 reads no cap), reporting
/// `region.bot-outfit-name-bytes` under `route` and answering false past it.
pub(crate) fn outfit_name_within_bound(outfit_name: &str, route: &str) -> bool {
    if outfit_name.len() > OUTFIT_NAME_BYTES {
        ferroan_diag::refuse(
            ferroan_diag::BOT_OUTFIT_NAME_BYTES,
            ferroan_diag::Kind::Hard,
            OUTFIT_NAME_BYTES as u64,
            outfit_name.len() as u64,
            route,
        );
        return false;
    }
    true
}

/// The appearance `CreateBotIn` 525–526 falls back to, as Ferroan stands in
/// for it. The two are **not** the same. At the pin that constructor
/// (`AvatarAppearance.cs` 180–191) calls `SetDefaultParams()` (352–355, a
/// 218-byte array), `SetDefaultTexture()` (366–369, `AppearanceManager.DEFAULT_AVATAR_TEXTURE`)
/// and `SetSize(new Vector3(0.45f, 0.6f, 1.9f))` (488–505, so `AvatarSize` is
/// (0.45, 0.6, 1.9) and its Z is 1.9), and leaves `AvatarPreferencesHoverZ`
/// (178) at its auto-property default of zero. Ferroan zeroes all four fields,
/// so it answers the pin on hover alone.
/// [docs/found/Q631.md](../../../docs/found/Q631.md)
/// records the divergence, why no oracle on this host can record the pin's
/// values, and what a fix would have to settle.
pub(crate) fn empty_appearance() -> NpcAppearance {
    NpcAppearance {
        visual_params: Vec::new(),
        texture: Vec::new(),
        height: 0.0,
        hover: 0.0,
    }
}

/// The appearance the owner's own look carries (`BotManager.cs` 507–514, which
/// clones `ownerSP.Appearance`). Ferroan's [`crate::avatars::AvatarLook`]
/// carries the four fields [`NpcAppearance`] has beside the names and the
/// title, so the clone is those four: the pin copies the whole appearance and
/// the packets read the same four off it (`LLClientView.cs` 7524,
/// `ScenePresence.cs` 4571–4600).
pub(crate) fn look_appearance(look: &crate::avatars::AvatarLook) -> NpcAppearance {
    NpcAppearance {
        visual_params: look.visual_params.clone(),
        texture: look.texture.clone(),
        height: look.height,
        hover: look.hover,
    }
}

/// The NPC create input `CreateBotIn` 532–533 builds from a bot door: a drawn
/// agent id (the pin passes `UUID.Zero` at 444 and 486), the owner the door's
/// `owned` flag chose, an empty group title and a zero group id, the appearance
/// the resolution picked, and the start position the door was given.
pub(crate) fn npc_create_input(
    record_owner: Uuid,
    first_name: &str,
    last_name: &str,
    position: [f32; 3],
    sense_as_agent: bool,
    appearance: NpcAppearance,
) -> NpcCreate {
    NpcCreate {
        agent_id: None,
        first_name: first_name.to_string(),
        last_name: last_name.to_string(),
        position,
        owner: record_owner,
        sense_as_agent,
        group_title: String::new(),
        group_id: Uuid::nil(),
        appearance,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The counter reading every limit-counter test takes, so a process-global
    /// counter is read across the lock (`crate::parcels::limits_lock`).
    fn limit_hits(id: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"refuse\"}} ");
        for line in ferroan_diag::metrics().lines() {
            if let Some(rest) = line.strip_prefix(&prefix) {
                return rest.parse().expect("the counter is a number");
            }
        }
        0
    }

    /// `OutfitKey` 323–327 at the pin, recorded by the oracle's `outfit-key`
    /// scenarios: MD5 over the UTF-8 bytes of `owner:lowercased-name`, read as
    /// the UUID's bytes in order. The four literals are the pinned
    /// `Utils.MD5String` and `UUID.Parse` answering those inputs, not a
    /// transcription of the formula; the fourth is the non-ASCII one that
    /// settles the encoding as UTF-8 rather than ASCII or the system default.
    #[test]
    fn the_outfit_key_is_the_pins_md5_of_the_owner_and_the_lowered_name() {
        let owner = Uuid::parse_str("11111111-2222-3333-4444-555555555555").unwrap();
        assert_eq!(
            outfit_key(owner, "summer").to_string(),
            "8c012a5e-43ce-89b6-3deb-341ebf87993c"
        );
        // The fold is the pin's `ToLowerInvariant` (326), so the two spellings
        // of one name are one key.
        assert_eq!(
            outfit_key(owner, "SUMMER").to_string(),
            "8c012a5e-43ce-89b6-3deb-341ebf87993c"
        );
        let nil = Uuid::nil();
        assert_eq!(
            outfit_key(nil, "").to_string(),
            "e4db8471-b2b1-b952-d3fa-4930b0c3dc8d"
        );
        let accented = Uuid::parse_str("abcdefab-cdef-abcd-efef-0123456789ab").unwrap();
        assert_eq!(
            outfit_key(accented, "café").to_string(),
            "5850d7ec-21a2-e438-c4cf-e9ed0c958e95"
        );
    }

    /// The key carries the owner as well as the name (326): two owners and one
    /// name, and one owner and two names, are three different keys.
    #[test]
    fn the_outfit_key_carries_the_owner_and_the_name() {
        let first = Uuid::parse_str("11111111-2222-3333-4444-555555555555").unwrap();
        let second = Uuid::parse_str("abcdefab-cdef-abcd-efef-0123456789ab").unwrap();
        let a = outfit_key(first, "summer");
        assert_ne!(a, outfit_key(second, "summer"));
        assert_ne!(a, outfit_key(first, "winter"));
        assert_eq!(a, outfit_key(first, "Summer"));
    }

    /// The name fold is .NET's `ToLowerInvariant` (326), which Rust's
    /// `to_lowercase` matches on the ASCII names the pin's own tests use.
    #[test]
    fn the_outfit_name_fold_is_case_insensitive() {
        let owner = Uuid::nil();
        assert_eq!(outfit_key(owner, "Winter"), outfit_key(owner, "wInter"));
    }

    /// The fold is the pin's simple mapping and not Rust's full special casing,
    /// and two characters part them apart. Measured on .NET 10.0.114 against
    /// rustc 1.100.0 on 11 December 2026 and recorded by the oracle's
    /// `outfit-key` scenarios: U+0130, which the pin leaves alone and
    /// `to_lowercase` expands to U+0069 U+0307, and a final-position U+03A3,
    /// which the pin folds to U+03C3 and `to_lowercase` to U+03C2. Every
    /// `assert_ne!` here goes red if `dotnet_lower_invariant` goes back to
    /// `str::to_lowercase`, and the first two `assert_eq!` lines go red if it
    /// stops being a simple mapping at all.
    #[test]
    fn the_outfit_name_fold_is_the_pins_simple_mapping() {
        // What the two rules agree on, so a regression here is not a silent one.
        assert_eq!(dotnet_lower_invariant("SUMMER"), "summer");
        assert_eq!(dotnet_lower_invariant("café"), "café");
        // U+0130 survives the fold: its lowercase is two code points.
        assert_eq!(dotnet_lower_invariant("\u{130}"), "\u{130}");
        assert_ne!(dotnet_lower_invariant("\u{130}"), "\u{130}".to_lowercase());
        // No final-sigma context: a word-final capital sigma folds like any
        // other, where `to_lowercase` reads the preceding cased letter.
        assert_eq!(dotnet_lower_invariant("\u{391}\u{3A3}"), "\u{3b1}\u{3c3}");
        assert_ne!(
            dotnet_lower_invariant("\u{391}\u{3A3}"),
            "\u{391}\u{3A3}".to_lowercase()
        );
        // And the key follows the fold, which is what the two maps are keyed by.
        let owner = Uuid::nil();
        assert_eq!(
            outfit_key(owner, "\u{391}\u{3A3}"),
            outfit_key(owner, "\u{3b1}\u{3c3}")
        );
        assert_ne!(
            outfit_key(owner, "\u{391}\u{3A3}"),
            outfit_key(owner, "\u{3b1}\u{3c2}")
        );
        assert_ne!(outfit_key(owner, "\u{130}"), outfit_key(owner, "i"));
    }

    /// The store's read and write agree on the key, and a second save of the
    /// same name replaces the first (1612–1622, 497–504).
    #[test]
    fn the_store_reads_back_what_it_was_given() {
        let mut store = OutfitStore::new();
        let owner = Uuid::new_v4();
        assert!(store.appearance(owner, "winter").is_none());
        assert!(store.names(owner).is_empty());
        let first = NpcAppearance {
            visual_params: vec![1],
            texture: vec![2],
            height: 1.5,
            hover: 0.25,
        };
        assert!(
            store.store_outfit(owner, "Winter", first.clone()),
            "the name is inside the bound"
        );
        let second = NpcAppearance {
            visual_params: vec![9],
            texture: Vec::new(),
            height: 2.0,
            hover: 0.0,
        };
        assert!(
            store.store_outfit(owner, "winter", second.clone()),
            "the name is inside the bound"
        );
        // One entry, the later appearance, and the name stored once.
        assert_eq!(store.appearance(owner, "WINTER"), Some(&second));
        assert_eq!(store.names(owner), vec!["winter".to_string()]);
    }

    /// A different owner's entry is a different entry (497–504): the owner is
    /// the outer key.
    #[test]
    fn the_store_is_keyed_by_owner() {
        let mut store = OutfitStore::new();
        let owner = Uuid::new_v4();
        let other = Uuid::new_v4();
        let look = NpcAppearance {
            visual_params: vec![7],
            texture: Vec::new(),
            height: 0.0,
            hover: 0.0,
        };
        assert!(
            store.store_outfit(owner, "winter", look.clone()),
            "the name is inside the bound"
        );
        assert_eq!(store.appearance(owner, "winter"), Some(&look));
        assert!(store.appearance(other, "winter").is_none());
        assert!(store.names(other).is_empty());
    }

    /// `NPCModule.cs` 451–486's predicate as the remove door reads it: the
    /// NPC's own id, a zero caller, an unowned NPC and the owner pass; anybody
    /// else does not.
    #[test]
    fn the_remove_gate_matches_the_pins_permission_predicate() {
        let bot = Uuid::new_v4();
        let owner = Uuid::new_v4();
        let stranger = Uuid::new_v4();
        assert!(permits(bot, owner, Uuid::nil()));
        assert!(permits(bot, Uuid::nil(), stranger));
        assert!(permits(bot, owner, owner));
        assert!(permits(bot, owner, bot));
        assert!(!permits(bot, owner, stranger));
    }

    /// `BotManager.cs` 1782-1791's registration adds the creating script at
    /// most once. `Scene::create_bot` registers into a record it has just built,
    /// with an empty list, so the guard is this test's alone to exercise: the
    /// same script twice is one entry, a second script is a second entry, and an
    /// id the session does not hold registers nothing.
    #[test]
    fn the_path_registration_adds_a_script_at_most_once() {
        let mut session = BotSession::new();
        let bot = Uuid::new_v4();
        let first = Uuid::new_v4();
        let second = Uuid::new_v4();
        session.store(BotRecord {
            bot_id: bot,
            owner: Uuid::new_v4(),
            script_item: first,
            path_scripts: Vec::new(),
        });
        session.register_path_script(bot, first);
        session.register_path_script(bot, first);
        session.register_path_script(bot, second);
        let record = session.record(bot).expect("the record");
        assert_eq!(record.path_scripts, vec![first, second]);
        session.register_path_script(Uuid::new_v4(), first);
        assert_eq!(session.record_count(), 1, "an unknown id stores nothing");
    }

    /// The bound is charged before the name is folded or kept, and reports once
    /// per refusal (`region.bot-outfit-name-bytes`).
    #[test]
    fn an_outfit_name_past_the_bound_is_refused_and_reported() {
        let _lock = crate::parcels::limits_lock();
        let before = limit_hits(ferroan_diag::BOT_OUTFIT_NAME_BYTES);
        let wide = "x".repeat(OUTFIT_NAME_BYTES);
        assert!(outfit_name_within_bound(&wide, CREATE_ROUTE));
        assert_eq!(
            limit_hits(ferroan_diag::BOT_OUTFIT_NAME_BYTES),
            before,
            "a name inside the bound is silent"
        );
        let over = "x".repeat(OUTFIT_NAME_BYTES + 1);
        assert!(!outfit_name_within_bound(&over, CREATE_ROUTE));
        assert_eq!(
            limit_hits(ferroan_diag::BOT_OUTFIT_NAME_BYTES),
            before + 1,
            "the refusal reports once"
        );
        let mut store = OutfitStore::new();
        assert!(!store.store_outfit(Uuid::new_v4(), &over, empty_appearance()));
        assert_eq!(
            limit_hits(ferroan_diag::BOT_OUTFIT_NAME_BYTES),
            before + 2,
            "the write charges the same bound"
        );
    }
}
