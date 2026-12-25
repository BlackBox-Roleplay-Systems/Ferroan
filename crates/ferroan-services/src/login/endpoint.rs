// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! `Util.getEndPoint`: the address a region's registered host name resolves
//! to, which the login's reply carries as `sim_ip` and `sim_port`.
//!
//! The pin's sources, at
//! OpenSim-NGC/OpenSim-Tranquillity @
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`:
//!
//! - `Source/OpenSim.Framework/Util.cs` (1835–1883): `getEndPoint(string,
//!   int)`, and (1820–1833) the `IPEndPoint` overload whose constructor's
//!   throw is the null answer. `dnscache` (1743) is the
//!   `ExpiringCacheOS<string, IPAddress>` the name is remembered in, and
//!   `GetTimeStampMS()` (3685–3688) the monotonic clock its expiries count
//!   with.
//! - `Source/OpenSim.Framework/ExpiringCacheOS.cs` (168–171, 179–199,
//!   296–323): `AddOrUpdate(key, value, expireSeconds)` writes an absolute
//!   expiry and `TryGetValue(key, expireMS, out value)` rewrites that expiry
//!   on every hit, so a name that keeps being read keeps its entry.
//! - `Source/OpenSim.Services.Interfaces/IGridService.cs` (473–476): the
//!   `ExternalEndPoint` getter, which is the whole of this module's reason to
//!   exist — `Util.getEndPoint(m_externalHostName,
//!   m_internalEndPoint.Port)`.
//!
//! Every answer is the pin's null, which the login's reply reads as "write no
//! region field" (`LLLoginResponse.cs` 397–413): a blank or null name, an
//! any-address, an address spelling D206 refuses past the strict parse
//! ([`address_spelling`]), a name the resolver does not answer, a port the
//! `IPEndPoint` constructor refuses, and — Ferroan's own bound, recorded at
//! `docs/limits/login.endpoint-dns.md` — a lookup that runs past the wait.
//! The read never throws into the admission's catch at `LLLoginService.cs`
//! 691–696: the pin's `getEndPoint` catches its lookup's exception at
//! 1855–1862 and answers null, and so does this.
//!
//! A miss is not remembered. 1861 and 1865 return before the `AddOrUpdate`, so
//! a name that does not resolve is asked of the resolver again on every read,
//! which is what the pin does and what [`EndpointResolver`] does.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use ferroan_diag::{
    Kind, LOGIN_ENDPOINT_CACHE_ENTRIES, LOGIN_ENDPOINT_DNS, LOGIN_ENDPOINT_HOST_BYTES, drop_bound,
    refuse,
};

use super::service::LoginFuture;

/// One lookup's wait, reported under `login.endpoint-dns`. `Dns.GetHostEntry`
/// (Util.cs 1857) has none and the login blocks on it; the region's neighbour
/// resolution is the sibling bound and the same two seconds.
pub const DNS_WAIT: Duration = Duration::from_secs(2);

/// One entry's lifetime in milliseconds, counted with `login.endpoint-
/// cache-entries`. The pin's two `AddOrUpdate(hostname, ia, 300)` calls
/// (Util.cs 1849 and 1880), over a `dnscache` built with `new(30000)` (1743):
/// both the write and the read take the larger of the two numbers, so the
/// window is exactly 300 seconds and not 30.
pub const CACHE_MS: u64 = 300_000;

/// Entries this process keeps, the other half of `login.endpoint-cache-
/// entries`. The pin's dictionary has no cap.
pub const CACHE_CAP: usize = 4096;

/// Bytes of a host name this module remembers, reported under
/// `login.endpoint-host-bytes`. The name is the grid database's `serverIP`
/// cell and the pin remembers it at any length; 253 is the longest name a
/// resolver answers, so a longer cell cannot name a host.
pub const HOST_BYTES: usize = 253;

/// The clock the entries' expiries read. [`SystemClock`] in production; a test
/// holds one it moves, the way the grid-user service's cache is tested.
pub trait EndpointClock: Send + Sync {
    fn mono_millis(&self) -> u64;
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClock;

/// The instant this process's readings count from, the pin's `m_startTS`
/// (ExpiringCacheOS.cs 52): `Util.GetTimeStampMS()` is
/// `Stopwatch.GetTimestamp() * TimeStampClockPeriodMS` (Util.cs 3685–3688), a
/// monotonic counter, and the cache counts from its own construction. A wall
/// clock would let a step forward expire every entry at once and a step back
/// hold them past their window.
static EPOCH: LazyLock<Instant> = LazyLock::new(Instant::now);

impl EndpointClock for SystemClock {
    fn mono_millis(&self) -> u64 {
        u64::try_from(EPOCH.elapsed().as_millis()).unwrap_or(u64::MAX)
    }
}

/// The one network call the resolver makes. [`SystemLookup`] asks the
/// runtime; a test answers names from a table and counts the asks. The
/// resolver's wait wraps this, so a stub is not bounded by `DNS_WAIT` and a
/// test can hold one past it.
pub trait HostLookup: Send + Sync {
    fn lookup(&self, host: &str) -> LoginFuture<'_, Vec<IpAddr>>;
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SystemLookup;

impl HostLookup for SystemLookup {
    fn lookup(&self, host: &str) -> LoginFuture<'_, Vec<IpAddr>> {
        let owned = host.to_owned();
        Box::pin(async move {
            // The port is the row's and not the resolver's, so the question is
            // asked with a zero one and the answers are read as addresses.
            let Ok(answers) = tokio::net::lookup_host((owned.as_str(), 0u16)).await else {
                // 1855–1862: the pin's catch turns the resolver's exception
                // into null, and an empty list is null too (1864–1865).
                return Vec::new();
            };
            answers.map(|answer| answer.ip()).collect()
        })
    }
}

struct Entry {
    address: IpAddr,
    expires_at: u64,
}

/// `Util.getEndPoint`'s cache and lookup, one per process: the pin's
/// `dnscache` is static (Util.cs 1743) and this process holds one login
/// service.
pub struct EndpointResolver<L = SystemLookup, C = SystemClock> {
    lookup: L,
    clock: C,
    cache: Mutex<HashMap<String, Entry>>,
}

impl Default for EndpointResolver {
    fn default() -> Self {
        Self::new()
    }
}

impl EndpointResolver<SystemLookup, SystemClock> {
    /// The production resolver: the runtime's own lookup and the system clock.
    pub fn new() -> Self {
        Self::with(SystemLookup, SystemClock)
    }
}

impl<L, C> EndpointResolver<L, C>
where
    L: HostLookup,
    C: EndpointClock,
{
    /// A resolver over a lookup and a clock a test holds.
    pub fn with(lookup: L, clock: C) -> Self {
        Self {
            lookup,
            clock,
            cache: Mutex::new(HashMap::new()),
        }
    }

    /// `Util.getEndPoint(hostname, port)` (Util.cs 1835–1883), in the pin's
    /// own order: the blank name, the cache, the literal parse, the lookup and
    /// the address the list answers. `port` is the row's internal endpoint
    /// port, and `None` is the pin's null internal endpoint, whose `.Port`
    /// read the getter evaluates before `getEndPoint` can answer.
    pub async fn endpoint(&self, host: &str, port: Option<i32>) -> Option<SocketAddr> {
        // 1837–1838: `String.IsNullOrWhiteSpace`. The test trims and the name
        // the cache keys on and the lookup is given is the row's own, as the
        // pin's is.
        if host.trim().is_empty() {
            return None;
        }
        // Ferroan's own bound. The pin remembers whatever length the cell
        // holds; this module remembers a name a resolver could answer.
        let bytes = host.len();
        if bytes > HOST_BYTES {
            refuse(
                LOGIN_ENDPOINT_HOST_BYTES,
                Kind::Hard,
                HOST_BYTES as u64,
                bytes as u64,
                "login",
            );
            tracing::warn!("a region's host name is past the remembered length");
            return None;
        }
        // 1840–1841: a remembered address answers without a lookup, and the
        // read rewrites the entry's expiry the way `TryGetValue`'s does
        // (ExpiringCacheOS.cs 296–323), so a name read twice inside the
        // window is asked of the resolver once.
        if let Some(address) = self.cached(host) {
            return endpoint_address(address, port);
        }
        // 1843–1851: a literal address is never asked of the resolver, and the
        // any-addresses answer null. The parse is Rust's `IpAddr` parse and
        // D206 keeps it stricter than the runtime's `IPAddress.TryParse`.
        if let Ok(address) = host.parse::<IpAddr>() {
            if address.is_unspecified() {
                return None;
            }
            self.remember(host, address);
            return endpoint_address(address, port);
        }
        // The runtime's parse accepts spellings beyond Rust's, and D206 keeps
        // the stricter parse at this site, so those answer the pin's null here
        // and are remembered by nothing. They must not reach the resolver: the
        // system resolver parses several of them numerically (`010.1.1.1` as
        // `8.1.1.1`, `10` as `0.0.0.10`, `000.000.000.000` as `0.0.0.0`), and
        // an answer from it would be an address D206 refuses, remembered for
        // 300 seconds and written into the reply's `sim_ip` by
        // `FillOutRegionData` (LLLoginResponse.cs 397–413). Only a name that
        // is not an address spelling is asked of the resolver, and an
        // any-address a genuine name's lookup answers stays accepted, the
        // pin's any-check sitting on the `TryParse` arm alone (Util.cs
        // 1846–1847).
        if address_spelling(host) {
            tracing::debug!("the login's endpoint host is an address spelling, not a name");
            return None;
        }
        // 1854–1865: the lookup, under Ferroan's wait. A name that does not
        // resolve is not remembered, and neither is one the wait ran out on.
        let answers = match tokio::time::timeout(DNS_WAIT, self.lookup.lookup(host)).await {
            Ok(answers) => answers,
            Err(_) => {
                let waited = u64::try_from(DNS_WAIT.as_millis()).unwrap_or(u64::MAX);
                refuse(LOGIN_ENDPOINT_DNS, Kind::Hard, waited, waited, "login");
                tracing::warn!("the login's endpoint lookup timed out for {host}");
                return None;
            }
        };
        if answers.is_empty() {
            tracing::warn!("the login's endpoint lookup answered no address for {host}");
            return None;
        }
        // 1868–1877: the first address of the list, and the first IPv4 when
        // the list carries one. The list is not empty at this point, so the
        // `?` is the emptiness test above read once more and not a second
        // bound on the answers.
        let address = answers
            .iter()
            .find(|answer| answer.is_ipv4())
            .or_else(|| answers.first())
            .copied()?;
        self.remember(host, address);
        endpoint_address(address, port)
    }

    /// `dnscache.TryGetValue(host, 300000, out ia)`, which also rewrites the
    /// entry's expiry. Expired entries are dropped here, on the next use, the
    /// way the grid-user service's cache drops them.
    fn cached(&self, host: &str) -> Option<IpAddr> {
        let mut cache = self.swept();
        let entry = cache.get_mut(host)?;
        entry.expires_at = self.clock.mono_millis().saturating_add(CACHE_MS);
        Some(entry.address)
    }

    /// `dnscache.AddOrUpdate(host, ia, 300)` (Util.cs 1849, 1880), past the
    /// entry cap dropping the soonest entry and reporting the drop.
    fn remember(&self, host: &str, address: IpAddr) {
        let now = self.clock.mono_millis();
        let mut cache = self.swept();
        if !cache.contains_key(host)
            && cache.len() >= CACHE_CAP
            && let Some(victim) = soonest_key(&cache)
        {
            cache.remove(&victim);
            let configured = u64::try_from(CACHE_CAP).unwrap_or(u64::MAX);
            drop_bound(
                LOGIN_ENDPOINT_CACHE_ENTRIES,
                Kind::Hard,
                configured,
                configured.saturating_add(1),
                "login",
            );
        }
        cache.insert(
            host.to_string(),
            Entry {
                address,
                expires_at: now.saturating_add(CACHE_MS),
            },
        );
    }

    fn swept(&self) -> MutexGuard<'_, HashMap<String, Entry>> {
        let mut cache = self.cache.lock().unwrap_or_else(|error| error.into_inner());
        let now = self.clock.mono_millis();
        cache.retain(|_, entry| now < entry.expires_at);
        cache
    }
}

/// Whether the text denotes an address and not a host name: one the runtime's
/// `IPAddress.TryParse` (Util.cs 1844) reads as an address past Rust's strict
/// `IpAddr` parse, or one a system resolver parses numerically. D206 keeps the
/// stricter parse at this site, so every text this answers `true` for is one
/// the pin resolves and Ferroan refuses with the pin's null; the five classes
/// and their measured values are `docs/found/Q36g1.md`'s 22 December 2026
/// bullet, and `fixtures/login/endpoint/endpoint.json` records the pin's own
/// `getEndPoint` answer for the representatives.
///
/// The rule is lexical and not a second resolver call, for two reasons: the
/// runtime's lookup has no numeric-only mode, and a lexical rule answers the
/// same on every host where the resolver's own accept-set does not — the
/// measurement behind this is `getaddrinfo`'s on one host, and a registered
/// cell must not answer differently on another. It errs in the safe direction:
/// a text it calls an address spelling never reaches the resolver, and no DNS
/// label carries a colon or a bracket, nor up to four parts that are all digits
/// or all hex behind `0x`, so no genuine name is refused by it. What the rule
/// leaves out — a part count past four, an empty part, a sign, a percent sign —
/// is asked of the resolver like a name, and the resolver leaves each unknown,
/// so the answer is the same null and no entry is remembered.
fn address_spelling(host: &str) -> bool {
    // The IPv6 spellings Rust's parse refused and the bracketed forms beside
    // them: a colon or a bracket is in no DNS label, and `[::1]`,
    // `fe80::1%eth0` and `[1.2.3.4]` are the three the resolver leaves unknown
    // while the runtime's parse reads the first two. A scope id needs no arm of
    // its own, every one of them carrying a colon.
    if host.contains([':', '[', ']']) {
        return true;
    }
    // The dotted forms, up to the four parts `inet_aton` and the runtime's
    // parse both read: every part decimal, or hex behind `0x`. A lone number
    // is the whole 32-bit value, which is how `10` and `0` answer.
    let parts: Vec<&str> = host.split('.').collect();
    parts.len() <= PARTS && parts.iter().all(|part| numeric_part(part))
}

/// The most dotted parts an address carries, four as `inet_aton` reads them.
const PARTS: usize = 4;

/// One dotted part: decimal digits, or hex digits behind a `0x` or `0X`
/// prefix. The runtime's parse reads a leading zero as octal and the resolver's
/// the same, and either way the part is a digit run.
fn numeric_part(part: &str) -> bool {
    let hex = part
        .get(..2)
        .is_some_and(|prefix| prefix == "0x" || prefix == "0X");
    let digits = if hex { &part[2..] } else { part };
    !digits.is_empty()
        && digits.bytes().all(|byte| {
            if hex {
                byte.is_ascii_hexdigit()
            } else {
                byte.is_ascii_digit()
            }
        })
}

/// `Util.getEndPoint(IPAddress, int)` (Util.cs 1820–1833): the
/// `IPEndPoint` constructor's throw is the null answer, and a port outside
/// `u16` is the throw a row's internal endpoint port can produce.
fn endpoint_address(address: IpAddr, port: Option<i32>) -> Option<SocketAddr> {
    let port = port?;
    u16::try_from(port)
        .ok()
        .map(|port| SocketAddr::new(address, port))
}

fn soonest_key(cache: &HashMap<String, Entry>) -> Option<String> {
    cache
        .iter()
        .min_by(|(left_key, left), (right_key, right)| {
            left.expires_at
                .cmp(&right.expires_at)
                .then_with(|| left_key.cmp(right_key))
        })
        .map(|(key, _)| key.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The three counters below are process-global and libtest runs test
    /// bodies in parallel, so each holder of one keeps this guard for its
    /// whole body — the shape `adapter.rs`'s list-bound battery uses. A
    /// refusal landing between another test's snapshot and its re-read would
    /// satisfy a delta that read never earned.
    static COUNTER_SERIAL: std::sync::LazyLock<tokio::sync::Mutex<()>> =
        std::sync::LazyLock::new(|| tokio::sync::Mutex::new(()));

    /// One reading of a counter, the way `adapter.rs` reads its own: the
    /// metrics line carries the id and the action, and the value is the last
    /// space-separated field.
    fn count(id: &str, action: &str) -> u64 {
        let needle = format!("limit=\"{id}\"");
        let action = format!("action=\"{action}\"");
        ferroan_diag::metrics()
            .lines()
            .filter(|line| line.contains(&needle) && line.contains(&action))
            .find_map(|line| line.rsplit_once(' '))
            .and_then(|(_, value)| value.trim().parse().ok())
            .unwrap_or(0)
    }

    /// A lookup that answers from a table and records every name it was asked
    /// for, so a test can tell a cache hit from a second lookup.
    struct Recording {
        answers: Vec<(String, Vec<IpAddr>)>,
        /// What the stub answers for a name its table does not hold. Empty by
        /// default, so a miss is a miss; a test that has to prove the resolver
        /// was never reached sets one, and an address that would have landed
        /// then reddens the assertion instead of passing as a miss.
        fallback: Vec<IpAddr>,
        asks: Mutex<Vec<String>>,
    }

    impl Recording {
        fn new(answers: &[(&str, &[IpAddr])]) -> Self {
            Self {
                answers: answers
                    .iter()
                    .map(|(host, addresses)| ((*host).to_string(), addresses.to_vec()))
                    .collect(),
                fallback: Vec::new(),
                asks: Mutex::new(Vec::new()),
            }
        }

        /// Set the answer for a name the table does not hold.
        fn answering_every(&mut self, addresses: &[IpAddr]) -> &mut Self {
            self.fallback = addresses.to_vec();
            self
        }

        fn asked(&self) -> Vec<String> {
            self.asks
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .clone()
        }
    }

    impl HostLookup for Recording {
        fn lookup(&self, host: &str) -> LoginFuture<'_, Vec<IpAddr>> {
            let owned = host.to_owned();
            Box::pin(async move {
                self.asks
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .push(owned.clone());
                self.answers
                    .iter()
                    .find(|(name, _)| *name == owned)
                    .map(|(_, addresses)| addresses.clone())
                    .unwrap_or_else(|| self.fallback.clone())
            })
        }
    }

    /// The resolver owns its lookup, and the test reads what the lookup was
    /// asked for after the resolver has answered, so a test hands over a
    /// reference and reads the record through it.
    impl HostLookup for &Recording {
        fn lookup(&self, host: &str) -> LoginFuture<'_, Vec<IpAddr>> {
            <Recording as HostLookup>::lookup(*self, host)
        }
    }

    /// A lookup that never answers, so the wait runs out.
    struct Slow;

    impl HostLookup for Slow {
        fn lookup(&self, _host: &str) -> LoginFuture<'_, Vec<IpAddr>> {
            Box::pin(async move {
                tokio::time::sleep(DNS_WAIT + Duration::from_millis(50)).await;
                Vec::new()
            })
        }
    }

    /// A clock a test moves.
    #[derive(Default)]
    struct Hand(std::sync::atomic::AtomicU64);

    impl EndpointClock for Hand {
        fn mono_millis(&self) -> u64 {
            self.0.load(std::sync::atomic::Ordering::Relaxed)
        }
    }

    /// The same hand-over-a-reference as above: the resolver owns the clock and
    /// the test moves it afterwards.
    impl EndpointClock for &Hand {
        fn mono_millis(&self) -> u64 {
            <Hand as EndpointClock>::mono_millis(*self)
        }
    }

    impl Hand {
        fn advance(&self, millis: u64) {
            self.0
                .fetch_add(millis, std::sync::atomic::Ordering::Relaxed);
        }
    }

    fn ipv4(last: u8) -> IpAddr {
        IpAddr::from([192, 0, 2, last])
    }

    /// 1837–1838: a blank name answers the pin's null and asks nothing.
    #[tokio::test]
    async fn a_blank_name_answers_null_and_asks_nothing() {
        let table = Recording::new(&[]);
        let endpoints = EndpointResolver::with(&table, Hand::default());
        for host in ["", "   ", "\t"] {
            assert_eq!(endpoints.endpoint(host, Some(9001)).await, None);
        }
        assert!(table.asked().is_empty());
    }

    /// 1843–1851: a literal address answers beside the row's port without a
    /// lookup, and the any-addresses answer null.
    #[tokio::test]
    async fn a_literal_address_answers_without_a_lookup() {
        let table = Recording::new(&[]);
        let endpoints = EndpointResolver::with(&table, Hand::default());
        assert_eq!(
            endpoints.endpoint("192.0.2.20", Some(9001)).await,
            Some("192.0.2.20:9001".parse().unwrap())
        );
        assert_eq!(
            endpoints.endpoint("2001:db8::1", Some(9001)).await,
            Some("[2001:db8::1]:9001".parse().unwrap())
        );
        for host in ["0.0.0.0", "::"] {
            assert_eq!(endpoints.endpoint(host, Some(9001)).await, None);
        }
        assert!(table.asked().is_empty());
    }

    /// The spellings the runtime's `IPAddress.TryParse` (Util.cs 1844) accepts
    /// past Rust's strict parse, in the five classes `docs/found/Q36g1.md`'s
    /// 22 December 2026 bullet measured: the leading-zero octal read octal, the
    /// shorthand forms, the hex octet, the bracketed IPv6 and the scope-id
    /// IPv6, beside the four any-address spellings the pin's own check at
    /// 1846–1847 nulls. D206 keeps the stricter parse, so each answers null
    /// here — and the stub answers `192.0.2.254` for every name, so one that
    /// reached the resolver would land an address the decision refuses rather
    /// than pass as a miss. `fixtures/login/endpoint/endpoint.json` records what the
    /// pin's `getEndPoint` answers for the representatives instead.
    #[tokio::test]
    async fn an_address_spelling_answers_null_and_is_never_looked_up() {
        let mut table = Recording::new(&[]);
        table.answering_every(&[ipv4(254)]);
        let endpoints = EndpointResolver::with(&table, Hand::default());
        let spellings = [
            "010.1.1.1",
            "0000010.1.1.1",
            "0377.0.0.1",
            "0255.1.1.1",
            "000.000.000.000",
            "0.0.0.00",
            "00.0.0.0",
            "0",
            "10",
            "1",
            "1.2.3",
            "127.1",
            "192.168.1",
            "4294967295",
            "0x7f.0.0.1",
            "0X7F.0.0.1",
            "0x7f000001",
            "[::1]",
            "fe80::1%eth0",
            "fe80::1%25",
            // The bracketed form the runtime's parse refuses and the resolver
            // leaves unknown, so the null is the pin's own; the bracket arm is
            // what keeps it from a lookup, and this row is its witness.
            "[1.2.3.4]",
        ];
        for host in spellings {
            assert_eq!(
                endpoints.endpoint(host, Some(9001)).await,
                None,
                "{host} is an address spelling and must not reach the resolver"
            );
        }
        assert!(table.asked().is_empty());
    }

    /// The other side of [`address_spelling`]: the texts it refuses to call an
    /// address are asked of the resolver, so a rule widened past the five
    /// classes reddens here rather than silently answering null for a name.
    /// The stub answers `192.0.2.254` for every name, so each row below carries
    /// that address and the ask it made.
    #[tokio::test]
    async fn a_text_that_is_not_an_address_spelling_is_still_looked_up() {
        let mut table = Recording::new(&[]);
        table.answering_every(&[ipv4(254)]);
        let endpoints = EndpointResolver::with(&table, Hand::default());
        let names = [
            "localhost",
            "sim.example.org",
            // Five parts: past the four `inet_aton` and the runtime's parse
            // both read, so it is a name to both.
            "1.2.3.4.5",
            // A numeric first label is a label, and the rest is not numeric.
            "12345.example.org",
            // The trailing dot of an FQDN, and a hex prefix with no digits.
            "example.com.",
            "0x.example.org",
            // A sign and an empty part: neither is in the resolver's numeric
            // grammar, and both are answered by name.
            "-1",
            "1..2",
        ];
        for name in names {
            assert_eq!(
                endpoints.endpoint(name, Some(9001)).await,
                Some("192.0.2.254:9001".parse().unwrap()),
                "{name} is a name and must be asked of the resolver"
            );
        }
        assert_eq!(
            table.asked(),
            names
                .iter()
                .map(|name| name.to_string())
                .collect::<Vec<_>>()
        );
    }

    /// Util.cs 1846–1847: the pin's any-check sits on the `TryParse` arm alone,
    /// so an any-address a genuine name's lookup answers is accepted and
    /// remembered like every other answer — the resolver's answer is not
    /// re-checked, and a check added there would null a region a viewer could
    /// otherwise reach.
    #[tokio::test]
    async fn a_name_whose_lookup_answers_the_any_address_stays_accepted() {
        let any_v4 = IpAddr::from([0_u8, 0, 0, 0]);
        let table = Recording::new(&[("blackhole.example.org", &[any_v4])]);
        let endpoints = EndpointResolver::with(&table, Hand::default());
        for _ in 0..2 {
            assert_eq!(
                endpoints
                    .endpoint("blackhole.example.org", Some(9001))
                    .await,
                Some("0.0.0.0:9001".parse().unwrap())
            );
        }
        assert_eq!(
            table.asked(),
            vec!["blackhole.example.org".to_string()],
            "the answer is remembered, as 1880 remembers every answer"
        );
    }

    /// 1820–1833: a port the `IPEndPoint` constructor refuses, and a row with
    /// no internal endpoint port, answer null.
    #[tokio::test]
    async fn a_refused_port_answers_null() {
        let table = Recording::new(&[]);
        let endpoints = EndpointResolver::with(&table, Hand::default());
        assert_eq!(endpoints.endpoint("192.0.2.20", None).await, None);
        assert_eq!(endpoints.endpoint("192.0.2.20", Some(-1)).await, None);
        assert_eq!(endpoints.endpoint("192.0.2.20", Some(65_536)).await, None);
        assert_eq!(
            endpoints.endpoint("192.0.2.20", Some(65_535)).await,
            Some("192.0.2.20:65535".parse().unwrap())
        );
    }

    /// 1840–1841 and 1868–1877: a name the resolver answers is the address the
    /// login carries, and the second read inside the window comes from the
    /// cache and asks nothing.
    #[tokio::test]
    async fn a_resolved_name_answers_and_is_remembered() {
        let table = Recording::new(&[("sim.example.org", &[ipv4(7)])]);
        let endpoints = EndpointResolver::with(&table, Hand::default());
        for _ in 0..3 {
            assert_eq!(
                endpoints.endpoint("sim.example.org", Some(9001)).await,
                Some("192.0.2.7:9001".parse().unwrap())
            );
        }
        assert_eq!(table.asked(), vec!["sim.example.org".to_string()]);
    }

    /// 1868–1877: the first IPv4 of the list wins over an earlier IPv6 one,
    /// and the first address wins when the list carries no IPv4.
    #[tokio::test]
    async fn the_first_ipv4_answer_wins() {
        let v6 = IpAddr::from([0x20, 0x01, 0x0d, 0xb8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);
        let table = Recording::new(&[
            ("mixed.example.org", &[v6, ipv4(9)]),
            ("six.example.org", &[v6]),
        ]);
        let endpoints = EndpointResolver::with(&table, Hand::default());
        assert_eq!(
            endpoints.endpoint("mixed.example.org", Some(1)).await,
            Some("192.0.2.9:1".parse().unwrap())
        );
        assert_eq!(
            endpoints.endpoint("six.example.org", Some(1)).await,
            Some("[2001:db8::1]:1".parse().unwrap())
        );
    }

    /// 1854–1865: a name the resolver does not answer is null and is not
    /// remembered, so the next read asks again — the pin asks again too.
    #[tokio::test]
    async fn a_name_that_does_not_resolve_is_not_remembered() {
        let table = Recording::new(&[]);
        let endpoints = EndpointResolver::with(&table, Hand::default());
        assert_eq!(
            endpoints.endpoint("nowhere.example.org", Some(1)).await,
            None
        );
        assert_eq!(
            endpoints.endpoint("nowhere.example.org", Some(1)).await,
            None
        );
        assert_eq!(table.asked().len(), 2);
    }

    /// ExpiringCacheOS.cs 296–323: the read rewrites the entry's expiry, so a
    /// name read inside every window is asked once however long the login runs,
    /// and one millisecond past the window it is asked again.
    #[tokio::test]
    async fn a_read_inside_the_window_slides_the_entry() {
        let table = Recording::new(&[("sim.example.org", &[ipv4(7)])]);
        let hand = Hand::default();
        let endpoints = EndpointResolver::with(&table, &hand);
        for _ in 0..5 {
            assert!(
                endpoints
                    .endpoint("sim.example.org", Some(1))
                    .await
                    .is_some()
            );
            hand.advance(CACHE_MS - 1);
        }
        assert_eq!(table.asked().len(), 1);
        hand.advance(1);
        assert!(
            endpoints
                .endpoint("sim.example.org", Some(1))
                .await
                .is_some()
        );
        assert_eq!(table.asked().len(), 2, "the entry reached its age");
    }

    /// `login.endpoint-dns`: a lookup past the wait answers the pin's null and
    /// reports the refusal. The bound itself is pinned as the reply cap's test
    /// pins its own, so a bound moved in code cannot stay green while drifting
    /// from `docs/limits/login.endpoint-dns.md`'s row.
    #[tokio::test]
    async fn a_lookup_past_the_wait_answers_null_and_reports() {
        let _serial = COUNTER_SERIAL.lock().await;
        let hand = Hand::default();
        let endpoints = EndpointResolver::with(Slow, &hand);
        let before = count(ferroan_diag::LOGIN_ENDPOINT_DNS, "refuse");
        assert_eq!(endpoints.endpoint("slow.example.org", Some(1)).await, None);
        assert_eq!(
            count(ferroan_diag::LOGIN_ENDPOINT_DNS, "refuse"),
            before + 1
        );
        assert_eq!(DNS_WAIT, Duration::from_secs(2));
    }

    /// `login.endpoint-host-bytes`: a name past the remembered length answers
    /// null, reports the refusal and asks nothing.
    #[tokio::test]
    async fn a_name_past_the_bound_answers_null_and_reports() {
        let _serial = COUNTER_SERIAL.lock().await;
        let table = Recording::new(&[]);
        let endpoints = EndpointResolver::with(&table, Hand::default());
        let long = "l".repeat(HOST_BYTES + 1);
        let before = count(ferroan_diag::LOGIN_ENDPOINT_HOST_BYTES, "refuse");
        assert_eq!(endpoints.endpoint(&long, Some(1)).await, None);
        assert_eq!(
            count(ferroan_diag::LOGIN_ENDPOINT_HOST_BYTES, "refuse"),
            before + 1
        );
        assert!(table.asked().is_empty());
        assert_eq!(HOST_BYTES, 253);
    }

    /// `login.endpoint-cache-entries`: past the cap the soonest entry is
    /// dropped and the drop is reported, and the name dropped is the one the
    /// next read asks for again. Every entry is written at one instant, so the
    /// soonest is the first name the resolver answered.
    #[tokio::test]
    async fn past_the_cap_the_soonest_entry_is_dropped_and_reported() {
        let _serial = COUNTER_SERIAL.lock().await;
        let names: Vec<String> = (0..=CACHE_CAP)
            .map(|index| format!("region-{index:05}.example.org"))
            .collect();
        let one_address = [ipv4(1)];
        let answers: Vec<(&str, &[IpAddr])> = names
            .iter()
            .map(|name| (name.as_str(), one_address.as_slice()))
            .collect();
        let table = Recording::new(&answers);
        let endpoints = EndpointResolver::with(&table, Hand::default());
        let before = count(ferroan_diag::LOGIN_ENDPOINT_CACHE_ENTRIES, "drop");
        for name in &names {
            assert!(endpoints.endpoint(name, Some(1)).await.is_some());
        }
        assert_eq!(
            count(ferroan_diag::LOGIN_ENDPOINT_CACHE_ENTRIES, "drop"),
            before + 1,
            "one entry past the cap dropped one"
        );
        assert_eq!(table.asked().len(), names.len());
        // The first name is the entry dropped, so reading it again asks.
        let first = names.first().map(String::as_str).unwrap_or_default();
        assert!(endpoints.endpoint(first, Some(1)).await.is_some());
        assert_eq!(
            table.asked().len(),
            names.len() + 1,
            "the dropped name came from the resolver again"
        );
    }

    /// The two documented lifetimes: an entry lasts 300 seconds and the cap is
    /// 4096 entries, the numbers `docs/limits/login.endpoint-cache-entries.md`
    /// names.
    #[test]
    fn the_documented_lifetimes_are_the_ones_the_code_holds() {
        assert_eq!(CACHE_MS, 300_000);
        assert_eq!(CACHE_CAP, 4096);
    }

    /// The pin's recorded answers for `Util.getEndPoint(string, int)`, which
    /// `cargo xtask login endpoint generate` writes from the clean Pin10 clone
    /// and `cargo xtask login endpoint verify` re-derives byte for byte. Every
    /// expectation the conformance test below takes comes from this file and
    /// nowhere else: the host, the port, what the runtime's parse made of it,
    /// the address list the pin's resolver arm saw and in the pin's own order,
    /// and the endpoint `getEndPoint` answered. The shape is `launch.rs`'s
    /// `osd_numbers`, and the file's own manifest names the two rows that are
    /// not reproducible on every host.
    fn recorded_endpoints() -> serde_json::Value {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/login/endpoint/endpoint.json");
        let text = std::fs::read_to_string(&path)
            .expect("the recording cargo xtask login endpoint generate writes");
        serde_json::from_str(&text).expect("endpoint.json is JSON")
    }

    /// The production resolver against those answers, row by row.
    ///
    /// Three things are read off the recording and off nothing else. Whether
    /// the pin reached its resolver arm — `try_parse` false and the blank guard
    /// not taken — decides whether this side may ask the resolver at all, and
    /// the ask is what witnesses the turn-away: a row the runtime read as an
    /// address is the row D206 keeps at Rust's stricter parse, and asking the
    /// resolver for it is how `010.1.1.1` would become `8.1.1.1` here. Whether
    /// Rust's own parse refuses the text decides which side of that decision
    /// the row falls on, and a refusing row answers null whatever the pin
    /// answered. And the address list the pin's resolver saw decides the
    /// answer, in the pin's own order, so the IPv4 preference at 1870–1876 is
    /// exercised by a recorded list whose IPv6 stands first rather than by a
    /// table this side wrote.
    #[tokio::test]
    async fn the_production_lookup_answers_the_pins_recorded_endpoints() {
        let recording = recorded_endpoints();
        assert_eq!(
            recording["revision"].as_str(),
            Some("7dbaf74dd6d4c520d31875b7e37a31fade29323a"),
            "the recording is of the pin docs/REFERENCES.md names"
        );
        assert_eq!(recording["kind"].as_str(), Some("endpoint"));
        let cases = recording["cases"].as_array().expect("the recorded cases");
        assert!(!cases.is_empty(), "the recording carries rows");

        // The rows the review's FIX 2 names, so a recording that lost one of
        // them cannot leave the loop below answering for what is left.
        let hosts: Vec<&str> = cases
            .iter()
            .filter_map(|case| case["host"].as_str())
            .collect();
        for host in [
            "0.0.0.0",
            "::",
            "010.1.1.1",
            "10",
            "0x7f.0.0.1",
            "[::1]",
            "fe80::1%nosuchif0",
            "192.0.2.20",
            "localhost",
            "nowhere.invalid",
        ] {
            assert!(
                hosts.contains(&host),
                "the recording carries no row for {host}"
            );
        }
        // Both arms the loop compares are exercised: a row the pin answered
        // with an endpoint, so the equality is not null against null
        // everywhere, and a row the runtime read as an address Rust refuses, so
        // the divergence is not vacuous.
        assert!(
            cases.iter().any(|case| case["endpoint"].as_str().is_some()),
            "the recording carries a row the pin answered"
        );
        assert!(
            cases.iter().any(|case| {
                case["try_parse"].as_bool().unwrap_or(false)
                    && case["host"]
                        .as_str()
                        .is_some_and(|host| host.parse::<IpAddr>().is_err())
            }),
            "the recording carries a row D206 keeps at Rust's parse"
        );

        for case in cases {
            let id = case["id"].as_str().expect("the row's id");
            let host = case["host"].as_str().expect("the row's host");
            let port = i32::try_from(case["port"].as_i64().expect("the row's port"))
                .expect("the row's port fits the port the pin was asked with");
            let blank = case["blank"].as_bool().expect("the row's blank guard");
            let runtime_read = case["try_parse"]
                .as_bool()
                .expect("the row's runtime parse");

            // The list the pin's resolver arm saw, in the pin's own order. A
            // row the pin never asked of it is seeded with no entry at all, so
            // the fallback below is what the stub answers and a row that
            // slipped through to the resolver reddens on the answer and not
            // only on the ask count. Seeding every row would instead hold an
            // empty list for these, an empty list is the miss the pin answers,
            // and the fallback would never be consulted.
            let addresses: Vec<IpAddr> = case["address_list"]
                .as_array()
                .map(|list| {
                    list.iter()
                        .map(|text| text.as_str().expect("a recorded address"))
                        .map(|text| text.parse().expect("the recording's own addresses"))
                        .collect()
                })
                .unwrap_or_default();
            let pin_resolved = !blank && !runtime_read;
            let mut table = if pin_resolved {
                Recording::new(&[(host, addresses.as_slice())])
            } else {
                Recording::new(&[])
            };
            if !pin_resolved {
                // A wrong address, so a lookup this side must not make leaves
                // an answer that is wrong as well as an ask that should not be.
                table.answering_every(&[ipv4(254)]);
            }
            let endpoints = EndpointResolver::with(&table, Hand::default());
            let answer = endpoints.endpoint(host, Some(port)).await;

            let divergent = runtime_read && host.parse::<IpAddr>().is_err();
            let want = if divergent {
                None
            } else {
                case["endpoint"].as_str().map(str::to_string)
            };
            assert_eq!(
                answer.map(|address| address.to_string()),
                want,
                "{id}: the answer for {host}"
            );
            assert_eq!(
                table.asked().len(),
                usize::from(pin_resolved),
                "{id}: the resolver's asks for {host}"
            );
        }
    }
}
