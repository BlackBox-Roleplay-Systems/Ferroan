// Copyright (c) 2026 Legion Builds
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Also cited, under its own notice (BSD-3-Clause (Halcyon)):
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs.
// Also cited, under its own notice (Apache-2.0):
//   Source/InWorldz.Phlox/Types/LSLList.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/Phlox.ScriptEngine/SlConst.cs
//   Tests/InWorldz.Phlox.Tests/ReturnObjectsTests.cs
//   Source/InWorldz.Phlox/Types/LSLList.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q456's return-object bindings: the grant that gates both returns, the
//! two selections, and the region's hourly return charge.
//!
//! The pin's bodies are `LSLSystemAPI.cs` 14737-14816
//! (`llReturnObjectsByOwner`) and 14818-14874 (`llReturnObjectsByID`) at
//! Pin10 7dbaf74dd6, over the nine helpers both share:
//! `CheckReturnPermission` (14612-14623), `IsInGroupOwnersRole`
//! (14626-14636), `MayReturnOnParcel` (14646-14647),
//! `IsEstateOwnerOrManager` (14649-14650), `IsExemptFromReturn`
//! (14655-14656), the `ReturnThrottle` (14662-14668),
//! `ReturnGroupsToOwners` (14676-14710), `ReturnScriptItem`
//! (14713-14719) and `ReturnObjectsError` (14725-14735). The scope values
//! are `SlConst.cs` 168-170 — 1, 2 and **4**, not 3 — the codes
//! `SlConst.cs` 88-92 and the permission bit `SlConst.cs` 216. The pin's own
//! test for both functions is `Tests/InWorldz.Phlox.Tests/ReturnObjectsTests.cs`.
//!
//! The selection and the decision ride the machinery Q657's parcel return
//! built: [`StoredScene::return_candidates`] and
//! [`StoredScene::return_candidate_of_uuid`] for the walk,
//! [`ParcelMap::at_metres`] for the land channel's `GetLandObject`,
//! [`ParcelMap::is_estate_staff`] for `IsEstateManagerOrOwner`, and
//! [`Scene::return_objects`] — the one derez-copy door the parcel return and
//! the autoreturn sweep use — for the return itself. What the pin's
//! `ReturnGroupsToOwners` adds over that door is the hourly charge, and this
//! file ports it.
//!
//! Three of the pin's steps have no Ferroan counterpart and are recorded in
//! [docs/found/Q456.md](../../../../docs/found/Q456.md) rather than invented:
//! the `World.AddReturn` record between the charge and the `DeRezObjects`
//! (Q657 deferred it, the `Backup` instant-message drain having no owner),
//! the one-`DeRezObjects`-per-object call the pin makes after the charge
//! (Ferroan batches one job for every admitted root, the shape Q657's door
//! already takes), and `IsInGroupOwnersRole`'s `IGroupsModule` — the frame
//! reaches no groups module, so a group-owned script's grant is refused as
//! the pin answers with no module, which is the case the plan says a row
//! records until a Phase 5 row supplies it.
//!
//! The throttle's own clock is a parameter, not a read: [`ReturnThrottle`]
//! takes the `Instant` from its caller so the charge is testable without
//! waiting an hour, and the region's capacity is
//! [`ParcelRegion::object_capacity`], the `RegionInfo.ObjectCapacity` the
//! pin reads (14693).

use super::*;
use crate::parcels::returning::ReturnCandidate;

/// `SlConst.PERMISSION_RETURN_OBJECTS` (`SlConst.cs` 216 at Pin10, `0x10000`):
/// the bit the grant gates both returns on (`LSLSystemAPI.cs` 14614). SL:
/// "If the script is owned by an agent, PERMISSION_RETURN_OBJECTS may be
/// granted by the owner. If the script is owned by a group, this permission
/// may be granted by an agent belonging to the group's 'Owners' role."
const PERM_RETURN_OBJECTS: i32 = 65_536;

/// `SlConst.OBJECT_RETURN_PARCEL` (`SlConst.cs` 168 at Pin10): the script's
/// own parcel only (14765-14770).
const OBJECT_RETURN_PARCEL: i32 = 1;
/// `SlConst.OBJECT_RETURN_PARCEL_OWNER` (`SlConst.cs` 169 at Pin10): every
/// parcel the script's owner owns (14771-14776).
const OBJECT_RETURN_PARCEL_OWNER: i32 = 2;
/// `SlConst.OBJECT_RETURN_REGION` (`SlConst.cs` 170 at Pin10): the whole
/// region, and only for an estate owner or manager (14777-14781). The value
/// is **4**; the pin's scope test at 14750 admits these three and no other,
/// so a `3` is `ERR_MALFORMED_PARAMS`.
const OBJECT_RETURN_REGION: i32 = 4;

/// `SlConst.ERR_GENERIC` (`SlConst.cs` 88 at Pin10).
const ERR_GENERIC: i32 = -1;
/// `SlConst.ERR_PARCEL_PERMISSIONS` (`SlConst.cs` 89 at Pin10): "Permission
/// lacked to perform task on specified parcel."
const ERR_PARCEL_PERMISSIONS: i32 = -2;
/// `SlConst.ERR_MALFORMED_PARAMS` (`SlConst.cs` 90 at Pin10).
const ERR_MALFORMED_PARAMS: i32 = -3;
/// `SlConst.ERR_RUNTIME_PERMISSIONS` (`SlConst.cs` 91 at Pin10).
const ERR_RUNTIME_PERMISSIONS: i32 = -4;
/// `SlConst.ERR_THROTTLED` (`SlConst.cs` 92 at Pin10): the hourly charge has
/// no room for any object of the call.
const ERR_THROTTLED: i32 = -5;

/// `ReturnThrottleWindow` (`LSLSystemAPI.cs` 14668 at Pin10): the rolling hour
/// over which the region's charge accumulates.
const RETURN_THROTTLE_WINDOW: std::time::Duration = std::time::Duration::from_secs(3_600);

/// The pin's `ReturnThrottle` (`LSLSystemAPI.cs` 14662-14668 at Pin10), keyed
/// by the scene: SL "Throttled at max parcel land impact capacity region-wide
/// per hour", which the pin reads as `World.RegionInfo.ObjectCapacity`
/// (14693), the most any parcel can hold. One entry per returned group, its
/// prim count and the instant it was charged; the total is the sum the entries
/// still inside the window carry.
///
/// The clock is a parameter so the charge is testable without waiting an hour,
/// and the total is `i64` because the pin's `Total` and `PrimCount` are both
/// `int` and the comparison at 14696 is done in `int` arithmetic.
#[derive(Debug)]
pub(super) struct ReturnThrottle {
    /// The charges still inside the window, oldest first.
    returned: std::collections::VecDeque<(std::time::Instant, i64)>,
    /// The sum of the charges inside the window.
    total: i64,
}

impl ReturnThrottle {
    /// An empty charge, as the pin's `ConditionalWeakTable` factory builds it
    /// (14687). `pub(super)`: the region's open path builds the scene's.
    pub(super) fn new() -> Self {
        Self {
            returned: std::collections::VecDeque::new(),
            total: 0,
        }
    }

    /// Drop the charges the window has passed and take their prims off the
    /// total, as 14691-14692 does: an entry exactly an hour old has gone.
    /// `pub(super)` for the replay's own charge test, which drives the window
    /// with synthetic instants instead of waiting an hour.
    pub(super) fn expire(&mut self, now: std::time::Instant) {
        while let Some((at, prims)) = self.returned.front().copied() {
            if now.saturating_duration_since(at) < RETURN_THROTTLE_WINDOW {
                break;
            }
            self.returned.pop_front();
            self.total -= prims;
        }
    }

    /// Charge `prims` against `capacity`, answering whether there was room
    /// (14696-14698). A false answer stops the caller's walk where the pin's
    /// `break` does: the groups before it stay charged and returned, and the
    /// one it stopped at does not. `pub(super)` for the replay's own charge
    /// test.
    pub(super) fn charge(&mut self, now: std::time::Instant, capacity: i64, prims: i64) -> bool {
        self.expire(now);
        if self.total + prims > capacity {
            return false;
        }
        self.total += prims;
        self.returned.push_back((now, prims));
        true
    }

    /// Undo the `count` most recent charges: the window loses their entries
    /// and the total loses their prims. The pin has no counterpart — its
    /// cannot-copy check (14679-14683) answers before any charge — and this
    /// is `charge`'s mirror on the one path that can fail after charging:
    /// the queue's refusal. The last `count` entries are exactly the
    /// refusing call's charges: `return_throttle` is charged at the one site
    /// in `return_groups_to_owners`, that site's loop holds the lock across
    /// the whole walk, and the frame thread (D6) is the only thread that
    /// charges, so nothing can interleave between the walk and the refund.
    /// `pub(super)` for the refusing call's arm.
    pub(super) fn refund(&mut self, count: usize) {
        for _ in 0..count {
            if let Some((_, prims)) = self.returned.pop_back() {
                self.total -= prims;
            }
        }
    }
}

/// The three facts one call reads off `m_host` and its group, resolved once:
/// the pin's body reads them at 14744-14755 and again inside the walk at
/// 14853, and a part that moves under a script's own call is not a case the
/// pin models.
struct ReturnHost {
    /// `m_host.ParentGroup.RootPart.LocalId`: the group the call belongs to,
    /// the one `llReturnObjectsByID` may return to itself (14853).
    root: u32,
    /// `m_host.OwnerID` — the script's owner, which for a deeded object is the
    /// group (14618).
    owner_id: Uuid,
    /// `m_host.GroupID`, the deeded test at 14619.
    group_id: Uuid,
    /// `m_host.ParentGroup.AbsolutePosition`, the parcel the scope reads
    /// (14755).
    position: [f32; 3],
    /// The script's own item's `PermsGranter` (14614).
    granter: Uuid,
    /// The script's own item's `PermsMask` (14614).
    mask: i32,
}

impl Scene {
    // ── The Q456 return-object bindings ───────────────────────────────────

    /// The pin's `ReturnScriptItem` (14713-14719) and the three `m_host` reads
    /// that gate both bodies: `None` is the pin's null item — a part the scene
    /// no longer resolves, one it hides, an item the part does not hold or one
    /// that is not a script item — and the two bodies answer it differently
    /// (14745 and 14824), both with the same shout.
    ///
    /// The grant is [`StoredScene::part_item_grant`]'s, the resolution Q476's
    /// `GetInventorySelf` path established: the item the call names, and only
    /// one whose asset type is `AssetType.LSLText`. Unlike
    /// [`Scene::scene_script_grant`] this answers a **nil granter** rather than
    /// refuse the call, because the pin's two answers differ: a null item is
    /// `ERR_GENERIC` with "No item found from which to run script", and an
    /// item whose granter is zero or whose mask lacks the bit is
    /// `ERR_RUNTIME_PERMISSIONS` with "No permissions to return objects"
    /// (14614-14615, 14727-14733).
    fn return_host(&self, call: &SceneCall) -> Option<ReturnHost> {
        let local_id = self.scene_owner_local(&call.owner)?;
        let item_id = call.item?;
        let (granter, mask) = self.objects.part_item_grant(local_id, item_id)?;
        let part = self.objects.script_part(local_id)?;
        let facts = self.objects.describe(local_id)?;
        let pose = self.objects.part_pose(local_id)?;
        Some(ReturnHost {
            root: facts.root_local_id,
            owner_id: part.owner_id,
            group_id: part.group_id,
            position: pose.root_position,
            granter,
            mask,
        })
    }

    /// `CheckReturnPermission` (`LSLSystemAPI.cs` 14612-14623 at Pin10): the
    /// bit and a non-zero granter at all, then who granted it. The script's
    /// owner is its object's owner — a group for a deeded object — and an
    /// agent-owned script takes the grant from that owner alone; a group-owned
    /// one takes it from an agent holding the group's Owners role.
    ///
    /// The Owners-role leg has no Ferroan counterpart: `IsInGroupOwnersRole`
    /// (14626-14636) asks `World.RequestModuleInterface<IGroupsModule>()` for
    /// the group record and the role-member pairs, and the frame reaches no
    /// groups module — the region's is in another crate and the viewer's login
    /// powers map carries no role identity. The pin answers `false` with no
    /// module (14630), so a group-owned script's grant is refused here exactly
    /// as it is refused at the pin with none registered, which is the case the
    /// stage-2 plan says a row records. docs/found/Q456.md records it.
    fn check_return_permission(&self, host: &ReturnHost) -> i32 {
        if host.mask & PERM_RETURN_OBJECTS == 0 || host.granter.is_nil() {
            return ERR_RUNTIME_PERMISSIONS;
        }
        let group_owned = !host.group_id.is_nil() && host.owner_id == host.group_id;
        if !group_owned {
            return if host.granter == host.owner_id {
                0
            } else {
                ERR_RUNTIME_PERMISSIONS
            };
        }
        // `IsInGroupOwnersRole(host.granter, host.GroupID)` (14622): no groups
        // module answers false, as 14630 does.
        ERR_RUNTIME_PERMISSIONS
    }

    /// `MayReturnOnParcel` (`LSLSystemAPI.cs` 14646-14647 at Pin10): the
    /// script's owner may return objects over this parcel when it owns the
    /// parcel or is the estate owner or an estate manager. SL's
    /// `llReturnObjectsByID` page is followed over Halcyon's: an estate owner
    /// or manager acts on any parcel of the region, which the pin's own test
    /// `AnEstateManagersScriptReturnsOnAParcelItDoesNotOwn` records.
    fn may_return_on_parcel(&self, parcel_owner: Uuid, host: &ReturnHost) -> bool {
        parcel_owner == host.owner_id || self.is_estate_owner_or_manager(host.owner_id)
    }

    /// `IsEstateOwnerOrManager` (`LSLSystemAPI.cs` 14649-14650 at Pin10):
    /// `RegionInfo.EstateSettings.IsEstateManagerOrOwner`, which Ferroan holds
    /// as [`ParcelMap::is_estate_staff`]. A zero id is never staff, as the
    /// pin's `!id.IsZero()` guard says.
    fn is_estate_owner_or_manager(&self, id: Uuid) -> bool {
        !id.is_nil()
            && self
                .parcels
                .as_ref()
                .is_some_and(|parcels| parcels.is_estate_staff(id))
    }

    /// `IsExemptFromReturn` (`LSLSystemAPI.cs` 14655-14656 at Pin10): SL "Parcel
    /// owner, estate owner and estate managers can not have their objects
    /// returned by this method." The parcel's owner and any estate staff are
    /// exempt; `llReturnObjectsByID` lifts it for the calling object alone
    /// (14853).
    fn is_exempt_from_return(&self, object_owner: Uuid, parcel_owner: Uuid) -> bool {
        object_owner == parcel_owner || self.is_estate_owner_or_manager(object_owner)
    }

    /// `ReturnObjectsError` (`LSLSystemAPI.cs` 14725-14735 at Pin10): Halcyon's
    /// `finally` — the `LSLError` the pin shouts for each failure code it
    /// reports, and the code returned as it was. The four texts are the pin's.
    /// A plain `SceneAnswer::Value` carries no shout, which is the shape of the
    /// three returns that call the code bare (14741, 14751, 14861).
    fn return_objects_error(&self, rc: i32) -> SceneAnswer {
        let body = match rc {
            ERR_GENERIC => "No parcel found for permissions to return objects",
            ERR_PARCEL_PERMISSIONS => "No parcel/region permission to return objects",
            ERR_RUNTIME_PERMISSIONS => "No permissions to return objects",
            ERR_MALFORMED_PARAMS => "Bad parameters on scripted call to return objects",
            _ => return SceneAnswer::Value(SceneValue::Int(rc)),
        };
        SceneAnswer::ValueDelayed {
            value: SceneValue::Int(rc),
            // `LSLError` is `ScriptShoutError("LSL Runtime Error: " + msg)`
            // (277), so the line carries that leg and `ShoutError`'s own
            // `Script error: ` in front of it (658-663), and the wrapper's
            // pause rides with it: `ScriptShoutError` is `ShoutError` and then
            // `ChatSleep` (269-273, gated at 258-261), so `sleep_ms` is
            // `crate::sleeps::chat_sleep` of this region's switch. Q367's
            // dialog family booked the pause to P4.23's throttle in
            // `lsl_runtime_shout`'s doc and Q558's `search_inventory_refusal`
            // (`frame.rs` 30119) carried prefix and pause; this row pays the
            // booking, so the two readings `docs/found/Q456.md` records are
            // one, and the bare `ShoutError` refusals beside these stay zero.
            sleep_ms: crate::sleeps::chat_sleep(self.chat_throttle),
            shout: Some(crate::notecard::script_error_shout(&format!(
                "LSL Runtime Error: {body}"
            ))),
        }
    }

    /// The shout and the code of the pin's null item (14745, 14824):
    /// `LSLError("No item found from which to run script")` answered
    /// `ERR_GENERIC`, so the same prefix, the same wrapper and the same
    /// `chat_sleep` `sleep_ms` as `return_objects_error`'s four.
    fn return_no_item(&self) -> SceneAnswer {
        SceneAnswer::ValueDelayed {
            value: SceneValue::Int(ERR_GENERIC),
            sleep_ms: crate::sleeps::chat_sleep(self.chat_throttle),
            shout: Some(crate::notecard::script_error_shout(
                "LSL Runtime Error: No item found from which to run script",
            )),
        }
    }

    /// `ReturnGroupsToOwners` (`LSLSystemAPI.cs` 14676-14710 at Pin10): charge
    /// the region's hourly window, then hand the charged groups to the frame's
    /// return door. The count answered is the number of objects handed to the
    /// return, `ERR_THROTTLED` when the charge stopped it before any, or
    /// `ERR_GENERIC` when the queue refused the job — and on that refusal this
    /// call's charges roll back, because the pin's cannot-copy check answers
    /// before any charge and its charge runs only for the groups the next loop
    /// hands to `DeRezObjects` (14694-14707).
    ///
    /// Two of the pin's steps have no counterpart and
    /// [docs/found/Q456.md](../../../../docs/found/Q456.md) records both. The
    /// `World.AddReturn` record at 14700 is Q657's deferral — the `Backup`
    /// instant-message drain has no Ferroan owner — so no return notification
    /// goes out here, as none does on the parcel path. And the pin calls
    /// `World.DeRezObjects` once per object (14706-14707) so that one call
    /// cannot fold an owner's objects into one inventory item; Ferroan's door
    /// takes one job for every admitted root, the batch shape Q657's parcel
    /// return and the autoreturn sweep already ride.
    ///
    /// The pin's "no inventory access module" refusal (14679-14683) has no
    /// Ferroan module interface to test: the counterpart is the derez-copy
    /// queue, whose closed end is a region with no inventory service to copy
    /// into — the same refusal, `ERR_GENERIC`, and the full reservation
    /// reports `region.take-jobs` where it refuses. As the pin's check answers
    /// before it charges, the refusal's arm answers with the window as it was:
    /// the call's charges roll back and the object stays in the scene, so no
    /// later call in the same hour is throttled for an object that never
    /// returned.
    fn return_groups_to_owners(&mut self, groups: &[ReturnCandidate]) -> i32 {
        if groups.is_empty() {
            return 0;
        }
        let now = std::time::Instant::now();
        let capacity = i64::from(self.parcel_region.object_capacity);
        let mut charged: Vec<ReturnCandidate> = Vec::with_capacity(groups.len());
        let mut throttled = false;
        {
            let mut throttle = self
                .return_throttle
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            for group in groups {
                // `grp.PrimCount` (14696): the group's part count, which
                // `group_locals` answers root first for a stored group and in
                // link order for a runtime linkset (Q71's resolution).
                let prims = i64::from(
                    self.objects
                        .group_locals(group.root)
                        .map_or(1, |locals| locals.len() as u32),
                );
                if !throttle.charge(now, capacity, prims) {
                    throttled = true;
                    break;
                }
                charged.push(group.clone());
            }
        }
        if charged.is_empty() {
            return if throttled { ERR_THROTTLED } else { 0 };
        }
        match self.return_objects(Uuid::nil(), &charged) {
            ReturnOutcome::Rode => charged.len() as i32,
            // The queue refused the job: the reservation was full or the
            // channel closed, the pin's no-module answer's Ferroan counterpart.
            // The pin's cannot-copy check (14679-14683) answers before any
            // charge, and its charge (14694-14698) runs only for the groups
            // the next loop (14704-14707) hands to `DeRezObjects` — a refused
            // job is never handed over and its object stays in the scene, so
            // this call's charges roll back here. The window keeps no prims
            // for an object that did not return: once phantom prims carried
            // the total past `RegionInfo.ObjectCapacity` (14693), a later call
            // in the same hour answered `ERR_THROTTLED` for an object that was
            // never returned, and on a closed queue the same phantom total
            // turned the refusal from -1 to -5. `NoAdmittedRoot` below is the
            // arm the pin's missing recheck makes and does not roll back;
            // docs/found/Q456.md records the difference.
            ReturnOutcome::QueueRefused => {
                self.return_throttle
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .refund(charged.len());
                ERR_GENERIC
            }
            // Every charged root vanished between the selection and the door.
            // The pin charges and derezs without rechecking, so nothing rode
            // and the count is zero.
            ReturnOutcome::NoAdmittedRoot => 0,
        }
    }

    /// One part's uuid to its group's return candidate, resolving a link
    /// child to the group it belongs to.
    ///
    /// The pin reads `World.GetSceneObjectPart(targetId).ParentGroup`
    /// (`LSLSystemAPI.cs` 14843-14844), so a child's key answers its own
    /// group — the pin's test `ByIDWithAMixReturnsOnlyTheReturnableOnes`
    /// passes a child's key and expects the linkset back once. Q657's
    /// [`StoredScene::return_candidate_of_uuid`] answers `None` for a child,
    /// which is right for the parcel packet's task ids and wrong here, so the
    /// root is resolved first and the candidate read through the root's own
    /// uuid.
    fn return_candidate_of_part(&self, uuid: Uuid) -> Option<ReturnCandidate> {
        let local_id = self.objects.local_of_uuid(uuid)?;
        let facts = self.objects.describe(local_id)?;
        let root_uuid = self.objects.part_uuid(facts.root_local_id)?;
        self.objects.return_candidate_of_uuid(root_uuid)
    }

    /// One list element as the text the pin's `UUID.TryParse` reads:
    /// `LSLList.GetLSLStringItem` (`Types/LSLList.cs` 437-462 at Pin10) answers
    /// a string as it is and every other element through its own text form, so
    /// a non-string element reaches the parse as text that is not a key. The
    /// bridge carries a key's text already canonical (the list walk renders a
    /// compressed key's bytes), so `Text` and `Key` are the same read here and
    /// the other kinds answer nothing — the parse fails and the call is
    /// malformed, which is what the pin answers for them too.
    fn list_item_text(value: &ListValue) -> Option<&[u8]> {
        match value {
            ListValue::Text(text) | ListValue::Key(text) => Some(text),
            _ => None,
        }
    }

    /// `llReturnObjectsByOwner` (`LSLSystemAPI.cs` 14737-14816 at Pin10), in
    /// the pin's own order: the key parse, the zero key, the script's item,
    /// the grant, the scope, the parcel the call stands on, the scope's own
    /// permission, the exempt target, the walk, and the return.
    ///
    /// The three checks ahead of the `try` (14740-14751) are the ones Halcyon
    /// runs outside it, and the order is observable: a bad key answers
    /// `ERR_MALFORMED_PARAMS` **without** the permission (the pin's test
    /// `ABadOwnerKeyIsMalformedEvenWithoutThePermission`), and a zero key
    /// answers `0` before the item and the grant are read at all
    /// (`NullKeyOwnerReturnsNothing`).
    pub(super) fn scene_return_objects_by_owner(&mut self, call: &SceneCall) -> SceneAnswer {
        // 14740-14741: the key parse, bare — no shout.
        let Some(owner) = call.args.texts.first() else {
            return SceneAnswer::Failed("llReturnObjectsByOwner arrived without its owner".into());
        };
        let Ok(text) = std::str::from_utf8(owner) else {
            return SceneAnswer::Value(SceneValue::Int(ERR_MALFORMED_PARAMS));
        };
        let Some(target) = crate::descendents::try_parse_uuid(text) else {
            return SceneAnswer::Value(SceneValue::Int(ERR_MALFORMED_PARAMS));
        };
        // 14742: the zero key returns nothing, before the item and the grant.
        if target.is_nil() {
            return SceneAnswer::Value(SceneValue::Int(0));
        }
        // 14744-14748: the script's item, then the grant.
        let Some(host) = self.return_host(call) else {
            return self.return_no_item();
        };
        let rc = self.check_return_permission(&host);
        if rc != 0 {
            return self.return_objects_error(rc);
        }
        // 14750-14751: the scope, bare — no shout. `OBJECT_RETURN_REGION` is 4.
        let Some(&scope) = call.args.ints.first() else {
            return SceneAnswer::Failed("llReturnObjectsByOwner arrived without its scope".into());
        };
        let region = match scope {
            OBJECT_RETURN_PARCEL | OBJECT_RETURN_PARCEL_OWNER | OBJECT_RETURN_REGION => {
                scope == OBJECT_RETURN_REGION
            }
            _ => return SceneAnswer::Value(SceneValue::Int(ERR_MALFORMED_PARAMS)),
        };
        // The land channel. Ferroan holds no parcels at all for the pin's null
        // parcel: `GetLandObject` answers nothing over no channel (14756), and
        // the region scope reports the code while the two parcel scopes fail
        // on it bare (14757-14759).
        let Some(parcels) = self.parcels.clone() else {
            return if region {
                self.return_objects_error(ERR_GENERIC)
            } else {
                SceneAnswer::Value(SceneValue::Int(ERR_GENERIC))
            };
        };
        // 14756: the parcel the call stands on.
        let Some(current) = parcels.at_metres(host.position[0], host.position[1]) else {
            return if region {
                self.return_objects_error(ERR_GENERIC)
            } else {
                SceneAnswer::Value(SceneValue::Int(ERR_GENERIC))
            };
        };
        // 14762-14782: the parcels in scope, by local id. The region scope
        // fills none and ignores the set in the walk (14796).
        let mut in_scope: Vec<i32> = Vec::new();
        if !region {
            match scope {
                OBJECT_RETURN_PARCEL => {
                    if !self.may_return_on_parcel(current.owner, &host) {
                        return self.return_objects_error(ERR_PARCEL_PERMISSIONS);
                    }
                    in_scope.push(current.local_id);
                }
                _ => {
                    // OBJECT_RETURN_PARCEL_OWNER: every parcel the script's
                    // owner owns, and none at all refuses the call.
                    for parcel in parcels.parcels() {
                        if parcel.owner == host.owner_id {
                            in_scope.push(parcel.local_id);
                        }
                    }
                    if in_scope.is_empty() {
                        return self.return_objects_error(ERR_PARCEL_PERMISSIONS);
                    }
                }
            }
        } else if !self.is_estate_owner_or_manager(host.owner_id) {
            return self.return_objects_error(ERR_PARCEL_PERMISSIONS);
        }
        // 14785: SL "Parcel owner, estate owner and estate managers can not
        // have their objects returned by this method."
        if self.is_estate_owner_or_manager(target) {
            return SceneAnswer::Value(SceneValue::Int(0));
        }
        // 14787-14803: the walk. The pin reads `World.GetEntities()` and tests
        // each group; Ferroan's candidates are the scene's roots, which is the
        // same set — a linkset is one entity, and a hidden root is the pin's
        // deleted one.
        let mut selected: Vec<ReturnCandidate> = Vec::new();
        for candidate in self.objects.return_candidates() {
            if candidate.attachment || candidate.owner != target {
                continue;
            }
            let Some(object_parcel) =
                parcels.at_metres(candidate.position[0], candidate.position[1])
            else {
                continue;
            };
            if !region && !in_scope.contains(&object_parcel.local_id) {
                continue;
            }
            if self.is_exempt_from_return(candidate.owner, object_parcel.owner) {
                continue;
            }
            // SL: "Objects which are owned by the group the land is set to
            // will not be returned by this method."
            if !object_parcel.group.is_nil() && candidate.owner == object_parcel.group {
                continue;
            }
            selected.push(candidate);
        }
        // 14805-14809: the return, and the rate-limited log the pin writes on
        // DEBUG_CHANNEL... which is not a script-visible line, so the recording
        // does not carry it and neither does this.
        SceneAnswer::Value(SceneValue::Int(self.return_groups_to_owners(&selected)))
    }

    /// `llReturnObjectsByID` (`LSLSystemAPI.cs` 14818-14874 at Pin10), in the
    /// pin's order: the script's item, the grant, every element's parse, the
    /// walk, the parcel refusal, and the return.
    ///
    /// The whole body sits inside the pin's `try` (14821), so a step that
    /// throws answers `ERR_GENERIC` (14871-14872); Ferroan's steps do not
    /// throw, and the one place the pin's own throw is observable is recorded
    /// in [docs/found/Q456.md](../../../../docs/found/Q456.md).
    ///
    /// Every element is a key before anything moves (14829-14836): one element
    /// that is not refuses the whole call with `ERR_MALFORMED_PARAMS`, bare.
    pub(super) fn scene_return_objects_by_id(&mut self, call: &SceneCall) -> SceneAnswer {
        // 14823-14827: the script's item, then the grant.
        let Some(host) = self.return_host(call) else {
            return self.return_no_item();
        };
        let rc = self.check_return_permission(&host);
        if rc != 0 {
            return self.return_objects_error(rc);
        }
        // 14830-14836: every element parses before anything moves.
        let Some(list) = call.args.lists.first() else {
            return SceneAnswer::Failed(
                "llReturnObjectsByID arrived without its object list".into(),
            );
        };
        let mut ids: Vec<Uuid> = Vec::with_capacity(list.len());
        for value in list {
            let Some(text) = Self::list_item_text(value) else {
                return SceneAnswer::Value(SceneValue::Int(ERR_MALFORMED_PARAMS));
            };
            let Ok(text) = std::str::from_utf8(text) else {
                return SceneAnswer::Value(SceneValue::Int(ERR_MALFORMED_PARAMS));
            };
            let Some(id) = crate::descendents::try_parse_uuid(text) else {
                return SceneAnswer::Value(SceneValue::Int(ERR_MALFORMED_PARAMS));
            };
            ids.push(id);
        }
        // The land channel: a null parcel skips the object (14849-14850), and
        // with no channel every object's parcel is null, so the walk selects
        // nothing and the call answers the count it found.
        let Some(parcels) = self.parcels.clone() else {
            return SceneAnswer::Value(SceneValue::Int(0));
        };
        // 14838-14857: the walk. A linkset rides once, whichever of its keys
        // the list names (14846); the calling object's own group is the one
        // exemption the method lifts (14853); and a parcel the script's owner
        // may not touch is refused per object, not for the call (14854).
        let mut selected: Vec<ReturnCandidate> = Vec::new();
        let mut parcel_refused = false;
        for id in ids {
            if id.is_nil() {
                continue;
            }
            let Some(candidate) = self.return_candidate_of_part(id) else {
                continue;
            };
            // 14845's third leg, `sog.IsAttachment`: an attachment is never
            // returned, by either function. The by-owner walk reaches the same
            // rule at 14790 through its own filter, and without this leg an
            // attachment named by key is selected here, charged against the
            // region's hourly window and counted, where the pin skips it before
            // the once-per-linkset test and before the window is touched. The
            // recording cannot show the difference — its `attach_by_id` answers
            // 0 either way, because the derez door refuses an attachment
            // whatever the walk hands it — so `the_by_id_walk_never_counts_an_
            // attachment` is the only witness and the count is its whole case.
            if candidate.attachment {
                continue;
            }
            if selected.iter().any(|held| held.root == candidate.root) {
                continue;
            }
            let Some(parcel) = parcels.at_metres(candidate.position[0], candidate.position[1])
            else {
                continue;
            };
            if candidate.root != host.root
                && self.is_exempt_from_return(candidate.owner, parcel.owner)
            {
                continue;
            }
            if !self.may_return_on_parcel(parcel.owner, &host) {
                parcel_refused = true;
                continue;
            }
            selected.push(candidate);
        }
        // 14859-14861: nothing returnable because of whose land the objects are
        // on. SL's `ERR_PARCEL_PERMISSIONS`; the pin returns the code bare,
        // with no shout, and Halcyon would have added it into its count.
        if selected.is_empty() && parcel_refused {
            return SceneAnswer::Value(SceneValue::Int(ERR_PARCEL_PERMISSIONS));
        }
        SceneAnswer::Value(SceneValue::Int(self.return_groups_to_owners(&selected)))
    }
}
