// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Replay the pin's recording of a new account's inventory and appearance.
//!
//! [tools/useraccount-oracle](../../../tools/useraccount-oracle/README.md) runs
//! the pin's `UserAccountService` over the pinned `XInventoryService` and
//! `AvatarService` on SQLite and records `fixtures/useraccount/service.json`
//! for twelve cases. These tests build Ferroan's account service over the same
//! three committed schemas, run the same cases against the same stores in the
//! same order, and compare every row, every count, every outcome and every log
//! line the recording carries. Nothing here is a Ferroan round trip: the
//! expected rows come from C#.
//!
//! The oracle runs all twelve cases against one set of stores, because
//! `model-established` transfers from the items `default-entries-on` created
//! and `model-no-appearance` from the absence `default-entries-off` left
//! (Cases.cs 553-562). This replay does the same and builds the account service
//! once per attempt as the oracle does (Cases.cs 639), which is what makes the
//! god-account assertion below a test of the pin's own
//! `Interlocked.CompareExchange` (`UserAccountService.cs` 87) rather than of a
//! fixture.
//!
//! The twelfth case, `model-dressed`, is the only one that reaches the
//! attachment leg of `CopyWearablesAndAttachments` and the two link branches of
//! the wearables leg. No path in the pin puts an attachment or a link wearable
//! into an appearance, so the oracle seeds four items into `default-entries-on`'s
//! model and writes her appearance through the pin's own `GetAppearance` and
//! `SetAppearance`; the seed is recorded on the case and this replay applies it
//! from the record rather than from a second description of it.
//!
//! Two shapes the brief names are not separate cases in the recording and get
//! tests of their own at the end: two creations of one name at once, which the
//! recording reaches only sequentially as `duplicate-user`, and the crash
//! between the account row and the folders, which is `inventory-throws` read
//! as a crash and then read again through a second attempt.
//! A third shape the FIX review names gets one too: a model whose stored
//! appearance does not decode, which no recorded case carries.

// Integration tests are a test crate; the production lints stay on the library.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use ferroan_config::Config;
use ferroan_db::{Backend, Pool};
use ferroan_services::account::{
    Account, AccountPlugins, AccountService, AccountStore, NewAccount, PluginFuture, SystemClock,
    UserAvatar, UserInventory,
};
use ferroan_services::avatar::{AppearanceItem, AvatarHttp};
use ferroan_services::inventory::{
    FOLDER_TYPE_CLOTHING, FolderBase, FolderView, InventoryHttp, InventoryService, ItemBase,
    ItemView,
};
use serde_json::{Value, json};
use sqlx::Row;
use uuid::Uuid;

/// The message prefixes the three services this item ports write. The pin
/// brackets its tags the same way, so a line is matched on its prefix and not
/// on the category the C# logger carried, and the recording's three C#-only
/// categories drop out without a list of them to keep in step: `[MIGRATIONS]`
/// is the pin's schema-upgrade check, `[AVATAR SERVICE]` the one line
/// `AvatarService`'s constructor writes, and `[UTIL]` the timestamp clock's
/// start-up line. None of the three is a line this port could write.
const PORTED_PREFIXES: &[&str] = &["[USER ACCOUNT SERVICE]", "[XINVENTORY]", "[XXX]"];

const ACCOUNT_COLUMNS: &[&str] = &[
    "PrincipalID",
    "ScopeID",
    "FirstName",
    "LastName",
    "Email",
    "ServiceURLs",
    "Created",
    "UserLevel",
    "UserFlags",
    "UserTitle",
    "active",
    "DisplayName",
    "NameChanged",
    "UserCountry",
];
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
const AVATAR_COLUMNS: &[&str] = &["PrincipalID", "Name", "Value"];

/// The oracle's `MaxDumpRows` (Cases.cs 51): one statement, bounded, and a row
/// past the bound is an error rather than a truncation.
const MAX_DUMP_ROWS: usize = 4096;

/// `AssetType.Link`, the type a Current Outfit link carries. The oracle counts
/// links by this one column (Cases.cs 1400-1405).
const ASSET_TYPE_LINK: &str = "24";

/// One dumped row, keyed by column. A map rather than the JSON object the
/// recording carries, so the comparison does not depend on whether this build's
/// `serde_json` preserves key order.
type DumpRow = BTreeMap<String, Value>;

fn fixture() -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/useraccount")
        .join("service.json");
    let value: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(value["pin"], ferroan_http::REFERENCE_TRANQUILLITY_REVISION);
    assert_eq!(value["suite"].as_str().unwrap(), "useraccount");
    assert_eq!(value["backend"].as_str().unwrap(), "sqlite");
    value
}

fn fixtures_db() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/db/sqlite")
}

fn uuid_of(value: &Value, field: &str) -> Uuid {
    let text = value[field]
        .as_str()
        .unwrap_or_else(|| panic!("a {field} cell is not a string"));
    text.parse()
        .unwrap_or_else(|error| panic!("a {field} cell {text} is not a uuid: {error}"))
}

// ── the log sink ──────────────────────────────────────────────────────────────
//
// The store `inventory_service.rs` uses, widened to every level the oracle
// keeps: it captures Debug and above (Cases.cs 964-965), and the recording's
// `[XXX]` and "Created user inventory" lines are Debug.

#[derive(Clone)]
struct LogSink(Arc<Mutex<Vec<(String, String)>>>);

impl LogSink {
    fn new() -> Self {
        Self(Arc::new(Mutex::new(Vec::new())))
    }

    fn lines(&self) -> Vec<(String, String)> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

impl tracing::Subscriber for LogSink {
    fn enabled(&self, metadata: &tracing::Metadata<'_>) -> bool {
        // Debug and above, which is what the oracle keeps (Cases.cs 964-965).
        // Written as a match and not as `level() >= &Level::DEBUG`: `tracing`'s
        // `Level` orders *inverted* against severity, because `LevelInner`
        // numbers Trace 0 and Error 4 and `Ord::cmp` swaps its two operands, so
        // that comparison reads "at most debug" and drops exactly the info and
        // warn lines this replay compares. A match cannot be inverted by a
        // reader or by a merge.
        matches!(
            *metadata.level(),
            tracing::Level::DEBUG
                | tracing::Level::INFO
                | tracing::Level::WARN
                | tracing::Level::ERROR
        )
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
            guard.push((level_name(*event.metadata().level()).to_string(), message));
        }
    }

    fn enter(&self, _: &tracing::span::Id) {}

    fn exit(&self, _: &tracing::span::Id) {}
}

/// Gives the process a default subscriber that is not `NoSubscriber`.
///
/// `tracing` caches one `Interest` per callsite in a process-global atomic and
/// computes it **once** — the moment that callsite is first registered — from
/// the dispatcher current on the *registering* thread. `tracing-core` 0.1.36
/// `callsite.rs`: `StaticCallsite::register` calls `rebuild_callsite_interest`,
/// and `Subscriber::register_callsite`'s default is `if self.enabled(metadata)
/// { Interest::always() } else { Interest::never() }` — while `NoSubscriber`
/// overrides it to answer `never` outright.
///
/// So a callsite first touched by a thread with no dispatcher of its own is
/// cached as `never` for the whole process, and every thread's events at it are
/// dropped without a word. This binary holds three tests and two of them call
/// `create_user` beside the replay, so whichever touches a callsite in
/// `account/service.rs` first decides that callsite's interest for all three;
/// the replay's first case lost its home-region warning to a test that was only
/// reading the same lines, and lost a different line on every run.
///
/// A global default keeps `get_global` — and so the interest of every callsite
/// registered from here on — off `NoSubscriber`. It is a sink nobody reads: the
/// capture is the thread-local [`LogSink`] each attempt installs, and
/// `get_default` prefers that one whenever a guard is held.
fn install_a_global_subscriber() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let _ = tracing::subscriber::set_global_default(LogSink::new());
    });
}

/// .NET's `LogLevel.ToString`, which is what the recording's `level` carries.
fn level_name(level: tracing::Level) -> &'static str {
    match level {
        tracing::Level::ERROR => "Error",
        tracing::Level::WARN => "Warning",
        tracing::Level::INFO => "Information",
        tracing::Level::DEBUG => "Debug",
        tracing::Level::TRACE => "Trace",
    }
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

fn ported(message: &str) -> bool {
    PORTED_PREFIXES
        .iter()
        .any(|prefix| message.starts_with(prefix))
}

// ── the canonicalisation ──────────────────────────────────────────────────────
//
// `NormalizeCase` (Cases.cs 1136-1220), `CanonText` (1225-1241), `Canon` (1348) and
// the run-wide maps `Record` builds (578-596). Both sides are canonicalised the
// same way and then compared, so a row this build writes with a different id, a
// different parent or a different clock shape lands as a difference rather than
// passing. The maps are run-wide rather than per case because a case's log
// lines name ids another case created (572-577).

#[derive(Default)]
struct Placeholders {
    known: HashSet<String>,
    folders: HashMap<String, String>,
    items: HashMap<String, String>,
}

impl Placeholders {
    fn new(known: &[String]) -> Self {
        Self {
            known: known.iter().cloned().collect(),
            ..Self::default()
        }
    }

    /// One uuid through one map. `Canon` (1348-1362) answers a known uuid as
    /// itself, a generated one as its placeholder, and throws on anything else;
    /// this panics on anything else, which is the same refusal in a test.
    fn canon_in(&self, value: &str, map: &HashMap<String, String>, kind: &str) -> String {
        if self.known.contains(value) {
            return value.to_string();
        }
        match map.get(value) {
            Some(placeholder) => placeholder.clone(),
            None => panic!("uuid {value} is neither known nor a generated {kind}"),
        }
    }

    /// `CanonText` (1225-1241): every uuid run in a message, through the known set
    /// and then the folder map and then the item map. A run none of the three
    /// holds is what the oracle throws on, and a message naming an id no row
    /// carries would differ between two runs of this suite.
    fn canon_text(&self, text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let bytes = text.as_bytes();
        let mut index = 0;
        while index < bytes.len() {
            match uuid_at(text, index) {
                Some(found) => {
                    if self.known.contains(found) {
                        out.push_str(found);
                    } else if let Some(placeholder) = self.folders.get(found) {
                        out.push_str(placeholder);
                    } else if let Some(placeholder) = self.items.get(found) {
                        out.push_str(placeholder);
                    } else {
                        panic!("a log line names {found}, which no row and no known uuid holds");
                    }
                    index += found.len();
                }
                None => {
                    let ch = text[index..].chars().next().unwrap();
                    out.push(ch);
                    index += ch.len_utf8();
                }
            }
        }
        out
    }
}

/// The 8-4-4-4-12 lowercase-hex run starting at `index`, or `None`. The scan
/// `[GeneratedRegex]` (Cases.cs 1222) performs: leftmost match wins, and a run
/// that does not fit the shape is skipped a character at a time. Uppercase hex
/// is not a match, because the pattern is `[0-9a-f]`.
fn uuid_at(text: &str, index: usize) -> Option<&str> {
    const DASHES: [usize; 4] = [8, 13, 18, 23];
    let bytes = text.as_bytes();
    if index + 36 > bytes.len() || !bytes[index..index + 36].is_ascii() {
        return None;
    }
    if !DASHES
        .iter()
        .all(|position| bytes[index + *position] == b'-')
    {
        return None;
    }
    for offset in 0..36 {
        if DASHES.contains(&offset) {
            continue;
        }
        let byte = bytes[index + offset];
        if !byte.is_ascii_hexdigit() || byte.is_ascii_uppercase() {
            return None;
        }
    }
    Some(&text[index..index + 36])
}

/// `Clock` (1103-1108): a wall-clock column is not reproducible, so it records as
/// the placeholder beside the two stable facts that tell a wrong value from a
/// right one — how many digits it has, and whether it is at or after the run's
/// own start.
fn clock(text: &str, started: i64) -> Value {
    json!({
        "clock": "clock",
        "digits": text.chars().count(),
        "after_run_start": text.parse::<i64>().is_ok_and(|seconds| seconds >= started),
    })
}

/// `FolderPlaceholderOrder` (1276-1285), compared ordinal.
fn folder_order(a: &DumpRow, b: &DumpRow) -> std::cmp::Ordering {
    cell(a, "folderName")
        .cmp(cell(b, "folderName"))
        .then_with(|| cell(a, "type").cmp(cell(b, "type")))
        .then_with(|| cell(a, "agentID").cmp(cell(b, "agentID")))
}

/// `ItemPlaceholderOrder`, compared ordinal. The recording's own numbering puts
/// the Pants and Shirt Current Outfit links before their items, because the
/// asset type is the second key and `"24"` sorts before `"5"`.
///
/// `creatorID` is the fifth key, which `model-dressed` needs: the attachment leg
/// does not resolve a link, so the copy it makes of an attached link and the
/// current-outfit link made for it carry the same name, asset type and flags and
/// the same owner, and differ only in who made the row — the copy inherits the
/// source item's (`UserAccountService.cs` 1165) and the link is stamped with the
/// destination's (1208). Adding the level reorders nothing in the eleven cases
/// before it, because the run that produced them sorted by the four keys and
/// `number`'s tie assertion did not throw, so no two of them tie on four keys.
fn item_order(a: &DumpRow, b: &DumpRow) -> std::cmp::Ordering {
    cell(a, "inventoryName")
        .cmp(cell(b, "inventoryName"))
        .then_with(|| cell(a, "assetType").cmp(cell(b, "assetType")))
        .then_with(|| cell(a, "flags").cmp(cell(b, "flags")))
        .then_with(|| cell(a, "avatarID").cmp(cell(b, "avatarID")))
        .then_with(|| cell(a, "creatorID").cmp(cell(b, "creatorID")))
}

/// A cell's text. `Text` (1387-1391) answers null for a NULL column; the sort
/// keys and the id fields this reads are never null in the recording, so a null
/// here is a divergence and is reported as one rather than sorted into the
/// middle of the order as an empty string.
fn cell<'a>(row: &'a DumpRow, field: &str) -> &'a str {
    match row.get(field) {
        Some(Value::String(value)) => value.as_str(),
        other => panic!("a {field} cell is {other:?}, where the recording carries text"),
    }
}

fn ordered(row: &Value) -> DumpRow {
    row.as_object()
        .unwrap_or_else(|| panic!("a dump row is an object, not {row}"))
        .iter()
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect()
}

fn ordered_rows(rows: &Value) -> Vec<DumpRow> {
    rows.as_array()
        .unwrap_or_else(|| panic!("a dump is an array, not {rows}"))
        .iter()
        .map(ordered)
        .collect()
}

/// `Placeholders` (1334-1346) over `Generated` (1258-1269) and `NoTies`
/// (1322-1332): the rows whose id is not a known one, sorted by the order key,
/// a tie throwing rather than guessing, then numbered `D2` from the sorted list.
fn number(
    rows: &[DumpRow],
    id_field: &str,
    order: fn(&DumpRow, &DumpRow) -> std::cmp::Ordering,
    prefix: &str,
    known: &HashSet<String>,
) -> HashMap<String, String> {
    let mut generated: Vec<&DumpRow> = rows
        .iter()
        .filter(|row| !known.contains(cell(row, id_field)))
        .collect();
    generated.sort_by(|a, b| order(a, b));
    for pair in generated.windows(2) {
        assert_ne!(
            order(pair[0], pair[1]),
            std::cmp::Ordering::Equal,
            "two generated {prefix} rows share a placeholder key; the normalisation is ambiguous"
        );
    }
    generated
        .iter()
        .enumerate()
        .map(|(index, row)| {
            (
                cell(row, id_field).to_string(),
                format!("{prefix}{index:02}"),
            )
        })
        .collect()
}

// ── the stores ────────────────────────────────────────────────────────────────

/// The three schemas one run shares, and the two handles the account service is
/// built over.
struct Run {
    dir: ferroan_testkit::TempDir,
    account: Pool,
    /// The account file, which every attempt's service opens its own connection
    /// to: neither `Pool` nor `AccountStore` is `Clone`.
    account_path: PathBuf,
    /// One handle to each account pool [`Self::service`] opened, so [`Self::close`]
    /// can close them all. A pool that is dropped instead of closed can leave the
    /// file open, and the folder is removed while it is (`docs/TESTING.md`).
    attempt_closers: std::sync::Mutex<Vec<sqlx::sqlite::SqlitePool>>,
    inventory: InventoryHttp,
    avatar: AvatarHttp,
    inventory_dump: Pool,
    avatar_dump: Pool,
    /// A second inventory service over its own copy of the schema with its pool
    /// closed, for the recording's `stub-throws` case. See [`StubbedInventory`].
    throwing: Arc<InventoryService>,
    /// The scratch directory that copy lives in, and the only field the two
    /// constructors do not both fill: the SQL leg's throwing store is a second
    /// open over the database the replay already uses, so it owns no directory.
    throwing_dir: Option<ferroan_testkit::TempDir>,
}

fn inventory_config(connection: &str) -> Config {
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
    config.set("InventoryService", "AllowDelete", "true");
    config
}

fn avatar_config(connection: &str) -> Config {
    let mut config = Config::default();
    config.set(
        "AvatarService",
        "LocalServiceModule",
        "OpenSim.Services.AvatarService.dll:AvatarService",
    );
    config.set(
        "AvatarService",
        "StorageProvider",
        "OpenSim.Data.SQLite.dll",
    );
    config.set("AvatarService", "ConnectionString", connection);
    config
}

/// The `StorageProvider` spelling `ferroan-services`' two opens read, the same
/// three the inventory replay's `sql_config` states.
const fn provider(backend: Backend) -> &'static str {
    match backend {
        Backend::Sqlite => "OpenSim.Data.SQLite.dll",
        Backend::Mysql => "OpenSim.Data.MySQL.dll",
        Backend::Postgres => "OpenSim.Data.PGSQL.dll",
    }
}

/// [`inventory_config`] with the provider moved to the named engine.
fn sql_inventory_config(backend: Backend, connection: &str) -> Config {
    let mut config = inventory_config(connection);
    config.set("InventoryService", "StorageProvider", provider(backend));
    config
}

/// [`avatar_config`] with the provider moved to the named engine.
fn sql_avatar_config(backend: Backend, connection: &str) -> Config {
    let mut config = avatar_config(connection);
    config.set("AvatarService", "StorageProvider", provider(backend));
    config
}

/// The engine `FERROAN_USERACCOUNT_SQL_REPLAY` names, or `None` when it is unset
/// and the replay was not run.
fn replay_backend() -> Option<Backend> {
    match std::env::var("FERROAN_USERACCOUNT_SQL_REPLAY")
        .ok()
        .as_deref()
    {
        None => None,
        Some("mysql") => Some(Backend::Mysql),
        Some("postgres") => Some(Backend::Postgres),
        Some(other) => panic!(
            "FERROAN_USERACCOUNT_SQL_REPLAY is {other:?}, which names neither of the two backends \
             this replay runs on"
        ),
    }
}

fn copy_in(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::copy(fixtures_db().join(name), &path).unwrap();
    path
}

fn connection(path: &Path) -> String {
    format!("Data Source={};Version=3;", path.display())
}

impl Run {
    async fn open() -> Self {
        let dir = ferroan_testkit::TempDir::new("ferroan-useraccount");
        let account_path = copy_in(dir.path(), "UserAccount.db");
        let inventory_path = copy_in(dir.path(), "XInventoryStore.db");
        let avatar_path = copy_in(dir.path(), "Avatar.db");

        let account = ferroan_db::open_sqlite_file(&account_path, &["UserAccount"])
            .await
            .unwrap();
        let inventory = InventoryHttp::open(&inventory_config(&connection(&inventory_path)))
            .await
            .unwrap();
        let avatar = AvatarHttp::open(&avatar_config(&connection(&avatar_path)))
            .await
            .unwrap();
        let inventory_dump =
            Pool::connect(ferroan_db::Backend::Sqlite, &connection(&inventory_path))
                .await
                .unwrap();
        let avatar_dump = Pool::connect(ferroan_db::Backend::Sqlite, &connection(&avatar_path))
            .await
            .unwrap();

        // `ThrowingInventory` (Cases.cs 906-921) opens a path nothing can open
        // and lets the driver's exception escape. This makes the same failure
        // real rather than asserted: a second `InventoryService` over its own
        // copy of the schema, whose pool is closed before the attempt, so what
        // escapes `create_user` is the driver's own error from a real store
        // rather than a test's opinion about one.
        let throwing_dir = ferroan_testkit::TempDir::new("ferroan-useraccount-crash");
        let throwing_path = copy_in(throwing_dir.path(), "XInventoryStore.db");
        let throwing_http = InventoryHttp::open(&inventory_config(&connection(&throwing_path)))
            .await
            .unwrap();
        let throwing = throwing_http.service();
        throwing_http.closer().close().await;

        Self {
            dir,
            account,
            account_path,
            inventory,
            avatar,
            inventory_dump,
            avatar_dump,
            attempt_closers: std::sync::Mutex::new(Vec::new()),
            throwing,
            throwing_dir: Some(throwing_dir),
        }
    }

    /// The same three services with the two plugin stores on the named engine.
    ///
    /// The account store stays on SQLite, because `AccountStore::new` answers
    /// `StoreError::NotSqlite` for any other pool and the pin's account plugin
    /// for the two SQL engines is outside the recording: `docs/found/Q813.md`
    /// records that no MySQL or PostgreSQL leg existed when the recording was
    /// made and that the pin's other two plugins were out of its scope. So the
    /// account rows are read from SQLite on both legs, and what moves is the
    /// folders, the items and the appearance rows — the three tables
    /// `InventoryData` and `AvatarStore` serve.
    ///
    /// The store that throws is a second open over the database this replay
    /// already uses and not a separate schema copy, so it owns no scratch
    /// directory. Every operation it performs fails at the closed pool, so it
    /// writes nothing to the tables the comparison reads, and the row
    /// comparison is what would catch it were that not so.
    async fn open_sql(backend: Backend, connection: &str) -> Self {
        let dir = ferroan_testkit::TempDir::new("ferroan-useraccount");
        let account_path = copy_in(dir.path(), "UserAccount.db");

        let account = ferroan_db::open_sqlite_file(&account_path, &["UserAccount"])
            .await
            .unwrap();
        let inventory = InventoryHttp::open(&sql_inventory_config(backend, connection))
            .await
            .unwrap();
        let avatar = AvatarHttp::open(&sql_avatar_config(backend, connection))
            .await
            .unwrap();
        let inventory_dump = Pool::connect(backend, connection).await.unwrap();
        let avatar_dump = Pool::connect(backend, connection).await.unwrap();

        let throwing_http = InventoryHttp::open(&sql_inventory_config(backend, connection))
            .await
            .unwrap();
        let throwing = throwing_http.service();
        throwing_http.closer().close().await;

        Self {
            dir,
            account,
            account_path,
            inventory,
            avatar,
            inventory_dump,
            avatar_dump,
            attempt_closers: std::sync::Mutex::new(Vec::new()),
            throwing,
            throwing_dir: None,
        }
    }

    /// The account service for one attempt, over the two handles this process
    /// already holds. `None` for either is the pin's null plugin field, which is
    /// what `LoadPlugin` leaves when the ini names no DLL (76-82).
    async fn service(
        &self,
        inventory: Option<Arc<dyn UserInventory>>,
        avatar: Option<Arc<dyn UserAvatar>>,
        entries: bool,
    ) -> AccountService {
        // `Pool` and `AccountStore` are neither `Clone`, so each attempt opens
        // its own connection to the one account file. The oracle builds a new
        // `UserAccountService` per attempt over one set of stores (Cases.cs 639);
        // the connection count is a property of this harness and not of the port,
        // and the god-row assertion below is what the per-attempt construction
        // is for — twelve constructions, one row.
        let pool = Pool::connect(ferroan_db::Backend::Sqlite, &connection(&self.account_path))
            .await
            .unwrap();
        // The handle outlives the pool the store takes: `close` closes every one
        // of them before it removes the folder holding the file.
        self.attempt_closers
            .lock()
            .unwrap()
            .push(pool.sqlite().expect("a SQLite pool").clone());
        let store = AccountStore::new(pool, "UserAccounts").unwrap();
        AccountService::open(
            store,
            Arc::new(SystemClock),
            AccountPlugins {
                inventory,
                avatar,
                create_default_avatar_entries: entries,
            },
        )
        .await
        .unwrap()
    }

    /// Close every pool, then remove both scratch directories. The two `TempDir`
    /// fields are consumed here rather than dropped: a directory that outlives
    /// its pools is what `TempDir`'s own drop warning is for, and this is the
    /// point where both are known to be idle. The SQL leg has the first and not
    /// the second, which is why the throw's directory is an `Option`.
    ///
    /// The account pools close first, the run's own and then one per attempt:
    /// the account file sits in the folder the guard removes, and a pool closed
    /// after that removal would be closed over a directory that is already gone.
    /// A panic before this call skips it and the guard warns, which is the state
    /// `docs/TESTING.md` records for the database tests that keep an inline body
    /// rather than running under `ferroan_testkit::caught`.
    async fn close(self) {
        close_dump(&self.account).await;
        let attempts: Vec<sqlx::sqlite::SqlitePool> = self
            .attempt_closers
            .lock()
            .unwrap()
            .iter()
            .cloned()
            .collect();
        for closer in &attempts {
            ferroan_db::close_sqlx_pool(closer).await;
        }
        self.inventory.closer().close().await;
        self.avatar.closer().close().await;
        close_dump(&self.inventory_dump).await;
        close_dump(&self.avatar_dump).await;
        if let Some(throwing_dir) = self.throwing_dir {
            throwing_dir.assert_removed();
        }
        self.dir.assert_removed();
    }
}

/// The recording's `stub-false` inventory: `FalseInventory` (Cases.cs
/// 892-904), which answers what the pin's own store answers for a principal that
/// already has a root folder — `XInventoryService.cs` 146-159 keeps `result`
/// false unless 159 created it. Every other method delegates to the real
/// service, because the pin's stub is the real service with that one method
/// replaced, and `stub-throws` is the same wrapper over a store whose pool has
/// been closed.
struct StubbedInventory {
    inner: Arc<InventoryService>,
    answer_false: bool,
}

impl UserInventory for StubbedInventory {
    fn create_user_inventory<'a>(&'a self, principal: Uuid) -> PluginFuture<'a, bool> {
        Box::pin(async move {
            if self.answer_false {
                return Ok(false);
            }
            self.inner
                .create_user_inventory(principal)
                .await
                .map_err(Into::into)
        })
    }

    fn get_folder_for_type<'a>(
        &'a self,
        principal: Uuid,
        kind: i32,
    ) -> PluginFuture<'a, Option<FolderView>> {
        Box::pin(async move {
            self.inner
                .get_folder_for_type(principal, kind)
                .await
                .map_err(Into::into)
        })
    }

    fn get_root_folder<'a>(&'a self, principal: Uuid) -> PluginFuture<'a, Option<FolderView>> {
        Box::pin(async move {
            self.inner
                .get_root_folder(principal)
                .await
                .map_err(Into::into)
        })
    }

    fn get_item<'a>(&'a self, user: Uuid, item: Uuid) -> PluginFuture<'a, Option<ItemView>> {
        Box::pin(async move { self.inner.get_item(user, item).await.map_err(Into::into) })
    }

    fn add_folder<'a>(&'a self, folder: &'a FolderBase) -> PluginFuture<'a, bool> {
        Box::pin(async move { self.inner.add_folder(folder).await.map_err(Into::into) })
    }

    fn add_item<'a>(&'a self, item: &'a ItemBase) -> PluginFuture<'a, bool> {
        Box::pin(async move { self.inner.add_item(item).await.map_err(Into::into) })
    }
}

// ── the dumps ─────────────────────────────────────────────────────────────────

/// The oracle's four selects (Cases.cs 1001-1037) and `Dump` (1063-1083): every
/// column cast to text, the `where` and the `order by` the caller names, and a
/// bound past which a row is an error rather than a truncation.
///
/// The cast is `text` on SQLite and PostgreSQL and `char` on MySQL, which has
/// no `text` type to cast to, and every identifier is quoted on PostgreSQL,
/// which folds an unquoted one to lower case and whose schema declares the
/// mixed-case spellings quoted. The table name needs neither: SQLite and MySQL
/// both match `Avatars` and `UserAccounts` as written, and PostgreSQL folds
/// them to the `avatars` and `useraccounts` its schema declares. The cast and
/// the quoting are the two the inventory replay's own `select` states, and
/// `docs/found/Q28c.md` carries the schema facts behind them.
fn select(
    backend: Backend,
    table: &str,
    columns: &[&str],
    where_sql: &str,
    order: &[&str],
) -> String {
    let cast = match backend {
        Backend::Mysql => "char",
        Backend::Sqlite | Backend::Postgres => "text",
    };
    let lists: Vec<String> = columns
        .iter()
        .map(|column| {
            let quoted = ident(backend, column);
            format!("cast({quoted} as {cast}) as {quoted}")
        })
        .collect();
    let order = order
        .iter()
        .map(|column| order_term(backend, column))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "select {} from {table}{where_sql} order by {order} limit {}",
        lists.join(", "),
        MAX_DUMP_ROWS + 1
    )
}

/// A column name as this backend reads it.
fn ident(backend: Backend, name: &str) -> String {
    if backend == Backend::Postgres {
        format!("\"{name}\"")
    } else {
        name.to_string()
    }
}

/// One `order by` term, asking this backend for the order the recording carries.
///
/// The pin recorded on SQLite, whose TEXT collation is BINARY, so the row order in
/// the fixture is the raw bytes of the columns the caller names. The other two
/// engines do not order by bytes unless asked: under a collation that treats `_`
/// (0x5F) as lighter than the letters, where BINARY puts it after `A`-`Z`
/// (0x41-0x5A), a row whose name begins with an underscore moves to the front and
/// every row after it misaligns by one. The recording carries exactly one such
/// row, the appearance key `_ap_6` that `IAvatarService.cs` 271 writes as
/// `"_ap_" + kvp.Key`, so only the case that attaches something reaches it, and
/// only the `Avatars` dump orders by a name rather than by an id.
///
/// Asking MySQL for a `COLLATE <charset>_bin` would name a charset, and it is the
/// cast in `select` above that decides which one a term carries: a cast to `char`
/// takes the connection's charset, not the column's, so one clause is correct
/// under a utf8mb4 connection and an error under a utf8mb3 one. `CAST(... AS
/// BINARY)` names no charset, and measures the recording's order under both.
///
/// PostgreSQL's `COLLATE "C"` is always present, but it cannot sit on the column:
/// its four id columns are declared `uuid`, and a collation on a `uuid` is refused
/// outright (`42804`, "collations are not supported by type uuid"), so the term
/// casts to `text` first. That cast is the one `select` already puts in the select
/// list, and on canonical UUID text it orders the same way a `uuid` would, because
/// hex digits ascend with the nibbles they encode and the hyphens sit at fixed
/// offsets — which is why the three id-ordered dumps matched the recording before
/// this term existed and the name-ordered one did not.
///
/// SQLite needs no term, because BINARY is what its TEXT already compares as, and
/// adding one would only risk a spelling its parser does not take.
fn order_term(backend: Backend, column: &str) -> String {
    let quoted = ident(backend, column);
    match backend {
        Backend::Mysql => format!("cast({quoted} as binary)"),
        Backend::Postgres => format!("cast({quoted} as text) COLLATE \"C\""),
        Backend::Sqlite => quoted,
    }
}

fn where_in(backend: Backend, column: &str, values: &[Uuid]) -> String {
    let quoted: Vec<String> = values.iter().map(|value| format!("'{value}'")).collect();
    format!(
        " where {} in ({})",
        ident(backend, column),
        quoted.join(", ")
    )
}

/// Fetch every row of one statement and read it into `rows`, one JSON object per
/// row keyed by column.
///
/// A macro and not one generic helper over `sqlx::Row`: the three row types are
/// distinct, `try_get`'s `ColumnIndex` and `Decode` bounds resolve per engine and
/// not over a type parameter, and `friends_service.rs` 283,
/// `mutelist_service.rs` 323 and `inventory_service.rs` 1165 already solve the
/// same problem the same way.
macro_rules! dump_rows {
    ($rows:expr, $executor:expr, $sql:expr, $columns:expr) => {
        for row in sqlx::query($sql).fetch_all($executor).await.unwrap() {
            assert_ne!($rows.len(), MAX_DUMP_ROWS, "a dump passed its row bound");
            let mut object = serde_json::Map::new();
            for column in $columns {
                let value: Option<String> = row.try_get(*column).unwrap();
                object.insert(
                    (*column).to_string(),
                    value.map(Value::String).unwrap_or(Value::Null),
                );
            }
            $rows.push(Value::Object(object));
        }
    };
}

/// One dumped row set, read from whichever engine the pool is on.
async fn dump(pool: &Pool, sql: &str, columns: &[&str]) -> Value {
    let mut rows = Vec::new();
    match pool.backend() {
        Backend::Sqlite => dump_rows!(rows, pool.sqlite().expect("a SQLite pool"), sql, columns),
        Backend::Mysql => dump_rows!(rows, pool.mysql().expect("a MySQL pool"), sql, columns),
        Backend::Postgres => dump_rows!(
            rows,
            pool.postgres().expect("a PostgreSQL pool"),
            sql,
            columns
        ),
    }
    Value::Array(rows)
}

/// Close whichever engine the pool is on, the way [`Run::close`] closes the
/// SQLite dumps.
async fn close_dump(pool: &Pool) {
    match pool.backend() {
        Backend::Sqlite => ferroan_db::close_sqlx_pool(pool.sqlite().expect("a SQLite pool")).await,
        Backend::Mysql => ferroan_db::close_sqlx_pool(pool.mysql().expect("a MySQL pool")).await,
        Backend::Postgres => {
            ferroan_db::close_sqlx_pool(pool.postgres().expect("a PostgreSQL pool")).await
        }
    }
}

/// One case's rows as this build wrote them.
struct Mine {
    accounts: Value,
    folders: Value,
    items: Value,
    avatars: Value,
}

/// What one attempt answered.
enum Outcome {
    Account(Account),
    Null,
    Threw(String),
}

/// What one attempt logged and answered, kept until the run-wide placeholder
/// maps exist and the two can be compared.
struct Attempt {
    logged: Vec<(String, String)>,
    outcome: Outcome,
}

fn counts(accounts: usize, folders: usize, items: &[DumpRow], avatars: usize) -> Value {
    json!({
        "accounts": accounts,
        "folders": folders,
        "items": items.len(),
        "links": items.iter()
            .filter(|row| cell(row, "assetType") == ASSET_TYPE_LINK)
            .count(),
        "avatars": avatars,
    })
}

// ── the replay ────────────────────────────────────────────────────────────────

#[tokio::test]
async fn the_recording_of_a_new_account_holds() {
    install_a_global_subscriber();
    let fixture = fixture();
    let run = Run::open().await;
    replay(&run, Backend::Sqlite, &fixture).await;
    run.close().await;
}

/// The MySQL and PostgreSQL legs of the same replay, gated on
/// `FERROAN_USERACCOUNT_SQL_REPLAY`, which names the engine, and
/// `FERROAN_USERACCOUNT_SQL_CONNECTION`, the connection string the two plugin
/// stores are opened from; unset, the test prints its reason and passes, as the
/// crate's other database-gated tests do. `cargo xtask useraccount
/// service-replay mysql` and `cargo xtask useraccount service-replay postgres`
/// each start a throwaway container of that engine, load the committed schema
/// fixture into it and run this test once.
///
/// The recording is the pin's answer over SQLite, so a cell whose column the two
/// SQL schemas declare differently from the SQLite one is a difference the run
/// observes and has to account for. [`RENDERING`] states those and the
/// discipline is the inventory replay's: every difference the run observes must
/// be covered by one of them and every one of them must fire, so a difference no
/// rule covers fails and a rule that stops firing fails. A wide rule is a waiver,
/// so each names one backend, one table, one column and the two texts.
#[tokio::test]
async fn the_recording_of_a_new_account_holds_on_mysql_and_postgres() {
    install_a_global_subscriber();
    let Some(backend) = replay_backend() else {
        eprintln!(
            "FERROAN_USERACCOUNT_SQL_REPLAY is unset; the MySQL and PostgreSQL replay was not run"
        );
        return;
    };
    let connection = std::env::var("FERROAN_USERACCOUNT_SQL_CONNECTION").unwrap_or_else(|_| {
        panic!(
            "FERROAN_USERACCOUNT_SQL_REPLAY names a backend and FERROAN_USERACCOUNT_SQL_CONNECTION is unset"
        )
    });
    let fixture = fixture();
    let run = Run::open_sql(backend, &connection).await;
    replay(&run, backend, &fixture).await;
    run.close().await;
}

/// `Dress` (Cases.cs 756-811): the twelfth case's seed, put into the two plugin
/// stores through the same two services the oracle builds its own from. Nothing
/// here is hard-coded — every column comes off the case's `seed` node, which the
/// oracle writes from the record `Dress` reads — so a column the two sides
/// disagree about shows up as a differing row rather than as a second account of
/// the same item.
///
/// The four items go into the model's clothing folder and the appearance is
/// written last, because `CreateUser` reads both and in that order: the
/// wearables leg takes slot 6 out of the appearance at 1091-1099 and resolves the
/// link it names, and the attachment leg reads the item at point 6 out of the
/// model's tree at 1156 without resolving it.
async fn dress(run: &Run, case: &str, seed: &Value) {
    let model = uuid_of(seed, "model");
    let permissions = seed["permissions"].as_u64().unwrap() as u32;
    let items = seed["items"].as_array().unwrap();
    assert!(!items.is_empty(), "{case}: the recording seeds no items");

    let inventory = run.inventory.service();
    let clothing = inventory
        .get_folder_for_type(model, FOLDER_TYPE_CLOTHING)
        .await
        .unwrap()
        .unwrap_or_else(|| panic!("{case}: the model has no clothing folder to seed into"));

    // `InventoryItemBase`'s constructor stamps `m_creationDate` from the clock
    // (391), so the seeded rows carry a real one rather than a zero the recording
    // would have to canonicalise. None of the four is dumped: every item dump in
    // the replay filters on the case's own principals, and the model owns them.
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i32;

    for item in items {
        let seeded = ItemBase {
            id: uuid_of(item, "inventoryID"),
            owner: model,
            asset_id: uuid_of(item, "assetID"),
            asset_type: item["assetType"].as_i64().unwrap() as i32,
            inv_type: item["invType"].as_i64().unwrap() as i32,
            name: item["inventoryName"].as_str().unwrap().to_string(),
            description: item["inventoryDescription"].as_str().unwrap().to_string(),
            folder: clothing.id,
            creator_id: model.to_string(),
            creator_data: String::new(),
            next_permissions: permissions,
            current_permissions: permissions,
            base_permissions: permissions,
            everyone_permissions: permissions,
            group_permissions: permissions,
            group_id: Uuid::nil(),
            group_owned: false,
            sale_price: 0,
            sale_type: 0,
            flags: item["flags"].as_u64().unwrap() as u32,
            creation_date: stamp,
            experience_id: Uuid::nil(),
        };
        let id = seeded.id;
        assert!(
            inventory.add_item(&seeded).await.unwrap(),
            "{case}: the inventory service refused the seeded item {id}"
        );
    }

    let mut appearance = run
        .avatar
        .service()
        .get_appearance(model)
        .await
        .unwrap()
        .unwrap_or_else(|| panic!("{case}: the model has no appearance"));
    let slot = seed["wearable_slot"].as_i64().unwrap() as usize;
    let layer = AppearanceItem {
        item: uuid_of(seed, "wearable_item"),
        asset: uuid_of(seed, "wearable_asset"),
    };
    appearance.wearables[slot].replace_all(&[layer]);
    // The attachment's asset half is nil because that is what the persistence
    // reader writes: `ToAvatarAppearance` (IAvatarService.cs 398-414) sets the
    // item at `point | 0x80` with `UUID.Zero`, and `AvatarData` stores only the
    // item ids under `_ap_`, so an asset here would not survive the write. The
    // model carries no attachment at the point the seed names — no `_ap_` row of
    // hers appears in any earlier case — so inserting is what the pin's
    // `SetAttachment` (AvatarAppearance.cs 634-665) does with an empty point.
    let point = seed["attach_point"].as_i64().unwrap() as i32;
    assert_ne!(
        point, 0,
        "{case}: the pin's `SetAttachment` refuses point 0"
    );
    appearance.attachments.insert(
        point,
        vec![AppearanceItem {
            item: uuid_of(seed, "attach_item"),
            asset: Uuid::nil(),
        }],
    );
    assert!(
        run.avatar
            .service()
            .set_appearance(model, &appearance)
            .await
            .unwrap(),
        "{case}: the avatar service refused the model's appearance"
    );
}

/// Every attempt of every case against the one set of stores, then the
/// comparison, then the god row.
///
/// `backend` names the engine the two plugin stores are on. The account store is
/// SQLite on both legs — see [`Run::open_sql`] — so its dumps always read
/// `Backend::Sqlite` and the engine reaches only the three that move.
async fn replay(run: &Run, backend: Backend, fixture: &Value) {
    let known: Vec<String> = fixture["known_uuids"]
        .as_array()
        .unwrap()
        .iter()
        .map(|value| value.as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        known.len(),
        34,
        "the recording names thirty-four known uuids"
    );
    let cases = fixture["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 12, "the recording carries twelve cases");

    // The oracle's `started` (Cases.cs 556) is taken before the first case, and every
    // clock column in the file is compared against it.
    let started = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    // Every cell that differs from the recording, collected rather than asserted
    // on the spot so the rule table below can say which rule covers it.
    let mut differences: Vec<Difference> = Vec::new();

    // Pass one: run every attempt in the recording's order against the one set
    // of stores, then take that case's dumps, exactly as `RunCase` (629-722)
    // and `Record` (553-627) do.
    let mut attempts: Vec<Attempt> = Vec::new();
    let mut mine: Vec<Mine> = Vec::new();
    let mut all_folders: Vec<DumpRow> = Vec::new();
    let mut all_items: Vec<DumpRow> = Vec::new();

    for case in cases.iter() {
        let name = case["name"].as_str().unwrap();
        let config = &case["config"];
        let entries = config["CreateDefaultAvatarEntries"].as_bool().unwrap();
        let inventory_kind = config["inventory"].as_str().unwrap();
        let avatar_kind = config["avatar"].as_str().unwrap();
        // Every case names none of the three plugins the pin's own grid ini
        // names, so `CreateUser` takes its `else` arm at 821-825 and warns.
        for key in ["GridService", "AuthenticationService", "GridUserService"] {
            assert_eq!(
                config[key].as_str().unwrap(),
                "absent",
                "{name}: the recording names no {key} plugin"
            );
        }

        let principals: Vec<Uuid> = case["attempts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|attempt| uuid_of(attempt, "principal"))
            .collect();

        let inventory: Option<Arc<dyn UserInventory>> = match inventory_kind {
            "ini" => Some(run.inventory.service() as Arc<dyn UserInventory>),
            "stub-false" => Some(Arc::new(StubbedInventory {
                inner: run.inventory.service(),
                answer_false: true,
            }) as Arc<dyn UserInventory>),
            "stub-throws" => Some(Arc::new(StubbedInventory {
                inner: Arc::clone(&run.throwing),
                answer_false: false,
            }) as Arc<dyn UserInventory>),
            "none" => None,
            other => panic!("{name}: unknown inventory plugin {other}"),
        };
        let avatar: Option<Arc<dyn UserAvatar>> = match avatar_kind {
            "ini" => Some(run.avatar.service() as Arc<dyn UserAvatar>),
            "none" => None,
            other => panic!("{name}: unknown avatar plugin {other}"),
        };

        // `RunCase` seeds before its attempt loop (Cases.cs 631-632), so the
        // twelfth case's model already carries a link wearable and an attached
        // link by the time `CreateUser` reads her appearance.
        if let Some(seed) = case.get("seed") {
            dress(run, name, seed).await;
        }

        for attempt in case["attempts"].as_array().unwrap() {
            let sink = LogSink::new();
            let service = run
                .service(inventory.clone(), avatar.clone(), entries)
                .await;
            // The guard holds the thread-local default for the whole call. No
            // task is spawned inside `create_user`, so every line it writes
            // lands on this thread and in this sink.
            let _default = tracing::subscriber::set_default(sink.clone());
            let outcome = service
                .create_user(
                    Uuid::nil(),
                    NewAccount {
                        principal_id: uuid_of(attempt, "principal"),
                        first_name: attempt["first"].as_str().unwrap().to_string(),
                        last_name: attempt["last"].as_str().unwrap().to_string(),
                        password: "harness-password".to_string(),
                        email: attempt["email"].as_str().unwrap().to_string(),
                        model: attempt["model"].as_str().unwrap().to_string(),
                    },
                )
                .await;
            drop(_default);
            attempts.push(Attempt {
                logged: sink.lines(),
                outcome: match outcome {
                    Ok(Some(account)) => Outcome::Account(account),
                    Ok(None) => Outcome::Null,
                    Err(error) => Outcome::Threw(error.to_string()),
                },
            });
        }

        let first = &case["attempts"][0];
        let accounts = dump(
            &run.account,
            &select(
                Backend::Sqlite,
                "UserAccounts",
                ACCOUNT_COLUMNS,
                &format!(
                    " where FirstName = '{}' and LastName = '{}'",
                    first["first"].as_str().unwrap(),
                    first["last"].as_str().unwrap()
                ),
                &["PrincipalID"],
            ),
            ACCOUNT_COLUMNS,
        )
        .await;
        let folders = dump(
            &run.inventory_dump,
            &select(
                backend,
                "inventoryfolders",
                FOLDER_COLUMNS,
                &where_in(backend, "agentID", &principals),
                &["folderID"],
            ),
            FOLDER_COLUMNS,
        )
        .await;
        let items = dump(
            &run.inventory_dump,
            &select(
                backend,
                "inventoryitems",
                ITEM_COLUMNS,
                &where_in(backend, "avatarID", &principals),
                &["inventoryID"],
            ),
            ITEM_COLUMNS,
        )
        .await;
        let avatars = dump(
            &run.avatar_dump,
            &select(
                backend,
                "Avatars",
                AVATAR_COLUMNS,
                &where_in(backend, "PrincipalID", &principals),
                &["PrincipalID", "Name", "Value"],
            ),
            AVATAR_COLUMNS,
        )
        .await;

        // The four counts the recording carries, checked before canonicalisation
        // so a wrong count reports as a count rather than as a map collision.
        assert_eq!(
            accounts.as_array().unwrap().len(),
            case["counts"]["accounts"].as_u64().unwrap() as usize,
            "{name}: the account rows"
        );
        assert_eq!(
            folders.as_array().unwrap().len(),
            case["counts"]["folders"].as_u64().unwrap() as usize,
            "{name}: the folder rows"
        );
        assert_eq!(
            items.as_array().unwrap().len(),
            case["counts"]["items"].as_u64().unwrap() as usize,
            "{name}: the item rows"
        );
        assert_eq!(
            avatars.as_array().unwrap().len(),
            case["counts"]["avatars"].as_u64().unwrap() as usize,
            "{name}: the appearance rows"
        );

        all_folders.extend(ordered_rows(&folders));
        all_items.extend(ordered_rows(&items));
        mine.push(Mine {
            accounts,
            folders,
            items,
            avatars,
        });
    }

    // The two run-wide maps, over every row the whole run wrote.
    let seed = Placeholders::new(&known);
    let placeholders = Placeholders {
        known: seed.known.clone(),
        folders: number(
            &all_folders,
            "folderID",
            folder_order,
            "generated-",
            &seed.known,
        ),
        items: number(&all_items, "inventoryID", item_order, "item-", &seed.known),
    };

    // Pass two: the comparison, case by case, in the recording's order.
    let mut cursor = 0;
    for (index, case) in cases.iter().enumerate() {
        let name = case["name"].as_str().unwrap();
        let ours = &mine[index];
        for attempt in case["attempts"].as_array().unwrap() {
            let logged = &attempts[cursor];
            cursor += 1;
            compare_outcome(name, attempt, &logged.outcome, started);
            compare_logs(
                name,
                attempt["first"].as_str().unwrap(),
                attempt,
                &logged.logged,
                &placeholders,
            );
        }
        let accounts = canon_accounts(&ours.accounts, started);
        let folders = canon_folders(&ours.folders, &placeholders);
        let items = canon_items(&ours.items, &placeholders, started);
        let avatars = canon_avatars(&ours.avatars, &placeholders);
        assert_eq!(
            counts(accounts.len(), folders.len(), &items, avatars.len()),
            case["counts"],
            "{name}: the counts"
        );
        compare_rows(
            name,
            "accounts",
            &case["accounts"],
            &accounts,
            &mut differences,
        );
        compare_rows(
            name,
            "folders",
            &case["folders"],
            &folders,
            &mut differences,
        );
        compare_rows(name, "items", &case["items"], &items, &mut differences);
        compare_rows(
            name,
            "avatars",
            &case["avatars"],
            &avatars,
            &mut differences,
        );
    }
    assert_eq!(cursor, 13, "the recording carries thirteen attempts");

    // The god row: once for the whole run, not once per construction. The
    // oracle counts it before the first case and after the last (Cases.cs 558
    // and 564) and records both, because the pin's `Interlocked.CompareExchange`
    // at 87 makes exactly one instance the root. Thirteen constructions of the
    // service left this one row.
    let god = fixture["services_god"]["principal"].as_str().unwrap();
    assert_eq!(
        fixture["services_god"]["rows_before_the_first_case"]
            .as_u64()
            .unwrap(),
        0
    );
    assert_eq!(
        fixture["services_god"]["rows_after_the_last_case"]
            .as_u64()
            .unwrap(),
        1
    );
    let god_rows = dump(
        &run.account,
        &select(
            Backend::Sqlite,
            "UserAccounts",
            ACCOUNT_COLUMNS,
            &format!(" where PrincipalID = '{god}'"),
            &["PrincipalID"],
        ),
        ACCOUNT_COLUMNS,
    )
    .await;
    assert_eq!(
        god_rows.as_array().unwrap().len(),
        1,
        "twelve constructions left one god row, not twelve"
    );
    // The recorded god row is one object, not an array, so it is compared
    // directly rather than through `compare_rows` — and it is compared *as
    // recorded*, because the recording is already canonical: its `Created` is
    // the `CanonClock` object (Cases.cs 1103-1108), not the text `Clock()` wrote,
    // and the text is gone. Re-clocking it would mean asking `cell` for a
    // string that is not there. My own row goes through `canon_account_row`, so
    // the two sides meet at the canonical form and what is compared is the
    // digit count and the run-start relation, which is all the pin recorded.
    let recorded_god = ordered(&fixture["services_god"]["row"]);
    let god_rows = canon_accounts(&god_rows, started);
    assert_eq!(god_rows.len(), 1, "the god dump carries one row");
    assert_eq!(
        recorded_god,
        god_rows.into_iter().next().unwrap(),
        "the god row differs"
    );

    // The rule table over every cell that differed. A rule is narrow on purpose —
    // one backend, one table, one column and the two texts — because a wide one
    // is a waiver. Every difference must be covered by exactly one rule and
    // every rule of this backend must fire, the discipline the inventory replay
    // states: a difference no rule covers fails, and a rule that stops firing
    // fails too, because it then waives a difference this run does not have.
    let name = backend.as_str();
    let mut fired = vec![false; RENDERING.len()];
    let mut uncovered: Vec<String> = Vec::new();
    for difference in &differences {
        let hits: Vec<usize> = RENDERING
            .iter()
            .enumerate()
            .filter(|(_, rule)| rule.backend == name && rule.covers(difference))
            .map(|(index, _)| index)
            .collect();
        match hits.as_slice() {
            [index] => fired[*index] = true,
            [] => uncovered.push(format!("{difference}, which no rule covers")),
            _ => uncovered.push(format!(
                "{difference}, which {} rules cover, so the table is not narrow",
                hits.len()
            )),
        }
    }
    assert!(
        uncovered.is_empty(),
        "{name}: {} cells differ from the recording with no declared reason for them:\n{}",
        uncovered.len(),
        uncovered.join("\n")
    );
    for (index, rule) in RENDERING.iter().enumerate() {
        if rule.backend != name {
            continue;
        }
        assert!(
            fired[index],
            "{name}: the rule for {} {} is declared and never fired, so it waives a difference \
             this run does not have: {}",
            rule.table, rule.column, rule.why
        );
    }
}

/// Compare one of the recording's four tables with what this build wrote, and
/// report every cell that differs rather than asserting on the spot, so the rule
/// table at the end of [`replay`] can name the column a difference is in. The
/// row count is still asserted here: a table one row short is a different
/// failure from a cell one column off, and reporting it as the latter would hide
/// it behind rules no schema fact covers.
fn compare_rows(
    case: &str,
    what: &'static str,
    recorded: &Value,
    mine: &[DumpRow],
    differences: &mut Vec<Difference>,
) {
    let recorded = ordered_rows(recorded);
    assert_eq!(
        recorded.len(),
        mine.len(),
        "{case}: {what} carries {} recorded rows and this build wrote {}",
        recorded.len(),
        mine.len()
    );
    for (index, (want, got)) in recorded.into_iter().zip(mine.iter()).enumerate() {
        if want == *got {
            continue;
        }
        // The union of the two key sets, so a column one side lacks is a
        // difference and not an absent comparison. `DumpRow` is a `BTreeMap`, so
        // both sides are already in the same order and the union is sorted by
        // construction on either side alone.
        let mut columns: Vec<&str> = want.keys().map(String::as_str).collect();
        for column in got.keys() {
            let name = column.as_str();
            if !columns.contains(&name) {
                columns.push(name);
            }
        }
        for column in columns {
            if want.get(column) != got.get(column) {
                differences.push(Difference {
                    what,
                    row: index,
                    column: column.to_string(),
                    recorded: text(want.get(column)),
                    mine: text(got.get(column)),
                });
            }
        }
    }
}

/// A cell as the rule table spells it: its text, or the JSON of a cell that is
/// not one, so a null on either side is reported and has to be covered rather
/// than read as an empty string.
fn text(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        other => other.cloned().unwrap_or(Value::Null).to_string(),
    }
}

/// One cell of one row that differs from the recording.
#[derive(Debug)]
struct Difference {
    /// The comparison's name for the table: `accounts`, `folders`, `items` or
    /// `avatars`.
    what: &'static str,
    row: usize,
    /// Owned rather than borrowed from the row: the row is dropped at the end of
    /// the loop iteration that found the difference, and the rule table is
    /// applied after every case has run.
    column: String,
    recorded: String,
    mine: String,
}

impl std::fmt::Display for Difference {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "{what} row {row}, column {column}: the recording carries {recorded:?} and this \
             build {mine:?}",
            what = self.what,
            row = self.row,
            column = self.column,
            recorded = self.recorded,
            mine = self.mine
        )
    }
}

/// A declared difference between what one engine's schema renders for a cell and
/// what the SQLite schema the recording was made over renders for it: the
/// backend, the table, the column, the text the recording carries, the text this
/// engine answers, and the reason.
struct Rule {
    backend: &'static str,
    table: &'static str,
    column: &'static str,
    recorded: &'static str,
    mine: &'static str,
    why: &'static str,
}

impl Rule {
    /// Whether this rule is about this cell. The backend is matched by the
    /// caller, so a rule of one engine cannot cover another's difference.
    fn covers(&self, difference: &Difference) -> bool {
        self.table == difference.what
            && self.column == difference.column.as_str()
            && self.recorded == difference.recorded
            && self.mine == difference.mine
    }
}

/// The cells the two SQL engines render differently from the SQLite fixture the
/// recording was made over, each with its reason.
///
/// Both rows were measured, not guessed. `cargo xtask useraccount service-replay
/// mysql` passed with this table filtered to nothing by the backend, so MySQL
/// renders every cell of every table the recording carries and needs no rule at
/// all; `... postgres` answered exactly one difference, 72 cells — six cases of
/// twelve items each — and nothing else.
///
/// The inventory replay states its one boolean fact differently, by rewriting the
/// spelling in the dump (`inventory_service.rs` 1211-1225), because its recording
/// stores `GroupOwned=1` and so has a *value* to reconcile. This recording stores
/// `groupOwned` 0 on every item, so what is left is the rendering of one bit and a
/// rule names it where a rewrite would hide it.
const RENDERING: &[Rule] = &[Rule {
    backend: "postgres",
    table: "items",
    column: "groupOwned",
    recorded: "0",
    mine: "false",
    why: "TB275. `fixtures/db/postgres/schema.sql` 460 declares `inventoryitems.groupOwned` \
          `boolean` where `fixtures/db/sqlite/XInventoryStore.db` declares it `integer \
          default 0` and `fixtures/db/mysql/schema.sql` 576 `tinyint NOT NULL DEFAULT '0'`, \
          so `cast(... as text)` renders the cell `false` on PostgreSQL and `0` on the other \
          two. The pin stores false for every value an `int` can hold: `PGSQLManager.cs` \
          223-226 binds a boolean column from `value.ToString() == \"true\"` and \
          `XInventoryItem.groupOwned` is an `int` (`IXInventoryData.cs` 63). `pgsql.rs` \
          matches the pin rather than fixing it, which `docs/found/Q28c.md` and D164 record.",
}];

fn compare_outcome(case: &str, attempt: &Value, outcome: &Outcome, started: i64) {
    let recorded = &attempt["outcome"];
    let who = format!(
        "{} {}",
        attempt["first"].as_str().unwrap(),
        attempt["last"].as_str().unwrap()
    );
    match recorded["kind"].as_str().unwrap() {
        "account" => {
            let Outcome::Account(account) = outcome else {
                panic!("{case} {who}: the recording answers an account and this build raised");
            };
            assert_eq!(
                account.principal_id.to_string(),
                recorded["principal"].as_str().unwrap()
            );
            assert_eq!(
                account.scope_id.to_string(),
                recorded["scope"].as_str().unwrap()
            );
            assert_eq!(
                account.user_level,
                recorded["user_level"].as_i64().unwrap() as i32
            );
            assert_eq!(
                account.user_flags,
                recorded["user_flags"].as_i64().unwrap() as i32
            );
            assert_eq!(
                clock(&account.created.to_string(), started),
                recorded["created"],
                "{case} {who}: the created clock"
            );
            let urls: Vec<String> = account
                .service_urls
                .iter()
                .map(|(key, _)| key.clone())
                .collect();
            let recorded_urls: Vec<String> = recorded["service_url_keys"]
                .as_array()
                .unwrap()
                .iter()
                .map(|value| value.as_str().unwrap().to_string())
                .collect();
            assert_eq!(urls, recorded_urls, "{case} {who}: the service url keys");
        }
        "null" => assert!(
            matches!(outcome, Outcome::Null),
            "{case} {who}: the recording answers null and this build answered otherwise"
        ),
        "threw" => match outcome {
            // The recording's `error` carries the .NET exception class and its
            // message, and neither is comparable across the two runtimes: the
            // pin raises `NullReferenceException` where this build answers
            // `StoreError::MissingFolder`, and `SQLiteException("unable to open
            // database file")` where this build's closed pool answers the
            // driver's own error. What is comparable, and what this asserts, is
            // that the call raised at all with something to report. The two
            // shapes the brief names live in the row set and the log lines, and
            // those are compared beside this.
            Outcome::Threw(message) => assert!(
                !message.is_empty(),
                "{case} {who}: the call raised and carried no message"
            ),
            Outcome::Account(_) | Outcome::Null => panic!(
                "{case} {who}: the recording raises and this build answered an account or null"
            ),
        },
        other => panic!("{case}: unknown outcome kind {other}"),
    }
}

fn compare_logs(
    case: &str,
    who: &str,
    attempt: &Value,
    logged: &[(String, String)],
    placeholders: &Placeholders,
) {
    let recorded: Vec<(String, String)> = attempt["logs"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|line| {
            let message = line["message"].as_str()?;
            ported(message).then(|| {
                (
                    line["level"].as_str().unwrap().to_string(),
                    placeholders.canon_text(message),
                )
            })
        })
        .collect();
    let mine: Vec<(String, String)> = logged
        .iter()
        .filter(|(_, message)| ported(message))
        .map(|(level, message)| (level.clone(), placeholders.canon_text(message)))
        .collect();
    assert_eq!(mine, recorded, "{case} {who}: the log lines differ");
}

/// `CanonClock` over one account row. `NormalizeCase` re-sorts only folders and
/// items, so the account rows keep their dump order (1109-1122 is applied to
/// `folders` and `items` alone).
fn canon_account_row(mut row: DumpRow, started: i64) -> DumpRow {
    let created = cell(&row, "Created").to_string();
    row.insert("Created".to_string(), clock(&created, started));
    row
}

fn canon_accounts(rows: &Value, started: i64) -> Vec<DumpRow> {
    ordered_rows(rows)
        .into_iter()
        .map(|row| canon_account_row(row, started))
        .collect()
}

/// `NormalizeCase` (1136-1220) over the folder rows: the three id columns through
/// the folder map, then `SortedCopy` by the canonical `folderID` (1368-1381).
fn canon_folders(rows: &Value, placeholders: &Placeholders) -> Vec<DumpRow> {
    let mut canon: Vec<DumpRow> = ordered_rows(rows)
        .into_iter()
        .map(|mut row| {
            for field in ["folderID", "agentID", "parentFolderID"] {
                let value = cell(&row, field).to_string();
                let canonical = placeholders.canon_in(&value, &placeholders.folders, "folder");
                row.insert(field.to_string(), Value::String(canonical));
            }
            row
        })
        .collect();
    canon.sort_by(|a, b| cell(a, "folderID").cmp(cell(b, "folderID")));
    canon
}

/// The item rows: `inventoryID` and `assetID` through the item map,
/// `parentFolderID` through the folder map, the three owner columns required to
/// be known, and `creationDate` through `Clock`.
fn canon_items(rows: &Value, placeholders: &Placeholders, started: i64) -> Vec<DumpRow> {
    let mut canon: Vec<DumpRow> = ordered_rows(rows)
        .into_iter()
        .map(|mut row| {
            for field in ["inventoryID", "assetID"] {
                let value = cell(&row, field).to_string();
                let canonical = placeholders.canon_in(&value, &placeholders.items, "item");
                row.insert(field.to_string(), Value::String(canonical));
            }
            let parent = cell(&row, "parentFolderID").to_string();
            let canonical = placeholders.canon_in(&parent, &placeholders.folders, "folder");
            row.insert("parentFolderID".to_string(), Value::String(canonical));
            for field in ["groupID", "avatarID", "experienceID"] {
                let value = cell(&row, field).to_string();
                assert!(
                    placeholders.known.contains(&value),
                    "an item uuid {value} is neither known nor generated"
                );
            }
            let creation = cell(&row, "creationDate").to_string();
            row.insert("creationDate".to_string(), clock(&creation, started));
            row
        })
        .collect();
    canon.sort_by(|a, b| cell(a, "inventoryID").cmp(cell(b, "inventoryID")));
    canon
}

/// `CanonAvatarValue` (1243-1256): the wearable rows' `Value` is `<item>:<asset>`,
/// with the item half through the item map. The principal must be known. The
/// rows keep their dump order, because `NormalizeCase` re-sorts only folders and
/// items.
fn canon_avatars(rows: &Value, placeholders: &Placeholders) -> Vec<DumpRow> {
    ordered_rows(rows)
        .into_iter()
        .map(|mut row| {
            let principal = cell(&row, "PrincipalID").to_string();
            assert!(
                placeholders.known.contains(&principal),
                "an avatar uuid {principal} is not one of this file's"
            );
            if let Value::String(value) = row.get("Value").cloned().unwrap_or(Value::Null) {
                row.insert(
                    "Value".to_string(),
                    Value::String(placeholders.canon_text(&value)),
                );
            }
            row
        })
        .collect()
}

// ── the two shapes the recording does not separate ────────────────────────────

/// Two creations of one name at once.
///
/// The recording reaches a duplicate only sequentially, as `duplicate-user`, so
/// this shape is derived from the pin and not read off it. `CreateUser`
/// (767-854) takes no lock between the name check at 772-778 and the insert at
/// 791, and the committed schema carries no unique index on (FirstName,
/// LastName): `fixtures/db/sqlite/UserAccount.db` indexes `UserAccounts` on
/// `PrincipalID` alone. Two calls that both read the name before either writes
/// therefore both store, and the pin leaves two rows and two complete trees.
/// `duplicate-user` is the other interleaving — the second call arrives after
/// the first committed and is refused at 777, leaving one row and one tree.
///
/// Which of the two a run gets is the test runtime's and not the port's, so what
/// is asserted is what both interleavings share: the rows and the trees agree in
/// both directions, every row's principal holds the complete tree that
/// `default-entries-on` records, and no creation raised.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn two_creations_of_one_name_leave_a_row_and_its_tree_together() {
    install_a_global_subscriber();
    let run = Run::open().await;
    let service = run
        .service(
            Some(run.inventory.service() as Arc<dyn UserInventory>),
            Some(run.avatar.service() as Arc<dyn UserAvatar>),
            true,
        )
        .await;

    let racing = [Uuid::new_v4(), Uuid::new_v4()];
    let new_account = |principal_id: Uuid| NewAccount {
        principal_id,
        first_name: "Race".to_string(),
        last_name: "Creations".to_string(),
        password: "harness-password".to_string(),
        email: format!("{principal_id}@example.test"),
        model: String::new(),
    };
    let (first, second) = tokio::join!(
        service.create_user(Uuid::nil(), new_account(racing[0])),
        service.create_user(Uuid::nil(), new_account(racing[1])),
    );

    // Neither raised. A healthy store answers, and the pin's only refusal on
    // this path is the name check at 772-778, which answers null at 777.
    let mut stored = Vec::new();
    for outcome in [first, second] {
        match outcome {
            Ok(Some(account)) => stored.push(account.principal_id),
            Ok(None) => {}
            Err(error) => panic!("a concurrent creation raised: {error}"),
        }
    }
    assert!(
        !stored.is_empty(),
        "both concurrent creations were refused, so nothing was stored at all"
    );

    let rows = dump(
        &run.account,
        &select(
            Backend::Sqlite,
            "UserAccounts",
            ACCOUNT_COLUMNS,
            " where FirstName = 'Race' and LastName = 'Creations'",
            &["PrincipalID"],
        ),
        ACCOUNT_COLUMNS,
    )
    .await;
    let rows = ordered_rows(&rows);
    assert!(
        (1..=2).contains(&rows.len()),
        "two creations of one name left {} account rows, where the pin leaves one \
         when the second arrives after the first committed and two when both read \
         the name first",
        rows.len()
    );
    let stored_ids: Vec<String> = rows
        .iter()
        .map(|row| cell(row, "PrincipalID").to_string())
        .collect();
    for principal in &stored {
        assert!(
            stored_ids.contains(&principal.to_string()),
            "a creation answered an account whose row is not in UserAccounts"
        );
    }

    // Every row in the two stores and not only the rows of the principals that
    // got an account row: a tree beside a principal with no row is the one shape
    // this must not leave.
    let folder_rows = ordered_rows(
        &dump(
            &run.inventory_dump,
            &select(
                Backend::Sqlite,
                "inventoryfolders",
                FOLDER_COLUMNS,
                "",
                &["folderID"],
            ),
            FOLDER_COLUMNS,
        )
        .await,
    );
    let item_rows = ordered_rows(
        &dump(
            &run.inventory_dump,
            &select(
                Backend::Sqlite,
                "inventoryitems",
                ITEM_COLUMNS,
                "",
                &["inventoryID"],
            ),
            ITEM_COLUMNS,
        )
        .await,
    );
    let avatar_rows = ordered_rows(
        &dump(
            &run.avatar_dump,
            &select(
                Backend::Sqlite,
                "Avatars",
                AVATAR_COLUMNS,
                "",
                &["PrincipalID"],
            ),
            AVATAR_COLUMNS,
        )
        .await,
    );

    assert_eq!(
        owners(&folder_rows, "agentID"),
        stored_ids,
        "the folders belong to principals that have no account row"
    );
    assert_eq!(
        owners(&item_rows, "avatarID"),
        stored_ids,
        "the items belong to principals that have no account row"
    );
    assert_eq!(
        owners(&avatar_rows, "PrincipalID"),
        stored_ids,
        "the appearance rows belong to principals that have no account row"
    );

    for principal in &stored_ids {
        let owned_items: Vec<DumpRow> = item_rows
            .iter()
            .filter(|row| cell(row, "avatarID") == principal.as_str())
            .cloned()
            .collect();
        assert_eq!(
            counts(
                1,
                folder_rows
                    .iter()
                    .filter(|row| cell(row, "agentID") == principal.as_str())
                    .count(),
                &owned_items,
                avatar_rows
                    .iter()
                    .filter(|row| cell(row, "PrincipalID") == principal.as_str())
                    .count(),
            ),
            json!({"accounts": 1, "folders": 22, "items": 12, "links": 6, "avatars": 10}),
            "the tree of {principal} is not the complete one `default-entries-on` records"
        );
    }

    run.close().await;
}

/// The crash between the account row and the folders, which the recording
/// carries as `inventory-throws` and as nothing after it.
///
/// `CreateUser` stores the row at 791 and only then reaches `CreateUserInventory`
/// (827-831), so an exception from the store escapes to the caller with the row
/// in place: the account exists with no folders, no items and no appearance. What
/// the pin leaves behind is a row that a *second* attempt finds — the name check
/// at 772-778 answers it and `CreateUser` returns null at 777, which is how
/// `duplicate-user` reads. Both halves are asserted here: the shape of the crash,
/// and that a later attempt over a healthy store sees the row and stores nothing
/// beside it.
#[tokio::test]
async fn a_crash_between_the_account_row_and_the_folders_leaves_the_account() {
    install_a_global_subscriber();
    let run = Run::open().await;

    // The store that raises: a real `InventoryService` over its own copy of the
    // schema whose pool was closed before the attempt, so what escapes is the
    // driver's own error and not a test's opinion about one.
    let crashing = run
        .service(
            Some(Arc::clone(&run.throwing) as Arc<dyn UserInventory>),
            Some(run.avatar.service() as Arc<dyn UserAvatar>),
            true,
        )
        .await;
    let principal = Uuid::new_v4();
    let outcome = crashing
        .create_user(
            Uuid::nil(),
            NewAccount {
                principal_id: principal,
                first_name: "Crash".to_string(),
                last_name: "Between".to_string(),
                password: "harness-password".to_string(),
                email: format!("{principal}@example.test"),
                model: String::new(),
            },
        )
        .await;
    let error = match outcome {
        Err(error) => error.to_string(),
        Ok(Some(account)) => {
            panic!("the crash answered an account: {}", account.principal_id)
        }
        Ok(None) => panic!("the crash was refused as a duplicate, so no row was stored"),
    };
    assert!(!error.is_empty(), "the store raised without a message");

    let rows = dump(
        &run.account,
        &select(
            Backend::Sqlite,
            "UserAccounts",
            ACCOUNT_COLUMNS,
            " where FirstName = 'Crash' and LastName = 'Between'",
            &["PrincipalID"],
        ),
        ACCOUNT_COLUMNS,
    )
    .await;
    let rows = ordered_rows(&rows);
    assert_eq!(
        rows.len(),
        1,
        "the account row stored at 791 did not survive the crash"
    );
    assert_eq!(
        cell(&rows[0], "PrincipalID"),
        principal.to_string(),
        "the row that survived is not the crashed one"
    );

    assert_empty_stores(&run).await;

    // The row is the one a second attempt finds. Over a healthy store now, so a
    // refusal can only come from the name check at 772-778.
    let retry = run
        .service(
            Some(run.inventory.service() as Arc<dyn UserInventory>),
            Some(run.avatar.service() as Arc<dyn UserAvatar>),
            true,
        )
        .await;
    let second = retry
        .create_user(
            Uuid::nil(),
            NewAccount {
                principal_id: Uuid::new_v4(),
                first_name: "Crash".to_string(),
                last_name: "Between".to_string(),
                password: "harness-password".to_string(),
                email: "crash.between@example.test".to_string(),
                model: String::new(),
            },
        )
        .await;
    assert!(
        matches!(second, Ok(None)),
        "a second attempt did not take the refusal at 777"
    );

    // And it stored nothing: still one row, still no tree.
    let rows = dump(
        &run.account,
        &select(
            Backend::Sqlite,
            "UserAccounts",
            ACCOUNT_COLUMNS,
            " where FirstName = 'Crash' and LastName = 'Between'",
            &["PrincipalID"],
        ),
        ACCOUNT_COLUMNS,
    )
    .await;
    assert_eq!(
        ordered_rows(&rows).len(),
        1,
        "the refusal stored a second row beside the crashed one"
    );
    assert_empty_stores(&run).await;

    run.close().await;
}

/// The three stores carry nothing at all: no folder, no item, no appearance row.
/// Used where a crash must leave the account and nothing else.
async fn assert_empty_stores(run: &Run) {
    // Annotated so the three `order` literals coerce to the slice `select` takes
    // rather than staying three one-element arrays.
    let stores: [(&Pool, &str, &[&str], &[&str]); 3] = [
        (
            &run.inventory_dump,
            "inventoryfolders",
            FOLDER_COLUMNS,
            &["folderID"],
        ),
        (
            &run.inventory_dump,
            "inventoryitems",
            ITEM_COLUMNS,
            &["inventoryID"],
        ),
        (
            &run.avatar_dump,
            "Avatars",
            AVATAR_COLUMNS,
            &["PrincipalID"],
        ),
    ];
    for (pool, table, columns, order) in stores {
        let rows = dump(
            pool,
            &select(pool.backend(), table, columns, "", order),
            columns,
        )
        .await;
        assert_eq!(
            rows.as_array().unwrap().len(),
            0,
            "{table} carries a row where the crash must leave none"
        );
    }
}

/// The distinct values of one owner column, sorted, so a set of them can be
/// compared against the set of principals that got an account row.
fn owners(rows: &[DumpRow], column: &str) -> Vec<String> {
    let mut values: Vec<String> = rows
        .iter()
        .map(|row| cell(row, column).to_string())
        .collect();
    values.sort();
    values.dedup();
    values
}

/// A model whose stored appearance does not decode — the null path at
/// `UserAccountService.cs` 1010-1016, which no recorded case carries.
///
/// The pin's `ToAvatarAppearance` parses the stored rows inside the `try` that
/// opens at `IAvatarService.cs` 281 and answers null from its catch at
/// 452-456 when a row fails to parse — `Int32.Parse(Data["Serial"])` at
/// 285-286 is one such parse, and this test corrupts that one row, which both
/// runtimes read the same way. `EstablishAppearance` then treats the null as
/// "no established appearance": the warning at 1013, whose opening bracket the
/// pin omits and TB430 records, `CreateDefaultAppearanceEntries`, and a return
/// that skips the "Finished" debug at 1031 and leaves `CreateUser`'s success
/// log at 850 to run. An absent row is the other path — `Data.Count == 0` at
/// 278-279 answers the six defaults — which is the recording's
/// `model-no-appearance` case and stays untouched here.
///
/// The expected log sequence is the recording's `model-one-word` case with the
/// invalid-name warning replaced by the one at 1013, and the expected counts
/// are `default-entries-on`'s. The recording does not grow a case for this
/// one: `docs/found/Q813.md` line 26 registers the decision, the oracle and
/// its fixture being Q813a's verified artifact.
#[tokio::test]
async fn a_model_whose_appearance_does_not_decode_falls_back_to_ruth() {
    install_a_global_subscriber();
    let run = Run::open().await;
    let service = run
        .service(
            Some(run.inventory.service() as Arc<dyn UserInventory>),
            Some(run.avatar.service() as Arc<dyn UserAvatar>),
            true,
        )
        .await;

    // The model first, over a service with both plugins and the flag, so her
    // tree is the recording's full one and her `Avatars` rows carry a `Serial`
    // to corrupt. Her lines go to the global sink and not to the one below.
    let model = Uuid::new_v4();
    let stored = service
        .create_user(
            Uuid::nil(),
            NewAccount {
                principal_id: model,
                first_name: "Mara".to_string(),
                last_name: "Broken".to_string(),
                password: "harness-password".to_string(),
                email: format!("{model}@example.test"),
                model: String::new(),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        stored.expect("the model was not stored").principal_id,
        model
    );

    // One stored row that does not parse. The pin throws inside its `try` and
    // answers null; this build's decoder answers `malformed`, which
    // `to_appearance` maps to `None` (`avatar/appearance.rs` 175-178).
    let corrupted =
        sqlx::query("UPDATE Avatars SET Value = ?1 WHERE PrincipalID = ?2 AND Name = ?3")
            .bind("not-an-int32")
            .bind(model.to_string())
            .bind("Serial")
            .execute(run.avatar_dump.sqlite().expect("a SQLite pool"))
            .await
            .unwrap();
    assert_eq!(
        corrupted.rows_affected(),
        1,
        "the model carries no Serial row to corrupt"
    );

    // The destination, under a sink of its own. No task is spawned inside
    // `create_user`, so every line it writes lands on this thread and in this
    // sink, the way the replay's per-attempt guard holds one.
    let destination = Uuid::new_v4();
    let sink = LogSink::new();
    let _default = tracing::subscriber::set_default(sink.clone());
    let outcome = service
        .create_user(
            Uuid::nil(),
            NewAccount {
                principal_id: destination,
                first_name: "Dee".to_string(),
                last_name: "Fallback".to_string(),
                password: "harness-password".to_string(),
                email: format!("{destination}@example.test"),
                model: "Mara Broken".to_string(),
            },
        )
        .await;
    drop(_default);

    // The FIX itself: success with the account returned. Before it this call
    // answered `StoreError::Row("the model's appearance rows do not decode")`,
    // which the HTTP create maps to `Outcome::Failure` after the account row
    // was already stored.
    let account = match outcome {
        Ok(Some(account)) => account,
        Ok(None) => panic!("the creation was refused as a duplicate"),
        Err(error) => panic!("the decode failure escaped create_user: {error}"),
    };
    assert_eq!(account.principal_id, destination);

    // The seven account-service lines, in order: the home-region warning and
    // the inventory debug beside it, the establishing debug, the warning at
    // 1013 — the tag's opening bracket missing, as the pin writes it — the two
    // default-entries debugs, and the success log at 850. Exact equality is
    // also the absence proof: no "Finished establishing appearance" (the pin
    // returns at 1016 before the debug at 1031) and no "Error transferring
    // appearance", the transfer never running.
    let logged: Vec<(String, String)> = sink
        .lines()
        .into_iter()
        .filter(|(_, message)| message.contains("USER ACCOUNT SERVICE"))
        .collect();
    assert_eq!(
        logged,
        vec![
            (
                "Warning".to_string(),
                "[USER ACCOUNT SERVICE]: Unable to retrieve default home region for account Dee \
                 Fallback"
                    .to_string()
            ),
            (
                "Debug".to_string(),
                "[USER ACCOUNT SERVICE]: Created user inventory for Dee Fallback".to_string()
            ),
            (
                "Debug".to_string(),
                format!(
                    "[USER ACCOUNT SERVICE]: Establishing new appearance for {destination} - \
                     Mara Broken"
                )
            ),
            (
                "Warning".to_string(),
                format!(
                    "USER ACCOUNT SERVICE]: Requested model 'Mara Broken' does not have an \
                     established appearance. Falling back to Ruth for {destination}"
                )
            ),
            (
                "Debug".to_string(),
                format!(
                    "[USER ACCOUNT SERVICE]: Creating default appearance items for {destination}"
                )
            ),
            (
                "Debug".to_string(),
                format!(
                    "[USER ACCOUNT SERVICE]: Creating default avatar entries for {destination}"
                )
            ),
            (
                "Information".to_string(),
                format!(
                    "[USER ACCOUNT SERVICE]: Account Dee Fallback {destination} created \
                     successfully"
                )
            ),
        ],
        "the null path at UserAccountService.cs 1010-1016 did not log the pin's lines"
    );

    // Both trees are the recording's full one: the destination's from the
    // fallback, the model's untouched beside it.
    let folder_rows = ordered_rows(
        &dump(
            &run.inventory_dump,
            &select(
                Backend::Sqlite,
                "inventoryfolders",
                FOLDER_COLUMNS,
                "",
                &["folderID"],
            ),
            FOLDER_COLUMNS,
        )
        .await,
    );
    let item_rows = ordered_rows(
        &dump(
            &run.inventory_dump,
            &select(
                Backend::Sqlite,
                "inventoryitems",
                ITEM_COLUMNS,
                "",
                &["inventoryID"],
            ),
            ITEM_COLUMNS,
        )
        .await,
    );
    let avatar_rows = ordered_rows(
        &dump(
            &run.avatar_dump,
            &select(
                Backend::Sqlite,
                "Avatars",
                AVATAR_COLUMNS,
                "",
                &["PrincipalID"],
            ),
            AVATAR_COLUMNS,
        )
        .await,
    );
    for principal in [model, destination] {
        let principal = principal.to_string();
        let owned_items: Vec<DumpRow> = item_rows
            .iter()
            .filter(|row| cell(row, "avatarID") == principal.as_str())
            .cloned()
            .collect();
        assert_eq!(
            counts(
                1,
                folder_rows
                    .iter()
                    .filter(|row| cell(row, "agentID") == principal.as_str())
                    .count(),
                &owned_items,
                avatar_rows
                    .iter()
                    .filter(|row| cell(row, "PrincipalID") == principal.as_str())
                    .count(),
            ),
            json!({"accounts": 1, "folders": 22, "items": 12, "links": 6, "avatars": 10}),
            "the tree of {principal} is not the complete one `default-entries-on` records"
        );
    }

    // And the model's own row is still the corrupt one: the fallback wrote the
    // destination's appearance and touched nothing of hers.
    let model_id = model.to_string();
    let serial: Vec<DumpRow> = avatar_rows
        .iter()
        .filter(|row| {
            cell(row, "PrincipalID") == model_id.as_str() && cell(row, "Name") == "Serial"
        })
        .cloned()
        .collect();
    assert_eq!(serial.len(), 1, "the model's Serial row is gone");
    assert_eq!(
        cell(&serial[0], "Value"),
        "not-an-int32",
        "the fallback rewrote the model's own row"
    );

    run.close().await;
}
