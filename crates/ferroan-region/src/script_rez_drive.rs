// Copyright (c) 2026 Ferroan contributors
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
//! Q450e added a second hold to that one, and it is the shorter of the two.
//! The frame answers the caller and *then* hands the placed group's script
//! items and the call's start parameter over on a channel the worker opens per
//! job, so the answer — and with it the `object_rez` post the placement made —
//! is on its way before this worker can have begun a single load. The walk is
//! [`crate::rez_drive::start_rez_scripts`], the same function the agent's rez
//! runs, because the pin's door is the same one
//! (`SceneObjectPartInventory.cs` 369–387) and the two differ only in the
//! parameter: 0 for a packet rez (`InventoryAccessModule.cs` 1114), the call's
//! own for a script's (`Scene.Inventory.cs` 3472). A job whose object carried
//! no LSL item hands over an empty list and the walk does not run, which is the
//! common case and the one every existing recording holds.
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
//! Shutdown aborts the task, as it aborts the copy and rez workers: a rez in
//! flight is abandoned the way the pin's handler thread dies with the process,
//! and the caller's reply channel drops with the task instead of hanging it.

use std::sync::{Arc, Mutex};

use ferroan_scene::inventory_rez::RezAsset;
use ferroan_scene::script_rez::{RezJob, ScriptRezAnswer};
use ferroan_scene::{EngineLayout, RegionScriptItem, TerrainFrame};
use tokio::sync::{mpsc::Receiver, oneshot, oneshot::Sender};

use crate::region_scripts::StartChat;
use crate::remote_asset::AssetClient;
use crate::rez_drive::start_rez_scripts;

/// Spawn the one script-rez worker. The inbox comes from
/// [`TerrainFrame::script_rez_inbox`]; `assets` is the region's asset service
/// client, the same one the agent's rez worker reads.
///
/// The three script facts (Q450e) are the ones [`crate::rez_drive::spawn`]
/// takes, and for the same reasons: `engines` is the region's engine layout,
/// `scripts_disabled` the stored `RegionSettings.DisableScripts` the pin's
/// `CreateScriptInstance` gates on (`SceneObjectPartInventory.cs` 494), and
/// `chat` the started items' chat route, which the rezzed object's `on_rez`
/// says ride.
pub fn spawn(
    frame: Arc<TerrainFrame>,
    inbox: Receiver<(RezJob, Sender<ScriptRezAnswer>)>,
    assets: AssetClient,
    engines: EngineLayout,
    scripts_disabled: bool,
    chat: Option<Arc<Mutex<StartChat>>>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move { run(frame, inbox, assets, engines, scripts_disabled, chat).await })
}

async fn run(
    frame: Arc<TerrainFrame>,
    mut inbox: Receiver<(RezJob, Sender<ScriptRezAnswer>)>,
    assets: AssetClient,
    engines: EngineLayout,
    scripts_disabled: bool,
    chat: Option<Arc<Mutex<StartChat>>>,
) {
    while let Some((job, reply)) = inbox.recv().await {
        let asset_id = job.item.asset_id;
        let asset = match assets.get_asset(asset_id).await {
            Ok(Some(data)) => RezAsset::Data(data),
            Ok(None) => RezAsset::Missing,
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the asset service failed for asset {asset_id}: {error}; the pin's Get answers null and the rez says the object failed to rez"
                );
                RezAsset::Missing
            }
        };
        // The hand-off Q450e added: the frame sends the answer on `reply` and
        // the script list on `scripts`, in that order, so awaiting the second
        // only after the first is queued is what keeps `object_rez` ahead of
        // every load this worker is about to post.
        let (scripts, hand_off) = oneshot::channel();
        if let Err(error) = frame.script_rez_asset(job, reply, asset, scripts) {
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
            scripts_disabled,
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

    use ferroan_scene::script_rez::{Refusal, ScriptRezRequest};
    use ferroan_scene::{ASSET_TYPE_OBJECT, INV_TYPE_OBJECT, ObjectGroup, blank_part};
    use ferroan_scripting::SceneOwner;
    use ferroan_types::PERM_ALL_EFFECTIVE;
    use uuid::Uuid;

    const PRIM: u128 = 0x6101;
    const OWNER: u128 = 0x6202;
    const ITEM: u128 = 0x6103;
    const ASSET: u128 = 0x6104;
    const AT: [f32; 3] = [128.0, 128.0, 25.0];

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
        }
    }

    fn request() -> ScriptRezRequest {
        ScriptRezRequest {
            caller: SceneOwner::Part(Uuid::from_u128(PRIM)),
            item: "box".to_owned(),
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
            shipped_engines(),
            false,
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

    /// A mock asset service holding one document under [`ASSET`]'s id and
    /// 404-ing every other, with every id asked for recorded in order. The
    /// order is the observation: a worker that placed the object and stopped
    /// asks for one asset, and the worker that walked the hand-off asks for the
    /// seed's next.
    async fn asset_server(document: Vec<u8>) -> (AssetClient, Arc<Mutex<Vec<Uuid>>>) {
        let asked = Arc::new(Mutex::new(Vec::<Uuid>::new()));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("an ephemeral port");
        let base = format!("http://{}", listener.local_addr().expect("its address"));
        // Both captures are `Arc`s, so the handler is `Clone` as axum's
        // `Handler` bound asks and every request reads the one document.
        let document = Arc::new(document);
        let served = {
            let asked = Arc::clone(&asked);
            let document = Arc::clone(&document);
            axum::routing::get(
                move |axum::extract::Path(path): axum::extract::Path<String>| {
                    let asked = Arc::clone(&asked);
                    let document = Arc::clone(&document);
                    async move {
                        let Ok(id) = Uuid::parse_str(&path) else {
                            return (axum::http::StatusCode::NOT_FOUND, Vec::new());
                        };
                        asked
                            .lock()
                            .unwrap_or_else(|poison| poison.into_inner())
                            .push(id);
                        if id != Uuid::from_u128(ASSET) {
                            return (axum::http::StatusCode::NOT_FOUND, Vec::new());
                        }
                        let asset = ferroan_services::Asset {
                            id,
                            name: "box".to_owned(),
                            description: String::new(),
                            type_code: ASSET_TYPE_OBJECT as i8,
                            local: false,
                            temporary: false,
                            creator_id: Uuid::from_u128(OWNER).to_string(),
                            flags: 0,
                            data: (*document).clone(),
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
    /// The parameter's arrival at the door is not witnessed here and cannot be:
    /// it is observable only through a script the engine started, and this
    /// crate's frames that start scripts do so through the region-start walk.
    /// What witnesses it is the frame's own hand-off test, which reads the 7 off
    /// the answer and off the hand-off alike, and Q450b's door, whose parameter
    /// reaches `on_rez`.
    #[tokio::test]
    async fn the_worker_walks_the_scripts_the_hand_off_carries() {
        let (assets, asked) = asset_server(lsl_carrying_object()).await;
        let frame = rez_frame();
        let inbox = frame
            .script_rez_inbox()
            .expect("the frame has a script-rez queue");
        let worker = spawn(
            Arc::clone(&frame),
            inbox,
            assets,
            shipped_engines(),
            false,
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
}
