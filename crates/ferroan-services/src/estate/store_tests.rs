// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The estate save is whole or not at all (Q827).
//!
//! One save writes the settings row, then the ban delete and its inserts, then
//! a delete and its inserts for each of the six lists. Each test here refuses
//! one of those statements through `crate::write_fault` and reads the estate
//! back: after a refusal the estate is the one it was before the save, and the
//! save that ran to the end lands. Two saves of one estate at the same moment
//! leave one whole state and not a merge of the two, and the same seam
//! arranges that interleaving instead of leaving it to the scheduler: the
//! first save is held open after its settings row, which is the statement that
//! takes the write lock, so the second save's settings row cannot run until
//! the first commits and the estate ends up the second save's whole state.
//!
//! SQLite always runs, on a copy of `fixtures/db/sqlite/EstateStore.db`.
//! MySQL and PostgreSQL run when `FERROAN_MYSQL_URL` or `FERROAN_POSTGRES_URL`
//! is set, and skip with a printed reason otherwise.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use ferroan_db::Pool;
use uuid::Uuid;

use super::model::{EstateBan, EstateSettings};
use super::store::{EstateStore, StoreError};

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

/// Two saves of one estate at the same moment, in the order the test arranges
/// rather than the order the scheduler picks. The first is held open after its
/// settings row, which is the statement that takes the database's write lock,
/// and the second is started while it is held: the second save's own settings
/// row cannot run until the first commits, so the estate ends up the second
/// save's whole state — the first save's rows deleted, and nothing that is
/// neither save.
///
/// Held open is what makes this a concurrency test and not two saves in a row.
/// Left to itself the pair serialises on every backend, the second save's
/// statements all land after the first has committed, and an assertion that
/// accepts either whole state then passes whatever the save does.
async fn two_saves_at_once(store: &Arc<EstateStore>) -> Result<(), Box<dyn std::error::Error>> {
    let base = store
        .load_by_region(region(), true)
        .await?
        .expect("the estate the region maps to");
    let left = state(&base, 4, 400);
    let right = state(&base, 5, 500);
    let estate_id = left.estate_id;

    store.store(&left).await?;
    let whole_left = read(store, estate_id).await?;
    store.store(&right).await?;
    let whole_right = read(store, estate_id).await?;
    assert_ne!(
        whole_left, whole_right,
        "the two saves describe one estate, so a merge would not show"
    );

    store.hold_next_write();
    // From the hold on, every exit path — including a failed wait or
    // assertion — releases the hold and aborts the saves still in flight, so
    // no save can stay parked in the fault's wait with its transaction and
    // the database's write lock open.
    let mut cleanup = HeldWriteCleanup::arm(store);
    let first_done = Arc::new(AtomicBool::new(false));
    let second_done = Arc::new(AtomicBool::new(false));
    let first = spawn_save(Arc::clone(store), left, Arc::clone(&first_done));
    cleanup.track(&first);
    reached("the first save to reach its hold", || store.is_held()).await;
    let second = spawn_save(Arc::clone(store), right, Arc::clone(&second_done));
    cleanup.track(&second);
    // The second save has to be at the settings row the first one's lock
    // refuses before the first is released. The hold spent its count when it
    // was armed, so a count of two is the first save's settings row and the
    // second save's.
    reached("the second save to reach its settings row", || {
        store.statements_run() >= 2
    })
    .await;
    assert!(
        !second_done.load(Ordering::SeqCst),
        "the second save finished while the first still held the write lock, so the two saves were never at the database at once"
    );
    store.release_held_write();

    let (first, second) = tokio::join!(first, second);
    // Both saves have run to an end, so no exit path below can leave one
    // parked, and the cleanup has nothing left to release or abort.
    cleanup.disarm();
    first??;
    second??;

    let after = read(store, estate_id).await?;
    assert_eq!(
        after, whole_right,
        "the save that waited for the other to commit did not leave its own whole state"
    );
    Ok(())
}

/// Releases the held write and aborts the saves still in flight when it
/// drops, so a failed wait or assertion cannot leave the first save parked in
/// `crate::write_fault`'s wait with its transaction and the database's write
/// lock open. Armed before the first save is spawned, each handle is tracked
/// as its save is spawned, and the cleanup is disarmed once the hold is
/// released and both saves have been joined: from there no exit path can
/// leave a save parked. This module is test-only, so no release build carries
/// the guard or the hold it guards.
struct HeldWriteCleanup {
    store: Arc<EstateStore>,
    aborts: Vec<tokio::task::AbortHandle>,
    armed: bool,
}

impl HeldWriteCleanup {
    fn arm(store: &Arc<EstateStore>) -> Self {
        Self {
            store: Arc::clone(store),
            aborts: Vec::new(),
            armed: true,
        }
    }

    /// Track one save's handle, so the cleanup aborts it if the test fails
    /// while that save is still in flight.
    fn track(&mut self, handle: &tokio::task::JoinHandle<Result<(), StoreError>>) {
        self.aborts.push(handle.abort_handle());
    }

    /// Stop releasing and aborting, once the hold is released and every save
    /// has been joined.
    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for HeldWriteCleanup {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        // Release before aborting: a save parked in the hold's wait leaves it
        // on the release, and the abort then cancels the save at its next
        // await point instead of letting it run the rest of its save while
        // the test unwinds. Neither call panics, and a drop during unwinding
        // must not.
        self.store.release_held_write();
        for abort in &self.aborts {
            abort.abort();
        }
    }
}

/// Run one save on its own task, and record that it has finished whatever it
/// answered, so the test can tell a save still in flight from one that is
/// already over.
fn spawn_save(
    store: Arc<EstateStore>,
    es: EstateSettings,
    done: Arc<AtomicBool>,
) -> tokio::task::JoinHandle<Result<(), StoreError>> {
    tokio::spawn(async move {
        let outcome = store.store(&es).await;
        done.store(true, Ordering::SeqCst);
        outcome
    })
}

/// Wait for `what` to come true, and fail the test if it does not. The
/// deadline is a backstop and not the measurement: what these waits are for is
/// decided by the database's own write lock, and it lands in microseconds.
async fn reached(what: &str, condition: impl Fn() -> bool) {
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
    while !condition() {
        assert!(
            tokio::time::Instant::now() < deadline,
            "{what} did not happen"
        );
        tokio::time::sleep(std::time::Duration::from_millis(1)).await;
    }
}

async fn sqlite_store() -> (ferroan_testkit::TempDir, Arc<EstateStore>) {
    let dir = ferroan_testkit::TempDir::new("ferroan-estate-atomic");
    let path = dir.path().join("EstateStore.db");
    let source = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/db/sqlite/EstateStore.db");
    std::fs::copy(&source, &path).expect("copy fixture");
    let pool = ferroan_db::open_sqlite_file(&path, &["EstateStore"])
        .await
        .expect("open sqlite");
    (dir, Arc::new(EstateStore::new(pool)))
}

async fn url_store(var: &str, label: &str) -> Option<Arc<EstateStore>> {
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
    Some(Arc::new(EstateStore::new(pool)))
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

/// The cleanup's own witness, because the two-saves test exercises it only on
/// its failure paths. A save parked in the hold must not outlive the cleanup:
/// with a handle tracked, the drop releases and aborts it, and the handle
/// answers cancellation within the bound; without one tracked, the drop's
/// release alone lets the save run to its end and commit. A cleanup that lost
/// either action reddens this test — the first by completing or parking
/// instead of being cancelled, the second by never answering at all.
#[tokio::test]
async fn held_write_cleanup_releases_and_aborts_a_parked_save() {
    let (dir, store) = sqlite_store().await;
    let base = store
        .load_by_region(region(), true)
        .await
        .expect("the estate load")
        .expect("the estate the region maps to");

    store.hold_next_write();
    let done = Arc::new(AtomicBool::new(false));
    let handle = spawn_save(Arc::clone(&store), state(&base, 6, 600), Arc::clone(&done));
    let mut cleanup = HeldWriteCleanup::arm(&store);
    cleanup.track(&handle);
    reached("the save to reach its hold", || store.is_held()).await;
    // The two-saves test's failure path: the cleanup drops while the save is
    // still parked, so the drop must release and abort it.
    drop(cleanup);
    match tokio::time::timeout(std::time::Duration::from_secs(10), handle).await {
        Err(_elapsed) => panic!("the cleanup left the held save parked: its handle never answered"),
        Ok(Err(join_error)) => assert!(
            join_error.is_cancelled(),
            "the cleanup released the held save but did not abort it"
        ),
        Ok(Ok(_)) => panic!(
            "the cleanup released the held save but did not abort it: the save ran to its end"
        ),
    }
    assert!(
        !done.load(Ordering::SeqCst),
        "the aborted save recorded an end it never reached"
    );

    // The same exit path with no handle tracked, so only the release is left:
    // it must be enough on its own to let the save run to its end and commit.
    store.hold_next_write();
    let second_done = Arc::new(AtomicBool::new(false));
    let second = spawn_save(
        Arc::clone(&store),
        state(&base, 7, 700),
        Arc::clone(&second_done),
    );
    let release_only = HeldWriteCleanup::arm(&store);
    reached("the second save to reach its hold", || store.is_held()).await;
    drop(release_only);
    let outcome = tokio::time::timeout(std::time::Duration::from_secs(10), second)
        .await
        .expect("the released save did not run to its end")
        .expect("the released save's task did not panic");
    outcome.expect("the released save answered an error");
    assert!(
        second_done.load(Ordering::SeqCst),
        "the released save did not record its end"
    );
    let mut whole = state(&base, 7, 700);
    sort(&mut whole);
    let after = read(&store, base.estate_id)
        .await
        .expect("the estate the tests wrote");
    assert_eq!(
        after, whole,
        "the released save did not land its whole state"
    );

    store.closer().close().await;
    dir.assert_removed();
}
