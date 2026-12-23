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
    store_default_parcel_if_absent, store_land_object, write_backup_batch,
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
                // Q648: a default-parcel edit's store write. This store is not
                // written (P2.9b is MySQL and PostgreSQL); the edit stays in
                // memory, as a backup-off region's does.
                tracing::warn!(
                    "ferroan-region: default parcel {} was not stored: this store is not written",
                    land.parcel.id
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
        // Q648: a land write runs before the batch in the same message; an
        // edit queues it alone, and at shutdown the region's batch message
        // carries whatever the frame's flush could not send (the `Backup(true)`
        // answer's land write), ahead of the finish message this loop exits on.
        // The batch runs even when the land write failed: the pin's
        // `StoreLandObject` and the object backup are separate calls and one
        // failing never stops the other. The ack keeps the first error; a
        // batch failure that follows a land failure joins it.
        let land_result = match queued.land {
            Some(land) => write_land(&store, region, &land).await,
            None => Ok(()),
        };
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

/// Q648: one default-parcel edit's `StoreLandObject`. The frame queues the
/// write and runs no SQL (D6, Q74); this is its statement.
async fn write_land(store: &ObjectStore, region: Uuid, land: &StoredLand) -> Result<(), String> {
    let pool = open_pool(store).await?;
    let result = store_land_object(&pool, region, land)
        .await
        .map_err(|error| error.to_string());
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
