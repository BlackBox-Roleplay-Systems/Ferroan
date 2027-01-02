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
//     (Q634 adds the navigation and follow state the same record carries:
//      `StopAllMovement`'s clears 329–343, `SetBotNavigationPoints`
//      620–647, `TeleportBot` 650–659, `HoldBot` 662–667,
//      `MoveToNextNavPoint` 672–741, the nav poll's arrival and wait passes
//      749–786 and the follow pass 811–821, `StartFollowingAvatar`
//      1082–1105, the follow distance constants 1107–1110,
//      `ReadFollowOptions` 1116–1142 and the arrival test 778–780)
//     (Q635 adds the wander, pause, speed and teleport-fallback state the same
//      record carries: `SpeedMultiplier` 68, `MovementPaused` 75, the wander
//      fields 92–99, the elapsed stamps `NavElapsedMs`/`NavLastPoll`
//      111–114, `StopAllMovement`'s `IsWandering` clear 339, the wander branch
//      of `MoveToNextNavPoint` 677–684 and the walk node's stamps 737–738, the
//      poll's pause skip 761, its elapsed stamps and teleport fallback
//      781–802 and its follow pass's pause filter 813, `PauseBotMovement`
//      1270–1278, `ResumeBotMovement` 1280–1298, `SetBotSpeed` 1300–1309,
//      `WanderWithin`'s option read 1324–1333 and `NewWanderPath`'s point pick
//      1341–1373; the doors themselves are the frame's, cited there)
//     (Q633 adds the two console commands `RegionLoaded` registers:
//      `RegisterConsoleCommands` 1821–1834, `HandleListPersistentBots`
//      1836–1867 and `HandleClearPersistentBots` 1869–1887, ported as the
//      three render functions beside the create door)
//     (Q638 adds the outfit writes the create's read belonged to and the tag set
//      the same record carries: `BotData.Tags` 67, `SaveBotOutfit` 1628–1650,
//      `RemoveOutfitFromDatabase` 1652–1664, `GetBotOutfitsByOwner` 1693–1702,
//      `AddTagToBot` 1708–1713, `RemoveTagFromBot` 1715–1720, `BotHasTag`
//      1722–1727, `GetBotTags` 1729–1734, `GetBotsWithTag` 1736–1754 and
//      `RemoveBotsWithTag` 1756–1776; the doors themselves are the frame's,
//      cited in `frame/scene_bot_outfits_tags.rs`)
//   Source/OpenSim.Region.Framework/Interfaces/IBotManager.cs
//     (the `IBotManager` surface 77–251, `TravelMode` 63–70, and Q634 adds
//      `BotMovementResult` 51–57)
//   Source/OpenSim.Region.OptionalModules/World/NPC/NPCModule.cs
//     (`CheckPermissions` 451–467 and its private overload 482–486, the
//      predicate the remove door's gate reads, and Q634 adds
//      `StopMoveToTarget` 274–292, the stop the movement doors run)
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
//! from the owner and the lower-cased outfit name (323–327). The pin's three
//! writes are `SaveOutfitToDatabase` 1594–1625, `SaveBotOutfit` 1628–1650 and
//! `RemoveOutfitFromDatabase` 1652–1664: Q515 gave the first its production
//! callers, the four `os*SaveAppearance` forms, and Q638 (P5.47c) ports the
//! other two, the listing `GetBotOutfitsByOwner` 1693–1702 reads and the tag set
//! [`BotRecord::tags`] (67) the five tag doors (1708–1776) read and write.
//!
//! Nothing here is persisted. The pin's `CreateBotIn` and `RemoveBot` contain
//! no persistence call either: the remove's one persistence statement
//! (`m_persistence?.OnBotRemoved`, 573) reaches a manager P5.45a builds, and
//! Ferroan's session holds no such manager yet.
//!
//! Q634 (P5.46) adds the navigation and follow half of the same record: the
//! waypoint state `SetBotNavigationPoints` (620–647) stores and the nav poll
//! (749–837) reads, the follow state `StartFollowingAvatar` (1082–1105) and
//! `ReadFollowOptions` (1116–1142) store, and the two enums the doors answer
//! with (`TravelMode`, `BotMovementResult`). The movement itself runs on the
//! frame's scene methods, which cite their pin lines there.
//!
//! Q635 (P5.46a) adds the wander, pause, speed and teleport-fallback fields of
//! the same record — [`BotRecord::speed_multiplier`],
//! [`BotRecord::movement_paused`], the five wander fields (94–99) and the
//! elapsed stamps (113–114) — and [`wander_settings`], the option read
//! `WanderWithin` (1324–1333) runs at its door. The doors themselves, the
//! wander point pick (`NewWanderPath` 1341–1373) and the poll's pause skip,
//! elapsed stamps and teleport fallback (761, 781–802) are the frame's scene
//! methods, which cite their pin lines there.
//!
//! Q639 (P5.47b) adds the collision registration half of the record:
//! [`BotRecord::collision_event_host`] (103) and
//! [`BotRecord::collision_bridge`] (125–126), with [`BotSession::store_collision_host`],
//! [`BotSession::clear_collision_host`], [`BotSession::subscribe_collision_bridge`],
//! [`BotSession::unsubscribe_collision_bridge`],
//! [`BotRecord::needs_collision_bridge`] and
//! [`BotSession::subscribe_needing_collision_bridges`] behind the two
//! registration doors (1801–1815), `UnsubscribeBotCollision` (864–870) and the
//! poll's lazy attach (823–836). The doors themselves are the frame's scene methods in
//! `frame/scene_bot_collision.rs`, which cite their pin lines there. The
//! remembered collider UUIDs the delivery keeps (133–134) and the path event
//! the record's list exists for are Q842b's and this row's event half, and
//! are not here.
//!
//! Q638 (P5.47c) adds the outfit writes the create's read belonged to and the
//! tag set the same record carries: [`OutfitStore::remove_outfit`] for
//! `RemoveOutfitFromDatabase` (1652–1664), [`BotRecord::tags`] (67) with the
//! two walks [`BotSession::with_tag`] and [`BotSession::with_tag_owned`] behind
//! `GetBotsWithTag` (1736–1754) and `RemoveBotsWithTag` (1756–1776), and the
//! three bounds the save and tag doors charge where the pin reads no cap. The
//! doors themselves — the save, the remove, the change and the six tag doors —
//! are the frame's scene methods in `frame/scene_bot_outfits_tags.rs`, which
//! cite their pin lines there; the listing door the five list scenarios ride is
//! Q631's and is not re-ported here. The recording that witnesses them is
//! `fixtures/npc/bot-outfits-tags.txt`.
//!
//! Every sequence the pin's three containers answer — the names map's, the tag
//! set's and `m_bots`'s — is recorded raw and matched here, not sorted, because
//! the order reaches a script: `LSLSystemAPI.cs` 18841 takes the first page of a
//! search from the listing, 19454 reads a tag at index zero and 19466 preserves
//! the bot-id walk. [`TagSet`] and [`SlotMap`] are the two containers that answer
//! it, and the slot rule between them was measured on the pinned runtime rather
//! than assumed; `docs/found/Q638.md` carries the measurement and the six
//! scenarios that witness it.

use std::collections::HashMap;

use md5::{Digest, Md5};
use uuid::Uuid;

use crate::bot_persistence::ActiveBot;
use crate::npc::{NpcAppearance, NpcCreate};

/// The route the bot create door reports its refusals under, beside the NPC
/// create's own (`crate::npc::CREATE_ROUTE`).
pub(crate) const CREATE_ROUTE: &str = "bot.create";

/// The route the two `os*SaveAppearance` doors report the same bound's refusals
/// under (Q515). They charge it before [`OutfitStore::store_outfit`] would,
/// because the store charges the same bound under [`CREATE_ROUTE`] and the
/// report a region carries is the first one it sees; the two names tell the
/// doors apart in the readout.
pub(crate) const SAVE_ROUTE: &str = "bot.save-appearance";

/// The route the save door Q638 adds reports the same bounds' refusals under,
/// beside the two above: the pin's `SaveBotOutfit` (`BotManager.cs` 1628–1650)
/// is a third writer of the two maps, and the three route names tell the doors
/// apart in the readout.
pub(crate) const BOT_SAVE_OUTFIT_ROUTE: &str = "bot.save-outfit";

/// The route the remove door Q638's review added the name bound to reports under
/// (Q638): the pin's `RemoveOutfitFromDatabase` (`BotManager.cs` 1652–1664) is
/// the second reader of the owner's entry and takes the same name, so it carries
/// the same bound under its own route name and the readout tells the three
/// outfit doors apart.
pub(crate) const BOT_REMOVE_OUTFIT_ROUTE: &str = "bot.remove-outfit";

/// The route the change door's name bound reports under (Q638): the pin's
/// `ChangeBotOutfit` (`BotManager.cs` 1666–1691) looks the name up and, on a
/// miss, builds its reason from it at 1684, so the bound covers both the lookup
/// key and the copy the miss reply enqueues.
pub(crate) const BOT_CHANGE_OUTFIT_ROUTE: &str = "bot.change-outfit";

/// The route the five tag doors report the two tag bounds' refusals under
/// (Q638): the pin's `AddTagToBot` (`BotManager.cs` 1708–1713),
/// `RemoveTagFromBot` (1715–1720), `BotHasTag` (1722–1727), `GetBotTags`
/// (1729–1734) and `GetBotsWithTag`/`RemoveBotsWithTag` (1736–1776) all read no
/// cap, and one route covers the class — the bound, not the door, is what the
/// readout reports.
pub(crate) const BOT_TAG_ROUTE: &str = "bot.tag";

/// Bytes one outfit name may carry at the bot create door and at the two
/// `os*SaveAppearance` doors (Q631 and Q515,
/// `region.bot-outfit-name-bytes`). The pin reads no cap: the name is folded
/// and hashed into the outfit key (326) and kept as a map key by the writes
/// P5.47c ports. 255 is the class the pin writes the strings beside it in —
/// `SendAgentDataUpdate` carries a resident's names through
/// `Util.StringToBytes256`, which truncates at 255 (`LLClientView.cs`
/// 3174–3178, `Util.cs` 2880–2883) — and the bound is charged before the name
/// is hashed or kept, as [`crate::npc::NAME_BYTES`] is at the NPC create.
pub(crate) const OUTFIT_NAME_BYTES: usize = 255;

/// Outfit entries one owner may hold in the store (Q515,
/// `region.bot-outfit-entries`). The name bound above bounds each entry's text
/// and not their number, and the pin reads no count cap at all:
/// `BotManager.cs` 1611-1622 inserts under the owner's entry for the folded key
/// with no test on how many it holds, so a script that varies the name — up to
/// [`OUTFIT_NAME_BYTES`] each — grows both maps and a copy of the owner's look
/// with every entry. 1024 is the class [`NAV_POINTS_CAP`] keeps, a hundred times
/// past any avatar's wardrobe, and it bounds the store at a number the pin's own
/// listing (`GetBotOutfitsByOwner` 1693-1702, which answers the owner's names as
/// a list) would still carry whole. Charged before the write, under
/// [`CREATE_ROUTE`] by the store and [`SAVE_ROUTE`] by the save doors, as the
/// name bound is.
pub(crate) const OUTFIT_ENTRIES_CAP: usize = 1024;

/// Bytes one stored outfit entry's copied look may carry at the two
/// `os*SaveAppearance` doors (Q515, `region.bot-outfit-appearance-bytes`).
/// Every entry owns a copy of the owner's look — `BotManager.cs` 1610 copies
/// the whole `AvatarAppearance` per entry and 1611-1622 keeps every copy — and
/// the entry bound above counts entries and not their bytes, so a script that
/// varies the name grows the store by the look's size with every entry and no
/// door ever charges it. The pin reads no cap on any of it. 1 MiB is the
/// measurement and the value the NPC create door's
/// [`crate::npc::APPEARANCE_BYTES`] keeps — the same the avatar service puts
/// on stored appearance rows — and the bound is charged on the copied look
/// before the write keeps another copy, under [`SAVE_ROUTE`].
pub(crate) const OUTFIT_APPEARANCE_BYTES: usize = 1024 * 1024;

/// Bytes one tag may carry at the tag doors (Q638, `region.bot-tag-bytes`). The
/// pin reads no cap: `BotManager.cs` 1708–1713 stores the tag the door was given
/// in the record's `HashSet<string>` (67) and nothing bounds its length, so a
/// script that varies the tag grows the set's text with every distinct one and
/// the two walks (1736–1776) read every tag every record holds. 255 is the class
/// [`OUTFIT_NAME_BYTES`] keeps — the pin writes the strings beside it through
/// `Util.StringToBytes256`, which truncates at 255 (`LLClientView.cs`
/// 3174–3178, `Util.cs` 2880–2883) — and the bound is charged before the set
/// keeps the tag, under [`BOT_TAG_ROUTE`].
pub(crate) const BOT_TAG_BYTES: usize = 255;

/// Tags one bot may hold (Q638, `region.bot-tags-per-bot`). The byte bound above
/// bounds each tag's text and not their number, and the pin reads no count cap
/// either: every distinct tag `AddTagToBot` (1708–1713) is given grows the
/// record's set. 1024 is the class [`OUTFIT_ENTRIES_CAP`] keeps — far past any
/// avatar's wardrobe — and it bounds the set at a number the pin's own listing
/// (`GetBotTags` 1729–1734) would still carry whole. Charged before the add
/// grows the set, under [`BOT_TAG_ROUTE`]; a re-add of a tag the set already
/// holds never refuses, as the pin's `HashSet.Add` answers the duplicate without
/// growth (1712).
pub(crate) const BOT_TAGS_PER_BOT: usize = 1024;

/// The pin's `HashSet<string>` (`BotData.Tags`, `BotManager.cs` 67), in the slot
/// order .NET enumerates it in, which is the order `GetBotTags` (1729–1734)
/// answers and the order `BotPersistenceManager.cs` 313 serialises into the
/// `tags` cell.
///
/// # The slot rule, and where it was measured
///
/// .NET's `HashSet<T>` and `Dictionary<TKey, TValue>` keep an array of slots and
/// enumerate it from index zero, yielding the live entries and skipping the
/// holes. A removal does not compact the array: the entry's slot goes empty and
/// its index is pushed onto a stack of freed slots, and the next add pops that
/// stack and takes the slot rather than appending. The stack is
/// last-in-first-out — .NET links each freed slot to the one freed before it
/// through the entry's own `next` field — so of two removals the more recent one
/// is the first to be filled. Adding a key the collection already holds replaces
/// its value in place and moves nothing, which is what `SaveBotOutfit` 1646 does
/// to a name it folds onto a key it already holds.
///
/// A growth does not reorder it either. .NET extends the slot array and rebuilds
/// its bucket columns by hash code, but the enumerator walks the slot array and
/// not the buckets, so the order stays the slot order across a growth.
///
/// All of it was measured on .NET 10.0 rather than read off the implementation,
/// over a throwaway probe of `Dictionary<string, string>` and `HashSet<string>`
/// whose `string` keys have per-process-randomised hash codes — so an order that
/// repeats across two processes is slot-driven and not hash-driven. The probe ran
/// nine cases per container, including the pair that decides last-in-first-out
/// against first-in-first-out: two adjacent removals then two adds answer
/// `[a, e, d]`, where a first-in-first-out free list, a `Vec::swap_remove` and an
/// insertion-ordered map all answer `[a, d, e]`. It held at every size from 2 to
/// 2048 for both containers, and the first add after a free took the freed slot
/// at n=3, 64 and 1024 with the adds that followed growing the table to 5128
/// entries and leaving `k1` and `k2` at indices 1 and 2. `docs/found/Q638.md`
/// carries the numbers; the probe itself is not committed. The durable witness is
/// `fixtures/npc/bot-outfits-tags.txt`, which `cargo xtask npc-oracle verify`
/// re-measures against the real pin on every run.
///
/// Two containers that look like this are not it. A `Vec` with `swap_remove`
/// moves the last entry into the freed slot and so reorders everything after it;
/// an `indexmap` appends and never reuses a freed slot. Both part company with
/// `fixtures/npc/bot-outfits-tags.txt` at `outfits-list-remove-then-add`,
/// `tag-remove-then-add` and `bots-list-position-after-removal`, where the new
/// entry lands where the removed one was, and both part company with
/// `outfits-list-two-raw` and `tag-get-raw`, where the answer is the order the
/// tags were added in and not an alphabetical one. Q638 records the raw
/// sequences because a script reads them by position: `LSLSystemAPI.cs` 19454
/// hands `GetBotTags`' list to a script element by element, and 19466 does the
/// same to `GetBotsWithTag`'s.
///
/// The set answers `Contains` (1726, 1748, 1767) through a key-to-slot index and
/// not through a walk of the slots, because `GetBotsWithTag` and
/// `RemoveBotsWithTag` (1736–1776) call it once per record and the record count
/// is unbounded ([`BotSession::bots`]).
#[derive(Clone, Debug, Default)]
pub struct TagSet {
    /// The slots, `None` where a removal freed one. Enumerated in index order.
    slots: Vec<Option<String>>,
    /// Tag to slot, so a `Contains` is a hash lookup and not a walk.
    index: HashMap<String, usize>,
    /// Freed slot indices, most recently freed first.
    free: Vec<usize>,
}

impl TagSet {
    /// An empty set, as a record's create leaves it: 541–547 stores no tags and
    /// the pin's `BotData` initialises `Tags` to an empty `HashSet` (67).
    pub fn new() -> Self {
        Self::default()
    }

    /// How many tags the set holds — `Tags.Count`, which the add door's count
    /// bound reads ([`tags_within_bound`]) and which the pin's persistence write
    /// tests against zero before serialising (314–315).
    pub fn len(&self) -> usize {
        self.index.len()
    }

    /// Whether the set holds no tags, which 314–315 answers as SQL NULL rather
    /// than as an empty JSON array.
    pub fn is_empty(&self) -> bool {
        self.index.is_empty()
    }

    /// `HashSet.Contains` (1726, 1748, 1767).
    pub fn contains(&self, tag: &str) -> bool {
        self.index.contains_key(tag)
    }

    /// `HashSet.Add` (1712): the slot a freed one gives, the next free slot when
    /// none has been, and false without growth for a tag the set already holds —
    /// the duplicate the fixture's `tag-add-duplicate` records and the reason
    /// the add door's count bound never refuses a re-add.
    ///
    /// The tag is cloned into the index because the index owns its key and the
    /// slot owns the other copy; one allocation of at most [`BOT_TAG_BYTES`] per
    /// add, on a door that has already copied the tag onto the frame thread.
    pub fn insert(&mut self, tag: String) -> bool {
        if self.index.contains_key(&tag) {
            return false;
        }
        let slot = match self.free.pop() {
            Some(slot) => slot,
            None => {
                self.slots.push(None);
                self.slots.len() - 1
            }
        };
        self.index.insert(tag.clone(), slot);
        self.slots[slot] = Some(tag);
        true
    }

    /// `HashSet.Remove` (1719): the slot goes onto the free stack and every entry
    /// after it keeps its index, which is what makes the next add land here and
    /// not at the end. A tag the set does not hold answers false, the same as one
    /// it does (`tag-remove-missing` records the door).
    pub fn remove(&mut self, tag: &str) -> bool {
        let Some(slot) = self.index.remove(tag) else {
            return false;
        };
        self.slots[slot] = None;
        self.free.push(slot);
        true
    }

    /// The tags in slot order — `Tags.ToList()` (1733), which
    /// `BotPersistenceManager.cs` 313 serialises and `botGetBotTags`
    /// (`LSLSystemAPI.cs` 19454) hands a script as it came.
    pub fn iter(&self) -> impl Iterator<Item = &String> {
        self.slots.iter().filter_map(|slot| slot.as_ref())
    }
}

/// The pin's `Dictionary<UUID, T>` over the bot session's records
/// (`m_bots`, 144) and over an owner's two outfit maps (145–151), in the slot
/// order [`TagSet`]'s doc measures: slots enumerated from index zero, a removal
/// freeing its slot onto a last-in-first-out stack the next add pops, a re-set of
/// a held key replaced in place, and a growth reordering nothing.
///
/// The key is the pin's `UUID` in all three places and [`Uuid`] is `Copy`, so
/// unlike [`TagSet`] this stores no clone: an insert moves the key into the slot
/// and the index takes the same value by copy.
#[derive(Clone, Debug)]
pub struct SlotMap<V> {
    /// The slots, `None` where a removal freed one. Enumerated in index order.
    slots: Vec<Option<(Uuid, V)>>,
    /// Key to slot, so a lookup is a hash step and not a walk of the slots.
    /// [`BotSession::bots`] is the one that needs it: an NPC door's delete does
    /// not retire a record, so the map grows without bound and the frame's
    /// navigation poll looks a record up by id every tick.
    index: HashMap<Uuid, usize>,
    /// Freed slot indices, most recently freed first.
    free: Vec<usize>,
}

impl<V> Default for SlotMap<V> {
    /// An empty map, as the pin initialises all three (144–151). Written by hand
    /// rather than derived: the derived impl would bound `V` by `Default`, which
    /// neither [`crate::npc::NpcAppearance`] nor [`BotRecord`] is, and an empty
    /// map holds no value to default.
    fn default() -> Self {
        Self {
            slots: Vec::new(),
            index: HashMap::new(),
            free: Vec::new(),
        }
    }
}

impl<V> SlotMap<V> {
    /// An empty map.
    pub fn new() -> Self {
        Self::default()
    }

    /// How many entries the map holds — `m_bots.Count` and the two maps' entry
    /// counts the fixture's `saved_entries` and `name_entries` verdicts read, and
    /// which the two outfit bounds read against their caps. Holes do not count.
    pub fn len(&self) -> usize {
        self.index.len()
    }

    /// Whether the map holds no entries.
    pub fn is_empty(&self) -> bool {
        self.index.is_empty()
    }

    /// `Dictionary.ContainsKey` — the remove door's permission gate and
    /// `IsBot` (576–580) read it.
    pub fn contains_key(&self, key: &Uuid) -> bool {
        self.index.contains_key(key)
    }

    /// `Dictionary.TryGetValue` (1659–1660), the save door's lookup and the
    /// frame's per-bot reads. `None` for a key the map does not hold and for a
    /// hole the index does not name, the second being an invariant no door can
    /// reach rather than a state to report.
    pub fn get(&self, key: &Uuid) -> Option<&V> {
        let slot = *self.index.get(key)?;
        self.slots[slot].as_ref().map(|(_, value)| value)
    }

    /// The entry for mutation, which the frame's navigation and follow doors
    /// (Q634) and the tag doors take.
    pub fn get_mut(&mut self, key: &Uuid) -> Option<&mut V> {
        let slot = *self.index.get(key)?;
        self.slots[slot].as_mut().map(|(_, value)| value)
    }

    /// `Dictionary`'s indexer: a key the map already holds has its value replaced
    /// in place and keeps its slot (1646's re-save, and the fold's last-written
    /// name), and a new key takes the most recently freed slot or the next free
    /// one. Answers the value a re-set displaced.
    pub fn insert(&mut self, key: Uuid, value: V) -> Option<V> {
        if let Some(slot) = self.index.get(&key).copied() {
            return self.slots[slot].replace((key, value)).map(|(_, held)| held);
        }
        let slot = match self.free.pop() {
            Some(slot) => slot,
            None => {
                self.slots.push(None);
                self.slots.len() - 1
            }
        };
        self.slots[slot] = Some((key, value));
        self.index.insert(key, slot);
        None
    }

    /// `Dictionary.Remove` (1660, 1662, 570): the slot goes onto the free stack
    /// and the entries after it keep their indices. Answers the value the entry
    /// held, which is what `RemoveBot`'s callers and the remove door read.
    pub fn remove(&mut self, key: &Uuid) -> Option<V> {
        let slot = self.index.remove(key)?;
        self.free.push(slot);
        self.slots[slot].take().map(|(_, value)| value)
    }

    /// The keys in slot order — `m_bots.Keys.ToList()` (601–605), which
    /// `GetAllBots()` answers and the empty tag's walk returns, and which
    /// `bots-list-position-after-removal` records after a `RemoveBot` (558–574)
    /// freed a slot a later `CreateBot` took.
    pub fn keys(&self) -> impl Iterator<Item = &Uuid> {
        self.slots
            .iter()
            .filter_map(|slot| slot.as_ref())
            .map(|(key, _)| key)
    }

    /// The entries from slot `from` onward, each as its index beside its key
    /// and its value, in index order — the resume form of [`Self::keys`], for a
    /// walk that changes the map between two of its steps and so cannot hold an
    /// iterator across them. A hole is skipped as [`Self::keys`] skips it, and a
    /// `from` at or past the last slot answers nothing, which is what makes the
    /// cursor of [`BotSession::next_needing_collision_bridge`] stop.
    pub fn entries_from(&self, from: usize) -> impl Iterator<Item = (usize, &Uuid, &V)> + '_ {
        (from..self.slots.len()).filter_map(move |index| {
            self.slots[index]
                .as_ref()
                .map(|(key, value)| (index, key, value))
        })
    }

    /// The values in slot order — `names.Values.ToList()` (1699), which
    /// `GetBotOutfitsByOwner` answers and `LSLSystemAPI.cs` 18841 pages by
    /// position.
    pub fn values(&self) -> impl Iterator<Item = &V> {
        self.slots
            .iter()
            .filter_map(|slot| slot.as_ref())
            .map(|(_, value)| value)
    }
}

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
///
/// A second caller shares the fold inside this crate: Q469's collision-filter
/// consult (`crate::collision_filter::filtered_out`), which Q928's detect array
/// now calls from production rather than from the test seam alone, runs both
/// sides of the pin's `InvariantCultureIgnoreCase` compare through it, the pin's
/// stored name having arrived lowercased from the LSL body's own
/// `ToLowerInvariant`.
pub(crate) fn dotnet_lower_invariant(raw: &str) -> String {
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
/// create stores them (541–547), the tag set Q638 adds (67), the navigation and
/// follow state Q634 adds (76–91, 108–121), and the wander, pause, speed and
/// teleport-fallback state Q635 adds (68, 75, 92–99, 111–114) and the four
/// profile fields Q637 adds (69–72) and the collision registration Q639 adds
/// (103, 125–126). The remembered collider state the same class carries beside
/// them (133–134) belongs to the bridge's delivery, Q842b's, and is not here.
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
    /// `BotData.Tags` (67): the tag set `AddTagToBot` (1708–1713) and
    /// `RemoveTagFromBot` (1715–1720) write and `BotHasTag` (1722–1727),
    /// `GetBotTags` (1729–1734), `GetBotsWithTag` (1736–1754) and
    /// `RemoveBotsWithTag` (1756–1776) read. The pin's is a `HashSet<string>`
    /// under per-record `lock`s (1712, 1719, 1726, 1733, 1746–1748, 1765–1767),
    /// and [`TagSet`] is that set's slot order: the tags come out in the order
    /// they were added, a removal frees its slot for the next add to take, and a
    /// tag is held at most once, as the pin's set holds it and the duplicate add
    /// answers without growth (1712). The two bounds the pin reads no cap for —
    /// [`BOT_TAG_BYTES`] and [`BOT_TAGS_PER_BOT`] — are charged at the add door,
    /// under [`BOT_TAG_ROUTE`].
    pub tags: TagSet,
    /// `BotData.PathEventScripts` (102): the scripts the `bot*` door registered
    /// for `bot_update` (427–429, 1782–1791), each at most once. The event
    /// itself is P5.47b; nothing reads this list until then.
    pub path_scripts: Vec<Uuid>,
    /// `BotData.CollisionEventHost` (103): the prim group a script registered
    /// the bot's collision events against (`BotRegisterForCollisionEvents`
    /// 1801–1807), or `None` for the pin's null. `BotRegisterForCollisionEvents`
    /// stores the group before it subscribes the bridge, so a host with no
    /// bridge is the state the poll's lazy attach (823–836) exists for, and
    /// `BotDeregisterFromCollisionEvents` (1809–1815) clears it without
    /// comparing the group it was given.
    ///
    /// The bridge itself is Q842b's: nothing reads this id until then, and the
    /// delivery the pin's `OnBotCollision` (876–976) runs off it — the host's
    /// script-event mask (883–884), the three phase gates, the remembered
    /// collider UUIDs (133–134) — is that row's.
    pub collision_event_host: Option<Uuid>,
    /// `BotData.CollisionPhysActor` and `CollisionHandler` (125–126): whether
    /// the bridge is attached. The pin keeps the two together — `Subscribe`
    /// (852–862) sets both or neither, `Unsubscribe` (864–870) clears both — so
    /// one flag carries the pair, and the actor's identity is the presence's
    /// `Body::has_actor` (`motion.rs` 995–997), Ferroan's stand-in for the pin's
    /// `sp?.PhysicsActor != null`, which is the whole of what the subscription
    /// gates on.
    pub collision_bridge: bool,
    /// `BotData.NavPoints` (76): the waypoint list `SetBotNavigationPoints`
    /// stores (628), or `None` for the pin's null — before the first set and
    /// after `StopAllMovement` (334) clears it.
    pub nav_points: Option<Vec<[f32; 3]>>,
    /// `BotData.NavModes` (77): the travel modes parallel to the waypoints
    /// (629). The pin keeps the list the door was given, which may be shorter
    /// than the points — the poll falls back to `Walk` past its end (706–708)
    /// — and may not be null, which the door's binding never passes; Ferroan
    /// holds an empty list for both cases.
    pub nav_modes: Vec<TravelMode>,
    /// `BotData.NavIndex` (78): the node the next move goes to, reset to 0 by
    /// `SetBotNavigationPoints` (631) and by the follow-indefinitely loop
    /// (690), and past the list's end when the path is done.
    pub nav_index: usize,
    /// `BotData.NavFollowIndefinitely` (80): `BOT_MOVEMENT_TYPE` option 0 at
    /// 1 (639–640) repeats the path from the first point instead of reporting
    /// the move complete (685–694).
    pub nav_follow_indefinitely: bool,
    /// `BotData.NavTeleportAfterMs` (81): `BOT_MOVEMENT_TELEPORT_AFTER`
    /// option 1 in seconds times 1000 (636, 641–642), the 60 s default (166)
    /// when the option is absent or not a number. Q635's teleport fallback
    /// reads it (784); the pin stores it here the same way.
    pub nav_teleport_after_ms: i64,
    /// `BotData.CurrentNavTarget` (108): the node the bot was last sent to,
    /// which the arrival test (778–780) measures against.
    pub current_nav_target: [f32; 3],
    /// `BotData.NavInFlight` (109): the bot is walking to `CurrentNavTarget`
    /// and the poll's arrival pass owns it (756, 775–790).
    pub nav_in_flight: bool,
    /// `BotData.NavNoFly` and `NavRunning` (110): how the bot was sent to
    /// `CurrentNavTarget`, which Q635's resume (1288–1295) sends again. The
    /// pin stores them with the move (734–735).
    pub nav_no_fly: bool,
    pub nav_running: bool,
    /// `BotData.NavWaiting` (119): a `Wait` node or the follow-indefinitely
    /// loop's hand-off holds the bot (662–667), and the poll's wait pass ends
    /// the hold at `NavWaitUntil` (763–773).
    pub nav_waiting: bool,
    /// `BotData.NavWaitUntil` (120): `Environment.TickCount64` plus the hold's
    /// milliseconds (664). Ferroan reads the same monotonic clock the frame's
    /// other deadlines do.
    pub nav_wait_until: i64,
    /// `BotData.IsFollowing` (82): the follow pass of the poll owns the bot
    /// (811–818).
    pub is_following: bool,
    /// `BotData.FollowTarget` (83): the avatar the bot follows, or the zero id
    /// after `StopAllMovement` (331).
    pub follow_target: Uuid,
    /// `BotData.FollowLost` (85): `BOT_MOVE_AVATAR_LOST` was raised and the
    /// avatar has not come back since. The raise itself is P5.47b's event; the
    /// flag the follow step reads and clears (1176–1181, 1216–1221) is here.
    pub follow_lost: bool,
    /// `BotData.FollowAllowRunning`, `FollowAllowFlying`, `FollowAllowJumping`
    /// and `FollowNeedsSight` (87): `ReadFollowOptions` (1116–1142) resolves
    /// them, the first three defaulting to yes and the last to no.
    pub follow_allow_running: bool,
    pub follow_allow_flying: bool,
    pub follow_allow_jumping: bool,
    pub follow_needs_sight: bool,
    /// `BotData.FollowOffset` (88): `BOT_FOLLOW_OFFSET` (4), added to the
    /// avatar's position before the clamp (1170–1176).
    pub follow_offset: [f32; 3],
    /// `BotData.FollowStartDistance`, `FollowStopDistance` and
    /// `FollowLostDistance` (89): the three metres `ReadFollowOptions`
    /// resolves (1107–1109, 1136–1139). The field initials are the pin's
    /// zeroes; only `StartFollowingAvatar` gives them meaning.
    pub follow_start_distance: f32,
    pub follow_stop_distance: f32,
    pub follow_lost_distance: f32,
    /// `BotData.FollowAtAvatar` (90): the bot stopped beside the avatar
    /// (Halcyon `m_toAvatar`), which swaps the stop distance for the start
    /// distance until the avatar draws away again (1183–1194).
    pub follow_at_avatar: bool,
    /// `BotData.FollowJumpAttempts` (91): Halcyon `NumberOfTimesJumpAttempted`,
    /// the counter the follow step's climb logic reads and writes (1196–1231).
    pub follow_jump_attempts: i32,
    // ── Q635 (P5.46a): wander, pause, speed and the teleport fallback ───────
    /// `BotData.SpeedMultiplier` (68): the speed `SetBotSpeed` (1304) stores
    /// beside the presence's `SpeedModifier` (1306). The field initial is the
    /// pin's 1.0. The record's copy is the pin's own: the move's speed reads
    /// the presence's field (`ScenePresence.cs` 3296), and nothing in the bot
    /// module reads the record's back.
    pub speed_multiplier: f32,
    /// `BotData.MovementPaused` (75): the pause flag `PauseBotMovement` (1274)
    /// sets and `ResumeBotMovement` (1284) clears, which the poll's skip (761)
    /// and the follow pass's filter (813) read. `StopAllMovement` (329–343)
    /// does not clear it: a pause survives a new navigation set, as the pin's
    /// does.
    pub movement_paused: bool,
    /// `BotData.IsWandering` (94): the wander door's flag (1319), which the
    /// waypoint list's end reads to pick a new point instead of reporting the
    /// path complete (677–684) and `StopAllMovement` clears (339).
    pub is_wandering: bool,
    /// `BotData.WanderOrigin` (95) and `BotData.WanderDistances` (96): the box
    /// `NewWanderPath` (1345–1347) picks each point from — the origin plus a
    /// uniform offset within the distances on X and Y.
    pub wander_origin: [f32; 3],
    pub wander_distances: [f32; 3],
    /// `BotData.WanderMode` (98): the travel mode to each wander point. The
    /// field initial is the pin's `Walk`, and the door's option read (1329–
    /// 1331) is its only other writer.
    pub wander_mode: TravelMode,
    /// `BotData.WanderWait` (99): the seconds to wait at each point, 0 by
    /// default (1328) and the door's option read (1332–1333) its only other
    /// writer. A non-zero wait appends the `Wait` node `NewWanderPath` (1363–
    /// 1366) stores after the point.
    pub wander_wait: f32,
    /// `BotData.NavElapsedMs` (113): the time spent moving toward
    /// `CurrentNavTarget` while not paused. A node start resets it to zero
    /// (737), each poll adds the time since the last one (782), and reaching
    /// `NavTeleportAfterMs` teleports the bot to the node it has not reached
    /// (784, 793–802).
    pub nav_elapsed_ms: i64,
    /// `BotData.NavLastPoll` (114): the clock reading the elapsed sum measures
    /// from (783). A node start stamps it (738) and a resume restarts the step
    /// clock with it (1291), which is what keeps the paused time out of the
    /// teleport count.
    pub nav_last_poll: i64,
    // ── Q637 (P5.47a): the four profile fields `SetBotProfile` writes ───────
    /// `BotData.AboutText` (69): the about text `SetBotProfile` (1547) stores
    /// when its argument is not null, the empty string otherwise (69). Nothing
    /// cuts it here. The pin's cut runs on the NPC's own copy
    /// (`NPCAvatar.cs` 101–111, kept as [`crate::npc::NpcRecord::profile_about`])
    /// and not on this field, so the two differ for a text past 255 code units
    /// and only this one survives the NPC's removal. `GetBotProfile` (1575)
    /// reads it and lets the NPC's value over it (1584) while the NPC exists.
    pub about_text: String,
    /// `BotData.Email` (70): the email `SetBotProfile` (1548) stores when its
    /// argument is not null. `INPC` carries no email field, so nothing overwrites
    /// it and `GetBotProfile` (1573) is its only reader.
    pub email: String,
    /// `BotData.ImageID` (71): the profile image `SetBotProfile` (1549) stores
    /// when its argument has a value, the zero id otherwise (71). As with the
    /// about text, `GetBotProfile` reads it (1576) and lets `npc.profileImage`
    /// over it (1585) while the NPC exists.
    pub image_id: Uuid,
    /// `BotData.ProfileURL` (72): the profile URL `SetBotProfile` (1550) stores
    /// when its argument is not null. `INPC` carries no profile-url field, so
    /// `GetBotProfile` (1574) is its only reader.
    pub profile_url: String,
}

impl BotRecord {
    /// A record the create stores (541–550): the three session fields the door
    /// gives, the empty tag set (67) and the empty path-event list, with the
    /// navigation, follow, wander,
    /// pause, speed, teleport-fallback and profile fields at the pin's field
    /// initials (68–72, 75–91, 94–99, 108–121, 113–114) — the four profile fields
    /// at the pin's three empty strings and zero id (69–72), the waypoint list at
    /// the pin's null, the mode list empty, the follow distances at the pin's
    /// zeroes, which only `StartFollowingAvatar`'s option read (1121) gives
    /// meaning to,
    /// the teleport-after at the 60 s default (81), the speed at the pin's 1.0
    /// (68) and the wander mode at the pin's `Walk` (98).
    pub(crate) fn new(bot_id: Uuid, owner: Uuid, script_item: Uuid) -> Self {
        Self {
            bot_id,
            owner,
            script_item,
            tags: TagSet::new(),
            path_scripts: Vec::new(),
            // The pin's two collision fields default to null (103, 125–126), so
            // a create registers no host and attaches no bridge.
            collision_event_host: None,
            collision_bridge: false,
            nav_points: None,
            nav_modes: Vec::new(),
            nav_index: 0,
            nav_follow_indefinitely: false,
            nav_teleport_after_ms: DEFAULT_TELEPORT_AFTER_MS,
            current_nav_target: [0.0; 3],
            nav_in_flight: false,
            nav_no_fly: false,
            nav_running: false,
            nav_waiting: false,
            nav_wait_until: 0,
            is_following: false,
            follow_target: Uuid::nil(),
            follow_lost: false,
            follow_allow_running: false,
            follow_allow_flying: false,
            follow_allow_jumping: false,
            follow_needs_sight: false,
            follow_offset: [0.0; 3],
            follow_start_distance: 0.0,
            follow_stop_distance: 0.0,
            follow_lost_distance: 0.0,
            follow_at_avatar: false,
            follow_jump_attempts: 0,
            speed_multiplier: 1.0,
            movement_paused: false,
            is_wandering: false,
            wander_origin: [0.0; 3],
            wander_distances: [0.0; 3],
            wander_mode: TravelMode::Walk,
            wander_wait: 0.0,
            nav_elapsed_ms: 0,
            nav_last_poll: 0,
            about_text: String::new(),
            email: String::new(),
            image_id: Uuid::nil(),
            profile_url: String::new(),
        }
    }

    /// The pin's lazy-attach predicate: the record holds a host and no bridge,
    /// which is 828's `foreach` test over `m_bots.Values` (`BotManager.cs` 830,
    /// inside the `lock (m_bots)` at 826) and the state
    /// `BotRegisterForCollisionEvents` (1801–1807) leaves when the bot had no
    /// physics actor at the door. `UnsubscribeBotCollision` (864–870) leaves the
    /// same state behind when a remove takes the bridge off and the record's host
    /// stands.
    ///
    /// It is written here, on the record, and not as a session lookup by id,
    /// because the poll's walk ([`BotSession::next_needing_collision_bridge`])
    /// reads it off the entry it is already holding: a lookup would take the map
    /// the walk came from and hash the key it came with, once per slot, at every
    /// 500 ms tick.
    pub(crate) fn needs_collision_bridge(&self) -> bool {
        self.collision_event_host.is_some() && !self.collision_bridge
    }
}

/// `IBotManager.cs` 63–70: the travel modes a waypoint carries, whose values
/// match the `BOT_TRAVELMODE_*` LSL constants. The pin's enum starts at 1; a
/// mode the enum does not name arrives as none of them and takes the walk
/// branch of `MoveToNextNavPoint` (710–740), as an unnamed mode does there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TravelMode {
    /// `BOT_TRAVELMODE_WALK`.
    Walk = 1,
    /// `BOT_TRAVELMODE_RUN`.
    Run = 2,
    /// `BOT_TRAVELMODE_FLY`.
    Fly = 3,
    /// `BOT_TRAVELMODE_TELEPORT`: the point is written onto the bot at once
    /// (650–659, 713–720).
    Teleport = 4,
    /// `BOT_TRAVELMODE_WAIT`: the bot stands for the point's X seconds
    /// (721–729).
    Wait = 5,
}

/// `IBotManager.cs` 51–57: the verdict `StartFollowingAvatar` (1082–1105)
/// answers with. `Error` is the pin's declaration and nothing on this pin
/// returns it; the Phlox door maps the other three to the LSL integers −1, −2
/// and 0 (`LSLSystemAPI.cs` 18999–19001), which is P4.G26.5's binding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BotMovementResult {
    /// `Success = 0`.
    Success = 0,
    /// `BotNotFound = -1`: the gate answered null (1086, 1089).
    BotNotFound = -1,
    /// `UserNotFound = -2`: the scene holds no presence under the target
    /// (1092).
    UserNotFound = -2,
    /// `Error = -3`: declared, never returned at this pin.
    Error = -3,
}

/// One value of the options dictionaries both movement doors take
/// (`Dictionary<int, object>`, 621 and 1083). The pin reads three types and
/// ignores every other (`type is int`, 639; `after is int || after is float`,
/// 641; `v is Vector3`, 1134): a value the binding cannot carry in one of the
/// three never reaches the door, as a string or key the pin's type tests skip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BotOptionValue {
    /// An `int` value.
    Int(i32),
    /// A `float` value.
    Float(f32),
    /// A `Vector3` value, which only `BOT_FOLLOW_OFFSET` (4) reads (1134).
    Vector([f32; 3]),
}

/// The options map, keyed the pin's `int` keys are. A .NET dictionary answers
/// `TryGetValue` on one key and `ReadFollowOptions` walks every pair writing
/// distinct fields (1126–1140), so no pair order is observable here: this map's
/// three readers — `read_nav_options`, `follow_settings` and `wander_settings` —
/// each pick a key or write a distinct field and none of them enumerates, so
/// Ferroan's sorted order cannot differ from the pin's slot order in anything a
/// caller can see. The pin's order is not contractual and is not free either;
/// [`TagSet`]'s doc measures it, and the sorting here is a choice over a map
/// nobody walks in order rather than a claim about the pin.
pub type BotOptions = std::collections::BTreeMap<i32, BotOptionValue>;

/// The door input of `SetBotNavigationPoints` (620–621): the waypoint list,
/// the travel modes parallel to it, and the options. The bound
/// [`nav_lists_within_bound`] charges both lists before any of it is kept.
#[derive(Clone, Debug)]
pub struct BotNavigation {
    /// `positions` (621): the waypoints, each a world position. A `Wait`
    /// point's seconds ride its X (723–727).
    pub points: Vec<[f32; 3]>,
    /// `travelModes` (621): the mode of each waypoint, read by index with a
    /// `Walk` fallback past the list's end (706–708).
    pub modes: Vec<TravelMode>,
    /// `options` (621): `BOT_MOVEMENT_TYPE` (0) and `BOT_MOVEMENT_TELEPORT_AFTER`
    /// (1), read at 637–643. The pin keeps the dictionary on the record (630)
    /// and nothing ever reads it back; Ferroan parses it at the door and keeps
    /// the two resolved fields, so no unbounded dictionary is retained.
    pub options: BotOptions,
}

/// `BotManager.cs` 162: the nav poll's interval in milliseconds. The pin runs
/// it on a `System.Timers.Timer` (190–193); the frame's tick stands in for
/// that clock as it does for every other driver (D6), and each pass fires at
/// the first tick past its deadline.
pub(crate) const NAV_POLL_INTERVAL_MS: u64 = 500;

/// `BotManager.cs` 163: `NAV_ARRIVAL_TOLERANCE`, metres, horizontal. The
/// arrival test (778–780) compares the squared horizontal distance against
/// its square, so a bot exactly this far out has arrived.
pub(crate) const NAV_ARRIVAL_TOLERANCE: f32 = 1.5;

/// `BotManager.cs` 166: `DEFAULT_TELEPORT_AFTER_MS`, the 60 s the pin's field
/// initial (81) and option 1's default (636) give. P5.46a's fallback reads it.
pub(crate) const DEFAULT_TELEPORT_AFTER_MS: i64 = 60_000;

/// `BotManager.cs` 1107–1110: the three follow distances' defaults
/// (Halcyon `AvatarFollowerDescription`) and the jump impulse `ScenePresenceAnimator`
/// gives an avatar's jump. Ferroan's walking stand-in has no actor to raise the
/// impulse on; Q981 wires the viewer's own `Jump(9.4f)`, which the animator
/// reports off a presence's movement animation, and the bot's is a different
/// call with no actor to write a latch onto — the divergence is in
/// docs/found/Q634.md.
pub(crate) const DEFAULT_STOP_FOLLOW_DISTANCE: f32 = 2.0;
pub(crate) const DEFAULT_START_FOLLOW_DISTANCE: f32 = 3.0;
pub(crate) const DEFAULT_LOST_AVATAR_DISTANCE: f32 = 1000.0;
pub(crate) const FOLLOW_JUMP_IMPULSE: f32 = 9.4;

/// Waypoints one navigation set may carry (Q634, `region.bot-nav-points`). The
/// pin reads no cap: 628 keeps the list as given and the poll walks it. The
/// bound is far past any patrolled route and also bounds the teleport chain's
/// recursion (713–720) at the same number.
pub(crate) const NAV_POINTS_CAP: usize = 1024;

/// The route the navigation door reports its bound under, beside the create
/// door's ([`CREATE_ROUTE`]).
pub(crate) const NAV_ROUTE: &str = "bot.navigation";

/// Charge the waypoint bound before any of the two lists is kept (Q634,
/// `region.bot-nav-points`): the pin reads no cap (628–629 keep both lists as
/// given), and the travel-mode list is charged against the same id because it
/// rides the same script input and the pin indexes it only while the index
/// stays below the waypoint count (706–708). Past the cap the door refuses the
/// whole set, leaving the record as it was, and reports the length that
/// breached — the waypoint list first, as its argument order runs.
pub(crate) fn nav_lists_within_bound(points: usize, modes: usize, route: &str) -> bool {
    for observed in [points, modes] {
        if observed > NAV_POINTS_CAP {
            ferroan_diag::refuse(
                ferroan_diag::BOT_NAV_POINTS,
                ferroan_diag::Kind::Hard,
                NAV_POINTS_CAP as u64,
                observed as u64,
                route,
            );
            return false;
        }
    }
    true
}

/// `BotManager.cs` 778–780's arrival test: the squared horizontal distance to
/// the node against the tolerance's square. The vertical offset never counts —
/// a bot 10 m above its node with no horizontal offset has arrived — and the
/// test is `<=`, so exactly 1.5 m out has arrived.
pub(crate) fn arrived_horizontal(dx: f32, dy: f32) -> bool {
    dx * dx + dy * dy <= NAV_ARRIVAL_TOLERANCE * NAV_ARRIVAL_TOLERANCE
}

/// The navigation options `SetBotNavigationPoints` resolves (633–643):
/// `BOT_MOVEMENT_TYPE` (0) at the integer 1 repeats the path, and
/// `BOT_MOVEMENT_TELEPORT_AFTER` (1) at an integer or float is the seconds
/// before an unreached point teleports, times 1000 as the pin forms it
/// (`(long)(Convert.ToSingle(after) * 1000f)`, 642) — a cast that saturates
/// past the range (MaxValue, MinValue) and answers zero for a NaN, what
/// Rust's `as` answers identically; the `nav-options` fixture stages record
/// the pin's whole answers (.NET 10, x64, 2026-12-14, docs/found/Q634.md).
/// An option that is neither type — and one the map does not hold — leaves
/// the field at its default, as the pin's `TryGetValue` and type tests do.
pub(crate) fn read_nav_options(options: &BotOptions) -> (bool, i64) {
    let follow_indefinitely = matches!(options.get(&0), Some(BotOptionValue::Int(1)));
    let teleport_after_ms = match options.get(&1) {
        Some(BotOptionValue::Int(seconds)) => (*seconds as f32 * 1000.0_f32) as i64,
        Some(BotOptionValue::Float(seconds)) => (*seconds * 1000.0_f32) as i64,
        _ => DEFAULT_TELEPORT_AFTER_MS,
    };
    (follow_indefinitely, teleport_after_ms)
}

/// The follow options `ReadFollowOptions` (1116–1142) resolves: the three
/// allowances and the sight requirement at the integer 1 (keys 1, 2, 3 and 5),
/// the offset at a `Vector3` (key 4), and the three distances at an integer or
/// float through `Convert.ToSingle` (keys 6, 7 and 8). The allowances default
/// to yes and the sight requirement to no (1121–1125); a key the pin's switch
/// does not name is skipped, and a named key whose value is the wrong type is
/// skipped by the `if (v is …)` guards (1128–1139).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FollowSettings {
    pub allow_running: bool,
    pub allow_flying: bool,
    pub allow_jumping: bool,
    pub needs_sight: bool,
    pub offset: [f32; 3],
    pub start_distance: f32,
    pub stop_distance: f32,
    pub lost_distance: f32,
}

impl FollowSettings {
    /// The defaults of 1121–1125, which the option read starts from.
    fn defaults() -> Self {
        Self {
            allow_running: true,
            allow_flying: true,
            allow_jumping: true,
            needs_sight: false,
            offset: [0.0; 3],
            start_distance: DEFAULT_START_FOLLOW_DISTANCE,
            stop_distance: DEFAULT_STOP_FOLLOW_DISTANCE,
            lost_distance: DEFAULT_LOST_AVATAR_DISTANCE,
        }
    }
}

/// `ReadFollowOptions`' walk (1126–1140): every pair in turn, each key
/// writing its own field past the type guard, so the sorted walk answers
/// the same settings as the pin's dictionary order whatever that order is —
/// [`BotOptions`] names why no reader of this map can observe one. A free
/// function because `BotOptions` is the standard map's alias and the orphan
/// rule carries no inherent impl for it.
pub(crate) fn follow_settings(options: &BotOptions) -> FollowSettings {
    let mut settings = FollowSettings::defaults();
    for (key, value) in options {
        let number = matches!(value, BotOptionValue::Int(_) | BotOptionValue::Float(_));
        match key {
            1 => {
                if let BotOptionValue::Int(run) = value {
                    settings.allow_running = *run == 1;
                }
            }
            2 => {
                if let BotOptionValue::Int(fly) = value {
                    settings.allow_flying = *fly == 1;
                }
            }
            3 => {
                if let BotOptionValue::Int(jump) = value {
                    settings.allow_jumping = *jump == 1;
                }
            }
            4 => {
                if let BotOptionValue::Vector(offset) = value {
                    settings.offset = *offset;
                }
            }
            5 => {
                if let BotOptionValue::Int(sight) = value {
                    settings.needs_sight = *sight == 1;
                }
            }
            6..=8 if number => {
                let metres = match value {
                    BotOptionValue::Int(one) => *one as f32,
                    BotOptionValue::Float(one) => *one,
                    BotOptionValue::Vector(_) => 0.0,
                };
                match key {
                    6 => settings.start_distance = metres,
                    7 => settings.stop_distance = metres,
                    _ => settings.lost_distance = metres,
                }
            }
            _ => {}
        }
    }
    settings
}

/// The wander options `WanderWithin` resolves (`BotManager.cs` 1324–1333):
/// `BOT_WANDER_MOVEMENT_TYPE` (1) at an integer from `TravelMode.Walk` (1)
/// through `TravelMode.Teleport` (4) is the travel mode to each point — the
/// range test (1330) excludes the `Wait` mode (5), which is not a mode a point
/// can be travelled in — and `BOT_WANDER_TIME_BETWEEN_NODES` (2) at an integer
/// or float is the seconds to wait at each point, through `Convert.ToSingle`
/// (1333), the same widening the follow distances read (1136–1139). Both start
/// at the pin's defaults (1327–1328), `Walk` and 0, and a key the pin's type
/// tests skip — a float mode, a string wait, a key the map does not hold —
/// leaves the default, as the navigation and follow reads do.
///
/// The pin keeps the dictionary on the record (1322) and nothing reads it
/// back, as with the navigation and follow options; Ferroan resolves the two
/// fields at the door and drops the map (docs/found/Q634.md's retention
/// finding carries this one). One divergence the typed map cannot carry: the
/// pin dereferences a null dictionary here (1329's `TryGetValue` has no null
/// guard, unlike `SetBotNavigationPoints`'s at 637), so a null options
/// argument throws; Ferroan's door carries a map that cannot be null and the
/// throw has no counterpart (docs/found/Q635.md).
pub(crate) fn wander_settings(options: &BotOptions) -> (TravelMode, f32) {
    let mut mode = TravelMode::Walk;
    let mut wait = 0.0_f32;
    // 1329–1331: the mode, an integer in the enum's Walk-through-Teleport
    // range only. The range is the enum's own discriminants (1330's casts of
    // `TravelMode.Walk` and `TravelMode.Teleport`), so the comparison is
    // against the values, not the names.
    if let Some(BotOptionValue::Int(value)) = options.get(&1)
        && (1..=4).contains(value)
    {
        mode = match *value {
            2 => TravelMode::Run,
            3 => TravelMode::Fly,
            4 => TravelMode::Teleport,
            _ => TravelMode::Walk,
        };
    }
    // 1332–1333: the wait, an integer or float through `Convert.ToSingle`. An
    // integer widens with the runtime's round-to-nearest, which Rust's `as f32`
    // answers the same; a float is itself. A `Vector3` value fails the pin's
    // type test and leaves the default, so it is not read here either.
    if let Some(BotOptionValue::Int(seconds)) = options.get(&2) {
        wait = *seconds as f32;
    } else if let Some(BotOptionValue::Float(seconds)) = options.get(&2) {
        wait = *seconds;
    }
    (mode, wait)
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
    /// The inner map is a [`SlotMap`] for the symmetry with the names map beside
    /// it and not because anything reads it in order — the listing door (1698–99)
    /// reads the names map alone — but because the pin's two are the same type
    /// and the save writes them together (1639–1647).
    appearances: HashMap<Uuid, SlotMap<NpcAppearance>>,
    /// `m_outfitNames` (149–151): the name the save was given, by outfit key.
    /// The inner map's slot order is the one `GetBotOutfitsByOwner` answers.
    names: HashMap<Uuid, SlotMap<String>>,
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
    /// the order the pin's own dictionary gave them — `names.Values.ToList()`
    /// (1699) over a `Dictionary<UUID, string>` (150–151), which enumerates in
    /// slot order as [`TagSet`]'s doc measures. Not sorted: a script pages a
    /// search result by position (`LSLSystemAPI.cs` 18841–18848), so position
    /// zero is the answer the viewer sees, and `outfits-list-two-raw`,
    /// `outfits-list-fold-replace` and `outfits-list-remove-then-add` are the
    /// three scenarios that record the order the pin gives.
    pub fn names(&self, owner: Uuid) -> Vec<String> {
        match self.names.get(&owner) {
            Some(entries) => entries.values().cloned().collect(),
            None => Vec::new(),
        }
    }

    /// `BotManager.cs` 1652–1664's write: `RemoveOutfitFromDatabase` drops the
    /// key from both maps under the owner's entry. The pin's one `lock` block
    /// (1657–1663) holds **two sibling guards** — the saved map's
    /// `TryGetValue` (1659–1660) and the names map's (1661–1662) — and the
    /// second runs whether or not the first found anything, so this writes the
    /// two removals the same way, and a name the store does not hold answers the
    /// same (`remove-outfit-unknown-name` records it). The owner's outer entry
    /// stays, empty or not, as the pin's does: the door removes keys and not
    /// entries, and `save-outfit-after-remove` then reads the entry a `RemoveBot`
    /// (558–574, which touches the maps not at all) left behind.
    pub fn remove_outfit(&mut self, owner: Uuid, outfit_name: &str) {
        let key = outfit_key(owner, outfit_name);
        if let Some(outfits) = self.appearances.get_mut(&owner) {
            outfits.remove(&key);
        }
        if let Some(names) = self.names.get_mut(&owner) {
            names.remove(&key);
        }
    }

    /// The write P5.47c's `SaveOutfitToDatabase` (1594–1625) and
    /// `SaveBotOutfit` (1628–1650) make: the appearance and the name under the
    /// owner's entry for the key, replacing either an earlier save of the same
    /// name. Both maps are written together, as the pin's two `lock` blocks are
    /// (1612–1622, 1639–1647).
    ///
    /// Q631 ported no caller: the writes were P5.47c's, and until Q515 the
    /// create's outfit branch was reachable only from a test. Q515's
    /// `save_outfit` is the first production caller, reached through the pin's
    /// `SaveOutfitToDatabase` (1594-1625) by the four `os*SaveAppearance` forms,
    /// and it charges the bounds themselves under [`SAVE_ROUTE`] before this runs
    /// so the report names the door that hit it. The answer is whether the entry
    /// was stored, the shape the pin's `out reason` gives; both bounds are the
    /// ones the create door charges and reports under [`CREATE_ROUTE`].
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
        if !self.outfit_entries_within_bound(owner, key, CREATE_ROUTE) {
            return false;
        }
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

    /// Whether `owner` may take one more entry (Q515,
    /// `region.bot-outfit-entries`). An owner already holding `key` is replacing
    /// an entry and not adding one, so the cap never refuses a re-save under a
    /// name the store already holds — which is the fold's own shape, two names
    /// differing only in case being one entry. The count reported is the entries
    /// held, as [`NAV_POINTS_CAP`]'s refusal reports the length that breached.
    pub(crate) fn outfit_entries_within_bound(&self, owner: Uuid, key: Uuid, route: &str) -> bool {
        let entries = self.appearances.get(&owner);
        let held = entries.is_some_and(|map| map.contains_key(&key));
        let count = entries.map_or(0, |map| map.len());
        if !held && count >= OUTFIT_ENTRIES_CAP {
            ferroan_diag::refuse(
                ferroan_diag::BOT_OUTFIT_ENTRIES,
                ferroan_diag::Kind::Hard,
                OUTFIT_ENTRIES_CAP as u64,
                count as u64,
                route,
            );
            return false;
        }
        true
    }

    /// Whether the owner has an entry in the saved map at all (Q638) — the pin's
    /// `m_savedOutfits.ContainsKey(ownerKey)` shape the save door's
    /// `owner_has_store` verdicts read. An emptied entry still answers true, as
    /// the pin's remove (1657–1663) leaves the outer entry behind.
    #[cfg(test)]
    pub(crate) fn has_owner_store(&self, owner: Uuid) -> bool {
        self.appearances.contains_key(&owner)
    }

    /// How many entries the owner holds in the saved map (Q638), 0 for no entry
    /// — the fixture's `saved_entries` verdicts.
    #[cfg(test)]
    pub(crate) fn saved_entries(&self, owner: Uuid) -> usize {
        self.appearances.get(&owner).map_or(0, |map| map.len())
    }

    /// How many entries the owner holds in the names map (Q638), 0 for no entry
    /// — the fixture's `name_entries` verdicts.
    #[cfg(test)]
    pub(crate) fn name_entries(&self, owner: Uuid) -> usize {
        self.names.get(&owner).map_or(0, |map| map.len())
    }

    /// Whether the names map holds this owner's entry for the key (Q638) — the
    /// pin's `OutfitMapHas(m_outfitNames, owner, key)` the save door's
    /// `names_has_the_key` verdict and the remove's `names_lost_the_key` read.
    /// The [`Self::names`] list cannot witness it: the list answers values in
    /// slot order, and the verdict asks about the key, so a port that wrote the
    /// name under another key would answer the list and fail here.
    #[cfg(test)]
    pub(crate) fn name_has(&self, owner: Uuid, key: Uuid) -> bool {
        self.names
            .get(&owner)
            .is_some_and(|map| map.contains_key(&key))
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
    ///
    /// A [`SlotMap`] rather than a [`HashMap`], because the pin's `m_bots` is a
    /// `Dictionary<UUID, BotData>` (144) and `GetAllBots()` (601–605) answers
    /// `Keys.ToList()` in slot order — the order `bots-list-position-after-removal`
    /// records after a `RemoveBot` (558–574) freed a slot a later `CreateBot`
    /// took. The index the map keeps beside its slots is what the unbounded count
    /// above makes necessary: the frame's navigation poll looks a record up by id
    /// every tick, and a walk of the slots for that would make every tick's cost
    /// the region's bot count. A removal frees a slot and shortens nothing, which
    /// is the pin's behaviour and the standard map's alike: measured on .NET
    /// 10.0.15 a `Dictionary<string, string>` and a `HashSet<string>` each hold
    /// 1931 entries after 1024 adds and still 1931 with every one of them removed
    /// and one added back, and measured on rustc 1.100.0 a `HashMap<u32, u32>`
    /// holds 1792 buckets after 1024 inserts and still 1792 after all 1024 are
    /// removed. Neither figure is re-measured by a committed command: what
    /// `cargo xtask npc-oracle verify` re-measures against the pin on every run
    /// is the order claim above, and these two, taken on 28 December 2026 from a
    /// probe that is not committed, are context for the choice and not a gate —
    /// a reviewer who wants them re-runs the same adds and removals over the two
    /// containers named. The churn therefore costs holes and not growth — a
    /// `RemoveBot` frees its slot for the next create to take, so the array sits
    /// at the peak the region reached rather than growing with the churn through
    /// it — and at 1024 live entries this map walks 1024 slots where the pin's
    /// container holds 1931 and a `HashMap`'s bucket array holds 1792.
    bots: SlotMap<BotRecord>,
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

    /// The record for mutation, for the frame's navigation and follow doors
    /// (Q634). The pin's `GetBot` (267–274) answers the session's own entry
    /// under its `lock (m_bots)`, which is the frame thread's own turn here.
    pub(crate) fn record_mut(&mut self, bot: Uuid) -> Option<&mut BotRecord> {
        self.bots.get_mut(&bot)
    }

    /// The ids the session holds, as a snapshot, in the dictionary's slot order
    /// — `m_bots.Keys.ToList()` (601–605). The pin's nav poll builds its
    /// in-flight and following lists under the lock (751–757, 810–814) and
    /// works them outside it; the frame is one thread, so the snapshot is the
    /// same list and a bot another bot's pass just changed is answered by its
    /// own state when its turn comes, as it is at the pin.
    pub(crate) fn ids(&self) -> Vec<Uuid> {
        self.bots.keys().copied().collect()
    }

    /// `BotManager.cs` 1736–1754's walk: the bots whose record holds this tag, as
    /// a snapshot in the dictionary's slot order. The walk is 1742–1752's
    /// `foreach (var kvp in m_bots)`, which enumerates the dictionary and not any
    /// order over ids, so the answer carries the records in the order they were
    /// created with a freed slot reused by the next create —
    /// `bots-list-position-after-removal` records that, and
    /// `LSLSystemAPI.cs` 19466 hands the list to a script element by element.
    /// The empty tag is the pin's (1740): `GetAllBots()`, every record — the
    /// comment at 1738–1739 gives the reason, and `tag-bots-with-empty-tag`
    /// records the branch when no record carries "" and when one does. A
    /// non-empty tag is the literal `Tags.Contains(tag)` (1748), which the empty
    /// string also reaches when a record does hold it.
    pub(crate) fn with_tag(&self, tag: &str) -> Vec<Uuid> {
        if tag.is_empty() {
            return self.bots.keys().copied().collect();
        }
        self.bots
            .values()
            .filter(|record| record.tags.contains(tag))
            .map(|record| record.bot_id)
            .collect()
    }

    /// `BotManager.cs` 1756–1776's walk: the bots the owner's remove pass takes —
    /// the records whose `OwnerID` equals the door's (1763) **and** whose tags
    /// hold the literal tag (1767). The empty-tag branch `GetBotsWithTag` runs
    /// (1740) is not here: the remove's literal `Contains` has no "every bot"
    /// form, and `tag-remove-bots-with-empty-tag` records the difference — a
    /// record holding "" is taken, the others are not. The ids come back in the
    /// dictionary's slot order, for the reason [`Self::with_tag`] gives, and the
    /// door removes them in that order, each through `RemoveBot` (558–574, called
    /// at 1774–1775) — the whole list is collected before the first remove runs
    /// (1758–1772), so no removal frees a slot another removal's position depends
    /// on.
    pub(crate) fn with_tag_owned(&self, tag: &str, owner: Uuid) -> Vec<Uuid> {
        self.bots
            .values()
            .filter(|record| record.owner == owner && record.tags.contains(tag))
            .map(|record| record.bot_id)
            .collect()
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

    /// `BotManager.cs` 569–570: drop the record the remove took, and answer the
    /// entry it took. The pin's dictionary removal answers the entry and the
    /// oracle reads the `removed_` block of `CollisionState` off the `BotData`
    /// reference it holds past 570, so the value this hands back is the
    /// counterpart of that reference: the session holds nothing to read once
    /// the record goes. `None` is an id the remove's gate let through and the
    /// session did not hold.
    pub(crate) fn drop_bot(&mut self, bot: Uuid) -> Option<BotRecord> {
        self.bots.remove(&bot)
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

    /// `BotManager.cs` 1801–1807's host write, from the collision door: the
    /// group is stored as given, a second registration replacing the first, and
    /// the door then runs [`Self::subscribe_collision_bridge`]. The pin's
    /// `GetBotWithPermission` gate (267–282) has run by the time this is
    /// reached, so the answer is only whether the record was there — the same
    /// split [`Self::register_path_script`] takes.
    pub(crate) fn store_collision_host(&mut self, bot: Uuid, host: Uuid) -> bool {
        match self.bots.get_mut(&bot) {
            Some(record) => {
                record.collision_event_host = Some(host);
                true
            }
            None => false,
        }
    }

    /// `BotManager.cs` 1809–1815's host clear, from the collision door. The pin
    /// does not compare the group the door was given against the stored one, so
    /// this clears whatever host the record holds.
    pub(crate) fn clear_collision_host(&mut self, bot: Uuid) -> bool {
        match self.bots.get_mut(&bot) {
            Some(record) => {
                record.collision_event_host = None;
                true
            }
            None => false,
        }
    }

    /// `BotManager.cs` 852–862's subscription. The pin has two guards, in their
    /// order: an attached bridge answers without a second write (854), and a
    /// seat with no physics actor leaves the bridge unattached for the poll's
    /// lazy attach (823–836) to retry — 855–857, which also covers a seat that
    /// is not there at all.
    ///
    /// `physical` is the pin's `sp?.PhysicsActor != null` — Ferroan's
    /// `Body::has_actor` (`motion.rs` 995–997) stand-in for it, which the
    /// caller reads off the presence, the session holding no seat of its own.
    /// A record the session does not hold answers nothing, which the pin's
    /// `GetBot` (267–274) answers null for, one door earlier.
    ///
    /// The answer is whether the bridge is attached after the call, which is
    /// the pin's `data.CollisionHandler != null`. The attachment itself is
    /// Q842b's: the pin's `pa.OnCollisionUpdate += data.CollisionHandler`
    /// reaches an event Ferroan's stand-in actor does not carry, so what this
    /// writes is the state the bridge will subscribe through.
    pub(crate) fn subscribe_collision_bridge(&mut self, bot: Uuid, physical: bool) -> bool {
        let Some(record) = self.bots.get_mut(&bot) else {
            return false;
        };
        if record.collision_bridge {
            return true;
        }
        if !physical {
            return false;
        }
        record.collision_bridge = true;
        true
    }

    /// `BotManager.cs` 864–870's dissubscription: the handler comes off the
    /// actor and both fields go null. A record that is not there answers nothing,
    /// as the pin's `UnsubscribeBotCollision` leaves its two null fields alone.
    pub(crate) fn unsubscribe_collision_bridge(&mut self, bot: Uuid) {
        if let Some(record) = self.bots.get_mut(&bot) {
            record.collision_bridge = false;
        }
    }

    /// The next record that holds a host and no bridge, at or after slot `from`,
    /// answered as its slot index beside its id — the pin's collect
    /// (`BotManager.cs` 825–833) one record at a time.
    ///
    /// The pin builds the whole list under the `lock (m_bots)` (826–833) and
    /// subscribes it outside (834–836): 825 starts it `null`, 828's `foreach`
    /// over `m_bots.Values` tests each record at 830 and 831's `??=` allocates
    /// on the first eligible one. What that list holds is therefore the eligible
    /// records and not the region's live bots, and the eligible count is the
    /// **retained** count's: `NPCModule.DeleteNPC` (417–449) removes the NPC and
    /// its presence and touches `m_bots` not at all, so a bot deleted through
    /// the NPC door keeps its record with its host standing and its bridge
    /// taken down by `RemoveBot`'s 564 unsubscribe or never attached, and every
    /// cycle the region makes adds one more to the list every tick allocates.
    /// The map grows without bound the same way (`bots`'s own note,
    /// [found/Q631.md](../../../docs/found/Q631.md) and TB342) and that is a
    /// storage finding this does not settle; what this settles is that the poll
    /// no longer copies the eligible records into a list of their own to walk
    /// them a second time.
    ///
    /// So the answer is one record and the caller resumes at the slot after the
    /// one it was given, which keeps 828's order — the dictionary's slot order,
    /// holes and all — and visits every eligible record, a record the
    /// subscription leaves unattached included. The predicate is
    /// [`BotRecord::needs_collision_bridge`] read off the entry the walk is
    /// holding and not a second copy of 830's two fields, and not a lookup by id
    /// either: the walk has the record already.
    pub(crate) fn next_needing_collision_bridge(&self, from: usize) -> Option<(usize, Uuid)> {
        self.bots
            .entries_from(from)
            .find(|(_, _, record)| record.needs_collision_bridge())
            .map(|(index, bot, _)| (index, *bot))
    }

    /// `BotManager.cs` 823–836's lazy attach as one walk over the frame-owned
    /// records: every record that holds a host and no bridge is visited in slot
    /// order and subscribed through [`Self::subscribe_collision_bridge`], with
    /// `physical` answering the pin's `sp?.PhysicsActor != null` (855–857) for
    /// the record.
    ///
    /// The pin's two passes are 826–833's collect under the lock and 834–836's
    /// subscribe outside it, the lock's purpose being that a subscription which
    /// reaches the module cannot re-enter the walk. The frame thread holds the
    /// session for the whole poll, so nothing can re-enter here and one walk
    /// keeps the pin's order and its per-record result. The resume is at the
    /// slot **after** the one subscribed, before the subscription runs, so a
    /// record the subscription refuses — 857's null actor — is visited again by
    /// the next poll and never twice by this one, and no walk can lose its place
    /// if a subscription ever did change the map.
    pub(crate) fn subscribe_needing_collision_bridges(
        &mut self,
        mut physical: impl FnMut(Uuid) -> bool,
    ) {
        let mut slot = 0;
        while let Some((index, bot)) = self.next_needing_collision_bridge(slot) {
            slot = index + 1;
            self.subscribe_collision_bridge(bot, physical(bot));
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

/// Charge the outfit-name bound on the caller's thread, before the post copies
/// the name onto the frame thread and before anything folds, hashes or keeps it
/// (`BotManager.cs` 424, 491–504 and 1628–1691 read no cap), reporting
/// `region.bot-outfit-name-bytes` under `route` and answering false past it.
/// One number, five routes: [`CREATE_ROUTE`] at the create door and again in
/// [`OutfitStore::store_outfit`]'s defensive re-charge, [`SAVE_ROUTE`] at the
/// save-appearance door, and the three Q638 added at the thin doors of
/// `save_bot_outfit` ([`BOT_SAVE_OUTFIT_ROUTE`]), `remove_bot_outfit`
/// ([`BOT_REMOVE_OUTFIT_ROUTE`]) and `change_bot_outfit`
/// ([`BOT_CHANGE_OUTFIT_ROUTE`]). The route names the door that hit the bound,
/// so the readout says which call was refused and not only which number.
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

/// Charge the copied look's bytes before the write keeps another copy: the
/// total of the visual-parameter and texture bytes and the two legs' id bytes
/// (Q899) against [`OUTFIT_APPEARANCE_BYTES`], reporting
/// `region.bot-outfit-appearance-bytes` under `route` and answering false
/// past it. The measurement is the NPC create door's
/// ([`crate::npc::appearance_within_bound`], Q628) and the value the two doors
/// share; the pin reads no cap on any of it (Q515, `docs/found/Q515.md`).
/// The lengths are added saturatingly, as the NPC door adds them.
pub(crate) fn outfit_look_within_bound(look: &NpcAppearance, route: &str) -> bool {
    let total = look
        .visual_params
        .len()
        .saturating_add(look.texture.len())
        .saturating_add(usize::try_from(look.outfit.bytes()).unwrap_or(usize::MAX));
    if total > OUTFIT_APPEARANCE_BYTES {
        ferroan_diag::refuse(
            ferroan_diag::BOT_OUTFIT_APPEARANCE_BYTES,
            ferroan_diag::Kind::Hard,
            OUTFIT_APPEARANCE_BYTES as u64,
            total as u64,
            route,
        );
        return false;
    }
    true
}

/// Charge the tag bound before the post copies the tag onto the frame thread
/// and before anything keeps it or compares it (`BotManager.cs` 1708–1776 reads
/// no cap on any of it), reporting `region.bot-tag-bytes` under `route` and
/// answering false past it (Q638). One number, one route, five doors: the add
/// that grows the set and the four the pin's own methods only look up or drop —
/// `remove_bot_tag`, `bot_has_tag`, `bots_with_tag` and `remove_bots_with_tag`
/// — all under [`BOT_TAG_ROUTE`]. The walk's copy is the widest of the five,
/// since the body compares it against every record's set rather than one.
pub(crate) fn tag_within_bound(tag: &str, route: &str) -> bool {
    if tag.len() > BOT_TAG_BYTES {
        ferroan_diag::refuse(
            ferroan_diag::BOT_TAG_BYTES,
            ferroan_diag::Kind::Hard,
            BOT_TAG_BYTES as u64,
            tag.len() as u64,
            route,
        );
        return false;
    }
    true
}

/// Charge the per-bot tag count before an add grows the set (`BotManager.cs`
/// 1708–1713 reads no cap), reporting `region.bot-tags-per-bot` under `route`
/// and answering false past it (Q638). A tag the set already holds adds nothing
/// — `HashSet.Add` answers the duplicate without growth (1712) — so the cap
/// never refuses a re-add, as [`OutfitStore::outfit_entries_within_bound`]
/// never refuses a re-save. The count reported is the tags held, as the entries
/// bound reports the entries that breached.
pub(crate) fn tags_within_bound(tags: &TagSet, tag: &str, route: &str) -> bool {
    if !tags.contains(tag) && tags.len() >= BOT_TAGS_PER_BOT {
        ferroan_diag::refuse(
            ferroan_diag::BOT_TAGS_PER_BOT,
            ferroan_diag::Kind::Hard,
            BOT_TAGS_PER_BOT as u64,
            tags.len() as u64,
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
        outfit: Default::default(),
        visual_params: Vec::new(),
        texture: Vec::new(),
        height: 0.0,
        hover: 0.0,
    }
}

/// The appearance the owner's own look carries (`BotManager.cs` 507–514, which
/// clones `ownerSP.Appearance`). Ferroan's [`crate::avatars::AvatarLook`]
/// carries the four fields [`NpcAppearance`] has beside the names and the
/// title, so the clone is those four and the two legs the pin's wide copy rides
/// (`AvatarAppearance.cs` 259–275 and 291–294, Q899): the pin copies the whole
/// appearance and the packets read the same four off it (`LLClientView.cs`
/// 7524, `ScenePresence.cs` 4571–4600).
pub(crate) fn look_appearance(look: &crate::avatars::AvatarLook) -> NpcAppearance {
    NpcAppearance {
        outfit: look.outfit.clone(),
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

// ── Q633 (P5.45b): the two console commands the bot module registers in
// `RegionLoaded` (`BotManager.cs` 226, 1821–1834). The data behind them —
// `ListActiveBots`, `ClearAllPersistentBots` and `ClearOwnerPersistentBots` —
// is `crate::bot_persistence`'s and is measured against the pin there; these
// three render what `HandleListPersistentBots` (1836–1867) and
// `HandleClearPersistentBots` (1869–1887) write. ───────────────────────────────

/// The line both commands write when `RegionLoaded` never ran, so
/// `m_persistence` (157) is still null (1838–1842, 1871–1875). Q633.
#[must_use]
pub fn persistent_bots_disabled() -> &'static str {
    "Bot persistence is not enabled."
}

/// `HandleListPersistentBots` (1836–1867): the lines `list persistent bots`
/// writes, one per `MainConsole.Instance.Output` call. The count header, the
/// column header, the 140-dash rule and one row per bot, each field left-aligned
/// at the pin's width and the position at `F0`. Q633.
#[must_use]
pub fn list_persistent_bots(bots: &[ActiveBot]) -> Vec<String> {
    if bots.is_empty() {
        // 1845–1849.
        return vec!["No active persistent bots.".to_owned()];
    }
    let mut lines = vec![format!("Active persistent bots: {}", bots.len())];
    // 1852–1853: the column header, each field left-aligned at its width.
    lines.push(format!(
        "{:<38} {:<25} {:<38} {:<20} Expires",
        "Bot ID", "Name", "Owner", "Position"
    ));
    // 1854: `new string('-', 140)`.
    lines.push("-".repeat(140));
    for bot in bots {
        // 1858–1865: the name is the two words joined, the position is the three
        // components at `F0` inside angle brackets, and the expiry is the pin's
        // `yyyy-MM-dd HH:mm` or `never`.
        let name = format!("{} {}", bot.first_name, bot.last_name);
        let position = format!(
            "<{:.0},{:.0},{:.0}>",
            bot.position.x, bot.position.y, bot.position.z
        );
        let expires = match bot.expires_at {
            Some(moment) => moment.format("%Y-%m-%d %H:%M").to_string(),
            None => "never".to_owned(),
        };
        // The uuids go in as strings: `{:<38}` pads through the type's `Display`,
        // which `str` honours by calling `Formatter::pad` but `Uuid`'s does not —
        // it writes its 36 hex characters raw and drops the width. C# composite
        // formatting pads the interpolated `UUID.ToString()` (1863–1865), so the
        // pin's row carries the padding and the port must too.
        lines.push(format!(
            "{:<38} {:<25} {:<38} {:<20} {expires}",
            bot.bot_id.to_string(),
            name,
            bot.owner_id.to_string(),
            position
        ));
    }
    lines
}

/// `HandleClearPersistentBots` (1869–1887): the line `clear persistent bots`
/// writes. An owner argument clears that owner's bots and names them (1877–
/// 1880); with no argument every bot in the region is cleared (1882–1886). Q633.
#[must_use]
pub fn clear_persistent_bots(cleared: usize, owner: Option<Uuid>) -> String {
    match owner {
        Some(owner) => format!("Cleared {cleared} persistent bots for owner {owner}"),
        None => format!("Cleared {cleared} persistent bots"),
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
            outfit: Default::default(),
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
            outfit: Default::default(),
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
            outfit: Default::default(),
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
        session.store(BotRecord::new(bot, Uuid::new_v4(), first));
        session.register_path_script(bot, first);
        session.register_path_script(bot, first);
        session.register_path_script(bot, second);
        let record = session.record(bot).expect("the record");
        assert_eq!(record.path_scripts, vec![first, second]);
        session.register_path_script(Uuid::new_v4(), first);
        assert_eq!(session.record_count(), 1, "an unknown id stores nothing");
    }

    /// `BotManager.cs` 1801–1807 stores the host and 852–862 attaches the
    /// bridge, so a bot the create made — physical, as a fresh Ferroan body is
    /// (`motion.rs` 541) — carries both after one door. A create registers no
    /// host of its own (423–431 and 454–471 register for path events only), so
    /// both fields start at the pin's null and false.
    #[test]
    fn the_collision_registration_stores_the_host_and_attaches_a_physical_bot() {
        let mut session = BotSession::new();
        let bot = Uuid::new_v4();
        let host = Uuid::new_v4();
        session.store(BotRecord::new(bot, Uuid::new_v4(), Uuid::new_v4()));
        let record = session.record(bot).expect("the record");
        assert_eq!(
            record.collision_event_host, None,
            "a create registers no host"
        );
        assert!(!record.collision_bridge, "and attaches no bridge");

        assert!(session.store_collision_host(bot, host));
        assert!(!session.record(bot).expect("the record").collision_bridge);
        assert!(session.subscribe_collision_bridge(bot, true));
        let record = session.record(bot).expect("the record");
        assert_eq!(record.collision_event_host, Some(host));
        assert!(record.collision_bridge);
    }

    /// The subscription's two guards in the pin's order (854, 855–857), and the
    /// session's own absent-record answer: an
    /// attached bridge answers without a second write, a bot with no physics
    /// actor keeps its host and stays unattached, and the poll's retry then
    /// attaches it. The middle case is what 823–836's lazy attach exists for.
    #[test]
    fn the_collision_subscription_guards_the_way_the_pins_does() {
        let mut session = BotSession::new();
        let bot = Uuid::new_v4();
        let first = Uuid::new_v4();
        let second = Uuid::new_v4();
        session.store(BotRecord::new(bot, Uuid::new_v4(), Uuid::new_v4()));
        session.store_collision_host(bot, first);

        // 855–857: no actor, no attach, and the host stands.
        assert!(!session.subscribe_collision_bridge(bot, false));
        assert!(!session.record(bot).expect("the record").collision_bridge);
        assert!(
            session
                .record(bot)
                .expect("the record")
                .needs_collision_bridge(),
            "the poll retries it"
        );

        // 853: the second subscription attaches, and a third is the early
        // return — the host the second door replaced is the one stored, and the
        // bridge does not go with it.
        assert!(session.subscribe_collision_bridge(bot, true));
        assert!(session.subscribe_collision_bridge(bot, true));
        session.store_collision_host(bot, second);
        assert!(session.subscribe_collision_bridge(bot, true));
        let record = session.record(bot).expect("the record");
        assert_eq!(record.collision_event_host, Some(second));
        assert!(record.collision_bridge);
        assert!(!record.needs_collision_bridge());
    }

    /// `BotManager.cs` 1809–1815 clears the host without comparing the group it
    /// was given, and 864–870 takes the bridge off; 564's remove call runs the
    /// second alone and leaves the host standing until the record drops.
    #[test]
    fn the_collision_deregistration_clears_the_host_and_the_bridge() {
        let mut session = BotSession::new();
        let bot = Uuid::new_v4();
        session.store(BotRecord::new(bot, Uuid::new_v4(), Uuid::new_v4()));
        session.store_collision_host(bot, Uuid::new_v4());
        session.subscribe_collision_bridge(bot, true);

        assert!(session.clear_collision_host(bot));
        session.unsubscribe_collision_bridge(bot);
        let record = session.record(bot).expect("the record");
        assert_eq!(record.collision_event_host, None);
        assert!(!record.collision_bridge);
        assert!(!record.needs_collision_bridge());
    }

    /// A bot the remove took (569–570) leaves every door answering nothing: the
    /// two host writes answer false, the subscription answers false, and the
    /// dissubscription writes nothing, as the pin's null record and its two
    /// null fields leave the pair alone.
    #[test]
    fn a_bot_the_session_does_not_hold_answers_no_collision_registration() {
        let mut session = BotSession::new();
        let gone = Uuid::new_v4();
        session.store(BotRecord::new(
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
        ));
        assert!(!session.store_collision_host(gone, Uuid::new_v4()));
        assert!(!session.clear_collision_host(gone));
        assert!(!session.subscribe_collision_bridge(gone, true));
        session.unsubscribe_collision_bridge(gone);
        // The walk names no slot for `gone` either, and the one record the
        // session holds registered no host, so nothing is eligible.
        assert!(
            session.next_needing_collision_bridge(0).is_none(),
            "the poll collects nothing for a bot it does not hold"
        );
        assert_eq!(session.record_count(), 1, "nothing was stored");
    }

    /// The poll's walk answers one record at a time (825–833): of eight retained
    /// records the two that hold a host and no bridge come back in the
    /// dictionary's slot order, the walk visits both and attaches both, and a
    /// record it already attached is not visited again. `ids()` would answer all
    /// eight, and the collect that fed the subscriptions answered a list of the
    /// eligible ones — the retained count a delete leaves behind is unbounded
    /// (`bots`'s own note), the eligible count grows with it, and the list is
    /// built at every 500 ms tick.
    ///
    /// **This is a witness and not a failing test**, and the honest-status entry
    /// says so: the form it replaced visited the same records in the same order,
    /// and the subscription's 854 already-bridged answer means an extra visit
    /// wrote nothing. What the defect was is the allocation, and no assertion
    /// sees it. The last two legs are the retry the poll makes — 864–870 taking
    /// the bridge off and leaving the host standing, then 855–857's refusal
    /// leaving the record eligible for the next tick.
    #[test]
    fn the_collision_retry_walk_visits_every_eligible_record() {
        let mut session = BotSession::new();
        let mut held: Vec<Uuid> = Vec::new();
        for _ in 0..8 {
            let bot = Uuid::new_v4();
            session.store(BotRecord::new(bot, Uuid::new_v4(), Uuid::new_v4()));
            held.push(bot);
        }
        let (a, b, attached) = (held[2], held[5], held[7]);
        // 830's answer on three records: `a` and `b` registered before their
        // physics actor existed and hold a host with no bridge, `attached`
        // registered and subscribed, and the other five hold no host at all.
        session.store_collision_host(a, Uuid::new_v4());
        session.store_collision_host(b, Uuid::new_v4());
        session.store_collision_host(attached, Uuid::new_v4());
        assert!(session.subscribe_collision_bridge(attached, true));

        // The collect one record at a time: `a`, then the next **eligible**
        // record and not the next slot, then nothing.
        let first = session
            .next_needing_collision_bridge(0)
            .expect("the lower slot comes first");
        assert_eq!(first.1, a, "the first eligible record in slot order");
        let second = session
            .next_needing_collision_bridge(first.0 + 1)
            .expect("the second eligible record");
        assert_eq!(second.1, b, "the next eligible record, not the next slot");
        assert!(second.0 > first.0, "the slots are not adjacent");
        assert!(
            session
                .next_needing_collision_bridge(second.0 + 1)
                .is_none(),
            "the attached record and the five with no host are not eligible"
        );
        assert_eq!(session.ids().len(), 8, "what the old collect copied");

        // The walk subscribes both through 852–862 in that order, and a second
        // pass visits nothing: both are attached now.
        let mut visited: Vec<Uuid> = Vec::new();
        session.subscribe_needing_collision_bridges(|bot| {
            visited.push(bot);
            true
        });
        assert_eq!(visited, [a, b], "every eligible record, in slot order");
        assert!(session.record(a).expect("the record").collision_bridge);
        assert!(session.record(b).expect("the record").collision_bridge);

        visited.clear();
        session.subscribe_needing_collision_bridges(|_| true);
        assert!(visited.is_empty(), "both are attached, so neither is due");

        // 864–870 takes `a`'s bridge off and leaves its host standing, which is
        // the state the walk exists for again.
        session.unsubscribe_collision_bridge(a);
        // 855–857: `a`'s seat has no actor, so the walk visits it, the
        // subscription refuses, and the record stays eligible for the next
        // poll with `b` staying out.
        visited.clear();
        session.subscribe_needing_collision_bridges(|bot| {
            visited.push(bot);
            bot != a
        });
        assert_eq!(visited, [a], "the record the poll retries");
        assert!(!session.record(a).expect("the record").collision_bridge);
        assert_eq!(
            session.next_needing_collision_bridge(0).map(|(_, bot)| bot),
            Some(a),
            "and it is still eligible for the next tick"
        );
        // 855–857's other side: the same walk with an actor attaches it.
        session.subscribe_needing_collision_bridges(|_| true);
        assert!(session.record(a).expect("the record").collision_bridge);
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

    /// The entry cap (Q515, `region.bot-outfit-entries`): the pin reads no count
    /// at all, so a script that varies the name grows both maps and a copy of the
    /// owner's look with every entry. The owner's own entries fill to the cap and
    /// the one past it is refused and reported once per refusal; a re-save under
    /// a name the store already holds replaces an entry and is never refused,
    /// which is the fold's shape, two spellings of one key being one entry; and
    /// another owner's entries are not this owner's count.
    #[test]
    fn the_outfit_entry_cap_refuses_past_the_cap_and_reports_it() {
        let _lock = crate::parcels::limits_lock();
        let before = limit_hits(ferroan_diag::BOT_OUTFIT_ENTRIES);
        let mut store = OutfitStore::new();
        let owner = Uuid::new_v4();
        let stranger = Uuid::new_v4();
        for index in 0..OUTFIT_ENTRIES_CAP {
            let name = format!("outfit-{index}");
            assert!(
                store.store_outfit(owner, &name, empty_appearance()),
                "entry {index} was refused inside the cap"
            );
        }
        assert_eq!(
            limit_hits(ferroan_diag::BOT_OUTFIT_ENTRIES),
            before,
            "the cap's own entries are silent"
        );
        assert_eq!(store.names(owner).len(), OUTFIT_ENTRIES_CAP);

        // A key the owner already holds is a replacement, not an addition.
        assert!(
            store.outfit_entries_within_bound(owner, outfit_key(owner, "outfit-0"), SAVE_ROUTE),
            "a key the owner already holds is a replacement"
        );
        assert!(store.store_outfit(owner, "OUTFIT-0", empty_appearance()));
        assert_eq!(
            store.names(owner).len(),
            OUTFIT_ENTRIES_CAP,
            "the fold's replacement added an entry"
        );

        // The one past it is refused, and reports once under the route named.
        assert!(!store.outfit_entries_within_bound(
            owner,
            outfit_key(owner, "outfit-cap"),
            SAVE_ROUTE
        ));
        assert_eq!(
            limit_hits(ferroan_diag::BOT_OUTFIT_ENTRIES),
            before + 1,
            "the breach reports once"
        );
        assert!(!store.store_outfit(
            owner,
            &format!("outfit-{}", OUTFIT_ENTRIES_CAP),
            empty_appearance()
        ));
        assert_eq!(
            limit_hits(ferroan_diag::BOT_OUTFIT_ENTRIES),
            before + 2,
            "the write charges the same cap"
        );
        assert_eq!(
            store.names(owner).len(),
            OUTFIT_ENTRIES_CAP,
            "the refused write left the store as it was"
        );

        // Another owner's entries are not this owner's count.
        assert!(store.store_outfit(stranger, "outfit-0", empty_appearance()));
        assert_eq!(
            limit_hits(ferroan_diag::BOT_OUTFIT_ENTRIES),
            before + 2,
            "a second owner is silent"
        );
    }

    /// The enum values are the pin's `BOT_TRAVELMODE_*` and `BOT_MOVE_*`
    /// constants (`IBotManager.cs` 51–70): a mode or a verdict spelled by a
    /// wrong number would key the pin's own tables differently, and the values
    /// are the ones the Phlox door maps (`LSLSystemAPI.cs` 18999–19001).
    #[test]
    fn the_enums_carry_the_pins_values() {
        assert_eq!(TravelMode::Walk as i32, 1);
        assert_eq!(TravelMode::Run as i32, 2);
        assert_eq!(TravelMode::Fly as i32, 3);
        assert_eq!(TravelMode::Teleport as i32, 4);
        assert_eq!(TravelMode::Wait as i32, 5);
        assert_eq!(BotMovementResult::Success as i32, 0);
        assert_eq!(BotMovementResult::BotNotFound as i32, -1);
        assert_eq!(BotMovementResult::UserNotFound as i32, -2);
        assert_eq!(BotMovementResult::Error as i32, -3);
    }

    /// The waypoint bound (Q634, `region.bot-nav-points`): the cap itself is
    /// admitted and the one above it refused, the waypoint list charged first
    /// as its argument order runs, and every refusal reports once under
    /// `bot.navigation`.
    #[test]
    fn the_waypoint_bound_refuses_past_the_cap_and_reports_it() {
        let _lock = crate::parcels::limits_lock();
        let before = limit_hits(ferroan_diag::BOT_NAV_POINTS);
        assert!(
            nav_lists_within_bound(NAV_POINTS_CAP, NAV_POINTS_CAP, NAV_ROUTE),
            "the count at the bound is admitted"
        );
        assert_eq!(
            limit_hits(ferroan_diag::BOT_NAV_POINTS),
            before,
            "an admitted set is silent"
        );
        assert!(!nav_lists_within_bound(NAV_POINTS_CAP + 1, 0, NAV_ROUTE));
        assert_eq!(
            limit_hits(ferroan_diag::BOT_NAV_POINTS),
            before + 1,
            "the points breach reports once"
        );
        // The parallel mode list is charged against the same id.
        assert!(!nav_lists_within_bound(0, NAV_POINTS_CAP + 1, NAV_ROUTE));
        assert_eq!(
            limit_hits(ferroan_diag::BOT_NAV_POINTS),
            before + 2,
            "the modes breach reports once"
        );
        // The points are charged first, so a set past both reports the points.
        assert!(!nav_lists_within_bound(
            NAV_POINTS_CAP + 2,
            NAV_POINTS_CAP + 1,
            NAV_ROUTE
        ));
        assert_eq!(limit_hits(ferroan_diag::BOT_NAV_POINTS), before + 3);
    }

    /// `BotManager.cs` 778–780's arrival test: the squared horizontal distance
    /// against the tolerance's square, `<=` so exactly 1.5 m out has arrived,
    /// and the vertical offset never counted.
    #[test]
    fn the_arrival_test_is_the_horizontal_square_at_the_tolerance() {
        assert!(arrived_horizontal(1.5, 0.0), "exactly at the tolerance");
        assert!(arrived_horizontal(0.0, -1.5), "on either axis");
        assert!(arrived_horizontal(1.0, 1.0), "inside the corner");
        assert!(!arrived_horizontal(1.51, 0.0), "a centimetre past");
        assert!(
            !arrived_horizontal(1.499, 0.2),
            "past on the sum of squares"
        );
        // The pin measures dx and dy only: a bot straight above its node has
        // arrived however far up it is.
        assert!(arrived_horizontal(0.0, 0.0));
    }

    /// `SetBotNavigationPoints`' option read (633–643): option 0 at the
    /// integer 1 repeats the path, option 1 at an integer or float is the
    /// seconds times 1000 formed as `(long)(Convert.ToSingle(after) * 1000f)`,
    /// and anything else leaves the 60 s default (636).
    #[test]
    fn the_nav_options_read_the_pins_type_tests() {
        let none = BotOptions::new();
        // The pin's 60 s default as a literal (`BotManager.cs` 166's
        // `DEFAULT_TELEPORT_AFTER_MS = 60_000`): the expected value is the
        // pin's answer, not the constant under test's own name.
        assert_eq!(read_nav_options(&none), (false, 60_000));
        // Option 0: only the integer 1 sets the flag. The float 1.0 fails the
        // `is int` test, and so does the integer 2.
        let mut options = BotOptions::new();
        options.insert(0, BotOptionValue::Int(1));
        assert!(read_nav_options(&options).0);
        options.insert(0, BotOptionValue::Float(1.0));
        assert!(!read_nav_options(&options).0, "the float fails `is int`");
        options.insert(0, BotOptionValue::Int(2));
        assert!(!read_nav_options(&options).0, "2 is not the flag");
        options.insert(0, BotOptionValue::Vector([1.0; 3]));
        assert!(!read_nav_options(&options).0);
        // Option 1: an integer or a float times 1000, truncated as C#'s
        // `(long)` cast truncates.
        options.remove(&0);
        options.insert(1, BotOptionValue::Int(60));
        assert_eq!(read_nav_options(&options).1, 60_000);
        options.insert(1, BotOptionValue::Float(5.5));
        assert_eq!(read_nav_options(&options).1, 5_500);
        options.insert(1, BotOptionValue::Float(0.0004));
        assert_eq!(
            read_nav_options(&options).1,
            0,
            "the cast truncates toward zero"
        );
        options.insert(1, BotOptionValue::Vector([1.0; 3]));
        assert_eq!(
            read_nav_options(&options).1,
            60_000,
            "a vector fails both type tests and leaves the pin's 60 s default"
        );
    }

    /// `ReadFollowOptions` (1116–1142): the allowances default to yes and the
    /// sight requirement to no, the three distances to 3, 2 and 1000 metres,
    /// and each key reads its own type — the integer 1 for the four flags, the
    /// `Vector3` for the offset, an integer or float through
    /// `Convert.ToSingle` for the distances. A wrong type or an unnamed key
    /// leaves its field alone.
    #[test]
    fn the_follow_options_read_each_key_past_its_type_guard() {
        let defaults = follow_settings(&BotOptions::new());
        assert_eq!(
            defaults,
            FollowSettings {
                allow_running: true,
                allow_flying: true,
                allow_jumping: true,
                needs_sight: false,
                offset: [0.0; 3],
                start_distance: 3.0,
                stop_distance: 2.0,
                lost_distance: 1000.0,
            }
        );
        let mut options = BotOptions::new();
        options.insert(1, BotOptionValue::Int(0));
        options.insert(2, BotOptionValue::Int(0));
        options.insert(3, BotOptionValue::Int(0));
        options.insert(5, BotOptionValue::Int(1));
        options.insert(4, BotOptionValue::Vector([1.0, -2.0, 0.5]));
        options.insert(6, BotOptionValue::Float(4.5));
        options.insert(7, BotOptionValue::Int(3));
        options.insert(8, BotOptionValue::Float(250.25));
        // An unnamed key and a wrong-typed value: neither is read.
        options.insert(9, BotOptionValue::Int(1));
        options.insert(6, BotOptionValue::Vector([9.0; 3]));
        let settings = follow_settings(&options);
        assert!(!settings.allow_running && !settings.allow_flying && !settings.allow_jumping);
        assert!(settings.needs_sight);
        assert_eq!(settings.offset, [1.0, -2.0, 0.5]);
        assert_eq!(settings.start_distance, 3.0, "the vector fails `number`");
        assert_eq!(settings.stop_distance, 3.0);
        assert_eq!(settings.lost_distance, 250.25);
        // The float 0 for an allowance is not the integer 1, so the default
        // yes stands (1128: `if (v is int run)`).
        let mut floaty = BotOptions::new();
        floaty.insert(1, BotOptionValue::Float(1.0));
        assert!(follow_settings(&floaty).allow_running);
    }

    /// Q633: the two console commands render the pin's lines, in full: the count
    /// header, the column header and every row variant asserted against the pin's
    /// own format expressions run on .NET — the literals in the test are those
    /// outputs, not hand-padded — the 140-dash rule, and the owner filter on the
    /// clear.
    #[test]
    fn the_console_commands_render_the_pins_lines() {
        assert_eq!(
            persistent_bots_disabled(),
            "Bot persistence is not enabled."
        );
        assert_eq!(
            list_persistent_bots(&[]),
            vec!["No active persistent bots.".to_owned()],
            "the empty list is the pin's 1847 line"
        );

        let bot_id = Uuid::parse_str("00000632-0000-4000-8000-000000b00001").expect("literal");
        let owner_id = Uuid::parse_str("00000632-0000-4000-8000-000000c00001").expect("literal");
        let moment = chrono::DateTime::parse_from_rfc3339("2026-03-04T05:06:00Z")
            .expect("literal")
            .with_timezone(&chrono::Utc);
        let bot = ActiveBot {
            bot_id,
            owner_id,
            first_name: "Bot".to_owned(),
            last_name: "Resident".to_owned(),
            position: glam::Vec3::new(128.0, 256.0, 300.0),
            parcel_id: Uuid::nil(),
            created_at: moment,
            expires_at: Some(moment),
        };

        let lines = list_persistent_bots(std::slice::from_ref(&bot));
        assert_eq!(lines.len(), 4, "header, columns, rule, one row");
        assert_eq!(lines[0], "Active persistent bots: 1");
        // The header and row literals are the pin's own format expressions
        // (1852-1853, 1863-1865) run on .NET 10.0.114 with these values, so the
        // padding is .NET's and a width, column-order or separator drift fails
        // here in full instead of passing a substring check. The probe that
        // produces them is committed: from the repository root,
        // `dotnet run fixtures/bot-persistence/console-render-probe.cs` (it
        // needs the .NET 10 SDK) prints the marker lines these literals were
        // transcribed from, unchanged.
        assert_eq!(
            lines[1],
            "Bot ID                                 Name                      Owner                                  Position             Expires",
            "the pin's 1852 column header, field for field"
        );
        assert_eq!(lines[2].len(), 140, "the rule is 140 dashes");
        assert!(lines[2].chars().all(|ch| ch == '-'));
        assert_eq!(
            lines[3],
            "00000632-0000-4000-8000-000000b00001   Bot Resident              00000632-0000-4000-8000-000000c00001   <128,256,300>        2026-03-04 05:06",
            "the pin's 1863-1865 row, at its widths, order and fields"
        );

        // An expiry of null reads `never` (1858–1860).
        let no_expiry = ActiveBot {
            expires_at: None,
            ..bot
        };
        let lines = list_persistent_bots(&[no_expiry]);
        assert_eq!(
            lines[3],
            "00000632-0000-4000-8000-000000b00001   Bot Resident              00000632-0000-4000-8000-000000c00001   <128,256,300>        never",
            "a null expiry reads never, at the pin's row shape"
        );

        // The `F0` position rounds ties to even, as .NET 10's `F0` does — the
        // pin runs on net10.0 and this was measured on 10.0.114, where
        // `128.5f.ToString("F0")` is "128", `2.5f` is "2" and `0.5f` is "0",
        // not the away-from-zero "129"/"3"/"1". Rust's `{:.0}` rounds the same
        // way, so a position of 128.5 renders `<128,…>` here and at the pin
        // alike; a rounding that went away from zero would write `<129,3,1>`.
        let tie = ActiveBot {
            bot_id,
            owner_id,
            first_name: "Bot".to_owned(),
            last_name: "Resident".to_owned(),
            position: glam::Vec3::new(128.5, 2.5, 0.5),
            parcel_id: Uuid::nil(),
            created_at: moment,
            expires_at: Some(moment),
        };
        let lines = list_persistent_bots(&[tie]);
        assert_eq!(
            lines[3],
            "00000632-0000-4000-8000-000000b00001   Bot Resident              00000632-0000-4000-8000-000000c00001   <128,2,0>            2026-03-04 05:06",
            "the F0 tie rounds to even, as .NET 10 and Rust both do"
        );

        // The clear, with and without the owner filter (1877–1886).
        assert_eq!(clear_persistent_bots(3, None), "Cleared 3 persistent bots");
        assert_eq!(
            clear_persistent_bots(2, Some(owner_id)),
            format!("Cleared 2 persistent bots for owner {owner_id}")
        );
    }
}
