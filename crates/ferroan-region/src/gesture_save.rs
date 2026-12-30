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
/// that fails does not stop the ones behind it, which is what the pin's null
/// branch does at 92-94: it logs and returns out of the *method*, and the
/// handler's loop raises the next block's event regardless. A throw from
/// `UpdateItem` is the one thing that would differ — at the pin it escapes the
/// handler and skips the remaining blocks, because neither `HandleActivateGestures`
/// nor the module catches; here a transport failure lands in the `Err` arm below
/// and the walk goes on. `docs/found/Q929.md` records the difference and why no
/// fix is offered: the module's `Err` arm has no caller that could see it.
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
            Err(error) => tracing::warn!(
                "ferroan-region: the inventory update of gesture {id} for {} failed: {error}; the pin's connector rethrows and the packet's handler ends there",
                job.actor
            ),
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
    use ferroan_scene::inventory_ops::{GestureJob, MoveSlot};
    use uuid::Uuid;

    use super::{ACTIVE_GESTURE_FLAG, perform_gesture};
    use crate::inventory::InventoryClient;

    /// The walk's principal, as the circuit's own agent: `client.AgentId` at
    /// `GesturesModule.cs` 86 and 101, and never an id the packet carries —
    /// `ActivateGestures` has no agent field beyond `AgentData.AgentID`, which the
    /// circuit has already compared against the session.
    const ACTOR: Uuid = Uuid::from_u128(0x929_0001);
    /// The read-back's asset and folder, which the walk posts back unchanged.
    const ASSET: Uuid = Uuid::from_u128(0x929_0040);
    const FOLDER: Uuid = Uuid::from_u128(0x929_0041);

    fn lock<T>(cell: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
        cell.lock().unwrap_or_else(|poison| poison.into_inner())
    }

    /// One mock inventory service over the two calls the module's two methods make
    /// and nothing else: `GETITEM`, answered from the rows the test holds, and
    /// `UPDATEITEM`, whose `Flags` the mock stores so a second walk reads what the
    /// first wrote. Every body is recorded in order.
    ///
    /// The three knobs are the three roads the pin's connector takes to the
    /// module's one `if (item != null)` at 87 and to the discarded answer at 90: an
    /// id on [`Rig::item_fail`] answers a nonzero status, which is the transport
    /// failure `MakePostDicRequest` rethrows past its own retry and the connector
    /// catches at 550-555; `update_answer` false is `CheckReturn`'s false; and an
    /// id the rows lack is the null a missing row answers.
    #[derive(Clone)]
    struct Rig {
        rows: Arc<Mutex<HashMap<Uuid, u32>>>,
        recorded: Arc<Mutex<Vec<String>>>,
        /// The ids whose `GETITEM` answers 500. Per id and not per rig, because the
        /// road this witnesses is one item's read failing and the next one's not.
        item_fail: Arc<Mutex<Vec<Uuid>>>,
        update_status: Arc<Mutex<u16>>,
        update_answer: Arc<Mutex<bool>>,
    }

    impl Rig {
        fn new(rows: impl IntoIterator<Item = (Uuid, u32)>) -> Self {
            Self {
                rows: Arc::new(Mutex::new(rows.into_iter().collect())),
                recorded: Arc::default(),
                item_fail: Arc::default(),
                update_status: Arc::new(Mutex::new(200)),
                update_answer: Arc::new(Mutex::new(true)),
            }
        }

        fn bodies(&self) -> Vec<String> {
            lock(&self.recorded).clone()
        }

        /// The rows as the mock holds them, ordered by id so the assertion reads as
        /// a set and not as the order the mock's hash happens to iterate in.
        fn held(&self) -> Vec<(Uuid, u32)> {
            let mut rows: Vec<(Uuid, u32)> = lock(&self.rows)
                .iter()
                .map(|(id, flags)| (*id, *flags))
                .collect();
            rows.sort_by_key(|(id, _)| *id);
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
                            match lock(&rig.rows).get(&id).copied() {
                                Some(flags) if !failing => (status, item_reply(id, flags)),
                                _ => (status, refusal()),
                            }
                        }
                        "UPDATEITEM" => {
                            let status = *lock(&rig.update_status);
                            let answer = *lock(&rig.update_answer);
                            // The row moves only when the service both answered and
                            // said it did: a nonzero status never reaches
                            // `InventoryService.update_item`'s `CheckReturn`, and a
                            // false one reaches `store_item` no further.
                            if status == 200 && answer {
                                let flags: u32 = term(&body, "Flags").parse().unwrap_or(0);
                                lock(&rig.rows).insert(id, flags);
                            }
                            (
                                StatusCode::from_u16(status).unwrap_or(StatusCode::OK),
                                result(answer),
                            )
                        }
                        other => (
                            StatusCode::OK,
                            format!("<!-- the mock was asked for {other} -->"),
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

    /// A `GETITEM` answer's `item` map, carrying every field [`build_item`] reads
    /// so the update the walk posts is a row and not a row of defaults. The owner
    /// is the principal the mock was asked under, which is what the pin's
    /// read-back hands to `UpdateItem` unchanged.
    fn item_reply(id: Uuid, flags: u32) -> String {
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
            asset = ASSET,
            id = id,
            owner = ACTOR,
            folder = FOLDER,
            flags = flags,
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
        let rig = Rig::new([(first, 2), (second, 0)]);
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
        assert_eq!(rig.held(), vec![(first, 3), (second, 1)]);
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
        let rig = Rig::new([(row, 3)]);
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
        assert_eq!(rig.held(), vec![(row, 2)]);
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
        let rig = Rig::new([(held, 0)]);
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
            vec![(held, 1)],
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
        let rig = Rig::new([(first, 0), (second, 0)]);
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
        assert_eq!(rig.held(), vec![(first, 0), (second, 1)]);
    }

    /// The update's two roads, both of which the pin discards: 90's answer is not
    /// read, so a `False` is `CheckReturn`'s and a nonzero status is the rethrow
    /// `MakePostDicRequest` makes past its own retry. Neither stops the walk, and
    /// neither moves a row — the second is the divergence `perform_gesture`'s doc
    /// names, where the pin's throw would escape the handler and skip the block
    /// behind it.
    #[tokio::test]
    async fn a_refused_or_failed_update_is_discarded_and_the_walk_goes_on() {
        let first = Uuid::from_u128(0x929_0140);
        let second = Uuid::from_u128(0x929_0141);
        for (what, status, answer) in [
            ("a refused update", 200, false),
            ("a failed update", 500, true),
        ] {
            let rig = Rig::new([(first, 0), (second, 0)]);
            *lock(&rig.update_status) = status;
            *lock(&rig.update_answer) = answer;
            let inventory = serve(&rig).await;

            perform_gesture(&job(vec![first, second], true), &inventory).await;

            let bodies = rig.bodies();
            let methods: Vec<String> = bodies.iter().map(|body| term(body, "METHOD")).collect();
            assert_eq!(
                methods,
                ["GETITEM", "UPDATEITEM", "GETITEM", "UPDATEITEM"],
                "{what} stopped the walk at the item behind it: {bodies:?}"
            );
            assert_eq!(
                rig.held(),
                vec![(first, 0), (second, 0)],
                "{what} moved no row, which is what the pin's discarded answer means"
            );
        }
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
