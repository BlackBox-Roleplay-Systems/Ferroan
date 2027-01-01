// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use ferroan_protocol::{Msg, Writer};
use tokio::sync::Semaphore;

use super::*;

/// The grid as a test sets it up. `gate`, when set, holds every account call
/// until the test adds permits.
#[derive(Default)]
pub(crate) struct Fake {
    pub(crate) accounts: HashMap<Uuid, UserName>,
    pub(crate) grid_users: HashMap<Uuid, UserName>,
    pub(crate) calls: Mutex<Vec<(&'static str, Uuid)>>,
    pub(crate) gate: Option<Arc<Semaphore>>,
}

impl Fake {
    pub(crate) fn with_account(id: Uuid, first: &str, last: &str) -> Self {
        let mut fake = Self::default();
        fake.accounts.insert(id, UserName::new(first, last));
        fake
    }

    fn calls(&self, kind: &str) -> usize {
        self.calls
            .lock()
            .unwrap()
            .iter()
            .filter(|(call, _)| *call == kind)
            .count()
    }
}

impl NameSource for Fake {
    fn account(&self, id: Uuid) -> NameFuture {
        self.calls.lock().unwrap().push(("account", id));
        let found = self.accounts.get(&id).cloned();
        let gate = self.gate.clone();
        Box::pin(async move {
            if let Some(gate) = gate {
                gate.acquire().await.unwrap().forget();
            }
            found
        })
    }

    fn grid_user(&self, id: Uuid) -> NameFuture {
        self.calls.lock().unwrap().push(("grid_user", id));
        let found = self.grid_users.get(&id).cloned();
        Box::pin(async move { found })
    }
}

fn body<M: Msg>(message: &M) -> Vec<u8> {
    let mut writer = Writer::new();
    message.encode_body(&mut writer);
    writer.buf
}

/// Wait until no lookup is running for this circuit.
async fn settled(circuit: &CircuitNames) {
    for _ in 0..200 {
        if circuit.waiting.load(Ordering::Acquire) == 0 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("the lookups did not finish");
}

async fn reply(rx: &mut mpsc::Receiver<(Uuid, UserName)>) -> (Uuid, UserName) {
    tokio::time::timeout(Duration::from_secs(2), rx.recv())
        .await
        .expect("a name reply")
        .expect("the reply channel stays open")
}

#[test]
fn the_reply_is_one_block_with_terminated_names() {
    let id = Uuid::from_u128(0x0102_0304_0506_0708_090a_0b0c_0d0e_0f10);
    let reply = name_reply(id, &UserName::new("Test", "User"));
    let mut expected = vec![1];
    expected.extend_from_slice(id.as_bytes());
    expected.extend_from_slice(&[5, b'T', b'e', b's', b't', 0]);
    expected.extend_from_slice(&[5, b'U', b's', b'e', b'r', 0]);
    assert_eq!(body(&reply), expected);
    const { assert!(!UUIDNameReply::ZEROCODED) };
}

#[test]
fn names_are_cut_to_255_bytes_on_a_character_and_empty_stays_empty() {
    let long = format!("{}é", "a".repeat(253));
    let reply = name_reply(Uuid::nil(), &UserName::new(long, ""));
    let block = &reply.uuid_name_block[0];
    assert_eq!(block.first_name, [vec![b'a'; 253], vec![0]].concat());
    assert!(block.last_name.is_empty());
    assert_eq!(clamp("é".repeat(200)).len(), 254);
}

#[tokio::test]
async fn an_account_is_answered_by_its_lookup_then_from_the_cache() {
    let id = Uuid::from_u128(7);
    let fake = Arc::new(Fake::with_account(id, "Chat", "Bot"));
    let region = RegionNames::start(fake.clone());
    let (circuit, mut rx) = region.circuit();
    assert_eq!(circuit.request(id), Requested::Queued);
    assert_eq!(reply(&mut rx).await, (id, UserName::new("Chat", "Bot")));
    settled(&circuit).await;
    assert_eq!(
        circuit.request(id),
        Requested::Answered(UserName::new("Chat", "Bot"))
    );
    assert_eq!(fake.calls("account"), 1);
    assert_eq!(fake.calls("grid_user"), 0);
}

#[tokio::test]
async fn an_unknown_id_gets_no_reply_then_unknown_from_the_cache() {
    let id = Uuid::from_u128(9);
    let fake = Arc::new(Fake::default());
    let region = RegionNames::start(fake.clone());
    let (circuit, mut rx) = region.circuit();
    assert_eq!(circuit.request(id), Requested::Queued);
    settled(&circuit).await;
    assert!(rx.try_recv().is_err(), "an unknown id was answered");
    assert_eq!((fake.calls("account"), fake.calls("grid_user")), (1, 1));
    // `GetUser` caches the miss as tried, and the cache path answers it.
    assert_eq!(
        circuit.request(id),
        Requested::Answered(UserName::new("Unknown", id.to_string()))
    );
    assert_eq!(fake.calls("account"), 1);
}

#[tokio::test]
async fn an_arrival_without_an_account_answers_its_names_and_stays_untried() {
    let id = Uuid::from_u128(11);
    let fake = Arc::new(Fake::default());
    let region = RegionNames::start(fake.clone());
    region.add_arrival(id, "Test", "User");
    let (circuit, mut rx) = region.circuit();
    for round in 1..=2 {
        assert_eq!(circuit.request(id), Requested::Queued);
        assert_eq!(reply(&mut rx).await, (id, UserName::new("Test", "User")));
        settled(&circuit).await;
        assert_eq!(fake.calls("account"), round);
    }
    assert_eq!(fake.calls("grid_user"), 0);
}

#[tokio::test]
async fn an_arrival_is_checked_against_its_account() {
    let id = Uuid::from_u128(12);
    let fake = Arc::new(Fake::with_account(id, "Real", "Name"));
    let region = RegionNames::start(fake.clone());
    region.add_arrival(id, "Arrival", "Name");
    let (circuit, mut rx) = region.circuit();
    assert_eq!(circuit.request(id), Requested::Queued);
    assert_eq!(reply(&mut rx).await, (id, UserName::new("Real", "Name")));
    settled(&circuit).await;
    // A known entry is not replaced by a later arrival.
    region.add_arrival(id, "Other", "Name");
    assert_eq!(
        circuit.request(id),
        Requested::Answered(UserName::new("Real", "Name"))
    );
}

#[tokio::test]
async fn grid_user_names_an_id_with_no_account() {
    let id = Uuid::from_u128(13);
    let mut fake = Fake::default();
    fake.grid_users.insert(
        id,
        UserName::new("Visiting.User", "@elsewhere.example:8002"),
    );
    let fake = Arc::new(fake);
    let region = RegionNames::start(fake.clone());
    let (circuit, mut rx) = region.circuit();
    assert_eq!(circuit.request(id), Requested::Queued);
    assert_eq!(
        reply(&mut rx).await,
        (
            id,
            UserName::new("Visiting.User", "@elsewhere.example:8002")
        )
    );
}

#[tokio::test]
async fn a_closed_circuit_is_not_looked_up_for() {
    let id = Uuid::from_u128(14);
    let fake = Arc::new(Fake::with_account(id, "Chat", "Bot"));
    let region = RegionNames::start(fake.clone());
    let (circuit, rx) = region.circuit();
    drop(rx);
    assert_eq!(circuit.request(id), Requested::Queued);
    settled(&circuit).await;
    assert_eq!(fake.calls("account"), 0);
}

#[tokio::test]
async fn one_circuit_waits_for_at_most_its_bound() {
    let gate = Arc::new(Semaphore::new(0));
    let fake = Arc::new(Fake {
        gate: Some(Arc::clone(&gate)),
        ..Fake::default()
    });
    let region = RegionNames::start(fake);
    let (circuit, _rx) = region.circuit();
    for n in 0..MAX_CIRCUIT_LOOKUPS {
        assert_eq!(
            circuit.request(Uuid::from_u128(n as u128 + 1)),
            Requested::Queued
        );
    }
    assert_eq!(
        circuit.request(Uuid::from_u128(u128::MAX)),
        Requested::Refused
    );
    // Another circuit still has room.
    let (other, _other_rx) = region.circuit();
    assert_eq!(other.request(Uuid::from_u128(u128::MAX)), Requested::Queued);
    gate.add_permits(MAX_CIRCUIT_LOOKUPS + 1);
    settled(&circuit).await;
    assert_eq!(
        circuit.request(Uuid::from_u128(u128::MAX - 1)),
        Requested::Queued
    );
}

#[tokio::test]
async fn the_region_queue_holds_5000_waiting_lookups() {
    let gate = Arc::new(Semaphore::new(0));
    let fake = Arc::new(Fake {
        gate: Some(Arc::clone(&gate)),
        ..Fake::default()
    });
    let region = RegionNames::start(fake);
    let mut circuits = Vec::new();
    let (mut queued, mut refused) = (0, 0);
    let mut next = 1_u128;
    for _ in 0..12 {
        let (circuit, rx) = region.circuit();
        for _ in 0..MAX_CIRCUIT_LOOKUPS {
            match circuit.request(Uuid::from_u128(next)) {
                Requested::Queued => queued += 1,
                Requested::Refused => refused += 1,
                Requested::Answered(_) => panic!("nothing is cached"),
            }
            next += 1;
            // Let the dispatcher take what it can before the queue fills.
            tokio::task::yield_now().await;
        }
        circuits.push((circuit, rx));
    }
    // The queue, the two running lookups and the one waiting for a worker.
    assert!(
        (MAX_NAME_LOOKUPS..=MAX_NAME_LOOKUPS + LOOKUP_WORKERS + 1).contains(&queued),
        "{queued} queued"
    );
    assert_eq!(queued + refused, 12 * MAX_CIRCUIT_LOOKUPS);
    gate.add_permits(queued);
}

#[tokio::test]
async fn the_cache_keeps_its_bound_and_drops_the_soonest_entry() {
    let region = RegionNames::start(Arc::new(Fake::default()));
    for n in 0..=MAX_NAME_CACHE {
        region.add_arrival(Uuid::from_u128(n as u128 + 1), "First", "Last");
    }
    let cache = region.shared.cache.lock().unwrap();
    assert_eq!(cache.entries.len(), MAX_NAME_CACHE);
    assert!(
        cache
            .entries
            .contains_key(&Uuid::from_u128(MAX_NAME_CACHE as u128 + 1))
    );
}

#[tokio::test(start_paused = true)]
async fn a_looked_up_entry_lasts_30_minutes() {
    let id = Uuid::from_u128(15);
    let fake = Arc::new(Fake::with_account(id, "Chat", "Bot"));
    let region = RegionNames::start(fake.clone());
    let (circuit, mut rx) = region.circuit();
    assert_eq!(circuit.request(id), Requested::Queued);
    reply(&mut rx).await;
    settled(&circuit).await;
    tokio::time::advance(Duration::from_millis(1_799_000)).await;
    assert!(matches!(circuit.request(id), Requested::Answered(_)));
    tokio::time::advance(Duration::from_millis(2_000)).await;
    assert_eq!(circuit.request(id), Requested::Queued);
    reply(&mut rx).await;
    assert_eq!(fake.calls("account"), 2);
}

#[tokio::test(start_paused = true)]
async fn the_cache_drops_the_entry_that_expires_soonest() {
    let region = RegionNames::start(Arc::new(Fake::default()));
    let soonest = Uuid::from_u128(1);
    region.add_arrival(soonest, "First", "Last");
    tokio::time::advance(Duration::from_millis(1)).await;
    for n in 1..MAX_NAME_CACHE {
        region.add_arrival(Uuid::from_u128(n as u128 + 1), "First", "Last");
    }
    region.add_arrival(Uuid::from_u128(u128::MAX), "First", "Last");
    let cache = region.shared.cache.lock().unwrap();
    assert_eq!(cache.entries.len(), MAX_NAME_CACHE);
    assert!(!cache.entries.contains_key(&soonest));
    assert!(
        cache
            .entries
            .contains_key(&Uuid::from_u128(MAX_NAME_CACHE as u128))
    );
}

#[tokio::test]
async fn a_lookup_of_a_tried_entry_reads_the_cache() {
    let id = Uuid::from_u128(16);
    let fake = Arc::new(Fake::with_account(id, "Chat", "Bot"));
    let region = RegionNames::start(fake.clone());
    region.cache_found(id, UserName::new("Cached", "Name"));
    assert_eq!(
        region.shared.get_user(id).await,
        Some(UserName::new("Cached", "Name"))
    );
    assert_eq!(fake.calls("account"), 0);
}

#[tokio::test]
async fn a_creator_name_is_kept_until_its_lookup() {
    let id = Uuid::from_u128(42);
    let fake = Arc::new(Fake::default());
    let region = RegionNames::start(fake.clone());
    region.add_creator(
        id,
        UserName::new("Visitor.Person", "@hg.example:8002"),
        false,
        false,
        false,
    );
    region.add_creator(id, UserName::new("Other", "Name"), true, false, true);
    assert_eq!(
        region.name_for(id).await,
        Some(UserName::new("Visitor.Person", "@hg.example:8002"))
    );
    assert_eq!((fake.calls("account"), fake.calls("grid_user")), (1, 1));
    assert_eq!(
        region.name_for(id).await,
        Some(UserName::new("Visitor.Person", "@hg.example:8002"))
    );
    assert_eq!(fake.calls("account"), 1);
}

#[tokio::test]
async fn a_tried_creator_is_answered_without_a_lookup() {
    let id = Uuid::from_u128(43);
    let fake = Arc::new(Fake::with_account(id, "Account", "Resident"));
    let region = RegionNames::start(fake.clone());
    region.add_creator(id, UserName::new("Ann", "Smith"), true, false, true);
    assert_eq!(
        region.name_for(id).await,
        Some(UserName::new("Ann", "Smith"))
    );
    assert_eq!(fake.calls("account"), 0);
}

#[tokio::test]
async fn an_account_replaces_a_foreign_creator_name() {
    let id = Uuid::from_u128(44);
    let fake = Arc::new(Fake::with_account(id, "Account", "Resident"));
    let region = RegionNames::start(fake.clone());
    region.add_creator(
        id,
        UserName::new("Visitor.Person", "@hg.example:8002"),
        false,
        false,
        false,
    );
    assert_eq!(
        region.name_for(id).await,
        Some(UserName::new("Account", "Resident"))
    );
    assert_eq!((fake.calls("account"), fake.calls("grid_user")), (1, 0));
}

#[tokio::test(start_paused = true)]
async fn a_permanent_creator_is_kept_when_a_timed_entry_is_dropped() {
    let id = Uuid::from_u128(45);
    let region = RegionNames::start(Arc::new(Fake::default()));
    region.add_creator(id, UserName::new("Kept", "Name"), true, false, true);
    for n in 0..MAX_NAME_CACHE {
        region.add_arrival(Uuid::from_u128(1_000 + n as u128), "First", "Last");
    }
    let cache = region.shared.cache.lock().unwrap();
    assert_eq!(cache.entries.len(), MAX_NAME_CACHE);
    assert_eq!(
        cache.entries.get(&id).map(|entry| entry.name.clone()),
        Some(UserName::new("Kept", "Name"))
    );
    assert!(cache.entries.get(&id).unwrap().expires.is_none());
}

/// Q920 finding 6, row P6.46. Nothing in this test is Ferroan's own idea of how
/// long a name lasts: every number below is read off the pin.
///
/// - The interval between two purges is 120,000 ms, the constructor argument
///   `UserManagementModule.cs` 65 gives the name cache, clamped up to
///   `MINEXPIRECHECK` at `ExpiringCacheOS.cs` 61.
/// - The timer is armed by the first `Add` and not by the constructor
///   (`CheckTimer`, `ExpiringCacheOS.cs` 64-68, its `??=` at 67, called from
///   162 and 196), so the first fire is one interval after the first name and
///   not after the region started.
/// - A stamp is removed only when it is positive and strictly past
///   (`expire > 0 && expire < now`, 117-118), so a fire landing exactly on the
///   stamp keeps the entry.
/// - `Values` (356-372, the copy at 365-366) tests no expiry, which is
///   what `GetUserData`'s cache pass (`UserManagementModule.cs` 311) walks, so
///   an expired entry is still answered until the next fire.
/// - `Purge` disarms the timer once no key is left (135-136) and is
///   rescheduled every interval (138).
#[tokio::test(start_paused = true)]
async fn a_cached_name_outlives_its_stamp_until_the_next_purge() {
    let id = Uuid::from_u128(46);
    let region = RegionNames::start(Arc::new(Fake::default()));
    // `AddUser` keeps a local arrival for `LOCALEXPIRE`, 3,600,000 ms, so the
    // stamp passes at 3,600,000 ms and the fires are at every 120,000 ms from
    // the add: 120,000, 240,000, … 3,600,000, 3,720,000.
    region.add_arrival(id, "Ada", "Resident");
    let ada = || vec![(id, "Ada".to_string(), "Resident".to_string())];
    assert_eq!(region.cached_users(), ada());

    // The first fire, one interval after the add, finds nothing expired and is
    // rescheduled from this fire.
    tokio::time::advance(Duration::from_millis(120_000)).await;
    assert_eq!(region.cached_users(), ada());

    // The fire that lands exactly on the stamp keeps the entry, `expire < now`
    // being false at equality.
    tokio::time::advance(Duration::from_millis(3_480_000)).await;
    assert_eq!(region.cached_users(), ada());
    let stamp = region
        .shared
        .cache
        .lock()
        .unwrap()
        .entries
        .get(&id)
        .and_then(|entry| entry.expires);
    assert_eq!(stamp, Some(tokio::time::Instant::now()));

    // One millisecond past the stamp the entry is expired and the scan still
    // answers it: the next fire is 120,000 ms after the one above and nothing
    // before it removes anything. This is the interval the finding asked for.
    tokio::time::advance(Duration::from_millis(1)).await;
    assert!(stamp.is_some_and(|at| at < tokio::time::Instant::now()));
    assert_eq!(region.cached_users(), ada());
    tokio::time::advance(Duration::from_millis(119_998)).await;
    assert_eq!(region.cached_users(), ada(), "the next fire is not due yet");

    // That fire removes it, and with the cache empty the timer is disarmed.
    tokio::time::advance(Duration::from_millis(1)).await;
    // The fire is [`serve_purge`]'s task to run, and a paused-clock test owes
    // it the scheduling turn: an `advance` that crosses the due time moves the
    // clock and returns, and the task it wakes is polled on the turn this
    // yield gives it. The purge then reads the execution-time clock, this
    // 3,720,000 ms, as the pin's callback does at `ExpiringCacheOS.cs` 112.
    tokio::task::yield_now().await;
    assert!(region.cached_users().is_empty());
    assert!(
        region.shared.cache.lock().unwrap().purge_due.is_none(),
        "the timer is still armed on an empty cache"
    );
}

/// Q920's review-fix round, FIX 6: a picker listing removes no resident ahead
/// of the pin's purge schedule. The review's case, measured against the
/// unchanged Pin10 cache with a controlled clock: residents added at 0 and
/// 60,000 ms, the cache left idle, and the list requested at 3,670,000 ms.
/// The second resident's stamp passes at 3,660,000, between the fires at
/// 3,600,000 and 3,720,000, and the unchanged Pin10 cache returned it at
/// 3,670,000 and removed it at 3,720,000. Every number below is read off the
/// pin, none is Ferroan's idea of how long a name lasts:
///
/// - `AddUser` keeps a local arrival for `LOCALEXPIRE`, 3,600,000 ms
///   (`UserManagementModule.cs` 49, 1099), so the stamps are 3,600,000 and
///   3,660,000.
/// - The timer is armed by the first `Add` (`ExpiringCacheOS.cs` 64-68, its
///   `??=` at 67) and rescheduled one interval after every fire (138, 141),
///   the interval the constructor argument `UserManagementModule.cs` 65 gives
///   the name cache: 120,000 ms. The fires are 120,000, 240,000, … 3,600,000,
///   3,720,000.
/// - The fire at 3,600,000 keeps the first resident, `expire > 0 && expire <
///   now` (117-118) being false at equality.
/// - `Values` (356-372, the copy at 365-366) tests no expiry, so the list at
///   3,670,000 answers both; the fire at 3,720,000 removes both stamps and,
///   the cache being empty, disarms the timer (106-110, 135-136).
#[tokio::test(start_paused = true)]
async fn the_idle_interval_keeps_a_resident_expired_between_two_purges() {
    let first = Uuid::from_u128(48);
    let second = Uuid::from_u128(49);
    let region = RegionNames::start(Arc::new(Fake::default()));
    region.add_arrival(first, "Ada", "Resident");
    tokio::time::advance(Duration::from_millis(60_000)).await;
    region.add_arrival(second, "Bea", "Resident");

    // Idle from 60,000 ms: the fires in between remove nothing, and the fire
    // at 3,600,000 keeps Ada, her stamp equal to the clock.
    tokio::time::advance(Duration::from_millis(3_540_000)).await;
    tokio::task::yield_now().await;

    // 3,670,000 ms, between the fires at 3,600,000 and 3,720,000: Bea's stamp
    // passed 10,000 ms ago and the pin's list still answers her. The listing
    // removes nothing and moves no schedule.
    tokio::time::advance(Duration::from_millis(70_000)).await;
    let due = region.shared.cache.lock().unwrap().purge_due;
    let listed = region.cached_users();
    assert_eq!(
        listed.len(),
        2,
        "the listing removed a resident: {listed:?}"
    );
    assert!(listed.contains(&(first, "Ada".to_string(), "Resident".to_string())));
    assert!(listed.contains(&(second, "Bea".to_string(), "Resident".to_string())));
    assert_eq!(
        region.shared.cache.lock().unwrap().purge_due,
        due,
        "the listing moved the purge schedule"
    );
    assert_eq!(
        due,
        Some(tokio::time::Instant::now() + Duration::from_millis(50_000)),
        "the next fire is not one interval past the listing"
    );

    // The fire at 3,720,000 ms removes both and disarms the timer.
    tokio::time::advance(Duration::from_millis(50_000)).await;
    tokio::task::yield_now().await;
    assert!(region.cached_users().is_empty());
    assert!(region.shared.cache.lock().unwrap().purge_due.is_none());
}

/// Q920's merge round: the purge watcher keeps no strong reference of its own
/// across the sleep it spends waiting for the next fire. The cache is therefore
/// gone with the region's last [`RegionNames`], and the task ends at the wake
/// after that instead of holding the cache up to one interval longer and
/// reporting a sweep for a region that no longer exists.
///
/// This is red while the `Arc` the due-time read takes lives across the `match`:
/// the watcher would then still hold `Shared`, the upgrade below would keep
/// answering `Some`, and the wake past the due would purge an abandoned cache
/// and report it. The eight turns are for [`serve_lookups`], which closes with
/// the queue and is the other holder; the watcher holds nothing at an await
/// point once the read is scoped, so no number of turns is ever too few.
#[tokio::test(start_paused = true)]
async fn the_purge_watcher_holds_no_strong_reference_across_its_sleep() {
    let id = Uuid::from_u128(50);
    let region = RegionNames::start(Arc::new(Fake::default()));
    let weak = Arc::downgrade(&region.shared);
    region.add_arrival(id, "Ada", "Resident");
    // The add arms the schedule and wakes the watcher, which reads the due and
    // sleeps to it: this is the sleep a reference would be held across.
    tokio::task::yield_now().await;
    assert!(
        region.shared.cache.lock().unwrap().purge_due.is_some(),
        "the add did not arm the schedule"
    );

    // The region goes, and with it the last holder this side controls.
    drop(region);
    for _ in 0..8 {
        if weak.upgrade().is_none() {
            break;
        }
        tokio::task::yield_now().await;
    }
    assert!(
        weak.upgrade().is_none(),
        "something still holds the name cache after the region's last RegionNames went"
    );

    // Past the due the task stays ended: it does not come back to sweep a cache
    // nobody owns.
    tokio::time::advance(Duration::from_millis(120_000)).await;
    tokio::task::yield_now().await;
    assert!(weak.upgrade().is_none());
}

/// Q953 round 4, FIX 3: the deadline `Add` cannot reach, written and then walked to
/// the fire that takes it. The other two stamp tests here reach an expired entry by
/// waiting out `ARRIVAL_FOR`; this one writes the deadline directly, because the pin's
/// probe has to as well.
///
/// Every number below is read off the pin:
///
/// - `AddUser` keeps a local arrival for `LOCALEXPIRE`, 3,600,000 ms
///   (`UserManagementModule.cs` 49, 1099), and the answer reports it.
/// - `Purge` removes a key only when its stamp is positive and strictly past
///   (`expire > 0 && expire < now`, `ExpiringCacheOS.cs` 117-118), so a stamp equal
///   to the clock is kept and one millisecond on is not.
/// - The clamp at 184 raises any positive expiry to the cache's whole interval, so
///   the smallest deadline `Add` can write is one interval out and no argument to it
///   is behind the run. The control-table write is the only way in, and
///   `m_expireControl` is written there without `m_purgeTimer` being touched.
/// - `Values` (356-372, the copy at 365-366) tests no expiry, so the scan answers an
///   expired entry until the fire.
/// - The timer is armed by the first `Add` (`CheckTimer`, 65-68, its `??=` at 67) and
///   the fire is one interval after it: 120,000 ms, the constructor argument
///   `UserManagementModule.cs` 65 gives the name cache.
#[tokio::test(start_paused = true)]
async fn an_entry_stamped_behind_the_clock_is_listed_until_the_next_fire() {
    let id = Uuid::from_u128(51);
    let region = RegionNames::start(Arc::new(Fake::default()));
    region.add_arrival(id, "Expired", "Swept");
    let swept = || vec![(id, "Expired".to_string(), "Swept".to_string())];
    assert_eq!(region.cached_users(), swept());

    // An id the cache does not hold answers the outer `None` and writes nothing.
    assert_eq!(region.expire(Uuid::from_u128(52), None), None);

    // The answer's inner figure is the deadline the arrival wrote: an hour out.
    let now = tokio::time::Instant::now();
    assert_eq!(
        region.expire(id, Some(now)),
        Some(Some(now + Duration::from_millis(3_600_000))),
        "the arrival's deadline, `LOCALEXPIRE` out (`UserManagementModule.cs` 49, 1099)"
    );

    // `Purge` wants `expire < now` (117-118), so the stamp written above is kept at
    // equality and expired one millisecond on — and the scan answers it all the same,
    // because `Values` tests no expiry. This is the interval the recording's
    // `expired_stamps` booleans describe, positive and behind the run.
    tokio::time::advance(Duration::from_millis(1)).await;
    assert!(
        region
            .shared
            .cache
            .lock()
            .unwrap()
            .entries
            .get(&id)
            .and_then(|entry| entry.expires)
            .is_some_and(|at| at < tokio::time::Instant::now())
    );
    assert_eq!(region.cached_users(), swept());

    // The write moved neither the entry nor the schedule: `m_expireControl` and not
    // `m_purgeTimer`, so the fire is still the one the add armed.
    assert_eq!(
        region.shared.cache.lock().unwrap().purge_due,
        Some(now + Duration::from_millis(120_000)),
        "the control-table write moved the schedule"
    );

    // The fire takes it, and with the cache empty the timer is disarmed.
    tokio::time::advance(Duration::from_millis(119_999)).await;
    tokio::task::yield_now().await;
    assert!(region.cached_users().is_empty());
    assert!(
        region.shared.cache.lock().unwrap().purge_due.is_none(),
        "the timer is still armed on an empty cache"
    );
}
