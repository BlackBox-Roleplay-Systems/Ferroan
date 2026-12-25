// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The estate save is whole or not at all (Q827).
//!
//! One save writes the settings row, then the ban delete and its inserts, then
//! a delete and its inserts for each of the six lists. Each test here refuses
//! one of those statements through `crate::write_fault` and reads the estate
//! back: after a refusal the estate is the one it was before the save, and the
//! save that ran to the end lands. Two saves of one estate at the same moment
//! leave one whole state and not a merge of the two.
//!
//! SQLite always runs, on a copy of `fixtures/db/sqlite/EstateStore.db`.
//! MySQL and PostgreSQL run when `FERROAN_MYSQL_URL` or `FERROAN_POSTGRES_URL`
//! is set, and skip with a printed reason otherwise.

use ferroan_db::Pool;
use uuid::Uuid;

use super::model::{EstateBan, EstateSettings};
use super::store::EstateStore;

static MYSQL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
static POSTGRES: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// The region the tests' estate is mapped to, and the ids they write. Every
/// id here is distinct, so a list one save writes is never another's.
fn id(seed: u32) -> Uuid {
    Uuid::parse_str(&format!("{seed:08x}-0000-4000-8000-000000000000")).expect("a uuid")
}

fn region() -> Uuid {
    Uuid::parse_str("ffffffff-ffff-4fff-8fff-ffffffffffff").expect("a uuid")
}

/// A save's worth of settings: `tag` names the estate and `seed` picks the
/// ban and the list ids, so two states never share a row. One ban and five
/// list ids, so every statement of the save writes a row except the three
/// lists left empty.
fn state(base: &EstateSettings, tag: u8, seed: u32) -> EstateSettings {
    let mut es = base.clone();
    es.estate_name = format!("estate-{tag}");
    es.bans = vec![EstateBan::loaded(id(seed), id(seed + 1), 1_700_000_000)];
    es.managers = vec![id(seed + 2)];
    es.access = vec![id(seed + 3), id(seed + 4)];
    es.groups = vec![id(seed + 5)];
    es.allowed_experiences = Vec::new();
    es.key_experiences = Vec::new();
    es.blocked_experiences = vec![id(seed + 6)];
    es
}

/// The stores read the six lists and the bans in no stated order, so two reads
/// of one state are compared as sorted sets.
fn sort(es: &mut EstateSettings) {
    for list in [
        &mut es.managers,
        &mut es.access,
        &mut es.groups,
        &mut es.allowed_experiences,
        &mut es.key_experiences,
        &mut es.blocked_experiences,
    ] {
        list.sort_unstable();
    }
    es.bans
        .sort_unstable_by_key(|ban| (ban.banned_user, ban.banning_user, ban.ban_time));
}

async fn read(
    store: &EstateStore,
    estate_id: u32,
) -> Result<EstateSettings, Box<dyn std::error::Error>> {
    let mut es = store
        .load_by_id(i32::try_from(estate_id)?)
        .await?
        .expect("the estate the tests wrote");
    sort(&mut es);
    Ok(es)
}

/// Refuse every statement of one save in turn, and read the estate back after
/// each refusal.
async fn refuse_every_position(store: &EstateStore) -> Result<(), Box<dyn std::error::Error>> {
    let base = store
        .load_by_region(region(), true)
        .await?
        .expect("the estate the region maps to");

    // The estate as it stands, then one save that changes it.
    store.store(&state(&base, 1, 100)).await?;
    let before = read(store, base.estate_id).await?;
    let next = state(&base, 2, 200);
    store.refuse_statement(0);
    store.store(&next).await?;
    let total = store.statements_run();
    let landed = read(store, next.estate_id).await?;
    assert_ne!(
        landed, before,
        "the changed save wrote nothing, so a refusal has nothing to undo"
    );
    assert!(
        total > 1,
        "the save counted {total} statements, so no refusal position was tested"
    );

    // A third state, so a partially applied save is visible: it differs from
    // the estate in its name, its ban and every id it writes.
    let changed = state(&base, 3, 300);
    for at in 1..=total {
        store.refuse_statement(at);
        let outcome = store.store(&changed).await;
        assert!(
            outcome.is_err(),
            "statement {at} of {total} ran instead of being refused"
        );
        store.refuse_statement(0);
        let after = read(store, next.estate_id).await?;
        assert_eq!(
            after, landed,
            "the estate changed under the refusal at statement {at} of {total}"
        );
    }

    // The same save with nothing refused lands, and changes the estate.
    store.store(&changed).await?;
    let settled = read(store, changed.estate_id).await?;
    assert_ne!(
        settled, landed,
        "the save that ran to the end changed nothing"
    );
    Ok(())
}

/// Two saves of one estate at the same moment. The settings row is the first
/// statement of each, so the second waits for the first to commit and then
/// deletes what the first wrote; what must not happen is a state that is
/// neither save.
async fn two_saves_at_once(store: &EstateStore) -> Result<(), Box<dyn std::error::Error>> {
    let base = store
        .load_by_region(region(), true)
        .await?
        .expect("the estate the region maps to");
    let left = state(&base, 4, 400);
    let right = state(&base, 5, 500);

    store.store(&left).await?;
    let whole_left = read(store, left.estate_id).await?;
    store.store(&right).await?;
    let whole_right = read(store, right.estate_id).await?;
    assert_ne!(
        whole_left, whole_right,
        "the two saves describe one estate, so a merge would not show"
    );

    let (first, second) = tokio::join!(store.store(&left), store.store(&right));
    first?;
    second?;

    let after = read(store, left.estate_id).await?;
    assert!(
        after == whole_left || after == whole_right,
        "two saves of one estate at the same moment left a state that is neither of them"
    );
    Ok(())
}

async fn sqlite_store() -> (ferroan_testkit::TempDir, EstateStore) {
    let dir = ferroan_testkit::TempDir::new("ferroan-estate-atomic");
    let path = dir.path().join("EstateStore.db");
    let source = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/db/sqlite/EstateStore.db");
    std::fs::copy(&source, &path).expect("copy fixture");
    let pool = ferroan_db::open_sqlite_file(&path, &["EstateStore"])
        .await
        .expect("open sqlite");
    (dir, EstateStore::new(pool))
}

async fn url_store(var: &str, label: &str) -> Option<EstateStore> {
    let Ok(url) = std::env::var(var) else {
        eprintln!("{var} is unset; the {label} estate save was not run");
        return None;
    };
    if url.is_empty() {
        eprintln!("{var} is empty; the {label} estate save was not run");
        return None;
    }
    let pool = Pool::connect_sqlx_url(&url)
        .await
        .unwrap_or_else(|error| panic!("{label} estate connect: {error}"));
    pool.require_stores(&["EstateStore"])
        .await
        .unwrap_or_else(|error| panic!("{label} EstateStore schema: {error}"));
    Some(EstateStore::new(pool))
}

#[tokio::test]
async fn sqlite_estate_save_is_whole_or_not_at_all() {
    let (dir, store) = sqlite_store().await;
    refuse_every_position(&store).await.expect("sqlite");
    two_saves_at_once(&store).await.expect("sqlite");
    store.closer().close().await;
    dir.assert_removed();
}

#[tokio::test]
async fn mysql_estate_save_is_whole_or_not_at_all() {
    let Some(store) = url_store("FERROAN_MYSQL_URL", "MySQL").await else {
        return;
    };
    let _guard = MYSQL.lock().await;
    refuse_every_position(&store).await.expect("mysql");
    two_saves_at_once(&store).await.expect("mysql");
    store.closer().close().await;
}

#[tokio::test]
async fn postgres_estate_save_is_whole_or_not_at_all() {
    let Some(store) = url_store("FERROAN_POSTGRES_URL", "PostgreSQL").await else {
        return;
    };
    let _guard = POSTGRES.lock().await;
    refuse_every_position(&store).await.expect("postgres");
    two_saves_at_once(&store).await.expect("postgres");
    store.closer().close().await;
}
