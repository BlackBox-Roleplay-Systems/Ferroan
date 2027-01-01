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
// Also cited, under its own notice (BSD-3-Clause (Halcyon)):
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.CoreModules/Scripting/HttpRequest/HttpRequestModule.cs
//   Source/OpenSim.Framework/OutboundUrlFilter.cs
//   Source/OpenSim.Region.CoreModules/Scripting/XMLRPC/XMLRPCModule.cs
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/OpenSim.Framework.Monitoring/JobEngine.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's two outbound script doors (Q843, row P4.32a): the startup step
//! that builds the HTTP-request module and the XML-RPC module from the region's
//! own configuration and installs both doors on the scene frame, and the end of
//! both when the region stops.
//!
//! # The gap this closes
//!
//! Q333 (P4.32) ported [`ScriptHttp`], Q372 (P4.F3.8) ported
//! [`ScriptHttpRequestDoor`], Q568 (P4.36) ported [`XmlRpcModule`] and Q443
//! (P4.G5.1) ported [`XmlRpcDoor`]. None of the four installed anything:
//! `crates/ferroan-scene/src/frame/scene_open.rs` opened `http_request` and
//! `remote_data` as `None`, and `set_http_request_door` and
//! `set_remote_data_door` had test callers only. So `llHTTPRequest` and
//! `llOpenRemoteDataChannel` answered the pin's null-module case in a shipped
//! region while the whole suite stayed green — the survey at
//! [docs/found/Q838.md](../../../docs/found/Q838.md) names this row as the one
//! that owns the production installer for both.
//!
//! The frame side is already complete. What was missing is the construction:
//! read the configuration the pin's two `Initialise` methods read, build the two
//! modules over a wire that honours the operator's outbound filter and route, put
//! both doors on the frame before the script walk starts an item, and take them
//! off when the region stops.
//!
//! # What the pin reads, and where
//!
//! `HttpRequestModule.Initialise` and `XMLRPCModule.Initialise` at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a` read the region's configuration
//! once, when the module loads. The keys are:
//!
//! | section | key | default | read by |
//! | --- | --- | --- | --- |
//! | `Network` | `OutboundDisallowForUserScripts` | the pin's own range list | both modules' filter |
//! | `Network` | `OutboundDisallowForUserScriptsExcept` | empty | both modules' filter |
//! | `Network` | `OutboundDisallowForUserScriptsExceptRefreshMinutes` | 30 | both modules' filter |
//! | `Network` | `HttpBodyMaxLenMAX` | 16384 | the HTTP module |
//! | `ScriptsHttpRequestModule` | `MaxPoolThreads` | 8 | the HTTP module |
//! | `ScriptsHttpRequestModule` | `PrimRequestsBurst` | 3.0 | the HTTP module |
//! | `ScriptsHttpRequestModule` | `PrimRequestsPerSec` | 1.0 | the HTTP module |
//! | `ScriptsHttpRequestModule` | `PrimOwnerRequestsBurst` | 5.0 | the HTTP module |
//! | `ScriptsHttpRequestModule` | `PrimOwnerRequestsPerSec` | 25.0 | the HTTP module |
//! | `ScriptsHttpRequestModule` | `RequestsTimeOut` | 30000, clamped 200-60000 | the HTTP module |
//! | `Startup` | `HttpProxy` | empty, so no route | the HTTP module |
//! | `Startup` | `HttpProxyExceptions` | empty, so no bypass list | the HTTP module |
//! | `XMLRPC` | `XmlRpcPort` | 0, so the module is disabled | the XML-RPC module |
//!
//! `RegionServerDefaults.ini` carries two of these uncommented — `MaxPoolThreads`
//! at 300 against the field initial's 8, and `OutboundDisallowForUserScripts` at
//! the range list above — and documents the rest commented, both proxy keys among
//! them, with `.mydomain.com;localhost` as the shipped example of a bypass list:
//! a leading dot and a bare name, which is what an unanchored regex reads and not
//! a glob. The defaults are therefore the field initials at `HttpRequestModule.cs`
//! 72-77 with the two `Initialise` locals at 121 and 123, and
//! `OutboundUrlFilter.cs` 135-138, which is what [`HttpConfig::pin_defaults`]
//! holds, and a shipped file's figure is the operator's own setting, which [`read`]
//! takes. [`port_from`] already reads the last one the way the pin reads it;
//! [`read`] reads the other twelve.
//!
//! A throw is the pin's answer at each site and is reproduced at each site.
//! `HttpRequestModule.Initialise` lets Nini's `GetInt` and `GetFloat` throw out
//! of the module load, and at the pin the region does not start; here the install
//! is refused with [`InstallError::Config`] and `stage_environment` warns, so the
//! region starts **without** the two doors rather than not at all — the state
//! Q333, Q372, Q443 and Q568 shipped, and the divergence is one of the readings
//! `entries/script-outbound-doors.md` records; the three rate floats are read
//! with `GetFloat`, whose rule is the same trimmed text and runtime parse
//! `config.rs`'s
//! `csharp_int` uses for integers, over a finite single-precision number.
//! `XMLRPCModule.Initialise` wraps its own `GetInt` in a `try` whose catch
//! swallows every throw (113-119), so a port that is not an integer leaves the
//! module disabled rather than refusing the start.
//!
//! Two readings are Ferroan's and are recorded in
//! [docs/found/Q843.md](../../../docs/found/Q843.md):
//!
//! * an absent `[Network]` section leaves every key at its default. The pin's
//!   filter guards the section (`OutboundUrlFilter.cs` 142-152) but
//!   `HttpRequestModule.cs` 117 reads `config.Configs["Network"].GetInt(...)`
//!   with no guard, which throws on a configuration that carries no `[Network]`
//!   section at all; reproducing that throw would refuse to start a region over
//!   a section it does not need. Every shipped configuration carries it.
//! * `llSendRemoteData`'s outbound wire is **not installed**
//!   ([`send_transport`]), because `RemoteDataDoor::send` is synchronous and the
//!   module completes the send with the transport's answer where it stands.
//!
//! # The operator's network stays out
//!
//! A script's request leaves the server, so the filter is not the pre-check
//! alone. The pin runs `OutboundUrlFilter.ConnectToAllowedAddress` as both
//! clients' `SocketsHttpHandler.ConnectCallback` (`HttpRequestModule.cs` 167,
//! 206), and that callback (573-604) refreshes the exception hosts, resolves the
//! name, tries the answers in order and refuses the connection with
//! `OutboundUrlFilterRefusedException` when none is allowed. It runs on the
//! first request **and on every redirect hop**, because a redirect re-enters the
//! handler's connect path, and on a name that resolves into the operator's
//! network as well as on a literal one.
//!
//! [`WireTransport`] is that callback. Its decision half is
//! [`ScriptHttp::connect`], which is `ConnectToAllowedAddress`'s logic already
//! ported and tested — the same refresh, the same order, the same refusal text,
//! and the same `GoesToTarget` test (499-509) that decides whether an endpoint is
//! the request's own target or a route's. Its socket half closes over the verdict:
//! with no route the client is built with `resolve_to_addrs` pinning the host to
//! the one address the filter judged, so the address used is the address judged
//! and a name whose answers change between the judgement and the connect cannot
//! move the connection. With a route the pin's own promise holds instead —
//! `ApplyTo`'s contract (526-531) is that a connection to a proxy is left alone,
//! so the early `check_allowed` above is the only gate a carried request meets and
//! the target's answers are neither pinned nor walked. A refused destination opens
//! no socket at all.
//!
//! # The operator's route
//!
//! `[Startup] HttpProxy` and `[Startup] HttpProxyExceptions`
//! (`HttpRequestModule.cs` 100-114) build one route, and the pin builds it in the
//! module's constructor and hands it to both of its clients (158-164, 199-205).
//! [`read`] builds it once at the install with [`ProxyRoute`] and the wire holds
//! it for the life of the worker, so a configuration reload does not change a
//! running region's route — the pin's own behaviour and not a liberty. A request
//! to a host the route carries goes **to the route**, in the absolute form a proxy
//! expects, and a request to a host the route's bypass list or `bypassOnLocal`
//! names goes to its own target as if no route existed.
//! [D-Q843](../../../docs/decisions/D-Q843-the-installed-proxy-route.md) records
//! what the reading does not reproduce: the machine's own addresses under
//! `bypassOnLocal`, the match deadline the pin puts on no bypass list, and the
//! scheme the pin's `Uri` reads out of a value that carries none.
//!
//! The redirect hop reaches the transport again through the door's own re-send
//! (`script_http_door.rs`'s `run_wire`, which calls the transport once per hop),
//! and the module's early `check_allowed` on the redirect target runs beside it,
//! as the pin's two checks do.
//!
//! # Threads
//!
//! No task per request, and the frame loop never waits on the wire (D6).
//! [`ScriptHttpRequestDoor`] owns one worker thread for the region's lifetime
//! and runs the transport on it, one job at a time; the transport's runtime is
//! built once with it. The scene's `llHTTPRequest` handler only enqueues, so the
//! frame answers immediately whatever the remote host does.
//!
//! The XML-RPC module has no thread of its own, so [`send_transport`] runs
//! inline on whichever thread made the call and does no I/O there.
//!
//! A transport must not re-enter the door: the worker holds the module lock
//! while the module runs it, and a re-entrant call would deadlock the worker
//! against the door's own drop (`script_http_door.rs`'s rule).

use std::collections::BTreeMap;
use std::net::IpAddr;
use std::net::SocketAddr;
use std::net::ToSocketAddrs;
use std::panic::AssertUnwindSafe;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::OnceLock;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::time::Duration;
use std::time::Instant;

use ferroan_config::Config;
use ferroan_diag::Kind;
use ferroan_diag::SCRIPT_OUTBOUND_DNS;
use ferroan_diag::SCRIPT_OUTBOUND_DNS_QUEUE;
use ferroan_diag::refuse;
use ferroan_outbound::Dns;
use ferroan_outbound::IpAnswer;
use ferroan_outbound::Resolver;
use ferroan_outbound::parse_http_url;
use ferroan_outbound::proxy::ProxyRoute;
use ferroan_scene::TerrainFrame;
use ferroan_scene::http_request::HttpRequestDoor;
use ferroan_scene::remote_data::RemoteDataDoor;

use crate::script_http::ClientSettings;
use crate::script_http::Connect;
use crate::script_http::HttpConfig;
use crate::script_http::ScriptHttp;
use crate::script_http::read_cap;
use crate::script_http_door::HttpWire;
use crate::script_http_door::HttpWireResult;
use crate::script_http_door::ScriptHttpRequestDoor;
use crate::xmlrpc::OutboundCall;
use crate::xmlrpc::OutboundResult;
use crate::xmlrpc::XmlRpcConfig;
use crate::xmlrpc::XmlRpcModule;
use crate::xmlrpc::port_from;
use crate::xmlrpc_door::XmlRpcDoor;

/// One lookup's wait, reported under `region.script-outbound-dns`. The pin puts
/// no deadline on the lookup on either path this covers, and the four DNS bounds
/// already in the workspace — `region.neighbour-dns`, `login.endpoint-dns`,
/// `otlp.dns` and `hypergrid.dns-seconds` — all carry this figure.
pub const DNS_WAIT: Duration = Duration::from_secs(2);

/// The system name lookup, in the shape the filter's [`Resolver`] takes.
///
/// The pin's filter calls `Dns.GetHostAddressesAsync` itself
/// (`OutboundUrlFilter.cs` 573-604); a region that serves scripts has to do the
/// same, so this is the resolver a shipped region attaches and the one a test or
/// a recording's harness leaves off and fills a table instead. An IPv4 or IPv6
/// literal never reaches it — [`Dns::lookup`] answers one itself — so what is
/// left is a name, and the answers are reported in the family the filter judges.
///
/// It is a **blocking** call, and [`ScriptOutboundDoors::install`] attaches it in
/// two places and no third: the wire's own `Dns`, whose lookup runs on
/// `ferroan-http-wire`, and the construction of the two modules, where
/// `Filter::new` resolves a hostname the operator's lists carry. Neither module
/// keeps the resolver, so none outlives `install`, and both doors are given the
/// operator's map alone: the frame loop answers the script thread's scene calls
/// and the filter's pre-check runs there, so a resolver on a door's lookup would
/// put `getaddrinfo` on the frame loop (D6, AGENTS.md §6).
///
/// Both of those places are threads a region cannot afford to lose to a resolver
/// that does not answer — the start's own task, which resolves every hostname the
/// operator's `[Network]` lists carry before `stage_listeners` binds, and the one
/// wire worker every request's host is resolved on — so the lookup runs under
/// [`DNS_WAIT`] and not bare. A name that runs past the wait answers the pin's
/// lookup failure and reports `region.script-outbound-dns`; the divergence from
/// the pin, which bounds neither path, is [D-Q843](../../../docs/decisions/D-Q843-outbound-dns-is-bounded.md).
#[must_use]
pub fn system_resolver() -> Resolver {
    Arc::new(|host: &str| bounded_answers(host, DNS_WAIT, system_lookup))
}

/// The host's own resolver, with no wait on it: every address `getaddrinfo`
/// returns for `host`, in the answer order the filter walks. An empty answer list
/// is the pin's lookup failure, which [`Dns::lookup`] turns into `Err(())` —
/// .NET's `GetHostAddresses` throws rather than returning an empty list, and the
/// two readings differ below the filter.
///
/// This is the unbounded half of [`system_resolver`] and nothing else calls it:
/// [`bounded_answers`] runs it on the shared resolver thread and gives it
/// [`DNS_WAIT`].
fn system_lookup(host: &str) -> Vec<IpAnswer> {
    let Ok(iter) = (host, 0u16).to_socket_addrs() else {
        return Vec::new();
    };
    let mut answers = Vec::new();
    for socket in iter {
        answers.push(match socket.ip() {
            IpAddr::V4(ip) => IpAnswer::V4(u32::from(ip)),
            // The filter judges IPv4 only (`Filter::address_allowed` over
            // `as_v4`), so a v6-only name is refused exactly as the pin refuses
            // it: `ConnectToAllowedAddress` walks the answers and finds none it
            // can judge. `Mapped` is not reached here — `Dns::lookup` maps an
            // IPv4-mapped literal before the resolver — and a v6 address is
            // reported as `V6`, which `as_v4` skips.
            IpAddr::V6(_) => IpAnswer::V6,
        });
    }
    answers
}

/// How many questions the resolver's queue holds, reported under
/// `region.script-outbound-dns-queue`.
///
/// The wait on one question bounds how long its caller waits and says nothing
/// about how many callers can be waiting: while the one resolver thread is
/// stuck in a `getaddrinfo` that cannot be cancelled, every question put behind
/// it stays queued until its own wait runs out, and the traffic that puts them
/// there is script traffic. This is the admission bound on that queue, and the
/// figure is the shape the workspace's other one-question-per-thread queues
/// carry rather than a measurement — one wire worker and the region start's own
/// task are the only two callers a region has, so 64 questions is thirty-two
/// times what a region can legitimately have in flight, and the bound is for the
/// stuck-resolver case and not for ordinary traffic.
const DNS_QUEUE_CAP: usize = 64;

/// One question to the host's resolver, run on the shared resolver thread.
///
/// `until` is the moment the question stopped being worth answering: its
/// caller's wait ran out, or the batch it belongs to ran out. The worker drops
/// an expired question rather than running it, so a name the host cannot answer
/// does not make the thread spend a minute on a caller that was answered with
/// the failure while a later caller waits behind it for that minute.
struct DnsJob {
    until: Instant,
    job: Box<dyn FnOnce() + Send>,
}

/// The process's one resolver thread, started on the first question and **never
/// joined**: its sender lives in a `static`, so the thread outlives every region
/// stop and every region this process starts shares it. A lookup that runs past
/// its wait therefore holds the thread for a later region too, which is the one
/// consequence of the bound that is not the bound's own and is not recoverable
/// here — `getaddrinfo` has no cancellation.
///
/// One thread and not one per question: `Resolver` is a synchronous `Fn` called
/// from threads that are not inside an async context — the wire worker is a plain
/// `std::thread`, and `install` is an `async fn` whose module construction is
/// synchronous — so a `spawn_blocking` awaited under a `timeout` is not available
/// to either caller, and a thread per lookup would leave one running past every
/// wait that ran out. This is the shape `ferroan-log`'s OTLP endpoint already
/// takes (`crates/ferroan-log/src/otlp.rs`, `ferroan-otlp-dns`) and D6 keeps the
/// region's own work on the region's own threads.
///
/// `None` when the OS refuses the thread, which the caller answers as a lookup it
/// could not make.
///
/// The queue is [`DNS_QUEUE_CAP`] deep and not unbounded, and a question whose
/// moment has passed is dropped rather than run.
fn resolver_tx() -> Option<&'static mpsc::SyncSender<DnsJob>> {
    static WORKER: OnceLock<mpsc::SyncSender<DnsJob>> = OnceLock::new();
    if let Some(tx) = WORKER.get() {
        return Some(tx);
    }
    let (tx, rx) = mpsc::sync_channel::<DnsJob>(DNS_QUEUE_CAP);
    let started = std::thread::Builder::new()
        .name("ferroan-outbound-dns".to_owned())
        .spawn(move || {
            while let Ok(job) = rx.recv() {
                // A question whose caller has already been answered with the
                // failure is not worth the thread's time: the next question in
                // the queue is the one somebody is waiting for, and running this
                // one first is what made a stuck name delay the recovery.
                if Instant::now() >= job.until {
                    continue;
                }
                // A lookup that panics must not take the thread with it: the
                // sender is still owed an answer, and the next question is still
                // waiting for this thread.
                let _ = std::panic::catch_unwind(AssertUnwindSafe(job.job));
            }
        });
    if started.is_err() {
        return None;
    }
    // A racing starter keeps the stored sender. Dropping this one disconnects the
    // spare resolver thread so it exits.
    if let Err(spare) = WORKER.set(tx) {
        drop(spare);
    }
    WORKER.get()
}

/// The answers for `host`, with `wait` on the question and
/// `region.script-outbound-dns` when it runs out.
///
/// The answer is the pin's lookup failure — an empty list, which [`Dns::lookup`]
/// reports as `Err(())` — when the question cannot be put, when the resolver
/// thread answers nothing, and when it does not answer in time. All three are the
/// shape the pin's own `CheckAllowed` catch allows ("If there is a DNS error, we
/// can't stop the script!", `OutboundUrlFilter.cs` 445-449), so a resolver that
/// is slow, broken or refused degrades to what a resolver that throws degrades
/// to, and the request goes on to the connect gate rather than hanging.
///
/// The wait releases the caller and **not** the question: `getaddrinfo` has no
/// cancellation, so a lookup that runs past the wait keeps the resolver thread
/// until the OS answers or fails, and the next question waits for that thread
/// while its own caller waits out its own `wait`. That is why the thread is
/// shared and serial and why every caller carries its own wait rather than
/// joining one already running — and why the queue is bounded at
/// [`DNS_QUEUE_CAP`] and reports [`SCRIPT_OUTBOUND_DNS_QUEUE`] when it is full:
/// the wait bounds one caller's time and an unbounded queue would let script
/// traffic grow retained memory for the whole time the resolver is stuck.
fn bounded_answers(
    host: &str,
    wait: Duration,
    lookup: impl FnOnce(&str) -> Vec<IpAnswer> + Send + 'static,
) -> Vec<IpAnswer> {
    ask(host, Instant::now() + wait, wait, lookup)
}

/// One question on the resolver thread, with the moment it stops being worth
/// answering and the wait this caller gives it. `until` is what the worker drops
/// an expired question by; `wait` is what is reported when this caller's own wait
/// runs out, which is not always the whole of `until` — a batch shares one moment
/// and each of its questions a fraction of it.
fn ask(
    host: &str,
    until: Instant,
    wait: Duration,
    lookup: impl FnOnce(&str) -> Vec<IpAnswer> + Send + 'static,
) -> Vec<IpAnswer> {
    let Some(tx) = resolver_tx() else {
        tracing::error!(
            "ferroan-region: the outbound resolver thread did not start; \
             {host} will not be resolved"
        );
        return Vec::new();
    };
    let owned = host.to_owned();
    let (answer_tx, answer_rx) = mpsc::channel();
    let job = DnsJob {
        until,
        job: Box::new(move || {
            let answers = lookup(&owned);
            // A caller whose wait ran out has dropped its end; the answer is owed to
            // nobody and the thread goes on to the next question.
            let _ = answer_tx.send(answers);
        }),
    };
    match tx.try_send(job) {
        Ok(()) => {}
        // The queue is full, which means the resolver is stuck and every question
        // behind it is one whose caller will wait the whole wait out. Refusing
        // here answers the pin's lookup failure and says so, because a bound that
        // leaves no readout is not a bound.
        Err(mpsc::TrySendError::Full(_)) => {
            let cap = u64::try_from(DNS_QUEUE_CAP).unwrap_or(u64::MAX);
            refuse(
                SCRIPT_OUTBOUND_DNS_QUEUE,
                Kind::Hard,
                cap,
                cap.saturating_add(1),
                "outbound",
            );
            tracing::warn!(
                "the outbound resolver's queue is full at {DNS_QUEUE_CAP}; \
                 {host} will not be resolved"
            );
            return Vec::new();
        }
        // The resolver thread ended. Nothing else can answer it, and the empty
        // list is the failure shape above.
        Err(mpsc::TrySendError::Disconnected(_)) => return Vec::new(),
    }
    match answer_rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
        Ok(answers) => answers,
        Err(mpsc::RecvTimeoutError::Timeout) => {
            let waited = u64::try_from(wait.as_millis()).unwrap_or(u64::MAX);
            refuse(SCRIPT_OUTBOUND_DNS, Kind::Hard, waited, waited, "outbound");
            tracing::warn!("the outbound script lookup for {host} ran past its wait");
            Vec::new()
        }
        // The answer channel ended without an answer, which two things do. The
        // resolver thread dropped this question because its moment had passed —
        // the caller's own wait running out, which is the failure the arm above
        // reports and has to report whichever way the answer arrives, because a
        // worker quick enough to reach the question before its caller starts
        // waiting would otherwise leave the bound with no readout at all. Or the
        // thread ended under it, which is the failure this arm answered before
        // the queue existed, and which the moment tells apart from the first.
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            if Instant::now() >= until {
                let waited = u64::try_from(wait.as_millis()).unwrap_or(u64::MAX);
                refuse(SCRIPT_OUTBOUND_DNS, Kind::Hard, waited, waited, "outbound");
                tracing::warn!(
                    "the outbound script lookup for {host} was dropped by the \
                     resolver because its wait had run out"
                );
            }
            Vec::new()
        }
    }
}

/// The two modules' configuration, as the region reads it.
#[derive(Clone, Debug)]
pub struct OutboundRead {
    /// The HTTP request module's configuration, ready for
    /// [`ScriptHttp::new`].
    pub http: HttpConfig,
    /// The XML-RPC module's port and its own outbound configuration. The pin
    /// builds a **second** `OutboundUrlFilter` for this module
    /// (`XMLRPCModule.cs` 124, `OutboundUrlFilter("Script XML-RPC module",
    /// config)`) over the same three `[Network]` keys, so `outbound` carries the
    /// same list rather than the pin defaults.
    pub xmlrpc: XmlRpcConfig,
    /// The operator's `[Startup] HttpProxy` route, or `None` when the key carries
    /// nothing — which is the pin's own null `proxy` at
    /// `HttpRequestModule.cs` 100 and 102, and leaves the handler connecting to each
    /// request's own target.
    ///
    /// The pin builds this in the HTTP module's constructor and hands it to both
    /// of its clients (158-164, 199-205), so it is the HTTP module's alone: the
    /// XML-RPC module reads no proxy key and its outbound send is unaffected.
    pub proxy: Option<ProxyRoute>,
}

/// Read the two modules' configuration out of the region's server ini, the way
/// the pin's two `Initialise` methods read it.
///
/// `server` is the region's own resolved configuration — the merged
/// `RegionServerDefaults.ini` under the region's own file — which is the
/// `IConfigSource` the pin's module loader hands `Initialise`. `now_seconds` is
/// the clock the filter's exception refresh is timed from, standing in for the
/// pin's `TimeProvider`.
///
/// # Errors
///
/// [`InstallError::Config`] when a key the pin reads without a catch holds a
/// value that is not the type it reads, or when either `[Startup]` proxy key
/// carries a value [`ProxyRoute::read`] refuses — which is every value the pin's
/// own `WebProxy` constructor would have thrown out of `Initialise`.
pub fn read(server: &Config, now_seconds: i64) -> Result<OutboundRead, InstallError> {
    // `[Startup]`, the two proxy keys, read first because the pin reads them
    // first (`HttpRequestModule.cs` 100-114, before `[Network]` at 117). A value
    // the pin's `WebProxy` constructor refuses throws out of `Initialise` here
    // too, so it is the install's failure and not one request's.
    let proxy = ProxyRoute::read(
        server.get("Startup", "HttpProxy"),
        server.get("Startup", "HttpProxyExceptions"),
    )
    .map_err(|error| InstallError::Config(error.to_string()))?;
    let mut http = HttpConfig::pin_defaults(now_seconds);
    // `[Network]`, the three filter keys and the body cap. The filter's
    // constructor (126-155) guards an absent section, so an absent section or an
    // absent key leaves the pin's own value and nothing here can refuse.
    if let Some(text) = server.get("Network", "OutboundDisallowForUserScripts") {
        http.blacklist = text.to_owned();
    }
    if let Some(text) = server.get("Network", "OutboundDisallowForUserScriptsExcept") {
        http.except = text.to_owned();
    }
    if let Some(text) = server.get(
        "Network",
        "OutboundDisallowForUserScriptsExceptRefreshMinutes",
    ) {
        http.refresh_minutes = int(
            text,
            "Network",
            "OutboundDisallowForUserScriptsExceptRefreshMinutes",
        )?;
    }
    if let Some(text) = server.get("Network", "HttpBodyMaxLenMAX") {
        http.body_max = int(text, "Network", "HttpBodyMaxLenMAX")?;
    }
    // `[ScriptsHttpRequestModule]`, the six keys `Initialise` reads inside the
    // `httpConfig is not null` branch (122-137). The whole section is optional
    // there: an absent one leaves every field at its initial and skips the
    // timeout's clamp, and one that carries the key is clamped.
    // [`ScriptHttp::new`] applies the clamp (200-60000) either way, so a region
    // that carries no section keeps 30000 and one that carries it is clamped, as
    // the pin does.
    if let Some(text) = server.get("ScriptsHttpRequestModule", "MaxPoolThreads") {
        http.max_threads = int(text, "ScriptsHttpRequestModule", "MaxPoolThreads")?;
    }
    if let Some(text) = server.get("ScriptsHttpRequestModule", "PrimRequestsBurst") {
        http.prim_burst = number(text, "ScriptsHttpRequestModule", "PrimRequestsBurst")?;
    }
    if let Some(text) = server.get("ScriptsHttpRequestModule", "PrimRequestsPerSec") {
        http.prim_per_sec = number(text, "ScriptsHttpRequestModule", "PrimRequestsPerSec")?;
    }
    if let Some(text) = server.get("ScriptsHttpRequestModule", "PrimOwnerRequestsBurst") {
        http.owner_burst = number(text, "ScriptsHttpRequestModule", "PrimOwnerRequestsBurst")?;
    }
    if let Some(text) = server.get("ScriptsHttpRequestModule", "PrimOwnerRequestsPerSec") {
        http.owner_per_sec = number(text, "ScriptsHttpRequestModule", "PrimOwnerRequestsPerSec")?;
    }
    if let Some(text) = server.get("ScriptsHttpRequestModule", "RequestsTimeOut") {
        http.timeout_ms = int(text, "ScriptsHttpRequestModule", "RequestsTimeOut")?;
    }
    let mut xmlrpc = XmlRpcConfig::new(port_from(server), now_seconds);
    // The module's own filter reads the same three keys as the HTTP module's
    // (`XMLRPCModule.cs` 124), so it carries the same list.
    xmlrpc.outbound.blacklist = http.blacklist.clone();
    xmlrpc.outbound.except = http.except.clone();
    xmlrpc.outbound.refresh_minutes = http.refresh_minutes;
    Ok(OutboundRead {
        http,
        xmlrpc,
        proxy,
    })
}

/// Nini `GetInt` over the stored text, refusing what the pin's throw would have
/// refused. The rule is the one `config.rs`'s `csharp_int` uses and the probe in
/// [docs/found/Q460.md](../../../docs/found/Q460.md) measured.
fn int(text: &str, section: &str, key: &str) -> Result<i32, InstallError> {
    ferroan_services::parse_i32(text)
        .ok_or_else(|| InstallError::Config(format!("{section}.{key} is not an integer")))
}

/// Nini `GetFloat` over the stored text: the same trimmed text and the same
/// runtime parse as [`int`], over a finite single-precision number. A `NaN` or
/// an infinity parses and is then refused, because a rate the pin carries as
/// `NaN` refuses every token and a rate Ferroan carried as `NaN` would refuse
/// none of them — the refusal is the reading that keeps the throttle a throttle.
fn number(text: &str, section: &str, key: &str) -> Result<f32, InstallError> {
    let parsed: f32 = text
        .trim()
        .parse()
        .map_err(|_| InstallError::Config(format!("{section}.{key} is not a number")))?;
    if !parsed.is_finite() {
        return Err(InstallError::Config(format!(
            "{section}.{key} is not a finite number"
        )));
    }
    Ok(parsed)
}

/// Why the install did not happen.
#[derive(Debug, thiserror::Error)]
pub enum InstallError {
    /// A configuration key the pin reads without a catch holds a value that is
    /// not the type it reads (`HttpRequestModule.cs` 117-137). The pin's module
    /// load throws and its region does not start; the install here is refused and
    /// `stage_environment` warns, so the region starts without the two doors.
    #[error("the script outbound configuration was refused: {0}")]
    Config(String),
    /// The outbound filter refused the configured list: an entry past
    /// [`ferroan_outbound::FILTER_ENTRY_CAP`], a value past
    /// [`ferroan_outbound::VALUE_BYTE_CAP`] or a host past
    /// [`ferroan_outbound::HOST_BYTE_CAP`]. The readout has already named which,
    /// under the `script-http` route, because `ferroan_outbound` reports it.
    #[error("the outbound URL filter refused the configured list")]
    Filter,
    /// The frame refused the install: its worker is stopped, so the region is
    /// already closing.
    #[error("the scene frame refused the door: {0}")]
    Frame(#[from] ferroan_scene::TerrainError),
}

/// Seconds since the epoch, the wall clock the module's throttle and the
/// filter's exception refresh read, and the clock a region installs the doors
/// with. The pin's `TimeProvider` is the host clock for a region that injects no
/// other.
#[must_use]
pub fn now_seconds() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX)
        })
}

/// The pin's failure shape: no status, and the empty message the module's bare
/// `catch` (`HttpRequestModule.cs` 690-693) completes as 499 with the empty
/// text. Every arm below that cannot reach a socket answers this, and none of
/// them invents a message the pin does not carry.
fn wire_failure() -> HttpWireResult {
    HttpWireResult::Failure {
        status_code: None,
        message: String::new(),
    }
}

/// The exception hostnames in rotation: each name with its own index, starting at
/// `cursor` and wrapping around the list, so a batch that stops where the shared
/// wait ended resumes at the name after the last one it asked. The indices are
/// absolute in the list, which is what lets [`WireTransport::exception_cursor`]
/// record where the rotation stopped; an empty list yields nothing.
fn exception_rotation(hosts: &[String], cursor: usize) -> impl Iterator<Item = (usize, &String)> {
    (0..hosts.len()).map(move |offset| {
        let index = (cursor + offset) % hosts.len();
        (index, &hosts[index])
    })
}

/// The production wire: the pin's `ConnectToAllowedAddress` over
/// [`ScriptHttp::connect`]'s decision, and then the request the pin's two shared
/// `HttpClient`s would send.
///
/// It runs on the door's worker thread, one job at a time, and holds the module
/// lock only for the decision — the socket is opened outside it, as
/// `script_http_door.rs`'s `run_wire` requires.
struct WireTransport {
    module: Arc<Mutex<ScriptHttp>>,
    dns: Dns,
    /// Where the exception-hostname rotation left off: the index of the next name
    /// a due batch asks, advancing with every name asked and wrapping. The pin
    /// awaits each configured name in turn (`OutboundUrlFilter.cs` 379-419) and
    /// puts no wait on any of them; this walk is bounded, so a name the shared
    /// moment skips would otherwise be passed over by every batch, because the
    /// filter advances the refresh deadline whenever the batch answered anything
    /// and each batch would restart at the same first name. The cursor is what
    /// gives a skipped name its turn on the batch after it.
    exception_cursor: usize,
    /// The operator's `[Startup] HttpProxy` route, or `None` when the key carries
    /// nothing. Held for the life of the wire: the pin's handler is built once
    /// with its proxy (`HttpRequestModule.cs` 158-164) and every request through
    /// it takes the same route, so a route here cannot change under a request.
    proxy: Option<ProxyRoute>,
    /// Set by [`ScriptOutboundDoors::close`]. A send that starts after it
    /// answers the pin's failure shape without touching the wire, so the region's
    /// stop is not held by a request the region no longer serves.
    stop: Arc<AtomicBool>,
    /// One current-thread runtime, built with the door and dropped with it. The
    /// worker is a plain `std::thread`, so this is the only runtime it has and no
    /// task outlives a request.
    runtime: tokio::runtime::Runtime,
}

impl WireTransport {
    /// The pin's `SendRequest` for one wire: judge the whole answer set, then
    /// connect to the addresses the filter allowed, then read the answer within
    /// the prefix the script configured.
    ///
    /// The module lock is taken **once**, for the two gates and the settings, and
    /// never across a lookup: every name this needs is resolved in [`Self::snapshot`]
    /// and [`Self::clock_and_due`] before or after it. The frame loop's
    /// `outbound_allowed` waits on that same lock for its own pre-check, so a
    /// `getaddrinfo` inside it would put the network back on the frame loop, which
    /// is the one thing this row exists to keep off.
    fn run(&mut self, wire: HttpWire) -> HttpWireResult {
        if self.stop.load(Ordering::Acquire) {
            return wire_failure();
        }
        let Some(parts) = parse_http_url(&wire.url) else {
            // Not a URI `System.Uri` accepts. The pin's walk throws on such a
            // text rather than reaching the handler, so a wire that arrives here
            // is one the module assembled from a URL its own parse rejected; the
            // pin's catch answers 499 with the exception's text, and this row
            // does not invent one.
            return wire_failure();
        };
        let (due, hosts) = self.clock_and_due();
        let snapshot = self.snapshot(&parts.host, due, &hosts);
        let host = parts.host.clone();
        // The `Dns` the gates and the refresh are judged on: the operator's map is
        // kept and still answers first, the resolver answers the names
        // [`Self::snapshot`] resolved and nothing else, and every other name
        // answers empty without a lookup. Both gates therefore agree on one set of
        // answers, which is what the pin's second judgement is for anyway, and
        // neither can reach the host's resolver from under the lock.
        let judged = self.dns.clone().with_resolver(Arc::new(move |name: &str| {
            snapshot.get(name).cloned().unwrap_or_default()
        }));
        // The route this request takes, when one carries it. `IsBypassed` decides
        // it against the request's own text — the scheme, the host and a port
        // only when it is not the scheme's default — and the bypass list is the
        // operator's own, so a request to loopback or to a target an exception
        // entry matches goes to its target and the connect step judges that
        // target; every other request goes to the route and the connect step
        // answers `Connect::Proxy`. `GoesToTarget` (`OutboundUrlFilter.cs`
        // 499-509) is the pin's own test and [`ScriptHttp::connect`] runs it, so
        // this names the route and lets the module say whether the request is the
        // route's own target.
        let route = self
            .proxy
            .as_ref()
            .filter(|proxy| proxy.carried(&parts))
            .map(|proxy| (proxy.host(), proxy.port()));
        let (refused, verdict, settings) = {
            let mut module = self
                .module
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            (
                // The pin's first gate, `CheckAllowed` over the whole answer set
                // (`OutboundUrlFilter.cs` 432-465), which `LSLSystemAPI.cs` 15071
                // runs before the request is started at all: a name with one
                // permitted and one refused IPv4 answer is refused there and never
                // reaches a socket, while `ConnectToAllowedAddress`'s own walk
                // would skip the refused answer and connect to the permitted one.
                // `Some(true)` is the lookup failure the pin's catch allows
                // (445-449) and `None` a text the parse does not judge, which
                // cannot reach here: the URL parsed above.
                //
                // This gate runs for a request the route carries too, and it is
                // the **only** gate that does. `ApplyTo`'s contract (526-531) is
                // that "a connection to a proxy is left alone: the proxy looks the
                // target up itself, so there is no target address to judge, and
                // the early `CheckAllowed` check is all that applies to a request
                // the proxy carries".
                matches!(module.check_allowed(&wire.url, &judged), Some(false)),
                module.connect(
                    &wire.url,
                    route.map(|(name, _)| name),
                    route.map(|(_, port)| port),
                    &judged,
                ),
                module.settings(),
            )
        };
        if refused {
            // The refusal's own sentence (`OutboundUrlFilter.cs` 605: "Request to
            // {0} disallowed by filter"), which the module's `apply_exception`
            // completes as the pin's `finally` does. No socket is opened. The pin
            // gives this at the script's call rather than as an event, which is the
            // shape `docs/found/Q843.md` records as deferred.
            return HttpWireResult::Failure {
                status_code: None,
                message: format!("Request to {host} disallowed by filter"),
            };
        }
        let (addresses, via): (Vec<u32>, Option<&ProxyRoute>) = match verdict {
            Some(Connect::Addresses(addresses)) => (addresses, None),
            // The connect step's own refusal, unreachable behind the gate above:
            // a whole set the gate allowed has an allowed IPv4 answer, and the
            // walk cannot then find none. Kept as the step's own shape.
            Some(Connect::Refused(message)) => {
                return HttpWireResult::Failure {
                    status_code: None,
                    message,
                };
            }
            // `Connect::Proxy`: the endpoint is the route's and not the target's,
            // so `ConnectToAllowedAddress` 578-580 hands it to the proxy connector
            // and the target's answers are never walked. There is no address to
            // pin here and no empty-list guard to answer: the route looks the
            // target up itself, which is what `ApplyTo`'s contract says it does.
            Some(Connect::Proxy) => (Vec::new(), self.proxy.as_ref()),
            // `None` is a name the resolver could not answer, which the pin raises
            // as the resolver's own `HttpRequestException` and its catch completes
            // as 499 with the empty text.
            None => return wire_failure(),
        };
        self.fetch(&host, parts.port, &addresses, settings, via, &wire)
    }

    /// The module's clock, and the two questions the resolution below has to
    /// answer: whether the operator's exception hostnames are due to be resolved
    /// again, and which they are.
    ///
    /// Nothing here can block. It is the one place [`WireTransport`] takes the
    /// module lock outside the gates, and it takes it to read the filter's own
    /// deadline rather than to keep one beside it.
    fn clock_and_due(&mut self) -> (bool, Vec<String>) {
        let mut module = self
            .module
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        module.set_now(now_seconds());
        (module.exception_refresh_due(), module.exception_hosts())
    }

    /// The answers the two gates and the refresh are judged on, taken **outside**
    /// the module lock: the request's own host, and — when the operator's exception
    /// list carries a hostname and the refresh that will use them is due — each of
    /// those hostnames.
    ///
    /// The exception hostnames are here because `Filter::refresh` resolves them
    /// through the [`Dns`] it is handed (`OutboundUrlFilter.cs` 394-401), and the
    /// [`Dns`] handed under the lock is this snapshot. A refresh triggered by one
    /// request would otherwise find every exception hostname unanswered, keep the
    /// addresses the region started with and write the next deadline, so the
    /// operator's exceptions would name the old addresses for the life of the
    /// region and the replacement would never be reached.
    ///
    /// The batch shares one moment, [`DNS_WAIT`], and a name whose turn comes after
    /// it is not asked for: the refresh keeps the addresses it holds for that name,
    /// which is what the pin does when a lookup fails (400-403), and the next
    /// request asks again — from [`Self::exception_cursor`], not from the head of
    /// the list. One name is exempt, the rotation's first, and the reason is the
    /// second half of the rotation below. Without the shared moment the batch would
    /// cost [`DNS_WAIT`] per exception hostname, and the list is bounded by
    /// `ferroan_outbound::FILTER_ENTRY_CAP` entries rather than by a count this row
    /// chooses. Every question is itself under [`DNS_WAIT`] on the shared resolver
    /// thread, so the batch costs at most the request's own question, one moment and
    /// the one name the rotation guarantees.
    ///
    /// The rotation is what keeps the bound from becoming a starvation, and it has
    /// two halves. The filter advances the refresh deadline whenever the batch
    /// answered anything, so a batch that ends at the shared moment with names left
    /// would meet the same first name every time and a later name whose resolution
    /// outlasts the wait would keep its stale address for as long as the wait
    /// outlasts it; the cursor is the first half. The second half is the exemption
    /// above, and it exists because the cursor moves only for a name actually
    /// asked: the request's own host is resolved before the loop and is bounded by
    /// its own wait and not by this moment, so a destination whose resolution keeps
    /// running past the wait would otherwise end every due batch at the loop's
    /// first check, the cursor would never move, and a healthy exception would hold
    /// its old address for the life of the region while the filter spent its
    /// interval on a snapshot carrying none of the list.
    fn snapshot(
        &mut self,
        host: &str,
        due: bool,
        hosts: &[String],
    ) -> BTreeMap<String, Vec<IpAnswer>> {
        self.snapshot_until(host, due, hosts, Instant::now() + DNS_WAIT)
    }

    /// [`Self::snapshot`] under a moment a test chooses, so the shared wait can be
    /// outlasted by a resolver without the test living [`DNS_WAIT`].
    fn snapshot_until(
        &mut self,
        host: &str,
        due: bool,
        hosts: &[String],
        deadline: Instant,
    ) -> BTreeMap<String, Vec<IpAnswer>> {
        let mut snapshot = BTreeMap::new();
        snapshot.insert(host.to_owned(), self.dns.lookup(host).unwrap_or_default());
        if !due {
            return snapshot;
        }
        let mut asked_a_name = false;
        for (index, name) in exception_rotation(hosts, self.exception_cursor) {
            // The rotation's first name gets its turn whatever the request's own
            // host spent, so the cursor always advances. Without this the
            // destination's question — which runs before the loop and is bounded
            // by its own [`DNS_WAIT`] and not by this moment — could end every
            // due batch here, and a hostname whose resolution keeps outlasting
            // the wait would hold its stale address for the life of the region.
            if asked_a_name && Instant::now() >= deadline {
                break;
            }
            asked_a_name = true;
            snapshot.insert(name.clone(), self.dns.lookup(name).unwrap_or_default());
            self.exception_cursor = index + 1;
        }
        snapshot
    }

    /// The request itself: the pin's two clients with `AllowAutoRedirect =
    /// false`, `AutomaticDecompression = None`, `UseCookies = false`,
    /// `ConnectionClose = true`, `ExpectContinue = false`, `Timeout` and
    /// `MaxResponseContentBufferSize = 2 * HttpBodyMaxLenMAX`
    /// (`HttpRequestModule.cs` 139-215), over a socket pinned to the addresses the
    /// filter allowed — or, when `via` carries the route, over a socket to the
    /// route, which is what the pin's handler does with `Proxy` set (159-164).
    ///
    /// `addresses` is never empty when `via` is `None`: [`Connect::Addresses`]
    /// carries at least one, and an empty list would leave `reqwest` to resolve the
    /// name itself, which is the one thing the pin's connect step never lets
    /// happen. When `via` is `Some` the list is empty by design and the route
    /// resolves the name, so the guard is the route's and not the list's.
    fn fetch(
        &self,
        host: &str,
        port: u16,
        addresses: &[u32],
        settings: ClientSettings,
        via: Option<&ProxyRoute>,
        wire: &HttpWire,
    ) -> HttpWireResult {
        let mut builder = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_millis(
                u64::try_from(settings.timeout_ms.max(0)).unwrap_or(0),
            ));
        // `UseCookies = false` (146, 186) is reqwest's state with the `cookies`
        // feature off, which this workspace does not enable, so there is no cookie
        // store to disable and no call to make.
        //
        // The route: `shhnc.UseProxy = false` with no `Proxy` when the pin's
        // `proxy` is null (158-164), and `Proxy` with `UseProxy = true` when it is
        // not. `Proxy::all` is reqwest's own `UseProxy` with one address for every
        // scheme, and setting it also keeps `reqwest` from reading the environment,
        // which the pin's handler never does either: its route comes from the two
        // `[Startup]` keys and from nothing else.
        match via {
            Some(route) => match reqwest::Proxy::all(route.url()) {
                Ok(proxy) => builder = builder.proxy(proxy),
                Err(_) => return wire_failure(),
            },
            None => builder = builder.no_proxy(),
        }
        if !wire.verify {
            // `HttpVerifyCert = false` selects the pin's no-cert client, whose
            // validation callback masks both `RemoteCertificateChainErrors` and
            // `RemoteCertificateNameMismatch` (153-157) and so accepts every
            // certificate. Ferroan's rustls has one switch for both, and this is
            // the one that matches.
            builder = builder.danger_accept_invalid_certs(true);
        }
        if via.is_none() {
            if addresses.is_empty() {
                return wire_failure();
            }
            // The connect callback's verdict, pinned: the client can reach the
            // addresses the filter allowed and no other, in the resolver's order,
            // so a name whose answers change between the judgement and the connect
            // cannot move the connection. The port comes from the URL, as reqwest
            // documents.
            //
            // Every allowed address goes in and not only the first. The pin walks
            // them in order at `OutboundUrlFilter.cs` 588-604 and returns the first
            // connection that opens, so a service whose first address is closed and
            // whose second serves is reached there and has to be reached here. The
            // client's pool walks the list the same way (`hyper-util` 0.1.21's
            // `ConnectingTcpRemote::connect`, which tries each address in order and
            // keeps only the first error), and it walks it for the **connection**
            // alone: the request is sent once, over the stream that connected. That
            // is the pin's own limit — `ConnectToAllowedAddress` retries the connect
            // step and nothing above it, so a request that reached a server and
            // then failed is not retried on the next address.
            let sockets: Vec<SocketAddr> = addresses
                .iter()
                .map(|address| SocketAddr::from((std::net::Ipv4Addr::from(*address), port)))
                .collect();
            builder = builder.resolve_to_addrs(&host.to_ascii_lowercase(), &sockets);
        }
        let client = match builder.build() {
            Ok(client) => client,
            Err(_) => return wire_failure(),
        };
        let method = match reqwest::Method::from_bytes(wire.method.as_bytes()) {
            Ok(method) => method,
            Err(_) => return wire_failure(),
        };
        let mut builder_request = client.request(method, wire.url.as_str());
        for (name, value) in &wire.request_headers {
            builder_request = builder_request.header(name.as_str(), value.as_str());
        }
        for (name, value) in &wire.content_headers {
            // The length is the body's own, and setting it beside the body would
            // put two on the wire. Every other assembled content header goes
            // through as the walk assembled it.
            if name.eq_ignore_ascii_case("content-length") {
                continue;
            }
            builder_request = builder_request.header(name.as_str(), value.as_str());
        }
        if !wire.body.is_empty() {
            builder_request = builder_request.body(wire.body.clone().into_bytes());
        }
        // The call is *inside* the block, not only the await: `RequestBuilder::send`
        // builds the request's timeout with `tokio::time::sleep` before it returns a
        // future (`reqwest-0.12.28/src/async_impl/client.rs` 2634), so calling it
        // outside a runtime context panics on the worker thread and the request
        // never reaches the wire. `block_on` on the future alone is not enough.
        let mut response = match self
            .runtime
            .block_on(async move { builder_request.send().await })
        {
            Ok(response) => response,
            // The pin's connect step throws `HttpRequestException("Connection
            // failed", lastError)` (`OutboundUrlFilter.cs` 607) when every
            // permitted answer failed to connect, and `SocketsHttpHandler` wraps
            // whatever a connect callback throws in an `HttpRequestException`
            // whose message is that exception's own plus the endpoint out of the
            // request's URI, `"{message} ({host}:{port})"`. `HttpRequestModule.cs`
            // 684-688 then reports `Unwrap(e).Message`, and `Unwrap`
            // (OutboundUrlFilter.cs 48-50) picks the inner exception only when it
            // is a filter refusal, so a connection failure reaches the script as
            // the wrapped text with the 499 a null `StatusCode` gives. Every shape
            // is a row of `fixtures/proxy-bypass/bypass.txt`, which
            // `cargo xtask proxy-bypass-oracle verify` rebuilds on the runtime the
            // file names: `CONNECT SENTENCE` answers `Connection failed
            // (127.0.0.1:1)` for the 607 sentence, `CONNECT REFUSAL` answers the
            // bare refusal for the 605 one because there `Unwrap` finds the
            // refusal itself, and `CONNECT MARKER` answers `marker-text
            // (127.0.0.1:1)` for a throw that is no `HttpRequestException` at all.
            //
            // A timeout is not this. `HttpClient.Timeout` — which `RequestsTimeOut`
            // sets and which covers the connect — raises a `TaskCanceledException`,
            // not an `HttpRequestException`, so it falls to the bare catch below and
            // the response carries no text; `reqwest` reports a connect timeout
            // through both predicates, so the timeout is excluded first.
            //
            // A failed TLS handshake is classified by `reqwest` as a connect error
            // and so carries this sentence, where the pin would carry the
            // handshake's own text; `docs/found/Q843.md` records that.
            //
            // A route's own failure is a divergence recorded here and not
            // reproduced. When the request is carried, the pin's callback connects
            // through `ConnectProxy` (478-491), which disposes the socket and
            // **rethrows the socket's own exception** rather than raising
            // `HttpRequestException("Connection failed", ..)`. That rethrow does not
            // escape the catch at 684, as this file first recorded: the handler
            // wraps it the way it wraps anything else a callback throws, so the pin
            // answers 499 with the socket error's own wording and the endpoint, and
            // `CONNECT MARKER` is the row that witnesses a wrap over a throw that
            // is no `HttpRequestException`. Ferroan answers [`wire_failure`] here,
            // 499 with no text, because that wording is the operating system's own
            // for a socket error and varies between machines; D-Q843 records the
            // divergence and what reproducing it would take.
            Err(error) if via.is_none() && !error.is_timeout() && error.is_connect() => {
                return HttpWireResult::Failure {
                    status_code: None,
                    message: format!("Connection failed ({host}:{port})"),
                };
            }
            // Anything else is the pin's bare catch (690-693): a timeout the
            // handler's own `Timeout` raises is a `TaskCanceledException`, which
            // is not an `HttpRequestException`, so `Status` is left where it was —
            // unset, before the send — and the `finally`'s zero arm completes it as
            // 499 with the empty text.
            Err(_) => return wire_failure(),
        };
        let status = i32::from(response.status().as_u16());
        let location = response
            .headers()
            .get(reqwest::header::LOCATION)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        let content_length = response
            .content_length()
            .and_then(|len| i64::try_from(len).ok());
        // The pin's read (`HttpRequestModule.cs` 646-680). `ResponseHeadersRead`
        // returns with the headers and the body unread, `Status` is set at 651
        // **before** a byte is read, and 664 gives the reader
        // `maxBytes = (len < 0 || len > HttpBodyMaxLen) ? HttpBodyMaxLen : len` —
        // the script's own configured prefix and no more, whatever the stream
        // holds. So a 65,536-byte reply to a request whose `HttpBodyMaxLen` is
        // the default 2048 is answered 201 with 2,048 bytes at the pin. Reading to
        // the end of the stream instead, and refusing past
        // `MaxResponseContentBufferSize` (172, 210), answered 499 with nothing:
        // the buffer is the handler's ceiling on a body the reader was never going
        // to ask for, and it is not this read's bound.
        //
        // `settings.response_buffer` is still the port of that ceiling and is left
        // on the settings the module reports; nothing here reads it, because the
        // read stops at the prefix the script configured and the ceiling can only
        // be crossed by a prefix the walk clamped past it, which 386-393 does not.
        let cap = read_cap(content_length, wire.max_len);
        let mut body = Vec::new();
        // The pin assigns `ResponseBody` only after the read loop completes
        // (`HttpRequestModule.cs` 676), and a stream error escapes that loop into
        // the bare catch, so an interrupted body arrives as no body at all: the
        // status stays what 651 set and the script reads an empty one. A reference
        // run at runtime 10.0.12 measured it — a 201 declaring 100 bytes and
        // closing after `abc` came back with status 201 and no body — so the
        // partial bytes below are dropped on an interrupt rather than delivered as
        // a success. A clean end of stream leaves them in: that is the pin's
        // partial body, delivered.
        let mut interrupted = false;
        while body.len() < cap {
            match self.runtime.block_on(response.chunk()) {
                Ok(None) => break,
                Err(_) => {
                    interrupted = true;
                    break;
                }
                Ok(Some(chunk)) => {
                    let room = cap - body.len();
                    body.extend_from_slice(&chunk[..chunk.len().min(room)]);
                }
            }
        }
        HttpWireResult::Response {
            status,
            location,
            body: if interrupted {
                String::new()
            } else {
                String::from_utf8_lossy(&body).into_owned()
            },
            content_length,
        }
    }
}

/// The production wire over one HTTP module, one name lookup and the operator's
/// proxy route: the connect-time filter's verdict on every hop, then the request
/// to the address that verdict judged, or to the route when one carries it.
///
/// [`ScriptOutboundDoors::install`] builds one and hands it to the door's
/// worker. It is public for two callers that need the same wire without a
/// region. The first is a test of the connect-time filter itself, which no
/// end-to-end case reaches: an address the list refuses is answered by the
/// module's early `check_allowed` before the worker calls the wire at all, so the
/// socket-level guard needs a caller that goes straight to it. The second is the
/// row that mounts the XML-RPC listener, which builds `llSendRemoteData`'s
/// outbound send over this same wire — see `send_transport` below.
///
/// # Errors
///
/// [`InstallError::Config`] when the current-thread runtime does not start.
pub fn wire(
    module: Arc<Mutex<ScriptHttp>>,
    dns: Dns,
    stop: Arc<AtomicBool>,
    proxy: Option<ProxyRoute>,
) -> Result<impl FnMut(HttpWire) -> HttpWireResult + Send + 'static, InstallError> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| {
            InstallError::Config(format!("the wire runtime did not start: {error}"))
        })?;
    let mut transport = WireTransport {
        module,
        dns,
        exception_cursor: 0,
        proxy,
        stop,
        runtime,
    };
    // The door takes a closure and calls it on its own worker thread, one job at
    // a time; the transport is the state that closure holds.
    Ok(move |wire: HttpWire| transport.run(wire))
}

/// The XML-RPC module's outbound transport for `llSendRemoteData`.
///
/// [`RemoteDataDoor::send`](ferroan_scene::remote_data::RemoteDataDoor::send) is
/// synchronous and the module completes the send with the transport's answer
/// where it stands, so a transport that did the work here would put the wire on
/// the frame loop — which D6 and [AGENTS.md](../../../AGENTS.md) §6 forbid. Q568
/// left this seam open with the choice named ("the row that mounts a transport
/// has to block in `send` or widen it", `docs/found/Q568.md`), and widening it is
/// that row's: it changes the module's API and the door's contract, not this one.
///
/// So the door is installed, every remote-data path but this one works, and this
/// one answers the pin's failure shape — the `Sdata` its `SendRequest` catch
/// (783-788) turns into a failed send — with a line in the log the first time, so
/// an operator can tell a refused send from one the grid took. The pin's own
/// filter still runs on the send's pre-check
/// ([`XmlRpcDoor::send`]'s outbound gate over the HTTP module), so a refused
/// destination is refused here for the same reason it would be refused on the
/// wire.
fn send_transport(
    reported: Arc<AtomicBool>,
) -> impl FnMut(OutboundCall) -> OutboundResult + Send + 'static {
    move |call: OutboundCall| {
        if !reported.swap(true, Ordering::AcqRel) {
            tracing::warn!(
                "ferroan-region: llSendRemoteData to {} has no outbound wire in this region, so \
                 the send is refused; the row that widens RemoteDataDoor::send owns it \
                 (docs/found/Q568.md), and the rest of the remote-data door is installed",
                call.dest
            );
        }
        OutboundResult::Failed(String::new())
    }
}

/// The region's two outbound script doors (Q843): the HTTP-request door and the
/// remote-data door, built from the region's configuration and installed on the
/// frame by [`ScriptOutboundDoors::install`], ended by [`Self::close`].
///
/// Both doors go on before the script walk starts an item, for the reason the
/// chat sink and the instant-message route are installed there: the walk's first
/// started item can call `llHTTPRequest` or `llOpenRemoteDataChannel` on its
/// first drive, and a door installed after it answers the pin's null-module case
/// for exactly the calls this row exists to serve.
pub struct ScriptOutboundDoors {
    /// The frame the doors were installed on, held so [`Self::close`] can take
    /// them off it.
    frame: Option<Arc<TerrainFrame>>,
    /// The HTTP door, held strongly so its worker is not the frame's alone.
    http: Option<Arc<ScriptHttpRequestDoor>>,
    /// The remote-data door, held strongly for the same reason.
    remote: Option<Arc<XmlRpcDoor>>,
    /// The stop flag both transports read.
    stop: Arc<AtomicBool>,
    /// The XML-RPC module, held for [`Self::xmlrpc`]. The door holds its own
    /// `Arc`, so this is a second handle and not the only one.
    xmlrpc: Option<Arc<XmlRpcModule>>,
    /// The XML-RPC module's port, for the readout and the tests.
    xmlrpc_port: i32,
}

impl ScriptOutboundDoors {
    /// Build both modules from `server` and install both doors on `frame`.
    ///
    /// `dns` is the name lookup **both doors'** filter pre-checks use, and it is
    /// the map alone: a test or a recording's harness fills it and a shipped
    /// region starts it empty, because a pre-check runs on the frame loop, which
    /// answers the script thread's scene calls (`frame.rs` 12795-12819) and may
    /// not wait on the network. `resolver` is [`system_resolver`] for a shipped
    /// region and `None` for a test. It is attached in two places and nowhere
    /// else. The first is the HTTP wire's own lookup, which runs on the wire's
    /// worker thread. The second is this function's construction of the two
    /// modules, where `Filter::new` resolves a hostname entry in either operator
    /// list and a name it cannot answer contributes nothing to that list for the
    /// life of the region. Neither module keeps the `Dns`, so no resolver outlives
    /// `install` and none can reach the frame loop.
    ///
    /// What the map alone costs the pre-check is one case's shape. A name the map
    /// does not carry is no longer refused by it — [`Dns::lookup`] answers
    /// `Err(())`, which `CheckAllowed`'s catch allows — so the request starts and
    /// the wire's connect-time filter refuses it, and the script sees a 499
    /// carrying the filter's sentence rather than the empty key and the shout a
    /// pre-check refusal gives. No address the list refuses is reached either way,
    /// which is what the pin's second judgement is for. A literal and a name the
    /// map carries keep the pin's exact shape, and so does every case the pin's
    /// own fixtures witness. Restoring the name case needs the pre-check's answer
    /// deferred the way Q376's notecard read defers one, which widens
    /// `HttpRequestDoor`; that is a scene row and not this one.
    ///
    /// The wire then resolves the request's own host **before** it takes the module
    /// lock, because the frame loop's pre-check waits on that same lock: a blocking
    /// lookup held inside it would put the network back on the frame loop by
    /// contention rather than by call. [`Self::close`] is the end of every handle
    /// this builds, including the ones an install that failed halfway leaves.
    ///
    /// `now_seconds` is the clock the filter's exception refresh is timed from.
    ///
    /// # Errors
    ///
    /// As [`read`], plus [`InstallError::Filter`] when the configured list is
    /// past a bound and [`InstallError::Frame`] when the frame refuses the
    /// install.
    pub async fn install(
        frame: &Arc<TerrainFrame>,
        server: &Config,
        dns: Dns,
        resolver: Option<Resolver>,
        now_seconds: i64,
    ) -> Result<Self, InstallError> {
        let read = read(server, now_seconds)?;
        // The route is taken before the two modules are built out of `read`, which
        // moves its `xmlrpc` field: the pin builds its `WebProxy` in the HTTP
        // module's constructor (100-114) and hands it to both clients, so it is
        // read with the rest of the module's configuration and held by the wire
        // alone. The XML-RPC module reads no proxy key.
        let proxy = read.proxy.clone();
        // The operator's map plus the host's resolver. Both modules' filters are
        // built over it and not over the map alone, because `Filter::new` resolves
        // a **hostname** entry in either list and a name it cannot answer
        // contributes nothing at all: a `Disallow` host the map does not carry
        // would then be allowed by the first gate, and `Filter::refresh` re-walks
        // only the except list's hosts and never the endpoints a hostname resolved
        // into, so nothing would catch it later. Neither module keeps the `Dns` —
        // both pass it to `Filter::new` and hold only what it parsed — so this is
        // the one use of a resolver outside the wire, and it runs on the start's
        // own task before `stage_listeners` binds, the way the pin resolves its
        // lists at `Initialise`. Every one of those lookups is under [`DNS_WAIT`]:
        // this is the one place a name the operator's own configuration carries
        // can hold a region's start, and a hostname its resolver does not answer
        // costs one list entry and two seconds rather than the start.
        let resolved = match resolver {
            Some(resolver) => dns.clone().with_resolver(resolver),
            None => dns.clone(),
        };
        // Every module and both doors are built before either goes on the frame,
        // so a configuration the filter refuses cannot leave a door behind.
        let http = Arc::new(Mutex::new(
            ScriptHttp::new(read.http.clone(), &resolved).map_err(|_| InstallError::Filter)?,
        ));
        let xmlrpc =
            Arc::new(XmlRpcModule::new(read.xmlrpc, &resolved).map_err(|_| InstallError::Filter)?);
        let xmlrpc_port = xmlrpc.port();
        let stop = Arc::new(AtomicBool::new(false));
        let reported = Arc::new(AtomicBool::new(false));
        let enforce_caps = ferroan_scripting::EngineThrottles::from_config(server)
            .map(|throttles| throttles.http_in_flight_throttle)
            .unwrap_or(true);
        let http_door = Arc::new(ScriptHttpRequestDoor::new(
            // The door's own copy is the map alone: `outbound_allowed` runs on
            // the frame loop, which answers it for the script thread, and a
            // resolver under the lock the wire holds would be a name lookup on it.
            Arc::clone(&http),
            dns.clone(),
            wire(Arc::clone(&http), resolved, Arc::clone(&stop), proxy)?,
            enforce_caps,
        ));
        let remote_door = Arc::new(XmlRpcDoor::new(
            Arc::clone(&xmlrpc),
            dns,
            send_transport(Arc::clone(&reported)),
            // The world's HTTP module, which Q568's doc left `None` for every
            // region: `llSendRemoteData`'s outbound pre-check
            // (`LSLSystemAPI.cs` 15521-15522) asks it, and with no module the
            // pre-check answers yes (15195). This row mounts one, so the
            // pre-check runs the filter it should.
            Some(Arc::clone(&http)),
        ));
        let mut installed = Self {
            frame: Some(Arc::clone(frame)),
            http: Some(Arc::clone(&http_door)),
            remote: Some(Arc::clone(&remote_door)),
            stop: Arc::clone(&stop),
            xmlrpc: Some(Arc::clone(&xmlrpc)),
            xmlrpc_port,
        };
        let seated = async {
            frame
                .set_http_request_door(Some(Arc::clone(&http_door) as Arc<dyn HttpRequestDoor>))
                .map_err(InstallError::Frame)?
                .wait()
                .await
                .map_err(InstallError::Frame)?;
            frame
                .set_remote_data_door(Some(Arc::clone(&remote_door) as Arc<dyn RemoteDataDoor>))
                .map_err(InstallError::Frame)?
                .wait()
                .await
                .map_err(InstallError::Frame)
        }
        .await;
        if let Err(error) = seated {
            // The first seat can be on the frame, with the worker it spawned
            // running, when the second one fails — a region stopping mid-start
            // answers `Err` from either. `close` takes both back off, raises
            // `stop` so a queued job ends where it stands and ends both
            // transports, and drops the handles. A region that did not start must
            // not leave a door serving behind it: the start's own warning would
            // then report `llHTTPRequest` answering the null module while it was
            // in fact answering requests.
            installed.close().await;
            return Err(error);
        }

        tracing::info!(
            "ferroan-region: script outbound doors installed; the HTTP request module is on and \
             the XML-RPC module is {} on port {xmlrpc_port}",
            if xmlrpc_port > 0 {
                "enabled"
            } else {
                "disabled"
            }
        );
        Ok(installed)
    }

    /// The installed XML-RPC module, for the row that mounts its listener and
    /// for a test that drives an inbound request through the installed door.
    ///
    /// The pin's `PostInitialise` registers `llRemoteData` on
    /// `MainServer.Instance.GetHttpServer(port)` (`XMLRPCModule.cs` 127-140) and
    /// needs this handle to do it; that registration is not installed here, and
    /// [`docs/found/Q843.md`](../../../docs/found/Q843.md) records the row that
    /// owns it. `None` after [`Self::close`], which takes the seat with the
    /// doors.
    #[must_use]
    pub fn xmlrpc(&self) -> Option<&Arc<XmlRpcModule>> {
        self.xmlrpc.as_ref()
    }

    /// The XML-RPC module's port. Zero is the pin's disabled module:
    /// `IsEnabled()` is `m_remoteDataPort > 0` (`XMLRPCModule.cs` 189-192).
    #[must_use]
    pub const fn xmlrpc_port(&self) -> i32 {
        self.xmlrpc_port
    }

    /// The installed remote-data door, for a test that drives an outbound send
    /// through the door a running region installs.
    ///
    /// [`Self::xmlrpc`] hands back the module so the listener row can register
    /// `llRemoteData` on it; this hands back the door so a run can read what the
    /// region itself answers when a script sends, which is the one outbound path
    /// whose transport is not the pin's wire. `None` after [`Self::close`], like
    /// the other two.
    #[must_use]
    pub fn remote(&self) -> Option<&XmlRpcDoor> {
        self.remote.as_deref()
    }

    /// Take both doors off the frame and end them: the end of this row's work
    /// when the region stops.
    ///
    /// The doors leave the frame first, so no scene call still in flight can
    /// start a new request against a door on its way out. Then the stop flag goes
    /// up, and every transport answer after it is the pin's failure shape without
    /// a socket, so a queued job ends where it stands. A request already on the
    /// wire runs to the client's own timeout, the configured `RequestsTimeOut`,
    /// and the join it waits for — when the last handle goes, with the frame — is
    /// kept by that timeout and by [`DNS_WAIT`] on the name lookup that runs
    /// before it, so it is a wait rather than a hang on both halves of the
    /// worker's job. `RequestsTimeOut` alone would not: `WireTransport::run`
    /// resolves the host **before** it builds the client, so a lookup that never
    /// answers is outside the request's timeout and would hold the join for as
    /// long as the resolver takes.
    ///
    /// This is stricter than the pin's `Close()`, which stops the job engine
    /// when the last scene goes (`HttpRequestModule.cs` 243-261, `Stop` at 252)
    /// and does not join it: `Stop` cancels and disposes without joining a
    /// thread (`JobEngine.cs` 96-128), so that worker finishes the job it is on
    /// before it leaves the loop (`JobEngine.cs` 218-261). `script_http_door.rs`
    /// records the difference and the drop that carries the join.
    pub async fn close(&mut self) {
        if let Some(frame) = self.frame.as_ref() {
            for removal in [
                frame.set_http_request_door(None),
                frame.set_remote_data_door(None),
            ] {
                match removal {
                    Ok(pending) => {
                        let _ = pending.wait().await;
                    }
                    Err(error) => tracing::debug!(
                        "ferroan-region: the script outbound door was already off the frame: \
                         {error}"
                    ),
                }
            }
        }
        self.frame = None;
        self.stop.store(true, Ordering::Release);
        self.remote = None;
        self.xmlrpc = None;
        self.http = None;
    }
}

impl Drop for ScriptOutboundDoors {
    fn drop(&mut self) {
        // The synchronous end, for a caller that cannot await: the stop flag goes
        // up so no transport starts a socket, and the handles go. The frame holds
        // its own copies until it drops, and the worker joins with the last of
        // them.
        self.stop.store(true, Ordering::Release);
        self.frame = None;
        self.remote = None;
        self.xmlrpc = None;
        self.http = None;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::MutexGuard;

    /// The pin's own defaults, which is what a region with none of these keys
    /// reads: over no section at all, the module's field initials at
    /// `HttpRequestModule.cs` 72-77 with the two `Initialise` locals at 121 and
    /// 123, and the filter's at `OutboundUrlFilter.cs` 135-138.
    ///
    /// Every figure below is the pin's own literal copied out of those lines and
    /// not [`HttpConfig::pin_defaults`], which is the very table `read` seeds its
    /// own `http` from: comparing the reader against that table compares it with
    /// itself, and would pass whatever the table said.
    #[test]
    fn the_pin_defaults_hold_with_no_section() {
        // `OutboundUrlFilter.cs` 135-136's one literal, copied here for the same
        // reason as every other figure below.
        const PIN_BLACKLIST: &str = "0.0.0.0/8|10.0.0.0/8|100.64.0.0/10|127.0.0.0/8|169.254.0.0/16|172.16.0.0/12|192.0.0.0/24|192.0.2.0/24|192.88.99.0/24|192.168.0.0/16|198.18.0.0/15|198.51.100.0/24|203.0.113.0/24|224.0.0.0/4|240.0.0.0/4|255.255.255.255/32";
        let config = Config::parse("[Startup]\nSomething = 1\n").expect("parses");
        let got = read(&config, 1000).expect("reads");
        // Field by field, because `HttpConfig` carries no `PartialEq` and this
        // row may not add one to a type four rows already read.
        assert_eq!(got.http.timeout_ms, 30_000, "`HttpRequestModule.cs` 123");
        assert_eq!(got.http.max_threads, 8, "`HttpRequestModule.cs` 121");
        assert_eq!(got.http.body_max, 16_384, "`HttpRequestModule.cs` 72");
        assert_eq!(got.http.prim_per_sec, 1.0, "`HttpRequestModule.cs` 74");
        assert_eq!(got.http.prim_burst, 3.0, "`HttpRequestModule.cs` 75");
        assert_eq!(got.http.owner_per_sec, 25.0, "`HttpRequestModule.cs` 76");
        assert_eq!(got.http.owner_burst, 5.0, "`HttpRequestModule.cs` 77");
        assert_eq!(
            got.http.blacklist, PIN_BLACKLIST,
            "`OutboundUrlFilter.cs` 135-136"
        );
        assert_eq!(got.http.except, "", "`OutboundUrlFilter.cs` 137");
        assert_eq!(
            got.http.refresh_minutes, 30,
            "`OutboundUrlFilter.cs` 69, 138"
        );
        assert_eq!(got.http.now_seconds, 1000, "the argument `read` was given");
        assert_eq!(got.xmlrpc.port, 0, "the pin's module starts disabled");
        // The XML-RPC module's own filter reads the same three `[Network]` keys
        // (`XMLRPCModule.cs` 124) and seeds itself from the same table, so with no
        // section it carries the same three figures.
        assert_eq!(got.xmlrpc.outbound.blacklist, PIN_BLACKLIST);
        assert_eq!(got.xmlrpc.outbound.except, "");
        assert_eq!(got.xmlrpc.outbound.refresh_minutes, 30);
    }

    /// `[Network]`, the four keys `HttpRequestModule.cs` 117 and
    /// `OutboundUrlFilter.cs` 144-150 read.
    #[test]
    fn the_network_section_overrides_the_filter_and_the_body_cap() {
        let config = Config::parse(
            "[Network]\n\
             OutboundDisallowForUserScripts = 192.0.2.0/24\n\
             OutboundDisallowForUserScriptsExcept = 192.0.2.7\n\
             OutboundDisallowForUserScriptsExceptRefreshMinutes = 5\n\
             HttpBodyMaxLenMAX = 4096\n",
        )
        .expect("parses");
        let got = read(&config, 0).expect("reads");
        assert_eq!(got.http.blacklist, "192.0.2.0/24");
        assert_eq!(got.http.except, "192.0.2.7");
        assert_eq!(got.http.refresh_minutes, 5);
        assert_eq!(got.http.body_max, 4096);
        // The module's own filter carries the same list, not the pin defaults.
        assert_eq!(got.xmlrpc.outbound.blacklist, "192.0.2.0/24");
        assert_eq!(got.xmlrpc.outbound.except, "192.0.2.7");
        assert_eq!(got.xmlrpc.outbound.refresh_minutes, 5);
        // The keys this section does not carry keep the HTTP module's fields at
        // their initials: `RequestsTimeOut` lives in another section.
        assert_eq!(got.http.timeout_ms, 30_000);
    }

    /// `[ScriptsHttpRequestModule]`, the six keys `HttpRequestModule.cs`
    /// 122-137 read inside the `httpConfig is not null` branch.
    #[test]
    fn the_scripts_http_request_module_section_overrides_the_six_keys() {
        let config = Config::parse(
            "[ScriptsHttpRequestModule]\n\
             MaxPoolThreads = 4\n\
             PrimRequestsBurst = 9.5\n\
             PrimRequestsPerSec = 2.5\n\
             PrimOwnerRequestsBurst = 7.25\n\
             PrimOwnerRequestsPerSec = 30.75\n\
             RequestsTimeOut = 1500\n",
        )
        .expect("parses");
        let got = read(&config, 0).expect("reads");
        assert_eq!(got.http.max_threads, 4);
        assert_eq!(got.http.prim_burst, 9.5);
        assert_eq!(got.http.prim_per_sec, 2.5);
        assert_eq!(got.http.owner_burst, 7.25);
        assert_eq!(got.http.owner_per_sec, 30.75);
        assert_eq!(got.http.timeout_ms, 1500);
        // The timeout's clamp is `ScriptHttp::new`'s (200-60000), not this
        // reader's, so a value outside it is carried through and clamped there.
        let config = Config::parse("[ScriptsHttpRequestModule]\nRequestsTimeOut = 900000\n")
            .expect("parses");
        let got = read(&config, 0).expect("reads");
        assert_eq!(got.http.timeout_ms, 900_000);
        assert_eq!(
            ScriptHttp::new(got.http, &Dns::default())
                .expect("builds")
                .settings()
                .timeout_ms,
            60_000,
            "the module clamps what the reader carried"
        );
        let config =
            Config::parse("[ScriptsHttpRequestModule]\nRequestsTimeOut = 1\n").expect("parses");
        let got = read(&config, 0).expect("reads");
        assert_eq!(
            ScriptHttp::new(got.http, &Dns::default())
                .expect("builds")
                .settings()
                .timeout_ms,
            200,
            "the module clamps the floor too"
        );
    }

    /// `[XMLRPC] XmlRpcPort`, read the way `XMLRPCModule.cs` 113-119 reads it:
    /// `GetInt` inside a `try` whose catch swallows every throw, so text that is
    /// not an integer leaves the field at its default and the module disabled
    /// rather than refusing the start.
    #[test]
    fn the_xmlrpc_port_swallows_what_the_pin_swallows() {
        for (text, want) in [
            ("45399", 45_399),
            ("0", 0),
            ("-1", -1),
            ("not-a-port", 0),
            ("", 0),
            ("45399.5", 0),
        ] {
            let config =
                Config::parse(&format!("[XMLRPC]\nXmlRpcPort = {text}\n")).expect("parses");
            let got = read(&config, 0).expect("reads");
            assert_eq!(got.xmlrpc.port, want, "XmlRpcPort = {text:?}");
        }
        // The absent key reads the same as an unparsable one.
        let config = Config::parse("[XMLRPC]\nOther = 1\n").expect("parses");
        assert_eq!(read(&config, 0).expect("reads").xmlrpc.port, 0);
    }

    /// The two throws the pin lets out of the module load: an integer key that is
    /// not an integer, and a rate that is not a finite number. `Initialise` does
    /// not catch either (`HttpRequestModule.cs` 117-137), so the region does not
    /// start.
    #[test]
    fn a_key_the_pin_reads_without_a_catch_refuses_the_start() {
        for (section, key, text) in [
            ("Network", "HttpBodyMaxLenMAX", "big"),
            (
                "Network",
                "OutboundDisallowForUserScriptsExceptRefreshMinutes",
                "1.5",
            ),
            ("ScriptsHttpRequestModule", "MaxPoolThreads", "many"),
            ("ScriptsHttpRequestModule", "RequestsTimeOut", "soon"),
        ] {
            let config = Config::parse(&format!("[{section}]\n{key} = {text}\n")).expect("parses");
            match read(&config, 0) {
                Err(InstallError::Config(message)) => {
                    assert!(
                        message.contains(&format!("{section}.{key}")),
                        "the refusal names the wrong key: {message}"
                    );
                }
                other => panic!("{section}.{key} answered {other:?}"),
            }
        }
        for key in [
            "PrimRequestsBurst",
            "PrimRequestsPerSec",
            "PrimOwnerRequestsBurst",
            "PrimOwnerRequestsPerSec",
        ] {
            for text in ["fast", "NaN", "inf", "-inf"] {
                let config =
                    Config::parse(&format!("[ScriptsHttpRequestModule]\n{key} = {text}\n"))
                        .expect("parses");
                match read(&config, 0) {
                    Err(InstallError::Config(message)) => {
                        assert!(
                            message.contains(&format!("ScriptsHttpRequestModule.{key}")),
                            "the refusal names the wrong key: {message}"
                        );
                    }
                    other => panic!("{key} = {text:?} answered {other:?}"),
                }
            }
        }
    }

    /// The throws the pin's `WebProxy` constructor lets out of the module load
    /// (`HttpRequestModule.cs` 100-114), and the route a value it accepts builds.
    ///
    /// A throwing `Initialise` leaves the pin's HTTP module unadded and its region
    /// running, so the refusal is the install's and not one request's. Ferroan's
    /// answer differs in what it costs: `stage_environment` warns and the region
    /// starts, and **both** doors are absent rather than one, which
    /// [D-Q843](../../../docs/decisions/D-Q843-the-installed-proxy-route.md)
    /// records.
    ///
    /// The spaces value is quoted because nini trims an unquoted value's ends, so
    /// `HttpProxy =` followed by spaces is `IsNullOrEmpty` and builds no route at
    /// all; a quoted value is the text the pin's `GetString` would carry and the
    /// one `new Uri` throws on.
    #[test]
    fn a_proxy_key_the_pin_s_constructor_refuses_stops_the_install() {
        for (key, text) in [("HttpProxy", "\"   \""), ("HttpProxy", "http://")] {
            let config = Config::parse(&format!("[Startup]\n{key} = {text}\n")).expect("parses");
            match read(&config, 0) {
                Err(InstallError::Config(message)) => assert!(
                    message.contains(&format!("Startup.{key}")),
                    "the refusal names the wrong key: {message}"
                ),
                other => panic!("{key} = {text} answered {other:?}"),
            }
        }
        // The exceptions key is read only when a route is configured, which is the
        // pin's own order: `proxyexcepts` is inside the branch the route key opens
        // (105-114), so a list with no route names nothing and is never split.
        for text in ["*.example.com", "exa(mple.com", "exa\\mple.com"] {
            let config = Config::parse(&format!(
                "[Startup]\nHttpProxy = http://proxy.invalid:3128\nHttpProxyExceptions = {text}\n"
            ))
            .expect("parses");
            match read(&config, 0) {
                Err(InstallError::Config(message)) => assert!(
                    message.contains("Startup.HttpProxyExceptions"),
                    "the refusal names the wrong key: {message}"
                ),
                other => panic!("HttpProxyExceptions = {text} answered {other:?}"),
            }
        }
        // A route the pin builds is carried whole: the address, the authority and
        // the port `ConnectToAllowedAddress` 578-580 hands the proxy connector.
        let config =
            Config::parse("[Startup]\nHttpProxy = http://proxy.invalid:3128\n").expect("parses");
        let outbound = read(&config, 0).expect("reads");
        let route = outbound
            .proxy
            .expect("a value the pin accepts builds a route");
        assert_eq!(route.url(), "http://proxy.invalid:3128/");
        assert_eq!(route.host(), "proxy.invalid");
        assert_eq!(route.port(), 3128);
        // An absent key is the pin's null proxy, and the XML-RPC module reads no
        // proxy key either way.
        let config = Config::parse("[Network]\nHttpBodyMaxLenMAX = 4096\n").expect("parses");
        assert!(read(&config, 0).expect("reads").proxy.is_none());
        // A list with no route is never split, so an entry that is not a regex
        // builds no route and refuses nothing.
        let config =
            Config::parse("[Startup]\nHttpProxyExceptions = *.example.com\n").expect("parses");
        assert!(
            read(&config, 0).expect("reads").proxy.is_none(),
            "an exceptions key with no route names nothing, so its entries are never \
             compiled"
        );
    }

    /// A rate the pin carries as `NaN` refuses every token; one Ferroan carried
    /// as `NaN` would refuse none, so the readout refuses it instead. `inf` is
    /// the same reading for the other direction.
    #[test]
    fn a_non_finite_rate_is_refused_and_a_finite_one_is_carried() {
        let config =
            Config::parse("[ScriptsHttpRequestModule]\nPrimRequestsPerSec = 0\n").expect("parses");
        assert_eq!(read(&config, 0).expect("reads").http.prim_per_sec, 0.0);
        let config = Config::parse("[ScriptsHttpRequestModule]\nPrimRequestsPerSec = 1e30\n")
            .expect("parses");
        // `1e30` parses as an f32 and is finite, so it is carried; the throttle's
        // own arithmetic is where a huge rate spends itself, as it is at the pin.
        assert!(read(&config, 0).expect("reads").http.prim_per_sec > 1e29);
    }

    /// The resolver reaches the wire's lookup and no other. A literal is left to
    /// [`Dns::lookup`], which is what makes the filter's literal path and the
    /// resolver's name path one code path; a name the host cannot resolve
    /// answers the pin's lookup failure, which `Dns::lookup` turns into `Err(())`
    /// and the filter's two callers read differently — `CheckAllowed` allows it
    /// and `ConnectToAllowedAddress` refuses it.
    ///
    /// The second half is the threading rule this row lives by: the doors hold
    /// the map with no resolver, so the frame loop's pre-check answers a name
    /// without any I/O at all. A mutation that hands the doors the resolver-
    /// attached lookup leaves this test green and stalls the frame loop in
    /// production, which is why the assertion is on `has_resolver` and the reason
    /// for it is in [`ScriptOutboundDoors::install`]'s doc.
    #[test]
    fn the_resolver_reaches_the_wire_lookup_and_never_the_doors() {
        // The lock over the shared resolver thread. This test asks the host's own
        // resolver about a name that cannot resolve, and on a host that
        // black-holes the query rather than answering it that lookup runs past
        // [`DNS_WAIT`] and counts a refusal under `region.script-outbound-dns`.
        // The two bounded tests read that same counter, so the three must not run
        // at once: the lock is what keeps one test's question from moving another
        // test's reading of the shared thread and the shared count.
        let _hold = resolver_lock();
        let wire = Dns::default().with_resolver(system_resolver());
        assert!(wire.has_resolver());
        assert_eq!(
            wire.lookup("127.0.0.1").expect("a literal answers itself"),
            vec![IpAnswer::V4(u32::from(std::net::Ipv4Addr::LOCALHOST))]
        );
        assert!(
            wire.lookup("no-such-host-a-region-cannot-resolve.invalid")
                .is_err()
        );

        // The doors' lookup: the same map, no resolver, so a name misses and the
        // pre-check allows it for the wire to judge.
        let doors = Dns::default();
        assert!(!doors.has_resolver());
        assert!(
            doors
                .lookup("no-such-host-a-region-cannot-resolve.invalid")
                .is_err()
        );

        // `with_resolver` keeps the map, so a harness's table is still the answer
        // on the wire path and not only on the doors'.
        let mut mapped = Dns::default();
        mapped.insert("example.test", vec![IpAnswer::V4(0x0100_007F)]);
        let attached = mapped.clone().with_resolver(system_resolver());
        assert!(attached.has_resolver());
        assert_eq!(
            attached.lookup("example.test").expect("the map is kept"),
            vec![IpAnswer::V4(0x0100_007F)]
        );
    }

    /// The squashed source a witness reads: `//` comments dropped and every
    /// whitespace run collapsed, so a reflowed comment cannot move a claim and a
    /// reindented line cannot break a needle. This is the reading `startup.rs`
    /// uses for the install's own seat.
    fn code(text: &str) -> String {
        text.lines()
            .map(|line| line.split_once("//").map_or(line, |(head, _)| head))
            .collect::<String>()
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect()
    }

    /// Q843's threading rule and the install's shape, witnessed on the source:
    /// `install` attaches the resolver to the wire's lookup and to the two module
    /// filters it builds, and to no door, so both doors hold the map alone and the
    /// filter pre-check the frame loop answers resolves nothing. Every module and
    /// both doors are built before either seat goes on the frame, and a seat that
    /// fails takes the other back off.
    ///
    /// No end-to-end case reddens either half. A test installs a table and no
    /// resolver, so a door holding the resolver-attached lookup answers a name
    /// exactly as it answers a table entry, and the frame loop this keeps clear of
    /// `getaddrinfo` stalls only in a region that resolves a real name. The
    /// ordering has the same trouble: a test's frame accepts both seats, so only
    /// the source says what happens when the second one refuses.
    #[test]
    fn install_gives_the_resolver_to_the_wire_and_the_filters_and_neither_door() {
        let source = include_str!("script_outbound.rs");
        let (_, below) = source.split_once("pub async fn install(").expect("install");
        let close = below.find("\n    }\n").expect("install's close");
        let install = code(&below[..close]);

        assert!(
            install.contains("Arc::clone(&http),dns.clone(),wire(Arc::clone(&http),resolved,"),
            "the HTTP door does not hold the map alone beside the wire's lookup, so \
             a resolver reaches the filter pre-check the frame loop answers for the \
             script thread, and `getaddrinfo` runs on the frame loop — which D6 and \
             AGENTS.md section 6 keep off the network"
        );
        assert!(
            install.contains("letresolved="),
            "the install does not build a lookup of its own for the wire and the filters"
        );
        assert!(
            install.contains("dns.clone().with_resolver(resolver)"),
            "the wire's lookup is not the operator's map plus the resolver, so a \
             shipped region judges a name only against the map and never against \
             what the host resolves — the pin's `ConnectToAllowedAddress` resolves \
             every name (`OutboundUrlFilter.cs` 573-604 at Pin10)"
        );
        assert_eq!(
            install.matches("with_resolver").count(),
            1,
            "a resolver is attached somewhere other than the wire's lookup"
        );
        // Both filters are built over the resolver and not over the map alone.
        // `Filter::new` resolves a hostname entry in either operator list, and a
        // name it cannot answer contributes nothing to that list: a `Disallow`
        // hostname would be allowed by the first gate, and `Filter::refresh`
        // re-walks only the except list's hosts and never the endpoints a
        // hostname resolved into.
        assert!(
            install.contains("ScriptHttp::new(read.http.clone(),&resolved)"),
            "the HTTP module's filter is built over the map alone, so a hostname the \
             host resolves contributes nothing to either operator list"
        );
        assert!(
            install.contains("XmlRpcModule::new(read.xmlrpc,&resolved)"),
            "the XML-RPC module's filter is built over the map alone, for the reason \
             the HTTP module's is"
        );
        // Neither module nor door is built after the first seat. `XmlRpcModule::new`
        // and `XmlRpcDoor::new` used to run below it, so a filter refusal returned
        // `Err` with no `ScriptOutboundDoors` to close and left the HTTP door and
        // its worker serving a region that did not start.
        let seat = install
            .find("set_http_request_door")
            .expect("the first seat is gone");
        for built in [
            "ScriptHttp::new",
            "XmlRpcModule::new",
            "XmlRpcDoor::new",
            "ScriptHttpRequestDoor::new",
        ] {
            let at = install
                .find(built)
                .unwrap_or_else(|| panic!("{built} is gone from the install"));
            assert!(
                at < seat,
                "{built} runs after the HTTP door is on the frame, so a failure \
                 below it returns `Err` with no `ScriptOutboundDoors` to close and \
                 leaves that door serving a region that did not start"
            );
        }
        assert!(
            install.contains("installed.close().await"),
            "a seat that fails neither takes the door already on the frame back off \
             nor raises `stop`, so that door's worker outlives the start"
        );
    }

    /// The wire's name lookups run outside the module lock, witnessed on the
    /// source. Both gates take their `&Dns` under that lock and the frame loop's
    /// `outbound_allowed` waits on the same lock for its own pre-check, so a
    /// blocking lookup held inside it puts the network back on the frame loop by
    /// contention rather than by call. No end-to-end case can see it: a test's
    /// resolver answers a table entry in no time at all, and the stall needs a
    /// real name and a real `getaddrinfo` to be visible.
    ///
    /// The lock is taken once, for the two gates and the settings, and everything
    /// that can block is in the two helpers the wire delegates to: the clock,
    /// which takes the lock and looks up nothing, and the snapshot, which looks
    /// up everything and takes no lock.
    #[test]
    fn the_wire_resolves_the_host_outside_the_module_lock() {
        let source = include_str!("script_outbound.rs");
        let (_, below) = source
            .split_once("fn run(&mut self, wire: HttpWire)")
            .expect("run");
        let close = below.find("\n    }\n").expect("run's close");
        let run = code(&below[..close]);

        assert_eq!(
            run.matches(".lock()").count(),
            1,
            "the wire takes the module lock more than once, for the gates and the \
             settings it reads under it: {run}"
        );
        let lock = run.find(".lock()").expect("the module lock is gone");
        assert!(
            !run[lock..].contains(".lookup("),
            "a name is looked up inside the module lock, which the frame loop waits \
             on for the pre-check, so a blocking `getaddrinfo` puts the network \
             back on the frame loop: {run}"
        );
        assert!(
            run.contains(
                "module.connect(&wire.url,route.map(|(name,_)|name),\
                 route.map(|(_,port)|port),&judged,)"
            ),
            "`connect` is not handed the route's host and port and the `Dns` the wire \
             resolved outside the lock, so it either resolves there or connects past \
             the operator's route (`GoesToTarget`, `OutboundUrlFilter.cs` 499-509)"
        );
        assert!(
            run.contains("matches!(module.check_allowed(&wire.url,&judged),Some(false))"),
            "the wire does not run the pin's first gate over the whole answer set, \
             so a name with one permitted and one refused IPv4 answer is connected \
             to the permitted one (`OutboundUrlFilter.cs` 432-465, `LSLSystemAPI.cs` \
             15071)"
        );
        assert!(
            run.contains(".with_resolver(Arc::new(move|name:&str|"),
            "the `Dns` handed under the lock does not carry the resolved answers \
             through a resolver of its own, so a gate refreshes by looking a name \
             up for real inside the lock"
        );
        assert!(
            run.contains("self.clock_and_due()")
                && run.contains("self.snapshot(&parts.host,due,&hosts)"),
            "the wire does not take its clock and its answers outside the lock: {run}"
        );

        let (_, below) = source
            .split_once("fn clock_and_due(&mut self)")
            .expect("clock_and_due");
        let close = below.find("\n    }\n").expect("clock_and_due's close");
        let clock = code(&below[..close]);
        assert!(
            !clock.contains(".lookup("),
            "the clock reads the filter's deadline and looks a name up: {clock}"
        );
        assert!(
            clock.contains("module.set_now(now_seconds())")
                && clock.contains("module.exception_refresh_due()")
                && clock.contains("module.exception_hosts()"),
            "the clock does not set the module's clock and ask which exception \
             hostnames are due: {clock}"
        );

        let (_, below) = source
            .split_once("fn snapshot_until(")
            .expect("snapshot_until");
        let close = below.find("\n    }\n").expect("snapshot's close");
        let snapshot = code(&below[..close]);
        assert!(
            !snapshot.contains(".lock()"),
            "the snapshot takes the module lock across its lookups: {snapshot}"
        );
        assert!(
            snapshot.contains("self.dns.lookup(host)")
                && snapshot.contains("self.dns.lookup(name)"),
            "the snapshot does not resolve the request's own host and the \
             exception hostnames the refresh will use: {snapshot}"
        );
        assert!(
            snapshot.contains("Instant::now()>=deadline"),
            "the snapshot does not share one moment across the exception hostnames, \
             so the batch costs the wait per name and the list is bounded by the \
             operator's entry cap rather than by a count this row chooses: {snapshot}"
        );
        assert!(
            snapshot.contains("asked_a_name&&Instant::now()>=deadline"),
            "the snapshot ends the rotation at the moment for its first name too, \
             so a destination that runs the moment out ends every due batch before \
             any name is asked, the cursor never moves and a healthy exception \
             keeps its old address: {snapshot}"
        );
    }

    /// A due batch that the shared moment ended before its end leaves the cursor
    /// after the last name it asked, so the batch after it starts there: a name
    /// whose lookup outlasted the wait gets its turn instead of standing at the
    /// head of a list every batch restarts at.
    ///
    /// No end-to-end run can see this half. The refresh interval is a wall-clock
    /// minute and a batch is due at most once per it, so a run that asked twice
    /// would spend a minute to say it; the door test witnesses the half a single
    /// request can see — the bounded skip — and this test witnesses the cursor.
    /// The two kill different wrong implementations: dropping the break reddens
    /// the door run, dropping the cursor reddens this one.
    #[test]
    fn the_exception_batch_rotates_so_a_skipped_name_gets_its_turn() {
        let asked = Arc::new(Mutex::new(Vec::<String>::new()));
        let seen = Arc::clone(&asked);
        let resolver: Resolver = Arc::new(move |host: &str| {
            seen.lock().unwrap().push(host.to_owned());
            if host == "slow.test" {
                // The name whose turn the first batch's moment runs out on. Every
                // ask of it is slow, so the second batch asks it again after the
                // two fast names and still finishes inside its own moment.
                std::thread::sleep(Duration::from_millis(600));
            }
            Vec::new()
        });
        let dns = Dns::default().with_resolver(resolver);
        let module = Arc::new(Mutex::new(
            ScriptHttp::new(HttpConfig::pin_defaults(0), &dns).expect("builds the module"),
        ));
        let mut transport = WireTransport {
            module,
            dns,
            exception_cursor: 0,
            proxy: None,
            stop: Arc::new(AtomicBool::new(false)),
            runtime: tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("starts the runtime"),
        };
        let hosts: Vec<String> = ["slow.test", "later.test", "last.test"]
            .iter()
            .map(|name| (*name).to_owned())
            .collect();

        // The first batch: a moment that expires while the slow name is being
        // asked, so the two names after it are skipped and the cursor stops after
        // the one that was asked.
        let batch = transport.snapshot_until(
            "request.test",
            true,
            &hosts,
            Instant::now() + Duration::from_millis(150),
        );
        assert!(
            batch.contains_key("slow.test"),
            "the batch did not ask the name at the head of the list"
        );
        assert!(
            !batch.contains_key("later.test") && !batch.contains_key("last.test"),
            "the batch asked past the moment that ended it, so the shared wait is \
             not the batch's bound: {batch:?}"
        );
        assert_eq!(
            *asked.lock().unwrap(),
            vec!["request.test".to_owned(), "slow.test".to_owned()],
            "the first batch did not ask the request's host and the slow name, in order"
        );
        assert_eq!(transport.exception_cursor, 1);

        // The second batch: the whole list fits its moment, and it starts where
        // the first stopped — the two skipped names first and the slow name last,
        // asked again because the rotation wrapped past the list's end.
        asked.lock().unwrap().clear();
        let batch = transport.snapshot_until(
            "request.test",
            true,
            &hosts,
            Instant::now() + Duration::from_secs(5),
        );
        assert!(
            batch.contains_key("later.test") && batch.contains_key("last.test"),
            "the second batch did not give the skipped names their turn"
        );
        assert_eq!(
            *asked.lock().unwrap(),
            vec![
                "request.test".to_owned(),
                "later.test".to_owned(),
                "last.test".to_owned(),
                "slow.test".to_owned(),
            ],
            "the second batch did not start where the first stopped"
        );
        assert_eq!(
            transport.exception_cursor, 1,
            "the rotation wrapped past the list's end and the cursor stopped after \
             the name the batch asked last"
        );
    }

    /// A destination whose lookup runs past the shared moment still leaves the
    /// rotation its first name's turn, so the cursor moves and an exception that
    /// answers at once is asked instead of being passed over by every batch.
    ///
    /// This is the half the cursor above does not cover, and it kills a different
    /// wrong implementation. The destination is asked before the loop and is
    /// bounded by its own [`DNS_WAIT`] and not by the moment, so a destination
    /// that runs the moment out ends the loop at its first check; a cursor that
    /// moves only for a name actually asked then never moves at all, and the
    /// filter spends its whole interval on a snapshot carrying none of the
    /// exception list — `ferroan_outbound`'s `refresh` writes the next deadline
    /// whenever the `Dns` it is given carries a resolver, answered or not. So the
    /// three calls below each outlast the moment on the destination and each has
    /// one immediately answerable exception: an exception is asked in each, once
    /// per batch, and the cursor runs past the end of the list and back to its
    /// head. Without the guaranteed first name no call asks an exception and the
    /// cursor stays at the head, which is the starvation the review found.
    #[test]
    fn a_destination_past_the_moment_still_leaves_the_rotation_its_name() {
        let asked = Arc::new(Mutex::new(Vec::<String>::new()));
        let seen = Arc::clone(&asked);
        let resolver: Resolver = Arc::new(move |host: &str| {
            seen.lock().unwrap().push(host.to_owned());
            if host == "request.test" {
                // The destination, whose question outlasts the moment in all three
                // batches below: the moment is a sixth of this sleep in each.
                std::thread::sleep(Duration::from_millis(120));
            }
            Vec::new()
        });
        let dns = Dns::default().with_resolver(resolver);
        let module = Arc::new(Mutex::new(
            ScriptHttp::new(HttpConfig::pin_defaults(0), &dns).expect("builds the module"),
        ));
        let mut transport = WireTransport {
            module,
            dns,
            exception_cursor: 0,
            proxy: None,
            stop: Arc::new(AtomicBool::new(false)),
            runtime: tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("starts the runtime"),
        };
        let hosts: Vec<String> = ["exception-a.test", "exception-b.test"]
            .iter()
            .map(|name| (*name).to_owned())
            .collect();

        // The moment is a sixth of the destination's sleep, so it has run out by
        // the time the loop is reached and only the guaranteed first name fits.
        let batch = transport.snapshot_until(
            "request.test",
            true,
            &hosts,
            Instant::now() + Duration::from_millis(20),
        );
        assert!(
            batch.contains_key("exception-a.test"),
            "the batch the destination ended asked no exception name at all, so a \
             healthy exception keeps its old address for as long as the destination \
             keeps outlasting the moment: {batch:?}"
        );
        assert_eq!(
            transport.exception_cursor, 1,
            "the cursor did not move past the name the batch asked"
        );

        asked.lock().unwrap().clear();
        let batch = transport.snapshot_until(
            "request.test",
            true,
            &hosts,
            Instant::now() + Duration::from_millis(20),
        );
        assert!(
            batch.contains_key("exception-b.test"),
            "the second batch did not give the next name its turn: {batch:?}"
        );
        assert_eq!(
            *asked.lock().unwrap(),
            vec!["request.test".to_owned(), "exception-b.test".to_owned(),],
            "the second batch did not ask the destination and the name the rotation \
             reached, in that order"
        );
        assert_eq!(
            transport.exception_cursor, 2,
            "the cursor did not pass the end of the two-name list"
        );

        // The third batch is what the two above are for. The cursor now sits past
        // the end of the list, so `(cursor + 0) % len` is the head again and the
        // rotation has come full circle with no name passed over on the way.
        asked.lock().unwrap().clear();
        let batch = transport.snapshot_until(
            "request.test",
            true,
            &hosts,
            Instant::now() + Duration::from_millis(20),
        );
        assert!(
            batch.contains_key("exception-a.test"),
            "the rotation did not come back to the head of the list after the end: \
             {batch:?}"
        );
        assert_eq!(
            *asked.lock().unwrap(),
            vec!["request.test".to_owned(), "exception-a.test".to_owned(),],
            "the third batch did not ask the destination and the head name, in that \
             order"
        );
    }

    /// `Dns::with_resolver` is additive: a `Dns` built without one behaves exactly
    /// as the injected table did, which is every test and every recording's
    /// harness before Q843.
    #[test]
    fn a_dns_without_a_resolver_keeps_the_table_alone() {
        let mut dns = Dns::default();
        assert!(!dns.has_resolver());
        dns.insert("example.test", vec![IpAnswer::V4(0x0100_007F)]);
        assert_eq!(dns.lookup("example.test").expect("the table answers"), {
            vec![IpAnswer::V4(0x0100_007F)]
        });
        assert!(dns.lookup("other.test").is_err());
    }

    /// A plain GET wire, with no headers and no body: the shape the door's worker
    /// hands the transport for a request whose parameter list carried neither.
    fn get_wire(url: &str) -> HttpWire {
        HttpWire {
            url: url.to_owned(),
            method: "GET".to_owned(),
            request_headers: Vec::new(),
            content_headers: Vec::new(),
            body: String::new(),
            max_len: crate::script_http::REQUEST_BYTE_DEFAULT,
            verify: true,
        }
    }

    /// The wire's own filter, reached directly — the gate over a name that
    /// resolves into a refused range, which no end-to-end case can witness.
    ///
    /// A script asking a refused address is answered by the frame loop's
    /// `outbound_allowed` before the door's worker calls the wire at all, so a
    /// refusal read from a script does not prove the wire's own gate ran. This
    /// test is the caller that goes straight to the wire the door holds, and it
    /// reads the answer's *text*: a refusal carries the pin's own sentence
    /// (`OutboundUrlFilter.cs` 605), where a transport that had tried a connection
    /// and failed answers the wrapper's text instead — the sentence 607 throws plus
    /// the endpoint, or the socket error's own wording for a route that refused —
    /// and only a throw that is no `HttpRequestException`, a timeout's
    /// `TaskCanceledException` among them, reaches the bare catch at
    /// `HttpRequestModule.cs` 690-693 with no text. The readings differ, so this is
    /// a witness and not a restatement of the module's decision.
    #[test]
    fn the_wire_refuses_a_blocked_address_before_the_socket() {
        let mut dns = Dns::default();
        // The brief's case: a name resolving to an address inside a range the
        // default list refuses (`10.0.0.0/8`). The literal never reaches the
        // socket, and the name is the point of the test.
        dns.insert(
            "blocked.example",
            vec![IpAnswer::V4(u32::from(std::net::Ipv4Addr::new(
                10, 0, 0, 5,
            )))],
        );
        let module = Arc::new(Mutex::new(
            ScriptHttp::new(HttpConfig::pin_defaults(0), &dns).expect("builds the module"),
        ));
        let stop = Arc::new(AtomicBool::new(false));
        let mut transport =
            wire(Arc::clone(&module), dns, Arc::clone(&stop), None).expect("starts the runtime");

        let refused = transport(get_wire("http://blocked.example/"));
        match &refused {
            HttpWireResult::Failure {
                status_code: None,
                message,
            } => assert_eq!(
                message, "Request to blocked.example disallowed by filter",
                "the refusal has to be the filter's own sentence, not the empty text a \
                 transport answers after a connection it was never allowed to make"
            ),
            other => panic!("the wire answered {other:?}, so the guard did not run"),
        }

        // The same wire after [`ScriptOutboundDoors::close`] raises the flag: no
        // verdict is reached and no socket is opened, whatever the address is.
        stop.store(true, Ordering::Release);
        assert_eq!(
            transport(get_wire("http://blocked.example/")),
            HttpWireResult::Failure {
                status_code: None,
                message: String::new(),
            },
            "a send that starts after the close answers the pin's failure shape"
        );
    }

    /// The process's one resolver thread, held by one test at a time.
    ///
    /// [`bounded_answers`] puts every question on one shared thread and counts a
    /// wait that ran out under one process-wide id, so a test whose question
    /// deliberately runs past its wait would otherwise queue the next test's
    /// question behind it, burn that test's own wait, and move the counter a test
    /// reading `region.script-outbound-dns` has just snapshotted. Every test that
    /// puts a question on the thread takes this lock. `ferroan-log`'s OTLP
    /// resolver tests take one for the same reason.
    static RESOLVER: Mutex<()> = Mutex::new(());

    fn resolver_lock() -> MutexGuard<'static, ()> {
        RESOLVER.lock().unwrap_or_else(|poison| poison.into_inner())
    }

    fn outbound_dns_refusals() -> u64 {
        let prefix =
            "ferroan_limit_hits_total{limit=\"region.script-outbound-dns\",action=\"refuse\"} ";
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(prefix)?.parse().ok())
            .unwrap_or(0)
    }

    /// The queue's own counter, the one a full queue reports under.
    fn outbound_dns_queue_refusals() -> u64 {
        let prefix = "ferroan_limit_hits_total{limit=\"region.script-outbound-dns-queue\",action=\"refuse\"} ";
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(prefix)?.parse().ok())
            .unwrap_or(0)
    }

    /// Releases the resolver thread's held question whatever the run's assertions
    /// do, so a failing run does not wedge the process's one resolver thread for
    /// every test after it.
    struct Release(Arc<AtomicBool>);

    impl Drop for Release {
        fn drop(&mut self) {
            self.0.store(false, Ordering::Release);
        }
    }

    /// A name the host's resolver does not answer inside the wait is the pin's
    /// lookup failure and not a region that stops: the caller is back with an
    /// empty list, the wait that ran out reports under its own id, and the
    /// question is still running on the resolver thread.
    ///
    /// This is the claim no end-to-end run can make. A test's resolver answers in
    /// no time at all, and a real one answers or fails well inside two seconds, so
    /// only an injected question that outlasts its wait reddens the bound.
    #[test]
    fn a_lookup_that_runs_past_its_wait_is_refused_and_reported() {
        let _hold = resolver_lock();
        let before = outbound_dns_refusals();
        let (done_tx, done_rx) = mpsc::channel();
        let started = std::time::Instant::now();
        let answers = bounded_answers("stuck.example", Duration::from_millis(60), move |_| {
            std::thread::sleep(Duration::from_millis(250));
            let _ = done_tx.send(());
            // The address the question would have answered, which the wait
            // discards: a lookup that ran out answers nothing rather than
            // something arrived after the caller left.
            vec![IpAnswer::V4(0x0100_007F)]
        });
        let waited = started.elapsed();
        assert!(
            answers.is_empty(),
            "a lookup past its wait answered {answers:?}, so the wait did not bound it"
        );
        assert!(
            waited < Duration::from_millis(200),
            "the caller came back after {waited:?}, past the wait it was given"
        );
        assert!(
            outbound_dns_refusals() > before,
            "the wait that ran out reported nothing under region.script-outbound-dns"
        );
        // The wait released the caller and not the question: the resolver thread
        // is still holding it. Let it finish before returning, so the lock above
        // is released over a free thread and the next test's question is not
        // queued behind this one's.
        done_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("the resolver thread finishes the question it was given");
    }

    /// The same question answered inside the wait carries its answers, so the
    /// bound is a wait and not a refusal. A `bounded_answers` that always
    /// answered empty would pass the test above and redden this one.
    #[test]
    fn a_lookup_answered_in_time_carries_its_answers() {
        let _hold = resolver_lock();
        let before = outbound_dns_refusals();
        let answers = bounded_answers("answered.example", Duration::from_secs(5), |_| {
            vec![IpAnswer::V4(0x0200_007F), IpAnswer::V6]
        });
        assert_eq!(
            answers,
            vec![IpAnswer::V4(0x0200_007F), IpAnswer::V6],
            "an answer inside the wait was dropped, so the bound refuses rather than bounds"
        );
        assert_eq!(
            outbound_dns_refusals(),
            before,
            "an answer inside the wait reported a refusal"
        );
    }

    /// The bound is on the path a region ships and not only on a helper a test
    /// drives. [`system_resolver`] is the resolver [`ScriptOutboundDoors::install`]
    /// attaches to the wire's lookup and to the two module filters, so it has to
    /// run the question under [`DNS_WAIT`]; the bare `getaddrinfo` belongs in
    /// [`system_lookup`] and nowhere a caller reaches directly. No run witnesses
    /// this — see the test above — so the source says it, the way the install's
    /// own threading rules are witnessed.
    #[test]
    fn the_system_resolver_runs_its_lookup_under_the_wait() {
        let source = include_str!("script_outbound.rs");
        let (_, below) = source
            .split_once("pub fn system_resolver() -> Resolver {")
            .expect("system_resolver");
        let end = below.find("\n}\n").expect("system_resolver's close");
        let body = code(&below[..end]);
        assert!(
            body.contains("bounded_answers(host,DNS_WAIT,system_lookup)"),
            "the resolver a region ships does not put its lookup under the wait: {body}"
        );
        assert!(
            !body.contains("to_socket_addrs"),
            "the resolver a region ships calls the host's resolver bare: {body}"
        );
    }

    /// The queue is bounded and the bound reports itself. With the resolver
    /// thread held on one question, the callers past [`DNS_QUEUE_CAP`] are
    /// refused under `region.script-outbound-dns-queue` and answered with the
    /// pin's lookup failure, so script traffic does not grow retained memory
    /// for the whole time a name is stuck.
    ///
    /// The wait cannot witness this. It bounds one caller's time and says nothing
    /// about how many callers can be waiting behind it, which is the difference
    /// between a bound and a queue that grows for as long as the resolver is
    /// stuck.
    #[test]
    fn a_full_resolver_queue_refuses_and_reports_rather_than_growing() {
        let _hold = resolver_lock();
        let before = outbound_dns_queue_refusals();
        let held = Arc::new(AtomicBool::new(true));
        // Dropped at the end of this test whatever its assertions do, so a
        // failing run does not leave the thread held for the tests after it.
        let _release = Release(Arc::clone(&held));
        // More callers than the queue holds, every one waiting out its own wait
        // while the thread is held on the first question it is given.
        let mut waiters = Vec::new();
        for index in 0..DNS_QUEUE_CAP + 16 {
            let spin = Arc::clone(&held);
            waiters.push(std::thread::spawn(move || {
                bounded_answers(
                    &format!("queue-{index}.example"),
                    Duration::from_millis(40),
                    move |_| {
                        while spin.load(Ordering::Acquire) {
                            std::thread::yield_now();
                        }
                        Vec::new()
                    },
                )
            }));
        }
        for waiter in waiters {
            let answers = waiter.join().expect("a waiter answers");
            assert!(
                answers.is_empty(),
                "a question the queue refused or dropped answered {} address(es), so \
                 the refusal is not the failure the caller was given",
                answers.len()
            );
        }
        assert!(
            outbound_dns_queue_refusals() > before,
            "the resolver's queue took more than its {DNS_QUEUE_CAP} questions and \
             reported nothing under its own id"
        );
        // The thread is idle again before this test lets the lock go. The
        // questions the run left queued have to be behind it, or the next test's
        // question is refused by a queue this test filled. Releasing the held
        // question is what lets them run: every one of them waits on the same
        // flag, so until it goes down the thread holds the first and the queue
        // holds the rest.
        drop(_release);
        // The thread has to come back before a question can be put on the queue
        // at all, and the questions this run left are ahead of it. The wait is
        // bounded and ends on the answer rather than on a sleep.
        let mut answers = Vec::new();
        let until = Instant::now() + Duration::from_secs(10);
        while answers.is_empty() && Instant::now() < until {
            answers = bounded_answers("drained.example", Duration::from_millis(50), |_| {
                vec![IpAnswer::V4(0x0300_007F)]
            });
        }
        assert_eq!(
            answers,
            vec![IpAnswer::V4(0x0300_007F)],
            "the resolver thread never came back to answer a question after the ones \
             this run queued, so the run left the queue it is about full"
        );
    }

    /// A question whose moment has passed is dropped rather than run, so a name
    /// the host cannot answer does not make the resolver thread spend a minute on
    /// a caller that was already answered with the failure while a later caller
    /// waits behind it for that minute.
    ///
    /// The wait bounds the caller and not the thread. Without the drop an expired
    /// question still runs to completion on the shared thread, which is the work
    /// the drop exists to skip.
    #[test]
    fn a_question_whose_moment_has_passed_is_not_run() {
        let _hold = resolver_lock();
        let before = outbound_dns_refusals();
        let ran = Arc::new(AtomicBool::new(false));
        let seen = Arc::clone(&ran);
        let answers = bounded_answers("expired.example", Duration::ZERO, move |_| {
            seen.store(true, Ordering::Release);
            vec![IpAnswer::V4(0x0400_007F)]
        });
        assert!(
            answers.is_empty(),
            "a question with no wait left answered {} address(es)",
            answers.len()
        );
        assert!(
            outbound_dns_refusals() > before,
            "a question dropped for want of its wait reported nothing"
        );
        // A second question this one waits for. The thread answers it only after
        // it has taken the expired question off the queue, so the reading below
        // is made once the thread has had its chance to run the expired lookup
        // and not before it got there: the queue is first in first out, and the
        // wait ends on the answer rather than on a sleep.
        let live = bounded_answers("live.example", Duration::from_secs(10), |_| {
            vec![IpAnswer::V4(0x0500_007F)]
        });
        assert_eq!(
            live,
            vec![IpAnswer::V4(0x0500_007F)],
            "the resolver thread never answered the question that follows the \
             expired one, so this run cannot say what it did with the expired one"
        );
        assert!(
            !ran.load(Ordering::Acquire),
            "a question whose caller's wait had already run out was run on the \
             resolver thread anyway"
        );
    }
}
