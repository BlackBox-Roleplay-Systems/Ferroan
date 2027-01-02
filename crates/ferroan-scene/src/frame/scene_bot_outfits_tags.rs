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
//     (`SaveBotOutfit` 1628–1650 with the name test at 1631, the gate at
//      1632–1633, the presence read at 1634–1635, the owner-key line at 1636,
//      the key at 1637, the copy at 1638 and the two-map write at 1639–1647,
//      `RemoveOutfitFromDatabase` 1652–1664 with its two sibling guards at
//      1659–1662, `ChangeBotOutfit` 1666–1691 with the gate at 1669–1670, the
//      caller-keyed lookup at 1672–1680, the reason at 1684 and the dropped
//      module call at 1688–1690, `GetBotOutfitsByOwner` 1693–1702, `AddTagToBot`
//      1708–1713, `RemoveTagFromBot` 1715–1720, `BotHasTag` 1722–1727,
//      `GetBotTags` 1729–1734, `GetBotsWithTag` 1736–1754 with the empty-tag
//      branch and its comment at 1738–1740 and the walk at 1742–1752, and
//      `RemoveBotsWithTag` 1756–1776 with the owner filter at 1763, the literal
//      `Contains` at 1767 and the remove loop at 1774–1775, over the gate
//      `GetBotWithPermission` 276–282 over `GetBot` 267–274, `GetBotScene`
//      285–288 and `GetBotSP` 317–321)
//   Source/OpenSim.Region.Framework/Interfaces/IBotManager.cs
//     (the doors' declarations at 100 and 207–236, and the `SaveBotOutfit`
//      doc at 95–99)
//   Source/OpenSim.Region.OptionalModules/World/NPC/NPCModule.cs
//     (`SetNPCAppearance` 121–149, the call the change door drops the answer
//      of at `BotManager.cs` 1690)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The nine bodies follow their C# methods step by step, in the pin's order
// of checks and with the pin's branches: the name test or the gate, then the
// presence or the map read, then the writes. The recording that witnesses the
// nine doors is `fixtures/npc/bot-outfits-tags.txt`, which `tools/npc-oracle`
// writes by compiling `BotManager.cs`, `IBotManager.cs`, `NPCModule.cs` and
// `INPCModule.cs`, with the small pin files its project compiles beside them,
// from the reference checkout over the row's doubles. The two notices above are
// the sources' own licence text, kept unchanged as `docs/PORTING.md` asks; no
// line of C# code is copied into this file.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
//   the tag set's two bounds `region.bot-tag-bytes` and
//   `region.bot-tags-per-bot`, the save door's name, entry and look bounds
//   under `bot.save-outfit`, and the save's look-less-presence arm, each of
//   which the pin reads no counterpart for; all are divergences, named in
//   `docs/found/Q638.md` and in the bodies' own docs.
// SPDX-License-Identifier: MIT

//! Q638's bot outfits and tags (P5.47c): the save, the remove and the change
//! of the two outfit maps, and the six tag doors over the record's tag set.
//!
//! Four of the nine bodies run the gate Q634's through Q637's run —
//! `BotManager.GetBotWithPermission` (`BotManager.cs` 276–282 at Pin10
//! `7dbaf74dd6`), which is [`Scene::bot_door_gate`] — and the rest do not:
//! `BotHasTag` (1722–1727) and `GetBotTags` (1729–1734) call `GetBot`
//! (267–274) and let any caller read any bot's tags, `GetBotsWithTag`
//! (1736–1754) walks every record with no caller at all, and the two removals
//! are ungated too — `RemoveOutfitFromDatabase` (1652–1664) has no reason
//! vocabulary and no test, and `RemoveBotsWithTag` (1756–1776) filters by the
//! record's own `OwnerID` (1763) instead of a caller's. The listing the four
//! list scenarios ride is Q631's [`Scene::bot_outfit_names`] over
//! `GetBotOutfitsByOwner` (1693–1702) and is not re-ported here.
//!
//! The save stores the **caller's** owner argument's entry and not the record's
//! owner's (1636): a nil caller saves into the nil owner's entry, which
//! `save-outfit-nil-caller` separates, and the change's lookup is keyed the
//! same way (1672–1673), which `change-outfit-nil-caller` separates. The pin
//! reads no child test on the bot — 1634–1635 asks only that a presence
//! exists — where the owner's save refuses a child owner (1601–1606), and the
//! recording carries the pair as `save-outfit-child-presence`.
//!
//! The change's module call drops its answer (1690): a missing presence, a
//! child presence, an id the module does not hold and a look past the module's
//! bound all leave the pin's reason null, and
//! [`crate::npc::BotChangeOutfitVerdict::Applied`] covers them alike, as the
//! recording's `change-outfit-without-presence` and
//! `change-outfit-child-presence` carry.
//!
//! The bodies live here beside the frame's other `impl Scene` methods and
//! `frame.rs` carries only the `mod` line, the nine `Request` variants, the
//! nine dispatch arms in name order and the nine thin doors, per the
//! busy-file rule.

use super::*;

impl Scene {
    // ── Q638 (P5.47c): the outfits and the tags ─────────────────────────────

    /// `BotManager.SaveBotOutfit` (`BotManager.cs` 1628–1650): the save
    /// door's body.
    ///
    /// 1631 is the name test — `string.IsNullOrWhiteSpace`, whose counterpart
    /// here is `trim().is_empty()`, the `&str` never being null. The two agree
    /// at every code unit the dump over U+0000 to U+3000 settled: twenty-five
    /// each, U+001C to U+001F not among them, so a name of U+001C alone passes
    /// the name test at the pin and passes it here (`linkset_store::is_blank`,
    /// `docs/found/Q600.md`). The test runs before the gate, so a stranger
    /// asking for a blank name is refused on the name. 1632–1633 is the gate. 1634–1635 is `GetBotSP` (317–321): the
    /// bot's own presence, and **no child test** — 1634 asks only that the
    /// presence exists, so a demoted bot saves exactly as a root one does, and
    /// `save-outfit-child-presence` records the asymmetry against the owner's
    /// save, which refuses a child owner at 1601–1606.
    ///
    /// 1636–1638 is the key and the copy, and the copy is the seat's: a
    /// Ferroan bot presence carries its look on the NPC seat, and the pin's
    /// `sp.Appearance` is a property that is never null there while this frame
    /// can hold a presence with neither seat nor viewer — a state no production
    /// door creates, the create seating every bot it stores. The counterpart
    /// here is [`crate::npc::BotSaveOutfitVerdict::NoLook`], the same gap
    /// Q515's [`Self::save_outfit`] answers with a
    /// [`ferroan_diag::log_boundary`] readout and a refusal, and the reason
    /// vocabulary carries no "no look" reason to answer at the pin.
    ///
    /// 1636 keys on `ownerID.ToString()` — the **caller's** argument, and not
    /// the record's owner, which the gate's `permits` may have accepted for
    /// another caller: `save-outfit-nil-caller` saves into the nil owner's
    /// entry with the bot's seat look, and `owner_has_store` reads that
    /// entry's key. The write is [`crate::bot::OutfitStore::store_outfit`]'s,
    /// which charges the name and the entry count under the create route; the
    /// three bounds run here under [`crate::bot::BOT_SAVE_OUTFIT_ROUTE`] first,
    /// in the order the save door's docs give — the name at the thin door on
    /// the caller's thread, the entry count and then the copied look's bytes in
    /// this body — so the report names the door that hit it. The pin reads no
    /// cap on any of the three and would have stored it, so the refusals are
    /// divergences. `store_outfit`'s own answer cannot be false once both
    /// bounds here passed on the same thread with nothing between; the branch
    /// keeps the call honest rather than dropping a value the pin's `out
    /// reason` never carries.
    pub(super) fn save_bot_outfit(
        &mut self,
        bot: Uuid,
        outfit_name: &str,
        owner: Uuid,
    ) -> crate::npc::BotSaveOutfitVerdict {
        // 1631: the name test, before the gate.
        if outfit_name.trim().is_empty() {
            return crate::npc::BotSaveOutfitVerdict::NoName;
        }
        // 1632–1633: the gate.
        if !self.bot_door_gate(bot, owner) {
            return crate::npc::BotSaveOutfitVerdict::Gate;
        }
        // 1634–1635: `GetBotSP` (317–321) — the bot's own presence, and no
        // child test, for the reason the doc names.
        let Some(avatar) = self.presences.get(&bot) else {
            return crate::npc::BotSaveOutfitVerdict::NoPresence;
        };
        // 1638: `sp.Appearance` — the seat's look, or Ferroan's own gap.
        let Some(seat) = avatar.npc.as_ref() else {
            ferroan_diag::log_boundary(
                crate::bot::BOT_SAVE_OUTFIT_ROUTE,
                "a bot presence carries no NPC seat; the save refused with the zero key",
            );
            return crate::npc::BotSaveOutfitVerdict::NoLook;
        };
        let look = crate::bot::look_appearance(&seat.look);
        // 1636–1637: the caller's owner argument's entry and the folded key.
        let key = crate::bot::outfit_key(owner, outfit_name);
        // The entry count, then the copied look's bytes, under this door's
        // route; the name ran at the thin door.
        if !self.bots.outfits().outfit_entries_within_bound(
            owner,
            key,
            crate::bot::BOT_SAVE_OUTFIT_ROUTE,
        ) {
            return crate::npc::BotSaveOutfitVerdict::PastBound;
        }
        if !crate::bot::outfit_look_within_bound(&look, crate::bot::BOT_SAVE_OUTFIT_ROUTE) {
            return crate::npc::BotSaveOutfitVerdict::PastBound;
        }
        // 1639–1647: both maps under one lock, as the store writes them.
        if !self
            .bots
            .outfits_mut()
            .store_outfit(owner, outfit_name, look)
        {
            return crate::npc::BotSaveOutfitVerdict::PastBound;
        }
        crate::npc::BotSaveOutfitVerdict::Saved(key)
    }

    /// `BotManager.RemoveOutfitFromDatabase` (`BotManager.cs` 1652–1664): the
    /// remove door's body.
    ///
    /// The whole method is the two sibling removals — 1659–1660 drops the key
    /// from the saved map when the owner has an entry, 1661–1662 drops it from
    /// the names map when the owner has one, and the second runs whether or not
    /// the first found anything — under one `lock` (1657). There is no gate and
    /// no reason vocabulary: the pin's method answers void and tests nothing,
    /// so a name the store does not hold answers the same as one it does
    /// (`remove-outfit-unknown-name`), and a caller who never saved answers the
    /// same again. The name is folded and hashed and kept nowhere, so no bound
    /// is charged **here** — the pin reads none — but
    /// `region.bot-outfit-name-bytes` is charged on it at the thin door
    /// ([`TerrainFrame::remove_bot_outfit`]) before the post copies it, so the
    /// bytes that reach this body are bounded and the bound is not this body's to
    /// report. The owner's outer entry stays,
    /// empty or not, as [`crate::bot::OutfitStore::remove_outfit`] records, and
    /// nothing touches the record: `save-outfit-after-remove` reads the entry a
    /// [`Scene::remove_bot`] left behind.
    pub(super) fn remove_bot_outfit(&mut self, owner: Uuid, outfit_name: &str) {
        self.bots.outfits_mut().remove_outfit(owner, outfit_name);
    }

    /// `BotManager.ChangeBotOutfit` (`BotManager.cs` 1666–1691): the change
    /// door's body.
    ///
    /// 1669–1670 is the gate. 1672–1680 is the lookup, and it is keyed on the
    /// **caller's** owner argument exactly as the save keyed its write (1636):
    /// the outfit an owner saved is not found under a nil caller, which
    /// `change-outfit-nil-caller` records from both sides. The read is the
    /// saved map alone (1676–1680) — the names map is not consulted — and a
    /// miss answers 1684's reason, `"Outfit '" + outfitName + "' not found"`,
    /// with the door's own name verbatim and unfolded, which
    /// [`crate::npc::BotChangeOutfitVerdict::NotFound`] carries.
    ///
    /// 1688–1690 is the module's call: `GetBotScene(data)` — the record's
    /// stored scene, the pin's cross-region case and unreachable here, for the
    /// reason [`Self::set_bot_profile`] names — then `SetNPCAppearance`, whose
    /// `bool` 1690 **drops**. A missing presence, a child presence, an id the
    /// module does not hold and a look past the module's bound
    /// ([`crate::npc::SET_APPEARANCE_ROUTE`], charged inside
    /// [`Self::set_npc_appearance`] under that route and not this one) all
    /// answer the pin's null reason, so the verdict is
    /// [`crate::npc::BotChangeOutfitVerdict::Applied`] across all four and the
    /// recording carries the drop as `change-outfit-without-presence` and
    /// `change-outfit-child-presence`, the latter with the seat's values
    /// untouched. No bound is charged on the name **here**, in the body: by the
    /// time a request reaches this point the thin door
    /// ([`TerrainFrame::change_bot_outfit`]) has already charged
    /// `region.bot-outfit-name-bytes` on the caller's thread and answered
    /// [`crate::npc::BotChangeOutfitVerdict::PastBound`] past it, so the name the
    /// body hashes and folds is at most that bound — which is also what keeps
    /// 1684's miss reason, the one place the name is carried out verbatim, from
    /// being an unbounded copy on the reply the frame enqueues.
    pub(super) fn change_bot_outfit(
        &mut self,
        bot: Uuid,
        outfit_name: &str,
        owner: Uuid,
    ) -> crate::npc::BotChangeOutfitVerdict {
        // 1669–1670: the gate.
        if !self.bot_door_gate(bot, owner) {
            return crate::npc::BotChangeOutfitVerdict::Gate;
        }
        // 1672–1680: the saved map's entry under the caller's key, cloned out
        // of the store before the module runs.
        let Some(look) = self.bots.outfits().appearance(owner, outfit_name).cloned() else {
            return crate::npc::BotChangeOutfitVerdict::NotFound(outfit_name.to_owned());
        };
        // 1688–1690: the module's call, and the bool it drops.
        let _ = self.set_npc_appearance(bot, &look);
        crate::npc::BotChangeOutfitVerdict::Applied
    }

    /// `BotManager.AddTagToBot` (`BotManager.cs` 1708–1713): the add door's
    /// body.
    ///
    /// 1710–1711 is the gate and 1712 is the add: `lock (data.Tags)
    /// data.Tags.Add(tag)` — a `HashSet`, so a tag the record already holds is
    /// answered without growth (`tag-add-duplicate` records it) and the pin's
    /// method answers void. The answer here is whether the door ran, for the
    /// reason Q637's animation doors answer it, and is false for a caller the
    /// gate refuses or either bound refuses: the tag's bytes ran at the thin
    /// door on the caller's thread, and the count runs here, under
    /// [`crate::bot::BOT_TAG_ROUTE`] and the record's own set — a re-add of a
    /// tag the set holds never refuses, as the pin's add answers the duplicate
    /// without growth. The pin reads no cap on either and would have stored it,
    /// so the refusals are divergences and the limits' own files name them.
    pub(super) fn add_bot_tag(&mut self, bot: Uuid, tag: &str, owner: Uuid) -> bool {
        // 1710–1711: the gate.
        if !self.bot_door_gate(bot, owner) {
            return false;
        }
        if let Some(record) = self.bots.record_mut(bot) {
            // 1712: the count bound, charged before the insert grows the set.
            if !crate::bot::tags_within_bound(&record.tags, tag, crate::bot::BOT_TAG_ROUTE) {
                return false;
            }
            record.tags.insert(tag.to_owned());
        }
        true
    }

    /// `BotManager.RemoveTagFromBot` (`BotManager.cs` 1715–1720): the remove
    /// door's body. The gate as [`Self::add_bot_tag`] reads it, and 1719 is the
    /// remove: a tag the set does not hold answers the same as one it does
    /// (`tag-remove-missing`). Nothing grows here, so no bound is charged here —
    /// but the tag's bytes ran at the thin door
    /// ([`TerrainFrame::remove_bot_tag`]) under `region.bot-tag-bytes` before the
    /// post copied them, and a past-bound tag never reaches this body at all: it
    /// answers the false below without running the gate, which is the answer a
    /// miss answers and the shape the pin's own `Contains` takes.
    pub(super) fn remove_bot_tag(&mut self, bot: Uuid, tag: &str, owner: Uuid) -> bool {
        if !self.bot_door_gate(bot, owner) {
            return false;
        }
        if let Some(record) = self.bots.record_mut(bot) {
            record.tags.remove(tag);
        }
        true
    }

    /// `BotManager.BotHasTag` (`BotManager.cs` 1722–1727): the read door's
    /// body. **No gate runs** — 1724 reads `GetBot` (267–274) and not
    /// `GetBotWithPermission`, so any caller in the region may read any bot's
    /// tag, the same asymmetry Q637's profile read runs against its write
    /// door, and `tag-read-takes-no-caller` records it from the write side: a
    /// stranger's remove is refused and the reads still answer. 1725's null
    /// answers false, and 1726 is the set's `Contains`.
    pub(super) fn bot_has_tag(&self, bot: Uuid, tag: &str) -> bool {
        self.bots
            .record(bot)
            .is_some_and(|record| record.tags.contains(tag))
    }

    /// `BotManager.GetBotTags` (`BotManager.cs` 1729–1734): the listing door's
    /// body. **No gate runs**, for the reason [`Self::bot_has_tag`] names;
    /// 1732's null answers the empty list and 1733 is `data.Tags.ToList()` —
    /// the record's [`crate::bot::TagSet`] in the slot order .NET's
    /// `HashSet<string>` enumerates in, so the tags come back in the order they
    /// were added and a removal frees its slot for the next add to take
    /// (`tag-get-raw` and `tag-remove-then-add` record both halves, and
    /// `LSLSystemAPI.cs` 19454 hands the list to a script by position).
    pub(super) fn bot_tags(&self, bot: Uuid) -> Vec<String> {
        self.bots
            .record(bot)
            .map_or_else(Vec::new, |record| record.tags.iter().cloned().collect())
    }

    /// `BotManager.GetBotsWithTag` (`BotManager.cs` 1736–1754): the walk
    /// door's body, which is [`crate::bot::BotSession::with_tag`]'s.
    ///
    /// **No gate runs and there is no caller argument at all** (1736): the walk
    /// reads every record. The empty tag is the pin's (1740) — `GetAllBots()`,
    /// every record — and the comment at 1738–1739 gives the reason: no bot
    /// carries "" as a tag in the recording, so the branch was an always-empty
    /// query and is how `botGetBotsWithTag("")` lists an `osNpcCreate`'d NPC;
    /// `tag-bots-with-empty-tag` records both sides of it. A non-empty tag is
    /// the literal `Tags.Contains(tag)` (1748), which the empty string also
    /// reaches when a record does hold it. The answer is the id list in the
    /// dictionary's slot order, since 1742–1752 walks `m_bots` and not any order
    /// over ids — `bots-list-position-after-removal` records where a record a
    /// `RemoveBot` freed lands after a later create takes its slot, and
    /// `LSLSystemAPI.cs` 19466 hands the list to a script by position.
    pub(super) fn bots_with_tag(&self, tag: &str) -> Vec<Uuid> {
        self.bots.with_tag(tag)
    }

    /// `BotManager.RemoveBotsWithTag` (`BotManager.cs` 1756–1776): the remove
    /// pass's body.
    ///
    /// 1758–1772 is the walk — the records whose `OwnerID` equals the door's
    /// (1763) **and** whose tags hold the literal tag (1767) — collected before
    /// any remove runs, as the pin's `toRemove` list is, and it is
    /// [`crate::bot::BotSession::with_tag_owned`]'s. The empty-tag branch
    /// `GetBotsWithTag` runs (1740) is **not** here: the remove's literal
    /// `Contains` has no "every bot" form, and `tag-remove-bots-with-empty-tag`
    /// records the difference — a record holding "" is taken and the others are
    /// not, where the listing's empty tag takes every record.
    ///
    /// 1774–1775 is the remove loop: `RemoveBot(id, ownerID)` per id. For a
    /// walked id the pin's gate (558–561) always passes — the record is there
    /// by construction and [`crate::bot::permits`] answers true for
    /// `owner == caller` — so the filter here is defensive and keeps the ids
    /// the removes actually ran for. Each remove closes the NPC and drops the
    /// record as [`Scene::remove_bot`] does, and its one persistence statement
    /// (573) reaches a manager Ferroan's frame holds none of, so the
    /// fixture's `persistence_notified` rows skip.
    pub(super) fn remove_bots_with_tag(&mut self, tag: &str, owner: Uuid) -> Vec<Uuid> {
        let doomed = self.bots.with_tag_owned(tag, owner);
        doomed
            .into_iter()
            .filter(|bot| self.remove_bot(*bot, owner).is_some())
            .collect()
    }
}
