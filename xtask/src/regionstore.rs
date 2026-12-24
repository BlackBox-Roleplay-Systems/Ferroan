// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Build `tools/regionstore-oracle` against a task-owned clone of the pin and
//! compare its object dump with the committed fixture. SQLite is a file.
//! MySQL and PostgreSQL are throwaway containers this command removes. The
//! shared reference checkout is only read.

use std::fs;
use std::path::Path;
use std::process::{Command, ExitCode, Stdio};
use std::thread;
use std::time::Duration;

use crate::asset_oracle::{
    checkout_is_clean, dotnet, fail_if_dirty, git, pinned_and_checked, pinned_revision,
    reference_root,
};
use crate::oracle_reference::prepare;
use ferroan_db::{Backend, Pool};
use ferroan_scene::{
    DefaultParcel, ObjectStoreKind, StoredLand, open_objects, remove_group, remove_land_object,
    save_groups, store_default_parcel_if_absent, store_land_object,
};
use sha2::{Digest, Sha256};
use uuid::Uuid;

const LABEL: &str = "regionstore";
/// The one region-write fixture group the Q717 reopen proofs read at runtime:
/// the `flags` lines of `fixtures/region-write/cases/flags.txt`. The gate
/// names it because the pairing check cannot see a group whose file and digest
/// were removed together.
const PROOF_GROUP: &str = "flags";
const ARTIFACTS: &str = ".scratch/regionstore-oracle/artifacts";
const PROJECT: &str = "tools/regionstore-oracle/RegionStoreOracle.csproj";
const DLL: &str = "bin/RegionStoreOracle/release/RegionStoreOracle.dll";
const FIXTURE: &str = "fixtures/regionstore/objects.db";
const DUMP: &str = "fixtures/regionstore/objects.json";
const SETTINGS_FIXTURE: &str = "fixtures/regionstore/settings.db";
const SETTINGS_DUMP: &str = "fixtures/regionstore/settings.json";
const XML_DUMP: &str = "fixtures/regionstore/objects-xml.json";
const XML_READ_DUMP: &str = "fixtures/regionstore/objects-xml-read.json";
const MYSQL_DUMP: &str = "fixtures/regionstore/objects-mysql.json";
/// The Q75 object-write swap fixture (P2.9b): the raw cells the pin's own
/// store path leaves for its region of the fixture group. `cross` re-writes
/// that region, loads it through Ferroan, writes a second region and compares
/// the cells, the pin's own load of both regions and both removals. The ids
/// the oracle bakes into the fixture are mirrored below and named in
/// `tools/regionstore-oracle/Program.cs`.
const OBJECT_WRITES_DUMP: &str = "fixtures/regionstore/object-writes-mysql.txt";
/// The same swap fixture's raw cells through the pin's PostgreSQL store path
/// (Q75b). The two files are not comparable with each other: the two schemas
/// hold different columns, in different orders, and the PostgreSQL store path
/// writes a different set of them.
const OBJECT_WRITES_PG_DUMP: &str = "fixtures/regionstore/object-writes-postgres.txt";
const SWAP_REGION_A: &str = "00000000-0000-0000-0000-000000000751";
const SWAP_REGION_B: &str = "00000000-0000-0000-0000-000000000752";
const SWAP_PARCEL: &str = "00000000-0000-0000-0000-0000000000c1";
const SWAP_OWNER: &str = "00000000-0000-0000-0000-000000000210";
const SWAP_CLAIM: i32 = 1_700_000_000;
/// A third region and a second parcel id, used only by the default parcel's
/// guard step below: region C lives in the swap's second database, and the
/// decoy parcel is what Ferroan's own writer seeds there first, so the real
/// default parcel offered afterwards differs from the standing row in the one
/// column `land` is keyed on.
const SWAP_REGION_C: &str = "00000000-0000-0000-0000-000000000753";
const SWAP_PARCEL_DECOY: &str = "00000000-0000-0000-0000-0000000000c2";
const POSTGRES_DUMP: &str = "fixtures/regionstore/objects-postgres.json";
const UNREADABLE_ROOT_SQL: &str = "fixtures/regionstore/unreadable-root.sql";
const UNREADABLE_ROOT_DUMP: &str = "fixtures/regionstore/objects-unreadable-root.json";
const REGION: &str = "11111111-1111-1111-1111-111111111111";
const SCALE_FIXTURE: &str = "fixtures/prim-scale/pin8-scales.txt";
const INERTIA_FIXTURE: &str = "fixtures/regionstore/inertia.json";
const ENVIRONMENT_CELL_FIXTURE: &str = "fixtures/regionstore/environment-cell.json";
struct RegionstoreRun {
    mysql_name: String,
    mysql_port: u16,
    postgres_name: String,
    postgres_port: u16,
}

/// Names and published ports include the port base, so two runs do not share a container.
fn regionstore_run() -> RegionstoreRun {
    let base = std::env::var(crate::ports::ENV)
        .ok()
        .and_then(|text| text.parse::<u16>().ok())
        .filter(|base| *base >= 1024 && u32::from(*base) < u32::from(u16::MAX))
        .unwrap_or_else(|| 20_000 + (std::process::id() % 10_000) as u16);
    RegionstoreRun {
        mysql_name: format!("ferroan-regionstore-mysql-{base}"),
        mysql_port: base,
        postgres_name: format!("ferroan-regionstore-postgres-{base}"),
        postgres_port: base + 1,
    }
}

pub fn generate() -> ExitCode {
    dispatch(true)
}

/// Writes `fixtures/regionstore/object-writes-mysql.txt`: the raw cells the
/// pin's own MySQL store path leaves for the Q75 swap fixture region. The
/// command does not start a server or the live harness; `cross` re-runs the
/// write, compares it with this file and then compares Ferroan's region.
pub fn mysql_writes() -> ExitCode {
    let root = crate::repo_root();
    let dll = match build_oracle() {
        Ok(path) => path,
        Err(code) => return code,
    };
    let pinned = match revision_in_use(&root) {
        Ok(pin) => pin,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return ExitCode::FAILURE;
        }
    };
    let ports = regionstore_run();
    let mysql = match start_mysql(&ports) {
        Ok(container) => container,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return ExitCode::FAILURE;
        }
    };
    let (ado, _rust) = mysql_urls(ports.mysql_port);
    let code = mysql_writes_inner(&root, &dll, &ado, &pinned);
    drop(mysql);
    code
}

fn mysql_writes_inner(root: &Path, dll: &Path, ado: &str, pin: &str) -> ExitCode {
    if run_oracle(
        dll,
        "mysql-object-store",
        &["mysql-object-store", ado, SWAP_REGION_A],
    )
    .is_none()
    {
        return ExitCode::FAILURE;
    }
    let dump = match run_oracle(
        dll,
        "mysql-raw-dump",
        &["mysql-raw-dump", ado, SWAP_REGION_A, pin],
    ) {
        Some(text) => text,
        None => return ExitCode::FAILURE,
    };
    let path = root.join(OBJECT_WRITES_DUMP);
    if let Err(error) = fs::write(&path, dump) {
        eprintln!("{LABEL}: could not write {}: {error}", path.display());
        return ExitCode::FAILURE;
    }
    println!("{LABEL}: wrote {OBJECT_WRITES_DUMP}");
    ExitCode::SUCCESS
}

/// Writes `fixtures/regionstore/object-writes-postgres.txt`: the raw cells the
/// pin's own PostgreSQL store path leaves for the Q75b swap fixture region.
/// The Q75b sibling of [`mysql_writes`], starting only the PostgreSQL
/// container. `cross` re-runs the write, compares it with this file and then
/// compares Ferroan's region.
pub fn postgres_writes() -> ExitCode {
    let root = crate::repo_root();
    let dll = match build_oracle() {
        Ok(path) => path,
        Err(code) => return code,
    };
    let pinned = match revision_in_use(&root) {
        Ok(pin) => pin,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return ExitCode::FAILURE;
        }
    };
    let ports = regionstore_run();
    let postgres = match start_postgres(&ports) {
        Ok(container) => container,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return ExitCode::FAILURE;
        }
    };
    let (ado, _rust) = postgres_urls(ports.postgres_port);
    let code = postgres_writes_inner(&root, &dll, &ado, &pinned);
    drop(postgres);
    code
}

fn postgres_writes_inner(root: &Path, dll: &Path, ado: &str, pin: &str) -> ExitCode {
    if run_oracle(dll, "postgres-seed", &["postgres-seed", ado]).is_none() {
        return ExitCode::FAILURE;
    }
    if run_oracle(
        dll,
        "postgres-object-store",
        &["postgres-object-store", ado, SWAP_REGION_A],
    )
    .is_none()
    {
        return ExitCode::FAILURE;
    }
    let dump = match run_oracle(
        dll,
        "postgres-raw-dump",
        &["postgres-raw-dump", ado, SWAP_REGION_A, pin],
    ) {
        Some(text) => text,
        None => return ExitCode::FAILURE,
    };
    let path = root.join(OBJECT_WRITES_PG_DUMP);
    if let Err(error) = fs::write(&path, dump) {
        eprintln!("{LABEL}: could not write {}: {error}", path.display());
        return ExitCode::FAILURE;
    }
    println!("{LABEL}: wrote {OBJECT_WRITES_PG_DUMP}");
    ExitCode::SUCCESS
}

#[cfg(target_os = "linux")]
pub(crate) fn seed_prim_load(db: &Path) -> Result<(), String> {
    let dll = build_oracle().map_err(|_| "could not build the pinned region store oracle")?;
    if oracle(
        &dll,
        &[
            "prim-load-seed",
            db.to_str().ok_or("invalid store path")?,
            crate::live::REGION_UUID,
            crate::live::ESTATE_OWNER,
        ],
    ) {
        Ok(())
    } else {
        Err("could not persist the 500-part store".into())
    }
}

/// Seed only the store. The C# grid opens a copy and records the wire fixture.
pub fn prim_seed() -> ExitCode {
    let dll = match build_oracle() {
        Ok(path) => path,
        Err(code) => return code,
    };
    let dir = crate::repo_root().join(".scratch/prim-seed");
    let db = dir.join("scene.db");
    if let Err(error) = fs::create_dir_all(&dir).and_then(|()| {
        if db.exists() {
            fs::remove_file(&db)?;
        }
        Ok(())
    }) {
        eprintln!("prim-seed: {error}");
        return ExitCode::FAILURE;
    }
    if !oracle(
        &dll,
        &[
            "prim-seed",
            &db.to_string_lossy(),
            crate::live::REGION_UUID,
            crate::live::ESTATE_OWNER,
        ],
    ) {
        return ExitCode::FAILURE;
    }
    println!("prim-seed: wrote {}", db.display());
    ExitCode::SUCCESS
}

pub fn verify() -> ExitCode {
    dispatch(false)
}

/// Write `objects-unreadable-root.json`: the pin's load of a copy of the
/// object fixture after `unreadable-root.sql`. `verify` reloads it through the
/// oracle and through Ferroan.
pub fn unreadable_root() -> ExitCode {
    let root = crate::repo_root();
    let dll = match build_oracle() {
        Ok(path) => path,
        Err(code) => return code,
    };
    let pinned = match revision_in_use(&root) {
        Ok(pin) => pin,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return ExitCode::FAILURE;
        }
    };
    let scratch = root.join(".scratch/regionstore-oracle/unreadable-root");
    let db = scratch.join("objects.db");
    let prepared = fs::create_dir_all(&scratch)
        .map_err(|error| error.to_string())
        .and_then(|()| {
            fs::copy(root.join(FIXTURE), &db)
                .map(|_| ())
                .map_err(|error| error.to_string())
        })
        .and_then(|()| apply_sql(&db, &root.join(UNREADABLE_ROOT_SQL)));
    if let Err(error) = prepared {
        eprintln!("{LABEL}: {error}");
        return ExitCode::FAILURE;
    }
    let db_arg = db.display().to_string();
    let Some(json) = oracle_stdout(&dll, &["load", &db_arg, REGION, &pinned]) else {
        return ExitCode::FAILURE;
    };
    if let Err(error) = fs::write(root.join(UNREADABLE_ROOT_DUMP), json) {
        eprintln!("{LABEL}: could not write {UNREADABLE_ROOT_DUMP}: {error}");
        return ExitCode::FAILURE;
    }
    println!("{LABEL}: wrote {UNREADABLE_ROOT_DUMP}");
    ExitCode::SUCCESS
}

/// Leave a differing oracle dump under `.scratch/regionstore-oracle`, so a
/// reviewed regeneration is a copy.
fn keep_fresh(root: &Path, name: &str, fresh: &str) {
    let path = root.join(".scratch/regionstore-oracle").join(name);
    match fs::write(&path, fresh) {
        Ok(()) => eprintln!("{LABEL}: the fresh dump is {}", path.display()),
        Err(error) => eprintln!("{LABEL}: could not write {}: {error}", path.display()),
    }
}

fn apply_sql(db: &Path, script: &Path) -> Result<(), String> {
    use sqlx::{Connection, SqliteConnection, sqlite::SqliteConnectOptions};
    let sql =
        fs::read_to_string(script).map_err(|error| format!("{}: {error}", script.display()))?;
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?
        .block_on(async {
            let mut conn =
                SqliteConnection::connect_with(&SqliteConnectOptions::new().filename(db))
                    .await
                    .map_err(|error| error.to_string())?;
            sqlx::raw_sql(&sql)
                .execute(&mut conn)
                .await
                .map_err(|error| format!("{}: {error}", script.display()))?;
            conn.close().await.map_err(|error| error.to_string())
        })
}

/// Write `fixtures/prim-scale/pin8-scales.txt`, or check it against a fresh run.
pub fn scales(writing: bool) -> ExitCode {
    let root = crate::repo_root();
    let dll = match build_oracle() {
        Ok(path) => path,
        Err(code) => return code,
    };
    let pinned = match revision_in_use(&root) {
        Ok(pin) => pin,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return ExitCode::FAILURE;
        }
    };
    let text = match oracle_stdout(&dll, &["scales", &pinned]) {
        Some(text) => text,
        None => return ExitCode::FAILURE,
    };
    let path = root.join(SCALE_FIXTURE);
    if writing {
        if let Err(error) = fs::write(&path, &text) {
            eprintln!("{LABEL}: could not write {}: {error}", path.display());
            return ExitCode::FAILURE;
        }
        println!("{LABEL}: wrote {SCALE_FIXTURE}");
        return ExitCode::SUCCESS;
    }
    let committed = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("{LABEL}: could not read {}: {error}", path.display());
            return ExitCode::FAILURE;
        }
    };
    if committed != text.as_bytes() {
        eprintln!("{LABEL}: {SCALE_FIXTURE} differs from the pin");
        return ExitCode::FAILURE;
    }
    println!("{LABEL}: {SCALE_FIXTURE} matches the pin");
    ExitCode::SUCCESS
}

/// Write `fixtures/regionstore/inertia.json`, or check it against a fresh run.
/// The probe records the group-level inertia set, the stored cell text and the
/// computed `GetInertiaData` of actor-less groups (P3.86, Q573).
pub fn inertia(writing: bool) -> ExitCode {
    let root = crate::repo_root();
    let dll = match build_oracle() {
        Ok(path) => path,
        Err(code) => return code,
    };
    let pinned = match revision_in_use(&root) {
        Ok(pin) => pin,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return ExitCode::FAILURE;
        }
    };
    let text = match oracle_stdout(&dll, &["inertia", &pinned]) {
        Some(text) => text,
        None => return ExitCode::FAILURE,
    };
    let path = root.join(INERTIA_FIXTURE);
    if writing {
        if let Err(error) = fs::write(&path, &text) {
            eprintln!("{LABEL}: could not write {}: {error}", path.display());
            return ExitCode::FAILURE;
        }
        println!("{LABEL}: wrote {INERTIA_FIXTURE}");
        return ExitCode::SUCCESS;
    }
    let committed = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("{LABEL}: could not read {}: {error}", path.display());
            return ExitCode::FAILURE;
        }
    };
    if committed != text.as_bytes() {
        eprintln!("{LABEL}: {INERTIA_FIXTURE} differs from the pin");
        return ExitCode::FAILURE;
    }
    println!("{LABEL}: {INERTIA_FIXTURE} matches the pin");
    ExitCode::SUCCESS
}

/// Re-run the 5000-rotation cross-check of Q573: the pin's OpenMetaverse
/// package `Vector3 * Quaternion` operator against the matrix-form
/// transcription `crates/ferroan-scene/src/obb.rs`'s `rotate_vec` ports
/// (RotationCrossCheck.cs). The inputs are splitmix64 draws, so every SDK
/// sees the same 5000 rotations. A mismatch fails the command.
pub fn rotation_crosscheck() -> ExitCode {
    let dll = match build_oracle() {
        Ok(path) => path,
        Err(code) => return code,
    };
    let pinned = match revision_in_use(&crate::repo_root()) {
        Ok(pin) => pin,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return ExitCode::FAILURE;
        }
    };
    match oracle_stdout(&dll, &["rotation-crosscheck", &pinned]) {
        Some(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        None => ExitCode::FAILURE,
    }
}

/// Record `RegionLoaded`'s parse of a few stored documents. The cell is not rewritten.
pub fn environment_apply() -> ExitCode {
    let root = crate::repo_root();
    let dll = match build_oracle() {
        Ok(path) => path,
        Err(code) => return code,
    };
    let pin = match revision_in_use(&root) {
        Ok(pin) => pin,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return ExitCode::FAILURE;
        }
    };
    let Some(json) = oracle_stdout(&dll, &["environment-apply", &pin]) else {
        return ExitCode::FAILURE;
    };
    let path = root.join("fixtures/regionstore/environment-apply.json");
    if let Err(error) = fs::write(&path, json) {
        eprintln!("{LABEL}: could not write {}: {error}", path.display());
        return ExitCode::FAILURE;
    }
    println!("{LABEL}: wrote {}", path.display());
    ExitCode::SUCCESS
}

/// Record the cell's own observations at the pin (Q569b / P5.80b): the stored
/// text and its round trip, the five tracks in `CompareTrackEntries` order,
/// `FindTrack` and `FindSkies` at four altitudes and four day fractions, and
/// the sun and moon direction and rotation at each, every float as raw bits.
/// Five cases share one file: the fixed environment, the missing-frames cell
/// whose geometry rows carry the `FindSkies` arm the pin's branch structure
/// took, the WindLight array, the generic cell whose every sky frame carries
/// four non-zero rotation components so its recorded directions tell a
/// pairwise `Quaternion.Normalize` sum from a left-to-right one, and the
/// orphan-water cell no serializer can write, recorded as the array shape and
/// every serializer's refusal; a top-level `slerp` section records ten vectors
/// OpenMetaverse's `Quaternion.Slerp` answered.
///
/// A second fixture beside `environment-apply.json`, which stays at Pin9: that
/// file's pin is asserted inside `stored_environment_matches_the_pin9_apply_fixture`
/// in `crates/ferroan-scene/src/environment.rs`, so regenerating it would fail
/// the DONE tests in that file. The row records the disposition in
/// `docs/found/Q569.md` and asks the manager only whether the Pin9 file
/// eventually moves.
///
/// The recorded floats are the recording host's and not the pin's alone: the
/// package's `MathF` trigonometry is `InternalCall`, so it answers through the
/// host C library's own `sin` and `acos`, and the file was recorded on linux-x64,
/// the host D150 closes bit-exact C# recordings on. A regeneration on another
/// host writes different bits, which `cargo xtask check` on linux-x64 then
/// rejects, so the recorder runs on the host the recording was made on.
pub fn environment_cell(writing: bool) -> ExitCode {
    let root = crate::repo_root();
    let dll = match build_oracle() {
        Ok(path) => path,
        Err(code) => return code,
    };
    let pin = match revision_in_use(&root) {
        Ok(pin) => pin,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return ExitCode::FAILURE;
        }
    };
    let text = match oracle_stdout(&dll, &["environment-cell", &pin]) {
        Some(text) => text,
        None => return ExitCode::FAILURE,
    };
    let path = root.join(ENVIRONMENT_CELL_FIXTURE);
    if writing {
        if let Err(error) = fs::write(&path, &text) {
            eprintln!("{LABEL}: could not write {}: {error}", path.display());
            return ExitCode::FAILURE;
        }
        println!("{LABEL}: wrote {ENVIRONMENT_CELL_FIXTURE}");
        return ExitCode::SUCCESS;
    }
    let committed = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("{LABEL}: could not read {}: {error}", path.display());
            return ExitCode::FAILURE;
        }
    };
    if committed != text.as_bytes() {
        eprintln!("{LABEL}: {ENVIRONMENT_CELL_FIXTURE} differs from the pin");
        return ExitCode::FAILURE;
    }
    println!("{LABEL}: {ENVIRONMENT_CELL_FIXTURE} matches the pin");
    ExitCode::SUCCESS
}

/// Regenerate the SQLite parcel load from the same schema and seed as the Rust test.
pub fn parcels() -> ExitCode {
    let root = crate::repo_root();
    let dll = match build_oracle() {
        Ok(path) => path,
        Err(code) => return code,
    };
    let result = (|| -> Result<(), String> {
        let pin = revision_in_use(&root)?;
        let db = root.join(".scratch/regionstore-oracle/parcels.db");
        fs::copy(root.join(FIXTURE), &db).map_err(|e| e.to_string())?;
        let json = oracle_stdout(
            &dll,
            &[
                "parcels",
                &db.to_string_lossy(),
                "fixtures/regionstore/parcels.sql",
                REGION,
                &pin,
            ],
        )
        .ok_or("parcel oracle failed")?;
        fs::write(root.join("fixtures/regionstore/parcels.json"), json)
            .map_err(|e| e.to_string())?;
        let status = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
            .current_dir(&root)
            .env("FERROAN_PARCEL_ORACLE_DB", db)
            .args([
                "test",
                "--locked",
                "-p",
                "ferroan-scene",
                "--lib",
                "regionstore_parcels_match_pin8_load_and_access_entries",
            ])
            .status()
            .map_err(|e| e.to_string())?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("SQLite parcel comparison exited with {status}"))
        }
    })();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Seed a SQLite region store and write the settings dump for one region.
pub fn settings() -> ExitCode {
    let root = crate::repo_root();
    let dll = match build_oracle() {
        Ok(path) => path,
        Err(code) => return code,
    };
    let pinned = match revision_in_use(&root) {
        Ok(pin) => pin,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return ExitCode::FAILURE;
        }
    };
    let db = root.join(SETTINGS_FIXTURE);
    let dump = root.join(SETTINGS_DUMP);
    if let Some(parent) = db.parent()
        && let Err(error) = fs::create_dir_all(parent)
    {
        eprintln!("{LABEL}: could not create {}: {error}", parent.display());
        return ExitCode::FAILURE;
    }
    if db.exists()
        && let Err(error) = fs::remove_file(&db)
    {
        eprintln!("{LABEL}: could not replace {}: {error}", db.display());
        return ExitCode::FAILURE;
    }
    let db_arg = db.display().to_string();
    if !oracle(&dll, &["settings-seed", &db_arg]) {
        return ExitCode::FAILURE;
    }
    let json = match oracle_stdout(&dll, &["settings-load", &db_arg, REGION, &pinned]) {
        Some(text) => text,
        None => return ExitCode::FAILURE,
    };
    if let Err(error) = fs::write(&dump, json) {
        eprintln!("{LABEL}: could not write {}: {error}", dump.display());
        return ExitCode::FAILURE;
    }
    println!("{LABEL}: wrote {SETTINGS_FIXTURE} and {SETTINGS_DUMP}");
    ExitCode::SUCCESS
}

/// Load the committed SQLite object fixture and write each group's XML2 and
/// original XML from the pin's serializer.
pub fn serialize() -> ExitCode {
    let root = crate::repo_root();
    let dll = match build_oracle() {
        Ok(path) => path,
        Err(code) => return code,
    };
    let pinned = match revision_in_use(&root) {
        Ok(pin) => pin,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return ExitCode::FAILURE;
        }
    };
    let db = root.join(FIXTURE);
    if !db.is_file() {
        eprintln!("{LABEL}: missing {FIXTURE}");
        return ExitCode::FAILURE;
    }
    let db_arg = db.display().to_string();
    let json = match oracle_stdout(&dll, &["serialize", &db_arg, REGION, &pinned]) {
        Some(text) => text,
        None => return ExitCode::FAILURE,
    };
    let dump = root.join(XML_DUMP);
    if let Err(error) = fs::write(&dump, json) {
        eprintln!("{LABEL}: could not write {}: {error}", dump.display());
        return ExitCode::FAILURE;
    }
    println!("{LABEL}: wrote {XML_DUMP}");
    ExitCode::SUCCESS
}

/// Read each group in the serializer fixture and write the XML C# produces
/// from the objects it read. One group also carries an unknown part element
/// and an unknown shape element; both are skipped.
pub fn read() -> ExitCode {
    xml_capture("read", XML_READ_DUMP)
}

pub fn coalesced() -> ExitCode {
    xml_capture("coalesced", "fixtures/regionstore/coalesced.json")
}

fn xml_capture(command: &str, output: &str) -> ExitCode {
    let root = crate::repo_root();
    let dll = match build_oracle() {
        Ok(path) => path,
        Err(code) => return code,
    };
    let pinned = match revision_in_use(&root) {
        Ok(pin) => pin,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return ExitCode::FAILURE;
        }
    };
    let source = root.join(XML_DUMP);
    if !source.is_file() {
        eprintln!("{LABEL}: missing {XML_DUMP}");
        return ExitCode::FAILURE;
    }
    let source_arg = source.display().to_string();
    let json = match oracle_stdout(&dll, &[command, &source_arg, &pinned]) {
        Some(text) => text,
        None => return ExitCode::FAILURE,
    };
    let dump = root.join(output);
    if let Err(error) = fs::write(&dump, json) {
        eprintln!("{LABEL}: could not write {}: {error}", dump.display());
        return ExitCode::FAILURE;
    }
    println!("{LABEL}: wrote {output}");
    ExitCode::SUCCESS
}

pub fn bulk(db: &str, region: &str, count: &str) -> ExitCode {
    let dll = match build_oracle() {
        Ok(path) => path,
        Err(code) => return code,
    };
    if oracle(&dll, &["bulk", db, region, count]) {
        println!("{LABEL}: wrote {count} prims for {region} to {db}");
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Bulk stores for the memory run, one per count, built by one oracle
/// build. Each file is written through the pin's `SQLiteSimulationData`.
/// `live memory` runs on Linux only.
#[cfg(target_os = "linux")]
pub(crate) fn bulk_stores(
    stores: &[(std::path::PathBuf, u32)],
    region: &str,
) -> Result<(), String> {
    let dll = build_oracle().map_err(|_| "could not build the region store oracle".to_string())?;
    for (db, count) in stores {
        let path = db.to_str().ok_or("the bulk store path is not UTF-8")?;
        if !oracle(&dll, &["bulk", path, region, &count.to_string()]) {
            return Err(format!("the oracle did not write {count} prims to {path}"));
        }
    }
    Ok(())
}

/// SQLite fixture compare, then the same groups from throwaway MySQL and
/// PostgreSQL containers. Both containers are removed when this returns.
pub fn cross() -> ExitCode {
    let root = crate::repo_root();
    let dll = match build_oracle() {
        Ok(path) => path,
        Err(code) => return code,
    };
    if verify_fixture(&root, &dll) != ExitCode::SUCCESS {
        return ExitCode::FAILURE;
    }
    let pinned = match revision_in_use(&root) {
        Ok(pin) => pin,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return ExitCode::FAILURE;
        }
    };
    let ports = regionstore_run();
    let mysql = match start_mysql(&ports) {
        Ok(container) => container,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return ExitCode::FAILURE;
        }
    };
    let mysql_code = mysql_cross(&root, &dll, &pinned, &ports);
    drop(mysql);
    if mysql_code != ExitCode::SUCCESS {
        return mysql_code;
    }
    let postgres = match start_postgres(&ports) {
        Ok(container) => container,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return ExitCode::FAILURE;
        }
    };
    let code = postgres_cross(&root, &dll, &pinned, &ports);
    drop(postgres);
    code
}

struct MysqlContainer {
    name: String,
}

impl Drop for MysqlContainer {
    fn drop(&mut self) {
        let _ = Command::new("docker")
            .args(["rm", "-f", "-v", &self.name])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

fn start_mysql(ports: &RegionstoreRun) -> Result<MysqlContainer, String> {
    let name = &ports.mysql_name;
    let _ = Command::new("docker")
        .args(["rm", "-f", "-v", name])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    println!(
        "$ docker run --name {name} -p 127.0.0.1:{}:3306 mysql:8.4",
        ports.mysql_port
    );
    let status = Command::new("docker")
        .args([
            "run",
            "-d",
            "--name",
            name,
            "-e",
            "MYSQL_ROOT_PASSWORD=ferroan",
            "-e",
            "MYSQL_DATABASE=ferroan",
            "-e",
            "MYSQL_USER=ferroan",
            "-e",
            "MYSQL_PASSWORD=ferroan",
            "-p",
            &format!("127.0.0.1:{}:3306", ports.mysql_port),
            "mysql:8.4",
            "--character-set-server=utf8mb3",
            "--collation-server=utf8mb3_general_ci",
        ])
        .stdout(Stdio::null())
        .status()
        .map_err(|error| format!("could not run docker: {error}"))?;
    if !status.success() {
        let _ = Command::new("docker")
            .args(["rm", "-f", "-v", name])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        return Err(format!("docker run exited with {status}"));
    }
    let container = MysqlContainer { name: name.clone() };
    // Over TCP: the image's first-start server answers on its socket only
    // (`--skip-networking`) and then restarts, so a socket ping can pass
    // before the published port accepts the seed.
    for _ in 0..60 {
        let ready = Command::new("docker")
            .args([
                "exec",
                name,
                "mysqladmin",
                "ping",
                "--protocol=TCP",
                "-h127.0.0.1",
                "-uroot",
                "-pferroan",
                "--silent",
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if matches!(ready, Ok(status) if status.success()) {
            return Ok(container);
        }
        thread::sleep(Duration::from_secs(1));
    }
    Err("MySQL container did not become ready".to_owned())
}

struct PostgresContainer {
    name: String,
}

impl Drop for PostgresContainer {
    fn drop(&mut self) {
        let _ = Command::new("docker")
            .args(["rm", "-f", "-v", &self.name])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

fn start_postgres(ports: &RegionstoreRun) -> Result<PostgresContainer, String> {
    let name = &ports.postgres_name;
    let _ = Command::new("docker")
        .args(["rm", "-f", "-v", name])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    println!(
        "$ docker run --name {name} -p 127.0.0.1:{}:5432 postgres:16",
        ports.postgres_port
    );
    let status = Command::new("docker")
        .args([
            "run",
            "-d",
            "--name",
            name,
            "-e",
            "POSTGRES_USER=ferroan",
            "-e",
            "POSTGRES_PASSWORD=ferroan",
            "-e",
            "POSTGRES_DB=ferroan",
            "-p",
            &format!("127.0.0.1:{}:5432", ports.postgres_port),
            "postgres:16",
        ])
        .stdout(Stdio::null())
        .status()
        .map_err(|error| format!("could not run docker: {error}"))?;
    if !status.success() {
        let _ = Command::new("docker")
            .args(["rm", "-f", "-v", name])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        return Err(format!("docker run exited with {status}"));
    }
    let container = PostgresContainer { name: name.clone() };
    // Over TCP, for the reason `start_mysql`'s ping gives: the image's
    // first-start server answers on its socket only and is then replaced, so a
    // socket ping can pass while the postmaster the published port and the
    // oracle's connection strings point at is not up yet. Measured on this
    // host: `pg_isready` on the socket returned 0 two seconds into the run and
    // the `psql` that followed reported the server had closed the connection.
    for _ in 0..60 {
        let ready = Command::new("docker")
            .args([
                "exec",
                name,
                "pg_isready",
                "--host=127.0.0.1",
                "--username=ferroan",
                "--dbname=ferroan",
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if matches!(ready, Ok(status) if status.success()) {
            return Ok(container);
        }
        thread::sleep(Duration::from_secs(1));
    }
    Err("PostgreSQL container did not become ready".to_owned())
}

fn postgres_urls(port: u16) -> (String, String) {
    let csharp = format!(
        "Host=127.0.0.1;Port={port};Database=ferroan;Username=ferroan;Password=ferroan;SSL Mode=Disable;Pooling=false"
    );
    let rust = format!(
        "Host=127.0.0.1;Port={port};Database=ferroan;Username=ferroan;Password=ferroan;SSL Mode=Disable"
    );
    (csharp, rust)
}

fn postgres_cross(root: &Path, dll: &Path, pin: &str, ports: &RegionstoreRun) -> ExitCode {
    let (csharp, rust_url) = postgres_urls(ports.postgres_port);
    let (csharp_b, rust_url_b) = postgres_urls_in(ports.postgres_port, "ferroan_b");
    if run_oracle(dll, "postgres-seed", &["postgres-seed", &csharp]).is_none() {
        return ExitCode::FAILURE;
    }
    let fresh = match run_oracle(
        dll,
        "postgres-load",
        &["postgres-load", &csharp, REGION, pin],
    ) {
        Some(text) => text,
        None => return ExitCode::FAILURE,
    };
    let dump = root.join(POSTGRES_DUMP);
    let committed = match fs::read_to_string(&dump) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("{LABEL}: could not read {}: {error}", dump.display());
            return ExitCode::FAILURE;
        }
    };
    if fresh != committed {
        eprintln!(
            "{LABEL}: PostgreSQL oracle dump differs from {}",
            POSTGRES_DUMP
        );
        keep_fresh(root, "objects-postgres.fresh.json", &fresh);
        return ExitCode::FAILURE;
    }
    println!("{LABEL}: PostgreSQL oracle dump matches {POSTGRES_DUMP}");
    if !postgres_object_swap(
        root,
        dll,
        &csharp,
        &rust_url,
        &csharp_b,
        &rust_url_b,
        pin,
        &ports.postgres_name,
    ) {
        return ExitCode::FAILURE;
    }
    if !cross_parcels(
        root,
        dll,
        pin,
        ObjectStoreKind::Postgres,
        &csharp,
        &rust_url,
        &csharp_b,
        &rust_url_b,
    ) {
        return ExitCode::FAILURE;
    }
    if postgres_tests(root, dll, &rust_url, &csharp) {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// `ado` is the C# connection string the terrain tests hand the oracle.
fn postgres_tests(root: &Path, dll: &Path, connection: &str, ado: &str) -> bool {
    let mut command = Command::new("cargo");
    command
        .current_dir(root)
        .env("FERROAN_REGIONSTORE", "1")
        .env("FERROAN_REGIONSTORE_ORACLE", dll)
        .env("FERROAN_REGIONSTORE_CROSS", "1")
        .env("FERROAN_REGIONSTORE_POSTGRES", connection)
        .env("FERROAN_REGIONSTORE_POSTGRES_ADO", ado)
        .args([
            "test",
            "-p",
            "ferroan-scene",
            "--lib",
            "regionstore_postgres",
            "--",
            "--nocapture",
        ]);
    println!("$ cargo test -p ferroan-scene --lib regionstore_postgres");
    match command.status() {
        Ok(status) if status.success() => true,
        Ok(status) => {
            eprintln!("{LABEL}: PostgreSQL fixture tests exited with {status}");
            false
        }
        Err(error) => {
            eprintln!("{LABEL}: could not run cargo: {error}");
            false
        }
    }
}

/// The swap's two connection strings for PostgreSQL, for one database name. The
/// schema keys `prims`, `primshapes` and `land` on the object UUID alone with no
/// region in any key, exactly as MySQL's does (`RegionStore.migrations` 478,
/// 589 and 713), so region B needs its own database or its write takes region
/// A's rows instead of adding its own.
fn postgres_urls_in(port: u16, database: &str) -> (String, String) {
    let csharp = format!(
        "Host=127.0.0.1;Port={port};Database={database};Username=ferroan;Password=ferroan;SSL Mode=Disable;Pooling=false"
    );
    let rust = format!(
        "Host=127.0.0.1;Port={port};Database={database};Username=ferroan;Password=ferroan;SSL Mode=Disable"
    );
    (csharp, rust)
}

/// Creates the swap's second database on the running container. `start_postgres`
/// removes and re-creates the container before every run, so `ferroan_b` never
/// pre-exists and PostgreSQL's `CREATE DATABASE` — which has no `IF NOT EXISTS`,
/// unlike the MySQL statement [`create_swap_database`] runs — needs no guard.
/// The `ferroan` role the image creates is a superuser and the image trusts its
/// own socket, so no credential is passed on the command line.
fn create_swap_database_postgres(name: &str) -> Result<(), String> {
    let status = Command::new("docker")
        .args([
            "exec",
            name,
            "psql",
            "--username=ferroan",
            "--dbname=postgres",
            "--command",
            "CREATE DATABASE ferroan_b",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|error| format!("could not run docker: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "could not create the swap database (docker exec exited with {status})"
        ))
    }
}

/// The Q75b swap (the second half of P2.9b), in the shape Q75's MySQL swap gave:
/// the pin writes its own fixture region through `StoreObject`,
/// `StorePrimInventory` and `StoreLandObject`; Ferroan loads that region and
/// writes a second one through `save_groups` and
/// `store_default_parcel_if_absent`. The same four observations must agree: the
/// pin's raw cells against the committed fixture, Ferroan's raw cells against
/// the pin's (region text normalized), the pin's own load of both regions, and
/// both removals.
///
/// Two PostgreSQL details differ from the MySQL swap. Region B lives in its own
/// database for the same key reason, and that database is migrated by
/// `postgres-seed`, the only command that runs the pin's migrations, which also
/// seeds region `11111111…`'s rows into it; every dump below filters on the swap
/// region or on the swap's two part ids, and the removal deletes by
/// `SceneGroupID`, so those seeded rows are outside every comparison. And
/// [`postgres_rewrite`] stores region B **twice**, because on a freshly migrated
/// database the pin's first statement updates no row and its 90 assignments are
/// never exercised; the second store is what runs `UPDATE prims` and
/// `UPDATE primshapes` against rows that exist.
#[allow(clippy::too_many_arguments)]
fn postgres_object_swap(
    root: &Path,
    dll: &Path,
    ado: &str,
    rust_url: &str,
    ado_b: &str,
    rust_url_b: &str,
    pin: &str,
    container: &str,
) -> bool {
    if let Err(error) = create_swap_database_postgres(container) {
        eprintln!("{LABEL}: {error}");
        return false;
    }
    if run_oracle(dll, "postgres-seed", &["postgres-seed", ado_b]).is_none() {
        return false;
    }
    if run_oracle(
        dll,
        "postgres-object-store",
        &["postgres-object-store", ado, SWAP_REGION_A],
    )
    .is_none()
    {
        return false;
    }
    let dump_a = match run_oracle(
        dll,
        "postgres-raw-dump",
        &["postgres-raw-dump", ado, SWAP_REGION_A, pin],
    ) {
        Some(text) => text,
        None => return false,
    };
    let committed = match fs::read_to_string(root.join(OBJECT_WRITES_PG_DUMP)) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("{LABEL}: could not read {OBJECT_WRITES_PG_DUMP}: {error}");
            return false;
        }
    };
    if dump_a != committed {
        eprintln!("{LABEL}: PostgreSQL object dump differs from {OBJECT_WRITES_PG_DUMP}");
        keep_fresh(root, "object-writes-postgres.fresh.txt", &dump_a);
        return false;
    }
    println!("{LABEL}: the pin's PostgreSQL object cells match {OBJECT_WRITES_PG_DUMP}");
    let load_a = match run_oracle(
        dll,
        "postgres-load",
        &["postgres-load", ado, SWAP_REGION_A, pin],
    ) {
        Some(text) => text,
        None => return false,
    };
    let root_part = match block_on(postgres_rewrite(rust_url, rust_url_b)) {
        Ok(uuid) => uuid,
        Err(error) => {
            eprintln!("{LABEL}: Ferroan's PostgreSQL rewrite failed: {error}");
            return false;
        }
    };
    let dump_b = match run_oracle(
        dll,
        "postgres-raw-dump",
        &["postgres-raw-dump", ado_b, SWAP_REGION_B, pin],
    ) {
        Some(text) => text,
        None => return false,
    };
    if dump_b.replace(SWAP_REGION_B, SWAP_REGION_A) != dump_a {
        eprintln!("{LABEL}: Ferroan's PostgreSQL cells differ from the pin's");
        keep_fresh(root, "object-writes-postgres-ferroan.fresh.txt", &dump_b);
        return false;
    }
    println!("{LABEL}: Ferroan's writes leave the pin's PostgreSQL cells");
    let load_b = match run_oracle(
        dll,
        "postgres-load",
        &["postgres-load", ado_b, SWAP_REGION_B, pin],
    ) {
        Some(text) => text,
        None => return false,
    };
    if load_b.replace(SWAP_REGION_B, SWAP_REGION_A) != load_a {
        eprintln!("{LABEL}: the pin reads what Ferroan wrote differently than what it wrote");
        keep_fresh(
            root,
            "object-writes-postgres-load-ferroan.fresh.json",
            &load_b,
        );
        return false;
    }
    println!("{LABEL}: the pin reads what Ferroan wrote as it reads what it wrote");
    if run_oracle(
        dll,
        "postgres-object-remove",
        &["postgres-object-remove", ado, SWAP_REGION_A],
    )
    .is_none()
    {
        return false;
    }
    if let Err(error) = block_on(postgres_remove(rust_url_b, root_part)) {
        eprintln!("{LABEL}: Ferroan's PostgreSQL removal failed: {error}");
        return false;
    }
    let removed_a = match run_oracle(
        dll,
        "postgres-raw-dump",
        &["postgres-raw-dump", ado, SWAP_REGION_A, pin],
    ) {
        Some(text) => text,
        None => return false,
    };
    let removed_b = match run_oracle(
        dll,
        "postgres-raw-dump",
        &["postgres-raw-dump", ado_b, SWAP_REGION_B, pin],
    ) {
        Some(text) => text,
        None => return false,
    };
    if removed_b.replace(SWAP_REGION_B, SWAP_REGION_A) != removed_a {
        eprintln!("{LABEL}: the two PostgreSQL removals leave different regions behind");
        keep_fresh(
            root,
            "object-writes-postgres-removed-ferroan.fresh.txt",
            &removed_b,
        );
        return false;
    }
    println!("{LABEL}: both PostgreSQL removals leave the same region behind");
    if let Err(error) = block_on(postgres_default_parcel_guard(rust_url_b)) {
        eprintln!("{LABEL}: the default parcel's guard write failed: {error}");
        return false;
    }
    let guarded = match run_oracle(
        dll,
        "postgres-raw-dump",
        &["postgres-raw-dump", ado_b, SWAP_REGION_C, pin],
    ) {
        Some(text) => text,
        None => return false,
    };
    let land_rows = dump_row_count(&guarded, "land");
    if land_rows != Some(1) || !guarded.contains(SWAP_PARCEL_DECOY) {
        eprintln!(
            "{LABEL}: the default parcel's guard did not leave the seeded row alone ({} land row(s) for region C)",
            land_rows.map_or_else(|| "none readable".to_owned(), |n| n.to_string())
        );
        keep_fresh(root, "object-writes-postgres-guard.fresh.txt", &guarded);
        return false;
    }
    println!("{LABEL}: the default parcel's guard leaves a seeded row alone");
    true
}

/// Gives the swap's second database a third region whose `land` row already
/// exists, so the default parcel's `COUNT` guard is exercised at all, exactly as
/// [`mysql_default_parcel_guard`] does for MySQL. PostgreSQL's
/// `store_default_parcel_if_absent` opens with `SELECT COUNT(*) FROM land WHERE
/// "RegionUUID" = $1` and runs `RemoveLandObject`'s two deletes only under it,
/// and both deletes key on the offered parcel's own id, so a dropped guard
/// leaves the decoy standing and inserts the real parcel beside it: two `land`
/// rows for region C, which is what the swap's `land_rows != Some(1)` check
/// catches, and not one row carrying a different parcel.
async fn postgres_default_parcel_guard(rust_url_b: &str) -> Result<(), String> {
    let pool = open_pg_swap_pool(rust_url_b).await?;
    let region_c = swap_uuid(SWAP_REGION_C)?;
    let owner = swap_uuid(SWAP_OWNER)?;
    let decoy = DefaultParcel {
        id: swap_uuid(SWAP_PARCEL_DECOY)?,
        owner,
        claim_date: SWAP_CLAIM,
        local_id: 1,
    };
    let parcel = DefaultParcel {
        id: swap_uuid(SWAP_PARCEL)?,
        owner,
        claim_date: SWAP_CLAIM,
        local_id: 1,
    };
    store_default_parcel_if_absent(&pool, region_c, &decoy)
        .await
        .map_err(|error| error.to_string())?;
    store_default_parcel_if_absent(&pool, region_c, &parcel)
        .await
        .map_err(|error| error.to_string())?;
    pool.close().await;
    Ok(())
}

/// Loads region A through the public load path and writes region B through
/// Ferroan's writers in the swap's second database, twice, then the default
/// parcel twice. Returns the loaded root's id for the removal step.
async fn postgres_rewrite(rust_url: &str, rust_url_b: &str) -> Result<Uuid, String> {
    let region_a = swap_uuid(SWAP_REGION_A)?;
    let region_b = swap_uuid(SWAP_REGION_B)?;
    let groups = open_objects(rust_url, region_a, ObjectStoreKind::Postgres)
        .await
        .map_err(|error| error.to_string())?;
    if groups.len() != 1 {
        return Err(format!(
            "region A loaded {} groups, expected one",
            groups.len()
        ));
    }
    let root = groups
        .first()
        .and_then(|group| group.parts.first())
        .map(|part| part.uuid)
        .ok_or_else(|| "region A's linkset has no root".to_owned())?;
    let pool = open_pg_swap_pool(rust_url_b).await?;
    save_groups(&pool, region_b, &groups)
        .await
        .map_err(|error| error.to_string())?;
    // The second store is the one whose `UPDATE` arm fires: the first left the
    // rows, so `UPDATE prims` and `UPDATE primshapes` each take their 90 and 28
    // assignments against a row that exists, and `StorePrimInventory`'s delete
    // runs with a non-empty item-id array.
    save_groups(&pool, region_b, &groups)
        .await
        .map_err(|error| error.to_string())?;
    let parcel = DefaultParcel {
        id: swap_uuid(SWAP_PARCEL)?,
        owner: swap_uuid(SWAP_OWNER)?,
        claim_date: SWAP_CLAIM,
        local_id: 1,
    };
    store_default_parcel_if_absent(&pool, region_b, &parcel)
        .await
        .map_err(|error| error.to_string())?;
    store_default_parcel_if_absent(&pool, region_b, &parcel)
        .await
        .map_err(|error| error.to_string())?;
    pool.close().await;
    Ok(root)
}

async fn postgres_remove(rust_url: &str, root: Uuid) -> Result<(), String> {
    let pool = open_pg_swap_pool(rust_url).await?;
    remove_group(&pool, swap_uuid(SWAP_REGION_B)?, root)
        .await
        .map_err(|error| error.to_string())?;
    pool.close().await;
    Ok(())
}

async fn open_pg_swap_pool(rust_url: &str) -> Result<Pool, String> {
    Pool::open(Backend::Postgres, rust_url, &["RegionStore"])
        .await
        .map_err(|error| error.to_string())
}

fn mysql_urls(port: u16) -> (String, String) {
    mysql_urls_in(port, "ferroan")
}

/// The same container's two connection strings for one database name. The
/// swap's region B writes `ferroan_b`: the schema keys `prims`, `primshapes`
/// and `land` on the object UUID alone and carries no region in the key, so
/// one database cannot hold two regions of the fixture ids without the
/// second write replacing the first's rows.
fn mysql_urls_in(port: u16, database: &str) -> (String, String) {
    let csharp = format!(
        "Server=127.0.0.1;Port={port};Database={database};User ID=ferroan;Password=ferroan;SslMode=None;Pooling=false"
    );
    let rust = format!(
        "Server=127.0.0.1;Port={port};Database={database};User ID=ferroan;Password=ferroan;SslMode=None"
    );
    (csharp, rust)
}

/// Creates the swap's second database on the running container. The image
/// creates only `ferroan`, and the `ferroan` user needs the grant to reach
/// the new one; root over the container's own socket is the credential the
/// readiness ping already uses.
fn create_swap_database(name: &str) -> Result<(), String> {
    let sql = "CREATE DATABASE IF NOT EXISTS ferroan_b; GRANT ALL PRIVILEGES ON ferroan_b.* TO 'ferroan'@'%';";
    let status = Command::new("docker")
        .args([
            "exec",
            name,
            "mysql",
            "--user=root",
            "--password=ferroan",
            "--execute",
            sql,
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|error| format!("could not run docker: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "could not create the swap database (docker exec exited with {status})"
        ))
    }
}

fn mysql_cross(root: &Path, dll: &Path, pin: &str, ports: &RegionstoreRun) -> ExitCode {
    let (csharp, rust_url) = mysql_urls(ports.mysql_port);
    let (csharp_b, rust_url_b) = mysql_urls_in(ports.mysql_port, "ferroan_b");
    if run_oracle(dll, "mysql-seed", &["mysql-seed", &csharp]).is_none() {
        return ExitCode::FAILURE;
    }
    let fresh = match run_oracle(dll, "mysql-load", &["mysql-load", &csharp, REGION, pin]) {
        Some(text) => text,
        None => return ExitCode::FAILURE,
    };
    let dump = root.join(MYSQL_DUMP);
    let committed = match fs::read_to_string(&dump) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("{LABEL}: could not read {}: {error}", dump.display());
            return ExitCode::FAILURE;
        }
    };
    if fresh != committed {
        eprintln!("{LABEL}: MySQL oracle dump differs from {}", MYSQL_DUMP);
        keep_fresh(root, "objects-mysql.fresh.json", &fresh);
        return ExitCode::FAILURE;
    }
    println!("{LABEL}: MySQL oracle dump matches {MYSQL_DUMP}");
    if !mysql_object_swap(
        root,
        dll,
        &csharp,
        &rust_url,
        &csharp_b,
        &rust_url_b,
        pin,
        &ports.mysql_name,
    ) {
        return ExitCode::FAILURE;
    }
    if !cross_parcels(
        root,
        dll,
        pin,
        ObjectStoreKind::Mysql,
        &csharp,
        &rust_url,
        &csharp_b,
        &rust_url_b,
    ) {
        return ExitCode::FAILURE;
    }
    if mysql_tests(root, dll, &rust_url, &csharp) {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// The Q224 parcel leg inside [`cross`]. This is the first time the pin's MySQL
/// and PostgreSQL land statements run at all: `persist_mysql.rs` and
/// `persist_pgsql.rs` each name `cargo xtask regionstore cross` as the guard for
/// their bind-to-column pairing, and until now no `land` or `landaccesslist`
/// statement of either arm reached it.
#[allow(clippy::too_many_arguments)]
fn cross_parcels(
    root: &Path,
    dll: &Path,
    pin: &str,
    kind: ObjectStoreKind,
    ado: &str,
    source: &str,
    ado_b: &str,
    rust_url_b: &str,
) -> bool {
    let result = match kind {
        ObjectStoreKind::Mysql => mysql_parcel_leg(
            root,
            dll,
            pin,
            ParcelMode::Verify,
            ado,
            source,
            ado_b,
            rust_url_b,
        ),
        ObjectStoreKind::Postgres => postgres_parcel_leg(
            root,
            dll,
            pin,
            ParcelMode::Verify,
            ado,
            source,
            ado_b,
            rust_url_b,
        ),
        // SQLite needs no container, so `cross` does not run it; the leg is
        // `parcels-verify`'s and `parcels-sqlite`'s.
        ObjectStoreKind::Sqlite => return true,
    };
    if let Err(error) = result {
        eprintln!("{LABEL}: {error}");
        return false;
    }
    true
}

/// The Q75 swap (P2.9b), in the shape Q74's persist swap gave SQLite: the
/// pin writes its own fixture region through `StoreObject`,
/// `StorePrimInventory` and `StoreLandObject`; Ferroan loads that region and
/// writes a second one through `save_groups` and
/// `store_default_parcel_if_absent`. Four observations must agree: the pin's
/// raw cells against the committed fixture, Ferroan's raw cells against the
/// pin's (region text normalized), the pin's own load of both regions, and
/// both removals. Region B lives in its own database on the same container:
/// the schema keys `prims`, `primshapes` and `land` on the object UUID alone,
/// so two regions of the fixture ids in one database would leave the second
/// write's rows standing for the first, and each removal would delete the
/// other side's.
#[allow(clippy::too_many_arguments)]
fn mysql_object_swap(
    root: &Path,
    dll: &Path,
    ado: &str,
    rust_url: &str,
    ado_b: &str,
    rust_url_b: &str,
    pin: &str,
    container: &str,
) -> bool {
    if let Err(error) = create_swap_database(container) {
        eprintln!("{LABEL}: {error}");
        return false;
    }
    if run_oracle(dll, "mysql-schema", &["mysql-schema", ado_b]).is_none() {
        return false;
    }
    if run_oracle(
        dll,
        "mysql-object-store",
        &["mysql-object-store", ado, SWAP_REGION_A],
    )
    .is_none()
    {
        return false;
    }
    let dump_a = match run_oracle(
        dll,
        "mysql-raw-dump",
        &["mysql-raw-dump", ado, SWAP_REGION_A, pin],
    ) {
        Some(text) => text,
        None => return false,
    };
    let committed = match fs::read_to_string(root.join(OBJECT_WRITES_DUMP)) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("{LABEL}: could not read {OBJECT_WRITES_DUMP}: {error}");
            return false;
        }
    };
    if dump_a != committed {
        eprintln!("{LABEL}: MySQL object dump differs from {OBJECT_WRITES_DUMP}");
        keep_fresh(root, "object-writes-mysql.fresh.txt", &dump_a);
        return false;
    }
    println!("{LABEL}: the pin's object cells match {OBJECT_WRITES_DUMP}");
    let load_a = match run_oracle(dll, "mysql-load", &["mysql-load", ado, SWAP_REGION_A, pin]) {
        Some(text) => text,
        None => return false,
    };
    let root_part = match block_on(mysql_rewrite(rust_url, rust_url_b)) {
        Ok(uuid) => uuid,
        Err(error) => {
            eprintln!("{LABEL}: Ferroan's MySQL rewrite failed: {error}");
            return false;
        }
    };
    let dump_b = match run_oracle(
        dll,
        "mysql-raw-dump",
        &["mysql-raw-dump", ado_b, SWAP_REGION_B, pin],
    ) {
        Some(text) => text,
        None => return false,
    };
    if dump_b.replace(SWAP_REGION_B, SWAP_REGION_A) != dump_a {
        eprintln!("{LABEL}: Ferroan's MySQL cells differ from the pin's");
        keep_fresh(root, "object-writes-mysql-ferroan.fresh.txt", &dump_b);
        return false;
    }
    println!("{LABEL}: Ferroan's writes leave the pin's cells");
    let load_b = match run_oracle(
        dll,
        "mysql-load",
        &["mysql-load", ado_b, SWAP_REGION_B, pin],
    ) {
        Some(text) => text,
        None => return false,
    };
    if load_b.replace(SWAP_REGION_B, SWAP_REGION_A) != load_a {
        eprintln!("{LABEL}: the pin reads what Ferroan wrote differently than what it wrote");
        keep_fresh(root, "object-writes-mysql-load-ferroan.fresh.json", &load_b);
        return false;
    }
    println!("{LABEL}: the pin reads what Ferroan wrote as it reads what it wrote");
    if run_oracle(
        dll,
        "mysql-object-remove",
        &["mysql-object-remove", ado, SWAP_REGION_A],
    )
    .is_none()
    {
        return false;
    }
    if let Err(error) = block_on(mysql_remove(rust_url_b, root_part)) {
        eprintln!("{LABEL}: Ferroan's MySQL removal failed: {error}");
        return false;
    }
    let removed_a = match run_oracle(
        dll,
        "mysql-raw-dump",
        &["mysql-raw-dump", ado, SWAP_REGION_A, pin],
    ) {
        Some(text) => text,
        None => return false,
    };
    let removed_b = match run_oracle(
        dll,
        "mysql-raw-dump",
        &["mysql-raw-dump", ado_b, SWAP_REGION_B, pin],
    ) {
        Some(text) => text,
        None => return false,
    };
    if removed_b.replace(SWAP_REGION_B, SWAP_REGION_A) != removed_a {
        eprintln!("{LABEL}: the two removals leave different regions behind");
        keep_fresh(
            root,
            "object-writes-mysql-removed-ferroan.fresh.txt",
            &removed_b,
        );
        return false;
    }
    println!("{LABEL}: both removals leave the same region behind");
    if let Err(error) = block_on(mysql_default_parcel_guard(rust_url_b)) {
        eprintln!("{LABEL}: the default parcel's guard write failed: {error}");
        return false;
    }
    let guarded = match run_oracle(
        dll,
        "mysql-raw-dump",
        &["mysql-raw-dump", ado_b, SWAP_REGION_C, pin],
    ) {
        Some(text) => text,
        None => return false,
    };
    let land_rows = dump_row_count(&guarded, "land");
    if land_rows != Some(1) || !guarded.contains(SWAP_PARCEL_DECOY) {
        eprintln!(
            "{LABEL}: the default parcel's guard did not leave the seeded row alone ({} land row(s) for region C)",
            land_rows.map_or_else(|| "none readable".to_owned(), |n| n.to_string())
        );
        keep_fresh(root, "object-writes-mysql-guard.fresh.txt", &guarded);
        return false;
    }
    println!("{LABEL}: the default parcel's guard leaves a seeded row alone");
    true
}

/// Gives the swap's second database a third region whose `land` row already
/// exists, so the default parcel's `COUNT` guard is exercised at all: the
/// swap's own two calls run on a freshly migrated database, where the count is
/// zero either way and an implementation that dropped `if count == 0` would
/// write the same cells over the same UUID and leave the same dump. Ferroan's
/// writer seeds region C with a decoy parcel first, then the swap's real
/// default parcel is offered to that same region; `land` is keyed on the parcel
/// UUID alone and the two differ in it, so a dropped guard inserts a second row
/// instead of skipping.
async fn mysql_default_parcel_guard(rust_url_b: &str) -> Result<(), String> {
    let pool = open_swap_pool(rust_url_b).await?;
    let region_c = swap_uuid(SWAP_REGION_C)?;
    let owner = swap_uuid(SWAP_OWNER)?;
    let decoy = DefaultParcel {
        id: swap_uuid(SWAP_PARCEL_DECOY)?,
        owner,
        claim_date: SWAP_CLAIM,
        local_id: 1,
    };
    let parcel = DefaultParcel {
        id: swap_uuid(SWAP_PARCEL)?,
        owner,
        claim_date: SWAP_CLAIM,
        local_id: 1,
    };
    store_default_parcel_if_absent(&pool, region_c, &decoy)
        .await
        .map_err(|error| error.to_string())?;
    store_default_parcel_if_absent(&pool, region_c, &parcel)
        .await
        .map_err(|error| error.to_string())?;
    pool.close().await;
    Ok(())
}

/// The `# <table> rows: N` count the oracle's raw dump prints above each
/// table's rows.
fn dump_row_count(dump: &str, table: &str) -> Option<usize> {
    let prefix = format!("# {table} rows:");
    let line = dump.lines().find(|line| line.starts_with(&prefix))?;
    line.get(prefix.len()..)
        .and_then(|rest| rest.trim().parse::<usize>().ok())
}

/// Loads region A through the public load path and writes region B through
/// Ferroan's writers in the swap's second database, the default parcel twice.
/// The dump then shows region B ending with one `land` row: that is the end
/// state and not proof of the `COUNT` guard, since an unconditional `REPLACE`
/// on the same parcel UUID would leave the same cells. Returns the loaded
/// root's id for the removal step.
async fn mysql_rewrite(rust_url: &str, rust_url_b: &str) -> Result<Uuid, String> {
    let region_a = swap_uuid(SWAP_REGION_A)?;
    let region_b = swap_uuid(SWAP_REGION_B)?;
    let groups = open_objects(rust_url, region_a, ObjectStoreKind::Mysql)
        .await
        .map_err(|error| error.to_string())?;
    if groups.len() != 1 {
        return Err(format!(
            "region A loaded {} groups, expected one",
            groups.len()
        ));
    }
    let root = groups
        .first()
        .and_then(|group| group.parts.first())
        .map(|part| part.uuid)
        .ok_or_else(|| "region A's linkset has no root".to_owned())?;
    let pool = open_swap_pool(rust_url_b).await?;
    save_groups(&pool, region_b, &groups)
        .await
        .map_err(|error| error.to_string())?;
    let parcel = DefaultParcel {
        id: swap_uuid(SWAP_PARCEL)?,
        owner: swap_uuid(SWAP_OWNER)?,
        claim_date: SWAP_CLAIM,
        local_id: 1,
    };
    store_default_parcel_if_absent(&pool, region_b, &parcel)
        .await
        .map_err(|error| error.to_string())?;
    store_default_parcel_if_absent(&pool, region_b, &parcel)
        .await
        .map_err(|error| error.to_string())?;
    pool.close().await;
    Ok(root)
}

async fn mysql_remove(rust_url: &str, root: Uuid) -> Result<(), String> {
    let pool = open_swap_pool(rust_url).await?;
    remove_group(&pool, swap_uuid(SWAP_REGION_B)?, root)
        .await
        .map_err(|error| error.to_string())?;
    pool.close().await;
    Ok(())
}

async fn open_swap_pool(rust_url: &str) -> Result<Pool, String> {
    Pool::open(Backend::Mysql, rust_url, &["RegionStore"])
        .await
        .map_err(|error| error.to_string())
}

fn swap_uuid(text: &str) -> Result<Uuid, String> {
    Uuid::parse_str(text).map_err(|error| format!("uuid {text}: {error}"))
}

fn block_on<T>(future: impl std::future::Future<Output = Result<T, String>>) -> Result<T, String> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?
        .block_on(future)
}

// ---------------------------------------------------------------------------
// Q224 (P2.0e4.w1): the parcel leg.
//
// The Q75/Q75b swap's `SwapParcelLand` writes one default whole-region parcel
// and no access rows, so this row's evidence — a non-default parcel with an
// access list, and a parcel stored and then removed — needs legs of its own.
// They are in `tools/regionstore-oracle/ParcelLegs.cs` and driven from here.
//
// The shape is the swap's. The pin writes two parcels into its region; Ferroan
// loads those two rows through `ParcelMap` and writes the same two parcels into
// a second region, then removes the second one there; the pin removes its own;
// and the two raw dumps and the two loads must agree, the Ferroan side with its
// region text normalised. Loading rather than re-stating the parcels is the
// point: a literal on both sides would compare two copies of the same constant,
// while a load compares Ferroan's reader with the pin's writer.
//
// The three backends do not do the same thing with a removal, and the fixture
// records each one. MySQL's `RemoveLandObject` (759-777) deletes the `land` row
// and nothing else, so the removed parcel's access rows stand as orphans there;
// SQLite (1029-1067) and PostgreSQL (869-887) delete both. Every backend's
// `LoadLandObjects` reads access rows only for a parcel that is there, so the
// loads agree across the three and the dumps do not.
// ---------------------------------------------------------------------------

/// The region the pin writes, mirrored from `ParcelLegs.PinRegion`.
const PARCEL_REGION: &str = "eeeeeeee-eeee-eeee-eeee-eeeeeeee0771";
/// The region Ferroan writes, in the swap's second database.
const PARCEL_REGION_B: &str = "eeeeeeee-eeee-eeee-eeee-eeeeeeee0772";
/// The non-default parcel with the access list.
const PARCEL_CUT: &str = "eeeeeeee-eeee-eeee-eeee-eeeeeeee0224";
/// The parcel stored and then removed.
const PARCEL_REMOVED: &str = "eeeeeeee-eeee-eeee-eeee-eeeeeeee0225";
/// The parcel's owner, and the estate `open_stored_parcels` is asked for.
const PARCEL_OWNER: &str = "eeeeeeee-eeee-eeee-eeee-eeeeeeee022a";

const PARCEL_SQLITE_DUMP: &str = "fixtures/regionstore/parcels-sqlite.txt";
const PARCEL_SQLITE_LOAD: &str = "fixtures/regionstore/parcels-sqlite.json";
const PARCEL_MYSQL_DUMP: &str = "fixtures/regionstore/parcels-mysql.txt";
const PARCEL_MYSQL_LOAD: &str = "fixtures/regionstore/parcels-mysql.json";
const PARCEL_POSTGRES_DUMP: &str = "fixtures/regionstore/parcels-postgres.txt";
const PARCEL_POSTGRES_LOAD: &str = "fixtures/regionstore/parcels-postgres.json";

/// Whether a leg writes its two fixture files or only compares them.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ParcelMode {
    /// `cargo xtask regionstore parcels-sqlite`, `parcels-mysql`, `parcels-postgres`.
    Write,
    /// `parcels-verify` and `cross`: compare, and replace nothing.
    Verify,
}

/// Writes the Q224 SQLite parcel fixture: the pin's raw cells and its own load
/// of a store its `StoreLandObject` and `RemoveLandObject` wrote, and Ferroan's
/// store read back by the pin. Then runs
/// `regionstore_parcels_sqlite_store_and_removal`, which reads the pin's store
/// through Ferroan's own loader — the other direction.
pub fn parcels_sqlite() -> ExitCode {
    parcel_command(ParcelMode::Write)
}

/// Checks the Q224 SQLite parcel fixture against a fresh pinned run.
pub fn parcels_sqlite_verify() -> ExitCode {
    parcel_command(ParcelMode::Verify)
}

fn parcel_command(mode: ParcelMode) -> ExitCode {
    let root = crate::repo_root();
    let dll = match build_oracle() {
        Ok(path) => path,
        Err(code) => return code,
    };
    let pin = match revision_in_use(&root) {
        Ok(pin) => pin,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return ExitCode::FAILURE;
        }
    };
    let result = (|| -> Result<(), String> {
        sqlite_parcel_leg(&root, &dll, &pin, mode)?;
        Ok(())
    })();
    if let Err(error) = result {
        eprintln!("{LABEL}: {error}");
        return ExitCode::FAILURE;
    }
    if mode == ParcelMode::Write
        && !cargo_test_named(
            "regionstore_parcels_sqlite_store_and_removal",
            &[(
                "FERROAN_PARCEL_SQLITE_DB",
                root.join(".scratch/regionstore-oracle/parcels-sqlite-pin.db")
                    .to_string_lossy()
                    .as_ref(),
            )],
        )
    {
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

/// The Q224 MySQL parcel leg on its own container: writes
/// [parcels-mysql.txt](../../../fixtures/regionstore/parcels-mysql.txt) and
/// [parcels-mysql.json](../../../fixtures/regionstore/parcels-mysql.json).
/// `cross` and `parcels-verify` re-run it and compare.
pub fn parcels_mysql() -> ExitCode {
    let root = crate::repo_root();
    let dll = match build_oracle() {
        Ok(path) => path,
        Err(code) => return code,
    };
    let pin = match revision_in_use(&root) {
        Ok(pin) => pin,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return ExitCode::FAILURE;
        }
    };
    let ports = regionstore_run();
    let mysql = match start_mysql(&ports) {
        Ok(container) => container,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return ExitCode::FAILURE;
        }
    };
    let code = {
        let (ado, source) = mysql_urls(ports.mysql_port);
        let (ado_b, rust_url_b) = mysql_urls_in(ports.mysql_port, "ferroan_b");
        let result = (|| -> Result<(), String> {
            create_swap_database(&ports.mysql_name)?;
            // `Initialise` migrates the database the oracle connects to, and
            // every oracle call the leg makes names `ado`, so the second
            // database Ferroan writes is migrated here and nowhere else. `cross`
            // has already run it through the object swap's own preparation.
            if run_oracle(&dll, "mysql-schema", &["mysql-schema", &ado_b]).is_none() {
                return Err("the parcel database did not migrate".to_owned());
            }
            mysql_parcel_leg(
                &root,
                &dll,
                &pin,
                ParcelMode::Write,
                &ado,
                &source,
                &ado_b,
                &rust_url_b,
            )?;
            Ok(())
        })();
        match result {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("{LABEL}: {error}");
                ExitCode::FAILURE
            }
        }
    };
    drop(mysql);
    code
}

/// The Q224 PostgreSQL parcel leg on its own container, the sibling of
/// [`parcels_mysql`].
pub fn parcels_postgres() -> ExitCode {
    let root = crate::repo_root();
    let dll = match build_oracle() {
        Ok(path) => path,
        Err(code) => return code,
    };
    let pin = match revision_in_use(&root) {
        Ok(pin) => pin,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return ExitCode::FAILURE;
        }
    };
    let ports = regionstore_run();
    let postgres = match start_postgres(&ports) {
        Ok(container) => container,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return ExitCode::FAILURE;
        }
    };
    let code = {
        let (ado, source) = postgres_urls(ports.postgres_port);
        let (ado_b, rust_url_b) = postgres_urls_in(ports.postgres_port, "ferroan_b");
        let result = (|| -> Result<(), String> {
            create_swap_database_postgres(&ports.postgres_name)?;
            // `postgres-seed` is the only command that runs the pin's PostgreSQL
            // migrations, and it migrates the database it is pointed at. It also
            // seeds region `11111111…`'s rows into it, which every comparison
            // below filters out: the dumps take the parcel leg's region and the
            // two parcels it names.
            if run_oracle(&dll, "postgres-seed", &["postgres-seed", &ado_b]).is_none() {
                return Err("the parcel database did not migrate".to_owned());
            }
            postgres_parcel_leg(
                &root,
                &dll,
                &pin,
                ParcelMode::Write,
                &ado,
                &source,
                &ado_b,
                &rust_url_b,
            )?;
            Ok(())
        })();
        match result {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("{LABEL}: {error}");
                ExitCode::FAILURE
            }
        }
    };
    drop(postgres);
    code
}

/// Checks all three Q224 parcel fixtures against fresh pinned runs. The two
/// server fixtures need their containers, so this starts them; the SQLite leg
/// needs none.
pub fn parcels_verify() -> ExitCode {
    let root = crate::repo_root();
    let dll = match build_oracle() {
        Ok(path) => path,
        Err(code) => return code,
    };
    let pin = match revision_in_use(&root) {
        Ok(pin) => pin,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return ExitCode::FAILURE;
        }
    };
    if let Err(error) = sqlite_parcel_leg(&root, &dll, &pin, ParcelMode::Verify) {
        eprintln!("{LABEL}: {error}");
        return ExitCode::FAILURE;
    }
    let ports = regionstore_run();
    let mysql = match start_mysql(&ports) {
        Ok(container) => container,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return ExitCode::FAILURE;
        }
    };
    let mysql_code = {
        let (ado, source) = mysql_urls(ports.mysql_port);
        let (ado_b, rust_url_b) = mysql_urls_in(ports.mysql_port, "ferroan_b");
        let result = (|| -> Result<(), String> {
            create_swap_database(&ports.mysql_name)?;
            // `Initialise` migrates the database the oracle connects to, and
            // every oracle call the leg makes names `ado`, so the second
            // database Ferroan writes is migrated here and nowhere else. `cross`
            // has already run it through the object swap's own preparation.
            if run_oracle(&dll, "mysql-schema", &["mysql-schema", &ado_b]).is_none() {
                return Err("the parcel database did not migrate".to_owned());
            }
            mysql_parcel_leg(
                &root,
                &dll,
                &pin,
                ParcelMode::Verify,
                &ado,
                &source,
                &ado_b,
                &rust_url_b,
            )?;
            Ok(())
        })();
        if let Err(error) = result {
            eprintln!("{LABEL}: {error}");
            ExitCode::FAILURE
        } else {
            ExitCode::SUCCESS
        }
    };
    drop(mysql);
    if mysql_code != ExitCode::SUCCESS {
        return mysql_code;
    }
    let postgres = match start_postgres(&ports) {
        Ok(container) => container,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return ExitCode::FAILURE;
        }
    };
    let code = {
        let (ado, source) = postgres_urls(ports.postgres_port);
        let (ado_b, rust_url_b) = postgres_urls_in(ports.postgres_port, "ferroan_b");
        let result = (|| -> Result<(), String> {
            create_swap_database_postgres(&ports.postgres_name)?;
            // `postgres-seed` is the only command that runs the pin's PostgreSQL
            // migrations, and it migrates the database it is pointed at. It also
            // seeds region `11111111…`'s rows into it, which every comparison
            // below filters out: the dumps take the parcel leg's region and the
            // two parcels it names.
            if run_oracle(&dll, "postgres-seed", &["postgres-seed", &ado_b]).is_none() {
                return Err("the parcel database did not migrate".to_owned());
            }
            postgres_parcel_leg(
                &root,
                &dll,
                &pin,
                ParcelMode::Verify,
                &ado,
                &source,
                &ado_b,
                &rust_url_b,
            )?;
            Ok(())
        })();
        match result {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("{LABEL}: {error}");
                ExitCode::FAILURE
            }
        }
    };
    drop(postgres);
    code
}

/// Runs the Q224 leg against one SQLite file pair and finishes it with the
/// shared comparison.
fn sqlite_parcel_leg(root: &Path, dll: &Path, pin: &str, mode: ParcelMode) -> Result<(), String> {
    let dir = root.join(".scratch/regionstore-oracle");
    fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    let pin_db = dir.join("parcels-sqlite-pin.db");
    let ferro_db = dir.join("parcels-sqlite-ferroan.db");
    for path in [&pin_db, &ferro_db] {
        let _ = fs::remove_file(path);
        fs::copy(root.join(FIXTURE), path)
            .map_err(|error| format!("could not copy {FIXTURE}: {error}"))?;
    }
    let pin_db = pin_db.to_string_lossy().into_owned();
    let ferro_db = ferro_db.to_string_lossy().into_owned();
    let note = run(
        dll,
        "parcel-store",
        &["parcel-store", &pin_db, PARCEL_REGION],
    )?;
    let source = sqlite_url(&pin_db);
    let target = sqlite_url(&ferro_db);
    block_on(parcel_rewrite(ObjectStoreKind::Sqlite, &source, &target))?;
    run(
        dll,
        "parcel-remove",
        &["parcel-remove", &pin_db, PARCEL_REMOVED],
    )?;
    let dump_a = run(
        dll,
        "parcel-dump",
        &["parcel-dump", &pin_db, PARCEL_REGION, pin],
    )?;
    let load_a = run(
        dll,
        "parcel-load",
        &["parcel-load", &pin_db, PARCEL_REGION, pin],
    )?;
    let dump_b = run(
        dll,
        "parcel-dump",
        &["parcel-dump", &ferro_db, PARCEL_REGION_B, pin],
    )?;
    let load_b = run(
        dll,
        "parcel-load",
        &["parcel-load", &ferro_db, PARCEL_REGION_B, pin],
    )?;
    if !parcel_finish(
        root,
        &ParcelFiles {
            dump: PARCEL_SQLITE_DUMP,
            load: PARCEL_SQLITE_LOAD,
            mode,
            label: "sqlite parcels",
        },
        &note,
        &dump_a,
        &load_a,
        &dump_b.replace(PARCEL_REGION_B, PARCEL_REGION),
        &load_b.replace(PARCEL_REGION_B, PARCEL_REGION),
    ) {
        return Err("the SQLite parcel leg did not finish".to_owned());
    }
    Ok(())
}

/// The same leg through `MySQLSimulationData` and `PGSQLSimulationData`.
#[allow(clippy::too_many_arguments)]
fn mysql_parcel_leg(
    root: &Path,
    dll: &Path,
    pin: &str,
    mode: ParcelMode,
    ado: &str,
    source: &str,
    ado_b: &str,
    rust_url_b: &str,
) -> Result<(), String> {
    let note = run(
        dll,
        "mysql-parcel-store",
        &["mysql-parcel-store", ado, PARCEL_REGION],
    )?;
    block_on(parcel_rewrite(ObjectStoreKind::Mysql, source, rust_url_b))?;
    run(
        dll,
        "mysql-parcel-remove",
        &["mysql-parcel-remove", ado, PARCEL_REMOVED],
    )?;
    let dump_a = run(
        dll,
        "mysql-parcel-dump",
        &["mysql-parcel-dump", ado, PARCEL_REGION, pin],
    )?;
    let load_a = run(
        dll,
        "mysql-parcel-load",
        &["mysql-parcel-load", ado, PARCEL_REGION, pin],
    )?;
    let dump_b = run(
        dll,
        "mysql-parcel-dump",
        &["mysql-parcel-dump", ado_b, PARCEL_REGION_B, pin],
    )?;
    let load_b = run(
        dll,
        "mysql-parcel-load",
        &["mysql-parcel-load", ado_b, PARCEL_REGION_B, pin],
    )?;
    if !parcel_finish(
        root,
        &ParcelFiles {
            dump: PARCEL_MYSQL_DUMP,
            load: PARCEL_MYSQL_LOAD,
            mode,
            label: "mysql parcels",
        },
        &note,
        &dump_a,
        &load_a,
        &dump_b.replace(PARCEL_REGION_B, PARCEL_REGION),
        &load_b.replace(PARCEL_REGION_B, PARCEL_REGION),
    ) {
        return Err("the MySQL parcel leg did not finish".to_owned());
    }
    Ok(())
}

/// The same leg through `PGSQLSimulationData`.
#[allow(clippy::too_many_arguments)]
fn postgres_parcel_leg(
    root: &Path,
    dll: &Path,
    pin: &str,
    mode: ParcelMode,
    ado: &str,
    source: &str,
    ado_b: &str,
    rust_url_b: &str,
) -> Result<(), String> {
    let note = run(
        dll,
        "postgres-parcel-store",
        &["postgres-parcel-store", ado, PARCEL_REGION],
    )?;
    block_on(parcel_rewrite(
        ObjectStoreKind::Postgres,
        source,
        rust_url_b,
    ))?;
    run(
        dll,
        "postgres-parcel-remove",
        &["postgres-parcel-remove", ado, PARCEL_REMOVED],
    )?;
    let dump_a = run(
        dll,
        "postgres-parcel-dump",
        &["postgres-parcel-dump", ado, PARCEL_REGION, pin],
    )?;
    let load_a = run(
        dll,
        "postgres-parcel-load",
        &["postgres-parcel-load", ado, PARCEL_REGION, pin],
    )?;
    let dump_b = run(
        dll,
        "postgres-parcel-dump",
        &["postgres-parcel-dump", ado_b, PARCEL_REGION_B, pin],
    )?;
    let load_b = run(
        dll,
        "postgres-parcel-load",
        &["postgres-parcel-load", ado_b, PARCEL_REGION_B, pin],
    )?;
    if !parcel_finish(
        root,
        &ParcelFiles {
            dump: PARCEL_POSTGRES_DUMP,
            load: PARCEL_POSTGRES_LOAD,
            mode,
            label: "postgres parcels",
        },
        &note,
        &dump_a,
        &load_a,
        &dump_b.replace(PARCEL_REGION_B, PARCEL_REGION),
        &load_b.replace(PARCEL_REGION_B, PARCEL_REGION),
    ) {
        return Err("the PostgreSQL parcel leg did not finish".to_owned());
    }
    Ok(())
}

/// Ferroan's half: load the pin's two parcels out of `source` and write the same
/// two into `target`'s `PARCEL_REGION_B`, then remove the second there.
///
/// The load goes through [`ferroan_scene::parcels::open_stored_parcels`], the
/// same public path the region's startup uses, so what is compared is Ferroan's
/// reader against the pin's writer and not a literal against a literal.
/// `ParcelMap::insert` renumbers a stored parcel to its position in the vector
/// and recomputes its area from its bitmap, which is why the leg's two parcels
/// carry the ids and the 512 m2 area they do: both sides write the same two
/// values and the dump still has to agree cell for cell.
async fn parcel_rewrite(kind: ObjectStoreKind, source: &str, target: &str) -> Result<(), String> {
    let map = ferroan_scene::parcels::open_stored_parcels(
        Some(source),
        kind,
        swap_uuid(PARCEL_REGION)?,
        [256, 256],
        swap_uuid(PARCEL_OWNER)?,
    )
    .await
    .map_err(|error| format!("could not load the pin's parcels: {error}"))?;
    let cut = parcel_named(&map, PARCEL_CUT)?;
    let removed = parcel_named(&map, PARCEL_REMOVED)?;
    let cut_bitmap = map.stored_bitmap(cut.local_id).map(<[u8]>::to_vec);
    let removed_bitmap = map.stored_bitmap(removed.local_id).map(<[u8]>::to_vec);
    let pool = open_parcel_pool(kind, target).await?;
    let region = swap_uuid(PARCEL_REGION_B)?;
    let result = async {
        store_land_object(
            &pool,
            region,
            &StoredLand {
                parcel: cut,
                bitmap: cut_bitmap,
            },
        )
        .await
        .map_err(|error| format!("the cut parcel's store failed: {error}"))?;
        store_land_object(
            &pool,
            region,
            &StoredLand {
                parcel: removed.clone(),
                bitmap: removed_bitmap,
            },
        )
        .await
        .map_err(|error| format!("the removed parcel's store failed: {error}"))?;
        remove_land_object(&pool, removed.id)
            .await
            .map_err(|error| format!("the removal failed: {error}"))?;
        Ok(())
    }
    .await;
    pool.close().await;
    result
}

fn parcel_named(
    map: &ferroan_scene::parcels::ParcelMap,
    id: &str,
) -> Result<ferroan_scene::parcels::Parcel, String> {
    let wanted = swap_uuid(id)?;
    map.parcels()
        .iter()
        .find(|parcel| parcel.id == wanted)
        .cloned()
        .ok_or_else(|| format!("the pin's store holds no parcel {id}"))
}

async fn open_parcel_pool(kind: ObjectStoreKind, url: &str) -> Result<Pool, String> {
    let backend = match kind {
        ObjectStoreKind::Sqlite => Backend::Sqlite,
        ObjectStoreKind::Mysql => Backend::Mysql,
        ObjectStoreKind::Postgres => Backend::Postgres,
    };
    Pool::open(backend, url, &["RegionStore"])
        .await
        .map_err(|error| error.to_string())
}

/// The two committed files one leg owns, whether it writes them or only checks
/// them, and the name it goes by in the log. They travel together because every
/// leg has exactly one pair and each of the three says the same four things.
struct ParcelFiles {
    /// `fixtures/regionstore/parcels-<backend>.txt`: the pin's raw cells.
    dump: &'static str,
    /// `fixtures/regionstore/parcels-<backend>.json`: the pin's own load.
    load: &'static str,
    /// Write the pair, or compare a fresh run against what is committed.
    mode: ParcelMode,
    /// The leg's name in the log and in a failure message.
    label: &'static str,
}

/// The comparison every leg finishes with, and the write or check the mode asks
/// for. `dump_b` and `load_b` arrive with their region already normalised.
fn parcel_finish(
    root: &Path,
    files: &ParcelFiles,
    note: &str,
    dump_a: &str,
    load_a: &str,
    dump_b: &str,
    load_b: &str,
) -> bool {
    let label = files.label;
    if dump_b != dump_a {
        eprintln!("{LABEL}: {label}: Ferroan's cells differ from the pin's");
        keep_fresh(root, &format!("parcels-{label}-ferroan.fresh.txt"), dump_b);
        return false;
    }
    println!("{LABEL}: {label}: Ferroan's writes leave the pin's cells");
    if load_b != load_a {
        eprintln!(
            "{LABEL}: {label}: the pin reads what Ferroan wrote differently than what it wrote"
        );
        keep_fresh(
            root,
            &format!("parcels-{label}-ferroan-load.fresh.json"),
            load_b,
        );
        return false;
    }
    println!("{LABEL}: {label}: the pin reads what Ferroan wrote as it reads what it wrote");
    match files.mode {
        ParcelMode::Write => {
            for (path, text) in [
                (root.join(files.dump), format!("{note}{dump_a}")),
                (root.join(files.load), load_a.to_owned()),
            ] {
                if let Err(error) = fs::write(&path, text) {
                    eprintln!("{LABEL}: could not write {}: {error}", path.display());
                    return false;
                }
            }
            println!("{LABEL}: wrote {} and {}", files.dump, files.load);
            true
        }
        ParcelMode::Verify => {
            for (path, fresh, committed) in [
                (
                    root.join(files.dump),
                    format!("{note}{dump_a}"),
                    format!("parcels-{label} cells"),
                ),
                (
                    root.join(files.load),
                    load_a.to_owned(),
                    format!("parcels-{label} load"),
                ),
            ] {
                let want = path.display().to_string();
                let have = match fs::read_to_string(&path) {
                    Ok(text) => text,
                    Err(error) => {
                        eprintln!("{LABEL}: could not read {want}: {error}");
                        return false;
                    }
                };
                if have != fresh {
                    eprintln!("{LABEL}: {committed} differs from {want}");
                    keep_fresh(root, &format!("{want}.fresh"), &fresh);
                    return false;
                }
            }
            println!("{LABEL}: {label} matches {} and {}", files.dump, files.load);
            true
        }
    }
}

fn sqlite_url(path: &str) -> String {
    format!("Data Source={path};Version=3")
}

fn run(dll: &Path, label: &str, args: &[&str]) -> Result<String, String> {
    run_oracle(dll, label, args).ok_or_else(|| format!("{label} failed"))
}

/// Runs one `cargo test` filter with the given environment, for a leg whose
/// evidence a Rust test reads.
fn cargo_test_named(filter: &str, env: &[(&str, &str)]) -> bool {
    let mut command = Command::new("cargo");
    command.current_dir(crate::repo_root()).args([
        "test",
        "--locked",
        "-p",
        "ferroan-scene",
        "--lib",
        filter,
        "--",
        "--nocapture",
    ]);
    for (name, value) in env {
        command.env(name, value);
    }
    println!("$ cargo test -p ferroan-scene --lib {filter}");
    match command.status() {
        Ok(status) if status.success() => true,
        Ok(status) => {
            eprintln!("{LABEL}: {filter} exited with {status}");
            false
        }
        Err(error) => {
            eprintln!("{LABEL}: could not run cargo: {error}");
            false
        }
    }
}

/// `ado` is the C# connection string the terrain tests hand the oracle.
fn mysql_tests(root: &Path, dll: &Path, connection: &str, ado: &str) -> bool {
    let mut command = Command::new("cargo");
    command
        .current_dir(root)
        .env("FERROAN_REGIONSTORE", "1")
        .env("FERROAN_REGIONSTORE_ORACLE", dll)
        .env("FERROAN_REGIONSTORE_CROSS", "1")
        .env("FERROAN_REGIONSTORE_MYSQL", connection)
        .env("FERROAN_REGIONSTORE_MYSQL_ADO", ado)
        .args([
            "test",
            "-p",
            "ferroan-scene",
            "--lib",
            "regionstore_",
            "--",
            "--nocapture",
        ]);
    println!("$ cargo test -p ferroan-scene --lib regionstore_");
    match command.status() {
        Ok(status) if status.success() => true,
        Ok(status) => {
            eprintln!("{LABEL}: MySQL fixture tests exited with {status}");
            false
        }
        Err(error) => {
            eprintln!("{LABEL}: could not run cargo: {error}");
            false
        }
    }
}

fn run_oracle(dll: &Path, label: &str, args: &[&str]) -> Option<String> {
    println!("$ dotnet {} {label}", dll.display());
    let mut command = crate::dotnet_ci::command("dotnet");
    command.arg(dll).args(args);
    match command.output() {
        Ok(output) if output.status.success() => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            if !stderr.trim().is_empty() {
                eprint!("{stderr}");
            }
            Some(String::from_utf8_lossy(&output.stdout).into_owned())
        }
        Ok(output) => {
            eprintln!(
                "{LABEL}: {label} exited with {}\n{}",
                output.status,
                String::from_utf8_lossy(&output.stderr).trim()
            );
            None
        }
        Err(error) => {
            eprintln!("{LABEL}: could not run dotnet: {error}");
            None
        }
    }
}

fn dispatch(writing: bool) -> ExitCode {
    let root = crate::repo_root();
    let dll = match build_oracle() {
        Ok(path) => path,
        Err(code) => return code,
    };
    let pinned = match revision_in_use(&root) {
        Ok(pin) => pin,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return ExitCode::FAILURE;
        }
    };
    if writing {
        return write_fixture(&root, &dll, &pinned);
    }
    verify_fixture(&root, &dll)
}

fn build_oracle() -> Result<std::path::PathBuf, ExitCode> {
    let root = crate::repo_root();
    let source = match reference_root() {
        Ok(path) => path.join("OpenSim-Tranquillity"),
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return Err(ExitCode::FAILURE);
        }
    };
    let source_head = match git(&source, &["rev-parse", "HEAD"]) {
        Ok(head) => head,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return Err(ExitCode::FAILURE);
        }
    };
    let reference = match prepare(source.parent().unwrap_or(&source).to_path_buf()) {
        Ok(path) => path,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return Err(ExitCode::FAILURE);
        }
    };
    let pinned = match fs::read_to_string(root.join("docs/REFERENCES.md"))
        .map_err(|error| error.to_string())
        .and_then(|text| pinned_revision(&text))
    {
        Ok(pin) => pin,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return Err(ExitCode::FAILURE);
        }
    };
    let clone = reference.join("OpenSim-Tranquillity");
    if let Err(error) = detach_at_pin(&clone, &source, &pinned) {
        eprintln!("{LABEL}: {error}");
        return Err(ExitCode::FAILURE);
    }
    if let Err(error) = pinned_and_checked(&root, &reference) {
        eprintln!("{LABEL}: {error}");
        return Err(ExitCode::FAILURE);
    }
    let artifacts = root.join(ARTIFACTS);
    if let Err(error) = fs::create_dir_all(&artifacts) {
        eprintln!("{LABEL}: could not create {}: {error}", artifacts.display());
        return Err(ExitCode::FAILURE);
    }
    let project = root.join(PROJECT);
    if !dotnet(
        LABEL,
        &root,
        &reference,
        &artifacts,
        &project,
        "build",
        false,
        &[],
    ) {
        return Err(fail_if_dirty(LABEL, &reference));
    }
    if !checkout_is_clean(LABEL, &reference) {
        return Err(ExitCode::FAILURE);
    }
    if !source_unchanged(&source, &source_head) {
        return Err(ExitCode::FAILURE);
    }
    let dll = artifacts.join(DLL);
    if !dll.is_file() {
        eprintln!("{LABEL}: missing {}", dll.display());
        return Err(ExitCode::FAILURE);
    }
    Ok(dll)
}

/// The clone's `git rev-parse HEAD`, which is the revision a fixture records.
fn revision_in_use(root: &Path) -> Result<String, String> {
    let text =
        fs::read_to_string(root.join("docs/REFERENCES.md")).map_err(|error| error.to_string())?;
    let pinned = pinned_revision(&text)?;
    let clone = root.join(".scratch/oracle-sources/OpenSim-Tranquillity");
    crate::oracle_reference::require_head(&clone, "OpenSim-Tranquillity", &pinned)
}

fn detach_at_pin(clone: &Path, source: &Path, pin: &str) -> Result<(), String> {
    if git(clone, &["cat-file", "-e", &format!("{pin}^{{commit}}")]).is_err() {
        let remote = source.to_str().ok_or("reference path is not UTF-8")?;
        git(clone, &["fetch", remote, pin])?;
    }
    git(clone, &["checkout", "--detach", pin])?;
    Ok(())
}

fn source_unchanged(source: &Path, head: &str) -> bool {
    match git(source, &["rev-parse", "HEAD"]) {
        Ok(now) if now == head => {}
        Ok(now) => {
            eprintln!("{LABEL}: the reference checkout moved from {head} to {now}");
            return false;
        }
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return false;
        }
    }
    match git(source, &["status", "--porcelain"]) {
        Ok(status) if status.is_empty() => true,
        Ok(status) => {
            eprintln!("{LABEL}: the reference checkout is no longer clean:\n{status}");
            false
        }
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            false
        }
    }
}

fn write_fixture(root: &Path, dll: &Path, pin: &str) -> ExitCode {
    let db = root.join(FIXTURE);
    let dump = root.join(DUMP);
    if let Some(parent) = db.parent()
        && let Err(error) = fs::create_dir_all(parent)
    {
        eprintln!("{LABEL}: could not create {}: {error}", parent.display());
        return ExitCode::FAILURE;
    }
    if db.exists()
        && let Err(error) = fs::remove_file(&db)
    {
        eprintln!("{LABEL}: could not replace {}: {error}", db.display());
        return ExitCode::FAILURE;
    }
    let db_arg = db.display().to_string();
    if !oracle(dll, &["seed", &db_arg]) {
        return ExitCode::FAILURE;
    }
    let json = match oracle_stdout(dll, &["load", &db_arg, REGION, pin]) {
        Some(text) => text,
        None => return ExitCode::FAILURE,
    };
    if let Err(error) = fs::write(&dump, json) {
        eprintln!("{LABEL}: could not write {}: {error}", dump.display());
        return ExitCode::FAILURE;
    }
    println!("{LABEL}: wrote {} and {}", FIXTURE, DUMP);
    ExitCode::SUCCESS
}

/// The `.txt` names `directory` holds, sorted, `folder` naming it in a
/// refusal. Q796 split the one `cases.txt` into one file per group, so the
/// gate reads the folder rather than a name it would have to keep in step
/// with the oracle's groups.
fn group_file_names(directory: &Path, folder: &str) -> Result<Vec<String>, String> {
    let mut names = Vec::new();
    let entries =
        fs::read_dir(directory).map_err(|error| format!("could not read {folder}: {error}"))?;
    for entry in entries {
        let entry = entry.map_err(|error| format!("could not read a {folder} entry: {error}"))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry.path().extension().and_then(|ext| ext.to_str()) != Some("txt") {
            return Err(format!("{folder}/{name} is not a .txt file"));
        }
        names.push(name);
    }
    if names.is_empty() {
        return Err(format!("{folder} holds no group file"));
    }
    names.sort();
    Ok(names)
}

/// Pin the region-write fixture the reopen proofs read at runtime: the bytes
/// of every group file under `fixtures/region-write/cases/` must hash to the
/// digest of the same name under `fixtures/region-write/digests/`, the two
/// folders must pair one for one, and `revision.txt` must record the pin
/// `docs/REFERENCES.md` carries. Q796 replaced the single `cases.txt` and
/// `digest.txt` this used to read with one file and one digest per group, so
/// the pairing is checked across both folders: a group file with no digest, a
/// digest with no group file and the pre-Q796 single-file recording sitting
/// beside them are all refused, and the `flags` group the proofs read must be
/// present in both folders — a pair removed together would otherwise pair
/// cleanly with nothing to compare against. A mismatch means a stale,
/// hand-edited or another pin's fixture, and the proofs' viewer-side expected
/// values stop being the pin's recorded answer; the gate refuses it with a
/// printed reason instead of consuming it quietly.
fn pin_fixture(root: &Path) -> Result<(), ExitCode> {
    let fail = |reason: String| -> ExitCode {
        eprintln!("{LABEL}: {reason}");
        ExitCode::FAILURE
    };
    let fixture = root.join("fixtures/region-write");
    for stale in ["cases.txt", "digest.txt"] {
        if fixture.join(stale).exists() {
            return Err(fail(format!(
                "fixtures/region-write/{stale} is the pre-Q796 single-file recording; remove it and regenerate with `cargo xtask region-write generate`"
            )));
        }
    }
    let cases = fixture.join("cases");
    let digests = fixture.join("digests");
    let names = match group_file_names(&cases, "fixtures/region-write/cases") {
        Ok(names) => names,
        Err(error) => return Err(fail(error)),
    };
    let digest_names = match group_file_names(&digests, "fixtures/region-write/digests") {
        Ok(digest_names) => digest_names,
        Err(error) => return Err(fail(error)),
    };
    // The group these proofs read. The pairing below cannot catch it missing:
    // a group file and its digest removed *together* pair cleanly with
    // nothing left to compare them against, and the proofs would then die on
    // `flags_row`'s file-read panic after an oracle build instead of here,
    // with a printed reason. The gate therefore names the group it needs
    // rather than learning the whole set from the folders, which it cannot do
    // without committing the list of group names — the shared list Q796
    // removed. `cargo xtask region-write verify` is what catches a group
    // missing from both folders in general: it iterates the groups it
    // recomputed from the pin, so no committed list has to keep step.
    let proof = format!("{PROOF_GROUP}.txt");
    if !names.contains(&proof) || !digest_names.contains(&proof) {
        return Err(fail(format!(
            "fixtures/region-write does not carry the {PROOF_GROUP} group the reopen proofs read at runtime: cases/{proof} and digests/{proof} must both be there — regenerate with `cargo xtask region-write generate` at the pin"
        )));
    }
    if digest_names != names {
        return Err(fail(format!(
            "fixtures/region-write/cases and fixtures/region-write/digests do not pair one for one (cases: {}; digests: {})",
            names.join(", "),
            digest_names.join(", ")
        )));
    }
    for name in &names {
        let bytes = match fs::read(cases.join(name)) {
            Ok(bytes) => bytes,
            Err(error) => {
                return Err(fail(format!(
                    "could not read fixtures/region-write/cases/{name}: {error}"
                )));
            }
        };
        let expected = match fs::read_to_string(digests.join(name)) {
            Ok(text) => text.trim().to_owned(),
            Err(error) => {
                return Err(fail(format!(
                    "could not read fixtures/region-write/digests/{name}: {error}"
                )));
            }
        };
        let mut hasher = Sha256::new();
        hasher.update(&bytes);
        let actual: String = hasher
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        if actual != expected {
            return Err(fail(format!(
                "fixtures/region-write/cases/{name} does not match fixtures/region-write/digests/{name} ({actual} against {expected}); the proofs' viewer-side expected values are the pin's recording only while the file is the committed one — restore it, or regenerate it with `cargo xtask region-write generate` at the pin"
            )));
        }
    }
    let references = match fs::read_to_string(root.join("docs/REFERENCES.md")) {
        Ok(text) => text,
        Err(error) => return Err(fail(format!("could not read docs/REFERENCES.md: {error}"))),
    };
    let pinned = match pinned_revision(&references) {
        Ok(pin) => pin,
        Err(error) => {
            return Err(fail(format!(
                "could not read the pin from docs/REFERENCES.md: {error}"
            )));
        }
    };
    let recorded = match fs::read_to_string(root.join("fixtures/region-write/revision.txt")) {
        Ok(text) => text.trim().to_owned(),
        Err(error) => {
            return Err(fail(format!(
                "could not read fixtures/region-write/revision.txt: {error}"
            )));
        }
    };
    if recorded != pinned {
        return Err(fail(format!(
            "fixtures/region-write/revision.txt records {recorded}, not the pin {pinned} that docs/REFERENCES.md carries"
        )));
    }
    Ok(())
}

/// Q717 (P5.13g): the region-settings reopen proofs. Builds the region-store
/// oracle and runs the two `regionwrite_reopen` tests in `ferroan-region`
/// against it: a viewer region-info write whose row the pin's own loader
/// reopens, and a pin-written decoy row Ferroan reopens and its viewer sees.
/// The judge on the store side is the pin's `settings-read`/`settings-store`;
/// on the viewer side it is the region-write fixture's `flags` lines, the
/// pin's `HandleRegionInfoRequest` block for the same values.
///
/// The proof requires the harness's own lines for both tests and their
/// run sentinels, the way the D180 load proof does: both tests skip green
/// without the oracle environment, so a skip must not read as a pass.
///
/// The gate pins the viewer-side judge before it runs: the proofs read the
/// region-write fixture's `cases/flags.txt` lines at runtime, so the gate
/// checks every group file's bytes against the digest of its own name under
/// `fixtures/region-write/digests/` (Q796 split the recording one file per
/// group) and the recorded revision against the pin `docs/REFERENCES.md`
/// carries, and refuses a stale, hand-edited or another pin's fixture with a
/// printed reason — the way the store side asserts the dump's own pin before
/// a single cell is compared.
pub fn reopen() -> ExitCode {
    let root = crate::repo_root();
    if let Err(code) = pin_fixture(&root) {
        return code;
    }
    let dll = match build_oracle() {
        Ok(path) => path,
        Err(code) => return code,
    };
    let mut command = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    command
        .current_dir(root)
        .env("FERROAN_REGIONSTORE", "1")
        .env("FERROAN_REGIONSTORE_ORACLE", &dll)
        .args([
            "test",
            "-p",
            "ferroan-region",
            "--lib",
            "regionwrite_reopen",
            "--",
            "--nocapture",
        ]);
    println!("$ cargo test -p ferroan-region --lib regionwrite_reopen");
    match command.output() {
        Ok(output) => {
            let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
            if !output.status.success() {
                eprintln!("{LABEL}: the reopen proofs exited with {}", output.status);
                eprint!("{stdout}");
                eprint!("{}", String::from_utf8_lossy(&output.stderr));
                return ExitCode::FAILURE;
            }
            let proof_ran = stdout
                .contains("regionwrite_reopen_viewer_write_pin_reads_the_same_flags ... ")
                && stdout
                    .contains("regionwrite_reopen_pin_written_row_viewer_sees_the_same_flags ... ")
                && stdout.contains("regionwrite reopen: the viewer write ran")
                && stdout.contains("regionwrite reopen: the pin-written row ran")
                && stdout.contains("test result: ok. 2 passed");
            if proof_ran {
                print!("{stdout}");
                ExitCode::SUCCESS
            } else {
                eprintln!(
                    "{LABEL}: the reopen proofs did not run — their output lacks a test's own line, a run sentinel or the two-pass count:"
                );
                eprint!("{stdout}");
                eprint!("{}", String::from_utf8_lossy(&output.stderr));
                ExitCode::FAILURE
            }
        }
        Err(error) => {
            eprintln!("{LABEL}: could not run cargo: {error}");
            ExitCode::FAILURE
        }
    }
}

fn verify_fixture(root: &Path, dll: &Path) -> ExitCode {
    let mut command = Command::new("cargo");
    command
        .current_dir(root)
        .env("FERROAN_REGIONSTORE", "1")
        .env("FERROAN_REGIONSTORE_ORACLE", dll)
        .args([
            "test",
            "-p",
            "ferroan-scene",
            "--lib",
            "regionstore_",
            "--",
            "--nocapture",
        ]);
    println!("$ cargo test -p ferroan-scene --lib regionstore_");
    match command.status() {
        Ok(status) if status.success() => ExitCode::SUCCESS,
        Ok(status) => {
            eprintln!("{LABEL}: fixture tests exited with {status}");
            ExitCode::FAILURE
        }
        Err(error) => {
            eprintln!("{LABEL}: could not run cargo: {error}");
            ExitCode::FAILURE
        }
    }
}

fn oracle(dll: &Path, args: &[&str]) -> bool {
    oracle_stdout(dll, args).is_some()
}

fn oracle_stdout(dll: &Path, args: &[&str]) -> Option<String> {
    let mut command = crate::dotnet_ci::command("dotnet");
    command.arg(dll).args(args);
    println!("$ dotnet {} {}", dll.display(), args.join(" "));
    match command.output() {
        Ok(output) if output.status.success() => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            if !stderr.trim().is_empty() {
                eprint!("{stderr}");
            }
            Some(String::from_utf8_lossy(&output.stdout).into_owned())
        }
        Ok(output) => {
            eprintln!(
                "{LABEL}: oracle exited with {}\n{}",
                output.status,
                String::from_utf8_lossy(&output.stderr).trim()
            );
            None
        }
        Err(error) => {
            eprintln!("{LABEL}: could not run dotnet: {error}");
            None
        }
    }
}

/// The gate's refusals, one test per shape the reopen proofs must not
/// consume. Q796 split the recording into one case file and one digest per
/// group, and the gate grew a refusal per new shape: a non-`.txt` entry, an
/// empty folder, the two folders not pairing one for one, the `flags` pair the
/// proofs read gone from either folder, and the pre-Q796 single-file recording
/// back beside them. A hand-run mutation battery proved each one bites
/// ([docs/found/Q796.md](../../docs/found/Q796.md)); these tests keep it
/// biting, because a later refactor of `pin_fixture` or `group_file_names` can
/// drop a refusal with no other CI signal — the missing `flags` pair refusal
/// is itself a regression this item found only by hand. The refusal tests
/// drive the real functions on a temporary root shaped like the committed
/// fixture, never a copy of the gate's logic; the last two drive them on the
/// committed tree itself, because on a pull request nothing else exercises
/// the gate against what is committed.
#[cfg(test)]
mod tests {
    use super::*;
    use ferroan_testkit::TempDir;
    use std::path::PathBuf;

    /// The pin the synthetic `docs/REFERENCES.md` row carries and the
    /// `revision.txt` beside it must repeat, so the gate's pin check sees the
    /// committed tree's own consistent pair.
    const TEST_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

    fn write(path: &Path, contents: &str) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, contents).unwrap();
    }

    fn sha256_hex(bytes: &[u8]) -> String {
        let mut hasher = Sha256::new();
        hasher.update(bytes);
        hasher
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    /// A root shaped like the committed fixture: the `flags` group the reopen
    /// proofs read plus one more group, each case file's SHA-256 beside it
    /// under `digests/`, and a `revision.txt` repeating the pin the synthetic
    /// `docs/REFERENCES.md` row carries. Every refusal test starts from here
    /// and changes one thing.
    fn committed_root(label: &str) -> (PathBuf, TempDir) {
        let dir = TempDir::new(&format!("ferroan-q796-{label}"));
        let root = dir.path().to_path_buf();
        write(
            &root.join("docs/REFERENCES.md"),
            &format!("| `OpenSim-Tranquillity` | `develop` | `{TEST_PIN}` |\n"),
        );
        for (group, body) in [
            (PROOF_GROUP, "flags water 12\n"),
            ("water260", "water 260\n"),
        ] {
            write(
                &root
                    .join("fixtures/region-write/cases")
                    .join(format!("{group}.txt")),
                body,
            );
            write(
                &root
                    .join("fixtures/region-write/digests")
                    .join(format!("{group}.txt")),
                &sha256_hex(body.as_bytes()),
            );
        }
        write(&root.join("fixtures/region-write/revision.txt"), TEST_PIN);
        (root, dir)
    }

    #[test]
    fn the_committed_shape_passes_the_gate() {
        let (root, _dir) = committed_root("shape");
        assert!(
            pin_fixture(&root).is_ok(),
            "the gate must accept the committed shape"
        );
    }

    #[test]
    fn a_flipped_digest_byte_is_refused() {
        let (root, _dir) = committed_root("flipped-digest");
        let path = root.join("fixtures/region-write/digests/flags.txt");
        let text = fs::read_to_string(&path).unwrap();
        let mut chars = text.chars();
        let first = chars.next().unwrap();
        let flipped: String = std::iter::once(if first == '0' { '1' } else { '0' })
            .chain(chars)
            .collect();
        assert_ne!(flipped, text, "the mutation must change the digest");
        write(&path, &flipped);
        assert!(
            pin_fixture(&root).is_err(),
            "a digest that does not match its case file must be refused"
        );
    }

    #[test]
    fn a_case_file_without_a_digest_is_refused() {
        let (root, _dir) = committed_root("case-without-digest");
        write(
            &root.join("fixtures/region-write/cases/extra.txt"),
            "extra\n",
        );
        assert!(
            pin_fixture(&root).is_err(),
            "a case file with no digest beside it must be refused"
        );
    }

    #[test]
    fn a_digest_without_a_case_file_is_refused() {
        let (root, _dir) = committed_root("digest-without-case");
        let body = "extra\n";
        write(
            &root.join("fixtures/region-write/digests/extra.txt"),
            &sha256_hex(body.as_bytes()),
        );
        assert!(
            pin_fixture(&root).is_err(),
            "a digest with no case file beside it must be refused"
        );
    }

    #[test]
    fn a_non_txt_entry_is_refused() {
        let (root, _dir) = committed_root("non-txt-entry");
        write(
            &root.join("fixtures/region-write/cases/notes.md"),
            "# notes\n",
        );
        assert!(
            pin_fixture(&root).is_err(),
            "a non-.txt entry in the cases folder must be refused"
        );
    }

    #[test]
    fn an_empty_folder_is_refused() {
        let (root, _dir) = committed_root("empty-cases");
        for group in [PROOF_GROUP, "water260"] {
            fs::remove_file(
                root.join("fixtures/region-write/cases")
                    .join(format!("{group}.txt")),
            )
            .unwrap();
        }
        assert!(
            pin_fixture(&root).is_err(),
            "an empty cases folder must be refused"
        );

        let (root, _dir) = committed_root("empty-digests");
        for group in [PROOF_GROUP, "water260"] {
            fs::remove_file(
                root.join("fixtures/region-write/digests")
                    .join(format!("{group}.txt")),
            )
            .unwrap();
        }
        assert!(
            pin_fixture(&root).is_err(),
            "an empty digests folder must be refused"
        );
    }

    #[test]
    fn the_pre_split_single_file_recording_is_refused() {
        let (root, _dir) = committed_root("stale-cases-txt");
        write(
            &root.join("fixtures/region-write/cases.txt"),
            "flags water 12\n",
        );
        assert!(
            pin_fixture(&root).is_err(),
            "the pre-Q796 cases.txt beside the folders must be refused"
        );

        let (root, _dir) = committed_root("stale-digest-txt");
        write(&root.join("fixtures/region-write/digest.txt"), "00\n");
        assert!(
            pin_fixture(&root).is_err(),
            "the pre-Q796 digest.txt beside the folders must be refused"
        );
    }

    #[test]
    fn the_proof_group_missing_from_either_folder_is_refused() {
        let (root, _dir) = committed_root("flags-cases-gone");
        fs::remove_file(root.join(format!("fixtures/region-write/cases/{PROOF_GROUP}.txt")))
            .unwrap();
        assert!(
            pin_fixture(&root).is_err(),
            "the flags group missing from cases must be refused"
        );

        let (root, _dir) = committed_root("flags-digests-gone");
        fs::remove_file(root.join(format!("fixtures/region-write/digests/{PROOF_GROUP}.txt")))
            .unwrap();
        assert!(
            pin_fixture(&root).is_err(),
            "the flags group missing from digests must be refused"
        );

        // Both gone pairs cleanly with nothing left to compare against, which
        // is the regression the gate's named group refuses and the pairing
        // check alone cannot see.
        let (root, _dir) = committed_root("flags-both-gone");
        fs::remove_file(root.join(format!("fixtures/region-write/cases/{PROOF_GROUP}.txt")))
            .unwrap();
        fs::remove_file(root.join(format!("fixtures/region-write/digests/{PROOF_GROUP}.txt")))
            .unwrap();
        assert!(
            pin_fixture(&root).is_err(),
            "the flags group missing from both folders must be refused"
        );
    }

    #[test]
    fn group_file_names_refuses_a_non_txt_entry_with_its_reason() {
        let dir = TempDir::new("ferroan-q796-group-names");
        let cases = dir.path().join("cases");
        fs::create_dir_all(&cases).unwrap();
        fs::write(cases.join("flags.txt"), "flags water 12\n").unwrap();
        fs::write(cases.join("notes.md"), "# notes\n").unwrap();
        let error = group_file_names(&cases, "fixtures/region-write/cases").unwrap_err();
        assert!(error.contains("notes.md"), "{error}");
        assert!(error.contains("not a .txt"), "{error}");
    }

    #[test]
    fn group_file_names_refuses_an_empty_folder_with_its_reason() {
        let dir = TempDir::new("ferroan-q796-group-empty");
        let cases = dir.path().join("cases");
        fs::create_dir_all(&cases).unwrap();
        let error = group_file_names(&cases, "fixtures/region-write/cases").unwrap_err();
        assert!(error.contains("holds no group file"), "{error}");
    }

    /// The committed tree the gate must accept. Every refusal test above
    /// builds a synthetic root, so without this one a corrupted, hand-edited
    /// or half-regenerated committed group file leaves `cargo test` green —
    /// and on a pull request nothing else looks: the live workflow's
    /// `region-write verify` step does not run on PRs, and the reopen gate
    /// runs only when someone runs `cargo xtask regionstore reopen`.
    #[test]
    fn the_committed_tree_passes_the_gate() {
        let result = pin_fixture(&crate::repo_root());
        assert!(
            result.is_ok(),
            "the committed fixtures/region-write tree must pass the reopen gate: {result:?}"
        );
    }

    /// The two `flags` rows the reopen proofs consume from the committed
    /// `cases/flags.txt`: `flags_row` in
    /// `crates/ferroan-region/src/region_info_write.rs` finds
    /// `flags cap_write_alt -> ` and `flags reopen_decoy -> ` by prefix and
    /// refuses a token without `=` rather than truncating a recorded value a
    /// space split. The proofs skip green without the oracle environment, so
    /// plain `cargo test` would never read the lines; a row missing, empty or
    /// carrying a space-split token fails here. The parse mirrors
    /// `flags_row`, which this crate cannot call — it is test code of
    /// another crate — so the contract, not the function, is what is copied.
    #[test]
    fn the_committed_flags_file_carries_the_rows_the_proofs_consume() {
        let path = crate::repo_root().join("fixtures/region-write/cases/flags.txt");
        let text = fs::read_to_string(&path).unwrap();
        for name in ["cap_write_alt", "reopen_decoy"] {
            let prefix = format!("flags {name} -> ");
            let line = text
                .lines()
                .find(|line| line.starts_with(&prefix))
                .unwrap_or_else(|| {
                    panic!(
                        "the committed flags file carries no line starting `{prefix}`, which the reopen proofs read"
                    )
                });
            for token in line[prefix.len()..].split(' ') {
                assert!(
                    token.contains('='),
                    "the `flags {name}` row carries a token without `=`: {token:?}"
                );
            }
        }
    }
}
