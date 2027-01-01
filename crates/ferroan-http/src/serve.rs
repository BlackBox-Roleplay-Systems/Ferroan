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
// Also cited, and carrying no notice of its own:
//   Source/OpenSim.Framework.Servers.HttpServer/OSHttpServer/HttpClientContext.cs,
//   Source/OpenSim.Framework.Servers.HttpServer/OSHttpServer/IHttpClientContext.cs,
//   Source/OpenSim.Framework.Servers.HttpServer/OSHttpServer/HttpResponse.cs,
//   and 2 more.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Framework.Servers.HttpServer/OSHttpServer/HttpClientContext.cs
//   Source/OpenSim.Framework.Servers.HttpServer/OSHttpServer/ContextTimeoutManager.cs
//   Source/OpenSim.Framework.Servers.HttpServer/OSHttpServer/IHttpClientContext.cs
//   Source/OpenSim.Framework.Servers.HttpServer/OSHttpServer/HttpResponse.cs
//   Source/OpenSim.Framework.Servers.HttpServer/OSHttpServer/HttpListener.cs
//   Source/OpenSim.Framework.Servers.HttpServer/OSHttpServer/HttpContextFactory.cs
//   Source/OpenSim.Framework.Servers.HttpServer/BaseHttpServer.cs
//   Source/OpenSim.Framework/BasicDOSProtector.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The silence budgets and the connection caps every Ferroan listener serves
//! under.
//!
//! At the pin every accepted connection is an `HttpClientContext` that
//! `ContextTimeoutManager` watches from one process-wide thread, and that watch
//! is what ends a connection that stops answering:
//!
//! - `HttpClientContext.cs` 42-46 (Pin10 `7dbaf74dd6`) declares the four
//!   budgets — `TimeoutFirstLine = 10000`, `TimeoutRequestReceived = 30000`,
//!   `TimeoutMaxIdle = 180000` and `m_TimeoutKeepAlive = 30000`. Nothing in the
//!   tree reads any of them from configuration, and a census of the tree's C#
//!   finds each of the first three mentioned exactly twice, at its declaration
//!   and at the one read in `ContextTimeoutManager.cs`. `TimeoutKeepAlive` is
//!   the exception: the interface declares it (`IHttpClientContext.cs` 25),
//!   `HttpResponse.Send` writes it (339, 344), `HttpResponse` reads it (272) and
//!   `ContextTimeoutManager` measures it (303). So all four are fixed, and the
//!   rows in `docs/limits/` say so.
//! - `ContextTimeoutManager.cs` 256-318 (`ContextTimedOut`) applies them in one
//!   order and stops at the first that is due: the first-line budget while
//!   `FirstRequestLineReceived` is false, the request budget while
//!   `FullRequestReceived` is false, the keep-alive budget from
//!   `MonitorKeepaliveStartMS`, and last `TimeoutMaxIdle` from
//!   `LastActivityTimeMS`.
//! - `LastActivityTimeMS` is not "the last byte read or written". It is assigned
//!   at `StartMonitoringContext` (`ContextTimeoutManager.cs` 322), at the
//!   request line (`HttpClientContext.cs` 197), at request completion (453) and
//!   on the send path (500, 518, 531, 558, 589, 654). `OnBodyBytesReceived`
//!   (161-164) and `OnHeaderReceived` (172-183) append bytes and leave it
//!   alone. So a client that drips an incomplete request line is closed on the
//!   first-line budget measured from the accept, and neither a header block nor
//!   a body moves the stamp.
//! - `ContextTimeoutManager.cs` 233-254 (`ProcessContextTimeouts`) ends a
//!   context that is due by calling `HttpClientContext.Disconnect` with
//!   `SocketError.TimedOut`, and `HttpClientContext.cs` 309-340 (`Disconnect`)
//!   flushes its queue only when the error is `Success`. **A timing-out client
//!   gets a bare TCP close and no status line**, which is what this module does
//!   too.
//! - `HttpResponse.cs` 328-346 (`Send`) overwrites `TimeoutKeepAlive` with
//!   `m_keepAlive * 1000` on every keep-alive response, and `m_keepAlive`
//!   defaults to 60 (`HttpResponse.cs` 19), clamped at `MAXKEEPALIVE`, 120 s
//!   (`HttpClientContext.cs` 21 and the setter at 58-65). The 30 s field
//!   default is therefore never the figure that fires on a connection that has
//!   served a request: an idle keep-alive connection ends 60 s after its
//!   response, and the pin advertises that same figure in its own
//!   `Keep-Alive:timeout=` header (`HttpResponse.cs` 272-278).
//!
//! Three facts about the pin's flags shape the state machine below.
//! `FirstRequestLineReceived` is set in `OnRequestLine` (`HttpClientContext.cs`
//! 194) and `FullRequestReceived` in `OnRequestCompleted` (452), and neither is
//! reset between requests on one connection — `Cleanup` (247-248) is the only
//! reset — so once a keep-alive connection has served a request the first two
//! checks are skipped for the rest of its life. `TriggerKeepalive` is set in
//! `EndSendResponse` (550, 570), the send-completion path, so the keep-alive
//! budget starts when the response has gone out rather than when the request was
//! received. And `OnRequestLine` clears `TriggerKeepalive` and
//! `MonitorKeepaliveStartMS` and re-stamps `LastActivityTimeMS` (195-197), so
//! the next request line on a reused connection disarms the keep-alive monitor
//! and puts the connection back under `TimeoutMaxIdle` until the response to it
//! has gone out.
//!
//! # What the pin does not have
//!
//! The pin caps nothing. `OSHttpListener.AcceptLoop` (`HttpListener.cs`
//! 123-209) accepts in one sequential loop with no connection counter, and
//! `HttpContextFactory.m_activeContexts` (`HttpContextFactory.cs` 15, 49, 63) is
//! written and removed from but its `Count` is never read; the listen backlog is
//! 64 (`BaseHttpServer.cs` 2021). The only per-client concurrency bound in the
//! tree is `BasicDosProtectorOptions.MaxConcurrentSessions`
//! (`BasicDOSProtector.cs` 266), and no site sets it above its 0 default, so it is
//! inert at this pin. The two caps here are therefore Ferroan's own figures,
//! under their own limit ids, with the arithmetic that chose them recorded in
//! [`Limits::pin`] and in their own rows.
//!
//! # The four phases
//!
//! A connection walks four phases and the phase decides both the budget and the
//! limit id a stop is reported under. Every budget is a *silence* budget: it
//! runs from a mark and not from every byte read. The pin stamps
//! `LastActivityTimeMS` at the accept, the request line, at request completion
//! and on every byte written, and leaves it alone for a header block or a
//! body; this build stamps the header block's blank line in place of request
//! completion, the one mark the two differ on, and that divergence is
//! recorded below.
//!
//! | phase | entered when | measured from | budget | pin |
//! | --- | --- | --- | --- | --- |
//! | `Silent` | the socket was accepted | the accept | `http.header-timeout`, 10 s | `TimeoutFirstLine` |
//! | `Line` | a complete request line ended | that request line | `http.request-timeout`, 30 s | `TimeoutRequestReceived` |
//! | `Request` | the header block's blank line ended, or a served connection's next request line ended | that mark | `http.max-idle`, 180 s | `TimeoutMaxIdle` |
//! | `KeepAlive` | the first byte of a response went out | that byte | `http.idle-timeout`, 60 s | `TimeoutKeepAlive` |
//!
//! A connection walks the first three in order and then, once a response has
//! gone out, returns to `Request` on its next request line and to `KeepAlive`
//! when the response to that goes out. That is the pin's own flag lifecycle:
//! `OnRequestLine` clears the keep-alive monitor (`HttpClientContext.cs`
//! 195-197) and `EndSendResponse` arms it again (570). One difference is
//! recorded rather than hidden: the pin's `FullRequestReceived` covers the whole
//! request including its body, while the blank line that ends the header block
//! arrives before the body, so a client that sends its headers and then stalls
//! its body is under `http.max-idle` here and under `http.request-timeout` at
//! the pin. That is looser, not stricter, and `http.connections-per-peer` is
//! what bounds how many of those one address can hold at once.
//!
//! The fourth phase differs in when it starts. The pin does not run its
//! keep-alive check at all until a response has finished going out —
//! `TriggerKeepalive` is cleared when the request completes and set again in
//! `EndSendResponse` (`HttpClientContext.cs` 450, 570) — so during a transfer
//! the pin is under `TimeoutMaxIdle`, refreshed per chunk by `TrySendResponse`
//! (518). Ferroan moves to `http.idle-timeout` at the first byte out and
//! refreshes it on every byte after, so a transfer that is making progress is
//! never cut here either, and a transfer that stalls is cut at 60 s rather than
//! at 180 s. `AsyncWrite` gives no end-of-response signal to arm from. The pin
//! also disarms the monitor when the next request line ends (`OnRequestLine`,
//! 195-196), and that is the return to `Request` the table above records.
//!
//! The pin's `TimeoutMaxIdle` is the budget a handler runs under, and at the pin
//! the handler runs inline where the request arrives — `BaseHttpServer.cs` 559
//! takes it from the listener's request event and 591 calls `HandleRequest`
//! directly, with no queue and no task per request in between — so a handler
//! that outlives it loses the connection with it. This keeps the outcome and not the route. The budget is
//! enforced at the connection's next read or write, and hyper makes the next read
//! while the handler is still running, so a handler that outlives
//! `http.max-idle` of silence ends its connection there and its response is never
//! written. A grid's own database waits have to fit inside the budget. What the
//! budget does not do is let a handler finish for a client that has gone: the
//! handler is dropped with the connection it was serving, and running a
//! state-changing request to its end anyway is the point this item's split leaves
//! open.
//!
//! The write carries the same check as the read, for the case the read cannot
//! reach: a client that stops reading while a response is still going out blocks
//! the write, and no read is made meanwhile, so a response that cannot finish
//! inside the phase's budget is ended by its own write.

use std::collections::HashMap;
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::Duration;

use axum::serve::Listener;
use ferroan_diag::{Kind, drop_bound, refuse};
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt, ReadBuf};
use tokio::net::TcpStream;
use tokio::time::{Instant as Deadline, Sleep, sleep_until};

use crate::set_tcp_nodelay;

/// The bounds one Ferroan process puts on every listener it serves.
///
/// The four durations are the pin's own and are not configurable, because the
/// pin reads none of them from configuration. The two counts are Ferroan's; see
/// [`Limits::pin`] for the arithmetic behind them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Silence allowed before a connection's first request line
    /// (`http.header-timeout`).
    pub header: Duration,
    /// Silence allowed between a complete request line and the end of the
    /// header block (`http.request-timeout`).
    pub request: Duration,
    /// Silence allowed once the header block has ended and before the response
    /// is written (`http.max-idle`). This is the budget a slow handler runs
    /// under, so it is the one a grid's own database waits have to fit inside.
    pub max_idle: Duration,
    /// Silence allowed on an idle keep-alive connection after its response went
    /// out (`http.idle-timeout`).
    pub idle: Duration,
    /// Open connections the whole process holds, across every listener
    /// (`http.connections`).
    pub connections: usize,
    /// Open connections one peer address holds, across every listener
    /// (`http.connections-per-peer`).
    pub per_peer: usize,
}

impl Limits {
    /// The pin's four timers at Pin10 `7dbaf74dd6`, and Ferroan's two caps.
    ///
    /// The caps are sized for a grid of 1,000 regions. A region reads assets,
    /// inventory, presence, grid, accounts, groups and map images from this
    /// process, and a hypergrid proxy or one host's network address translation
    /// puts several regions and every viewer behind it on a single address, so
    /// the planning figure is eight connections per region: 1,000 x 8 = 8,000,
    /// and the total is 16,384 so a grid at that size runs at half its cap and a
    /// second grid's worth of room is left for viewers, proxies and the
    /// operator's own tools. The per-address cap is 1,024, one sixteenth of the
    /// total, so sixteen such peers together can still reach the total — which is
    /// the point of the total — while one address alone cannot take it. Both are
    /// round figures over that arithmetic, not measurements: no capture in the
    /// repository counts a grid's connections, and the row each one holds says
    /// they are a choice.
    pub const fn pin() -> Limits {
        Limits {
            header: Duration::from_secs(10),
            request: Duration::from_secs(30),
            max_idle: Duration::from_secs(180),
            idle: Duration::from_secs(60),
            connections: 16_384,
            per_peer: 1_024,
        }
    }

    /// The budget the current phase allows.
    fn budget(self, phase: Phase) -> Duration {
        match phase {
            Phase::Silent => self.header,
            Phase::Line => self.request,
            Phase::Request => self.max_idle,
            Phase::KeepAlive => self.idle,
        }
    }

    /// The limit id a connection in `phase` reports its stop under.
    fn limit_id(self, phase: Phase) -> &'static str {
        match phase {
            Phase::Silent => ferroan_diag::HTTP_HEADER_TIMEOUT,
            Phase::Line => ferroan_diag::HTTP_REQUEST_TIMEOUT,
            Phase::Request => ferroan_diag::HTTP_MAX_IDLE,
            Phase::KeepAlive => ferroan_diag::HTTP_IDLE_TIMEOUT,
        }
    }
}

/// Where a connection has got to, and which of the four budgets governs it.
///
/// The order is the pin's check order in `ContextTimedOut`
/// (`ContextTimeoutManager.cs` 256-318). A connection walks the first three in
/// order and then returns: the pin never resets `FirstRequestLineReceived` or
/// `FullRequestReceived` between requests on one connection
/// (`HttpClientContext.cs` 247-248 is the only reset), so a keep-alive
/// connection that has served a request is past the first two checks for the
/// rest of its life, and `OnRequestLine` clears the keep-alive monitor (195-197)
/// so its next request line puts it back under `TimeoutMaxIdle`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// Nothing has been read. The pin's `TimeoutFirstLine`.
    Silent,
    /// A complete request line has ended and the header block has not. The
    /// pin's `TimeoutRequestReceived`.
    Line,
    /// The header block's blank line has ended, or a connection that has already
    /// been served has seen its next request line end. The pin's
    /// `TimeoutMaxIdle`.
    Request,
    /// A response has gone out and the connection is waiting for the next
    /// request. The pin's `TimeoutKeepAlive`. Its next request line returns the
    /// connection to `Request`.
    KeepAlive,
}

/// The open-connection counts every listener of one process shares.
///
/// Admission is atomic over both counts: one lock covers the total and the
/// per-address map, so two accepts arriving together cannot both be told there
/// is room for one more than there is. The peer map holds one entry per address
/// that has a connection open, so it is bounded by [`Limits::connections`]
/// without a cap of its own — an entry exists only while its address holds at
/// least one connection, and the last one releases it.
///
/// The per-peer cap is keyed on the peer's address and not on its endpoint: the
/// ephemeral port of a connection is chosen by the client and is different for
/// every one it opens, so a cap keyed on the endpoint would be a cap of one and
/// would say nothing about the address. This is the case the brief names — a
/// region, a hypergrid proxy or one host's network address translation holds
/// many connections from a single address, and the per-address cap is what stops
/// one of them from taking the process's total.
#[derive(Debug)]
pub struct ConnectionBudget {
    limits: Limits,
    counters: Mutex<Counters>,
}

#[derive(Debug, Default)]
struct Counters {
    open: usize,
    peers: HashMap<IpAddr, usize>,
}

impl ConnectionBudget {
    /// A budget for one process, shared by every listener it serves.
    pub fn new(limits: Limits) -> Arc<Self> {
        Arc::new(Self {
            limits,
            counters: Mutex::new(Counters::default()),
        })
    }

    /// The bounds this budget admits against.
    pub fn limits(&self) -> Limits {
        self.limits
    }

    /// Connections open now, across every listener.
    pub fn open(&self) -> usize {
        self.counters
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .open
    }

    /// Connections one peer address holds now.
    pub fn held_by(&self, peer: IpAddr) -> usize {
        self.counters
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .peers
            .get(&peer)
            .copied()
            .unwrap_or(0)
    }

    /// Take one place for `peer`, or hand back the limit id that refused it.
    ///
    /// The refusal is reported through the diagnostics helper before it is
    /// returned, so a cap that is hit leaves a readout naming the id, the bound,
    /// the value that crossed it, the listener that turned the connection away
    /// and the address it came from.
    fn admit(this: &Arc<Self>, peer: IpAddr, route: &str) -> Result<ConnectionGuard, &'static str> {
        let limits = this.limits;
        let mut counters = this
            .counters
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let open = counters.open;
        if open >= limits.connections {
            drop(counters);
            let named = format!("{route} peer={peer}");
            refuse(
                ferroan_diag::HTTP_CONNECTIONS,
                Kind::Hard,
                limits.connections as u64,
                open as u64,
                &named,
            );
            return Err(ferroan_diag::HTTP_CONNECTIONS);
        }
        let held = counters.peers.get(&peer).copied().unwrap_or(0);
        if held >= limits.per_peer {
            drop(counters);
            let named = format!("{route} peer={peer}");
            refuse(
                ferroan_diag::HTTP_CONNECTIONS_PER_PEER,
                Kind::Hard,
                limits.per_peer as u64,
                held as u64,
                &named,
            );
            return Err(ferroan_diag::HTTP_CONNECTIONS_PER_PEER);
        }
        counters.peers.insert(peer, held + 1);
        counters.open = open + 1;
        drop(counters);
        Ok(ConnectionGuard {
            budget: Arc::clone(this),
            peer,
        })
    }
}

/// Holds one open connection's place in the budget, and gives it up on drop.
///
/// The guard lives in the connection's [`TimedIo`], which axum moves into the
/// task that serves the connection, so the place is released when that task ends
/// however the connection ended.
#[derive(Debug)]
pub struct ConnectionGuard {
    budget: Arc<ConnectionBudget>,
    peer: IpAddr,
}

impl ConnectionGuard {
    /// The peer address this guard holds a place for.
    pub fn peer(&self) -> IpAddr {
        self.peer
    }
}

impl Drop for ConnectionGuard {
    fn drop(&mut self) {
        let mut counters = self
            .budget
            .counters
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        counters.open = counters.open.saturating_sub(1);
        if let Some(held) = counters.peers.get_mut(&self.peer) {
            if *held <= 1 {
                counters.peers.remove(&self.peer);
            } else {
                *held -= 1;
            }
        }
    }
}

/// A listener that admits against a [`ConnectionBudget`] and serves every
/// connection it admits through a [`TimedIo`].
///
/// It wraps any [`Listener`] whose IO is a [`TcpStream`] and whose address is a
/// [`SocketAddr`], so axum's own [`crate::accepted_nodelay`] still composes in
/// front of it. Every socket it accepts gets `TCP_NODELAY` here, the same choice
/// the pin makes after accept (`HttpListener.cs` 170-172), so a caller does not
/// have to wrap it as well.
#[derive(Debug)]
pub struct LimitedListener<L> {
    inner: L,
    budget: Arc<ConnectionBudget>,
    route: Arc<str>,
}

impl<L> LimitedListener<L>
where
    L: Listener<Io = TcpStream, Addr = SocketAddr>,
{
    /// Wrap `listener` so every connection it accepts is admitted against
    /// `budget` and served under its limits.
    ///
    /// `route` names the listener in the readout a refusal or a timeout makes,
    /// because one process serves several and the id alone does not say which.
    pub fn new(budget: Arc<ConnectionBudget>, route: impl Into<Arc<str>>, listener: L) -> Self {
        Self {
            inner: listener,
            budget,
            route: route.into(),
        }
    }
}

impl<L> Listener for LimitedListener<L>
where
    L: Listener<Io = TcpStream, Addr = SocketAddr>,
{
    type Io = TimedIo;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        loop {
            // [`Listener`] is infallible by contract — the trait puts logging and
            // retrying on the listener that can fail — so the only reason this
            // loop runs twice is a connection the budget refused.
            let (mut stream, peer) = self.inner.accept().await;
            let _ = set_tcp_nodelay(&stream);
            match ConnectionBudget::admit(&self.budget, peer.ip(), &self.route) {
                Ok(guard) => {
                    let limits = self.budget.limits();
                    return (
                        TimedIo::new(
                            stream,
                            limits,
                            Arc::clone(&self.route),
                            guard,
                            Deadline::now(),
                        ),
                        peer,
                    );
                }
                // Over a cap. The connection is already accepted, so answer it
                // the way a full backlog does — close it without a byte — and
                // keep accepting, rather than leaving it queued for a client
                // waiting on a response that will not come.
                Err(_) => {
                    let _ = stream.shutdown().await;
                }
            }
        }
    }

    fn local_addr(&self) -> io::Result<Self::Addr> {
        self.inner.local_addr()
    }
}

/// One accepted connection, under its phase's silence budget.
///
/// The budgets are enforced here rather than in a watcher thread because the
/// pin's watcher is a 500 ms poll of every live context
/// (`ContextTimeoutManager.cs` 110-137) with its timeout scan at most once a
/// second, while this measures the same thing from the connection's own last
/// stamp: a connection is cut off at its budget rather than at the next
/// scan, and no thread or task is spent per connection. Both end the connection
/// with no status line, which is what the pin does.
#[derive(Debug)]
pub struct TimedIo {
    inner: TcpStream,
    limits: Limits,
    route: Arc<str>,
    guard: ConnectionGuard,
    phase: Phase,
    scan: RequestScan,
    last_activity: Deadline,
    /// The deadline the armed timer was built for, so an unchanged budget does
    /// not rebuild the timer on every poll.
    armed: Option<Deadline>,
    timer: Option<Pin<Box<Sleep>>>,
    reported: bool,
}

impl TimedIo {
    fn new(
        inner: TcpStream,
        limits: Limits,
        route: Arc<str>,
        guard: ConnectionGuard,
        accepted: Deadline,
    ) -> Self {
        Self {
            inner,
            limits,
            route,
            guard,
            phase: Phase::Silent,
            scan: RequestScan::default(),
            last_activity: accepted,
            armed: None,
            timer: None,
            reported: false,
        }
    }

    fn budget(&self) -> Duration {
        self.limits.budget(self.phase)
    }

    /// Whether the silence since the last mark the pin stamps has run past the
    /// budget the current phase allows.
    fn expired(&self) -> bool {
        Deadline::now() >= self.last_activity + self.budget()
    }

    /// Register this task's waker with the timer that ends the connection, and
    /// rebuild it only when the deadline has moved.
    ///
    /// The timer is polled with the connection task's own context, so the timer
    /// waking that task is what makes [`TimedIo::expired`] reachable. Nothing is
    /// spawned per connection.
    fn arm(&mut self, cx: &mut Context<'_>) {
        let want = self.last_activity + self.budget();
        if self.armed != Some(want) || self.timer.is_none() {
            self.armed = Some(want);
            self.timer = Some(Box::pin(sleep_until(want)));
        }
        if let Some(timer) = self.timer.as_mut() {
            let _ = timer.as_mut().poll(cx);
        }
    }

    fn touch(&mut self) {
        self.last_activity = Deadline::now();
        self.armed = None;
    }

    /// The readout a timed-out connection makes, once per connection.
    ///
    /// The route names the listener and the peer, because a storm of first-line
    /// timeouts from one address and the same storm from a thousand look the
    /// same in the id alone.
    fn timeout(&mut self) -> io::Error {
        if !self.reported {
            self.reported = true;
            let elapsed = (Deadline::now() - self.last_activity).as_millis();
            let observed = u64::try_from(elapsed).unwrap_or(u64::MAX);
            let route = format!("{} peer={}", self.route, self.guard.peer());
            drop_bound(
                self.limits.limit_id(self.phase),
                Kind::Hard,
                self.budget().as_millis() as u64,
                observed,
                &route,
            );
        }
        io::Error::new(
            io::ErrorKind::TimedOut,
            "the connection's silence ran past its bound",
        )
    }
}

impl AsyncRead for TimedIo {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        if this.expired() {
            return Poll::Ready(Err(this.timeout()));
        }
        this.arm(cx);
        let before = buf.filled().len();
        let read = Pin::new(&mut this.inner).poll_read(cx, buf);
        match read {
            Poll::Ready(Ok(())) => {
                let filled = buf.filled();
                if filled.len() > before {
                    // The clock moves on the two read marks and on nothing
                    // else: a request line ending, and the header block's blank
                    // line, which stands in for the pin's request completion and
                    // is that same mark for a bodyless request. Header and body
                    // bytes leave `LastActivityTimeMS` where it is
                    // (`HttpClientContext.cs` 161-183), so a client that drips
                    // an incomplete request line is closed on the first-line
                    // budget measured from the accept however steadily it keeps
                    // dripping.
                    match this.scan.feed(&filled[before..]) {
                        ScanMark::None => {}
                        ScanMark::Line => {
                            // `OnRequestLine` (194-198). A connection that has
                            // already been served is past the pin's first two
                            // checks, so its next request line puts it back
                            // under `TimeoutMaxIdle` and not under the
                            // keep-alive budget its last response armed.
                            let reached = this.phase;
                            this.phase = match reached {
                                Phase::Silent => Phase::Line,
                                Phase::KeepAlive => Phase::Request,
                                Phase::Line | Phase::Request => reached,
                            };
                            this.touch();
                        }
                        ScanMark::Head => {
                            this.phase = Phase::Request;
                            this.touch();
                        }
                    }
                }
                Poll::Ready(Ok(()))
            }
            other => other,
        }
    }
}

impl AsyncWrite for TimedIo {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let this = self.get_mut();
        if this.expired() {
            return Poll::Ready(Err(this.timeout()));
        }
        this.arm(cx);
        let written = Pin::new(&mut this.inner).poll_write(cx, buf);
        match written {
            Poll::Ready(Ok(count)) => {
                if count > 0 {
                    // The first byte out is the response, and every byte after
                    // it refreshes the clock, so a transfer that is making
                    // progress is never cut. The pin arms at the other end of
                    // the transfer instead (`EndSendResponse` sets
                    // `TriggerKeepalive`, `HttpClientContext.cs` 570) and is
                    // under `TimeoutMaxIdle` meanwhile, so a transfer that
                    // stalls is cut here at this budget and there at that one.
                    //
                    // The request this response answers has ended, so the walk
                    // starts again for the next one and its request line can
                    // bring the phase back to `Request`. Bytes of a pipelined
                    // request that were read before this point are not fed
                    // again; that case is rare and is not a separate defect.
                    if this.scan.done {
                        this.scan = RequestScan::default();
                    }
                    this.phase = Phase::KeepAlive;
                    this.touch();
                    // The phase change moves the budget, and the sleep on the
                    // timer was built for the phase the write began under.
                    // `touch` clears the armed deadline but does not replace
                    // the sleep, and on an idle keep-alive connection nothing
                    // polls the connection again after the last response byte
                    // goes out — hyper's flush ends in `poll_flush`, which
                    // does not arm — so without this re-arm the sleep that
                    // fires is the request-phase one and an idle served
                    // connection closes at the max-idle mark. Re-arming makes
                    // the keep-alive budget the deadline that fires, as at the
                    // pin where `EndSendResponse` sets `TriggerKeepalive`
                    // (`HttpClientContext.cs` 570) and `ContextTimedOut`
                    // measures `TimeoutKeepAlive` from it before it reaches
                    // `TimeoutMaxIdle` (`ContextTimeoutManager.cs` 295-316).
                    this.arm(cx);
                }
                Poll::Ready(Ok(count))
            }
            other => other,
        }
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        Pin::new(&mut this.inner).poll_flush(cx)
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        Pin::new(&mut this.inner).poll_shutdown(cx)
    }
}

/// The two marks a walked chunk of bytes can report, being the two a read
/// stamps `LastActivityTimeMS` on at the pin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ScanMark {
    /// A byte arrived that moves no clock. The header lines between the request
    /// line and the blank line are these, and so is a body.
    None,
    /// A complete request line ended — the pin's `OnRequestLine`
    /// (`HttpClientContext.cs` 194-198).
    Line,
    /// The header block's blank line ended — the pin's `OnRequestCompleted`
    /// (452-453), which at the pin covers the body as well.
    Head,
}

/// Walks the bytes a connection reads looking for the two marks the pin's own
/// parser sets its flags on: the end of the request line and the blank line that
/// ends the header block.
///
/// It costs one comparison per byte and stops for good once the header block has
/// ended, so a body is never walked. A connection that never sends the blank
/// line is walked until its own budget ends it, which bounds the walk without a
/// cap of its own.
#[derive(Debug, Default)]
struct RequestScan {
    /// A complete request line has ended.
    line: bool,
    /// The header block's blank line has ended.
    head: bool,
    /// The line being read has held no content byte yet.
    empty: bool,
    /// Scanning has stopped.
    done: bool,
}

impl RequestScan {
    /// Walk `chunk` and report the furthest mark it reached.
    ///
    /// `Line` is reported once per walk, on the first line that ends, and `Head`
    /// once, at the blank line. The header lines between them report nothing:
    /// the pin stamps `LastActivityTimeMS` at `OnRequestLine` and at
    /// `OnRequestCompleted` and not at `OnHeaderReceived` (172-183), so a clock
    /// that moved on every header line would be a clock the pin does not have.
    fn feed(&mut self, chunk: &[u8]) -> ScanMark {
        if self.done {
            return ScanMark::None;
        }
        let mut mark = ScanMark::None;
        for byte in chunk {
            match *byte {
                b'\n' => {
                    if self.empty && self.line {
                        // The blank line that ends the header block.
                        self.head = true;
                        self.done = true;
                        return ScanMark::Head;
                    }
                    if !self.line {
                        mark = ScanMark::Line;
                    }
                    self.line = true;
                    self.empty = true;
                }
                b'\r' => {}
                _ => self.empty = false,
            }
        }
        mark
    }

    /// The phase the walked bytes have reached.
    ///
    /// The connection does not read this: [`TimedIo`] moves its own phase from
    /// the marks [`RequestScan::feed`] reports, because a served connection has
    /// to come back to `Request` on its next request line and the scan's own
    /// answer cannot say which of the two a mark means. The tests read it, to
    /// pin what the walk reached on each chunk.
    #[cfg(test)]
    fn phase(&self) -> Phase {
        if self.head {
            Phase::Request
        } else if self.line {
            Phase::Line
        } else {
            Phase::Silent
        }
    }
}

/// The listener `axum::serve` takes: every connection it accepts is admitted
/// against `budget` and served under the pin's timers and Ferroan's caps.
///
/// The result is a [`LimitedListener`] tapped through
/// [`axum::serve::ListenerExt::tap_io`]. The tap changes nothing — every socket
/// already has `TCP_NODELAY` set at accept — and it is there because axum's
/// `Connected` impl, which turns a stream's remote address into the
/// `ConnectInfo` extension a router extracts, is written for `TapIo<L, F>` and
/// not for a bare custom listener. Without the tap a router composed with
/// `into_make_service_with_connect_info::<SocketAddr>()` does not type-check.
pub fn served<L>(
    budget: Arc<ConnectionBudget>,
    route: impl Into<Arc<str>>,
    listener: L,
) -> axum::serve::TapIo<LimitedListener<L>, impl FnMut(&mut TimedIo) + Send + 'static>
where
    L: Listener<Io = TcpStream, Addr = SocketAddr>,
{
    use axum::serve::ListenerExt;
    LimitedListener::new(budget, route, listener).tap_io(|_stream| {})
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncReadExt;

    /// How long any read in these tests waits before it is called a hang.
    const GIVE_UP: Duration = Duration::from_secs(10);

    /// Read until `want` bytes have arrived, bounded so a connection that never
    /// answers fails the test instead of hanging it.
    async fn read_until(io: &mut TimedIo, buf: &mut [u8], want: usize) {
        let mut got = 0;
        while got < want {
            let read = tokio::time::timeout(GIVE_UP, io.read(&mut buf[got..]))
                .await
                .unwrap_or_else(|error| panic!("the read never arrived: {error}"))
                .unwrap();
            assert!(
                read > 0,
                "the connection closed with {got} of {want} bytes read"
            );
            got += read;
        }
    }

    #[test]
    fn the_scan_walks_a_request_and_stops_at_the_blank_line() {
        let mut scan = RequestScan::default();
        assert_eq!(scan.phase(), Phase::Silent);
        assert_eq!(
            scan.feed(b"GET /capabilities/global HTTP/1.1\r\n"),
            ScanMark::Line,
            "the request line is one of the two marks a read stamps on"
        );
        assert_eq!(scan.phase(), Phase::Line);
        assert!(!scan.done);
        assert_eq!(
            scan.feed(b"Host: grid.example\r\nUser-Agent: viewer\r\n"),
            ScanMark::None,
            "a header line moves no clock at the pin"
        );
        assert_eq!(scan.phase(), Phase::Line);
        assert_eq!(scan.feed(b"\r\n"), ScanMark::Head);
        assert_eq!(scan.phase(), Phase::Request);
        assert!(scan.done);
        // The body is never walked, so the phase a write set still stands.
        assert_eq!(scan.feed(b"<llsd/>\r\n\r\n"), ScanMark::None);
        assert_eq!(scan.phase(), Phase::Request);
    }

    #[test]
    fn a_line_split_across_two_reads_is_one_line() {
        let mut scan = RequestScan::default();
        assert_eq!(scan.feed(b"POST /inventory HTTP/1.1\r\n"), ScanMark::Line);
        assert_eq!(scan.feed(b"Host: "), ScanMark::None);
        assert_eq!(scan.phase(), Phase::Line);
        assert_eq!(scan.feed(b"grid.example\r\n\r\n"), ScanMark::Head);
        assert_eq!(scan.phase(), Phase::Request);
    }

    #[test]
    fn a_blank_first_line_does_not_end_the_header_block() {
        let mut scan = RequestScan::default();
        scan.feed(b"\r\nGET / HTTP/1.1\r\n");
        assert_eq!(scan.phase(), Phase::Line, "the request line is the first");
        scan.feed(b"\r\n");
        assert_eq!(scan.phase(), Phase::Request);
    }

    #[test]
    fn one_byte_and_silence_never_reaches_the_request_line() {
        let mut scan = RequestScan::default();
        assert_eq!(scan.feed(b"G"), ScanMark::None);
        assert_eq!(scan.phase(), Phase::Silent);
        assert!(!scan.done);
    }

    /// The walk stops at the blank line and a write starts it again, which is
    /// what lets a served connection leave the keep-alive phase on its next
    /// request line. A walk that stayed done would report nothing for the second
    /// request and the phase would never come back.
    #[test]
    fn a_walk_that_stopped_starts_again_for_the_next_request() {
        let mut scan = RequestScan::default();
        assert_eq!(scan.feed(b"GET / HTTP/1.1\r\n\r\n"), ScanMark::Head);
        assert!(scan.done);
        assert_eq!(
            scan.feed(b"GET /second HTTP/1.1\r\n\r\n"),
            ScanMark::None,
            "a finished walk reports nothing"
        );
        // What a write does: the walk is replaced, not resumed.
        let mut next = RequestScan::default();
        assert_eq!(next.feed(b"GET /second HTTP/1.1\r\n"), ScanMark::Line);
        assert_eq!(next.phase(), Phase::Line);
        assert!(!next.done);
        assert_eq!(next.feed(b"\r\n"), ScanMark::Head);
        assert_eq!(next.phase(), Phase::Request);
    }

    /// The phase a served connection is in when its next request line ends, and
    /// the budget and the id that phase carries.
    ///
    /// At the pin `OnRequestLine` clears `TriggerKeepalive` and
    /// `MonitorKeepaliveStartMS` (`HttpClientContext.cs` 195-197), so the second
    /// request on a reused connection is measured by `TimeoutMaxIdle` and not by
    /// the keep-alive budget the first response armed. A connection that stayed
    /// in `KeepAlive` would give a handler of about 90 s on its second request
    /// the pin's 60 s figure where the pin gives it `TimeoutMaxIdle`.
    #[tokio::test]
    async fn the_next_request_line_returns_a_served_connection_to_max_idle() {
        let limits = Limits::pin();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let dialling = tokio::spawn(async move { TcpStream::connect(addr).await.unwrap() });
        let (inner, peer) = listener.accept().await.unwrap();
        let mut client = dialling.await.unwrap();
        let budget = ConnectionBudget::new(limits);
        let guard = ConnectionBudget::admit(&budget, peer.ip(), "test listener").unwrap();
        let mut io = TimedIo::new(
            inner,
            limits,
            Arc::from("test listener"),
            guard,
            Deadline::now(),
        );
        let mut buf = [0_u8; 512];
        let first: &[u8] = b"GET / HTTP/1.1\r\nHost: grid.example\r\n\r\n";
        let second_line: &[u8] = b"GET /second HTTP/1.1\r\n";

        // The first request in full, and its response.
        client.write_all(first).await.unwrap();
        read_until(&mut io, &mut buf, first.len()).await;
        assert_eq!(io.phase, Phase::Request);
        io.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok")
            .await
            .unwrap();
        assert_eq!(io.phase, Phase::KeepAlive);

        // The second request's line ends. The pin has just cleared its
        // keep-alive monitor, so the budget is `TimeoutMaxIdle` again.
        client.write_all(second_line).await.unwrap();
        read_until(&mut io, &mut buf, second_line.len()).await;
        assert_eq!(io.phase, Phase::Request);
        assert_eq!(io.limits.budget(io.phase), limits.max_idle);
        assert_eq!(io.limits.limit_id(io.phase), ferroan_diag::HTTP_MAX_IDLE);

        // Its header block ends the walk, and the phase stands.
        client.write_all(b"\r\n").await.unwrap();
        read_until(&mut io, &mut buf, 2).await;
        assert_eq!(io.phase, Phase::Request);

        // The response to it puts the connection back on the keep-alive budget,
        // and the walk is reset for a third request.
        io.write_all(b"HTTP/1.1 200 OK\r\n\r\n").await.unwrap();
        assert_eq!(io.phase, Phase::KeepAlive);
        assert!(!io.scan.done, "the walk was not reset for the next request");
    }

    /// The response leaves the timer armed for the keep-alive budget, and not
    /// for the request phase the write began under.
    ///
    /// `touch` moves the clock and clears the armed deadline but does not
    /// replace the sleep, and on an idle keep-alive connection nothing polls
    /// the connection again after the last response byte goes out, so the
    /// sleep that fires is the one the write began under unless the phase
    /// change re-arms it. At the pin `EndSendResponse` sets `TriggerKeepalive`
    /// (`HttpClientContext.cs` 570) and `ContextTimedOut` measures
    /// `TimeoutKeepAlive` from it before it reaches `TimeoutMaxIdle`
    /// (`ContextTimeoutManager.cs` 295-316), so the figure that fires on an
    /// idle served connection is the 60 s one and not the 180 s one.
    #[tokio::test]
    async fn a_response_rearms_the_timer_for_the_keep_alive_budget() {
        let limits = Limits::pin();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let dialling = tokio::spawn(async move { TcpStream::connect(addr).await.unwrap() });
        let (inner, peer) = listener.accept().await.unwrap();
        let mut client = dialling.await.unwrap();
        let budget = ConnectionBudget::new(limits);
        let guard = ConnectionBudget::admit(&budget, peer.ip(), "test listener").unwrap();
        let mut io = TimedIo::new(
            inner,
            limits,
            Arc::from("test listener"),
            guard,
            Deadline::now(),
        );
        let mut buf = [0_u8; 512];
        let first: &[u8] = b"GET / HTTP/1.1\r\nHost: grid.example\r\n\r\n";
        client.write_all(first).await.unwrap();
        read_until(&mut io, &mut buf, first.len()).await;
        assert_eq!(io.phase, Phase::Request);

        io.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok")
            .await
            .unwrap();
        assert_eq!(io.phase, Phase::KeepAlive);
        assert_eq!(
            io.armed,
            Some(io.last_activity + limits.idle),
            "the sleep left on the timer was built for the {:?} request-phase \
             budget, so an idle served connection closes at the max-idle mark \
             and not at the {:?} keep-alive one",
            limits.max_idle,
            limits.idle
        );
    }

    #[test]
    fn the_pin_s_timers_and_caps_are_the_figures_the_rows_name() {
        let limits = Limits::pin();
        assert_eq!(limits.header, Duration::from_secs(10));
        assert_eq!(limits.request, Duration::from_secs(30));
        assert_eq!(limits.max_idle, Duration::from_secs(180));
        assert_eq!(limits.idle, Duration::from_secs(60));
        assert_eq!(limits.connections, 16_384);
        assert_eq!(limits.per_peer, 1_024);
        assert!(limits.per_peer < limits.connections);
    }

    #[test]
    fn each_phase_reads_its_own_budget_and_id() {
        let limits = Limits::pin();
        assert_eq!(limits.budget(Phase::Silent), limits.header);
        assert_eq!(limits.budget(Phase::Line), limits.request);
        assert_eq!(limits.budget(Phase::Request), limits.max_idle);
        assert_eq!(limits.budget(Phase::KeepAlive), limits.idle);
        assert_eq!(limits.limit_id(Phase::Silent), "http.header-timeout");
        assert_eq!(limits.limit_id(Phase::Line), "http.request-timeout");
        assert_eq!(limits.limit_id(Phase::Request), "http.max-idle");
        assert_eq!(limits.limit_id(Phase::KeepAlive), "http.idle-timeout");
    }

    /// The write carries the budget the read carries, for the case no read can
    /// reach: a client that stops reading blocks the response write and hyper
    /// makes no read meanwhile, so a response that cannot finish inside its
    /// phase's budget is ended by its own write and reported under that phase's
    /// id. A socket-level test cannot reach this arm without a response larger
    /// than the socket buffer, so the budget is driven here directly.
    #[tokio::test]
    async fn a_write_past_its_budget_is_refused_and_reported() {
        let limits = Limits {
            max_idle: Duration::from_millis(1),
            ..Limits::pin()
        };
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let dialling = tokio::spawn(async move { TcpStream::connect(addr).await.unwrap() });
        let (inner, peer) = listener.accept().await.unwrap();
        let _client = dialling.await.unwrap();
        let budget = ConnectionBudget::new(limits);
        let guard = ConnectionBudget::admit(&budget, peer.ip(), "test listener").unwrap();
        let mut io = TimedIo::new(
            inner,
            limits,
            Arc::from("test listener"),
            guard,
            Deadline::now(),
        );
        io.phase = Phase::Request;
        // The silence the budget measures runs past it while nothing is read.
        tokio::time::sleep(Duration::from_millis(20)).await;
        let written = io.write_all(b"HTTP/1.1 200 OK\r\n\r\n").await;
        assert!(
            written.is_err(),
            "a write past its {:?} budget was allowed through",
            limits.max_idle
        );
        assert_eq!(
            written.unwrap_err().kind(),
            io::ErrorKind::TimedOut,
            "the write ended for a reason other than its budget"
        );
        assert!(
            io.reported,
            "the refusal left no readout behind under {}",
            limits.limit_id(io.phase)
        );
    }

    #[tokio::test]
    async fn a_guard_releases_its_place_and_its_peer_entry() {
        let budget = ConnectionBudget::new(Limits::pin());
        let peer: IpAddr = "127.0.0.1".parse().unwrap();
        let guard = ConnectionBudget::admit(&budget, peer, "test").unwrap();
        assert_eq!(budget.open(), 1);
        assert_eq!(budget.held_by(peer), 1);
        drop(guard);
        assert_eq!(budget.open(), 0);
        assert_eq!(budget.held_by(peer), 0);
    }

    #[tokio::test]
    async fn the_total_cap_refuses_with_its_own_id() {
        let limits = Limits {
            connections: 2,
            ..Limits::pin()
        };
        let budget = ConnectionBudget::new(limits);
        let first: IpAddr = "127.0.0.1".parse().unwrap();
        let second: IpAddr = "10.0.0.2".parse().unwrap();
        let third: IpAddr = "10.0.0.3".parse().unwrap();
        let a = ConnectionBudget::admit(&budget, first, "test").unwrap();
        let b = ConnectionBudget::admit(&budget, second, "test").unwrap();
        assert_eq!(
            ConnectionBudget::admit(&budget, third, "test").err(),
            Some(ferroan_diag::HTTP_CONNECTIONS)
        );
        drop((a, b));
        assert_eq!(budget.open(), 0);
        assert!(ConnectionBudget::admit(&budget, third, "test").is_ok());
    }

    #[tokio::test]
    async fn the_per_peer_cap_refuses_while_the_total_is_free() {
        let limits = Limits {
            per_peer: 1,
            ..Limits::pin()
        };
        let budget = ConnectionBudget::new(limits);
        let peer: IpAddr = "127.0.0.1".parse().unwrap();
        let other: IpAddr = "10.0.0.4".parse().unwrap();
        let held = ConnectionBudget::admit(&budget, peer, "test").unwrap();
        assert_eq!(
            ConnectionBudget::admit(&budget, peer, "test").err(),
            Some(ferroan_diag::HTTP_CONNECTIONS_PER_PEER),
            "one address took two places under a per-peer cap of one"
        );
        assert!(
            ConnectionBudget::admit(&budget, other, "test").is_ok(),
            "the per-peer cap closed a second address"
        );
        drop(held);
    }

    #[tokio::test]
    async fn the_two_caps_are_checked_in_the_order_the_readout_names() {
        let limits = Limits {
            connections: 3,
            per_peer: 2,
            ..Limits::pin()
        };
        let budget = ConnectionBudget::new(limits);
        let one: IpAddr = "127.0.0.1".parse().unwrap();
        let two: IpAddr = "10.0.0.5".parse().unwrap();
        let a = ConnectionBudget::admit(&budget, one, "test").unwrap();
        let b = ConnectionBudget::admit(&budget, one, "test").unwrap();
        assert_eq!(
            ConnectionBudget::admit(&budget, one, "test").err(),
            Some(ferroan_diag::HTTP_CONNECTIONS_PER_PEER),
            "one address took three places under a per-peer cap of two"
        );
        let c = ConnectionBudget::admit(&budget, two, "test").unwrap();
        assert_eq!(
            ConnectionBudget::admit(&budget, two, "test").err(),
            Some(ferroan_diag::HTTP_CONNECTIONS),
            "the total ran out while the per-peer cap had room"
        );
        drop((a, b, c));
        assert_eq!(budget.open(), 0);
    }
}
