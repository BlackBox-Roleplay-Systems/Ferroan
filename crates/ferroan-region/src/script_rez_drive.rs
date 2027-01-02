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
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPartInventory.cs
//   Source/OpenSim.Region.CoreModules/Framework/InventoryAccess/InventoryAccessModule.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs
//   Source/OpenSim.Region.CoreModules/ServiceConnectorsOut/Asset/LocalAssetServiceConnector.cs
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/OpenSim.Region.CoreModules/World/Permissions/PermissionsModule.cs
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateManagementModule.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's script-rez worker (Q450d, P4.G6.4d): one task drains the
//! queue the frame's admitted script rez jobs arrive on, reads the object
//! asset and hands it back through [`TerrainFrame::script_rez_asset`], then
//! starts the scripts of whatever the placement rezzed (Q450e).
//!
//! The split is the one [`crate::rez_drive`] runs for the agent's own
//! inventory: the frame thread owns the scene state and does no I/O (D39), so
//! [`TerrainFrame::script_rez`] answers every refusal that reads no asset at
//! once and queues the jobs that reached the object. C# reads the asset
//! synchronously inside `Scene.RezObject`
//! (`SceneObjectPartInventory.cs` 1241, `Scene.AssetService.Get`), on the
//! script's own async worker, and Ferroan's equivalent of that worker is this
//! task.
//!
//! One task, so one job at a time, and the hold is the worker's: it takes a job
//! off the queue and keeps that job's reply sender across the whole `get_asset`
//! await, so a slow asset service parks every queued caller for up to the
//! client's thirty-second timeout (`crates/ferroan-region/src/main.rs` 986).
//! The pin does not narrow this — each script's rez runs to completion on its
//! own async worker. The queue's own slot frees when `recv` takes the job, so a
//! region at its bound keeps admitting and every job behind a slow read waits
//! for it. The serial drain is Ferroan's bound and the shape [`crate::rez_drive`]
//! runs for the agent's inventory rez; overlapping the reads would put a task on
//! the region's per call, which D6 does not allow.
//!
//! Q450e added a second hold to that one. The frame answers the caller and
//! *then* hands the placed group's script items and the call's start parameter
//! over on a channel the worker opens per job, so the answer — and with it the
//! `object_rez` post the placement made — is on its way before this worker can
//! have begun a single load. How long that hold runs is not fixed, and not
//! necessarily shorter than the first: the walk fetches every seed the placed
//! object carries in turn, up to `region.rez-script-seeds` of them, each behind
//! the asset client's thirty-second timeout, so its length follows the object's
//! script count and the asset service's latency, and every job queued behind it
//! waits for that walk. The walk is
//! [`crate::rez_drive::start_rez_scripts`], the same function the agent's rez
//! runs, because the pin's door is the same one
//! (`SceneObjectPartInventory.cs` 369–387) and the two differ only in the
//! parameter: 0 for a packet rez (`InventoryAccessModule.cs` 1114), the call's
//! own for a script's (`Scene.Inventory.cs` 3472). A job whose object carried
//! no LSL item hands over an empty list and the walk does not run, which is the
//! common case and the one every recording but the `scripted` section holds.
//!
//! The `DisableScripts` flag is not a fact either door or the walk carries:
//! the pin tests `RegionInfo.RegionSettings.DisableScripts` inside
//! `CreateScriptInstance` (`SceneObjectPartInventory.cs` 494), at the moment
//! each script instance is created, so the gate is read **per script** and the
//! walk that starts them asks the frame's live model at each script's
//! admission — an estate write that lands during one seed's fetch governs the
//! seeds after it, and a re-enabled region starts the next script again. The
//! frame thread owns the model (D39), so each read is a request like any other
//! the walk makes. The pin's own read for the object's first script falls
//! earlier still, inside the placement itself (`Scene.Inventory.cs` 3472), and
//! Ferroan has nowhere to put its own: the frame does no I/O, so this worker is
//! the only thread that can start a script, and a write landing between the
//! two governs the walk here where the pin applied the earlier value. A frame
//! that has stopped answers nothing and the walk ends where it stands, the
//! scene that would have received the remaining scripts being gone with it.
//!
//! A lookup that fails is the pin's null: `AssetService.Get` answers null for
//! an asset that is not there and for an outage alike
//! (`LocalAssetServiceConnector.cs` 139–163), and
//! [`TerrainFrame`]'s plan turns a null into `RezChecked`'s
//! "The object failed to rez" answer (`LSLSystemAPI.cs` 6490–6495). The bytes
//! the asset service returns are bounded before they are read: the service's
//! own reply ceiling (`http.asset-body`) and the object-document ceiling the
//! plan's reader applies (`object.xml-bytes`, in docs/limits/). The script walk
//! is bounded by the same limit the agent's rez reports under
//! (`region.rez-script-seeds`), so one object's items cannot spend the other's
//! fan-out.
//!
//! The job's owner's group memberships are read in the same round trip (Q876's
//! second review finding). The pin's `Scene.RezObject` hands
//! `PermissionsModule.CanRezObject` the source part's `OwnerID`
//! (`Scene.Inventory.cs` 3498) and that call asks the group service for the
//! parcel's group by UUID (`PermissionsModule.cs` 1814, 1816) — no presence and
//! no client cache — so a script whose owner logged out still rez'd on that
//! owner's group powers at Pin10. The frame thread does no I/O (D39) and the
//! scene's copy of those powers is keyed by an agent with an open viewer, so the
//! worker carries the map back beside the asset and the plan's parcel gate reads
//! it. A failed fetch is the pin's null here as well: `GroupMemberPowers`
//! answers false when the connector fails (546–560), which is an empty map.
//!
//! Shutdown aborts the task, as it aborts the copy and rez workers: a rez in
//! flight is abandoned the way the pin's handler thread dies with the process,
//! and the caller's reply channel drops with the task instead of hanging it.

use std::collections::BTreeMap;
#[cfg(test)]
use std::sync::atomic::AtomicU32;
use std::sync::{Arc, Mutex};

use ferroan_scene::inventory_rez::RezAsset;
use ferroan_scene::script_rez::{RezJob, ScriptRezAnswer};
use ferroan_scene::{EngineLayout, RegionScriptItem, TerrainFrame};
use tokio::sync::{mpsc::Receiver, oneshot, oneshot::Sender};

use crate::groups::GroupsClient;
use crate::region_scripts::StartChat;
use crate::remote_asset::AssetClient;
use crate::rez_drive::start_rez_scripts;

/// Spawn the one script-rez worker. The inbox comes from
/// [`TerrainFrame::script_rez_inbox`]; `assets` is the region's asset service
/// client, the same one the agent's rez worker reads, and `groups` is the
/// region's groups client, which the job's owner's memberships are read from
/// beside the asset (Q876's second review finding).
///
/// The script facts this worker takes (Q450e) are the ones
/// [`crate::rez_drive::spawn`] takes, and for the same reasons: `engines` is the
/// region's engine layout and `chat` the started items' chat route, which the
/// rezzed object's `on_rez` says ride. Neither door carries the
/// `RegionSettings.DisableScripts` flag: the pin tests it per script instance
/// (`SceneObjectPartInventory.cs` 494), so the walk reads the frame's live
/// model at each script's admission and an estate write moves it while the
/// region runs.
pub fn spawn(
    frame: Arc<TerrainFrame>,
    inbox: Receiver<(RezJob, Sender<ScriptRezAnswer>)>,
    assets: AssetClient,
    groups: GroupsClient,
    engines: EngineLayout,
    chat: Option<Arc<Mutex<StartChat>>>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move { run(frame, inbox, assets, groups, engines, chat).await })
}

async fn run(
    frame: Arc<TerrainFrame>,
    mut inbox: Receiver<(RezJob, Sender<ScriptRezAnswer>)>,
    assets: AssetClient,
    groups: GroupsClient,
    engines: EngineLayout,
    chat: Option<Arc<Mutex<StartChat>>>,
) {
    while let Some((job, reply)) = inbox.recv().await {
        let asset_id = job.item.asset_id;
        // The two reads the pin makes for this one rez, together: `Scene.RezObject`
        // reads the asset and `PermissionsModule.CanRezObject` the owner's
        // parcel-group membership, and the frame thread can run neither (D39).
        // `join!` polls both on this task and starts no second one, so the
        // serial drain above is unchanged and the rez's wait is the slower of the
        // two reads rather than their sum.
        let owner = job.owner;
        let (asset, memberships) =
            tokio::join!(assets.get_asset(asset_id), groups.memberships(owner),);
        let asset = match asset {
            Ok(Some(data)) => RezAsset::Data(data),
            Ok(None) => RezAsset::Missing,
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the asset service failed for asset {asset_id}: {error}; the pin's Get answers null and the rez says the object failed to rez"
                );
                RezAsset::Missing
            }
        };
        let memberships = match memberships {
            Ok(map) => map,
            Err(error) => {
                // The pin's null for a failed connector fetch: `GroupMemberPowers`
                // answers false when `GroupsModule.GetMembershipData` fails
                // (546–560), so an empty map refuses the group terms and leaves
                // the parcel's own owner and `CreateObject` arms to answer.
                tracing::warn!(
                    "ferroan-region: the groups service failed for owner {owner}: {error}; the pin's GroupMemberPowers answers false and the rez reads no group powers"
                );
                BTreeMap::new()
            }
        };
        // The hand-off Q450e added: the frame sends the answer on `reply` and
        // the script list on `scripts`, in that order, so awaiting the second
        // only after the first is queued is what keeps `object_rez` ahead of
        // every load this worker is about to post.
        let (scripts, hand_off) = oneshot::channel();
        if let Err(error) = frame.script_rez_asset(job, reply, asset, memberships, scripts) {
            // The reply went with the job, so a failed send leaves the caller's
            // channel dropped and its wait ended, not hung. Nothing was placed,
            // so there is no hand-off to wait for either.
            tracing::warn!(
                "ferroan-region: the script rez of asset {asset_id} was not queued: {error}"
            );
            continue;
        }
        // A dropped sender is the frame stopping mid-job: the request left with
        // its senders and the frame thread dropped both. The caller's wait ended
        // the same way, so there is nobody left to tell and the worker goes on
        // to the next job rather than hanging on a channel that will not be
        // answered.
        let hand_off = match hand_off.await {
            Ok(hand_off) => hand_off,
            Err(_) => {
                tracing::warn!(
                    "ferroan-region: the frame stopped before it answered the script rez of asset {asset_id}"
                );
                continue;
            }
        };
        if hand_off.is_empty() {
            continue;
        }
        // The gate is not read here: `CreateScriptInstance` tests
        // `RegionInfo.RegionSettings.DisableScripts` per script instance
        // (`SceneObjectPartInventory.cs` 494), so the walk asks the frame's
        // live model at each seed's admission and an estate write landing
        // during a preceding seed's fetch governs the seeds after it. The job
        // that hands over no script never reaches the walk and costs no read.
        let seeds: Vec<RegionScriptItem> = hand_off
            .scripts
            .iter()
            .map(|script| RegionScriptItem {
                item_id: script.item,
                part_id: script.part,
                asset_id: script.asset_id,
            })
            .collect();
        start_rez_scripts(
            &frame,
            &assets,
            &engines,
            chat.as_ref(),
            hand_off.start_parameter,
            seeds,
        )
        .await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::time::Duration;

    use ferroan_client::{ChatAudience, ChatListener};
    use ferroan_scene::script_rez::{Refusal, ScriptRezRequest};
    use ferroan_scene::{
        ASSET_TYPE_OBJECT, AvatarLook, DeleteRights, INV_TYPE_OBJECT, ObjectGroup, Presence,
        ViewerLink, blank_part,
    };
    use ferroan_scripting::SceneOwner;
    use ferroan_types::PERM_ALL_EFFECTIVE;
    use uuid::Uuid;

    const PRIM: u128 = 0x6101;
    const OWNER: u128 = 0x6202;
    const ITEM: u128 = 0x6103;
    const ASSET: u128 = 0x6104;
    const AT: [f32; 3] = [128.0, 128.0, 25.0];

    /// The agent the one test that hears the rezzed object's script seats: the
    /// region's chat route delivers to a listener only for an agent the frame
    /// holds, so a say a rezzed object's script raises needs one attached.
    const AGENT: Uuid = Uuid::from_u128(0x6106);

    /// `AssetType.LSLText`, the type the pin stores a script's asset under and
    /// the code [`crate::rez_drive`]'s mock serves. The walk reads an asset's
    /// `data` and nothing else (`remote_asset.rs` 112–113), so the code is
    /// there for the document a reader of the mock's log sees, not for the walk.
    const ASSET_TYPE_LSL_TEXT: i32 = 10;

    /// [`crate::rez_drive`]'s script source, verbatim, so the two crates'
    /// assertions read the same script: `state_entry` says `entered`, `on_rez`
    /// says the integer its load carried and `changed` says a change code. The
    /// packet rez's walk hears `0` out of it; this crate's hears the script
    /// rez's own parameter.
    const SCRIPT_SOURCE: &[u8] = b"default { state_entry() { llSay(0, \"entered\"); } on_rez(integer param) { llSay(0, (string)param); } changed(integer change) { llSay(0, (string)change); } }";

    /// One prim holding one object item, the shape [`TerrainFrame::script_rez`]
    /// admits, so the call reaches the queue and this worker owns what happens
    /// next. The frame carries no parcel map and needs none: `script_rez::plan`
    /// returns on `RezAsset::Missing` at its first arm, before it asks the scene
    /// anything, so the parcel gate is not what refuses here.
    fn prim_frame() -> Arc<TerrainFrame> {
        let mut part = blank_part();
        part.uuid = Uuid::from_u128(PRIM);
        part.group_position = AT;
        part.shape.pcode = 9;
        part.name = "Prim".to_owned();
        part.owner_id = Uuid::from_u128(OWNER);
        part.items = vec![object_item()];
        Arc::new(
            TerrainFrame::with_objects(
                None,
                Arc::new(vec![ObjectGroup {
                    from_item_id: Uuid::nil(),
                    rez_parameter: None,
                    parts: vec![part],
                }]),
                None,
            )
            .expect("a frame over one prim"),
        )
    }

    /// The object item the prim holds, with the permissions the scene crate's
    /// own queue tests give it: an `InventoryType.Object` row named `box`,
    /// copyable and running, which is what `RezChecked`'s lookup and type check
    /// admit. `blank_item` stays inside the scene crate, so the row is written
    /// out whole.
    fn object_item() -> ferroan_scene::InventoryItem {
        ferroan_scene::InventoryItem {
            item_id: Uuid::from_u128(ITEM),
            parent_part_id: Uuid::nil(),
            asset_id: Uuid::from_u128(ASSET),
            parent_id: Uuid::nil(),
            inv_type: INV_TYPE_OBJECT,
            asset_type: ASSET_TYPE_OBJECT,
            name: "box".to_owned(),
            description: String::new(),
            creation_date: 0,
            creator_id: Uuid::nil().to_string(),
            xml_creator_data: None,
            owner_id: Uuid::from_u128(OWNER),
            last_owner_id: Uuid::nil(),
            group_id: Uuid::nil(),
            next_permissions: PERM_ALL_EFFECTIVE,
            current_permissions: PERM_ALL_EFFECTIVE,
            base_permissions: PERM_ALL_EFFECTIVE,
            everyone_permissions: PERM_ALL_EFFECTIVE,
            group_permissions: PERM_ALL_EFFECTIVE,
            flags: 0,
            experience_id: Uuid::nil(),
            running: true,
            perms_granter: Uuid::nil(),
            perms_mask: 0,
            owner_changed: false,
        }
    }

    fn request() -> ScriptRezRequest {
        ScriptRezRequest {
            caller: SceneOwner::Part(Uuid::from_u128(PRIM)),
            item: "box".to_owned(),
            item_unpaired_unit: false,
            position: AT,
            velocity: [0.0; 3],
            rotation: [0.0, 0.0, 0.0, 1.0],
            parameter: 7,
            at_root: false,
        }
    }

    /// A port nothing listens on. `AssetClient::get_asset` turns the connect
    /// error into `Err` (`remote_asset.rs` 100–107), which is one of the two
    /// branches this worker maps onto the pin's null: `AssetService.Get` answers
    /// null for an asset that is not there and for an outage alike
    /// (`LocalAssetServiceConnector.cs` 139–163). The test does not depend on
    /// which of the two it gets — a refused connect, a reset, a 404 and an
    /// undecodable body all land on `RezFailed` — so an ephemeral port another
    /// process has taken in the meantime cannot change the answer.
    fn closed_port() -> AssetClient {
        let listener = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .expect("an ephemeral port");
        let port = listener.local_addr().expect("its address").port();
        drop(listener);
        AssetClient::new(&format!("http://127.0.0.1:{port}"), reqwest::Client::new())
            .expect("the client takes any URI")
    }

    /// The region's shipped engine layout, built the way [`crate::rez_drive`]'s
    /// tests build it: the same ini the region reads, through the same
    /// `script_engines`. Q450e's walk reads it only to hand it to the door, so
    /// what it must be is the layout a real region carries, not one a test
    /// invented.
    fn shipped_engines() -> EngineLayout {
        let server = ferroan_config::Config::parse(
            "[Startup]\nDefaultScriptEngine = \"InWorldz.Phlox\"\n[YEngine]\nEnabled = true\n[InWorldz.Phlox]\nEnabled = true\n",
        )
        .unwrap();
        let layout = crate::config::script_engines(&server).unwrap();
        assert_eq!(layout.default_engine, "InWorldz.Phlox");
        layout
    }

    /// A failed lookup still answers the caller. The reply rides inside the job,
    /// so a worker that took the job and called the frame nothing would drop the
    /// sender and end the caller's wait on a dropped channel rather than hang it:
    /// the timeout is what turns a true hang into a failure rather than a stall.
    #[tokio::test]
    async fn a_failed_asset_lookup_answers_the_caller_rather_than_hanging() {
        let frame = prim_frame();
        let assets = closed_port();
        let inbox = frame
            .script_rez_inbox()
            .expect("the frame has a script-rez queue");
        let worker = spawn(
            Arc::clone(&frame),
            inbox,
            assets,
            GroupsClient::default(),
            shipped_engines(),
            None,
        );

        let call = frame
            .script_rez(request())
            .expect("the call is made on a live frame");
        let answer = tokio::time::timeout(Duration::from_secs(60), call.wait())
            .await
            .expect("the worker answers rather than leaving the caller waiting");
        let answer = answer.expect("a live frame answers its own call");
        assert_eq!(
            answer.refusal,
            Some(Refusal::RezFailed),
            "the plan's answer for an asset the service did not return"
        );
        // The text is the second half of the proof that the answer came from the
        // placement and not from an admission refusal: `checked` answers a host
        // the scene does not hold with the same variant and `error: None`, so a
        // call refused at the door would pass the variant alone.
        assert_eq!(
            answer.error.as_deref(),
            Some(
                "Object 'Prim' is unable to create object 'box' at <128,128,25>. \
                 The object failed to rez"
            ),
            "the pin's text for the null, quoted whole rather than read off the code"
        );
        assert!(!answer.rezzed(), "nothing was rezzed");
        worker.abort();
    }

    /// The seed's own asset id, which [`lsl_carrying_object`] rewrites the
    /// recorded row's nil `<AssetID>` into: a nil key would make the walk's
    /// fetch indistinguishable from a request nothing was stored under.
    const SCRIPT_ASSET: u128 = 0x6105;

    /// The second script's asset id, for [`two_script_carrying_object`]'s
    /// duplicated row: the review's probe is an object with **two** script
    /// items, and the second seed needs an id of its own so the asked log can
    /// tell the two fetches apart.
    const SCRIPT_ASSET_2: u128 = 0x6107;

    /// The second script's inventory item id, the duplicated row's own
    /// `<ItemID>`: two rows sharing one id would not be two items to the plan.
    const SCRIPT_ITEM_2: u128 = 0x6108;

    /// The recorded `given-legacy` object document with the two rewrites
    /// [`the_worker_walks_the_scripts_the_hand_off_carries`] names, and nothing
    /// else changed.
    ///
    /// No recorded case stores a script inside a rezzed object — the rez
    /// oracle's cases rezzed the objects the pin's own tests built — so this
    /// document is still the only way to reach the walk with a script in it.
    /// When the walk was written every section of
    /// `fixtures/script-oracle/script-rez.txt` held `rez scripts 0` and a
    /// region that dropped the list matched it; Q450e's own `scripted` section
    /// now holds `rez scripts 1` beside the rezzed item's name.
    fn lsl_carrying_object() -> Vec<u8> {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../../../fixtures/rez/cases.json"))
                .expect("the rez fixture is JSON");
        let recorded = fixture["cases"]
            .as_array()
            .expect("the fixture holds a case list")
            .iter()
            .find(|entry| entry["input"]["name"].as_str() == Some("given-legacy"))
            .expect("the fixture holds a given-legacy case");
        let key = recorded["expected"]["asset"]
            .as_str()
            .expect("given-legacy recorded no asset key");
        let text = fixture["assets"][key]["xml"]
            .as_str()
            .unwrap_or_else(|| panic!("{key}: the asset holds no xml"))
            .to_owned();
        // The row's type becomes `InventoryType.LSL`, the type `region_start.rs`
        // records from the pin and asserts, so the plan files the row among the
        // scripts it starts (`script_rez.rs`'s `script_items`).
        let typed = text.replace("<InvType>7</InvType>", "<InvType>10</InvType>");
        assert_ne!(typed, text, "the recorded document holds no type-7 row");
        assert_eq!(
            typed.matches("<InvType>").count(),
            1,
            "the document holds another inventory row, so the rewrite is no longer the whole change"
        );
        // The row's asset becomes the id this test names.
        let keyed = typed.replace(
            "<AssetID><UUID>00000000-0000-0000-0000-000000000000</UUID></AssetID>",
            &format!(
                "<AssetID><UUID>{}</UUID></AssetID>",
                Uuid::from_u128(SCRIPT_ASSET)
            ),
        );
        assert_ne!(
            keyed, typed,
            "the recorded row's asset id is not the nil one the rewrite replaces"
        );
        keyed.into_bytes()
    }

    /// [`lsl_carrying_object`]'s document with the recorded row duplicated
    /// beside itself: a second `<TaskInventoryItem>` carrying its own
    /// [`SCRIPT_ITEM_2`] and [`SCRIPT_ASSET_2`], inserted before
    /// `</TaskInventory>` so the plan files two scripts and the walk admits
    /// them in inventory order. The review's probe is an object with **two**
    /// script items, and a document carrying one cannot show a gate read per
    /// script: with a single seed there is no second admission for an estate
    /// write to govern, and the per-object read this fix removes is
    /// indistinguishable from the per-script one.
    fn two_script_carrying_object() -> Vec<u8> {
        let text =
            String::from_utf8(lsl_carrying_object()).expect("the recorded document is UTF-8");
        let row = text
            .split_once("<TaskInventoryItem>")
            .and_then(|(_, rest)| rest.split_once("</TaskInventoryItem>"))
            .map(|(middle, _)| format!("<TaskInventoryItem>{middle}</TaskInventoryItem>"))
            .expect("the recorded document holds one inventory row");
        let second = row
            .replace(
                "<ItemID><UUID>00000000-0000-4000-8000-000000000020</UUID></ItemID>",
                &format!(
                    "<ItemID><UUID>{}</UUID></ItemID>",
                    Uuid::from_u128(SCRIPT_ITEM_2)
                ),
            )
            .replace(
                &format!(
                    "<AssetID><UUID>{}</UUID></AssetID>",
                    Uuid::from_u128(SCRIPT_ASSET)
                ),
                &format!(
                    "<AssetID><UUID>{}</UUID></AssetID>",
                    Uuid::from_u128(SCRIPT_ASSET_2)
                ),
            );
        assert_ne!(second, row, "the copied row kept the first row's ids");
        let (head, tail) = text
            .split_once("</TaskInventory>")
            .expect("the inventory holds its rows");
        // `split_once` hands back the two halves *without* the delimiter, so
        // the close tag is written back between the new row and what follows
        // it; dropping it would leave the inventory open and the document
        // unparseable.
        format!("{head}{second}</TaskInventory>{tail}").into_bytes()
    }

    /// A mock asset service holding one document under [`ASSET`]'s id,
    /// `script` under [`SCRIPT_ASSET`]'s when the caller names one, and 404-ing
    /// every other, with every id asked for recorded in order. The order is the
    /// observation: a worker that placed the object and stopped asks for one
    /// asset, and the worker that walked the hand-off asks for the seed's next.
    async fn asset_server(
        document: Vec<u8>,
        script: Option<Vec<u8>>,
    ) -> (AssetClient, Arc<Mutex<Vec<Uuid>>>) {
        let asked = Arc::new(Mutex::new(Vec::<Uuid>::new()));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("an ephemeral port");
        let base = format!("http://{}", listener.local_addr().expect("its address"));
        // Both captures are `Arc`s, so the handler is `Clone` as axum's
        // `Handler` bound asks and every request reads the one document.
        let document = Arc::new(document);
        let script = Arc::new(script);
        let served = {
            let asked = Arc::clone(&asked);
            let document = Arc::clone(&document);
            let script = Arc::clone(&script);
            axum::routing::get(
                move |axum::extract::Path(path): axum::extract::Path<String>| {
                    let asked = Arc::clone(&asked);
                    let document = Arc::clone(&document);
                    let script = Arc::clone(&script);
                    async move {
                        let Ok(id) = Uuid::parse_str(&path) else {
                            return (axum::http::StatusCode::NOT_FOUND, Vec::new());
                        };
                        asked
                            .lock()
                            .unwrap_or_else(|poison| poison.into_inner())
                            .push(id);
                        let (name, type_code, data) = if id == Uuid::from_u128(ASSET) {
                            ("box", ASSET_TYPE_OBJECT as i8, (*document).clone())
                        } else if id == Uuid::from_u128(SCRIPT_ASSET) {
                            match script.as_deref() {
                                Some(bytes) => ("note", ASSET_TYPE_LSL_TEXT as i8, bytes.to_vec()),
                                None => return (axum::http::StatusCode::NOT_FOUND, Vec::new()),
                            }
                        } else {
                            return (axum::http::StatusCode::NOT_FOUND, Vec::new());
                        };
                        let asset = ferroan_services::Asset {
                            id,
                            name: name.to_owned(),
                            description: String::new(),
                            type_code,
                            local: false,
                            temporary: false,
                            creator_id: Uuid::from_u128(OWNER).to_string(),
                            flags: 0,
                            data,
                            upload_attempts: 0,
                        };
                        (
                            axum::http::StatusCode::OK,
                            ferroan_services::encode_asset(&asset),
                        )
                    }
                },
            )
        };
        let app = axum::Router::new().route("/assets/{id}", served);
        tokio::spawn(async move {
            axum::serve(listener, app).await.expect("the mock serves");
        });
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .build()
            .expect("the client builds");
        (
            AssetClient::new(&base, http).expect("the client takes any URI"),
            asked,
        )
    }

    /// The mock for the review's probe: the object document under [`ASSET`],
    /// [`SCRIPT_SOURCE`] under both script assets, and the **first**
    /// [`SCRIPT_ASSET`] reply held until the test releases it. The hold is what
    /// makes the estate write land mid-walk: the walk has read the flag for the
    /// first seed and is inside that seed's fetch when the write arrives, so
    /// the only read left that can hear it is the second seed's admission —
    /// the per-script gate the pin tests (`SceneObjectPartInventory.cs` 494),
    /// read ahead of that seed's fetch (536). The receiver is taken once, so a
    /// second request for the same id is served at once rather than hanging the
    /// run, and a dropped sender ends the hold the way a stopped frame ends the
    /// walk.
    async fn held_two_script_asset_server(
        document: Vec<u8>,
        hold: oneshot::Receiver<()>,
    ) -> (AssetClient, Arc<Mutex<Vec<Uuid>>>) {
        let asked = Arc::new(Mutex::new(Vec::<Uuid>::new()));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("an ephemeral port");
        let base = format!("http://{}", listener.local_addr().expect("its address"));
        let document = Arc::new(document);
        let hold = Arc::new(Mutex::new(Some(hold)));
        let served = {
            let asked = Arc::clone(&asked);
            let document = Arc::clone(&document);
            let hold = Arc::clone(&hold);
            axum::routing::get(
                move |axum::extract::Path(path): axum::extract::Path<String>| {
                    let asked = Arc::clone(&asked);
                    let document = Arc::clone(&document);
                    let hold = Arc::clone(&hold);
                    async move {
                        let Ok(id) = Uuid::parse_str(&path) else {
                            return (axum::http::StatusCode::NOT_FOUND, Vec::new());
                        };
                        asked
                            .lock()
                            .unwrap_or_else(|poison| poison.into_inner())
                            .push(id);
                        let (name, type_code, data) = if id == Uuid::from_u128(ASSET) {
                            ("box", ASSET_TYPE_OBJECT as i8, (*document).clone())
                        } else if id == Uuid::from_u128(SCRIPT_ASSET)
                            || id == Uuid::from_u128(SCRIPT_ASSET_2)
                        {
                            if id == Uuid::from_u128(SCRIPT_ASSET) {
                                // The first script's reply waits for the
                                // test. The receiver is taken out of the lock
                                // and the guard dropped before the await, so
                                // no lock is held across it.
                                let receiver = hold
                                    .lock()
                                    .unwrap_or_else(|poison| poison.into_inner())
                                    .take();
                                if let Some(receiver) = receiver {
                                    let _ = receiver.await;
                                }
                            }
                            ("note", ASSET_TYPE_LSL_TEXT as i8, SCRIPT_SOURCE.to_vec())
                        } else {
                            return (axum::http::StatusCode::NOT_FOUND, Vec::new());
                        };
                        let asset = ferroan_services::Asset {
                            id,
                            name: name.to_owned(),
                            description: String::new(),
                            type_code,
                            local: false,
                            temporary: false,
                            creator_id: Uuid::from_u128(OWNER).to_string(),
                            flags: 0,
                            data,
                            upload_attempts: 0,
                        };
                        (
                            axum::http::StatusCode::OK,
                            ferroan_services::encode_asset(&asset),
                        )
                    }
                },
            )
        };
        let app = axum::Router::new().route("/assets/{id}", served);
        tokio::spawn(async move {
            axum::serve(listener, app).await.expect("the mock serves");
        });
        // Thirty seconds against the five [`asset_server`] uses: the hold is
        // released by the test, and a slow engine or a loaded host must not
        // turn the wait into a client timeout that reddens the wrong thing.
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .expect("the client builds");
        (
            AssetClient::new(&base, http).expect("the client takes any URI"),
            asked,
        )
    }

    /// A frame that can place: the one prim [`prim_frame`] builds, over the
    /// parcel its owner holds. `script_rez::plan` asks the scene `can_rez`
    /// before it reads the asset's group, and `Scene::can_rez_at` answers false
    /// with no parcel map at all, so a frame without one refuses every rez that
    /// reached an asset — which is why [`prim_frame`] does without one and this
    /// cannot. The parcel flags are [`crate::rez_drive`]'s, so the two crates'
    /// tests ask the scene the same questions of the same cover.
    fn rez_frame() -> Arc<TerrainFrame> {
        let mut part = blank_part();
        part.uuid = Uuid::from_u128(PRIM);
        part.group_position = AT;
        part.shape.pcode = 9;
        part.name = "Prim".to_owned();
        part.owner_id = Uuid::from_u128(OWNER);
        part.items = vec![object_item()];
        let config = ferroan_config::Config::parse("[Startup]\nphysics = Jolt\n")
            .expect("the config parses");
        Arc::new(
            TerrainFrame::with_object_settings(
                None,
                Some(ferroan_scene::parcels::test_parcel_cover(
                    Uuid::from_u128(OWNER),
                    1 | 2 | 8 | (1 << 13) | (1 << 27) | (1 << 29),
                )),
                Arc::new(vec![ObjectGroup {
                    from_item_id: Uuid::nil(),
                    rez_parameter: None,
                    parts: vec![part],
                }]),
                None,
                ferroan_scene::PhysicsScaleLimits::default(),
                true,
                false,
                String::new(),
                config,
            )
            .expect("a frame over one prim"),
        )
    }

    /// Q450e's second half through the production path: the frame places the
    /// object, answers the caller, hands the placed group's script items and the
    /// call's parameter over, and this worker walks them.
    ///
    /// What is witnessed is the walk. The mock holds the object document under
    /// one id and nothing else, so the seed the hand-off names is the second
    /// asset anyone asks for: a worker that placed the object and stopped — the
    /// state Q450d left this worker in — asks for one, and the count stays at
    /// one. The seed's fetch answering nothing is the pin's `StoreScriptError`
    /// skip (`SceneObjectPartInventory.cs` 536–544), the branch the walk takes
    /// with a script asset the service lacks.
    ///
    /// The parameter's arrival at the door is not what this test witnesses: it
    /// stops at the seed's fetch, because the mock serves nothing under it.
    /// [`the_rezzed_objects_script_is_handed_the_calls_own_parameter`] is the
    /// test that hears the 7, and it needs the engine to run.
    #[tokio::test]
    async fn the_worker_walks_the_scripts_the_hand_off_carries() {
        let (assets, asked) = asset_server(lsl_carrying_object(), None).await;
        let frame = rez_frame();
        let inbox = frame
            .script_rez_inbox()
            .expect("the frame has a script-rez queue");
        let worker = spawn(
            Arc::clone(&frame),
            inbox,
            assets,
            GroupsClient::default(),
            shipped_engines(),
            None,
        );

        let call = frame
            .script_rez(request())
            .expect("the call is made on a live frame");
        let answer = tokio::time::timeout(Duration::from_secs(60), call.wait())
            .await
            .expect("the worker answers rather than leaving the caller waiting")
            .expect("a live frame answers its own call");
        assert!(
            answer.rezzed(),
            "the recorded object rezzed nothing: {answer:?}"
        );
        assert_eq!(
            answer.scripts.len(),
            1,
            "the document holds one LSL row and the plan collected it"
        );
        assert_eq!(answer.start_parameter, 7, "the call's parameter");

        // Bounded: a worker that stopped after the placement never asks for the
        // seed, and an unbounded wait would hang the run rather than fail it.
        let mut seen = Vec::new();
        for _ in 0..600 {
            seen = asked
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .clone();
            if seen.len() >= 2 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(
            seen,
            vec![Uuid::from_u128(ASSET), Uuid::from_u128(SCRIPT_ASSET)],
            "the object asset and then the seed the hand-off named"
        );
        worker.abort();
    }

    /// Seat an agent in the frame, as [`crate::rez_drive`]'s viewer does. The
    /// region's chat route delivers to a seated listener only for an agent the
    /// frame holds, so the says a rezzed object's script raises need one here
    /// before they can be heard.
    async fn attach_viewer(frame: &TerrainFrame, agent: Uuid) {
        let feed = frame.new_feed();
        let link = ViewerLink {
            feed: Arc::clone(&feed),
            seeds_sent: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            circuit_open: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            look: Arc::new(AvatarLook {
                outfit: Default::default(),
                first_name: "Rez".into(),
                last_name: "Resident".into(),
                title: String::new(),
                visual_params: vec![1],
                texture: vec![2],
                height: 1.9,
                hover: 0.0,
            }),
            teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
            rights: DeleteRights::default(),
            god: ferroan_scene::GodController::default(),
        };
        frame.attach(agent, link).unwrap().wait().await.unwrap();
        let pose = Presence {
            position: AT,
            rotation: [0.0, 0.0, 0.0, 1.0],
            velocity: [0.0, 0.0, 0.0],
            control_flags: 0,
            draw_distance: 255.0,
        };
        frame
            .post_login(agent, pose, Uuid::nil())
            .unwrap()
            .wait()
            .await
            .unwrap();
    }

    /// The region's chat route with one seated listener on it, installed before
    /// the worker can start anything so the says a rezzed object's script raises
    /// ride it as the packet rez's do. The answer is the route — the observer a
    /// test counts built packets on — and the seat, whose `take` is what a test
    /// reads the messages off.
    async fn seated_chat(
        frame: &Arc<TerrainFrame>,
    ) -> (Arc<Mutex<StartChat>>, Arc<Mutex<Option<ChatListener>>>) {
        let chat = Arc::new(Mutex::new(StartChat::new(frame)));
        let seats: Arc<Mutex<Option<ChatListener>>> = Arc::new(Mutex::new(None));
        {
            let seats = Arc::clone(&seats);
            chat.lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .set_audience(Arc::new(move || {
                    seats
                        .lock()
                        .unwrap_or_else(|poison| poison.into_inner())
                        .as_ref()
                        .map_or_else(ChatAudience::empty, ChatListener::audience)
                }));
        }
        attach_viewer(frame, AGENT).await;
        *seats.lock().unwrap_or_else(|poison| poison.into_inner()) =
            Some(ChatListener::seat(AGENT, "Rez"));
        (chat, seats)
    }

    /// Wait until the delivery thread has built `count` channel-0 packets, then
    /// a short window that must add none, as [`crate::rez_drive`]'s wait does:
    /// a say delivered twice, or a `changed` the rez should not have posted,
    /// fails the assertion that follows.
    async fn wait_built(chat: &Arc<Mutex<StartChat>>, count: usize) {
        let until = std::time::Instant::now() + Duration::from_secs(60);
        while chat
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .built()
            < count
        {
            assert!(
                std::time::Instant::now() < until,
                "only {} packets were built",
                chat.lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .built()
            );
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(
            chat.lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .built(),
            count,
            "the delivery thread built more than the two says"
        );
    }

    /// The call's own parameter at the rezzed object's `on_rez`, end to end:
    /// the frame places the group, answers the caller and hands the script items
    /// and the parameter over, this worker walks them through
    /// [`crate::rez_drive::start_rez_scripts`] and Q450b's door, and the shipped
    /// engine runs [`SCRIPT_SOURCE`] out of the mock.
    ///
    /// This is the test that reddens when any link in that chain hands the door
    /// a constant. The frame's own hand-off test reads the 7 off the answer and
    /// off the hand-off alike without crossing the channel, and
    /// [`crate::rez_drive`]'s hears a `0` out of a real `on_rez` on the packet
    /// rez's side of the same door, so neither of them fails if this worker
    /// passed `REZ_START_PARAMETER` or a literal instead of the parameter the
    /// hand-off carried. What is heard is the pin's post order on the rezzed
    /// object's own script — `state_entry` first, then `on_rez` with the
    /// parameter — and the absence of a `changed` line, for the reason
    /// [`crate::rez_drive`]'s test names: a rez's arrival posts none.
    #[tokio::test]
    async fn the_rezzed_objects_script_is_handed_the_calls_own_parameter() {
        let (assets, _asked) =
            asset_server(lsl_carrying_object(), Some(SCRIPT_SOURCE.to_vec())).await;
        let frame = rez_frame();
        let inbox = frame
            .script_rez_inbox()
            .expect("the frame has a script-rez queue");

        // The region's chat route, seated for the agent the viewer holds, before
        // the worker can start anything: the says ride it as the packet rez's
        // do.
        let (chat, seats) = seated_chat(&frame).await;
        let observer = Arc::clone(&chat);

        let worker = spawn(
            Arc::clone(&frame),
            inbox,
            assets,
            GroupsClient::default(),
            shipped_engines(),
            Some(chat),
        );

        let call = frame
            .script_rez(request())
            .expect("the call is made on a live frame");
        let answer = tokio::time::timeout(Duration::from_secs(60), call.wait())
            .await
            .expect("the worker answers rather than leaving the caller waiting")
            .expect("a live frame answers its own call");
        assert!(
            answer.rezzed(),
            "the recorded object rezzed nothing: {answer:?}"
        );
        assert_eq!(answer.start_parameter, 7, "the call's parameter");

        wait_built(&observer, 2).await;
        assert_eq!(
            heard_messages(&seats),
            ["entered", "7"],
            "the rezzed object's `state_entry`, then its `on_rez` carrying the call's own parameter"
        );
        worker.abort();
    }

    /// The lines the seated listener received, each as the text of its
    /// channel-0 packet's message field. [`ChatListener::take`] empties the
    /// seat, so a second call in one test hears nothing.
    fn heard_messages(seats: &Arc<Mutex<Option<ChatListener>>>) -> Vec<String> {
        seats
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .as_mut()
            .expect("the seat")
            .take()
            .iter()
            .map(|packet| ferroan_protocol::field_str(&packet.chat_data.message))
            .collect()
    }

    /// The estate's debug request — the production door a `DisableScripts`
    /// toggle takes, `frame.write_region_debug`, which is
    /// `EstateManagementModule.cs` 1637-1639 and 1644 — and the two values it
    /// answers with, asserted against the request. The test reads the flag back
    /// rather than trusting the call: a write that never landed would make the
    /// disabled rez below pass for the wrong reason.
    async fn estate_scripts(frame: &TerrainFrame, disable_scripts: bool) {
        let state = frame
            .write_region_debug(disable_scripts, false, false)
            .expect("a live frame takes the estate write")
            .wait()
            .await
            .expect("a live frame answers it");
        assert_eq!(
            state.disable_scripts, disable_scripts,
            "the estate write did not land on the stored flag the pin reads"
        );
        assert_eq!(
            state.scripts_enabled, !disable_scripts,
            "`Scene.ScriptsEnabled` is the negation of the stored flag (1644)"
        );
    }

    /// The stored flag the region opened with, installed the way the region
    /// installs the loaded row — `set_region_info_model`, the call
    /// `startup.rs` makes before its workers spawn. Scripts are off **before**
    /// the worker spawns here, so a worker that carried the startup value would
    /// start nothing for the rest of its life and no later write could reach it.
    async fn open_with_scripts_disabled(frame: &TerrainFrame) {
        let mut model = frame
            .region_info_state()
            .expect("a live frame answers the read")
            .wait()
            .await
            .expect("a live frame answers its own read")
            .0;
        model.settings.disable_scripts = true;
        frame
            .set_region_info_model(model)
            .expect("the frame takes the model")
            .wait()
            .await
            .expect("the frame installs it");
    }

    /// Wait until the asset log holds `count` entries, then a quiet window in
    /// which none more may arrive, as [`wait_built`] does for the delivered
    /// lines. Bounded: a wait that ends only on a failure hangs the run instead
    /// of reddening it. The window is 500 ms against a mock on the loopback,
    /// where the enabled walk's seed fetch lands at once.
    async fn wait_asked(asked: &Arc<Mutex<Vec<Uuid>>>, count: usize) {
        let until = std::time::Instant::now() + Duration::from_secs(60);
        loop {
            let len = asked
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .len();
            if len >= count {
                break;
            }
            assert!(
                std::time::Instant::now() < until,
                "only {len} asset read(s) arrived, not {count}"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(
            asked
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .len(),
            count,
            "the worker asked for more assets in the quiet window"
        );
    }

    /// The asset log's whole content, which is the witness these tests read.
    fn asked_for(asked: &Arc<Mutex<Vec<Uuid>>>) -> Vec<Uuid> {
        asked
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }

    /// How many channel-0 packets the delivery thread has built, which is the
    /// second witness: a say the rezzed object's script raised reaches it.
    fn built_count(chat: &Arc<Mutex<StartChat>>) -> usize {
        chat.lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .built()
    }

    /// One `llRezObject` through the production call, waited for, with the
    /// answer asserted to have placed the object. Every rezzed object in these
    /// tests carries the recorded document and its one LSL item, so a refusal
    /// here would be the plan's and not the estate's.
    async fn rez_once(frame: &TerrainFrame) -> ScriptRezAnswer {
        let call = frame
            .script_rez(request())
            .expect("the call is made on a live frame");
        let answer = tokio::time::timeout(Duration::from_secs(60), call.wait())
            .await
            .expect("the worker answers rather than leaving the caller waiting")
            .expect("a live frame answers its own call");
        assert!(
            answer.rezzed(),
            "the recorded object rezzed nothing: {answer:?}"
        );
        answer
    }

    /// The review's own reproduction, and the cover it asks for: **one** worker,
    /// one prim, one stored object, three rezzes, and the estate's flag moved
    /// between them. The first runs while scripts are on and says its two lines;
    /// the estate turns them off and the second places its object and starts
    /// nothing; the estate turns them back on and the third says them again.
    ///
    /// That shape is what makes the test load-bearing. A worker that read the
    /// flag once — at the region's open, or when its task started — answers all
    /// three rezzes alike, so the second either starts a script it should not
    /// (red on the asset log and on the lines delivered) or the third starts
    /// none (red on the same). The pin tests
    /// `RegionInfo.RegionSettings.DisableScripts` inside
    /// `CreateScriptInstance` (`SceneObjectPartInventory.cs` 494), at the moment
    /// each instance is created, and only a per-job read follows it.
    ///
    /// The object rezzes every time, which is the pin's behaviour: the gate sits
    /// inside the script creation, after `RezObject` placed the group.
    #[tokio::test]
    async fn the_live_scripts_flag_governs_each_rez_of_one_worker() {
        let (assets, asked) =
            asset_server(lsl_carrying_object(), Some(SCRIPT_SOURCE.to_vec())).await;
        let frame = rez_frame();
        let inbox = frame
            .script_rez_inbox()
            .expect("the frame has a script-rez queue");
        let (chat, seats) = seated_chat(&frame).await;
        let observer = Arc::clone(&chat);
        let worker = spawn(
            Arc::clone(&frame),
            inbox,
            assets,
            GroupsClient::default(),
            shipped_engines(),
            Some(chat),
        );

        // The first rez, scripts on: the chain works before anything is moved,
        // so a later red cannot be the mock or the engine failing throughout.
        let answer = rez_once(&frame).await;
        assert_eq!(answer.start_parameter, 7, "the call's parameter");
        wait_built(&observer, 2).await;
        assert_eq!(
            heard_messages(&seats),
            ["entered", "7"],
            "the first rez's object says `state_entry`, then `on_rez` with the parameter"
        );
        wait_asked(&asked, 2).await;

        // The estate turns scripts off, and the next rez places and starts
        // nothing: the asset log reads object, seed, object, with no second
        // seed after the third read.
        estate_scripts(&frame, true).await;
        rez_once(&frame).await;
        wait_asked(&asked, 3).await;
        assert_eq!(
            asked_for(&asked),
            [
                Uuid::from_u128(ASSET),
                Uuid::from_u128(SCRIPT_ASSET),
                Uuid::from_u128(ASSET),
            ],
            "the estate disabled scripts, so the second rez read the object and no seed"
        );
        assert_eq!(
            built_count(&observer),
            2,
            "the estate disabled scripts, so the second rez's object said nothing"
        );

        // The estate turns them back on, and the next rez starts them again.
        estate_scripts(&frame, false).await;
        let answer = rez_once(&frame).await;
        assert_eq!(answer.start_parameter, 7, "the call's parameter");
        wait_built(&observer, 4).await;
        // The seat empties on every `take`, so what is heard here is the third
        // rez's own two lines and `built_count`'s four is the running total.
        assert_eq!(
            heard_messages(&seats),
            ["entered", "7"],
            "the estate re-enabled scripts, so the third rez's object says both again"
        );
        wait_asked(&asked, 5).await;
        assert_eq!(
            asked_for(&asked),
            [
                Uuid::from_u128(ASSET),
                Uuid::from_u128(SCRIPT_ASSET),
                Uuid::from_u128(ASSET),
                Uuid::from_u128(ASSET),
                Uuid::from_u128(SCRIPT_ASSET),
            ],
            "the estate re-enabled scripts, so the third rez walked its seed again"
        );
        worker.abort();
    }

    /// The stored-row half of the cover: the region opens with `DisableScripts`
    /// on, the first rez places its object and starts nothing, the estate turns
    /// scripts back on, and the second rez starts them and says the call's
    /// parameter. A worker that carried the value the region read when it opened
    /// starts nothing here however many writes land after it spawned — the first
    /// rez proves the worker was alive and refusing, the second proves the write
    /// reached it.
    #[tokio::test]
    async fn a_region_that_opened_with_scripts_off_starts_them_after_the_estate_turns_them_on() {
        let (assets, asked) =
            asset_server(lsl_carrying_object(), Some(SCRIPT_SOURCE.to_vec())).await;
        let frame = rez_frame();
        let inbox = frame
            .script_rez_inbox()
            .expect("the frame has a script-rez queue");
        open_with_scripts_disabled(&frame).await;
        let (chat, seats) = seated_chat(&frame).await;
        let observer = Arc::clone(&chat);
        let worker = spawn(
            Arc::clone(&frame),
            inbox,
            assets,
            GroupsClient::default(),
            shipped_engines(),
            Some(chat),
        );

        rez_once(&frame).await;
        wait_asked(&asked, 1).await;
        assert_eq!(
            asked_for(&asked),
            [Uuid::from_u128(ASSET)],
            "the region opened with scripts off, so the first rez read the object and no seed"
        );
        assert_eq!(
            built_count(&observer),
            0,
            "the first rez's object said nothing"
        );

        estate_scripts(&frame, false).await;
        let answer = rez_once(&frame).await;
        assert_eq!(answer.start_parameter, 7, "the call's parameter");
        wait_built(&observer, 2).await;
        assert_eq!(
            heard_messages(&seats),
            ["entered", "7"],
            "the estate re-enabled scripts, so the second rez's object says both"
        );
        wait_asked(&asked, 3).await;
        assert_eq!(
            asked_for(&asked),
            [
                Uuid::from_u128(ASSET),
                Uuid::from_u128(ASSET),
                Uuid::from_u128(SCRIPT_ASSET),
            ],
            "the second rez walked its seed once scripts were back on"
        );
        worker.abort();
    }

    /// The review's own probe, end to end: **one** object carrying **two**
    /// script items, the first script's asset reply held, the estate disabling
    /// scripts while the walk is inside that fetch, and the reply released.
    /// The first seed was admitted before the write and starts; the second's
    /// admission is after it and is skipped without a fetch. The pin tests
    /// `RegionInfo.RegionSettings.DisableScripts` inside
    /// `CreateScriptInstance` (`SceneObjectPartInventory.cs` 494), once per
    /// script instance, ahead of that script's fetch (536) — so the gate must
    /// be read at each seed's admission and not once for the object.
    ///
    /// What reddens a per-object read: the old code answered this probe
    /// `entered,7,entered,7` — both scripts started, because the flag was read
    /// before the walk and never asked again. Here the delivered lines stop at
    /// the first seed's two, the asset log stops at two reads, and the second
    /// script's asset is never asked for. A gate read after the fetch reddens
    /// the same log: the second seed would be fetched before its admission was
    /// read. A missing gate reddens all three.
    #[tokio::test]
    async fn an_estate_write_during_a_multi_script_rez_governs_the_next_script() {
        let (hold_tx, hold) = oneshot::channel();
        let (assets, asked) =
            held_two_script_asset_server(two_script_carrying_object(), hold).await;
        let frame = rez_frame();
        let inbox = frame
            .script_rez_inbox()
            .expect("the frame has a script-rez queue");
        let (chat, seats) = seated_chat(&frame).await;
        let observer = Arc::clone(&chat);
        let worker = spawn(
            Arc::clone(&frame),
            inbox,
            assets,
            GroupsClient::default(),
            shipped_engines(),
            Some(chat),
        );

        let answer = rez_once(&frame).await;
        assert_eq!(
            answer.scripts.len(),
            2,
            "the document holds two LSL rows and the plan collected both"
        );
        assert_eq!(answer.start_parameter, 7, "the call's parameter");

        // The walk has asked for the object and the first seed, and the first
        // seed's reply is held: the estate's write lands now, mid-walk, after
        // the first seed's admission was read and before the second's.
        wait_asked(&asked, 2).await;
        estate_scripts(&frame, true).await;
        hold_tx
            .send(())
            .expect("the held reply is released to the walk");

        wait_built(&observer, 2).await;
        assert_eq!(
            heard_messages(&seats),
            ["entered", "7"],
            "the first seed says `state_entry`, then `on_rez` with the parameter; the estate disabled scripts, so the second seed says nothing"
        );
        wait_asked(&asked, 2).await;
        assert_eq!(
            asked_for(&asked),
            [Uuid::from_u128(ASSET), Uuid::from_u128(SCRIPT_ASSET)],
            "the estate disabled scripts during the first seed's fetch, so the second seed was skipped without a fetch"
        );
        worker.abort();
    }
}
