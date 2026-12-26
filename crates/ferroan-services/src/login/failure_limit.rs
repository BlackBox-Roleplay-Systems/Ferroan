// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q832: the limit on repeated wrong passwords, and a deliberate difference
//! from the C# server.
//!
//! The pin reads the four DoS keys and leaves the protector that would use
//! them switched off.
//! `Source/OpenSim.Server.Handlers/Login/LLLoginServiceInConnector.cs` at
//! Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a` reads `HasProxy` (90) and
//! then `DOSAllowXForwardedForHeader`, `DOSRequestTimeFrameMS`,
//! `DOSMaxRequestsInTimeFrame` and `DOSForgiveClientAfterMS` (93–99), builds a
//! `BasicDosProtectorOptions` out of them and hands it to
//! `XmlRpcBasicDOSProtector` — whose registration at 108–110 is commented out.
//! So the keys are read, type-checked and dropped: a C# grid answering a
//! thousand wrong passwords a second from one address does nothing about it.
//! The maintainer decided on 25 December 2026 that Ferroan shall answer it, and
//! this module is that decision.
//! [D-Q832](../../../../docs/decisions/D-Q832-login-failure-limit.md)
//!
//! What the pin's own protector would have done is not what this does, and the
//! two differ on every axis the keys leave open:
//!
//! - `Source/OpenSim.Framework/BasicDOSProtector.cs` counts **requests** —
//!   `_tempBlocked[clientstring]` (43, 153) is bumped before the handler runs
//!   (`XmlRpcBasicDOSProtector.cs` 57 against 58) — and keys them by the
//!   address string alone (`XmlRpcBasicDOSProtector.cs` 66–80,
//!   `GetClientString`). This counts **the answers the pin gives for a name it
//!   could not admit on its credentials** — see below for which ones — and keys
//!   them per address *and* per account, so a family sharing one address does
//!   not lock each other out, and no account is locked on its own, so nobody
//!   can lock another person out by guessing their name from a machine that is
//!   not theirs.
//! - Its `_tempBlocked` and `_deeperInspection` dictionaries (42–43) are
//!   unbounded and a `_forgetTimer` (45, 57–93) clears them on a schedule.
//!   These two tables are bounded and expire by time (`login.failure-keys`).
//! - `GetClientString` takes `request.Params[3]` **raw and unparsed** (71–73)
//!   when `AllowXForwardedFor` is set (69), so any caller can name any address
//!   and be counted as it. The forwarded address counts here only when
//!   `HasProxy` is true — the flag the connector already reads (90) — an IPv6
//!   address is narrowed to its /64, so rotating inside one prefix buys
//!   nothing, and an address that carries an IPv4 half (`::ffff:a.b.c.d`, which
//!   `client_ip_from_xff` parses) is counted as the IPv4 address it carries
//!   rather than as the single key the narrowing would have merged them into.
//!
//! The inert keys keep their meaning and nothing here reads them: they count
//! requests, and reusing them for failures would change what an operator's
//! existing file means on a grid that runs both servers.
//!
//! What is counted is every answer the pin gives as `UserProblem` for a name
//! that could not be admitted on its credentials: the wrong password the
//! authentication service answers for (`LLLoginService.cs` 489–495), the
//! missing account (442–448), the services god agent (458–462) and the scope
//! mismatch (477). Counting only the password would let the pause text say
//! whether an account exists, which is the one thing the reply must not do, so
//! the limit is the place where a paused name and an unknown name part — and
//! they must not part. A store failure is not one of them: the pin's own catch
//! answers a different exception path and an outage must not pause a grid.
//!
//! An attempt that passed the gate holds a place in the tables until it is
//! answered, so logins that arrive together cannot all be told to go on before
//! any of them is counted: with a limit of ten, ten wrong passwords are the
//! most ever tried for one name, however the ten and the forty that follow
//! interleave. The place goes back when the password was right or the service
//! was away, and a wrong password's count takes its place, so the two together
//! never exceed the limit. After a pause ends the count starts again from zero,
//! which is what the operator's text says and what
//! [`FailureGate::reserve`] reads the tables by.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv6Addr};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use ferroan_config::Config;
use ferroan_diag::Kind;
use sha2::{Digest, Sha256};

use super::open::{LoginError, SECTION, nini_bool, nini_int};

/// `LoginFailureLimitEnabled`: whether the limit runs at all. Default true, so
/// a grid that configures nothing is protected.
pub const ENABLED_KEY: &str = "LoginFailureLimitEnabled";
/// `LoginFailureLimit`: the counted answers one address may make against one
/// account inside the window. Default [`DEFAULT_LIMIT`].
pub const LIMIT_KEY: &str = "LoginFailureLimit";
/// `LoginFailureWindowMS`: the window the count runs over, in milliseconds.
/// Default [`DEFAULT_WINDOW_MS`].
pub const WINDOW_KEY: &str = "LoginFailureWindowMS";
/// `LoginFailurePauseMS`: how long a pause lasts, in milliseconds. Default
/// [`DEFAULT_PAUSE_MS`].
pub const PAUSE_KEY: &str = "LoginFailurePauseMS";

/// The four defaults: ten counted answers in ten minutes, and a pause of five
/// minutes. A person who mistypes a few times never meets them; someone
/// guessing does, quickly.
pub const DEFAULT_LIMIT: i32 = 10;
/// Ten minutes, in milliseconds.
pub const DEFAULT_WINDOW_MS: i32 = 600_000;
/// Five minutes, in milliseconds.
pub const DEFAULT_PAUSE_MS: i32 = 300_000;
/// Whether the limit runs when the section names no switch.
pub const DEFAULT_ENABLED: bool = true;

/// The largest wrong-password count a window may hold. The value is a
/// configuration, so an absurd one is a mistake worth refusing rather than a
/// bound worth honouring: at this many failures no person reaches the pause,
/// and `limit * ADDRESS_LIMIT_FACTOR` stays far inside an `i32`.
pub const MAX_LIMIT: i32 = 100_000;
/// The longest window or pause, one week in milliseconds.
pub const MAX_SPAN_MS: i32 = 604_800_000;

/// How many times the per-account limit the address-wide limit is. The brief
/// names four settings and a fifth would be one too many, so the second bound
/// is derived: three times the first, high enough that one person behind one
/// address trying several accounts is never stopped and low enough that a
/// script walking a name list is.
pub const ADDRESS_LIMIT_FACTOR: u32 = 3;

/// Entries either table may hold. The two tables are bounded on their own and
/// the bound is not summed, the way the login's three reply lists share one id
/// without summing (`login.list-bytes`).
pub const FAILURE_KEY_CAP: usize = 4_096;

/// Entries one pass of [`make_room`] removes at once. The sweep and the
/// ranking both run over the whole table, so doing them for every entry a flood
/// displaces would cost O(the cap) per attempt and hand an attacker a lock they
/// hold against every other login; doing them once for a batch costs O(the cap)
/// per batch and leaves the batch's worth of inserts free. One eighth of the
/// table is the batch.
const EVICT_BATCH: usize = FAILURE_KEY_CAP / 8;

/// The route the report names.
const ROUTE: &str = "login-failure-limit";

/// What one address may do, and for how long it may not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FailureLimitSettings {
    /// [`ENABLED_KEY`]. False turns the whole limit off: no table is filled, no
    /// pause is answered and no line is written.
    pub enabled: bool,
    /// [`LIMIT_KEY`], as a count.
    pub limit: u32,
    /// [`WINDOW_KEY`].
    pub window: Duration,
    /// [`PAUSE_KEY`].
    pub pause: Duration,
    /// [`ADDRESS_LIMIT_FACTOR`] times [`Self::limit`]: wrong passwords one
    /// address may make against *any* account inside [`Self::window`]. Always
    /// the higher of the two bounds, so the per-account rule is the one that
    /// fires first for one account and the address-wide rule is the one that
    /// catches a walk down a name list.
    pub address_limit: u32,
}

impl FailureLimitSettings {
    /// The four keys of the `[LoginService]` section, read in the order the
    /// connector reads its own four DoS keys and each through the same Nini
    /// grammar — so a value the pin's `GetInt` or `GetBoolean` refuses refuses
    /// here too — and then [`Self::checked`]'s range test.
    ///
    /// The keys have names of their own and none of the pin's: `Config::get` is
    /// case-sensitive and the pin ignores a key it does not know, so a file
    /// carrying all eight reads the same on both servers and the four DoS keys
    /// keep counting requests.
    pub fn read(config: &Config) -> Result<Self, LoginError> {
        let enabled = nini_bool(config, SECTION, ENABLED_KEY, DEFAULT_ENABLED)?;
        let limit = nini_int(config, SECTION, LIMIT_KEY, DEFAULT_LIMIT)?;
        let window = nini_int(config, SECTION, WINDOW_KEY, DEFAULT_WINDOW_MS)?;
        let pause = nini_int(config, SECTION, PAUSE_KEY, DEFAULT_PAUSE_MS)?;
        Self::checked(enabled, limit, window, pause)
    }

    /// The range test, and the reason it exists: a `0` window would expire
    /// every entry the instant it was written and never pause anything, a `0`
    /// limit would pause on the first wrong password, and a negative one is a
    /// typo. Each refusal names the key and the value, which is how the other
    /// `[LoginService]` keys refuse, and the text reaches the operator
    /// unchanged — the mount prints `LoginSetup::open`'s error as it stands.
    pub fn checked(
        enabled: bool,
        limit: i32,
        window_ms: i32,
        pause_ms: i32,
    ) -> Result<Self, LoginError> {
        let span = |key: &str, value: i32| {
            if (1..=MAX_SPAN_MS).contains(&value) {
                Ok(Duration::from_millis(value as u64))
            } else {
                Err(LoginError::Config(format!(
                    "{SECTION} {key} is {value}; it must be at least 1 and at most {MAX_SPAN_MS}"
                )))
            }
        };
        if !(1..=MAX_LIMIT).contains(&limit) {
            return Err(LoginError::Config(format!(
                "{SECTION} {LIMIT_KEY} is {limit}; it must be at least 1 and at most {MAX_LIMIT}"
            )));
        }
        Ok(Self {
            enabled,
            limit: limit as u32,
            window: span(WINDOW_KEY, window_ms)?,
            pause: span(PAUSE_KEY, pause_ms)?,
            address_limit: (limit as u32).saturating_mul(ADDRESS_LIMIT_FACTOR),
        })
    }
}

/// The clock the tables run on. Two implementations: the process's own
/// monotonic origin, and one a test moves.
///
/// Monotonic rather than wall-clock, because a pause is a length of time and
/// not a moment: an NTP step or an operator setting the clock must not shorten
/// it to nothing or stretch it to a week.
pub trait FailureClock: Send + Sync {
    /// Millis since an origin no caller depends on.
    fn millis(&self) -> u64;
}

/// [`FailureClock`] over the process's first reading of a monotonic instant,
/// taken once and kept in a [`OnceLock`].
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemFailureClock;

impl FailureClock for SystemFailureClock {
    fn millis(&self) -> u64 {
        static ORIGIN: OnceLock<Instant> = OnceLock::new();
        let elapsed = ORIGIN.get_or_init(Instant::now).elapsed();
        u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
    }
}

/// Where a [`ManualFailureClock`] starts. Not zero: a row's `started` field
/// reads `0` as "no failure counted", so a clock that could read `0` would make
/// an empty row and a row written at the origin indistinguishable. This seed is
/// not the whole guarantee — `FailureGate::now` lifts every reading off zero,
/// which is what covers `SystemFailureClock`'s own first reading — but it keeps
/// a test's clock from reading zero for a reason unrelated to whatever the test
/// is asking.
const MANUAL_CLOCK_ORIGIN: u64 = 1;

/// [`FailureClock`] a test sets and advances. The whole limit is written
/// against this: no test sleeps, and the expiry, the window roll-over and the
/// end of a pause are all reached by moving a number.
#[derive(Debug)]
pub struct ManualFailureClock(AtomicU64);

impl ManualFailureClock {
    /// A clock reading `start`.
    pub fn new(start: u64) -> Self {
        Self(AtomicU64::new(start))
    }

    /// The reading now.
    pub fn millis(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }

    /// Sets the reading, so a test can also move a clock backwards.
    pub fn set(&self, millis: u64) {
        self.0.store(millis, Ordering::SeqCst);
    }

    /// Moves the reading forward by `delta`.
    pub fn advance(&self, delta: u64) {
        self.0.fetch_add(delta, Ordering::SeqCst);
    }
}

impl Default for ManualFailureClock {
    fn default() -> Self {
        Self::new(MANUAL_CLOCK_ORIGIN)
    }
}

impl FailureClock for ManualFailureClock {
    fn millis(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

/// What a check answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// No pause covers this address and account: the login may go on to the
    /// password.
    Allowed,
    /// A pause covers it. `retry_after` is how much of the pause is left, and
    /// the reply's text is written from it, so the text and the table agree.
    Paused { retry_after: Duration },
}

/// What one table holds for one address and account: the answers counted
/// against it and the attempts in flight on it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Row {
    /// Counted answers inside the current window.
    count: u32,
    /// Millis the current window began, or `0` when none is counted.
    started: u64,
    /// Millis the pause ends, or `0` when none runs.
    paused_until: u64,
    /// Attempts the gate let through that have not been answered yet.
    ///
    /// A login that passed the gate holds one of these until it is done with
    /// it, whether the password turned out to be wrong or a store was away, so
    /// logins that arrive together cannot all be told to go on before any of
    /// them is counted. It is not a failure and [`Self::count`] does not include
    /// it; the two are read together when an attempt is granted
    /// ([`FailureGate::reserve`]), and a counted answer moves one into the
    /// other without changing their sum.
    reserved: u32,
}

impl Row {
    /// Whether the row can no longer change an answer and may go: a pause that
    /// has ended, a window whose failures have aged out, or nothing at all.
    ///
    /// A row an attempt is held under is not stale whatever its pause and its
    /// window say. The attempt is in flight and will write this row, and a row
    /// that went out from under it would take the reservation with it and hand
    /// it back to a row of its own making — which is the count the pause wrote.
    fn stale(&self, now: u64, window: Duration) -> bool {
        if self.reserved != 0 {
            return false;
        }
        if self.paused_until != 0 {
            return now >= self.paused_until;
        }
        self.started == 0 || now.saturating_sub(self.started) >= window.as_millis() as u64
    }

    /// What makes a row worth keeping, weakest first: a live pause beats a
    /// count, a higher count beats a lower one, and between two rows of equal
    /// count the *older* beats the newer, because the older one is the one that
    /// was struck before whatever filled the table and the newer one is part of
    /// whatever filled it.
    fn weakness(&self, now: u64) -> (u8, u32, std::cmp::Reverse<u64>) {
        (
            u8::from(self.paused_until > now),
            self.count,
            std::cmp::Reverse(self.started),
        )
    }
}

/// One address and the two names a request carried, as bounded digests.
type AccountKey = (IpAddr, NameKey, NameKey);

/// A name's digest, and the only form of one either table keeps.
///
/// The count bound alone does not bound the bytes. The two names are
/// attacker-chosen text inside a request body the crate bounds at 1 MiB under
/// `http.post-body` and not a byte at a time, and a table holds up to
/// [`FAILURE_KEY_CAP`] of them for the length of its window — up to
/// [`MAX_SPAN_MS`], a week — so keeping the text would let a few gigabytes of
/// traffic hold gigabytes of it long after the traffic stopped. A digest holds
/// sixteen bytes per name whatever the request carried, and the whole name is
/// digested rather than a prefix of it, so two names that differ only past a
/// long shared prefix stay two accounts and one cannot lock the other out by
/// matching its beginning.
type NameKey = [u8; 16];

/// The first sixteen bytes of the name's SHA-256, a digest this crate already
/// depends on and does not add.
fn name_key(name: &str) -> NameKey {
    let digest = Sha256::digest(name.as_bytes());
    let mut key = [0_u8; 16];
    key.copy_from_slice(&digest[..16]);
    key
}

#[derive(Debug, Default)]
struct Tables {
    by_account: HashMap<AccountKey, Row>,
    by_address: HashMap<IpAddr, Row>,
}

/// Makes room for one entry in `map`, and reports under
/// [`ferroan_diag::LOGIN_FAILURE_KEYS`] when it had to.
///
/// The expired go first, which is the sweep the repo's bounded tables run
/// (`ferroan-region`'s `email.rs` `take_mapped` and `script_http.rs`
/// `check_throttle` both retain-then-refuse). Refusing the new entry when the
/// table is still full is *not* what happens here: a flood of invented names
/// would then keep the table full for the whole window and every real attacker
/// arriving inside it would be dropped on the floor, which is the cheap
/// push-out the brief rules out. So when the sweep leaves the table full, the
/// weakest entries go — fewest failures first, and between equal counts the
/// newest first — which is what stops a flood of invented names pushing out the
/// entry of a real attacker: every invented name holds a single failure while
/// the attacker's own entry holds the limit or more, and among the single
/// failures the attacker's is the oldest and so the last to go. A live pause is
/// never the first to go.
///
/// The cost of the ranking is paid once per [`EVICT_BATCH`] entries rather than
/// once per displaced insert, and the cost of the policy is that while a flood
/// runs, entries the flood itself writes do not outlive their batch. The
/// address-wide table covers a new attacker in that window: it holds one entry
/// per address and no name list fills it.
fn make_room<K: Ord + std::hash::Hash + Eq>(map: &mut HashMap<K, Row>, now: u64, window: Duration) {
    if map.len() < FAILURE_KEY_CAP {
        return;
    }
    let held = map.len();
    map.retain(|_, row| !row.stale(now, window));
    let floor = FAILURE_KEY_CAP - EVICT_BATCH;
    if map.len() > floor {
        // The weakest `map.len() - floor` go. Everything at or below the cut
        // goes with them, so ties at the cut go together and the pass needs no
        // counter and no second ranking.
        let need = map.len() - floor;
        let mut ranked: Vec<&Row> = map.values().collect();
        if need <= ranked.len() {
            ranked.select_nth_unstable_by(need - 1, |left, right| {
                left.weakness(now).cmp(&right.weakness(now))
            });
            let cut = ranked[need - 1].weakness(now);
            map.retain(|_, row| row.weakness(now) > cut);
        }
    }
    ferroan_diag::drop_bound(
        ferroan_diag::LOGIN_FAILURE_KEYS,
        Kind::Soft,
        FAILURE_KEY_CAP as u64,
        held as u64,
        ROUTE,
    );
}

/// An attempt the gate let through, held until the admission is done with it.
///
/// The reservation is given back when the guard goes, which covers every way
/// out of the admission: the password was wrong and is now counted, the password
/// was right, a store was away, or the pin's own client rules refused the
/// request. Nothing on those paths has to remember which happened and no path
/// can forget to give the reservation back.
#[derive(Debug)]
pub struct Attempt<'a> {
    gate: &'a FailureGate,
    /// `Some` while a reservation is held. `None` when the switch is off, so
    /// there is nothing to give back.
    held: Option<(IpAddr, AccountKey)>,
}

impl Drop for Attempt<'_> {
    fn drop(&mut self) {
        if let Some((address, account)) = self.held.take() {
            self.gate.release(address, account);
        }
    }
}

/// Takes one reservation off a row, and takes the row out when nothing is left
/// on it.
///
/// A row that is already gone — evicted while the attempt was in flight, which
/// the ranking under a flood can do — has nothing to give back. The attempt's
/// own outcome is written by [`fail`] into a row of its own making, so the
/// reservation is best effort where the table is full and the count is the
/// bound, which is the cost the eviction policy already carries for counts.
fn give_back<K: Ord + std::hash::Hash + Eq>(map: &mut HashMap<K, Row>, key: K) {
    let empty = match map.get_mut(&key) {
        Some(row) => {
            row.reserved = row.reserved.saturating_sub(1);
            row.count == 0 && row.started == 0 && row.paused_until == 0 && row.reserved == 0
        }
        None => false,
    };
    if empty {
        map.remove(&key);
    }
}

/// One counted answer under `key`, and the millis its pause ends at if this one
/// started it.
fn fail<K: Ord + std::hash::Hash + Eq>(
    map: &mut HashMap<K, Row>,
    key: K,
    limit: u32,
    now: u64,
    settings: &FailureLimitSettings,
) -> Option<u64> {
    if !map.contains_key(&key) {
        make_room(map, now, settings.window);
    }
    let counted = map.get(&key).copied().unwrap_or_default();
    let mut row = if counted.stale(now, settings.window) {
        Row::default()
    } else {
        counted
    };
    row.count = row.count.saturating_add(1);
    if row.started == 0 {
        row.started = now;
    }
    let mut began = None;
    if row.paused_until == 0 && row.count >= limit {
        row.paused_until = now.saturating_add(settings.pause.as_millis() as u64);
        began = Some(row.paused_until);
    }
    map.insert(key, row);
    began
}

/// The gate: two bounded tables, one switch and the reply's text.
///
/// `LLLoginService` holds one and consults it at the top of the admission and
/// of `SetLevel`, so every way in that checks a password on the public port
/// goes through it — the XML-RPC login, the LLSD login and `set_login_level`.
pub struct FailureGate {
    settings: FailureLimitSettings,
    tables: Mutex<Tables>,
    clock: Arc<dyn FailureClock>,
}

impl std::fmt::Debug for FailureGate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The tables are retained state and the clock is an implementation
        // detail; the settings are what the operator's file decided.
        f.debug_struct("FailureGate")
            .field("settings", &self.settings)
            .finish_non_exhaustive()
    }
}

impl FailureGate {
    /// The gate over the system clock, which is what the mount builds.
    pub fn new(settings: FailureLimitSettings) -> Self {
        Self::with_clock(settings, Arc::new(SystemFailureClock))
    }

    /// The gate over a clock the caller holds, so a test can move it.
    pub fn with_clock(settings: FailureLimitSettings, clock: Arc<dyn FailureClock>) -> Self {
        Self {
            settings,
            tables: Mutex::new(Tables::default()),
            clock,
        }
    }

    /// The settings the gate runs on.
    pub fn settings(&self) -> &FailureLimitSettings {
        &self.settings
    }

    /// The clock's reading, lifted off zero.
    ///
    /// `Row::started` and `Row::paused_until` both read `0` as "nothing counted
    /// here", so a reading of `0` is not a moment like any other: a row written
    /// at it is stale the instant it is written, and the failure that wrote it
    /// is thrown away by the next one. `SystemFailureClock` really does read `0`
    /// once — its origin is taken and measured in the same call, and the first
    /// elapsed is nanoseconds — so the guarantee `MANUAL_CLOCK_ORIGIN` exists
    /// for has to come from here rather than from either clock.
    ///
    /// Raising the reading by a millisecond costs nothing: the clock is only
    /// ever read for differences, every expiry and every pause is computed from
    /// one reading minus another, and a shift of the whole clock moves both
    /// sides of every subtraction alike.
    fn now(&self) -> u64 {
        self.clock.millis().max(1)
    }

    /// Whether the limit runs at all.
    pub fn enabled(&self) -> bool {
        self.settings.enabled
    }

    /// The address an entry is keyed by: the connection's own, an address that
    /// carries an IPv4 half unwrapped to it, and a plain IPv6 address narrowed
    /// to its /64.
    ///
    /// The narrowing is what stops a visitor holding one prefix from starting a
    /// fresh count per address, which is the whole of an IPv6 flood. IPv4 is
    /// used as it came: a /64 there would be a /32 and would put a whole
    /// carrier's customers under one count.
    ///
    /// An address that carries an IPv4 half is unwrapped *before* the narrowing
    /// and not after. `::ffff:a.b.c.d` — which `client_ip_from_xff` parses and
    /// a `HasProxy` proxy may well write — carries its IPv4 half in the last
    /// eight bytes, the very bytes the narrowing zeroes, so narrowing it without
    /// unwrapping it first merges every mapped address into the single key `::`
    /// and a proxy that wrote that spelling for its clients would pause all of
    /// them together. `to_ipv4` also takes the deprecated `::a.b.c.d` form,
    /// which carries a half in the same bytes and would collapse the same way.
    pub fn address_key(address: IpAddr) -> IpAddr {
        if let IpAddr::V6(v6) = address {
            if let Some(v4) = v6.to_ipv4() {
                return IpAddr::V4(v4);
            }
            let mut octets = v6.octets();
            for octet in &mut octets[8..] {
                *octet = 0;
            }
            return IpAddr::V6(Ipv6Addr::from(octets));
        }
        address
    }

    /// Whether a pause covers this address and account. Called before any store
    /// read and before the password is checked, so a paused client is answered
    /// without the grid database being touched and without the account's
    /// existence being tested.
    ///
    /// Writes nothing and logs nothing: the line is written when the pause
    /// *starts* ([`Self::failure`]), not once per attempt.
    ///
    /// The admission does not call this: it calls [`Self::reserve`], which is
    /// this question and the reservation of a place for the attempt in one pass
    /// over the tables under one lock. This stays the pure query, and is what
    /// the gate's own tests read the tables through.
    pub fn check(&self, address: IpAddr, first: &str, last: &str) -> Verdict {
        if !self.settings.enabled {
            return Verdict::Allowed;
        }
        let now = self.now();
        let address = Self::address_key(address);
        let account: AccountKey = (address, name_key(first), name_key(last));
        let guard = self
            .tables
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let until = [
            guard.by_account.get(&account),
            guard.by_address.get(&address),
        ]
        .into_iter()
        .flatten()
        .filter(|row| row.paused_until > now)
        .map(|row| row.paused_until)
        .max()
        .unwrap_or_default();
        if until == 0 {
            Verdict::Allowed
        } else {
            Verdict::Paused {
                retry_after: Duration::from_millis(until - now),
            }
        }
    }

    /// Whether this address and account may go on to the password, and the
    /// attempt held while it does.
    ///
    /// This is [`Self::check`] and the reservation in one pass over the tables,
    /// under one lock and with no await inside it, which is what keeps logins
    /// that arrive together from all passing the check before any of them is
    /// counted. The grant is the confirmed failures and the attempts already in
    /// flight read together: `count + reserved` stays under both bounds. A wrong
    /// password moves one into the other and leaves their sum alone, and an
    /// attempt that is given back takes one off it.
    ///
    /// `Err` is how long the caller answers with a pause, and it carries two
    /// cases that are answered alike. A pause that runs returns its own
    /// remainder. The bound reached with no pause stored returns
    /// [`FailureLimitSettings::pause`], and storing no pause is the point: an
    /// attempt that turns out to be correct must not be able to pause a name,
    /// and a refusal that stored one would answer every later try with a pause
    /// the table never earned. The text therefore over-states how long the
    /// bound lasts when what filled it was other attempts in flight, which clear
    /// as those admissions finish.
    ///
    /// A row whose pause has ended or whose window has run is read as nothing
    /// counted here, which is the rule [`Self::failure`] already runs: the count
    /// starts again from zero. Reading it here rather than only there is what
    /// stops a pause from renewing itself forever, because the row still holds
    /// the limit's count when the pause ends and granting on that count would
    /// answer every later try with a fresh pause.
    pub fn reserve(
        &self,
        address: IpAddr,
        first: &str,
        last: &str,
    ) -> Result<Attempt<'_>, Duration> {
        if !self.settings.enabled {
            return Ok(Attempt {
                gate: self,
                held: None,
            });
        }
        let now = self.now();
        let window = self.settings.window;
        let keyed = Self::address_key(address);
        let account: AccountKey = (keyed, name_key(first), name_key(last));
        let mut guard = self
            .tables
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let until = [guard.by_account.get(&account), guard.by_address.get(&keyed)]
            .into_iter()
            .flatten()
            .filter(|row| row.paused_until > now)
            .map(|row| row.paused_until)
            .max()
            .unwrap_or_default();
        if until != 0 {
            return Err(Duration::from_millis(until - now));
        }
        let counted = |row: Option<&Row>| {
            row.filter(|row| !row.stale(now, window))
                .copied()
                .unwrap_or_default()
        };
        let held_account = counted(guard.by_account.get(&account));
        let held_address = counted(guard.by_address.get(&keyed));
        if held_account.count.saturating_add(held_account.reserved) >= self.settings.limit
            || held_address.count.saturating_add(held_address.reserved)
                >= self.settings.address_limit
        {
            return Err(self.settings.pause);
        }
        if !guard.by_account.contains_key(&account) {
            make_room(&mut guard.by_account, now, window);
        }
        if !guard.by_address.contains_key(&keyed) {
            make_room(&mut guard.by_address, now, window);
        }
        // The row an attempt is held on is the row the count would have started
        // from, so a stale one is replaced by an empty one here exactly where
        // [`fail`] replaces it there.
        let row = guard.by_account.entry(account).or_default();
        *row = held_account;
        row.reserved = row.reserved.saturating_add(1);
        let row = guard.by_address.entry(keyed).or_default();
        *row = held_address;
        row.reserved = row.reserved.saturating_add(1);
        Ok(Attempt {
            gate: self,
            held: Some((keyed, account)),
        })
    }

    /// Gives one attempt's reservation back. Called only from [`Attempt`]'s
    /// `Drop`, so no caller has to remember to.
    fn release(&self, address: IpAddr, account: AccountKey) {
        let mut guard = self
            .tables
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        give_back(&mut guard.by_account, account);
        give_back(&mut guard.by_address, address);
    }

    /// One counted answer. The pause this one starts, if any, is logged here —
    /// one line per pause, naming the address and the two names, and never a
    /// password or its hash — and the longest of the two tables' pauses is
    /// returned, so the caller can write the same number the table holds.
    ///
    /// Called at every answer the pin gives for a name it could not admit on its
    /// credentials: the wrong password, the empty or unparsable token the
    /// authentication service answers for one that did not match, the missing
    /// account, the services god agent and the scope mismatch, and on
    /// `set_login_level` its missing account and its level under 200. Counting
    /// only the password would let the pause text say whether an account exists.
    /// A store failure is not one of them and does not come here: an outage must
    /// not pause a grid.
    pub fn failure(&self, address: IpAddr, first: &str, last: &str) -> Option<Duration> {
        if !self.settings.enabled {
            return None;
        }
        let now = self.now();
        let keyed = Self::address_key(address);
        let account: AccountKey = (keyed, name_key(first), name_key(last));
        let mut guard = self
            .tables
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let by_account = fail(
            &mut guard.by_account,
            account,
            self.settings.limit,
            now,
            &self.settings,
        );
        let by_address = fail(
            &mut guard.by_address,
            keyed,
            self.settings.address_limit,
            now,
            &self.settings,
        );
        let until = by_account
            .unwrap_or_default()
            .max(by_address.unwrap_or_default());
        drop(guard);
        if until == 0 {
            return None;
        }
        let retry_after = Duration::from_millis(until - now);
        tracing::warn!(
            "[LOGIN FAILURE LIMIT]: pausing {first} {last} from {address} for about {} more minute(s) after repeated failed attempts",
            minutes_rested(retry_after)
        );
        Some(retry_after)
    }

    /// A correct password: the counter of this address and account goes, and
    /// the address-wide one stays, because a person who mistyped once and then
    /// logged in has cleared their own name and not the address's history.
    ///
    /// The row is emptied in place and not taken out: another attempt of the
    /// same name may still be in flight under a reservation on it, and a row
    /// removed from under that attempt would have its reservation given back to
    /// a row of its own making — which is the count this line has just cleared.
    pub fn success(&self, address: IpAddr, first: &str, last: &str) {
        if !self.settings.enabled {
            return;
        }
        let keyed = Self::address_key(address);
        let account: AccountKey = (keyed, name_key(first), name_key(last));
        let mut guard = self
            .tables
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if let Some(row) = guard.by_account.get_mut(&account) {
            row.count = 0;
            row.started = 0;
            row.paused_until = 0;
        }
    }
}

/// Whole minutes, rounded up and never less than one: how the length of a
/// pause is written, in the reply's text and in the line the gate writes when
/// a pause starts, so the two agree.
fn minutes_rested(retry_after: Duration) -> u64 {
    retry_after.as_secs().div_ceil(60).max(1)
}

/// The text a pause answers with.
///
/// It says to wait and roughly how long — whole minutes, rounded up, and never
/// less than one — and it names neither the account nor whether the account
/// exists, because the reply is answered before the account is looked up and
/// must not become a way to ask which names are on the grid.
pub fn pause_message(retry_after: Duration) -> String {
    let minutes = minutes_rested(retry_after);
    let plural = if minutes == 1 { "" } else { "s" };
    format!(
        "Too many incorrect password attempts from this address. Please wait about {minutes} minute{plural} and try again."
    )
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use std::net::Ipv4Addr;
    use std::sync::Arc;

    use super::*;
    use crate::login::open::SECTION;

    const ADDRESS: IpAddr = IpAddr::V4(std::net::Ipv4Addr::new(192, 0, 2, 10));
    const OTHER_ADDRESS: IpAddr = IpAddr::V4(std::net::Ipv4Addr::new(192, 0, 2, 11));

    fn gate(limit: i32, window_ms: i32, pause_ms: i32) -> (FailureGate, Arc<ManualFailureClock>) {
        let clock = Arc::new(ManualFailureClock::default());
        let settings = FailureLimitSettings::checked(true, limit, window_ms, pause_ms).unwrap();
        (FailureGate::with_clock(settings, clock.clone()), clock)
    }

    /// One wrong password, and the clock moved on by a millisecond so the next
    /// one lands in a different window slot.
    fn wrong(
        gate: &FailureGate,
        clock: &ManualFailureClock,
        address: IpAddr,
        first: &str,
        last: &str,
    ) {
        gate.failure(address, first, last);
        clock.advance(1);
    }

    fn paused(verdict: &Verdict) -> bool {
        matches!(verdict, Verdict::Paused { .. })
    }

    /// A held key as hex, so an assertion can compare it against a literal
    /// written out in the test and not against a value the code under test
    /// produced.
    fn hex(key: &NameKey) -> String {
        key.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    #[test]
    fn the_defaults_are_the_ones_the_brief_proposed() {
        let settings = FailureLimitSettings::read(&Config::default()).unwrap();
        assert!(settings.enabled);
        assert_eq!(settings.limit, 10);
        assert_eq!(settings.window, Duration::from_secs(600));
        assert_eq!(settings.pause, Duration::from_secs(300));
        assert_eq!(settings.address_limit, 30);
    }

    #[test]
    fn a_bad_value_refuses_the_start_and_names_the_key() {
        for (key, value) in [
            (LIMIT_KEY, "0"),
            (LIMIT_KEY, "-1"),
            (LIMIT_KEY, "100001"),
            (LIMIT_KEY, "ten"),
            (LIMIT_KEY, "2147483648"),
            (WINDOW_KEY, "0"),
            (WINDOW_KEY, "604800001"),
            (PAUSE_KEY, "-300000"),
            (ENABLED_KEY, "maybe"),
        ] {
            let mut config = Config::default();
            config.set(SECTION, key, value);
            let error = FailureLimitSettings::read(&config).unwrap_err().to_string();
            assert!(error.contains(key), "{key} = {value} refused as {error:?}");
        }
        // A value the pin's own grammar accepts is read the same way here,
        // trailing white and all.
        let mut config = Config::default();
        config.set(SECTION, LIMIT_KEY, "10 ");
        assert_eq!(FailureLimitSettings::read(&config).unwrap().limit, 10);
    }

    /// A clock that reads zero, which the system clock really does read once per
    /// process: its origin is taken and measured in the same call, so the first
    /// elapsed is nanoseconds and `millis` truncates it to `0`.
    ///
    /// `0` is not a moment like any other here — a row reads `started == 0` as
    /// "no failure counted" — so a failure written at it is stale the instant it
    /// is written and the next one throws it away. The count would never rise
    /// past one and the limit would never be reached: the first wrong password of
    /// every process would go free. `FailureGate::now` lifts every reading off
    /// zero, so it does not.
    #[test]
    fn a_clock_reading_zero_still_counts_the_first_wrong_password() {
        let clock = Arc::new(ManualFailureClock::new(0));
        let settings = FailureLimitSettings::checked(true, 2, 60_000, 30_000).unwrap();
        let gate = FailureGate::with_clock(settings, clock.clone());
        assert_eq!(gate.check(ADDRESS, "Ada", "Lovelace"), Verdict::Allowed);
        // The first wrong password lands on the reading of zero.
        gate.failure(ADDRESS, "Ada", "Lovelace");
        clock.advance(1);
        assert_eq!(gate.check(ADDRESS, "Ada", "Lovelace"), Verdict::Allowed);
        // The second is the limit, so the first one was counted after all.
        gate.failure(ADDRESS, "Ada", "Lovelace");
        assert!(
            paused(&gate.check(ADDRESS, "Ada", "Lovelace")),
            "a clock reading zero discarded the first wrong password"
        );
    }

    #[test]
    fn below_the_limit_nothing_is_answered_and_at_the_limit_the_pause_starts() {
        let (gate, clock) = gate(3, 60_000, 30_000);
        for _ in 0..2 {
            assert_eq!(gate.check(ADDRESS, "Ada", "Lovelace"), Verdict::Allowed);
            wrong(&gate, &clock, ADDRESS, "Ada", "Lovelace");
        }
        assert_eq!(gate.check(ADDRESS, "Ada", "Lovelace"), Verdict::Allowed);
        wrong(&gate, &clock, ADDRESS, "Ada", "Lovelace");
        // The third wrong password is the limit, so the pause runs from the
        // next check on.
        assert!(
            matches!(
                gate.check(ADDRESS, "Ada", "Lovelace"),
                Verdict::Paused { retry_after } if retry_after > Duration::from_secs(29)
            ),
            "the third wrong password did not start the pause"
        );
    }

    #[test]
    fn the_pause_ends_and_the_count_starts_again() {
        let (gate, clock) = gate(2, 60_000, 30_000);
        wrong(&gate, &clock, ADDRESS, "Ada", "Lovelace");
        wrong(&gate, &clock, ADDRESS, "Ada", "Lovelace");
        assert!(paused(&gate.check(ADDRESS, "Ada", "Lovelace")));
        clock.advance(30_000);
        assert_eq!(gate.check(ADDRESS, "Ada", "Lovelace"), Verdict::Allowed);
        // The counter went with the pause, so one more wrong password does not
        // pause again.
        wrong(&gate, &clock, ADDRESS, "Ada", "Lovelace");
        assert_eq!(gate.check(ADDRESS, "Ada", "Lovelace"), Verdict::Allowed);
    }

    #[test]
    fn a_correct_password_clears_the_count_of_that_address_and_account() {
        let (gate, clock) = gate(3, 60_000, 30_000);
        wrong(&gate, &clock, ADDRESS, "Ada", "Lovelace");
        wrong(&gate, &clock, ADDRESS, "Ada", "Lovelace");
        gate.success(ADDRESS, "Ada", "Lovelace");
        wrong(&gate, &clock, ADDRESS, "Ada", "Lovelace");
        assert_eq!(gate.check(ADDRESS, "Ada", "Lovelace"), Verdict::Allowed);
        // And the other name behind the same address kept its own count.
        wrong(&gate, &clock, ADDRESS, "Grace", "Hopper");
        wrong(&gate, &clock, ADDRESS, "Grace", "Hopper");
        wrong(&gate, &clock, ADDRESS, "Grace", "Hopper");
        assert!(paused(&gate.check(ADDRESS, "Grace", "Hopper")));
    }

    #[test]
    fn two_people_behind_one_address_are_each_answered_for_themselves() {
        let (gate, clock) = gate(2, 60_000, 30_000);
        wrong(&gate, &clock, ADDRESS, "Ada", "Lovelace");
        wrong(&gate, &clock, ADDRESS, "Ada", "Lovelace");
        assert!(paused(&gate.check(ADDRESS, "Ada", "Lovelace")));
        // The housemate has mistyped nothing: their own check is clear, and
        // their own two wrong passwords pause them and not Ada.
        assert_eq!(gate.check(ADDRESS, "Grace", "Hopper"), Verdict::Allowed);
        wrong(&gate, &clock, ADDRESS, "Grace", "Hopper");
        wrong(&gate, &clock, ADDRESS, "Grace", "Hopper");
        assert!(paused(&gate.check(ADDRESS, "Grace", "Hopper")));
        // A third name has mistyped nothing, and four wrong passwords from one
        // address is below the address-wide bound of six, so it is not paused
        // by either of them.
        assert_eq!(gate.check(ADDRESS, "Alan", "Turing"), Verdict::Allowed);
        // Another address is untouched by it.
        assert_eq!(
            gate.check(OTHER_ADDRESS, "Ada", "Lovelace"),
            Verdict::Allowed
        );
    }

    #[test]
    fn the_address_wide_bound_catches_a_walk_down_a_name_list() {
        // The per-account limit is 3, so two wrong passwords against any one
        // name stay under it; the address-wide bound is 9, and the tenth wrong
        // password from the same address pauses every name behind it.
        let (gate, clock) = gate(3, 60_000, 30_000);
        for index in 0..4 {
            let last = format!("Resident{index}");
            wrong(&gate, &clock, ADDRESS, "Test", &last);
            wrong(&gate, &clock, ADDRESS, "Test", &last);
            assert_eq!(
                gate.check(ADDRESS, "Test", &last),
                Verdict::Allowed,
                "{last} was paused on its own two failures"
            );
        }
        // Eight so far; the ninth comes from a fifth name and reaches the
        // address-wide bound.
        wrong(&gate, &clock, ADDRESS, "Test", "Resident4");
        assert!(paused(&gate.check(ADDRESS, "Test", "Resident4")));
        // The pause is the address's, so the names that were fine are paused.
        assert!(paused(&gate.check(ADDRESS, "Test", "Resident0")));
        assert_eq!(
            gate.check(OTHER_ADDRESS, "Test", "Resident0"),
            Verdict::Allowed
        );
    }

    #[test]
    fn the_switch_off_leaves_every_login_to_the_password() {
        let clock = Arc::new(ManualFailureClock::default());
        let settings = FailureLimitSettings::checked(false, 1, 60_000, 30_000).unwrap();
        let gate = FailureGate::with_clock(settings, clock.clone());
        for _ in 0..50 {
            wrong(&gate, &clock, ADDRESS, "Ada", "Lovelace");
            assert_eq!(gate.check(ADDRESS, "Ada", "Lovelace"), Verdict::Allowed);
        }
        // Nothing was retained either: the tables are empty, not merely quiet.
        let tables = gate.tables.lock().unwrap();
        assert!(tables.by_account.is_empty() && tables.by_address.is_empty());
    }

    #[test]
    fn an_ipv6_address_is_counted_per_64_and_not_per_address() {
        let (gate, clock) = gate(2, 60_000, 30_000);
        let first: IpAddr = "2001:db8:1234:5678::1".parse().unwrap();
        // The two differ in the fifth group and not only in the tail, so the
        // pair turns on the boundary itself: a narrowing that stopped short of
        // /64 — /112, say — would leave them apart and fail the first assertion,
        // where the old `::9abc` tail collapsed under any prefix from /64 down.
        let same_prefix: IpAddr = "2001:db8:1234:5678:abcd::1".parse().unwrap();
        let next_prefix: IpAddr = "2001:db8:1234:5679::1".parse().unwrap();
        assert_eq!(
            FailureGate::address_key(first),
            FailureGate::address_key(same_prefix)
        );
        assert_ne!(
            FailureGate::address_key(first),
            FailureGate::address_key(next_prefix)
        );
        wrong(&gate, &clock, first, "Ada", "Lovelace");
        wrong(&gate, &clock, same_prefix, "Ada", "Lovelace");
        assert!(paused(&gate.check(same_prefix, "Ada", "Lovelace")));
        assert_eq!(gate.check(next_prefix, "Ada", "Lovelace"), Verdict::Allowed);
    }

    #[test]
    fn an_ipv4_mapped_address_is_counted_as_the_address_it_carries() {
        // The /64 narrowing zeroes the last eight bytes of every IPv6 address,
        // and an IPv4-mapped address carries its IPv4 half in exactly those
        // bytes, so narrowing every one of them merged them all into a single
        // key: a proxy that wrote `::ffff:a.b.c.d` for its clients would pause
        // every such client together. The mapped form is the IPv4 address it
        // carries, and the deprecated `::a.b.c.d` form carries one too.
        let mapped: IpAddr = "::ffff:198.51.100.7".parse().unwrap();
        let plain: IpAddr = "198.51.100.7".parse().unwrap();
        let other: IpAddr = "::ffff:198.51.100.8".parse().unwrap();
        let compatible: IpAddr = "::198.51.100.7".parse().unwrap();
        assert_eq!(FailureGate::address_key(mapped), plain);
        assert_eq!(FailureGate::address_key(compatible), plain);
        assert_ne!(
            FailureGate::address_key(mapped),
            FailureGate::address_key(other)
        );
        // A real IPv6 address keeps its /64, so the narrowing is unchanged where
        // there is no IPv4 half to carry.
        let v6: IpAddr = "2001:db8:1234:5678::1".parse().unwrap();
        let narrowed: IpAddr = "2001:db8:1234:5678::".parse().unwrap();
        assert_eq!(FailureGate::address_key(v6), narrowed);

        // One client in both forms is one client: its second wrong password is
        // the limit, whichever spelling the second one came in.
        let (both, both_clock) = gate(2, 60_000, 30_000);
        wrong(&both, &both_clock, mapped, "Ada", "Lovelace");
        wrong(&both, &both_clock, plain, "Ada", "Lovelace");
        assert!(paused(&both.check(plain, "Ada", "Lovelace")));
        assert!(paused(&both.check(mapped, "Ada", "Lovelace")));

        // Two clients in that form are two clients: neither shares the other's
        // count, so its own first wrong password is not the limit.
        let (two_gate, two_clock) = gate(2, 60_000, 30_000);
        wrong(&two_gate, &two_clock, mapped, "Ada", "Lovelace");
        wrong(&two_gate, &two_clock, other, "Ada", "Lovelace");
        assert_eq!(
            two_gate.check(other, "Ada", "Lovelace"),
            Verdict::Allowed,
            "the two mapped addresses shared one count"
        );
    }

    #[test]
    fn an_attempt_holds_its_place_until_it_is_answered() {
        // The manager's second decision, at the gate and with the clock held
        // still: ten attempts in flight fill a limit of ten, the eleventh is
        // answered with the pause the settings name and not with one the table
        // never earned, and a place given back — by a wrong password's count or
        // by an attempt that ended with no failure at all — opens the bound
        // again. What this witnesses is the reservation and not the window.
        let (gate, _clock) = gate(10, 600_000, 300_000);
        let mut held: Vec<_> = (0..10)
            .map(|_| gate.reserve(ADDRESS, "Ada", "Lovelace").expect("the place"))
            .collect();
        assert_eq!(
            gate.reserve(ADDRESS, "Ada", "Lovelace")
                .expect_err("the bound"),
            gate.settings().pause,
            "an eleventh attempt was granted under a limit of ten"
        );
        // A wrong password moves the attempt's place into the count, so the sum
        // stays at ten and the refusal stands.
        drop(held.pop());
        assert!(gate.failure(ADDRESS, "Ada", "Lovelace").is_none());
        assert_eq!(
            gate.reserve(ADDRESS, "Ada", "Lovelace")
                .expect_err("the bound"),
            gate.settings().pause,
            "a counted failure did not keep its place"
        );
        // An attempt ended with no failure — the password was right, or a store
        // was away — hands the place back untouched.
        drop(held.pop());
        assert!(gate.reserve(ADDRESS, "Ada", "Lovelace").is_ok());
    }

    #[test]
    fn a_right_password_does_not_steal_another_attempts_place() {
        // A right password clears the count of its name. It must not take the
        // row out from under an attempt of the same name that is still in
        // flight, or that attempt's place is given back to a row of its own
        // making and a fourth attempt is granted under a limit of three.
        let (gate, _clock) = gate(3, 600_000, 300_000);
        let first = gate.reserve(ADDRESS, "Ada", "Lovelace").expect("the place");
        let second = gate.reserve(ADDRESS, "Ada", "Lovelace").expect("the place");
        gate.success(ADDRESS, "Ada", "Lovelace");
        drop(first);
        let third = gate.reserve(ADDRESS, "Ada", "Lovelace").expect("the place");
        let fourth = gate.reserve(ADDRESS, "Ada", "Lovelace").expect("the place");
        assert_eq!(
            gate.reserve(ADDRESS, "Ada", "Lovelace")
                .expect_err("the bound"),
            gate.settings().pause,
            "four attempts were in flight under a limit of three"
        );
        drop(second);
        drop(third);
        drop(fourth);
    }

    #[test]
    fn the_address_wide_bound_is_held_by_attempts_in_flight_too() {
        // The bound that catches a walk down a name list is three times the
        // limit, and the attempts in flight hold it as well as the failures
        // counted: thirty distinct names asking at once leave no place for a
        // thirty-first.
        let (gate, _clock) = gate(10, 600_000, 300_000);
        let bound = gate.settings().address_limit as usize;
        let mut held: Vec<_> = (0..bound)
            .map(|index| {
                gate.reserve(ADDRESS, &format!("Name{index}"), "Lovelace")
                    .expect("the place")
            })
            .collect();
        assert_eq!(
            gate.reserve(ADDRESS, "NameWalk", "Lovelace")
                .expect_err("the bound"),
            gate.settings().pause,
            "the address-wide bound of {bound} let a further attempt through"
        );
        drop(held.pop());
        assert!(
            gate.reserve(ADDRESS, "NameWalk", "Lovelace").is_ok(),
            "a place given back did not open the address-wide bound"
        );
    }

    #[test]
    fn a_window_rolls_over_and_the_old_failures_stop_counting() {
        let (gate, clock) = gate(2, 1_000, 30_000);
        // The clock starts at 1 and `wrong` moves it on by a millisecond, so
        // the first failure lands at 1 and the second at 1000: 999 ms apart,
        // inside a 1 s window.
        wrong(&gate, &clock, ADDRESS, "Ada", "Lovelace");
        clock.advance(998);
        wrong(&gate, &clock, ADDRESS, "Ada", "Lovelace");
        assert!(paused(&gate.check(ADDRESS, "Ada", "Lovelace")));
        // Past the pause and past the window: both counts are gone.
        clock.advance(31_000);
        assert_eq!(gate.check(ADDRESS, "Ada", "Lovelace"), Verdict::Allowed);
        wrong(&gate, &clock, ADDRESS, "Ada", "Lovelace");
        assert_eq!(gate.check(ADDRESS, "Ada", "Lovelace"), Verdict::Allowed);
    }

    #[test]
    fn a_flood_of_invented_names_and_addresses_does_not_push_out_a_real_attacker() {
        // The limit is far above what the flood reaches, so neither bound fires
        // and what this witnesses is the eviction policy alone: the attacker's
        // two entries are still in both tables, at the count they had.
        let (gate, clock) = gate(4_096, 600_000, 30_000);
        let attacker: IpAddr = "198.51.100.7".parse().unwrap();
        wrong(&gate, &clock, attacker, "Ada", "Lovelace");
        let key: AccountKey = (attacker, name_key("Ada"), name_key("Lovelace"));
        // A flood of invented names from invented addresses, each holding a
        // single failure, filling both tables past their cap and keeping them
        // full. The window is ten minutes and the clock moves a millisecond at
        // a time, so nothing expires and the sweep cannot make room.
        for index in 0..(FAILURE_KEY_CAP + EVICT_BATCH) {
            let address = IpAddr::V4(Ipv4Addr::from(0xC000_0200 + index as u32));
            wrong(&gate, &clock, address, "Flood", &format!("Resident{index}"));
        }
        let tables = gate.tables.lock().unwrap();
        assert_eq!(
            tables.by_account.get(&key).map(|row| row.count),
            Some(1),
            "the flood pushed out the entry of a real attacker"
        );
        assert_eq!(
            tables.by_address.get(&attacker).map(|row| row.count),
            Some(1),
            "the flood pushed out the address of a real attacker"
        );
        assert!(tables.by_account.len() <= FAILURE_KEY_CAP);
        assert!(tables.by_address.len() <= FAILURE_KEY_CAP);
        drop(tables);
        // And the attacker is still answerable: their next wrong password is
        // counted against the entry the flood left standing.
        assert_eq!(gate.check(attacker, "Ada", "Lovelace"), Verdict::Allowed);
        wrong(&gate, &clock, attacker, "Ada", "Lovelace");
        assert_eq!(
            gate.tables
                .lock()
                .unwrap()
                .by_account
                .get(&key)
                .map(|row| row.count),
            Some(2)
        );
    }

    #[test]
    fn an_oversized_name_is_counted_and_kept_as_a_digest_not_as_its_text() {
        // The body bound is 1 MiB and says nothing about how much of it a name
        // takes, so the two names one request carries can both be near that,
        // and a table of 4096 of them is held for the length of the window. The
        // count bound does not bound that; the digest does.
        let (gate, clock) = gate(2, 600_000, 30_000);
        let address: IpAddr = "198.51.100.7".parse().unwrap();
        let prefix = "A".repeat(200_000);
        let long = format!("{prefix}B");

        wrong(&gate, &clock, address, &long, "Lovelace");
        let tables = gate.tables.lock().unwrap();
        let held: Vec<&AccountKey> = tables.by_account.keys().collect();
        // Counted, not skipped: an oversized name is no way past the limit,
        // which is what a bound that refused the entry would leave open.
        assert_eq!(held.len(), 1, "an oversized name was not counted");
        assert_eq!(held[0].0, address);
        // The key carries the digest of the whole name and none of its 200 000
        // bytes, for both names. The two literals are the first sixteen bytes
        // of the SHA-256 of each name, so the assertion is against a value the
        // code under test did not produce.
        assert_eq!(hex(&held[0].1), "c25c7914f6f4ac2d269fe84a2db1421f");
        assert_eq!(hex(&held[0].2), "5d7dc772fa49e131ada65f8a203e944a");
        drop(tables);

        // The second failure starts the pause, so the digest lost neither the
        // entry nor the pause it stands for.
        wrong(&gate, &clock, address, &long, "Lovelace");
        assert!(paused(&gate.check(address, &long, "Lovelace")));

        // And a name that differs only past that shared prefix is a second
        // account, not the first: this is what a bound keeping a prefix of the
        // text would merge, and then let one name lock the other out.
        let other = format!("{prefix}C");
        wrong(&gate, &clock, address, &other, "Lovelace");
        assert!(!paused(&gate.check(address, &other, "Lovelace")));
        assert!(paused(&gate.check(address, &long, "Lovelace")));
    }

    #[test]
    fn the_pause_text_says_to_wait_and_how_long_and_names_no_account() {
        let text = pause_message(Duration::from_secs(300));
        assert!(text.contains("wait"), "{text}");
        assert!(text.contains("5 minutes"), "{text}");
        // Rounded up, and never less than a minute.
        assert!(pause_message(Duration::from_secs(1)).contains("1 minute "));
        assert!(pause_message(Duration::from_secs(90)).contains("2 minutes"));
        // No name and no address: the text is built from the pause alone.
        for word in ["Ada", "Lovelace", "192.0.2.10"] {
            assert!(!text.contains(word), "{text} names {word}");
        }
    }

    #[test]
    fn the_forwarded_address_counts_only_when_the_proxy_flag_is_set() {
        // The gate takes the address it is given, and the two callers hand it
        // two different things: `viewer_source` for a login, which
        // `LLLoginHandlers` sets to the forwarded-for address only when
        // `HasProxy` is true, and the connection's own address for
        // `set_login_level`, which never reads the header. The rule is proved
        // here on the value both callers pass and on the handlers in
        // `login_wire.rs` and `login_failure_limit.rs`.
        let (gate, clock) = gate(2, 60_000, 30_000);
        let forwarded: IpAddr = "203.0.113.9".parse().unwrap();
        wrong(&gate, &clock, forwarded, "Ada", "Lovelace");
        wrong(&gate, &clock, forwarded, "Ada", "Lovelace");
        assert!(paused(&gate.check(forwarded, "Ada", "Lovelace")));
        // The connection's own address is a different key, so a client that
        // invents a forwarded-for address is counted as the address it
        // invented and not as the one it named.
        assert_eq!(gate.check(ADDRESS, "Ada", "Lovelace"), Verdict::Allowed);
    }
}
