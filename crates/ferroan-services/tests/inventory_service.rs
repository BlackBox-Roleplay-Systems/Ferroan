// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Replay the pinned `POST /xinventory` observations.
//!
//! [tools/inventory-oracle](../../../tools/inventory-oracle/README.md) runs the
//! pin's `XInventoryService` and `XInventoryConnectorPostHandler` on a real
//! HTTP server over SQLite, the one backend the Q28a store speaks, and records
//! every reply and both tables. These tests send the same bodies to Ferroan and
//! compare. Nothing here is a Ferroan round trip: the expected bytes and rows
//! come from C#.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use axum::body::{Body, to_bytes};
use axum::http::{Request, header};
use ferroan_config::Config;
use ferroan_db::{Backend, Pool};
use ferroan_services::InventoryHttp;
use serde_json::{Value, json};
use sqlx::Row;
use tower::ServiceExt;

fn config(connection: &str) -> Config {
    let mut config = Config::default();
    config.set(
        "InventoryService",
        "LocalServiceModule",
        "OpenSim.Services.InventoryService.dll:XInventoryService",
    );
    config.set(
        "InventoryService",
        "StorageProvider",
        "OpenSim.Data.SQLite.dll",
    );
    config.set("InventoryService", "ConnectionString", connection);
    config
}

fn fixture() -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/inventory")
        .join("service.json");
    let value: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(value["pin"], ferroan_http::REFERENCE_TRANQUILLITY_REVISION);
    assert_eq!(value["suite"].as_str().unwrap(), "inventory");
    assert_eq!(value["backend"].as_str().unwrap(), "sqlite");
    value
}

/// A fresh copy of the committed schema, the file the oracle seeds and this
/// replays against, so both sides read the same rows.
async fn open() -> (InventoryHttp, Pool, ferroan_testkit::TempDir) {
    let dir = ferroan_testkit::TempDir::new("ferroan-inventory");
    let path = dir.path().join("XInventoryStore.db");
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/db/sqlite/XInventoryStore.db");
    std::fs::copy(&source, &path).unwrap();
    let connection = format!("Data Source={};Version=3;", path.display());
    let http = InventoryHttp::open(&config(&connection)).await.unwrap();
    let pool = Pool::connect(Backend::Sqlite, &connection).await.unwrap();
    (http, pool, dir)
}

#[tokio::test]
async fn sqlite_inventory_http_matches_the_pin() {
    // Held for the whole replay, which reads no counter of its own: this is the
    // one test whose request set grows with the oracle, and a step that crossed
    // a bound would otherwise be free to land between another test's `before`
    // snapshot and its re-read. See BOUNDS_SERIAL.
    let _bounds = BOUNDS_SERIAL.lock().await;
    let (http, pool, dir) = open().await;
    let fixture = fixture();
    let rules = expected(Backend::Sqlite, &fixture);
    let mut observed = Vec::new();
    let counts = replay(&http, &pool, &fixture, &rules, &mut observed).await;
    assert!(
        observed.is_empty(),
        "{} of the recording's observations differ:\n{}",
        observed.len(),
        observed.join("\n")
    );
    assert!(
        counts.skipped.is_empty(),
        "a SQLite seed step was skipped: {:?}",
        counts.skipped
    );
    for (label, _, _, why) in rules.readings {
        assert!(
            counts.declared_readings.iter().any(|own| own == label),
            "the step {label} was declared a reading and this run answered the recording's own \
             bytes for it, so the rule waives a difference the recording does not have: {why}"
        );
    }
    // The service opened the pool from configuration; close it before the
    // guard removes the folder, and fail on a leftover (docs/TESTING.md).
    pool.close().await;
    http.closer().close().await;
    dir.assert_removed();
}

/// The backend `FERROAN_INVENTORY_SQL_REPLAY` names, or `None` when it is unset
/// and the replay was not run.
fn replay_backend() -> Option<Backend> {
    match std::env::var("FERROAN_INVENTORY_SQL_REPLAY")
        .ok()
        .as_deref()
    {
        None => None,
        Some("mysql") => Some(Backend::Mysql),
        Some("postgres") => Some(Backend::Postgres),
        Some(other) => panic!(
            "FERROAN_INVENTORY_SQL_REPLAY is {other:?}, which names neither of the two backends \
             this replay runs on"
        ),
    }
}

/// The ini the two SQL backends are opened from: the same section and module the
/// SQLite one is, with the provider `ferroan-services`' open reads and the
/// connection string `FERROAN_INVENTORY_SQL_CONNECTION` carries.
fn sql_config(backend: Backend, connection: &str) -> Config {
    let mut config = Config::default();
    config.set(
        "InventoryService",
        "LocalServiceModule",
        "OpenSim.Services.InventoryService.dll:XInventoryService",
    );
    config.set(
        "InventoryService",
        "StorageProvider",
        match backend {
            Backend::Sqlite => "OpenSim.Data.SQLite.dll",
            Backend::Mysql => "OpenSim.Data.MySQL.dll",
            Backend::Postgres => "OpenSim.Data.PGSQL.dll",
        },
    );
    config.set("InventoryService", "ConnectionString", connection);
    config
}

/// What one backend's schema and recorded answers allow the replay to differ in.
///
/// The recording is the pin's answer over SQLite, and `docs/found/Q28g1.md`
/// states why it cannot be the expectation on the other two backends. Each rule
/// here is narrow on purpose, because a rule that is wide is a waiver: an absent
/// row is one named id on one named table with its reason, a version shortfall is
/// one named folder's capped by the version rises the recording's own steps made,
/// and a different reply is one named step's answer taken from another recorded
/// step rather than written out as a literal. A declared reading is one named
/// step whose row the pin refused and this store answers, checked against the
/// text the recording's own seed wrote into it. Every
/// difference the run observes must be covered by one of them and every one of
/// them must fire, so a difference no rule covers fails and a rule that stops
/// firing fails.
struct Expected {
    /// Steps this backend cannot run, each with the reason the run records. The
    /// run decides them from the schema and the recorded statements, not from
    /// this list; the list pins what it must decide.
    skipped: &'static [&'static str],
    /// Rows this backend's schema cannot hold, each with the reason: no snapshot
    /// carries them, the run's tables are that many shorter on that side, and a
    /// step that reads one is skipped with it.
    absent: &'static [(&'static str, &'static str, &'static str)],
    /// Folders whose version a write this backend refuses or does not perform
    /// left below the recording's: the folder, the reason, and the recorded steps
    /// whose writes leave it there. A version above the recording's, or one short
    /// by more than [`Expected::caps`] allows, fails.
    ///
    /// The steps are named so that the cap is a figure of the pin's recording and
    /// not of the run under test: [`version_cap`] reads the `version` cells the
    /// pin wrote at those steps and sums their rises, so a store regression that
    /// widens a shortfall past what the pin's SQLite recording advanced the
    /// folder by is outside the cap and fails.
    versions: &'static [(&'static str, &'static str, &'static [&'static str])],
    /// Replies this backend answers with another recorded step's answer: the
    /// step, the step whose recording is the expected answer, and why.
    replies: &'static [(&'static str, &'static str, &'static str)],
    /// Steps whose recorded answer is the pin's refusal of a row this store
    /// reads: the step, the recorded seed that wrote the row, the column whose
    /// text the answer must carry, and why. Each names one NULL text cell the
    /// pin's handler throws on and this store reads as the empty string. The
    /// text comes out of the recording's own seed statement and not out of an
    /// answer, so the expectation is the pin's and cannot drift with the
    /// handler.
    readings: &'static [(&'static str, &'static str, &'static str, &'static str)],
    /// Each named folder's version cap, filled in by [`expected`] from the
    /// recording rather than written as a literal. A folder with no rule has no
    /// entry, and a rule whose steps raised nothing caps at 0, which no shortfall
    /// reaches: both fail rather than waive.
    caps: HashMap<String, u32>,
}

/// The rules the records state for this backend, with each version rule's cap
/// taken from the recording rather than written here.
fn expected(backend: Backend, fixture: &Value) -> Expected {
    let mut rules = match backend {
        Backend::Sqlite => Expected {
            skipped: &[],
            absent: &[],
            versions: &[],
            replies: &[],
            readings: &[(
                "item with a NULL creator",
                "seed the NULL creatorID item",
                "inventoryName",
                "the seed writes a NULL creatorID, and the pin's SQLite handler throws on it — \
                 `SQLiteGenericTableHandler.cs` 208 hands `SetValue` the `DBNull` with no guard — \
                 so the connector answers the Failure document; this store reads the cell as the \
                 empty string and answers the item, whose name the seed wrote",
            )],
            caps: HashMap::new(),
        },
        Backend::Mysql => Expected {
            skipped: &[
                "seed the NULL creatorID item: MySQL declares inventoryitems.creatorID NOT NULL, \
                 so the NULL cell this step seeds cannot be seeded here and the step that reads \
                 it is not the recorded one",
                "item with a NULL creator: the row 11111111-2222-4222-8222-222222222230 it reads \
                 is one this backend's schema cannot hold, so this is not the case the recording \
                 made",
            ],
            absent: &[
                (
                    "items",
                    "11111111-2222-4222-8222-222222222230",
                    "MySQL declares inventoryitems.creatorID NOT NULL, so the NULL cell the \
                     recording's seed wrote cannot be written here and the row is not in any \
                     snapshot this backend leaves",
                ),
                (
                    "items",
                    "c9c9c9c9-c9c9-4c9c-8c9c-c9c9c9c9c947",
                    "MySQL declares inventoryitems.flags int unsigned, so the item whose flags the \
                     unchecked uint-to-int cast turned into -1 was refused at the schema and the \
                     row is in no snapshot after the step that tried to store it; the same refusal \
                     the reply rule below covers",
                ),
            ],
            versions: &[(
                "c9c9c9c9-c9c9-4c9c-8c9c-c9c9c9c9c902",
                "the add item whose flags this schema refuses never stored, so the parent folder \
                 it would have advanced is one version below the recording's from that step on",
                &["add item with a flags value that wraps"],
            )],
            replies: &[(
                "add item with a flags value that wraps",
                "unknown method",
                "the item's flags is the pin's unchecked uint-to-int cast of 4294967295, which is \
                 -1, and MySQL declares inventoryitems.flags int unsigned, so the write is refused \
                 at the schema where SQLite's untyped column stored it; the handler answers the \
                 pin's Failure document for a store that failed, which is the same document the \
                 pin's own MySQL plugin answers when its ExecuteNonQuery swallows the refusal \
                 (docs/found/Q28b.md, D172)",
            )],
            // No reading rule: MySQL declares `creatorID` `NOT NULL`, so
            // `unseedable_seed` skips the seed and the step that reads it with
            // it, and the reply is never compared.
            readings: &[],
            caps: HashMap::new(),
        },
        Backend::Postgres => Expected {
            skipped: &[],
            absent: &[],
            versions: &[
                (
                    "b8b8b8b8-b8b8-4b8b-8b8b-b8b8b8b8b803",
                    "the purge deletes the folder's items and no delete adds a version on this \
                     backend",
                    &["purge the folder under trash"],
                ),
                (
                    "c9c9c9c9-c9c9-4c9c-8c9c-c9c9c9c9c902",
                    "the item deletes leave the parent's version where the recording's deletes \
                     advanced it",
                    &["delete items", "delete items with an unparseable id"],
                ),
                (
                    "c9c9c9c9-c9c9-4c9c-8c9c-c9c9c9c9c906",
                    "the item delete leaves the parent's version where the recording's advanced it",
                    &["delete items with a principal that does not parse"],
                ),
            ],
            replies: &[],
            readings: &[(
                "item with a NULL creator",
                "seed the NULL creatorID item",
                "inventoryName",
                "the seed writes a NULL creatorID, and the pin's PostgreSQL handler throws on it — \
                 `PGSQLGenericTableHandler.cs` 301-304 hands `SetValue` the `DBNull` with no \
                 guard — so the connector answers the Failure document; this store reads the cell \
                 as the empty string and answers the item, whose name the seed wrote",
            )],
            caps: HashMap::new(),
        },
    };
    let rises = recording_version_rises(fixture);
    for &(folder, _, steps) in rules.versions {
        rules
            .caps
            .insert(folder.to_string(), version_cap(folder, steps, &rises));
    }
    rules
}

/// The version rise each recorded step made to each folder it carries, as
/// `(folder id, step label, rise)`, read off the recording's own `version` cells.
///
/// This is where a version rule's cap comes from, and the cap is the sum of the
/// rises the rule's steps name, so the figure is the pin's recording's and not the
/// run under test's: `fixtures/inventory/service.json` is the pin's
/// `XInventoryService` over SQLite (`backend` `sqlite`, pin `7dbaf74dd6`), and the
/// walk reads the `version` column the pin wrote.
///
/// The steps a cap can be built from are the ones whose writes reach an item
/// delete, and the pin reaches one four ways. `XInventoryService.DeleteItems`
/// 724-753 calls `m_Database.DeleteItems("inventoryID", id)` once per item
/// (748-749); `PurgeFolder` 624-644 calls
/// `m_Database.DeleteItems("parentFolderID", folder.ID)` (641); `DeleteFolders`
/// 598-617 purges each folder before deleting it (612-613); and a store the
/// backend's schema refuses is the fourth, SQLite's `Store` incrementing at
/// `SQLiteXInventoryData.cs` 138-146 where PostgreSQL's does at
/// `PGSQLXInventoryData.cs` 227-235. Every delete reaches
/// `SqliteItemHandler.Delete(string[], string[])` 163-180, which calls
/// `IncrementFolderVersion` once per distinct parent (172-177); the single-item
/// overload at 148-161 gets there through the virtual `Delete(string, string)` at
/// `SQLiteGenericTableHandler.cs` 287-290, which is what the comment at 157 of the
/// SQLite handler says and why its own increment is commented out. `PGSQLItemHandler`
/// 123-236 overrides `Store` and `MoveItem` but not `Delete`, so on PostgreSQL
/// `PGSQLGenericTableHandler.Delete` 474-477 runs and increments nothing.
///
/// A rise is measured against the snapshot of the step immediately before it,
/// which is what makes the figure the step's own: nothing between two adjacent
/// snapshots wrote the folder, and a step whose predecessor carries no snapshot
/// contributes nothing rather than a rise attributed to the wrong step. A folder a
/// step removes is in no later snapshot and contributes nothing, so it needs no
/// rule; a folder that does not exist contributes nothing either, the pin's
/// `update inventoryfolders set version=version+1` matching no row on either
/// backend. Only a rise counts: a `version` that fell is no increment this backend
/// could have failed to perform.
fn recording_version_rises(fixture: &Value) -> Vec<(String, String, u32)> {
    let mut rises = Vec::new();
    let mut previous: Option<HashMap<String, u32>> = None;
    for step in fixture["steps"].as_array().expect("steps") {
        let label = step["label"].as_str().expect("label").to_string();
        let table = step.get("table");
        if let (Some(table), Some(before)) = (table, previous.as_ref()) {
            for (folder, version) in folder_versions(table) {
                if let Some(prior) = before.get(folder.as_str())
                    && let Some(rise) = version.checked_sub(*prior)
                    && rise > 0
                {
                    rises.push((folder, label.clone(), rise));
                }
            }
        }
        previous = table.map(folder_versions);
    }
    rises
}

/// One snapshot's folders as `(folder id, version)`, the `version` cell read as
/// the number the recording carries it in.
fn folder_versions(table: &Value) -> HashMap<String, u32> {
    table["folders"]
        .as_array()
        .expect("a recorded table")
        .iter()
        .filter_map(|row| {
            let folder = row["folderID"].as_str()?.to_string();
            let version = row["version"].as_str()?.parse().ok()?;
            Some((folder, version))
        })
        .collect()
}

/// The cap one version rule allows: the sum of the version rises the recording
/// shows at the steps the rule names, for that folder.
///
/// A step the rule names that the recording does not carry, or one that raised no
/// version of this folder, adds nothing, so the cap comes out short and the rule
/// cannot fire rather than widening. The test asserts every named step is in the
/// recording and every cap is at least one, so a cap that came out short fails
/// with its cause named instead of reading as a waiver.
fn version_cap(folder: &str, steps: &[&str], rises: &[(String, String, u32)]) -> u32 {
    rises
        .iter()
        .filter(|(own, label, _)| own == folder && steps.contains(&label.as_str()))
        .map(|(_, _, rise)| *rise)
        .sum()
}

/// The MySQL and PostgreSQL legs of the same replay the SQLite test above runs.
///
/// Gated on `FERROAN_INVENTORY_SQL_REPLAY`, which names the backend, and
/// `FERROAN_INVENTORY_SQL_CONNECTION`, the Tranquillity connection string the
/// open reads; unset, the test prints its reason and passes, as the crate's
/// other database-gated tests do. `cargo xtask inventory service-replay mysql`
/// and `cargo xtask inventory service-replay postgres` each start a throwaway
/// container of that engine, load the committed schema fixture into it and run
/// this test once.
///
/// The recording is not the expectation here, for two reasons the row states.
/// Neither SQL engine promises the row order the pin's statements read in, so a
/// reply is compared with the order of its indexed lists taken out — the same
/// comparison the two cross-reads make — and the run counts the replies whose
/// bytes were identical anyway. And the two answer differently by design where
/// Q28b and Q28c record it, so every difference the run observes must be covered
/// by [`Expected`] and every rule there must fire.
#[tokio::test]
async fn the_recorded_observations_hold_on_mysql_and_postgres() {
    let Some(backend) = replay_backend() else {
        eprintln!(
            "FERROAN_INVENTORY_SQL_REPLAY is unset; the MySQL and PostgreSQL replay was not run"
        );
        return;
    };
    let connection = std::env::var("FERROAN_INVENTORY_SQL_CONNECTION").unwrap_or_else(|_| {
        panic!("FERROAN_INVENTORY_SQL_REPLAY names a backend and FERROAN_INVENTORY_SQL_CONNECTION is unset")
    });
    let _bounds = BOUNDS_SERIAL.lock().await;
    let http = InventoryHttp::open(&sql_config(backend, &connection))
        .await
        .unwrap_or_else(|error| panic!("the open on {backend:?}: {error}"));
    let pool = Pool::connect(backend, &connection)
        .await
        .unwrap_or_else(|error| panic!("the pool on {backend:?}: {error}"));
    let fixture = fixture();
    let rules = expected(backend, &fixture);
    let mut observed = Vec::new();
    let counts = replay(&http, &pool, &fixture, &rules, &mut observed).await;

    let name = backend_name(backend);
    assert!(
        observed.is_empty(),
        "{name}: {} of the recording's observations are not covered by the declared rules:\n{}",
        observed.len(),
        observed.join("\n")
    );
    let skipped: Vec<&str> = counts.skipped.iter().map(String::as_str).collect();
    assert_eq!(
        skipped, rules.skipped,
        "{name}: the steps this backend could not run are not the declared ones"
    );
    let labels: Vec<&str> = fixture["steps"]
        .as_array()
        .expect("steps")
        .iter()
        .filter_map(|step| step["label"].as_str())
        .collect();
    for &(folder, why, steps) in rules.versions {
        assert!(
            steps.iter().all(|step| labels.contains(step)),
            "{name}: the version rule for {folder} names {steps:?} and the recording carries no \
             such step, so its cap is not the pin's figure: {why}"
        );
        let cap = rules.caps.get(folder).copied().unwrap_or(0);
        assert!(
            cap >= 1,
            "{name}: the version rule for {folder} caps at {cap}, so no shortfall reaches it and \
             the rule can never fire: {why} (steps {steps:?})"
        );
        let worst = counts
            .version_shortfalls
            .iter()
            .filter(|(id, _)| id == folder)
            .map(|(_, shortfall)| *shortfall)
            .max()
            .unwrap_or(0);
        assert_eq!(
            worst, cap,
            "{name}: the rule for {folder} caps at {cap}, the rises the recording's own version \
             cells show at {steps:?}, and this run measured its worst shortfall at {worst}. A cap \
             wider than the pin's figure waives a shortfall the recording does not have, a \
             narrower one leaves a cell no rule covers, and a rule that never fired is a waiver \
             either way: {why}"
        );
    }
    for (side, id, why) in rules.absent {
        assert!(
            counts
                .absent_rows
                .iter()
                .any(|(own_side, own_id)| own_side == side && own_id == id),
            "{name}: the row {side} {id} was declared absent and the run found it, so the rule \
             waives a difference the recording does not have: {why}"
        );
    }
    for (label, from, why) in rules.replies {
        assert!(
            counts.declared_replies.iter().any(|own| own == label),
            "{name}: the step {label} was never answered with the {from} step's recorded answer: \
             {why}"
        );
    }
    for (label, _, _, why) in rules.readings {
        assert!(
            counts.declared_readings.iter().any(|own| own == label),
            "{name}: the step {label} was declared a reading and the run never answered it \
             differently, so the rule waives a difference the recording does not have: {why}"
        );
    }
    println!(
        "{name}: {} seeds run, {} replies byte-identical to the recording, {} more the same \
         beyond the row order, {} steps skipped, {} versions short",
        counts.seeded,
        counts.byte_identical,
        counts.reordered,
        counts.skipped.len(),
        counts.version_shortfalls.len()
    );
    for skip in &counts.skipped {
        println!("{name}: skipped {skip}");
    }
    pool.close().await;
    http.closer().close().await;
}

fn backend_name(backend: Backend) -> &'static str {
    match backend {
        Backend::Sqlite => "sqlite",
        Backend::Mysql => "mysql",
        Backend::Postgres => "postgres",
    }
}

/// The fixture's lowercase hex, back to bytes.
fn unhex(text: &str) -> Vec<u8> {
    text.as_bytes()
        .chunks(2)
        .map(|pair| {
            u8::from_str_radix(std::str::from_utf8(pair).expect("hex"), 16).expect("a hex pair")
        })
        .collect()
}

/// A recorded step's reply bytes, by label. The expected documents the bound
/// tests judge a refusal by are read out of the fixture this way and not taken
/// from `FAILURE_XML` or `SUCCESS_XML`, the constants the handler under test
/// also reads: an expectation the implementation supplies cannot fail when the
/// implementation moves.
fn step_reply(fixture: &Value, label: &str) -> Vec<u8> {
    let steps = fixture["steps"].as_array().expect("the fixture's steps");
    let step = steps
        .iter()
        .find(|step| step["label"].as_str() == Some(label))
        .unwrap_or_else(|| panic!("the fixture has no step labelled {label}"));
    unhex(step["reply"].as_str().expect("the recorded reply"))
}

/// The pin's own Failure document. The step is `METHOD=nope`, which the pin's
/// switch does not reach (`XInventoryInConnector.cs` 173) and which therefore
/// answers `FailureResult` at 180; the replay compares the constant with it
/// across the fixture's Failure steps.
fn pin_failure_document() -> Vec<u8> {
    step_reply(&fixture(), "unknown method")
}

/// The pin's own Success document, `BoolResult(true)`'s bytes, read from a
/// recorded write that answered true. The bound tests judge a skip that still
/// answers true by it.
fn pin_success_document() -> Vec<u8> {
    step_reply(&fixture(), "add folder to I's root")
}

/// One recorded seed's text for one column, read out of the statement the
/// recording carries and not out of any answer. A reading rule judges a reply
/// against this, so the expectation is the pin's seed.
fn seeded_text(fixture: &Value, seed: &str, column: &str) -> String {
    let steps = fixture["steps"].as_array().expect("the fixture's steps");
    let step = steps
        .iter()
        .find(|step| step["label"].as_str() == Some(seed))
        .unwrap_or_else(|| panic!("the fixture has no step labelled {seed}"));
    let sql = step["sql"].as_str().expect("the seed's statement");
    let parsed = insert(sql).expect("the seed is an insert");
    let index = parsed
        .columns
        .iter()
        .position(|name| name == column)
        .unwrap_or_else(|| panic!("the seed writes no {column}"));
    let value = parsed.values[index].trim();
    assert!(
        value.len() >= 2 && value.starts_with('\'') && value.ends_with('\''),
        "the seed writes {column} as {value}, which is no literal this can read"
    );
    value[1..value.len() - 1].to_string()
}

/// A declared reading, and true when this step has one: the pin refused the row
/// and this store answers it. The answer must be neither the pin's Failure
/// document nor a document carrying the text the recording's own seed wrote into
/// `column`, and a rule that names a step the run never answered differently is
/// a waiver, which the caller's firing check refuses.
fn declared_reading(
    fixture: &Value,
    label: &str,
    body: &[u8],
    rules: &Expected,
    counts: &mut ReplayCounts,
    observed: &mut Vec<String>,
) -> bool {
    let Some((_, seed, column, why)) = rules.readings.iter().find(|(step, _, _, _)| *step == label)
    else {
        return false;
    };
    let carried = seeded_text(fixture, seed, column);
    let answered = String::from_utf8_lossy(body);
    if body == pin_failure_document() {
        observed.push(format!(
            "{label}: the pin's own Failure document, where the rule for this step says the store \
             answers the row: {why}"
        ));
    } else if !answered.contains(&carried) {
        observed.push(format!(
            "{label}: the answer is neither the pin's Failure document nor one carrying the \
             {column} {carried:?} the recording's {seed} wrote: {why}"
        ));
    } else {
        counts.declared_readings.push(label.to_string());
    }
    true
}

/// Every recorded step, in order: the clears and seeds, then each POST with its
/// reply, then the snapshot a step recorded. The last comparison is the rows the
/// whole run leaves behind, which is also the proof that no read wrote.
async fn replay(
    http: &InventoryHttp,
    pool: &Pool,
    fixture: &Value,
    rules: &Expected,
    observed: &mut Vec<String>,
) -> ReplayCounts {
    let known = known_uuids(fixture);
    let backend = pool.backend();
    let router = http.clone().into_router();
    let mut counts = ReplayCounts::default();
    // The ids of the rows a seed step could not write, so a step that reads one
    // is skipped with it rather than answering for a row that is not there.
    let mut unseedable: Vec<String> = Vec::new();
    for step in fixture["steps"].as_array().expect("steps") {
        let label = step["label"].as_str().expect("label");
        let kind = step["kind"].as_str().expect("kind");
        let body = step["body"].as_str().unwrap_or_default();
        if let Some(reason) = unseedable
            .iter()
            .find(|id| body.contains(*id))
            .map(|id| format!("{label}: the row {id} it reads is one this backend's schema cannot hold, so this is not the case the recording made"))
        {
            counts.skipped.push(reason);
            continue;
        }
        match kind {
            "sql" => {
                let sql = step["sql"].as_str().expect("sql");
                if let Some(reason) = unseedable_seed(backend, sql) {
                    // The seed's own id, collected for the step that reads it.
                    if let Some(parsed) = insert(sql) {
                        for (column, value) in parsed.columns.iter().zip(&parsed.values) {
                            if matches!(column.as_str(), "inventoryID" | "folderID") {
                                unseedable.push(value.trim_matches('\'').to_string());
                            }
                        }
                    }
                    counts.skipped.push(format!("{label}: {reason}"));
                    continue;
                }
                execute_seed(pool, &seed_sql(backend, sql)).await;
                counts.seeded += 1;
            }
            "post" => {
                let mut request = Request::post("/xinventory")
                    .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
                if step["shard"].as_bool().expect("shard") {
                    request = request.header("X-SecondLife-Shard", "fixture");
                }
                let response = router
                    .clone()
                    .oneshot(request.body(Body::from(body.to_owned())).unwrap())
                    .await
                    .unwrap();
                let status = response.status().as_u16() as u64;
                let content_type = response
                    .headers()
                    .get(header::CONTENT_TYPE)
                    .and_then(|value| value.to_str().ok())
                    .unwrap_or_default()
                    .to_string();
                let body = to_bytes(response.into_body(), ferroan_http::MAX_QUERY_BYTES)
                    .await
                    .unwrap();
                let recorded = unhex(step["reply"].as_str().expect("reply"));
                if status != step["status"].as_u64().expect("status") {
                    observed.push(format!(
                        "{label}: status {} where the recording says {}",
                        status,
                        step["status"].as_u64().expect("status")
                    ));
                }
                if content_type != step["contentType"].as_str().expect("contentType") {
                    observed.push(format!(
                        "{label}: content type {content_type:?} where the recording says {:?}",
                        step["contentType"].as_str().expect("contentType")
                    ));
                }
                if body == recorded {
                    counts.byte_identical += 1;
                }
                compare_reply(
                    backend,
                    fixture,
                    label,
                    &recorded,
                    &body,
                    rules,
                    &mut counts,
                    observed,
                );
            }
            other => panic!("{label}: unknown step kind {other}"),
        }
        if let Some(table) = step.get("table") {
            // A write step carries the one agent's rows (`tableAgent`); the
            // seeds and the reads carry both tables. Either way the generated
            // uuids are normalised to placeholders before the comparison, so a
            // CreateUserInventory's random ids do not make the file differ run
            // to run.
            let observed_table = match step.get("tableAgent").and_then(|agent| agent.as_str()) {
                Some(agent) => snapshot_for(pool, agent).await,
                None => snapshot(pool).await,
            };
            compare_table(
                backend,
                label,
                table,
                &normalize(&observed_table, &known),
                rules,
                &mut counts,
                observed,
            );
        }
    }
    compare_table(
        backend,
        "rows",
        &fixture["rows"],
        &normalize(&snapshot(pool).await, &known),
        rules,
        &mut counts,
        observed,
    );
    counts
}

/// What one replay run counted and skipped.
#[derive(Debug, Default)]
struct ReplayCounts {
    /// Seed steps this backend ran.
    seeded: usize,
    /// Replies whose bytes were identical to the recording's, which on the two
    /// SQL backends is the steps whose rows came back in the recording's order.
    byte_identical: usize,
    /// Replies whose canonical form matched and whose bytes did not: the steps
    /// whose rows came back in an order neither engine promises.
    reordered: usize,
    /// Steps this backend could not run, each with the reason.
    skipped: Vec<String>,
    /// Folder versions a declared rule covered, `(folder id, shortfall)`.
    version_shortfalls: Vec<(String, u32)>,
    /// Rows a declared rule covered, `(table, row id)`.
    absent_rows: Vec<(String, String)>,
    /// The declared replies this backend answered differently.
    declared_replies: Vec<String>,
    /// The declared readings this backend answered, each the step's label.
    declared_readings: Vec<String>,
}

/// The reason a recorded seed cannot run on this backend, read off the statement
/// and not off a list of labels.
fn unseedable_seed(backend: Backend, sql: &str) -> Option<&'static str> {
    if backend != Backend::Mysql {
        return None;
    }
    let parsed = insert(sql)?;
    if parsed.table != "inventoryitems" {
        return None;
    }
    let index = parsed.columns.iter().position(|name| name == "creatorID")?;
    (parsed.values[index] == "NULL").then_some(
        "MySQL declares inventoryitems.creatorID NOT NULL, so the NULL cell this step seeds \
         cannot be seeded here and the step that reads it is not the recorded one",
    )
}

/// The recorded statement as this backend can run it.
///
/// SQLite runs it as written. The other two need the identifiers quoted or a
/// value retyped, because `fixtures/db/mysql/schema.sql` and
/// `fixtures/db/postgres/schema.sql` declare the columns differently from the
/// SQLite dump:
///
/// - PostgreSQL folds an unquoted identifier to lower case, and the recording's
///   column names are the table's own mixed-case spellings, so every one of them
///   is quoted as the schema declares it.
/// - PostgreSQL declares `inventoryitems.groupOwned` `boolean` where the other
///   two declare an integer, and an integer literal is not cast to a boolean in
///   an `INSERT`, so that cell is rewritten to the boolean the same bit is: `0`
///   to `false`, anything else to `true`.
///
/// A seed MySQL cannot hold at all is not rewritten; [`unseedable_seed`] is what
/// decides that, from the statement, and the run skips it.
fn seed_sql(backend: Backend, sql: &str) -> String {
    let lowered = sql.trim_start().to_ascii_lowercase();
    if lowered.starts_with("delete from") {
        let Some((table, column, value)) = delete(sql) else {
            panic!("a recorded delete this harness cannot read: {sql}");
        };
        return format!(
            "delete from {table} where {} = {value}",
            column_ref(backend, &column)
        );
    }
    assert!(
        lowered.starts_with("insert into"),
        "a recorded seed step this harness cannot read: {sql}"
    );
    let Some(parsed) = insert(sql) else {
        panic!("a recorded insert this harness cannot read: {sql}");
    };
    assert_eq!(
        parsed.columns.len(),
        parsed.values.len(),
        "a recorded insert whose columns and values disagree: {sql}"
    );
    if backend == Backend::Sqlite {
        return sql.to_string();
    }
    let columns: Vec<String> = parsed
        .columns
        .iter()
        .map(|name| column_ref(backend, name))
        .collect();
    let mut values = parsed.values.clone();
    if backend == Backend::Postgres
        && parsed.table == "inventoryitems"
        && let Some(index) = parsed.columns.iter().position(|name| name == "groupOwned")
    {
        values[index] = if values[index] == "0" {
            "false".to_string()
        } else {
            "true".to_string()
        };
    }
    format!(
        "insert into {} ({}) values ({})",
        parsed.table,
        columns.join(", "),
        values.join(", ")
    )
}

/// `delete from <table> where <column> = '<value>'`, the shape every recorded
/// clear takes: one term, the value a quoted literal or the bare word `NULL`.
fn delete(sql: &str) -> Option<(String, String, String)> {
    let lowered = sql.to_ascii_lowercase();
    let rest = sql[lowered.find("delete from")? + "delete from".len()..].trim_start();
    let (table, rest) = rest.split_once(char::is_whitespace)?;
    let (keyword, rest) = rest.trim_start().split_once(char::is_whitespace)?;
    assert_eq!(
        keyword.to_ascii_lowercase(),
        "where",
        "a recorded delete with no where clause"
    );
    let (column, value) = rest.split_once('=')?;
    Some((
        table.to_string(),
        column.trim().to_string(),
        value.trim().to_string(),
    ))
}

/// A column name as this backend reads it: quoted on PostgreSQL, which folds an
/// unquoted identifier to lower case, and as written on SQLite and MySQL, which
/// both match a column name without case.
fn column_ref(backend: Backend, column: &str) -> String {
    if backend == Backend::Postgres {
        format!("\"{column}\"")
    } else {
        column.to_string()
    }
}

/// One recorded insert, read into its parts.
struct Insert {
    table: String,
    columns: Vec<String>,
    values: Vec<String>,
}

/// Read one `insert into <table> (<columns>) values (<values>)`. Every seed the
/// fixture carries is of that shape; one that is not fails in the caller rather
/// than running unchanged on a backend that would refuse it.
fn insert(sql: &str) -> Option<Insert> {
    let lowered = sql.to_ascii_lowercase();
    let into = lowered.find("insert into")? + "insert into".len();
    let rest = sql[into..].trim_start();
    let open = rest.find('(')?;
    let table = rest[..open].trim().to_string();
    let rest = &rest[open + 1..];
    let close = rest.find(')')?;
    let columns = split_top(&rest[..close]);
    let rest = &rest[close + 1..];
    let values = rest.to_ascii_lowercase().find("values")? + "values".len();
    let rest = rest[values..].trim_start();
    let open = rest.find('(')?;
    let rest = rest[open + 1..].trim_end();
    let close = rest.strip_suffix(')')?;
    Some(Insert {
        table,
        columns,
        values: split_top(close),
    })
}

/// Split a comma-separated list. A comma inside a single-quoted string does not
/// split it; SQL doubles a quote to spell one, and toggling on every quote
/// leaves the state right across a doubled one.
fn split_top(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for character in text.chars() {
        match character {
            '\'' => {
                quoted = !quoted;
                current.push(character);
            }
            ',' if !quoted => {
                out.push(current.trim().to_string());
                current.clear();
            }
            other => current.push(other),
        }
    }
    assert!(!quoted, "a recorded seed with an unclosed quote");
    out.push(current.trim().to_string());
    out
}

/// Run one recorded seed statement on whichever pool this is.
async fn execute_seed(pool: &Pool, sql: &str) {
    match pool.backend() {
        Backend::Sqlite => {
            sqlx::query(sql)
                .execute(pool.sqlite().expect("a SQLite pool"))
                .await
                .expect("the recorded statement");
        }
        Backend::Mysql => {
            sqlx::query(sql)
                .execute(pool.mysql().expect("a MySQL pool"))
                .await
                .expect("the recorded statement");
        }
        Backend::Postgres => {
            sqlx::query(sql)
                .execute(pool.postgres().expect("a PostgreSQL pool"))
                .await
                .expect("the recorded statement");
        }
    }
}

/// Compare one recorded reply with the one this backend answered.
///
/// Eight arguments, one more than the lint's seven: the rules, the counters and
/// the observation list are the three the comparison reports into and none of
/// them can be left behind, so they stay parameters and the allow is the
/// crate's own convention for the rest (`ferroan-region`'s `give_drive.rs` 372
/// among them).
#[allow(clippy::too_many_arguments)]
fn compare_reply(
    backend: Backend,
    fixture: &Value,
    label: &str,
    recorded: &[u8],
    body: &[u8],
    rules: &Expected,
    counts: &mut ReplayCounts,
    observed: &mut Vec<String>,
) {
    if recorded == body {
        return;
    }
    let recorded_canonical = canonical_document(recorded);
    let answered_canonical = canonical_document(body);
    if backend != Backend::Sqlite && recorded_canonical == answered_canonical {
        counts.reordered += 1;
        return;
    }
    // A declared reading: the pin refused this row and this store answers it.
    if declared_reading(fixture, label, body, rules, counts, observed) {
        return;
    }
    if backend == Backend::Sqlite {
        // SQLite reads in a fixed order the seed steps fix, so the reply is
        // compared byte for byte with nothing normalised away.
        observed.push(format!(
            "{label}: reply {} where the recording says {}",
            first_difference(
                &String::from_utf8_lossy(recorded),
                &String::from_utf8_lossy(body)
            ),
            String::from_utf8_lossy(recorded)
        ));
        return;
    }
    // A declared divergence. The answer this backend gives must be another
    // recorded step's answer, read out of the fixture and not written out here,
    // so the expectation stays the pin's and cannot drift with the handler.
    let Some((_, from, _)) = rules.replies.iter().find(|(step, _, _)| *step == label) else {
        observed.push(format!(
            "{label}: reply {} beyond the row order",
            first_difference(&recorded_canonical, &answered_canonical)
        ));
        return;
    };
    let declared = step_reply(fixture, from);
    if declared == body {
        counts.declared_replies.push(label.to_string());
        return;
    }
    observed.push(format!(
        "{label}: reply is neither the recording's nor the {from} step's, {}",
        first_difference(&canonical_document(&declared), &answered_canonical)
    ));
}

/// Compare one recorded table with the snapshot this backend left, one
/// observation per cell that differs, each naming its row, and every difference
/// a declared rule covers left out of the observations and counted instead.
fn compare_table(
    backend: Backend,
    label: &str,
    recorded: &Value,
    observed_table: &Value,
    rules: &Expected,
    counts: &mut ReplayCounts,
    observed: &mut Vec<String>,
) {
    for (side, key) in [("folders", "folderID"), ("items", "inventoryID")] {
        let recorded_rows = recorded[side].as_array().expect("a recorded table");
        let observed_rows = observed_table[side].as_array().expect("the snapshot");
        let identity = |row: &Value| row[key].as_str().expect("a row key").to_string();
        let recorded_by: Vec<(String, &Value)> = recorded_rows
            .iter()
            .map(|row| (identity(row), row))
            .collect();
        let observed_by: Vec<(String, &Value)> = observed_rows
            .iter()
            .map(|row| (identity(row), row))
            .collect();
        // SQLite's snapshot comes out of an `order by`, so the recording's row
        // order is an order this backend has to answer in, and matching rows by
        // id below would not see it move. The whole-document comparison this leg
        // had before the two SQL backends joined it checked that; the keyed one
        // does not, so the order is compared here and only here. Neither SQL
        // engine promises an order and the pin's statements carry no `ORDER BY`,
        // so on those two a moved row is not a difference.
        if backend == Backend::Sqlite {
            let recorded_order: Vec<String> = recorded_rows.iter().map(identity).collect();
            let observed_order: Vec<String> = observed_rows.iter().map(identity).collect();
            if recorded_order != observed_order {
                observed.push(format!(
                    "{label}: {side} rows are in another order, recording {recorded_order:?}, \
                     this backend {observed_order:?}"
                ));
            }
        }
        let mut unholdable = 0usize;
        for (id, row) in &recorded_by {
            match observed_by.iter().find(|(other, _)| other == id) {
                None => {
                    if rules
                        .absent
                        .iter()
                        .any(|(own_side, own_id, _)| *own_side == side && *own_id == id.as_str())
                    {
                        unholdable += 1;
                        counts.absent_rows.push((side.to_string(), id.clone()));
                    } else {
                        observed.push(format!("{label}: {side} row {id} is not there"));
                    }
                }
                Some((_, answered)) => {
                    for (column, value) in row.as_object().expect("a recorded row") {
                        let cell = answered[column].as_str().unwrap_or_default();
                        let text = value.as_str().unwrap_or_default();
                        if cell == text {
                            continue;
                        }
                        if column == "version"
                            && side == "folders"
                            && let Some(shortfall) = version_shortfall(rules, id, text, cell)
                        {
                            counts.version_shortfalls.push((id.clone(), shortfall));
                            continue;
                        }
                        observed.push(format!(
                            "{label}: {side} {id} {column} is {cell:?} where the recording \
                             says {text:?}"
                        ));
                    }
                }
            }
        }
        for (id, _) in &observed_by {
            if !recorded_by.iter().any(|(other, _)| other == id) {
                observed.push(format!("{label}: {side} row {id} is not in the recording"));
            }
        }
        if recorded_rows.len() != observed_rows.len() {
            // The snapshot is short by exactly the rows this backend's schema
            // cannot hold and no other; a short by more, or a long one, is a
            // difference no rule covers.
            let short = recorded_rows.len() > observed_rows.len();
            if !short || recorded_rows.len() - observed_rows.len() != unholdable {
                observed.push(format!(
                    "{label}: {side} carries {} rows where the recording says {}",
                    observed_rows.len(),
                    recorded_rows.len()
                ));
            }
        }
    }
}

/// The shortfall a declared version rule covers, or `None` when this cell's
/// difference is not one: the folder is named by a rule, the recording's version
/// is the higher of the two, and the gap is inside the cap the recording's own
/// version rises at that rule's steps add up to. A folder with no rule has no cap
/// and so is never covered.
fn version_shortfall(rules: &Expected, id: &str, recorded: &str, answered: &str) -> Option<u32> {
    if !rules.versions.iter().any(|(own, _, _)| *own == id) {
        return None;
    }
    let cap = rules.caps.get(id).copied().unwrap_or(0);
    let recorded: u32 = recorded.parse().ok()?;
    let answered: u32 = answered.parse().ok()?;
    let shortfall = recorded.checked_sub(answered)?;
    (shortfall >= 1 && shortfall <= cap).then_some(shortfall)
}

/// The snapshot's projection: every column of the table cast to the text the
/// recording carries, in [`FOLDER_COLUMNS`] and [`ITEM_COLUMNS`] order, each
/// aliased to the column's own spelling so the cell reads back by name.
///
/// The cast is `text` on SQLite and PostgreSQL and `char` on MySQL, which has
/// no `text` type to cast to. PostgreSQL is quoted because it folds an unquoted
/// identifier to lower case and the recording's keys are the table's mixed-case
/// spellings; SQLite and MySQL match a column name without case, as both of
/// their stores do.
fn select(backend: Backend, table: &str, columns: &[&str]) -> String {
    let cast = match backend {
        Backend::Mysql => "char",
        Backend::Sqlite | Backend::Postgres => "text",
    };
    let terms = columns.iter().map(|name| {
        let quoted = if backend == Backend::Postgres {
            format!("\"{name}\"")
        } else {
            (*name).to_string()
        };
        format!("cast({quoted} as {cast}) as {quoted}")
    });
    format!(
        "select {} from {table}",
        terms.collect::<Vec<_>>().join(", ")
    )
}

const FOLDER_COLUMNS: &[&str] = &[
    "folderName",
    "type",
    "version",
    "folderID",
    "agentID",
    "parentFolderID",
];

const ITEM_COLUMNS: &[&str] = &[
    "assetID",
    "assetType",
    "inventoryName",
    "inventoryDescription",
    "inventoryNextPermissions",
    "inventoryCurrentPermissions",
    "invType",
    "creatorID",
    "inventoryBasePermissions",
    "inventoryEveryOnePermissions",
    "salePrice",
    "saleType",
    "creationDate",
    "groupID",
    "groupOwned",
    "flags",
    "inventoryID",
    "parentFolderID",
    "avatarID",
    "inventoryGroupPermissions",
    "experienceID",
];

/// Both tables as the oracle reads them: every column cast to text and read
/// with an `ORDER BY`, a NULL cell as the empty string. The statement's order
/// is the raw ids'; `normalize` puts the rows in canonical id order afterwards,
/// because a generated folder's raw id is random.
async fn snapshot(pool: &Pool) -> Value {
    snapshot_where(pool, None).await
}

/// The snapshot narrowed to one agent's rows — folders by `agentID`, items by
/// `avatarID` — which is what a write step's `tableAgent` carries. The agent is
/// a uuid the fixture recorded, not request text, so the `where` is built from
/// it as the oracle's does.
async fn snapshot_for(pool: &Pool, agent: &str) -> Value {
    snapshot_where(pool, Some(agent)).await
}

async fn snapshot_where(pool: &Pool, agent: Option<&str>) -> Value {
    let backend = pool.backend();
    let (folder_where, item_where) = match agent {
        None => (String::new(), String::new()),
        Some(agent) => (
            format!(" where {} = '{agent}'", column_ref(backend, "agentID")),
            format!(" where {} = '{agent}'", column_ref(backend, "avatarID")),
        ),
    };
    let folders = format!(
        "{}{folder_where} order by {}",
        select(backend, "inventoryfolders", FOLDER_COLUMNS),
        order_key(backend, "folderID")
    );
    let items = format!(
        "{}{item_where} order by {}",
        select(backend, "inventoryitems", ITEM_COLUMNS),
        order_key(backend, "inventoryID")
    );
    json!({
        "folders": rows(pool, &folders, FOLDER_COLUMNS).await,
        "items": rows(pool, &items, ITEM_COLUMNS).await,
    })
}

/// The `order by` key, quoted on PostgreSQL, which folds an unquoted
/// identifier to lower case and would otherwise sort by a column the table
/// does not have.
fn order_key(backend: Backend, column: &str) -> String {
    if backend == Backend::Postgres {
        format!("\"{column}\"")
    } else {
        column.to_string()
    }
}

/// Run the snapshot statement on whichever pool this is and read every column
/// as the text the recording carries. The three branches differ only in the
/// pool accessor and the row type, and `try_get` needs the database type, so
/// they are written out through this macro rather than generic over
/// `sqlx::Row`.
macro_rules! snapshot_cells {
    ($pool:expr, $sql:expr, $columns:expr, $accessor:ident, $what:literal) => {{
        let pool = $pool.$accessor().expect($what);
        sqlx::query($sql)
            .fetch_all(pool)
            .await
            .expect("the snapshot")
            .iter()
            .map(|row| {
                $columns
                    .iter()
                    .map(|name| {
                        row.try_get::<Option<String>, _>(name)
                            .expect("a text column")
                    })
                    .collect::<Vec<Option<String>>>()
            })
            .collect::<Vec<Vec<Option<String>>>>()
    }};
}

async fn rows(pool: &Pool, sql: &str, columns: &[&str]) -> Value {
    let backend = pool.backend();
    let cells = match backend {
        Backend::Sqlite => snapshot_cells!(pool, sql, columns, sqlite, "a SQLite pool"),
        Backend::Mysql => snapshot_cells!(pool, sql, columns, mysql, "a MySQL pool"),
        Backend::Postgres => snapshot_cells!(pool, sql, columns, postgres, "a PostgreSQL pool"),
    };
    Value::Array(
        cells
            .iter()
            .map(|row| object(row, columns, backend))
            .collect(),
    )
}

/// One row as the recording carries it: every cell the empty string when it is
/// NULL, as the oracle reads it.
///
/// The one rewriting here is PostgreSQL's spelling of the boolean column.
/// `groupOwned` is `boolean` in `fixtures/db/postgres/schema.sql` and an
/// integer in the other two, and `cast(... as text)` renders it `true`/`false`
/// where the other backends render the same bit `1`/`0`. What the store wrote
/// is what is compared: a row this run stored with `GroupOwned=1` reads `1` on
/// SQLite and MySQL and `0` on PostgreSQL, which is TB275 and is asserted as
/// the recorded answer, not rewritten away.
fn object(cells: &[Option<String>], columns: &[&str], backend: Backend) -> Value {
    let mut object = serde_json::Map::new();
    for (name, text) in columns.iter().zip(cells) {
        let text = match (backend, *name, text.as_deref()) {
            (Backend::Postgres, "groupOwned", Some("true")) => Some("1"),
            (Backend::Postgres, "groupOwned", Some("false")) => Some("0"),
            (_, _, value) => value,
        };
        object.insert(
            (*name).to_string(),
            Value::String(text.unwrap_or_default().to_string()),
        );
    }
    Value::Object(object)
}

/// One node of a reply document: the element's name, its attributes, its text
/// and its children. Enough to compare two replies with the order of one list
/// taken out of each, and nothing more.
struct Node {
    name: String,
    attributes: Vec<(String, String)>,
    text: String,
    children: Vec<Node>,
}

/// Parse a reply into a tree. Both sides are one root with no namespace, no
/// comment and no DTD, and a document that is not that fails here rather than
/// comparing as something it is not.
fn tree(document: &[u8]) -> Node {
    use ::xml::reader::{ParserConfig, XmlEvent};
    let reader = ParserConfig::new()
        .allow_multiple_root_elements(false)
        .ignore_comments(true)
        .coalesce_characters(false)
        .create_reader(document);
    let mut stack: Vec<Node> = Vec::new();
    let mut root = None;
    for event in reader {
        match event.expect("a well-formed reply") {
            XmlEvent::StartElement {
                name, attributes, ..
            } => {
                assert!(
                    name.namespace.is_none(),
                    "a namespaced element in the reply: {}",
                    name.local_name
                );
                stack.push(Node {
                    name: name.local_name,
                    attributes: attributes
                        .iter()
                        .map(|attribute| {
                            (attribute.name.local_name.clone(), attribute.value.clone())
                        })
                        .collect(),
                    text: String::new(),
                    children: Vec::new(),
                });
            }
            XmlEvent::Characters(value) | XmlEvent::CData(value) | XmlEvent::Whitespace(value) => {
                if let Some(node) = stack.last_mut() {
                    node.text.push_str(&value);
                }
            }
            XmlEvent::EndElement { name } => {
                let node = stack.pop().expect("a closed element");
                assert_eq!(node.name, name.local_name, "an element closed by another");
                match stack.last_mut() {
                    Some(parent) => parent.children.push(node),
                    None => root = Some(node),
                }
            }
            XmlEvent::StartDocument { .. }
            | XmlEvent::EndDocument
            | XmlEvent::Comment(_)
            | XmlEvent::ProcessingInstruction { .. }
            | XmlEvent::Doctype { .. } => {}
        }
    }
    root.expect("the document's root")
}

/// A reply's canonical form: the same tree with the order of every indexed list
/// taken out, because neither SQL engine promises one and the pin's own
/// statements carry no `ORDER BY` (`MySQLGenericTableHandler.cs` 159-185,
/// `PGSQLGenericTableHandler.cs` 227-258).
///
/// An element whose children are all named `<prefix>_<digits>` is that list:
/// its entries are sorted by their own canonical form and renumbered from
/// zero, so the same entries in the engine's order and in the recording's give
/// the same string. Every other element keeps its children's order, which is
/// where a difference in a dictionary's keys or in the pin's field order still
/// shows — `<FOLDERS>`, `<FID>`, `<VERSION>` and the `F_<id>` keys of a
/// `GETMULTIPLEFOLDERSCONTENT` reply are all left alone.
fn canonical_document(document: &[u8]) -> String {
    let root = tree(document);
    format!("<{}>{}...</{}>", root.name, canonical(&root), root.name)
}

fn canonical(node: &Node) -> String {
    let mut out = String::new();
    let mut attributes = node.attributes.clone();
    attributes.sort();
    for (name, value) in attributes {
        out.push_str(&format!(" @{name}={value}"));
    }
    out.push_str(&node.text);
    if let Some(prefix) = indexed_list(&node.children) {
        let mut entries: Vec<(String, String)> = node
            .children
            .iter()
            .map(|child| (strip_index(&child.name), canonical(child)))
            .collect();
        entries.sort();
        for (index, (_, entry)) in entries.iter().enumerate() {
            out.push_str(&format!("<{prefix}_{index}>{entry}</{prefix}_{index}>"));
        }
    } else {
        for child in &node.children {
            out.push_str(&format!(
                "<{}>{}...</{}>",
                child.name,
                canonical(child),
                child.name
            ));
        }
    }
    out
}

/// The common name prefix of an indexed list's elements, or `None` when these
/// are not one: no children, or any child not named `<prefix>_<digits>` with
/// that same prefix. `F_<uuid>` keys are not an indexed list, because the part
/// after the last underscore is not a run of digits.
fn indexed_list(children: &[Node]) -> Option<String> {
    let prefix = split_index(&children.first()?.name)?.0;
    if children
        .iter()
        .all(|child| split_index(&child.name).is_some_and(|(own, _)| own == prefix))
    {
        Some(prefix.to_string())
    } else {
        None
    }
}

/// Split `folder_0` into `("folder", 0)`, or `None` when the name is not of
/// that shape.
fn split_index(name: &str) -> Option<(&str, usize)> {
    let (prefix, digits) = name.rsplit_once('_')?;
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    Some((prefix, digits.parse().ok()?))
}

fn strip_index(name: &str) -> String {
    split_index(name).map_or_else(|| name.to_string(), |(prefix, _)| prefix.to_string())
}

/// The first place two strings differ, with context on each side — enough to
/// tell which cell or which element moved without printing a whole document.
fn first_difference(recorded: &str, answered: &str) -> String {
    let common = recorded
        .bytes()
        .zip(answered.bytes())
        .position(|(a, b)| a != b)
        .unwrap_or_else(|| recorded.len().min(answered.len()));
    format!(
        "at byte {common}: recording {:?}, this backend {:?}",
        &recorded[boundary_back(recorded, common.saturating_sub(60))
            ..boundary_forward(recorded, common + 120)],
        &answered[boundary_back(answered, common.saturating_sub(60))
            ..boundary_forward(answered, common + 120)]
    )
}

/// The nearest character boundary at or before `index`, so a slice around a
/// difference never starts inside a character.
fn boundary_back(text: &str, index: usize) -> usize {
    let mut index = index.min(text.len());
    while index > 0 && !text.is_char_boundary(index) {
        index -= 1;
    }
    index
}

/// The nearest character boundary at or after `index`.
fn boundary_forward(text: &str, index: usize) -> usize {
    let mut index = index.min(text.len());
    while index < text.len() && !text.is_char_boundary(index) {
        index += 1;
    }
    index
}

/// The uuids the fixture owns, from the recorded `known_uuids`.
fn known_uuids(fixture: &Value) -> HashSet<String> {
    fixture["known_uuids"]
        .as_array()
        .expect("known_uuids")
        .iter()
        .map(|value| value.as_str().expect("a known uuid").to_string())
        .collect()
}

/// The folder fields a generated uuid is remapped through, and the item fields
/// the same way. `creatorID` is not here: it is a cell that may carry a uuid
/// and ordinary text, and the oracle leaves it.
const FOLDER_UUID_FIELDS: &[&str] = &["folderID", "agentID", "parentFolderID"];
const ITEM_UUID_FIELDS: &[&str] = &[
    "assetID",
    "groupID",
    "inventoryID",
    "parentFolderID",
    "avatarID",
    "experienceID",
];

/// Replace the generated uuids with the content-assigned placeholders, exactly
/// as the oracle's `Normalize` does, so a recorded table and this replay's
/// snapshot agree. `CreateUserInventory` gives every folder it creates a
/// `UUID.Random()` id, which differs run to run, so a folder row whose id is
/// not `known` records as `generated-NN` instead. The placeholders are assigned
/// by sorting the generated folder rows by `(folderName, type, agentID)` —
/// stable, because a created folder's name, type and agent do not change, and
/// unique here, because the generated folders' names are distinct within an
/// agent and the agent distinguishes agents — so the same folder takes the same
/// placeholder in every snapshot it appears in. A tie would mean two folders
/// this rule cannot tell apart, which panics rather than guesses. The names,
/// types and agents are ASCII, so the ordinal comparison here is the oracle's
/// `string.CompareOrdinal`. Parent references are remapped through the same map.
/// The rows are then put in canonical id order — folders by their canonical
/// `folderID`, items by their canonical `inventoryID` — because the snapshot's
/// `order by folderID` sorts the raw ids, and a generated folder's raw id is
/// random: the placeholders are stable, the raw row order is not.
fn normalize(table: &Value, known: &HashSet<String>) -> Value {
    let mut folders = table["folders"].as_array().expect("folders").clone();
    let mut items = table["items"].as_array().expect("items").clone();

    let mut generated: Vec<(String, String, String, String)> = folders
        .iter()
        .filter(|row| !known.contains(row["folderID"].as_str().expect("folderID")))
        .map(|row| {
            (
                row["folderName"].as_str().expect("folderName").to_string(),
                row["type"].as_str().expect("type").to_string(),
                row["agentID"].as_str().expect("agentID").to_string(),
                row["folderID"].as_str().expect("folderID").to_string(),
            )
        })
        .collect();
    generated.sort_by(|a, b| (&a.0, &a.1, &a.2).cmp(&(&b.0, &b.1, &b.2)));
    for pair in generated.windows(2) {
        assert_ne!(
            (&pair[0].0, &pair[0].1, &pair[0].2),
            (&pair[1].0, &pair[1].1, &pair[1].2),
            "two generated folders share a placeholder key; the normalisation is ambiguous"
        );
    }
    let mut placeholders: HashMap<String, String> = HashMap::new();
    for (index, (_, _, _, id)) in generated.iter().enumerate() {
        placeholders.insert(id.clone(), format!("generated-{index:02}"));
    }
    let canon = |value: &str| -> String {
        if known.contains(value) {
            value.to_string()
        } else if let Some(placeholder) = placeholders.get(value) {
            placeholder.clone()
        } else {
            panic!("uuid {value} is neither known nor a generated folder");
        }
    };

    for row in folders.iter_mut() {
        for field in FOLDER_UUID_FIELDS {
            let current = row[*field].as_str().expect("a uuid field").to_string();
            row[*field] = Value::String(canon(&current));
        }
    }
    for row in items.iter_mut() {
        for field in ITEM_UUID_FIELDS {
            let current = row[*field].as_str().expect("a uuid field").to_string();
            row[*field] = Value::String(canon(&current));
        }
    }
    // The canonical id order, not the statement's raw one: a generated folder's
    // raw id is a fresh random uuid, so the snapshot's `order by folderID`
    // lists the rows differently every run even though the placeholder numbers
    // are stable. The canonical ids are the tables' primary keys, so this sort
    // is total, and it is what the oracle's `Normalize` ends with.
    folders.sort_by(|a, b| {
        a["folderID"]
            .as_str()
            .expect("a canonical folderID")
            .cmp(b["folderID"].as_str().expect("a canonical folderID"))
    });
    items.sort_by(|a, b| {
        a["inventoryID"]
            .as_str()
            .expect("a canonical inventoryID")
            .cmp(b["inventoryID"].as_str().expect("a canonical inventoryID"))
    });
    json!({ "folders": folders, "items": items })
}

/// `inventory.multi-ids`: a `COUNT` past the bound is refused before the pin's
/// `UUID[]` allocation or its zero tail is fetched, and the `ITEMS` list of
/// `GETMULTIPLEITEMS` past the same bound is refused too. The pin caps neither:
/// it allocates `COUNT` uuids and runs `COUNT` reads, or one read per id. The
/// refusal is the Failure document, and each request's own refusal is what the
/// readout delta below measures — the two share one limit id, so a single
/// presence check after both would be satisfied by either one.
#[tokio::test]
async fn a_multi_id_read_past_the_bound_is_refused() {
    // Serialised against the other bound tests; see BOUNDS_SERIAL.
    let _bounds = BOUNDS_SERIAL.lock().await;
    let (http, pool, dir) = open().await;
    let principal = "11111111-1111-4111-8111-111111111111";
    let root = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
    seed_folder(&pool, root, "My Inventory", 8, 1, principal).await;
    let router = http.clone().into_router();
    // COUNT one past the bound, with a folder that would otherwise answer.
    let before = limit_hits(ferroan_diag::INVENTORY_MULTI_IDS);
    let response = router
        .clone()
        .oneshot(
            Request::post("/xinventory")
                .body(Body::from(format!(
                    "METHOD=GETMULTIPLEFOLDERSCONTENT&PRINCIPAL={principal}&FOLDERS={root}&COUNT={}",
                    ferroan_services::inventory::MAX_MULTI_IDS + 1
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let body = to_bytes(response.into_body(), 1024).await.unwrap();
    assert_eq!(
        body,
        pin_failure_document(),
        "the COUNT bound answers the Failure document"
    );
    assert_eq!(
        limit_hits(ferroan_diag::INVENTORY_MULTI_IDS),
        before + 1,
        "the COUNT bound reported this request once"
    );
    // The same bound on the `ITEMS` list, which has no COUNT: one id past it.
    let before = limit_hits(ferroan_diag::INVENTORY_MULTI_IDS);
    let ids = (0..=ferroan_services::inventory::MAX_MULTI_IDS)
        .map(|index| format!("11111111-2222-4222-8222-22222222{index:04x}"))
        .collect::<Vec<_>>()
        .join(",");
    let response = router
        .oneshot(
            Request::post("/xinventory")
                .body(Body::from(format!(
                    "METHOD=GETMULTIPLEITEMS&PRINCIPAL={principal}&ITEMS={ids}"
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let body = to_bytes(response.into_body(), 1024).await.unwrap();
    assert_eq!(
        body,
        pin_failure_document(),
        "the ITEMS bound answers the Failure document"
    );
    assert_eq!(
        limit_hits(ferroan_diag::INVENTORY_MULTI_IDS),
        before + 1,
        "the ITEMS bound reported this request once, and not the COUNT request's"
    );
    pool.close().await;
    http.closer().close().await;
    dir.assert_removed();
}

/// `inventory.multi-ids` accepts a request AT the bound, not past it: a `COUNT`
/// of exactly `MAX_MULTI_IDS` and an `ITEMS` list of exactly `MAX_MULTI_IDS`
/// ids are served, where flipping either check from `>` to `>=` refuses them and
/// turns this red on the document. `a_multi_id_read_past_the_bound_is_refused`
/// covers the refusal one id past, which `>=` would still answer, so the
/// acceptance at the bound is what pins the comparison.
#[tokio::test]
async fn a_multi_id_read_at_the_bound_is_served() {
    let (http, pool, dir) = open().await;
    let principal = "11111111-1111-4111-8111-111111111111";
    let root = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
    seed_folder(&pool, root, "My Inventory", 8, 1, principal).await;
    let router = http.clone().into_router();
    // COUNT exactly at the bound. The one parseable id fills slot 0 and the
    // other MAX_MULTI_IDS - 1 slots stay at the zero UUID, whose content the
    // service answers like any folder's, so the served document carries the
    // zero folder's collection and is not the Failure document.
    let response = router
        .clone()
        .oneshot(
            Request::post("/xinventory")
                .body(Body::from(format!(
                    "METHOD=GETMULTIPLEFOLDERSCONTENT&PRINCIPAL={principal}&FOLDERS={root}&COUNT={}",
                    ferroan_services::inventory::MAX_MULTI_IDS
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let body = to_bytes(response.into_body(), ferroan_http::MAX_QUERY_BYTES)
        .await
        .unwrap();
    assert_ne!(
        body,
        pin_failure_document(),
        "a COUNT at the bound is served, not refused"
    );
    let zero_slot: &[u8] = b"F_00000000-0000-0000-0000-000000000000";
    assert!(
        body.windows(zero_slot.len())
            .any(|window| window == zero_slot),
        "the zero-UUID slots a COUNT past the parseable ids leaves are answered"
    );
    // The ITEMS list of exactly MAX_MULTI_IDS ids, none of them present: every
    // slot takes its place and answers NULL, and the last slot proves the whole
    // list was fetched and encoded rather than the read refused.
    let ids = (0..ferroan_services::inventory::MAX_MULTI_IDS)
        .map(|index| format!("11111111-2222-4222-8222-22222222{index:04x}"))
        .collect::<Vec<_>>()
        .join(",");
    let response = router
        .oneshot(
            Request::post("/xinventory")
                .body(Body::from(format!(
                    "METHOD=GETMULTIPLEITEMS&PRINCIPAL={principal}&ITEMS={ids}"
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let body = to_bytes(response.into_body(), ferroan_http::MAX_QUERY_BYTES)
        .await
        .unwrap();
    assert_ne!(
        body,
        pin_failure_document(),
        "an ITEMS list at the bound is served, not refused"
    );
    let last_slot: &[u8] = b"item_4095";
    assert!(
        body.windows(last_slot.len())
            .any(|window| window == last_slot),
        "the MAX_MULTI_IDS-th item slot is served"
    );
    pool.close().await;
    http.closer().close().await;
    dir.assert_removed();
}

/// `inventory.reply-rows`: a reply carrying more rows than one store read may
/// keep is refused, where the pin would build it. Two folders of 60,000 items
/// each stay under the per-read `inventory.rows` bound and pass its sum, so
/// removing the reply bound leaves this test red on the document and the
/// readout. The rows are seeded with one statement, as the bound is about the
/// reply and not about the seed.
///
/// The readout is measured as a delta around this one request, and the
/// `inventory.rows` counter is asserted to have stayed where it was: the reply
/// bound and the store's row bound answer the same Failure document, so without
/// that a refusal of the read would be indistinguishable from a refusal of the
/// reply, and a presence check would not tell either from the sibling
/// `GETFOLDERCONTENT` test's refusal of the same id in this process.
#[tokio::test]
async fn a_reply_past_the_row_bound_is_refused() {
    // Serialised against the other bound tests; see BOUNDS_SERIAL.
    let _bounds = BOUNDS_SERIAL.lock().await;
    let (http, pool, dir) = open().await;
    let principal = "11111111-1111-4111-8111-111111111111";
    let first = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaa1";
    let second = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaa2";
    seed_folder(&pool, first, "First", 8, 1, principal).await;
    seed_folder(&pool, second, "Second", 8, 1, principal).await;
    // 60,000 items in each folder: under the 100,000 a single read keeps, and
    // over the 100,000 rows one reply may carry once both are read. One
    // statement, distinct ids across both folders, so the primary key holds.
    sqlx::query(
        "with recursive numbered(n) as (
             select 1 union all select n + 1 from numbered where n < 120000
         )
         insert into inventoryitems (assetID, assetType, inventoryName, inventoryDescription,
             inventoryNextPermissions, inventoryCurrentPermissions, invType, creatorID,
             inventoryBasePermissions, inventoryEveryOnePermissions, salePrice, saleType,
             creationDate, groupID, groupOwned, flags, inventoryID, parentFolderID, avatarID,
             inventoryGroupPermissions, experienceID)
         select '2a4880b6-b7a3-690a-2049-bfbe38eafb9f', 1, 'bulk', '', 0, 0, 0,
             '2a4880b6-b7a3-690a-2049-bfbe38eafb9f', 0, 0, 0, 0, 1700000000,
             '00000000-0000-0000-0000-000000000000', 0, 0,
             printf('11111111-2222-4222-8222-%012d', n),
             case when n <= 60000 then ? else ? end,
             ?, 0, '00000000-0000-0000-0000-000000000000'
         from numbered",
    )
    .bind(first)
    .bind(second)
    .bind(principal)
    .execute(pool.sqlite().expect("a SQLite pool"))
    .await
    .unwrap();
    let router = http.clone().into_router();
    let reply_before = limit_hits(ferroan_diag::INVENTORY_REPLY_ROWS);
    let rows_before = limit_hits(ferroan_diag::INVENTORY_ROWS);
    let response = router
        .oneshot(
            Request::post("/xinventory")
                .body(Body::from(format!(
                    "METHOD=GETMULTIPLEFOLDERSCONTENT&PRINCIPAL={principal}&FOLDERS={first},{second}&COUNT=2"
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let body = to_bytes(response.into_body(), 1024).await.unwrap();
    assert_eq!(
        body,
        pin_failure_document(),
        "the reply-row bound answers the Failure document"
    );
    assert_eq!(
        limit_hits(ferroan_diag::INVENTORY_REPLY_ROWS),
        reply_before + 1,
        "inventory.reply-rows reported this request once"
    );
    assert_eq!(
        limit_hits(ferroan_diag::INVENTORY_ROWS),
        rows_before,
        "both folder reads stayed under inventory.rows, which did not report"
    );
    pool.close().await;
    http.closer().close().await;
    dir.assert_removed();
}

/// `inventory.reply-rows` on the other reply built from more than one read: a
/// folder whose child folders and items together pass the bound is refused,
/// where the pin would build the document. One child folder and 100,000 items
/// each stay under the per-read `inventory.rows` bound - the item read answers
/// exactly its cap - and their sum is over the 100,000 rows one reply may carry.
/// This is the only test that crosses the `GETFOLDERCONTENT` guard: the test
/// above goes through `GETMULTIPLEFOLDERSCONTENT`, which never calls this
/// handler, so removing this handler's `reply_rows` leaves the suite green. The
/// child folder is written by raw SQL because `seed_folder` writes root-level
/// folders, and the items by one statement, as the bound is about the reply.
///
/// The seed sits exactly at the store's cap, so the document alone cannot say
/// which bound refused: a `StoreError` from `inventory.rows` answers the same
/// Failure. The `inventory.rows` delta below is what proves the item read
/// succeeded and this handler's guard is the refusal, and the
/// `inventory.reply-rows` delta is this request's own rather than the sibling
/// test's, the two sharing one limit id in this process.
#[tokio::test]
async fn a_folder_content_reply_past_the_row_bound_is_refused() {
    // Serialised against the other bound tests; see BOUNDS_SERIAL.
    let _bounds = BOUNDS_SERIAL.lock().await;
    let (http, pool, dir) = open().await;
    let principal = "11111111-1111-4111-8111-111111111111";
    let parent = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
    let child = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaa1";
    seed_folder(&pool, parent, "Parent", 8, 1, principal).await;
    sqlx::query(
        "insert into inventoryfolders (folderName, type, version, folderID, agentID, parentFolderID)
         values ('Child', 8, 1, ?, ?, ?)",
    )
    .bind(child)
    .bind(principal)
    .bind(parent)
    .execute(pool.sqlite().expect("a SQLite pool"))
    .await
    .unwrap();
    sqlx::query(
        "with recursive numbered(n) as (
             select 1 union all select n + 1 from numbered where n < 100000
         )
         insert into inventoryitems (assetID, assetType, inventoryName, inventoryDescription,
             inventoryNextPermissions, inventoryCurrentPermissions, invType, creatorID,
             inventoryBasePermissions, inventoryEveryOnePermissions, salePrice, saleType,
             creationDate, groupID, groupOwned, flags, inventoryID, parentFolderID, avatarID,
             inventoryGroupPermissions, experienceID)
         select '2a4880b6-b7a3-690a-2049-bfbe38eafb9f', 1, 'bulk', '', 0, 0, 0,
             '2a4880b6-b7a3-690a-2049-bfbe38eafb9f', 0, 0, 0, 0, 1700000000,
             '00000000-0000-0000-0000-000000000000', 0, 0,
             printf('11111111-2222-4222-8222-%012d', n),
             ?, ?, 0, '00000000-0000-0000-0000-000000000000'
         from numbered",
    )
    .bind(parent)
    .bind(principal)
    .execute(pool.sqlite().expect("a SQLite pool"))
    .await
    .unwrap();
    let router = http.clone().into_router();
    let reply_before = limit_hits(ferroan_diag::INVENTORY_REPLY_ROWS);
    let rows_before = limit_hits(ferroan_diag::INVENTORY_ROWS);
    let response = router
        .oneshot(
            Request::post("/xinventory")
                .body(Body::from(format!(
                    "METHOD=GETFOLDERCONTENT&PRINCIPAL={principal}&FOLDER={parent}"
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let body = to_bytes(response.into_body(), 1024).await.unwrap();
    assert_eq!(
        body,
        pin_failure_document(),
        "the GETFOLDERCONTENT reply-row bound answers the Failure document"
    );
    assert_eq!(
        limit_hits(ferroan_diag::INVENTORY_ROWS),
        rows_before,
        "the item read at the store cap succeeded, so inventory.rows did not report"
    );
    assert_eq!(
        limit_hits(ferroan_diag::INVENTORY_REPLY_ROWS),
        reply_before + 1,
        "inventory.reply-rows reported this request once, and not the sibling test's"
    );
    pool.close().await;
    http.closer().close().await;
    dir.assert_removed();
}

/// `http.query-bytes`: a request body past the cap is refused before the
/// handler reads a field of it. The pin's handler has no cap and answers
/// Failure for a body it cannot parse, so this bound is Ferroan's own and
/// `docs/LIMITS.md` lists it.
#[tokio::test]
async fn a_body_past_the_query_limit_is_refused() {
    // Serialised against the other bound tests; see BOUNDS_SERIAL.
    let _bounds = BOUNDS_SERIAL.lock().await;
    let (http, pool, dir) = open().await;
    let closer = http.closer();
    let body = "x".repeat(ferroan_http::MAX_QUERY_BYTES + 1);
    let before = limit_hits(ferroan_diag::HTTP_QUERY_BYTES);
    let response = http
        .into_router()
        .oneshot(Request::post("/xinventory").body(Body::from(body)).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), 413);
    assert_eq!(
        limit_hits(ferroan_diag::HTTP_QUERY_BYTES),
        before + 1,
        "http.query-bytes reported this request once, and the handler did not read the body"
    );
    closer.close().await;
    pool.close().await;
    dir.assert_removed();
}

/// `AllowllHTTPRequestIn`, which `ServiceAuth.Create` reads from `[Network]`
/// then the service section, the later overwriting (`ServiceAuth.cs` 44,
/// `Util.cs` 2154-2174): the shard header is served instead of refused. The
/// fixture's "shard refused" step covers the other answer, the default.
///
/// The served answer is evidence from the pin, not from this test: the record
/// `shard_allowed` is what the oracle's handler — built by the pin's own
/// `ServiceAuth.Create` from a config carrying the flag in `[Network]` —
/// answered for the request the record names, with the shard header, its status,
/// content type and bytes. That request answers before the store is read (a
/// principal that is not UUID text takes the empty result set at
/// `XInventoryInConnector.cs` 622-627), so its bytes are the pin's from any
/// state and this test's seed does not enter into them. It is posted under both
/// sections the pin reads, because the oracle records from `[Network]` and the
/// open walks the same two in the same order (`open.rs`, `config_bool_either`).
///
/// The seeded `GETROOTFOLDER` below is compared with the same request sent
/// without the header instead, because its document depends on the seed and the
/// fixture's replies were recorded against its own: what that pair pins is that
/// the flag changes nothing about the served document, which the record alone
/// cannot show for a request whose reply the seed decides.
#[tokio::test]
async fn a_script_header_is_served_when_the_section_allows_it() {
    let dir = ferroan_testkit::TempDir::new("ferroan-inventory-shard");
    let path = dir.path().join("XInventoryStore.db");
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/db/sqlite/XInventoryStore.db");
    std::fs::copy(&source, &path).unwrap();
    let connection = format!("Data Source={};Version=3;", path.display());
    let mut cfg = config(&connection);
    cfg.set("InventoryService", "AllowllHTTPRequestIn", "true");
    let http = InventoryHttp::open(&cfg).await.unwrap();
    let pool = Pool::connect(Backend::Sqlite, &connection).await.unwrap();
    let principal = "11111111-1111-4111-8111-111111111111";
    let root = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
    seed_folder(&pool, root, "My Inventory", 8, 1, principal).await;
    let body = format!("METHOD=GETROOTFOLDER&PRINCIPAL={principal}");
    let plain = http
        .clone()
        .into_router()
        .oneshot(
            Request::post("/xinventory")
                .body(Body::from(body.clone()))
                .unwrap(),
        )
        .await
        .unwrap();
    let shard = http
        .clone()
        .into_router()
        .oneshot(
            Request::post("/xinventory")
                .header("X-SecondLife-Shard", "fixture")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(plain.status(), 200);
    assert_eq!(
        shard.status(),
        200,
        "the allowed shard header is served, not refused with 403"
    );
    let plain_body = to_bytes(plain.into_body(), 1024).await.unwrap();
    let shard_body = to_bytes(shard.into_body(), 1024).await.unwrap();
    assert_eq!(
        shard_body, plain_body,
        "the served reply is the document the headerless request got"
    );
    assert_ne!(
        plain_body,
        pin_failure_document(),
        "the seeded root was served, not a Failure"
    );
    // The recorded flag-true answer, under both sections the pin reads.
    let recorded = fixture()["shard_allowed"].clone();
    let recorded_body = recorded["body"].as_str().expect("the recorded request");
    let recorded_reply = unhex(recorded["reply"].as_str().expect("the recorded reply"));
    let mut network_cfg = config(&connection);
    network_cfg.set("Network", "AllowllHTTPRequestIn", "true");
    let network_http = InventoryHttp::open(&network_cfg).await.unwrap();
    for (label, allowed) in [
        ("the flag under the service section", &http),
        ("the flag under [Network]", &network_http),
    ] {
        let (status, content_type, reply) = sharded_post(allowed, recorded_body).await;
        assert_eq!(
            status,
            recorded["status"].as_u64().expect("the recorded status"),
            "{label}: the pin answered the status the record names"
        );
        assert_eq!(
            content_type,
            recorded["contentType"]
                .as_str()
                .expect("the recorded content type"),
            "{label}: the pin answered the content type the record names"
        );
        assert_eq!(
            reply, recorded_reply,
            "{label}: the flag-true reply is the pin's recorded bytes"
        );
    }
    pool.close().await;
    http.closer().close().await;
    network_http.closer().close().await;
    dir.assert_removed();
}

/// `AuthType = TrustedGridAuthentication`, the value `ServiceAuth.Create` adds
/// to the compound (`ServiceAuth.cs` 49-63). The pin serves every request under
/// it, so `inventory/open.rs` accepts the value instead of refusing a
/// configuration the pin serves: the authenticator refuses only a
/// `GridTrustContext` whose tier is Blocked and answers OK otherwise
/// (`TrustedGridAuthentication.cs` 89-102), and the only publisher of a context
/// is `GridTrustContext.Enter` reached through `TrustedHypergridHooks.Classify`
/// (`GridTrustContext.cs` 97-100), which is called only from the two gatekeeper
/// XML-RPC handlers (`HypergridHandlers.cs` 117, 151) and from nowhere else, so
/// `GridTrustContext.Current` is null on `POST /xinventory`. The compound still
/// holds `DisallowLlHttpRequest` while `AllowllHTTPRequestIn` is false, so the
/// shard header is refused as ever.
///
/// The expected answers are the pin's, not this test's: `trusted_grid_auth`
/// records what the oracle's handler — built by the pin's own `ServiceAuth.Create`
/// from a config source carrying the value in one section at a time — answered
/// for each body the record names, under both sections the pin reads and this
/// open walks in the same order. The seeded case is Agent A's root, the row the
/// fixture's own seed step writes; this test writes it the same way and compares
/// the pin's document with Ferroan's read of it, so a Ferroan seed or reader that
/// differed goes red rather than matching itself. Two of the record's answers are
/// also the fixture's own steps for the same bodies, recorded under the default
/// `AuthType` of None — the seeded root's document and the shard refusal — which
/// is the pin answering the same twice, once per configuration.
#[tokio::test]
async fn a_trusted_grid_auth_type_is_served_as_the_pin_serves_it() {
    let dir = ferroan_testkit::TempDir::new("ferroan-inventory-trusted-grid");
    let path = dir.path().join("XInventoryStore.db");
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/db/sqlite/XInventoryStore.db");
    std::fs::copy(&source, &path).unwrap();
    let connection = format!("Data Source={};Version=3;", path.display());
    let recorded = fixture();
    let record = &recorded["trusted_grid_auth"];
    assert_eq!(
        record["authType"].as_str().expect("the recorded value"),
        "TrustedGridAuthentication",
        "the record is the value this open accepts"
    );
    let pool = Pool::connect(Backend::Sqlite, &connection).await.unwrap();
    let principal = record["principal"]
        .as_str()
        .expect("the recorded principal");
    let root = record["root"].as_str().expect("the recorded root");
    // The row the record reads, written the way the fixture's seed step writes
    // it: the same six columns and the same values.
    seed_folder(&pool, root, "My Inventory", 8, 1, principal).await;
    let cases = record["cases"].as_array().expect("the recorded cases");
    assert_eq!(cases.len(), 6, "two sections, three requests each");

    // The record's seeded answers are the fixture's own steps for the same
    // bodies, which ran under the default `AuthType` of None.
    let steps = recorded["steps"].as_array().expect("steps");
    for (label, want_shard) in [
        ("the seeded root, headerless", false),
        ("the seeded root, with the shard header", true),
    ] {
        let case = cases
            .iter()
            .find(|case| case["label"].as_str() == Some(label))
            .unwrap_or_else(|| panic!("the record has no {label}"));
        let step = steps
            .iter()
            .find(|step| {
                step["kind"].as_str() == Some("post")
                    && step["body"] == case["body"]
                    && step["shard"].as_bool() == Some(want_shard)
            })
            .unwrap_or_else(|| panic!("the fixture has no step for the recorded {label} body"));
        assert_eq!(
            step["status"], case["status"],
            "{label}: the pin answered the status under the value and under None alike"
        );
        assert_eq!(
            step["contentType"], case["contentType"],
            "{label}: the pin answered the content type under both"
        );
        assert_eq!(
            step["reply"], case["reply"],
            "{label}: the pin answered the same bytes under the value as under None"
        );
    }

    let mut services = Vec::new();
    for section in ["InventoryService", "Network"] {
        let mut cfg = config(&connection);
        cfg.set(section, "AuthType", "TrustedGridAuthentication");
        services.push((section, InventoryHttp::open(&cfg).await.unwrap()));
    }
    for case in cases {
        let label = case["label"].as_str().expect("label");
        let section = case["section"].as_str().expect("the recorded section");
        let (_, http) = services
            .iter()
            .find(|(name, _)| *name == section)
            .unwrap_or_else(|| {
                panic!("{label}: no service was opened for the recorded section {section}")
            });
        let shard = case["shard"].as_bool().expect("shard");
        let body_text = case["body"].as_str().expect("body");
        let mut request = Request::post("/xinventory")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
        if shard {
            request = request.header("X-SecondLife-Shard", "fixture");
        }
        let response = http
            .clone()
            .into_router()
            .oneshot(request.body(Body::from(body_text.to_owned())).unwrap())
            .await
            .unwrap();
        assert_eq!(
            response.status().as_u16() as u64,
            case["status"].as_u64().expect("status"),
            "{label} under {section}: the pin answered the status the record names"
        );
        assert_eq!(
            response.headers()[header::CONTENT_TYPE],
            case["contentType"].as_str().expect("contentType"),
            "{label} under {section}: the pin answered the content type the record names"
        );
        let reply = to_bytes(response.into_body(), ferroan_http::MAX_QUERY_BYTES)
            .await
            .unwrap();
        assert_eq!(
            reply,
            unhex(case["reply"].as_str().expect("reply")),
            "{label} under {section}: the reply is the pin's recorded bytes"
        );
        if label == "the seeded root, headerless" {
            let text = String::from_utf8_lossy(&reply);
            assert_ne!(
                reply,
                pin_failure_document(),
                "{label} under {section}: the served root is a document, not the Failure"
            );
            assert!(
                text.contains(root) && text.contains("My Inventory"),
                "{label} under {section}: the document is the seeded root, got {text}"
            );
        }
    }
    pool.close().await;
    for (_, http) in &services {
        http.closer().close().await;
    }
    dir.assert_removed();
}

/// `AllowDelete = false`, the value the pin reads from `[InventoryService]`
/// with Nini's strict `GetBoolean` (`XInventoryService.cs` 45, read at 77). The
/// record `no_delete` is what the oracle's second service — built by the pin's
/// own `XInventoryService` from a config carrying `false`, over the same
/// database, reusing the pin's one static SQLite connection — answered for each
/// body, with Agent G's rows after each. This test runs the fixture's own seed
/// steps, which leave Agent G's tree as seeded because the write steps write no
/// other agent's rows into G, and then the record's cases in order, comparing
/// each reply and each filtered table. The purge and delete paths refuse at
/// once; the moves and the adds carry no gate and proceed; `DeleteItems` with
/// deletes off removes the link types alone and leaves a normal item.
#[tokio::test]
async fn deletes_off_is_served_as_the_pin_serves_it() {
    let dir = ferroan_testkit::TempDir::new("ferroan-inventory-no-delete");
    let path = dir.path().join("XInventoryStore.db");
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/db/sqlite/XInventoryStore.db");
    std::fs::copy(&source, &path).unwrap();
    let connection = format!("Data Source={};Version=3;", path.display());
    let mut cfg = config(&connection);
    cfg.set("InventoryService", "AllowDelete", "false");
    let http = InventoryHttp::open(&cfg).await.unwrap();
    let pool = Pool::connect(Backend::Sqlite, &connection).await.unwrap();
    let recorded = fixture();
    let known = known_uuids(&recorded);
    // The fixture's own seed steps, which leave Agent G's tree as seeded.
    for step in recorded["steps"].as_array().expect("steps") {
        if step["kind"].as_str().expect("kind") == "sql" {
            sqlx::query(step["sql"].as_str().expect("sql"))
                .execute(pool.sqlite().expect("a SQLite pool"))
                .await
                .expect("the recorded statement");
        }
    }
    let record = &recorded["no_delete"];
    assert_eq!(
        record["allowDelete"].as_str().expect("the recorded value"),
        "false",
        "the record is the value this open serves"
    );
    let agent = record["agent"].as_str().expect("the recorded agent");
    let router = http.clone().into_router();
    let cases = record["cases"].as_array().expect("the recorded cases");
    // The twelve delete-side behaviours the record exists to pin: a truncated
    // or empty record must fail here, not replay nothing and pass.
    assert_eq!(cases.len(), 12, "the no-delete record has its twelve cases");
    for case in cases {
        let label = case["label"].as_str().expect("label");
        let body = case["body"].as_str().expect("body");
        let response = router
            .clone()
            .oneshot(
                Request::post("/xinventory")
                    .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                    .body(Body::from(body.to_owned()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(
            response.status().as_u16() as u64,
            case["status"].as_u64().expect("status"),
            "{label}"
        );
        assert_eq!(
            response.headers()[header::CONTENT_TYPE],
            case["contentType"].as_str().expect("contentType"),
            "{label}"
        );
        let reply = to_bytes(response.into_body(), ferroan_http::MAX_QUERY_BYTES)
            .await
            .unwrap();
        assert_eq!(
            reply,
            unhex(case["reply"].as_str().expect("reply")),
            "{label}"
        );
        assert_eq!(
            case["tableAgent"]
                .as_str()
                .expect("the recorded tableAgent"),
            agent,
            "{label}: the record's table is the agent's"
        );
        assert_eq!(
            normalize(&snapshot_for(&pool, agent).await, &known),
            case["table"],
            "{label}"
        );
    }
    pool.close().await;
    http.closer().close().await;
    dir.assert_removed();
}

/// `AllowDelete`, read the way `config_allow_delete` reads it: case-insensitive
/// `true` and `false` and nothing else, a missing key the default of true, and
/// any other value — `"1"`, `"yes"`, the empty string, a space about `true` —
/// an `ArgumentException` at the pin that stops the service from constructing,
/// and here a refusal of the open. The accepted values get past this read and
/// fail on the missing database file; the refused ones fail here, with the
/// message this asserts. Every fallible config read runs before the pool opens,
/// so a refusal touches no database file.
#[tokio::test]
async fn an_allow_delete_value_the_pin_refuses_stops_the_open() {
    for (value, accepted) in [
        ("false", true),
        ("FALSE", true),
        ("True", true),
        ("true", true),
        ("1", false),
        ("yes", false),
        ("", false),
        (" true ", false),
    ] {
        let mut cfg = config("Data Source=/nonexistent/inventory.db;Version=3;");
        cfg.set("InventoryService", "AllowDelete", value);
        let result = InventoryHttp::open(&cfg).await;
        let error = match result {
            Ok(_) => panic!("{value}: the open was accepted; it was expected to fail"),
            Err(error) => error,
        };
        if accepted {
            assert!(
                !error.to_string().contains("AllowDelete"),
                "{value}: the open got past AllowDelete and failed on the file: {error}"
            );
        } else {
            assert!(
                error.to_string().contains("AllowDelete is not a boolean"),
                "{value}: {error}"
            );
        }
    }
}

/// `inventory.parent-walk`: the bound on `ParentIsTrashOrLost`'s walk. The pin's
/// walk loops forever on a parent cycle; this one refuses past
/// [`ferroan_services::inventory::MAX_PARENT_WALK`] parent reads, answers the
/// walk's root answer (false), and reports the limit. A cycle of two folders
/// neither trash nor lost nor root never reaches a root or a missing parent, so
/// both `DELETEFOLDERS` and `PURGEFOLDER` cross the bound: the delete skips the
/// refused id and still answers true, the purge answers false, and each reports
/// the limit once. The rows survive both.
#[tokio::test]
async fn a_parent_walk_past_the_bound_is_refused() {
    let _bounds = BOUNDS_SERIAL.lock().await;
    let (http, pool, dir) = open().await;
    let agent = "11111111-1111-4111-8111-111111111111";
    let a = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaa001";
    let b = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaa002";
    for (id, name, parent) in [(a, "Cycle A", b), (b, "Cycle B", a)] {
        sqlx::query(
            "insert into inventoryfolders (folderName, type, version, folderID, agentID, parentFolderID) values (?, -1, 1, ?, ?, ?)",
        )
        .bind(name)
        .bind(id)
        .bind(agent)
        .bind(parent)
        .execute(pool.sqlite().expect("a SQLite pool"))
        .await
        .unwrap();
    }
    let router = http.clone().into_router();
    let before = limit_hits(ferroan_diag::INVENTORY_PARENT_WALK);
    let response = router
        .clone()
        .oneshot(
            Request::post("/xinventory")
                .body(Body::from(format!(
                    "METHOD=DELETEFOLDERS&PRINCIPAL={agent}&FOLDERS%5B%5D={a}"
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let body = to_bytes(response.into_body(), 1024).await.unwrap();
    assert_eq!(
        body,
        pin_success_document(),
        "the refused id is skipped and the delete still answers true"
    );
    assert_eq!(
        limit_hits(ferroan_diag::INVENTORY_PARENT_WALK),
        before + 1,
        "inventory.parent-walk reported the cycle once"
    );
    let before = limit_hits(ferroan_diag::INVENTORY_PARENT_WALK);
    let response = router
        .oneshot(
            Request::post("/xinventory")
                .body(Body::from(format!(
                    "METHOD=PURGEFOLDER&PRINCIPAL={agent}&ID={a}"
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let body = to_bytes(response.into_body(), 1024).await.unwrap();
    assert_eq!(
        body,
        pin_failure_document(),
        "the refused purge answers false"
    );
    assert_eq!(
        limit_hits(ferroan_diag::INVENTORY_PARENT_WALK),
        before + 1,
        "inventory.parent-walk reported the cycle again"
    );
    let found = sqlx::query("select count(*) as n from inventoryfolders where agentID = ?")
        .bind(agent)
        .fetch_one(pool.sqlite().expect("a SQLite pool"))
        .await
        .unwrap();
    let count: i64 = found.get("n");
    assert_eq!(count, 2, "the cycle survived both refusals");
    pool.close().await;
    http.closer().close().await;
    dir.assert_removed();
}

/// `inventory.purge-depth` on the walk's blind side: a cycle whose member is
/// Trash passes the walk — the Trash leg of the test at 942 reads the parent
/// correctly — so the default `DELETEFOLDERS` admits it and the purge
/// recursion would run forever on it, as the pin's does and overflows its
/// stack (TB286). The depth bound refuses the branch past [`ferroan_services::inventory::MAX_PURGE_DEPTH`]
/// nested levels; each caller discards the refusal and deletes the folder's
/// row, as the pin discards the recursion's answer, so the cycle's rows go
/// and the method still answers true. The walk never reports: it admitted
/// every level it ran at.
#[tokio::test]
async fn a_trash_headed_cycle_is_bounded_by_the_purge_depth() {
    let _bounds = BOUNDS_SERIAL.lock().await;
    let (http, pool, dir) = open().await;
    let agent = "11111111-1111-4111-8111-111111111111";
    let a = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaa001";
    let b = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaa002";
    for (id, kind, name, parent) in [(a, 14, "Cycle Trash", b), (b, -1, "Cycle Plain", a)] {
        sqlx::query(
            "insert into inventoryfolders (folderName, type, version, folderID, agentID, parentFolderID) values (?, ?, 1, ?, ?, ?)",
        )
        .bind(name)
        .bind(kind)
        .bind(id)
        .bind(agent)
        .bind(parent)
        .execute(pool.sqlite().expect("a SQLite pool"))
        .await
        .unwrap();
    }
    let router = http.clone().into_router();
    let before_depth = limit_hits(ferroan_diag::INVENTORY_PURGE_DEPTH);
    let before_walk = limit_hits(ferroan_diag::INVENTORY_PARENT_WALK);
    let response = router
        .clone()
        .oneshot(
            Request::post("/xinventory")
                .body(Body::from(format!(
                    "METHOD=DELETEFOLDERS&PRINCIPAL={agent}&FOLDERS%5B%5D={a}"
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let body = to_bytes(response.into_body(), 1024).await.unwrap();
    assert_eq!(
        body,
        pin_success_document(),
        "the bounded purge discards its refusal and the delete still answers true"
    );
    assert_eq!(
        limit_hits(ferroan_diag::INVENTORY_PURGE_DEPTH),
        before_depth + 1,
        "inventory.purge-depth reported the recursion once"
    );
    assert_eq!(
        limit_hits(ferroan_diag::INVENTORY_PARENT_WALK),
        before_walk,
        "the walk admitted the Trash-headed cycle and never reported"
    );
    let found = sqlx::query("select count(*) as n from inventoryfolders where agentID = ?")
        .bind(agent)
        .fetch_one(pool.sqlite().expect("a SQLite pool"))
        .await
        .unwrap();
    let count: i64 = found.get("n");
    assert_eq!(count, 0, "the unwind removed the cycle's rows");
    pool.close().await;
    http.closer().close().await;
    dir.assert_removed();
}

/// `inventory.purge-depth` on the path the walk never sees: `ONLYIFTRASH=false`
/// is the negation the connector accepts, and it sends no id through
/// `ParentIsTrashOrLost`, so a plain cycle — the one `inventory.parent-walk`
/// catches on the default path — recurses here with no gate at all, as the
/// pin's does and overflows its stack (TB286). The depth bound refuses the
/// branch past [`ferroan_services::inventory::MAX_PURGE_DEPTH`] nested levels and the rows go as in the
/// test above; the walk reports nothing because it never runs.
#[tokio::test]
async fn a_cycle_deleted_with_only_if_trash_false_is_bounded_by_the_purge_depth() {
    let _bounds = BOUNDS_SERIAL.lock().await;
    let (http, pool, dir) = open().await;
    let agent = "11111111-1111-4111-8111-111111111111";
    let a = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaa001";
    let b = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaa002";
    for (id, name, parent) in [(a, "Cycle A", b), (b, "Cycle B", a)] {
        sqlx::query(
            "insert into inventoryfolders (folderName, type, version, folderID, agentID, parentFolderID) values (?, -1, 1, ?, ?, ?)",
        )
        .bind(name)
        .bind(id)
        .bind(agent)
        .bind(parent)
        .execute(pool.sqlite().expect("a SQLite pool"))
        .await
        .unwrap();
    }
    let router = http.clone().into_router();
    let before_depth = limit_hits(ferroan_diag::INVENTORY_PURGE_DEPTH);
    let before_walk = limit_hits(ferroan_diag::INVENTORY_PARENT_WALK);
    let response = router
        .clone()
        .oneshot(
            Request::post("/xinventory")
                .body(Body::from(format!(
                    "METHOD=DELETEFOLDERS&PRINCIPAL={agent}&FOLDERS%5B%5D={a}&ONLYIFTRASH=false"
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let body = to_bytes(response.into_body(), 1024).await.unwrap();
    assert_eq!(
        body,
        pin_success_document(),
        "the bounded purge discards its refusal and the delete still answers true"
    );
    assert_eq!(
        limit_hits(ferroan_diag::INVENTORY_PURGE_DEPTH),
        before_depth + 1,
        "inventory.purge-depth reported the recursion once"
    );
    assert_eq!(
        limit_hits(ferroan_diag::INVENTORY_PARENT_WALK),
        before_walk,
        "the walk never ran, so it never reported"
    );
    let found = sqlx::query("select count(*) as n from inventoryfolders where agentID = ?")
        .bind(agent)
        .fetch_one(pool.sqlite().expect("a SQLite pool"))
        .await
        .unwrap();
    let count: i64 = found.get("n");
    assert_eq!(count, 0, "the unwind removed the cycle's rows");
    pool.close().await;
    http.closer().close().await;
    dir.assert_removed();
}

/// The duplicate-system-folder warning's text, captured. The fixture's duplicate
/// step records the pin's answer and rows for it and the run log carries the
/// pin's warning line, but a fixture cannot carry a log line — and without a
/// test of its own, a port that dropped the warning, warned on the Outfit pair
/// or named the wrong enum would still pass every test. This drives
/// `CREATEUSERINVENTORY` through the real POST path for an agent whose root
/// carries two Object folders and two Outfit folders, and compares the captured
/// warning against the pin's line as `docs/found/Q28e.md` quotes it: the count,
/// the type rendered by name, the `id vN` pairs joined in the snapshot's order
/// and the Outfit pair skipped. The capture is this test thread's default
/// subscriber — `#[tokio::test]`'s current-thread runtime keeps the handler's
/// `warn!` calls on it — and the store is `ferroan-scripting`'s
/// `ossl_gate_oracle` warning-capture pattern.
#[tokio::test]
async fn the_duplicate_system_folder_warning_matches_the_pins_line() {
    // Held as the replay is: the ensures grow the tree, and a bound crossed
    // here would otherwise land between another test's before and re-read.
    let _bounds = BOUNDS_SERIAL.lock().await;
    let (http, pool, dir) = open().await;
    let agent = "11111111-1111-4111-8111-111111111111";
    let root = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbb0001";
    let obj_a = "cccccccc-cccc-4ccc-8ccc-cccccccc0001";
    let obj_b = "cccccccc-cccc-4ccc-8ccc-cccccccc0002";
    let out_a = "dddddddd-dddd-4ddd-8ddd-dddddddd0001";
    let out_b = "dddddddd-dddd-4ddd-8ddd-dddddddd0002";
    let zero = "00000000-0000-0000-0000-000000000000";
    // The fixture's own lesson at a smaller scale: an id that is not
    // 8-4-4-4-12 decodes through the store's TryParse-shaped uuid read to the
    // nil identifier — the first run of this test rendered zeros where the pin
    // renders ids, from a 37-character constant — so every seeded id is
    // checked for shape before a row is written.
    for id in [agent, root, obj_a, obj_b, out_a, out_b] {
        let chars: Vec<char> = id.chars().collect();
        assert_eq!(chars.len(), 36, "a seeded id is 36 characters");
        for (index, ch) in chars.iter().enumerate() {
            match index {
                8 | 13 | 18 | 23 => assert_eq!(*ch, '-', "a seeded id dashes at 8, 13, 18 and 23"),
                _ => assert!(ch.is_ascii_hexdigit(), "a seeded id is lowercase hex"),
            }
        }
    }
    for (id, kind, name, version, parent) in [
        (root, 8, "My Inventory", 1, zero),
        (obj_a, 6, "Objects A", 7, root),
        (obj_b, 6, "Objects B", 3, root),
        (out_a, 47, "Outfit A", 1, root),
        (out_b, 47, "Outfit B", 1, root),
    ] {
        sqlx::query(
            "insert into inventoryfolders (folderName, type, version, folderID, agentID, parentFolderID) values (?, ?, ?, ?, ?, ?)",
        )
        .bind(name)
        .bind(kind)
        .bind(version)
        .bind(id)
        .bind(agent)
        .bind(parent)
        .execute(pool.sqlite().expect("a SQLite pool"))
        .await
        .unwrap();
    }
    let store = WarnStore(Arc::new(Mutex::new(Vec::new())));
    let _default = ferroan_testkit::log_capture::set_default(store.clone());
    let router = http.clone().into_router();
    let response = router
        .clone()
        .oneshot(
            Request::post("/xinventory")
                .body(Body::from(format!(
                    "METHOD=CREATEUSERINVENTORY&PRINCIPAL={agent}"
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let body = to_bytes(response.into_body(), 1024).await.unwrap();
    assert_eq!(
        body,
        step_reply(
            &fixture(),
            "create inventory of I with a duplicate object folder"
        ),
        "the root is there, so the call answers false — the pin's recorded compact False for this handler, which is not the indented Failure document the switch's default gives"
    );
    drop(_default);
    // Cloned out so the guard does not outlive this line: the row count below
    // awaits, and clippy's await_holding_lock is right to refuse it.
    let logged: Vec<String> = store.0.lock().expect("warn store").clone();
    let mine: Vec<&String> = logged
        .iter()
        .filter(|message| message.starts_with("[XINVENTORY]: agent"))
        .collect();
    assert_eq!(
        mine.len(),
        1,
        "exactly one warning, for the duplicated Object pair alone: {logged:?}"
    );
    assert_eq!(
        mine[0],
        &format!(
            "[XINVENTORY]: agent {agent} has 2 folders of type Object directly under the inventory root ({obj_a} v7, {obj_b} v3); exactly one is expected. This is a data fault, not a fault of this login, and wants the folders merged by hand. Folders of the same type inside My Suitcase are expected and are not counted here."
        ),
        "the warning is the pin's line, word for word"
    );
    assert!(
        !logged.iter().any(|message| message.contains("Outfit")),
        "the Outfit pair is skipped, as the pin's grouping skip is"
    );
    let found =
        sqlx::query("select count(*) as n from inventoryfolders where agentID = ? and type = 6")
            .bind(agent)
            .fetch_one(pool.sqlite().expect("a SQLite pool"))
            .await
            .unwrap();
    let count: i64 = found.get("n");
    assert_eq!(count, 2, "the duplicated type got no new folder");
    pool.close().await;
    http.closer().close().await;
    dir.assert_removed();
}

/// The pin runs the whole of `CreateUserInventoryLocked` under one of its 64
/// AIS-COF-1 lock stripes (`XInventoryService.cs` 121–128), so two overlapping
/// calls for one principal serialize: whichever gets there first creates the
/// root and the nineteen system folders and answers true, and the one behind it
/// finds the root, creates nothing and answers false. The recording carries
/// both answers for one principal — "create inventory of E" is the pin's True
/// for the first call, "create inventory of E again" its compact False over the
/// existing root — and this test posts that recorded body twice, concurrently,
/// at the port and demands the same two replies and the same single tree: one
/// root, its nineteen system folders and the Friends and All chain under
/// Calling Cards, the twenty-two folders the pin's rows leave. A port without
/// the stripe lets both calls read no root and both create one — two roots, a
/// doubled tree and two Trues, which is what this refuses.
#[tokio::test]
async fn two_concurrent_create_user_inventory_calls_for_one_principal_serialize() {
    // Held as the replay is: see BOUNDS_SERIAL.
    let _bounds = BOUNDS_SERIAL.lock().await;
    let (http, pool, dir) = open().await;
    // The recorded body is posted as it stands, so the test cannot drift from
    // the recording; the committed store is schema-only, so the principal is
    // as fresh here as it was for the pin.
    let fixture_value = fixture();
    let steps = fixture_value["steps"]
        .as_array()
        .expect("the fixture's steps");
    let recorded = steps
        .iter()
        .find(|step| step["label"].as_str() == Some("create inventory of E"))
        .expect("the fixture has the step")["body"]
        .as_str()
        .expect("the recorded body");
    let principal = recorded
        .split('&')
        .find_map(|pair| pair.strip_prefix("PRINCIPAL="))
        .expect("the recorded body carries a principal");
    let router = http.clone().into_router();
    let post = || {
        Request::post("/xinventory")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from(recorded.to_owned()))
            .unwrap()
    };
    // Both calls in flight at once: the join drives them on one runtime, and
    // every store await is a point where the other can run — the window the
    // pin's stripe closes and a missing one opens.
    let (first, second) = tokio::join!(
        router.clone().oneshot(post()),
        router.clone().oneshot(post())
    );
    let mut replies = Vec::new();
    for response in [first.unwrap(), second.unwrap()] {
        assert_eq!(response.status(), 200);
        assert_eq!(
            response.headers()[header::CONTENT_TYPE],
            "application/xml",
            "both calls answer the connector's xml"
        );
        replies.push(
            to_bytes(response.into_body(), ferroan_http::MAX_QUERY_BYTES)
                .await
                .unwrap(),
        );
    }
    // Which call won the stripe is not observable, so the two replies are
    // compared as a multiset against the pin's recorded True and False.
    replies.sort();
    let mut wanted = vec![
        step_reply(&fixture(), "create inventory of E"),
        step_reply(&fixture(), "create inventory of E again"),
    ];
    wanted.sort();
    assert_eq!(
        replies, wanted,
        "the serialized pair answers the pin's recorded True and False for one principal — a port without the stripe answers True twice"
    );
    let roots: i64 =
        sqlx::query("select count(*) as n from inventoryfolders where agentID = ? and type = 8")
            .bind(principal)
            .fetch_one(pool.sqlite().expect("a SQLite pool"))
            .await
            .unwrap()
            .get("n");
    assert_eq!(
        roots, 1,
        "one root: the second call found the first's, as the stripe leaves it"
    );
    let root_id: String =
        sqlx::query("select folderID as id from inventoryfolders where agentID = ? and type = 8")
            .bind(principal)
            .fetch_one(pool.sqlite().expect("a SQLite pool"))
            .await
            .unwrap()
            .get("id");
    let children: i64 =
        sqlx::query("select count(*) as n from inventoryfolders where parentFolderID = ?")
            .bind(&root_id)
            .fetch_one(pool.sqlite().expect("a SQLite pool"))
            .await
            .unwrap()
            .get("n");
    assert_eq!(
        children, 19,
        "the root carries the nineteen system folders and nothing a second call doubled"
    );
    let total: i64 = sqlx::query("select count(*) as n from inventoryfolders where agentID = ?")
        .bind(principal)
        .fetch_one(pool.sqlite().expect("a SQLite pool"))
        .await
        .unwrap()
        .get("n");
    assert_eq!(
        total, 22,
        "the tree is the pin's twenty-two folders: the root, the nineteen system folders and the Friends and All chain under Calling Cards"
    );
    pool.close().await;
    http.closer().close().await;
    dir.assert_removed();
}

/// `inventory.parent-walk` on the other side of the comparison: a chain whose
/// walk reads exactly `MAX_PARENT_WALK` parents and then a missing one is served
/// without reporting, where a check that refused at the bound rather than past
/// it would report here and turn this red on the delta. The chain is
/// `F0 -> P1 -> ... -> P1023 -> P1024`, and `P1024` is not there, so the walk
/// reads `P1` through `P1023` and then `P1024`, whose read is the 1024th and
/// answers false on the missing parent. `DELETEFOLDERS` skips `F0` and answers
/// true, and the limit did not report.
#[tokio::test]
async fn a_parent_walk_at_the_bound_is_walked() {
    let _bounds = BOUNDS_SERIAL.lock().await;
    let (http, pool, dir) = open().await;
    let agent = "11111111-1111-4111-8111-111111111111";
    let max = ferroan_services::inventory::MAX_PARENT_WALK;
    let f0 = "f0f0f0f0-0000-4000-8000-000000000000";
    // F0's parent is P1; P1..P(MAX-1) each point at the next, so the last points
    // at P(MAX), which is never seeded and answers the walk false. The walk
    // reads P1 through P(MAX-1) and then P(MAX), whose read is the MAX-th.
    sqlx::query(
        "insert into inventoryfolders (folderName, type, version, folderID, agentID, parentFolderID) values ('F0', -1, 1, ?, ?, ?)",
    )
    .bind(f0)
    .bind(agent)
    .bind("f0f0f0f0-0000-4000-8000-000000000001")
    .execute(pool.sqlite().expect("a SQLite pool"))
    .await
    .unwrap();
    sqlx::query(&format!(
        "with recursive numbered(n) as (
             select 1 union all select n + 1 from numbered where n < {}
         )
         insert into inventoryfolders (folderName, type, version, folderID, agentID, parentFolderID)
         select 'P' || n, -1, 1, printf('f0f0f0f0-0000-4000-8000-%012d', n), ?,
             printf('f0f0f0f0-0000-4000-8000-%012d', n + 1)
         from numbered",
        max - 1
    ))
    .bind(agent)
    .execute(pool.sqlite().expect("a SQLite pool"))
    .await
    .unwrap();
    let router = http.clone().into_router();
    let before = limit_hits(ferroan_diag::INVENTORY_PARENT_WALK);
    let response = router
        .oneshot(
            Request::post("/xinventory")
                .body(Body::from(format!(
                    "METHOD=DELETEFOLDERS&PRINCIPAL={agent}&FOLDERS%5B%5D={f0}"
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let body = to_bytes(response.into_body(), 1024).await.unwrap();
    assert_eq!(
        body,
        pin_success_document(),
        "the walked chain's root folder is skipped and the delete answers true"
    );
    assert_eq!(
        limit_hits(ferroan_diag::INVENTORY_PARENT_WALK),
        before,
        "a walk of exactly MAX_PARENT_WALK reads does not report"
    );
    let found = sqlx::query("select count(*) as n from inventoryfolders where agentID = ?")
        .bind(agent)
        .fetch_one(pool.sqlite().expect("a SQLite pool"))
        .await
        .unwrap();
    let count: i64 = found.get("n");
    assert_eq!(
        count, max as i64,
        "F0 and the MAX-1 chain folders survived the walk"
    );
    pool.close().await;
    http.closer().close().await;
    dir.assert_removed();
}

/// The open refusals, each a configuration that is not the inventory service
/// the pin serves. They are refused before the pool opens, so no database file
/// is touched; a refusal that did not fire would reach `Pool::open` on the
/// missing file and answer a different error, which the message assertion
/// catches. The asset route's refusals are tested the same way in
/// http_routes.rs, and the estate and mute-list tests configure their storage
/// the same way.
#[tokio::test]
async fn open_refuses_a_configuration_that_is_not_the_inventory_service() {
    // A connection to a file that is not there, so an open that should have
    // been refused instead fails on the file and its message assertion is red.
    let mut cfg = config("Data Source=/nonexistent/inventory.db;Version=3;");
    cfg.set(
        "InventoryService",
        "LocalServiceModule",
        "OpenSim.Services.FriendsService.dll:FriendsService",
    );
    let Err(error) = InventoryHttp::open(&cfg).await else {
        panic!("a module that is not XInventoryService was accepted");
    };
    assert!(error.to_string().contains("XInventoryService"), "{error}");

    cfg.set(
        "InventoryService",
        "LocalServiceModule",
        "OpenSim.Services.InventoryService.dll:XInventoryService",
    );
    cfg.set("Network", "https_main", "true");
    let Err(error) = InventoryHttp::open(&cfg).await else {
        panic!("https_main was accepted");
    };
    assert!(error.to_string().contains("https_main"), "{error}");
    cfg.set("Network", "https_main", "false");

    cfg.set("InventoryService", "AuthType", "BasicHttpAuthentication");
    let Err(error) = InventoryHttp::open(&cfg).await else {
        panic!("basic auth was accepted");
    };
    assert!(error.to_string().contains("AuthType"), "{error}");
    cfg.set("InventoryService", "AuthType", "None");

    // The same value under `[Network]`, which `ServiceAuth.Create` reads first
    // and `auth_type` walks in the same order: the leg the case above cannot
    // reach, and the one a walk that skipped `[Network]` would accept. It is a
    // second config, because the one above now carries `AuthType = None` in the
    // service section and the later section overwrites (`Util.cs` 2154-2174),
    // so with that key present the `[Network]` value is not what resolves.
    let mut network_cfg = config("Data Source=/nonexistent/inventory.db;Version=3;");
    network_cfg.set("Network", "AuthType", "BasicHttpAuthentication");
    let Err(error) = InventoryHttp::open(&network_cfg).await else {
        panic!("basic auth under [Network] was accepted");
    };
    assert!(error.to_string().contains("AuthType"), "{error}");

    // A provider that names none of the pin's three inventory plugins. MySQL
    // and PostgreSQL are served since Q28g1, so the refusal is for a store this
    // build has no plugin for, and the message names the three it does have.
    cfg.set(
        "InventoryService",
        "StorageProvider",
        "OpenSim.Data.Null.dll",
    );
    let Err(error) = InventoryHttp::open(&cfg).await else {
        panic!("a provider with no inventory plugin was accepted");
    };
    assert!(
        error
            .to_string()
            .contains("SQLite, MySQL and PostgreSQL stores"),
        "{error}"
    );
    cfg.set(
        "InventoryService",
        "StorageProvider",
        "OpenSim.Data.SQLite.dll",
    );

    cfg.set("InventoryService", "ConnectionString", "");
    let Err(error) = InventoryHttp::open(&cfg).await else {
        panic!("a missing connection string was accepted");
    };
    assert!(error.to_string().contains("ConnectionString"), "{error}");
}

/// The `[DatabaseService]` fallthrough: the inventory section wins and an empty
/// value falls through, as the pin's service reads its provider and connection
/// string. The provider and connection are set only under `[DatabaseService]`,
/// so a successful open is the proof the fallthrough ran; without it the open
/// refuses with "No StorageProvider configured".
#[tokio::test]
async fn open_falls_through_to_the_database_service_section() {
    let dir = ferroan_testkit::TempDir::new("ferroan-inventory-db-fallthrough");
    let path = dir.path().join("XInventoryStore.db");
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/db/sqlite/XInventoryStore.db");
    std::fs::copy(&source, &path).unwrap();
    let connection = format!("Data Source={};Version=3;", path.display());
    let mut cfg = Config::default();
    cfg.set(
        "InventoryService",
        "LocalServiceModule",
        "OpenSim.Services.InventoryService.dll:XInventoryService",
    );
    cfg.set(
        "DatabaseService",
        "StorageProvider",
        "OpenSim.Data.SQLite.dll",
    );
    cfg.set("DatabaseService", "ConnectionString", &connection);
    let http = InventoryHttp::open(&cfg).await.unwrap();
    http.closer().close().await;
    dir.assert_removed();
}

/// One folder row, as the fixture's seeds write it.
async fn seed_folder(pool: &Pool, id: &str, name: &str, kind: i32, version: i32, agent: &str) {
    sqlx::query(
        "insert into inventoryfolders (folderName, type, version, folderID, agentID, parentFolderID) values (?, ?, ?, ?, ?, '00000000-0000-0000-0000-000000000000')",
    )
    .bind(name)
    .bind(kind)
    .bind(version)
    .bind(id)
    .bind(agent)
    .execute(pool.sqlite().expect("a SQLite pool"))
    .await
    .unwrap();
}

/// One POST to `/xinventory` carrying the shard header, as the record's request
/// is sent: the status, the content type and the bytes.
async fn sharded_post(http: &InventoryHttp, body: &str) -> (u64, String, Vec<u8>) {
    let response = http
        .clone()
        .into_router()
        .oneshot(
            Request::post("/xinventory")
                .header("X-SecondLife-Shard", "fixture")
                .body(Body::from(body.to_owned()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status().as_u16() as u64;
    let content_type = response.headers()[header::CONTENT_TYPE]
        .to_str()
        .expect("the content type header")
        .to_owned();
    let reply = to_bytes(response.into_body(), ferroan_http::MAX_QUERY_BYTES)
        .await
        .unwrap()
        .to_vec();
    (status, content_type, reply)
}

/// The diag counters are process-global and libtest runs `#[tokio::test]`
/// bodies in parallel, and two of the tests below cross `inventory.reply-rows`
/// in this one process, so every test that reads a counter holds this mutex for
/// its whole body: a refusal from one landing between another's `before`
/// snapshot and its re-read would pass the delta even when that test's own
/// request never reported. The replay holds it too, though it reads no counter,
/// because it is the one test whose request set grows with the oracle.
///
/// No test outside the guard moves an `inventory.` or `http.` counter, and the
/// reason is not that the replay answers no Failure document: 28 of its 85 posts
/// do, for a required field that is missing or not parseable, and a Failure from
/// a field is not a bound refusal and reports nothing. It is that no step
/// crosses a bound — its largest `COUNT` is 4 and its largest `ITEMS` list 2
/// against `inventory.multi-ids`' 4,096, its largest `FOLDERS` list 3. The
/// shard test posts one id, the trusted-grid test replays its record's six
/// `GETROOTFOLDER` bodies and none of them carries an id list, and the open
/// tests post nothing, so none of the three crosses either.
/// `a_multi_id_read_at_the_bound_is_served` posts exactly at the bound and
/// reports nothing, which is what its served-document assertion pins; were it to
/// start reporting, it would be the test to hold this mutex.
static BOUNDS_SERIAL: std::sync::LazyLock<tokio::sync::Mutex<()>> =
    std::sync::LazyLock::new(|| tokio::sync::Mutex::new(()));

/// How many refusals a limit id has reported through ferroan-diag, the readout
/// `docs/LIMITS.md` promises for every bound.
///
/// Presence is not attribution. The counter is process-wide, so asking whether
/// an id appears cannot tell one test's refusal from a sibling's in the same
/// process, and cannot see a bound that refuses without calling
/// `ferroan_diag::refuse` at all. Each bound test snapshots this around the one
/// request it pins, under `BOUNDS_SERIAL`, and asserts the delta — so a refusal
/// the request did not produce, and a refusal that reported nothing, are both
/// red.
fn limit_hits(id: &str) -> u64 {
    let prefix = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"refuse\"}} ");
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .and_then(|count| count.trim().parse().ok())
        .unwrap_or(0)
}

// ── Warning capture ───────────────────────────────────────────────────────────
//
// The same store `ferroan-scripting`'s `ossl_gate_oracle` uses to compare its
// ported warnings against the pin's log lines: a subscriber that keeps the
// WARN-level message field of every event it sees.

#[derive(Clone)]
struct WarnStore(Arc<Mutex<Vec<String>>>);

impl tracing::Subscriber for WarnStore {
    fn enabled(&self, metadata: &tracing::Metadata<'_>) -> bool {
        *metadata.level() == tracing::Level::WARN
    }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, event: &tracing::Event<'_>) {
        let mut message = String::new();
        event.record(&mut Message(&mut message));
        if let Ok(mut guard) = self.0.lock() {
            guard.push(message);
        }
    }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

struct Message<'a>(&'a mut String);

impl tracing::field::Visit for Message<'_> {
    fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
        if field.name() == "message" {
            self.0.push_str(value);
        }
    }

    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        if field.name() == "message" {
            self.0.push_str(&format!("{value:?}"));
        }
    }
}
