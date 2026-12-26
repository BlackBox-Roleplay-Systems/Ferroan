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
    remove_land_object, store_default_parcel_if_absent, store_land_object, write_backup_batch,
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

/// Q648 and Q224: one message's land phase — each `RemoveLandObject` and then
/// the parcel's `StoreLandObject` upsert. One pool for the whole phase, as a
/// batch gets one, so a join's slaves cost one open and not one each. The frame
/// queues the writes and runs no SQL (D6, Q74); this is their statement.
///
/// **The removals run first, which is the pin's order for a message carrying
/// both** (Q224's review FIX). A join queues its slaves' removals and then its
/// master's store through two flushes, and `flush_pending_land` drains one store
/// per message while gluing the whole removal list to the first (`frame.rs`
/// 32345-32350); behind a full channel the master's store and the slaves'
/// removals therefore arrive on **one** message, and the order inside it is the
/// one `performFinalLandJoin` gives — `removeLandObject` at 916 for every slave,
/// then `UpdateLandObject` at 917 for the master, whose trigger
/// `EventManager.cs` 2057-2060 turns into the store. The two sets are disjoint
/// parcels, so the order changes no row once both halves commit. What it changes
/// is the state a crash or a failed removal leaves behind.
///
/// Store first, the master's union bitmap commits over slave rows still standing
/// and the next load reads the **older** slave back: SQLite orders by `rowid`
/// (`parcels.rs` 1609), `LAND_UPSERT` is `ON CONFLICT(UUID) DO UPDATE` so the
/// master keeps the rowid it was created with, and `ParcelMap::insert` (829-834)
/// drops a parcel whose bitmap overlaps one already inserted. The region comes
/// back as the slave and the cells only the master owned are no longer that
/// parcel; MySQL and PostgreSQL select with no `ORDER BY`, so which row survives
/// is unspecified there. Removal first, the same crash leaves the slaves gone and
/// the master on its pre-join bitmap — the join reads back as not having
/// happened, which is the loss the pin itself would take.
///
/// A removal that fails twice is reported and the store is **skipped**, for the
/// same reason: the master's union over rows still standing is that state. The
/// retry is one and fixed, not a bound on work arriving from outside, and buys
/// a transient failure — `SQLITE_BUSY`, a dropped connection — and not a
/// half-done delete: every backend's removal is atomic, so the second attempt
/// finishes nothing. A skipped store loses the message's removals, since the
/// writer consumes the message either way (`objects.rs` 141-153): the error
/// goes to the ack where one was sent, to the log at 151-152 where none was.
/// What that error quotes is bounded and the rest counted, because the removal
/// list is bounded at `region.land-removals`'s 65,536 and an outage refuses
/// every one of them twice.
///
/// `LandManagementModule.Clear` (874-897) gives the **opposite** order — the
/// default parcel is stored at 888 and `TriggerLandObjectRemoved` fires for every
/// old parcel at 891-895 — and Q221 / P2.0e4.6b wires it, so this phase now sees
/// both. An OAR install goes through the same two flushes in the order its load
/// selects — stores then removals when `Clear` set up a default parcel and
/// nothing else, removals then stores otherwise. A merge-kept parcel's
/// `GlobalID` is in both lists: `Clear` removed it and `LoadParcels`' merge
/// (1014-1026) re-offered it to the handler that adds it back, so behind a full
/// channel the two arrive on one message and the order inside it is what leaves
/// its row stored. Unlike a join's master and slaves these sets overlap.
/// `queue_land_removals` has two callers today, the join in
/// `frame/scene_parcel_join.rs` and `Scene::oar_parcels_install`.
/// docs/found/Q224.md records the tests. The phase's glue is row-tested at the
/// foot of this file, over a temp copy of the persist fixture and a live writer
/// task.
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
        // The pin's order: every slave goes before the master is stored, so a
        // crash between the two leaves the join undone rather than an older slave
        // covering the master's cells.
        //
        // Every removal is attempted, but only a bounded prefix of the refusals is
        // kept: the list is bounded at `region.land-removals`'s 65,536 and an
        // outage refuses every one of them twice, so a detail quoting each would
        // cost one allocation per parcel and put a multi-megabyte string in the
        // single `tracing::error!` record at 151-152. The cap is on the text and
        // not on the work, and is the rule `object_in.rs`'s unknown-action log
        // carries.
        const REFUSED_QUOTED: usize = 8;
        let mut refused = 0usize;
        let mut detail: Vec<String> = Vec::new();
        for parcel in removals {
            match remove_land_object(&pool, *parcel).await {
                Ok(()) => {}
                Err(first) => match remove_land_object(&pool, *parcel).await {
                    Ok(()) => {}
                    Err(second) => {
                        refused += 1;
                        if detail.len() < REFUSED_QUOTED {
                            let why = format!("{first}; the retry answered {second}");
                            detail.push(format!("{parcel}: {why}"));
                        }
                    }
                },
            }
        }
        // A removal that did not take leaves its row standing, and storing the
        // master's union over that row is the state the next load reads back as
        // the slave. Skip the store and say so instead.
        if refused > 0 {
            let tail = if refused > detail.len() {
                format!("; and {} more", refused - detail.len())
            } else {
                String::new()
            };
            return Err(format!(
                "a land removal failed and the parcel's store was skipped: {}{tail}",
                detail.join("; ")
            ));
        }
        if let Some(land) = land {
            store_land_object(&pool, region, land)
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

/// One batch, one transaction. [`write_backup_batch`] replaces every saved
/// group's rows and deletes every removed group's inside a single transaction on
/// all three backends, so the abort a runtime stop's `save-join` leg performs rolls
/// the whole batch back. Writing the two halves through [`ferroan_scene::save_groups`]
/// and [`ferroan_scene::remove_group`] would commit them separately and leave a
/// batch half written whenever the abort landed between them.
async fn write_batch(store: &ObjectStore, region: Uuid, batch: &BackupBatch) -> Result<(), String> {
    if batch.save.is_empty() && batch.delete.is_empty() {
        return Ok(());
    }
    let pool = open_pool(store).await?;
    let result = write_backup_batch(&pool, region, batch)
        .await
        .map_err(|error| error.to_string());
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
        /// The temp copy's own path, for the one test that has to run SQL the
        /// writer's pool will not: a trigger that makes `DELETE FROM land` fail.
        path: std::path::PathBuf,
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
            path,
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

    /// The phase's order, witnessed on real rows: a message naming **one** parcel
    /// in both lists removes it and then stores it, so the row is there at the
    /// end, access rows included. Under the store-then-remove order this same
    /// message left no row, which is the order the FIX reverses.
    ///
    /// A join's master and slaves are disjoint parcels, so its pairing changes no
    /// row once both halves commit; what it changes is the state a crash or a
    /// failed removal leaves behind, and the order inside the message is
    /// `performFinalLandJoin`'s (916 then 917). Q221's install puts **one**
    /// parcel in both lists on purpose, a merge-kept one, so the order there
    /// settles a row as well. This is the test that holds it.
    #[tokio::test]
    async fn a_message_naming_one_parcels_in_both_lists_leaves_the_row_stored() {
        let writer = land_writer();
        let land = seeded_land(&writer).await;
        let id = land.parcel.id;
        writer
            .send(Some(land), vec![id])
            .await
            .expect("the phase ran: a removal and then the store of the same row");
        let held = writer.parcels().await;
        assert!(
            held.iter().any(|parcel| parcel.id == id),
            "the removal ran before the store, so the row it removed is written back"
        );
    }

    /// Makes every `DELETE FROM land` fail. That is the first statement
    /// `remove_land_object` runs and the one `store_land_object` does not run at
    /// all — its `DELETE` is over `landaccesslist` and its upsert is over `land`
    /// — so the two halves of the phase are isolated and the store cannot be
    /// blamed for the removal's failure.
    async fn refuse_land_deletes(writer: &LandWriter) {
        let url = format!("sqlite://{}", writer.path.display());
        let pool = sqlx::SqlitePool::connect(&url)
            .await
            .expect("the temp copy opens for the trigger");
        sqlx::query(
            "CREATE TRIGGER q224_refuse_delete BEFORE DELETE ON land \
             BEGIN SELECT RAISE(ABORT, 'q224 test refusal'); END",
        )
        .execute(&pool)
        .await
        .expect("the refusal trigger is created");
        ferroan_db::close_sqlx_pool(&pool).await;
    }

    /// A removal that failed twice leaves its row standing, and the phase then
    /// **skips** the store rather than committing the master's union over it:
    /// that is the state the next load reads back as the slave, because SQLite
    /// orders by `rowid` and `ParcelMap::insert` drops the overlapping parcel.
    /// The row is asserted unchanged rather than merely present, which holds both
    /// halves at once — a removal that had taken would have deleted it, and a
    /// store that had run would have renamed it.
    ///
    /// The retry between the two attempts is Ferroan's own; the pin has none.
    /// Nothing here drives its middle case — a first attempt that fails and a
    /// second that succeeds — and SQLite cannot produce one. `RAISE(ABORT)`
    /// rolls back the trigger program's own bookkeeping, a trigger body may not
    /// write a qualified table, and the removal runs inside one transaction
    /// (`persist.rs` 838-851), so an aborted attempt leaves the retry nothing to
    /// finish and no condition that can differ between the two. Both ends are
    /// covered: this test's always-failing trigger skips the store, and
    /// `a_message_naming_one_parcels_in_both_lists_leaves_the_row_stored` runs
    /// it after a removal that succeeded.
    #[tokio::test]
    async fn a_failed_removal_skips_the_store_rather_than_cover_the_row() {
        let writer = land_writer();
        refuse_land_deletes(&writer).await;
        let mut land = seeded_land(&writer).await;
        let id = land.parcel.id;
        let before = land.parcel.name.clone();
        land.parcel.name = "q224-must-not-land".to_owned();
        let error = writer
            .send(Some(land), vec![id])
            .await
            .expect_err("a removal that fails twice is reported on the ack");
        assert!(
            error.contains("store was skipped"),
            "the ack names the skip, not just the failure: {error}"
        );
        let held = writer.parcels().await;
        let parcel = held
            .iter()
            .find(|parcel| parcel.id == id)
            .expect("the row the removal failed on is still there");
        assert_eq!(
            parcel.name, before,
            "the store did not run, so the row still carries the bytes it arrived with"
        );
    }

    /// The refusal detail is bounded and the rest counted. An outage refuses every
    /// removal twice and the list is bounded at `region.land-removals`'s 65,536,
    /// so without the cap the ack and the log record scale with that bound and one
    /// string is allocated per parcel.
    ///
    /// The parcels are stored first because the refusal trigger is a `BEFORE
    /// DELETE` on a row: a removal of a parcel the store does not hold deletes
    /// nothing, fires no trigger and succeeds, which is what
    /// `a_removal_of_a_parcel_nothing_stored_is_not_an_error` witnesses. Twelve
    /// stored rows make twelve refusals, enough to pass the cap of eight.
    #[tokio::test]
    async fn a_refused_removal_list_quotes_a_bounded_detail_and_counts_the_rest() {
        let writer = land_writer();
        let seeded = seeded_land(&writer).await;
        let ids: Vec<Uuid> = (0..12u128)
            .map(|index| Uuid::from_u128(0xC0FF_EE00 + index))
            .collect();
        for id in &ids {
            let mut land = seeded.clone();
            land.parcel.id = *id;
            writer
                .send(Some(land), Vec::new())
                .await
                .expect("the row is stored so its removal has something to fail on");
        }
        refuse_land_deletes(&writer).await;
        let error = writer
            .send(None, ids.clone())
            .await
            .expect_err("every removal fails twice under the trigger");
        assert!(
            error.contains("store was skipped"),
            "the ack still names the skip: {error}"
        );
        assert!(
            error.contains("; and 4 more"),
            "the four refusals past the cap are counted, not quoted: {error}"
        );
        for id in ids.iter().take(8) {
            assert!(
                error.contains(&id.to_string()),
                "the first eight are quoted: {error}"
            );
        }
        for id in ids.iter().skip(8) {
            assert!(
                !error.contains(&id.to_string()),
                "the ninth and after are counted, not quoted: {error}"
            );
        }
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

    /// One batch is one transaction, so a delete the store refuses rolls the
    /// saves of the same batch back with it.
    ///
    /// The trigger refuses the third statement of `delete_group`, which is the
    /// statement that runs after the batch's saves have been written. With the
    /// two halves committed separately — `save_groups` and `remove_group` each
    /// open and commit their own transaction — the edited rows would survive the
    /// refusal, and the store would hold them beside a group that was never
    /// removed: a batch half written, which is what a runtime stop's `save-join`
    /// abort used to leave. This asserts the saves did not survive.
    #[tokio::test]
    async fn a_batch_whose_delete_is_refused_writes_no_saves_either() {
        let dir = ferroan_testkit::TempDir::new("ferroan-region-objects-atomic");
        let path = dir.path().join("OpenSim.db");
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/regionstore/objects.db");
        std::fs::copy(fixture, &path).unwrap();
        let connection = format!("Data Source={};Version=3", path.display());
        let store = ObjectStore {
            connection,
            kind: ObjectStoreKind::Sqlite,
        };
        let region = Uuid::parse_str(REGION).unwrap();
        let stored = load_stored_objects(Some(&store), region).await.unwrap();
        assert!(
            stored.groups.len() >= 2,
            "the fixture needs two groups, to save one and refuse the other"
        );
        let mut edited = stored.groups[0].clone();
        let edited_root = edited.parts[0].uuid;
        edited.parts[0].name = "edited root".to_owned();
        let removed = stored.groups[1].parts[0].uuid;

        let pool = open_pool(&store).await.unwrap();
        // INFALLIBLE: the store this test built is SQLite, the kind `sqlite()`
        // answers for.
        let sqlite = pool.sqlite().unwrap();
        // Scoped to the removed group's own rows, which is what keeps the
        // trigger off the save half of the batch: `insert_prim` is an
        // `INSERT OR REPLACE`, so an unscoped `BEFORE DELETE` trigger on `prims`
        // also fires while the saves are being written and the batch fails in
        // both halves, witnessing nothing.
        sqlx::query(&format!(
            "CREATE TRIGGER refuse_group_delete BEFORE DELETE ON prims \
             WHEN OLD.SceneGroupID = '{removed}' \
             BEGIN SELECT RAISE(ABORT, 'refused by the test'); END"
        ))
        .execute(sqlite)
        .await
        .unwrap();
        pool.close().await;

        let batch = BackupBatch {
            save: vec![edited],
            delete: vec![removed],
        };
        let error = write_batch(&store, region, &batch).await.unwrap_err();
        assert!(
            error.contains("refused"),
            "the batch failed for a reason other than the refused delete: {error}"
        );

        let after = load_stored_objects(Some(&store), region).await.unwrap();
        let root = after
            .groups
            .iter()
            .find(|group| {
                group
                    .parts
                    .first()
                    .is_some_and(|part| part.uuid == edited_root)
            })
            .expect("the edited group is still in the store");
        assert_ne!(
            root.parts[0].name, "edited root",
            "the batch's saves were committed before the refused delete, so the \
             store holds a half-written batch"
        );
        assert!(
            after
                .groups
                .iter()
                .any(|group| group.parts.first().is_some_and(|part| part.uuid == removed)),
            "the refused delete removed the group anyway"
        );
    }
}
