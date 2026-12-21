// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The PostgreSQL half of the profiles tests: the two-way cross-read against the
//! pinned `PGSQLUserProfilesData`, and the answers that differ from SQLite.
//!
//! `cargo xtask profiles cross postgres` runs this against the shared PostgreSQL
//! server the other cross-reads use, with `FERROAN_PROFILES_ORACLE` and
//! `FERROAN_PROFILES_POSTGRES_CROSS=1` set; without the gate it says so on
//! stderr and passes, as the other stores' cross-reads do. With the gate set an
//! unset or empty oracle path fails rather than skipping, because the task that
//! set the gate built the oracle first and reads a zero exit as the cross-read
//! having run.
//!
//! Every expectation here was recorded by the C# side at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`. The pinned plugin writes and
//! reads, and Npgsql — the driver that plugin opens, not sqlx — dumps the six
//! `UserProfiles` tables with each cell's CLR type beside it. Rust never records
//! its own answer and compares it with itself, and no assertion below is taken
//! from a reading of the C# source; `docs/found/Q34c.md` carries the probe
//! registry each number came from.
//!
//! The five behaviours the P1.11c row names each get a phase of their own: the
//! preference insert that never runs, the app-data insert appended to the select
//! — unreachable on this backend, so both app-data operations answer false — the
//! pick description fallback that is computed and never read together with the
//! `gatekeeper` the read never looks at, the lower-cased stored email, and the
//! `pickuuid` that is a real OSD UUID. The three upserts carrying no `WHERE` on
//! their UPDATE get a phase too, in both of its shapes: over one existing row a
//! write re-keys it, and over two the shared key trips the table's own
//! constraint and the write lands nothing.
//!
//! The rows are scoped to the ids the runs own — every one in the `34c00000-`
//! family except the bounds test's `534c0000-` — and the cleanup deletes exactly
//! those rows before and after every phase, so the run neither leaves its rows
//! behind nor touches a row another writer owns. Before the first write the six
//! tables are counted for rows outside both families and the run refuses rather
//! than re-key a stranger's row: the UPDATE inside each upsert has no `WHERE`, so
//! on this backend one write reaches every row of its table whatever the creator.
//! The six tables' counts are compared around the whole of the cross-read, so the
//! shared server is provably left as found.
//!
//! The comparison leaves out `member`, which is `OSD.SerializeMembers`' text:
//! that wire form belongs to P1.11d and P1.11e. What is compared is the complete
//! `fields` record of every model, the `found` and `result` of every read, every
//! row of every table with its CLR types, and the answer each write gave. The two
//! failure messages the pin records on its read paths are compared against the
//! constants in [`super::store_pgsql`]; a write's failure message is the server's
//! own text, which depends on the connection string's `Include Error Detail` key,
//! so the refusal is asserted through the answer and the untouched rows instead
//! and its measured text is in `docs/found/Q34c.md`.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use ferroan_db::Pool;
use serde_json::{Value, json};
use sqlx::Row;
use tokio::sync::Mutex;

use super::model::{
    UserAppData, UserClassifiedAdd, UserPreferences, UserProfileNotes, UserProfilePick,
    UserProfileProperties,
};
use super::service::ProfilesService;
use super::store::{MAX_LIST_BYTES, MAX_LIST_ROWS, MAX_ROW_TEXT_BYTES, ProfilesStore, StoreError};
use super::store_pgsql::{
    APP_DATA_UUID_PARAMETER_FAILURE, PREFERENCE_MISS_FAILURE, avatar_notes_sql,
    avatar_properties_sql, classified_info_sql, pick_info_sql,
};
use super::tests::{bounds, refuse_count, uuid};
use super::wire::{Osd, serialize_json_string};

/// The zero UUID, which is what a model's uuid fields initialise to and what a
/// read over no row leaves there.
const ZERO_UUID: &str = "00000000-0000-0000-0000-000000000000";

// ------------------------------------------------------------ owned ids
//
// One creator and user id carries every row the cross-read writes, because the
// dump scopes each table by the owner column and the upserts' `WHERE`-less
// UPDATE reaches the whole table. The ids a row is *keyed* by are separate, and
// the re-key and refusal phases turn on that difference.

/// The creator and the user every phase writes for.
const C: &str = "34c00000-0000-4000-8000-000000000001";
/// A creator with no rows of its own, so the list reads and the pick read are
/// shown to be scoped rather than merely to answer.
const OTHER: &str = "34c00000-0000-4000-8000-000000000002";
/// The two note targets the script writes: one it leaves a note for, one whose
/// note it deletes.
const T_NOTE: &str = "34c00000-0000-4000-8000-000000000003";
const T_NOTE_TWO: &str = "34c00000-0000-4000-8000-000000000004";

/// The ad the script writes, which `classified_info` reads back, and the ad the
/// script's delete names. The delete's row was never inserted — the script writes
/// one ad — so the delete answers true over no row, which is the shape that
/// separates this backend from SQLite's TB312.
const AD_ONE: &str = "34c00000-0000-4000-8000-000000000005";
const AD_TWO: &str = "34c00000-0000-4000-8000-000000000006";

/// The re-key phase: the row seeded by hand, and the id the write re-keys it to.
const AD_SEED: &str = "34c00000-0000-4000-8000-000000000007";
const AD_WRITE: &str = "34c00000-0000-4000-8000-000000000008";
/// The refusal phase's two seeded rows, both of which the write leaves alone.
const AD_ROW_A: &str = "34c00000-0000-4000-8000-000000000009";
const AD_ROW_B: &str = "34c00000-0000-4000-8000-00000000000a";

/// The pick the script writes, which `pick_info` reads back.
const PICK_ONE: &str = "34c00000-0000-4000-8000-00000000000b";
const PICK_SEED: &str = "34c00000-0000-4000-8000-00000000000c";
const PICK_WRITE: &str = "34c00000-0000-4000-8000-00000000000d";
const PICK_ROW_A: &str = "34c00000-0000-4000-8000-00000000000e";
const PICK_ROW_B: &str = "34c00000-0000-4000-8000-00000000000f";
/// The row the description-fallback phase seeds: an empty `description` and a
/// `gatekeeper` an outside writer put there, because the plugin's own INSERT
/// omits the column and its read never looks at it.
const PICK_DESC: &str = "34c00000-0000-4000-8000-000000000010";

/// The notes phase's three targets: the one row it re-keys, and the two it
/// refuses over.
const NOTE_SEED: &str = "34c00000-0000-4000-8000-000000000011";
const NOTE_WRITE: &str = "34c00000-0000-4000-8000-000000000012";
const NOTE_ROW_A: &str = "34c00000-0000-4000-8000-000000000013";
const NOTE_ROW_B: &str = "34c00000-0000-4000-8000-000000000014";

/// The conversion phase's five rows: the control that fills completely, and the
/// four whose stored value 270-272 refuse or truncate. None of the three columns
/// they differ in is writable through the store — `UserClassifiedAdd.Flags` is a
/// `u8` and `Category` an `int` — so each is seeded the way an outside writer
/// would seed it, which is the only way a row the pin refuses can exist here.
const CV_CONTROL: &str = "34c00000-0000-4000-8000-000000000015";
const CV_FLAGS_BIG: &str = "34c00000-0000-4000-8000-000000000016";
const CV_FLAGS_NEG: &str = "34c00000-0000-4000-8000-000000000017";
const CV_CATEGORY_WORD: &str = "34c00000-0000-4000-8000-000000000018";
const CV_PRICE_BIG: &str = "34c00000-0000-4000-8000-000000000019";

/// The `profilePartner` the profile-update phase seeds: an owned id neither write
/// can produce, so the column's assertion below can fail.
/// [`UserProfileProperties::new`] leaves `partner_id` at the nil UUID, which is
/// what seeding this column to `ZERO_UUID` would have made it: a write that named
/// the column and stored the model's default would then dump the same nil the
/// seed held and the assertion would pass. [`seed_profile_for_the_updates`]
/// seeds this instead.
const PARTNER_SEED: &str = "34c00000-0000-4000-8000-00000000001a";

/// Every `classified_info*` key [`read_all`] answers, and the oracle reads the
/// body's own keys with that prefix rather than a list of its own. This is the
/// Rust side's half of that contract: a key the plugin answers and this list
/// omits compares a present answer against a missing one and fails, which is the
/// direction a mistake should fail in.
const CONVERSION_KEYS: [&str; 7] = [
    "classified_info",
    "classified_info_two",
    "classified_info_control",
    "classified_info_flags_big",
    "classified_info_flags_neg",
    "classified_info_category_word",
    "classified_info_price_big",
];

/// The app-data phase's tag. `userdata` can never hold a row on this backend, so
/// the tag names a read that is refused rather than a row.
const TAG: &str = "tag-one";

/// Value-only ids: a parcel, a snapshot and a profile image. None is ever a scope
/// column of an assertion, so none needs to be in an owned family.
const PARCEL: &str = "77777777-7777-4777-8777-777777777777";
const SNAPSHOT: &str = "88888888-8888-4888-8888-888888888888";
const IMAGE: &str = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";

/// The lower-casing phase's email and its two spellings. The À measures the
/// non-ASCII lower-casing through both sides, as P1.11b's phase does: every
/// culture the pin can run and Rust's `to_lowercase` agree on it.
const L_EMAIL: &str = "Ànother@MiXeD.NET";
const L_STORED: &str = "ànother@mixed.net";
/// The mixed-case email the phase seeds, which the write's lower-casing at 944
/// replaces and the read at 899 would have answered as it stands.
const L_SEEDED: &str = "Keep@Case.COM";

/// The bounds test's creator and its eight row ids: an oversized row and an
/// ordinary control for each of the four reads that decode a `text` column.
const B_CREATOR: &str = "534c0000-0000-4000-8000-0000000000b1";
const B_AD: &str = "534c0000-0000-4000-8000-0000000000b2";
const B_AD_OK: &str = "534c0000-0000-4000-8000-0000000000b3";
const B_NOTE: &str = "534c0000-0000-4000-8000-0000000000b4";
const B_NOTE_OK: &str = "534c0000-0000-4000-8000-0000000000b5";
const B_PICK: &str = "534c0000-0000-4000-8000-0000000000b6";
const B_PICK_OK: &str = "534c0000-0000-4000-8000-0000000000b7";
const B_PROFILE: &str = "534c0000-0000-4000-8000-0000000000b8";
const B_PROFILE_OK: &str = "534c0000-0000-4000-8000-0000000000b9";
/// The control row beside the zero-`pickuuid` one: the read reaches both, so the
/// member's absence is the zero UUID's and not the read's.
const B_PICK_ZERO: &str = "534c0000-0000-4000-8000-0000000000ba";

/// The list-bounds phase's eight creators: one per bound per table, so no case
/// meets a row another seeded and the cleanup takes all eight with the family.
const LB_ROWS: &str = "534c0000-0000-4000-8000-0000000000c1";
const LB_ROWS_OVER: &str = "534c0000-0000-4000-8000-0000000000c2";
const LB_BYTES: &str = "534c0000-0000-4000-8000-0000000000c3";
const LB_BYTES_OVER: &str = "534c0000-0000-4000-8000-0000000000c4";
const LB_PICKS: &str = "534c0000-0000-4000-8000-0000000000c5";
const LB_PICKS_OVER: &str = "534c0000-0000-4000-8000-0000000000c6";
const LB_PICK_BYTES: &str = "534c0000-0000-4000-8000-0000000000c7";
const LB_PICK_BYTES_OVER: &str = "534c0000-0000-4000-8000-0000000000c8";

/// Where each list-bounds case's row uuids start. The twelve hex digits of the
/// last group are `lpad(to_hex(base + n), 12, '0')`, and every base is far above
/// the `b1`-`c8` the constants above occupy, so no generated uuid collides with a
/// hand-written one in either family.
fn lb_base(case: usize) -> i64 {
    1_048_576 * (case as i64 + 1)
}

/// PostgreSQL's `text` is unbounded where its `varchar(n)` is not, so
/// `profiles.row-bytes` is reachable one row at a time on this backend and only
/// here: the four reads that decode a `text` column are the ones it reaches.
/// This is the published number, written out and deliberately **not** taken from
/// `store.rs` — a seed sized from the constant it checks cannot see the constant
/// move, which is how the SQLite byte bound's mutation stayed green.
const DOCUMENTED_MAX_ROW_TEXT_BYTES: usize = 1024 * 1024;

/// The two list bounds as `docs/LIMITS.md` publishes them, written out rather
/// than taken from `store.rs`, for the reason the row-bytes constant above gives:
/// a seed sized from the constant it checks cannot see the constant move.
const DOCUMENTED_MAX_LIST_ROWS: usize = 4096;
const DOCUMENTED_MAX_LIST_BYTES: usize = 1024 * 1024;

/// The characters a canonical `Uuid` renders to, which is what the list reads
/// charge beside the name. Both list reads charge this and no more, so on this
/// backend a row's byte charge is 291 and the byte bound is reached by count.
const UUID_TEXT_LEN: usize = 36;

/// One lock across the two PostgreSQL tests, because they share one server.
///
/// Cargo runs the tests of one binary in parallel by default, and both of these
/// delete by id family and compare whole-table counts around themselves. Without
/// the lock the bounds test's eight megabyte seeds are deleted underneath the
/// cross-read's reads and the cross-read's rows underneath the bounds test's, and
/// each count comparison then fails for rows neither test wrote while each read
/// finds the row it seeded gone. [`super::tests::bounds`] is not enough on its
/// own: it guards the process-global refuse counters, not the tables. The xtask
/// runs one test by name and so never meets this, but
/// `cargo test -p ferroan-services --lib profiles::` with both gates set runs
/// both, and a fix that only the single-test path exercises is no fix.
///
/// The mutex is `tokio`'s and not `std`'s, for the reason
/// [`super::tests::bounds`] gives: the guard is held across the awaits it
/// measures.
static SERVER: Mutex<()> = Mutex::const_new(());

/// The six tables, in the dump's order.
const TABLES: [&str; 6] = [
    "classifieds",
    "userdata",
    "usernotes",
    "userpicks",
    "userprofile",
    "usersettings",
];

/// The column each table is scoped by in the cleanup and the foreign-row guard:
/// the uuid key every owned row carries its owner in.
const SCOPE_KEYS: [(&str, &str); 6] = [
    ("classifieds", "creatoruuid"),
    ("userdata", "\"UserId\""),
    ("usernotes", "useruuid"),
    ("userpicks", "creatoruuid"),
    ("userprofile", "useruuid"),
    ("usersettings", "useruuid"),
];

/// `classifieds.creationdate` and `expirationdate` are wall clock, so the two
/// sides cannot write the same number and those two columns are checked against
/// the clock instead of against each other.
const CLOCK_COLUMNS: [&str; 2] = ["creationdate", "expirationdate"];

/// `UpdateClassifiedRecord` 164-175: `Flags == 2` expires in seven days and
/// anything else in 365.
const SEVEN_DAYS: i64 = 7 * 86_400;

/// How far apart two clock readings may be and still count as the same one.
const CLOCK_SLACK: i64 = 600;

/// The eight booleans the write script answers, in `Store.Write`'s order. The two
/// deletes are not among them: they are a phase of their own, because the script
/// must leave the pick `read_body` names in place.
const SCRIPT_ANSWERS: [&str; 8] = [
    "classified_updated",
    "pick_updated",
    "note_updated",
    "note_two_updated",
    "properties_updated",
    "interests_updated",
    "preferences_updated",
    "app_data_set",
];

// ---------------------------------------------------------------- plumbing

/// The pinned plugin's connection string. It stays in the environment and is
/// never printed.
fn ado() -> String {
    std::env::var("FERROAN_PROFILES_ADO_POSTGRES")
        .unwrap_or_else(|_| panic!("FERROAN_PROFILES_ADO_POSTGRES is unset"))
}

/// A second connection to the same database, for the rows the store cannot write
/// and for the counts and the cleanup.
async fn raw_pool() -> sqlx::postgres::PgPool {
    let url = std::env::var("FERROAN_POSTGRES_URL")
        .unwrap_or_else(|_| panic!("FERROAN_POSTGRES_URL is unset"));
    let pool = Pool::connect_sqlx_url(&url)
        .await
        .unwrap_or_else(|error| panic!("PostgreSQL connect: {error}"));
    pool.require_stores(&["UserProfiles"])
        .await
        .unwrap_or_else(|error| panic!("PostgreSQL UserProfiles schema: {error}"));
    pool.postgres().cloned().expect("a postgres pool")
}

/// The store under test. The run's `FERROAN_POSTGRES_URL` is a sqlx URL, which
/// `Pool::open`'s ADO-style key parser does not take — the same URL-shaped open
/// the inventory, regions and groups PostgreSQL legs use.
async fn open_store() -> ProfilesStore {
    let url = std::env::var("FERROAN_POSTGRES_URL")
        .unwrap_or_else(|_| panic!("FERROAN_POSTGRES_URL is unset"));
    let pool = Pool::connect_sqlx_url(&url)
        .await
        .unwrap_or_else(|error| panic!("open the PostgreSQL profiles pool: {error}"));
    pool.require_stores(&["UserProfiles"])
        .await
        .unwrap_or_else(|error| panic!("PostgreSQL UserProfiles schema: {error}"));
    ProfilesStore::new(pool).unwrap_or_else(|error| panic!("profiles store: {error}"))
}

/// Delete the rows this module owns, by the scope column and — for the two tables
/// whose id column also carries an owned id — by the id column, which is what
/// catches a row whose *other* uuid column is foreign. It runs before and after
/// every phase: a crashed earlier run's leftovers of these two families go with
/// it, the run's own rows go with it, and a row another writer owns survives.
async fn cleanup(raw: &sqlx::postgres::PgPool) {
    for (table, columns) in [
        ("classifieds", &["creatoruuid", "classifieduuid"][..]),
        ("userdata", &["\"UserId\""][..]),
        ("usernotes", &["useruuid"][..]),
        ("userpicks", &["creatoruuid", "pickuuid"][..]),
        ("userprofile", &["useruuid"][..]),
        ("usersettings", &["useruuid"][..]),
    ] {
        for column in columns {
            // A `uuid` column has no `~~` operator, so the family prefix is matched
            // against its text rendering, which is the canonical lower-case
            // hyphenated spelling every owned id is stored as.
            let sql = format!(
                "DELETE FROM {table} WHERE {column}::text LIKE '34c00000-%' OR \
                 {column}::text LIKE '534c0000-%'"
            );
            sqlx::query(&sql)
                .execute(raw)
                .await
                .unwrap_or_else(|error| panic!("cleanup {table}.{column}: {error}"));
        }
    }
}

/// The row counts of all six tables. The cross-read compares them around itself,
/// so the shared server is provably left as found.
async fn counts(raw: &sqlx::postgres::PgPool) -> [i64; TABLES.len()] {
    let mut totals = [0; TABLES.len()];
    for (index, table) in TABLES.iter().enumerate() {
        totals[index] = sqlx::query_scalar::<_, i64>(&format!("SELECT COUNT(*) FROM {table}"))
            .fetch_one(raw)
            .await
            .unwrap_or_else(|error| panic!("count {table}: {error}"));
    }
    totals
}

/// Refuse to write at all over a row this run does not own.
///
/// Each of the three upserts' UPDATE carries no `WHERE`, so on this backend one
/// write reaches **every** row of its table: over one row it re-keys that row and
/// over two it fails on the shared key. Neither is something to do to a row
/// another writer left behind, so a foreign row stops the run before the first
/// write rather than being re-keyed by it. The guard runs after the cleanup, so
/// an earlier run's leftovers of these two families do not trip it.
async fn assert_no_foreign_rows(raw: &sqlx::postgres::PgPool) {
    for (table, column) in SCOPE_KEYS {
        let sql = format!(
            "SELECT COUNT(*) FROM {table} WHERE {column}::text NOT LIKE '34c00000-%' \
             AND {column}::text NOT LIKE '534c0000-%'"
        );
        let foreign: i64 = sqlx::query_scalar(&sql)
            .fetch_one(raw)
            .await
            .unwrap_or_else(|error| panic!("count foreign {table}: {error}"));
        assert_eq!(
            foreign, 0,
            "{table} holds {foreign} row(s) whose {column} is outside the 34c00000- and \
             534c0000- families. The three upserts' UPDATE carries no WHERE, so a write \
             here would re-key or refuse over them; clear them, or move this run to a \
             database that holds nothing but its own."
        );
    }
}

/// One raw seed statement, bound rather than spliced: the bounds seeds carry a
/// megabyte of text and no seed value is ever part of the statement text.
async fn seed(raw: &sqlx::postgres::PgPool, sql: &str, binds: &[&str]) {
    let mut query = sqlx::query(sql);
    for value in binds {
        query = query.bind(*value);
    }
    query
        .execute(raw)
        .await
        .unwrap_or_else(|error| panic!("seed: {error}\n{sql}"));
}

/// One `classifieds` row with a fixed clock, so a seeded row is about the read
/// paths and not about the clock the write computes. `description` is `text`, so
/// the bounds test binds a megabyte into it.
async fn seed_classified(
    raw: &sqlx::postgres::PgPool,
    creator: &str,
    id: &str,
    category: &str,
    name: &str,
    description: &str,
) {
    seed(
        raw,
        "INSERT INTO classifieds (classifieduuid, creatoruuid, creationdate, \
         expirationdate, category, name, description, parceluuid, parentestate, \
         snapshotuuid, simname, posglobal, parcelname, classifiedflags, priceforlisting) \
         VALUES ($1::uuid, $2::uuid, 1700000000, 1700604800, $3, $4, $5, $6::uuid, 0, \
         $7::uuid, 'seedsim', '<0,0,0>', 'Unknown', 0, 0)",
        &[id, creator, category, name, description, PARCEL, SNAPSHOT],
    )
    .await;
}

/// One `classifieds` row whose `category`, `classifiedflags` and
/// `priceforlisting` are the values the conversion phase needs. The three are
/// bound as text and cast, because the columns are `varchar(20)`, `integer` and
/// `integer` and a text parameter does not infer either of the last two.
/// `parentestate` is seeded 9 and not the 0 the other classified seeds carry,
/// because 269's assignment would otherwise be indistinguishable from the
/// model's initializer and the phase's assertion on it vacuous.
async fn seed_classified_converted(
    raw: &sqlx::postgres::PgPool,
    id: &str,
    category: &str,
    flags: i32,
    price: i32,
) {
    let flags = flags.to_string();
    let price = price.to_string();
    seed(
        raw,
        "INSERT INTO classifieds (classifieduuid, creatoruuid, creationdate, \
         expirationdate, category, name, description, parceluuid, parentestate, \
         snapshotuuid, simname, posglobal, parcelname, classifiedflags, priceforlisting) \
         VALUES ($1::uuid, $2::uuid, 1700000000, 1700604800, $3, $4, $5, $6::uuid, 9, \
         $7::uuid, 'seedsim', '<9,9,9>', 'Unknown', $8::integer, $9::integer)",
        &[
            id,
            C,
            category,
            "conversion ad",
            "d",
            PARCEL,
            SNAPSHOT,
            flags.as_str(),
            price.as_str(),
        ],
    )
    .await;
}

/// One `userpicks` row. `gatekeeper` is nullable and the plugin's own INSERT
/// omits it, so a kept value is a row an outside writer seeded.
async fn seed_pick(
    raw: &sqlx::postgres::PgPool,
    pick: &str,
    creator: &str,
    name: &str,
    description: &str,
    gatekeeper: Option<&str>,
) {
    let gate = gatekeeper.unwrap_or("");
    seed(
        raw,
        "INSERT INTO userpicks (pickuuid, creatoruuid, toppick, parceluuid, name, \
         description, snapshotuuid, \"user\", originalname, simname, posglobal, sortorder, \
         enabled, gatekeeper) \
         VALUES ($1::uuid, $2::uuid, true, $3::uuid, $4, $5, $6, 'parcel', 'orig', \
         'sim', '<0,0,0>', 0, true, $7)",
        &[pick, creator, PARCEL, name, description, SNAPSHOT, gate],
    )
    .await;
}

/// One `usernotes` row.
async fn seed_note(raw: &sqlx::postgres::PgPool, user: &str, target: &str, notes: &str) {
    seed(
        raw,
        "INSERT INTO usernotes (useruuid, targetuuid, notes) VALUES ($1::uuid, \
         $2::uuid, $3)",
        &[user, target, notes],
    )
    .await;
}

/// One `usersettings` row, which nothing on this backend's read path creates.
async fn seed_settings(
    raw: &sqlx::postgres::PgPool,
    user: &str,
    im: bool,
    visible: bool,
    email: &str,
) {
    seed(
        raw,
        "INSERT INTO usersettings (useruuid, imviaemail, visible, email) \
         VALUES ($1::uuid, $2::boolean, $3::boolean, $4)",
        &[
            user,
            if im { "true" } else { "false" },
            if visible { "true" } else { "false" },
            email,
        ],
    )
    .await;
}

/// One `userprofile` row with a fixed set of values, so the bounds test can put a
/// megabyte into one of its five `text` columns and the control can read a row
/// that is there.
async fn seed_profile(raw: &sqlx::postgres::PgPool, user: &str, about: &str) {
    seed(
        raw,
        "INSERT INTO userprofile (useruuid, \"profilePartner\", \"profileAllowPublish\", \
         \"profileMaturePublish\", \"profileURL\", \"profileWantToMask\", \"profileWantToText\", \
         \"profileSkillsMask\", \"profileSkillsText\", \"profileLanguages\", \"profileImage\", \
         \"profileAboutText\", \"profileFirstImage\", \"profileFirstText\") \
         VALUES ($1::uuid, $2::uuid, false, false, $3, 0, $4, 0, $5, $6, $7::uuid, $8, \
         $9::uuid, $10)",
        &[
            user,
            ZERO_UUID,
            "http://example.invalid",
            "want",
            "skills",
            "en",
            IMAGE,
            about,
            SNAPSHOT,
            "first life",
        ],
    )
    .await;
}

/// How long one pinned-plugin call may take before this test kills it. Every
/// call is one store or dump over the `34c00000-` id family on the local server
/// and the whole cross-read answers in well under a minute, so the bound is far
/// above anything a real call needs. It is here because `Child`'s drop does not
/// reap the process it holds: a call that never answers would otherwise hang the
/// suite rather than fail it, and an oracle abandoned mid-call would outlive the
/// test that started it.
const ORACLE_CALL_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(300);
const ORACLE_POLL: std::time::Duration = std::time::Duration::from_millis(25);

/// Behind each call's output file names. `pin` runs from several tests in one
/// process, and two calls sharing a name would read each other's answer.
static ORACLE_CALL_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// One pinned-plugin call. stdout is one JSON object; the connection string stays
/// in the environment and is never printed.
///
/// The oracle's two streams go to files rather than pipes. A pipe nothing drains
/// can fill and block the oracle before it exits, and a bounded wait has to poll
/// `Child::try_wait` instead of sitting inside `wait_with_output`. Every path out
/// of this function that has not waited for the oracle kills and reaps it first
/// and removes both files, so no failure leaves a process or a file behind.
fn pin(oracle: &str, op: &str, body: &Value) -> Value {
    use std::io::Write;
    use std::sync::atomic::Ordering;
    use std::time::Instant;

    let ado = ado();
    let seq = ORACLE_CALL_SEQ.fetch_add(1, Ordering::Relaxed);
    let stem = std::env::temp_dir().join(format!(
        "ferroan-profiles-oracle-{}-{seq}",
        std::process::id()
    ));
    let out_path = stem.with_extension("out");
    let err_path = stem.with_extension("err");
    let out = std::fs::File::create(&out_path)
        .unwrap_or_else(|e| panic!("create the oracle's stdout file: {e}"));
    let err = std::fs::File::create(&err_path)
        .unwrap_or_else(|e| panic!("create the oracle's stderr file: {e}"));

    let mut child = std::process::Command::new("dotnet")
        .arg(oracle)
        .arg(op)
        .env("DOTNET_NOLOGO", "1")
        .env("DOTNET_CLI_TELEMETRY_OPTOUT", "1")
        .env("MSBUILDDISABLENODEREUSE", "1")
        .env("FERROAN_PROFILES_BACKEND", "postgres")
        .env("FERROAN_PROFILES_ADO", &ado)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::from(out))
        .stderr(std::process::Stdio::from(err))
        .spawn()
        .unwrap_or_else(|error| panic!("run the profiles oracle: {error}"));

    // The oracle reads its request body to EOF, so the stream is closed before
    // the wait begins.
    let mut stdin = child.stdin.take().unwrap();
    if let Err(error) = stdin
        .write_all(body.to_string().as_bytes())
        .and_then(|()| stdin.flush())
    {
        drop(stdin);
        abandon(&mut child, &out_path, &err_path);
        panic!("write the profiles oracle's request body: {error}");
    }
    drop(stdin);

    let started = Instant::now();
    let deadline = started + ORACLE_CALL_TIMEOUT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if Instant::now() >= deadline {
                    // The hit is reported under its own id before the child is
                    // killed, so a suite that hangs on an oracle leaves a readout
                    // rather than only a failure.
                    let elapsed = started.elapsed();
                    ferroan_diag::refuse(
                        ferroan_diag::PROFILES_ORACLE_WALL,
                        ferroan_diag::Kind::Hard,
                        ORACLE_CALL_TIMEOUT.as_secs(),
                        elapsed.as_secs(),
                        "profiles.oracle",
                    );
                    abandon(&mut child, &out_path, &err_path);
                    panic!(
                        "{op}: the profiles oracle did not answer within {} s and was killed",
                        ORACLE_CALL_TIMEOUT.as_secs()
                    );
                }
                std::thread::sleep(ORACLE_POLL);
            }
            Err(error) => {
                abandon(&mut child, &out_path, &err_path);
                panic!("{op}: waiting for the profiles oracle: {error}");
            }
        }
    };
    let stderr = std::fs::read(&err_path).unwrap_or_default();
    let stdout = std::fs::read(&out_path).unwrap_or_default();
    let _ = std::fs::remove_file(&out_path);
    let _ = std::fs::remove_file(&err_path);
    assert!(
        status.success(),
        "{op}: {}",
        String::from_utf8_lossy(&stderr)
    );
    let line = String::from_utf8_lossy(&stdout)
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .unwrap_or_else(|| panic!("{op} wrote nothing"))
        .to_string();
    serde_json::from_str(&line).unwrap_or_else(|error| panic!("{op} output: {error}"))
}

/// Kill and reap an oracle [`pin`] is about to leave, and remove the two files it
/// was writing. Used on every path that has not waited for the child.
fn abandon(
    child: &mut std::process::Child,
    out_path: &std::path::Path,
    err_path: &std::path::Path,
) {
    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_file(out_path);
    let _ = std::fs::remove_file(err_path);
}

/// The ids the dump scopes by: the one creator every row hangs from, plus the
/// empty creator the scoping read names. Every entry must be a uuid the driver
/// can bind, which is what the probe refuses otherwise.
fn owned_body() -> Value {
    json!({ "owned": [C, OTHER] })
}

// ------------------------------------------------------------- write script

/// The write script both sides run. One place describes it, so the C# body and
/// the Rust calls cannot drift apart.
///
/// It writes **one** ad, one pick and one note, because a second ad or a second
/// pick would meet the row the first left and the `WHERE`-less UPDATE would
/// re-key it rather than insert; that shape has a phase of its own below. The two
/// UPDATE-only writes match nothing and the app-data call is refused, which are
/// the same three answers the SQLite script gets.
fn script_body() -> Value {
    json!({
        "classified": ad_one_json(),
        "pick": pick_one_json(),
        "note": note_json(T_NOTE, Some("remembered")),
        "note_two": note_json(T_NOTE_TWO, None),
        "properties": properties_json(),
        "interests": interests_json(),
        "preferences": preferences_json(),
        "set_app_data": app_data_json(),
    })
}

/// The eight answers a write script gives, in the order `Store.Write` runs its
/// own statements.
async fn script_apply(store: &ProfilesStore) -> Value {
    let classified_updated = store
        .update_classified_record(&mut ad_one_model())
        .await
        .unwrap();
    let pick_updated = store.update_picks_record(&pick_one()).await.unwrap();
    let note_updated = store
        .update_avatar_notes(&note_model(T_NOTE, Some("remembered")))
        .await
        .unwrap();
    let note_two_updated = store
        .update_avatar_notes(&note_model(T_NOTE_TWO, None))
        .await
        .unwrap();
    let properties_updated = store.update_avatar_properties(&properties()).await.unwrap();
    let interests_updated = store.update_avatar_interests(&interests()).await.unwrap();
    let preferences_updated = store.update_user_preferences(&preferences()).await.unwrap();
    let app_data_set = store.set_user_app_data(&app_data()).await.unwrap();
    json!({
        "classified_updated": classified_updated,
        "pick_updated": pick_updated,
        "note_updated": note_updated,
        "note_two_updated": note_two_updated,
        "properties_updated": properties_updated,
        "interests_updated": interests_updated,
        "preferences_updated": preferences_updated,
        "app_data_set": app_data_set,
    })
}

/// The two deletes, which are a phase of their own: each names a row the script
/// never wrote, so each answers true over no row, and the pick one is also run
/// over the row the script did write so the delete is observed landing.
fn delete_body() -> Value {
    json!({ "delete_classified": AD_TWO, "delete_pick": PICK_ONE })
}

async fn delete_apply(store: &ProfilesStore) -> Value {
    let classified_deleted = store.delete_classified_record(uuid(AD_TWO)).await.unwrap();
    let pick_deleted = store.delete_picks_record(uuid(PICK_ONE)).await.unwrap();
    json!({
        "classified_deleted": classified_deleted,
        "pick_deleted": pick_deleted,
    })
}

/// The `get` body both sides read with.
fn read_body() -> Value {
    json!({
        "creator": C,
        "user": C,
        "target": T_NOTE,
        "target_two": T_NOTE_TWO,
        "pick": PICK_ONE,
        "tag": TAG,
        "classified_info": AD_ONE,
        "classified_info_two": AD_TWO,
    })
}

fn ad_one_json() -> Value {
    json!({
        "ClassifiedId": AD_ONE,
        "CreatorId": C,
        "Category": 3,
        "Name": "My ad",
        "Description": "buy me",
        "ParcelId": PARCEL,
        "ParentEstate": 9,
        "SnapshotId": SNAPSHOT,
        "SimName": "simname",
        "GlobalPos": "<4,5,6>",
        "ParcelName": "parcelname",
        "Flags": 2,
        "Price": 250,
    })
}

fn pick_one_json() -> Value {
    json!({
        "PickId": PICK_ONE,
        "CreatorId": C,
        "TopPick": true,
        "Enabled": true,
        "Name": "Top pick",
        "OriginalName": "orig",
        "Desc": "description",
        "ParcelId": PARCEL,
        "SnapshotId": SNAPSHOT,
        "ParcelName": "parcel",
        "SimName": "sim",
        "GlobalPos": "<1,2,3>",
        "Gatekeeper": "gate",
        "SortOrder": 3,
    })
}

fn note_json(target: &str, notes: Option<&str>) -> Value {
    json!({ "UserId": C, "TargetId": target, "Notes": notes })
}

/// `UpdateAvatarProperties` and `UpdateAvatarInterests` are both UPDATEs and no
/// read has created the `userprofile` row yet, so neither stores anything. The
/// miss path in the direction phases is what puts the row there.
fn properties_json() -> Value {
    json!({
        "UserId": C,
        "WebUrl": "http://example.invalid",
        "ImageId": IMAGE,
        "AboutText": "about",
        "FirstLifeImageId": SNAPSHOT,
        "FirstLifeText": "first life",
    })
}

fn interests_json() -> Value {
    json!({
        "UserId": C,
        "WantToMask": 7,
        "WantToText": "want",
        "SkillsMask": 3,
        "SkillsText": "skills",
        "Language": "en",
    })
}

/// The PostgreSQL plugin lower-cases the stored email at 944. The model keeps the
/// caller's casing and the stored row does not, which is what the phase asserts.
fn preferences_json() -> Value {
    json!({
        "UserId": C,
        "IMViaEmail": true,
        "Visible": false,
        "EMail": L_EMAIL,
    })
}

/// `userdata` can never hold a row on this backend, so this is a write that is
/// refused before the server plans it.
fn app_data_json() -> Value {
    json!({
        "UserId": C,
        "TagId": TAG,
        "DataKey": "key-one",
        "DataVal": "value-one",
    })
}

fn ad_one_model() -> UserClassifiedAdd {
    UserClassifiedAdd {
        classified_id: uuid(AD_ONE),
        creator_id: uuid(C),
        category: 3,
        name: "My ad".to_string(),
        description: "buy me".to_string(),
        parcel_id: uuid(PARCEL),
        parent_estate: 9,
        snapshot_id: uuid(SNAPSHOT),
        sim_name: "simname".to_string(),
        global_pos: "<4,5,6>".to_string(),
        parcel_name: "parcelname".to_string(),
        flags: 2,
        price: 250,
        ..UserClassifiedAdd::new()
    }
}

fn pick_one() -> UserProfilePick {
    UserProfilePick {
        pick_id: uuid(PICK_ONE),
        creator_id: uuid(C),
        top_pick: true,
        name: "Top pick".to_string(),
        original_name: "orig".to_string(),
        desc: "description".to_string(),
        parcel_id: uuid(PARCEL),
        snapshot_id: uuid(SNAPSHOT),
        parcel_name: "parcel".to_string(),
        sim_name: "sim".to_string(),
        global_pos: "<1,2,3>".to_string(),
        gatekeeper: "gate".to_string(),
        sort_order: 3,
        enabled: true,
    }
}

fn note_model(target: &str, notes: Option<&str>) -> UserProfileNotes {
    UserProfileNotes {
        user_id: uuid(C),
        target_id: uuid(target),
        notes: notes.map(str::to_string),
    }
}

fn properties() -> UserProfileProperties {
    UserProfileProperties {
        user_id: uuid(C),
        web_url: "http://example.invalid".to_string(),
        image_id: uuid(IMAGE),
        about_text: "about".to_string(),
        first_life_image_id: uuid(SNAPSHOT),
        first_life_text: "first life".to_string(),
        ..UserProfileProperties::new()
    }
}

fn interests() -> UserProfileProperties {
    UserProfileProperties {
        user_id: uuid(C),
        want_to_mask: 7,
        want_to_text: "want".to_string(),
        skills_mask: 3,
        skills_text: "skills".to_string(),
        language: "en".to_string(),
        ..UserProfileProperties::new()
    }
}

fn preferences() -> UserPreferences {
    UserPreferences {
        user_id: uuid(C),
        im_via_email: true,
        visible: false,
        email: L_EMAIL.to_string(),
    }
}

fn app_data() -> UserAppData {
    UserAppData {
        user_id: C.to_string(),
        tag_id: TAG.to_string(),
        data_key: "key-one".to_string(),
        data_val: "value-one".to_string(),
    }
}

// ------------------------------------------------------------ comparisons

/// One member of the `OSD.SerializeMembers` text a write records beside its
/// answer. `Store.Write` stores it as JSON *text*, not as an object, and the
/// serializer leaves out a member whose value is false, 0, the empty string, the
/// zero UUID or undef — so a member this asks for and does not find is one the
/// plugin did not keep, which is the assertion.
fn member(value: &Value, key: &str) -> Value {
    let text = value.as_str().unwrap_or_else(|| {
        panic!("the write recorded {key} as JSON text, not as anything else: {value}")
    });
    let parsed: Value = serde_json::from_str(text)
        .unwrap_or_else(|error| panic!("the recorded members {text}: {error}"));
    parsed[key].clone()
}

/// One OSD row the pin answers: the list reads' entries are JSON text, so the
/// comparison parses them before it compares.
fn parsed(row: &Value) -> Value {
    let text = row
        .as_str()
        .unwrap_or_else(|| panic!("a list row is a JSON string: {row}"));
    serde_json::from_str(text).unwrap_or_else(|error| panic!("the row {text}: {error}"))
}

/// The text of one dumped cell: a plain JSON string for the `varchar` and `text`
/// columns, the driver's own spelling for a `boolean` and an `integer`, and the
/// `{"$type", "$text"}` wrapper for a `uuid`, which Npgsql materialises as a
/// boxed `System.Guid` whose canonical form is the text it spells.
fn cell_text(cell: &Value) -> Option<&str> {
    cell.as_str().or_else(|| cell["$text"].as_str())
}

/// The CLR type one dumped cell arrived as. This is what decides the plugin's
/// hard `(string)`, `(int)` and `Convert.To*` casts, so it is compared beside the
/// value and not only under it.
fn cell_clr(dump: &Value, table: &str, id_column: &str, id: &str, column: &str) -> String {
    let row = dump_row(dump, table, id_column, id);
    row["$clr"][column]
        .as_str()
        .unwrap_or_else(|| panic!("{table}.{column} carries no CLR type"))
        .to_string()
}

/// The one dumped row whose `column` holds `value`.
fn dump_row<'a>(dump: &'a Value, table: &str, column: &str, value: &str) -> &'a Value {
    dump[table]["rows"]
        .as_array()
        .unwrap_or_else(|| panic!("the {table} rows"))
        .iter()
        .find(|row| cell_text(&row[column]) == Some(value))
        .unwrap_or_else(|| panic!("no {table} row with {column} {value}"))
}

/// The pinned driver's dump, minus the two wall-clock columns, in the rows and in
/// the CLR record beside them.
fn strip_clock(dump: &Value) -> Value {
    let mut copy = dump.clone();
    let Some(object) = copy.as_object_mut() else {
        return copy;
    };
    for table in object.values_mut() {
        for row in table["rows"].as_array_mut().into_iter().flatten() {
            if let Some(row) = row.as_object_mut() {
                row.retain(|column, _| !CLOCK_COLUMNS.contains(&column.as_str()));
                if let Some(clr) = row.get_mut("$clr").and_then(Value::as_object_mut) {
                    clr.retain(|column, _| !CLOCK_COLUMNS.contains(&column.as_str()));
                }
            }
        }
    }
    copy
}

/// The answers each write gave, compared key by key. The plugin's `store`
/// operation records one bool per write and this store's methods return the same
/// ones, so a write that answers true over a row that never landed cannot pass by
/// matching the rows alone. The plugin's extra keys — `result`, `note_after`,
/// `preferences_after` — are not compared here: `result` carries the server's own
/// text on a failure, and the two `*_after` records carry the clock.
fn assert_same_answers(plugin: &Value, rust: &Value, what: &str) {
    let keys = rust
        .as_object()
        .unwrap_or_else(|| panic!("the rust write answers an object"));
    assert_eq!(
        keys.len(),
        SCRIPT_ANSWERS.len(),
        "{what}: the script has {} writes",
        SCRIPT_ANSWERS.len()
    );
    for key in SCRIPT_ANSWERS {
        let answer = keys
            .get(key)
            .unwrap_or_else(|| panic!("{what}: the rust write answered no {key}"));
        assert_eq!(
            plugin.get(key),
            Some(answer),
            "{what}: {key} answered differently from the plugin"
        );
    }
}

fn assert_same_dump(expected: &Value, actual: &Value, what: &str) {
    assert_eq!(
        strip_clock(expected),
        strip_clock(actual),
        "{what}: the rows the pinned driver reads differ"
    );
}

/// The plugin's `get` and the Rust mirror, compared key by key. `member` is the
/// OSD wire text, which P1.11d and P1.11e own.
fn assert_same_view(expected: &Value, actual: &Value, what: &str) {
    let mut expected = expected.clone();
    let mut actual = actual.clone();
    let object = expected
        .as_object_mut()
        .unwrap_or_else(|| panic!("the plugin answered an object"));
    for key in ["classifieds", "picks", "image_assets"] {
        let Some(rows) = object
            .get(key)
            .and_then(|entry| entry.get("rows"))
            .and_then(Value::as_array)
        else {
            continue;
        };
        let rows: Vec<Value> = rows.iter().map(parsed).collect();
        object[key]["rows"] = Value::Array(rows);
    }
    drop_member(&mut expected);
    drop_member(&mut actual);
    sort_keys(&mut expected);
    sort_keys(&mut actual);
    assert_eq!(expected, actual, "{what}");
}

fn drop_member(value: &mut Value) {
    match value {
        Value::Object(map) => {
            map.remove("member");
            let keys: Vec<String> = map.keys().cloned().collect();
            for key in keys {
                if let Some(inner) = map.get_mut(&key) {
                    drop_member(inner);
                }
            }
        }
        Value::Array(items) => {
            for item in items.iter_mut() {
                drop_member(item);
            }
        }
        _ => {}
    }
}

/// Sort every object's keys, so the comparison does not depend on whether this
/// build of serde_json kept insertion order.
fn sort_keys(value: &mut Value) {
    match value {
        Value::Object(map) => {
            let mut sorted: Vec<(String, Value)> = std::mem::take(map).into_iter().collect();
            sorted.sort_by(|left, right| left.0.cmp(&right.0));
            *map = sorted.into_iter().collect();
            let keys: Vec<String> = map.keys().cloned().collect();
            for key in keys {
                if let Some(inner) = map.get_mut(&key) {
                    sort_keys(inner);
                }
            }
        }
        Value::Array(items) => {
            for item in items.iter_mut() {
                sort_keys(item);
            }
        }
        _ => {}
    }
}

/// Every read `Store.Read` performs, in its order and under the same conditions,
/// through the Rust store, and every field of every model it fills, spelled with
/// the C# field names. A key the body does not name is a key this answers too,
/// because `Store.Read` leaves it out as well.
async fn read_all(store: &ProfilesStore, body: &Value) -> Value {
    let mut out = serde_json::Map::new();

    if let Some(creator) = body["creator"].as_str() {
        let creator = uuid(creator);
        let records = store.get_classified_records(creator).await.unwrap();
        out.insert(
            "classifieds".to_string(),
            json!({ "rows": records
                .iter()
                .map(|record| json!({
                    "classifieduuid": record.classified_uuid.to_string(),
                    "name": record.name,
                }))
                .collect::<Vec<_>>() }),
        );
        let picks = store.get_avatar_picks(creator).await.unwrap();
        out.insert(
            "picks".to_string(),
            json!({ "rows": picks
                .iter()
                .map(|pick| json!({ "pickuuid": pick.pick_uuid, "name": pick.name }))
                .collect::<Vec<_>>() }),
        );
        let mut assets = Vec::new();
        for asset in store.get_user_image_assets(creator).await.unwrap() {
            assets.push(Value::String(asset));
        }
        out.insert("image_assets".to_string(), json!({ "rows": assets }));
    }

    if let Some(user) = body["user"].as_str() {
        let user_id = uuid(user);
        let mut props = UserProfileProperties {
            user_id,
            ..UserProfileProperties::new()
        };
        let found = store.get_avatar_properties(&mut props).await.unwrap();
        out.insert(
            "properties".to_string(),
            json!({ "found": found, "result": "", "fields": property_fields(&props) }),
        );

        let mut prefs = UserPreferences {
            user_id,
            ..UserPreferences::new()
        };
        let mut result = String::new();
        let found = store
            .get_user_preferences(&mut prefs, &mut result)
            .await
            .unwrap();
        out.insert(
            "preferences".to_string(),
            json!({
                "found": found,
                "result": result,
                "fields": preference_fields(&prefs),
            }),
        );

        for key in ["target", "target_two"] {
            let Some(target) = body[key].as_str() else {
                continue;
            };
            let mut notes = UserProfileNotes::new(user_id, uuid(target));
            let found = store.get_avatar_notes(&mut notes).await.unwrap();
            out.insert(
                if key == "target" {
                    "notes"
                } else {
                    "notes_two"
                }
                .to_string(),
                json!({ "found": found, "fields": note_fields(&notes) }),
            );
        }

        if let Some(tag) = body["tag"].as_str() {
            let mut app = UserAppData {
                user_id: user.to_string(),
                tag_id: tag.to_string(),
                ..UserAppData::new()
            };
            let mut result = String::new();
            let found = store
                .get_user_app_data(&mut app, &mut result)
                .await
                .unwrap();
            out.insert(
                "app_data".to_string(),
                json!({
                    "found": found,
                    "result": result,
                    "fields": app_data_fields(&app),
                }),
            );
        }
    }

    // `Store.Read` 83-95: the pick read is under the creator, not under the user,
    // and it answers no model at all when the row is not there. A body that names
    // a pick the database does not hold is compared on its own below, because this
    // store answers the fresh model where the plugin answers null.
    if let (Some(creator), Some(pick)) = (body["creator"].as_str(), body["pick"].as_str()) {
        let info = store
            .get_pick_info(uuid(creator), uuid(pick))
            .await
            .unwrap();
        out.insert(
            "pick_info".to_string(),
            json!({ "found": true, "fields": pick_fields(&info) }),
        );
    }

    for key in CONVERSION_KEYS {
        let Some(id) = body[key].as_str() else {
            continue;
        };
        let mut ad = UserClassifiedAdd {
            classified_id: uuid(id),
            ..UserClassifiedAdd::new()
        };
        let found = store.get_classified_info(&mut ad).await.unwrap();
        out.insert(
            key.to_string(),
            json!({ "found": found, "result": "", "fields": classified_fields(&ad) }),
        );
    }

    Value::Object(out)
}

/// 270-272: the three conversions that end the fill, and the one value that is
/// not a refusal.
///
/// `Convert.ToInt16` of `classifiedflags` overflows past 32767, `Convert.ToInt32`
/// of the `varchar(20)` `category` throws on a word, and `Convert.ToInt16` of
/// `priceforlisting` overflows past 32767. Each throw ends the fill inside the
/// pin's one `try`, whose catch at 284-287 only logs, so the method still answers
/// true and the model keeps `UserClassifiedAdd`'s field initialisers for
/// everything after it — among them `GlobalPos`'s `"<0,0,0>"`, which is not the
/// empty string, and which is why the seeded row carries `"<9,9,9>"` instead. A
/// negative `classifiedflags` is **not** a refusal: it is a valid `short`, and
/// 270's `(byte)` cast takes its low byte, so the fill runs on and `Flags` reads
/// 255.
///
/// The comparison below would still pass if both sides stopped at the first field
/// or refused every row, so each of the five also asserts the field it keeps and
/// the ones it does not. The control is what makes the four meaningful.
async fn the_conversions_that_stop_the_fill(oracle: &str, raw: &sqlx::postgres::PgPool) {
    cleanup(raw).await;
    seed_classified_converted(raw, CV_CONTROL, "3", 2, 250).await;
    seed_classified_converted(raw, CV_FLAGS_BIG, "3", 40_000, 250).await;
    seed_classified_converted(raw, CV_FLAGS_NEG, "3", -1, 250).await;
    seed_classified_converted(raw, CV_CATEGORY_WORD, "abc", 2, 250).await;
    seed_classified_converted(raw, CV_PRICE_BIG, "3", 2, 40_000).await;

    let body = json!({
        "classified_info_control": CV_CONTROL,
        "classified_info_flags_big": CV_FLAGS_BIG,
        "classified_info_flags_neg": CV_FLAGS_NEG,
        "classified_info_category_word": CV_CATEGORY_WORD,
        "classified_info_price_big": CV_PRICE_BIG,
    });
    let plugin = pin(oracle, "get", &body);
    let rust = {
        let store = open_store().await;
        let view = read_all(&store, &body).await;
        store.close().await;
        view
    };
    assert_same_view(&plugin, &rust, "both sides stop the fill at the same value");

    // Every row answers true, as 289 does, whether or not the fill ran.
    for key in CONVERSION_KEYS {
        if key == "classified_info" || key == "classified_info_two" {
            continue;
        }
        assert_eq!(
            rust[key]["found"],
            json!(true),
            "{key}: the read answers true even where the fill stopped"
        );
    }

    let control = [
        ("CreationDate", json!(1_700_000_000)),
        ("ExpirationDate", json!(1_700_604_800)),
        ("Category", json!(3)),
        ("Name", json!("conversion ad")),
        ("Description", json!("d")),
        ("ParentEstate", json!(9)),
        ("SimName", json!("seedsim")),
        ("GlobalPos", json!("<9,9,9>")),
        ("ParcelName", json!("Unknown")),
        ("Flags", json!(2)),
        ("Price", json!(250)),
    ];
    for (name, expected) in control {
        assert_eq!(
            converted(&rust, "classified_info_control", name),
            expected,
            "the control row fills completely, so {name} is its stored value"
        );
    }

    // 270 overflows: everything before it is filled, everything after it keeps
    // the initialiser. `CreationDate` is the last of the six that land, and
    // `GlobalPos` the clearest of the ones that do not.
    let after_flags = |name: &str| converted(&rust, "classified_info_flags_big", name);
    assert_eq!(
        after_flags("CreationDate"),
        json!(1_700_000_000),
        "267 landed"
    );
    assert_eq!(
        after_flags("ExpirationDate"),
        json!(1_700_604_800),
        "268 landed"
    );
    assert_eq!(after_flags("ParentEstate"), json!(9), "269 landed");
    assert_eq!(after_flags("Flags"), json!(0), "270 threw, so Flags kept 0");
    assert_eq!(after_flags("Category"), json!(0), "271 never ran");
    assert_eq!(after_flags("Price"), json!(0), "272 never ran");
    assert_eq!(after_flags("Name"), json!(""), "273 never ran");
    assert_eq!(
        after_flags("GlobalPos"),
        json!("<0,0,0>"),
        "276 never ran, and the initialiser is not the empty string"
    );
    assert_eq!(after_flags("ParcelName"), json!(""), "277 never ran");

    // -1 is a valid short. The fill runs on, and `(byte)` takes the low byte.
    let negative = |name: &str| converted(&rust, "classified_info_flags_neg", name);
    assert_eq!(negative("Flags"), json!(255), "270 took the low byte of -1");
    assert_eq!(negative("Category"), json!(3), "271 ran");
    assert_eq!(negative("Price"), json!(250), "272 ran");
    assert_eq!(
        negative("GlobalPos"),
        json!("<9,9,9>"),
        "276 ran and read the stored text"
    );

    // 271 throws on a word: 270 landed, 271 onwards did not.
    let word = |name: &str| converted(&rust, "classified_info_category_word", name);
    assert_eq!(word("Flags"), json!(2), "270 landed");
    assert_eq!(word("Category"), json!(0), "271 threw, so Category kept 0");
    assert_eq!(word("Price"), json!(0), "272 never ran");
    assert_eq!(word("Name"), json!(""), "273 never ran");
    assert_eq!(
        word("GlobalPos"),
        json!("<0,0,0>"),
        "276 never ran and kept the initialiser"
    );

    // 272 throws: 270 and 271 landed, and the five `.ToString()` fields did not.
    let price = |name: &str| converted(&rust, "classified_info_price_big", name);
    assert_eq!(price("Flags"), json!(2), "270 landed");
    assert_eq!(price("Category"), json!(3), "271 landed");
    assert_eq!(price("Price"), json!(0), "272 threw, so Price kept 0");
    assert_eq!(price("Name"), json!(""), "273 never ran");
    assert_eq!(price("Description"), json!(""), "274 never ran");
    assert_eq!(price("SimName"), json!(""), "275 never ran");
    assert_eq!(price("GlobalPos"), json!("<0,0,0>"), "276 never ran");
    assert_eq!(price("ParcelName"), json!(""), "277 never ran");

    // The plugin's own answer carries the same stop, which is what makes the
    // comparison above a measurement of the pin and not of two shared mistakes.
    assert_eq!(
        plugin["classified_info_flags_big"]["fields"]["Flags"],
        json!(0),
        "the pin's 270 overflow leaves Flags at its initialiser too"
    );
    assert_eq!(
        plugin["classified_info_flags_neg"]["fields"]["Flags"],
        json!(255),
        "and the pin's `(byte)` cast of -1 is 255"
    );
}

/// One field of one converted row's answer.
fn converted(view: &Value, key: &str, name: &str) -> Value {
    let entry = view
        .get(key)
        .unwrap_or_else(|| panic!("the view answered no {key}"));
    entry["fields"][name].clone()
}

// ---------------------------------------------------------- field records

fn property_fields(props: &UserProfileProperties) -> Value {
    json!({
        "UserId": props.user_id.to_string(),
        "PartnerId": props.partner_id.to_string(),
        "PublishProfile": props.publish_profile,
        "PublishMature": props.publish_mature,
        "WebUrl": props.web_url,
        "WantToMask": props.want_to_mask,
        "WantToText": props.want_to_text,
        "SkillsMask": props.skills_mask,
        "SkillsText": props.skills_text,
        "Language": props.language,
        "ImageId": props.image_id.to_string(),
        "AboutText": props.about_text,
        "FirstLifeImageId": props.first_life_image_id.to_string(),
        "FirstLifeText": props.first_life_text,
    })
}

fn preference_fields(prefs: &UserPreferences) -> Value {
    json!({
        "UserId": prefs.user_id.to_string(),
        "IMViaEmail": prefs.im_via_email,
        "Visible": prefs.visible,
        "EMail": prefs.email,
    })
}

fn note_fields(notes: &UserProfileNotes) -> Value {
    let mut map = serde_json::Map::new();
    map.insert("UserId".to_string(), json!(notes.user_id.to_string()));
    map.insert("TargetId".to_string(), json!(notes.target_id.to_string()));
    // The C# field has no initializer, so a miss leaves it null and the pinned
    // member form leaves the key out. A stored note is always text.
    if let Some(text) = &notes.notes {
        map.insert("Notes".to_string(), json!(text));
    }
    Value::Object(map)
}

fn pick_fields(pick: &UserProfilePick) -> Value {
    json!({
        "PickId": pick.pick_id.to_string(),
        "CreatorId": pick.creator_id.to_string(),
        "TopPick": pick.top_pick,
        "Name": pick.name,
        "OriginalName": pick.original_name,
        "Desc": pick.desc,
        "ParcelId": pick.parcel_id.to_string(),
        "SnapshotId": pick.snapshot_id.to_string(),
        "ParcelName": pick.parcel_name,
        "SimName": pick.sim_name,
        "GlobalPos": pick.global_pos,
        "Gatekeeper": pick.gatekeeper,
        "SortOrder": pick.sort_order,
        "Enabled": pick.enabled,
    })
}

fn classified_fields(ad: &UserClassifiedAdd) -> Value {
    json!({
        "ClassifiedId": ad.classified_id.to_string(),
        "CreatorId": ad.creator_id.to_string(),
        "CreationDate": ad.creation_date,
        "ExpirationDate": ad.expiration_date,
        "Category": ad.category,
        "Name": ad.name,
        "Description": ad.description,
        "ParcelId": ad.parcel_id.to_string(),
        "ParentEstate": ad.parent_estate,
        "SnapshotId": ad.snapshot_id.to_string(),
        "SimName": ad.sim_name,
        "GlobalPos": ad.global_pos,
        "ParcelName": ad.parcel_name,
        "Flags": ad.flags,
        "Price": ad.price,
    })
}

fn app_data_fields(app: &UserAppData) -> Value {
    json!({
        "TagId": app.tag_id,
        "DataKey": app.data_key,
        "UserId": app.user_id,
        "DataVal": app.data_val,
    })
}

/// The two classified timestamps, checked against the local clock. The machine is
/// not on UTC, so a store that computed UTC seconds fails here and would pass on a
/// UTC host. The script writes one ad, with flags 2, so the expiry is seven days
/// out from a creation date within the slack of now.
fn assert_clocks(dump: &Value, what: &str) {
    let epoch = chrono::NaiveDate::from_ymd_opt(1970, 1, 1)
        .and_then(|date| date.and_hms_opt(0, 0, 0))
        .unwrap();
    let local = (chrono::Local::now().naive_local() - epoch).num_seconds();
    let utc = (chrono::Utc::now().naive_utc() - epoch).num_seconds();
    let rows = dump["classifieds"]["rows"]
        .as_array()
        .unwrap_or_else(|| panic!("{what}: the classifieds rows"));
    assert_eq!(rows.len(), 1, "{what}: the one ad is stored");
    let row = &rows[0];
    let id = cell_text(&row["classifieduuid"]).unwrap_or_else(|| panic!("{what}: {row}"));
    assert_eq!(
        id, AD_ONE,
        "{what}: the stored ad is the one the script wrote"
    );
    let created = row["creationdate"].as_i64().unwrap();
    let expires = row["expirationdate"].as_i64().unwrap();
    assert!(
        (created - local).abs() < CLOCK_SLACK,
        "{what}: {id} creationdate {created} is not the local clock ({local})"
    );
    assert_eq!(
        expires - created,
        SEVEN_DAYS,
        "{what}: {id} expiry is not seven days out"
    );
    if (local - utc).abs() > CLOCK_SLACK {
        assert!(
            (created - utc).abs() > CLOCK_SLACK,
            "{what}: {id} creationdate {created} matches UTC, not the local clock"
        );
    }
}

// ------------------------------------------------------------------ phases

/// The two-way cross-read, in phases. Each one cleans up first, so no phase meets
/// a row another left, and the six tables' counts are compared around the whole
/// of it so the shared server is provably left as found.
#[tokio::test]
async fn profiles_pgsql_cross_read() {
    let oracle = std::env::var("FERROAN_PROFILES_ORACLE").unwrap_or_default();
    if std::env::var("FERROAN_PROFILES_POSTGRES_CROSS")
        .ok()
        .as_deref()
        != Some("1")
    {
        eprintln!(
            "FERROAN_PROFILES_POSTGRES_CROSS is unset; the PostgreSQL profiles cross-read \
             was not run"
        );
        return;
    }
    assert!(
        !oracle.is_empty(),
        "FERROAN_PROFILES_POSTGRES_CROSS=1 but FERROAN_PROFILES_ORACLE is unset or empty"
    );
    assert!(
        std::path::Path::new(&oracle).is_file(),
        "FERROAN_PROFILES_POSTGRES_CROSS=1 but the oracle at {oracle} is not a file"
    );

    let _server = SERVER.lock().await;
    let raw = raw_pool().await;
    cleanup(&raw).await;
    assert_no_foreign_rows(&raw).await;
    let before = counts(&raw).await;

    write_parity(&oracle, &raw).await;
    the_profile_updates_land(&oracle, &raw).await;
    the_deletes(&oracle, &raw).await;
    direction_one(&oracle, &raw).await;
    direction_two(&oracle, &raw).await;
    scoped_to_no_one(&oracle, &raw).await;
    the_dropped_description_fallback(&oracle, &raw).await;
    the_stored_email_lower_cased(&oracle, &raw).await;
    the_unreachable_app_data(&oracle, &raw).await;
    the_rekey_and_the_refusal(&oracle, &raw).await;
    the_conversions_that_stop_the_fill(&oracle, &raw).await;

    cleanup(&raw).await;
    assert_eq!(
        counts(&raw).await,
        before,
        "the shared server is left as found"
    );
}

/// The plugin writes one database state and the Rust store another, and Npgsql
/// dumps the same tables after each. Two runs of one script over one server with
/// the cleanup between them, so neither dump meets the other's rows.
async fn write_parity(oracle: &str, raw: &sqlx::postgres::PgPool) {
    let plugin_answers = pin(oracle, "store", &script_body());
    let plugin_dump = pin(oracle, "dump", &owned_body());
    cleanup(raw).await;

    let store = open_store().await;
    let rust_answers = script_apply(&store).await;
    store.close().await;
    let rust_dump = pin(oracle, "dump", &owned_body());

    assert_same_answers(&plugin_answers, &rust_answers, "the write script");
    assert_same_dump(&plugin_dump, &rust_dump, "the write script");
    assert_clocks(&plugin_dump, "the plugin's write");
    assert_clocks(&rust_dump, "the rust write");

    // The dump is what shows what the answers cannot. The pick's `gatekeeper` is
    // NULL although the model carried "gate", because the INSERT's column list at
    // 416-417 omits it. `toppick` and `enabled` are real booleans here, so this
    // backend has none of SQLite's TB311. The email is stored lower-cased
    // although the model kept its case, and the two uuid columns arrive as boxed
    // `System.Guid`s, which is what makes `pickuuid` a real OSD UUID at 330.
    let pick = dump_row(&plugin_dump, "userpicks", "pickuuid", PICK_ONE);
    assert!(
        pick["gatekeeper"]["$null"].as_bool().unwrap_or(false),
        "the pick's gatekeeper is NULL: {}",
        pick["gatekeeper"]
    );
    assert_eq!(pick["toppick"], json!(true), "toppick is a real boolean");
    assert_eq!(pick["enabled"], json!(true), "and so is enabled");
    assert_eq!(
        cell_clr(&plugin_dump, "userpicks", "pickuuid", PICK_ONE, "toppick"),
        "System.Boolean",
        "the driver materialises toppick as a Boolean, not as the text SQLite's \
         TB311 made it"
    );
    assert_eq!(
        cell_clr(&plugin_dump, "userpicks", "pickuuid", PICK_ONE, "pickuuid"),
        "System.Guid",
        "and pickuuid as a Guid, so the listing adds OSD.FromUUID at 330"
    );
    assert_eq!(
        cell_clr(
            &plugin_dump,
            "classifieds",
            "creatoruuid",
            C,
            "classifieduuid"
        ),
        "System.Guid",
        "as does classifieds' key"
    );
    assert_eq!(
        pick["snapshotuuid"].as_str(),
        Some(SNAPSHOT),
        "the varchar(36) snapshotuuid holds the canonical spelling the assignment \
         cast stores"
    );
    // The script's preferences write is an UPDATE over an empty `usersettings`, so
    // it stores nothing and the lower-casing it performs has a phase of its own.
    // What the dump shows here is the model the plugin kept after the write.
    assert_eq!(
        member(&plugin_answers["preferences_after"], "EMail"),
        json!(L_EMAIL),
        "the model the plugin kept after the write still has its case"
    );
    assert_eq!(
        plugin_dump["usersettings"]["rows"].as_array().map(Vec::len),
        Some(0),
        "and the UPDATE stored nothing over an empty table"
    );
    assert_eq!(
        plugin_dump["userdata"]["rows"].as_array().map(Vec::len),
        Some(0),
        "and the refused app-data write left userdata empty"
    );
    // The two UPDATE-only writes matched no row, so `userprofile` is still empty
    // and the direction phases' first read is the miss path that inserts it.
    assert_eq!(
        plugin_dump["userprofile"]["rows"].as_array().map(Vec::len),
        Some(0),
        "the two profile UPDATEs stored nothing, as they answer true over"
    );
}

/// The two profile UPDATEs over a row that is there.
///
/// `UpdateAvatarProperties` (709-724) stores `profileURL`, `profileImage`,
/// `profileAboutText`, `profileFirstImage` and `profileFirstText`, and
/// `UpdateAvatarInterests` (752-767) stores `profileWantToMask`,
/// `profileWantToText`, `profileSkillsMask`, `profileSkillsText` and
/// `profileLanguages`, both `UPDATE userprofile SET … WHERE "useruuid"=:uuid`.
/// Every other phase runs them over an empty `userprofile` table — the row is
/// created afterwards by `GetAvatarProperties`' miss path, and `write_parity`
/// asserts the table is still empty after the script — so both answer true over
/// no row and ten of the eleven columns the read answers have no evidence behind
/// them: a write that stored the wrong column, or none at all, would answer true
/// and dump an empty table exactly as these do.
///
/// This phase seeds the row with values neither write will keep, runs each side's
/// two writes over it, asserts the ten cells Npgsql's dump shows are the ones the
/// write was given with the CLR type beside them, and compares the two sides'
/// dumps cell for cell. It is the shape `the_stored_email_lower_cased` uses for
/// `usersettings`: the plugin writes and is dumped, then the cleanup and the
/// re-seed make this store's write meet the same state, and the two dumps are
/// compared.
async fn the_profile_updates_land(oracle: &str, raw: &sqlx::postgres::PgPool) {
    let body = json!({ "properties": properties_json(), "interests": interests_json() });

    // The plugin writes over the seeded row, and Npgsql dumps what it left.
    cleanup(raw).await;
    seed_profile_for_the_updates(raw, C).await;
    let plugin = pin(oracle, "store", &body);
    assert_eq!(
        plugin["properties_updated"],
        json!(true),
        "the properties write over a row that is there answers true"
    );
    assert_eq!(
        plugin["interests_updated"],
        json!(true),
        "and so does the interests write over the row the first one left"
    );
    assert_eq!(plugin["result"], json!(""), "and neither writes a message");
    let dump = pin(oracle, "dump", &owned_body());
    assert_profile_updates_landed(&dump, "the plugin's");

    // This store writes the same row from the same seeded state and Npgsql dumps
    // both, and the cleanup and the re-seed between them are what make the two
    // dumps comparable.
    cleanup(raw).await;
    seed_profile_for_the_updates(raw, C).await;
    let store = open_store().await;
    let rust = profile_updates(&store).await;
    store.close().await;
    assert_eq!(
        rust,
        json!({ "properties_updated": true, "interests_updated": true }),
        "and this store answers the same two trues over the same seeded row"
    );
    let rust_dump = pin(oracle, "dump", &owned_body());
    assert_profile_updates_landed(&rust_dump, "the rust write");
    assert_same_dump(&rust_dump, &dump, "the two profile UPDATEs");

    cleanup(raw).await;
}

/// The two profile UPDATEs alone, in the order `Store.Write` runs them.
async fn profile_updates(store: &ProfilesStore) -> Value {
    let properties_updated = store.update_avatar_properties(&properties()).await.unwrap();
    let interests_updated = store.update_avatar_interests(&interests()).await.unwrap();
    json!({
        "properties_updated": properties_updated,
        "interests_updated": interests_updated,
    })
}

/// One `userprofile` row whose ten written columns each hold a value the writes
/// will not. [`seed_profile`] does not serve here: its fixed values are the ones
/// `properties_json()` and `interests_json()` carry, so a dump taken after the
/// writes could not tell a write that landed from one that stored nothing.
/// `profileImage` and `profileFirstImage` are seeded swapped against the write's
/// pair for the same reason, and `profilePartner` — the one column neither write
/// names — is seeded [`PARTNER_SEED`], an owned id rather than the nil
/// `UserProfileProperties::new()` leaves `partner_id` at, because a column seeded
/// to the value a clobbering write would store proves nothing.
async fn seed_profile_for_the_updates(raw: &sqlx::postgres::PgPool, user: &str) {
    seed(
        raw,
        "INSERT INTO userprofile (useruuid, \"profilePartner\", \"profileAllowPublish\",          \"profileMaturePublish\", \"profileURL\", \"profileWantToMask\", \"profileWantToText\",          \"profileSkillsMask\", \"profileSkillsText\", \"profileLanguages\", \"profileImage\",          \"profileAboutText\", \"profileFirstImage\", \"profileFirstText\") \
         VALUES ($1::uuid, $2::uuid, false, false, $3, 11, $4, 13, $5, $6, $7::uuid, $8, \
         $9::uuid, $10)",
        &[
            user,
            PARTNER_SEED,
            "http://seeded.invalid",
            "seeded want",
            "seeded skills",
            "xx",
            SNAPSHOT,
            "seeded about",
            IMAGE,
            "seeded first life",
        ],
    )
    .await;
}

/// The ten cells the two UPDATEs store, each asserted against the value the write
/// was given and not against the seed it overwrote, with the CLR type beside the
/// two the plugin's hard casts decide.
fn assert_profile_updates_landed(dump: &Value, who: &str) {
    let row = dump_row(dump, "userprofile", "useruuid", C);
    for (column, expected) in [
        ("profileURL", "http://example.invalid"),
        ("profileImage", IMAGE),
        ("profileAboutText", "about"),
        ("profileFirstImage", SNAPSHOT),
        ("profileFirstText", "first life"),
        ("profileWantToMask", "7"),
        ("profileWantToText", "want"),
        ("profileSkillsMask", "3"),
        ("profileSkillsText", "skills"),
        ("profileLanguages", "en"),
    ] {
        assert_eq!(
            cell_rendered(&row[column]),
            expected,
            "{who}: {column} holds what the write was given, not the seeded value"
        );
    }
    assert_eq!(
        cell_rendered(&row["profilePartner"]),
        PARTNER_SEED,
        "{who}: profilePartner is the one column neither UPDATE names, so the \
         seeded value stands, and the seed is an owned id the writes cannot \
         produce rather than the nil the model defaults to"
    );
    assert_eq!(
        cell_clr(dump, "userprofile", "useruuid", C, "profileWantToMask"),
        "System.Int32",
        "{who}: the masks arrive as Int32, which the read's casts at 615 and 617 take"
    );
    assert_eq!(
        cell_clr(dump, "userprofile", "useruuid", C, "profileImage"),
        "System.Guid",
        "{who}: the uuid columns arrive as Guids, which DBGuid.FromDB takes"
    );
}

/// A dumped cell as the text it renders to, whatever class the driver
/// materialised it as: a JSON string is itself, an object carries its `$text`,
/// and a number or a boolean is its own spelling.
fn cell_rendered(cell: &Value) -> String {
    match cell {
        Value::String(text) => text.clone(),
        Value::Object(object) => object
            .get("$text")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or_else(|| panic!("the dumped cell carries no $text: {cell}")),
        other => other.to_string(),
    }
}

/// The two deletes name the two shapes on purpose, one run each and not two:
/// `delete_classified` names `AD_TWO`, a row the script never wrote, so it
/// answers true over no row and the ad the script did write is still there;
/// `delete_pick` names `PICK_ONE`, the row the script wrote, so the delete is
/// observed landing and no pick is left. That pair is what separates this
/// backend from SQLite's TB312, whose statement and bind disagree and whose row
/// survives.
async fn the_deletes(oracle: &str, raw: &sqlx::postgres::PgPool) {
    // The cross-read's own doc: each phase cleans up first, so no phase meets a
    // row another left. `write_parity` ends over the rows its Rust side wrote,
    // and without this the plugin's write script below would run over them —
    // idempotent while they are exactly the script's own rows, a shared-key
    // refusal the moment one more classified row exists.
    cleanup(raw).await;
    let plugin_answers = pin(oracle, "store", &script_body());
    let deletes = pin(oracle, "store", &delete_body());
    let plugin_dump = pin(oracle, "dump", &owned_body());
    cleanup(raw).await;

    let store = open_store().await;
    let rust_answers = script_apply(&store).await;
    let rust_deletes = delete_apply(&store).await;
    store.close().await;
    let rust_dump = pin(oracle, "dump", &owned_body());

    assert_same_answers(&plugin_answers, &rust_answers, "the write script");
    assert_eq!(
        deletes, rust_deletes,
        "the two deletes answered differently from the plugin"
    );
    assert_eq!(
        deletes["classified_deleted"],
        json!(true),
        "the classified delete works here, unlike SQLite's TB312"
    );
    assert_eq!(
        deletes["pick_deleted"],
        json!(true),
        "and the pick delete, whose statement and bind agree at 459-486"
    );
    assert_same_dump(&plugin_dump, &rust_dump, "the deletes");
    assert_eq!(
        plugin_dump["userpicks"]["rows"].as_array().map(Vec::len),
        Some(0),
        "the pick the script wrote is gone"
    );
    assert_eq!(
        plugin_dump["classifieds"]["rows"].as_array().map(Vec::len),
        Some(1),
        "and the ad is still there, because the delete named the one that was \
         never written"
    );
    cleanup(raw).await;
}

/// Direction one: the plugin writes and reads, then the Rust store reads the same
/// database. The first plugin read takes the properties miss path and inserts the
/// profile row, so the Rust read is compared with the plugin's second.
async fn direction_one(oracle: &str, raw: &sqlx::postgres::PgPool) {
    cleanup(raw).await;
    pin(oracle, "store", &script_body());
    let miss = pin(oracle, "get", &read_body());
    assert_eq!(
        miss["properties"]["found"],
        json!(true),
        "the profile miss path answers true"
    );
    // The preference read's miss never inserts, and its own message says so: the
    // INSERT at 906-907 is assigned to the local `query` *after* the command was
    // built from the SELECT at 903, so the SELECT runs again under the reader 892
    // left open and Npgsql refuses it.
    assert_eq!(
        miss["preferences"]["result"],
        json!(PREFERENCE_MISS_FAILURE),
        "the preference miss records the command it refused to run twice"
    );
    assert_eq!(
        miss["preferences"]["found"],
        json!(true),
        "and the method still answers true, as 922 does"
    );
    assert_eq!(
        miss["preferences"]["fields"],
        json!({
            "UserId": C,
            "IMViaEmail": false,
            "Visible": false,
            "EMail": "",
        }),
        "with the caller's model untouched"
    );
    assert_eq!(
        pin(oracle, "dump", &owned_body())["usersettings"]["rows"]
            .as_array()
            .map(Vec::len),
        Some(0),
        "and no usersettings row was ever created by a read"
    );

    let hit = pin(oracle, "get", &read_body());
    let rust_view = {
        let store = open_store().await;
        let view = read_all(&store, &read_body()).await;
        store.close().await;
        view
    };
    assert_same_view(&hit, &rust_view, "rust reads what the plugin wrote");
    // The second read is a hit, so the miss path's insert is what it reads back:
    // the same model twice, and a `userprofile` row the two sides agree on.
    assert_eq!(
        miss["properties"], hit["properties"],
        "the profile read answers the same model after the miss inserted it"
    );
    cleanup(raw).await;
}

/// Direction two: the Rust store writes and reads, then the plugin reads the same
/// database. Its first read is the properties miss path, so the plugin's read is
/// compared with the Rust store's second.
async fn direction_two(oracle: &str, raw: &sqlx::postgres::PgPool) {
    cleanup(raw).await;
    let store = open_store().await;
    let _written = script_apply(&store).await;
    let rust_miss = read_all(&store, &read_body()).await;
    let rust_hit = read_all(&store, &read_body()).await;
    store.close().await;
    assert_eq!(
        rust_miss["properties"], rust_hit["properties"],
        "the miss path inserts the row the hit path reads back"
    );
    assert_eq!(
        rust_miss["preferences"], rust_hit["preferences"],
        "and the preference miss writes nothing, so both reads answer the refusal"
    );
    let plugin_hit = pin(oracle, "get", &read_body());
    assert_same_view(&plugin_hit, &rust_hit, "the plugin reads what rust wrote");
    cleanup(raw).await;
}

/// The three list reads and the single-row reads over an identity with no rows of
/// its own, which is what shows they are scoped rather than merely answering.
///
/// Two bodies, because the properties miss path **inserts** the `userprofile` row
/// and `GetUserImageAssets`' third query reads that row: one body naming the
/// creator alone is read by both sides while the row is still absent, and one
/// naming the user is read by the plugin twice — the first read taking the miss
/// path that inserts — and compared with this store's read of the row that
/// inserted. Comparing one body across both sides would compare the plugin's read
/// of a database before the insert with this store's read after it, and the two
/// `image_assets` answers would differ by exactly the row neither of them was
/// asked about.
async fn scoped_to_no_one(oracle: &str, raw: &sqlx::postgres::PgPool) {
    cleanup(raw).await;

    // The three list reads over a creator with nothing.
    let lists = json!({ "creator": OTHER });
    let plugin_lists = pin(oracle, "get", &lists);
    let store = open_store().await;
    let rust_lists = read_all(&store, &lists).await;
    store.close().await;
    assert_same_view(&plugin_lists, &rust_lists, "a creator with no rows");
    assert_eq!(
        rows_of(&plugin_lists, "classifieds"),
        0,
        "the classifieds list is empty for it"
    );
    assert_eq!(
        rows_of(&plugin_lists, "picks"),
        0,
        "and so is the picks list"
    );
    assert_eq!(
        rows_of(&plugin_lists, "image_assets"),
        0,
        "and the image assets are empty too, all three queries of 794-869 finding \
         no row"
    );

    // The four single-row reads over a user with nothing.
    let user_body = json!({
        "user": OTHER,
        "target": T_NOTE,
        "target_two": T_NOTE_TWO,
    });
    pin(oracle, "get", &user_body);
    let hit = pin(oracle, "get", &user_body);
    let store = open_store().await;
    let rust_view = read_all(&store, &user_body).await;
    store.close().await;
    assert_same_view(&hit, &rust_view, "a user with no rows");
    assert_eq!(
        hit["properties"]["fields"]["UserId"],
        json!(OTHER),
        "the properties miss path inserted the row for it and the second read \
         answers that row"
    );
    assert!(
        hit["notes"]["fields"].get("Notes").is_none(),
        "a note read over no row leaves the caller's null value out of the record, \
         as 513-517's missing else branch does: {}",
        hit["notes"]
    );
    assert_eq!(
        hit["preferences"]["result"],
        json!(PREFERENCE_MISS_FAILURE),
        "and the preference read still answers its refusal, because a read never \
         creates the row"
    );

    // The pick read over a row that is not there. `GetPickInfo` builds its model at
    // 350 and returns it at 402 whether or not the `while (reader.Read())` at 366
    // ever ran, so it never hands back null and `Store.Read`'s `found == null`
    // branch at 87-88 is dead on this backend: the answer is `found` true with the
    // field initialisers, which is exactly what this store returns. The expected
    // record is spelled out from the C# initialisers and not taken from
    // `UserProfilePick::new()`, which is what the branch under test calls.
    let missing = pin(oracle, "get", &json!({ "creator": C, "pick": PICK_ONE }));
    assert_eq!(
        missing["pick_info"]["found"],
        json!(true),
        "the plugin answers a model for a pick that is not there, because 402 \
         returns the one 350 built"
    );
    let store = open_store().await;
    let fresh = store.get_pick_info(uuid(C), uuid(PICK_ONE)).await.unwrap();
    store.close().await;
    assert_eq!(
        pick_fields(&fresh),
        missing["pick_info"]["fields"],
        "and this store answers the same model for the same read"
    );
    assert_eq!(
        pick_fields(&fresh),
        json!({
            "PickId": ZERO_UUID,
            "CreatorId": ZERO_UUID,
            "TopPick": false,
            "Name": "",
            "OriginalName": "",
            "Desc": "",
            "ParcelId": ZERO_UUID,
            "SnapshotId": ZERO_UUID,
            "ParcelName": "",
            "SimName": "",
            "GlobalPos": "<0,0,0>",
            "Gatekeeper": "",
            "SortOrder": 0,
            "Enabled": false,
        }),
        "and this store answers the fresh model for the same read"
    );
    cleanup(raw).await;
}

/// A row an outside writer seeded: an empty `description`, which the plugin's
/// local at 372-380 replaces with `"No description given."` and then never reads,
/// and a `gatekeeper` the read never looks at. Both answers are the model's empty
/// initialiser, where the SQLite plugin's 384 reads the column and the MySQL
/// plugin's 384 does too.
async fn the_dropped_description_fallback(oracle: &str, raw: &sqlx::postgres::PgPool) {
    cleanup(raw).await;
    seed_pick(raw, PICK_DESC, C, "no description", "", Some("kept")).await;
    let body = json!({ "creator": C, "pick": PICK_DESC });
    let plugin_pick = pin(oracle, "get", &body);
    let store = open_store().await;
    let rust_pick = read_all(&store, &body).await;
    store.close().await;
    assert_same_view(&plugin_pick, &rust_pick, "the seeded pick");
    assert_eq!(
        plugin_pick["pick_info"]["fields"]["Desc"],
        json!(""),
        "the description fallback is computed and never read"
    );
    assert_eq!(
        plugin_pick["pick_info"]["fields"]["Gatekeeper"],
        json!(""),
        "and the gatekeeper column is never read"
    );
    assert_eq!(
        cell_text(
            &dump_row(
                &pin(oracle, "dump", &owned_body()),
                "userpicks",
                "pickuuid",
                PICK_DESC
            )["gatekeeper"]
        ),
        Some("kept"),
        "the stored gatekeeper is there for the read to drop"
    );
    cleanup(raw).await;
}

/// The stored email is lower-cased at 944, and only on the write: the read at 899
/// answers the stored text as it stands, so a row anything other than this
/// plugin's own UPDATE wrote keeps its case. The seeded row is also what makes the
/// UPDATE land at all — the write script's preferences call is an UPDATE over an
/// empty `usersettings`, and nothing on this backend's read path ever creates that
/// row, so the script's UPDATE matches nothing.
///
/// The seeded flags are the opposite of the ones the write binds, so the dump
/// shows the UPDATE landing and not merely a row that was already there.
async fn the_stored_email_lower_cased(oracle: &str, raw: &sqlx::postgres::PgPool) {
    // The plugin writes, and Npgsql dumps the row it left.
    cleanup(raw).await;
    seed_settings(raw, C, false, true, L_SEEDED).await;
    let plugin = pin(
        oracle,
        "store",
        &json!({ "preferences": preferences_json() }),
    );
    assert_eq!(
        plugin["preferences_updated"],
        json!(true),
        "the preferences write over a row that is there answers true"
    );
    assert_eq!(plugin["result"], json!(""), "and writes no message");
    let dump = pin(oracle, "dump", &owned_body());
    let row = dump_row(&dump, "usersettings", "useruuid", C);
    assert_eq!(
        row["email"],
        json!(L_STORED),
        "the stored email is lower-cased, À and all"
    );
    assert_eq!(
        row["imviaemail"],
        json!(true),
        "and the UPDATE landed the flags it was given"
    );
    assert_eq!(row["visible"], json!(false), "over the seeded ones");
    assert_eq!(
        cell_clr(&dump, "usersettings", "useruuid", C, "imviaemail"),
        "System.Boolean",
        "the two flags are booleans, which the read casts to text at 877-878 and \
         parses back with bool.TryParse at 897-898"
    );
    assert_eq!(
        member(&plugin["preferences_after"], "EMail"),
        json!(L_EMAIL),
        "while the model the plugin kept after the write still has its case"
    );

    // This store writes the same row from the same seeded state and reads it back,
    // and Npgsql dumps both. The cleanup and the re-seed between them are what make
    // the two dumps comparable: the plugin's write ran over a row this phase seeded
    // and so did this one.
    cleanup(raw).await;
    seed_settings(raw, C, false, true, L_SEEDED).await;
    let store = open_store().await;
    let rust_written = store.update_user_preferences(&preferences()).await.unwrap();
    let mut prefs = UserPreferences {
        user_id: uuid(C),
        ..UserPreferences::new()
    };
    let mut result = String::new();
    let rust_found = store
        .get_user_preferences(&mut prefs, &mut result)
        .await
        .unwrap();
    store.close().await;
    assert!(
        rust_written,
        "the Rust write over the same row answers true"
    );
    assert!(rust_found, "and the Rust read answers true");
    assert_eq!(result, "", "with no message");
    assert_eq!(
        prefs.email, L_STORED,
        "and the Rust read answers the stored text as it stands"
    );
    let rust_dump = pin(oracle, "dump", &owned_body());
    assert_same_dump(&dump, &rust_dump, "the lower-cased email");

    // The plugin reads the row this store wrote back, and the comparison is on the
    // one entry the phase is about. The plugin's `get` also takes the properties
    // miss path and inserts the `userprofile` row for `C`, so no dump is compared
    // after it and the next phase cleans up before it writes.
    let hit = pin(oracle, "get", &json!({ "user": C }));
    assert_eq!(
        hit["preferences"]["result"],
        json!(""),
        "a hit writes no message"
    );
    assert_same_view(
        &hit["preferences"],
        &json!({
            "found": rust_found,
            "result": result,
            "fields": preference_fields(&prefs),
        }),
        "the lower-cased email both sides read",
    );
    assert_eq!(
        hit["preferences"]["fields"]["EMail"],
        json!(L_STORED),
        "and the read answers the stored text as it stands, not the case the model \
         was written with"
    );
    cleanup(raw).await;
}

/// Both app-data operations are refused before the server plans anything:
/// `UserAppData.UserId` is a `string` (`UserProfiles.cs` 116-122),
/// `PGSQLManager.DbtypeFromType` types a string parameter as
/// `NpgsqlDbType.Varchar` (251-284), and the `"UserId"` column is a `uuid`. So the
/// read's appended INSERT (993-999) and the write's `DataVal` bind from `DataKey`
/// at 1044 — SQLite's TB316 and MySQL's TB325 — are unreachable here, and
/// `userdata` stays empty however many writes are attempted.
async fn the_unreachable_app_data(oracle: &str, raw: &sqlx::postgres::PgPool) {
    cleanup(raw).await;
    let body = json!({ "user": C, "tag": TAG });
    let plugin_app = pin(oracle, "get", &body);
    assert_eq!(
        plugin_app["app_data"]["found"],
        json!(false),
        "the app-data read answers false"
    );
    assert_eq!(
        plugin_app["app_data"]["result"],
        json!(APP_DATA_UUID_PARAMETER_FAILURE),
        "with the server's refusal as its message"
    );

    let store = open_store().await;
    let mut app = UserAppData {
        user_id: C.to_string(),
        tag_id: TAG.to_string(),
        ..UserAppData::new()
    };
    let mut result = String::new();
    let found = store
        .get_user_app_data(&mut app, &mut result)
        .await
        .unwrap();
    let rust_app = json!({
        "found": found,
        "result": result,
        "fields": app_data_fields(&app),
    });
    let rust_set = store.set_user_app_data(&app_data()).await.unwrap();
    store.close().await;
    assert_same_view(
        &plugin_app["app_data"],
        &rust_app,
        "the app-data read both sides answer",
    );
    assert!(!rust_set, "as the app-data write does");

    let written = pin(oracle, "store", &json!({ "set_app_data": app_data_json() }));
    assert_eq!(
        written["app_data_set"],
        json!(false),
        "and the plugin's write answers false too"
    );
    assert_eq!(
        pin(oracle, "dump", &owned_body())["userdata"]["rows"]
            .as_array()
            .map(Vec::len),
        Some(0),
        "and userdata is still empty"
    );
    cleanup(raw).await;
}

/// The three upserts carry no `WHERE` on their UPDATE. Over one existing row a
/// write re-keys it — the `WHERE NOT EXISTS` then finds the CTE returned a row and
/// inserts nothing, so the table holds one row under the *written* id. Over two,
/// both are re-keyed to the same id, the second trips the table's own constraint
/// and nothing is written at all.
async fn the_rekey_and_the_refusal(oracle: &str, raw: &sqlx::postgres::PgPool) {
    for table in ["classifieds", "userpicks", "usernotes"] {
        // --- one row: the write re-keys it
        cleanup(raw).await;
        seed_rows(raw, table, false).await;
        let plugin_one = pin(oracle, "store", &phase_body(table));
        let plugin_dump = pin(oracle, "dump", &owned_body());
        assert_eq!(
            plugin_one[answer_key(table)],
            json!(true),
            "the {table} write over one row answers true"
        );
        assert_eq!(
            rows_of(&plugin_dump, table),
            1,
            "{table} holds one row in and one row out, so the write re-keyed it \
             rather than inserting a second"
        );
        assert!(
            plugin_dump[table]["rows"]
                .as_array()
                .unwrap()
                .iter()
                .all(|row| cell_text(&row[phase_id_column(table)]) != Some(phase_seeded_id(table))),
            "the seeded {table} id {} is gone",
            phase_seeded_id(table)
        );
        let rekeyed = dump_row(
            &plugin_dump,
            table,
            phase_id_column(table),
            phase_written(table),
        );
        assert_eq!(
            rekeyed[phase_value_column(table)],
            json!("re-keyed"),
            "and the one {table} row now holds the written value under the written id"
        );

        cleanup(raw).await;
        seed_rows(raw, table, false).await;
        let store = open_store().await;
        let rust_one = phase_write(&store, table).await;
        store.close().await;
        let rust_dump = pin(oracle, "dump", &owned_body());
        assert_same_dump(&plugin_dump, &rust_dump, "{table}: the re-keyed row");
        assert_eq!(
            rows_of(&rust_dump, table),
            1,
            "{table} re-keyed on the Rust side too"
        );
        let rust_one = match rust_one {
            Ok(value) => value,
            Err(error) => {
                panic!("{table}: the re-key write reported {error}, where the plugin answers")
            }
        };
        assert_eq!(
            json!(rust_one),
            plugin_one[answer_key(table)],
            "{table}: the re-key write answered differently from the plugin"
        );

        // --- two rows: the write lands nothing
        cleanup(raw).await;
        seed_rows(raw, table, true).await;
        let seeded = counts(raw).await;
        let plugin_two = pin(oracle, "store", &phase_body(table));
        let two_dump = pin(oracle, "dump", &owned_body());
        assert_eq!(
            plugin_two[answer_key(table)],
            json!(false),
            "the {table} write over two rows answers false"
        );
        // Only `UpdateClassifiedRecord`'s catch at 206-211 copies the server's
        // message into `result`; `UpdatePicksRecord`'s at 449-453 writes nothing,
        // and `UpdateAvatarNotes`' at 563-567 writes nothing either, which is the
        // empty string `Store.Write` initialised it to.
        match table {
            "classifieds" => assert!(
                !plugin_two["result"].as_str().unwrap_or("").is_empty(),
                "the classifieds refusal recorded the server's message: {}",
                plugin_two["result"]
            ),
            "userpicks" => assert!(
                plugin_two.get("result").is_none(),
                "the picks refusal recorded no message at all"
            ),
            _ => assert_eq!(
                plugin_two["result"],
                json!(""),
                "the notes refusal left `result` at the empty string it started from"
            ),
        }
        assert_eq!(
            rows_of(&two_dump, table),
            2,
            "{table} still holds both seeded rows"
        );
        for id in phase_seeded_ids(table) {
            let row = dump_row(&two_dump, table, phase_id_column(table), id);
            assert_eq!(
                row[phase_value_column(table)],
                json!(phase_seeded_value(table, id)),
                "the {table} row {id} is untouched by a write that failed"
            );
        }

        cleanup(raw).await;
        seed_rows(raw, table, true).await;
        let store = open_store().await;
        let rust_two = phase_write(&store, table).await;
        store.close().await;
        // `update_avatar_notes` and `update_picks_record` answer the false the pin
        // answers; `update_classified_record` reports the failure instead, because
        // the pin's message there is the server's own text and depends on the
        // connection string's `Include Error Detail` key, so it is not one string
        // to carry. Either way nothing is written, which is what the counts say.
        match &rust_two {
            Ok(value) => assert!(
                !value,
                "{table}: the Rust write over two rows answered true"
            ),
            Err(StoreError::Db(_)) => {}
            other => panic!("{table}: the Rust write over two rows answered {other:?}"),
        }
        assert_eq!(
            counts(raw).await,
            seeded,
            "{table}: a refused write changed no count"
        );
        let refused_dump = pin(oracle, "dump", &owned_body());
        assert_eq!(
            rows_of(&refused_dump, table),
            2,
            "{table} still holds both rows"
        );
        for id in phase_seeded_ids(table) {
            let row = dump_row(&refused_dump, table, phase_id_column(table), id);
            assert_eq!(
                row[phase_value_column(table)],
                json!(phase_seeded_value(table, id)),
                "the Rust {table} row {id} is untouched by the write that failed"
            );
        }
        cleanup(raw).await;
    }
}

/// Seed the rows one re-key or refusal phase starts from, every one under the
/// owned creator. The re-key starts from the single `*_SEED` row; the refusal
/// starts from the two `*_ROW_A` and `*_ROW_B` rows, which is the only shape two
/// rows can take on a table whose unique key both writes would collapse onto.
async fn seed_rows(raw: &sqlx::postgres::PgPool, table: &str, two: bool) {
    match table {
        "classifieds" => {
            if two {
                seed_classified(raw, C, AD_ROW_A, "3", "seeded ad", "d").await;
                seed_classified(raw, C, AD_ROW_B, "3", "second ad", "d").await;
            } else {
                seed_classified(raw, C, AD_SEED, "3", "seeded ad", "d").await;
            }
        }
        "userpicks" => {
            if two {
                seed_pick(raw, PICK_ROW_A, C, "seeded pick", "d", None).await;
                seed_pick(raw, PICK_ROW_B, C, "second pick", "d", None).await;
            } else {
                seed_pick(raw, PICK_SEED, C, "seeded pick", "d", None).await;
            }
        }
        "usernotes" => {
            if two {
                seed_note(raw, C, NOTE_ROW_A, "seeded note").await;
                seed_note(raw, C, NOTE_ROW_B, "second note").await;
            } else {
                seed_note(raw, C, NOTE_SEED, "seeded note").await;
            }
        }
        other => panic!("no phase for {other}"),
    }
}

/// The two ids the refusal phase seeds, in the phase's id column.
fn phase_seeded_ids(table: &str) -> &'static [&'static str] {
    match table {
        "classifieds" => &[AD_ROW_A, AD_ROW_B][..],
        "userpicks" => &[PICK_ROW_A, PICK_ROW_B][..],
        _ => &[NOTE_ROW_A, NOTE_ROW_B][..],
    }
}

/// The one id the re-key phase seeds, which the write must leave no row under.
fn phase_seeded_id(table: &str) -> &'static str {
    match table {
        "classifieds" => AD_SEED,
        "userpicks" => PICK_SEED,
        _ => NOTE_SEED,
    }
}

/// The id the phase's write re-keys a row to.
fn phase_written(table: &str) -> &'static str {
    match table {
        "classifieds" => AD_WRITE,
        "userpicks" => PICK_WRITE,
        _ => NOTE_WRITE,
    }
}

/// The column that identifies a row of one table in the dump.
fn phase_id_column(table: &str) -> &'static str {
    match table {
        "classifieds" => "classifieduuid",
        "userpicks" => "pickuuid",
        _ => "targetuuid",
    }
}

/// The column whose value shows whether a row was written over.
fn phase_value_column(table: &str) -> &'static str {
    match table {
        "classifieds" => "name",
        "userpicks" => "name",
        _ => "notes",
    }
}

/// The value a seeded row of one table holds, which a refused write must leave.
fn phase_seeded_value(table: &str, id: &str) -> &'static str {
    match (table, id) {
        ("classifieds", AD_ROW_A) => "seeded ad",
        ("classifieds", AD_ROW_B) => "second ad",
        ("userpicks", PICK_ROW_A) => "seeded pick",
        ("userpicks", PICK_ROW_B) => "second pick",
        ("usernotes", NOTE_ROW_A) => "seeded note",
        _ => "second note",
    }
}

/// The key the plugin's `store` answer carries for one table's write.
fn answer_key(table: &str) -> &'static str {
    match table {
        "classifieds" => "classified_updated",
        "userpicks" => "pick_updated",
        _ => "note_updated",
    }
}

/// The write body for one table's phase.
fn phase_body(table: &str) -> Value {
    match table {
        "classifieds" => json!({ "classified": {
            "ClassifiedId": AD_WRITE,
            "CreatorId": C,
            "Category": 1,
            "Name": "re-keyed",
            "Description": "",
            "ParcelId": PARCEL,
            "ParentEstate": 0,
            "SnapshotId": SNAPSHOT,
            "SimName": "s",
            "GlobalPos": "<0,0,0>",
            "ParcelName": "",
            "Flags": 0,
            "Price": 40000,
        }}),
        "userpicks" => json!({ "pick": {
            "PickId": PICK_WRITE,
            "CreatorId": C,
            "Name": "re-keyed",
            "SortOrder": 1,
        }}),
        _ => json!({ "note": {
            "UserId": C,
            "TargetId": NOTE_WRITE,
            "Notes": "re-keyed",
        }}),
    }
}

/// The same write through the Rust store.
async fn phase_write(store: &ProfilesStore, table: &str) -> Result<bool, StoreError> {
    match table {
        "classifieds" => {
            let mut ad = UserClassifiedAdd {
                classified_id: uuid(AD_WRITE),
                creator_id: uuid(C),
                category: 1,
                name: "re-keyed".to_string(),
                parcel_id: uuid(PARCEL),
                snapshot_id: uuid(SNAPSHOT),
                sim_name: "s".to_string(),
                global_pos: "<0,0,0>".to_string(),
                price: 40000,
                ..UserClassifiedAdd::new()
            };
            store.update_classified_record(&mut ad).await
        }
        "userpicks" => {
            let pick = UserProfilePick {
                pick_id: uuid(PICK_WRITE),
                creator_id: uuid(C),
                name: "re-keyed".to_string(),
                sort_order: 1,
                ..UserProfilePick::new()
            };
            store.update_picks_record(&pick).await
        }
        _ => {
            let note = UserProfileNotes {
                user_id: uuid(C),
                target_id: uuid(NOTE_WRITE),
                notes: Some("re-keyed".to_string()),
            };
            store.update_avatar_notes(&note).await
        }
    }
}

/// How many rows one table holds in a dump.
fn rows_of(dump: &Value, table: &str) -> usize {
    dump[table]["rows"]
        .as_array()
        .unwrap_or_else(|| panic!("the {table} dump carries no rows array: {dump}"))
        .len()
}

// ------------------------------------------------------------------ bounds

/// The bound this backend reaches and the MySQL plugin's declared widths made
/// unreachable: PostgreSQL's `text` is unbounded, so a single row can carry more
/// than `profiles.row-bytes` allows and the four reads that decode a `text`
/// column refuse it before Ferroan decodes it into owned text. Each of the four is driven, and
/// each has a control row of ordinary size that still reads, so removing a bound
/// or adding one to a column that is not charged fails here. The refusals are
/// counted as well as returned, because a bound that refused without reporting
/// would leave no readout.
#[tokio::test]
async fn profiles_pgsql_single_row_bounds_refuse() {
    assert_eq!(
        MAX_ROW_TEXT_BYTES, DOCUMENTED_MAX_ROW_TEXT_BYTES,
        "the row bound moved away from the number docs/LIMITS.md publishes"
    );

    // This test needs the PostgreSQL server, which only `cargo xtask profiles cross
    // postgres` starts and points at. With no URL there is nothing to run against, so
    // it says so on stderr and passes, as the other database-backed tests in this
    // crate do; with the cross-read's gate set and no URL the variable is mis-set and
    // the test fails rather than skipping, because the task maps a zero exit to
    // success and would report a bounds check that checked nothing.
    let url = std::env::var("FERROAN_POSTGRES_URL").unwrap_or_default();
    let gated = std::env::var("FERROAN_PROFILES_POSTGRES_CROSS")
        .ok()
        .as_deref()
        == Some("1");
    if url.is_empty() {
        assert!(
            !gated,
            "FERROAN_PROFILES_POSTGRES_CROSS=1 but FERROAN_POSTGRES_URL is unset or empty"
        );
        eprintln!(
            "FERROAN_POSTGRES_URL is unset; the PostgreSQL profiles bounds test was not \
             run. `cargo xtask profiles cross postgres` is what sets it."
        );
        return;
    }

    let _server = SERVER.lock().await;
    let _guard = bounds().await;
    let raw = raw_pool().await;
    cleanup(&raw).await;
    let before = counts(&raw).await;
    let refusals = refuse_count(ferroan_diag::PROFILES_ROW_BYTES);

    let oversize = "x".repeat(DOCUMENTED_MAX_ROW_TEXT_BYTES + 1);
    seed_classified(&raw, B_CREATOR, B_AD, "3", "oversized ad", &oversize).await;
    seed_classified(&raw, B_CREATOR, B_AD_OK, "3", "ordinary ad", "ordinary").await;
    seed_note(&raw, B_CREATOR, B_NOTE, &oversize).await;
    seed_note(&raw, B_CREATOR, B_NOTE_OK, "ordinary note").await;
    seed_pick(&raw, B_PICK, B_CREATOR, "oversized pick", &oversize, None).await;
    seed_pick(
        &raw,
        B_PICK_OK,
        B_CREATOR,
        "ordinary pick",
        "ordinary",
        None,
    )
    .await;
    seed_profile(&raw, B_PROFILE, &oversize).await;
    seed_profile(&raw, B_PROFILE_OK, "ordinary about").await;

    let store = open_store().await;

    let mut ad = UserClassifiedAdd {
        classified_id: uuid(B_AD),
        ..UserClassifiedAdd::new()
    };
    let error = store
        .get_classified_info(&mut ad)
        .await
        .expect_err("a classified past the text bound is refused, not truncated");
    assert!(
        matches!(error, StoreError::RowBytes),
        "the classified refusal names the text bound, not a database failure: {error}"
    );

    let mut ordinary = UserClassifiedAdd {
        classified_id: uuid(B_AD_OK),
        ..UserClassifiedAdd::new()
    };
    assert!(
        store
            .get_classified_info(&mut ordinary)
            .await
            .expect("the control classified reads"),
        "the control classified read answers true"
    );
    assert_eq!(
        ordinary.name, "ordinary ad",
        "and fills the row that is under the bound"
    );

    let mut notes = UserProfileNotes::new(uuid(B_CREATOR), uuid(B_NOTE));
    let error = store
        .get_avatar_notes(&mut notes)
        .await
        .expect_err("a note past the text bound is refused, not truncated");
    assert!(
        matches!(error, StoreError::RowBytes),
        "the note refusal names the text bound: {error}"
    );

    let mut ordinary_notes = UserProfileNotes::new(uuid(B_CREATOR), uuid(B_NOTE_OK));
    assert!(
        store
            .get_avatar_notes(&mut ordinary_notes)
            .await
            .expect("the control note reads"),
        "the control note read answers true"
    );
    assert_eq!(
        ordinary_notes.notes.as_deref(),
        Some("ordinary note"),
        "and carries the row that is under the bound"
    );

    let error = store
        .get_pick_info(uuid(B_CREATOR), uuid(B_PICK))
        .await
        .expect_err("a pick past the text bound is refused, not truncated");
    assert!(
        matches!(error, StoreError::RowBytes),
        "the pick refusal names the text bound: {error}"
    );

    let ordinary_pick = store
        .get_pick_info(uuid(B_CREATOR), uuid(B_PICK_OK))
        .await
        .expect("the control pick reads");
    assert_eq!(
        ordinary_pick.name, "ordinary pick",
        "and the control pick fills"
    );

    let mut props = UserProfileProperties {
        user_id: uuid(B_PROFILE),
        ..UserProfileProperties::new()
    };
    let error = store
        .get_avatar_properties(&mut props)
        .await
        .expect_err("a profile past the text bound is refused, not truncated");
    assert!(
        matches!(error, StoreError::RowBytes),
        "the profile refusal names the text bound: {error}"
    );

    let mut ordinary_props = UserProfileProperties {
        user_id: uuid(B_PROFILE_OK),
        ..UserProfileProperties::new()
    };
    assert!(
        store
            .get_avatar_properties(&mut ordinary_props)
            .await
            .expect("the control profile reads"),
        "the control profile read answers true"
    );
    assert_eq!(
        ordinary_props.about_text, "ordinary about",
        "and the control profile fills"
    );

    store.close().await;

    assert_eq!(
        refuse_count(ferroan_diag::PROFILES_ROW_BYTES) - refusals,
        4,
        "each of the four refusals reported the limit once, and no control read \
         reported anything"
    );

    // --------------------------------------------- the wire half of the bound
    //
    // The four refusals above prove the flag fires and reports. They cannot
    // prove the projection beside it: a row past the bound is refused whether or
    // not the server sent its charged cells, so the error, the answer and the
    // counter all look the same with the `CASE WHEN` removed. A test built only
    // on the refusal would therefore survive the defect the projection exists to
    // remove — several gigabytes of `classifieds.description` crossing the wire
    // into the driver's row buffer before `profiles.row-bytes` fires.
    //
    // What shows the difference is the statement itself, run over the rows just
    // seeded: each read's own string, bound the way the read binds it. Over the
    // bound every charged cell answers NULL, because the server stopped the bytes
    // rather than the driver dropping them; under the bound every charged cell
    // answers the text the row stores, so the projection disturbs nothing a read
    // keeps.
    let classified_charged = [
        "category",
        "name",
        "description",
        "simname",
        "posglobal",
        "parcelname",
    ];
    let (flag, cells) = statement_cells(
        &raw,
        &classified_info_sql(),
        &[uuid(B_AD)],
        &classified_charged,
    )
    .await;
    assert_eq!(flag, "1", "the over-bound classified carries the flag");
    assert_not_transferred("classifieds", &cells);
    let (flag, cells) = statement_cells(
        &raw,
        &classified_info_sql(),
        &[uuid(B_AD_OK)],
        &classified_charged,
    )
    .await;
    assert_eq!(flag, "0", "the control classified carries no flag");
    assert_transferred("classifieds", &cells);
    assert_eq!(
        cell(&cells, "name").as_deref(),
        Some("ordinary ad"),
        "and the control's stored text is the text it answers"
    );

    let (flag, cells) = statement_cells(
        &raw,
        &avatar_notes_sql(),
        &[uuid(B_CREATOR), uuid(B_NOTE)],
        &["notes"],
    )
    .await;
    assert_eq!(flag, "1", "the over-bound note carries the flag");
    assert_not_transferred("usernotes", &cells);
    let (flag, cells) = statement_cells(
        &raw,
        &avatar_notes_sql(),
        &[uuid(B_CREATOR), uuid(B_NOTE_OK)],
        &["notes"],
    )
    .await;
    assert_eq!(flag, "0", "the control note carries no flag");
    assert_transferred("usernotes", &cells);
    assert_eq!(
        cell(&cells, "notes").as_deref(),
        Some("ordinary note"),
        "and the control's stored text is the text it answers"
    );

    // The result column names, which is what a read asks the row by and what the
    // projection's `AS` answers: the quoted `"user"` and the mixed-case
    // `"profile…"` columns come back unquoted, as
    // [`super::store_pgsql`]'s own decoders name them.
    let pick_charged = [
        "description",
        "posglobal",
        "name",
        "user",
        "originalname",
        "simname",
        "snapshotuuid",
    ];
    let (flag, cells) = statement_cells(
        &raw,
        &pick_info_sql(),
        &[uuid(B_CREATOR), uuid(B_PICK)],
        &pick_charged,
    )
    .await;
    assert_eq!(flag, "1", "the over-bound pick carries the flag");
    assert_not_transferred("userpicks", &cells);
    let (flag, cells) = statement_cells(
        &raw,
        &pick_info_sql(),
        &[uuid(B_CREATOR), uuid(B_PICK_OK)],
        &pick_charged,
    )
    .await;
    assert_eq!(flag, "0", "the control pick carries no flag");
    assert_transferred("userpicks", &cells);
    assert_eq!(
        cell(&cells, "name").as_deref(),
        Some("ordinary pick"),
        "and the control's stored text is the text it answers"
    );

    let profile_charged = [
        "profileURL",
        "profileAboutText",
        "profileFirstText",
        "profileWantToText",
        "profileSkillsText",
        "profileLanguages",
    ];
    let (flag, cells) = statement_cells(
        &raw,
        &avatar_properties_sql(),
        &[uuid(B_PROFILE)],
        &profile_charged,
    )
    .await;
    assert_eq!(flag, "1", "the over-bound profile carries the flag");
    assert_not_transferred("userprofile", &cells);
    let (flag, cells) = statement_cells(
        &raw,
        &avatar_properties_sql(),
        &[uuid(B_PROFILE_OK)],
        &profile_charged,
    )
    .await;
    assert_eq!(flag, "0", "the control profile carries no flag");
    assert_transferred("userprofile", &cells);
    assert_eq!(
        cell(&cells, "profileAboutText").as_deref(),
        Some("ordinary about"),
        "and the control's stored text is the text it answers"
    );

    cleanup(&raw).await;
    assert_eq!(
        counts(&raw).await,
        before,
        "the shared server is left as found"
    );
}

/// Run one of the four single-row statements over one seeded row, bound the way
/// its read binds it, and answer the `__oversize` flag beside every charged
/// column's cell. A cell the server answered NULL for is `None`; a cell the
/// projection passed through is its stored text.
///
/// The statement is the read's own — `classified_info_sql()` and its three
/// siblings are what [`super::store_pgsql`]'s four reads run — so what this
/// measures is the string the production path puts on the wire, not a copy of
/// it.
async fn statement_cells(
    raw: &sqlx::postgres::PgPool,
    sql: &str,
    binds: &[uuid::Uuid],
    charged: &[&str],
) -> (String, Vec<(String, Option<String>)>) {
    let mut query = sqlx::query(sql);
    for value in binds {
        query = query.bind(*value);
    }
    let row = query
        .fetch_one(raw)
        .await
        .unwrap_or_else(|error| panic!("run a single-row statement: {error}\n{sql}"));
    let flag: String = row
        .try_get("__oversize")
        .unwrap_or_else(|error| panic!("read __oversize: {error}"));
    let cells = charged
        .iter()
        .map(|column| {
            let value: Option<String> = row
                .try_get(column)
                .unwrap_or_else(|error| panic!("read {column}: {error}"));
            ((*column).to_owned(), value)
        })
        .collect();
    (flag, cells)
}

/// One charged cell's answer, by column name.
fn cell(cells: &[(String, Option<String>)], column: &str) -> Option<String> {
    cells
        .iter()
        .find(|(name, _)| name == column)
        .map(|(_, value)| value.clone())
        .unwrap_or_else(|| panic!("no charged cell named {column}"))
}

/// The over-bound half: every charged cell of the row is NULL, because the
/// statement projected it under the bound and the server stopped its bytes.
fn assert_not_transferred(table: &str, cells: &[(String, Option<String>)]) {
    for (column, value) in cells {
        assert!(
            value.is_none(),
            "{table}: {column} is projected under the bound, so the server answers \
             NULL and the driver never buffers its bytes; it arrived carrying {} \
             byte(s) of stored text",
            value.as_ref().map_or(0, String::len)
        );
    }
}

/// The control half: every charged cell of a row under the bound is its stored
/// text, so the projection nulls nothing a read keeps.
fn assert_transferred(table: &str, cells: &[(String, Option<String>)]) {
    for (column, value) in cells {
        assert!(
            value.is_some(),
            "{table}: {column} of a row under the bound is transferred in full"
        );
    }
}

/// Seed `count` rows of one list table for one creator, in one statement.
///
/// The table has fifteen and thirteen `NOT NULL` columns, so 4,097 rows inserted
/// one at a time would be slower than the read under test. The row uuid is built
/// from `base + n` rather than chosen by hand for the same reason, and `base`
/// keeps each case's uuids clear of every hand-written id in either family.
async fn seed_list(
    raw: &sqlx::postgres::PgPool,
    table: &str,
    creator: &str,
    base: i64,
    count: i64,
    name: &str,
) {
    let base = base.to_string();
    let count = count.to_string();
    let sql = match table {
        "classifieds" => {
            "INSERT INTO classifieds (classifieduuid, creatoruuid, \
             creationdate, expirationdate, category, name, description, parceluuid, \
             parentestate, snapshotuuid, simname, posglobal, parcelname, \
             classifiedflags, priceforlisting) \
             SELECT ('534c0000-0000-4000-8000-' || lpad(to_hex($1::bigint + n), 12, '0'))::uuid, \
             $2::uuid, 1700000000, 1700604800, '3', $3, 'd', $4::uuid, 0, $5::uuid, \
             'seedsim', '<0,0,0>', 'Unknown', 0, 0 \
             FROM generate_series(1, $6::bigint) AS n"
        }
        "userpicks" => {
            "INSERT INTO userpicks (pickuuid, creatoruuid, toppick, \
             parceluuid, name, description, snapshotuuid, \"user\", originalname, \
             simname, posglobal, sortorder, enabled) \
             SELECT ('534c0000-0000-4000-8000-' || lpad(to_hex($1::bigint + n), 12, '0'))::uuid, \
             $2::uuid, true, $4::uuid, $3, 'd', $5, 'seedsim', 'orig', 'seedsim', \
             '<0,0,0>', 1, true \
             FROM generate_series(1, $6::bigint) AS n"
        }
        other => panic!("no list table {other}"),
    };
    seed(
        raw,
        sql,
        &[
            base.as_str(),
            creator,
            name,
            PARCEL,
            SNAPSHOT,
            count.as_str(),
        ],
    )
    .await;
}

/// The row count one list read answers, or the refusal it raised.
async fn list_case(
    store: &ProfilesStore,
    table: &str,
    raw: &sqlx::postgres::PgPool,
    case: usize,
    creator: &str,
    count: usize,
    name: &str,
) -> Result<usize, StoreError> {
    seed_list(raw, table, creator, lb_base(case), count as i64, name).await;
    let id = uuid(creator);
    match table {
        "classifieds" => store
            .get_classified_records(id)
            .await
            .map(|rows| rows.len()),
        "userpicks" => store.get_avatar_picks(id).await.map(|rows| rows.len()),
        other => panic!("no list table {other}"),
    }
}

/// The two list reads' bounds on this backend, which no committed case reached.
///
/// `get_classified_records` and `get_avatar_picks` each open a fresh
/// `LIMIT MAX_LIST_ROWS + 1` and charge the shared `ListGuard` per row, and every
/// other test in this file seeds a handful of rows, so dropping `guard.row()?`,
/// dropping the byte charge, or dropping the `+ 1` from the limit would have
/// survived the whole suite. The guard is shared code and the SQLite bounds tests
/// exercise it; what is measured here is that this backend's two reads reach it,
/// and that each refusal reports its limit exactly once.
///
/// PostgreSQL's `varchar(255)` is what makes the byte bound a different shape from
/// SQLite's. There one row's name can be a megabyte long, so the SQLite test lands
/// the bound with a single row; here no row carries more than 255 bytes of name
/// plus 36 of canonical uuid text, so the bound is reached by count instead, and
/// the threshold below is computed from the documented bound rather than written
/// out, because a hand-written 3,603 would survive the bound moving.
#[tokio::test]
async fn profiles_pgsql_list_bounds_refuse() {
    let url = std::env::var("FERROAN_POSTGRES_URL").unwrap_or_default();
    let gated = std::env::var("FERROAN_PROFILES_POSTGRES_CROSS")
        .ok()
        .as_deref()
        == Some("1");
    if url.is_empty() {
        assert!(
            !gated,
            "FERROAN_PROFILES_POSTGRES_CROSS=1 but FERROAN_POSTGRES_URL is unset or empty"
        );
        eprintln!(
            "FERROAN_POSTGRES_URL is unset; the PostgreSQL profiles list-bounds test \
             was not run. `cargo xtask profiles cross postgres` is what sets it."
        );
        return;
    }

    let _server = SERVER.lock().await;
    let _guard = bounds().await;
    let raw = raw_pool().await;
    cleanup(&raw).await;
    assert_no_foreign_rows(&raw).await;
    let before = counts(&raw).await;

    assert_eq!(
        MAX_LIST_ROWS, DOCUMENTED_MAX_LIST_ROWS,
        "docs/LIMITS.md records {DOCUMENTED_MAX_LIST_ROWS} rows for profiles.rows"
    );
    assert_eq!(
        MAX_LIST_BYTES, DOCUMENTED_MAX_LIST_BYTES,
        "docs/LIMITS.md records {DOCUMENTED_MAX_LIST_BYTES} bytes for profiles.row-bytes"
    );

    let store = open_store().await;
    let short = "ad";
    let long = "x".repeat(255);
    let per_row = UUID_TEXT_LEN + long.len();
    let at_bytes = DOCUMENTED_MAX_LIST_BYTES / per_row;
    assert!(
        at_bytes > 0 && at_bytes * per_row <= DOCUMENTED_MAX_LIST_BYTES,
        "the byte bound admits {at_bytes} rows of {per_row} bytes"
    );

    // The row bound, on both reads: everything up to the bound is kept, and the
    // row past it is refused and reports `profiles.rows` once.
    for (table, creator, over, case) in [
        ("classifieds", LB_ROWS, LB_ROWS_OVER, 0),
        ("userpicks", LB_PICKS, LB_PICKS_OVER, 4),
    ] {
        let kept = list_case(
            &store,
            table,
            &raw,
            case,
            creator,
            DOCUMENTED_MAX_LIST_ROWS,
            short,
        )
        .await
        .expect("a list at the row bound is kept");
        assert_eq!(kept, DOCUMENTED_MAX_LIST_ROWS, "{table} at the row bound");

        let refusals = refuse_count(ferroan_diag::PROFILES_ROWS);
        let error = list_case(
            &store,
            table,
            &raw,
            case + 1,
            over,
            DOCUMENTED_MAX_LIST_ROWS + 1,
            short,
        )
        .await
        .expect_err("one row past the bound must be refused");
        assert!(matches!(error, StoreError::Rows), "{table}: {error:?}");
        assert_eq!(
            refuse_count(ferroan_diag::PROFILES_ROWS) - refusals,
            1,
            "{table}: the row bound reported itself once through ferroan-diag"
        );
    }

    // The byte bound, on both reads: the rows that fit are kept whole, and the
    // first one that does not is refused and reports `profiles.row-bytes` once.
    for (table, creator, over, case) in [
        ("classifieds", LB_BYTES, LB_BYTES_OVER, 2),
        ("userpicks", LB_PICK_BYTES, LB_PICK_BYTES_OVER, 6),
    ] {
        let kept = list_case(&store, table, &raw, case, creator, at_bytes, &long)
            .await
            .expect("a list whose bytes land on the bound is kept");
        assert_eq!(kept, at_bytes, "{table} at the byte bound");

        let refusals = refuse_count(ferroan_diag::PROFILES_ROW_BYTES);
        let error = list_case(&store, table, &raw, case + 1, over, at_bytes + 1, &long)
            .await
            .expect_err("one row past the byte bound must be refused");
        assert!(matches!(error, StoreError::RowBytes), "{table}: {error:?}");
        assert_eq!(
            refuse_count(ferroan_diag::PROFILES_ROW_BYTES) - refusals,
            1,
            "{table}: the byte bound reported itself once through ferroan-diag"
        );
    }

    store.close().await;
    cleanup(&raw).await;
    assert_eq!(
        counts(&raw).await,
        before,
        "the shared server is left as found"
    );
}

/// The zero `pickuuid` this backend's list drops (TB397), at the store and at
/// the writer.
///
/// The pin's three plugins read the two columns two ways. SQLite and MySQL read
/// the stored text through the hard `(string)` cast and add `OSD.FromString`
/// (`SQLiteUserProfilesData.cs` 311-312, `MySQLUserProfilesData.cs` 336-337), so
/// the zero UUID stays its text and the writer keeps it: that is the shape
/// `fixtures/profiles/service.json`'s and `service-mysql.json`'s
/// "avatarpicksrequest after delete" steps record, and the committed 61-step
/// SQLite replay answers it byte for byte. PostgreSQL reads its `uuid` column
/// through `DBGuid.FromDB` and adds `OSD.FromUUID`
/// (`PGSQLUserProfilesData.cs` 330), whose writer drops the zero one, and
/// `service-postgres.json`'s same-named step records `{"name":"x"}` with no
/// member at all.
///
/// Both halves are asserted because each catches a wrong implementation the
/// other misses: a store that hands the zero UUID back as text fails the first,
/// and a writer that always inserts the member fails the second while the first
/// still passes. The capture reaches the same row through a `picks_update` whose
/// `PickId` is not a UUID — `OSD.DeserializeMembers`' `UUID.TryParse` absorbs the
/// text into the zero UUID, as `docs/found/Q34e.md` records — and seeding the
/// row directly is that row without the write path.
///
/// The URL-only shape is the two bounds tests' above: no URL, a printed reason
/// and a pass, because only `cargo xtask profiles cross postgres` points at a
/// server; the gate set without a URL is a mis-set variable and fails. The
/// `checks-linux` job sets `FERROAN_POSTGRES_URL` and loads
/// `fixtures/db/postgres/schema.sql`, so this runs there as they do.
#[tokio::test]
async fn profiles_pgsql_zero_pickuuid_is_dropped() {
    let url = std::env::var("FERROAN_POSTGRES_URL").unwrap_or_default();
    let gated = std::env::var("FERROAN_PROFILES_POSTGRES_CROSS")
        .ok()
        .as_deref()
        == Some("1");
    if url.is_empty() {
        assert!(
            !gated,
            "FERROAN_PROFILES_POSTGRES_CROSS=1 but FERROAN_POSTGRES_URL is unset or empty"
        );
        eprintln!(
            "FERROAN_POSTGRES_URL is unset; the PostgreSQL profiles zero-pickuuid test \
             was not run. `cargo xtask profiles cross postgres` is what sets it."
        );
        return;
    }

    let _server = SERVER.lock().await;
    let _guard = bounds().await;
    let raw = raw_pool().await;
    cleanup(&raw).await;
    let before = counts(&raw).await;

    // The row the postgres capture's step answers, beside one owned row as the
    // control: the read reaches both, so the member's absence is the zero UUID's
    // and not the read's. Both are scoped by the owner like every seed here.
    seed_pick(&raw, ZERO_UUID, B_CREATOR, "zero pick", "ordinary", None).await;
    seed_pick(
        &raw,
        B_PICK_ZERO,
        B_CREATOR,
        "control pick",
        "ordinary",
        None,
    )
    .await;

    let store = open_store().await;
    let records = store
        .get_avatar_picks(uuid(B_CREATOR))
        .await
        .expect("the list reads");
    let mut seen: Vec<(Option<String>, String)> = records
        .iter()
        .map(|record| (record.pick_uuid.clone(), record.name.clone()))
        .collect();
    seen.sort();
    assert_eq!(
        seen,
        vec![
            (None, "zero pick".to_string()),
            (Some(B_PICK_ZERO.to_string()), "control pick".to_string()),
        ],
        "the zero-uuid row answers None and the owned row keeps its text"
    );

    // The writer over the same two rows: the memberless row the postgres capture
    // records, and the member the other two plugins' captures keep.
    let closer = store.closer();
    let service = ProfilesService::new(store, None);
    let reply = service
        .avatar_picks_request(uuid(B_CREATOR))
        .await
        .expect("the list answers");
    let Osd::Array(rows) = &reply else {
        panic!("the reply is the list array, got {reply:?}");
    };
    assert_eq!(rows.len(), 2, "both rows the read answered are written");
    let mut zero: Option<&Osd> = None;
    let mut control: Option<&Osd> = None;
    for row in rows {
        match row.get("name") {
            Osd::String(text) if text == "zero pick" => zero = Some(row),
            Osd::String(text) if text == "control pick" => control = Some(row),
            other => panic!("an unexpected row name {other:?}"),
        }
    }
    let zero = zero.expect("the zero-uuid row is written");
    let control = control.expect("the owned row is written");
    assert!(
        !zero.contains_key("pickuuid"),
        "the memberless row the postgres capture records: {}",
        serialize_json_string(zero)
    );
    assert_eq!(
        serialize_json_string(zero),
        r#"{"name":"zero pick"}"#,
        "the row is the pin's recorded shape, member and all"
    );
    assert_eq!(
        serialize_json_string(control),
        format!(r#"{{"pickuuid":"{B_PICK_ZERO}","name":"control pick"}}"#),
        "the owned row keeps its identifier, in the order the writer inserts them"
    );
    closer.close().await;

    cleanup(&raw).await;
    assert_eq!(
        counts(&raw).await,
        before,
        "the shared server is left as found"
    );
}
