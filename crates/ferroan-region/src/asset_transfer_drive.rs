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
//     (CanGetAgentInventoryItem 1343-1389, the `GetItem` at 1345 and the library
//      fallback at 1349-1355 this worker runs for the viewer's own inventory, and
//      IsForeignUser 1392-1396, the retry `AssetReceived` 13328-13335 would take
//      and never does)
//   Source/OpenSim.Region.CoreModules/World/Permissions/PermissionsModule.cs
//     (CanViewScript 2083-2164 and CanViewNotecard 2174-2231's user-inventory
//      arms, 2092-2126 and 2183-2201, which re-read the item the same way and
//      answer a library row without reading a permission at 2096-2102 and
//      2187-2193)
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
//!   viewer's own inventory, `GetItem(remoteClient.AgentId, itemID)` at 1345,
//!   and on a null searches the region's library, `lib.LibraryRootFolder.FindItem
//!   (itemID)` at 1349-1352 (Q939). The frame holds no copy of a viewer's
//!   inventory and no library of its own, so both reads run here and the item's
//!   gate columns come back with it — and with the fact of which store answered,
//!   because the two view gates treat a library row as implicitly readable at
//!   `PermissionsModule.cs` 2096-2102 and 2187-2193 and read no permission of
//!   it. `CanGetAgentInventoryItem`'s view gate then runs on the frame when the
//!   answer lands.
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
use ferroan_services::library::Library;
use uuid::Uuid;

use crate::inventory::InventoryClient;
use crate::remote_asset::AssetClient;

/// Spawn the one transfer worker. The inbox comes from
/// [`TerrainFrame::transfer_inbox`], and every job it takes back the frame's
/// `region.transfer-jobs` slot; `assets` is the region's asset service client,
/// `inventory` its inventory service client and `library` the copy of the
/// grid's library the region loaded at startup (`fetch_caps.rs`'s
/// `library()`, the same handle the rez worker takes at `startup.rs` 1894). The
/// drain ends when the frame drops its sender, as every drive's does.
///
/// Both clients are needed and neither is optional: an asset job without the
/// asset client would answer `SendAssetNotFound` for every request, and an item
/// job without the inventory client would answer the null at 1347-1356 for
/// every one. The startup stage spawns the worker only when both URIs resolve,
/// and leaves the queue without a worker otherwise, so the frame's `Closed` arm
/// logs and drops rather than answering a read the worker was never handed.
///
/// The library is not a client and is not optional in the same way: a region
/// with no library file holds [`Library::absent`], whose `item` answers `None`
/// for every id, and the fallback then behaves as the pin's does when
/// `RequestModuleInterface<ILibraryService>` returns null (1351).
pub fn spawn(
    frame: Arc<TerrainFrame>,
    inbox: TransferInbox,
    assets: AssetClient,
    inventory: InventoryClient,
    library: Library,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        run(frame, inbox, assets, inventory, library).await;
    })
}

async fn run(
    frame: Arc<TerrainFrame>,
    mut inbox: TransferInbox,
    assets: AssetClient,
    inventory: InventoryClient,
    library: Library,
) {
    while let Some(job) = inbox.recv().await {
        let fetch = match &job {
            TransferJob::Item { claim, item } => {
                TransferFetch::Item(fetch_item(&inventory, &library, claim.agent, *item).await)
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

/// `CanGetAgentInventoryItem`'s two reads (1345 and the fallback at
/// 1349-1352): one item of the viewer's own inventory with the four columns the
/// view gate reads, and on a null the library's row for the same id. Split out
/// from the drain loop so a test can drive it against a service without a frame,
/// as `notecard_drive`'s and `inventory_ops_drive`'s are.
///
/// The fallback runs on **every** miss, a refusal and a transport failure
/// included, because the pin's connector catches the second and answers null
/// with it: `XInventoryServicesConnector.cs` 536-561 at Pin10 wraps its
/// `MakeRequest` in a `catch (Exception)` that logs and returns `null`, so
/// `GetItem` hands 1347 a null either way and the library is searched. The pin
/// logs an error there and this does not, as it does not for the refusal.
///
/// `None` out is the null at 1354-1355 — neither store holds the id — which is
/// the frame's 1347-1356 silence: no packet and no log line.
async fn fetch_item(
    inventory: &InventoryClient,
    library: &Library,
    agent: Uuid,
    item: Uuid,
) -> Option<TransferItem> {
    match inventory.get_item(agent, item).await {
        Ok(Some(found)) => Some(TransferItem {
            asset_type: found.asset_type,
            asset_id: found.asset_id,
            owner_id: found.owner,
            current_permissions: found.current_permissions,
            group_id: found.group_id,
            group_permissions: found.group_permissions,
            library: false,
        }),
        // 1349-1352. `LibraryRootFolder.FindItem` searches the whole tree, and
        // `Library::item` is the flat index over every row the reader took, so
        // the two agree on which ids a library holds. The row's own columns come
        // across untouched: 1379-1386 reads `AssetID` off it whichever store
        // answered, and the four permission columns ride along because the view
        // gate reads them for a row that is **not** a library's.
        _ => library.item(item).map(|found| TransferItem {
            asset_type: found.asset_type,
            asset_id: found.asset_id,
            owner_id: found.owner,
            current_permissions: found.current_permissions,
            group_id: found.group_id,
            group_permissions: found.group_permissions,
            library: true,
        }),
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
    use ferroan_scene::asset_transfer::uuid_at;
    use ferroan_scene::asset_transfer::{PARAMS_ITEM, PARAMS_REQUEST, PARAMS_TASK, TransferClaim};
    use ferroan_scene::notecard::ASSET_TYPE_NOTECARD;
    use ferroan_scene::terse::ViewerFeed;
    use ferroan_scene::{AvatarLook, AvatarPacket, DeleteRights, ViewerLink};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicU32};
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

    /// The library's rows (Q939), each a fact the pin's own files carry.
    ///
    /// The first is the pin's **Welcome notecard**, verbatim from
    /// `Source/OpenSim.Services.InventoryService/AppData/inventory/NotecardsLibrary/NotecardsLibraryItems.xml`
    /// 13-22 at Pin10 `7dbaf74dd6` — the row the review names, and the reason the
    /// fallback exists: a shipped grid's Welcome notecard is a library row and no
    /// viewer's inventory holds it. The tree below writes the pin's keys and no
    /// others, so the columns a read brings back are the reader's own defaults read
    /// against the pin's archive. The pin's defaults are **not** one figure:
    /// `LibraryService.cs` 74 and 77 give `currentPermissions` and `basePermissions`
    /// `PermissionMask.AllAndExport`, 647168, while `:76` gives `GroupPermissions`
    /// **0** and `:213` reads `basePermissions` into it with that default — so a row
    /// carrying no permission keys comes back 647168, 647168 and **0**. The capture
    /// of the pin's default library at the same pin records exactly that triple on
    /// every row it sampled, and `place_marker` is one of them: its section in
    /// `AnimationsLibrary/AnimationsLibraryItems.xml` 13-21 carries no permission
    /// key at all, the same shape as the Welcome row, and the capture records
    /// `current_permissions` 647168, `base_permissions` 647168 and
    /// `group_permissions` 0 for it. `library.rs` 80 and 402-403 read the same
    /// triple. `owner` is the library's own uuid and `group_id` nil
    /// (`library.rs` 405-407, and the same two fields of the capture).
    ///
    /// The second row sits under [`ITEM`], the id the inventory mock serves, and
    /// carries [`LIBRARY_OF_ITEM`] rather than [`ITEM_ASSET`]: the two stores
    /// disagree about the asset id, so a read that brought back the library's row
    /// for an id the inventory answered would say so in a column the assertion
    /// reads. That disagreement is what makes the order of the two stores
    /// observable rather than assumed.
    const WELCOME_ITEM: &str = "00000000-0000-2222-4444-000000000001";
    const WELCOME_ASSET: &str = "00000000-0000-2222-3333-000000000001";
    const WELCOME_FOLDER: &str = "33cbd240-b9bf-11dc-95ff-0800200c9a66";
    /// The library root `Library::open` pre-declares, and the parent of
    /// [`WELCOME_FOLDER`] in the pin's own tree.
    const LIBRARY_ROOT: &str = "00000112-000f-0000-0000-000100bba000";
    /// The library's owner uuid: `Constants.cs` 84-85's `m_MrOpenSimID`, which
    /// `LibraryService.cs` 50 holds as `libOwner` and 199-200 stamps on every row
    /// it reads, `library.rs` 72's `OWNER_TEXT`, and the `owner` and `creator_id`
    /// `fixtures/library/tree.json` records on all 123 items of the pin's default
    /// library.
    const LIBRARY_OWNER: &str = "11111111-1111-0000-0000-000100bba000";
    /// `PermissionMask.AllAndExport`, 647168: the pin's default for
    /// `currentPermissions` and for `basePermissions` (`LibraryService.cs` 74 and
    /// 77), and the figure `fixtures/library/tree.json` records for both on every
    /// row it sampled. It is **not** the default for `group_permissions`, which is
    /// 0 at the pin and is [`LIBRARY_GROUP_PERMISSIONS`] below.
    const LIBRARY_PERMISSIONS: u32 = 647168;
    /// `LibraryService.cs` 76's `m_GroupPermissions`, the default `:213` reads
    /// `basePermissions` into. Zero, and the reason a library row's group mask is
    /// zero even when its current mask is not.
    const LIBRARY_GROUP_PERMISSIONS: u32 = 0;
    /// The second row's two permission keys, written explicitly so the reader's
    /// mapping of them is witnessed on a row where they are present and not only
    /// on one where they are absent. Zero for the current mask is the value that
    /// would refuse this row on the user-inventory road, which is the point of
    /// carrying it: a library row is admitted on the flag, not on the mask. The
    /// base is a figure unlike [`LIBRARY_PERMISSIONS`], so the read of
    /// `basePermissions` into `group_permissions` (`library.rs` 383-384, whose
    /// default there is [`LIBRARY_GROUP_PERMISSIONS`] and not
    /// [`LIBRARY_PERMISSIONS`]) cannot pass by coincidence.
    const LIBRARY_ROW_CURRENT: u32 = 0;
    const LIBRARY_ROW_BASE: u32 = 0x0d1c_2b30;
    /// The asset id the library holds for [`ITEM`] under the item id the inventory
    /// serves. Deliberately **not** [`ITEM_ASSET`].
    const LIBRARY_OF_ITEM: Uuid = Uuid::from_u128(0x939_00b1);
    /// The name the inventory mock gives [`ITEM`] (`item_row` below), carried to
    /// the library's copy of the same row so the two trees agree on everything
    /// the cases do not read.
    const ITEM_NAME: &str = "the card";

    /// One of the uuids above, parsed. A test constant from this file is not
    /// external input, and a wrong one would fail the tree's own assertion below
    /// rather than read as a miss.
    fn uuid(text: &str) -> Uuid {
        text.parse().expect("the constant is a uuid")
    }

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
        /// Every request either route took, in the order they were taken.
        ///
        /// The two vectors above answer *what* was asked and each on its own
        /// thread, so neither can say which read came first. This one can, and the
        /// source-3 row below needs it: the asset read is posted only on the item
        /// answer's arrival (`scene_asset_transfer.rs` 862), so the order is the
        /// whole of the difference between a region that ran the gate and a region
        /// that fetched the asset without it.
        order: Mutex<Vec<String>>,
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
        /// Both routes' requests, interleaved in the order they arrived. An
        /// inventory entry names the method the body asked for and an asset entry
        /// names the id the path carried.
        fn order(&self) -> Vec<String> {
            self.order.lock().unwrap().clone()
        }
    }

    /// The asset the mock's `/assets/{id}` route answers with, in the three
    /// figures the answer is built from: the id `SendAsset` writes at parameter
    /// offset 0 for source `Asset` (3747), the type code it writes at 16 (3749)
    /// and the bytes it cuts into chunks.
    #[derive(Clone)]
    struct ServedAsset {
        id: Uuid,
        type_code: i8,
        data: Vec<u8>,
    }

    /// The item the mock's `/xinventory` route answers with, in the seven columns
    /// a `GETITEM` reply carries and [`fetch_item`] copies: the id the request
    /// named, the asset id 1379-1386 compares the packet's own against, the asset
    /// type that picks the view gate's arm, and the four permission columns the
    /// gate reads for a row that is not a library's.
    #[derive(Clone)]
    struct ServedItem {
        id: Uuid,
        asset_id: Uuid,
        asset_type: i32,
        owner: Uuid,
        current_permissions: u32,
        group_id: Uuid,
        group_permissions: u32,
    }

    /// What a row that compares against the recording rather than against a figure
    /// this file chose carries: the item the inventory route answers with, on the
    /// source-3 road only, and the asset the `/assets/{id}` route answers with.
    /// Each is `None` on the rows above, which serve [`ITEM`] and [`ASSET`].
    #[derive(Clone, Default)]
    struct Served {
        item: Option<ServedItem>,
        asset: Option<ServedAsset>,
    }

    /// Both services on one listener, answering with the defaults every row
    /// above runs on: [`AssetAnswer::Served`] is [`ASSET`], a notecard and
    /// [`asset_body`].
    async fn mock_services(item: ItemAnswer, asset: AssetAnswer) -> (String, Arc<Recorded>) {
        mock_services_with(item, asset, None).await
    }

    /// [`mock_services`] with the rows it serves replaced. `served` is `None`
    /// for every row above and carries the recording's own ids, types and bytes
    /// for the two rows at the foot of this file, which compare the answer against
    /// the recording rather than against a body this file chose.
    async fn mock_services_with(
        item: ItemAnswer,
        asset: AssetAnswer,
        served: Option<Served>,
    ) -> (String, Arc<Recorded>) {
        let recorded = Arc::new(Recorded::default());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());

        let inventory = {
            let recorded = Arc::clone(&recorded);
            let served_item = served.as_ref().and_then(|served| served.item.clone());
            axum::routing::post(move |request: axum::extract::Request| {
                let recorded = Arc::clone(&recorded);
                let served_item = served_item.clone();
                async move {
                    let bytes = axum::body::to_bytes(request.into_body(), 1024 * 1024)
                        .await
                        .unwrap();
                    let body = String::from_utf8_lossy(&bytes).into_owned();
                    recorded.inventory.lock().unwrap().push(body.clone());
                    recorded
                        .order
                        .lock()
                        .unwrap()
                        .push(method_of(&body).to_owned());
                    // The id the body named, when it is one this service holds:
                    // [`ITEM`] on the rows above and the recording's own on the
                    // source-3 row. An id neither holds is the `else` below.
                    let named = served_item
                        .as_ref()
                        .is_some_and(|row| body.contains(&row.id.to_string()));
                    if body.contains("METHOD=GETITEM")
                        && (named || body.contains(&ITEM.to_string()))
                    {
                        match item {
                            ItemAnswer::Served => {
                                let row = served_item
                                    .as_ref()
                                    .filter(|_| named)
                                    .map_or_else(item_row, item_row_named);
                                (axum::http::StatusCode::OK, row).into_response()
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
            let served = served.and_then(|served| served.asset).map(Arc::new);
            axum::routing::get(
                move |axum::extract::Path(id): axum::extract::Path<String>| {
                    let recorded = Arc::clone(&recorded);
                    let served = served.clone();
                    async move {
                        recorded
                            .assets
                            .lock()
                            .unwrap()
                            .push(format!("/assets/{id}"));
                        recorded.order.lock().unwrap().push(format!("asset {id}"));
                        match asset {
                            AssetAnswer::Served => asset_reply(false, served.as_deref()),
                            AssetAnswer::NilData => asset_reply(true, served.as_deref()),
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

    /// One `GETITEM` answer's `item` map, for [`ITEM`] and the columns above.
    /// Every field the worker reads carries a value no other field could be
    /// confused with; the rest of the map is left out, because [`fetch_item`]
    /// copies six columns and nothing else.
    fn item_row() -> String {
        item_row_named(&ServedItem {
            id: ITEM,
            asset_id: ITEM_ASSET,
            asset_type: ITEM_TYPE,
            owner: ITEM_OWNER,
            current_permissions: ITEM_CURRENT,
            group_id: ITEM_GROUP,
            group_permissions: ITEM_GROUP_PERMISSIONS,
        })
    }

    /// [`item_row`] for a row this file did not choose: the recorded case's own
    /// item, whose seven columns come off the recording and not off a constant
    /// here. The group mask is zero on that row for the reason
    /// `asset_transfer_replay.rs` 612-617 gives for the same case: the recording
    /// names no group column on the viewer's own item and the item's group is nil,
    /// so 1491's group turn is off and no branch reads the mask.
    fn item_row_named(row: &ServedItem) -> String {
        format!(
            r#"<?xml version="1.0"?><ServerResponse><RESULT>True</RESULT><item type="List"><AssetID>{asset}</AssetID><AssetType>{asset_type}</AssetType><CurrentPermissions>{current}</CurrentPermissions><GroupID>{group}</GroupID><GroupPermissions>{group_permissions}</GroupPermissions><ID>{id}</ID><Name>{name}</Name><Owner>{owner}</Owner></item></ServerResponse>"#,
            asset = row.asset_id,
            asset_type = row.asset_type,
            current = row.current_permissions,
            group = row.group_id,
            group_permissions = row.group_permissions,
            id = row.id,
            name = ITEM_NAME,
            owner = row.owner,
        )
    }

    /// The `METHOD=` token a request body opens with, which is what the order log
    /// names an inventory read by. [`InventoryClient::get_item`] posts
    /// `METHOD=GETITEM&ID=…&PRINCIPAL=…` (`inventory.rs` 218) and nothing else
    /// reaches this route, so the token is the whole of the label.
    fn method_of(body: &str) -> &str {
        body.split('&').next().unwrap_or(body)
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
    ///
    /// `served` is `None` for every row above and answers with [`ASSET`], a
    /// notecard and [`asset_body`]; the row at the foot of this file replaces all
    /// three with the recording's, because the header it compares against names
    /// an id of the recording's own and a type code `SendAsset` writes at
    /// parameter offset 16 (3749).
    fn asset_document(nil_data: bool, served: Option<&ServedAsset>) -> Vec<u8> {
        let (id, type_code, data) = match served {
            None => (ASSET, ASSET_TYPE_NOTECARD as i8, asset_body()),
            Some(served) => (served.id, served.type_code, served.data.clone()),
        };
        let asset = ferroan_services::Asset {
            id,
            name: "the card".to_owned(),
            description: String::new(),
            type_code,
            local: false,
            temporary: false,
            creator_id: Uuid::nil().to_string(),
            flags: 0,
            data,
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

    fn asset_reply(nil_data: bool, served: Option<&ServedAsset>) -> axum::response::Response {
        (
            axum::http::StatusCode::OK,
            [(axum::http::header::CONTENT_TYPE, "text/xml")],
            asset_document(nil_data, served),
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

        let fetched = fetch_item(&inventory, &Library::absent(), AGENT, ITEM).await;

        assert_eq!(
            fetched,
            Some(TransferItem {
                asset_type: ITEM_TYPE,
                asset_id: ITEM_ASSET,
                owner_id: ITEM_OWNER,
                current_permissions: ITEM_CURRENT,
                group_id: ITEM_GROUP,
                group_permissions: ITEM_GROUP_PERMISSIONS,
                library: false,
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
            fetch_item(&inventory, &Library::absent(), AGENT, ITEM).await,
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
            fetch_item(&inventory, &Library::absent(), AGENT, UNKNOWN).await,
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
            fetch_item(&inventory, &Library::absent(), AGENT, ITEM).await,
            None,
            "an outage is the null, not a fault the frame would answer"
        );
    }

    /// A library tree on disk holding two rows, the only way in: `Library::open`
    /// reads a shipped `DefaultLibrary` archive and no other constructor takes
    /// items (`library.rs` 223-250). The shape is the one the inventory-edit
    /// gates' own test writes (`inventory_ops_drive.rs` 5026-5104): a control file
    /// naming two included files, the row's folder declared as a folder section
    /// because `read_items` refuses a row whose folder the tree does not declare
    /// (`library.rs` 378), and the folder's parent the library's own root, which
    /// `open` pre-declares and which the pin's folder file also names.
    ///
    /// The first row is the pin's own **Welcome notecard**, written with the pin's
    /// keys and the pin's values — `NotecardsLibraryItems.xml` 13-22 at Pin10
    /// `7dbaf74dd6`, its folder from `NotecardsLibraryFolders.xml` 11-16 — and the
    /// tree is those two files' rows and nothing added. Each section carries the
    /// row's own name, which is what the pin's files do and what the reader
    /// requires: a repeated section name keeps the first section, because Nini adds
    /// the config before it reads the keys, so a second row sharing a name merges
    /// into the first and its keys land on a discarded object while still being
    /// validated (`library.rs` 950-953). The Welcome row carries no
    /// `currentPermissions` and no `basePermissions` key, exactly as the pin's
    /// does, so its two masks come back as the reader's defaults and the case
    /// below witnesses those defaults against the pin's file rather than against a
    /// figure this file wrote.
    ///
    /// The second row sits under [`ITEM`], the id the inventory mock serves, and
    /// carries [`LIBRARY_OF_ITEM`] rather than [`ITEM_ASSET`]: the two stores
    /// disagree about the asset id, so a read that brought back the library's row
    /// for an id the inventory answered would say so by the asset id alone — which
    /// is what makes the order of the two stores observable rather than assumed.
    ///
    /// The returned directory keeps the tree alive for as long as the library
    /// holds it, which is the length of one case.
    fn library_with_the_cards() -> (ferroan_testkit::TempDir, Library) {
        let root = Library::root_only("OpenSim Library").root_id();
        assert_eq!(
            root,
            uuid(LIBRARY_ROOT),
            "the root `open` pre-declares is the parent the pin's own folder file \
             names, so the folder section below hangs off it and the rows under it \
             are read rather than skipped at `library.rs` 378"
        );
        let dir = ferroan_testkit::TempDir::new("ferroan-transfer-library");
        std::fs::write(
            dir.path().join("Libraries.xml"),
            r#"<Nini><Section Name="root"><Key Name="RootVersion" Value="1"/></Section><Section Name="library"><Key Name="foldersFile" Value="folders.xml"/><Key Name="itemsFile" Value="items.xml"/></Section></Nini>"#,
        )
        .unwrap();
        std::fs::write(
            dir.path().join("folders.xml"),
            format!(
                r#"<Nini><Section Name="Notecards Library"><Key Name="folderID" Value="{folder}"/><Key Name="parentFolderID" Value="{root}"/><Key Name="name" Value="Notecards Library"/><Key Name="type" Value="7"/></Section></Nini>"#,
                folder = WELCOME_FOLDER,
                root = LIBRARY_ROOT,
            ),
        )
        .unwrap();
        let welcome = format!(
            r#"<Section Name="Welcome notecard"><Key Name="inventoryID" Value="{item}"/><Key Name="assetID" Value="{asset}"/><Key Name="folderID" Value="{folder}"/><Key Name="description" Value="Welcome"/><Key Name="name" Value="Welcome"/><Key Name="assetType" Value="7"/><Key Name="inventoryType" Value="7"/></Section>"#,
            item = WELCOME_ITEM,
            asset = WELCOME_ASSET,
            folder = WELCOME_FOLDER,
        );
        let second = format!(
            r#"<Section Name="{name}"><Key Name="inventoryID" Value="{id}"/><Key Name="assetID" Value="{asset}"/><Key Name="folderID" Value="{folder}"/><Key Name="description" Value=""/><Key Name="name" Value="{name}"/><Key Name="assetType" Value="{asset_type}"/><Key Name="inventoryType" Value="7"/><Key Name="currentPermissions" Value="{current}"/><Key Name="basePermissions" Value="{base}"/></Section>"#,
            name = ITEM_NAME,
            id = ITEM,
            asset = LIBRARY_OF_ITEM,
            folder = WELCOME_FOLDER,
            asset_type = ITEM_TYPE,
            current = LIBRARY_ROW_CURRENT,
            base = LIBRARY_ROW_BASE,
        );
        std::fs::write(
            dir.path().join("items.xml"),
            format!("<Nini>{welcome}{second}</Nini>"),
        )
        .unwrap();
        let library = Library::open(&dir.path().join("Libraries.xml"), "OpenSim Library")
            .expect("the library tree opens");
        assert_eq!(
            (
                library.item(uuid(WELCOME_ITEM)).map(|row| row.asset_id),
                library.item(ITEM).map(|row| row.asset_id),
                library.item(UNKNOWN).map(|row| row.id),
            ),
            (Some(uuid(WELCOME_ASSET)), Some(LIBRARY_OF_ITEM), None,),
            "both rows are in the tree the reader took, which is what distinct \
             section names buy, and the third id is in neither store"
        );
        let second = library.item(ITEM).expect("the tree holds the second row");
        assert_eq!(
            (
                second.current_permissions,
                second.group_permissions,
                second.asset_type,
            ),
            (LIBRARY_ROW_CURRENT, LIBRARY_ROW_BASE, ITEM_TYPE),
            "permission keys written on a row are read as written, and \
             `basePermissions` lands in `group_permissions` (`library.rs` 383-384 and \
             402-403) — unlike the Welcome row, which leaves both to the defaults"
        );
        (dir, library)
    }

    /// 1349-1352's **hit** (Q939), on the pin's own row: the viewer's inventory
    /// answers null for the Welcome notecard's item id and the library holds it,
    /// so the read comes back with the library's columns and the flag that says
    /// which store answered.
    ///
    /// Every column here is the reader's reading of the pin's file and no other:
    /// the type is the `assetType` 7 the pin writes, the owner is the library's own
    /// uuid and not the row's, `group_id` is nil, and the two masks come back as
    /// the pin's defaults for a row carrying neither permission key — 647168 for
    /// the current mask and **0** for the group one. That is the triple
    /// `fixtures/library/tree.json` records for `place_marker`, whose section at
    /// `AnimationsLibrary/AnimationsLibraryItems.xml` 13-21 is shaped exactly like
    /// the Welcome row: no permission keys at all.
    ///
    /// A zero group mask is why the flag exists. The pin's view gates answer a
    /// library row "Implicitly readable" at `PermissionsModule.cs` 2096-2102 and
    /// 2187-2193 without reading any mask, and the frame's gate here admits the row
    /// on `library` for the same reason; the masks are witnessed only as columns
    /// that came back as the archive left them.
    #[tokio::test]
    async fn the_pins_welcome_notecard_row_answers_the_inventory_miss() {
        let (base, recorded) = mock_services(ItemAnswer::Empty, AssetAnswer::Missing).await;
        let (_assets, inventory) = clients(&base);
        let (_dir, library) = library_with_the_cards();
        let welcome = uuid(WELCOME_ITEM);

        let fetched = fetch_item(&inventory, &library, AGENT, welcome).await;

        assert_eq!(
            fetched,
            Some(TransferItem {
                asset_type: ASSET_TYPE_NOTECARD,
                asset_id: uuid(WELCOME_ASSET),
                owner_id: library.owner(),
                current_permissions: LIBRARY_PERMISSIONS,
                group_id: Uuid::nil(),
                group_permissions: LIBRARY_GROUP_PERMISSIONS,
                library: true,
            }),
            "the pin's row as the reader took it — including the group mask the pin \
             defaults to zero — and the flag that says which store answered"
        );
        assert_eq!(
            library.owner(),
            uuid(LIBRARY_OWNER),
            "the owner uuid the pin's archive stamps every row with, and the one the \
             read hands on as the item's owner"
        );
        assert_eq!(
            recorded.bodies(),
            [format!("METHOD=GETITEM&ID={welcome}&PRINCIPAL={AGENT}")],
            "the inventory was asked first, at 1345, and the library is what answered \
             after it"
        );
    }

    /// The two stores are searched in the pin's order, and 1347's `is null` test
    /// is what admits the fallback: an id the user inventory **does** hold is the
    /// viewer's row even when a library holds one under the same id, which it
    /// does here, under [`LIBRARY_OF_ITEM`] rather than [`ITEM_ASSET`].
    #[tokio::test]
    async fn an_inventory_hit_is_not_a_library_row() {
        let (base, _recorded) = mock_services(ItemAnswer::Served, AssetAnswer::Missing).await;
        let (_assets, inventory) = clients(&base);
        let (_dir, library) = library_with_the_cards();

        let fetched = fetch_item(&inventory, &library, AGENT, ITEM).await;

        assert_eq!(
            fetched,
            Some(TransferItem {
                asset_type: ITEM_TYPE,
                asset_id: ITEM_ASSET,
                owner_id: ITEM_OWNER,
                current_permissions: ITEM_CURRENT,
                group_id: ITEM_GROUP,
                group_permissions: ITEM_GROUP_PERMISSIONS,
                library: false,
            }),
            "1345 answered, so the fallback at 1349 never ran and the row is the \
             viewer's own: the asset id is the inventory's and not the library's"
        );
    }

    /// Neither store holds the id: 1354-1355's `return false`, which is the
    /// frame's 1347-1356 silence. The library is loaded and holds two rows here,
    /// so this is a miss in the library and not an absent one, and the two are
    /// the same answer to 1354.
    #[tokio::test]
    async fn an_id_neither_store_holds_is_no_item() {
        let (base, _recorded) = mock_services(ItemAnswer::Empty, AssetAnswer::Missing).await;
        let (_assets, inventory) = clients(&base);
        let (_dir, library) = library_with_the_cards();

        assert_eq!(
            fetch_item(&inventory, &library, AGENT, UNKNOWN).await,
            None,
            "an id the user inventory does not know and the library does not hold is \
             the null 1354-1355 returns false on, and the frame answers it with silence"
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
        let worker = spawn(
            Arc::clone(&frame),
            inbox,
            assets,
            inventory,
            Library::absent(),
        );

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

    /// The pin [`docs/REFERENCES.md`](../../../docs/REFERENCES.md) names, which
    /// the recording below was made at and which the assertion at the foot of
    /// this row holds.
    const PIN10: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

    /// The recording's own structs, narrowed to the two rows this file drives.
    /// [`asset_transfer_replay.rs`](../../ferroan-scene/src/frame/tests/asset_transfer_replay.rs)
    /// reads the same file with wider structs for all fifteen cases; these carry
    /// what a source-2 answer and a source-3 answer each need and nothing else.
    #[derive(serde::Deserialize)]
    struct XferFixture {
        revision: String,
        transfer_cases: Vec<XferCase>,
    }

    #[derive(serde::Deserialize)]
    struct XferCase {
        name: String,
        setup: XferSetup,
        steps: Vec<XferStep>,
    }

    #[derive(serde::Deserialize)]
    struct XferSetup {
        agent: String,
        transfer_id: String,
        channel_type: i32,
        /// The asset the world holds, `None` on the cases that name an id nothing
        /// stored and on the estate covenant's, which names a `Texture` and a nil
        /// id and so carries an asset the recording does not describe.
        asset: Option<XferAsset>,
        /// The one item of the viewer's own inventory the world holds, `None` on
        /// the cases that read an asset directly and never ask for an item.
        agent_item: Option<XferAgentItem>,
    }

    /// The recorded item's own columns. The oracle's scene serves it through the
    /// pin's inventory service, so these are the figures `GetItem` (1345) brought
    /// back and not ones the recording's author chose.
    #[derive(serde::Deserialize)]
    struct XferAgentItem {
        item_id: String,
        asset_id: String,
        asset_type: i32,
        owner: String,
        current_permissions: u32,
        group_id: String,
    }

    #[derive(serde::Deserialize)]
    struct XferAsset {
        asset_id: String,
        /// The recording spells the asset type `type`, the C# property name
        /// `SendAsset` writes at parameter offset 16 (3749).
        #[serde(rename = "type")]
        asset_type: i8,
        bytes: usize,
    }

    #[derive(serde::Deserialize)]
    struct XferStep {
        op: String,
        /// Only a request step carries this and the two below; the recording's
        /// one abort step carries a transfer id and a channel type instead, so
        /// the fixture is read whole and every field is optional but the op and
        /// the answers.
        source_type: Option<i32>,
        /// The whole ninety-six-byte parameter block.
        params: Option<String>,
        /// The three ids 10225-10227 reads out of that block, at offsets 48, 64
        /// and 80: the task, the item and the asset the viewer named. A request
        /// step carries all three and the abort step carries neither, so they are
        /// optional like the rest.
        task_id: Option<String>,
        item_id: Option<String>,
        request_id: Option<String>,
        /// OpenMetaverse's own `ToBytes()` pushed through the pin's `ZeroEncode`
        /// (LLUDPServer.cs 711-750), so decoding it is the viewer's side of the
        /// recording and not a transcription of it.
        request: Option<String>,
        sent: Vec<XferSent>,
    }

    /// One answer the pin's outbox held. Every field is optional because the
    /// fixture is read whole and its fifteen cases answer four different kinds.
    #[derive(serde::Deserialize)]
    struct XferSent {
        kind: String,
        message: i32,
        transfer_id: Option<String>,
        channel_type: Option<i32>,
        target_type: Option<i32>,
        status: Option<i32>,
        size: Option<i32>,
        params: Option<String>,
        params_len: Option<i32>,
        packet: Option<i32>,
        data: Option<String>,
    }

    /// A recording's hex, which is lower-case and even-length.
    fn hex(text: &str) -> Vec<u8> {
        assert!(
            text.len().is_multiple_of(2),
            "the recording's hex is even-length: {text}"
        );
        (0..text.len() / 2)
            .map(|index| {
                u8::from_str_radix(&text[index * 2..index * 2 + 2], 16)
                    .unwrap_or_else(|_| panic!("the recording's hex is base 16: {text}"))
            })
            .collect()
    }

    /// Bytes as the recording spells them.
    fn unhex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    /// A uuid as the recording spells it. The fixture carries the hyphenated
    /// form in `setup` and the bare one in `sent`, because `sent` is read off the
    /// packet's own serialisation and the wire has no hyphens; comparing bytes
    /// rather than strings keeps the two from being mistaken for one another.
    fn unuuid(id: &Uuid) -> String {
        unhex(id.as_bytes())
    }

    /// Attach a viewer so the frame's delivery door is observable: the attach
    /// registers the viewer in the scene's registry and `Scene.send` checks
    /// nothing but that registry, so an answer rides with no presence behind it
    /// (`attachment_save.rs`'s helper, which `buy_drive.rs`'s tests copy too).
    async fn attach(frame: &TerrainFrame, agent: Uuid) -> Arc<ViewerFeed> {
        let feed = frame.new_feed();
        let link = ViewerLink {
            feed: Arc::clone(&feed),
            seeds_sent: Arc::new(AtomicBool::new(false)),
            circuit_open: Arc::new(AtomicBool::new(true)),
            look: Arc::new(AvatarLook {
                outfit: Default::default(),
                first_name: "Wearer".to_owned(),
                last_name: "Notecard".to_owned(),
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
        feed
    }

    /// The transfer answers on the wearer's feed, read once the header has
    /// arrived and the feed has gone quiet.
    ///
    /// The frame delivers on its own thread, so the await of the request is not
    /// the delivery, and `take_avatar_packets` removes what it hands over — so
    /// every poll's packets are kept and the predicate reads their union
    /// (`attachment_save.rs`'s note). The quiet period is what says the run is
    /// over: one answer is a header and its chunks, so once the header is in and
    /// nothing more follows for [`QUIET`], the comparison below reads a finished
    /// sequence rather than a half one, and a region that answers with fewer
    /// chunks fails on the comparison and names the figure rather than timing
    /// out. Anything else on the feed — the attach's seeds among them — is left
    /// out, because this row compares the answer and not the session.
    async fn transfer_answer(feed: &ViewerFeed) -> Vec<AvatarPacket> {
        const QUIET: Duration = Duration::from_millis(300);
        let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
        let mut arrived: Vec<AvatarPacket> = Vec::new();
        let mut header_at: Option<tokio::time::Instant> = None;
        loop {
            for packet in feed.take_avatar_packets(usize::MAX) {
                match packet {
                    AvatarPacket::TransferInfo(_) => {
                        header_at = Some(tokio::time::Instant::now());
                        arrived.push(packet);
                    }
                    AvatarPacket::TransferPacket(_) => arrived.push(packet),
                    _ => {}
                }
            }
            if let Some(heard) = header_at
                && tokio::time::Instant::now() - heard >= QUIET
            {
                return arrived;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "no complete transfer answer reached the wearer in 20 s: {} packet(s) arrived, \
                 the header {}",
                arrived.len(),
                if header_at.is_some() {
                    "arrived and the feed never went quiet"
                } else {
                    "never arrived"
                },
            );
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }

    /// A recorded viewer request into a running local region, and the pin's own
    /// answer back out of it, compared field by field.
    ///
    /// The twelve rows above post a job to a channel this file owns and the
    /// scene's twenty-four drive `TerrainFrame::transfer_request` against a feed
    /// it reads; neither reaches the line between them, the worker's
    /// `frame.transfer_fetched(job, fetch)` below, without which an admitted job
    /// is queued, fetched and dropped and the viewer waits forever. Both can
    /// pass with that line disconnected. So this row posts the pin's own (153)
    /// through `TerrainFrame::transfer_request` — the door the circuit's arm
    /// reaches — with the bytes the recording carries on the wire, and reads the
    /// (154) and its chunks back off the wearer's feed against what
    /// `TestLLUDPServer` recorded at Pin10 for the same request.
    ///
    /// The case is `transfer_asset_plain`, source `Asset` (2): the one recorded
    /// source `HandleTransferRequest` runs with no permission gate at all
    /// (10198), so reproducing it needs no part staged, no permissions module
    /// subscribed and no inventory read. The mock beside it serves both services
    /// and both URIs, as a region's startup requires, and the row asserts the
    /// inventory endpoint was never asked — which is the pin's behaviour on this
    /// source and not an omission here. The item road is the twelve above and
    /// the scene's twenty-four.
    ///
    /// The category is not read. It is the circuit's figure and not the frame's,
    /// and [`xfer-transfer`](../../../docs/testing/oracles/xfer-transfer.md)
    /// records all four of these answers at `ThrottleOutPacketType.Asset` (6),
    /// which is what the circuit's asset bucket spends for them.
    #[tokio::test]
    async fn a_running_region_serves_a_recorded_request_with_the_pins_own_answer() {
        let fixture: XferFixture =
            serde_json::from_str(include_str!("../../../fixtures/xfer/observations.json"))
                .expect("the xfer fixture parses");
        assert_eq!(
            fixture.revision, PIN10,
            "the recording is from the pin docs/REFERENCES.md names"
        );
        let case = fixture
            .transfer_cases
            .iter()
            .find(|case| case.name == "transfer_asset_plain")
            .expect("the recording carries transfer_asset_plain");
        assert_eq!(
            case.steps.len(),
            1,
            "the case is one request and its own answer"
        );
        let step = &case.steps[0];
        assert_eq!(step.op, "transfer_request");

        // The request off the wire and not off the setup block, so the four
        // fields below are the ones a viewer sent and not the ones this file
        // wrote into a struct.
        let wire = step
            .request
            .as_deref()
            .expect("a request step carries its datagram");
        let packet =
            ferroan_protocol::parse_packet(&hex(wire)).expect("the recorded datagram parses");
        assert_eq!(
            packet.id,
            ferroan_protocol::MsgId::Low(153),
            "the recording's request is a `TransferRequest`"
        );
        let request = packet
            .decode::<ferroan_protocol::msgs::TransferRequest>()
            .expect("the body is a (153)")
            .transfer_info;
        assert_eq!(request.transfer_id, uuid(&case.setup.transfer_id));
        assert_eq!(request.channel_type, case.setup.channel_type);
        assert_eq!(
            request.source_type,
            step.source_type.expect("a request step carries its source")
        );
        assert_eq!(
            request.params,
            hex(step
                .params
                .as_deref()
                .expect("a request step carries its block")),
            "the ninety-six bytes the step carries and the ones the packet decodes to are one \
             block, and it is the block 10225-10227 reads three ids out of"
        );

        // The asset the pin stored and `LocalAssetServiceConnector.Get` read
        // back: the recording's own id and type, and its own bytes, which are
        // the three chunks' payloads concatenated.
        let asset = case
            .setup
            .asset
            .as_ref()
            .expect("the case's world holds an asset");
        let recorded_chunks: Vec<&XferSent> = step
            .sent
            .iter()
            .filter(|sent| sent.kind == "transfer_packet")
            .collect();
        assert!(
            !recorded_chunks.is_empty(),
            "the answer carries chunks to compare"
        );
        let body: Vec<u8> = recorded_chunks
            .iter()
            .flat_map(|chunk| hex(chunk.data.as_deref().expect("a chunk carries its payload")))
            .collect();
        assert_eq!(
            body.len(),
            asset.bytes,
            "the chunks' payloads are the whole asset and not a piece of it"
        );
        // Source 2 reads one service, so this row serves the asset only: the
        // item column stays `None` and the inventory route is never called, which
        // the row's own read assertions below check.
        let served = Served {
            item: None,
            asset: Some(ServedAsset {
                id: uuid(&asset.asset_id),
                type_code: asset.asset_type,
                data: body,
            }),
        };

        let (base, recorded) =
            mock_services_with(ItemAnswer::Served, AssetAnswer::Served, Some(served)).await;
        let (assets, inventory) = clients(&base);
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let agent = uuid(&case.setup.agent);
        let feed = attach(&frame, agent).await;
        let inbox = frame
            .transfer_inbox()
            .expect("the frame hands the region's worker its inbox");
        let _worker = spawn(
            Arc::clone(&frame),
            inbox,
            assets,
            inventory,
            Library::absent(),
        );

        frame
            .transfer_request(
                agent,
                request.transfer_id,
                request.channel_type,
                request.source_type,
                request.params.clone(),
            )
            .expect("the frame admits a request from an attached viewer");

        let answer = transfer_answer(&feed).await;
        assert_recorded_answer(
            &answer,
            step,
            "the header's parameters are the asset id and its type the pin wrote at 3747 and 3749",
        );

        // The two reads the region made, and the one it did not.
        assert_eq!(
            recorded.paths(),
            [format!("/assets/{}", asset.asset_id)],
            "the worker asked the asset service for the id `MakeAssetRequest` picked (13306)"
        );
        assert_eq!(
            recorded.bodies(),
            Vec::<String>::new(),
            "source 2 runs no gate at 10198, so the inventory service is served and never asked"
        );
        assert_eq!(
            recorded.order(),
            [format!("asset {}", asset.asset_id)],
            "one read and no other: source 2 runs no gate at 10198, so no item job is \
             ever posted"
        );
    }

    /// What the running region delivered, against what the pin's own outbox held
    /// for the same request: the one (154) header field by field, then every
    /// (17) chunk in the pin's order.
    ///
    /// Both recorded rows at the foot of this file drive it, because the answer
    /// has the same shape on either road and what separates them is the two
    /// reads, which each row asserts for itself. `params_note` names the one
    /// figure the two roads fill differently: source `Asset` writes the asset it
    /// fetched and its type at 3747 and 3749, and source `SimInventoryItem`
    /// copies the viewer's own block, which 13353-13362 leaves alone for that
    /// source.
    fn assert_recorded_answer(answer: &[AvatarPacket], step: &XferStep, params_note: &str) {
        let recorded_header = step
            .sent
            .iter()
            .find(|sent| sent.kind == "transfer_info")
            .expect("the recording's answer opens with a (154)");
        assert_eq!(
            recorded_header.message, 154,
            "the recording's header is a (154), the message number its own wire id `ffff009a` \
             reads as"
        );
        let recorded_chunks: Vec<&XferSent> = step
            .sent
            .iter()
            .filter(|sent| sent.kind == "transfer_packet")
            .collect();
        assert!(
            !recorded_chunks.is_empty(),
            "the answer carries chunks to compare"
        );

        let headers: Vec<&ferroan_protocol::msgs::TransferInfo> = answer
            .iter()
            .filter_map(|packet| match packet {
                AvatarPacket::TransferInfo(info) => Some(&**info),
                _ => None,
            })
            .collect();
        let chunks: Vec<&ferroan_protocol::msgs::TransferPacket> = answer
            .iter()
            .filter_map(|packet| match packet {
                AvatarPacket::TransferPacket(chunk) => Some(&**chunk),
                _ => None,
            })
            .collect();

        assert_eq!(
            headers.len(),
            1,
            "the pin's answer is one (154) and the recording holds one"
        );
        let header = &headers[0].transfer_info;
        assert_eq!(
            unuuid(&header.transfer_id),
            recorded_header
                .transfer_id
                .as_deref()
                .expect("a transfer id"),
            "the header names the transfer the viewer asked for"
        );
        assert_eq!(
            header.channel_type,
            recorded_header.channel_type.expect("a channel type")
        );
        assert_eq!(
            header.target_type,
            recorded_header.target_type.expect("a target type")
        );
        assert_eq!(header.status, recorded_header.status.expect("a status"));
        assert_eq!(header.size, recorded_header.size.expect("a size"));
        assert_eq!(
            header.params.len(),
            recorded_header.params_len.expect("a parameter length") as usize,
            "the header's parameter block is the length the recording's own body check counted"
        );
        assert_eq!(
            unhex(&header.params),
            recorded_header
                .params
                .as_deref()
                .expect("a parameter block"),
            "{}",
            params_note,
        );

        // The chunks, in order and whole.
        assert_eq!(
            chunks.len(),
            recorded_chunks.len(),
            "the recording cut the asset into {} chunk(s) and the region cut it into another \
             number",
            recorded_chunks.len()
        );
        for (index, (got, expected)) in chunks.iter().zip(recorded_chunks.iter()).enumerate() {
            let got = &got.transfer_data;
            assert_eq!(
                unuuid(&got.transfer_id),
                expected.transfer_id.as_deref().expect("a transfer id"),
                "chunk {index} names the same transfer as the header"
            );
            assert_eq!(
                got.channel_type,
                expected.channel_type.expect("a channel type")
            );
            assert_eq!(
                got.packet,
                expected.packet.expect("a packet number"),
                "chunk {index} is the pin's own position in the run"
            );
            assert_eq!(
                got.status,
                expected.status.expect("a status"),
                "chunk {index}'s status is 0 while more come and 1 on the last (3793-3800)"
            );
            assert_eq!(
                expected.message, 17,
                "chunk {index} is a (17), the message number the pin's single-byte high id `11` \
                 reads as"
            );
            let want = hex(expected.data.as_deref().expect("a payload"));
            assert_eq!(
                got.data.len(),
                want.len(),
                "chunk {index} carries the length the recording cut it to"
            );
            assert_eq!(
                unhex(&got.data),
                expected.data.as_deref().expect("a payload"),
                "chunk {index} carries the pin's own bytes and not a re-cut of them"
            );
        }
    }

    /// A recorded viewer request for an item in the viewer's own inventory, into a
    /// running local region, and the pin's own answer back out of it.
    ///
    /// This is the row the review asked for, and the second of the two recorded
    /// ones. The row above drives source `Asset` (2), which runs no gate at 10198
    /// and reads one service; this drives source `SimInventoryItem` (3) with a
    /// **nil** task id, the road 10315-10327 takes, and it is the only row in this
    /// file that reaches the worker's inventory read *through the frame*. The
    /// twelve rows above post a [`TransferJob::Item`] to the inbox by hand and the
    /// scene's replay tests answer one from a rig, so neither can see the line at
    /// 158 that hands a fetched job to `frame.transfer_fetched`: discard the
    /// answer of every item job and a viewer opening a notecard never receives its
    /// contents while every other row in this file still passes, the source-2 row
    /// having never posted an item job.
    ///
    /// The frame runs the gate because a region started by
    /// [`TerrainFrame::start_without_map`] is in `PermissionMode::Enforce`
    /// (`scene_open.rs` 522), which is 10200's answer when no permissions module
    /// is subscribed and the mode `StaffPermissions::read` defaults to. The item
    /// the mock serves is the recording's own and holds the asset id 1379-1386
    /// compares the packet's against, so the gate admits and 10330 posts the
    /// second job for the asset the item named.
    ///
    /// The two reads are asserted in the order they were taken, because the order
    /// is the whole of the difference between this road and the one above: the
    /// asset read is posted only on the item answer's arrival, so an asset read
    /// with no item read before it is a region that skipped the gate.
    #[tokio::test]
    async fn a_running_region_serves_a_recorded_inventory_item_with_the_pins_own_answer() {
        let fixture: XferFixture =
            serde_json::from_str(include_str!("../../../fixtures/xfer/observations.json"))
                .expect("the xfer fixture parses");
        assert_eq!(
            fixture.revision, PIN10,
            "the recording is from the pin docs/REFERENCES.md names"
        );
        let case = fixture
            .transfer_cases
            .iter()
            .find(|case| case.name == "transfer_agent_item")
            .expect("the recording carries transfer_agent_item");
        assert_eq!(
            case.steps.len(),
            1,
            "the case is one request and its own answer"
        );
        let step = &case.steps[0];
        assert_eq!(step.op, "transfer_request");

        // The request off the wire and not off the setup block, so the figures
        // below are the ones a viewer sent and not the ones this file wrote into a
        // struct.
        let wire = step
            .request
            .as_deref()
            .expect("a request step carries its datagram");
        let packet =
            ferroan_protocol::parse_packet(&hex(wire)).expect("the recorded datagram parses");
        assert_eq!(
            packet.id,
            ferroan_protocol::MsgId::Low(153),
            "the recording's request is a `TransferRequest`"
        );
        let request = packet
            .decode::<ferroan_protocol::msgs::TransferRequest>()
            .expect("the body is a (153)")
            .transfer_info;
        assert_eq!(request.transfer_id, uuid(&case.setup.transfer_id));
        assert_eq!(request.channel_type, case.setup.channel_type);
        assert_eq!(
            request.source_type,
            step.source_type.expect("a request step carries its source")
        );
        let params = request.params.clone();
        assert_eq!(
            params,
            hex(step
                .params
                .as_deref()
                .expect("a request step carries its block")),
            "the ninety-six bytes the step carries and the ones the packet decodes to are one \
             block"
        );

        // The three ids 10225-10227 reads out of that block, against the step's
        // own three figures and against the offsets the frame reads them at. The
        // task id being zero is what sends the case down 10315 and not down the
        // prim road at 10237, where the item would be read out of a part instead.
        assert_eq!(
            params.len(),
            96,
            "the block is the frame's own ninety-six bytes"
        );
        let task_id = uuid(
            step.task_id
                .as_deref()
                .expect("a request step names its task id"),
        );
        assert_eq!(
            uuid_at(&params, PARAMS_TASK),
            task_id,
            "offset 48 is the task id"
        );
        assert!(task_id.is_nil(), "a nil task id is what takes 10315's road");
        assert_eq!(
            uuid_at(&params, PARAMS_ITEM),
            uuid(
                step.item_id
                    .as_deref()
                    .expect("a request step names its item id")
            ),
            "offset 64 is the item the viewer named"
        );
        assert_eq!(
            uuid_at(&params, PARAMS_REQUEST),
            uuid(
                step.request_id
                    .as_deref()
                    .expect("a request step names its request id")
            ),
            "offset 80 is the asset the viewer named"
        );

        // The item and the asset the world holds, each the recording's own.
        let item = case
            .setup
            .agent_item
            .as_ref()
            .expect("the case's world holds an item of the viewer's own");
        let asset = case
            .setup
            .asset
            .as_ref()
            .expect("the case's world holds an asset");
        let served_item = ServedItem {
            id: uuid(&item.item_id),
            asset_id: uuid(&item.asset_id),
            asset_type: item.asset_type,
            owner: uuid(&item.owner),
            current_permissions: item.current_permissions,
            group_id: uuid(&item.group_id),
            // The recording names no group column on the viewer's own item and the
            // item's group is nil, so no branch reads this mask: the same reading
            // `asset_transfer_replay.rs` 612-617 takes for the same case.
            group_permissions: 0,
        };
        assert_eq!(served_item.id, uuid_at(&params, PARAMS_ITEM));
        assert_eq!(
            served_item.asset_id,
            uuid_at(&params, PARAMS_REQUEST),
            "the item holds the asset the request named, which is what 1379-1386 \
             compares and what makes the gate admit"
        );
        assert_eq!(
            served_item.asset_type, ASSET_TYPE_NOTECARD,
            "a notecard, so the gate takes 1370's arm and reads `CanViewNotecard`"
        );
        assert_eq!(served_item.owner, uuid(&case.setup.agent));

        // The asset's bytes are the recording's chunks concatenated, and the
        // answer's header names this id and this type.
        let recorded_chunks: Vec<&XferSent> = step
            .sent
            .iter()
            .filter(|sent| sent.kind == "transfer_packet")
            .collect();
        assert_eq!(
            recorded_chunks.len(),
            2,
            "the recording cut 900 bytes at `MaxTransferBytesPerPacket` into 600 and 300"
        );
        let body: Vec<u8> = recorded_chunks
            .iter()
            .flat_map(|chunk| hex(chunk.data.as_deref().expect("a chunk carries its payload")))
            .collect();
        assert_eq!(
            body.len(),
            asset.bytes,
            "the chunks' payloads are the whole asset and not a piece of it"
        );
        let served = Served {
            item: Some(served_item),
            asset: Some(ServedAsset {
                id: uuid(&asset.asset_id),
                type_code: asset.asset_type,
                data: body,
            }),
        };

        let (base, recorded) =
            mock_services_with(ItemAnswer::Served, AssetAnswer::Served, Some(served)).await;
        let (assets, inventory) = clients(&base);
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let agent = uuid(&case.setup.agent);
        let feed = attach(&frame, agent).await;
        let inbox = frame
            .transfer_inbox()
            .expect("the frame hands the region's worker its inbox");
        let _worker = spawn(
            Arc::clone(&frame),
            inbox,
            assets,
            inventory,
            Library::absent(),
        );

        frame
            .transfer_request(
                agent,
                request.transfer_id,
                request.channel_type,
                request.source_type,
                request.params.clone(),
            )
            .expect("the frame admits a request from an attached viewer");

        let answer = transfer_answer(&feed).await;
        assert_recorded_answer(
            &answer,
            step,
            "the header's parameters are the viewer's own block copied back, which \
             13353-13362 leaves alone for `SimInventoryItem`",
        );

        // The two reads the region made, in the order it made them.
        let bodies = recorded.bodies();
        assert_eq!(
            bodies.len(),
            1,
            "the worker read the item once, at 1345, and the library fallback at \
             1349-1352 ran on nothing because that read answered"
        );
        assert_eq!(
            method_of(&bodies[0]),
            "METHOD=GETITEM",
            "the read is the pin's own `GetItem` and not another verb of the same service"
        );
        assert!(
            bodies[0].contains(&item.item_id),
            "the body named the item the packet asked for: {}",
            bodies[0]
        );
        assert!(
            bodies[0].contains(&case.setup.agent),
            "and asked it under the viewer the packet arrived from: {}",
            bodies[0]
        );
        assert_eq!(
            recorded.paths(),
            [format!("/assets/{}", asset.asset_id)],
            "the worker then asked the asset service for the id the item's own row \
             named (13306-13307)"
        );
        assert_eq!(
            recorded.order(),
            vec![
                "METHOD=GETITEM".to_owned(),
                format!("asset {}", asset.asset_id)
            ],
            "the item first and the asset after it: the asset job is posted on the \
             item answer's arrival, so an asset read with no item read before it is \
             a region that skipped the gate"
        );
    }
}
