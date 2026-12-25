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
//   Source/OpenSim.Region.CoreModules/Avatar/Attachments/AttachmentsModule.cs
//     (RezAttachments 399–544: the gates 401–402, 404–408 and 410–416, the skipped
//      IAttachmentsService block 421–449, the appearance read 451, the NPC
//      branch 453–487, the item id list 489–493, `GetMultipleItems` 495–497 and
//      the loop 499–542 with its two removals at 505 and 511 and its
//      `RezSingleAttachmentFromInventoryInternal` call at 534)
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//     (CompleteMovement 2325 and its attachment block 2531–2546, IsRealLogin
//      1694–1697)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The walk runs off the frame thread (D39) and one per avatar
// (`region.attachment-walks`); the gates are the frame's and answer through
// `TerrainFrame::attachment_walk`. See docs/found/Q571e1.md.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! `AttachmentsModule.RezAttachments`'s walking half (Q571e1, P2.13e1): the
//! arrival that fetches an arriving avatar's worn items in one call and rezzes
//! the ones the inventory answers.
//!
//! The gates are the frame's, because every one of them reads state only the
//! frame holds; what is here is 495's `GetMultipleItems` and the loop over its
//! answer, which need I/O and so cannot run on the frame thread (D39). The
//! region starts one walk per avatar from the arrival the circuit raises, and a
//! second for the same avatar is refused while the first runs
//! ([`AttachmentWalks`]), because the pin's own two cannot overlap: its
//! `CompleteMovement` runs on the scene's thread and `RezAttachments` is a
//! synchronous call inside it.
//!
//! The loop rezzes through [`TerrainFrame::rez_object`] and not through the
//! frame's own attach, which is the pin's order: 534 calls
//! `RezSingleAttachmentFromInventoryInternal`, whose 1303 call is
//! `InventoryAccessModule.RezObject` — the module that reads the item and its
//! asset — and whose seat is `AttachObjectInternal` at 1359. Ferroan splits
//! that the same way: the worker reads, the frame seats.
//!
//! The fetch is one call for every row and not one per row, as 490's comment
//! says ("Let's get all items at once, so they get cached"), and a row the
//! answer does not hold or holds for another owner leaves the appearance at
//! 505 and 511 before the loop goes on. One bad row therefore never stops the
//! others, and none of them can stop the login: the walk is a task of its own
//! and the arrival the circuit answers is not behind it.

use ferroan_scene::TerrainFrame;
use ferroan_scene::attachments::{self, AttachmentWalk};
use ferroan_scene::inventory_rez::{AttachmentRez, RezObjectRequest};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex;
use tokio::task::JoinHandle;
use uuid::Uuid;

use crate::inventory::InventoryClient;

/// Walks one avatar may have in flight ([`AttachmentWalks`]). One, because the
/// pin's two cannot overlap: `CompleteMovement` runs on the scene's thread and
/// `RezAttachments` (399) is a synchronous call inside it, so a second firing
/// for one presence waits for the first. A region with a frame thread and a
/// service call between them cannot rest on that, so the second is refused and
/// reported under `region.attachment-walks`
/// ([docs/limits/region.attachment-walks.md](../../../docs/limits/region.attachment-walks.md)).
pub const ATTACHMENT_WALKS: usize = 1;

/// The walks in flight, keyed by the avatar that raised them.
///
/// The shape is `ferroan_region::simulation`'s admission book (Q450b): a handle
/// per walk, finished ones dropped on the next read, the cap tested under one
/// hold of the book, and [`AttachmentWalks::end`] aborting and awaiting at the
/// avatar's departure so a walk cannot outlive the presence it rezzes for.
#[derive(Default)]
pub struct AttachmentWalks {
    running: Mutex<HashMap<Uuid, Vec<JoinHandle<()>>>>,
}

impl AttachmentWalks {
    /// Start one walk for `agent`, or refuse it while one runs.
    ///
    /// The hold spans the spawn and the refusal: `tokio::spawn` takes no lock
    /// this module holds and `ferroan_diag::refuse` takes none of it either, so
    /// one hold answers both, and a cap of one is only a cap if the test and
    /// the append are the same moment.
    pub fn start(&self, frame: Arc<TerrainFrame>, inventory: InventoryClient, agent: Uuid) -> bool {
        let mut running = self
            .running
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let queued = running.entry(agent).or_default();
        queued.retain(|handle| !handle.is_finished());
        if queued.len() >= ATTACHMENT_WALKS {
            ferroan_diag::refuse(
                ferroan_diag::REGION_ATTACHMENT_WALKS,
                ferroan_diag::Kind::Hard,
                ATTACHMENT_WALKS as u64,
                queued.len().saturating_add(1) as u64,
                "attachment-walk",
            );
            return false;
        }
        let handle = tokio::spawn(walk(frame, inventory, agent));
        queued.push(handle);
        true
    }

    /// End every walk this book holds for `agent` and wait for each to stop.
    ///
    /// The avatar's departure calls this, as the admission book's own end does:
    /// a walk still holding the frame's answer for a presence that has left
    /// would post its rezzes to a frame that no longer holds the viewer.
    pub async fn end(&self, agent: Uuid) {
        let handles = self
            .running
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .remove(&agent)
            .unwrap_or_default();
        for handle in &handles {
            handle.abort();
        }
        for handle in handles {
            let _ = handle.await;
        }
    }

    /// Walks this book holds for `agent`, finished ones included. Test-only:
    /// the count is how a witness tells a refused walk from one that never
    /// started, which the answer to [`Self::start`] cannot.
    #[cfg(test)]
    pub fn held(&self, agent: Uuid) -> usize {
        self.running
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .get(&agent)
            .map_or(0, |queued| {
                queued.iter().filter(|handle| !handle.is_finished()).count()
            })
    }

    /// Keys the book holds, walks' finished ones included. Test-only, and for
    /// the reason [`Self::held`] is: `held` reads the handles under one key, so
    /// a key whose vec is empty answers the same zero as an absent one, and a
    /// departure that dropped the handles without the key would leave one entry
    /// per avatar the region ever took.
    #[cfg(test)]
    pub fn keys(&self) -> usize {
        self.running
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .len()
    }
}

/// The inventory client one arrival walk fetches with (Q571e1), built the way
/// the region's rez worker builds its own (`crates/ferroan-region/src/startup.rs`):
/// no redirects and a 30 s timeout.
///
/// `None` is a region with no `[InventoryService] InventoryServerURI`, or a
/// transport that refused to build. No walk is started for it, which is the
/// pin's null connector at 495–497 answering nothing rather than a walk that
/// fetched nothing.
pub fn inventory_client(inventory_server_uri: &str) -> Option<InventoryClient> {
    let http = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .ok()?;
    InventoryClient::new(inventory_server_uri, http)
}

/// `RezAttachments` 495–542: one fetch for every row, then the loop.
async fn walk(frame: Arc<TerrainFrame>, inventory: InventoryClient, agent: Uuid) {
    // 401–402, 404–408, 410–416 and 451 answered by the frame, with 2532's
    // real-login test in front of them. A frame that has stopped or refuses
    // answers nothing, as the pin's null module does at 2534.
    let plan = match frame.attachment_walk(agent) {
        Ok(pending) => match pending.wait().await {
            Ok(plan) => plan,
            Err(error) => {
                tracing::debug!(
                    "ferroan-region: the attachment walk for {agent} was refused: {error}"
                );
                return;
            }
        },
        Err(error) => {
            tracing::debug!(
                "ferroan-region: the attachment walk for {agent} was not posted: {error}"
            );
            return;
        }
    };
    let items = match plan {
        // 2547's else arm, 401's gate, 410–416's skip and 453–487's NPC
        // branch. Each has already said why on the frame thread where the pin
        // says it, so this side adds no line.
        AttachmentWalk::NotRealLogin
        | AttachmentWalk::Disabled
        | AttachmentWalk::AlreadyRezzed
        | AttachmentWalk::Npc => return,
        AttachmentWalk::Walk { items } => items,
    };
    // Project the walk's rows to (point, item) pairs: the item is an option
    // because the reader's parse emits the pin's clear rows (406) beside
    // stored ones, but the door projects every model record as a stored item
    // and the model never keeps a clear, so no row here carries None. The
    // projection keeps the id list, the loop's rows and the fetch's answers
    // in step as one list.
    let rows: Vec<(i32, Uuid)> = items
        .iter()
        .filter_map(|row| row.item.map(|item| (row.point, item)))
        .collect();
    // 489–493's id list, in the rows' own order. An empty list is 495 over a
    // zero-length array, which answers an empty collection and walks nothing.
    if rows.is_empty() {
        return;
    }
    let ids: Vec<Uuid> = rows.iter().map(|(_, item)| *item).collect();
    let asked = ids.len();
    // 495–497: `GetMultipleItems`, and the null answer's return. A transport
    // failure is the same return: the pin's connector answers null on an
    // outage (`CheckReturn` false), and rezzing from rows this side could not
    // read would lift appearances the inventory did not refuse.
    let fetched = match inventory.items(agent, &ids).await {
        Ok(Some(rows)) => rows,
        Ok(None) => {
            tracing::debug!(
                "ferroan-region: the attachment fetch for {agent} answered nothing; the {asked} rows stay in the appearance"
            );
            return;
        }
        Err(error) => {
            tracing::warn!(
                "ferroan-region: the attachment fetch for {agent} failed: {error}; the {asked} rows stay in the appearance"
            );
            return;
        }
    };
    // 499–542. A short answer is the pin's own `IndexOutOfRangeException` at
    // 501, whose caller catches nothing; this side stops at the rows it has and
    // says so, because a row it cannot answer is a row it cannot lift, and a
    // walk that indexed past the answer would lift one that was.
    let answered = fetched.len();
    if answered != asked {
        tracing::warn!(
            "ferroan-region: the attachment fetch for {agent} answered {answered} of {asked} items; the rest stay in the appearance"
        );
    }
    for ((point, row_item), answer) in rows.iter().zip(fetched.iter()) {
        let Some(item) = answer else {
            // 502–507: the item the inventory does not hold.
            let missing = *row_item;
            tracing::error!(
                "[ATTACHMENTS MODULE]: inventory item {missing} not found, removing from {agent} appearance"
            );
            lift(&frame, agent, *point, *row_item).await;
            continue;
        };
        // 508–513: the item another avatar holds. `InventoryAccessModule`'s
        // `RezObject` 924 — `item.Owner = remoteClient.AgentId` — has not run
        // for this item yet, so the owner is the one the inventory answered with.
        if item.owner != agent {
            let foreign = *row_item;
            tracing::error!(
                "[ATTACHMENTS MODULE]: inventory item {foreign} has wrong owner, removing from {agent} appearance"
            );
            lift(&frame, agent, *point, *row_item).await;
            continue;
        }
        // 522–541: the internal, whose 1303 `RezObject` is the worker's. 534
        // passes `append` true and the appearance row's raw point, which
        // `AttachObjectInternal` masks at 632; the request carries the masked
        // one, because its field is a `u8` and the mask is what makes the
        // narrowing lossless. The seat masks again inside
        // `attach_object_internal`, as the pin's 1486 masks before the call and
        // 632 inside it.
        let request = RezObjectRequest {
            agent,
            item_id: *row_item,
            group: Uuid::nil(),
            ray_start: [0.0; 3],
            ray_end: [0.0; 3],
            ray_target: Uuid::nil(),
            ray_end_is_intersection: true,
            rez_selected: false,
            attachment: Some(AttachmentRez {
                point: (*point & i32::from(attachments::POINT_MASK)) as u8,
                append: true,
            }),
        };
        // 536–541's `catch` has no counterpart, and neither does this arm
        // today: `TerrainFrame::rez_object` answers `Ok` on every path, a full
        // queue reporting its own id and a closed one logging inside that call.
        // The two failures the pin's catch would see — an item the worker could
        // not read and a seat that refused — happen after the post, inside the
        // rez, and are logged there, as the pin's own null `RezObject` is at
        // 1311–1323. The arm stays because that call is `pub` and answers a
        // `Result`, and a refusal it gains must not stop the loop's other rows.
        if let Err(error) = frame.rez_object(request) {
            let refused = *row_item;
            tracing::warn!(
                "ferroan-region: attachment item {refused} was not posted for {agent}: {error}"
            );
        }
    }
}

/// 505 and 511's `sp.Appearance.RemoveAttachment(attachPoint, itemID)`. The pin
/// drops the answer, and so does this: a row the appearance no longer holds is
/// the same lift.
async fn lift(frame: &TerrainFrame, agent: Uuid, point: i32, item: Uuid) {
    match frame.remove_stored_attachment(agent, point, item) {
        Ok(pending) => {
            let _ = pending.wait().await;
        }
        Err(error) => {
            let stuck = item;
            tracing::warn!(
                "ferroan-region: the appearance row for item {stuck} was not lifted for {agent}: {error}"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn agent(tail: u128) -> Uuid {
        Uuid::from_u128(0x571e_2000_0000_4000_8000_0000_0000_0000 | tail)
    }

    /// A frame the walk can post its plan request to, and an inventory client
    /// pointed at a port nothing listens on: the plan answers `NotRealLogin`
    /// for a frame with no presence, so the fetch is never reached and the
    /// task ends. Neither is the subject below — the book is.
    fn rig() -> (Arc<TerrainFrame>, InventoryClient) {
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();
        let inventory = InventoryClient::new("http://127.0.0.1:9", http).unwrap();
        (frame, inventory)
    }

    /// [`ATTACHMENT_WALKS`]'s one walk per avatar, read off the book and not
    /// off the answer alone: `start` answers false for a refusal and the book
    /// says whether a handle was appended anyway. Both halves are read because
    /// a book that appended on a refusal and one that never appended would
    /// answer the same false.
    ///
    /// The two starts are not separated by an await, so neither spawned task
    /// has run: `tokio::spawn` schedules and the test body owns the thread
    /// until it yields. That is what makes the cap deterministic — a walk this
    /// side answers in one frame round trip, and a test that yielded between
    /// the two calls would be racing the frame thread for the right answer.
    #[tokio::test]
    async fn a_second_walk_for_one_avatar_is_refused_while_the_first_runs() {
        let (frame, inventory) = rig();
        let walks = AttachmentWalks::default();
        let avatar = agent(0x00a1);

        assert!(walks.start(Arc::clone(&frame), inventory.clone(), avatar));
        assert!(
            !walks.start(Arc::clone(&frame), inventory.clone(), avatar),
            "the second start for the same avatar is refused while one runs"
        );
        assert_eq!(
            walks.held(avatar),
            1,
            "and no handle was appended for the refusal"
        );
        let report = ferroan_diag::render();
        assert!(
            report.contains(
                "limit region.attachment-walks hard refuse configured=1 observed=2 route=attachment-walk"
            ),
            "the refusal leaves a readout under its own id: {report}"
        );

        walks.end(avatar).await;
        assert_eq!(walks.held(avatar), 0, "the departure took the walk");
        assert!(
            walks.start(Arc::clone(&frame), inventory, avatar),
            "a relogin after the departure is admitted, which is the case 2374–2381 cannot reach on the pin"
        );
        walks.end(avatar).await;
    }

    /// The book is keyed by the avatar and not by the region: one arrival does
    /// not stop another's, and `end` for one leaves the other's walk running.
    #[tokio::test]
    async fn one_avatar_s_walk_does_not_stop_another_s() {
        let (frame, inventory) = rig();
        let walks = AttachmentWalks::default();
        let first = agent(0x00b1);
        let second = agent(0x00b2);

        assert!(walks.start(Arc::clone(&frame), inventory.clone(), first));
        assert!(
            walks.start(Arc::clone(&frame), inventory.clone(), second),
            "the bound is per avatar"
        );
        assert_eq!(walks.held(first), 1);
        assert_eq!(walks.held(second), 1);

        walks.end(first).await;
        assert_eq!(walks.held(first), 0);
        assert_eq!(
            walks.held(second),
            1,
            "one departure ends its own walk and no other's"
        );
        assert!(
            !walks.start(Arc::clone(&frame), inventory, second),
            "and the second avatar's own walk still holds its slot"
        );
        walks.end(second).await;
        assert_eq!(walks.held(second), 0);
    }

    /// A walk for an avatar the book has never held reports nothing and ends
    /// nothing: `end` is the departure's, and a departure for an agent no walk
    /// was started for must not panic or hold. The second half is the one the
    /// book is for. `end` takes the key and not only the handle under it, which
    /// [`Self::held`] cannot show, because an empty vec and an absent key answer
    /// the same zero — and a key left behind grows one entry per avatar the
    /// region ever took, which is the map this bound exists to keep bounded.
    #[tokio::test]
    async fn ending_an_avatar_takes_its_key_off_the_book() {
        let walks = AttachmentWalks::default();
        let avatar = agent(0x00c1);

        walks.end(avatar).await;
        assert_eq!(walks.held(avatar), 0);
        assert_eq!(
            walks.keys(),
            0,
            "an ending for a key the book holds nothing for"
        );

        let (frame, inventory) = rig();
        assert!(walks.start(Arc::clone(&frame), inventory, avatar));
        assert_eq!(walks.held(avatar), 1, "the start appended the walk");
        assert_eq!(walks.keys(), 1);

        walks.end(avatar).await;
        assert_eq!(
            walks.keys(),
            0,
            "the departure took the key, and not only the handle under it"
        );
        assert_eq!(walks.held(avatar), 0);
    }

    /// The client one walk fetches with is built the way the rez worker builds
    /// its own: no redirects, a 30 s timeout, and the service's `/xinventory`
    /// endpoint. An empty `[InventoryService] InventoryServerURI` — every stock
    /// region — answers `None`, and no walk is started for it, which is the
    /// pin's null connector answering nothing at 495–497 rather than a walk
    /// that fetched nothing.
    #[test]
    fn the_walk_s_inventory_client_is_the_regions_or_nothing() {
        assert!(
            inventory_client("").is_none(),
            "an empty URI builds no client"
        );
        assert!(
            inventory_client("http://127.0.0.1:9/").is_some(),
            "and a configured one builds a client"
        );
        assert_eq!(
            InventoryClient::endpoint("http://127.0.0.1:9/"),
            "http://127.0.0.1:9/xinventory",
            "and the endpoint the client posts to is the service's own"
        );
    }
}
