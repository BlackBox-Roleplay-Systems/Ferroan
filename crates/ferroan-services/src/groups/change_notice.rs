// Copyright (c) Contributors, http://opensimulator.org/
// See CONTRIBUTORS.TXT for a full list of copyright holders.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//     * Redistributions of source code must retain the above copyright
//       notice, this list of conditions and the following disclaimer.
//     * Redistributions in binary form must reproduce the above copyright
//       notice, this list of conditions and the following disclaimer in the
//       documentation and/or other materials provided with the distribution.
//     * Neither the name of the OpenSimulator Project nor the
//       names of its contributors may be used to endorse or promote products
//       derived from this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE DEVELOPERS ``AS IS'' AND ANY
// EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
// WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE CONTRIBUTORS BE LIABLE FOR ANY
// DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
// (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
// LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
// ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
// SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Copyright (c) 2026 Ferroan contributors
//
// Ported to Rust for Ferroan from
//   Addons/OpenSim.Addons.Groups/GroupsChangeNotice.cs (the whole file, 287)
//   Addons/OpenSim.Addons.Groups/Remote/GroupsSecretKey.cs (the key header at
//     44, the constant-time Matches at 47-52 and the AddAuthorization at
//     82-86 that puts it on the wire)
//   Source/OpenSim.Framework/WebUtil.cs (MakeRequest 1227-1315 and
//     MakePostRequest 1321, the wire production_poster mirrors)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The wire encoding this file's `url_encode`/`url_decode` mirror is
// `System.Net.WebUtility`'s on runtime 10.0.15, probed per character by
// `tools/webutil-oracle`, which is committed and refuses any runtime but that
// one; its recording is `fixtures/webutil-encoding/encoding.json`, which the
// encoder tests re-drive every case through, and `docs/found/Q33f.md` records
// where the encoding differs from the `System.Web.HttpUtility` one
// `crates/ferroan-http/src/query.rs` ports.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! "These groups and avatars changed": what Robust's groups service tells the
//! region servers after a change, so each forgets what its groups caches hold
//! about them at once instead of keeping it until the cache's 30 s are up
//! (`GroupsChangeNotice.cs` 40-47). A POST of `GroupIDs=uuid,uuid&AgentIDs=id,id`
//! to [`PATH`], each value URL-encoded, the avatars as the groups service names
//! them: a UUID, or a hypergrid visitor's universal identifier, carrying the
//! groups key. Both sides take part only when `[Groups] SecretKey` is set;
//! without it the caches expire as before.
//!
//! The Robust half is wired: [`GroupsHttp`](super::http::GroupsHttp) answers
//! the key gate (`GroupsServiceRobustConnector.cs` 143-149) and its handler
//! tells [`GroupsChangeNotifier`] of each change to a group (173-179), and
//! [`crate::groups::open`]'s factory builds the notifier when a key is set
//! (84-111). The region half is ported here and not mounted: the pin mounts
//! the receiver from `GroupsServiceRemoteConnectorModule.cs` 135-136 onto
//! caches the region's own remote connector makes
//! (`RemoteConnectorCacheWrapper.cs` 142), and the Ferroan region's
//! `GroupsClient` (`crates/ferroan-region/src/groups.rs`) reads through with
//! no cache to forget — the cache wrapper and the region's `Listen` are
//! P5.31b (Q770), whose row names both. [`register_cache`], [`forget`] and
//! [`GroupsChangedHandler::handle`] are the ported halves Q770 mounts; the
//! unit tests below carry a test participant the way the pin's own tests
//! carry `CachedRegion`.
//!
//! Two seams are the pin's own: the notifier's constructor takes the server
//! list, the post and the gather window as parameters (`GroupsChangeNotice.cs`
//! 207-215, "replaced in tests"), so the oracle records the pinned notifier
//! through the same seams and the Rust tests drive it through them.

use std::collections::HashSet;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use uuid::Uuid;

use super::model::omv_uuid_parsed;

/// The path a notice is posted to (`GroupsChangeNotice.cs` 52).
pub const PATH: &str = "/groups-changed";

/// The header the key travels in (`GroupsSecretKey.cs` 45).
pub const KEY_HEADER: &str = "X-OpenSim-Groups-Key";

/// The gather window (`GroupsChangeNotice.cs` 194).
pub const GATHER: Duration = Duration::from_millis(250);

/// One notice post's deadline (`GroupsChangeNotice.cs` 195,
/// `PostTimeoutSeconds`).
pub const POST_TIMEOUT: Duration = Duration::from_secs(5);

/// `groups.notice-reply-bytes`: the most of a region's reply the notifier
/// reads. The pin compares the whole reply text against `"OK"`
/// (`GroupsChangeNotice.cs` 279-284) and reads it without a cap
/// (`WebUtil.cs` 1280-1286); a reply past this bound is not `"OK"`, so
/// answering `false` on it changes no answer the pin gives, and the read is
/// bounded before the copy (`docs/LIMITS.md`).
pub const NOTICE_REPLY_BYTES: usize = 4096;

/// `groups.gather-pending`: the most distinct groups and the most distinct
/// avatars one gather window accumulates. The pin's `Changed` adds to its
/// pending sets without a cap (`GroupsChangeNotice.cs` 223-232 over the
/// unbounded dictionaries at 201-202), and the window is fed once per
/// authenticated `POST /groups` tell-branch call (`http.rs`'s `tell_of_change`),
/// so the count a 250 ms window holds is otherwise unbounded and both dedupe
/// checks scan it linearly. Ferroan bounds the count: a change past it is
/// dropped and reported, and an avatar's bytes stay bounded by
/// `groups.request-bytes`, so neither the memory nor the scan grows with the
/// request rate (`docs/LIMITS.md`).
const GATHER_MAX_PENDING: usize = 4096;

/// The content type every reply this file's handler answers carries:
/// `BaseRequestHandler.cs` 36-39 answers `application/xml` and the server sets
/// it before `Handle` runs, so the 403 keeps it as the 200 does
/// (`GroupsServiceRobustConnector.cs` 143-149's sibling at
/// `GroupsChangeNotice.cs` 153-163).
const CONTENT_TYPE: &str = "application/xml";

/// A boxed future the seams return.
type Boxed<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// The region servers' URIs, each once (`GroupsChangeNotice.cs` 218-221 is
/// the grid-service-backed one the factory builds). An `Err` message is what
/// the pin's caught exception contributes to its warning at 258-261.
pub type ServerLister = Arc<dyn Fn() -> Boxed<Result<Vec<String>, String>> + Send + Sync>;

/// One notice post: the server's URL with [`PATH`] appended, the body
/// [`body`]'s output, and the key. `Ok(false)` is the pin's `Post` answering
/// a reply that is not `"OK"` (283-284); `Err` is the exception its caller
/// catches per server (271-275).
pub type Poster = Arc<dyn Fn(String, String, String) -> Boxed<Result<bool, String>> + Send + Sync>;

/// Whether `given` is the key, compared in constant time
/// (`GroupsSecretKey.cs` 44-52): false when the expected key is null or empty
/// or the header is absent, and otherwise a constant-time compare of the two
/// UTF-8 byte sequences.
pub fn key_matches(expected: &str, given: Option<&str>) -> bool {
    if expected.is_empty() {
        return false;
    }
    match given {
        Some(given) => fixed_time_eq(expected.as_bytes(), given.as_bytes()),
        None => false,
    }
}

/// The byte compare `CryptographicOperations.FixedTimeEquals` answers: false
/// on a length difference, and otherwise every byte compared with no early
/// exit. The lengths are not secret; the contents are.
fn fixed_time_eq(expected: &[u8], given: &[u8]) -> bool {
    if expected.len() != given.len() {
        return false;
    }
    let mut diff = 0u8;
    for (a, b) in expected.iter().zip(given.iter()) {
        diff |= a ^ b;
    }
    diff == 0
}

/// `IGroupsChangeNotifier` (`GroupsChangeNotice.cs` 179-183): told of each
/// group a request changes, to tell the region servers.
pub trait ChangeNotifier: Send + Sync {
    /// The group changed; `agent_id`, when given, is the avatar whose own
    /// groups changed with it.
    fn changed(&self, group_id: Uuid, agent_id: Option<&str>);
}

/// The body of a notice naming groups and avatars
/// (`GroupsChangeNotice.cs` 107-115): `GroupIDs=` then the CSV encoded, and
/// `&AgentIDs=` then the non-empty avatars' CSV encoded, in the order given.
/// The CSV joins with `,` before the whole text is encoded, so a comma
/// inside a name travels as `%2C` and does not break the field. The reader
/// decodes the field before splitting it (the pin's `Values` does the same
/// at 124), so once decoded that comma is a separator like any other: a
/// name carrying one does not stay one value.
pub fn body(groups: &[Uuid], agents: &[String]) -> String {
    let ids: Vec<String> = groups.iter().map(|g| g.to_string()).collect();
    let mut out = format!("GroupIDs={}", url_encode(&ids.join(",")));
    let who: Vec<&str> = agents
        .iter()
        .map(String::as_str)
        .filter(|a| !a.is_empty())
        .collect();
    if !who.is_empty() {
        out.push_str("&AgentIDs=");
        out.push_str(&url_encode(&who.join(",")));
    }
    out
}

/// The groups a notice names; malformed ids are left out
/// (`GroupsChangeNotice.cs` 130-132): every value parses with
/// `UUID.TryParse`'s acceptance and the zero one does not survive.
pub fn groups_of(body: &str) -> Vec<Uuid> {
    values(body, "GroupIDs")
        .iter()
        .filter_map(|id| omv_uuid_parsed(id))
        .filter(|id| !id.is_nil())
        .collect()
}

/// The avatars a notice names (`GroupsChangeNotice.cs` 134-135), in the order
/// the notice wrote them, each trimmed.
pub fn agents_of(body: &str) -> Vec<String> {
    values(body, "AgentIDs")
}

/// `Values` (`GroupsChangeNotice.cs` 117-128): the `name` field's values of a
/// form body. The body splits on `&`; a part with no `=`, or whose text before
/// its first `=` is not `name` exactly, is skipped; the value is decoded with
/// `WebUtility`'s rules, split on `,`, and each piece trimmed, the empty ones
/// left out.
fn values(body: &str, name: &str) -> Vec<String> {
    let mut out = Vec::new();
    for part in body.split('&') {
        let Some(eq) = part.find('=') else { continue };
        // The pin compares the raw text before the first `=` ordinally, so an
        // encoded name matches nothing.
        if &part[..eq] != name {
            continue;
        }
        for value in url_decode(&part[eq + 1..]).split(',') {
            // `string.Trim` counts the 26 `White_Space` code points, the same
            // set Rust's `char::is_whitespace` does (Q33e's record measured
            // both on runtime 10.0.15).
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                out.push(trimmed.to_string());
            }
        }
    }
    out
}

/// `WebUtility.UrlEncode` on runtime 10.0.15, probed per character: the safe
/// set is `!()*-.` beside the alphanumerics, a space becomes `+`, and every
/// other UTF-8 byte becomes `%XX` in upper-case hex. This is **not** the
/// `System.Web.HttpUtility` encoding `ferroan-http`'s query builder uses —
/// that one writes lower-case hex — so the notice's own encoder lives here;
/// `tools/webutil-oracle` records the table in
/// `fixtures/webutil-encoding/encoding.json`, which the encoder test
/// re-drives every case through, and `docs/found/Q33f.md` carries the
/// readings.
fn url_encode(text: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(text.len());
    for &byte in text.as_bytes() {
        if is_url_safe(byte) {
            out.push(byte as char);
        } else if byte == b' ' {
            out.push('+');
        } else {
            out.push('%');
            out.push(HEX[(byte >> 4) as usize] as char);
            out.push(HEX[(byte & 0x0f) as usize] as char);
        }
    }
    out
}

fn is_url_safe(byte: u8) -> bool {
    matches!(
        byte,
        b'!' | b'(' | b')' | b'*' | b'-' | b'.' | b'0'..=b'9' | b'A'..=b'Z' | b'_' | b'a'..=b'z'
    )
}

/// `WebUtility.UrlDecode` on runtime 10.0.15, probed: `+` is a space, `%XX`
/// decodes with either hex case, a `%` that does not introduce two hex digits
/// stays a literal `%` and the scan continues after it (so `%%41` answers
/// `%A`), and the decoded bytes answer UTF-8 with U+FFFD for every invalid
/// sequence (`%C3` alone answers the replacement character).
fn url_decode(text: &str) -> String {
    let mut bytes: Vec<u8> = Vec::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '+' => bytes.push(b' '),
            '%' => {
                // The two digits are consumed only when both are hex: an
                // escape that is not stays a literal `%` and the scan
                // continues after it, so `%%41` answers `%A` and `%2`
                // answers `%2` (the probe's two shapes). The probe reads
                // the next two characters without consuming them; a
                // `Peekable` peek taken twice answers the same character,
                // so the clone is what makes the second digit the second.
                let mut probe = chars.clone();
                let (d1, d2) = (probe.next(), probe.next());
                if let (Some(a), Some(b)) = (d1, d2)
                    && a.is_ascii_hexdigit()
                    && b.is_ascii_hexdigit()
                {
                    chars.next();
                    chars.next();
                    bytes.push((hex_value(a as u8) << 4) | hex_value(b as u8));
                } else {
                    bytes.push(b'%');
                }
            }
            other => {
                let mut buf = [0u8; 4];
                bytes.extend_from_slice(other.encode_utf8(&mut buf).as_bytes());
            }
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn hex_value(byte: u8) -> u8 {
    match byte {
        b'0'..=b'9' => byte - b'0',
        b'a'..=b'f' => byte - b'a' + 10,
        _ => byte - b'A' + 10,
    }
}

/// A groups cache of the process takes part in [`forget`]
/// (`RemoteConnectorCacheWrapper.cs` 127-138's `ForgetGroup`/`ForgetAgent`).
/// The Ferroan region's client reads through with no cache today; Q770
/// (P5.31b) ports the wrapper and mounts the receiver that calls this.
pub trait GroupsCache: Send + Sync {
    /// Forget what is cached about a group.
    fn forget_group(&self, group: Uuid);
    /// Forget what is cached about an avatar.
    fn forget_agent(&self, agent: &str);
}

/// Every groups cache of this process takes part (`GroupsChangeNotice.cs`
/// 54-65): the dead entries are dropped as this one is added, the pin does it
/// the same way in `Register`.
fn caches() -> &'static Mutex<Vec<Weak<dyn GroupsCache + Send + Sync>>> {
    static CACHES: OnceLock<Mutex<Vec<Weak<dyn GroupsCache + Send + Sync>>>> = OnceLock::new();
    CACHES.get_or_init(|| Mutex::new(Vec::new()))
}

/// Every groups cache of this process takes part (called by each cache as it
/// is made, `GroupsChangeNotice.cs` 57-65).
pub fn register_cache(cache: Arc<dyn GroupsCache + Send + Sync>) {
    let mut caches = caches().lock().unwrap_or_else(|e| e.into_inner());
    caches.retain(|w| w.strong_count() > 0);
    caches.push(Arc::downgrade(&cache));
}

/// Every groups cache of this process forgets the groups; how many caches did
/// (`GroupsChangeNotice.cs` 67-69).
pub fn forget_groups(groups: &[Uuid]) -> usize {
    forget(groups, &[])
}

/// Every groups cache of this process forgets the groups and the avatars; how
/// many caches did (`GroupsChangeNotice.cs` 70-89). The live caches are
/// snapshotted first, each forgets every group and then every avatar, and the
/// dead entries stay until the next [`register_cache`] prunes them, as the
/// pin's does.
pub fn forget(groups: &[Uuid], agents: &[String]) -> usize {
    let live: Vec<Arc<dyn GroupsCache + Send + Sync>> = {
        let caches = caches().lock().unwrap_or_else(|e| e.into_inner());
        caches.iter().filter_map(Weak::upgrade).collect()
    };
    for cache in &live {
        for group in groups {
            cache.forget_group(*group);
        }
        for agent in agents {
            cache.forget_agent(agent);
        }
    }
    live.len()
}

/// Whether a process has taken the notices (`GroupsChangeNotice.cs` 55 and
/// 95-104's `s_listening`). The pin's `Listen` takes the region's HTTP server
/// and adds the handler to it; the Ferroan mount (Q770) adds the route and
/// calls [`listen`], which keeps the pin's once-per-process shape and its log
/// line.
pub fn listen(key: &str) -> bool {
    static LISTENING: AtomicBool = AtomicBool::new(false);
    if key.is_empty() {
        return false;
    }
    if LISTENING.swap(true, Ordering::SeqCst) {
        return true;
    }
    tracing::info!("[Groups]: taking Robust's notices of group changes at {PATH}");
    true
}

/// What the receiver answers: the status, the content type and the body bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoticeReply {
    pub status: u16,
    pub content_type: &'static str,
    pub body: Vec<u8>,
}

/// A region server's end of the notice (`GroupsChangedHandler`,
/// `GroupsChangeNotice.cs` 138-176). Q770 mounts it as the region's
/// `POST /groups-changed` route; the handler itself is the pin's
/// `ProcessRequest` with the request's pieces passed in: the key header's
/// value, and the body — the caller reads and bounds it, as the pin's mount
/// bounds the stream read.
pub struct GroupsChangedHandler {
    key: String,
    /// The pin's `m_lastRefusalLog` (144): `Environment.TickCount64`'s
    /// milliseconds, initialised one window past the first refusal so the
    /// first refusal always logs.
    last_refusal: AtomicI64,
}

impl GroupsChangedHandler {
    pub fn new(key: &str) -> Self {
        Self {
            key: key.to_string(),
            last_refusal: AtomicI64::new(-60_001),
        }
    }

    /// `ProcessRequest` (151-175): the key gate first, then the parse, the
    /// forget and the `OK`.
    pub fn handle(&self, key_header: Option<&str>, body: &str) -> NoticeReply {
        if self.key.is_empty() || !key_matches(&self.key, key_header) {
            self.log_refusal();
            return NoticeReply {
                status: 403,
                content_type: CONTENT_TYPE,
                body: Vec::new(),
            };
        }
        let groups = groups_of(body);
        let agents = agents_of(body);
        let caches = forget(&groups, &agents);
        tracing::debug!(
            "[Groups]: {} group(s) and {} avatar(s) changed; {} cache(s) forgot them",
            groups.len(),
            agents.len(),
            caches
        );
        NoticeReply {
            status: 200,
            content_type: CONTENT_TYPE,
            body: b"OK".to_vec(),
        }
    }

    /// The refusal warning, at most once a minute (155-160): the pin logs the
    /// remote endpoint with it, and the Ferroan robust router does not carry
    /// connect info, so the line names neither (`docs/found/Q33f.md`).
    fn log_refusal(&self) {
        let now = monotonic_millis();
        let last = self.last_refusal.load(Ordering::Acquire);
        if now - last > 60_000
            && self
                .last_refusal
                .compare_exchange(last, now, Ordering::AcqRel, Ordering::Acquire)
                == Ok(last)
        {
            tracing::warn!(
                "[Groups]: refused a notice of group changes: it did not carry the groups SecretKey"
            );
        }
    }
}

/// The milliseconds the pin's `Environment.TickCount64` counts: since the
/// process started, never negative in a run.
fn monotonic_millis() -> i64 {
    static START: OnceLock<Instant> = OnceLock::new();
    let start = START.get_or_init(Instant::now);
    start.elapsed().as_millis().min(i64::MAX as u128) as i64
}

/// `GroupsChangeNotifier` (`GroupsChangeNotice.cs` 185-287): gathers the
/// groups changed over a short while ([`GATHER`]), then posts them once to
/// every region server online (each server once, however many regions it
/// runs), all at once, each with a short timeout. Nothing waits for it and
/// nothing is sent again: a region that misses a notice keeps its answers
/// until its cache's 30 s are up.
///
/// The gather is one task per window, never one per call: [`Self::changed`]
/// schedules it only when no window is open (230-231), so at most one runs at
/// a time and each ends after its posts, the pin's `Task.Run(SendSoon)` shape
/// (231) on the tokio runtime the Robust server already runs.
pub struct GroupsChangeNotifier {
    inner: Arc<Inner>,
    disposed: AtomicBool,
}

struct Inner {
    servers: ServerLister,
    key: String,
    post: Poster,
    gather: Duration,
    pending: Mutex<Pending>,
    scheduled: AtomicBool,
}

/// The pending groups and avatars (198-202). The pin's dictionaries are
/// unordered and its own tests sort both sides (its 170); both vectors keep
/// first-seen order so a run's body is reproducible, a difference only in an
/// order the pin does not guarantee.
#[derive(Default)]
struct Pending {
    groups: Vec<Uuid>,
    /// `(ASCII-folded text, first text seen)` pairs in first-seen order —
    /// the folded key is `StringComparer.OrdinalIgnoreCase`'s place (202),
    /// and a repeat of a seen key keeps the first text, as `TryAdd` does.
    /// A window's avatars are few, so the dedupe scans: one field cannot
    /// drift out of step with the drain the way a second set could.
    agents: Vec<(String, String)>,
}

impl GroupsChangeNotifier {
    /// The constructor (207-215): the region servers' URIs, the key, the post
    /// (replaced in tests) and the gather window (the default when `None`).
    pub fn new(
        servers: ServerLister,
        key: &str,
        post: Option<Poster>,
        gather: Option<Duration>,
    ) -> Arc<Self> {
        let default_post: Poster =
            Arc::new(|_url, _body, _key| Box::pin(std::future::ready(Ok(false))));
        Arc::new(Self {
            inner: Arc::new(Inner {
                servers,
                key: key.to_string(),
                post: post.unwrap_or(default_post),
                gather: gather.unwrap_or(GATHER),
                pending: Mutex::new(Pending::default()),
                scheduled: AtomicBool::new(false),
            }),
            disposed: AtomicBool::new(false),
        })
    }

    /// The post `Post` (279-284) ports: the notice to `url` with the key
    /// header, the form content type and a five-second deadline, and `true`
    /// when the reply is `OK`. A non-success status or a transport failure is
    /// the `EnsureSuccessStatusCode` throw the pin's caller catches per
    /// server; a reply past [`NOTICE_REPLY_BYTES`] is not `OK`, so it answers
    /// `false` with the bound reported.
    pub fn production_poster() -> Poster {
        Arc::new(|url, body, key| {
            Box::pin(async move {
                let client = reqwest::Client::builder()
                    .timeout(POST_TIMEOUT)
                    .build()
                    .map_err(|error| error.to_string())?;
                let response = client
                    .post(&url)
                    .header(KEY_HEADER, &key)
                    .header(reqwest::header::CONNECTION, "close")
                    .header(
                        reqwest::header::CONTENT_TYPE,
                        "application/x-www-form-urlencoded",
                    )
                    .body(body.into_bytes())
                    .send()
                    .await
                    .map_err(|error| error.to_string())?;
                if !response.status().is_success() {
                    return Err(format!("HTTP {}", response.status().as_u16()));
                }
                // Bounded read: the pin reads the whole reply, and a reply
                // past [`NOTICE_REPLY_BYTES`] is not `OK`, so the crossing
                // itself is the refusal. The allowance is tested against the
                // chunk's length before the chunk is copied, so the
                // accumulator never passes the bound however the peer splits
                // the body, and the refusal reports the length that crossed.
                let mut bytes = Vec::new();
                let mut stream = response;
                while let Some(chunk) = stream.chunk().await.map_err(|error| error.to_string())? {
                    let crossed = bytes.len().saturating_add(chunk.len());
                    if crossed > NOTICE_REPLY_BYTES {
                        ferroan_diag::refuse(
                            ferroan_diag::GROUPS_NOTICE_REPLY_BYTES,
                            ferroan_diag::Kind::Hard,
                            NOTICE_REPLY_BYTES as u64,
                            crossed as u64,
                            "groups",
                        );
                        return Ok(false);
                    }
                    bytes.extend_from_slice(&chunk);
                }
                Ok(String::from_utf8_lossy(&bytes) == "OK")
            })
        })
    }

    /// `Dispose` (286): what follows a disposal tells nothing (225).
    pub fn dispose(self: &Arc<Self>) {
        self.disposed.store(true, Ordering::SeqCst);
    }

    /// `Changed` (223-232): remember the group, and the avatar when given,
    /// and open a gather window when none is open. A window holds at most
    /// GATHER_MAX_PENDING distinct groups and that many distinct avatars; a
    /// change past either is dropped and reported through
    /// `groups.gather-pending`, not refused to the caller — the notice is
    /// fire-and-forget and the request has already answered.
    pub fn changed(&self, group_id: Uuid, agent_id: Option<&str>) {
        if self.disposed.load(Ordering::SeqCst) || group_id.is_nil() {
            return;
        }
        {
            let mut pending = self.inner.pending.lock().unwrap_or_else(|e| e.into_inner());
            if !pending.groups.contains(&group_id) {
                if pending.groups.len() < GATHER_MAX_PENDING {
                    pending.groups.push(group_id);
                } else {
                    ferroan_diag::drop_bound(
                        ferroan_diag::GROUPS_GATHER_PENDING,
                        ferroan_diag::Kind::Hard,
                        GATHER_MAX_PENDING as u64,
                        GATHER_MAX_PENDING as u64 + 1,
                        "groups",
                    );
                }
            }
            if let Some(agent) = agent_id.filter(|a| !a.is_empty()) {
                let key = agent.to_ascii_lowercase();
                if !pending.agents.iter().any(|(seen, _)| *seen == key) {
                    if pending.agents.len() < GATHER_MAX_PENDING {
                        pending.agents.push((key, agent.to_string()));
                    } else {
                        ferroan_diag::drop_bound(
                            ferroan_diag::GROUPS_GATHER_PENDING,
                            ferroan_diag::Kind::Hard,
                            GATHER_MAX_PENDING as u64,
                            GATHER_MAX_PENDING as u64 + 1,
                            "groups",
                        );
                    }
                }
            }
        }
        if !self.inner.scheduled.swap(true, Ordering::SeqCst) {
            let inner = self.inner.clone();
            // `Task.Run(SendSoon)` (231). The handler that calls this runs on
            // the Robust server's runtime; a caller outside one is a test
            // mistake, and the spawn says so rather than dropping the notice.
            tokio::spawn(async move { send_soon(inner).await });
        }
    }
}

impl ChangeNotifier for GroupsChangeNotifier {
    fn changed(&self, group_id: Uuid, agent_id: Option<&str>) {
        GroupsChangeNotifier::changed(self, group_id, agent_id)
    }
}

/// `SendSoon` (234-277): wait the window, drain what gathered, list the
/// servers, and post the body once to each, all at once. A listing failure
/// warns and sends nothing; a post's failure logs per server and stops
/// nothing.
async fn send_soon(inner: Arc<Inner>) {
    tokio::time::sleep(inner.gather).await;
    inner.scheduled.store(false, Ordering::SeqCst);

    let (groups, agents) = {
        let mut pending = inner.pending.lock().unwrap_or_else(|e| e.into_inner());
        let groups = std::mem::take(&mut pending.groups);
        let agents: Vec<String> = std::mem::take(&mut pending.agents)
            .into_iter()
            .map(|(_, text)| text)
            .collect();
        (groups, agents)
    };
    if groups.is_empty() {
        return;
    }

    let listed = (inner.servers)().await;
    let servers: Vec<String> = match listed {
        Ok(servers) => {
            let mut seen = HashSet::new();
            let mut out = Vec::new();
            for server in servers {
                // `TrimEnd('/')` then `Distinct(StringComparer.OrdinalIgnoreCase)`
                // (253-256); the fold is the crate's one rule for a
                // case-insensitive key (`service.rs`'s `id_key`, whose
                // measurement Q33d's record carries).
                let trimmed = server.trim_end_matches('/');
                if seen.insert(trimmed.to_ascii_lowercase()) {
                    out.push(trimmed.to_string());
                }
            }
            out
        }
        Err(error) => {
            tracing::warn!(
                "[Groups]: could not list the region servers to tell of group changes: {error}"
            );
            return;
        }
    };

    let body = body(&groups, &agents);
    futures_util::future::join_all(servers.iter().map(|server| {
        let inner = inner.clone();
        let server = server.clone();
        let body = body.clone();
        async move {
            let url = format!("{server}{PATH}");
            let post = (inner.post)(url.clone(), body.clone(), inner.key.clone()).await;
            match post {
                Ok(true) => {}
                Ok(false) => {
                    tracing::debug!("[Groups]: {server} did not take the notice of group changes")
                }
                Err(error) => {
                    tracing::debug!("[Groups]: could not tell {server} of group changes: {error}")
                }
            }
        }
    }))
    .await;
}

/// `ChangesAGroup` (`GroupsServiceRobustConnector.cs` 192-194): the methods
/// that change what a region caches about a group. Invitations are not
/// cached, so `INVITE` is not among them.
pub fn changes_a_group(method: &str) -> bool {
    matches!(
        method,
        "PUTGROUP"
            | "ADDAGENTTOGROUP"
            | "REMOVEAGENTFROMGROUP"
            | "PUTROLE"
            | "REMOVEROLE"
            | "AGENTROLE"
            | "SETACTIVE"
            | "UPDATEMEMBERSHIP"
            | "ADDNOTICE"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "the groups key";

    // A test participant, the way the pin's tests carry `CachedRegion`: what
    // the caches hold and how many times each was fetched.
    #[derive(Default)]
    struct TestCache {
        groups: Mutex<Vec<Uuid>>,
        agents: Mutex<Vec<String>>,
    }

    impl GroupsCache for TestCache {
        fn forget_group(&self, group: Uuid) {
            self.groups.lock().unwrap().push(group);
        }
        fn forget_agent(&self, agent: &str) {
            self.agents.lock().unwrap().push(agent.to_string());
        }
    }

    /// The committed recording of the probe: `tools/webutil-oracle` enumerates
    /// `System.Net.WebUtility`'s answers on runtime 10.0.15 — the runtime the
    /// encoding was measured on and the one the pin's harness ran on — per
    /// character and over the literals, and refuses any other runtime. The
    /// two tests below re-drive every recorded case through the port, so the
    /// recording is evidence the tests read and not a hand transcription of
    /// a scratch probe; editing the recording or the port without the other
    /// fails them, and regenerating with the command in
    /// `fixtures/webutil-encoding/README.md` is how a runtime move rebinds
    /// them.
    fn encoding_recording() -> serde_json::Value {
        const RECORDING: &str = include_str!("../../../../fixtures/webutil-encoding/encoding.json");
        let recording: serde_json::Value =
            serde_json::from_str(RECORDING).expect("the encoding recording");
        assert_eq!(
            recording["pin"],
            ferroan_diag::TRANQUILLITY_PIN,
            "the recording was not made at the pin in docs/REFERENCES.md"
        );
        assert!(
            recording["runtime"]
                .as_str()
                .is_some_and(|runtime| runtime.contains("10.0.15")),
            "the recording names the runtime it was measured on: {}",
            recording["runtime"]
        );
        recording
    }

    #[test]
    fn the_encoder_is_the_probed_webutility_one() {
        // The recording, not a restatement: every ASCII character the body can
        // carry one at a time — the keep set, the space and the escaped bytes
        // are each a recorded line — and the literals the notice's body and
        // the pin's own tests reach, each re-driven through the port's
        // encoder. A keep set, hex case or space answer that drifts from the
        // runtime fails on its own recorded line.
        let recording = encoding_recording();
        let cases = recording["encode"].as_array().expect("encode cases");
        assert!(
            cases.len() >= 99,
            "the recording holds the 95 ASCII characters and the four literals, got {}",
            cases.len()
        );
        for case in cases {
            let input = case["input"].as_str().expect("an input");
            let output = case["output"].as_str().expect("an output");
            assert_eq!(
                url_encode(input),
                output,
                "the recorded encode of {input:?} differs from the port"
            );
        }
    }

    #[test]
    fn the_decoder_is_the_probed_webutility_one() {
        // The decode cases the probe measured: `+` is a space, `%XX` decodes
        // with either hex case, an escape that is not two hex digits stays
        // literal and the scan continues after the `%` (so `%%41` answers
        // `%A`), invalid UTF-8 answers the replacement character, and the
        // encoded visitor identifier round-trips.
        let recording = encoding_recording();
        let cases = recording["decode"].as_array().expect("decode cases");
        assert!(
            cases.len() >= 14,
            "the recording holds the fourteen decode cases, got {}",
            cases.len()
        );
        for case in cases {
            let input = case["input"].as_str().expect("an input");
            let output = case["output"].as_str().expect("an output");
            assert_eq!(
                url_decode(input),
                output,
                "the recorded decode of {input:?} differs from the port"
            );
        }
    }

    #[test]
    fn a_notice_names_its_groups_and_avatars_and_nothing_else() {
        // The pin's `ANoticeNamesItsAvatarsToo` and
        // `ANoticeNamesItsGroupsAndNothingElse`.
        let a = Uuid::parse_str("00000000-0000-4000-8000-0000000000a1").unwrap();
        let b = Uuid::parse_str("00000000-0000-4000-8000-0000000000a2").unwrap();
        let visitor = format!("{a};http://elsewhere.example:8002/;Visiting Person");
        let local = b.to_string();
        let notice = body(&[a], &[visitor.clone(), local.clone()]);
        assert_eq!(groups_of(&notice), vec![a]);
        assert_eq!(agents_of(&notice), vec![visitor, local]);
        assert!(agents_of(&body(&[a], &[])).is_empty());

        let both = body(&[a, b], &[]);
        assert_eq!(groups_of(&both), vec![a, b]);
        // A malformed id, the zero id and another field are left out.
        assert_eq!(
            groups_of(&format!(
                "GroupIDs={a},not-a-uuid,00000000-0000-0000-0000-000000000000&Other={b}"
            )),
            vec![a]
        );
        // An encoded CSV parses back.
        assert_eq!(
            groups_of(&format!("GroupIDs={}", url_encode(&format!("{a},{b}")))),
            vec![a, b]
        );
        assert!(groups_of("").is_empty());
        assert!(groups_of("GroupIDs=").is_empty());
        // An empty agent never reaches the body, and a trimmed one does.
        assert_eq!(agents_of("AgentIDs=a,,b"), vec!["a", "b"]);
        assert_eq!(agents_of("AgentIDs= %20a%20 "), vec!["a"]);
    }

    #[test]
    fn an_encoded_comma_does_not_stay_one_value_once_decoded() {
        // The pin's `Values` (124) decodes the field before splitting it, so
        // a comma inside a name is a separator once decoded, exactly as it is
        // at the pin. `body` encodes it as `%2C`, which keeps the field whole
        // on the wire; the recorded decode case `a%2Cb` in
        // `fixtures/webutil-encoding/encoding.json` covers the decode, and
        // this covers what the decode does to the CSV.
        let notice = body(&[], &["a,b".to_string(), "c".to_string()]);
        assert!(notice.contains("a%2Cb%2Cc"), "{notice}");
        assert_eq!(
            agents_of(&notice),
            vec!["a".to_string(), "b".to_string(), "c".to_string()]
        );
    }

    #[test]
    fn the_key_gate_is_the_constant_time_compare() {
        assert!(key_matches(KEY, Some(KEY)));
        assert!(!key_matches(KEY, None));
        assert!(!key_matches(KEY, Some("not the key")));
        assert!(!key_matches(KEY, Some("the groups key ")));
        assert!(
            !key_matches("", Some(KEY)),
            "an empty expected key never matches"
        );
        assert!(!key_matches("", None));
        assert!(fixed_time_eq(b"abc", b"abc"));
        assert!(!fixed_time_eq(b"abc", b"abd"));
        assert!(!fixed_time_eq(b"abc", b"ab"));
    }

    #[test]
    fn the_nine_methods_change_a_group_and_the_invite_does_not() {
        for method in [
            "PUTGROUP",
            "ADDAGENTTOGROUP",
            "REMOVEAGENTFROMGROUP",
            "PUTROLE",
            "REMOVEROLE",
            "AGENTROLE",
            "SETACTIVE",
            "UPDATEMEMBERSHIP",
            "ADDNOTICE",
        ] {
            assert!(changes_a_group(method), "{method}");
        }
        for method in [
            "INVITE",
            "GETGROUP",
            "GETMEMBERSHIP",
            "GETNOTICES",
            "FINDGROUPS",
            "BAN",
            "GETBANS",
            "GETGROUPMEMBERS",
            "GETGROUPROLES",
            "GETROLEMEMBERS",
            "GETAGENTROLES",
            "NOTAMETHOD",
        ] {
            assert!(!changes_a_group(method), "{method}");
        }
    }

    #[tokio::test]
    async fn a_region_forgets_a_group_it_is_told_of() {
        // The pin's `ARegionForgetsAGroupItIsToldOf`,
        // `ARegionTakesNoNoticeWithoutTheKey`,
        // `AChangeToOneGroupKeepsWhatIsCachedAboutAnother` and
        // `AnAvatarsOwnGroupsAreForgottenWhenTheyChange`.
        let cache = Arc::new(TestCache::default());
        register_cache(cache.clone());
        let group = Uuid::parse_str("00000000-0000-4000-8000-0000000000a1").unwrap();
        let handler = GroupsChangedHandler::new(KEY);

        let reply = handler.handle(Some(KEY), &body(&[group], &[]));
        assert_eq!(reply.status, 200);
        assert_eq!(reply.content_type, "application/xml");
        assert_eq!(reply.body, b"OK");
        assert_eq!(*cache.groups.lock().unwrap(), vec![group]);

        // No header, and a wrong one: 403 with an empty body, nothing forgot.
        for header in [None, Some("not the key")] {
            let reply = handler.handle(header, &body(&[group], &[]));
            assert_eq!(reply.status, 403);
            assert!(reply.body.is_empty());
        }
        assert_eq!(cache.groups.lock().unwrap().len(), 1);

        // A handler with no key listens to nobody (the pin's `Listen`
        // refuses an empty key, and its handler refuses when its own key is
        // empty).
        let empty = GroupsChangedHandler::new("");
        assert_eq!(empty.handle(Some(KEY), &body(&[group], &[])).status, 403);

        // An avatar's own groups are forgotten when the notice names them,
        // case-insensitively the way `AgentTag` lowercases.
        let agent = format!(
            "{};http://elsewhere.example:8002/;Visiting Person",
            Uuid::parse_str("00000000-0000-4000-8000-0000000000a2").unwrap()
        );
        let other = Uuid::parse_str("00000000-0000-4000-8000-0000000000a3").unwrap();
        let reply = handler.handle(Some(KEY), &body(&[other], &[agent.to_uppercase()]));
        assert_eq!(reply.status, 200);
        assert_eq!(
            *cache.agents.lock().unwrap(),
            vec![agent.to_uppercase()],
            "the notice's text is what the caches are told, as the pin's is"
        );

        // `Listen` takes the notices once per process, and only with a key.
        assert!(!listen(""));
        assert!(listen(KEY));
        assert!(listen(KEY));
        let caches = forget(&[], &[]);
        assert!(caches >= 1, "the test cache took part");
    }

    /// A recording poster: the pin's test seam
    /// (`GroupsChangeNoticeTests.cs` 154-157), and the server lister the
    /// notifier's constructor takes at 206-207.
    #[derive(Default)]
    struct Recording {
        posts: Mutex<Vec<(String, String, String)>>,
        fail: Mutex<Vec<String>>,
    }

    fn recording_lister(servers: Vec<Result<String, String>>) -> ServerLister {
        Arc::new(move || {
            let servers = servers.clone();
            Box::pin(async move {
                let mut out = Vec::new();
                for server in servers {
                    match server {
                        Ok(uri) => out.push(uri),
                        Err(error) => return Err(error),
                    }
                }
                Ok(out)
            }) as Boxed<Result<Vec<String>, String>>
        })
    }

    fn failing_lister() -> ServerLister {
        Arc::new(|| {
            Box::pin(std::future::ready(Err(
                "the grid service is down".to_string()
            ))) as Boxed<Result<Vec<String>, String>>
        })
    }

    fn recording_poster(recording: &Arc<Recording>) -> Poster {
        let recording = recording.clone();
        Arc::new(move |url, body, key| {
            let recording = recording.clone();
            Box::pin(async move {
                if recording
                    .fail
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|f| url.starts_with(f.as_str()))
                {
                    return Err("down".to_string());
                }
                recording.posts.lock().unwrap().push((url, body, key));
                Ok(true)
            }) as Boxed<Result<bool, String>>
        })
    }

    #[tokio::test]
    async fn robust_tells_each_region_server_once_of_the_changes_gathered() {
        // The pin's `RobustTellsEachRegionServerOnceOfTheChangesGathered`:
        // four URIs two servers, three changes two groups, one post each.
        let recording = Arc::new(Recording::default());
        let servers = vec![
            Ok("http://sim-a.example:9000/".to_string()),
            Ok("http://sim-a.example:9000".to_string()),
            Ok("http://SIM-A.example:9000/".to_string()),
            Ok("http://sim-b.example:9010/".to_string()),
        ];
        let notifier = GroupsChangeNotifier::new(
            recording_lister(servers),
            KEY,
            Some(recording_poster(&recording)),
            Some(Duration::from_millis(50)),
        );
        let a = Uuid::parse_str("00000000-0000-4000-8000-0000000000a1").unwrap();
        let b = Uuid::parse_str("00000000-0000-4000-8000-0000000000a2").unwrap();
        notifier.changed(a, None);
        notifier.changed(b, None);
        notifier.changed(a, None);
        // The zero group tells nothing (225-226).
        notifier.changed(Uuid::nil(), None);

        let mut waited = Duration::from_millis(0);
        while recording.posts.lock().unwrap().len() < 2 && waited < Duration::from_secs(5) {
            tokio::time::sleep(Duration::from_millis(20)).await;
            waited += Duration::from_millis(20);
        }
        tokio::time::sleep(Duration::from_millis(150)).await;
        let posts = recording.posts.lock().unwrap().clone();
        assert_eq!(posts.len(), 2, "one post per server, however many URIs");
        let mut urls: Vec<String> = posts.iter().map(|p| p.0.clone()).collect();
        urls.sort();
        assert_eq!(
            urls,
            vec![
                "http://sim-a.example:9000/groups-changed".to_string(),
                "http://sim-b.example:9010/groups-changed".to_string()
            ]
        );
        for (_, post_body, key) in &posts {
            assert_eq!(key, KEY);
            let mut groups = groups_of(post_body);
            groups.sort();
            let mut expected = vec![a, b];
            expected.sort();
            assert_eq!(groups, expected, "the gathered groups, {post_body}");
        }
    }

    /// The documented `groups.gather-pending` cap as a literal, for the reason
    /// the reply-bound probe's cap is a literal in its test file: this probe
    /// drives and asserts the literal, not the product's `GATHER_MAX_PENDING`,
    /// so moving the product cap in either direction (4,096 → 8,192 or → 2,048)
    /// turns it red while `docs/LIMITS.md` still documents 4,096. A probe
    /// reading the product's own constant stays green through such a move.
    const GATHER_CAP: usize = 4096;

    #[tokio::test]
    async fn the_gather_window_drops_changes_past_its_cap() {
        // `groups.gather-pending`: one window holds at most the documented cap,
        // 4,096, distinct groups and that many distinct avatars. Told one more
        // than the cap of each, the post carries the cap and the excess is
        // dropped and reported. The pin's notifier has no such cap (223-232
        // over the unbounded dictionaries at 201-202).
        let recording = Arc::new(Recording::default());
        let notifier = GroupsChangeNotifier::new(
            recording_lister(vec![Ok("http://sim.example:9000/".to_string())]),
            KEY,
            Some(recording_poster(&recording)),
            Some(Duration::from_millis(50)),
        );
        for i in 1..=(GATHER_CAP + 1) {
            let agent = format!("agent-{i}");
            notifier.changed(Uuid::from_u128(i as u128), Some(agent.as_str()));
        }
        let mut waited = Duration::from_millis(0);
        while recording.posts.lock().unwrap().is_empty() && waited < Duration::from_secs(5) {
            tokio::time::sleep(Duration::from_millis(20)).await;
            waited += Duration::from_millis(20);
        }
        let posts = recording.posts.lock().unwrap().clone();
        assert_eq!(posts.len(), 1, "one post to the one server");
        let mut groups = groups_of(&posts[0].1);
        groups.sort();
        assert_eq!(
            groups.len(),
            GATHER_CAP,
            "the window holds at most the cap of groups"
        );
        let mut agents = agents_of(&posts[0].1);
        agents.sort();
        assert_eq!(
            agents.len(),
            GATHER_CAP,
            "the window holds at most the cap of avatars"
        );
        // The drops are reported, not silent: a bound whose report could be
        // dropped without a test noticing is the defect `groups.notice-reply-
        // bytes`'s first review round fixed. The group past the cap and the
        // avatar past the cap each report under this one id, so the count is
        // exactly two — read from the metric line the way the integration
        // probe reads a refusal count, a missing line reading as zero.
        let prefix = format!(
            "ferroan_limit_hits_total{{limit=\"{}\",action=\"drop\"}} ",
            ferroan_diag::GROUPS_GATHER_PENDING
        );
        let drops: u64 = ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(&prefix))
            .and_then(|count| count.parse().ok())
            .unwrap_or(0);
        assert_eq!(
            drops, 2,
            "the group and the avatar past the cap each reported one drop"
        );
    }

    #[tokio::test]
    async fn a_region_server_that_cannot_be_reached_does_not_stop_the_others() {
        // The pin's `ARegionServerThatCannotBeReachedDoesNotStopTheOthers`.
        let recording = Arc::new(Recording::default());
        recording
            .fail
            .lock()
            .unwrap()
            .push("http://down".to_string());
        let notifier = GroupsChangeNotifier::new(
            recording_lister(vec![
                Ok("http://down.example/".to_string()),
                Ok("http://up.example/".to_string()),
            ]),
            KEY,
            Some(recording_poster(&recording)),
            Some(Duration::from_millis(20)),
        );
        notifier.changed(
            Uuid::parse_str("00000000-0000-4000-8000-0000000000a1").unwrap(),
            None,
        );
        let mut waited = Duration::from_millis(0);
        while recording.posts.lock().unwrap().is_empty() && waited < Duration::from_secs(5) {
            tokio::time::sleep(Duration::from_millis(20)).await;
            waited += Duration::from_millis(20);
        }
        let posts = recording.posts.lock().unwrap().clone();
        assert_eq!(posts.len(), 1);
        assert_eq!(posts[0].0, "http://up.example/groups-changed");
    }

    #[tokio::test]
    async fn a_notice_carries_its_agents_and_a_failed_listing_sends_nothing() {
        // The gather carries the avatars with the groups (228-229, 264), and
        // a listing failure warns and returns (258-262).
        let recording = Arc::new(Recording::default());
        let agent = format!(
            "{};http://elsewhere.example:8002/;Visiting Person",
            Uuid::parse_str("00000000-0000-4000-8000-0000000000a2").unwrap()
        );
        let notifier = GroupsChangeNotifier::new(
            recording_lister(vec![Ok("http://sim.example:9000".to_string())]),
            KEY,
            Some(recording_poster(&recording)),
            Some(Duration::from_millis(20)),
        );
        notifier.changed(
            Uuid::parse_str("00000000-0000-4000-8000-0000000000a1").unwrap(),
            Some(&agent),
        );
        let mut waited = Duration::from_millis(0);
        while recording.posts.lock().unwrap().is_empty() && waited < Duration::from_secs(5) {
            tokio::time::sleep(Duration::from_millis(20)).await;
            waited += Duration::from_millis(20);
        }
        let posts = recording.posts.lock().unwrap().clone();
        assert_eq!(posts.len(), 1);
        assert_eq!(agents_of(&posts[0].1), vec![agent]);

        // The failing lister sends nothing.
        let recording = Arc::new(Recording::default());
        let notifier = GroupsChangeNotifier::new(
            failing_lister(),
            KEY,
            Some(recording_poster(&recording)),
            Some(Duration::from_millis(20)),
        );
        notifier.changed(
            Uuid::parse_str("00000000-0000-4000-8000-0000000000a1").unwrap(),
            None,
        );
        tokio::time::sleep(Duration::from_millis(120)).await;
        assert!(recording.posts.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn the_gathered_agents_keep_the_order_they_were_told_in() {
        // `Pending`'s record: first-seen order, the folded key deduping and
        // the first text kept (`StringComparer.OrdinalIgnoreCase`'s place,
        // 202; `TryAdd`). An empty name never gathers (228-229).
        let recording = Arc::new(Recording::default());
        let notifier = GroupsChangeNotifier::new(
            recording_lister(vec![Ok("http://sim.example:9000".to_string())]),
            KEY,
            Some(recording_poster(&recording)),
            Some(Duration::from_millis(20)),
        );
        let group = Uuid::parse_str("00000000-0000-4000-8000-0000000000a1").unwrap();
        notifier.changed(group, Some("zed@example.com"));
        notifier.changed(group, Some("abe@example.com"));
        notifier.changed(group, Some("ZED@EXAMPLE.COM"));
        notifier.changed(group, Some("mia@example.com"));
        notifier.changed(group, Some(""));

        let mut waited = Duration::from_millis(0);
        while recording.posts.lock().unwrap().is_empty() && waited < Duration::from_secs(5) {
            tokio::time::sleep(Duration::from_millis(20)).await;
            waited += Duration::from_millis(20);
        }
        let posts = recording.posts.lock().unwrap().clone();
        assert_eq!(posts.len(), 1);
        assert_eq!(
            agents_of(&posts[0].1),
            vec![
                "zed@example.com".to_string(),
                "abe@example.com".to_string(),
                "mia@example.com".to_string()
            ],
            "first-seen order, the folded repeat keeping the first text"
        );
    }

    #[tokio::test]
    async fn a_disposed_notifier_tells_nothing() {
        // `Dispose` (286) and the `m_disposed` guard (225).
        let recording = Arc::new(Recording::default());
        let notifier = GroupsChangeNotifier::new(
            recording_lister(vec![Ok("http://sim.example:9000".to_string())]),
            KEY,
            Some(recording_poster(&recording)),
            Some(Duration::from_millis(20)),
        );
        notifier.dispose();
        notifier.changed(
            Uuid::parse_str("00000000-0000-4000-8000-0000000000a1").unwrap(),
            None,
        );
        tokio::time::sleep(Duration::from_millis(120)).await;
        assert!(recording.posts.lock().unwrap().is_empty());
    }
}
