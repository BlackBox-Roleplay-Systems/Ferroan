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
//   Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs
//     (CapsUpdateItemAsset 743-860, its object branch and the defaultless
//      InventoryType switch, and CapsUpdateTaskInventoryScriptAsset 885-965,
//      whose steps the two bodies below follow)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPartInventory.cs
//     (RemoveScriptInstance 782-800, the stop a task-inventory script save runs
//      and which deletes no row, and CreateScriptInstanceEr 687-723, the start
//      whose compile errors are the answer's)
//   Source/OpenSim.Region.ClientStack.LindenCaps/BunchOfCaps/UpdateItemAsset.cs
//     (UpdateInventoryItemAsset 51-139, ItemAssetType 145-155,
//      UpdateScriptTaskInventory 230-324, ItemUpdater.process 416-465 and
//      TaskInventoryScriptUpdater.process 510-602, whose refusals the region
//      answers and whose order the gates below follow)
//   Source/OpenSim.Region.CoreModules/World/Permissions/PermissionsModule.cs
//     (CanEditObjectInventory 1390-1403, CanEditScript 1421-1433,
//      CanEditNotecard 1443-1518 and CanViewScript 2083-2164)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
//
// Read and not ported: Source/Phlox.ScriptEngine/PhloxExecutionScheduler.cs
//   (DoUnload 1259-1287 and ItemLeftItsPrim 1294-1301, the two arms a script end
//    takes and the one a save does not reach, which is why a save stops an old
//    instance through the core and not through the engine)
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT
use super::*;

use crate::notecard::{ASSET_TYPE_NOTECARD, INV_TYPE_NOTECARD};
use crate::object_item_save::{
    ObjectItemCommit, ObjectItemFacts, ObjectItemPhase, ObjectItemRefusal, ObjectItemSave,
    ObjectItemSaveAnswer,
};
use crate::object_permissions::ItemPerms;
use crate::objects::InventoryItem;
use crate::stored_scene::ObjectItemRead;
use ferroan_scripting::apply_save_target;

impl Scene {
    /// One of the two object-side item saves the caps post (Q896, P5.104a).
    ///
    /// `phase` says which of the pin's three moments this is, and the three run
    /// different gates in different orders because the pin's two handlers and its
    /// two scene calls do. `UpdateScriptTaskInventory` (`UpdateItemAsset.cs`
    /// 230-324) asks `GetSceneObjectPart` (269), then `CanEditObjectInventory`
    /// (279), then `CanEditScript` (288), and reads no item type at all;
    /// `Scene.CapsUpdateTaskInventoryScriptAsset` (`Scene.Inventory.cs` 885-965)
    /// asks `CanEditScript` **first** (890), then the part (897), then the item
    /// (904), and never asks `CanEditObjectInventory`.
    /// `UpdateInventoryItemAsset` (51-139) asks the part (84) and
    /// `CanEditObjectInventory` (94) and then the item's type (`ItemAssetType`,
    /// 106 and 145-155); `Scene.CapsUpdateItemAsset`'s object branch (743-860)
    /// asks the part (760), then the item (767), then `CanEditObjectInventory`
    /// (774), then the defaultless `InventoryType` switch (777-850) and
    /// `CanEditNotecard`'s prim branch (782). The order inside each phase is the
    /// pin's and is not one order for both.
    ///
    /// The answer is the refusal and the row, and nothing else. Every LLSD text,
    /// every alert and the choice between the two answer shapes belong to the
    /// capability, which knows whether it is answering an offer or a completion.
    pub(super) fn save_object_item_asset(
        &self,
        agent: Uuid,
        object: Uuid,
        item: Uuid,
        kind: ObjectItemSave,
        phase: ObjectItemPhase,
    ) -> ObjectItemSaveAnswer {
        let read = self.objects.object_item_read(object, item);
        match phase {
            ObjectItemPhase::Offer => self.inspect_object_item_save(agent, read, kind),
            ObjectItemPhase::Save => self.gate_object_item_save(agent, read, kind),
            ObjectItemPhase::Commit(commit) => {
                self.commit_object_item_save(agent, read, item, kind, commit)
            }
        }
    }

    /// One task-inventory row of one prim, read back (Q896). The pin's own read,
    /// `part.Inventory.GetInventoryItem(part.LocalId, itemID)`, which
    /// `Scene.CapsUpdateItemAsset`'s object branch reaches at `Scene.Inventory.cs`
    /// 767-772 ahead of its gates and the script arm's at 904. `None` is a part
    /// the store will not hand a target for — unknown, hidden or gone — or an item
    /// the part does not carry, which are the two undef cases the region's witness
    /// reads as one because it compares a figure and not a refusal.
    ///
    /// It reads through the same [`StoredScene::object_item_read`] the save's two
    /// phases read through, so it answers the runtime layer first and the admitted
    /// snapshot behind it (D6): a row a completion wrote is the row this answers,
    /// and a row no save reached is the row the region admitted.
    pub(super) fn object_item_row(&self, object: Uuid, item: Uuid) -> Option<InventoryItem> {
        match self.objects.object_item_read(object, item) {
            ObjectItemRead::Found { item, .. } => Some(*item),
            ObjectItemRead::MissingPart | ObjectItemRead::MissingItem { .. } => None,
        }
    }

    /// The offer's gate, the pin's two handlers' first refusals (Q896). See
    /// [`Self::save_object_item_asset`] for the order each handler follows.
    fn inspect_object_item_save(
        &self,
        agent: Uuid,
        read: ObjectItemRead,
        kind: ObjectItemSave,
    ) -> ObjectItemSaveAnswer {
        let (local_id, row) = match read {
            // `GetSceneObjectPart(objectID) == null`: `UpdateItemAsset.cs`
            // 269-277 for the script arm and 84-92 for the notecard arm's, both
            // "object not found".
            ObjectItemRead::MissingPart => {
                return ObjectItemSaveAnswer::Refused(ObjectItemRefusal::NoPart);
            }
            ObjectItemRead::MissingItem { local_id } => (local_id, None),
            ObjectItemRead::Found { local_id, item } => (local_id, Some(*item)),
        };
        // `CanEditObjectInventory(objectID, m_AgentID)` (279 and 94), ahead of
        // the type check the notecard arm reaches and ahead of the item's own
        // gate the script arm reaches. `CanEditScript` reads the item and refuses
        // a null one (`CanViewScript` 2141-2143), so a missing item answers
        // `NoScript` here and not `NoItem`: the pin has no "item not found" on
        // this arm at all, and the type it would answer is the notecard arm's.
        if !self.can_edit_object_inventory(agent, local_id) {
            return ObjectItemSaveAnswer::Refused(ObjectItemRefusal::NoInventory);
        }
        match kind {
            ObjectItemSave::Script => {
                if !self
                    .object_item_gate(agent, local_id, |actor, target| {
                        actor.can_edit_script(target, row.as_ref())
                    })
                    .unwrap_or(false)
                {
                    return ObjectItemSaveAnswer::Refused(ObjectItemRefusal::NoScript);
                }
                // The row's own words ride out whether or not it carries a type
                // this arm cares about, because it cares about none: the pin's
                // handler reads no type and its scene call names
                // `AssetType.LSLText` without checking the row
                // (`Scene.Inventory.cs` 919). A part the store holds and an item
                // it does not already answered `NoScript` above, so the `None`
                // here is the pin's 904-913 and not a new refusal.
                match row {
                    Some(row) => ObjectItemSaveAnswer::Offered(object_item_facts(&row)),
                    None => ObjectItemSaveAnswer::Refused(ObjectItemRefusal::NoItem),
                }
            }
            ObjectItemSave::Notecard => {
                // `ItemAssetType(itemID, objectID)` (106, 145-155) against the
                // cap's own `atype`, then the comparison at 107-114. A row the
                // scene does not carry is `sbyte.MinValue` and answers "item not
                // found"; a row of another type answers "item is not of this
                // type". The number compared is the row's `Type` — 153-154's
                // `(sbyte)taskItem.Type` — and not its `InvType`, which is the
                // number the scene's own switch reads at 777 and which takes a
                // different value for a script row.
                let Some(row) = row else {
                    return ObjectItemSaveAnswer::Refused(ObjectItemRefusal::NoItem);
                };
                if row.asset_type != ASSET_TYPE_NOTECARD {
                    return ObjectItemSaveAnswer::Refused(ObjectItemRefusal::WrongType);
                }
                ObjectItemSaveAnswer::Offered(object_item_facts(&row))
            }
        }
    }

    /// The completion's gates, which the region runs before it stores anything
    /// (Q896). See [`Self::save_object_item_asset`] for the pin's two orders and
    /// [`ObjectItemPhase::Save`] for what belongs here and what does not: the
    /// item's type does not, because the pin's switch has no default, and
    /// `CanEditNotecard` does, because the offer's handler never reaches it.
    ///
    /// A part that is gone answers `NoPart` on both arms here. On the script arm
    /// the pin would have asked `CanEditScript` first (890), which refuses a null
    /// part for everyone but an administrator (`CanViewScript` 2089-2090 and
    /// 2130-2131) and so alerts where this would not; that is the same corner
    /// [`Self::commit_task_script`] already keeps, and the script arm is refused
    /// at the region while this row is open.
    fn gate_object_item_save(
        &self,
        agent: Uuid,
        read: ObjectItemRead,
        kind: ObjectItemSave,
    ) -> ObjectItemSaveAnswer {
        let (local_id, row) = match read {
            ObjectItemRead::MissingPart => {
                return ObjectItemSaveAnswer::Refused(ObjectItemRefusal::NoPart);
            }
            ObjectItemRead::MissingItem { local_id } => (local_id, None),
            ObjectItemRead::Found { local_id, item } => (local_id, Some(*item)),
        };
        if matches!(kind, ObjectItemSave::Script) {
            // 890-894 and the alert the region sends with it, ahead of 915-949's
            // write and behind the two reads that give the gate its target.
            if !self
                .object_item_gate(agent, local_id, |actor, target| {
                    actor.can_edit_script(target, row.as_ref())
                })
                .unwrap_or(false)
            {
                return ObjectItemSaveAnswer::Refused(ObjectItemRefusal::NoScript);
            }
            // 897-913, and no type test: this arm's scene call names
            // `AssetType.LSLText` at 919 without reading the row's type.
            return match row {
                Some(row) => ObjectItemSaveAnswer::Offered(object_item_facts(&row)),
                None => ObjectItemSaveAnswer::Refused(ObjectItemRefusal::NoItem),
            };
        }
        // 767-772's item, then 774-775's `CanEditObjectInventory`, ahead of the
        // switch's notecard arm.
        let Some(row) = row else {
            return ObjectItemSaveAnswer::Refused(ObjectItemRefusal::NoItem);
        };
        if !self.can_edit_object_inventory(agent, local_id) {
            return ObjectItemSaveAnswer::Refused(ObjectItemRefusal::NoInventory);
        }
        // 780-786, and the alert the region sends with a refusal — 784's
        // `false` is `SendAgentAlertMessage`'s `modal` argument, so the viewer
        // shows it without blocking. This is
        // the gate the offer's handler does not run, so a save whose item's own
        // bits refuse it is admitted at the offer, mints an uploader, and is
        // refused here — which is the shape the recording of that case carries.
        //
        // 777's switch reads the row's `InvType` and not its `Type`, so the arm
        // is reached only by a row whose inventory type is a notecard's, and a
        // row of another inventory type falls through every case to the store at
        // 852 with neither this gate nor 788's chat. The offer cannot have
        // refused such a row: `ItemAssetType` (145-155) reads `Type`, so a row
        // carrying a notecard's asset type under another inventory type passes
        // 106-114 and reaches here.
        if row.inv_type == INV_TYPE_NOTECARD
            && !self
                .object_item_gate(agent, local_id, |actor, target| {
                    actor.can_edit_notecard(target, Some(&ItemPerms::from(&row)))
                })
                .unwrap_or(false)
        {
            return ObjectItemSaveAnswer::Refused(ObjectItemRefusal::NoNotecard);
        }
        ObjectItemSaveAnswer::Offered(object_item_facts(&row))
    }

    /// The completion's write. The asset is stored by the region before this
    /// runs, because the pin's own order puts `AssetService.Store(asset)`
    /// (`Scene.Inventory.cs` 920) ahead of the item's write (945-948) and a
    /// repoint at an asset nobody holds is worse than the divergence this avoids;
    /// [`ObjectItemFacts`]'s doc carries it.
    fn commit_object_item_save(
        &self,
        agent: Uuid,
        read: ObjectItemRead,
        item: Uuid,
        kind: ObjectItemSave,
        commit: ObjectItemCommit,
    ) -> ObjectItemSaveAnswer {
        match kind {
            ObjectItemSave::Script => self.commit_task_script(agent, read, item, commit),
            ObjectItemSave::Notecard => self.commit_object_notecard(agent, read, item, commit),
        }
    }

    /// `Scene.CapsUpdateTaskInventoryScriptAsset` (`Scene.Inventory.cs` 885-965
    /// at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`), the scene half of
    /// the compile-and-start saver.
    ///
    /// The steps this runs, in the pin's order, and the four it does not:
    ///
    /// * 890-894 `CanEditScript(itemId, primId, AgentId)` first, ahead of the
    ///   part and the item. A refusal here is the only one of the three that
    ///   sends an alert, `SendAgentAlertMessage("Insufficient permissions to edit
    ///   script", false)` — the `false` is `IClientAPI.SendAgentAlertMessage`'s
    ///   `modal` argument (`IClientAPI.cs` 1243), so the viewer shows it without
    ///   blocking, and the recording of the refusal carries `"modal": false` — and
    ///   the region sends it from [`ObjectItemRefusal::NoScript`].
    /// * 897-899 the part, 904-913 the item. Both answer nothing and leave
    ///   `newAssetId` zero, as does 890, and `TaskInventoryScriptUpdater.process`
    ///   (510-602) turns every zero into the same
    ///   `LLSDAssetUploadError { "could not update script", identifier = itemID }`
    ///   (548-557). The alert is the only difference a viewer sees, which is why
    ///   the answer carries a refusal and not a text.
    /// * 915-918 `item.ScriptRunning` and `item.Flags`, the second through
    ///   `ScriptCompileTargets.ApplySaveTarget(flags, SaveTargetHere(compileTarget),
    ///   ScriptEngineCodeFor)` (314-315 and 294-308). Ferroan's counterpart of the
    ///   engine filter is the region's `[Startup] ScriptEngineChoice` switch,
    ///   which the region has already applied to [`ObjectItemCommit::compile_target`],
    ///   and [`apply_save_target`] is the rule; the row's own flags are read here
    ///   because the row is here.
    /// * 927 **`part.Inventory.RemoveScriptInstance(item.ItemID, false)`** — the
    ///   stop. [`StoredScene::record_item_script_end`] is Ferroan's: the end goes
    ///   on the store's list and the frame's drain marks it, releases the item's
    ///   core holds and listens, and posts one unload to the script thread on the
    ///   next iteration, ahead of that iteration's request drain
    ///   (`frame/run.rs` 603-672). The pin's `DoUnload` deletes the saved row of
    ///   an item that left a prim and queues a save of one that did not
    ///   (`PhloxExecutionScheduler.cs` 1264 and 1274-1277); a save leaves its item
    ///   in the prim — the pin's own `RemoveScriptInstance` (782-800) stops the
    ///   script and fires its events and deletes no row — so
    ///   [`StoredScene::item_left_its_prim`] answers false and the delete does not
    ///   run. Ferroan's save arm of that decision is blocked on P4.22's
    ///   between-events store and is recorded in `frame/script_ends.rs`.
    /// * 931-943 the experience gate, and 945-949 `item.AssetID`,
    ///   `item.ExperienceID`, `UpdateInventoryItem` and
    ///   `InvalidateEffectivePerms`. The last has no counterpart: Ferroan
    ///   recomputes an object's effective permissions per request and keeps no
    ///   cached aggregate to invalidate.
    ///
    /// Four steps have no Ferroan counterpart and are recorded in
    /// [docs/found/Q896.md](../../../docs/found/Q896.md): 919-921 `CreateAsset`
    /// and `AssetService.Store`, which the region runs before this; 951
    /// `part.SendPropertiesToClient(remoteClient)`; 961
    /// `EventManager.TriggerUpdateScript(...)`, an event with no subscriber in a
    /// region that holds no experience module; and 963
    /// `part.ParentGroup.ResumeScripts()`, which resumes a group whose scripts
    /// the stop above has already ended and whose start the region posts next.
    ///
    /// The start itself is **not** here. Step 957 is
    /// `part.Inventory.CreateScriptInstanceEr(item.ItemID, 0, false,
    /// DefaultScriptEngine, 1)`, and this row sends it through the held start door
    /// an inventory rez uses —
    /// [`TerrainFrame::start_saved_script`](crate::TerrainFrame::start_saved_script)
    /// and `Request::StartRegionScript` — never through `Command::Rez`. Two
    /// reasons, and the second is the ordering one. A held session is what a
    /// script that speaks more than a few times in its `state_entry` needs (Q275's
    /// third ruling), and the door's own re-read of the stored row sees the asset
    /// id this write has just landed, which is the pin's order read from the other
    /// side. And the stop above and the start after it reach the script thread's
    /// one command channel in that order only if the frame posts them on separate
    /// iterations: the drain runs at `frame/run.rs` 607 and the request at 661, so
    /// an end recorded here is posted before a start the region queues from the
    /// reply this arm sends.
    ///
    /// The experience gate at 931-943 is a gap. The pin asks
    /// `ExperienceModule.IsExperienceContributor` when the offer carried a
    /// non-zero experience and refuses a non-contributor with
    /// `Access denied to experience!` in the errors and the experience zeroed out
    /// of the row (939-941). Ferroan holds no experience module to ask — the
    /// region's own metadata read answers `None` for a script's permission
    /// request (`frame/scene_permissions.rs` 750) — so there is nobody to
    /// contribute and a non-zero experience is refused the way the pin refuses a
    /// non-contributor: the row keeps the zero and the region answers the message.
    /// A save that names no experience reaches no arm of it.
    fn commit_task_script(
        &self,
        agent: Uuid,
        read: ObjectItemRead,
        item: Uuid,
        commit: ObjectItemCommit,
    ) -> ObjectItemSaveAnswer {
        let (local_id, row) = match read {
            // 897-899's null part. `CanEditScript` has already answered by the
            // time this is reached and an administrator passes it
            // (`CanViewScript`'s administrator branch, 2089-2090), so a part that
            // went between the offer and the completion answers here as the pin's
            // 897 does: nothing, and a zero asset id.
            ObjectItemRead::MissingPart => {
                return ObjectItemSaveAnswer::Refused(ObjectItemRefusal::NoPart);
            }
            ObjectItemRead::MissingItem { local_id } => (local_id, None),
            ObjectItemRead::Found { local_id, item } => (local_id, Some(*item)),
        };
        let Some(row) = row else {
            // 904-913: the LogError and the empty return.
            return ObjectItemSaveAnswer::Refused(ObjectItemRefusal::NoItem);
        };
        // 890-894, and the alert the region sends with it. The gate runs after
        // the part and the item resolve here and not before, because
        // `can_edit_script` reads both: the pin's `CanViewScript` reaches its own
        // copy of the part and the row (2129-2143), so the decision is the same
        // and the order of the reads is not observable.
        if !self
            .object_item_gate(agent, local_id, |actor, target| {
                actor.can_edit_script(target, Some(&row))
            })
            .unwrap_or(false)
        {
            return ObjectItemSaveAnswer::Refused(ObjectItemRefusal::NoScript);
        }
        // 915-918, with the engine filter the region already closed.
        let flags = apply_save_target(row.flags, commit.compile_target.as_deref());
        // 931-943: the experience gate. Ferroan has no experience module to ask,
        // so a non-zero experience is refused the way the pin refuses a
        // non-contributor and the row keeps the zero. `commit.experience` is
        // therefore read and discarded here, and the region answers the pin's
        // message from the offer's own read.
        let experience = Uuid::nil();
        // 927, the stop, ahead of the write as the pin's is.
        self.objects.record_item_script_end(local_id, item);
        // 945-948, the one write.
        let written = self
            .objects
            .set_item_asset(
                local_id,
                item,
                commit.asset_id,
                commit.running,
                flags,
                experience,
            )
            .is_some();
        if written {
            // 948's `UpdateInventoryItem(item)` is the one-argument overload
            // too, so it carries the same two effects the notecard arm's does:
            // the serial step inside [`StoredScene::set_item_asset`] and
            // `TriggerScriptChangedEvent(Changed.INVENTORY)` (1440-1441), which
            // is this post. The pin runs it after 927's
            // `RemoveScriptInstance`, whose `RemoveScriptEvents(itemId)`
            // (`SceneObjectPartInventory.cs` 787, over `SceneObjectPart.cs`
            // 3212-3229) has already taken the stopping instance's
            // subscription; Ferroan's counterpart of that stop is recorded
            // above and reaches the script thread on the **next** frame
            // iteration (`frame/run.rs` 603-672), so the walk below still finds
            // the item and the post may reach an instance the pin has already
            // unsubscribed. The arm is refused at the region while this row is
            // open and no case drives it, so the difference is recorded here and
            // in [docs/found/Q896.md](../../../docs/found/Q896.md) rather than
            // guarded against: a guard would have to know when the drain ran,
            // which is the frame's business and not this write's.
            self.post_part_changed(local_id, Self::CHANGED_INVENTORY);
            ObjectItemSaveAnswer::Saved { stopped: true }
        } else {
            ObjectItemSaveAnswer::Refused(ObjectItemRefusal::NoItem)
        }
    }

    /// `Scene.CapsUpdateItemAsset`'s object branch (`Scene.Inventory.cs`
    /// 743-860), the scene half of `UpdateNotecardTaskInventory`.
    ///
    /// The order is the branch's and not the offer's: the part (760-765, with its
    /// `ParentGroup.IsDeleted`), the item (767-772), `CanEditObjectInventory`
    /// (774-775), then the defaultless `InventoryType` switch (777-850) and
    /// `CanEditNotecard`'s prim-inventory branch (782-786, ported by
    /// [`ActionPermissions::can_edit_notecard`], whose own half of the pin is
    /// `PermissionsModule.cs` 1472-1516). A refusal answers `UUID.Zero` and the
    /// notecard arm's uploader turns a zero into
    /// `LLSDAssetUploadError { "Failed to update inventory item asset",
    /// identifier = itemID }` (`UpdateItemAsset.cs` 442-448) — the text Q857's
    /// agent arm already answers, so the region reuses it.
    ///
    /// Two of the branch's alerts are the region's to send and both texts are
    /// already beside the agent arm's: `Insufficient permissions to edit
    /// notecard`, non-modal on the `CanEditNotecard` refusal (784, whose
    /// `false` is `SendAgentAlertMessage`'s `modal` argument), and `Notecard
    /// updated`, chat, on the admission (788). The switch's AnimationSet, Gesture,
    /// Settings and Material arms are out of this row's three names and stay open,
    /// as does its LSL arm (791-800), which no name in the row reaches: the script
    /// pair goes to `UpdateScriptTaskInventory` and its own scene call, and the
    /// agent arm passes a zero object.
    ///
    /// The write carries the row's own `running`, `flags` and `experience_id`
    /// unchanged: the branch assigns no field of the row beside `item.AssetID`
    /// (852-856), where the script arm writes three more words.
    /// [`StoredScene::set_item_asset`] takes all four because the pin's script arm
    /// mutates one row once, and the notecard arm hands back what it read.
    /// 856 is not the whole of the write, though: it is
    /// `sop.Inventory.UpdateInventoryItem(item)`, whose one-argument overload
    /// passes `fireScriptEvents: true, considerChanged: true`
    /// (`SceneObjectPartInventory.cs` 1400-1403) and so steps the part's
    /// inventory serial (1439) and fires `Changed.INVENTORY` (1440-1441) as
    /// well. The store steps the serial and this method posts the event.
    fn commit_object_notecard(
        &self,
        agent: Uuid,
        read: ObjectItemRead,
        item: Uuid,
        commit: ObjectItemCommit,
    ) -> ObjectItemSaveAnswer {
        let (local_id, row) = match read {
            ObjectItemRead::MissingPart => {
                return ObjectItemSaveAnswer::Refused(ObjectItemRefusal::NoPart);
            }
            ObjectItemRead::MissingItem { local_id } => (local_id, None),
            ObjectItemRead::Found { local_id, item } => (local_id, Some(*item)),
        };
        let Some(row) = row else {
            return ObjectItemSaveAnswer::Refused(ObjectItemRefusal::NoItem);
        };
        if !self.can_edit_object_inventory(agent, local_id) {
            return ObjectItemSaveAnswer::Refused(ObjectItemRefusal::NoInventory);
        }
        // 782 sits inside the switch's notecard case and not inside the cap's
        // name, so this gate belongs to a row whose inventory type is a notecard's
        // and to no other: a row of another inventory type reaches no arm of the
        // switch and falls through all six with no check at all — the pin's
        // defaultless switch (777-850) has no default — and the offer's
        // `ItemAssetType` comparison is then the only type gate this arm has, and
        // it ran before the uploader was minted. The gate runs here as well as at
        // the `Save` phase because the pin runs 782 once and Ferroan asks the door
        // twice, and both asks stand in for that one line.
        if row.inv_type == INV_TYPE_NOTECARD
            && !self
                .object_item_gate(agent, local_id, |actor, target| {
                    actor.can_edit_notecard(target, Some(&ItemPerms::from(&row)))
                })
                .unwrap_or(false)
        {
            return ObjectItemSaveAnswer::Refused(ObjectItemRefusal::NoNotecard);
        }
        let written = self
            .objects
            .set_item_asset(
                local_id,
                item,
                commit.asset_id,
                row.running,
                row.flags,
                row.experience_id,
            )
            .is_some();
        if !written {
            return ObjectItemSaveAnswer::Refused(ObjectItemRefusal::NoItem);
        }
        // 856's `UpdateInventoryItem(item)` is the one-argument overload, which
        // passes `fireScriptEvents: true, considerChanged: true`
        // (`SceneObjectPartInventory.cs` 1400-1403), so the row's write carries
        // two effects beside the asset id: `m_inventorySerial++` (1439), which
        // [`StoredScene::set_item_asset`] steps, and
        // `m_part.TriggerScriptChangedEvent(Changed.INVENTORY)` (1440-1441),
        // which is this. The post runs after the write and not before, because
        // the pin's is inside the branch that found the row: a part the store
        // will not hand a target for steps nothing and posts nothing.
        //
        // The event is what a configuration notecard's reader waits for — a
        // script that reloads itself on `changed(integer c) { if (c &
        // CHANGED_INVENTORY) llResetScript(); }` hears the save here and not
        // only at its own start. `considerChanged`'s other two (1443-1448) are
        // the group's: `HasGroupChanged` is the stamp the write ran and
        // `HasInventoryChanged` has no Ferroan field, as
        // [`StoredScene::set_item_asset`]'s doc records.
        self.post_part_changed(local_id, Self::CHANGED_INVENTORY);
        ObjectItemSaveAnswer::Saved { stopped: false }
    }

    /// Run one of the scene's object gates against one part and one item, through
    /// the same actor [`Self::can_edit_object_inventory`] builds and with the same
    /// four fields Q876's two script gates carry
    /// ([docs/found/Q876.md](../../../docs/found/Q876.md)): the service slot is
    /// the login map rather than the revalidated copy, `is_god` is `false` rather
    /// than the live flag, and `friend_grant` answers `false` as the neighbouring
    /// handlers on main pass.
    ///
    /// `None` is a part the store will not hand a target for — hidden, unknown or
    /// gone — which refuses, as the pin's gates refuse a null part
    /// (`PermissionsModule.cs` 1475-1476 and 2130-2131).
    fn object_item_gate<T>(
        &self,
        agent: Uuid,
        local_id: u32,
        body: impl FnOnce(&ActionPermissions, &ActionTarget) -> T,
    ) -> Option<T> {
        let groups = self.login_groups(agent);
        let presence = self.presence_state(agent);
        let administrator = self.is_administrator(agent);
        let bypass = self.objects.bypass_permissions();
        let attachment = self.objects.is_attachment(local_id);
        let script_editors_admins_only = self.objects.script_editors_admins_only();
        self.with_target_attachment(local_id, attachment, |target| {
            let actor = ActionPermissions {
                agent,
                is_god: false,
                mode: if bypass {
                    PermissionMode::Bypass
                } else {
                    PermissionMode::Enforce
                },
                membership: None,
                part_membership: None,
                presence,
                administrator,
                bypass_value: bypass,
                script_editors_admins_only,
                service_group_powers: &|group| groups.get(&group).copied(),
                friend_grant: &no_friend_grant,
            };
            Some(body(&actor, target))
        })
        .flatten()
    }
}

/// The words the region stores an asset under, read off the row the offer's gate
/// admitted (Q896). See [`ObjectItemFacts`] for why they are read at the offer and
/// not at the completion.
fn object_item_facts(row: &InventoryItem) -> ObjectItemFacts {
    ObjectItemFacts {
        name: row.name.clone(),
        description: row.description.clone(),
        asset_type: row.asset_type,
        inv_type: row.inv_type,
        flags: row.flags,
        running: row.running,
        experience_id: row.experience_id,
    }
}
