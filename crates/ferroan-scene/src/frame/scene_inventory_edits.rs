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
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs.
// Also cited, under its own notice (MPL-2.0):
//   Source/Phlox.ScriptEngine/SlConst.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPartInventory.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs
//   Source/Phlox.ScriptEngine/SlConst.cs
//   Source/OpenSim.Region.ScriptEngine.Shared/Api/LSL_Api.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.Permissions.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.Inventory.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q448's four inventory-edit handlers and the landmark fetch's answer
//! (P4.G6.2): `llRemoveInventory`, `llAllowInventoryDrop`,
//! `llSetInventoryPermMask` and `llRequestInventoryData`, each over the
//! frame's own request channel.
//!
//! The handlers were written into `crate::frame`'s `impl Scene` before this
//! row's merge onto origin/main, and the move onto the split layout put them
//! here, as Q795c's map asks of a feature: `frame.rs` declares this module and
//! its dispatch arms call the `pub(super)` methods. Three things the move
//! changed and no body else: the removal's name walk is
//! `Scene::scene_item_by_name`, the lookup Q536's `scene_link_inventory.rs`
//! carries for the pin's `GetInventoryItem(ReadOnlySpan<char> name)`, instead
//! of the row's own second copy over a lossy decode; the calling part resolves
//! through `Scene::inventory_part`, Q447's `scene_inventory_getters.rs`
//! helper; and the two diag constants this module reports through come from
//! its own `use`, `frame.rs` no longer importing them. The two converters and
//! the landmark text's parse and answer stay in `crate::inventory_edits`, and
//! the item and root writes in `StoredScene` (`set_item_perm_mask`,
//! `set_allowed_drop`) beside Q452's `remove_task_items`. The region's
//! landmark worker is `crates/ferroan-region/src/landmark_drive.rs`, and
//! docs/found/Q448.md records the row.

use super::*;
use ferroan_diag::{REGION_LANDMARK_FETCH_JOBS, REGION_LANDMARK_TEXT_BYTES};

impl Scene {
    // ── The Q448 inventory edits ───────────────────────────────────────────
    //
    // The pin's four bodies are `LSLSystemAPI.cs` 5673-5690
    // (`llRemoveInventory`), 5692-5699 (`llAllowInventoryDrop`), 5525-5556
    // (`llSetInventoryPermMask`, with `FullPerms` 5558, `LSLPermToPermissionMask`
    // 5560-5571 and `FixedCopyTransfer` 5573-5574) and 5880-5953
    // (`llRequestInventoryData`) at Pin10 7dbaf74dd6, with the removal's scene
    // half at `SceneObjectPartInventory.cs` 1472-1514, the drop flag's
    // aggregation at `SceneObjectPart.cs` 5451-5502, the mask indices at
    // `SlConst.cs` 150-154 and the LSL permission bits at 204-208. The two
    // converters and the landmark text live in `crate::inventory_edits`; the
    // three writes land through `StoredScene`'s own change path and the fourth
    // hands its asset read to the region's landmark worker as the notecard
    // reads hand theirs to `notecard_drive` (D39, D6).
    //
    // The god gate runs in the pin's order and refuses silently, as
    // `llSetObjectPermMask`'s does (Q496, D222): the config key first, then
    // the administrator rule over the *part's* owner. A gone part answers the
    // null host as every scene call does.

    /// `Changed.INVENTORY` (`SceneObjectPart.cs` 48-65's enum, the member at 50): the flag
    /// `RemoveInventoryItem` fires through `TriggerScriptChangedEvent` when
    /// scripts remain (`SceneObjectPartInventory.cs` 1499), the one flag of
    /// the row's three writes the scripts of the prim can hear.
    pub(super) const CHANGED_INVENTORY: i32 = 1;

    /// The 1000 ms `ScriptSleep` `llRequestInventoryData` leaves on the script
    /// on **every** path, the miss's at 5903 and the hit's at 5951 — the body's
    /// own comment at 5881-5883 records it against Halcyon, which returned
    /// nothing and slept nowhere for a missing landmark.
    const LL_REQUEST_INVENTORY_DATA_SLEEP_MS: u32 = 1000;

    /// `llRemoveInventory` (Q448): `LSLSystemAPI.cs` 5673-5690. The null host
    /// answers; one text argument is the item's **name** and not its key, and
    /// the walk under `InventoryLock.Read` takes the first item whose `Name`
    /// equals it with no type filter, so a landmark, a notecard and the
    /// script's own item all match alike. The walk is `Self::scene_item_by_name`,
    /// Q536's port of the pin's `TaskInventory.GetInventoryItem(ReadOnlySpan<char>
    /// name)` (`SceneObjectPartInventory.cs` 1158-1172) over the stored order
    /// `ObjectPart::items` keeps — the row reuses the lookup the link-inventory
    /// family carries instead of a second copy over a lossy decode. A name nothing holds removes
    /// nothing and answers as everything else does — no throw, no shout, on
    /// any path, including the running script's own item, which YEngine
    /// refuses with `ScriptDeleteException` (`LSL_Api.cs` 5344-5345) and the
    /// pin does not.
    ///
    /// The removal is `RemoveInventoryItem` (1472-1514), whose scene half
    /// [`ferroan_scene::StoredScene::remove_task_items`] already carries: the
    /// row leaves the part's task inventory, its inventory serial steps, the
    /// group's changed flag is stamped and the removal's `ScheduleFullUpdate`
    /// (1494) steps this part's wire CRC once, which the offer below hands
    /// the viewers. Three of the pin's effects on that path have no Ferroan
    /// counterpart and `docs/found/Q452.md` records them: the part's script
    /// map losing the id, the `Scripted` bit coming back off when that was the
    /// last script (1487) and `HasInventoryChanged` (1094). The fourth, the
    /// `TriggerRemoveScript` scene event (1497), is Q841's, and it hangs off
    /// [`ferroan_scene::StoredScene::remove_task_items`] and not off this row:
    /// that store door is the pin's `RemoveInventoryItem` for all four of its
    /// callers, so the end of a script item's session is recorded there for
    /// every way the item leaves a prim and no caller can forget it. The
    /// frame loop drains the end and the script thread's end command applies
    /// it, so the script whose item this removed stops as the pin's does.
    /// The one the row can reach —
    /// `TriggerScriptChangedEvent(Changed.INVENTORY)` (1499) — rides
    /// [`Self::post_part_changed`], which walks the part's items *after* the
    /// removal, so the script that removed its own item does not hear it, as
    /// the pin's `m_scripts.Remove` (1482) leaves it.
    ///
    /// The one of those four this row's review round does reach is the record:
    /// a `Control` record the removed item carried ends here as it does at
    /// `osRemoveLinkInventory` (Q799's review FIX, the second round), the pin
    /// ending the instance the words live on through the same
    /// `RemoveInventoryItem`. `&mut self` is what lets the handler reach
    /// `Scene::retire_control_records`. The session itself is still not stopped
    /// on this path, which is what `docs/found/Q452.md` records.
    pub(super) fn scene_remove_inventory(&mut self, call: &SceneCall) -> SceneAnswer {
        let nothing = SceneAnswer::Value(SceneValue::Void);
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return nothing;
        };
        let Some(name) = call.args.texts.first() else {
            return SceneAnswer::Failed("llRemoveInventory arrived without its name".into());
        };
        // The pin's null host (5674).
        let Some(part) = self.inventory_part(call) else {
            return nothing;
        };
        let Some(item_id) = Self::scene_item_by_name(&part, name).map(|item| item.item_id) else {
            // `itemId` stays `UUID.Zero` and 5689 removes nothing.
            return nothing;
        };
        if self
            .objects
            .remove_task_items(local_id, std::slice::from_ref(&item_id))
            == 0
        {
            return nothing;
        }
        // The record ends with the item, not with the group (Q799's review
        // FIX, the second round): the pin's `m_scripts.Remove` (1482) and its
        // `TriggerRemoveScript` (1497) end the instance the `Control` words
        // live on, and this prim stays in the region.
        self.retire_control_records(std::slice::from_ref(&item_id));
        self.post_part_changed(local_id, Self::CHANGED_INVENTORY);
        self.offer_edit(&[Offer::Full(local_id)]);
        nothing
    }

    /// `llAllowInventoryDrop` (Q448): `LSLSystemAPI.cs` 5692-5699. A null part
    /// or a null parent group answers; the flag goes on the linkset's
    /// **root**, not the calling part, and any nonzero integer — a negative one
    /// included — allows the drop while zero refuses it (`(add != 0)`, 5695).
    /// [`StoredScene::set_allowed_drop`] writes the stored `AllowedDrop` field
    /// — the column and the archive element that persist — and steps the
    /// group's wire CRC once per part; the `PrimFlags.AllowInventoryDrop` bit
    /// the object update carries is derived from the field at block build
    /// (`prim_update.rs`'s `from_store`), the port of the pin's send-time
    /// `GetEffectiveObjectFlags` OR of `m_localFlags`
    /// (`SceneObjectPart.cs` 2644-2651, `Scene.Permissions.cs` 204), because
    /// the pin's `Flags` setter keeps the bit out of the stored word
    /// (1605-1615). The body's own comment (5696-5697) records that the
    /// aggregation is what sends the update, so the offer follows it — and
    /// because the aggregation is called **on the root** (5698), it takes the
    /// `ParentGroup.RootPart == this` branch (`SceneObjectPart.cs` 5491-5493)
    /// into the group's own aggregation, which ends at
    /// `ScheduleGroupForFullUpdate()` (`SceneObjectGroup.cs` 3128, 4047-4063):
    /// the root's full update **and every child's**, so the offer names the
    /// group's parts and not the root alone, and each offered block carries
    /// the `++PseudoCRC` that schedule ran (`SceneObjectPart.cs` 3404) rather
    /// than the revision the viewer already holds. `(add != 0)` picks the bit
    /// and the aggregation runs whatever it picked, so both branches schedule.
    pub(super) fn scene_allow_inventory_drop(&self, call: &SceneCall) -> SceneAnswer {
        let nothing = SceneAnswer::Value(SceneValue::Void);
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return nothing;
        };
        let Some(&add) = call.args.ints.first() else {
            return SceneAnswer::Failed("llAllowInventoryDrop arrived without its value".into());
        };
        // `m_host?.ParentGroup == null` (5694): the part is gone, or the group
        // it belongs to cannot be resolved.
        let Some(root) = self.objects.root_local(local_id) else {
            return nothing;
        };
        self.objects.set_allowed_drop(root, add != 0);
        // `ScheduleGroupForFullUpdate` (`SceneObjectGroup.cs` 4047-4063), which
        // the root's aggregation ends at: the root's full update and every
        // child's, root first as the stored group keeps them.
        let offers: Vec<Offer> = self
            .objects
            .group_local_ids(root)
            .unwrap_or_else(|| vec![root])
            .iter()
            .map(|id| Offer::Full(*id))
            .collect();
        self.offer_edit(&offers);
        nothing
    }

    /// `llSetInventoryPermMask` (Q448): `LSLSystemAPI.cs` 5525-5556. The gate
    /// in the pin's order (5527-5528), then `GetInventoryItem(itemName)` (5530)
    /// — a miss returns silently — and the `mask` argument picking the item's
    /// category, any other index writing nothing and invalidating nothing
    /// (5550-5551, the `default` arm).
    /// [`StoredScene::set_item_perm_mask`] runs the two converters
    /// (`crate::inventory_edits`) and the write; the pin's closing
    /// `InvalidateDeepEffectivePerms()` and `AggregatePerms()` (5554-5555) flip
    /// two cached aggregates Ferroan caches none of, its linkset fold running
    /// on read off the very rows this writes.
    ///
    /// The frame offers nothing here, and **that is a recorded divergence and
    /// not a match**: `AggregatePerms` (`SceneObjectGroup.Inventory.cs` 346)
    /// recomputes each part's `AggregatedInner*Perms` from the inventory
    /// (`AggregatedInnerPermsForGroup`, `SceneObjectPart.cs` 2683-2701, folding
    /// `Inventory.AggregateInnerPerms`) and ends at
    /// `if (needUpdate) RootPart.ScheduleFullUpdate()` (442-443). The fold
    /// reads `CurrentPermissions`, `GroupPermissions` and `EveryonePermissions`
    /// of every non-landmark item (`SceneObjectPartInventory.cs` 1773-1783), so
    /// a write to slot 1, 2 or 3 moves a word the aggregates are folded from
    /// and the pin schedules the root's full update, while slots 0 and 4 write
    /// words the fold reads nothing of and the pin leaves unscheduled. Ferroan
    /// caches no effective permissions to compare against, so it cannot see that
    /// the aggregate moved, and offering unconditionally would send the update
    /// the pin withholds on the two slots that do not move it.
    /// `docs/decisions/D-Q448-inventory-perm-mask-schedule.md` is that record and
    /// carries the two ways to close it, and `docs/found/Q448.md` carries the
    /// measurement beside it.
    pub(super) fn scene_set_inventory_perm_mask(&self, call: &SceneCall) -> SceneAnswer {
        let nothing = SceneAnswer::Value(SceneValue::Void);
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return nothing;
        };
        let Some(name) = call.args.texts.first() else {
            return SceneAnswer::Failed("llSetInventoryPermMask arrived without its name".into());
        };
        let Some(&mask) = call.args.ints.first() else {
            return SceneAnswer::Failed("llSetInventoryPermMask arrived without its mask".into());
        };
        let Some(&value) = call.args.ints.get(1) else {
            return SceneAnswer::Failed("llSetInventoryPermMask arrived without its value".into());
        };
        if !self.allow_god_functions {
            return nothing;
        }
        let Some(part) = self.inventory_part(call) else {
            return nothing;
        };
        if !self.is_administrator(part.owner_id) {
            return nothing;
        }
        let Ok(field) = u8::try_from(mask) else {
            return nothing;
        };
        let decoded = String::from_utf8_lossy(name);
        // `(uint)value` reinterprets the integer, as Rust's `as` does.
        self.objects
            .set_item_perm_mask(local_id, &decoded, field, value as u32);
        nothing
    }

    /// `llRequestInventoryData` (Q448): `LSLSystemAPI.cs` 5880-5953. The null
    /// host answers `UUID.Zero` (5885). One walk of the part's task inventory
    /// takes the first item whose **asset type** is `AssetType.Landmark` (3)
    /// and whose name equals the argument (5887-5898) — the type filter the
    /// row's other three bodies do not have, and one condition rather than two
    /// passes, so a non-landmark sharing the landmark's name is passed over and
    /// the landmark behind it is found — and a miss shouts
    /// `"No landmark named '<name>'"`, sleeps the second and answers the empty
    /// string (5900-5905). The miss is answered on every drive: the pin's miss
    /// branch reads no `m_itemID`, so the refusal for a drive that carries none
    /// sits **after** this branch and covers the hit alone
    /// (`docs/decisions/D-Q448-rezzed-drive-no-item-id.md`).
    ///
    /// A hit draws the query key (`NewDataserverQuery`, 846-851, a random key
    /// the pin records as owed a reply), hands the landmark's asset to the
    /// region's worker and answers the key with the same second (5907-5912 and
    /// 5951-5952): the sleep is on both paths, as the body's own comment at
    /// 5881-5883 records against Halcyon, and the frame thread does no I/O
    /// (D39), so the read the pin queues on the process thread pool is the read
    /// this queues on the bounded landmark channel and the worker posts back
    /// through [`Self::landmark_fetched`]. A channel that is full or closed
    /// still answers the key and still leaves the second: the script's
    /// observables are the key and the pause, and the event never comes, which
    /// is the shape Q375's fetch refusals take and `region.landmark-fetch-jobs`
    /// reports.
    ///
    /// The pin's owed-id registry (`m_PendingDataserver`, 843, whose
    /// `TryRemove` at 19544 drops a reply asked for before a reset, state
    /// change or unload) has no Ferroan counterpart yet, and
    /// `docs/found/Q448.md` records it.
    pub(super) fn scene_request_inventory_data(&self, call: &SceneCall) -> SceneAnswer {
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return Self::nil_key_answer();
        };
        let Some(name) = call.args.texts.first() else {
            return SceneAnswer::Failed("llRequestInventoryData arrived without its name".into());
        };
        // The pin's null host (5885).
        let Some(part) = self.inventory_part(call) else {
            return Self::nil_key_answer();
        };
        let decoded = String::from_utf8_lossy(name);
        let name: &str = &decoded;
        let Some(landmark) = part.items.iter().find(|item| {
            item.asset_type == crate::inventory_edits::ASSET_TYPE_LANDMARK && item.name == name
        }) else {
            // The miss: the shout, the second, and the empty string. The shout
            // is cut before it is kept, as every shout here is. The miss is
            // answered on **every** drive and not only on one that carries an
            // item id, because the pin's own miss branch (5900-5905) reads no
            // `m_itemID`: it shouts, sleeps and returns the empty string. A
            // rezzed script's drive carries no item id
            // (`crates/ferroan-scripting/src/scene.rs` 324-331), so the refusal
            // belongs after this branch and not before it.
            return SceneAnswer::ValueDelayed {
                value: SceneValue::Key(Vec::new()),
                sleep_ms: Self::LL_REQUEST_INVENTORY_DATA_SLEEP_MS,
                shout: Some(script_error_shout(&format!("No landmark named '{name}'"))),
            };
        };
        // The hit is where the asker is needed, and the only place this handler
        // refuses where the pin answers a value: the fan-out marks every other
        // copy of the prim against the asking item, so a drive that carries none
        // is refused rather than answered with `UUID.Zero`, which would let
        // every script of the prim hear it
        // (`docs/decisions/D-Q448-rezzed-drive-no-item-id.md`).
        let Some(asker) = call.item else {
            return SceneAnswer::Failed(
                "llRequestInventoryData arrived without the script's item".into(),
            );
        };
        let query = Uuid::new_v4();
        let job = crate::inventory_edits::LandmarkJob {
            asset: landmark.asset_id,
            asker,
            asker_part: local_id,
            name: name.to_owned(),
            ask: crate::inventory_edits::LandmarkAsk::Dataserver {
                query: *query.as_bytes(),
            },
        };
        match self.landmark_tx.try_send(job) {
            Ok(()) => {}
            Err(tokio::sync::mpsc::error::TrySendError::Full(job)) => {
                refuse(
                    REGION_LANDMARK_FETCH_JOBS,
                    Kind::Hard,
                    crate::inventory_edits::LANDMARK_JOBS as u64,
                    (crate::inventory_edits::LANDMARK_JOBS as u64).saturating_add(1),
                    "landmark-fetch",
                );
                drop(job);
            }
            Err(tokio::sync::mpsc::error::TrySendError::Closed(job)) => {
                // No landmark worker holds the receiver: a missing asset URI or
                // an inbox already taken. That is not the queue bound, and the
                // job is dropped with its own line, as the notecard copy
                // queue's is.
                tracing::error!(
                    "ferroan-scene: the landmark queue is closed; the fetch for '{name}' was dropped without a worker"
                );
                drop(job);
            }
        }
        SceneAnswer::ValueDelayed {
            value: SceneValue::Key(query.to_string().into_bytes()),
            sleep_ms: Self::LL_REQUEST_INVENTORY_DATA_SLEEP_MS,
            shout: None,
        }
    }

    /// The landmark fetch's answer — the frame's half of the pin's queued
    /// thread-pool body (`LSLSystemAPI.cs` 5913-5950 at Pin10). A null asset
    /// posts the empty text (5916-5917), a position token .NET's parser would
    /// have refused posts it too (5948, the `catch` around the walk), a body
    /// past [`crate::inventory_edits::LANDMARK_TEXT_BYTES`] posts it without
    /// being walked and reports `region.landmark-text-bytes`, and a readable one
    /// folds the landmark region's corner less this region's and posts the
    /// position's spelling (5941-5946). All four ride
    /// `PostDataserverEvent` (19538-19546) into `PostDataserverToPrim`, the
    /// fan-out the notecard answers already run, so every script of the asker's
    /// prim hears the answer and the asker's own copy is the unmarked one.
    ///
    /// One door and two callers (Q482e), and the answer's shape follows the
    /// caller: `job.ask` says which, text against a query key for
    /// `llRequestInventoryData` and a moved avatar for `llTeleportAgent`'s
    /// landmark leg.
    pub(super) fn landmark_fetched(
        &mut self,
        job: crate::inventory_edits::LandmarkJob,
        fetch: crate::inventory_edits::LandmarkFetch,
    ) {
        use crate::inventory_edits::{LandmarkAsk, LandmarkFetch};
        // `job` is only read here, so both legs keep the fields it carries and
        // neither has to re-resolve what the call resolved.
        match &job.ask {
            LandmarkAsk::Dataserver { query } => {
                let text = match fetch {
                    // `World.AssetService.Get` answered null: the empty text,
                    // with no throw and no shout.
                    LandmarkFetch::Missing => String::new(),
                    // The frame thread's own ceiling on the fetched text
                    // (`region.landmark-text-bytes`), shared with the teleport
                    // leg and reported by [`Self::refuse_landmark_text`]. A body
                    // past the ceiling is not walked, and posts the empty text
                    // the null-asset branch posts.
                    LandmarkFetch::Data { data, .. }
                        if data.len() > crate::inventory_edits::LANDMARK_TEXT_BYTES =>
                    {
                        Self::refuse_landmark_text(data.len());
                        String::new()
                    }
                    LandmarkFetch::Data { data, .. } => {
                        // `Vector3(World.RegionInfo.WorldLocX,
                        // World.RegionInfo.WorldLocY, 0)` (5911), in world
                        // metres, which `sim_geo.world_loc` carries.
                        let here = [
                            self.sim_geo.world_loc.0 as f32,
                            self.sim_geo.world_loc.1 as f32,
                            0.0,
                        ];
                        // A malformed token has no answer, and the pin's `catch`
                        // posts the empty text for it.
                        crate::inventory_edits::landmark_answer_text(
                            &crate::inventory_edits::parse_landmark_text(&data),
                            here,
                        )
                        .unwrap_or_default()
                    }
                };
                self.notecard_fanout(job.asker_part, None, job.asker, query, &text);
            }
            LandmarkAsk::Teleport { agent, look_at } => {
                self.landmark_teleport_answered(&job, *agent, *look_at, fetch);
            }
        }
    }

    /// The ceiling both landmark legs put on the bytes they decode, and the
    /// report a body past it leaves.
    ///
    /// The pin walks the body inside its queued thread-pool body
    /// (`LSLSystemAPI.cs` 5913-5950 at Pin10) and caps nothing; Ferroan's frame
    /// thread does no I/O and answers every script (D39), so the walk, the
    /// `String::from_utf8_lossy` copy and the `AssetLandmark` decode all run
    /// here. The asset body is already bounded at `asset.remote-body` (16 MiB)
    /// before the region's worker reads it, so this bounds the work and not the
    /// memory.
    ///
    /// Neither `u64::try_from` is an outside input on a path that can fail: the
    /// first converts [`crate::inventory_edits::LANDMARK_TEXT_BYTES`], a
    /// compile-time `usize` constant of 65,536, and the second converts a `Vec`'s
    /// own length. `usize` to `u64` is exact on every target Rust supports, so
    /// both `unwrap_or(u64::MAX)` fallbacks are unreachable and no value from
    /// outside is unwrapped — the body's own bound is the comparison at each
    /// call's head, which refuses before either number is built.
    pub(super) fn refuse_landmark_text(len: usize) {
        refuse(
            REGION_LANDMARK_TEXT_BYTES,
            Kind::Hard,
            u64::try_from(crate::inventory_edits::LANDMARK_TEXT_BYTES).unwrap_or(u64::MAX),
            u64::try_from(len).unwrap_or(u64::MAX),
            "landmark-text",
        );
    }
}
