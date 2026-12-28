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
//     (MoveInventoryItem 1685-1700 — the one MoveItems call 1691, the warning
//      its bool is spent on 1692, and the per-block GetItem loop 1694-1699
//      with the null skip 1696-1698 this worker runs)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (HandleMoveInventoryItem 10525-10545, which raises the event the scene's
//      method answers, and SendBulkUpdateInventory 2843-2853 with
//      SendBulkUpdateInventoryItem 2855-2859, the element give_copy carries)
//   Source/OpenSim.Services.Connectors/Inventory/XInventoryServicesConnector.cs
//     (MoveItems 487-514 and GetItem 536-561 — the two calls, the two parallel
//      lists MoveItems sends, and the null an outage answers with)
//   Source/OpenSim.Region.ClientStack.LindenCaps/EventQueue/EventQueueGetHandlers.cs
//     (SendBulkUpdateInventoryItem 466-516, the element's twenty fields)
//   Source/OpenSim.Framework/InventoryItemBase.cs
//     (the SaleType field 345, a byte the element narrows)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's inventory-operations worker for the viewer's own inventory
//! moves (Q854, P5.101): one task drains the queue the frame's
//! [`TerrainFrame::inventory_move_items`] admits, because the frame thread does
//! no I/O (D39) and a move is two service calls per block.
//!
//! The order and the calls are `Scene.MoveInventoryItem`
//! (`Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs` 1685-1700 at
//! Pin10 `7dbaf74dd6`), which `Scene.SubscribeToClientInventoryEvents`
//! (`Source/OpenSim.Region.Framework/Scenes/Scene.cs` 3670-3690) subscribed for
//! `OnMoveInventoryItem` and which
//! `LLClientView.HandleMoveInventoryItem`
//! (`Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs` 10525-10545)
//! raises from the packet: one `MoveItems` call for the whole list, then one
//! `GetItem` read-back per block in packet order, and one
//! `SendBulkUpdateInventory` for every row that came back. The read-back's
//! element is the frame's (`ferroan_scene::inventory_transfer::
//! bulk_update_element`, recorded from
//! `Source/OpenSim.Region.ClientStack.LindenCaps/EventQueue/EventQueueGetHandlers.cs`
//! 466-516) and its queueing is the frame's (`TerrainFrame::move_items_done`),
//! as the give and the IAR walk already do; this worker holds the two service
//! calls and the order the pin makes them in.
//!
//! Two things the pin does and this worker does not copy, both recorded in
//! [docs/found/Q854.md](../../../docs/found/Q854.md):
//!
//! * The name the packet carries never reaches the service. The handler builds
//!   each `InventoryItemBase` with `Name = Util.FieldToString(datablock.NewName)`
//!   (10538), but `XInventoryServicesConnector.MoveItems`
//!   (`Source/OpenSim.Services.Connectors/Inventory/XInventoryServicesConnector.cs`
//!   487-514) reads only `item.ID` and `item.Folder` off it and sends two
//!   parallel id and folder lists, so a viewer that renames an item by moving
//!   it does not rename it at the pin either. [`InventoryClient::move_items`]
//!   takes the same two lists and this worker fills them the same way; the name
//!   is decoded, carried on the job and dropped at the service call, as it is
//!   at the pin's.
//! * A packet with no blocks makes no call. The pin's handler raises the event
//!   with an empty list and `MoveItems` still runs, sending a `MOVEITEMS`
//!   request with no ids at all, which can move nothing and answers whatever
//!   the service answers an idless request; the warning at 1692 is the only
//!   observable. Ferroan skips the call, so the store and the mover see the
//!   same nothing and one request and one warning line fewer are spent.
//!
//! A refusal the service answers with an error is the pin's warning, not the
//! pin's throw: the connector's `MoveItems` does not catch, so a transport
//! failure reaches the packet handler as an exception and the read-backs never
//! run, while Ferroan's client answers `Err` and this worker logs and goes on
//! to the read-backs, which report what the service holds. That divergence is
//! `docs/found/Q665.md`'s, on the same call, and this worker does not repeat
//! it silently: the log line names the item and the error.

use std::sync::Arc;

use ferroan_scene::TerrainFrame;
use ferroan_scene::inventory_ops::{MoveJob, MoveUpdates};
use ferroan_scene::inventory_transfer::GiveCopy;
use uuid::Uuid;

use crate::inventory::{InvItem, InventoryClient};

/// Spawn the one inventory-operations worker. The inbox comes from
/// [`TerrainFrame::inventory_op_inbox`]. Shutdown aborts the task, as it aborts
/// the response worker: a move in flight is abandoned the way the pin's packet
/// handler thread dies with the process.
pub fn spawn(
    frame: Arc<TerrainFrame>,
    inbox: tokio::sync::mpsc::Receiver<MoveJob>,
    inventory: InventoryClient,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        run(frame, inbox, inventory).await;
    })
}

async fn run(
    frame: Arc<TerrainFrame>,
    mut inbox: tokio::sync::mpsc::Receiver<MoveJob>,
    inventory: InventoryClient,
) {
    while let Some(job) = inbox.recv().await {
        move_job(job, &frame, &inventory).await;
    }
}

/// One admitted move: the service half, then the answer posted back. The worker
/// does not wait, as [`response_drive`] does not.
async fn move_job(job: MoveJob, frame: &TerrainFrame, inventory: &InventoryClient) {
    let updates = perform_move(&job, inventory).await;
    let actor = job.actor;
    if let Err(error) = frame.move_items_done(job, updates) {
        tracing::error!(
            "ferroan-region: the move answer for {} was not posted: {error}; the rows the service holds are not on the mover's viewer",
            actor
        );
    }
}

/// The service half of one move: the `MoveItems` call, then the read-backs, in
/// the order and with the calls `Scene.MoveInventoryItem`
/// (`Scene.Inventory.cs` 1685-1700) makes them. Split from [`move_job`] the way
/// [`response_drive`]'s `response_job` splits from `decline`, so a test drives
/// the calls and the rows without a frame.
async fn perform_move(job: &MoveJob, inventory: &InventoryClient) -> MoveUpdates {
    // 1691: `InventoryService.MoveItems(agentId, items)`, one call for the
    // whole list, with the circuit's agent as the principal and not any id the
    // packet carries. The pin discards the answer except for the warning at
    // 1692, and the read-backs run whatever it said.
    let pairs: Vec<(Uuid, Uuid)> = job
        .items
        .iter()
        .map(|item| (item.id, item.folder))
        .collect();
    if !pairs.is_empty() {
        match inventory.move_items(job.actor, &pairs).await {
            // 1691-1692: the pin discards the answer but warns when the
            // service says no, and its read-backs run whatever it said.
            Ok(true) => {}
            Ok(false) => tracing::warn!(
                "ferroan-region: the inventory service refused the move of {} inventory items for {}",
                pairs.len(),
                job.actor
            ),
            Err(error) => tracing::warn!(
                "ferroan-region: the move of {} inventory items for {} failed: {error}; the pin's connector rethrows here and skips the read-backs, so Ferroan's read-backs below report what the service holds instead (docs/found/Q665.md)",
                pairs.len(),
                job.actor
            ),
        }
    }
    // 1694-1699: one `GetItem(agentId, it.ID)` per block, in packet order, and
    // a row that came back is one `SendBulkUpdateInventory`. The connector
    // catches its own request exceptions in `GetItem` (536-561) and answers
    // null, so an outage reads as a missing item and the pin skips that block
    // and sends nothing for it; the `Err` arm below is that null.
    let mut updates: MoveUpdates = Vec::with_capacity(job.items.len());
    for item in &job.items {
        let read = match inventory.get_item(job.actor, item.id).await {
            Ok(read) => read,
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the read-back of item {} for {} failed: {error}; the pin's connector answers null and sends nothing for it",
                    item.id,
                    job.actor
                );
                None
            }
        };
        // 1696-1698: `if (n is not null) remoteClient.SendBulkUpdateInventory(n)`.
        // A block the service has nothing for sends nothing, and the pin logs
        // nothing either, so neither does this.
        if let Some(row) = read {
            updates.push(give_copy(&row));
        }
    }
    updates
}

/// `SendBulkUpdateInventory`'s element over a row read back after the move
/// (`LLClientView.cs` 2843-2859): every field the event's `ItemData` map
/// carries, from the item as the service holds it. [`GiveCopy`] is the shape
/// [`ferroan_scene::inventory_transfer::bulk_update_element`] takes; its name
/// says where that writer was first recorded, not what it may carry.
fn give_copy(item: &InvItem) -> GiveCopy {
    GiveCopy {
        id: item.id,
        owner: item.owner,
        asset_id: item.asset_id,
        name: item.name.clone(),
        description: item.description.clone(),
        asset_type: item.asset_type,
        inv_type: item.inv_type,
        folder: item.folder,
        flags: item.flags,
        creator_id: item.creator_id.clone(),
        creator_data: item.creator_data.clone(),
        base_permissions: item.base_permissions,
        current_permissions: item.current_permissions,
        next_permissions: item.next_permissions,
        everyone_permissions: item.everyone_permissions,
        group_permissions: item.group_permissions,
        group_id: item.group_id,
        group_owned: item.group_owned,
        sale_price: item.sale_price,
        // `InventoryItemBase.SaleType` is a `byte` (`InventoryItemBase.cs` 345)
        // and the client stores it as an `int`, so the event's `SaleType`
        // element narrows it the way the pin's `AddElem` overloads do.
        sale_type: item.sale_type as u8,
        creation_date: item.creation_date,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    use ferroan_scene::inventory_ops::{MoveItem, MoveJob};
    use ferroan_scene::inventory_transfer::GiveCopy;
    use uuid::Uuid;

    use super::{InventoryClient, perform_move};

    /// The rig's mover, `tools/give-oracle/Program.cs` 52: the agent
    /// `Scene.MoveInventoryItem` 1686 reads off `remoteClient.AgentId` and hands
    /// to `MoveItems` and to every read-back. No test takes its actor from here
    /// alone — [`the_principal_is_the_movers_and_never_one_the_packet_named`]
    /// ties this constant to the recording's own `moved` lines.
    const MOVER: &str = "00000000-0000-4000-8000-000000000001";

    fn lock<T>(cell: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
        cell.lock().expect("the mock's cell is not poisoned")
    }

    /// One mock inventory service, over the two calls a move makes: `MOVEITEMS`,
    /// whose answer the pin discards apart from one warning (1691-1692), and
    /// `GETITEM`, whose row becomes one read-back. Every request body is
    /// recorded in order, so the assertion is on the order and on the fields.
    #[derive(Clone)]
    struct MockMove {
        /// The `GETITEM` answers by item id; an id the map lacks answers
        /// `RESULT False`, the null the connector folds a missing item into
        /// (536-561).
        items: Arc<Mutex<HashMap<Uuid, String>>>,
        /// The status `GETITEM` carries: `200` on the served and the missing
        /// roads, and `500` in the test that drives the transport failure the
        /// connector catches and answers null with.
        item_status: Arc<Mutex<u16>>,
        /// What `MOVEITEMS` answers: the pin's fake returns the case's
        /// `moveRefused` inverted, so a refused move answers `False`.
        move_answer: Arc<Mutex<bool>>,
        recorded: Arc<Mutex<Vec<String>>>,
    }

    impl MockMove {
        fn new() -> Self {
            Self {
                items: Arc::new(Mutex::new(HashMap::new())),
                item_status: Arc::new(Mutex::new(200)),
                move_answer: Arc::new(Mutex::new(true)),
                recorded: Arc::new(Mutex::new(Vec::new())),
            }
        }
        /// The request bodies, in order.
        fn bodies(&self) -> Vec<String> {
            lock(&self.recorded).clone()
        }
    }

    async fn mock_service(mock: MockMove) -> InventoryClient {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let inventory = {
            let mock = mock.clone();
            axum::routing::post(move |request: axum::extract::Request| {
                let mock = mock.clone();
                async move {
                    let bytes = axum::body::to_bytes(request.into_body(), 1024 * 1024)
                        .await
                        .unwrap();
                    let body = String::from_utf8_lossy(&bytes).into_owned();
                    lock(&mock.recorded).push(body.clone());
                    let (status, reply) = if body.contains("METHOD=GETITEM") {
                        let status = axum::http::StatusCode::from_u16(*lock(&mock.item_status))
                            .unwrap_or(axum::http::StatusCode::INTERNAL_SERVER_ERROR);
                        let id = form_fields(&body)
                            .iter()
                            .find(|(name, _)| name == "ID")
                            .map(|(_, value)| Uuid::parse_str(value).unwrap())
                            .unwrap_or_else(Uuid::nil);
                        (
                            status,
                            lock(&mock.items)
                                .get(&id)
                                .cloned()
                                .unwrap_or_else(|| result_reply(false)),
                        )
                    } else {
                        // MOVEITEMS and anything else: the answer the pin
                        // discards, which the `move_answer` knob turns into the
                        // refusal the warning at 1692 reads.
                        let status = axum::http::StatusCode::from_u16(200)
                            .unwrap_or(axum::http::StatusCode::INTERNAL_SERVER_ERROR);
                        (status, result_reply(*lock(&mock.move_answer)))
                    };
                    (status, reply)
                }
            })
        };
        let app = axum::Router::new().route("/xinventory", inventory);
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .unwrap();
        InventoryClient::new(&base, http).expect("the mock service has a uri")
    }

    fn result_reply(success: bool) -> String {
        format!(
            "<?xml version=\"1.0\"?><ServerResponse><RESULT>{}</RESULT></ServerResponse>",
            if success { "True" } else { "False" }
        )
    }

    /// The percent-decoded form fields of a posted body. A uuid's hex and
    /// hyphens encode to themselves, so only the list term's brackets are
    /// decoded here — `build_query_string` writes `IDLIST[]=` for each item of
    /// a `Field::List` (`crates/ferroan-http/src/query.rs` 334-348).
    fn form_fields(body: &str) -> Vec<(String, String)> {
        body.split('&')
            .filter_map(|pair| pair.split_once('='))
            .map(|(name, value)| {
                (
                    name.replace("%5B", "[").replace("%5D", "]"),
                    value.to_owned(),
                )
            })
            .collect()
    }

    fn values<'a>(fields: &'a [(String, String)], key: &str) -> Vec<&'a str> {
        fields
            .iter()
            .filter(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
            .collect()
    }

    fn fixture() -> serde_json::Value {
        serde_json::from_str(include_str!("../../../fixtures/give/cases.json"))
            .expect("the give fixture parses")
    }

    /// One recorded move case, by the name the oracle gave it.
    fn recorded_move(name: &str) -> serde_json::Value {
        let fixture = fixture();
        fixture["moves"]
            .as_array()
            .expect("the fixture carries a moves array")
            .iter()
            .find(|case| case["input"]["name"].as_str() == Some(name))
            .cloned()
            .unwrap_or_else(|| panic!("the fixture carries no move case named {name}"))
    }

    fn every_recorded_move() -> Vec<serde_json::Value> {
        fixture()["moves"]
            .as_array()
            .expect("the fixture carries a moves array")
            .clone()
    }

    fn fixture_uuid(text: &str) -> Uuid {
        Uuid::parse_str(text).unwrap_or_else(|error| panic!("the fixture's uuid {text}: {error}"))
    }

    /// The recorded rows one case's service held, in packet order.
    fn recorded_rows(case: &serde_json::Value) -> Vec<serde_json::Value> {
        case["expected"]["bulkUpdates"]
            .as_array()
            .unwrap_or_else(|| panic!("{}: the case carries no rows", name(case)))
            .clone()
    }

    fn name(case: &serde_json::Value) -> String {
        case["input"]["name"]
            .as_str()
            .expect("the case names itself")
            .to_owned()
    }

    /// The agent the recording's `moved` lines name as the principal, or `None`
    /// for a packet that carried no blocks: the pin's fake records one line per
    /// pair, so an empty list leaves no line and no principal to read.
    fn recorded_principal(case: &serde_json::Value) -> Option<Uuid> {
        let line = case["expected"]["moved"]
            .as_array()
            .and_then(|moved| moved.first())
            .and_then(serde_json::Value::as_str)?;
        Some(fixture_uuid(line.split(':').nth(1).unwrap_or_else(|| {
            panic!("{}: a moved line has no principal", name(case))
        })))
    }

    /// The job one recorded packet raised: the blocks in packet order, and the
    /// recording's own principal as the actor, as
    /// `LLClientView.HandleMoveInventoryItem` (10525-10545) and
    /// `Scene.MoveInventoryItem` (1686-1687) make it. A packet with no blocks
    /// leaves no principal in the recording, and the actor is then the rig's own
    /// mover — the agent the circuit holds, and the one every other case's lines
    /// name.
    fn job_from(case: &serde_json::Value) -> MoveJob {
        MoveJob {
            actor: recorded_principal(case).unwrap_or_else(|| fixture_uuid(MOVER)),
            items: case["input"]["items"]
                .as_array()
                .unwrap_or_else(|| panic!("{}: the case carries no blocks", name(case)))
                .iter()
                .map(|block| MoveItem {
                    id: fixture_uuid(block["id"].as_str().expect("a block id")),
                    folder: fixture_uuid(block["folder"].as_str().expect("a block folder")),
                    name: block["name"].as_str().expect("a block name").to_owned(),
                })
                .collect(),
        }
    }

    /// Serve one recorded row to the mock's `GETITEM`, under the keys
    /// `build_item` reads (`crates/ferroan-region/src/inventory.rs` 648-676).
    /// The oracle seeds its store with each block already in the folder the
    /// packet asked for (`tools/give-oracle/Program.cs` 927-929, 951), because
    /// at the pin the service and not the scene writes the move, so the row's
    /// folder is the packet's `FolderID`.
    fn serve_row(mock: &MockMove, row: &serde_json::Value) {
        let text = |key: &str| {
            row[key]
                .as_str()
                .unwrap_or_else(|| panic!("the recorded row's {key} is text"))
                .to_owned()
        };
        let body = format!(
            "<AssetID>{asset}</AssetID><AssetType>{asset_type}</AssetType><BasePermissions>{base}</BasePermissions><CreationDate>{date}</CreationDate><CreatorId>{creator}</CreatorId><CreatorData></CreatorData><CurrentPermissions>{owner_mask}</CurrentPermissions><Description>{description}</Description><EveryOnePermissions>{everyone}</EveryOnePermissions><Flags>{flags}</Flags><Folder>{folder}</Folder><GroupID>{group}</GroupID><GroupOwned>{group_owned}</GroupOwned><GroupPermissions>{group_mask}</GroupPermissions><ID>{id}</ID><InvType>{inv_type}</InvType><Name>{name}</Name><NextPermissions>{next}</NextPermissions><Owner>{owner}</Owner><SalePrice>{sale_price}</SalePrice><SaleType>{sale_type}</SaleType>",
            asset = text("asset_id"),
            asset_type = row["asset_type"].as_i64().unwrap(),
            base = row["base_mask"].as_u64().unwrap(),
            date = row["creation_date"].as_i64().unwrap(),
            creator = text("creator_id"),
            owner_mask = row["owner_mask"].as_u64().unwrap(),
            description = text("description"),
            everyone = row["everyone_mask"].as_u64().unwrap(),
            flags = row["flags"].as_u64().unwrap(),
            folder = text("folder"),
            group = text("group_id"),
            group_owned = if row["group_owned"].as_bool().unwrap() {
                "True"
            } else {
                "False"
            },
            group_mask = row["group_mask"].as_u64().unwrap(),
            id = text("item_id"),
            inv_type = row["inv_type"].as_i64().unwrap(),
            name = text("name"),
            next = row["next_mask"].as_u64().unwrap(),
            owner = text("owner"),
            sale_price = row["sale_price"].as_i64().unwrap(),
            sale_type = row["sale_type"].as_i64().unwrap(),
        );
        lock(&mock.items).insert(
            fixture_uuid(&text("item_id")),
            format!(
                r#"<?xml version="1.0"?><ServerResponse><RESULT>True</RESULT><item type="List">{body}</item></ServerResponse>"#
            ),
        );
    }

    /// Serve every row the recording says the service held, minus the ids the
    /// case made missing.
    fn serve_case(mock: &MockMove, case: &serde_json::Value) {
        let missing: Vec<Uuid> = case["input"]["missing"]
            .as_array()
            .unwrap_or_else(|| panic!("{}: the case carries no missing list", name(case)))
            .iter()
            .map(|id| fixture_uuid(id.as_str().expect("a missing id")))
            .collect();
        for row in recorded_rows(case) {
            if missing.contains(
                &row["item_id"]
                    .as_str()
                    .map(fixture_uuid)
                    .unwrap_or_else(Uuid::nil),
            ) {
                continue;
            }
            serve_row(mock, &row);
        }
    }

    /// One read-back, field by field, against the row the recording says the
    /// service held. The row is the oracle's `DescribeFolderItem`
    /// (`tools/give-oracle/Program.cs` 1342), which carries every field
    /// [`GiveCopy`] holds but the creator data, which the read-back's XML
    /// element does not carry either.
    fn assert_row(copy: &GiveCopy, recorded: &serde_json::Value) {
        let text = |key: &str| {
            recorded[key]
                .as_str()
                .unwrap_or_else(|| panic!("the recorded row's {key} is text"))
        };
        let number = |key: &str| {
            recorded[key]
                .as_i64()
                .unwrap_or_else(|| panic!("the recorded row's {key} is a number"))
        };
        assert_eq!(copy.id, fixture_uuid(text("item_id")), "the id");
        assert_eq!(copy.owner, fixture_uuid(text("owner")), "the owner");
        assert_eq!(copy.asset_id, fixture_uuid(text("asset_id")), "the asset");
        assert_eq!(copy.name, text("name"), "the name");
        assert_eq!(copy.description, text("description"), "the description");
        assert_eq!(
            copy.asset_type,
            number("asset_type") as i32,
            "the asset type"
        );
        assert_eq!(copy.inv_type, number("inv_type") as i32, "the inv type");
        assert_eq!(copy.folder, fixture_uuid(text("folder")), "the folder");
        assert_eq!(copy.flags, number("flags") as u32, "the flags");
        assert_eq!(copy.creator_id, text("creator_id"), "the creator");
        assert_eq!(copy.creator_data, "", "the creator data");
        assert_eq!(
            copy.base_permissions,
            number("base_mask") as u32,
            "the base mask"
        );
        assert_eq!(
            copy.current_permissions,
            number("owner_mask") as u32,
            "the current mask"
        );
        assert_eq!(
            copy.next_permissions,
            number("next_mask") as u32,
            "the next mask"
        );
        assert_eq!(
            copy.everyone_permissions,
            number("everyone_mask") as u32,
            "the everyone mask"
        );
        assert_eq!(
            copy.group_permissions,
            number("group_mask") as u32,
            "the group mask"
        );
        assert_eq!(copy.group_id, fixture_uuid(text("group_id")), "the group");
        assert_eq!(
            copy.group_owned,
            recorded["group_owned"].as_bool().unwrap(),
            "the group-owned flag"
        );
        assert_eq!(
            copy.sale_price,
            number("sale_price") as i32,
            "the sale price"
        );
        assert_eq!(copy.sale_type, number("sale_type") as u8, "the sale type");
        assert_eq!(
            copy.creation_date,
            number("creation_date") as i32,
            "the creation date"
        );
    }

    /// The recording's own `calls` for one case, in full and in the terms the
    /// worker acts in: `METHOD=MOVEITEMS` and `METHOD=GETITEM` for the two
    /// service calls, and `bulkUpdate` for every row the pin sent to the mover,
    /// kept in the position `Scene.MoveInventoryItem` (`Scene.Inventory.cs`
    /// 1694-1699) sent it in — read a block, send the row that came back, then
    /// read the next. A name outside the three fails the test rather than
    /// slipping past the comparison.
    ///
    /// The comparison this feeds does not narrow the recording away to the two
    /// service methods: the mover's own sends answer through the frame and not
    /// through the mock, but they sit *between* the read-backs, so dropping them
    /// would leave the one comparison that reaches the pin's "one send per row
    /// that came back" carrying no send at all. [`worker_calls`] puts the
    /// worker's own sends back into those positions.
    fn recorded_calls(case: &serde_json::Value) -> Vec<String> {
        case["expected"]["calls"]
            .as_array()
            .unwrap_or_else(|| panic!("{}: the case carries no calls", name(case)))
            .iter()
            .map(|call| {
                let call = call
                    .as_str()
                    .unwrap_or_else(|| panic!("{}: a recorded call is not text", name(case)));
                match call {
                    "moveItems" => "METHOD=MOVEITEMS".to_owned(),
                    "getItem" => "METHOD=GETITEM".to_owned(),
                    "bulkUpdate" => "bulkUpdate".to_owned(),
                    other => panic!(
                        "{}: the recording carries the call {other}, which is neither a service method nor the mover's own send",
                        name(case)
                    ),
                }
            })
            .collect()
    }

    /// The worker's own sequence in the recording's terms: one entry per request
    /// the mock served, and one `bulkUpdate` after each read-back whose row the
    /// worker handed back.
    ///
    /// The marker is the worker's and not the mock's — it stands for a row
    /// `perform_move` returned, matched to the read-back that asked for that id
    /// — so a worker that dropped the send for a row the service held leaves the
    /// sequence short against the recording's, and one that returned a row no
    /// read-back asked for fails the closing assertion. The pin sends each row
    /// where it reads it; Ferroan collects the rows and seats them on the
    /// mover's queue in one post (`TerrainFrame::move_items_done`), so what the
    /// two share is one send per row and the packet order, which is what this
    /// compares.
    fn worker_calls(mock: &MockMove, updates: &[GiveCopy]) -> Vec<String> {
        let mut unsent: Vec<Uuid> = updates.iter().map(|copy| copy.id).collect();
        let mut calls = Vec::new();
        for body in mock.bodies() {
            let method = body.split('&').next().unwrap_or_default();
            calls.push(method.to_owned());
            if method == "METHOD=GETITEM" {
                let fields = form_fields(&body);
                let asked = values(&fields, "ID")
                    .first()
                    .copied()
                    .unwrap_or_else(|| panic!("a GETITEM request carries no id: {body}"));
                if let Some(at) = unsent.iter().position(|held| *held == fixture_uuid(asked)) {
                    unsent.remove(at);
                    calls.push("bulkUpdate".to_owned());
                }
            }
        }
        assert!(
            unsent.is_empty(),
            "the worker handed back {} row(s) no read-back asked for",
            unsent.len()
        );
        calls
    }

    /// `Scene.MoveInventoryItem` 1691, 1694-1699: one `MoveItems` for the whole
    /// list, then one `GetItem` per block in packet order, and one send per row
    /// that came back, in the position the pin sent it in.
    #[tokio::test]
    async fn a_recorded_move_makes_one_move_call_then_one_read_back_per_block() {
        let case = recorded_move("move-two-items");
        let mock = MockMove::new();
        serve_case(&mock, &case);
        let client = mock_service(mock.clone()).await;
        let updates = perform_move(&job_from(&case), &client).await;
        assert_eq!(
            worker_calls(&mock, &updates),
            recorded_calls(&case),
            "the worker's calls and sends, in the recording's own order"
        );
        let rows = recorded_rows(&case);
        assert_eq!(updates.len(), rows.len());
        for (copy, row) in updates.iter().zip(&rows) {
            assert_row(copy, row);
        }
    }

    /// 1691 and `XInventoryServicesConnector.MoveItems` 487-514: the principal
    /// is the mover's, the two lists are parallel and in packet order, and the
    /// name the packet carried is not in the request at all — the connector
    /// reads only `item.ID` and `item.Folder` off each `InventoryItemBase`.
    #[tokio::test]
    async fn the_move_call_names_the_mover_and_the_packets_pairs_in_order() {
        let case = recorded_move("move-two-items");
        let job = job_from(&case);
        let mock = MockMove::new();
        serve_case(&mock, &case);
        let client = mock_service(mock.clone()).await;
        perform_move(&job, &client).await;
        let bodies = mock.bodies();
        let fields = form_fields(&bodies[0]);
        assert!(
            bodies[0].starts_with("METHOD=MOVEITEMS"),
            "the first call is the move: {}",
            bodies[0]
        );
        assert_eq!(
            values(&fields, "PRINCIPAL"),
            [MOVER],
            "the principal is the circuit's agent"
        );
        let ids: Vec<Uuid> = case["input"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|block| fixture_uuid(block["id"].as_str().unwrap()))
            .collect();
        let folders: Vec<Uuid> = case["input"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|block| fixture_uuid(block["folder"].as_str().unwrap()))
            .collect();
        assert_eq!(
            values(&fields, "IDLIST[]"),
            ids.iter().map(Uuid::to_string).collect::<Vec<_>>(),
            "the moved ids, in packet order"
        );
        assert_eq!(
            values(&fields, "DESTLIST[]"),
            folders.iter().map(Uuid::to_string).collect::<Vec<_>>(),
            "the destination folders, in packet order"
        );
        for block in case["input"]["items"].as_array().unwrap() {
            let carried = block["name"].as_str().unwrap();
            assert!(
                !bodies[0].contains(carried),
                "the packet's name {carried} reached the service"
            );
        }
    }

    /// The principal is the mover's in every recorded case, and the rig's own
    /// agent: nothing in a move packet names an agent the scene acts on, so a
    /// worker that took one from the packet could not produce these lines.
    #[test]
    fn the_principal_is_the_movers_and_never_one_the_packet_named() {
        for case in every_recorded_move() {
            let what = name(&case);
            let moved = case["expected"]["moved"]
                .as_array()
                .unwrap_or_else(|| panic!("{what}: the case carries no moves"));
            let blocks = case["input"]["items"]
                .as_array()
                .unwrap_or_else(|| panic!("{what}: the case carries no blocks"));
            assert_eq!(moved.len(), blocks.len(), "{what}: one line per block");
            for (line, block) in moved.iter().zip(blocks) {
                let line = line
                    .as_str()
                    .unwrap_or_else(|| panic!("{what}: a move line is text"));
                let mut parts = line.split(':');
                assert_eq!(parts.next(), Some("moveItems"), "{what}: the call");
                assert_eq!(
                    parts.next().map(fixture_uuid),
                    Some(fixture_uuid(MOVER)),
                    "{what}: the principal"
                );
                assert_eq!(
                    parts.next().map(fixture_uuid),
                    Some(fixture_uuid(block["id"].as_str().unwrap())),
                    "{what}: the moved item"
                );
                assert_eq!(
                    parts.next().map(fixture_uuid),
                    Some(fixture_uuid(block["folder"].as_str().unwrap())),
                    "{what}: the destination"
                );
                assert!(parts.next().is_none(), "{what}: a move line has four terms");
            }
        }
    }

    /// 1696-1698: `if (n is not null) remoteClient.SendBulkUpdateInventory(n)`.
    /// A block the service has nothing for is read, answers null and sends
    /// nothing — and the read-back still happens, so the call order carries it.
    #[tokio::test]
    async fn a_block_the_service_has_no_row_for_sends_nothing() {
        let case = recorded_move("move-missing-row");
        let mock = MockMove::new();
        serve_case(&mock, &case);
        let client = mock_service(mock.clone()).await;
        let updates = perform_move(&job_from(&case), &client).await;
        assert_eq!(
            worker_calls(&mock, &updates),
            recorded_calls(&case),
            "the read-back the service answered nothing for carries no send, and the read-back still ran"
        );
        let rows = recorded_rows(&case);
        assert_eq!(updates.len(), 1, "the one row the service held");
        assert_eq!(updates.len(), rows.len());
        assert_row(&updates[0], &rows[0]);
        assert_eq!(
            updates[0].id,
            fixture_uuid(rows[0]["item_id"].as_str().unwrap()),
            "the surviving row is the first block's"
        );
    }

    /// 1691-1694: the answer is discarded but the read-backs run whatever it
    /// said, so a refused move still answers with the rows the service holds.
    /// Ferroan logs the refusal under its own name and does the same.
    #[tokio::test]
    async fn a_refused_move_still_reads_the_rows_back() {
        let case = recorded_move("move-refused");
        assert!(case["input"]["moveRefused"].as_bool().unwrap());
        let mock = MockMove::new();
        *lock(&mock.move_answer) = false;
        serve_case(&mock, &case);
        let client = mock_service(mock.clone()).await;
        let updates = perform_move(&job_from(&case), &client).await;
        assert_eq!(
            worker_calls(&mock, &updates),
            recorded_calls(&case),
            "a refusal changes no call and no send: the recording's own sequence"
        );
        let rows = recorded_rows(&case);
        assert_eq!(updates.len(), rows.len(), "both rows come back");
        for (copy, row) in updates.iter().zip(&rows) {
            assert_row(copy, row);
        }
    }

    /// The divergence, recorded: the pin raises the event with an empty list and
    /// `MoveItems` still runs, sending an idless `MOVEITEMS` that can move
    /// nothing and answers whatever the service answers an idless request, with
    /// the warning at 1692 the only observable. Ferroan skips the call, so the
    /// store and the mover see the same nothing and one request and one warning
    /// line fewer are spent (`inventory_ops_drive`'s module docs,
    /// `docs/found/Q854.md`).
    #[tokio::test]
    async fn a_packet_with_no_blocks_makes_no_call() {
        let case = recorded_move("move-no-blocks");
        assert!(case["input"]["items"].as_array().unwrap().is_empty());
        // The pin does make the call, and the recording says so: one
        // `moveItems` and nothing else. It records no `moved` line either, the
        // fake adding one per pair.
        assert!(case["expected"]["moved"].as_array().unwrap().is_empty());
        assert_eq!(recorded_calls(&case), ["METHOD=MOVEITEMS"]);
        let mock = MockMove::new();
        serve_case(&mock, &case);
        let client = mock_service(mock.clone()).await;
        let job = job_from(&case);
        assert!(job.items.is_empty());
        let updates = perform_move(&job, &client).await;
        assert!(mock.bodies().is_empty(), "Ferroan spends no request here");
        assert!(updates.is_empty());
    }

    /// The connector catches its own request exceptions in `GetItem` (536-561)
    /// and answers null, so an outage reads as a missing item: the pin skips the
    /// block and sends nothing for it. Ferroan's client answers `Err` and the
    /// worker logs and skips the block the same way, and still reads the rest
    /// (`docs/found/Q665.md`).
    #[tokio::test]
    async fn a_read_back_that_fails_sends_nothing_for_that_block() {
        let case = recorded_move("move-two-items");
        let mock = MockMove::new();
        serve_case(&mock, &case);
        *lock(&mock.item_status) = 500;
        let client = mock_service(mock.clone()).await;
        let updates = perform_move(&job_from(&case), &client).await;
        // The recording is the served road and this test drives the outage the
        // pin's connector catches and answers null with, so the recording's two
        // sends are not this worker's to make. They come out of the comparison
        // with the reason stated at the use and not silently, as the elision
        // this replaces did, and `updates` below is what says the worker sent
        // nothing for either read-back.
        let outage: Vec<String> = recorded_calls(&case)
            .into_iter()
            .filter(|call| call != "bulkUpdate")
            .collect();
        assert_eq!(
            worker_calls(&mock, &updates),
            outage,
            "both read-backs still run on the outage road"
        );
        assert!(updates.is_empty(), "no row came back, so nothing is sent");
    }
}
