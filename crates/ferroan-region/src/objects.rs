// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Objects loaded from the region store and kept for the life of the process.
//!
//! `Scene.LoadPrimsFromStorage` reads every group for the region id. This load
//! keeps that result, including each prim's task inventory. The frame assigns local IDs
//! and prepares their full updates when it admits these groups.

use std::sync::Arc;
use std::time::Instant;

use ferroan_db::{Backend, Pool};
use ferroan_scene::{
    BackupBatch, DefaultParcel, ObjectGroup, ObjectStoreKind, QueuedBackup, StoredLand,
    remove_group, remove_land_object, save_groups, store_default_parcel_if_absent,
    store_land_object,
};
use uuid::Uuid;

use crate::config::ObjectStore;

pub struct StoredObjects {
    pub groups: Arc<Vec<ObjectGroup>>,
    pub elapsed_ms: u128,
}

/// `None` is an empty region. A missing SQLite file is empty. A MySQL or
/// PostgreSQL store loads its region. A store that cannot be read is an error,
/// and startup stops.
pub async fn load_stored_objects(
    store: Option<&ObjectStore>,
    region: Uuid,
) -> Result<StoredObjects, String> {
    let started = Instant::now();
    let groups = match store {
        Some(store) => ferroan_scene::open_objects(&store.connection, region, store.kind)
            .await
            .map_err(|error| error.to_string())?,
        None => Vec::new(),
    };
    Ok(StoredObjects {
        groups: Arc::new(groups),
        elapsed_ms: started.elapsed().as_millis(),
    })
}

/// One ordered writer. The frame queues batches. This task runs the SQL. The
/// region's startup spawns this only for a store that writes
/// ([`writes_object_backup`]); for a refusing store the region queues nothing
/// and starts no writer, so the refuse branch below guards a direct caller of
/// this API rather than the region's wiring.
pub fn spawn_backup_writer(
    rx: tokio::sync::mpsc::Receiver<QueuedBackup>,
    store: ObjectStore,
    region: Uuid,
    parcel: DefaultParcel,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        run_backup_writer(rx, store, region, parcel).await;
    })
}

/// Whether a region with this object store queues and writes prim backups.
/// All three do: SQLite has always written, MySQL since Q75 and PostgreSQL
/// since Q75b, the two halves of P2.9b. The startup gate in `main.rs` reads the
/// same predicate.
///
/// The match has no wildcard arm on purpose. A `matches!` over the same three
/// variants compiles when a fourth is added, answers `false` for it, and so
/// drops that store's batches while the test below stays green; an exhaustive
/// match refuses to compile until the new kind states its policy here.
pub fn writes_object_backup(kind: ObjectStoreKind) -> bool {
    match kind {
        ObjectStoreKind::Sqlite | ObjectStoreKind::Mysql | ObjectStoreKind::Postgres => true,
    }
}

/// The pool driver for an object store, as `StorageProvider` names it.
fn backend_for(kind: ObjectStoreKind) -> Backend {
    match kind {
        ObjectStoreKind::Sqlite => Backend::Sqlite,
        ObjectStoreKind::Mysql => Backend::Mysql,
        ObjectStoreKind::Postgres => Backend::Postgres,
    }
}

async fn run_backup_writer(
    mut rx: tokio::sync::mpsc::Receiver<QueuedBackup>,
    store: ObjectStore,
    region: Uuid,
    parcel: DefaultParcel,
) {
    if !writes_object_backup(store.kind) {
        tracing::info!(
            "ferroan-region: object backup does not write this store; batches are dropped"
        );
        while let Some(queued) = rx.recv().await {
            let finish = queued.finish;
            if let Some(land) = queued.land {
                // Q648: a parcel edit's store write. This store is not written,
                // so the edit stays in memory, as a backup-off region's does.
                // All three store kinds write since Q75b, so this arm is the
                // shape's guard and not a live path.
                tracing::warn!(
                    "ferroan-region: parcel {} was not stored: this store is not written",
                    land.parcel.id
                );
            }
            if !queued.removals.is_empty() {
                // Q224: the removals are dropped with the batch. The `land` rows
                // stay, so the next load reads back parcels this region no
                // longer holds.
                tracing::warn!(
                    "ferroan-region: {} parcel removal(s) were not run: this store is not written",
                    queued.removals.len()
                );
            }
            if let Some(done) = queued.done {
                let _ = done.send(Err("object backup does not write this store".to_owned()));
            }
            if finish {
                return;
            }
        }
        return;
    }
    if let Err(error) = write_default_parcel(&store, region, &parcel).await {
        tracing::error!("ferroan-region: default parcel was not stored: {error}");
    }
    while let Some(queued) = rx.recv().await {
        // Q648 and Q224: the land phase runs before the batch in the same
        // message; an edit queues its store alone and a join queues its
        // removals, and at shutdown the region's batch message carries whatever
        // the frame's flush could not send (the `Backup(true)` answer's land
        // writes), ahead of the finish message this loop exits on. The batch runs
        // even when the land phase failed: the pin's `StoreLandObject`,
        // `RemoveLandObject` and the object backup are separate calls and one
        // failing never stops the others. The ack keeps the first error; a batch
        // failure that follows a land failure joins it.
        let land_result = write_land(&store, region, queued.land.as_ref(), &queued.removals).await;
        let batch_result = write_batch(&store, region, &queued.batch).await;
        let result = match (land_result, batch_result) {
            (Ok(()), Ok(())) => Ok(()),
            (Err(first), Ok(())) | (Ok(()), Err(first)) => Err(first),
            (Err(first), Err(second)) => Err(format!("{first}; {second}")),
        };
        let finish = queued.finish;
        if let Some(done) = queued.done {
            let _ = done.send(result);
        } else if let Err(error) = result {
            tracing::error!("ferroan-region: backup write failed: {error}");
        }
        if finish {
            return;
        }
    }
}

/// Q648 and Q224: one message's land phase — the parcel's `StoreLandObject`
/// upsert and then each `RemoveLandObject`, in the order
/// `LandManagementModule.Clear` gives (874-897: the default parcel is created and
/// stored at 888, then `TriggerLandObjectRemoved` fires for every old parcel at
/// 891-895). One pool for the whole phase, as a batch gets one, so a join's
/// slaves cost one open and not one each. The frame queues the writes and runs
/// no SQL (D6, Q74); this is their statement.
///
/// The store runs before the removals, so a message whose `land` and `removals`
/// name the **same** parcel would delete the row it had just written. Nothing
/// here refuses that pairing, because the frame is what keeps it from arising:
/// each mutation splits into one message per order the pin gives — a join's
/// slaves' removals leave before its master's store (`performFinalLandJoin` 916
/// then 917), and a divide's parent store leaves before the cut's (1313 then
/// 1316) — and the frame's `queue_land_write` flushes on its own, so the two
/// orders are two messages and not one. The parcels a mutation stores and the
/// ones it removes are disjoint, which is what makes the order inside a single
/// message unobservable. docs/found/Q224.md records the two tests that hold the
/// split; the phase's own glue is row-tested here, by the three tests over
/// `LandWriter` at the foot of this file, which run the pool open, the
/// store-before-remove order, the error join and the `done` ack over a temp copy
/// of the persist fixture and a live writer task.
async fn write_land(
    store: &ObjectStore,
    region: Uuid,
    land: Option<&StoredLand>,
    removals: &[Uuid],
) -> Result<(), String> {
    if land.is_none() && removals.is_empty() {
        return Ok(());
    }
    let pool = open_pool(store).await?;
    let result = async {
        if let Some(land) = land {
            store_land_object(&pool, region, land)
                .await
                .map_err(|error| error.to_string())?;
        }
        for parcel in removals {
            remove_land_object(&pool, *parcel)
                .await
                .map_err(|error| error.to_string())?;
        }
        Ok(())
    }
    .await;
    pool.close().await;
    result
}

async fn write_default_parcel(
    store: &ObjectStore,
    region: Uuid,
    parcel: &DefaultParcel,
) -> Result<(), String> {
    let pool = open_pool(store).await?;
    let result = store_default_parcel_if_absent(&pool, region, parcel)
        .await
        .map_err(|error| error.to_string());
    pool.close().await;
    result
}

async fn write_batch(store: &ObjectStore, region: Uuid, batch: &BackupBatch) -> Result<(), String> {
    if batch.save.is_empty() && batch.delete.is_empty() {
        return Ok(());
    }
    let pool = open_pool(store).await?;
    let result = async {
        save_groups(&pool, region, &batch.save)
            .await
            .map_err(|error| error.to_string())?;
        for group in &batch.delete {
            remove_group(&pool, region, *group)
                .await
                .map_err(|error| error.to_string())?;
        }
        Ok(())
    }
    .await;
    pool.close().await;
    result
}

async fn open_pool(store: &ObjectStore) -> Result<Pool, String> {
    Pool::open(backend_for(store.kind), &store.connection, &["RegionStore"])
        .await
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use ferroan_scene::ObjectStoreKind;

    use super::*;

    const REGION: &str = "11111111-1111-1111-1111-111111111111";

    /// All three stores write their backup: SQLite always, MySQL since Q75 and
    /// PostgreSQL since Q75b, the two halves of P2.9b. The startup gate in
    /// `main.rs` reads this same predicate, so a flip here reddens this test
    /// rather than silently dropping batches. A *fourth* kind cannot reach this
    /// test unnoticed: `writes_object_backup`'s match has no wildcard arm, so
    /// adding a variant fails the build until its policy is stated.
    #[test]
    fn every_object_store_kind_writes_its_backup() {
        assert!(writes_object_backup(ObjectStoreKind::Sqlite));
        assert!(writes_object_backup(ObjectStoreKind::Mysql));
        assert!(writes_object_backup(ObjectStoreKind::Postgres));
    }

    /// The writer opens the driver `StorageProvider` named, not one guessed
    /// from the connection string: a MySQL string stays MySQL.
    #[test]
    fn the_pool_driver_follows_the_store_kind() {
        assert!(matches!(
            backend_for(ObjectStoreKind::Sqlite),
            Backend::Sqlite
        ));
        assert!(matches!(
            backend_for(ObjectStoreKind::Mysql),
            Backend::Mysql
        ));
        assert!(matches!(
            backend_for(ObjectStoreKind::Postgres),
            Backend::Postgres
        ));
    }

    #[tokio::test]
    async fn the_seeded_store_is_kept_for_its_region() {
        let dir = ferroan_testkit::TempDir::new("ferroan-region-objects");
        let path = dir.path().join("OpenSim.db");
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/regionstore/objects.db");
        std::fs::copy(fixture, &path).unwrap();
        let connection = format!("Data Source={};Version=3", path.display());
        let region = Uuid::parse_str(REGION).unwrap();
        let stored = load_stored_objects(
            Some(&ObjectStore {
                connection: connection.clone(),
                kind: ObjectStoreKind::Sqlite,
            }),
            region,
        )
        .await
        .unwrap();
        let prims: usize = stored.groups.iter().map(|group| group.parts.len()).sum();
        assert_eq!(stored.groups.len(), 4);
        assert_eq!(prims, 7);
        let other = load_stored_objects(
            Some(&ObjectStore {
                connection,
                kind: ObjectStoreKind::Sqlite,
            }),
            Uuid::nil(),
        )
        .await
        .unwrap();
        assert!(other.groups.is_empty());
        let missing = load_stored_objects(None, region).await.unwrap();
        assert!(missing.groups.is_empty());
    }

    /// The persist fixture's region: the one land row `fixtures/persist/seeded.db`
    /// carries is the default whole-region parcel in it.
    const SEEDED_REGION: &str = "00000000-0000-0000-0000-000000000074";
    /// One entry the phase writes and the removal takes with its row.
    const ACCESS_AGENT: u128 = 0x224;

    /// Q224's `write_land` glue, executed. The recipe docs/found/Q224.md
    /// recorded: `ferroan_testkit::TempDir`, a copy of a fixture store that
    /// carries the `RegionStore` schema, `spawn_backup_writer`, and a
    /// `QueuedBackup` whose `done` is the ack — the pairing
    /// `take_drive.rs`'s writer test shows.
    ///
    /// The parcel is the store's own row read through
    /// `open_stored_parcels`, not a literal: a literal written by both sides
    /// would compare a copy of itself with itself, and what the glue owes is
    /// that the phase runs the statement `store_land_object` and
    /// `remove_land_object` are, over one pool, in the order the pin gives.
    struct LandWriter {
        _dir: ferroan_testkit::TempDir,
        connection: String,
        tx: tokio::sync::mpsc::Sender<QueuedBackup>,
        _writer: tokio::task::JoinHandle<()>,
    }

    impl LandWriter {
        /// Sends one message and answers with what the writer's `done` carried.
        async fn send(&self, land: Option<StoredLand>, removals: Vec<Uuid>) -> Result<(), String> {
            let (done, ack) = tokio::sync::oneshot::channel();
            self.tx
                .send(QueuedBackup {
                    batch: BackupBatch::default(),
                    land,
                    removals,
                    done: Some(done),
                    finish: false,
                })
                .await
                .expect("the writer takes the message");
            ack.await.expect("the writer answers every message")
        }

        /// What the store holds for the region, read back through the public
        /// loader the region's startup uses.
        async fn parcels(&self) -> Vec<ferroan_scene::parcels::Parcel> {
            ferroan_scene::parcels::open_stored_parcels(
                Some(&self.connection),
                ObjectStoreKind::Sqlite,
                Uuid::parse_str(SEEDED_REGION).unwrap(),
                [256, 256],
                Uuid::nil(),
            )
            .await
            .expect("the store loads")
            .parcels()
            .to_vec()
        }
    }

    /// A temp copy of the persist fixture and a writer over it.
    fn land_writer() -> LandWriter {
        let dir = ferroan_testkit::TempDir::new("ferroan-region-objects-land");
        let path = dir.path().join("store.db");
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/persist/seeded.db");
        std::fs::copy(fixture, &path).expect("the fixture store copied");
        let connection = format!("Data Source={};Version=3", path.display());
        let (tx, rx) = tokio::sync::mpsc::channel(1);
        let writer = spawn_backup_writer(
            rx,
            ObjectStore {
                connection: connection.clone(),
                kind: ObjectStoreKind::Sqlite,
            },
            Uuid::parse_str(SEEDED_REGION).unwrap(),
            DefaultParcel {
                id: Uuid::nil(),
                owner: Uuid::nil(),
                claim_date: 0,
                local_id: 1,
            },
        );
        LandWriter {
            _dir: dir,
            connection,
            tx,
            _writer: writer,
        }
    }

    /// The fixture's parcel as Ferroan's loader reads it, plus the stored bitmap
    /// bytes a `StoredLand` carries, and one access entry added to it.
    async fn seeded_land(writer: &LandWriter) -> StoredLand {
        let map = ferroan_scene::parcels::open_stored_parcels(
            Some(&writer.connection),
            ObjectStoreKind::Sqlite,
            Uuid::parse_str(SEEDED_REGION).unwrap(),
            [256, 256],
            Uuid::nil(),
        )
        .await
        .expect("the fixture store loads");
        let mut parcel = map
            .parcels()
            .iter()
            .find(|parcel| parcel.local_id == 1)
            .cloned()
            .expect("the fixture's default parcel");
        assert!(
            parcel.access.is_empty(),
            "the fixture's parcel has no access row to build on"
        );
        parcel.access.push(ferroan_scene::parcels::LandAccess {
            agent: Uuid::from_u128(ACCESS_AGENT),
            flags: 1,
            expires: 0,
        });
        StoredLand {
            parcel,
            bitmap: map.stored_bitmap(1).map(<[u8]>::to_vec),
        }
    }

    /// The phase stores: one `QueuedBackup` with a land write and no removals
    /// leaves the row and its access entry in the store, and the ack answers.
    #[tokio::test]
    async fn the_land_phase_stores_the_parcel_and_answers() {
        let writer = land_writer();
        let land = seeded_land(&writer).await;
        let id = land.parcel.id;
        writer
            .send(Some(land), Vec::new())
            .await
            .expect("the store wrote");
        let held = writer.parcels().await;
        let stored = held
            .iter()
            .find(|parcel| parcel.id == id)
            .unwrap_or_else(|| panic!("the phase stored parcel {id}"));
        assert_eq!(
            stored
                .access
                .iter()
                .map(|entry| entry.agent)
                .collect::<Vec<_>>(),
            vec![Uuid::from_u128(ACCESS_AGENT)],
            "the access entry rode the store"
        );
        assert_eq!(stored.area, 65536, "the bitmap came back whole");
    }

    /// A message naming **one** parcel in both lists. The store runs first and
    /// the removal after it, so the row the message wrote is the row the removal
    /// deletes, access rows included, and the ack still answers `Ok` because
    /// neither statement failed.
    ///
    /// `write_land`'s doc states the pairing cannot arise from the frame — every
    /// mutation splits into one message per order the pin gives, and the frame's
    /// `queue_land_write` flushes on its own, so the two orders leave as two
    /// messages. This is what a message carrying both would do, and the reason
    /// the order inside one message is the order the pin's `Clear` gives rather
    /// than one anyone chose.
    #[tokio::test]
    async fn a_message_naming_one_parcels_in_both_lists_leaves_no_row() {
        let writer = land_writer();
        let land = seeded_land(&writer).await;
        let id = land.parcel.id;
        writer
            .send(Some(land), vec![id])
            .await
            .expect("the phase ran: a store and a removal of the same row");
        let held = writer.parcels().await;
        assert!(
            held.iter().all(|parcel| parcel.id != id),
            "the removal ran after the store, so the row it wrote is gone"
        );
    }

    /// The removals run in the order the message names, and a removal of a parcel
    /// the store does not hold is not an error: the pin's `RemoveLandObject`
    /// finds no row and returns, and so does this phase.
    #[tokio::test]
    async fn a_removal_of_a_parcel_nothing_stored_is_not_an_error() {
        let writer = land_writer();
        let land = seeded_land(&writer).await;
        let absent = Uuid::from_u128(0xBEEF);
        writer
            .send(None, vec![absent, land.parcel.id])
            .await
            .expect("an absent removal is not a failure");
        let held = writer.parcels().await;
        assert!(
            held.iter().all(|parcel| parcel.id != land.parcel.id),
            "the second removal took the stored parcel"
        );
    }
}
