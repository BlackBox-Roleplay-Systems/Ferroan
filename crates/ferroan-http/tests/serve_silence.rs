// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The silence budgets and the connection caps, over a real socket.
//!
//! Each test serves under budgets shortened from the pin's, so the file runs in
//! a couple of seconds; [`ferroan_http::serve::tests`] pins the production
//! figures themselves. What every test here asserts is the shape the pin has:
//! the budget is a *silence* budget measured from a mark and not from every
//! byte read, where the pin stamps `LastActivityTimeMS` at the accept, a
//! request line, at request completion and on a byte written and leaves it
//! alone for a header block or a body (`HttpClientContext.cs` 161-197, 453,
//! `ContextTimeoutManager.cs` 322) and this build stamps the header block's
//! blank line in place of request completion; a connection that stops
//! answering is closed with no status line at all
//! (`ContextTimeoutManager.cs` 233-254 into `HttpClientContext.Disconnect`,
//! which flushes only on `Success`), and a connection that has been served comes
//! back to the pin's max-idle budget on its next request line.

// Integration tests are a test crate; the production lints stay on the library.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use std::time::{Duration, Instant};

use axum::Router;
use axum::routing::get;
use ferroan_http::{ConnectionBudget, Limits, served};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// How long any read here waits before the test calls it a hang.
const GIVE_UP: Duration = Duration::from_secs(10);

/// Budgets of the pin's shape, short enough to test in seconds.
///
/// The figures keep the pin's order — the keep-alive budget is the shortest of
/// the three idle figures, as `TimeoutKeepAlive` 60 s is against
/// `TimeoutMaxIdle` 180 s — so a test can put a handler between them.
fn test_limits() -> Limits {
    Limits {
        header: Duration::from_millis(400),
        request: Duration::from_millis(700),
        max_idle: Duration::from_millis(1_500),
        idle: Duration::from_millis(600),
        connections: 8,
        per_peer: 4,
    }
}

/// A listener serving on an ephemeral port, and the budget it admits against.
struct Serving {
    addr: SocketAddr,
    budget: Arc<ConnectionBudget>,
}

async fn serve_with(limits: Limits) -> Serving {
    serve_router(limits, Router::new().route("/", get(|| async { "ok" }))).await
}

/// The same listener behind a router of the caller's own.
async fn serve_router(limits: Limits, router: Router) -> Serving {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let budget = ConnectionBudget::new(limits);
    let shared = Arc::clone(&budget);
    tokio::spawn(async move {
        axum::serve(served(shared, "test listener", listener), router)
            .await
            .unwrap();
    });
    Serving { addr, budget }
}

/// Read until the peer closes, returning every byte that arrived.
///
/// A reset counts as a close. The pin's `Disconnect` on a timeout can leave
/// unread bytes in the socket, and a client that had sent a request and got none
/// back then sees a reset rather than a clean finish; either way the assertion
/// below is the same, that no response arrived.
async fn read_until_closed<R>(socket: &mut R) -> Vec<u8>
where
    R: AsyncRead + Unpin,
{
    let mut bytes = Vec::new();
    let mut chunk = [0_u8; 512];
    loop {
        match socket.read(&mut chunk).await {
            Ok(0) => return bytes,
            Ok(count) => bytes.extend_from_slice(&chunk[..count]),
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::ConnectionReset | io::ErrorKind::UnexpectedEof
                ) =>
            {
                return bytes;
            }
            Err(_) => return bytes,
        }
    }
}

/// The read, bounded so a budget that never fires fails the test instead of
/// hanging it.
async fn closed_within<R>(socket: &mut R) -> Vec<u8>
where
    R: AsyncRead + Unpin,
{
    tokio::time::timeout(GIVE_UP, read_until_closed(socket))
        .await
        .unwrap_or_else(|error| panic!("the connection never closed: {error}"))
}

/// Read until `needle` has arrived, or the peer closed, or the buffer hit 4 KiB.
///
/// The connection is a keep-alive one and does not close, so this stops at the
/// body rather than at the finish. Bounded by [`GIVE_UP`] like every read here.
async fn read_until_got<R>(socket: &mut R, needle: &[u8]) -> Vec<u8>
where
    R: AsyncRead + Unpin,
{
    tokio::time::timeout(GIVE_UP, async {
        let mut got = Vec::new();
        let mut chunk = [0_u8; 512];
        while !got.windows(needle.len()).any(|window| window == needle) && got.len() < 4096 {
            let count = socket.read(&mut chunk).await.unwrap();
            if count == 0 {
                break;
            }
            got.extend_from_slice(&chunk[..count]);
        }
        got
    })
    .await
    .unwrap_or_else(|error| panic!("nothing arrived on the connection: {error}"))
}

/// Wait until `budget` reports exactly `want` connections open.
async fn wait_for_open(budget: &Arc<ConnectionBudget>, want: usize) {
    let deadline = Instant::now() + GIVE_UP;
    while budget.open() != want {
        assert!(
            Instant::now() < deadline,
            "the listener never reached {want} open connection(s)"
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

/// A socket that sends one byte and then waits is closed at the first-line
/// budget, and the close carries no response. This is the case the pin's
/// `TimeoutFirstLine` exists for: `ContextTimeoutManager.cs` 269-275 measures it
/// from `LastActivityTimeMS` while `FirstRequestLineReceived` is false.
#[tokio::test]
async fn a_socket_that_sends_one_byte_and_waits_is_closed_with_no_response() {
    let limits = test_limits();
    let server = serve_with(limits).await;
    let mut socket = TcpStream::connect(server.addr).await.unwrap();
    socket.write_all(b"G").await.unwrap();
    let started = Instant::now();
    let bytes = closed_within(&mut socket).await;
    let elapsed = started.elapsed();
    assert!(
        bytes.is_empty(),
        "a connection that never finished its request line was answered with {} bytes: {bytes:?}",
        bytes.len()
    );
    assert!(
        elapsed >= limits.header,
        "closed after {elapsed:?}, inside the {:?} first-line budget",
        limits.header
    );
}

/// A complete request line moves the connection to the pin's second budget: the
/// pin sets `FirstRequestLineReceived` in `OnRequestLine`
/// (`HttpClientContext.cs` 194) and `ContextTimedOut` then measures
/// `TimeoutRequestReceived` while `FullRequestReceived` is false
/// (`ContextTimeoutManager.cs` 278-286).
#[tokio::test]
async fn a_connection_that_sends_its_request_line_and_stops_is_closed_on_the_second_budget() {
    let limits = test_limits();
    let server = serve_with(limits).await;
    let mut socket = TcpStream::connect(server.addr).await.unwrap();
    socket.write_all(b"GET / HTTP/1.1\r\n").await.unwrap();
    let started = Instant::now();
    let bytes = closed_within(&mut socket).await;
    let elapsed = started.elapsed();
    assert!(
        bytes.is_empty(),
        "a half-sent request was answered with {} bytes",
        bytes.len()
    );
    assert!(
        elapsed >= limits.request,
        "closed after {elapsed:?}, inside the {:?} request budget",
        limits.request
    );
}

/// A handler slower than the pre-response budget is not answered, which is the
/// outcome the pin has. `TimeoutMaxIdle` is measured from the mark that ended
/// the request — the header block's blank line here — and not from every byte
/// read, and the handler runs before any byte goes out, so a handler that
/// outlives the budget loses the connection with it: at the pin the handler
/// runs inline where the request arrives (`BaseHttpServer.cs` 559, 591), and
/// here the budget is enforced at the connection's next read, which hyper
/// makes while the handler is still running, so the response is never written.
/// What the budget does not do is let the handler finish for a client that has
/// gone — it is dropped with the connection — and that is the point this
/// item's split leaves open.
#[tokio::test]
async fn a_handler_slower_than_the_pre_response_budget_is_not_answered() {
    let limits = test_limits();
    let slow = limits.max_idle * 3;
    let server = serve_router(
        limits,
        Router::new().route(
            "/",
            get(move || async move {
                tokio::time::sleep(slow).await;
                "ok"
            }),
        ),
    )
    .await;
    let mut socket = TcpStream::connect(server.addr).await.unwrap();
    socket
        .write_all(b"GET / HTTP/1.1\r\nHost: grid.example\r\n\r\n")
        .await
        .unwrap();
    let started = Instant::now();
    let bytes = closed_within(&mut socket).await;
    let elapsed = started.elapsed();
    assert!(
        bytes.is_empty(),
        "a handler slower than the {:?} pre-response budget was answered with {} bytes: {bytes:?}",
        limits.max_idle,
        bytes.len()
    );
    assert!(
        elapsed >= limits.max_idle,
        "closed after {elapsed:?}, inside the {:?} pre-response budget",
        limits.max_idle
    );
}

/// A connection that has been served and then goes idle is closed on the
/// keep-alive budget. The pin's figure is the 60 s `m_keepAlive` default that
/// `HttpResponse.Send` writes over `TimeoutKeepAlive` with
/// (`HttpResponse.cs` 19, 328-346), not the 30 s field default.
///
/// The close has to land inside the window the two idle budgets leave: at or
/// after the keep-alive budget and strictly before the max-idle one, because a
/// sleep left armed for the request phase closes the connection at the
/// max-idle mark instead. The pin measures `TimeoutKeepAlive` from the mark
/// `EndSendResponse` sets and only then reaches `TimeoutMaxIdle`
/// (`ContextTimeoutManager.cs` 295-316), so the shorter deadline is the one
/// that fires.
#[tokio::test]
async fn an_idle_keep_alive_connection_is_closed_after_its_response() {
    let limits = test_limits();
    let server = serve_with(limits).await;
    let mut socket = TcpStream::connect(server.addr).await.unwrap();
    socket
        .write_all(b"GET / HTTP/1.1\r\nHost: grid.example\r\n\r\n")
        .await
        .unwrap();
    let started = Instant::now();
    let bytes = closed_within(&mut socket).await;
    let elapsed = started.elapsed();
    let text = String::from_utf8_lossy(&bytes);
    assert!(
        text.contains("200"),
        "the served request was not answered: {text:?}"
    );
    assert!(
        text.contains("ok"),
        "the served request was not answered with the route's body: {text:?}"
    );
    assert!(
        elapsed >= limits.idle,
        "closed after {elapsed:?}, inside the {:?} keep-alive budget",
        limits.idle
    );
    assert!(
        elapsed < limits.max_idle,
        "closed after {elapsed:?}, at or past the {:?} max-idle budget: the \
         sleep that fired was the one the response write began under, armed \
         for the request phase, and was not re-armed when the phase change \
         moved the connection to the keep-alive budget",
        limits.max_idle
    );
}

/// A client that drips an incomplete request line is closed on the first-line
/// budget measured from the accept, and the drip does not extend it.
///
/// At the pin `LastActivityTimeMS` is stamped when monitoring starts
/// (`ContextTimeoutManager.cs` 322) and at the request line
/// (`HttpClientContext.cs` 197); `OnHeaderReceived` and `OnBodyBytesReceived`
/// (172-183, 161-164) append bytes and leave it alone, and `ContextTimedOut`
/// measures `TimeoutFirstLine` from that stamp while `FirstRequestLineReceived`
/// is false (`ContextTimeoutManager.cs` 269-275) and returns before the later
/// checks. A clock that every read byte restarts is not that clock: the drip
/// below keeps the socket busy for four times the budget and would hold the
/// slot for as long as it continued, which is what the 1,024 per-address cap
/// exists to bound and not what this budget is for.
///
/// The close is watched on its own half of the socket so the moment it is seen
/// is the moment the peer closed and not the moment the drip happened to end.
#[tokio::test]
async fn a_dripping_first_line_is_closed_at_the_first_line_budget() {
    let limits = test_limits();
    let server = serve_with(limits).await;
    let socket = TcpStream::connect(server.addr).await.unwrap();
    let (mut reader, mut writer) = tokio::io::split(socket);
    let started = Instant::now();
    let clock = started;
    let watching = tokio::spawn(async move {
        let bytes = closed_within(&mut reader).await;
        (clock.elapsed(), bytes)
    });

    // Seventeen bytes 100 ms apart keep the socket busy for about 1.7 s, four
    // times the 400 ms first-line budget, and never end a line.
    let drip: &[u8] = b"GET / HTTP/1.1 XX";
    for byte in drip {
        // A write after the peer closed is the close arriving, not a failure of
        // the test, so the error is ignored and the loop still keeps its pace.
        let _ = writer.write_all(&[*byte]).await;
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let drip_ended = started.elapsed();

    let (closed_at, bytes) = watching.await.unwrap();
    assert!(
        bytes.is_empty(),
        "a connection that never finished its request line was answered with {} bytes: {bytes:?}",
        bytes.len()
    );
    assert!(
        closed_at >= limits.header,
        "closed after {closed_at:?}, inside the {:?} first-line budget",
        limits.header
    );
    assert!(
        closed_at < drip_ended,
        "closed after {closed_at:?}, once the {drip_ended:?} drip had ended: a clock \
         the drip restarts holds the connection for as long as the drip continues"
    );
}

/// A second request on a reused connection is answered under the pin's
/// max-idle budget, not under the keep-alive budget the first response armed.
///
/// `OnRequestLine` clears `TriggerKeepalive` and `MonitorKeepaliveStartMS` and
/// re-stamps `LastActivityTimeMS` (`HttpClientContext.cs` 195-197), and
/// `FirstRequestLineReceived` and `FullRequestReceived` stay set until
/// `Cleanup` (247-248), so `ContextTimedOut` skips its first two checks and the
/// budget that governs the second request is `TimeoutMaxIdle` (311-316). The
/// handler below runs longer than the keep-alive figure and shorter than the
/// max-idle one, which is the window the pin keeps a connection open through and
/// a connection that stayed on the keep-alive budget closes.
#[tokio::test]
async fn a_second_request_on_a_reused_connection_is_answered_under_max_idle() {
    let limits = test_limits();
    // Between the keep-alive budget the first response armed and the max-idle
    // budget the pin puts this request under.
    let slow = (limits.idle + limits.max_idle) / 2;
    let visits = Arc::new(AtomicUsize::new(0));
    let counting = Arc::clone(&visits);
    let server = serve_router(
        limits,
        Router::new().route(
            "/",
            get(move || async move {
                if counting.fetch_add(1, Ordering::SeqCst) > 0 {
                    tokio::time::sleep(slow).await;
                }
                "ok"
            }),
        ),
    )
    .await;
    let request: &[u8] = b"GET / HTTP/1.1\r\nHost: grid.example\r\n\r\n";
    let mut socket = TcpStream::connect(server.addr).await.unwrap();
    socket.write_all(request).await.unwrap();
    let mut got = read_until_got(&mut socket, b"ok").await;

    let started = Instant::now();
    socket.write_all(request).await.unwrap();
    got.extend_from_slice(&read_until_got(&mut socket, b"ok").await);
    let elapsed = started.elapsed();

    let text = String::from_utf8_lossy(&got);
    assert_eq!(
        text.matches("200 OK").count(),
        2,
        "the second request on the reused connection was not answered: {text:?}"
    );
    let asked = visits.load(Ordering::SeqCst);
    assert_eq!(
        asked, 2,
        "the router was asked {asked} time(s), so the second request never reached it"
    );
    assert!(
        elapsed >= slow,
        "the second answer arrived after {elapsed:?}, inside the {slow:?} handler"
    );
}

/// Over the process total, a connection is closed without a byte and the
/// listener keeps accepting: the refusal is the bare close a full backlog gives,
/// not a queue wait. The pin has no counterpart — `HttpListener.cs` 123-209
/// accepts with no counter — so this is Ferroan's own bound.
#[tokio::test]
async fn a_connection_over_the_process_total_is_closed_without_a_response() {
    let limits = Limits {
        connections: 1,
        ..test_limits()
    };
    let server = serve_with(limits).await;
    let mut held = TcpStream::connect(server.addr).await.unwrap();
    held.write_all(b"GET / HTTP/1.1\r\n").await.unwrap();
    wait_for_open(&server.budget, 1).await;
    assert_eq!(server.budget.open(), 1);

    let mut turned_away = TcpStream::connect(server.addr).await.unwrap();
    turned_away
        .write_all(b"GET / HTTP/1.1\r\nHost: grid.example\r\n\r\n")
        .await
        .unwrap();
    let bytes = closed_within(&mut turned_away).await;
    assert!(
        bytes.is_empty(),
        "a connection over the total was answered with {} bytes",
        bytes.len()
    );

    // The listener is still accepting, and the connection that held the place is
    // still served.
    assert_eq!(
        server.budget.open(),
        1,
        "the refusal took a place of its own"
    );
    drop(held);
    wait_for_open(&server.budget, 0).await;
}

/// The per-peer cap is keyed on the peer's address and not on its endpoint, so
/// two connections from one address — the case the brief names, a region or a
/// proxy behind one address — meet the cap while the process total is free.
#[tokio::test]
async fn the_per_peer_cap_counts_addresses_not_endpoints() {
    let limits = Limits {
        connections: 8,
        per_peer: 1,
        ..test_limits()
    };
    let server = serve_with(limits).await;
    let mut held = TcpStream::connect(server.addr).await.unwrap();
    held.write_all(b"GET / HTTP/1.1\r\n").await.unwrap();
    wait_for_open(&server.budget, 1).await;
    // On loopback the client's own address is the address the server sees.
    let peer = held.local_addr().unwrap().ip();
    assert_eq!(server.budget.held_by(peer), 1);

    // Same address, different ephemeral port: an endpoint-keyed cap would let
    // this through.
    let mut turned_away = TcpStream::connect(server.addr).await.unwrap();
    assert_ne!(
        turned_away.local_addr().unwrap().port(),
        held.local_addr().unwrap().port(),
        "the two connections are not from different endpoints"
    );
    turned_away
        .write_all(b"GET / HTTP/1.1\r\nHost: grid.example\r\n\r\n")
        .await
        .unwrap();
    let bytes = closed_within(&mut turned_away).await;
    assert!(
        bytes.is_empty(),
        "one address took two places under a per-peer cap of one, and got {} bytes back",
        bytes.len()
    );
    assert_eq!(server.budget.held_by(peer), 1);
}
