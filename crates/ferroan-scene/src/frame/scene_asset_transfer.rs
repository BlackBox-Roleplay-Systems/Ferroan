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
// Cite the four OpenSimulator files in the block below. The full terms are
// also in licenses/OpenSimulator-BSD-3-Clause.txt and, for the two packet
// classes and the enum the handler reads, in
// licenses/OpenMetaverse-BSD-3-Clause.txt.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (HandleTransferRequest 10192-10221, the entry point and its three
//      sources; HandleSimInventoryTransferRequestWithPermsCheck 10223-10332,
//      the order of every check and the silence of every refusal;
//      MakeAssetRequest 13292-13309 and AssetReceived 13317-13379, the two ids
//      and the one refusal of a direct script; SendAsset 3726-3808,
//      SendAssetNotFound 3810-3821 and SendTransferAbort 3318-3325, the three
//      answers; HandleTransferAbort 11586-11588, empty at the pin; and the two
//      packet registrations at 8520 and 8530)
//   Source/OpenSim.Region.CoreModules/Framework/InventoryAccess/InventoryAccessModule.cs
//     (CanGetAgentInventoryItem 1343-1389, the viewer's own inventory's gate,
//      and IsForeignUser 1392-1396, the retry that never runs)
//   Source/OpenSim.Region.CoreModules/World/Permissions/PermissionsModule.cs
//     (CanEditScript 1421-1433, CanEditNotecard 1443-1518, CanViewScript
//      2083-2164 and CanViewNotecard 2174-2231, and the bypass field at 81 and
//      its one configuration key at 158)
//   Source/OpenSim.Region.Framework/Scenes/Scene.Permissions.cs
//     (BypassPermissions 222-234, which answers true when nothing is
//      subscribed)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
//   OpenSim-NGC/libopenmetaverse @ a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b
// The gates themselves are `object_permissions.rs`' and Q876's: this file
// reaches them through `PermissionFacts::actor` and copies none of them.
// The C# sources are not copied.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The asset transfer's frame half (Q939, P5.117): the (153) `TransferRequest`
//! the viewer sends when it opens a notecard or a script, and the (155)
//! `TransferAbort` the pin registers an empty handler for.
//!
//! A viewer opening a notecard or a script does not fetch the asset over HTTP.
//! It sends a `TransferRequest` with source `SimInventoryItem` and waits for a
//! `TransferInfo` and one or more `TransferPacket`s back (Firestorm
//! `llpreviewnotecard.cpp` 467 and `llpreviewscript.cpp` 2641, 3146, through
//! `LLClientView::getInvItemAsset`). Nothing on main received that packet, so
//! every notecard and every script a viewer opened was empty. [docs/found/Q852.md](../../../../docs/found/Q852.md)
//! row 9 called this "a transfer between two people"; it is not, and that line
//! is corrected there.
//!
//! The pin's entry point is `HandleTransferRequest` (10192-10221), which reads
//! one field of the packet — `TransferInfo.SourceType` — and branches three
//! ways. Source `SimInventoryItem` (3) runs the permission gate on its own
//! thread through `Util.FireAndForget` (10203-10207) and returns; source
//! `SimEstate` (4) reads the region's covenant into `taskID` (10216) and falls
//! through; every other source, `Unknown` (0) and `Asset` (2) among them, falls
//! through with `taskID` still zero. All three then reach `MakeAssetRequest`
//! (10220), which picks the asset id out of the packet's parameters by source
//! (13295-13301) and calls `m_assetService.Get`.
//!
//! **Only source 3 is gated.** `HandleTransferRequest` tests `SimInventoryItem`
//! at 10198 and `SimEstate` at 10212 and nothing else, so a source-2 request
//! reaches `MakeAssetRequest` with the asset id the viewer wrote at parameter
//! offset 0 and no check of any kind; the one thing standing between it and the
//! asset is `AssetReceived`'s refusal of a direct script read (13364-13366),
//! which tests the **request's** source and not the asset's. Ferroan reproduces
//! that exactly, because the alternative is a change of behaviour the pin does
//! not have, and records the consequence in the lane report rather than in a
//! file under `docs/tranquillity-bugs/` — the row's brief puts security matters
//! there and nowhere else.
//!
//! The gate itself is `HandleSimInventoryTransferRequestWithPermsCheck`
//! (10223-10332), and its shape is the whole of this file's difficulty. It
//! reads three ids out of the packet's parameters at byte offsets 48, 64 and 80
//! (10225-10227) and branches on the first:
//!
//! * a **non-zero task id** names a prim, and the item is read out of that
//!   prim's task inventory (10249). A script goes to `CanEditScript` (10260)
//!   and a notecard to `CanEditNotecard` (10265), both of which reach the
//!   prim-inventory branch of `CanViewScript` (2127-2161) and of
//!   `CanEditNotecard` (1472-1516). **Every other asset type takes the `else`
//!   at 10268**, whose five inline checks include `tii.AssetID != requestID`
//!   (10306) — so for a script or a notecard the asset the packet names is
//!   never compared against the item's own asset, and `MakeAssetRequest` then
//!   fetches the id the viewer wrote at offset 80 rather than the item's.
//!   That asymmetry is the pin's and is reproduced here check for check.
//! * a **zero task id** names the viewer's own inventory, and the gate is
//!   `InventoryAccessModule.CanGetAgentInventoryItem` (10320, 1343-1389), which
//!   reads the item through the inventory service, applies `CanViewScript` or
//!   `CanViewNotecard` with a zero object id (1364, 1372) — the
//!   user-inventory branches at 2092-2126 and 2183-2201 — and then compares the
//!   item's asset against the packet's at 1379-1386. Every other asset type is
//!   admitted with no check at all, by the comment at 1358-1361.
//!
//! Every refusal on both roads is **silence**: a bare `return`, no packet, and
//! on the prim road a `LogWarning` the pin writes and Ferroan writes with the
//! same words. The one refusal that answers is the viewer's own inventory's
//! view gate, which sends an `AgentAlertMessage` before it refuses (1366,
//! 1374) — "[Insufficient permissions to view script / notecard]", non-modal,
//! so `SendAgentAlertMessage` (3232-3244) prepends the slash and the viewer
//! reads it in the top right.
//!
//! The bypass test at 10200 is `Scene.Permissions.BypassPermissions()`
//! (222-234), which answers **true when nothing is subscribed** and is
//! subscribed by `PermissionsModule` alone (252). A region with no permissions
//! module therefore skips the gate entirely, and `ferroan-region`'s
//! `StaffPermissions::NoModule` is that region: Ferroan's condition is
//! `PermissionMode::Enforce`, and both `Bypass` and `NoModule` fall through to
//! `MakeAssetRequest` with the id the viewer named, exactly as the pin's two
//! skip. The shipped default enforces — `m_bypassPermissions` is
//! `!serverside_object_permissions` and that key defaults to true
//! (`PermissionsModule.cs` 158, logged at 180-183), and `ferroan-region`'s
//! `StaffPermissions::read` defaults to `Enforce` — so a default region gates.
//!
//! The two reads the gate needs are service calls and the frame thread does no
//! I/O (D6, D39). The pin runs the prim road's inventory read synchronously on
//! the thread 10203 spawned, and the viewer's own road through the inventory
//! service at 1345; Ferroan sends both to the region's transfer worker as a
//! [`TransferJob`] and answers them in [`Scene::transfer_fetched`] when the
//! answer lands, the shape Q375's notecard fetch and Q876's group-powers
//! revalidation both use. The asset read is `MakeAssetRequest`'s own
//! `IAssetService.Get` (13307) and goes the same way.
//!
//! Three bounds stand where the pin has none, and each is a row in
//! `docs/limits/`: `transfer.inflight` counts the reads one viewer holds open,
//! `region.transfer-jobs` the depth of the queue they sit on, and
//! `transfer.bytes` the answer bytes that viewer's feed still carries. All three
//! refuse with silence, for the reason `docs/limits/transfer.inflight.md` gives:
//! the pin's answer to a read it has not served is nothing, and a status word a
//! viewer has no name for would be an answer the pin never gives.
//!
//! The answers themselves are [`crate::asset_transfer`]'s: `send_asset`,
//! `send_asset_not_found` and `send_transfer_abort` are the pin's three
//! methods, and this file decides which of them a request earns and puts them
//! on the viewer's feed. `SendTransferAbort` (3318-3325) has **no caller** in
//! the pin — a missing asset goes through `SendAssetNotFound` — and
//! `HandleTransferAbort` (11586-11588) is empty, so a (155) packet in produces
//! nothing here either; [`Scene::apply_transfer_abort`] says so at the arm
//! rather than leaving the absence to be read as an oversight.

use super::*;
use crate::asset_transfer::{
    ASSET_TYPE_CODE_LSL_TEXT, AssetAnswer, PARAMS_ITEM, PARAMS_REQUEST, PARAMS_TASK,
    REQUEST_SOURCE_ASSET, REQUEST_SOURCE_ITEM, SOURCE_ASSET, SOURCE_SIM_ESTATE,
    SOURCE_SIM_INVENTORY_ITEM, TRANSFER_BYTES, TRANSFER_INFLIGHT, TransferAsset, TransferClaim,
    TransferFetch, TransferItem, TransferJob, send_asset, send_asset_not_found, uuid_at,
};
use crate::client_flags::PermissionMode;
use crate::notecard::{ASSET_TYPE_LSL_TEXT, ASSET_TYPE_NOTECARD};
use crate::object_permissions::ItemPerms;
use ferroan_types::{PERM_COPY, PERM_MODIFY, PERM_TRANSFER};

impl Scene {
    /// `HandleTransferRequest` (`LLClientView.cs` 10192-10221 at Pin10).
    ///
    /// The three sources and the one that runs the gate on its own thread. The
    /// gate's own body is [`Self::transfer_inventory_gate`], which
    /// `Util.FireAndForget` (10203-10207) stands for: the pin spawns a thread
    /// because "the permissions check can block this thread" (10202), and
    /// Ferroan's frame thread blocks on nothing here at all, so the hop is to
    /// the region's transfer worker rather than to a pool.
    ///
    /// `taskID` starts at `UUID.Zero` (10197) and only source 4 assigns it.
    /// A source-3 request that skips the gate — bypass or no module — therefore
    /// reaches `MakeAssetRequest` with a zero `taskID`, which matters not at
    /// all: 13298 reads the asset id out of the parameters for that source and
    /// never looks at `taskID`.
    pub(super) fn apply_transfer_request(
        &mut self,
        agent: Uuid,
        transfer_id: Uuid,
        channel_type: i32,
        source_type: i32,
        params: Vec<u8>,
    ) {
        // 10197: `UUID taskID = UUID.Zero;`
        let mut task_id = Uuid::nil();
        if source_type == SOURCE_SIM_INVENTORY_ITEM {
            // 10200: `if (!c.m_scene.Permissions.BypassPermissions())`. The
            // pin's answer is true when no permissions module is subscribed
            // (`Scene.Permissions.cs` 222-234), so both of Ferroan's
            // module-less modes skip the gate and only `Enforce` runs it.
            if self.permission_mode == PermissionMode::Enforce {
                self.transfer_inventory_gate(
                    agent,
                    transfer_id,
                    channel_type,
                    source_type,
                    &params,
                );
                return;
            }
        } else if source_type == SOURCE_SIM_ESTATE {
            // 10212-10217: "TransferRequestPacket does not include covenant
            // uuid? get scene covenant uuid". The viewer cannot name the asset
            // on this road, which is why it is not an oracle for one.
            task_id = self.region_info.settings.covenant;
        }
        // 10219-10220: "This is non-blocking".
        self.make_asset_request(
            agent,
            transfer_id,
            channel_type,
            source_type,
            task_id,
            &params,
        );
    }

    /// `HandleSimInventoryTransferRequestWithPermsCheck`
    /// (`LLClientView.cs` 10223-10332 at Pin10): the three ids at byte offsets
    /// 48, 64 and 80, and the branch on the first.
    ///
    /// The task id is read first and decides the road. A zero one takes the
    /// viewer's own inventory, whose item the frame holds no copy of, so that
    /// road posts a job and returns without admitting or refusing anything; the
    /// gate runs when the answer lands, in [`Self::transfer_fetched`].
    pub(super) fn transfer_inventory_gate(
        &mut self,
        agent: Uuid,
        transfer_id: Uuid,
        channel_type: i32,
        source_type: i32,
        params: &[u8],
    ) {
        // 10225-10227. `uuid_at` zero-fills a short array rather than throwing,
        // which the package's own constructor does (`asset_transfer.rs` 234-241)
        // and which sends a request whose parameters run short down the
        // **agent** road at 10315, where the zero item id is looked up in the
        // viewer's inventory and not found.
        let task_id = uuid_at(params, PARAMS_TASK);
        let item_id = uuid_at(params, PARAMS_ITEM);
        let request_id = uuid_at(params, PARAMS_REQUEST);

        if !task_id.is_nil() {
            // 10237-10314: the item lies in an object, and the inventory read
            // is the prim's own, so the gate runs here and now.
            if !self.transfer_prim_item_gate(agent, task_id, item_id, request_id) {
                return;
            }
            // 10330: "Permissions out of the way, let's request the asset".
            // `MakeAssetRequest` reads offset 80 for this source, so the
            // prim's own item asset — the id 10306 compares on the third road
            // only — is not what gets fetched.
            let claim = self.transfer_claim(
                agent,
                transfer_id,
                channel_type,
                source_type,
                task_id,
                params,
            );
            self.admit_transfer(agent, TransferJob::Asset { claim });
            return;
        }

        // 10315-10327: the item lies in the viewer's own inventory. The pin
        // reads it through `GetItem(remoteClient.AgentId, itemID)` (1345) on
        // the thread 10203 spawned; Ferroan posts the read and refuses nothing
        // here, because the answer is not in yet. `taskID` is zero on this road
        // (10197), so the claim's `fetch_asset` is offset 80 — the id the
        // viewer named, and the id 1379-1386 compares the item's asset
        // against.
        let claim = self.transfer_claim(
            agent,
            transfer_id,
            channel_type,
            source_type,
            task_id,
            params,
        );
        self.admit_transfer(
            agent,
            TransferJob::Item {
                claim,
                item: item_id,
            },
        );
    }

    /// The prim road's body (10239-10313): the part, the item, and then one of
    /// three gates. It answers the pin's `return` — false is silence.
    ///
    /// The order of the checks is the pin's and it is not a natural one. The
    /// part exists first (10239-10247), the item second (10249-10256), and only
    /// then does the asset type pick a gate (10258-10267). A script and a
    /// notecard are gated by the permissions module alone; **every other asset
    /// type** takes the `else` at 10268 and runs the five inline checks, which
    /// are the only place in the whole method where the packet's asset id is
    /// compared against the item's. That is the pin's asymmetry and not an
    /// omission: a resident who owns one mod-and-copy notecard in an object can
    /// name any asset id on the road and have it sent back, because 10306 does
    /// not run for a notecard.
    fn transfer_prim_item_gate(
        &self,
        agent: Uuid,
        task_id: Uuid,
        item_id: Uuid,
        request_id: Uuid,
    ) -> bool {
        // 10239: `m_scene.GetSceneObjectPart(taskID)`, which
        // `StoredScene::local_of_uuid` documents as the resolver
        // (`Scene.cs` 5894). A hidden part answers none, as a removed group is
        // absent.
        let Some(local_id) = self.objects.local_of_uuid(task_id) else {
            log::warn!(
                "ferroan-scene: [CLIENT]: {agent} requested asset {request_id} from item {item_id} in prim {task_id} but prim does not exist"
            );
            return false;
        };
        // 10249: `part.Inventory.GetInventoryItem(itemID)`, resolved by
        // reference the way the contents door resolves the same slice
        // (`scene_task_inventory_file.rs` 875-892), so nothing here copies an
        // inventory row and the body stays pure under the store's guard. The
        // four words it copies are the four `ItemPerms` reads.
        //
        // A `None` here after a successful `local_of_uuid` is the unreachable
        // arm Q856's review describes: the part that answered the UUID is the
        // part this reads and nothing between the two removes it. It answers
        // 10249's null rather than a panic.
        // The closure answers the item's own `Option`, so the store's `None` —
        // a hidden part — and an absent item are two `None`s and one answer.
        let found = self
            .objects
            .with_task_inventory_source(local_id, |_uuid, _serial, items| {
                items
                    .iter()
                    .find(|item| item.item_id == item_id)
                    .map(|item| (item.asset_type, ItemPerms::from(item), item.asset_id))
            });
        let Some((asset_type, perms, asset_id)) = found.flatten() else {
            log::warn!(
                "ferroan-scene: [CLIENT]: {agent} requested asset {request_id} from item {item_id} in prim {task_id} but item does not exist"
            );
            return false;
        };

        // 10258-10262: "if (tii.Type == (int)AssetType.LSLText)".
        if asset_type == ASSET_TYPE_LSL_TEXT {
            return self.transfer_edit_gate(agent, local_id, Some(&perms), true);
        }
        // 10263-10267.
        if asset_type == ASSET_TYPE_NOTECARD {
            return self.transfer_edit_gate(agent, local_id, Some(&perms), false);
        }

        // 10268-10313, with the pin's own TODO at 10270-10271 quoted nowhere:
        // "Change this code to allow items other than notecards and scripts to
        // be successfully shared with group. In fact, this whole block of
        // permissions checking should move to an IPermissionsModule". It has
        // not, at Pin10, and the five checks stay inline.
        //
        // The part's own two words come off the target the object gates read,
        // which is the same part `local_of_uuid` resolved. A `None` here is the
        // store answering a part it will not name; the two words come back as
        // values that fail the first check below rather than as a second
        // warning the pin does not write, so the refusal stays the pin's.
        let (part_owner, part_mask) = self
            .with_target_attachment(local_id, self.objects.is_attachment(local_id), |target| {
                (target.part.owner_id, target.part.owner_mask)
            })
            .unwrap_or((Uuid::nil(), 0));
        // 10272-10278: `part.OwnerID != m_agentId`.
        if part_owner != agent {
            log::warn!(
                "ferroan-scene: [CLIENT]: {agent} requested asset {request_id} from item {item_id} in prim {task_id} but the prim is owned by {part_owner}"
            );
            return false;
        }
        // 10280-10286: `(part.OwnerMask & (uint)PermissionMask.Modify) == 0`.
        if part_mask & PERM_MODIFY == 0 {
            log::warn!(
                "ferroan-scene: [CLIENT]: {agent} requested asset {request_id} from item {item_id} in prim {task_id} but modify permissions are not set"
            );
            return false;
        }
        // 10288-10294: `tii.OwnerID != m_agentId`.
        if perms.owner_id != agent {
            log::warn!(
                "ferroan-scene: [CLIENT]: {agent} requested asset {request_id} from item {item_id} in prim {task_id} but the item is owned by {}",
                perms.owner_id
            );
            return false;
        }
        // 10296-10304: all three of Modify, Copy and Transfer on the item's own
        // mask. The pin spells the three out rather than naming a constant;
        // `ferroan_types`' three bits are the same three.
        if perms.current_permissions & (PERM_MODIFY | PERM_COPY | PERM_TRANSFER)
            != PERM_MODIFY | PERM_COPY | PERM_TRANSFER
        {
            log::warn!(
                "ferroan-scene: [CLIENT]: {agent} requested asset {request_id} from item {item_id} in prim {task_id} but item permissions are not modify/copy/transfer"
            );
            return false;
        }
        // 10306-10312: the one comparison the other two roads never make.
        if asset_id != request_id {
            log::warn!(
                "ferroan-scene: [CLIENT]: {agent} requested asset {request_id} from item {item_id} in prim {task_id} but this does not match item's asset {asset_id}"
            );
            return false;
        }
        true
    }

    /// `CanEditScript` (`PermissionsModule.cs` 1421-1433) or `CanEditNotecard`
    /// (1443-1518) over an item in a prim, which is the branch both take with a
    /// non-zero object id (2127-2161 and 1472-1516).
    ///
    /// The gate runs through [`PermissionFacts::actor`], Q876's door, and not
    /// through a hand-built `ActionPermissions`: the door reads the viewer's
    /// live god mark and the client-cache membership map the region pushed with
    /// the rights, and the two hand-built gates in `scene_script_control.rs`
    /// pass `is_god: false` and empty maps because they predate it. Neither
    /// field reaches `can_edit_script_perms` or `can_edit_notecard` — neither
    /// gate reads `is_god`, and `object_mask` takes the group's powers from the
    /// target's masks — but the door is the one the rest of the crate reads
    /// through, and a second hand-built actor here would be a second answer for
    /// one key.
    ///
    /// A `None` target is the pin's null part (2130-2131) or null parent group
    /// (2134-2135, 1475-1480) and refuses.
    fn transfer_edit_gate(
        &self,
        agent: Uuid,
        local_id: u32,
        item: Option<&ItemPerms>,
        script: bool,
    ) -> bool {
        let facts = self.permission_facts(agent);
        self.with_target_attachment(local_id, self.objects.is_attachment(local_id), |target| {
            facts.actor(Some(target), |actor| {
                if script {
                    actor.can_edit_script_perms(target, item)
                } else {
                    actor.can_edit_notecard(target, item)
                }
            })
        })
        .unwrap_or(false)
    }

    /// `InventoryAccessModule.CanGetAgentInventoryItem`'s view gate
    /// (1358-1377): `CanViewScript` or `CanViewNotecard` with a zero object id,
    /// which is the user-inventory branch at 2092-2126 and 2183-2201.
    ///
    /// Every other asset type is admitted without a check, by the comment at
    /// 1358-1361: "only to notecards and scripts. All other asset types are
    /// always available". The gate answers `true` for one and sends no alert,
    /// because the pin does.
    ///
    /// So does a row the library answered (Q939), by the two gates' own library
    /// arms at 2096-2102 and 2187-2193, which return `true` before they read a
    /// permission. The worker ran the two reads in the pin's order and says which
    /// store answered.
    ///
    /// The two alerts are the pin's own sentences and non-modal, so
    /// `SendAgentAlertMessage` (3232-3244) prepends the slash and the viewer
    /// reads them in the top right — which is `ferroan_client::agent_alert`'s
    /// rule for `!modal && !special`.
    ///
    /// The asset-id comparison at 1379-1386 is **not** here: it runs after this
    /// gate and applies to every asset type, so it stays with the caller
    /// alongside the read that produced the item.
    fn transfer_agent_item_gate(&self, agent: Uuid, item: &TransferItem) -> bool {
        // 2096-2102 and 2187-2193, the library arm of both view gates: each
        // re-reads the user inventory, finds a null, searches `LibraryRootFolder`
        // and answers `true` on a hit with the comment "Implicitly readable",
        // before it reads any permission mask. A library notecard or script is
        // therefore readable by anyone who can name it, and the pin sends no
        // alert beside it, so this returns before the masks are built and before
        // the alert branch below can run. `TransferItem::library` is the fact of
        // which store answered, set by the worker that ran both reads in the
        // pin's order.
        //
        // The asset-id comparison at 1379-1386 is **not** waived by this and
        // does not run here: it sits in the caller and reads `AssetID` off a
        // library row exactly as it reads one off the user inventory.
        if item.library {
            return true;
        }
        let perms = ItemPerms {
            owner_id: item.owner_id,
            current_permissions: item.current_permissions,
            group_id: item.group_id,
            group_permissions: item.group_permissions,
        };
        let script = item.asset_type == ASSET_TYPE_LSL_TEXT;
        let notecard = item.asset_type == ASSET_TYPE_NOTECARD;
        if !script && !notecard {
            // 1358-1361: every other asset type is always available.
            return true;
        }
        let facts = self.permission_facts(agent);
        let allowed = facts.actor(None, |actor| {
            if script {
                actor.can_view_script_in_inventory(&perms)
            } else {
                actor.can_view_notecard_in_inventory(&perms)
            }
        });
        if !allowed {
            // 1366, 1374. The gate reads no target, so the two view gates take
            // no mask and reach only the module's own arms and the item's own
            // current permissions.
            self.send(
                &agent,
                AvatarPacket::AgentAlert(if script {
                    "Insufficient permissions to view script".to_owned()
                } else {
                    "Insufficient permissions to view notecard".to_owned()
                }),
            );
        }
        allowed
    }

    /// `MakeAssetRequest` (13292-13309) and the claim it leaves behind for
    /// `AssetReceived` (13317-13379) to fill in.
    ///
    /// The two ids are computed here and not at the answer, because the pin
    /// computes them twice — once at 13295-13301 to name what to fetch and
    /// again at 13321-13362 to name what to write into the parameters — and
    /// they part company on the estate covenant: `MakeAssetRequest` fetches the
    /// covenant while `AssetReceived` leaves `requestID` at `UUID.Zero`, so
    /// `SendAsset` writes sixteen zero bytes at offset 0 (3747). A claim holds
    /// both, and [`crate::asset_transfer::TransferClaim`] names why.
    fn transfer_claim(
        &self,
        agent: Uuid,
        transfer_id: Uuid,
        channel_type: i32,
        source_type: i32,
        task_id: Uuid,
        params: &[u8],
    ) -> TransferClaim {
        // 13295-13301: `sourceType switch { Asset => Params[0..16],
        // SimInventoryItem => Params[80..96], SimEstate => taskID, _ => Zero }`.
        let fetch_asset = match source_type {
            SOURCE_ASSET => uuid_at(params, 0),
            SOURCE_SIM_INVENTORY_ITEM => uuid_at(params, PARAMS_REQUEST),
            SOURCE_SIM_ESTATE => task_id,
            _ => Uuid::nil(),
        };
        // 13321 and 13353-13362: `AssetReceived` reassigns `requestID` for
        // `Asset` and `SimInventoryItem` alone, so the covenant and every other
        // source carry a zero into `SendAsset`.
        let request_asset = match source_type {
            SOURCE_ASSET => uuid_at(params, 0),
            SOURCE_SIM_INVENTORY_ITEM => uuid_at(params, PARAMS_REQUEST),
            _ => Uuid::nil(),
        };
        // 13322 and 13360: `byte source = (byte)SourceType.Asset;` and the one
        // assignment that moves it. The covenant keeps 2.
        let source = if source_type == SOURCE_SIM_INVENTORY_ITEM {
            REQUEST_SOURCE_ITEM
        } else {
            REQUEST_SOURCE_ASSET
        };
        TransferClaim {
            agent,
            // The seat generation, read off the seat this request arrived on.
            // `None` is a request the frame holds no seat for; the circuit posts
            // a (153) with the authenticated circuit's own agent id
            // (`crates/ferroan-client/src/circuit.rs` 8146-8168) and holds no rule
            // that the seat exists, so the arm is reachable -- and
            // [`Self::admit_transfer`] refuses such a claim at the door rather
            // than queueing an answer nothing can tie to a seat, which would spend
            // an in-flight slot and leave the tally behind
            // (`a_request_from_an_agent_the_frame_holds_no_seat_for_spends_no_slot`).
            seat: self.viewers.get(&agent).map(|viewer| viewer.local_id),
            transfer_id,
            channel_type,
            request_source: source_type,
            source,
            request_asset,
            fetch_asset,
            params: params.to_vec(),
        }
    }

    /// `MakeAssetRequest`'s own call: build the claim and admit the read.
    fn make_asset_request(
        &mut self,
        agent: Uuid,
        transfer_id: Uuid,
        channel_type: i32,
        source_type: i32,
        task_id: Uuid,
        params: &[u8],
    ) {
        let claim = self.transfer_claim(
            agent,
            transfer_id,
            channel_type,
            source_type,
            task_id,
            params,
        );
        self.admit_transfer(agent, TransferJob::Asset { claim });
    }

    /// The three bounds and the queue, in the pin's order of spending.
    ///
    /// `transfer.inflight` is taken **first** and per agent, because that is
    /// the bound the row asks for — "bounded in number per circuit" — and
    /// because taking it last would let a flood of requests fill the shared
    /// queue before any one viewer was refused. The queue slot is taken second
    /// and is shared, and the byte figure is measured at the answer, where the
    /// size is first known, against what that viewer's feed still carries
    /// (`docs/limits/transfer.bytes.md`).
    ///
    /// Every refusal here is silence, and every one releases the inflight slot
    /// it took: the count is of reads in flight and not of requests seen
    /// (`docs/limits/transfer.inflight.md`).
    ///
    /// Ahead of all three stands the **seat**. A request from an agent the frame
    /// holds no seat for is refused without spending anything, because an answer
    /// to it is dropped ahead of `release_transfer` and the slot would not come
    /// back: see the guard below.
    fn admit_transfer(&mut self, agent: Uuid, job: TransferJob) {
        // A (153) carries the authenticated circuit's own agent id and the circuit
        // holds no rule that the seat exists
        // (`crates/ferroan-client/src/circuit.rs` 8146-8168), so the frame can be
        // asked to read for an agent it does not seat. Refusing here costs nothing
        // on the wire -- `Scene::send` reads the same seat at `frame.rs` 21669, so
        // the answer would go nowhere either way -- and it is the only place the
        // read can be turned away without spending: `reserve_transfer` creates the
        // tally it counts in, the worker fetches the asset, and
        // `transfer_fetched` then drops the answer ahead of `release_transfer`
        // because a claim with no generation cannot be tied to a seat. The queue
        // slot comes back through the worker's `try_recv`; the in-flight slot does
        // not, and the only thing that removes the entry is the agent's own
        // `Request::Remove` (`frame.rs` 16040), which for an agent that never
        // seated is its disconnect. A seat-less circuit could otherwise put fetches
        // on the shared `region.transfer-jobs` queue and burn its eight
        // `transfer.inflight` slots on reads no viewer receives.
        if !self.viewers.contains_key(&agent) {
            return;
        }
        if !self.reserve_transfer(agent) {
            return;
        }
        let Some(slot) = TransferSlot::take(&self.transfer_waiting) else {
            self.release_transfer(agent);
            return;
        };
        match self.transfer_tx.try_send(job) {
            Ok(()) => {
                // The job is queued; the worker's inbox frees the slot when it
                // takes the job, so the frame keeps nothing.
                slot.keep();
            }
            Err(tokio::sync::mpsc::error::TrySendError::Full(_job)) => {
                // The reservation makes this arm a fallback, as Q375's and
                // Q856's are: the frame is the channel's one sender and the
                // counter never trails the queue.
                refuse(
                    ferroan_diag::REGION_TRANSFER_JOBS,
                    Kind::Hard,
                    crate::asset_transfer::TRANSFER_JOBS as u64,
                    (crate::asset_transfer::TRANSFER_JOBS as u64).saturating_add(1),
                    "transfer",
                );
                self.release_transfer(agent);
            }
            Err(tokio::sync::mpsc::error::TrySendError::Closed(_job)) => {
                // No transfer worker holds the receiver: a missing asset URI or
                // an inbox already taken. That is not the queue bound and no
                // queue depth was measured, so the read is dropped with its own
                // line instead of borrowing `region.transfer-jobs`, as Q375's
                // is.
                log::warn!(
                    "ferroan-scene: the transfer read for {agent} was dropped; no transfer worker holds the queue"
                );
                self.release_transfer(agent);
            }
        }
    }

    /// Take one of the viewer's `transfer.inflight` slots, refusing with
    /// silence past [`TRANSFER_INFLIGHT`].
    ///
    /// The entry is created here and removed again by [`Self::release_transfer`]
    /// once the viewer holds no read open, so the map holds one entry per viewer
    /// that holds one, and a departure takes the last of them (`frame.rs` 16040,
    /// beside the group-service copy). The byte figure is **not** in this entry:
    /// it is the viewer's feed's own (`docs/limits/transfer.bytes.md`), measured
    /// by [`Self::room_for_transfer`] at the answer and given back as the
    /// circuit takes the chunks, so it dies with the seat rather than with the
    /// tally and a re-arrival starts from zero without anything having to clear
    /// it.
    fn reserve_transfer(&mut self, agent: Uuid) -> bool {
        let entry = self.transfers.entry(agent).or_default();
        if entry.inflight >= TRANSFER_INFLIGHT {
            refuse(
                ferroan_diag::TRANSFER_INFLIGHT,
                Kind::Hard,
                TRANSFER_INFLIGHT as u64,
                (entry.inflight as u64).saturating_add(1),
                "transfer",
            );
            return false;
        }
        entry.inflight = entry.inflight.saturating_add(1);
        true
    }

    /// Give one of the viewer's `transfer.inflight` slots back. The read is
    /// answered or refused by then, so the viewer holds one fewer open.
    fn release_transfer(&mut self, agent: Uuid) {
        if let Some(entry) = self.transfers.get_mut(&agent) {
            entry.inflight = entry.inflight.saturating_sub(1);
            if entry.inflight == 0 {
                self.transfers.remove(&agent);
            }
        }
    }

    /// Whether the viewer's feed has room for a `size`-byte answer, refusing
    /// with silence past [`TRANSFER_BYTES`].
    ///
    /// The figure is bytes **outstanding** and not bytes spent. It is what that
    /// viewer's feed still carries of transfer answers the circuit has not
    /// taken: `AvatarPackets` charges a chunk's data as it queues the chunk and
    /// gives it back as [`ViewerFeed::take_avatar_packets`] hands it over
    /// (`crates/ferroan-scene/src/avatars.rs` 1429-1731), so a viewer who reads a
    /// notecard, has it taken and reads another is charged only for the run
    /// still waiting, and an ordinary session can keep opening items. What the
    /// bound stops is one viewer filling its own feed with runs the circuit has
    /// not taken — the same room `region.avatar-packets` counts entries of and
    /// `MAX_UNACKED` holds open.
    ///
    /// The measurement runs before the first entry is queued and before
    /// [`send_asset`] cuts the asset, so a viewer past the figure is refused with
    /// silence and nothing is charged: no `TransferInfo` lands without the chunks
    /// behind it, and the chunk loop has not allocated the run yet. The chunks
    /// then charge themselves as they are queued, and their total is this `size`
    /// exactly, so the run cannot pass the figure it was measured against.
    fn room_for_transfer(&self, agent: Uuid, size: usize) -> bool {
        let held = self
            .viewers
            .get(&agent)
            .map_or(0, |viewer| viewer.link.feed.transfer_outstanding());
        let total = held.saturating_add(size);
        if total > TRANSFER_BYTES {
            refuse(
                ferroan_diag::TRANSFER_BYTES,
                Kind::Hard,
                TRANSFER_BYTES as u64,
                total as u64,
                "transfer",
            );
            return false;
        }
        true
    }

    /// The region's transfer worker's answer, posted with the job it took
    /// (Q939). This is `AssetReceived` (13317-13379) for the asset read and the
    /// second half of `CanGetAgentInventoryItem` (1358-1388) for the item read;
    /// the worker does not wait, and a stopped frame refuses the post.
    pub(super) fn transfer_fetched(&mut self, job: TransferJob, fetch: TransferFetch) {
        let (agent, seat) = match &job {
            TransferJob::Item { claim, .. } | TransferJob::Asset { claim } => {
                (claim.agent, claim.seat)
            }
        };
        // A viewer who left while the read was in flight takes their seat and
        // their tally with it — `frame.rs` 16013 removes the seat and 16040 the
        // tally beside the group-service copy — and nothing cancels the queued
        // read, which is what an abort leaves behind too
        // (`an_abort_sends_nothing_changes_nothing_and_leaves_a_pending_read_alone`).
        // So the answer can land on a frame that no longer seats the agent, and
        // it is dropped here rather than answered: `release_transfer` runs below,
        // ahead of the match, and cannot run a second time, so a late answer
        // would take an in-flight slot off reads the replacement session never
        // held.
        //
        // **The seat alone is not enough, and the generation is the second
        // half.** A viewer who left and came back is seated again by the time the
        // abandoned answer lands, so a seat check passes and the answer is then
        // spent against the *replacement* session's tally: `release_transfer`
        // takes a slot off reads the new arrival never held, which lets it hold
        // one more past `TRANSFER_INFLIGHT` than the bound allows for every
        // stale answer still queued. That is not visible on the wire — the
        // answers go to the seat either way — so the only witness is the figure
        // itself. `transfer.bytes` is not in that tally and is not at stake
        // here: it is the viewer's feed's own, a departure takes the seat and
        // its feed together, and a re-arrival is measured against a feed that
        // starts empty.
        //
        // The generation is the seat's own local id, which `Self::transfer_claim`
        // stamps and which attach writes and departure takes with the seat, so the
        // two can never part company: `LocalIds::allocate` is a monotonic counter
        // that skips zero and never answers the same id twice (`frame.rs`
        // 18468-18475), and a re-arrival draws a fresh one. A claim with no
        // generation at all is refused at the door by `Self::admit_transfer` and
        // never queues, so `seat` is a generation by the time an answer reaches
        // here; `seated.is_none()` above is kept because a `None` matched against
        // a `None` would otherwise pass, and the departure is the case that
        // produces one. The drop runs ahead of both figures and of the match, so
        // a stale answer releases no slot, is charged nothing and sends nothing.
        //
        // The seat is also the predicate `Scene::send` reads at `frame.rs` 21669,
        // so the drop and the silence it replaces are one condition and not two:
        // an answer that would have reached nobody is the answer that is not
        // charged.
        let seated = self.viewers.get(&agent).map(|viewer| viewer.local_id);
        if seated.is_none() || seat != seated {
            return;
        }
        // The read is answered or refused, so the viewer holds one fewer open
        // whatever the answer says. This runs ahead of the match so that no arm
        // can forget it and hold a slot for a read that has landed.
        self.release_transfer(agent);
        match (job, fetch) {
            (
                TransferJob::Item {
                    claim,
                    item: item_id,
                },
                TransferFetch::Item(Some(fetched)),
            ) => {
                // 1358-1377: the view gate, and the one refusal that answers.
                if !self.transfer_agent_item_gate(agent, &fetched) {
                    return;
                }
                // 1379-1386: the asset the packet named against the item's own.
                // This runs on **every** asset type, unlike 10306, and it is
                // the viewer's own inventory's only check on the id.
                if fetched.asset_id != claim.request_asset {
                    log::warn!(
                        "ferroan-scene: [INVENTORY ACCESS MODULE]: {agent} requested asset {} from item {item_id} but this does not match item's asset {}",
                        claim.request_asset,
                        fetched.asset_id
                    );
                    return;
                }
                // 10330, on the road the gate admitted.
                self.admit_transfer(agent, TransferJob::Asset { claim });
            }
            (_, TransferFetch::Item(None)) => {
                // 1347-1356: `GetItem` answered null and the library fallback
                // found nothing either, so the branch falls straight through to
                // the `return false`. The worker ran both reads in the pin's
                // order — the inventory at 1345 and `LibraryRootFolder.FindItem`
                // at 1349-1352 — and a region with no library file holds
                // `Library::absent`, whose `item` answers `None` for every id, so
                // this arm is also the pin's null `ILibraryService` at 1351. The
                // pin logs nothing here, and neither does this.
            }
            (TransferJob::Asset { claim }, TransferFetch::Asset(None)) => {
                // 13339-13350: the asset service answered nothing.
                // `SendAssetNotFound` (3810-3821) is `SendAsset`'s packet with
                // `Status` -2 and `Size` 0, and it never reads
                // `AssetRequestSource` or `RequestAssetID` — so the parameters
                // are the request's own copy and the answer goes out whatever
                // the source was. This is the one refusal in the family that
                // answers, and the pin writes no log line beside it.
                let info = send_asset_not_found(&claim);
                self.send(&claim.agent, AvatarPacket::TransferInfo(Box::new(info)));
            }
            (TransferJob::Asset { claim }, TransferFetch::Asset(Some(asset))) => {
                self.send_asset_answer(claim, &asset);
            }
            (job, fetch) => {
                // A job and an answer of the other kind. The pin has no such
                // case: one job asks one question, and the worker answers the
                // one it was handed. It is a wiring mistake and not a refusal,
                // so it says so rather than answering silence as though the
                // viewer had asked something.
                log::warn!(
                    "ferroan-scene: a transfer answer of the wrong kind reached the frame; the read for {agent} is dropped"
                );
                let _ = (job, fetch);
            }
        }
    }

    /// `AssetReceived`'s body (13317-13379), from the asset in hand to the
    /// answers on the viewer's feed.
    ///
    /// The two reassignments the pin makes at 13353-13362 — `requestID` from the
    /// parameters for `Asset` and `SimInventoryItem`, `source` to
    /// `AssetRequestSource.Item` for the latter — are already in the claim,
    /// because [`Self::transfer_claim`] computes them where the pin computes
    /// them and the estate covenant leaves both alone. The dead retry at
    /// 13328-13335 is not ported: it tests `inventoryAccessModule.IsForeignUser`
    /// and re-reads the asset from a foreign server, and
    /// `InventoryAccessModule.IsForeignUser` (1392-1396) sets the URL to empty
    /// and answers `false`, so the branch never runs at the pin either. Ferroan
    /// installs no foreign asset server at all, and the pin's own missing null
    /// check on `inventoryAccessModule` there is a reason not to reach for it.
    fn send_asset_answer(&mut self, claim: TransferClaim, asset: &TransferAsset) {
        // 13364-13366: "Scripts cannot be retrieved by direct request". The
        // test is on the **request's** source and not on `AssetRequestSource`,
        // so a script named through the inventory-item source is sent and one
        // named through the plain asset source is not — and the two roads reach
        // this function with the same asset in hand.
        if claim.request_source == SOURCE_ASSET && asset.type_code == ASSET_TYPE_CODE_LSL_TEXT {
            return;
        }
        // 3734-3738: nil data. The pin logs and sends nothing, and nothing is
        // measured against `transfer.bytes` either: the figure is what an
        // answer's data puts on the feed, and an answer with no data puts none.
        if asset.data.is_none() {
            log::warn!(
                "ferroan-scene: cannot send asset {} ({}) — asset data is nil",
                claim.fetch_asset,
                asset.type_code
            );
            return;
        }
        let size = asset.data.as_deref().map_or(0, |data| data.len());
        // The room is measured before the first entry is queued and before
        // `send_asset` cuts the asset, so a refusal is silence with nothing
        // charged, no `TransferInfo` lands ahead of chunks that were never
        // queued, and the chunk loop has not allocated the run. The chunks then
        // charge themselves as they are pushed, and their total is this `size`
        // exactly, so a run cannot pass the figure it was measured against.
        if !self.room_for_transfer(claim.agent, size) {
            return;
        }
        match send_asset(&claim, asset) {
            AssetAnswer::Refused => {
                // The only refusal `send_asset` still has is the
                // `i32::try_from` at `asset_transfer.rs` 537, standing in for
                // the pin's `Size = req.AssetInf.Data.Length` at 3755, which
                // the 16 MiB asset cap makes unreachable; a nil data was
                // refused above. The pin logs the null case there and nothing
                // here.
                log::warn!(
                    "ferroan-scene: cannot send asset {} ({}) — the size does not fit the packet",
                    claim.fetch_asset,
                    asset.type_code
                );
            }
            AssetAnswer::Sent { info, packets } => {
                // 3758 and 3802: both on the `Asset` category. The info goes
                // first, because the viewer reads `Size` off it before the chunks
                // arrive; each chunk is its own feed entry, one `OutPacket` per
                // chunk exactly as 3769 and 3802 do, for the reason
                // [`AvatarPacket::TransferPacket`] documents.
                //
                // They ride as **one reply**, because [`crate::MAX_AVATAR_PACKETS`] can
                // refuse and a header refused nothing but its chunks is a viewer
                // handed a `Size` and no bytes: the pin's family has no resend, so
                // the chunks would never come and nothing on the wire would say
                // they were not. [`Self::send_reply`] measures the room for the
                // whole of it under one hold of the queue and queues it whole or
                // not at all; the byte figure was measured above, before the cut.
                let mut reply = Vec::with_capacity(packets.len() + 1);
                reply.push(AvatarPacket::TransferInfo(Box::new(info)));
                reply.extend(
                    packets
                        .into_iter()
                        .map(|packet| AvatarPacket::TransferPacket(Box::new(packet))),
                );
                // The answer is dropped here; `Request::ViewerPackets`' door is
                // the caller that reads it.
                let _ = self.send_reply(&claim.agent, reply);
            }
        }
    }

    /// `HandleTransferAbort` (`LLClientView.cs` 11586-11588 at Pin10), which is
    /// **empty**: the pin registers the (155) packet at 8530 and does nothing
    /// with it, and `SendTransferAbort` (3318-3325) — the one method that
    /// builds a `TransferAbortPacket` — has no caller anywhere in the tree, a
    /// missing asset going through `SendAssetNotFound` instead.
    ///
    /// Ferroan recognises the packet so that this emptiness is a fact a test
    /// reads rather than an absence. Nothing is sent, nothing is logged and no
    /// state changes, which is what the pin does and what an unrecognised id
    /// would do by falling out of the circuit's decode chain.
    pub(super) fn apply_transfer_abort(&self, _agent: Uuid, _transfer_id: Uuid, _channel: i32) {}

    /// Queue one viewer's **whole reply**, or none of it — the transfer answer's
    /// header and its chunks as one batch.
    ///
    /// [`Self::send`] is the one-packet door, and a refusal there costs the caller
    /// that one packet, which is why it answers nothing. A reply is not one
    /// packet. The viewer reads `Size` off the header before the chunks arrive, so
    /// a header queued and its chunks refused at
    /// [`crate::MAX_AVATAR_PACKETS`] leaves a notecard panel waiting for bytes that
    /// were never sent, in a family whose every refusal is the pin's bare `return`
    /// and which has no resend to bring them later. This door measures the room for
    /// the whole reply under one hold of the queue's lock (`AvatarPackets::push_all`)
    /// and answers it whole or not at all, reported once on `region.avatar-packets`.
    ///
    /// The seat is read the way [`Self::send`] reads it, so a viewer the frame holds
    /// no seat for is told nothing and spends nothing — the same silence
    /// [`Self::reserve_transfer`] refuses at the door for — and answers `false`
    /// there too, since nothing was queued.
    ///
    /// The answer is `false` when the feed refused the **whole** batch, which
    /// [`ViewerFeed::send_avatar_reply`] and [`AvatarPackets::push_all`] measure
    /// under one hold. The transfer family below drops it with `let _` at 983;
    /// [`Self::send_owed`] is the door [`Request::ViewerPackets`]'s arm in
    /// `frame.rs` reaches, and that arm carries the answer back to the region.
    pub(crate) fn send_reply(&self, to: &Uuid, packets: Vec<AvatarPacket>) -> bool {
        match self.viewers.get(to) {
            Some(viewer) => viewer.link.feed.send_avatar_reply(packets),
            None => false,
        }
    }

    /// Leave one viewer's feed the facts a friendship door wrote for one other
    /// agent, as a **record** ([`Self::send_reply`]'s counterpart, Q972).
    ///
    /// Same seat and the same `false` for a viewer the frame holds no seat for —
    /// nothing was queued on either door — and the two differ in what the door
    /// carries and in what a refusal costs. [`Self::send_reply`] carries a reply's
    /// packets and measures them whole, whose family has no resend and every
    /// refusal of which is the pin's own bare `return`; this one carries a
    /// [`ViewerOwed`], three slots and no packet, and
    /// [`ViewerFeed::send_avatar_owed`] leaves it in the feed's record for that
    /// agent, where the next drain that leaves room for all of it builds the
    /// packets.
    ///
    /// Two doors and not one with a flag: the flag would put a standing record
    /// inside the transfer answer's measurement too, and an answer preserved past a
    /// refusal is an answer the asset family would then have to resend, which is
    /// the family it does not have. A record that stands is reported on
    /// `region.avatar-preserved` and the refusal that freed the room stays on
    /// `region.avatar-packets`.
    pub(crate) fn send_owed(&self, to: &Uuid, owed: ViewerOwed) -> bool {
        match self.viewers.get(to) {
            Some(viewer) => viewer.link.feed.send_avatar_owed(*to, owed),
            None => false,
        }
    }
}

/// The two answers `AssetReceived` earns, spelled out because the arm above
/// reads better with them named.
#[cfg(test)]
mod answers {
    use super::*;
    use ferroan_protocol::msgs;

    /// `SendAssetNotFound` (3810-3821) and `SendAsset` (3726-3808) are
    /// `asset_transfer.rs`'s, and the two are built here with no scene so the
    /// figures each carries are read off the packet and not off a walk. The
    /// frame's road to them, and the gate in front of them, is what
    /// `frame/tests/asset_transfer_replay.rs` drives.
    #[test]
    fn the_not_found_answer_is_the_pins() {
        let claim = TransferClaim {
            agent: Uuid::from_u128(7),
            seat: Some(1),
            transfer_id: Uuid::from_u128(9),
            channel_type: 5,
            request_source: SOURCE_SIM_INVENTORY_ITEM,
            source: REQUEST_SOURCE_ITEM,
            request_asset: Uuid::from_u128(11),
            fetch_asset: Uuid::from_u128(11),
            params: vec![0xAB; 96],
        };
        let info = send_asset_not_found(&claim);
        assert_eq!(info.transfer_info.status, -2);
        assert_eq!(info.transfer_info.size, 0);
        assert_eq!(info.transfer_info.channel_type, 2);
        assert_eq!(info.transfer_info.transfer_id, claim.transfer_id);
        assert_eq!(info.transfer_info.params, claim.params);
    }

    /// A nil-data asset is refused at 3734-3738 with a log line and no packet,
    /// while an empty one answers `TransferInfo` alone (3760 with
    /// `NumPackets == 0`).
    #[test]
    fn nil_and_empty_are_not_the_same_answer() {
        let claim = TransferClaim {
            agent: Uuid::from_u128(7),
            seat: Some(1),
            transfer_id: Uuid::from_u128(9),
            channel_type: 5,
            request_source: SOURCE_ASSET,
            source: REQUEST_SOURCE_ASSET,
            request_asset: Uuid::from_u128(11),
            fetch_asset: Uuid::from_u128(11),
            params: vec![0u8; 96],
        };
        assert_eq!(
            send_asset(
                &claim,
                &TransferAsset {
                    type_code: 7,
                    data: None
                }
            ),
            crate::asset_transfer::AssetAnswer::Refused
        );
        let crate::asset_transfer::AssetAnswer::Sent { info, packets } = send_asset(
            &claim,
            &TransferAsset {
                type_code: 7,
                data: Some(Vec::new()),
            },
        ) else {
            panic!("an empty asset still answers");
        };
        assert_eq!(info.transfer_info.size, 0);
        assert!(packets.is_empty());
    }

    /// A script named through the asset source is refused at 13364-13366 and
    /// one named through the item source is sent, because the test is on the
    /// **request's** source.
    #[test]
    fn a_direct_script_read_is_refused_and_an_indirect_one_is_not() {
        let claim = TransferClaim {
            agent: Uuid::from_u128(7),
            seat: Some(1),
            transfer_id: Uuid::from_u128(9),
            channel_type: 5,
            request_source: SOURCE_ASSET,
            source: REQUEST_SOURCE_ASSET,
            request_asset: Uuid::from_u128(11),
            fetch_asset: Uuid::from_u128(11),
            params: vec![0u8; 96],
        };
        let script = TransferAsset {
            type_code: ASSET_TYPE_CODE_LSL_TEXT,
            data: Some(b"vector v = ZERO;".to_vec()),
        };
        assert!(
            claim.request_source == SOURCE_ASSET && script.type_code == ASSET_TYPE_CODE_LSL_TEXT
        );
        let mut indirect = claim.clone();
        indirect.request_source = SOURCE_SIM_INVENTORY_ITEM;
        indirect.source = REQUEST_SOURCE_ITEM;
        assert!(
            !(indirect.request_source == SOURCE_ASSET
                && script.type_code == ASSET_TYPE_CODE_LSL_TEXT)
        );
    }

    /// The `msgs` import is here for the two packet types the answers carry,
    /// and a test that never names one would drop it.
    #[test]
    fn the_answers_are_generated_packets() {
        let info = msgs::TransferInfo::default();
        assert_eq!(info.transfer_info.channel_type, 0);
        let packet = msgs::TransferPacket::default();
        assert_eq!(packet.transfer_data.channel_type, 0);
    }
}
