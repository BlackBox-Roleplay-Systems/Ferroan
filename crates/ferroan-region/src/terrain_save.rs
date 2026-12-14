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
//   Source/OpenSim.Region.CoreModules/World/Terrain/TerrainModule.cs
//     (EventManager_OnTerrainTick 949-971)
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//     (SaveTerrain 2284-2286, m_update_terrain 388 and its
//      UpdateTerrainEveryNFrames read 1158, the frame loop's terrain
//      frames 1769-1777)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
//     (TerrainModule.cs is byte-identical at the Pin8 c401bceecd the Q382
//      row cites, and Scene.cs's frame loop and m_update_terrain differ
//      only in line number; the cited code was read at Pin10)
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's terrain store worker (Q382, P2.0e4.4b).
//!
//! One task drains the save channel the frame's terrain tick fills every
//! `UpdateTerrainEveryNFrames` frames, the way `take_drive` drains the copy
//! channel. Each job is one tainted heightmap — `EventManager_OnTerrainTick`'s
//! body (`TerrainModule.cs` 949–971 at Pin10): the worker opens the region
//! store and runs `save_terrain_on_tick`, which clears the copy's save flag
//! and replaces the region's `terrain` row, the write `Scene.SaveTerrain`
//! makes (`Scene.cs` 2284–2286), revision 23, delete then insert. The pin
//! runs the same body synchronously on the frame thread under `_modifyLock`;
//! Ferroan's frame thread does no I/O (D6), so the write is a task of its
//! own and the pin's gate covers the hand-off instead (`frame.rs`
//! `terrain_tick`).
//!
//! A failed open or write is logged and the worker keeps draining, as the
//! pin's `TriggerTerrainTick` catch logs a failed delegate and continues
//! (`EventManager.cs` 1509–1528). The save flag was cleared at the hand-off,
//! so a failed write is not retried on the next tick, as the pin's is not.
//! The worker stops when the frame drops its sender; a job already queued is
//! still stored, the channel delivering it before the close.

use ferroan_db::{Backend, Pool};
use ferroan_scene::{Heightmap, ObjectStoreKind, save_terrain_on_tick};
use uuid::Uuid;

use crate::config::ObjectStore;

/// Spawn the store worker. It drains `inbox` until the frame drops its
/// sender, then stops.
pub fn spawn(
    inbox: tokio::sync::mpsc::Receiver<Heightmap>,
    store: ObjectStore,
    region: Uuid,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move { run(inbox, store, region).await })
}

async fn run(mut inbox: tokio::sync::mpsc::Receiver<Heightmap>, store: ObjectStore, region: Uuid) {
    while let Some(mut map) = inbox.recv().await {
        if let Err(error) = save(&store, region, &mut map).await {
            tracing::error!("ferroan-region: terrain save for region {region}: {error}");
        }
    }
}

/// One job: open the region store and store the map's row, as the tick's
/// `SaveTerrain` does. The pool is opened and closed per job, as the backup
/// writer's is (`objects.rs` `write_batch`), and the answer is whether the
/// job's save flag was set: a clean map stores nothing.
async fn save(store: &ObjectStore, region: Uuid, map: &mut Heightmap) -> Result<bool, String> {
    let backend = match store.kind {
        ObjectStoreKind::Sqlite => Backend::Sqlite,
        ObjectStoreKind::Mysql => Backend::Mysql,
        ObjectStoreKind::Postgres => Backend::Postgres,
    };
    let pool = Pool::open(backend, &store.connection, &["RegionStore"])
        .await
        .map_err(|error| error.to_string())?;
    let result = save_terrain_on_tick(&pool, region, map)
        .await
        .map_err(|error| error.to_string());
    pool.close().await;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroan_scene::heightmap_with_pending_save;

    /// A copy of the committed region store, as the frame's own tests open it.
    fn copied_store(tag: &str) -> (ferroan_testkit::TempDir, ObjectStore) {
        let dir = ferroan_testkit::TempDir::new(&format!("ferroan-terrain-save-{tag}"));
        let path = dir.path().join("RegionStore.db");
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/db/sqlite/RegionStore.db");
        std::fs::copy(&fixture, &path).unwrap();
        (
            dir,
            ObjectStore {
                connection: format!("Data Source={};Version=3", path.display()),
                kind: ObjectStoreKind::Sqlite,
            },
        )
    }

    /// The map the frame's tick hands off: one cell changed and the save
    /// flag raised.
    fn carrier() -> Heightmap {
        heightmap_with_pending_save(16, 16, 3, 4, 22.0)
    }

    /// The worker stores the row the tick handed off, and the row is the
    /// map's: the changed cell and the flat ground, read back from the store
    /// the worker wrote.
    #[tokio::test]
    async fn the_worker_stores_the_row_the_tick_handed_off() {
        let (_dir, store) = copied_store("stored");
        let region = Uuid::from_u128(0x382);
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        let worker = spawn(rx, store.clone(), region);
        tx.send(carrier()).await.unwrap();
        drop(tx);
        worker.await.unwrap();
        let written =
            ferroan_scene::open_terrain(&store.connection, region, 16, 16, ObjectStoreKind::Sqlite)
                .await
                .unwrap()
                .expect("the row is there");
        assert_eq!(written.cells()[4 * 16 + 3], 22.0, "the changed cell");
        assert_eq!(written.cells()[0], 21.0, "the flat ground");
    }

    /// A clean map stores nothing: the copy's save flag is clear, so
    /// `save_terrain_on_tick` answers false and no row is written — the
    /// pin's `if (m_tainted)` (`TerrainModule.cs` 955). The clean map is
    /// the carrier's own cells through the blob round trip, which clears
    /// the flag the way a decoded row does.
    #[tokio::test]
    async fn a_clean_map_stores_nothing() {
        let (_dir, store) = copied_store("clean");
        let region = Uuid::from_u128(0x383);
        let clean = {
            let map = carrier();
            let (revision, blob) = map.to_blob().unwrap();
            Heightmap::from_blob(revision, &blob, 16, 16).unwrap()
        };
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        let worker = spawn(rx, store.clone(), region);
        tx.send(clean).await.unwrap();
        drop(tx);
        worker.await.unwrap();
        let after =
            ferroan_scene::open_terrain(&store.connection, region, 16, 16, ObjectStoreKind::Sqlite)
                .await
                .unwrap();
        assert!(after.is_none(), "a clean map stored nothing");
    }

    /// A worker whose store cannot be opened logs the failure and keeps
    /// draining: the job sent while the file is missing is lost, and the job
    /// sent once the store exists is stored. The pin's catch logs a failed
    /// delegate and continues (`EventManager.cs` 1520–1525).
    #[tokio::test]
    async fn a_failed_save_does_not_stop_the_worker() {
        let dir = ferroan_testkit::TempDir::new("ferroan-terrain-save-retry");
        let path = dir.path().join("RegionStore.db");
        let store = ObjectStore {
            connection: format!("Data Source={};Version=3", path.display()),
            kind: ObjectStoreKind::Sqlite,
        };
        let region = Uuid::from_u128(0x384);
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        let worker = spawn(rx, store.clone(), region);
        // The file does not exist yet: Ferroan never creates a store (the
        // pool opens with `create_if_missing(false)`), so job1's open fails
        // and the worker logs it and keeps draining.
        tx.send(carrier()).await.unwrap();
        // Let the worker take job1 and fail on it while the file is still
        // missing — the failed open is a local file operation. A worker that
        // stopped on the failure has finished its task here; the one that
        // keeps draining is still parked on the empty channel.
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        if worker.is_finished() {
            panic!("the worker stopped on the failed save instead of draining");
        }
        // The store appears; the worker is still draining.
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/db/sqlite/RegionStore.db");
        std::fs::copy(&fixture, &path).unwrap();
        tx.send(carrier()).await.unwrap();
        drop(tx);
        worker.await.unwrap();
        let written =
            ferroan_scene::open_terrain(&store.connection, region, 16, 16, ObjectStoreKind::Sqlite)
                .await
                .unwrap()
                .expect("the second job stored the row");
        assert_eq!(written.cells()[4 * 16 + 3], 22.0);
    }
}
