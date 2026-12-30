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
// Cite the three OpenSimulator files in the block below. The full terms are
// also in licenses/OpenSimulator-BSD-3-Clause.txt.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (MakeAssetRequest 13292-13309, the `m_assetService.Get` at 13306-13307
//      this worker runs off the frame thread; AssetReceived 13317-13379, the
//      two reads' answer and the one refusal it makes on a direct script)
//   Source/OpenSim.Region.CoreModules/Framework/InventoryAccess/InventoryAccessModule.cs
//     (CanGetAgentInventoryItem 1343-1389, the `GetItem` at 1345 this worker
//      runs for the viewer's own inventory, and IsForeignUser 1392-1396, the
//      retry `AssetReceived` 13328-13335 would take and never does)
//   Source/OpenSim.Region.CoreModules/World/Permissions/PermissionsModule.cs
//     (CanViewScript 2083-2164 and CanViewNotecard 2174-2231's user-inventory
//      arms, 2092-2126 and 2183-2201, which re-read the item the same way)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The gates themselves are `ferroan-scene`'s and this file reaches none of
// them: it reads, it posts, and the frame decides. The C# sources are not
// copied.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's asset-transfer worker (Q939, P5.117): one task drains the
//! frame's transfer queue and runs the two reads the frame thread may not,
//! because the frame thread does no I/O (D6, D39).
//!
//! The pin runs both reads off the packet thread already. `MakeAssetRequest`
//! calls `m_assetService.Get` (13306-13307) on whatever thread the packet
//! arrived on, and the inventory read the gate needs runs on the thread
//! `HandleTransferRequest` spawned at 10203-10207 with the comment that "the
//! permissions check can block this thread" (10202). Ferroan's frame loop owns
//! the scene state and answers on its own loop, so both reads leave the frame as
//! a [`TransferJob`] and come back through
//! [`TerrainFrame::transfer_fetched`], the shape Q375's notecard fetch and
//! Q854's inventory operations both use.
//!
//! Two jobs, two reads, and the worker answers the one it was handed:
//!
//! * [`TransferJob::Item`] asks the inventory service for one item of the
//!   viewer's own inventory, `GetItem(remoteClient.AgentId, itemID)` at 1345.
//!   The frame holds no copy of a viewer's inventory, so the item's four gate
//!   columns come back with it and `CanGetAgentInventoryItem`'s view gate runs
//!   on the frame when the answer lands. The pin's library fallback at
//!   1349-1355 — `ILibraryService` and `LibraryRootFolder.FindItem` — is not
//!   ported: Ferroan installs no library service, so that branch answers null
//!   and falls straight through to the `return false` at 1355, and the pin logs
//!   nothing there either.
//! * [`TransferJob::Asset`] asks the asset service for the id `MakeAssetRequest`
//!   picked out of the packet's parameters (13295-13301) — which is the id the
//!   **viewer** named on two of the three roads, and the region's covenant on
//!   the third. The answer carries the type code and the data, with the
//!   service's null told apart from nil data, because the two take different
//!   answers: `SendAssetNotFound` (3810-3821) for the null and `SendAsset`'s
//!   nil check (3734-3738) for the nil.
//!
//! The dead retry at 13328-13335 is not ported. It tests
//! `inventoryAccessModule.IsForeignUser` and re-reads the asset from a foreign
//! server, and `IsForeignUser` (1392-1396) sets the URL to the empty string and
//! answers `false`, so the branch never runs at the pin either — and the pin
//! reaches for `inventoryAccessModule` there with no null check, which is one
//! more reason not to.
//!
//! Shutdown aborts the task, as it aborts the notecard worker: a read in flight
//! is abandoned the way the pin's thread dies with the process, and the answers
//! it owed are left without their packets as the pin leaves them. A viewer's
//! `transfer.inflight` slot is the frame's and is **not** released here — the
//! frame releases it when an answer lands, and a dropped job's slot goes with
//! the viewer's entry at the departure that drops the queue.

use std::sync::Arc;

use ferroan_scene::TerrainFrame;
use ferroan_scene::asset_transfer::{
    TransferAsset, TransferFetch, TransferInbox, TransferItem, TransferJob,
};
use uuid::Uuid;

use crate::inventory::InventoryClient;
use crate::remote_asset::AssetClient;

/// Spawn the one transfer worker. The inbox comes from
/// [`TerrainFrame::transfer_inbox`], and every job it takes back the frame's
/// `region.transfer-jobs` slot; `assets` is the region's asset service client
/// and `inventory` its inventory service client. The drain ends when the frame
/// drops its sender, as every drive's does.
///
/// Both clients are needed and neither is optional: an asset job without the
/// asset client would answer `SendAssetNotFound` for every request, and an item
/// job without the inventory client would answer the null at 1347-1356 for
/// every one. The startup stage spawns the worker only when both URIs resolve,
/// and leaves the queue without a worker otherwise, so the frame's `Closed` arm
/// logs and drops rather than answering a read the worker was never handed.
pub fn spawn(
    frame: Arc<TerrainFrame>,
    inbox: TransferInbox,
    assets: AssetClient,
    inventory: InventoryClient,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        run(frame, inbox, assets, inventory).await;
    })
}

async fn run(
    frame: Arc<TerrainFrame>,
    mut inbox: TransferInbox,
    assets: AssetClient,
    inventory: InventoryClient,
) {
    while let Some(job) = inbox.recv().await {
        let fetch = match &job {
            TransferJob::Item { claim, item } => {
                TransferFetch::Item(fetch_item(&inventory, claim.agent, *item).await)
            }
            TransferJob::Asset { claim } => {
                TransferFetch::Asset(fetch_asset(&assets, claim.fetch_asset).await)
            }
        };
        if let Err(error) = frame.transfer_fetched(job, fetch) {
            tracing::warn!("ferroan-region: the transfer answer was not posted: {error}");
        }
    }
}

/// `CanGetAgentInventoryItem`'s read (1345): one item of the viewer's own
/// inventory, with the four columns the view gate reads. Split out from the
/// drain loop so a test can drive it against a service without a frame, as
/// `notecard_drive`'s and `inventory_ops_drive`'s are.
///
/// `Ok(None)` is the service answering null, a refusal or an exception the
/// connector catches, and `Err` a transport failure the caller treats the same
/// way — which is what the pin does at 1354-1355 once the library fallback has
/// also answered nothing. Both are the frame's 1347-1356 silence: no packet and
/// no log line.
async fn fetch_item(inventory: &InventoryClient, agent: Uuid, item: Uuid) -> Option<TransferItem> {
    match inventory.get_item(agent, item).await {
        Ok(Some(found)) => Some(TransferItem {
            asset_type: found.asset_type,
            asset_id: found.asset_id,
            owner_id: found.owner,
            current_permissions: found.current_permissions,
            group_id: found.group_id,
            group_permissions: found.group_permissions,
        }),
        _ => None,
    }
}

/// `MakeAssetRequest`'s read (13306-13307): the asset the parameters named. The
/// type code comes back with it because `AssetReceived`'s one refusal
/// (13364-13366) tests it, and the nil data stays told apart from the service's
/// null because the two take different answers.
///
/// `Ok(None)` is the null `AssetReceived` sends `SendAssetNotFound` for, and
/// `Err` — a transport or decode failure, or a body past the 16 MiB cap — is
/// collapsed into the same null, as the pin's `MakeGetRequest` collapses an
/// outage or an invalid document into one.
async fn fetch_asset(assets: &AssetClient, id: Uuid) -> Option<TransferAsset> {
    match assets.get_transfer_asset(id).await {
        Ok(Some((type_code, data))) => Some(TransferAsset { type_code, data }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::response::IntoResponse;
    use ferroan_scene::asset_transfer::TransferClaim;
    use ferroan_scene::notecard::ASSET_TYPE_NOTECARD;
    use std::sync::Mutex;
    use std::time::Duration;

    /// The viewer the worker asks under, the item and the asset it asks for,
    /// and an id neither service answers.
    const AGENT: Uuid = Uuid::from_u128(0x939_0001);
    const ITEM: Uuid = Uuid::from_u128(0x939_0011);
    const ASSET: Uuid = Uuid::from_u128(0x939_0021);
    const UNKNOWN: Uuid = Uuid::from_u128(0x939_0099);

    /// The item's own columns, each at a value no other field could be confused
    /// with, so a read that brought back the wrong one is not a pass.
    /// `ITEM_ASSET` is deliberately **not** [`ASSET`]: the item's own asset id
    /// and the asset the packet named are two ids, and the match between them at
    /// 1379 is the viewer's own inventory's only check on the one it named.
    const ITEM_ASSET: Uuid = Uuid::from_u128(0x939_0031);
    const ITEM_OWNER: Uuid = Uuid::from_u128(0x939_0041);
    const ITEM_GROUP: Uuid = Uuid::from_u128(0x939_0051);
    const ITEM_CURRENT: u32 = 0x1a2b_3c40;
    const ITEM_GROUP_PERMISSIONS: u32 = 0x0f1e_2d30;
    const ITEM_TYPE: i32 = ASSET_TYPE_NOTECARD;

    /// The roads the inventory read takes, each the pin's own.
    #[derive(Clone, Copy)]
    enum ItemAnswer {
        /// The item, served.
        Served,
        /// `<RESULT>False</RESULT>`: `CheckReturn` false, the null at
        /// 1347-1356.
        Refused,
        /// A success with no `<item>` in it: the connector's
        /// `Some(Field::Map(_))` arm does not match, so the null.
        Empty,
        /// A 500: the transport failure the connector rethrows, which
        /// [`fetch_item`] collapses into the same null as the refusal, as the
        /// pin's caught exception does.
        Fault,
    }

    /// The roads the asset read takes.
    #[derive(Clone, Copy)]
    enum AssetAnswer {
        /// The asset, with its body.
        Served,
        /// The asset with a nil `<Data>`: `SendAsset`'s refusal at 3734-3738,
        /// which is **not** the null 3810-3821 answers with `SendAssetNotFound`.
        NilData,
        /// A 404: the service's null, which `AssetReceived` answers with
        /// `SendAssetNotFound` (13339-13350).
        Missing,
        /// A 500: the transport failure `MakeGetRequest` collapses into the null.
        Fault,
    }

    #[derive(Default)]
    struct Recorded {
        inventory: Mutex<Vec<String>>,
        assets: Mutex<Vec<String>>,
    }

    impl Recorded {
        /// The inventory request bodies, in order.
        fn bodies(&self) -> Vec<String> {
            self.inventory.lock().unwrap().clone()
        }
        /// The asset paths asked for, in order.
        fn paths(&self) -> Vec<String> {
            self.assets.lock().unwrap().clone()
        }
    }

    /// Both services on one listener: `/xinventory` answers `GETITEM` under
    /// [`ItemAnswer`], and `/assets/{id}` serves the asset under [`AssetAnswer`]
    /// — an id it does not know is [`UNKNOWN`] here and is a 404 for every other,
    /// which is the same null. Every request is recorded, so the read the worker
    /// ran is observable from outside it.
    async fn mock_services(item: ItemAnswer, asset: AssetAnswer) -> (String, Arc<Recorded>) {
        let recorded = Arc::new(Recorded::default());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());

        let inventory = {
            let recorded = Arc::clone(&recorded);
            axum::routing::post(move |request: axum::extract::Request| {
                let recorded = Arc::clone(&recorded);
                async move {
                    let bytes = axum::body::to_bytes(request.into_body(), 1024 * 1024)
                        .await
                        .unwrap();
                    let body = String::from_utf8_lossy(&bytes).into_owned();
                    recorded.inventory.lock().unwrap().push(body.clone());
                    if body.contains("METHOD=GETITEM") && body.contains(&ITEM.to_string()) {
                        match item {
                            ItemAnswer::Served => {
                                (axum::http::StatusCode::OK, item_row()).into_response()
                            }
                            ItemAnswer::Refused => {
                                (axum::http::StatusCode::OK, server_response(false)).into_response()
                            }
                            ItemAnswer::Empty => {
                                (axum::http::StatusCode::OK, server_response(true)).into_response()
                            }
                            ItemAnswer::Fault => {
                                axum::http::StatusCode::INTERNAL_SERVER_ERROR.into_response()
                            }
                        }
                    } else {
                        // An item this service does not know: a success with no
                        // row in it, which is the null the connector answers.
                        (axum::http::StatusCode::OK, server_response(true)).into_response()
                    }
                }
            })
        };

        let assets = {
            let recorded = Arc::clone(&recorded);
            axum::routing::get(
                move |axum::extract::Path(id): axum::extract::Path<String>| {
                    let recorded = Arc::clone(&recorded);
                    async move {
                        recorded
                            .assets
                            .lock()
                            .unwrap()
                            .push(format!("/assets/{id}"));
                        match asset {
                            AssetAnswer::Served => asset_reply(false),
                            AssetAnswer::NilData => asset_reply(true),
                            AssetAnswer::Missing => {
                                axum::http::StatusCode::NOT_FOUND.into_response()
                            }
                            AssetAnswer::Fault => {
                                axum::http::StatusCode::INTERNAL_SERVER_ERROR.into_response()
                            }
                        }
                    }
                },
            )
        };

        let app = axum::Router::new()
            .route("/xinventory", inventory)
            .route("/assets/{id}", assets);
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        (base, recorded)
    }

    fn clients(base: &str) -> (AssetClient, InventoryClient) {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();
        (
            AssetClient::new(base, http.clone()).unwrap(),
            InventoryClient::new(base, http).unwrap(),
        )
    }

    fn server_response(success: bool) -> String {
        format!(
            "<?xml version=\"1.0\"?><ServerResponse><RESULT>{}</RESULT></ServerResponse>",
            if success { "True" } else { "False" }
        )
    }

    /// One `GETITEM` answer's `item` map. Every field the worker reads carries a
    /// value no other field could be confused with; the rest of the map is left
    /// out, because [`fetch_item`] copies six columns and nothing else.
    fn item_row() -> String {
        format!(
            r#"<?xml version="1.0"?><ServerResponse><RESULT>True</RESULT><item type="List"><AssetID>{asset}</AssetID><AssetType>{asset_type}</AssetType><CurrentPermissions>{current}</CurrentPermissions><GroupID>{group}</GroupID><GroupPermissions>{group_permissions}</GroupPermissions><ID>{id}</ID><Name>the card</Name><Owner>{owner}</Owner></item></ServerResponse>"#,
            asset = ITEM_ASSET,
            asset_type = ITEM_TYPE,
            current = ITEM_CURRENT,
            group = ITEM_GROUP,
            group_permissions = ITEM_GROUP_PERMISSIONS,
            id = ITEM,
            owner = ITEM_OWNER,
        )
    }

    /// The card asset's body: the bytes a notecard's asset carries, which
    /// [`fetch_asset`] hands on untouched and the frame parses.
    fn asset_body() -> Vec<u8> {
        b"line one\nline two".to_vec()
    }

    /// The asset document, encoded by the service's own writer so the shape is
    /// the one the real service sends. `nil_data` replaces its `<Data>` element
    /// with an `i:nil` one: the reader starts at `data_nil = true` and only a
    /// `<Data>` that is present and not nil clears it
    /// (`crates/ferroan-services/src/asset/xml.rs` 168-178), so a nil element is
    /// the document `SendAsset` refuses at 3734-3738 and not the null.
    fn asset_document(nil_data: bool) -> Vec<u8> {
        let asset = ferroan_services::Asset {
            id: ASSET,
            name: "the card".to_owned(),
            description: String::new(),
            type_code: ASSET_TYPE_NOTECARD as i8,
            local: false,
            temporary: false,
            creator_id: Uuid::nil().to_string(),
            flags: 0,
            data: asset_body(),
            upload_attempts: 0,
        };
        let document = String::from_utf8(ferroan_services::encode_asset(&asset))
            .expect("the encoder writes utf-8");
        if !nil_data {
            return document.into_bytes();
        }
        let open = document
            .find("<Data>")
            .expect("the encoder writes a Data element");
        let close = document.find("</Data>").expect("the encoder closes it") + "</Data>".len();
        format!(
            "{}<Data i:nil=\"true\" />{}",
            &document[..open],
            &document[close..]
        )
        .into_bytes()
    }

    fn asset_reply(nil_data: bool) -> axum::response::Response {
        (
            axum::http::StatusCode::OK,
            [(axum::http::header::CONTENT_TYPE, "text/xml")],
            asset_document(nil_data),
        )
            .into_response()
    }

    /// A claim of the shape the frame builds for the inventory-item source, with
    /// `fetch_asset` the id [`MakeAssetRequest`] would have picked (13295-13301).
    fn claim(fetch_asset: Uuid) -> TransferClaim {
        TransferClaim {
            agent: AGENT,
            // The seat generation the frame stamps. The worker never reads it —
            // it is the frame's tie between a queued read and the seat it was
            // admitted under — so any generation stands in for one.
            seat: Some(1),
            transfer_id: Uuid::from_u128(0x939_0061),
            channel_type: 2,
            request_source: 3,
            source: 3,
            request_asset: ASSET,
            fetch_asset,
            params: vec![0; 96],
        }
    }

    /// `CanGetAgentInventoryItem`'s read (1345) over the real HTTP path: the six
    /// columns come back as the service served them, and the read went out under
    /// the viewer the claim named and for the item the frame asked about.
    #[tokio::test]
    async fn the_item_read_brings_back_the_columns_the_gates_read() {
        let (base, recorded) = mock_services(ItemAnswer::Served, AssetAnswer::Missing).await;
        let (_assets, inventory) = clients(&base);

        let fetched = fetch_item(&inventory, AGENT, ITEM).await;

        assert_eq!(
            fetched,
            Some(TransferItem {
                asset_type: ITEM_TYPE,
                asset_id: ITEM_ASSET,
                owner_id: ITEM_OWNER,
                current_permissions: ITEM_CURRENT,
                group_id: ITEM_GROUP,
                group_permissions: ITEM_GROUP_PERMISSIONS,
            }),
            "the two view gates and the match at 1379 read these six and nothing else"
        );
        assert_eq!(
            recorded.bodies(),
            [format!("METHOD=GETITEM&ID={ITEM}&PRINCIPAL={AGENT}")],
            "the read went out under the claim's viewer for the item the frame named (1345)"
        );
    }

    /// The refusal the connector catches (1347-1356): `CheckReturn` false is the
    /// null, and the pin logs nothing beside it, so neither does this.
    #[tokio::test]
    async fn a_refused_item_read_is_no_item() {
        let (base, _recorded) = mock_services(ItemAnswer::Refused, AssetAnswer::Missing).await;
        let (_assets, inventory) = clients(&base);

        assert_eq!(
            fetch_item(&inventory, AGENT, ITEM).await,
            None,
            "a refusal is the null the frame answers with silence, not a failure"
        );
    }

    /// A success with no row in it: the connector's `Some(Field::Map(_))` arm
    /// does not match, so the null — the same observable as a refusal and as a
    /// missing item.
    #[tokio::test]
    async fn an_item_read_with_no_row_is_no_item() {
        let (base, _recorded) = mock_services(ItemAnswer::Empty, AssetAnswer::Missing).await;
        let (_assets, inventory) = clients(&base);

        assert_eq!(
            fetch_item(&inventory, AGENT, UNKNOWN).await,
            None,
            "an id the service does not know is the null, which is what 1347-1356 answers"
        );
    }

    /// A service that could not answer at all is the transport failure the
    /// connector rethrows, and [`fetch_item`] collapses it into the same null as
    /// the refusal — which is what the pin does once the library fallback at
    /// 1349-1355 has also answered nothing.
    #[tokio::test]
    async fn an_unreachable_inventory_service_is_no_item() {
        let (base, _recorded) = mock_services(ItemAnswer::Fault, AssetAnswer::Missing).await;
        let (_assets, inventory) = clients(&base);

        assert_eq!(
            fetch_item(&inventory, AGENT, ITEM).await,
            None,
            "an outage is the null, not a fault the frame would answer"
        );
    }

    /// `MakeAssetRequest`'s read (13306-13307) over the real HTTP path: the type
    /// code `AssetReceived`'s one refusal tests (13365) comes back with the body,
    /// and the body is the asset's own bytes untouched.
    #[tokio::test]
    async fn the_asset_read_brings_back_its_type_and_its_body() {
        let (base, recorded) = mock_services(ItemAnswer::Empty, AssetAnswer::Served).await;
        let (assets, _inventory) = clients(&base);

        let fetched = fetch_asset(&assets, ASSET).await;

        assert_eq!(
            fetched,
            Some(TransferAsset {
                type_code: ASSET_TYPE_NOTECARD as i8,
                data: Some(asset_body()),
            }),
            "the type and the bytes, both of which the answer is cut from"
        );
        assert_eq!(
            recorded.paths(),
            [format!("/assets/{ASSET}")],
            "the read went out for the id the parameters named (13295-13301)"
        );
    }

    /// The nil the document carries: `data: None`, which is `SendAsset`'s refusal
    /// at 3734-3738 and **not** the null 3810-3821 answers with
    /// `SendAssetNotFound`. The two look alike on the wire only if the worker
    /// collapses them, so this is the test that says it does not.
    #[tokio::test]
    async fn nil_asset_data_is_not_the_null() {
        let (base, _recorded) = mock_services(ItemAnswer::Empty, AssetAnswer::NilData).await;
        let (assets, _inventory) = clients(&base);

        assert_eq!(
            fetch_asset(&assets, ASSET).await,
            Some(TransferAsset {
                type_code: ASSET_TYPE_NOTECARD as i8,
                data: None,
            }),
            "an asset that exists with nil data is refused at 3734-3738, not answered -2"
        );
    }

    /// The service's null: `SendAssetNotFound`'s `Status` -2 and `Size` 0
    /// (3810-3821), the one refusal in the family that answers.
    #[tokio::test]
    async fn a_missing_asset_is_the_null_the_not_found_answers() {
        let (base, _recorded) = mock_services(ItemAnswer::Empty, AssetAnswer::Missing).await;
        let (assets, _inventory) = clients(&base);

        assert_eq!(
            fetch_asset(&assets, UNKNOWN).await,
            None,
            "a 404 is the null `AssetReceived` answers with `SendAssetNotFound`"
        );
    }

    /// An outage, a proxy and a shut-down listener are the null too, as
    /// `MakeGetRequest`'s catch collapses them: the pin's `try`/`catch` around
    /// the GET produces one null for every one of them.
    #[tokio::test]
    async fn an_unreachable_asset_service_is_the_null() {
        let (base, _recorded) = mock_services(ItemAnswer::Empty, AssetAnswer::Fault).await;
        let (assets, _inventory) = clients(&base);

        assert_eq!(
            fetch_asset(&assets, ASSET).await,
            None,
            "a transport failure is the null, not a fault the frame would answer"
        );
    }

    /// The drain over the real wiring: one job, one question, one answer. Both
    /// reads run against the mock services and the frame has no viewer, so the
    /// answers are dropped at the send and the observables are what the services
    /// recorded and the slots the inbox freed. This is the test that fails when
    /// the two arms are swapped, when the wrong id is read, or when a job is
    /// taken and never answered.
    #[tokio::test]
    async fn the_worker_runs_the_read_the_job_named() {
        let (base, recorded) = mock_services(ItemAnswer::Served, AssetAnswer::Served).await;
        let (assets, inventory) = clients(&base);
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());

        let (tx, rx) = tokio::sync::mpsc::channel(2);
        // The frame reserves a slot per job it posts and the inbox frees one per
        // job it takes, so a worker that took a job and dropped it would leave
        // this counting.
        let waiting = Arc::new(std::sync::atomic::AtomicUsize::new(2));
        let inbox = TransferInbox::new(rx, Arc::clone(&waiting));
        let worker = spawn(Arc::clone(&frame), inbox, assets, inventory);

        tx.send(TransferJob::Item {
            claim: claim(ASSET),
            item: ITEM,
        })
        .await
        .unwrap();
        tx.send(TransferJob::Asset {
            claim: claim(ASSET),
        })
        .await
        .unwrap();
        drop(tx);
        worker.await.unwrap();

        assert_eq!(
            recorded.bodies(),
            [format!("METHOD=GETITEM&ID={ITEM}&PRINCIPAL={AGENT}")],
            "the item job asked the inventory service for that item under that viewer (1345), and \
             the asset job did not"
        );
        assert_eq!(
            recorded.paths(),
            [format!("/assets/{ASSET}")],
            "the asset job asked the asset service for the id `MakeAssetRequest` picked (13306), \
             and the item job did not"
        );
        assert_eq!(
            waiting.load(std::sync::atomic::Ordering::Acquire),
            0,
            "both jobs were taken off the queue and freed their slots"
        );
    }
}
