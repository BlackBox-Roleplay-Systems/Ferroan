// Copyright (c) 2015, InWorldz Halcyon Developers
// All rights reserved.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//
//   * Redistributions of source code must retain the above copyright notice, this
//     list of conditions and the following disclaimer.
//
//   * Redistributions in binary form must reproduce the above copyright notice,
//     this list of conditions and the following disclaimer in the documentation
//     and/or other materials provided with the distribution.
//
//   * Neither the name of halcyon nor the names of its
//     contributors may be used to endorse or promote products derived from
//     this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
// AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
// IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
// FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
// DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
// SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
// CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
// OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
// OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Also cited, under its own notice (BSD-3-Clause (OpenSimulator)):
//   Source/OpenSim.Region.CoreModules/Scripting/HttpRequest/HttpRequestModule.cs,
//   Source/OpenSim.Framework.Monitoring/JobEngine.cs,
//   Source/OpenSim.Framework/OutboundUrlFilter.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/OpenSim.Region.CoreModules/Scripting/HttpRequest/HttpRequestModule.cs
//   Source/OpenSim.Framework.Monitoring/JobEngine.cs
//   Source/Phlox.ScriptEngine/PhloxEngine.cs
//   Source/Phlox.ScriptEngine/PhloxExecutionScheduler.cs
//   Source/OpenSim.Framework/OutboundUrlFilter.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The HTTP-request door over the region's request module (Q372): the
//! [`HttpRequestDoor`] implementation the transport row installs on the scene
//! frame, and the replay tests install over a local module.
//!
//! The crate direction puts the module out of the scene's reach — the region
//! depends on the scene, not the other way round — so the scene owns the
//! trait ([`ferroan_scene::http_request`]) and this wrapper carries the
//! module and plugin calls the pin's bodies make, cited per method against
//! `LSLSystemAPI.cs`, `HttpRequestModule.cs` and the plugin's
//! `AsyncCommand/Plugins/HttpRequest.cs` at Pin10 7dbaf74dd6.
//!
//! Two bodies of the pin live here, because both sit between the engine and
//! the module: the plugin's in-flight caps and tracking (`Start` 182-194,
//! `Complete` 210-224, `RemoveEvents` 231-256, the forgotten map 162-166) and
//! the module's job-engine send (`Process` 601-604 over the `JobEngine`
//! `Initialise` builds at 218 — "ScriptsHttpReq", queue 2000, max threads 8
//! by default). Ferroan's stand-in for the job engine is one worker thread
//! over an unbounded channel: the pin's queue bound has no counterpart of
//! its own because the module's pending cap (4096) bounds the outstanding
//! jobs, and a job the worker takes runs the transport the constructor was
//! given. The transport is the door's only wire — the production one is the
//! transport row's — and it must bound itself: the pin's `HttpClient` carries
//! the 30-second timeout (`HttpRequestModule.cs` 123's `httpTimeout = 30000`,
//! clamped to 200-60000 at 132-135, on the clients at 171-172 and 209-210),
//! and a transport that never returns hangs this door's drop, which joins its
//! worker. The pin's own shutdown does not wait: `Close` calls the engine's
//! `Stop` (`HttpRequestModule.cs` 250-253), and `Stop` cancels the take and
//! disposes the queue without joining any thread (`JobEngine.cs` 96-128),
//! leaving the worker to finish the job it is on and then leave the loop
//! (218-261). The join is therefore Ferroan's stricter reading, and the
//! transport's bound is the only thing that keeps it a wait rather than a hang.
//!
//! Threading and locks: the frame thread is the only taker of the track lock
//! (the caps and the ownership maps — `m_Outstanding`/`m_Forgotten`, 164-165)
//! and the only taker of the module lock besides the worker; the worker takes
//! the module lock and never the track lock. [`ScriptHttpRequestDoor::start`]
//! holds the track lock across the module's start, as the pin holds
//! `m_TrackLock` across the factory call (182-194) — "the core can complete a
//! request before StartHttpRequest returns" — and everywhere else the two
//! locks are never held at once, so no thread ever waits on a lock the other
//! holds. The door never runs the wire on the caller: the frame thread
//! answers the scene call and the pump's drain without blocking on the
//! transport.
//!
//! A transport must not re-enter the door: the worker holds it while the
//! module runs it, and a re-entrant call would deadlock the worker against
//! the door's own drop (`XmlRpcDoor`'s rule, `docs/found/Q568.md`).

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ferroan_scene::http_request::{HttpDoorError, HttpRequestDoor, HttpStartOutcome, HttpStartWho};
use ferroan_scripting::HttpResponsePost;
use uuid::Uuid;

use crate::script_http::{Apply, Dns, ScriptHttp, StartError, StartWho, WireRequest};

/// `MaxInFlightPerObject` (`HttpRequest.cs` 172): the plugin's per-object
/// in-flight cap, keyed by the object the request was made from — the pin's
/// `objectID`, the group's UUID (`LSLSystemAPI.cs` 15170).
const MAX_IN_FLIGHT_PER_OBJECT: usize = 10;

/// `MaxInFlightPerRegion` (`HttpRequest.cs` 173): the plugin's per-region
/// in-flight cap over the engine's own outstanding count — "the core keeps no
/// count Phlox can read" (169-171).
const MAX_IN_FLIGHT_PER_REGION: usize = 200;

/// `ForgottenKept` (`HttpRequest.cs` 162): a forgotten request id is kept ten
/// minutes — "the core times a request out long before that (30 s by default)
/// and a completed one waits one pump pass".
const FORGOTTEN_KEPT: Duration = Duration::from_secs(10 * 60);

/// One send the transport runs (Q372): the door's stand-in for the pin's
/// `SendRequest` body's read of the queued request and its `HttpClient.Send`
/// call (`HttpRequestModule.cs` 606-652). The transport puts the message on
/// the wire and answers what came back; the module applies the answer —
/// redirects, the body read's cut and CR removal, the exception shapes — so
/// the transport answers the raw response and the raw failure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HttpWire {
    /// The request's url — a redirect's new location on a re-send.
    pub url: String,
    /// The method the walk parsed, default "GET".
    pub method: String,
    /// The assembled request headers (`SendRequest`'s `Headers` walk,
    /// 630-631, with the Pragma flag and `Connection: close` at 633-637).
    pub request_headers: Vec<(String, String)>,
    /// The assembled content headers (632-641): the well-known content
    /// headers of the custom set, then `Content-Type` and `Content-Length`
    /// when the body is non-empty.
    pub content_headers: Vec<(String, String)>,
    /// The body text, UTF-8 encoded by the transport as the pin's
    /// `Util.UTF8.GetBytes` does (622-627).
    pub body: String,
    /// The per-request read cap the transport bounds its own read with
    /// (664-676): `(len < 0 || len > HttpBodyMaxLen) ? HttpBodyMaxLen : len`
    /// bytes, where `len` is the response's `Content-Length`.
    pub max_len: i32,
    /// `HttpVerifyCert` (617): the transport's certificate checking.
    pub verify: bool,
}

impl From<WireRequest> for HttpWire {
    fn from(wire: WireRequest) -> Self {
        Self {
            url: wire.url,
            method: wire.method,
            request_headers: wire.assembled.request,
            content_headers: wire.assembled.content,
            body: wire.body,
            max_len: wire.max_len,
            verify: wire.verify,
        }
    }
}

/// What the transport answers (Q372): a response, or the failure the pin's
/// `HttpRequestException` arm turns into a status and a body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HttpWireResult {
    /// A response the wire read: the status, the `Location` when the response
    /// carried one, the body as read, and the `Content-Length` when the
    /// response carried one (`HttpRequestModule.cs` 652-682). The module's
    /// `read_body` applies the read cap and the CR removal to what comes
    /// back; a transport that read past its own cap answers what the pin's
    /// buffer would have held.
    Response {
        status: i32,
        location: Option<String>,
        body: String,
        content_length: Option<i64>,
    },
    /// The wire's own failure: the status the failure carries, or none for
    /// the pin's 499, and the failure's message — the pin's
    /// `OutboundUrlFilterRefusedException.Unwrap(e).Message` (687). The
    /// module's `apply_exception` completes it as the pin's `finally` does,
    /// with no read and no cut. A transport that swallows its failures — the
    /// pin's bare `catch` at 689-692 — answers this with no status and the
    /// empty message, which completes as 499 and the empty text.
    Failure {
        status_code: Option<i32>,
        message: String,
    },
}

/// One job on the door's queue: the request id the worker reads the entry
/// for. The pin's `QueueJob("", SendRequest)` carries no payload either —
/// `SendRequest` re-reads the entry (601-604).
struct Job {
    id: Uuid,
}

/// The pin's tracking state (`HttpRequest.cs` 162-166): the outstanding map
/// a request id keys into, the forgotten map a reset or removal fills, and
/// the dropped count.
#[derive(Default)]
struct Track {
    /// Request id -> (script item, object group).
    outstanding: HashMap<Uuid, (Uuid, Uuid)>,
    /// Request id -> when its script was reset or removed.
    forgotten: HashMap<Uuid, Instant>,
}

/// The region's door over one [`ScriptHttp`]: the module the pin's world
/// answers from `RequestModuleInterface<IHttpRequestModule>`
/// (`HttpRequestModule.cs` 224-226 registers it on every region), the DNS the
/// module's filter lookups ride, the transport its sends run through, and the
/// engine's `HttpInFlightThrottle` the caps sit behind.
pub struct ScriptHttpRequestDoor {
    module: Arc<Mutex<ScriptHttp>>,
    dns: Dns,
    /// The job queue's sender. The door's drop closes it; the worker exits
    /// after the job it is on. The mutex carries it past the `Sync` the
    /// door's own `Send + Sync` supertrait requires — a bare sender is not
    /// `Sync`, and the frame holds the door in an `Arc` behind its request
    /// channel.
    tx: Mutex<Option<Sender<Job>>>,
    /// The worker's handle, taken and joined by the door's drop.
    worker: Mutex<Option<std::thread::JoinHandle<()>>>,
    track: Mutex<Track>,
    /// `HttpInFlightThrottle` (`HttpRequest.cs` 183 —
    /// `HostServices?.HttpInFlightThrottle ?? true`, the engine's property
    /// `PhloxEngine.cs` 311 reads once at `Initialise`). The door takes the
    /// reading at construction from the same key the frame reads: `false`
    /// caps nothing and sleeps nothing — the sleep side is the frame's own.
    /// Ferroan's reading of that key is
    /// `ferroan_scripting::EngineThrottles::http_in_flight_throttle`, which the
    /// scene takes once per open (`frame/scene_open.rs` 192, 353); whoever mounts this
    /// door passes that field and not a second reading of the config, so the
    /// two sides cannot disagree about the switch. Nothing mounts it in
    /// production until the transport row does (`docs/found/Q372.md`), which is
    /// why the parameter is still a `bool`.
    enforce_caps: bool,
    /// The pin's `m_Dropped` (166): responses the ownership check dropped.
    dropped: AtomicU64,
}

impl ScriptHttpRequestDoor {
    /// Wrap one module. `transport` puts an [`HttpWire`] on the wire and
    /// answers what came back; it runs on the door's worker thread, one job
    /// at a time, and must bound itself (the module doc). `enforce_caps` is
    /// the engine's `HttpInFlightThrottle`.
    pub fn new(
        module: Arc<Mutex<ScriptHttp>>,
        dns: Dns,
        transport: impl FnMut(HttpWire) -> HttpWireResult + Send + 'static,
        enforce_caps: bool,
    ) -> Self {
        let (tx, rx) = channel();
        let worker_module = Arc::clone(&module);
        let worker_dns = dns.clone();
        let worker = match std::thread::Builder::new()
            .name("ferroan-http-wire".to_owned())
            .spawn(move || {
                let mut transport: Box<dyn FnMut(HttpWire) -> HttpWireResult + Send> =
                    Box::new(transport);
                run_wire(worker_module, worker_dns, &mut transport, rx);
            }) {
            Ok(handle) => Some(handle),
            Err(error) => {
                // A thread the OS refuses leaves the door answering starts
                // whose jobs never run — the requests stay pending until a
                // stop or the region ends, as a request stuck in the pin's
                // job engine would. The log is the readout; nothing here can
                // fail the scene open.
                tracing::error!(
                    "ferroan-region: the HTTP wire worker did not start: {error}; requests will stay pending"
                );
                None
            }
        };
        Self {
            module,
            dns,
            tx: Mutex::new(Some(tx)),
            worker: Mutex::new(worker),
            track: Mutex::new(Track::default()),
            enforce_caps,
            dropped: AtomicU64::new(0),
        }
    }

    /// The pin's `m_Dropped` (166, incremented at 87): the responses the
    /// ownership check dropped — a forgotten id's late response, or one whose
    /// request Ferroan never tracked. The door's own tests read it. A reset
    /// counts here only for a response that completed before it ran and
    /// drains after: the stop leaves the still-in-flight ones completing
    /// nothing (`HttpRequestModule.cs` 766's `Removed` guard), and the
    /// completed one drops through the forgotten map (`HttpRequest.cs` 215's
    /// arm).
    #[must_use]
    pub fn dropped_count(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }

    /// The module's pending count, for the tests and the replay's evidence.
    #[must_use]
    pub fn pending_len(&self) -> usize {
        lock(&self.module).pending_len()
    }
}

impl Drop for ScriptHttpRequestDoor {
    fn drop(&mut self) {
        // Close the job channel and join the worker, so the door leaves no send
        // running past it. The pin's shutdown is looser: `Close` calls the
        // engine's `Stop` (`HttpRequestModule.cs` 250-253), which cancels the
        // take and disposes the queue without joining (`JobEngine.cs` 96-128),
        // and its worker finishes the job it is on before it leaves the loop
        // (218-261). This join is the stricter reading, so a transport that
        // never returns hangs it — the transport's bound to carry (the module
        // doc) — and the run below is what reads it: the drop cannot return
        // while a send is gated, and an abandon-the-worker mutant returns at
        // once.
        let tx = lock(&self.tx).take();
        drop(tx);
        let worker = lock(&self.worker).take();
        if let Some(worker) = worker {
            let _ = worker.join();
        }
    }
}

impl HttpRequestDoor for ScriptHttpRequestDoor {
    /// `CheckThrottle(m_localID, m_host.OwnerID)` (`LSLSystemAPI.cs` 15059,
    /// `HttpRequestModule.cs` 287-352): the module's buckets on the wall
    /// clock the pin's `DateTime.UtcNow` stands in for. A bound refusal —
    /// the throttle-key cap, which the module reported under its own limit
    /// id — answers [`HttpDoorError::Bound`].
    fn check_throttle(&self, local: u32, owner: Uuid) -> Result<bool, HttpDoorError> {
        let mut module = lock(&self.module);
        module
            .check_throttle(local, owner, wall_seconds())
            .map_err(|_| HttpDoorError::Bound)
    }

    /// `OutboundAllowed(httpMod, "llHttpRequest", url)`
    /// (`LSLSystemAPI.cs` 15071, 15193-15202) over the module's filter: the
    /// body's gates — a text that is not an absolute http or https URL is
    /// admitted — and the module's `CheckAllowed` (`HttpRequestModule.cs`
    /// 452-455). [`ScriptHttp::check_outbound_allowed`] runs both, and the
    /// caller answers the refusal's shape.
    fn outbound_allowed(&self, url: &str) -> bool {
        let mut module = lock(&self.module);
        module.check_outbound_allowed(url, &self.dns)
    }

    /// The start (`LSLSystemAPI.cs` 15173-15175): the plugin's
    /// `HttpRequest.Start(m_itemID, objectID, start, out capped)`
    /// (`HttpRequest.cs` 182-194) — the in-flight caps under the engine's
    /// switch, the outstanding tracking, and inside them the module's
    /// `StartHttpRequest(m_localID, m_itemID, url, paramList, headers, body)`
    /// (`HttpRequestModule.cs` 354-446). The pin's `UUID.Random()` id (357)
    /// is the door's: it generates the id, hands it to the module as
    /// [`StartWho::id`], and tracks it when the module started.
    fn start(
        &self,
        who: HttpStartWho,
        url: &str,
        parameters: &[String],
        headers: &[(String, String)],
        body: &str,
    ) -> Result<HttpStartOutcome, HttpDoorError> {
        let id = Uuid::new_v4();
        // The pin holds `m_TrackLock` across the factory call (182-194), so
        // the caps, the module's start and the tracking are one step; the
        // door holds the track lock across the module lock for the same
        // reason, and no other path holds both (the module doc).
        let mut track = lock(&self.track);
        let capped = self.enforce_caps
            && (track.outstanding.len() >= MAX_IN_FLIGHT_PER_REGION
                || in_flight_for(&track, who.object) >= MAX_IN_FLIGHT_PER_OBJECT);
        if capped {
            // The caps refuse without starting and without shouting (186-
            // 188); the body's 80 ms and the all-zeros key text are the
            // frame's (15176-15180).
            return Ok(HttpStartOutcome {
                request_id: Uuid::nil(),
                capped: true,
            });
        }
        let mut module = lock(&self.module);
        let start_who = StartWho {
            id,
            local: who.local,
            item: who.item,
        };
        match module.start(start_who, url, parameters, headers, body) {
            Ok(_) => {
                // The module started: track the id as the pin does after its
                // factory call (190-192), then queue the send — the pin's
                // `Process()` at the walk's end (444-445) over the job
                // engine (601-604).
                track.outstanding.insert(id, (who.item, who.object));
                drop(track);
                drop(module);
                if let Some(tx) = lock(&self.tx).as_ref()
                    && let Err(error) = tx.send(Job { id })
                {
                    // The worker is gone — a thread the OS refused at
                    // construction, or one that died in a transport. The
                    // request stays pending: the pin's job engine does not
                    // die, and the log is the only readout.
                    tracing::error!(
                        "ferroan-region: an HTTP request job did not reach the wire worker: {error}; request {id} stays pending"
                    );
                }
                Ok(HttpStartOutcome {
                    request_id: id,
                    capped: false,
                })
            }
            // The module's own mime refusal (374-383) answers the all-zeros
            // id without the caps' `capped`: the body's pre-check at 15154
            // makes the path unreachable from `llHTTPRequest`, and the door
            // carries the pin's shape for a caller that reaches it.
            Err(StartError::Mime) => Ok(HttpStartOutcome {
                request_id: Uuid::nil(),
                capped: false,
            }),
            // The parameter walk's `int.Parse` throws (397-399, 426-428):
            // the pin's throw leaves `llHTTPRequest` and the scheduler's
            // timeslice catch terminates the script with a shout
            // (`PhloxExecutionScheduler.cs` 3452-3480); Ferroan stops the
            // script at the refusal without that shout
            // (`docs/found/Q372.md`).
            Err(StartError::Throw) => Err(HttpDoorError::Throw),
            // The module's bounds, each reported under its own limit id at
            // the refusal (`script_http.rs`'s `bound_request`).
            Err(StartError::Bound(_)) => Err(HttpDoorError::Bound),
        }
    }

    /// The pump's drain (`HttpRequest.cs` 58-115): the module's completed
    /// queue, the ownership check the pin's plugin runs before posting
    /// (`Complete` 210-224), and the four-argument event's payload — the
    /// request id's text, the status, the always-empty metadata list the
    /// pin's own comment leaves unimplemented (94-100) and the body. Each
    /// entry carries the prim's local id the pin posts it through
    /// (`PostObjectEvent(req.LocalID, …)`, 102-103), and the frame fans it
    /// out to the prim's scripts.
    ///
    /// The pin's `Complete` answers three owners: the engine's own request
    /// (post), another engine's (post through that engine), and a dropped
    /// one (a reset script's late response, or a request whose script or prim
    /// is gone — 214-223). Ferroan runs one engine and every request its door
    /// started is tracked, so the collapse is complete: an id the track no
    /// longer holds — forgotten by a `forget`, or never tracked — drops and
    /// counts, and the `RunsLive` and inventory checks have nothing left to
    /// decide. The pin's `Offered` gate (`PostObjectEvent` 1975-1977) guards
    /// another engine's offer of a Phlox request; with one engine there is no
    /// offer, and the drain's ownership check is the whole gate.
    fn drain(&self) -> Vec<(u32, HttpResponsePost)> {
        let mut posts = Vec::new();
        loop {
            let completed = lock(&self.module).next_completed();
            let Some(completed) = completed else {
                return posts;
            };
            let ours = {
                let mut track = lock(&self.track);
                if track.outstanding.remove(&completed.id).is_some() {
                    true
                } else {
                    // The forgotten map's remove answers the pin's second
                    // arm (215): a response whose script was reset or removed
                    // since it asked drops either way, and the remove keeps
                    // the map from growing.
                    track.forgotten.remove(&completed.id);
                    false
                }
            };
            if ours {
                posts.push((
                    completed.local,
                    HttpResponsePost {
                        request_id: completed.id.to_string().into_bytes(),
                        status: completed.status,
                        body: completed.body.into_bytes(),
                    },
                ));
            } else {
                self.dropped.fetch_add(1, Ordering::Relaxed);
                tracing::debug!(
                    "ferroan-region: late http_response {} dropped (script reset or gone)",
                    completed.id
                );
            }
        }
    }

    /// `HttpRequestPlugin.RemoveEvents(m_localID, m_itemID, stopInCore:
    /// false)` plus `StopHttpRequestsInCore` (`LSLSystemAPI.cs` 826, 831-836,
    /// `HttpRequest.cs` 231-256): the script is reset or removed — its
    /// outstanding requests move to the forgotten map, ids older than ten
    /// minutes are pruned as the pin's `RemoveEvents` does (243-250), and the
    /// module stops the ones still in flight (`StopHttpRequest`
    /// `HttpRequestModule.cs` 465-473). The pin splits the two halves —
    /// `ReleaseScriptResources` forgets first, then `WhileHeld` stops the
    /// core (826, 831-836) — and the door runs them in the same order; a
    /// response applying between the halves finds its entry gone and answers
    /// [`Apply::Ignored`], as the pin's `Complete` does when the forgotten map
    /// takes it (`HttpRequest.cs` 210-224, that arm at 215) and as the module's
    /// own `Removed` guards do (`HttpRequestModule.cs` 608, 643, 648 and the
    /// `finally`'s 696).
    ///
    /// The caller is the frame's release hook: installing the door puts the
    /// hook on the script thread, and `apply_reset` runs it at every
    /// `llResetScript` of a held session (Q372's review FIX — the pin's
    /// `OnScriptReset` runs `ReleaseScriptResources(ScriptEnd.Reset)`,
    /// `LSLSystemAPI.cs` 693, 826). The door's own tests drive it directly as
    /// well, and the replay's sections all answer a script that is still
    /// held; the reset's end-to-end run is
    /// `crates/ferroan-region/tests/http_reset_release.rs`.
    fn forget(&self, local: u32, item: Uuid) {
        {
            let mut track = lock(&self.track);
            let mine: Vec<Uuid> = track
                .outstanding
                .iter()
                .filter(|(_, (entry_item, _))| *entry_item == item)
                .map(|(id, _)| *id)
                .collect();
            let now = Instant::now();
            for id in mine {
                if track.outstanding.remove(&id).is_some() {
                    track.forgotten.insert(id, now);
                }
            }
            let old: Vec<Uuid> = track
                .forgotten
                .iter()
                .filter(|(_, when)| now.duration_since(**when) > FORGOTTEN_KEPT)
                .map(|(id, _)| *id)
                .collect();
            for id in old {
                track.forgotten.remove(&id);
            }
        }
        lock(&self.module).stop(local, item, wall_seconds());
    }
}

/// The worker's loop (Q372): one job at a time, as the pin's job engine runs
/// its queue (`HttpRequestModule.cs` 218 — max threads 8 by default, and the
/// engine's own sends serialize on the entry's `Removed` guard anyway). Each
/// job reads the entry the way `SendRequest` does (606-646), runs the
/// transport, and applies the answer; a redirect re-reads the entry and
/// re-sends, as the pin's `finally` re-queues `Process()` (745-750) and the
/// re-queued `SendRequest` re-reads the new url.
fn run_wire(
    module: Arc<Mutex<ScriptHttp>>,
    dns: Dns,
    transport: &mut Box<dyn FnMut(HttpWire) -> HttpWireResult + Send>,
    rx: Receiver<Job>,
) {
    while let Ok(job) = rx.recv() {
        // The entry the pin's `Removed` guard answers for (608-609): a
        // request stopped between its start and this job skips the send.
        let Some(wire) = lock(&module).wire_request(job.id) else {
            continue;
        };
        let mut result = transport(HttpWire::from(wire));
        loop {
            let outcome = {
                let mut module = lock(&module);
                match &result {
                    HttpWireResult::Response {
                        status,
                        location,
                        body,
                        content_length,
                    } => module.apply_response(
                        job.id,
                        *status,
                        location.as_deref(),
                        body,
                        *content_length,
                        &dns,
                    ),
                    HttpWireResult::Failure {
                        status_code,
                        message,
                    } => {
                        module.apply_exception(job.id, *status_code, message);
                        None
                    }
                }
            };
            match outcome {
                Some(Apply::Redirect { .. }) => {
                    // The redirect updated the entry's url (745-750); the
                    // re-send reads it fresh, and a stop in between skips the
                    // re-send as the guard does.
                    let Some(wire) = lock(&module).wire_request(job.id) else {
                        break;
                    };
                    result = transport(HttpWire::from(wire));
                }
                // `Apply::Done` completed the entry into the module's
                // queue, which the frame's drain takes; `Apply::Ignored` and
                // `None` answered a stopped entry, and the pin's `Removed`
                // guard skips the completion the same way (766).
                _ => break,
            }
        }
    }
}

/// The plugin's `InFlightFor(objectID)` (`HttpRequest.cs` 196-203): the
/// object's outstanding count.
fn in_flight_for(track: &Track, object: Uuid) -> usize {
    track
        .outstanding
        .values()
        .filter(|(_, entry_object)| *entry_object == object)
        .count()
}

/// The wall clock the pin's `CheckThrottle` reads with `DateTime.UtcNow`
/// (`HttpRequestModule.cs` 287-352): seconds since the epoch, as an `f64`.
fn wall_seconds() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs_f64())
        .unwrap_or(0.0)
}

/// A mutex lock that answers the poisoned state's inner value: the pin has no
/// poisoning, and a panic that poisoned a lock took the frame's state with
/// it — the door's next call reads what the previous one left
/// (`XmlRpcDoor`'s rule).
fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicUsize;

    use super::*;

    /// The module over the pin's defaults, the config the recording's harness
    /// runs (`Sleeps.cs`'s `HttpHarness` builds the same module the same way).
    fn test_module() -> Arc<Mutex<ScriptHttp>> {
        Arc::new(Mutex::new(
            ScriptHttp::new(
                crate::script_http::HttpConfig::pin_defaults(0),
                &Dns::default(),
            )
            .expect("the pin defaults build"),
        ))
    }

    fn who(index: u32, object: u128) -> HttpStartWho {
        HttpStartWho {
            local: index,
            item: Uuid::from_u128(0x3720_0000 + index as u128),
            object: Uuid::from_u128(object),
        }
    }

    /// Wait until the worker has applied every job's answer, bounded against
    /// what a scheduled thread takes — the xmlrpc door test's rule against a
    /// constant settle a loaded host can lose.
    fn wait_pending_gone(module: &Arc<Mutex<ScriptHttp>>) {
        let start = Instant::now();
        while lock(module).pending_len() > 0 {
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "the worker did not finish the jobs within twenty seconds"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// The normal path end to end: the start tracks and queues, the worker
    /// reads the entry the way `SendRequest` does, the transport's answer
    /// completes it, and the drain posts the four-argument event's payload —
    /// the id's text, the status, the body — under the prim's local id. The
    /// wire the transport saw carries the assembled request: the method the
    /// walk parsed, the custom header, the body and the read cap.
    #[test]
    fn the_start_sends_the_wire_and_the_drain_posts_the_response() {
        let module = test_module();
        let seen: Arc<Mutex<Vec<HttpWire>>> = Arc::new(Mutex::new(Vec::new()));
        let seen_for_transport = Arc::clone(&seen);
        let door = ScriptHttpRequestDoor::new(
            Arc::clone(&module),
            Dns::default(),
            move |wire: HttpWire| {
                seen_for_transport
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .push(wire);
                HttpWireResult::Response {
                    status: 200,
                    location: None,
                    body: "body-ok\r\nsecond".to_owned(),
                    content_length: None,
                }
            },
            true,
        );
        let asker = who(1, 0x3720_0001);
        let parameters: Vec<String> = vec![
            "0".to_owned(),
            "POST".to_owned(),
            "5".to_owned(),
            "X-Custom".to_owned(),
            "value".to_owned(),
        ];
        let headers = vec![("X-Custom".to_owned(), "value".to_owned())];
        let outcome = door
            .start(
                asker,
                "http://q372-door.invalid/x",
                &parameters,
                &headers,
                "the body",
            )
            .expect("the start ran");
        assert!(!outcome.capped, "the cap refused a lone request");
        assert_ne!(outcome.request_id, Uuid::nil(), "the start answered no id");

        wait_pending_gone(&module);

        let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(seen.len(), 1, "the worker ran the send once");
        assert_eq!(seen[0].url, "http://q372-door.invalid/x");
        assert_eq!(seen[0].method, "POST", "the walk's method");
        assert_eq!(seen[0].body, "the body");
        assert_eq!(seen[0].max_len, 2048, "the default read cap");
        assert!(seen[0].verify, "the default certificate flag");
        assert!(
            seen[0]
                .request_headers
                .iter()
                .any(|(name, value)| name == "X-Custom" && value == "value"),
            "the custom header rode the wire: {:?}",
            seen[0].request_headers
        );
        assert!(
            seen[0]
                .request_headers
                .iter()
                .any(|(name, value)| name == "Connection" && value == "close"),
            "the send's connection close: {:?}",
            seen[0].request_headers
        );
        assert!(
            seen[0]
                .content_headers
                .iter()
                .any(|(name, _)| name == "Content-Type"),
            "the body's content type: {:?}",
            seen[0].content_headers
        );
        drop(seen);

        let posts = door.drain();
        assert_eq!(posts.len(), 1, "the drain answered one response: {posts:?}");
        let (local, post) = &posts[0];
        assert_eq!(*local, asker.local, "the post names the wrong prim");
        assert_eq!(
            post.request_id,
            outcome.request_id.to_string().into_bytes(),
            "the post carries the wrong request id"
        );
        assert_eq!(post.status, 200);
        // The module's read removes every CR (680): the body rides without
        // the line break, both lines kept.
        assert_eq!(post.body, b"body-ok\nsecond".to_vec());
        assert_eq!(door.dropped_count(), 0);
        // A second drain answers nothing: the queue is the pin's, drained
        // once (506-512).
        assert!(door.drain().is_empty());
    }

    /// The transport failure's shapes through the module's exception arm:
    /// the pin's `HttpRequestException` with no status completes as 499 and
    /// the message (684-688, 766-771), a status rides as it is, and the
    /// swallow arm — no status, empty message — completes as 499 and the
    /// empty text. The message rides with no read and no cut: a message past
    /// the request's 2048-byte read cap stays whole, which the response
    /// path's `read_body` would have cut.
    #[test]
    fn the_failure_shapes_complete_as_the_pins_finally_does() {
        let module = test_module();
        let calls: Arc<AtomicUsize> = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&calls);
        let long = "x".repeat(4096);
        let long_for_transport = long.clone();
        let door = ScriptHttpRequestDoor::new(
            Arc::clone(&module),
            Dns::default(),
            move |_| {
                let call = counter.fetch_add(1, Ordering::Relaxed);
                match call {
                    0 => HttpWireResult::Failure {
                        status_code: None,
                        message: "connection refused".to_owned(),
                    },
                    1 => HttpWireResult::Failure {
                        status_code: Some(503),
                        message: "unavailable".to_owned(),
                    },
                    2 => HttpWireResult::Failure {
                        status_code: None,
                        message: long_for_transport.clone(),
                    },
                    // The swallow arm: no status, no body.
                    _ => HttpWireResult::Failure {
                        status_code: None,
                        message: String::new(),
                    },
                }
            },
            true,
        );
        for index in 0..4u32 {
            let outcome = door
                .start(
                    who(index + 2, 0x3720_0000 + index as u128),
                    "http://q372-door.invalid/f",
                    &[],
                    &[],
                    "",
                )
                .expect("the start ran");
            assert_ne!(outcome.request_id, Uuid::nil());
        }
        wait_pending_gone(&module);
        let posts = door.drain();
        assert_eq!(posts.len(), 4, "every failure completed: {posts:?}");
        assert_eq!(posts[0].1.status, 499, "no status answers 499");
        assert_eq!(posts[0].1.body, b"connection refused".to_vec());
        assert_eq!(posts[1].1.status, 503);
        assert_eq!(posts[1].1.body, b"unavailable".to_vec());
        assert_eq!(posts[2].1.status, 499);
        assert_eq!(
            posts[2].1.body,
            long.as_bytes(),
            "the exception message rides whole, past the read cap"
        );
        assert_eq!(posts[3].1.status, 499, "the swallow arm completes 499");
        assert!(posts[3].1.body.is_empty(), "the swallow arm's empty text");
    }

    /// A redirect re-sends against the new location and the completion
    /// carries the last response: the pin's `finally` re-queues `SendRequest`
    /// (745-750), the re-queued send re-reads the entry's url, and the
    /// redirect's own response never completes. The redirect target passes
    /// the module's filter the way the recording's `.invalid` hosts do — the
    /// lookup fails and the allow's catch allows.
    #[test]
    fn the_redirect_re_sends_and_only_the_last_completes() {
        let module = test_module();
        let seen: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let seen_for_transport = Arc::clone(&seen);
        let door = ScriptHttpRequestDoor::new(
            Arc::clone(&module),
            Dns::default(),
            move |wire: HttpWire| {
                seen_for_transport
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .push(wire.url.clone());
                if wire.url.ends_with("/first") {
                    HttpWireResult::Response {
                        status: 302,
                        location: Some("http://q372-door.invalid/second".to_owned()),
                        body: String::new(),
                        content_length: None,
                    }
                } else {
                    HttpWireResult::Response {
                        status: 200,
                        location: None,
                        body: "after-the-hop".to_owned(),
                        content_length: None,
                    }
                }
            },
            true,
        );
        let outcome = door
            .start(
                who(3, 0x3720_0003),
                "http://q372-door.invalid/first",
                &[],
                &[],
                "",
            )
            .expect("the start ran");
        wait_pending_gone(&module);
        let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(
            *seen,
            vec![
                "http://q372-door.invalid/first".to_owned(),
                "http://q372-door.invalid/second".to_owned(),
            ],
            "the redirect re-sent to the new location"
        );
        drop(seen);
        let posts = door.drain();
        assert_eq!(posts.len(), 1, "only the last response completes");
        assert_eq!(posts[0].1.status, 200);
        assert_eq!(posts[0].1.body, b"after-the-hop".to_vec());
        assert_eq!(
            posts[0].1.request_id,
            outcome.request_id.to_string().into_bytes()
        );
    }

    /// The per-object cap (`HttpRequest.cs` 172, 186-191): ten outstanding
    /// requests for one object, and the eleventh refuses without starting —
    /// the all-zeros id, `capped`, no pending entry. The region cap (173) is
    /// the same shape at two hundred outstanding across the objects.
    ///
    /// The counts are the outstanding map's alone, so the transport needs no
    /// gate: a completed response leaves its slot until the drain takes it
    /// (the pin's count is the plugin's, not the module's — 169-171), and the
    /// assertions below hold whichever order the worker runs in. The drain
    /// frees the two hundred, and the object's eleventh slot takes a retry.
    #[test]
    fn the_caps_refuse_the_eleventh_and_the_two_hundred_and_first() {
        let module = test_module();
        let door = ScriptHttpRequestDoor::new(
            Arc::clone(&module),
            Dns::default(),
            |_| HttpWireResult::Response {
                status: 200,
                location: None,
                body: "ok".to_owned(),
                content_length: None,
            },
            true,
        );

        // The object cap: ten for one object pass, the eleventh refuses.
        let object_a = 0x3720_000Au128;
        for index in 0..10u32 {
            let outcome = door
                .start(
                    who(index, object_a),
                    "http://q372-door.invalid/cap",
                    &[],
                    &[],
                    "",
                )
                .expect("the start ran");
            assert!(!outcome.capped, "request {index} was capped early");
        }
        let eleventh = door
            .start(
                who(10, object_a),
                "http://q372-door.invalid/cap",
                &[],
                &[],
                "",
            )
            .expect("the start ran");
        assert!(
            eleventh.capped,
            "the eleventh request for the object passed"
        );
        assert_eq!(eleventh.request_id, Uuid::nil());
        // No pending-length check here: the immediate transport applies the
        // responses as the worker takes them, and a finished request leaves
        // the module's pending map — the caps count the door's outstanding
        // map, which only the drain frees. The two hundred posts below are
        // the proof the refused requests never started.

        // Fill the region: nineteen more objects, ten each — every one under
        // its own object's ten, and the region's count at two hundred.
        for group in 0..19u32 {
            let object = 0x3720_0100 + u128::from(group);
            for slot in 0..10u32 {
                let outcome = door
                    .start(
                        who(20 + group * 10 + slot, object),
                        "http://q372-door.invalid/region",
                        &[],
                        &[],
                        "",
                    )
                    .expect("the start ran");
                assert!(
                    !outcome.capped,
                    "group {group} slot {slot} was capped early"
                );
            }
        }

        // The region cap: the two hundred and first refuses whatever its
        // object — the outstanding count is full.
        let two_hundred_first = door
            .start(
                who(211, 0x3720_0200),
                "http://q372-door.invalid/region",
                &[],
                &[],
                "",
            )
            .expect("the start ran");
        assert!(
            two_hundred_first.capped,
            "the region cap did not refuse at two hundred outstanding"
        );
        assert_eq!(two_hundred_first.request_id, Uuid::nil());

        // The drain frees the two hundred slots.
        wait_pending_gone(&module);
        let posts = door.drain();
        assert_eq!(posts.len(), 200, "the two hundred completed");
        assert_eq!(door.dropped_count(), 0);

        // The freed object slot: the eleventh request now starts.
        let retry = door
            .start(
                who(10, object_a),
                "http://q372-door.invalid/cap",
                &[],
                &[],
                "",
            )
            .expect("the start ran");
        assert!(!retry.capped, "the freed slot did not take the retry");
        wait_pending_gone(&module);
        let retry_posts = door.drain();
        assert_eq!(retry_posts.len(), 1, "the retry completed");
    }

    /// The reset seam (`HttpRequest.cs` 231-256): `forget` moves the item's
    /// outstanding ids to the forgotten map and stops the module's entries,
    /// and a response that lands after it drops — never posted — because its
    /// id is no longer outstanding. The forgotten map's own drop counts as
    /// the pin's `m_Dropped` does (87, 166).
    #[test]
    fn a_forgotten_scripts_response_drops() {
        let module = test_module();
        let (gate_tx, gate_rx) = channel::<()>();
        let door = ScriptHttpRequestDoor::new(
            Arc::clone(&module),
            Dns::default(),
            move |_| {
                let _ = gate_rx.recv();
                HttpWireResult::Response {
                    status: 200,
                    location: None,
                    body: "late".to_owned(),
                    content_length: None,
                }
            },
            true,
        );
        let asker = who(4, 0x3720_0004);
        door.start(asker, "http://q372-door.invalid/late", &[], &[], "")
            .expect("the start ran");
        // The script is removed while the send is in flight: the outstanding
        // id moves to the forgotten map and the module's entry stops.
        door.forget(asker.local, asker.item);
        // The release comes before any assertion: a panic below unwinds
        // through the door's drop, and the drop joins the worker — a worker
        // still gated would hang it instead of reporting the failure.
        gate_tx.send(()).expect("the gate takes a release");
        wait_pending_gone(&module);
        assert_eq!(
            lock(&module).pending_len(),
            0,
            "the stop did not remove the pending entry"
        );
        let posts = door.drain();
        assert!(posts.is_empty(), "the forgotten script's response posted");
        // The response never completed — the stopped entry answered the
        // apply with nothing — so the drop count stays at the pin's zero for
        // a request that never reached its queue.
        assert_eq!(door.dropped_count(), 0);
    }

    /// A completed response whose script was forgotten before the drain
    /// drops through the forgotten map's own arm (`HttpRequest.cs` 215): the
    /// id is no longer outstanding, the forgotten map takes it, and the pin's
    /// dropped count moves.
    #[test]
    fn a_completed_then_forgotten_response_drops_through_the_forgotten_map() {
        let module = test_module();
        let door = ScriptHttpRequestDoor::new(
            Arc::clone(&module),
            Dns::default(),
            |_| HttpWireResult::Response {
                status: 200,
                location: None,
                body: "early".to_owned(),
                content_length: None,
            },
            true,
        );
        let asker = who(5, 0x3720_0005);
        let outcome = door
            .start(asker, "http://q372-door.invalid/early", &[], &[], "")
            .expect("the start ran");
        wait_pending_gone(&module);
        // The response is completed but not drained: the script is forgotten
        // first, as a reset between the send and the pump pass is.
        door.forget(asker.local, asker.item);
        let posts = door.drain();
        assert!(posts.is_empty(), "the forgotten response posted");
        assert_eq!(door.dropped_count(), 1, "the forgotten drop did not count");
        assert_ne!(outcome.request_id, Uuid::nil());
    }

    /// The throttle and the outbound filter pass through to the module: a
    /// fresh prim answers the pin's first-sight true, and the pin's default
    /// blacklist — loopback refused (`OutboundUrlFilter.cs` 136) — refuses
    /// the loopback URL while an unresolvable host passes the lookup's allow.
    #[test]
    fn the_throttle_and_filter_pass_through() {
        let module = test_module();
        let door = ScriptHttpRequestDoor::new(
            Arc::clone(&module),
            Dns::default(),
            |_| unreachable!("the gate tests never send"),
            true,
        );
        assert!(
            door.check_throttle(9, Uuid::from_u128(0x3720_0009))
                .expect("no bound"),
            "a fresh prim did not answer the pin's first-sight true"
        );
        assert!(
            door.outbound_allowed("http://q372-door.invalid/ok"),
            "the lookup's allow refused an unresolvable host"
        );
        assert!(
            !door.outbound_allowed("http://127.0.0.1/x"),
            "the default blacklist admitted loopback"
        );
        assert!(
            door.outbound_allowed("/relative"),
            "the body's first gate refused a relative text"
        );
    }

    /// A poisoned module lock answers its inner state, as every other door in
    /// the region reads it: the panic that poisoned the lock is not this
    /// call's to re-raise.
    #[test]
    fn a_poisoned_module_lock_still_answers() {
        let module = test_module();
        let door = ScriptHttpRequestDoor::new(
            Arc::clone(&module),
            Dns::default(),
            |_| unreachable!("the poison test never sends"),
            true,
        );
        // Poison the lock from another thread by panicking under it.
        let module_for_poison = Arc::clone(&module);
        let handle = std::thread::spawn(move || {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let _guard = module_for_poison.lock().expect("the lock is fresh");
                // A panic under the guard poisons the mutex.
                panic!("poison");
            }));
        });
        let _ = handle.join();
        assert!(
            door.check_throttle(11, Uuid::from_u128(0x3720_000B))
                .is_ok(),
            "the poisoned lock did not answer"
        );
        let _ = door.drain();
    }

    /// The door's drop joins its worker rather than abandoning it, which is the
    /// half of `impl Drop` no test read: the self-review's check 4 named the
    /// gap — the join is unconditional and the one gated transport in this file
    /// releases its gate before the door drops (`a_forgotten_scripts_response_
    /// drops`'s own comment says why it must), so a mutant that dropped the join
    /// and left the worker running passed the workspace. The remedy the finding
    /// offered cannot be run as written: a transport that never returns cannot
    /// complete the teardown, so the test would hang where it means to prove.
    /// The gate is therefore released here by the test, and what the run reads is
    /// the order — the drop does not return while the send is gated, and the
    /// send's answer lands before the drop does. The pin's shutdown waits on
    /// none of this (`JobEngine.Stop` cancels the take and disposes the queue
    /// without joining, `JobEngine.cs` 96-128), which is why the bound stays the
    /// transport's to carry and the module doc says so.
    #[test]
    fn the_drop_joins_the_worker_rather_than_abandoning_it() {
        /// Wait up to `bound` for `marker` in the order the two threads record,
        /// answering whether it arrived — the bound `wait_pending_gone` keeps,
        /// so a loaded host loses a settle rather than the run.
        fn waited_for(
            order: &Arc<Mutex<Vec<&'static str>>>,
            marker: &'static str,
            bound: Duration,
        ) -> bool {
            let start = Instant::now();
            loop {
                if lock(order).contains(&marker) {
                    return true;
                }
                if start.elapsed() >= bound {
                    return false;
                }
                std::thread::sleep(Duration::from_millis(1));
            }
        }

        let module = test_module();
        let (entered_tx, entered_rx) = channel::<()>();
        let (gate_tx, gate_rx) = channel::<()>();
        // What the two threads record and the order they record it in.
        let order = Arc::new(Mutex::new(Vec::<&'static str>::new()));
        let door = ScriptHttpRequestDoor::new(
            Arc::clone(&module),
            Dns::default(),
            {
                let order = Arc::clone(&order);
                move |_wire: HttpWire| {
                    let _ = entered_tx.send(());
                    // The gate holds the send where the drop can meet it.
                    let _ = gate_rx.recv();
                    lock(&order).push("transport");
                    HttpWireResult::Response {
                        status: 200,
                        location: None,
                        body: "joined".to_owned(),
                        content_length: None,
                    }
                }
            },
            true,
        );
        // The release rides a guard declared after the door, so it runs first
        // when an assertion below unwinds: the release this run needs cannot
        // become the hang it is written to avoid, on the failure path either.
        struct Releases(Mutex<Option<Sender<()>>>);
        impl Drop for Releases {
            fn drop(&mut self) {
                if let Some(sender) = lock(&self.0).take() {
                    let _ = sender.send(());
                }
            }
        }
        let releases = Releases(Mutex::new(Some(gate_tx)));

        let asker = who(12, 0x3720_000C);
        door.start(asker, "http://q372-door.invalid/join", &[], &[], "")
            .expect("the start ran");
        entered_rx
            .recv_timeout(Duration::from_secs(20))
            .expect("the worker did not reach the transport within twenty seconds");

        let order_for_drop = Arc::clone(&order);
        let dropper = std::thread::Builder::new()
            .name("q372-door-drop".to_owned())
            .spawn(move || {
                lock(&order_for_drop).push("drop-started");
                drop(door);
                lock(&order_for_drop).push("drop-returned");
            })
            .expect("the dropping thread starts");

        // The window: the dropping thread is running and the send is gated, so
        // the drop cannot have returned. An abandoning mutant returns at once
        // and fails here — the assertion the finding's gap leaves open.
        assert!(
            waited_for(&order, "drop-started", Duration::from_secs(20)),
            "the dropping thread never started"
        );
        assert!(
            !waited_for(&order, "drop-returned", Duration::from_secs(2)),
            "the drop returned while the send was still gated, so the door abandoned its worker"
        );

        // Release the send: the drop returns after the answer lands, the order
        // says so, and the module applied it.
        lock(&releases.0)
            .take()
            .expect("the guard holds the gate's sender")
            .send(())
            .expect("the gate takes a release");
        assert!(
            waited_for(&order, "drop-returned", Duration::from_secs(20)),
            "the drop did not return after the gated send did"
        );
        dropper.join().expect("the dropping thread panicked");
        assert_eq!(
            *lock(&order),
            ["drop-started", "transport", "drop-returned"],
            "the drop did not wait for the send's answer"
        );
        wait_pending_gone(&module);
        assert_eq!(
            lock(&module).pending_len(),
            0,
            "the gated send's answer was not applied"
        );
    }
}
