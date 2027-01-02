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
//   Source/OpenSim.Region.CoreModules/Avatar/Attachments/AttachmentsModule.cs
//   Source/OpenSim.Framework/AvatarAppearance.cs
//   Source/OpenSim.Framework/AvatarAttachment.cs
//   Source/OpenSim.Services.UserAccountService/UserAccountService.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.Permissions.cs
//   Source/OpenSim.Region.CoreModules/Avatar/AvatarFactory/AvatarFactoryModule.cs
//   Source/OpenSim.Services.Interfaces/IAvatarService.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The detach path's own module (Q571d, P2.13d): the appearance attachment
//! model the pin's `AvatarAppearance` carries and the two
//! `DetachSingleAttachmentToGround` forms with the gates, the tail and the
//! viewer replies they write.
//!
//! This file exists while `frame.rs` is being split (Q795): the row's new
//! scene methods land here and `frame.rs` carries only the `mod` line, per
//! the busy-file rule, the way `scene_attachments.rs` (Q571b) and
//! `scene_parcel_join.rs` (Q650) do. The port of
//! `Source/OpenSim.Region.CoreModules/Avatar/Attachments/AttachmentsModule.cs`
//! at Pin10 `7dbaf74dd6` is this module's lower half —
//! `DetachSingleAttachmentToGround` (818–824 and 826–903) and
//! `ClearScriptedCamera` (911–914) — and the port of
//! `Source/OpenSim.Framework/AvatarAppearance.cs` (562–774) is its
//! [`AppearanceAttachments`], which P2.13c reuses for `SetAttachment` as this
//! row's text asks. The inventory form, `DetachSingleAttachmentToInv` (916),
//! its two helpers (`UpdateKnownItem` 1028, `UpdateDetachedObject` 1242) and
//! the deferred tail its 30 ms wait opens are the row's second part; the
//! circuit arms for their two packets (113 and 397) are not here either, and
//! the split this part proposes is in the row's report block.
//!
//! A method this module's neighbours reach — the frame's `fn answer`, the
//! inbound apply in [`super::inbound`] and the tests beside this file — is
//! `pub(super)`, which is the visibility a private member of `crate::frame`
//! had before the split; one only this file and its descendants reach stays
//! private.

use std::collections::BTreeMap;

use super::attachment_changes::AttachmentChange;
use super::*;
// Q899 moved the record out of this module: the appearance a look carries and
// this model are the pin's one `AvatarAttachment`, and one Rust type keeps
// them that way.
use crate::outfit::AttachmentRecord;

/// `AvatarAppearance.m_attachments` (`Source/OpenSim.Framework/AvatarAppearance.cs`
/// 562–774 at Pin10): the worn attachments, by point, each point a list in
/// insertion order. The pin's dictionary is a `Dictionary<int,
/// List<AvatarAttachment>>`, and every lookup below — [`Self::get_attachments`],
/// [`Self::get_attachment_for_item`], [`Self::get_attachpoint`] and
/// [`Self::detach_attachment`] — answers the FIRST match it meets in the
/// dictionary's enumeration order.
///
/// That order is neither the keys' numeric order nor, once a removal has freed
/// a slot, the order the keys were first inserted. It is the order of the
/// dictionary's own entry array: a key the dictionary creates takes the slot at
/// the head of its free list when a removal left one and a new slot at the end
/// when none did, and a `Remove` hands its slot back to that list, most
/// recently freed first. Measured on the pin's own runtime rather than reasoned
/// from the source and recorded in docs/found/Q899.md: `add 4,6,8` enumerates
/// `4,6,8`; `remove 6` and then re-add 6 answers `4,6,8` and not `4,8,6`;
/// `remove 4,8` and then re-add `4,8` answers `8,6,4`, the two keys having
/// swapped because the free list is last-in first-out and 4 took the slot 8
/// left; an indexer store on a key the dictionary already holds leaves its slot
/// alone; and `Clear` resets the free list along with everything else.
///
/// A [`BTreeMap`] walks its keys in numeric order and in none of those, so the
/// two part company wherever a later point was reached before an earlier one:
/// point 6 attached before point 4 enumerates 6, 4 on the pin and 4, 6 on a
/// sorted map. [`Self::slots`] is therefore the pin's enumerator and
/// [`Self::points`] only the lookup, and Q899's FIX 7 gave the difference a
/// consumer — `crate::outfit::worn_attachments` projects the model through
/// [`Self::get_attachments`] onto the look, and
/// [`crate::appearance_data::pack`] writes that sequence into the row — so the
/// sequence is now the pinned one and not the sorted one
/// (docs/found/Q571d.md named it before it had a consumer).
///
/// The invariant the three fields keep is that **every key `points` holds sits
/// in `slots` exactly once, at the slot the pin's free list would give it**.
/// The writers below maintain it: [`Self::append`] and [`Self::replace`] take a
/// slot for a key they create, through [`Self::take_slot`], and the nil-item
/// branch of [`Self::set_attachment`], [`Self::detach_attachment`],
/// [`Self::remove_attachment`] and [`Self::clear`] free one, through
/// [`Self::release`]. C#'s indexer store (`m_attachments[point] = …`, 615)
/// replaces an existing key's value and leaves its slot, which is why
/// [`Self::replace`] takes one only for a key it does not already hold.
///
/// The pin locks `m_attachments` around every method (570, 588, 613, 643,
/// 697, 712, 726, 749, 772); the frame loop owns the scene, so the lock is
/// structural here and the methods take `&mut self` instead, the way
/// [`super::inbound::AttachmentList`] does for the presence-side list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct AppearanceAttachments {
    points: BTreeMap<i32, Vec<AttachmentRecord>>,
    /// The pin's entry array and so the pin's enumeration: one slot per key the
    /// dictionary ever held, `None` where a removal freed the slot for reuse.
    /// [`Self::ordered`] walks it in order.
    slots: Vec<Option<i32>>,
    /// The freed slots, most recently freed first — the pin's `freeList`.
    /// [`Self::take_slot`] takes the head of it and [`Self::release`] pushes
    /// onto it.
    free: Vec<usize>,
}

impl AppearanceAttachments {
    /// `AvatarAppearance.GetAttachments` (568–580): a copy of every record,
    /// point by point in the pin's enumeration order — [`Self::slots`], the
    /// order of the dictionary's entry array — and insertion order inside a
    /// point. The pin's own doc remark ("There may be duplicate attachpoints",
    /// 566) is the append path's, and the copy keeps it.
    ///
    /// [`TerrainFrame::stored_attachment_rows`] projects a presence's model
    /// through it, which is the region's read-back of the rows its arrival
    /// drained (Q571e). The ground detach still reads the model through
    /// [`Self::detach_attachment`] alone, and P2.13c's attach form and the
    /// region's `attachments show` walk over it are owed (docs/found/Q571d.md).
    pub(crate) fn get_attachments(&self) -> Vec<AttachmentRecord> {
        self.ordered().flatten().copied().collect()
    }

    /// The points' lists in [`Self::slots`] order, skipping a slot a removal
    /// freed and a key the map has lost. The invariant above says neither
    /// happens while the three fields agree, and the skip is what makes a break
    /// of it cost a missing record rather than a panic on a frame thread.
    fn ordered(&self) -> impl Iterator<Item = &Vec<AttachmentRecord>> {
        self.slots
            .iter()
            .filter_map(|slot| slot.as_ref())
            .filter_map(|point| self.points.get(point))
    }

    /// The slot a key the dictionary is about to create takes: the head of
    /// [`Self::free`] when a removal left one, and a new slot at the end when
    /// none did. This is `Dictionary.Insert`'s `freeCount > 0` branch read
    /// ahead of its `count == entries.Length` one, and the order of the two is
    /// why a growth can never lose a pending slot: `Insert` only ever reaches
    /// the resize with the free list empty.
    ///
    /// The bound on [`Self::slots`] is the pin's entry array's, and neither
    /// field takes a size from outside. Three doors write it and every one is
    /// charged. The wear door hands [`Self::set_attachment`] a `u8` point
    /// (`frame/scene_attachments.rs` 1445, the pin's `byte point`), so its keys
    /// are at most 256 distinct values and `SetAttachment` refuses 0 (640–641);
    /// the stored rows [`Self::load`] reads are bounded by `avatar.rows` and
    /// cost two keys a row at the most, the clear's point as given and the
    /// append's `| 0x80`; and [`Self::seed`] lays what `Request::Arrive`'s
    /// `None` leg reads off the viewer link's look, which is
    /// `login_attachments`' admitted branch and is charged the same `avatar.rows`
    /// over the array's own length before it answers
    /// (`crates/ferroan-region/src/avatar.rs`). A point the model has never held
    /// costs one slot, a hole costs its `Option`, and [`Self::free`] never
    /// outgrows [`Self::slots`]. No new limit id.
    fn take_slot(&mut self, point: i32) {
        match self.free.pop() {
            Some(index) => self.slots[index] = Some(point),
            None => self.slots.push(Some(point)),
        }
    }

    /// The slot a lifted key leaves: `None` in place and its index pushed onto
    /// the head of [`Self::free`], which is `Dictionary.Remove`'s
    /// `entries[freed].next = freeList; freeList = freed`. The scan is over a
    /// list no longer than the points above, and the pin pays its own hash
    /// lookup for the same key; a key the map has already lost frees nothing,
    /// which is the nil-item branch answering `false` at 646.
    fn release(&mut self, point: i32) {
        if let Some(index) = self.slots.iter().position(|held| *held == Some(point)) {
            self.slots[index] = None;
            self.free.push(index);
        }
    }

    /// `AvatarAppearance.AppendAttachment` (582–605): add the record at its
    /// own point, or skip it when that point already carries the same item.
    /// A point with no entry is created with the record alone, which is the
    /// `GetValueRefOrAddDefault` branch's `new List { attach }` (590–594) — and
    /// that branch is what puts the key IN the dictionary, so a point this call
    /// creates takes a slot in [`Self::slots`] too: the head of [`Self::free`]
    /// when a removal left one, and the end of the entry array when none did.
    fn append(&mut self, record: AttachmentRecord) {
        let fresh = !self.points.contains_key(&record.point);
        let list = self.points.entry(record.point).or_default();
        if list.iter().any(|prev| prev.item == record.item) {
            return;
        }
        list.push(record);
        if fresh {
            self.take_slot(record.point);
        }
    }

    /// `AvatarAppearance.ReplaceAttachment` (607–617): the record alone at
    /// its own point, whatever the point carried before. The pin's
    /// `m_attachments[attach.AttachPoint] = new List<AvatarAttachment>() {
    /// attach }` (615) is an indexer store, so an existing list is dropped
    /// and not appended to, and an existing key keeps its slot in the
    /// enumeration while a new one takes the head of the free list or, with no
    /// slot free, the end of the entry array.
    fn replace(&mut self, record: AttachmentRecord) {
        if !self.points.contains_key(&record.point) {
            self.take_slot(record.point);
        }
        self.points.insert(record.point, vec![record]);
    }

    /// `AvatarAppearance.SetAttachment` (634–688): the wear write, and the
    /// answer is whether anything changed. The pin's three refusals are here
    /// in its order — point 0 (640–641), a nil item (645–646), and an item
    /// already attached with a non-zero asset at the stripped point
    /// (661–665) — and the append bit `0x80` picks the append or the replace
    /// branch (675–684).
    ///
    /// The nil-item branch removes the map key AS GIVEN (645–646), not the
    /// stripped point, so a caller that passes `0x80 | point` lifts nothing
    /// and answers false; that is the pin's behaviour and this part keeps
    /// it, because P2.13c's login replay reads the stored rows' points and
    /// the two forms must agree there.
    ///
    /// Q571e's login replay is this method's caller, through
    /// [`Self::load`]; the wear write is the pin's other one (Q571d).
    pub(super) fn set_attachment(&mut self, point: i32, item: Uuid, asset: Uuid) -> bool {
        if point == 0 {
            return false;
        }
        if item.is_nil() {
            self.release(point);
            return self.points.remove(&point).is_some();
        }
        // The comment at 648–653 is the login replay's reason: the asset ids
        // are not stored, so an existing record with none is carried on with
        // rather than refused.
        if let Some(existing) = self.get_attachment_for_item(item) {
            if !existing.asset.is_nil() && existing.point == point & 0x7F {
                // 663–664: `LogDebug` "Ignoring attach of an already attached
                // item {item} at point {attachpoint}" and the false answer.
                return false;
            }
            // 668–670: the record leaves so the append below cannot add a
            // second one, and the asset id is still written. This lift is the
            // model's own and not a change the wearer made, so Q887's record
            // does not take it.
            let _ = self.detach_attachment(existing.item);
        }
        if point & 0x80 != 0 {
            self.append(AttachmentRecord::new(point & 0x7F, item, asset));
        } else {
            self.replace(AttachmentRecord::new(point, item, asset));
        }
        true
    }

    /// The appearance the pin builds at the presence's construction and the
    /// wearer's own writes then land in: `Scene.cs` 3436 hands
    /// `CreateAndAddChildScenePresence` the circuit's `aCircuit.Appearance` and
    /// `ScenePresence.cs` 1239 assigns it, so the dictionary this model stands
    /// for is that appearance's and not an empty one (Q899 FIX 1 and FIX 3).
    /// `Unpack`'s attachment loop appends every element with the point as
    /// written and no strip (1055), so the records go in through
    /// [`Self::append`] in the order they arrive, and an element naming an item
    /// the point already holds is dropped there (206) as `AppendAttachment`
    /// drops one at 596–600.
    ///
    /// The [`Self::clear`] in front is the pin's own: `new AvatarAppearance(map)`
    /// unpacks into a dictionary its constructor built, so a presence re-admitted
    /// starts from this session's records and not from the last session's beside
    /// them. The caller is [`Request::Arrive`]'s `None` leg alone, and it lays the
    /// base `login_attachments` answers when no read answered at all — the
    /// admitted appearance's records projected through `AppendAttachment`. A leg a
    /// read answered takes the other through [`Self::load`], or through nothing at
    /// all when the read carried no rows, which is the answer the pin's fresh
    /// appearance holds when no `_ap_` key matched one of its own; the two are the
    /// records the circuit seats and [`Scene::owned_appearance`] copies.
    pub(super) fn seed(&mut self, records: &[AttachmentRecord]) {
        self.clear();
        for record in records {
            self.append(*record);
        }
    }

    /// `IAvatarService.ToAvatarAppearance`'s `_ap_` read (397–413), the login
    /// replay Q571e lands: the rows the region parsed off the `getavatar`
    /// reply go in through [`Self::set_attachment`] in the order they were
    /// read, so the model keeps the one write path the pin's own reader goes
    /// through and the ordering divergence [`AppearanceAttachments`] documents
    /// is the only one a replay can meet. An append row goes in at the append
    /// bit; a clear row (`item: None`) goes in at the raw point, the nil item
    /// removing the map key as given (645–646).
    ///
    /// The pin clears the raw point before each key's appends (406,
    /// `SetAttachment(point, UUID.Zero, UUID.Zero)`), and the removal lifts
    /// the appends an earlier key left at the same raw point: the "empty and
    /// extended slots" fixture keeps `…0032` alone at point 5. Q899's arrival
    /// empties the model before it replays, so on that one path the row's own
    /// clear has nothing left to lift and is kept anyway: the pin's reader
    /// issues it at 406 whatever the model holds, [`load`] is this model's
    /// method and not the arrival's, and this module's own replay tests call it
    /// over a model that already holds rows. The answers are dropped as the
    /// pin's reader drops them; a repeated replay lands the same model, because
    /// each key's clear lifts the pass before it before its own appends land
    /// again.
    ///
    /// A key's clear also frees its slot, and its own append then takes the
    /// head of the free list back: the key's own slot when the clear named the
    /// point the append lands at, which is every row whose raw point is under
    /// 128 and so strips back to itself at 411, and a slot some earlier clear
    /// left when it did not. A row carrying several ids appends them all at
    /// one point after one clear, so only the first of them takes a slot and
    /// the rest find the key already there.
    pub(crate) fn load(&mut self, rows: &[crate::attachments::StoredAttachment]) {
        for row in rows {
            match row.item {
                None => {
                    let _ = self.set_attachment(row.point, Uuid::nil(), Uuid::nil());
                }
                Some(item) => {
                    let _ = self.set_attachment(row.point | 0x80, item, Uuid::nil());
                }
            }
        }
    }

    /// `AvatarAppearance.GetAttachmentForItem` (695–708): the record whose
    /// item matches, first in the pin's enumeration order, or `None`. The pin
    /// returns the stored reference and this returns a copy, as `GetAttachments`
    /// (576) does for every caller that keeps one.
    pub(super) fn get_attachment_for_item(&self, item: Uuid) -> Option<AttachmentRecord> {
        self.ordered()
            .flatten()
            .find(|record| record.item == item)
            .copied()
    }

    /// `AvatarAppearance.GetAttachpoint` (710–722): the POINT the matching
    /// record sits under — the slot's key in [`Self::slots`], which on an
    /// append is the stripped point and on a replace the point as given — and
    /// 0 when no record matches, the pin's `return 0` (721). The walk is the
    /// enumeration's and not the map's, so the point answered is the one the
    /// pin's own `foreach` meets first.
    ///
    /// No caller reaches it at this part; the pin's are the attach form's
    /// point read and the outfit rebuild, both later rows, so the gate keeps
    /// a non-test build quiet (docs/found/Q571d.md).
    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) fn get_attachpoint(&self, item: Uuid) -> i32 {
        self.slots
            .iter()
            .flatten()
            .find(|point| {
                self.points
                    .get(point)
                    .is_some_and(|list| list.iter().any(|record| record.item == item))
            })
            .copied()
            .unwrap_or(0)
    }

    /// `AvatarAppearance.DetachAttachment` (724–745): lift the record whose
    /// item matches — the first in the pin's enumeration order — and the
    /// point's entry with it once the list runs empty (736–738). The answer is
    /// the point the lifted record sat at, or `None` when there was no record;
    /// `is_some()` is the `changed` the ground form's save queue reads
    /// (`AttachmentsModule.cs`
    /// 859–861) and, from Q887, the point the explicit change record carries
    /// beside the item. The pin's method answers `bool` alone, and the point is
    /// the map key the search above already found, so carrying it out costs no
    /// second pass and no divergence: no record ever sits at point 0, since
    /// [`Self::set_attachment`] refuses it (640–641) and the login replay goes
    /// through the same refusal.
    pub(super) fn detach_attachment(&mut self, item: Uuid) -> Option<i32> {
        let point = *self.slots.iter().flatten().find(|held| {
            self.points
                .get(held)
                .is_some_and(|list| list.iter().any(|record| record.item == item))
        })?;
        // The key the search above found is still there — nothing runs
        // between the two reads — but `expect` is denied outside
        // `cfg(test)` (Cargo.toml 42, allowed only under test at
        // lib.rs 85), and the `?` says the same thing without the lint:
        // `None` is the answer the pin's caller reads as `changed == false`.
        // A miss here would mean the search above and this read disagree,
        // which the frame loop's single owner forbids.
        let list = self.points.get_mut(&point)?;
        if let Some(index) = list.iter().position(|record| record.item == item) {
            list.remove(index);
        }
        if list.is_empty() {
            self.points.remove(&point);
            self.release(point);
        }
        Some(point)
    }

    /// `AvatarAppearance.RemoveAttachment` (747–768): the same lift at one
    /// EXACT point, which the pin reads with `TryGetValue` (751) and not by
    /// search — so a record appended at the stripped point is not lifted by
    /// a call that names the raw one. Q571e1 gives it the two callers the
    /// arrival walk has at `AttachmentsModule.cs` 505 and 511, beside the pin's
    /// own in `AvatarFactoryModule`'s outfit rebuild, which stays a row of its
    /// own; the no-caller gate is gone.
    pub(super) fn remove_attachment(&mut self, point: i32, item: Uuid) -> bool {
        let Some(list) = self.points.get_mut(&point) else {
            return false;
        };
        let Some(index) = list.iter().position(|record| record.item == item) else {
            return false;
        };
        list.remove(index);
        if list.is_empty() {
            self.points.remove(&point);
            self.release(point);
        }
        true
    }

    /// `AvatarAppearance.ClearAttachments` (770–774): every record leaves.
    ///
    /// The pin's one caller is `UserAccountService.cs` 1146, the account
    /// service's wearable and attachment transfer, and not the region. In
    /// particular it is not the logout derez: `ScenePresence.ClearAttachments`
    /// (6002–6008), which `AttachmentsModule.DeRezAttachments` 572 and
    /// `DeleteAttachmentsFromScene` 591 call, clears the presence's own list and
    /// ends the attachment physics, and never reaches the appearance. The two
    /// are separate clears in the pin and stay separate here — this one is
    /// `avatar.appearance_attachments`, and the presence's list is
    /// [`Scene::clear_attachments`], which Q571h's three exits reach. Its other
    /// caller is [`Self::seed`], where the empty dictionary is not the pin's
    /// `ClearAttachments` but the one `new AvatarAppearance(map)` unpacks into
    /// (Q899).
    ///
    /// The slots go with the records and the free list with them: measured on
    /// .NET 10.0.15, a `Clear` leaves a slot an earlier `Remove` had freed
    /// unclaimed, so the next key the dictionary creates takes a new slot at
    /// the front of the entry array and not the hole (docs/found/Q899.md).
    pub(super) fn clear(&mut self) {
        self.points.clear();
        self.slots.clear();
        self.free.clear();
    }
}

/// `DetachSingleAttachmentToGround`'s no-position form (818–824) offsets
/// `new Vector3(2.5f, 0f, 0f)` by the presence's rotation and adds its
/// absolute position, and hands the positioned form `Quaternion.Identity`.
const GROUND_DROP_OFFSET: [f32; 3] = [2.5, 0.0, 0.0];
/// `Quaternion.Identity` (x, y, z, w), the form's rotation argument and the
/// value the 875 gate compares against. `pub(super)` because the frame's
/// detach tests drive the positioned form with it.
pub(super) const IDENTITY_ROTATION: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
/// `so.RemoveScriptsPermissions(4 | 2048)` (898): take and camera control,
/// the two bits the pin's own comment names ("take controls and camera
/// control"). `SlConst`'s `PERM_CONTROL_CAMERA` is 2048 and the take bit 4.
/// `pub(super)` because the inventory detach (`scene_attachment_save.rs`,
/// Q571h) runs the same call at `AttachmentsModule.cs` 927, which is before
/// its temp-branch return and so takes the two bits from a temp attachment
/// too.
pub(super) const SCRIPT_PERMISSIONS_TO_REMOVE: i32 = 4 | 2048;

impl Scene {
    // --- the ground detach (Q571d) ------------------------------------------

    /// `AttachmentsModule.DetachSingleAttachmentToGround`'s no-position form
    /// (818–824): the drop point is 2.5 m along the wearer's rotation from
    /// their absolute position, and the rotation is identity. The pin's hard
    /// cast `(ScenePresence)sp` (821) is Ferroan's pose read — every presence
    /// the frame seats carries one, an NPC seat included.
    ///
    /// `Client_OnObjectDrop` (1537–1546) is the only caller at this part, and
    /// it reads the wearer off `remoteClient.SceneAgent`, which the circuit's
    /// own agent stands in for: a circuit with no seated presence invokes
    /// nothing, and the 839 wearer check refuses a group the presence does not
    /// wear.
    pub(super) fn detach_single_attachment_to_ground(
        &mut self,
        agent: Uuid,
        local_id: u32,
        now: Instant,
    ) {
        let Some(avatar) = self.presences.get(&agent) else {
            return;
        };
        // `pos *= ((ScenePresence)sp).Rotation` is OpenMetaverse's
        // `Vector3 * Quaternion`, which Ferroan carries as one transcription
        // (`object_change::vec_mul_quat`), and `pos += sp.AbsolutePosition`
        // adds the presence's position — `ScenePresence.AbsolutePosition`
        // (784–800), the pose the frame owns.
        let offset = object_change::vec_mul_quat(GROUND_DROP_OFFSET, avatar.pose.rotation);
        let position = avatar.pose.position;
        let pos = [
            offset[0] + position[0],
            offset[1] + position[1],
            offset[2] + position[2],
        ];
        self.detach_single_attachment_to_ground_at(agent, local_id, pos, IDENTITY_ROTATION, now);
    }

    /// `AttachmentsModule.DetachSingleAttachmentToGround`'s positioned form
    /// (826–903), in the pin's order: the four refusals before the lock (828,
    /// 835, 839, 845), then under the `AttachmentsSyncLock` (852) the rez gate
    /// (854) — the pin's fifth refusal — the appearance detach and the save
    /// queue (858–861), the last-attach-point save (863), the lift and the
    /// field clears (865–869), the rezzed state (873–878), the physics re-apply
    /// (882), the rezzed stamp (884), the backup attach (885), the parcel taint
    /// (886), the undo clear (888), the inventory delete (891) and the viewer
    /// reply (892) — then past the lock the on-attach trigger (895), the
    /// permission and camera clears (898–899) and the update schedules
    /// (900–903).
    ///
    /// Five of the pin's calls have no Ferroan counterpart at this part and
    /// are recorded in [docs/found/Q571d.md](../../../../docs/found/Q571d.md):
    /// `so.AttachedAvatar = UUID.Zero` (868), the group-side wearer field Q571a
    /// does not keep; `so.AttachToBackup()` (885), the backup event's
    /// persistence subscription; `TriggerParcelPrimCountTainted()` (886), the
    /// parcel row's "not fired" stance (Q649); `rootPart.ClearUndoState()`
    /// (888), object undo which Ferroan does not hold; and
    /// `TriggerOnAttach(...)` (895) with `ResumeScripts()` (900), the event and
    /// the script resume — Ferroan's detach stops no script, so there is
    /// nothing to resume, and the script thread's resume has no asynchronous
    /// door for the frame thread to call (D6).
    ///
    /// `rootPart.SetParentLocalId(0)` (873) is the parent reset — a worn root
    /// carries the wearer's local id there from 1144's write, and the door
    /// returns the word to 0 — and `so.AbsolutePosition = absolutePos` (874)
    /// lands as the root's `group_position` inside the scene's
    /// `detach_to_ground` door, which makes the 863, 869, 873, 874, 880 and
    /// 882 writes in a single pass, because all six land inside one lock with
    /// no read between them.
    pub(super) fn detach_single_attachment_to_ground_at(
        &mut self,
        agent: Uuid,
        local_id: u32,
        absolute_pos: [f32; 3],
        absolute_rot: [f32; 4],
        now: Instant,
    ) {
        // 828–829: `if (!Enabled) return;`. The pin does not run this handler
        // at all while the module is unregistered (9439–9440 guards the
        // subscription); Ferroan's circuit posts either way and this is the
        // same answer.
        if !self.attachments.enabled() {
            return;
        }
        // 831–833: the first debug line, under the module's own level.
        if self.attachments.debug_level() > 0 {
            tracing::debug!(
                "[ATTACHMENTS MODULE]: DetachSingleAttachmentToGround() for {agent}, object {local_id}"
            );
        }
        // 835–837: `m_scene.GetGroupByPrim(soLocalId)`, and the null refusal.
        let Some(root) = self.objects.root_local(local_id) else {
            return;
        };
        // 839–840: `so.AttachedAvatar.NotEqual(sp.UUID)`. Ferroan's group side
        // carries no wearer (Q571a), so the presence's list is the read, and
        // a root is listed at most once (Q571a), which makes the membership
        // test the field comparison.
        if !self
            .presences
            .get(&agent)
            .is_some_and(|avatar| avatar.attachments.holds(root))
        {
            return;
        }
        // 842: `UUID inventoryID = so.FromItemID;`
        let from_item = self.objects.group_meta(root).0;
        // 844–846: "As per Linden spec, drop is disabled for temp attachs" —
        // a temp attachment's item id is zero, so the refusal is the nil read.
        if from_item.is_nil() {
            return;
        }
        // 848–850: the second debug line, which names the group.
        if self.attachments.debug_level() > 0 {
            let name = self
                .objects
                .group_parts(root)
                .map_or_else(String::new, |(part, _)| part.name.clone());
            tracing::debug!(
                "[ATTACHMENTS MODULE]: In DetachSingleAttachmentToGround(), object is {name}, object {local_id}, associated item is {from_item}"
            );
        }
        // The lock at 852 is structural: the frame loop owns the scene, as it
        // is for the presence's attachment list (Q571a).
        // 854–855: `CanRezObject(so.PrimCount, sp.UUID, sp.AbsolutePosition)`.
        // The prim count reaches the pin's `OnRezObject` handlers alone
        // (Scene.Permissions.cs 251–263) and Ferroan's rez gate holds no
        // handler list, so the count is not carried (docs/found/Q571d.md).
        let position = self
            .presences
            .get(&agent)
            .map_or([0.0; 3], |avatar| avatar.pose.position);
        if !self.can_rez_at(agent, position) {
            return;
        }
        // 858–861: the appearance detach, and the save queue behind it. The
        // `IsNotZero` test at 858 is tautological here — 845 refused the nil
        // — and the pin reads `changed` from the detach alone, whose Rust
        // answer is the point the lifted record sat at (Q887). That point rides
        // into the explicit change record beside the item, so a take-off made
        // while the login read failed is a change the worker can merge into the
        // rows it read back and the item does not come back at the next login.
        //
        // Q887's review FIX 2: the change bound's gate sits in front of the lift,
        // so a take-off the record cannot carry is refused and the wearer keeps
        // the item on. Refusing after the lift would leave the model saying "off"
        // and the stored row saying "on", and the item would come back at the
        // next login — the divergence this record exists to close.
        if !self.admits_attachment_change(agent) {
            return;
        }
        let lifted = self
            .presences
            .get_mut(&agent)
            .and_then(|avatar| avatar.appearance_attachments.detach_attachment(from_item));
        if let Some(point) = lifted {
            self.note_attachment_change(agent, AttachmentChange::taken_off(point, from_item));
            self.queue_appearance_save(agent, now);
        }
        // 863: `so.RootPart.Shape.LastAttachPoint = (byte)so.AttachmentPoint`,
        // read before the lift zeroes the point.
        let point = self.objects.attachment_point(root);
        // 865: `sp.RemoveAttachment(so)` — the presence list and, in Q571a's
        // door, the group-side registry and the root's point byte. 868's
        // `so.AttachedAvatar = UUID.Zero` has no Ferroan field to clear.
        self.remove_attachment(agent, root);
        // 866: `so.FromItemID = UUID.Zero`.
        self.objects.clear_from_item(root);
        // 863's write, 869's `ClearPartAttachmentData` every-part state clear,
        // 873's `SetParentLocalId(0)` parent reset, 874's position, 880's
        // `RemFlag(PrimFlags.TemporaryOnRez)` and 882's `ApplyPhysics` mark,
        // in one pass.
        self.objects.detach_to_ground(root, point, absolute_pos);
        // 875–878: `UpdateGroupRotationR`, only when the rotation is not
        // identity — the 818 form's is, so a packet drop never writes one.
        if absolute_rot != IDENTITY_ROTATION {
            self.objects.script_update_rotation(root, absolute_rot);
        }
        // 884: `rootPart.Rezzed = DateTime.Now`, so the autoreturn sweep ages
        // the rezzed object from the detach.
        self.objects.stamp_rezzed(root);
        // 891: `m_scene.InventoryService.DeleteItems(sp.UUID, uuids)` — the
        // worn item leaves the wearer's inventory — and 892:
        // `sp.ControllingClient.SendRemoveInventoryItem(inventoryID)`, which the
        // pin writes without a null check, unlike the camera clear at 913.
        //
        // Q512: the pin's 891 always runs after the wear's own copy finished,
        // because 1198–1205 takes the item out of `CopyToInventory`'s returned
        // list before it writes the id 842 reads. Ferroan's copy rides to the
        // region's worker, so a drop the same script raises can reach the delete
        // worker first and leave the wearer holding the copy and the object on
        // the ground; while that copy is unanswered both halves wait on its
        // reply, and the wearer's packet stays behind the delete as the pin's
        // two calls are ordered.
        if !self.park_worn_item_delete(from_item) {
            self.post_item_delete(agent, from_item);
            self.send_remove_inventory_item(agent, from_item);
        }
        // 898: `so.RemoveScriptsPermissions(4 | 2048)`, past the lock as the
        // pin runs it, over every part of the group.
        self.objects
            .remove_scripts_permissions(root, SCRIPT_PERMISSIONS_TO_REMOVE);
        // 899 and 911–914: `ClearScriptedCamera`, whose `?.` an absent client
        // Ferroan's `send` swallows the same way.
        self.send_clear_follow_cam_properties(agent, root);
        // 901–903: `HasGroupChanged`, the root's full update and the group's
        // terse ones.
        self.objects.mark_changed(root);
        self.offer_detached(root);
    }

    /// `AvatarFactoryModule.QueueAppearanceSave` (387–404) as the ground
    /// detach's 861 raises it: a child presence is skipped before queueing, and
    /// the entry carries the five-second deadline. The pin's
    /// `m_updateTimer.Start()` (403) has no Ferroan counterpart — the frame's
    /// tick runs [`Self::appearance_due`] every frame — and the child's
    /// debug line (394–397) stays quiet here, as [`Self::set_appearance`]'s
    /// queue-time guard does. The deadline is the same entry the appearance
    /// setter writes, so an agent holds one pending row write and a re-queue
    /// replaces it (404), which is the shape the row inherits.
    pub(super) fn queue_appearance_save(&mut self, agent: Uuid, now: Instant) {
        if self
            .presences
            .get(&agent)
            .is_some_and(|avatar| avatar.body.is_child())
        {
            return;
        }
        let timing = self.appearance.entry(agent).or_insert(AppearanceTiming {
            send: None,
            save: None,
        });
        timing.save = Some(now + APPEARANCE_SAVE_DELAY);
    }

    /// Hold a ground drop's 891–892 while the wearer's copy of the item is still
    /// in flight (Q512), and answer whether the drop is held so the caller posts
    /// nothing. The frame arms one entry per scripted wear it named an item for
    /// (`scene_attachments.rs`), and the pin needs no hold because its wear copy
    /// is synchronous (`AttachmentsModule.cs` 1198–1205), so 891's row is always
    /// already added when a drop reads 842. False — no entry for this item — is
    /// every drop the frame is not holding: a viewer's `ObjectDrop` of a group
    /// that arrived with an id, and a wear whose copy was refused.
    ///
    /// A second drop of one item cannot reach here: 866's `FromItemID` clear
    /// leaves the group reading nil at 844–846, so the entry's flag is this
    /// drop's alone.
    fn park_worn_item_delete(&mut self, item: Uuid) -> bool {
        let Some(wait) = self.attach_copy_waits.get_mut(&item) else {
            return false;
        };
        wait.drop_asked = true;
        true
    }

    /// One attachment copy's answer (Q512): the item is in the wearer's
    /// inventory, so a ground drop this frame held its 891–892 for now posts
    /// both, in the pin's order — the service delete and then the viewer's
    /// packet. An id the frame never armed is every other copy's reply, which
    /// posts its own packet through [`Self::deliver_create_update`] and holds no
    /// delete.
    pub(super) fn attach_copy_answered(&mut self, item: Uuid) {
        let Some(wait) = self.attach_copy_waits.remove(&item) else {
            return;
        };
        if !wait.drop_asked {
            return;
        }
        self.post_item_delete(wait.agent, item);
        self.send_remove_inventory_item(wait.agent, item);
    }

    /// `InventoryService.DeleteItems` (891) as one job to the region's delete
    /// worker. The pin's call is synchronous into the service connector on the
    /// module's own thread; the frame thread does not block on HTTP (D6), so
    /// the job is handed on and the worker runs it.
    ///
    /// A full queue is this queue's own bound and reports it as one: a viewer's
    /// `ObjectDrop` fills it, one job per detach the wearer asked for, so the
    /// depth is outside input and the job past
    /// [`crate::item_delete::ITEM_DELETE_JOBS`] is dropped and reported under
    /// `region.item-delete-jobs` with the agent whose delete was lost
    /// ([docs/limits/region.item-delete-jobs.md](../../../../docs/limits/region.item-delete-jobs.md)).
    /// A queue with no worker and a closed one are not that bound and no queue
    /// depth was measured, so those two drop the job with their own line
    /// carrying the item and the reason rather than borrow the id and an
    /// invented observed value — the shape [`Self::queue_save`]'s closed channel
    /// takes for the row write and `region.take-jobs` records for the copy
    /// queue's.
    fn post_item_delete(&self, agent: Uuid, item: Uuid) {
        let Some(tx) = &self.delete_tx else {
            // No delete worker holds the receiver: the region has no inventory
            // service URI, the shape [`Self::queue_save`]'s closed channel
            // takes for the row write.
            tracing::warn!(
                "ferroan-scene: the item-delete queue has no worker; the inventory delete of item {item} for {agent} was dropped without one"
            );
            return;
        };
        let job = ItemDelete {
            agent,
            items: vec![item],
        };
        match tx.try_send(job) {
            Ok(()) => {}
            Err(tokio::sync::mpsc::error::TrySendError::Full(_)) => {
                let who = agent.to_string();
                hit(&Hit {
                    id: REGION_ITEM_DELETE_JOBS,
                    kind: Kind::Hard,
                    configured: crate::item_delete::ITEM_DELETE_JOBS as u64,
                    observed: crate::item_delete::ITEM_DELETE_JOBS as u64 + 1,
                    action: Action::Drop,
                    route: "item-delete-jobs",
                    agent_id: Some(&who),
                });
            }
            Err(tokio::sync::mpsc::error::TrySendError::Closed(_)) => {
                tracing::warn!(
                    "ferroan-scene: the item-delete queue is closed; the inventory delete of item {item} for {agent} was dropped without a delete worker"
                );
            }
        }
    }

    /// `LLClientView.SendRemoveInventoryItem` (270): the worn item leaves the
    /// viewer's inventory. The frame builds the message and leaves
    /// `AgentData.SessionID` nil; the circuit stamps the viewer's own session
    /// and forces the zero coding the pin's sender sets, as it does for
    /// `RegionInfo` and `PreloadSound`.
    fn send_remove_inventory_item(&self, agent: Uuid, item: Uuid) {
        let mut message = ferroan_protocol::msgs::RemoveInventoryItem::default();
        message.agent_data.agent_id = agent;
        message.inventory_data =
            vec![ferroan_protocol::msgs::remove_inventory_item::InventoryData { item_id: item }];
        self.send(&agent, AvatarPacket::RemoveInventoryItem(Box::new(message)));
    }

    /// `AttachmentsModule.ClearScriptedCamera` (911–914):
    /// `sp.ControllingClient?.SendClearFollowCamProperties(so.UUID)` — the
    /// group's own uuid, the id `llSetCameraParams` sent, and packet 160.
    /// Ferroan's `send` swallows an absent viewer the way the pin's `?.`
    /// swallows an absent client. `pub(super)` because the inventory detach
    /// (`scene_attachment_save.rs`, Q571h) raises the same call at
    /// `AttachmentsModule.cs` 928.
    pub(super) fn send_clear_follow_cam_properties(&self, agent: Uuid, root: u32) {
        let Some(object) = self.objects.view(root).map(|view| view.part.uuid) else {
            return;
        };
        let mut message = ferroan_protocol::msgs::ClearFollowCamProperties::default();
        message.object_data.object_id = object;
        self.send(
            &agent,
            AvatarPacket::ClearFollowCamProperties(Box::new(message)),
        );
    }

    /// 902–903: `so.RootPart.ScheduleFullUpdate()` and
    /// `so.ScheduleGroupForTerseUpdate()` (4124–4131), which schedules every
    /// part. The root carries both at the pin, and its full update wins —
    /// `SendScheduledUpdates` (3636–3700) takes the full branch whenever the
    /// full bit is set — so the root is offered the full update alone and the
    /// children the terse one, which is the same two packets without a second
    /// offer for the root.
    fn offer_detached(&self, root: u32) {
        let Some((root_part, parts)) = self.objects.group_parts(root) else {
            return;
        };
        let mut offers = vec![Offer::Full(root_part.local_id)];
        offers.extend(
            parts
                .iter()
                .filter(|part| part.local_id != root_part.local_id)
                .map(|part| Offer::Terse(part.local_id)),
        );
        self.offer_edit(&offers);
    }

    /// Q571d's reaping on the region's stop: a row write still pending when the
    /// frame's loop ends is dropped and reported, never kept. The pin's own
    /// `Close` (AvatarFactoryModule.cs 158–159) is empty and loses every
    /// pending entry silently; the row requires the report and decides it as a
    /// logged loss with no limit id, carrying the agent id and the reason like
    /// the two drops above. The frame's loop reaches this on both exits —
    /// `Request::Stop` and a dropped sender — because the report sits after the
    /// loop in `run`.
    pub(super) fn report_pending_saves(&mut self) {
        for (agent, timing) in &self.appearance {
            if timing.save.is_some() {
                tracing::warn!(
                    "ferroan-scene: pending appearance change for {agent} could not be flushed - the region stopped. The change is lost."
                );
            }
        }
        self.appearance.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(seed: u128) -> Uuid {
        Uuid::from_u128(seed)
    }

    fn asset(seed: u128) -> Uuid {
        Uuid::from_u128(0x1_0000u128 + seed)
    }

    /// The points a model answers, in the order it answers them.
    fn points(worn: &AppearanceAttachments) -> Vec<i32> {
        worn.get_attachments()
            .iter()
            .map(|record| record.point)
            .collect()
    }

    /// Q571e's login replay writes the append rows at the append bit and in
    /// the order they were read, so the model holds one record per row and
    /// each point keeps its value's own id order (`IAvatarService.cs`
    /// 397–413).
    #[test]
    fn the_login_replay_writes_the_rows_in_order() {
        use crate::attachments::StoredAttachment;
        let mut worn = AppearanceAttachments::default();
        worn.load(&[
            StoredAttachment {
                point: 4,
                item: Some(item(7)),
            },
            StoredAttachment {
                point: 4,
                item: Some(item(8)),
            },
            StoredAttachment {
                point: 6,
                item: Some(item(9)),
            },
        ]);
        assert_eq!(
            worn.get_attachments(),
            vec![
                AttachmentRecord {
                    point: 4,
                    item: item(7),
                    asset: Uuid::nil(),
                },
                AttachmentRecord {
                    point: 4,
                    item: item(8),
                    asset: Uuid::nil(),
                },
                AttachmentRecord {
                    point: 6,
                    item: item(9),
                    asset: Uuid::nil(),
                },
            ]
        );
    }

    /// A row whose point the key leaves past 127 still lands at the stripped
    /// point, as the pin's `SetAttachment(point | 0x80, ...)` (411) does, and
    /// the key's clear row (406) goes in at the raw point 200, which is not
    /// the stripped point 72 the append lands at. A replay of rows the model
    /// already holds moves a record to the end of its point instead of
    /// refusing it, because the rows carry no asset id.
    #[test]
    fn the_login_replay_masks_the_point_and_moves_a_repeated_row() {
        use crate::attachments::StoredAttachment;
        let mut worn = AppearanceAttachments::default();
        worn.load(&[
            StoredAttachment {
                point: 200,
                item: None,
            },
            StoredAttachment {
                point: 200,
                item: Some(item(7)),
            },
        ]);
        assert_eq!(worn.get_attachpoint(item(7)), 72);

        worn.load(&[
            StoredAttachment {
                point: 4,
                item: Some(item(8)),
            },
            StoredAttachment {
                point: 4,
                item: Some(item(7)),
            },
        ]);
        assert_eq!(
            worn.get_attachments(),
            vec![
                AttachmentRecord {
                    point: 4,
                    item: item(8),
                    asset: Uuid::nil(),
                },
                AttachmentRecord {
                    point: 4,
                    item: item(7),
                    asset: Uuid::nil(),
                },
            ],
            "the repeated row moved to the end of its point and left 72"
        );
    }

    /// The "empty and extended slots" fixture's rows at the model
    /// (`fixtures/avatar/appearance.json`): two keys that parse to the same
    /// point, each carrying its clear (406), leave the last key's item alone
    /// at the point — the fixture records `…0032` as the whole appearance.
    #[test]
    fn a_replay_of_two_keys_at_one_point_keeps_the_last() {
        use crate::attachments::StoredAttachment;
        let mut worn = AppearanceAttachments::default();
        worn.load(&[
            StoredAttachment {
                point: 5,
                item: None,
            },
            StoredAttachment {
                point: 5,
                item: Some(item(5)),
            },
            StoredAttachment {
                point: 5,
                item: Some(item(6)),
            },
            StoredAttachment {
                point: 5,
                item: None,
            },
            StoredAttachment {
                point: 5,
                item: Some(item(32)),
            },
        ]);
        assert_eq!(
            worn.get_attachments(),
            vec![AttachmentRecord {
                point: 5,
                item: item(32),
                asset: Uuid::nil(),
            }],
            "the second key's clear lifted the first's appends"
        );
    }

    /// A clear row on its own lifts what a first replay left: `Request::Arrive`
    /// replays onto the existing model, so a point the new reply clears does
    /// not stay populated.
    #[test]
    fn a_clear_row_lifts_the_rows_a_first_replay_left() {
        use crate::attachments::StoredAttachment;
        let mut worn = AppearanceAttachments::default();
        worn.load(&[
            StoredAttachment {
                point: 5,
                item: None,
            },
            StoredAttachment {
                point: 5,
                item: Some(item(5)),
            },
        ]);
        assert_eq!(worn.get_attachments().len(), 1);

        worn.load(&[StoredAttachment {
            point: 5,
            item: None,
        }]);
        assert!(
            worn.get_attachments().is_empty(),
            "the second replay's clear lifted the first's record"
        );
    }

    /// `SetAttachment` at a point nothing wears creates the record and
    /// answers true (634, 687).
    #[test]
    fn a_set_at_a_free_point_writes_the_record() {
        let mut worn = AppearanceAttachments::default();
        assert!(worn.set_attachment(4, item(7), asset(7)));
        assert_eq!(
            worn.get_attachments(),
            vec![AttachmentRecord {
                point: 4,
                item: item(7),
                asset: asset(7),
            }]
        );
        assert_eq!(worn.get_attachpoint(item(7)), 4);
    }

    /// `SetAttachment` answers false at point 0 (640–641) and at a nil item
    /// writes nothing, while a nil item at a worn point removes the whole
    /// point and answers whether it was there (645–646).
    #[test]
    fn the_nil_item_and_zero_point_refusals() {
        let mut worn = AppearanceAttachments::default();
        assert!(!worn.set_attachment(0, item(7), asset(7)));
        assert!(worn.get_attachments().is_empty());
        assert!(!worn.set_attachment(4, Uuid::nil(), asset(7)));

        assert!(worn.set_attachment(4, item(7), asset(7)));
        // 645–646 answers the dictionary's own `Remove`, so a point that is
        // there answers true and takes the whole list with it — the item that
        // was under the key is not the item the call names.
        assert!(worn.set_attachment(4, Uuid::nil(), asset(7)));
        assert!(worn.get_attachments().is_empty(), "the point left with it");
        assert!(
            !worn.set_attachment(4, Uuid::nil(), asset(7)),
            "and stays gone"
        );
    }

    /// The nil-item branch removes the key AS GIVEN (649), so an append-bit
    /// point lifts nothing: the record sits under the stripped key and the
    /// call names the raw one.
    #[test]
    fn the_nil_item_branch_reads_the_raw_point() {
        let mut worn = AppearanceAttachments::default();
        // 0x80 | 4 appends at the stripped point 4 (675–680).
        assert!(worn.set_attachment(4 | 0x80, item(7), asset(7)));
        assert_eq!(worn.get_attachpoint(item(7)), 4);
        assert!(!worn.set_attachment(4 | 0x80, Uuid::nil(), asset(7)));
        assert_eq!(worn.get_attachments().len(), 1, "the record stayed");
        assert!(worn.set_attachment(4, Uuid::nil(), asset(7)));
        assert!(worn.get_attachments().is_empty());
    }

    /// An item already attached with a non-zero asset at the same stripped
    /// point is refused and answers false (661–665), which is the login
    /// replay's second pass and the viewer's double attach.
    #[test]
    fn an_attached_item_with_an_asset_is_refused() {
        let mut worn = AppearanceAttachments::default();
        assert!(worn.set_attachment(4, item(7), asset(7)));
        assert!(!worn.set_attachment(4, item(7), asset(9)));
        assert_eq!(
            worn.get_attachments(),
            vec![AttachmentRecord {
                point: 4,
                item: item(7),
                asset: asset(7),
            }],
            "the refusal changed nothing"
        );
        // The append bit does not lift the refusal: 0x80 | 4 strips to the
        // same point the record sits under (661).
        assert!(!worn.set_attachment(4 | 0x80, item(7), asset(9)));
    }

    /// A record with no asset is carried on with rather than refused (the
    /// comment at 648–653), and a record at another point moves: it is
    /// detached first (668–670) so the append below cannot add a second one.
    #[test]
    fn an_assetless_record_is_carried_and_a_moved_one_detaches_first() {
        let mut worn = AppearanceAttachments::default();
        assert!(worn.set_attachment(4, item(7), Uuid::nil()));
        assert!(worn.set_attachment(4, item(7), asset(7)), "the asset lands");
        assert_eq!(worn.get_attachments().len(), 1);
        assert_eq!(worn.get_attachpoint(item(7)), 4);

        // The move: the same item at point 5, so the point-4 record leaves.
        assert!(worn.set_attachment(5, item(7), asset(7)));
        assert_eq!(worn.get_attachments().len(), 1, "one record, not two");
        assert_eq!(worn.get_attachpoint(item(7)), 5);
    }

    /// `AppendAttachment` skips a duplicate item at the same point (597–601)
    /// and appends a second record beside a different item's (603). The skip
    /// is reached over `append` itself and not through `SetAttachment`, which
    /// cannot get there: 661–665 refuses the same item at the same stripped
    /// point while its record carries an asset, and 668–670 lifts the record
    /// before the append when it does not, so the list never holds the item a
    /// later append would skip.
    #[test]
    fn an_append_skips_a_duplicate_item_at_its_point() {
        let mut worn = AppearanceAttachments::default();
        assert!(worn.set_attachment(4 | 0x80, item(7), asset(7)));
        // 663–664: the record already carries an asset at the stripped point,
        // so the second set is refused and answers false, and the record's
        // asset is untouched.
        assert!(!worn.set_attachment(4 | 0x80, item(7), asset(8)));
        assert_eq!(worn.get_attachments()[0].asset, asset(7));

        // The skip itself, over the door that reaches it.
        worn.append(AttachmentRecord::new(4, item(7), asset(8)));
        assert_eq!(worn.get_attachments().len(), 1, "the duplicate was skipped");

        // A different item at the same point appends beside it.
        worn.append(AttachmentRecord::new(4, item(8), asset(8)));
        let records = worn.get_attachments();
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].item, item(7), "insertion order inside a point");
        assert_eq!(records[1].item, item(8));

        // The replace branch drops the list instead: one record at the point.
        assert!(worn.set_attachment(4, item(9), asset(9)));
        assert_eq!(worn.get_attachments().len(), 1);
        assert_eq!(worn.get_attachments()[0].item, item(9));
    }

    /// `DetachAttachment` lifts the record and the empty point with it
    /// (724–745), answers `None` for an item nothing wears (744) — which is the
    /// `false` its `changed` callers read — and leaves the other records at a
    /// point that still carries one. What it answers on a hit is the point the
    /// record sat at (Q887), which is the map key and so the stripped point on
    /// an append.
    #[test]
    fn a_detach_lifts_the_record_and_the_empty_point() {
        let mut worn = AppearanceAttachments::default();
        assert!(worn.set_attachment(4 | 0x80, item(7), asset(7)));
        assert!(worn.set_attachment(4 | 0x80, item(8), asset(8)));
        assert_eq!(worn.detach_attachment(item(7)), Some(4));
        let records = worn.get_attachments();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].item, item(8));
        assert_eq!(worn.detach_attachment(item(7)), None, "already lifted");
        assert_eq!(worn.detach_attachment(item(9)), None, "never worn");
        assert_eq!(worn.detach_attachment(item(8)), Some(4));
        assert!(worn.get_attachments().is_empty());
    }

    /// `GetAttachpoint` answers the map's key and 0 for an item nothing
    /// wears (710–722).
    #[test]
    fn the_attachpoint_is_the_key_and_zero_is_the_miss() {
        let mut worn = AppearanceAttachments::default();
        assert_eq!(worn.get_attachpoint(item(7)), 0);
        assert!(worn.set_attachment(4 | 0x80, item(7), asset(7)));
        assert_eq!(worn.get_attachpoint(item(7)), 4, "the stripped key");
        assert!(worn.set_attachment(6, item(8), asset(8)));
        assert_eq!(worn.get_attachpoint(item(8)), 6);
    }

    /// `RemoveAttachment` reads one EXACT point with `TryGetValue` (751) and
    /// lifts nothing at another (747–768).
    #[test]
    fn a_remove_reads_the_exact_point() {
        let mut worn = AppearanceAttachments::default();
        assert!(worn.set_attachment(4, item(7), asset(7)));
        assert!(!worn.remove_attachment(5, item(7)), "another point");
        assert!(!worn.remove_attachment(4, item(8)), "another item");
        assert!(worn.remove_attachment(4, item(7)));
        assert!(worn.get_attachments().is_empty());
    }

    /// `ClearAttachments` (770–774) empties the model and every point goes.
    #[test]
    fn a_clear_empties_every_point() {
        let mut worn = AppearanceAttachments::default();
        assert!(worn.set_attachment(4, item(7), asset(7)));
        assert!(worn.set_attachment(6, item(8), asset(8)));
        worn.clear();
        assert!(worn.get_attachments().is_empty());
        assert_eq!(worn.get_attachpoint(item(7)), 0);
    }

    /// `GetAttachments` walks the points in the pin's enumeration order
    /// (568–580), which is the order of the dictionary's own entry array: the
    /// order the keys were first reached, while no removal has freed a slot for
    /// reuse. Ferroan's map walks in sorted key order and so the two disagree
    /// whenever the points are first worn out of ascending order;
    /// docs/found/Q571d.md recorded that divergence and Q899 FIX 7 closed it,
    /// because `crate::appearance_data::pack` now writes this sequence into the
    /// appearance row (`AvatarAppearance.cs` 859–866) and the pin's own `Unpack`
    /// (1049–1062) appends it back in the order it reads.
    /// Nothing else at this part reads the order: the lift at 724 takes the
    /// first record whose item matches and an item sits at one point only, the
    /// report at 223–251 prints the presence's list and not this one, and the
    /// bound at 703 counts. None of the three rows lifts a point either, so the
    /// free list stays empty and this test does not reach it; the next one does.
    #[test]
    fn the_records_walk_in_the_order_the_keys_were_first_reached() {
        let mut worn = AppearanceAttachments::default();
        assert!(worn.set_attachment(6, item(8), asset(8)));
        assert!(worn.set_attachment(4, item(7), asset(7)));
        assert!(worn.set_attachment(5 | 0x80, item(9), asset(9)));
        let records = worn.get_attachments();
        assert_eq!(
            records.iter().map(|record| record.item).collect::<Vec<_>>(),
            vec![item(8), item(7), item(9)],
            "point 6 was reached first, so the pin enumerates it first"
        );
        assert_eq!(
            records
                .iter()
                .map(|record| record.point)
                .collect::<Vec<_>>(),
            vec![6, 4, 5],
            "the append's record carries the stripped point, not the raw 0x85"
        );
    }

    /// The pin's free list, which is what puts a lifted point back where it was.
    ///
    /// A `Remove` hands the dictionary's slot back and the next key it creates
    /// takes the head of that list, so a point lifted and worn again returns to
    /// the slot it left rather than to the end, and two points lifted and worn
    /// again swap places. Both figures are measured on the pin's own runtime
    /// rather than reasoned from `Dictionary`'s source and recorded in
    /// docs/found/Q899.md; [`AppearanceAttachments`] carries the list as
    /// [`Self::slots`] and [`Self::free`]. The move case separates a model that
    /// pushes a re-added point to the end from one that keeps the key's slot, and
    /// the swap case separates a list that fills the first hole from the pin's
    /// last-in first-out one: the two orders answer `4, 6, 8` and `8, 6, 4` on
    /// the same three removals and re-additions.
    #[test]
    fn a_lift_returns_its_point_to_its_own_slot_and_a_pair_of_lifts_swap() {
        // The move: an item lifted off point 6 and worn again at 12 lands where 6
        // was, between 4 and 8, and a model that pushed it to the end answers
        // 4, 8, 10, 12 instead.
        let mut worn = AppearanceAttachments::default();
        for (point, seed) in [(4, 1), (6, 2), (8, 3), (10, 4)] {
            assert!(worn.set_attachment(point, item(seed), asset(seed)));
        }
        assert_eq!(points(&worn), vec![4, 6, 8, 10]);
        assert_eq!(worn.detach_attachment(item(2)), Some(6));
        assert_eq!(points(&worn), vec![4, 8, 10], "the lift leaves the slot");
        assert!(worn.set_attachment(12 | 0x80, item(2), asset(2)));
        assert_eq!(
            points(&worn),
            vec![4, 12, 8, 10],
            "the re-wear took the slot 6 left"
        );

        // Last in, first out: 4 and 8 both leave and 8 leaves last, so 4 takes
        // the slot 8 left and 8 takes the slot 4 left, and the two swap. A list
        // that filled the first hole answers 4, 6, 8 here.
        let mut swapped = AppearanceAttachments::default();
        for (point, seed) in [(4, 1), (6, 2), (8, 3)] {
            assert!(swapped.set_attachment(point, item(seed), asset(seed)));
        }
        assert!(swapped.remove_attachment(4, item(1)));
        assert!(swapped.remove_attachment(8, item(3)));
        assert_eq!(points(&swapped), vec![6]);
        assert!(swapped.set_attachment(4 | 0x80, item(1), asset(1)));
        assert!(swapped.set_attachment(8 | 0x80, item(3), asset(3)));
        assert_eq!(
            points(&swapped),
            vec![8, 6, 4],
            "the free list is last-in first-out, so 4 and 8 traded slots"
        );

        // A clear resets the list with everything else, so the holes two removals
        // left go with it and the entry array starts again. 6 and 10 both leave
        // and 10 leaves last; after the clear, 6 and 10 are new keys and take the
        // two slots at the front while 8 keeps the one it never gave up. A model
        // that kept the freed slots answers 10, 8, 6 here, because 10 would take
        // slot 2 and 6 slot 0.
        let mut reset = AppearanceAttachments::default();
        for (point, seed) in [(6, 1), (8, 2), (10, 3)] {
            assert!(reset.set_attachment(point, item(seed), asset(seed)));
        }
        assert!(reset.remove_attachment(6, item(1)));
        assert!(reset.remove_attachment(10, item(3)));
        assert_eq!(points(&reset), vec![8]);
        reset.clear();
        assert!(reset.get_attachments().is_empty());
        assert!(reset.set_attachment(6, item(1), asset(1)));
        assert!(reset.set_attachment(10, item(3), asset(3)));
        assert!(reset.set_attachment(8, item(2), asset(2)));
        assert_eq!(
            points(&reset),
            vec![6, 10, 8],
            "the clear left no slot to reuse, so 8 holds the slot it never gave up"
        );
    }
}
