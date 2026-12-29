// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q803's end-to-end proofs: the environment module's door, and the
//! script-driven settings save through the region's writer.
//!
//! Everything here drives the production entry points and nothing else. The
//! door is [`TerrainFrame::set_environment_module`] and
//! [`TerrainFrame::environment_region_day_length`] over a frame started with
//! `TerrainFrame::start_without_map`, the same door `startup.rs` installs at
//! region startup. The save is [`TerrainFrame::save_region_settings`] on the
//! frame thread and [`spawn_write_worker_with_settings`] on the region's, over
//! a real SQLite store. No test calls `save_settings_row`,
//! `run_worker` or `admit_settings_save` directly, because those are the
//! internals a wrong wiring would still reach and the row's claim is about the
//! path: a save admitted from the frame thread, run by the region's worker,
//! persisted to a store the C# side wrote.
//!
//! The store is `fixtures/regionstore/settings.db`, copied per test. It is the
//! file `cargo xtask regionstore settings` writes: the regionstore oracle's
//! `settings-seed` creates the schema and `settings-load` — the pin's own
//! `SQLiteSimulationData` loader at the revision `fixtures/regionstore/settings.json`
//! records — reads the row back, so the row under test is one the C# side wrote
//! and the C# side has read. Its `use_estate_sun` is 0 and its three inert sun
//! columns carry the legacy values the pin's getters would never store
//! (`fixed_sun` 1, `sun_position` 1.25, `sunvector` 0.25/-0.5/0.75), which is
//! what makes the save's write of the pin's constants observable rather than a
//! restatement of what was already there.
//!
//! No test here is oracle-backed and none skips, so all twelve run in
//! `cargo xtask check` with no environment set. Nine of them copy
//! `fixtures/regionstore/settings.db` per test through `copied_settings_db`,
//! two of those nine also read `fixtures/regionstore/settings.json` through
//! `include_str!`, and three start no store at all — one over a file that
//! exists and is not a database, one with `None` for the store, and one with no
//! worker. Seven start a worker and five start none. The crate's
//! oracle-backed tests in `region_info_write.rs` do gate on
//! `FERROAN_REGIONSTORE=1` and `FERROAN_REGIONSTORE_ORACLE`; these do not,
//! because the fixture is the recorded read the C# side wrote and has read back
//! rather than a run of the oracle, and a gate here would move twelve proofs out
//! of the gate that runs them. An earlier header on this file claimed two of
//! them were oracle-backed and skipped; no test in it read either variable, so
//! the claim is corrected here rather than the tests gated.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use ferroan_db::{Backend, Pool};
use ferroan_region::config::ObjectStore;
use ferroan_region::region_info_write::{
    RegionWriteJob, WRITE_QUEUE, spawn_write_worker_with_settings,
};
use ferroan_scene::{
    EnvironmentModule, ObjectStoreKind, SettingsSource, SharedEnvironment, TerrainFrame,
    ViewerEnvironment, open_region_settings,
};
use ferroan_testkit::TempDir;
use sqlx::{Column, Row};
use tokio::sync::{mpsc, oneshot};
use uuid::Uuid;

/// The region `fixtures/regionstore/settings.db` carries, and the one
/// `fixtures/regionstore/settings.json` records as the pin's own read of it.
const STORED_REGION: Uuid = Uuid::from_u128(0x1111_1111_1111_1111_1111_1111_1111_1111);

/// A copy of the C#-written settings store in a temp dir that removes itself
/// with the test, and the connection string that opens it.
fn copied_settings_db(tag: &str) -> (TempDir, String) {
    let dir = TempDir::new(tag);
    let path = dir.path().join("settings.db");
    std::fs::copy(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/regionstore/settings.db"),
        &path,
    )
    .unwrap_or_else(|error| panic!("the C#-written settings store copied: {error}"));
    (dir, format!("Data Source={};Version=3", path.display()))
}

/// One column of one row as text, whichever of the store's three types it
/// carries. The sun columns are not all the same type — `use_estate_sun` and
/// `fixed_sun` are `int(11)`, `sun_position` is `float` and the three
/// `sunvector` parts are `double` — so a single typed read would answer
/// nothing for most of them and the dump would be a column of `NULL`s that
/// proved only that sqlx refused to decode an integer as a string. A `NULL`
/// cell is the string `NULL`, which no value in this row can be confused with.
fn cell(row: &sqlx::sqlite::SqliteRow, index: usize) -> String {
    if let Some(value) = row.try_get::<Option<String>, _>(index).ok().flatten() {
        return value;
    }
    if let Some(value) = row.try_get::<Option<i64>, _>(index).ok().flatten() {
        return value.to_string();
    }
    if let Some(value) = row.try_get::<Option<f64>, _>(index).ok().flatten() {
        return value.to_string();
    }
    "NULL".to_owned()
}

/// One settings row read straight out of the store, every column as text.
/// The typed [`open_region_settings`] read is what the production paths use and
/// what the assertions below compare; this whole-row dump is what proves the
/// read-modify-write left the columns it was not asked to move alone, which a
/// typed read of three fields cannot show.
async fn row_dump(connection: &str) -> Vec<(String, String)> {
    let pool = Pool::open(Backend::Sqlite, connection, &["RegionStore"])
        .await
        .expect("the store opens");
    let rows = sqlx::query("SELECT * FROM regionsettings WHERE regionUUID = ?1")
        .bind(STORED_REGION.as_hyphenated().to_string())
        .fetch_all(pool.sqlite().expect("sqlite"))
        .await
        .expect("the row reads");
    let mut out = Vec::new();
    for row in rows {
        for (index, column) in row.columns().iter().enumerate() {
            out.push((column.name().to_owned(), cell(&row, index)));
        }
    }
    pool.close().await;
    out
}

/// The row's `use_estate_sun` through the production read, the one the
/// startup loader and the five viewer-driven saves use.
async fn stored_use_estate_sun(connection: &str) -> bool {
    match open_region_settings(connection, STORED_REGION, ObjectStoreKind::Sqlite)
        .await
        .expect("the store reads")
    {
        SettingsSource::Row(Some(row)) => row.use_estate_sun,
        other => panic!("the C#-written row is gone: {other:?}"),
    }
}

/// An enabled module over the stored region with one environment stored, built
/// the way the region's own loader builds it (`EnvironmentModule::new` then
/// `initialise` on the stock config's cap value) and then given its environment
/// through `store_on_region`, the module's own door. The day length is the
/// pin's fresh default, 14400 (`ViewerEnvironment::new`), so the getter's
/// answer is the field's and not a transcription of a fixture.
async fn installed_environment(connection: &str) -> EnvironmentModule {
    let mut module = EnvironmentModule::new(STORED_REGION, "Q803 door".to_owned());
    module.initialise(Some("localhost"));
    assert!(module.enabled(), "the cap gate enables on localhost");
    let pool = Pool::open(Backend::Sqlite, connection, &["RegionStore"])
        .await
        .expect("the store opens");
    let mut environment = ViewerEnvironment::new();
    assert_eq!(environment.day_length, 14400);
    module.store_on_region(&pool, Some(&mut environment)).await;
    pool.close().await;
    assert_eq!(
        module.get_region_day_length(),
        Some(14400),
        "the module holds the environment the store took"
    );
    module
}

/// The door answers `None` before the region installs anything, and the getter
/// reads through it once it has: the install, the post, the frame thread, the
/// guard and the answer, end to end over a real frame.
#[tokio::test]
async fn the_door_reads_a_getter_through_the_frame() {
    let frame = TerrainFrame::start_without_map().expect("a frame");
    assert_eq!(
        frame
            .environment_region_day_length()
            .expect("the post")
            .wait()
            .await
            .expect("the frame answers"),
        None,
        "no module is installed before the region installs one"
    );

    let (_dir, connection) = copied_settings_db("ferroan-q803-door");
    let module = installed_environment(&connection).await;
    frame
        .set_environment_module(Arc::new(tokio::sync::Mutex::new(module)))
        .expect("the post")
        .wait()
        .await
        .expect("the frame answers");

    assert_eq!(
        frame
            .environment_region_day_length()
            .expect("the post")
            .wait()
            .await
            .expect("the frame answers"),
        Some(14400),
        "the getter reads through the installed module"
    );
}

/// The door carries the region's own module and not a copy of it: the `Arc`
/// installed is the one a write goes through, so a later store is visible to
/// the next read. A snapshot would answer the first day length forever, and a
/// second instance would be a second `m_DefaultEnv` for one region.
#[tokio::test]
async fn the_frame_reads_the_regions_own_module_and_not_a_copy() {
    let (_dir, connection) = copied_settings_db("ferroan-q803-door-shared");
    let shared: SharedEnvironment = Arc::new(tokio::sync::Mutex::new(
        installed_environment(&connection).await,
    ));
    let frame = TerrainFrame::start_without_map().expect("a frame");
    frame
        .set_environment_module(Arc::clone(&shared))
        .expect("the post")
        .wait()
        .await
        .expect("the frame answers");
    assert_eq!(
        frame
            .environment_region_day_length()
            .expect("the post")
            .wait()
            .await
            .expect("the frame answers"),
        Some(14400)
    );

    // A write through the region's own handle, the way a cap handler's store
    // reaches the module: the frame's next read must see it.
    {
        let mut module = shared.lock().await;
        let pool = Pool::open(Backend::Sqlite, &connection, &["RegionStore"])
            .await
            .expect("the store opens");
        let mut environment = ViewerEnvironment::new();
        environment.day_length = 86400;
        module.store_on_region(&pool, Some(&mut environment)).await;
        pool.close().await;
    }
    assert_eq!(
        frame
            .environment_region_day_length()
            .expect("the post")
            .wait()
            .await
            .expect("the frame answers"),
        Some(86400),
        "the frame reads the module the region wrote, not a copy taken at install"
    );
}

/// Two saves in a row keep their order: admitted true then false, the stored
/// column is false. Run the other way round the column would be true, so the
/// assertion is about the order and not only about the last value.
#[tokio::test]
async fn two_saves_in_a_row_keep_their_order() {
    let (_dir, connection) = copied_settings_db("ferroan-q803-order");
    assert!(!stored_use_estate_sun(&connection).await);

    let frame = Arc::new(TerrainFrame::start_without_map().expect("a frame"));
    let (jobs, inbox) = mpsc::channel(WRITE_QUEUE);
    let settings = frame.settings_save_inbox().expect("the queue is there");
    let worker = spawn_write_worker_with_settings(
        Arc::clone(&frame),
        inbox,
        settings,
        Some(ObjectStore {
            connection: connection.clone(),
            kind: ObjectStoreKind::Sqlite,
        }),
        STORED_REGION,
        None,
    );

    let (first_tx, first) = oneshot::channel();
    let (second_tx, second) = oneshot::channel();
    // Both admitted before either is awaited, so the worker sees two jobs on
    // one queue and the order it drains them in is the order they went in.
    frame
        .save_region_settings(true, Some(first_tx))
        .expect("the post");
    frame
        .save_region_settings(false, Some(second_tx))
        .expect("the post");

    assert!(first.await.expect("the first save answers").is_ok());
    assert!(second.await.expect("the second save answers").is_ok());
    assert!(
        !stored_use_estate_sun(&connection).await,
        "the second save ran after the first, so the column holds its value"
    );

    drop(jobs);
    worker.await.expect("the worker ends");
}

/// The save runs on the region's worker and not on the frame thread: with no
/// worker draining the queue the admit still answers, the column is still the
/// C#-written one, and the caller's answer has not arrived — then the same
/// queue, handed to the worker, persists it.
///
/// The two negatives are taken behind a barrier the frame thread itself
/// answers, because [`TerrainFrame::save_region_settings`] only posts and
/// returns: without one they would race the frame thread rather than follow
/// it, and `stored_use_estate_sun` opens a fresh pool, so a frame that wrote
/// the row inline could lose that race and leave this test green under the
/// very mutation it names.
#[tokio::test]
async fn the_save_runs_on_the_workers_and_not_on_the_frames() {
    let (_dir, connection) = copied_settings_db("ferroan-q803-thread");
    let frame = Arc::new(TerrainFrame::start_without_map().expect("a frame"));
    let (done_tx, mut done) = oneshot::channel();
    frame
        .save_region_settings(true, Some(done_tx))
        .expect("the post");

    // The barrier. Both requests go through `TerrainFrame::request`, the one
    // `mpsc` sender the frame loop `recv_timeout`s in order, so an answer to
    // the second proves the frame thread has already served the first. It
    // needs no module: the door answers `None` before the region installs one,
    // which is what `the_door_reads_a_getter_through_the_frame` asserts of the
    // same call, and the answer is the frame thread's and not the test's.
    assert_eq!(
        frame
            .environment_region_day_length()
            .expect("the barrier")
            .wait()
            .await
            .expect("the frame answers"),
        None,
        "the barrier is the door's own pre-install answer"
    );

    // The frame thread has served the save's request and the store is
    // untouched: nothing on it wrote the row, and nothing waited for a writer
    // to. An inline write is not merely late here, it is unavailable — `Scene`
    // holds no store handle, which is the structural reason the row cannot be
    // written on this thread.
    assert!(
        !stored_use_estate_sun(&connection).await,
        "the frame thread did not store the row"
    );
    assert!(
        matches!(
            done.try_recv(),
            Err(tokio::sync::oneshot::error::TryRecvError::Empty)
        ),
        "the caller has not been answered because no worker has run the job"
    );

    // The same queue, now drained by the region's worker.
    let (jobs, inbox) = mpsc::channel(WRITE_QUEUE);
    let settings = frame.settings_save_inbox().expect("the queue is there");
    let worker = spawn_write_worker_with_settings(
        Arc::clone(&frame),
        inbox,
        settings,
        Some(ObjectStore {
            connection: connection.clone(),
            kind: ObjectStoreKind::Sqlite,
        }),
        STORED_REGION,
        None,
    );
    assert!(
        done.await.expect("the save answers").is_ok(),
        "the worker stored the row"
    );
    assert!(stored_use_estate_sun(&connection).await);

    drop(jobs);
    worker.await.expect("the worker ends");
}

/// A failed save is reported: the caller's answer carries the store's own
/// words and the row is untouched. The store is a file that exists and is not
/// a database, so the read fails and `save_settings_row` answers `Err` at it,
/// the leg the five viewer-driven paths log and drop.
#[tokio::test]
async fn a_failed_save_is_reported_and_the_row_is_untouched() {
    let dir = TempDir::new("ferroan-q803-failed");
    let path = dir.path().join("RegionStore.db");
    std::fs::write(&path, b"this file is not a SQLite database").unwrap();
    let connection = format!("Data Source={};Version=3", path.display());

    let frame = Arc::new(TerrainFrame::start_without_map().expect("a frame"));
    let (jobs, inbox) = mpsc::channel(WRITE_QUEUE);
    let settings = frame.settings_save_inbox().expect("the queue is there");
    let worker = spawn_write_worker_with_settings(
        Arc::clone(&frame),
        inbox,
        settings,
        Some(ObjectStore {
            connection: connection.clone(),
            kind: ObjectStoreKind::Sqlite,
        }),
        STORED_REGION,
        None,
    );
    let (done_tx, done) = oneshot::channel();
    frame
        .save_region_settings(true, Some(done_tx))
        .expect("the post");

    let answer = done.await.expect("the save answers");
    let error = answer.expect_err("the store refused the read, so the save failed");
    assert!(
        error.contains("the settings store read failed"),
        "the answer carries the leg's own words: {error}"
    );
    assert!(
        !path.exists()
            || std::fs::read(&path).is_err()
            || std::fs::read(&path).unwrap() == b"this file is not a SQLite database",
        "the refused save left the store as it found it"
    );

    drop(jobs);
    worker.await.expect("the worker ends");
}

/// A save with no store configured answers `Ok` and stores nothing: the pin's
/// `OnSave?.Invoke(this)` with no subscriber, the refusal
/// `save_settings_row` documents and the five viewer-driven paths share.
#[tokio::test]
async fn a_save_with_no_store_answers_ok_and_stores_nothing() {
    let frame = Arc::new(TerrainFrame::start_without_map().expect("a frame"));
    let (jobs, inbox) = mpsc::channel(WRITE_QUEUE);
    let settings = frame.settings_save_inbox().expect("the queue is there");
    let worker = spawn_write_worker_with_settings(
        Arc::clone(&frame),
        inbox,
        settings,
        None,
        STORED_REGION,
        None,
    );
    let (done_tx, done) = oneshot::channel();
    frame
        .save_region_settings(true, Some(done_tx))
        .expect("the post");
    assert!(
        done.await.expect("the save answers").is_ok(),
        "no store is the pin's event with no subscriber, not a failure"
    );
    drop(jobs);
    worker.await.expect("the worker ends");
}

/// The save writes the pin's three inert sun constants over the legacy values
/// the C#-written row carries, moves the one column it was asked to move, and
/// leaves every other column the C# side wrote exactly as it found it. The
/// constants are `RegionSettings.cs` 377-407's getters — `SunVector` is
/// `Vector3.Zero`, `FixedSun` is `false`, `SunPosition` is `0` — over empty
/// setters, and `prepared()` stores them whatever the row kept, which is what
/// the pin's `StoreRegionSettings` does with the same three properties
/// (`PGSQLSimulationData.cs` 1673-1678).
#[tokio::test]
async fn the_save_writes_the_pins_sun_constants_and_leaves_the_rest_of_the_row() {
    let (_dir, connection) = copied_settings_db("ferroan-q803-constants");
    let before = row_dump(&connection).await;
    assert!(!before.is_empty(), "the C#-written row is there");
    let column = |name: &str| {
        before
            .iter()
            .find(|(key, _)| key == name)
            .unwrap_or_else(|| panic!("the store has no column {name}"))
            .1
            .clone()
    };
    // The legacy values the pin's own getters would never store.
    assert_eq!(column("use_estate_sun"), "0");
    assert_eq!(column("fixed_sun"), "1");
    assert_eq!(column("sun_position"), "1.25");
    assert_eq!(column("sunvectorx"), "0.25");
    assert_eq!(column("sunvectory"), "-0.5");
    assert_eq!(column("sunvectorz"), "0.75");

    let frame = Arc::new(TerrainFrame::start_without_map().expect("a frame"));
    let (jobs, inbox) = mpsc::channel(WRITE_QUEUE);
    let settings = frame.settings_save_inbox().expect("the queue is there");
    let worker = spawn_write_worker_with_settings(
        Arc::clone(&frame),
        inbox,
        settings,
        Some(ObjectStore {
            connection: connection.clone(),
            kind: ObjectStoreKind::Sqlite,
        }),
        STORED_REGION,
        None,
    );
    let (done_tx, done) = oneshot::channel();
    frame
        .save_region_settings(true, Some(done_tx))
        .expect("the post");
    assert!(done.await.expect("the save answers").is_ok());
    drop(jobs);
    worker.await.expect("the worker ends");

    let after = row_dump(&connection).await;
    assert_eq!(
        after.len(),
        before.len(),
        "the save added and dropped no column"
    );
    let moved: Vec<(&str, String, String)> = before
        .iter()
        .map(|(key, old)| {
            let new = after
                .iter()
                .find(|(other, _)| other == key)
                .unwrap_or_else(|| panic!("the column {key} is gone"))
                .1
                .clone();
            (key.as_str(), old.clone(), new)
        })
        .filter(|(_, old, new)| old != new)
        .collect();
    let mut keys: Vec<&str> = moved.iter().map(|(key, _, _)| *key).collect();
    keys.sort_unstable();
    let mut expected_keys = vec![
        // The six the sun settings own.
        "use_estate_sun",
        "fixed_sun",
        "sun_position",
        "sunvectorx",
        "sunvectory",
        "sunvectorz",
        // And the five the seed left raw and the pin's own property setters
        // clamp or substitute: `TerrainRaiseLimit` and `TerrainLowerLimit`
        // through `Utils.Clamp` (`RegionSettings.cs` 353, 360), the two
        // elevations through `Constants.MinTerrainHeightmap` and
        // `MaxTerrainHeightmap`, and the nil texture through the classic
        // setter's shipped default (`RegionSettings.cs` 227-255). The save
        // writes what the pin's `StoreRegionSettings` writes for all five, so
        // they move too — and to the values the pin's own loader recorded.
        "elevation_1_sw",
        "elevation_2_ne",
        "terrain_lower_limit",
        "terrain_raise_limit",
        "terrain_texture_1",
    ];
    expected_keys.sort_unstable();
    assert_eq!(
        keys, expected_keys,
        "exactly the eleven columns the pin's setters move, and nothing else"
    );

    // The sun columns are the pin's constants, not the legacy values the row
    // carried: `RegionSettings.cs` 377-407's getters over empty setters.
    let after_column = |name: &str| {
        after
            .iter()
            .find(|(key, _)| key == name)
            .unwrap_or_else(|| panic!("the store has no column {name}"))
            .1
            .clone()
    };
    assert_eq!(
        after_column("use_estate_sun"),
        "1",
        "the column the save was asked to move"
    );
    assert_eq!(
        after_column("fixed_sun"),
        "0",
        "`FixedSun` is the constant false"
    );
    assert_eq!(
        after_column("sun_position"),
        "0",
        "`SunPosition` is the constant 0"
    );
    assert_eq!(
        after_column("sunvectorx"),
        "0",
        "`SunVector` is `Vector3.Zero`"
    );
    assert_eq!(
        after_column("sunvectory"),
        "0",
        "`SunVector` is `Vector3.Zero`"
    );
    assert_eq!(
        after_column("sunvectorz"),
        "0",
        "`SunVector` is `Vector3.Zero`"
    );

    // The other five are compared against the pin's own read of this same
    // file, `fixtures/regionstore/settings.json`, which `cargo xtask
    // regionstore settings` wrote from `settings-load` — the pin's
    // `SQLiteSimulationData` loader through the property setters. So the
    // expected value is the C# side's, not a Ferroan round trip's.
    let dump: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/regionstore/settings.json"))
            .expect("the pin's own read of the store parses");
    let number = |name: &str| {
        dump[name]
            .as_f64()
            .unwrap_or_else(|| panic!("the pin's dump has no number {name}"))
            .to_string()
    };
    // Wire order for the elevations is SW, NW, SE, NE (`settings.rs`'s own
    // note on `terrain_start_heights`), so the two the seed left out of range
    // are index 0 and index 3.
    let start = dump["terrain_start_heights"]
        .as_array()
        .expect("the pin's elevations");
    let ranges = dump["terrain_height_ranges"]
        .as_array()
        .expect("the pin's ranges");
    let textures = dump["terrain_textures"]
        .as_array()
        .expect("the pin's textures");
    assert_eq!(
        after_column("terrain_raise_limit"),
        number("terrain_raise_limit")
    );
    assert_eq!(
        after_column("terrain_lower_limit"),
        number("terrain_lower_limit")
    );
    assert_eq!(
        after_column("elevation_1_sw"),
        start[0].as_f64().expect("a number").to_string()
    );
    assert_eq!(
        after_column("elevation_2_ne"),
        ranges[3].as_f64().expect("a number").to_string()
    );
    assert_eq!(
        after_column("terrain_texture_1"),
        textures[0].as_str().expect("a uuid"),
        "the nil texture became the shipped default the pin's loader recorded"
    );
}

/// The scene-side home reads the column the C# side wrote: the stored row's
/// `use_estate_sun` is what the pin's own loader recorded
/// (`fixtures/regionstore/settings.json`), and a save of the model the load
/// produced writes that same value back, so the two halves of the round trip
/// agree with the C# side rather than with Ferroan's defaults.
#[tokio::test]
async fn the_scene_side_home_reads_the_column_the_csharp_store_wrote() {
    let (_dir, connection) = copied_settings_db("ferroan-q803-home");
    let dump: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/regionstore/settings.json"))
            .expect("the pin's own read of the store parses");
    let recorded = STORED_REGION.hyphenated().to_string();
    assert_eq!(
        dump["region"].as_str(),
        Some(recorded.as_str()),
        "the dump is the pin's read of the region under test"
    );
    assert_eq!(
        dump["use_estate_sun"].as_bool(),
        Some(false),
        "the pin's loader read the column as false"
    );
    assert!(!stored_use_estate_sun(&connection).await);

    // The scene-side home, built the way startup builds it: the loaded row
    // through `RegionInfoModel::new`, which is the production path
    // (`RegionInfoSettings::from_stored` at region_info.rs 296). The assertion
    // is not vacuous because the model's own default is the pin's field
    // initializer, true (`RegionSettings.cs` 363): a home that never read the
    // row would answer true and fail here, while the stored column and the
    // pin's loader both say false.
    assert!(
        ferroan_scene::RegionInfoSettings::default().use_estate_sun,
        "the pin's fresh `RegionSettings` starts at true, so the row's false is a read"
    );
    let loaded = match open_region_settings(&connection, STORED_REGION, ObjectStoreKind::Sqlite)
        .await
        .expect("the store reads")
    {
        SettingsSource::Row(Some(row)) => *row,
        other => panic!("the C#-written row is gone: {other:?}"),
    };
    let model = ferroan_scene::RegionInfoModel::new("Q803", "", 100, 100, Some(&loaded), None);
    assert!(
        !model.settings.use_estate_sun,
        "the scene-side home read the column the C# side wrote"
    );
    assert_eq!(
        dump["use_estate_sun"].as_bool(),
        Some(model.settings.use_estate_sun),
        "the model agrees with the pin's own read of the same file"
    );

    // The three inert properties answer the pin's constants over its empty
    // setters (`RegionSettings.cs` 377-407), whatever the row kept: the stored
    // row carries `fixed_sun` 1, `sun_position` 1.25 and a non-zero
    // `sun_vector`, and the model still answers false, 0 and Zero.
    assert!(
        !model.settings.fixed_sun(),
        "`FixedSun` is the constant false"
    );
    assert_eq!(model.settings.sun_position(), 0.0, "`SunPosition` is 0");
    assert_eq!(model.settings.sun_vector(), [0.0; 3], "`SunVector` is Zero");

    // The loaded row itself, which is where the two sides differ and why the
    // model's getters are constants and not reads of it. The pin's
    // `BuildRegionSettings` assigns all three through the properties whose
    // setters are empty (`RegionSettings.cs` 377-407), so the object it loads
    // holds Zero, false and 0 whatever the columns carry; Ferroan's load
    // hard-codes `fixed_sun` false (settings.rs 992) and retains the other
    // two columns as data, which settings.rs 156-158 records and no handshake
    // field reads. Every save writes the constants over them anyway —
    // `prepared` at settings.rs 488-490 is what the test above proves — so
    // the retained values never reach a row the pin could read differently.
    assert!(!loaded.fixed_sun, "the load hard-codes the constant false");
    assert_eq!(
        loaded.sun_position, 1.25,
        "the legacy column is retained as data"
    );
    assert_eq!(
        loaded.sun_vector,
        [0.25, -0.5, 0.75],
        "the legacy columns are retained"
    );
}

/// The queue is bounded and the bound reports: four saves the frame has
/// admitted and the region's worker has not taken fit, and the fifth is
/// refused with its own readout. No worker is started, so the four stay in the
/// queue and the fifth meets a full one.
///
/// The bound's *value* is pinned by the assertion below and not by the loop.
/// The loop reads `SETTINGS_SAVE_JOBS`, so on its own it passes for any bound:
/// raise the constant and N admits still fit and the N+1th is still refused,
/// green, while `docs/limits/region.settings-saves.md` and the `catalog.rs` doc
/// comment both still say four. The literal is the documented number and the
/// shape is the three the crate's siblings already use — `INVENTORY_REZ_JOBS`,
/// `GIVE_JOBS` and `RESPONSE_JOBS` each assert their own constant against the
/// number the limits record, in `frame.rs`'s test module — so raising the
/// constant reddens here and the limit row has to move with it. The mutation
/// that proves the assertion is `SETTINGS_SAVE_JOBS: usize = 5` in
/// `crates/ferroan-scene/src/environment_door.rs`, which reddens this test and
/// no other in the file.
#[tokio::test]
async fn the_settings_save_queue_is_bounded_and_reports() {
    assert_eq!(
        ferroan_scene::SETTINGS_SAVE_JOBS,
        4,
        "docs/limits/region.settings-saves.md documents four queued saves"
    );
    let frame = Arc::new(TerrainFrame::start_without_map().expect("a frame"));
    let mut answered = Vec::new();
    for index in 0..ferroan_scene::SETTINGS_SAVE_JOBS {
        let (done_tx, done) = oneshot::channel();
        frame
            .save_region_settings(index % 2 == 0, Some(done_tx))
            .expect("the post");
        answered.push(done);
    }
    let (extra_tx, extra) = oneshot::channel();
    frame
        .save_region_settings(true, Some(extra_tx))
        .expect("the post");

    let error = extra
        .await
        .expect("the refused save answers")
        .expect_err("a full queue refuses the save");
    assert!(error.contains("full"), "the refusal says why: {error}");
    assert!(
        ferroan_diag::metrics().contains("region.settings-saves"),
        "the bound left its readout"
    );
    for mut done in answered {
        assert!(
            matches!(
                done.try_recv(),
                Err(tokio::sync::oneshot::error::TryRecvError::Empty)
            ),
            "no admitted save was answered: no worker has run"
        );
    }
    // The queue is the frame's own, so taking it is what lets a worker drain
    // the four; without this the test's frames would leak an open queue.
    assert!(frame.settings_save_inbox().is_some());
}

/// The queue's other refusal: a save admitted from a frame whose receiver is
/// gone. The sender for the queue lives on `Scene`
/// (`frame/scene_state.rs` 582-591) and the receiver is handed to the write
/// worker once, at startup (`startup.rs` 1572-1583), so taking it with
/// [`TerrainFrame::settings_save_inbox`] and dropping it without spawning a
/// worker is the frame in that state. The admit then meets
/// `TrySendError::Closed` at `scene_environment_door.rs` 170-189 — the log line
/// and the caller's `Err` — and neither is the bounded test's, because a full
/// queue is a queue that is still open and a closed one has nobody on the other
/// end at all.
///
/// The first-pass review routed this state through `stage_estate`'s `None` arm,
/// and that route does not hold; what was measured instead is here rather than
/// the review's sentence. The arm fires only when the inbox was already taken,
/// `stage_estate` is the one production taker of it —
/// `grep -rn "settings_save_inbox(" crates/ --include=*.rs | grep -v /tests/`
/// answers the definition, that single call site and the one source-assertion
/// string in `main.rs` — and it is called once (`startup.rs` 102), so a region
/// that starts once never reaches `None`. The reachable shape is the worker's
/// own end: `run_worker` returns when the write queue closes
/// (`region_info_write.rs` 474) and shutdown aborts it (`startup.rs` 1889 and
/// 2119), which drops the receiver while the sender lives on `Scene`. The gap
/// the review named is real whatever the route — the arm is new in this row, no
/// test in either suite reached it, and its sibling `Full` arm has one — so the
/// test is here and the route is corrected.
///
/// Three mutants of the arm against this test and a control, measured at this
/// tip, each restore proved by sha256 before the next went on: answering
/// `Ok(())` reddens `expect_err` with "a closed queue refuses the save: ()";
/// answering the `Full` arm's words reddens the `contains("closed")` assertion
/// and names the wrong refusal; and not answering at all drops `job`'s sender
/// with it, so `done.await` answers `RecvError(())` and the `expect` panics.
/// 101, 101, 101 against a control of 0.
///
/// The row comparison has no mutant of this arm, and the reason is structural
/// and not an oversight: `Scene` holds no store handle, which
/// `the_save_runs_on_the_workers_and_not_on_the_frames` already records as "the
/// structural reason the row cannot be written on this thread", so no
/// implementation of the frame's arm can write a row and the dump guards a
/// scene that one day can. It is not comparing a constant — the first run of
/// this test reddened on it over one column, `terrain_texture_1`, the loader's
/// own repair described in the comment below.
#[tokio::test]
async fn a_save_with_no_queue_receiver_is_refused_and_stores_nothing() {
    let (_dir, connection) = copied_settings_db("ferroan-q803-closed");
    // The loader's own read goes first, and it is a writer, not a pure read:
    // `open_region_settings` runs `resolve_terrain_settings`
    // (`settings.rs` 1165-1216), which repairs a nil terrain texture to the
    // classic default in place when `needs_terrain_save` (1143-1146) sees one —
    // and the seed row's `terrain_texture_1` is the nil the fixture left, so
    // the first read moves that one column and leaves the other fifty. The
    // snapshot below is taken *after* that read and not before it, so the
    // repair is in the baseline and every difference the comparison at the end
    // can see is the refused save's and nothing else's; snapshotting first
    // reddens this test on the loader's own work, which is what the first run
    // of it did. Production does the same read at startup, before any script
    // can ask for a save.
    assert!(
        !stored_use_estate_sun(&connection).await,
        "the seed holds the pin's `false`, so the save of `true` is a transition and not a restatement"
    );
    // The whole row and not the sun column alone: the refused save asks for
    // `true`, so a worker that ran would move that column, but the dump also
    // catches a save that moved some other column or wrote a second row, which
    // one field cannot see.
    let before = row_dump(&connection).await;
    assert!(!before.is_empty(), "the C#-written row is the baseline");

    let frame = Arc::new(TerrainFrame::start_without_map().expect("a frame"));
    let settings = frame.settings_save_inbox().expect("the queue is there");
    drop(settings);
    assert!(
        frame.settings_save_inbox().is_none(),
        "the queue is taken once, so the frame holds no receiver and the slot is empty"
    );

    let (done_tx, done) = oneshot::channel();
    frame
        .save_region_settings(true, Some(done_tx))
        .expect("the post: a running frame admits the request and refuses the queue");

    let error = done
        .await
        .expect("the refused save answers")
        .expect_err("a closed queue refuses the save");
    assert!(
        error.contains("closed"),
        "the refusal names the closed queue and not the full one: {error}"
    );

    // The answer is the frame thread's own — the `Closed` arm sends inline, on
    // the frame thread, with no worker anywhere in the path — so by the time
    // `done` resolves the request has been served and this read cannot race it.
    assert_eq!(
        row_dump(&connection).await,
        before,
        "the refused save wrote no row, column for column"
    );
    assert!(
        !stored_use_estate_sun(&connection).await,
        "and the sun column is still the one the C# store wrote"
    );
}

/// The write worker still serves the five viewer-driven paths with a settings
/// leg attached: a covenant job queued on the same channel runs to its row
/// write, and the settings leg answers after it. The order the test asserts is
/// the test's and not the worker's — `run_worker` `select!`s over the two
/// queues and takes whichever job is ready first — so the covenant job is
/// polled out of the row before the second save is posted, and what the test
/// proves is that both legs are served rather than that one followed the other.
///
/// The job carries one id and not an empty `ids`, and that is the whole
/// difference between a job that is observed and one that is not:
/// `write_covenant_job` loops over `ids`, so an empty vector runs no body at
/// all, the (260) covenant path has no answer channel, and a worker that
/// discarded everything on the inbox queue would answer none of it. Both shapes
/// redden this test at the poll's own 20 s timeout — the empty `ids` put back,
/// and the covenant arm's save handed `None` for the store so the frame's model
/// move runs and the row write does not — which is the finding the review round
/// raised against it and the measurement that closed it.
///
/// The sun column is read after the covenant job and before either save, and
/// that order is what makes the read mean anything. `save_covenant_row` writes
/// `apply_row`'s twelve fields and `use_estate_sun` is not one of them, so the
/// column the C# store wrote survives the job — but the frame's model is the
/// default and its `use_estate_sun` is `true` (`region_info.rs` 288, the pin's
/// field initializer at `RegionSettings.cs` 363), while the seed row's is
/// `false`. Reading after a save of `true` would put the same `true` on both
/// sides and the read would pass whatever `apply_row` did; reading while the
/// row still holds the seed's `false` makes a thirteenth field store `true` over
/// it and redden. The self-review's seventh draw found the first shape, and the
/// mutation that proves the second is `apply_row` gaining
/// `row.use_estate_sun = self.use_estate_sun`.
#[tokio::test]
async fn the_worker_still_serves_the_viewer_driven_jobs_with_a_settings_leg() {
    let (_dir, connection) = copied_settings_db("ferroan-q803-mixed");
    let frame = Arc::new(TerrainFrame::start_without_map().expect("a frame"));
    let (jobs, inbox) = mpsc::channel(WRITE_QUEUE);
    let settings = frame.settings_save_inbox().expect("the queue is there");
    let worker = spawn_write_worker_with_settings(
        Arc::clone(&frame),
        inbox,
        settings,
        Some(ObjectStore {
            connection: connection.clone(),
            kind: ObjectStoreKind::Sqlite,
        }),
        STORED_REGION,
        None,
    );

    // An id the C#-written row does not carry, so the poll below cannot pass on
    // the row it started from.
    let seeded = match open_region_settings(&connection, STORED_REGION, ObjectStoreKind::Sqlite)
        .await
        .expect("the store reads")
    {
        SettingsSource::Row(Some(row)) => row.covenant,
        other => panic!("the C#-written row is gone: {other:?}"),
    };
    let covenant = Uuid::from_u128(0x80301);
    let at = 1_700_000_456i32;
    assert_ne!(seeded, covenant, "the poll below is not vacuous");

    // The covenant job runs first, while the row still carries the column the
    // C# store wrote and before any save of this test moves it. The order is
    // the whole of the read below observing something: the model's
    // `use_estate_sun` is `true` and the seed row's is `false`, so a covenant
    // save that copied the model onto the row reddens it, and a save of `true`
    // first would put the same value on both sides and prove nothing.
    jobs.send(RegionWriteJob::Covenant(
        ferroan_region::region_info_write::CovenantWriteJob {
            ids: vec![covenant],
            at,
        },
    ))
    .await
    .expect("the viewer-driven queue takes the job");

    // Polled out of the row, the shape the crate's own covenant test uses for
    // "the worker stored it". `select!` gives no order between the two queues,
    // so this is what turns "the job was queued" into "the job ran".
    let row = tokio::time::timeout(std::time::Duration::from_secs(20), async {
        loop {
            if let SettingsSource::Row(Some(row)) =
                open_region_settings(&connection, STORED_REGION, ObjectStoreKind::Sqlite)
                    .await
                    .expect("the store reads")
                && row.covenant == covenant
            {
                break *row;
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the worker served the viewer-driven queue with the settings leg attached");
    assert_eq!(
        row.covenant_datetime, at,
        "the row carries the stamp the job took, so the job ran and not merely closed"
    );

    // The covenant save writes the model's twelve fields through `apply_row`,
    // and `use_estate_sun` is not one of them, so the column the C# store wrote
    // survives it.
    assert!(
        !stored_use_estate_sun(&connection).await,
        "the covenant save moves `apply_row`'s twelve fields and leaves the \
         sun column the C# store wrote, which is not the model's default"
    );

    let (done_tx, done) = oneshot::channel();
    frame
        .save_region_settings(true, Some(done_tx))
        .expect("the post");
    assert!(
        done.await.expect("the first save answers").is_ok(),
        "the worker went back to the settings leg after a viewer-driven job"
    );
    assert!(
        stored_use_estate_sun(&connection).await,
        "the save's value is in the row, which the seed did not carry"
    );

    let (done_tx, done) = oneshot::channel();
    frame
        .save_region_settings(false, Some(done_tx))
        .expect("the post");
    assert!(done.await.expect("the second save answers").is_ok());
    assert!(!stored_use_estate_sun(&connection).await);

    drop(jobs);
    worker.await.expect("the worker ends");
}

/// The settings leg closing is not the worker's stop. The frame's sender for
/// the queue lives on `Scene`, so it closes when the scene does and the write
/// queue may still hold jobs, which is why `run_worker` swaps the closed
/// receiver for one that never yields instead of returning.
///
/// No test could reach that branch from the frame's own side: the worker holds
/// an `Arc<TerrainFrame>`, so dropping the test's handle does not drop the
/// scene. Of the twelve tests here seven start a worker and five start none,
/// so five cannot reach the loop at all — the twelfth, which closes the queue
/// from the frame's side, is one of the five and starts no worker, so it cannot
/// reach the loop either; of the six that started one before
/// this test, every one closes the *write* queue at its end, and that arm
/// returns from the loop at `region_info_write.rs` 474 before the settings
/// receiver ever yields `None`. This
/// drives the same state one step earlier — a receiver whose only sender is
/// already gone — and then puts a viewer-driven job through the worker and
/// reads its row write, so the `None => closed = true` arm at
/// `region_info_write.rs` 488 is reached and the write queue is proved served
/// after it.
///
/// What this does not prove is that deleting the swap would redden it. With
/// the `if closed` block gone, `closed` is written and never read, which
/// `cargo clippy --workspace --all-targets -- -D warnings` refuses as an
/// unused assignment, so that mutation belongs to the lint and not to the
/// test. Changing the arm to `None => return` instead is caught here, and not
/// by the timeout below: the worker leaves and drops the write queue's
/// receiver with it, so the post fails with `SendError` before the poll
/// starts. A worker that left between the post and the row write would show
/// up as the poll's timeout instead, and both are failures.
///
/// Both halves are measured, and the first draw of the second is the reason
/// for the ordering below. Deleting the swap reddens clippy with 101 —
/// "variable `closed` is assigned to, but never used" and "value assigned to
/// `closed` is never read" — and leaves this test green, as claimed.
/// `None => return` was run against the test as it was first written and the
/// test **passed**: one control and one mutation in that draw, green apiece,
/// so the mutation survived. The cause is `tokio::select!`'s own tie-break:
/// with the settings leg closed before the spawn and the covenant job posted
/// straight after, both legs were ready at the worker's first poll, and a
/// select with two ready branches picks between them at random, so the job
/// went through on the coin toss and the closed leg was never the worker's
/// next step. `Sender::send` on a channel with room is what put the job there
/// first — it completes without yielding. The yields after the spawn remove
/// the tie: the write queue is empty when the leg closes, so the `None` arm
/// is the only branch that can be taken. The current-thread flavor is what
/// makes a yield exact rather than a hope, since a spawned task on that
/// runtime cannot run until this one yields, and the flavor is declared here
/// rather than left to the attribute's default because the test's correctness
/// now depends on it. Three controls and three mutations after the fix:
/// `0,0,0` and `101,101,101`, each mutation run panicking at the post in
/// 0.01 s rather than one green in three.
#[tokio::test(flavor = "current_thread")]
async fn the_workers_settings_leg_closing_does_not_stop_the_write_queue() {
    let (_dir, connection) = copied_settings_db("ferroan-q803-legclosed");
    let frame = Arc::new(TerrainFrame::start_without_map().expect("a frame"));
    let (jobs, inbox) = mpsc::channel(WRITE_QUEUE);

    // The settings leg, closed before the worker starts: the channel the frame
    // would hand over, with its one sender dropped.
    let (settings_tx, settings) = mpsc::channel::<ferroan_scene::SettingsSaveJob>(1);
    drop(settings_tx);

    let worker = spawn_write_worker_with_settings(
        Arc::clone(&frame),
        inbox,
        settings,
        Some(ObjectStore {
            connection: connection.clone(),
            kind: ObjectStoreKind::Sqlite,
        }),
        STORED_REGION,
        None,
    );

    // Let the worker reach its first `select!` with the write queue still
    // empty, so the closed settings leg is the only branch it can take. The
    // count is margin: one yield parks it, since the `None` arm, the swap and
    // the second poll all complete inside that first run.
    for _ in 0..4 {
        tokio::task::yield_now().await;
    }

    let covenant = Uuid::from_u128(0x80302);
    let at = 1_700_000_789i32;
    jobs.send(RegionWriteJob::Covenant(
        ferroan_region::region_info_write::CovenantWriteJob {
            ids: vec![covenant],
            at,
        },
    ))
    .await
    .expect("the write queue takes the job");

    let row = tokio::time::timeout(std::time::Duration::from_secs(20), async {
        loop {
            if let SettingsSource::Row(Some(row)) =
                open_region_settings(&connection, STORED_REGION, ObjectStoreKind::Sqlite)
                    .await
                    .expect("the store reads")
                && row.covenant == covenant
            {
                break *row;
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the worker served the write queue with its settings leg closed");
    assert_eq!(
        row.covenant_datetime, at,
        "the job ran to its row write, so the closed leg did not stop it"
    );

    drop(jobs);
    worker.await.expect("the worker ends");
}
