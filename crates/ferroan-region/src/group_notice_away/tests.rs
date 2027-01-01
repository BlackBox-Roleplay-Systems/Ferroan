// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q768's away queue, over a route that is real and answers nothing.
//!
//! The module this tests holds a queue, one reader task and at most four
//! hand-overs, and every figure it keeps — `waiting`, `handed`, `dropped` — is a
//! figure about the hand-over. So the route is a real [`GridSendRoute`], built the
//! way `startup.rs` builds it, and not a stand-in: a message that reaches
//! [`GridSendRoute::send_waiting`] has left the queue by any measure this module
//! can take, and the route's own worker then goes on to fail at a service that is
//! not there. **What is proved here is the queue and the wave.** That the route
//! carries the message to a region that is not this one is Q944's, proved over
//! sockets in `crates/ferroan-region/tests/grid_send.rs`, and that the fan-out
//! collects the right members into the list is Q942's and Q768's, replayed against
//! `fixtures/group-notices/group-notices.txt` in the binary's own test module.
//!
//! # The route answers nothing, on purpose
//!
//! [`dead_route`] points both service URIs at a loopback port nothing listens on,
//! so `locate` fails at once and `deliver` answers the undeliverable hook without
//! a socket ever being served. Three things follow, and each is a witness below
//! rather than a convenience:
//!
//! * the hand-over **ends**. `send_waiting` waits for a place in the route's
//!   64-place queue, and a queue whose worker fails at once always has one. That
//!   is the whole argument the module doc makes for the wait sitting in front of
//!   the hand-over instead of behind it, and [`settle`] is how a test waits for
//!   it to end.
//! * the route's own figures stay out of the way. `undelivered` climbs and no test
//!   here reads it, because the presence service is not there to place anybody and
//!   the hook [`GridSendRoute::subscribe`] would have raised has no subscriber.
//! * [`the_wave_carries_four_at_a_time_and_no_more`] needs the opposite — a route
//!   whose queue stays **full**, so that four hand-overs park in front of it and
//!   the fifth message waits here. That is what [`Hold`] is for: a listener that
//!   accepts and never answers, which parks the route's three workers and leaves
//!   its queue full for as long as the test holds the accepted streams.
//!
//! # What is deterministic and why
//!
//! `#[tokio::test]` is a current-thread runtime, so a task runs only where another
//! one awaits. Two tests lean on that. [`the_bound_refuses_the_message_past_it_and_reports`]
//! fills the queue with one synchronous [`GroupNoticeAway::send`] — `send` has no
//! await point — so the worker cannot take a message between the queue filling and
//! the count being read, and `waiting` is the bound and not the bound less whatever
//! the wave had already carried. [`a_route_that_has_closed_ends_the_wave_after_the_first_answer`]
//! leans on the same fact for its figure of four: the refill takes four in one
//! synchronous pass, all four answer `WorkerGone`, and the wave stops taking on the
//! turn of the loop that sees the flag.
//!
//! Where a test waits for the wave instead, it waits on [`settle`], a bounded poll
//! that names what it was waiting for. No test sleeps a fixed interval and reads a
//! figure, and no negative assertion is left to be a race: each one follows a
//! [`settle`] on the figure that should have moved with it.
//!
//! # What is not proved here
//!
//! The thirty seconds. `DefaultWait` (`GroupNoticeSender.cs` 51, 98) has no
//! counterpart in the port and the module doc says why; nothing below could witness
//! it, because a Ferroan hand-over that waits ends when a place comes or when the
//! route closes and neither is thirty seconds long.
//!
//! The order the queue answers. One reader makes it exact and the module doc says
//! so, but no test here asserts it: a wave of four takes four messages and hands
//! them over concurrently, and the order they reach the route in is the order the
//! runtime polled them. The fan-out's own order is witnessed in the binary, where
//! the fixture records the pin's per-recipient lines and each is matched on its own
//! `agent_id`.

use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;

use ferroan_scene::instant_message::OutboundMessage;
use tokio::net::TcpStream;
use tokio::task::JoinHandle;
use uuid::Uuid;

use super::{GROUP_NOTICE_AWAY_QUEUE, GroupNoticeAway};

use crate::grid_send::{GridSendJob, GridSendRoute, GridSendSettings};

/// The sender every message here is addressed from, an invented id.
const SENDER: Uuid = Uuid::from_u128(0x768_0001);
/// The region this queue sits in.
const HERE: Uuid = Uuid::from_u128(0x768_0003);
/// `[Messaging] MessageKey`, a value this module invented. Nothing here posts, so
/// no assertion carries one.
const KEY: &str = "not-a-real-key";
/// How long [`settle`] waits for a figure before failing the test by name.
const SETTLE: Duration = Duration::from_secs(30);

/// One message to `to`, addressed the way the fan-out addresses it: 522's build
/// with 523's destination overwritten, a group notice, empty text and no bucket.
fn message(to: Uuid) -> OutboundMessage {
    OutboundMessage {
        from_agent_id: SENDER,
        from_agent_name: "Rita Sender".to_owned(),
        to_agent_id: to,
        dialog: ferroan_client::DIALOG_GROUP_NOTICE,
        from_group: true,
        message: String::new(),
        im_session_id: Uuid::nil(),
        offline: 0,
        position: [0.0; 3],
        binary_bucket: Vec::new(),
        parent_estate_id: 1,
        region_id: HERE,
        timestamp: 1_710_000_000,
    }
}

/// A route over a loopback port nothing listens on.
///
/// The port is taken from a listener that is bound and dropped in the same
/// statement, which is the usual way to ask the kernel for a free one and leaves
/// nothing serving it: a connect is refused at once. A fixed port would do the same
/// job and would be one more thing to keep clear of the other runs on this machine.
async fn dead_route() -> Arc<GridSendRoute> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("a loopback port answers");
    let port = listener.local_addr().expect("the address is known").port();
    drop(listener);
    route_at(port)
}

/// The route [`dead_route`] builds, at a port of the caller's choosing.
fn route_at(port: u16) -> Arc<GridSendRoute> {
    let base = format!("http://127.0.0.1:{port}");
    GridSendRoute::build(GridSendSettings {
        grid_server_uri: base.clone(),
        presence_server_uri: base,
        // Empty is no account service at all and every recipient local, which
        // `UserManagementModule.cs` 1323-1324 answers; a region with no
        // `[UserAccountService]` section is the shape `startup.rs` builds here.
        user_account_server_uri: String::new(),
        scope_id: Uuid::nil(),
        message_key: KEY.to_owned(),
        hypergrid: false,
    })
}

/// A listener that accepts and never answers.
///
/// The route's worker parks on the first service call it makes to it, so its queue
/// stays full and the hand-overs in front of it stay parked. Every accepted stream
/// is held rather than read. [`Hold::release`] drops them and aborts the accept
/// task, which is what lets the route's worker on: its next service call is refused
/// at once instead of parking on a stream nobody reads, and a listener whose task is
/// gone stops accepting at all.
struct Hold {
    port: u16,
    streams: Arc<Mutex<Vec<TcpStream>>>,
    accept: JoinHandle<()>,
}

impl Hold {
    async fn start() -> Hold {
        let streams: Arc<Mutex<Vec<TcpStream>>> = Arc::new(Mutex::new(Vec::new()));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a loopback port answers");
        let port = listener.local_addr().expect("the address is known").port();
        let held = Arc::clone(&streams);
        let accept = tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    return;
                };
                held.lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .push(stream);
            }
        });
        Hold {
            port,
            streams,
            accept,
        }
    }

    /// End every connection held so far and stop accepting.
    fn release(&self) {
        *self
            .streams
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Vec::new();
        self.accept.abort();
    }

    /// How many connections the listener has accepted so far.
    ///
    /// This is the witness that a worker of the route is **inside** its service
    /// call and not merely started: the route opens one connection per in-flight
    /// send and holds it until the answer comes, so three accepted streams are
    /// three sends that have left the channel and will not come back. A count and
    /// not a sleep, for the reason [`settle`] gives.
    fn count(&self) -> usize {
        self.streams
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .len()
    }
}

/// Wait for `held` to answer true, bounded, and fail with `what` when it does not.
///
/// A poll on the figure and not a sleep before a read: the sleep would be a figure
/// of this file's with nothing behind it, and the bound would turn a slow machine
/// into a failure instead of a longer wait.
async fn settle(what: &str, held: impl Fn() -> bool) {
    let until = tokio::time::Instant::now() + SETTLE;
    while !held() {
        assert!(
            tokio::time::Instant::now() < until,
            "{what} did not happen within {SETTLE:?}"
        );
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
}

/// What one readout of the diagnostics store says about a bound, which is where a
/// bound reports. Read before and after and never absolute: the store is
/// process-global. One test in this module drives this id, so no guard stands
/// between it and its neighbours the way `group_notice_send/tests.rs`'s
/// `fanout_guard` stands between two tests over the fan-out's id.
fn limit_hits(limit: &str, action: &str) -> u64 {
    let needle = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"{action}\"}} ");
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(&needle)?.parse().ok())
        .unwrap_or(0)
}

// ---------------------------------------------------------------- witnesses

/// 530-531's list, handed over: every message leaves the queue and the count of
/// them the queue keeps reaches the route.
#[tokio::test]
async fn the_wave_hands_every_message_over_and_the_queue_empties() {
    let route = dead_route().await;
    let away = GroupNoticeAway::new(Some(Arc::clone(&route)));
    let members: Vec<Uuid> = (0..6u128)
        .map(|index| Uuid::from_u128(0x768_0010 + index))
        .collect();
    away.send(members.iter().map(|agent| message(*agent)));

    settle("every message to be handed over", || away.handed() == 6).await;
    assert_eq!(away.waiting(), 0, "the queue empties behind the wave");
    assert_eq!(
        away.dropped(),
        0,
        "a route that answers nothing is still a route"
    );
    route.close();
}

/// 84-85's null transfer module. A region whose `[Messaging]` section names no
/// message transfer module builds no route, so `circuit_dispatch.rs` hands the
/// queue `None` and every message the fan-out collects is dropped here — the pin's
/// own answer for the window before its `RegionLoaded` installs the module, and not
/// a Ferroan refusal.
#[tokio::test]
async fn a_queue_with_no_route_drops_every_message() {
    let away = GroupNoticeAway::new(None);
    let members: Vec<Uuid> = (0..3u128)
        .map(|index| Uuid::from_u128(0x768_0020 + index))
        .collect();
    away.send(members.iter().map(|agent| message(*agent)));

    settle("every message to be dropped", || away.dropped() == 3).await;
    assert_eq!(away.handed(), 0, "no route took anything");
    assert_eq!(away.waiting(), 0, "the queue empties behind the wave");
}

/// A route that had closed when the wave reached it.
///
/// `WorkerGone` is not a bound and carries no readout, so the figures are
/// `dropped` and the log line, and the line is written **once**: the flag stops the
/// wave taking another message rather than walking a thousand-message queue to its
/// end one warning at a time. Hence the count of four and not of the five sent —
/// the four the refill took in one synchronous pass, all four answered, and no
/// fifth taken because the flag was up before the loop turned again. The fifth is
/// still in the queue when the wave ends and goes with it, because a route that has
/// closed has nowhere to put any of them.
///
///
/// The poll below waits for the four and not for the first of them, which is this
/// file's rule at its head: `dropped() > 0` would have let the count of four be
/// read while the other three hand-overs were still in flight.
#[tokio::test]
async fn a_route_that_has_closed_ends_the_wave_after_the_first_answer() {
    let route = dead_route().await;
    route.close();
    let away = GroupNoticeAway::new(Some(Arc::clone(&route)));
    let members: Vec<Uuid> = (0..5u128)
        .map(|index| Uuid::from_u128(0x768_0030 + index))
        .collect();
    away.send(members.iter().map(|agent| message(*agent)));

    settle(
        "the wave to take its four and stop on the closed route",
        || away.waiting() == 1 && away.dropped() == 4,
    )
    .await;
    assert_eq!(
        away.dropped(),
        4,
        "the four the refill took, and no fifth taken after the first answer"
    );
    assert_eq!(away.handed(), 0, "a closed route took nothing");
    assert_eq!(
        away.waiting(),
        1,
        "the message the wave never took goes with the queue"
    );
}

/// `region.group-notice-away-queue`, 1,024 messages.
///
/// The pin's channel is `CreateUnbounded` and bounds nothing, so the whole witness
/// is this figure and the readout it leaves. One synchronous `send` of one message
/// more than the bound: 1,024 are taken, the 1,025th is refused, and the refusal is
/// the delta against the counter and not the counter itself. A bound of 512 would
/// report 513 and one of 2,048 would report none.
///
/// The bound is reached by a second notice and not by one, which is the reason the
/// figure is the fan-out cut: 515's member list is cut at 1,024 before the walk, so
/// one notice's away list is at most 1,024 and always fits.
#[tokio::test]
async fn the_bound_refuses_the_message_past_it_and_reports() {
    let away = GroupNoticeAway::new(None);
    let before = limit_hits(ferroan_diag::REGION_GROUP_NOTICE_AWAY_QUEUE, "refuse");
    let sent: Vec<OutboundMessage> = (0..=(GROUP_NOTICE_AWAY_QUEUE as u128))
        .map(|index| message(Uuid::from_u128(0x768_1000 + index)))
        .collect();
    away.send(sent);

    // Read before anything awaits: `send` has no await point, so the worker has not
    // run and this is the bound and not the bound less the wave.
    assert_eq!(
        away.waiting(),
        GROUP_NOTICE_AWAY_QUEUE as u64,
        "the queue holds its bound and not one more"
    );
    settle("every queued message to be dropped", || {
        away.dropped() == GROUP_NOTICE_AWAY_QUEUE as u64
    })
    .await;
    assert_eq!(
        limit_hits(ferroan_diag::REGION_GROUP_NOTICE_AWAY_QUEUE, "refuse") - before,
        1,
        "one refusal for the one message past the bound"
    );
    assert_eq!(
        away.dropped() + away.handed(),
        GROUP_NOTICE_AWAY_QUEUE as u64,
        "the refused message is the only one that went nowhere at all"
    );
}

/// `GroupNoticeSender.cs` 48's `DefaultInFlight`, four: the row's "a few at a
/// time", and the only figure that tells this module apart from a loop of
/// [`GridSendRoute::send`] over the same list.
///
/// A wave's width is only observable if the hand-over **blocks**, and a hand-over
/// blocks only when the route's channel is full. Filling the channel is therefore
/// two steps and not one, and the order matters. The route's worker task takes a
/// job from the channel only while fewer than [`GRID_SEND_WORKERS`] sends are in
/// flight, so three jobs are enqueued first and the task is waited out until all
/// three of its sends have left the channel and parked on [`Hold`] —
/// [`Hold::count`] is the witness that they have. The channel is empty at that
/// point and no task is free to take from it, so the 64 places that follow stay
/// full: [`GridSendRoute::enqueue`] is a `try_send` and the loop has no await in
/// it, and the three sends in front of the parked listener do not answer inside
/// [`GRID_SEND_TIMEOUT`].
///
/// Five messages then go to the away queue: four hand-overs park in front of the
/// full route and the fifth waits here, so `waiting` is one and `handed` is none.
/// A wave of eight would have taken all five and a wave of one would have left
/// four — and neither is distinguishable from the other without the channel full,
/// because an empty channel takes all five in the time one worker needs for its
/// first hand-over.
///
/// The release is the second half of the same claim: the wait ends when a place
/// comes, which is the whole reason the wait sits in front of the hand-over and not
/// behind it.
#[tokio::test]
async fn the_wave_carries_four_at_a_time_and_no_more() {
    let hold = Hold::start().await;
    let route = route_at(hold.port);
    // Three jobs, one for each send the route's task may hold in flight.
    for index in 0..crate::grid_send::GRID_SEND_WORKERS {
        route
            .enqueue(GridSendJob {
                message: message(Uuid::from_u128(0x768_3000 + index as u128)),
                result: None,
            })
            .expect("a queue with room takes the job");
    }
    settle(
        "the route's three sends to leave the channel and park in front of the \
         listener",
        || hold.count() == crate::grid_send::GRID_SEND_WORKERS,
    )
    .await;
    // The channel is empty and nothing is free to take from it, so these 64 places
    // stay full for the length of the test.
    for index in 0..crate::grid_send::GRID_SEND_QUEUE {
        route
            .enqueue(GridSendJob {
                message: message(Uuid::from_u128(0x768_3100 + index as u128)),
                result: None,
            })
            .expect("a queue with room takes the job");
    }
    let away = GroupNoticeAway::new(Some(Arc::clone(&route)));
    let members: Vec<Uuid> = (0..5u128)
        .map(|index| Uuid::from_u128(0x768_0040 + index))
        .collect();
    away.send(members.iter().map(|agent| message(*agent)));

    settle(
        "the wave to take its four and park in front of the full route",
        || away.waiting() == 1,
    )
    .await;
    assert_eq!(
        away.waiting(),
        1,
        "the fifth message waits here while four are with the route"
    );
    assert_eq!(
        away.handed(),
        0,
        "a full route queue has taken none of them"
    );

    hold.release();
    settle("the fifth to go once a place comes", || away.handed() == 5).await;
    assert_eq!(away.waiting(), 0, "and the queue empties behind it");
    route.close();
    away.close();
}

/// 104's `Dispose`: stop taking, the queued ones still going.
///
/// The route needs `close` and the away queue does not — its sending end lives
/// inside the handle, so dropping the last clone ends the queue by itself — and
/// this is the door a test opens to end the wave without dropping the handle. The
/// `send` after the close is the region on its way out: `send` finds no sending end
/// and returns, and nothing was refused for want of room, so neither a readout nor
/// a warning follows it.
#[tokio::test]
async fn close_ends_the_wave_after_the_queue_drains() {
    let route = dead_route().await;
    let away = GroupNoticeAway::new(Some(Arc::clone(&route)));
    let members: Vec<Uuid> = (0..3u128)
        .map(|index| Uuid::from_u128(0x768_0050 + index))
        .collect();
    away.send(members.iter().map(|agent| message(*agent)));
    away.close();

    settle("the three queued to be handed over", || away.handed() == 3).await;
    assert_eq!(away.waiting(), 0);
    away.send([message(Uuid::from_u128(0x768_005F))]);
    assert_eq!(
        away.waiting(),
        0,
        "a send after the close takes no place and reports nothing"
    );
    assert_eq!(away.handed(), 3, "and no fourth hand-over follows");
    route.close();
}
