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
//   Source/OpenSim.Region.CoreModules/Avatar/Gestures/GesturesModule.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The gesture toggle's service half (Q929): the read-back, the one bit and the
//! write `GesturesModule` makes per item, and nothing else.
//!
//! The ported file is `Source/OpenSim.Region.CoreModules/Avatar/Gestures/
//! GesturesModule.cs` at Pin10 `7dbaf74dd6`, its two methods `ActivateGesture`
//! (82-95) and `DeactivateGesture` (97-110). Both live on the frame thread in
//! Ferroan's split — [`ferroan_scene::TerrainFrame::activate_gestures`] and its
//! twin take the packet's ids and post one job, which
//! [`crate::inventory_ops_drive`]'s worker then walks — because both of the
//! module's calls are service calls and the frame thread runs none of them (D39).
//!
//! What lands in the service is what makes a gesture still on after the next
//! login. The bit written here is the one `ferroan_services`'s inventory store
//! selects on: `get_active_gestures` asks for `assetType = 21 AND flags = 1`
//! (`crates/ferroan-services/src/inventory/store.rs` 700-713 on SQLite, and
//! `flags & 1` on MySQL at 730), `fill_out_active_gestures`
//! (`crates/ferroan-services/src/login/response.rs` 668) puts those items into
//! the login reply's gesture list, and the viewer reads it at `login/adapter.rs`
//! 764. Nothing else in this module reads the bit back; the persistence is the
//! service's row and the login reply's list.

use ferroan_scene::inventory_ops::GestureJob;
use uuid::Uuid;

use crate::inventory::{InvItem, InventoryClient};

/// The one bit both of the module's arms move: `item.Flags |= 1` at
/// `GesturesModule.cs` 89 and `item.Flags &= ~(uint)1` at 104. The pin writes it
/// as a bare `1` and a `~(uint)1`, which is the same bit; Ferroan's
/// [`InvItem::flags`] is a `u32`, so the clear is `& !1` and no cast is needed.
///
/// The name is the pin's own, at `store.rs` 224. Nothing here checks that the
/// item is a gesture before moving the bit: the module does not either, and its
/// subscriber list carries one entry per id the packet named whatever the row
/// behind it holds (`GesturesModule.cs` 82-95). A packet naming a notecard sets
/// that notecard's bit 1, and the next login's gesture query does not return it —
/// `assetType = 21` and not `flags = 1` is the whole of the selection.
pub const ACTIVE_GESTURE_FLAG: u32 = 1;

/// The service half of one admitted gesture toggle: the module's two arms over
/// every id the packet listed, in packet order, two service calls per
/// id.
///
/// The pin runs its two methods on the packet's own handler thread, raising one
/// event per block (`LLClientView.cs` 11512-11517 and 11528-11532) and never
/// answering the viewer, so this walk sends nothing and returns nothing. An item
/// that goes missing does not stop the ones behind it, which is what the pin's
/// null branch does at 92-94: it logs and returns out of the *method*, and the
/// handler's loop raises the next block's event regardless. A failed update does
/// stop them. The pin's connector rethrows past its own retry at
/// `XInventoryServicesConnector.cs` 847 — past `EnsureSuccessStatusCode` (836)
/// on a nonzero status and past the stream reader (841) on a malformed reply
/// that names a length — and neither the module's methods (82-110) nor
/// `HandleActivateGestures` catch, so the throw ends the handler's loop with the
/// blocks behind it unwalked; the review ran the pinned activate handler with two
/// existing gestures and a throwing inventory service and recorded exactly one
/// attempted update. The `Err` arm below ends the walk the same way. An ordinary
/// false reply — `CheckReturn`'s false, which the module discards at 90 and 105
/// — and a malformed reply that names no length, which the gate at 838 answers
/// the empty dictionary for at 862, stop nothing and go on.
/// `docs/found/Q929.md` records the pair.
pub async fn perform_gesture(job: &GestureJob, inventory: &InventoryClient) {
    for &id in &job.items {
        // 86 `InventoryItemBase item = invService.GetItem(client.AgentId,
        // gestureId);` under 87's `if (item != null)`, and 101's same call. The
        // principal is the circuit's agent, as every other inventory call here
        // takes it, and not an id the packet carries: `ActivateGestures` has no
        // agent field of its own beyond `AgentData.AgentID`, which the circuit
        // has already checked against the session.
        let stored = match inventory.get_item(job.actor, id).await {
            Ok(Some(item)) => item,
            Ok(None) => {
                // 87's null arm: 93-94 warn and 108-109 error, each naming the
                // id and the client's name. `GetItem` folds a refusal, a caught
                // exception and an absent row into `Ok(None)`
                // (`crate::inventory` 213), and the pin's connector catches too
                // (`XInventoryServicesConnector.cs` 536-561, whose `catch` at
                // 550-555 logs and returns null), so one arm serves all three
                // the way the pin's one `if` does.
                //
                // The pin reads this through the connector's item cache first
                // (538-539) and writes into it on a successful `UpdateItem`
                // (481); `InventoryClient` holds no cache, so this read always
                // goes to the service. Both toggles are idempotent in the bit
                // either way, and the cache is the connector's to keep.
                missing(id, job.actor, job.active);
                continue;
            }
            Err(error) => {
                // A transport failure the pin's connector would catch and answer
                // null for: `MakePostDicRequest` rethrows only past its own
                // retry, and the module's one branch cannot tell.
                tracing::warn!(
                    "ferroan-region: the inventory read of gesture {id} for {} failed: {error}; the pin's connector catches and the module's null branch runs",
                    job.actor
                );
                missing(id, job.actor, job.active);
                continue;
            }
        };
        let mut item: InvItem = stored;
        if job.active {
            // 89 `item.Flags |= 1;`
            item.flags |= ACTIVE_GESTURE_FLAG;
        } else {
            // 104 `item.Flags &= ~(uint)1;`
            item.flags &= !ACTIVE_GESTURE_FLAG;
        }
        // 90 and 105 `invService.UpdateItem(item);`, the whole item and not the
        // one field: the connector posts the same twenty-two fields as `AddItem`
        // (`XInventoryServicesConnector.cs` 448-485), so every other field goes
        // back as the read-back brought it. The answer is discarded at both.
        match inventory.update_item(&item).await {
            Ok(true) => {}
            Ok(false) => tracing::warn!(
                "ferroan-region: the inventory service refused the update of gesture {id} for {}, which the pin discards",
                job.actor
            ),
            Err(error) => {
                // 847's rethrow, and the one arm that ends the packet: the pin's
                // connector throws past its own retry — past
                // `EnsureSuccessStatusCode` (836) on a nonzero status and past the
                // stream reader (841) on a malformed reply under a declared length
                // — `UpdateItem` (448-485) catches nothing, the module's arms
                // (82-110) catch nothing, and the throw escapes
                // `HandleActivateGestures`'s loop at 11514 (11530 on the
                // deactivate side), so the blocks behind it are never raised. The
                // walk ends with it. A malformed reply that names no length never
                // reaches the reader: the gate at 838 answers the empty dictionary
                // at 862, `CheckReturn` says false, and the `Ok(false)` arm above
                // goes on.
                tracing::warn!(
                    "ferroan-region: the inventory update of gesture {id} for {} failed: {error}; the pin's connector rethrows, nothing catches, and the packet's handler ends here",
                    job.actor
                );
                break;
            }
        }
    }
}

/// The module's null branch, 93-94 on the activate side and 108-109 on the
/// deactivate one, with the pin's own levels — a warning and an error — and its
/// own wording. The pin names `client.Name` at both; the circuit carries an agent
/// id by the time the job is built and this path has no name to print, so the id
/// takes its place. Both lines are `m_log` on the module and not a diag readout:
/// neither is a bound, and no packet is refused — the pin answers nothing either
/// way.
fn missing(id: Uuid, actor: Uuid, active: bool) {
    if active {
        tracing::warn!("ferroan-region: Unable to find gesture {id} to activate for {actor}");
    } else {
        tracing::error!("ferroan-region: Unable to find gesture to deactivate {id} for {actor}");
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use axum::http::StatusCode;
    use axum::response::IntoResponse;
    use ferroan_scene::inventory_ops::{GestureJob, MoveSlot};
    use ferroan_services::inventory::{InventoryHttp, InventoryService, InventoryStore};
    use ferroan_services::login::adapter::item_base;
    use ferroan_services::login::response::fill_out_active_gestures;
    use uuid::Uuid;

    use super::{ACTIVE_GESTURE_FLAG, perform_gesture};
    use crate::inventory::{InvItem, InventoryClient};

    /// The walk's principal, as the circuit's own agent: `client.AgentId` at
    /// `GesturesModule.cs` 86 and 101, and never an id the packet carries —
    /// `ActivateGestures` has no agent field beyond `AgentData.AgentID`, which the
    /// circuit has already compared against the session.
    const ACTOR: Uuid = Uuid::from_u128(0x929_0001);
    /// The read-back's folder, which the walk posts back unchanged. The asset is
    /// the row's own and not one constant for the whole mock: [`Row`] and
    /// [`mock_asset`].
    const FOLDER: Uuid = Uuid::from_u128(0x929_0041);

    /// One of the mock's own asset ids. The roads tests name their items in
    /// `0x929_01xx` and their assets here in `0x929_02xx`, so no row's asset is
    /// its item's id and a worker that posted one for the other could not pass a
    /// test that compares the rows the mock holds. The recorded test seeds its
    /// rows from the recording's own asset ids and not from this.
    fn mock_asset(row: u128) -> Uuid {
        Uuid::from_u128(0x929_0200 + row)
    }

    /// One of the recording's ids, spelled the way the recording spells them.
    fn uuid(text: &str) -> Uuid {
        Uuid::parse_str(text).expect("an id the recording spells")
    }

    /// One mock row: the asset its `GETITEM` names and the flags it holds. The
    /// asset is the row's own and not one value for the whole mock, because the
    /// update the walk posts has to carry back the asset the read brought — a
    /// worker that posted the item's id in its place would hand the viewer the
    /// inventory item instead of the gesture asset to play, and only a row that
    /// names its own asset can show it.
    #[derive(Clone, Copy)]
    struct Row {
        asset: Uuid,
        flags: u32,
    }

    fn lock<T>(cell: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
        cell.lock().unwrap_or_else(|poison| poison.into_inner())
    }

    /// One mock inventory service over the two calls the module's two methods make
    /// and nothing else: `GETITEM`, answered from the rows the test holds, and
    /// `UPDATEITEM`, whose posted `AssetID` and `Flags` the mock stores so a
    /// second walk reads what the first wrote and a comparison reads what the walk
    /// actually posted. Every body is recorded in order.
    ///
    /// The knobs are the roads the pin's connector takes to the module's one
    /// `if (item != null)` at 87 and past the discarded answer at 90: an id on
    /// [`Rig::item_fail`] answers a nonzero status, which is the transport failure
    /// the connector catches at 550-555 and answers null for; `update_answer`
    /// false is `CheckReturn`'s false; `update_status` 500 is the rethrow at 847
    /// the module never catches; `update_body` injects a document under either
    /// framing, which is the road `fixtures/inventory-move-reply` records for
    /// `MakePostDicRequest` and so for every method that reaches it; and an id the
    /// rows lack is the null a missing row answers.
    #[derive(Clone)]
    struct Rig {
        rows: Arc<Mutex<HashMap<Uuid, Row>>>,
        recorded: Arc<Mutex<Vec<String>>>,
        /// The ids whose `GETITEM` answers 500. Per id and not per rig, because the
        /// road this witnesses is one item's read failing and the next one's not.
        item_fail: Arc<Mutex<Vec<Uuid>>>,
        update_status: Arc<Mutex<u16>>,
        update_answer: Arc<Mutex<bool>>,
        /// The body `UPDATEITEM` answers instead of `result(...)`, and the framing
        /// it answers it under: the injected road's two halves, as
        /// `fixtures/inventory-move-reply` records them per case.
        update_body: Arc<Mutex<Option<String>>>,
        update_chunked: Arc<Mutex<bool>>,
    }

    impl Rig {
        /// Each row is the item's id, the asset its read-back names and the flags
        /// it holds.
        fn new(rows: impl IntoIterator<Item = (Uuid, Uuid, u32)>) -> Self {
            Self {
                rows: Arc::new(Mutex::new(
                    rows.into_iter()
                        .map(|(item, asset, flags)| (item, Row { asset, flags }))
                        .collect(),
                )),
                recorded: Arc::default(),
                item_fail: Arc::default(),
                update_status: Arc::new(Mutex::new(200)),
                update_answer: Arc::new(Mutex::new(true)),
                update_body: Arc::default(),
                update_chunked: Arc::default(),
            }
        }

        fn bodies(&self) -> Vec<String> {
            lock(&self.recorded).clone()
        }

        /// The rows as the mock holds them — the item's id, then the asset and the
        /// flags of the update that last wrote it — ordered by id so the assertion
        /// reads as a set and not as the order the mock's hash happens to iterate
        /// in. What a row holds is what the walk posted and not what the read
        /// brought, so an asset the worker replaced shows here.
        fn held(&self) -> Vec<(Uuid, Uuid, u32)> {
            let mut rows: Vec<(Uuid, Uuid, u32)> = lock(&self.rows)
                .iter()
                .map(|(id, row)| (*id, row.asset, row.flags))
                .collect();
            rows.sort_by_key(|(id, _, _)| *id);
            rows
        }
    }

    /// One recorded body's `KEY` term. Every value these walks post is a uuid or a
    /// decimal, so no percent-decoding is needed; the split is here so a future
    /// value with a space in it reads as a changed term and not as a missing one.
    fn term(body: &str, key: &str) -> String {
        body.split('&')
            .filter_map(|pair| pair.split_once('='))
            .find(|(name, _)| *name == key)
            .map(|(_, value)| value.to_owned())
            .unwrap_or_default()
    }

    /// Stands the mock up and hands back a client pointed at it.
    async fn serve(rig: &Rig) -> InventoryClient {
        let rig = rig.clone();
        let service = axum::Router::new().route(
            "/xinventory",
            axum::routing::post(move |body: String| {
                let rig = rig.clone();
                async move {
                    lock(&rig.recorded).push(body.clone());
                    let id = Uuid::parse_str(&term(&body, "ID")).unwrap_or(Uuid::nil());
                    match term(&body, "METHOD").as_str() {
                        "GETITEM" => {
                            let failing = lock(&rig.item_fail).contains(&id);
                            let status = if failing { 500 } else { 200 };
                            let status = StatusCode::from_u16(status).unwrap_or(StatusCode::OK);
                            let reply = match lock(&rig.rows).get(&id).copied() {
                                Some(row) if !failing => item_reply(id, row),
                                _ => refusal(),
                            };
                            serve_reply(status, reply, false)
                        }
                        "UPDATEITEM" => {
                            let status = *lock(&rig.update_status);
                            let answer = *lock(&rig.update_answer);
                            let injected = lock(&rig.update_body).clone();
                            let chunked = *lock(&rig.update_chunked);
                            // The row moves only when the service both answered and
                            // said it did: a nonzero status never reaches
                            // `InventoryService.update_item`'s `CheckReturn`, a
                            // false one reaches `store_item` no further, and an
                            // injected document is a reply the pin's reader throws
                            // on rather than one it answers.
                            if injected.is_none() && status == 200 && answer {
                                // The update's own terms, the asset among them: the
                                // row the mock holds afterwards is what the worker
                                // posted and not what the read brought, so a write
                                // that carried the item's id in place of the asset
                                // leaves that id in `held()` and in every comparison
                                // below. A term that will not parse answers the nil
                                // uuid, which the recorded comparison reddens on
                                // rather than the mock swallowing.
                                let asset = Uuid::parse_str(&term(&body, "AssetID"))
                                    .unwrap_or_else(|_| Uuid::nil());
                                let flags: u32 = term(&body, "Flags").parse().unwrap_or(0);
                                lock(&rig.rows).insert(id, Row { asset, flags });
                            }
                            serve_reply(
                                StatusCode::from_u16(status).unwrap_or(StatusCode::OK),
                                injected.unwrap_or_else(|| result(answer)),
                                chunked,
                            )
                        }
                        other => serve_reply(
                            StatusCode::OK,
                            format!("<!-- the mock was asked for {other} -->"),
                            false,
                        ),
                    }
                }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(30))
            .build()
            .unwrap();
        InventoryClient::new(&base, http).expect("the mock names an endpoint")
    }

    /// One served reply under the framing the case recorded: a `(status, String)`
    /// reply gets its `Content-Length` from axum, which is the recording's
    /// `length` framing; `Body::from_stream` hands hyper a body of unknown length,
    /// which HTTP/1.1 carries as chunked encoding and with no `Content-Length` at
    /// all, and that is the header `MakePostDicRequest`'s test at
    /// `XInventoryServicesConnector.cs` 838 looks for and does not find. The two
    /// framings therefore differ on the wire and not only in the knob, so a knob
    /// that stopped reaching the wire would leave the two runs below answering
    /// alike rather than passing quietly.
    fn serve_reply(status: StatusCode, reply: String, chunked: bool) -> axum::response::Response {
        if !chunked {
            return (status, reply).into_response();
        }
        axum::response::Response::builder()
            .status(status)
            .body(axum::body::Body::from_stream(OneBody::new(reply)))
            .expect("a status the builder accepts")
    }

    /// A body that answers one chunk and then ends, so hyper writes chunked
    /// encoding and no `Content-Length`: what `Transfer-Encoding: chunked` looks
    /// like on the wire. `Body::from_stream` wants a `futures_core::Stream`, and
    /// the `once` adapter lives in `futures-util`, which is not in this crate's
    /// graph; `inventory_ops_drive.rs`'s copy of this type builds its move mock's
    /// chunked replies the same way.
    struct OneBody {
        left: Option<axum::body::Bytes>,
    }

    impl OneBody {
        fn new(reply: String) -> Self {
            Self {
                left: Some(axum::body::Bytes::from(reply.into_bytes())),
            }
        }
    }

    impl futures_core::Stream for OneBody {
        type Item = Result<axum::body::Bytes, std::io::Error>;

        fn poll_next(
            self: std::pin::Pin<&mut Self>,
            _cx: &mut std::task::Context<'_>,
        ) -> std::task::Poll<Option<Self::Item>> {
            match self.get_mut().left.take() {
                Some(chunk) => std::task::Poll::Ready(Some(Ok(chunk))),
                None => std::task::Poll::Ready(None),
            }
        }
    }

    /// The 24 bytes `fixtures/inventory-move-reply`'s `move-truncated` records the
    /// pin's connector throwing at: a `ServerResponse` whose `RESULT` is opened
    /// and never closed, the shortest body that reaches `ScanXmlResponse`
    /// (`ServerUtils.cs` 460-493) and throws there at 477. The recording is of
    /// `MakePostDicRequest` (791) — the one reply path every POST through the
    /// connector takes, `MoveItems` (487-514), `UpdateItem` (448-485) and
    /// `GetItem` (536-561) all reaching it — so the bytes a move case records
    /// throwing are the bytes an update case throws too, and the two tests below
    /// serve them at `UPDATEITEM` rather than restating them.
    const MALFORMED_UPDATE_REPLY: &str = "<ServerResponse><RESULT>";

    /// The body `fixtures/inventory-move-reply`'s named case injected into the
    /// pin's own connector at status 200.
    fn injected_update_body(case: &str) -> String {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/inventory-move-reply");
        let text = std::fs::read_to_string(root.join(format!("{case}.json")))
            .unwrap_or_else(|error| panic!("{case} is committed: {error}"));
        let value: serde_json::Value =
            serde_json::from_str(&text).unwrap_or_else(|error| panic!("{case} parses: {error}"));
        value["injected_response"]["body"]
            .as_str()
            .unwrap_or_else(|| panic!("{case}: the case records an injected body"))
            .to_owned()
    }

    /// The whole `fixtures/viewer-bakes/cases.json`. The document is the oracle's
    /// `generate` output and `verify` compares it byte for byte, so everything the
    /// tests below replay is the pin's and not restated.
    fn cases() -> serde_json::Value {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/viewer-bakes/cases.json");
        let text = std::fs::read_to_string(&root)
            .unwrap_or_else(|error| panic!("cases.json is committed: {error}"));
        serde_json::from_str(&text).unwrap_or_else(|error| panic!("cases.json parses: {error}"))
    }

    /// The `gesture_toggles` section of it: the pin's own run of the two gesture
    /// packets over its two seeded rows, which Q929 FIX 2 asked for.
    fn gesture_recording() -> serde_json::Value {
        cases()["gesture_toggles"].clone()
    }

    /// A `GETITEM` answer's `item` map, carrying every field [`build_item`] reads
    /// so the update the walk posts is a row and not a row of defaults. The asset
    /// is the row's own, which is what makes the asset the write carries back a
    /// fact a test can compare and not a constant every read agrees on; the owner
    /// is the principal the mock was asked under, which is what the pin's
    /// read-back hands to `UpdateItem` unchanged.
    fn item_reply(id: Uuid, row: Row) -> String {
        format!(
            concat!(
                r#"<?xml version="1.0"?><ServerResponse><RESULT>True</RESULT><item type="List">"#,
                r#"<AssetID>{asset}</AssetID><AssetType>21</AssetType><ID>{id}</ID>"#,
                r#"<InvType>20</InvType><Name>wave</Name><Owner>{owner}</Owner>"#,
                r#"<Folder>{folder}</Folder><CreatorId>creator</CreatorId>"#,
                r#"<CreatorData></CreatorData><Description>hello</Description>"#,
                r#"<NextPermissions>16384</NextPermissions>"#,
                r#"<CurrentPermissions>16384</CurrentPermissions>"#,
                r#"<BasePermissions>0</BasePermissions><EveryOnePermissions>0</EveryOnePermissions>"#,
                r#"<GroupPermissions>0</GroupPermissions>"#,
                r#"<GroupID>00000000-0000-0000-0000-000000000000</GroupID>"#,
                r#"<GroupOwned>False</GroupOwned><SalePrice>0</SalePrice><SaleType>0</SaleType>"#,
                r#"<Flags>{flags}</Flags><CreationDate>2000</CreationDate>"#,
                r#"<ExperienceID>00000000-0000-0000-0000-000000000000</ExperienceID>"#,
                r#"</item></ServerResponse>"#,
            ),
            asset = row.asset,
            id = id,
            owner = ACTOR,
            folder = FOLDER,
            flags = row.flags,
        )
    }

    fn refusal() -> String {
        r#"<?xml version="1.0"?><ServerResponse><RESULT>False</RESULT></ServerResponse>"#.to_owned()
    }

    fn result(answer: bool) -> String {
        format!(
            r#"<?xml version="1.0"?><ServerResponse><RESULT>{}</RESULT></ServerResponse>"#,
            if answer { "True" } else { "False" }
        )
    }

    /// One admitted job, built the way the worker's own tests build theirs: a slot
    /// with no counter behind it, because the bound is the frame's to buy and this
    /// walk never sees one.
    fn job(items: Vec<Uuid>, active: bool) -> GestureJob {
        GestureJob {
            actor: ACTOR,
            items,
            active,
            slot: MoveSlot::none(),
        }
    }

    /// `GesturesModule.ActivateGesture` (82-95) is two service calls per id
    /// and not one over the list: `GetItem` at 86, the bit at 89 which is local
    /// and not a call, `UpdateItem` at 90, then the next block. The record is the witness — a walk that read both
    /// rows and wrote both afterwards would post the same four bodies in a
    /// different order, and this is the order the pin's handler raises its events
    /// in (`LLClientView.cs` 11512-11517).
    ///
    /// The whole-item body's twenty-two terms in the connector's own order are
    /// pinned exactly by `crates/ferroan-region/src/main.rs`'s whole-way test; what
    /// this asserts is the bit and the read it comes from.
    #[tokio::test]
    async fn the_activate_walk_reads_and_writes_one_item_at_a_time_in_packet_order() {
        let first = Uuid::from_u128(0x929_0101);
        let second = Uuid::from_u128(0x929_0102);
        // The first row carries another bit, so `|=` is witnessed as a set and not
        // as an assignment: 2 | 1 is 3, and a walk that wrote `1` would lose it.
        let rig = Rig::new([(first, mock_asset(1), 2), (second, mock_asset(2), 0)]);
        let inventory = serve(&rig).await;

        perform_gesture(&job(vec![first, second], true), &inventory).await;

        let bodies = rig.bodies();
        let methods: Vec<String> = bodies.iter().map(|body| term(body, "METHOD")).collect();
        assert_eq!(
            methods,
            ["GETITEM", "UPDATEITEM", "GETITEM", "UPDATEITEM"],
            "the read and the write of one block before the next block is read: {bodies:?}"
        );
        assert_eq!(
            term(&bodies[0], "PRINCIPAL"),
            ACTOR.to_string(),
            "the circuit's agent and not an id the packet carries"
        );
        for (read, write, id, expected) in [
            (0, 1, first, 2u32 | ACTIVE_GESTURE_FLAG),
            (2, 3, second, ACTIVE_GESTURE_FLAG),
        ] {
            assert_eq!(
                Uuid::parse_str(&term(&bodies[read], "ID")).unwrap(),
                id,
                "the read asks for the block's own item id"
            );
            assert_eq!(
                Uuid::parse_str(&term(&bodies[write], "ID")).unwrap(),
                id,
                "and the write is of the same row"
            );
            assert_eq!(
                term(&bodies[write], "Flags"),
                expected.to_string(),
                "bit 1 set over the read-back's own bits"
            );
        }
        assert_eq!(
            rig.held(),
            vec![(first, mock_asset(1), 3), (second, mock_asset(2), 1)]
        );
    }

    /// `item.Flags &= ~(uint)1;` at 104 is a mask and not an assignment. The bit
    /// the store selects on is `flags = 1` on SQLite
    /// (`crates/ferroan-services/src/inventory/store.rs` 700-713, and `flags & 1`
    /// on MySQL at 730), so a row that keeps bit 0 leaves the gesture list either
    /// way — which is the pin's behaviour and not a leak, and the reason this
    /// asserts `2` and not `0`.
    #[tokio::test]
    async fn the_deactivate_clears_bit_one_and_leaves_the_other_bits_standing() {
        let row = Uuid::from_u128(0x929_0110);
        let rig = Rig::new([(row, mock_asset(1), 3)]);
        let inventory = serve(&rig).await;

        perform_gesture(&job(vec![row], false), &inventory).await;

        let bodies = rig.bodies();
        assert_eq!(bodies.len(), 2, "one read and one write: {bodies:?}");
        assert_eq!(term(&bodies[0], "METHOD"), "GETITEM");
        assert_eq!(term(&bodies[1], "METHOD"), "UPDATEITEM");
        assert_eq!(
            term(&bodies[1], "Flags"),
            (3 & !ACTIVE_GESTURE_FLAG).to_string(),
            "the read-back's bits less bit 1"
        );
        assert_eq!(rig.held(), vec![(row, mock_asset(1), 2)]);
    }

    /// 87's null arm, and the reason the walk continues: 92-94 log and return out
    /// of the *method*, and `HandleActivateGestures`'s loop (11512-11517) raises
    /// the next block's event regardless. An arm that stopped the walk on the
    /// first miss would post two bodies and not three, and would leave the second
    /// item off.
    #[tokio::test]
    async fn an_item_the_service_does_not_hold_writes_nothing_and_the_walk_goes_on() {
        let held = Uuid::from_u128(0x929_0120);
        let absent = Uuid::from_u128(0x929_0121);
        let rig = Rig::new([(held, mock_asset(1), 0)]);
        let inventory = serve(&rig).await;

        perform_gesture(&job(vec![absent, held], true), &inventory).await;

        let bodies = rig.bodies();
        let methods: Vec<String> = bodies.iter().map(|body| term(body, "METHOD")).collect();
        assert_eq!(
            methods,
            ["GETITEM", "GETITEM", "UPDATEITEM"],
            "the miss costs one read and no write, and the next block is still walked: {bodies:?}"
        );
        assert_eq!(Uuid::parse_str(&term(&bodies[0], "ID")).unwrap(), absent);
        assert_eq!(Uuid::parse_str(&term(&bodies[2], "ID")).unwrap(), held);
        assert_eq!(
            rig.held(),
            vec![(held, mock_asset(1), 1)],
            "the absent row was not created by the write the module never made"
        );
    }

    /// The read's transport failure, which the pin's connector catches at
    /// `XInventoryServicesConnector.cs` 550-555 and answers null for, so the
    /// module's one branch cannot tell it from a missing row. It lands in the same
    /// null arm and the walk goes on to the next item.
    #[tokio::test]
    async fn a_failed_read_is_answered_null_and_the_walk_goes_on() {
        let first = Uuid::from_u128(0x929_0130);
        let second = Uuid::from_u128(0x929_0131);
        let rig = Rig::new([(first, mock_asset(1), 0), (second, mock_asset(2), 0)]);
        *lock(&rig.item_fail) = vec![first];
        let inventory = serve(&rig).await;

        perform_gesture(&job(vec![first, second], true), &inventory).await;

        let bodies = rig.bodies();
        let methods: Vec<String> = bodies.iter().map(|body| term(body, "METHOD")).collect();
        assert_eq!(
            methods,
            ["GETITEM", "GETITEM", "UPDATEITEM"],
            "the failed read costs the first item and not the second: {bodies:?}"
        );
        assert_eq!(
            Uuid::parse_str(&term(&bodies[2], "ID")).unwrap(),
            second,
            "and the second item is the one written, because it is the one the read brought back"
        );
        assert_eq!(
            rig.held(),
            vec![(first, mock_asset(1), 0), (second, mock_asset(2), 1)]
        );
    }

    /// The update's refused road: 200 with `CheckReturn`'s `False`, which the pin
    /// discards at 90 and 105 — the answer is not read — and the walk goes on to
    /// the block behind it. Neither a status nor a row moves: the refusal is the
    /// service's answer to a well-formed request, and the module's one `if` has
    /// already run.
    #[tokio::test]
    async fn a_refused_update_is_discarded_and_the_walk_goes_on() {
        let first = Uuid::from_u128(0x929_0140);
        let second = Uuid::from_u128(0x929_0141);
        let rig = Rig::new([(first, mock_asset(1), 0), (second, mock_asset(2), 0)]);
        *lock(&rig.update_answer) = false;
        let inventory = serve(&rig).await;

        perform_gesture(&job(vec![first, second], true), &inventory).await;

        let bodies = rig.bodies();
        let methods: Vec<String> = bodies.iter().map(|body| term(body, "METHOD")).collect();
        assert_eq!(
            methods,
            ["GETITEM", "UPDATEITEM", "GETITEM", "UPDATEITEM"],
            "the refused update moved on to the block behind it: {bodies:?}"
        );
        assert_eq!(
            rig.held(),
            vec![(first, mock_asset(1), 0), (second, mock_asset(2), 0)],
            "the refusal moved no row, which is what the pin's discarded answer means"
        );
    }

    /// The update's failed road: a nonzero status, which the pin's connector
    /// rethrows at `XInventoryServicesConnector.cs` 847 past
    /// `EnsureSuccessStatusCode` (836), and neither the module's arms (82-110)
    /// nor `HandleActivateGestures` (11512-11517) catch — so the throw ends the
    /// handler's loop and the block behind the failed update goes unwalked. The
    /// review ran exactly this against the pin: two existing gestures, a throwing
    /// inventory service, and exactly one attempted update. The walk posts the
    /// failed item's two bodies and no more, and leaves the second row untouched.
    #[tokio::test]
    async fn a_failed_update_ends_the_packet_and_the_row_behind_it_goes_unwalked() {
        let first = Uuid::from_u128(0x929_0140);
        let second = Uuid::from_u128(0x929_0141);
        let rig = Rig::new([(first, mock_asset(1), 0), (second, mock_asset(2), 0)]);
        *lock(&rig.update_status) = 500;
        let inventory = serve(&rig).await;

        perform_gesture(&job(vec![first, second], true), &inventory).await;

        let bodies = rig.bodies();
        let methods: Vec<String> = bodies.iter().map(|body| term(body, "METHOD")).collect();
        assert_eq!(
            methods,
            ["GETITEM", "UPDATEITEM"],
            "exactly one update was attempted, as the reviewer's pin run recorded: {bodies:?}"
        );
        assert_eq!(
            rig.held(),
            vec![(first, mock_asset(1), 0), (second, mock_asset(2), 0)],
            "the failed update moved no row and the block behind it was never read"
        );
    }

    /// The update's malformed road under a declared length, and the distinction
    /// the review's FIX names beside the 500 above: the same 24 bytes
    /// `fixtures/inventory-move-reply`'s `move-truncated` records the pin's
    /// connector throwing at, served at `UPDATEITEM` at the status the case
    /// recorded. The pin reads a reply that names a length through the stream
    /// overload at 841, which has no catch, so the body throws at `ServerUtils.cs`
    /// 477 and 847 rethrows it — `UpdateItem` catches nothing, the module's arms
    /// catch nothing, and the packet ends with the block behind it unwalked.
    /// Ferroan's `update_item` decodes through `Decode::Throwing` as of this fix
    /// and lands in the same `Err` arm the 500 lands in; before it, the swallowing
    /// decode answered the empty map and the walk went on past an update the pin
    /// threw on.
    #[tokio::test]
    async fn a_malformed_update_reply_under_a_declared_length_ends_the_packet() {
        assert_eq!(
            injected_update_body("move-truncated"),
            MALFORMED_UPDATE_REPLY,
            "the body below is the one the pin's own connector answered; a drift \
             would leave this test proving bytes no recording names"
        );
        let first = Uuid::from_u128(0x929_0140);
        let second = Uuid::from_u128(0x929_0141);
        let rig = Rig::new([(first, mock_asset(1), 0), (second, mock_asset(2), 0)]);
        *lock(&rig.update_body) = Some(MALFORMED_UPDATE_REPLY.to_owned());
        let inventory = serve(&rig).await;

        perform_gesture(&job(vec![first, second], true), &inventory).await;

        let bodies = rig.bodies();
        let methods: Vec<String> = bodies.iter().map(|body| term(body, "METHOD")).collect();
        assert_eq!(
            methods,
            ["GETITEM", "UPDATEITEM"],
            "the packet ended at the update the pin's reader throws on: {bodies:?}"
        );
        assert_eq!(
            rig.held(),
            vec![(first, mock_asset(1), 0), (second, mock_asset(2), 0)],
            "the malformed update moved no row and the block behind it was never read"
        );
    }

    /// The same 24 bytes under the other framing, and the pair that names the
    /// gate: `move-truncated-chunked` records the body answered with no
    /// `Content-Length`, which `MakePostDicRequest` tests at 838 before it hands
    /// the body to either reader and answers the empty dictionary for at 862. The
    /// pin's `UpdateItem` never throws there — `CheckReturn` of the empty
    /// dictionary is the module's discarded false at 90 — and the walk goes on to
    /// the block behind it. The two runs differ in the framing the responder
    /// writes and not in the bytes, so a framing that stopped reaching the wire
    /// reddens one half or the other rather than passing quietly.
    #[tokio::test]
    async fn a_chunked_malformed_update_reply_is_a_refusal_and_the_walk_goes_on() {
        assert_eq!(
            injected_update_body("move-truncated-chunked"),
            MALFORMED_UPDATE_REPLY,
            "the chunked case carries `move-truncated`'s own body, so the two \
             runs differ in the framing and not in the bytes"
        );
        let first = Uuid::from_u128(0x929_0140);
        let second = Uuid::from_u128(0x929_0141);
        let rig = Rig::new([(first, mock_asset(1), 0), (second, mock_asset(2), 0)]);
        *lock(&rig.update_body) = Some(MALFORMED_UPDATE_REPLY.to_owned());
        *lock(&rig.update_chunked) = true;
        let inventory = serve(&rig).await;

        perform_gesture(&job(vec![first, second], true), &inventory).await;

        let bodies = rig.bodies();
        let methods: Vec<String> = bodies.iter().map(|body| term(body, "METHOD")).collect();
        assert_eq!(
            methods,
            ["GETITEM", "UPDATEITEM", "GETITEM", "UPDATEITEM"],
            "the refused update moved on to the block behind it: {bodies:?}"
        );
        assert_eq!(
            rig.held(),
            vec![(first, mock_asset(1), 0), (second, mock_asset(2), 0)],
            "the chunked refusal moved no row"
        );
    }

    /// An empty list posts nothing. The frame's own admission returns before it
    /// buys a slot (`crates/ferroan-scene/src/frame/scene_gestures.rs`), and the
    /// module's two `foreach` loops at 84 and 99 walk nothing, so a job the frame
    /// never posts and a job it posts with no ids are the same to this walk.
    #[tokio::test]
    async fn an_empty_list_makes_no_request_at_all() {
        let rig = Rig::new(Vec::new());
        let inventory = serve(&rig).await;

        perform_gesture(&job(Vec::new(), true), &inventory).await;
        perform_gesture(&job(Vec::new(), false), &inventory).await;

        assert!(
            rig.bodies().is_empty(),
            "no request at all: {:?}",
            rig.bodies()
        );
        assert_eq!(rig.held(), Vec::new());
    }

    /// The pin's own toggles, replayed (Q929 FIX 2): `gesture_toggles` in
    /// `fixtures/viewer-bakes/cases.json` records the pin running both packet
    /// handlers over two seeded rows — an activate packet naming both, a
    /// deactivate packet naming the first, and every row read back through the
    /// pin's own `GetItem` after each step. Both rows carry flag 1 after the
    /// activate; the first is back at 0 and the second at 1 after the
    /// deactivate. This walk runs under the recording's own agent, over the
    /// recording's own ids and the recording's own blocks, and must land on the
    /// recording's own bits.
    ///
    /// The rows carry the recording's own asset ids beside their item ids, and the
    /// mock holds what each update posted — the asset among them — so what this
    /// witnesses is the bit, the order and the asset the write carried back, over
    /// the ids the packets name. The recording's rows each name an asset id unlike
    /// their item id, the shape the pin's activate block needs to carry both (the
    /// handler passes `data[i].AssetID` before `data[i].ItemID`,
    /// `LLClientView.cs` 11514-11517); the walk reads the item id alone, as the
    /// module does — the asset id arrives at `GesturesModule.cs` 82 and is never
    /// read. The row's other fields are the mock's fixed ones — [`item_reply`]
    /// answers with its own folder, owner and creator — so the bit, the order and
    /// the asset are this leg's witness, and
    /// `the_next_login_reads_the_pairs_the_recorded_packets_wrote` below is the leg
    /// that takes the write into a real store and reads the next login's list out
    /// of it.
    #[tokio::test]
    async fn the_recorded_pin_toggles_write_the_flags_the_pin_wrote() {
        let recording = gesture_recording();
        let actor = uuid(
            recording["agent"]
                .as_str()
                .expect("the recording names its agent"),
        );
        let seed = recording["seed"]
            .as_array()
            .expect("the recording seeds two rows");
        assert_eq!(seed.len(), 2, "the pin ran two rows: {seed:?}");
        assert!(
            seed.iter().all(|row| row["flags"].as_i64() == Some(0)),
            "the pin's rows were inactive to begin with: {seed:?}"
        );
        let rows: Vec<Uuid> = seed
            .iter()
            .map(|row| uuid(row["item_id"].as_str().expect("the row names its item")))
            .collect();
        // The two assets the pin's rows name, seeded so the read-back answers each
        // row's own and not one asset for the whole mock. They are distinct from
        // one another and from their item ids, which is the shape the review's
        // substitution collapses; were a recording ever to name an asset equal to
        // its item, this leg would stop witnessing the asset and would say so here
        // rather than pass quietly.
        let assets: Vec<Uuid> = seed
            .iter()
            .map(|row| uuid(row["asset_id"].as_str().expect("the row names its asset")))
            .collect();
        assert_ne!(
            assets[0], assets[1],
            "the pin's two rows name two assets: {seed:?}"
        );
        assert!(
            assets.iter().zip(&rows).all(|(asset, item)| asset != item),
            "no row's asset is its item's id: {seed:?}"
        );

        let rig = Rig::new(
            rows.iter()
                .zip(&assets)
                .map(|(item, asset)| (*item, *asset, 0)),
        );
        let inventory = serve(&rig).await;

        let activate = recording["activate"]["blocks"]
            .as_array()
            .expect("the recording's activate packet");
        assert_eq!(
            activate.len(),
            2,
            "one packet carried both rows: {activate:?}"
        );
        let items: Vec<Uuid> = activate
            .iter()
            .map(|block| uuid(block["item_id"].as_str().expect("the block names its item")))
            .collect();
        assert_eq!(
            items, rows,
            "the packet's blocks name the seeded rows, in order"
        );

        perform_gesture(
            &GestureJob {
                actor,
                items: items.clone(),
                active: true,
                slot: MoveSlot::none(),
            },
            &inventory,
        )
        .await;

        let bodies = rig.bodies();
        let methods: Vec<String> = bodies.iter().map(|body| term(body, "METHOD")).collect();
        assert_eq!(
            methods,
            ["GETITEM", "UPDATEITEM", "GETITEM", "UPDATEITEM"],
            "the pin's two reads and two writes, one block at a time: {bodies:?}"
        );
        assert_eq!(
            rig.held(),
            held_after(&recording["activate"]["rows_after"]),
            "the walk left the rows where the pin's left them after the activate"
        );

        let deactivate = recording["deactivate"]["blocks"]
            .as_array()
            .expect("the recording's deactivate packet");
        assert_eq!(
            deactivate.len(),
            1,
            "the deactivate packet named one row: {deactivate:?}"
        );
        let target = uuid(
            deactivate[0]["item_id"]
                .as_str()
                .expect("the block names its item"),
        );
        assert_eq!(target, rows[0], "the pin deactivated the first seeded row");

        perform_gesture(
            &GestureJob {
                actor,
                items: vec![target],
                active: false,
                slot: MoveSlot::none(),
            },
            &inventory,
        )
        .await;

        let bodies = rig.bodies();
        let methods: Vec<String> = bodies.iter().map(|body| term(body, "METHOD")).collect();
        assert_eq!(
            methods,
            [
                "GETITEM",
                "UPDATEITEM",
                "GETITEM",
                "UPDATEITEM",
                "GETITEM",
                "UPDATEITEM"
            ],
            "the deactivate added one read and one write: {bodies:?}"
        );
        assert_eq!(
            rig.held(),
            held_after(&recording["deactivate"]["rows_after"]),
            "the walk left the rows where the pin's left them after the deactivate"
        );
    }

    /// The recorded rows as the mock holds them: item, asset and flags, sorted by
    /// id the way [`Rig::held`] sorts, so the two read alike. The asset comes off
    /// the recording's own row and not off the seed the walk read, which is what
    /// makes the comparison a witness of the write and not of the read it began
    /// from.
    fn held_after(rows: &serde_json::Value) -> Vec<(Uuid, Uuid, u32)> {
        let rows = rows
            .as_array()
            .expect("the recording's rows after the packet");
        let mut held: Vec<(Uuid, Uuid, u32)> = rows
            .iter()
            .map(|row| {
                (
                    uuid(row["item_id"].as_str().expect("the row names its item")),
                    uuid(row["asset_id"].as_str().expect("the row names its asset")),
                    u32::try_from(row["flags"].as_i64().expect("the row names its flags"))
                        .expect("the flags fit"),
                )
            })
            .collect();
        held.sort_by_key(|(id, _, _)| *id);
        held
    }

    /// The next login's gesture list, read out of the rows the recorded packets
    /// actually wrote (Q929's third review, whose finding 2 stayed open because
    /// the comparison in `crates/ferroan-services/src/inventory/tests.rs` seeds a
    /// fresh store with the recording's rows and so witnesses the selection and
    /// the mapping but not the write).
    ///
    /// Both halves here are the real ones. The two packets walk over
    /// [`InventoryClient`] against Ferroan's own `POST /xinventory` —
    /// [`InventoryHttp::into_router`] over an [`InventoryStore`] on a copy of the
    /// shipped SQLite schema — seeded through that same connector with the
    /// recording's own rows. After each packet the list comes back through the
    /// chain the login takes: [`InventoryService::get_active_gestures`] behind the
    /// pin's `GetActiveGestures` (`XInventoryService.cs` 787), [`item_base`] as
    /// the connector's `BuildItem` builds it and [`fill_out_active_gestures`]
    /// (`crates/ferroan-services/src/login/response.rs` 668), compared as
    /// `(item_id, asset_id)` pairs against the recording's own rows after that
    /// packet.
    ///
    /// The rows at comparison time are therefore the rows the packets wrote, and a
    /// worker that posted the item's id in place of the asset puts the item id in
    /// the pair the viewer would be handed to play. The expectation is the
    /// recording's rows filtered by the pin's own selection criteria, read off the
    /// pin's statement and the recording's constants and not off `store.rs`:
    /// `SQLiteXInventoryData.cs` 210 selects `assetType = :type and flags = 1`
    /// and 213 binds `(int)AssetType.Gesture`, whose number the recording's
    /// constants block carries.
    #[tokio::test]
    async fn the_next_login_reads_the_pairs_the_recorded_packets_wrote() {
        let cases = cases();
        // A copy of the shipped schema, taken the way the services crate's own
        // inventory fixture takes it. The assertions below run under `caught`,
        // so the server is stopped and joined and the pool closed before the
        // guard removes the folder on a failing path as well as on a passing one.
        let dir = ferroan_testkit::TempDir::new("ferroan-gesture-save");
        let path = dir.path().join("XInventoryStore.db");
        std::fs::copy(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/db/sqlite/XInventoryStore.db"),
            &path,
        )
        .expect("copy the shipped schema");
        let pool = ferroan_db::open_sqlite_file(&path, &["XInventoryStore"])
            .await
            .expect("open the schema copy");
        let http = InventoryHttp::new(
            InventoryService::new(
                Arc::new(InventoryStore::open(pool).expect("the store opens")),
                false,
            ),
            false,
        );
        let reader = http.service();
        // The handle the teardown closes the pool through while the body owns
        // the service the router now holds.
        let closer = http.closer();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a port");
        let base = format!(
            "http://{}",
            listener.local_addr().expect("the bound address")
        );
        let (shutdown, stopped) = tokio::sync::oneshot::channel::<()>();
        let server = tokio::spawn(async move {
            axum::serve(listener, http.into_router())
                .with_graceful_shutdown(async move {
                    let _ = stopped.await;
                })
                .await
                .expect("serve the connector")
        });
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(30))
            .build()
            .expect("a client");
        let inventory = InventoryClient::new(&base, client).expect("the service names an endpoint");

        // The assertions run under `caught`, the pattern `main.rs`'s wiring test
        // and `tests/create_region.rs` set: a failed `expect` or `assert` is
        // caught at the poll boundary instead of unwinding past the teardown,
        // which would leave the server running with the store's pool open over a
        // folder the guard is removing. The body owns the recording's reads and
        // the two handles the walks go through.
        let outcome = ferroan_testkit::caught(async move {
            let toggles = &cases["gesture_toggles"];
            let agent = uuid(
                toggles["agent"]
                    .as_str()
                    .expect("the recording names its agent"),
            );
            let gesture_asset_type = cases["saved_item_asset"]["constants"]["asset_type_gesture"]
                .as_i64()
                .expect("the recording's constants name the gesture asset type");
            assert_eq!(
                gesture_asset_type, 21,
                "the pin's run records AssetType.Gesture as 21, the number \
                 SQLiteXInventoryData.cs 213 binds"
            );
            let seed = toggles["seed"]
                .as_array()
                .expect("the recording seeds two rows");
            assert_eq!(seed.len(), 2, "the pin ran two rows: {seed:?}");
            for row in seed {
                assert!(
                    inventory
                        .add_item(&seeded_item(row))
                        .await
                        .expect("the add reaches the service"),
                    "the service took the recording's seeded row"
                );
            }

            let activate = toggles["activate"]["blocks"]
                .as_array()
                .expect("the recording's activate packet");
            let items: Vec<Uuid> = activate
                .iter()
                .map(|block| uuid(block["item_id"].as_str().expect("the block names its item")))
                .collect();
            perform_gesture(
                &GestureJob {
                    actor: agent,
                    items,
                    active: true,
                    slot: MoveSlot::none(),
                },
                &inventory,
            )
            .await;
            assert_pairs(
                &reader,
                agent,
                &toggles["activate"]["rows_after"],
                gesture_asset_type,
                "the activate",
            )
            .await;

            let deactivate = toggles["deactivate"]["blocks"]
                .as_array()
                .expect("the recording's deactivate packet");
            assert_eq!(
                deactivate.len(),
                1,
                "the deactivate packet named one row: {deactivate:?}"
            );
            let target = uuid(
                deactivate[0]["item_id"]
                    .as_str()
                    .expect("the block names its item"),
            );
            perform_gesture(
                &GestureJob {
                    actor: agent,
                    items: vec![target],
                    active: false,
                    slot: MoveSlot::none(),
                },
                &inventory,
            )
            .await;
            assert_pairs(
                &reader,
                agent,
                &toggles["deactivate"]["rows_after"],
                gesture_asset_type,
                "the deactivate",
            )
            .await;

            // The deactivated row is out of the login list, so its own row comes back
            // through the connector: the write of it is witnessed here and not only in
            // the activate step's pair.
            let recorded = toggles["deactivate"]["rows_after"]
                .as_array()
                .expect("the recording's rows after the packet")
                .iter()
                .find(|row| {
                    uuid(row["item_id"].as_str().expect("the row names its item")) == target
                })
                .expect("the deactivated row is among them");
            let row = inventory
                .get_item(agent, target)
                .await
                .expect("the read reaches the service")
                .expect("the deactivated row stands");
            assert_eq!(
                row.flags, 0,
                "the row the deactivate named is out of the store's selection"
            );
            assert_eq!(
                row.asset_id,
                uuid(
                    recorded["asset_id"]
                        .as_str()
                        .expect("the row names its asset")
                ),
                "and still carries the recording's asset, which the list no longer shows"
            );
        })
        .await;
        // Stop the server and join it, then close the pool, before the cleanup,
        // on both paths. The runtime is still the test's own and drives sqlx's
        // connection tasks, and `finish` then proves the folder is gone or
        // re-raises the body's own failure once it is.
        shutdown.send(()).expect("the server takes the signal");
        tokio::time::timeout(Duration::from_secs(30), server)
            .await
            .expect("the server stops inside the test's own patience")
            .expect("the server task does not panic");
        closer.close().await;
        dir.finish(outcome);
    }

    /// The pairs the next login reads, against the pairs the recording's rows leave
    /// active. Both sides sorted: the store's selection carries no `ORDER BY`
    /// (`crates/ferroan-services/src/inventory/store.rs` 700-713), so the rows come
    /// back in the engine's order and the comparison is of a set and not of a
    /// sequence.
    async fn assert_pairs(
        service: &InventoryService,
        agent: Uuid,
        rows_after: &serde_json::Value,
        gesture_asset_type: i64,
        step: &str,
    ) {
        let views = service
            .get_active_gestures(agent)
            .await
            .expect("the selection");
        let mut read: Vec<(String, String)> =
            fill_out_active_gestures(Some(&views.into_iter().map(item_base).collect::<Vec<_>>()))
                .into_iter()
                .map(|hash| (hash.item_id, hash.asset_id))
                .collect();
        read.sort();

        let mut expected: Vec<(String, String)> = rows_after
            .as_array()
            .unwrap_or_else(|| panic!("{step} records the rows the packet updated"))
            .iter()
            .filter(|row| {
                row["asset_type"].as_i64() == Some(gesture_asset_type)
                    && row["flags"].as_i64() == Some(1)
            })
            .map(|row| {
                (
                    row["item_id"]
                        .as_str()
                        .expect("the row names its item id")
                        .to_string(),
                    row["asset_id"]
                        .as_str()
                        .expect("the row names its asset id")
                        .to_string(),
                )
            })
            .collect();
        expected.sort();

        assert_eq!(
            read, expected,
            "the next login's gesture list after {step} carries the pairs the \
             packets left in the store"
        );
    }

    /// One recorded seed row as the item [`InventoryClient::add_item`] posts: the
    /// ten fields the recording names, and the services crate's own filler for the
    /// rest (`crates/ferroan-services/src/inventory/tests.rs` 81-105), which take
    /// no part in the selection — `avatarID`, `assetType` and `flags`, per
    /// `SQLiteXInventoryData.cs` 210 — and none in the pair. No folder row is
    /// needed for the recording's folder: the pin's plugin stores without
    /// validating and so does this service
    /// (`crates/ferroan-services/src/inventory/service.rs` 1255).
    fn seeded_item(row: &serde_json::Value) -> InvItem {
        InvItem {
            id: uuid(row["item_id"].as_str().expect("the row names its item id")),
            asset_id: uuid(
                row["asset_id"]
                    .as_str()
                    .expect("the row names its asset id"),
            ),
            folder: uuid(row["folder"].as_str().expect("the row names its folder")),
            name: row["name"]
                .as_str()
                .expect("the row names its name")
                .to_string(),
            description: row["description"]
                .as_str()
                .expect("the row names its description")
                .to_string(),
            asset_type: row["asset_type"]
                .as_i64()
                .expect("the row names its asset type") as i32,
            inv_type: row["inv_type"]
                .as_i64()
                .expect("the row names its inv type") as i32,
            current_permissions: row["permissions"]
                .as_i64()
                .expect("the row names its permissions") as u32,
            next_permissions: 0,
            everyone_permissions: 0,
            base_permissions: 0,
            group_permissions: 0,
            flags: row["flags"].as_i64().expect("the row names its flags") as u32,
            creator_id: "creator".to_string(),
            creator_data: String::new(),
            owner: uuid(row["owner"].as_str().expect("the row names its owner")),
            group_id: Uuid::nil(),
            group_owned: false,
            sale_price: 99,
            sale_type: 0,
            creation_date: 2000,
            experience_id: Uuid::nil(),
        }
    }

    /// A `MakeWriter` collecting everything the subscriber formats, as
    /// `terrain_save.rs`'s capture harness does, so the module's two null-branch
    /// lines are observed facts and not a timing claim.
    #[derive(Clone, Default)]
    struct CapturedLines(Arc<Mutex<Vec<u8>>>);

    impl std::io::Write for CapturedLines {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for CapturedLines {
        type Writer = CapturedLines;

        fn make_writer(&'a self) -> CapturedLines {
            self.clone()
        }
    }

    /// The module's two null-branch lines, at the pin's own levels and its own
    /// wording: a warning on the activate side (93-94, `LogWarning`) and an error
    /// on the deactivate one (108-109, `LogError`). Neither is a bound and neither
    /// refuses a packet — the pin answers nothing either way — so neither is a diag
    /// readout, and the only witness either has is the log.
    ///
    /// The pin names `client.Name` at both and this path carries an agent id by the
    /// time the job is built, so the id takes the name's place; the assertion is on
    /// the words around it and on the level, which are the pin's.
    #[tokio::test]
    async fn the_null_branch_writes_the_pins_two_lines_at_their_own_levels() {
        let lines = CapturedLines::default();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(lines.clone())
            .with_max_level(tracing::Level::DEBUG)
            .finish();
        let _guard = ferroan_testkit::log_capture::set_default(subscriber);

        let absent = Uuid::from_u128(0x929_0150);
        let rig = Rig::new(Vec::new());
        let inventory = serve(&rig).await;
        perform_gesture(&job(vec![absent], true), &inventory).await;
        perform_gesture(&job(vec![absent], false), &inventory).await;

        let written: Vec<String> = captured(&lines)
            .lines()
            .filter(|line| line.contains("Unable to find gesture"))
            .map(str::to_owned)
            .collect();
        assert_eq!(written.len(), 2, "one line per miss: {written:?}");
        assert!(
            written[0].contains("WARN") && written[0].contains("to activate"),
            "the activate side warns, in the pin's words: {}",
            written[0]
        );
        assert!(
            written[1].contains("ERROR") && written[1].contains("to deactivate"),
            "the deactivate side errors: {}",
            written[1]
        );
        for line in &written {
            assert!(
                line.contains(&absent.to_string()),
                "the line names the id it could not find: {line}"
            );
            assert!(
                line.contains(&ACTOR.to_string()),
                "and the principal it looked under, in place of the pin's client name: {line}"
            );
        }
    }

    /// Everything the subscriber has formatted so far, for an assertion whose
    /// failure has to say which line was missing rather than that one was.
    fn captured(lines: &CapturedLines) -> String {
        String::from_utf8(
            lines
                .0
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .clone(),
        )
        .expect("the subscriber formats UTF-8")
    }
}
