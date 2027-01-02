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
//! * the hand-over **ends**, twice over. `send_waiting` waits for a place in the
//!   route's 64-place queue, and a queue whose worker fails at once always has one;
//!   the [`Completion`] behind it is then answered by the send that follows, a
//!   service that is not there answering undeliverable at once. That is the whole
//!   argument the module doc makes for the wait sitting in front of the hand-over
//!   and the one behind it, and [`settle`] is how a test waits for both to end.
//! * the route's own figures stay out of the way. `undelivered` climbs and no test
//!   here reads it, because the presence service is not there to place anybody and
//!   the hook [`GridSendRoute::subscribe`] would have raised has no subscriber.
//! * Three tests need the opposite: a route whose worker stays **parked**, and so
//!   a queue that stays full. [`the_wave_carries_four_at_a_time_and_no_more`] reads
//!   the fullness, four hand-overs parking in front of it and the fifth waiting
//!   here; the two the review adds read the parking, a message the route has taken
//!   being a message still unacknowledged. That is what [`Hold`] is for: a listener
//!   that accepts and never answers, which parks the route's three workers and
//!   leaves its queue full for as long as the test holds the accepted streams.
//!
//! # The local hand-over, and why every test above leaves it out
//!
//! [`GroupNoticeAway::new`]'s second parameter is a [`GroupNoticeDelivery`] — the
//! walk 140-181's transfer module makes before 183 reaches the grid — and
//! `circuit_dispatch.rs` always hands one over, whether or not a route was built.
//! Every test above passes `None`, because that arm asks a frame and these tests
//! hold a route and no scene; the arm is witnessed in two tests of its own below,
//! and its two seams are fakes there for the reasons `group_notice_delivery`'s own
//! header gives: [`ActiveRoots`] is a list and not a walk of `m_sceneList`
//! (1466-1477), and [`Delivery`] is a list and not the frame. What is real stays
//! real — the queue, the wave and the route — and so do the figures, which are the
//! queue's and not the delivery's.
//!
//! The two witnesses are the arm's two outcomes and not the refusal's two reasons:
//! a member the region holds is reached here and the route takes the other, and a
//! send the region refuses is a drop and not a post to the grid.
//! [`DeliveryError::Stopped`] and [`DeliveryError::NoPermit`] are the region's
//! business; one of them stands here and both are witnessed in
//! `group_notice_delivery`'s tests.
//!
//! # What is deterministic and why
//!
//! `#[tokio::test]` is a current-thread runtime, so a task runs only where another
//! one awaits. Two tests lean on that. [`the_bound_refuses_the_message_past_it_and_reports`]
//! fills the queue with one synchronous [`GroupNoticeAway::send`] — `send` has no
//! await point — so the worker cannot take a message between the queue filling and
//! the count being read, and `waiting` is the bound and not the bound less whatever
//! the wave had already carried. [`a_route_that_has_closed_ends_the_wave_after_the_first_answer`]
//! leans on the same fact for its figure of five: the refill takes four in one
//! synchronous pass, all four answer `WorkerGone`, the wave stops taking on the
//! turn of the loop that sees the flag, and `drain` accounts for the fifth with the
//! queue.
//!
//! Where a test waits for the wave instead, it waits on [`settle`], a bounded poll
//! that names what it was waiting for. No test sleeps a fixed interval and reads a
//! figure, and no negative assertion is left to be a race: each one follows a
//! [`settle`] on the figure that should have moved with it.
//!
//! # What is not proved here
//!
//! The thirty seconds' length. `DefaultWait` (`GroupNoticeSender.cs` 51, 98) has
//! its counterpart in `GROUP_NOTICE_AWAY_WAIT`, and
//! [`the_wait_ends_on_its_deadline_and_the_slot_goes_to_the_next`] reaches its
//! deadline at a hundred milliseconds through the pin's own third constructor
//! argument. The witness there is that a slot is freed by the deadline and not by
//! an answer, and at thirty seconds a message the listener holds would cost half a
//! minute to prove the same thing. The length is a constant and nothing below
//! measures it.
//!
//! The order the queue answers. One reader makes it exact and the module doc says
//! so, but no test here asserts it: a wave of four takes four messages and hands
//! them over concurrently, and the order they reach the route in is the order the
//! runtime polled them. The fan-out's own order is witnessed in the binary, where
//! the fixture records the pin's per-recipient lines and each is matched on its own
//! `agent_id`.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;

use ferroan_scene::instant_message::OutboundMessage;
use tokio::net::TcpStream;
use tokio::task::JoinHandle;
use uuid::Uuid;

use super::{GROUP_NOTICE_AWAY_QUEUE, GroupNoticeAway};

use crate::grid_send::{GridSendJob, GridSendRoute, GridSendSettings};
use crate::group_chat::{Delivery, DeliveryError};
use crate::group_notice_delivery::{ActiveRoots, GroupNoticeDelivery};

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

/// The unrelated message the review's first point is witnessed with: a dialog 19
/// instant message from an object, which is what this region sends a viewer for a
/// held offer and not a group notice. It shares the route with the notices and
/// nothing else of theirs, so a place it cannot take is a place the notices took.
fn unrelated(to: Uuid) -> OutboundMessage {
    OutboundMessage {
        dialog: ferroan_client::DIALOG_MESSAGE_FROM_OBJECT,
        from_group: false,
        message: "a held offer".to_owned(),
        ..message(to)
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
    let away = GroupNoticeAway::new(Some(Arc::clone(&route)), None);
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
    let away = GroupNoticeAway::new(None, None);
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
/// end one warning at a time. Hence the count of four and not of the five taken —
/// the four the refill took in one synchronous pass, all four answered, and no
/// fifth taken because the flag was up before the loop turned again. The fifth is
/// still in the queue when the wave ends and `drain` takes it with the rest:
/// counted in `dropped` and out of `pending`, so the reported depth comes back to
/// zero behind a figure of five and not of four. A route that has closed has
/// nowhere to put any of them.
///
/// The poll below waits for the five and not for the first of them, which is this
/// file's rule at its head: `dropped() > 0` would have let the count be read while
/// the other three hand-overs were still in flight.
#[tokio::test]
async fn a_route_that_has_closed_ends_the_wave_after_the_first_answer() {
    let route = dead_route().await;
    route.close();
    let away = GroupNoticeAway::new(Some(Arc::clone(&route)), None);
    let members: Vec<Uuid> = (0..5u128)
        .map(|index| Uuid::from_u128(0x768_0030 + index))
        .collect();
    away.send(members.iter().map(|agent| message(*agent)));

    settle(
        "the wave to take its four, stop on the closed route, and take the fifth \
         with the queue",
        || away.waiting() == 0 && away.dropped() == 5,
    )
    .await;
    assert_eq!(
        away.dropped(),
        5,
        "the four the refill took and the fifth that went with the queue"
    );
    assert_eq!(away.handed(), 0, "a closed route took nothing");
    assert_eq!(
        away.waiting(),
        0,
        "and the reported depth comes back to zero behind them"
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
    let away = GroupNoticeAway::new(None, None);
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
                done: None,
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
                done: None,
            })
            .expect("a queue with room takes the job");
    }
    let away = GroupNoticeAway::new(Some(Arc::clone(&route)), None);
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

/// The review's first point: **a slot is held from the hand-over to the answer and
/// not to the queue's end.**
///
/// An empty route, a listener that accepts and never answers, and 80 notice
/// recipients — the review's own figures. Before any transfer completed the wave
/// took its four and each parked behind its own message, so `handed` is four and
/// 76 are still here; the review measured 67 handed over on the unfixed wave, three
/// active and 64 queued, because a slot freed at the queue's end is a slot that
/// bounded nothing and the route's 64 places were at the notices' disposal.
///
/// [`unrelated`] is the witness the review named and not a figure of this module's:
/// a dialog 19 message handed to the same route while those notices are
/// outstanding, which the unfixed wave refused with [`GridSendError::QueueFull`].
///
/// Determinate for the reasons [`the_wave_carries_four_at_a_time_and_no_more`]
/// gives, turned around: the wave's width is four, the route's three workers are
/// parked in front of [`Hold`], and the wait behind each hand-over is the production
/// thirty seconds, so nothing between the two settles and `handed` cannot pass four
/// before the listener is released.
#[tokio::test]
async fn a_notice_outstanding_holds_its_slot_and_another_message_is_admitted() {
    let hold = Hold::start().await;
    let route = route_at(hold.port);
    let away = GroupNoticeAway::new(Some(Arc::clone(&route)), None);
    let members: Vec<Uuid> = (0..80u128)
        .map(|index| Uuid::from_u128(0x768_0060 + index))
        .collect();
    away.send(members.iter().map(|agent| message(*agent)));

    settle(
        "the wave to take its four and park each behind its own message",
        || away.handed() == 4 && hold.count() == crate::grid_send::GRID_SEND_WORKERS,
    )
    .await;
    assert_eq!(
        away.handed(),
        4,
        "the wave's width, and not the 67 a slot freed at the queue's end let \
         through"
    );
    assert_eq!(away.waiting(), 76, "and the other 76 still waiting here");

    let admitted = route.send(&unrelated(Uuid::from_u128(0x768_00E0)));
    assert!(
        admitted.is_ok(),
        "a notice outstanding holds its own slot and not the route's places: \
         {:?}",
        admitted
    );

    hold.release();
    route.close();
    away.close();
}

/// 51's `DefaultWait` and 98's `Task.Delay(m_wait)`: **the wait behind the
/// hand-over ends on a deadline, and the slot goes to the next message.**
///
/// The same held listener as the test above and eight recipients, at a wait of one
/// hundred milliseconds through [`GroupNoticeAway::with_wait`], which is the pin's
/// own third constructor argument (64's `TimeSpan? wait = null`). The listener still
/// holds when `handed` reaches eight, and only the deadline can produce that: nothing
/// answered, no place came and the route never closed, so every one of the eight
/// slots was freed by its own timeout.
///
/// The hundred milliseconds and not the production thirty is the whole of what this
/// test concedes: at thirty seconds each message would cost half a minute and the
/// witness would be the same one. What is proved is the deadline's effect and not
/// its length; the length is a constant the module doc cites.
#[tokio::test]
async fn the_wait_ends_on_its_deadline_and_the_slot_goes_to_the_next() {
    let hold = Hold::start().await;
    let route = route_at(hold.port);
    let away =
        GroupNoticeAway::with_wait(Some(Arc::clone(&route)), None, Duration::from_millis(100));
    let members: Vec<Uuid> = (0..8u128)
        .map(|index| Uuid::from_u128(0x768_2000 + index))
        .collect();
    away.send(members.iter().map(|agent| message(*agent)));

    settle("every message to be handed over under the deadline", || {
        away.handed() == 8
    })
    .await;
    assert_eq!(
        hold.count(),
        crate::grid_send::GRID_SEND_WORKERS,
        "the listener still holds, so it was the deadline and not an answer that \
         freed every slot"
    );
    assert_eq!(away.waiting(), 0, "and the queue empties behind them");
    assert_eq!(away.dropped(), 0, "a deadline is not a drop");

    hold.release();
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
    let away = GroupNoticeAway::new(Some(Arc::clone(&route)), None);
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

// ------------------------------------------------------ the local hand-over

/// [`ActiveRoots`] over one list of agents, standing in for the frame whose seat
/// 1466-1477's walk reads.
///
/// The hand-over asks the **loosened** question only, because 524 already asked the
/// root question when it put the member on the list; [`ActiveRoots::is_root`] is
/// implemented because the trait carries both. It records every agent it was asked
/// about and answers `false` to the root question, which is a row no witness below
/// reads.
struct LocalRoots {
    local: Vec<Uuid>,
    asked: Mutex<Vec<Uuid>>,
}

impl LocalRoots {
    fn new(local: impl IntoIterator<Item = Uuid>) -> Arc<Self> {
        Arc::new(Self {
            local: local.into_iter().collect(),
            asked: Mutex::new(Vec::new()),
        })
    }

    fn asked(&self) -> Vec<Uuid> {
        self.asked
            .lock()
            .expect("the test holds no other lock")
            .clone()
    }
}

impl ActiveRoots for LocalRoots {
    fn is_root(&self, agent: Uuid) -> Pin<Box<dyn Future<Output = bool> + Send + '_>> {
        self.asked
            .lock()
            .expect("the test holds no other lock")
            .push(agent);
        Box::pin(std::future::ready(false))
    }

    fn is_local(&self, agent: Uuid) -> Pin<Box<dyn Future<Output = bool> + Send + '_>> {
        self.asked
            .lock()
            .expect("the test holds no other lock")
            .push(agent);
        Box::pin(std::future::ready(self.local.contains(&agent)))
    }
}

/// [`Delivery`] over a list: the region's send to a viewer, which takes one place
/// from `region.group-chat-deliveries` and rides the frame's request until the
/// packet is on the recipient's feed. A refusal is the second shape, and it is
/// checked before anything is recorded so that a refused message leaves no trace
/// but the count.
struct AwayDelivery {
    sent: Mutex<Vec<(Uuid, OutboundMessage)>>,
    refuse: Option<DeliveryError>,
}

impl AwayDelivery {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            sent: Mutex::new(Vec::new()),
            refuse: None,
        })
    }

    fn refusing(error: DeliveryError) -> Arc<Self> {
        Arc::new(Self {
            sent: Mutex::new(Vec::new()),
            refuse: Some(error),
        })
    }

    fn sent(&self) -> Vec<(Uuid, OutboundMessage)> {
        self.sent
            .lock()
            .expect("the test holds no other lock")
            .clone()
    }
}

impl Delivery for AwayDelivery {
    fn send(&self, to: Uuid, message: &OutboundMessage) -> Result<(), DeliveryError> {
        if let Some(error) = self.refuse {
            return Err(error);
        }
        self.sent
            .lock()
            .expect("the test holds no other lock")
            .push((to, message.clone()));
        Ok(())
    }
}

/// The queue with the local arm in it: a route, and a delivery over `roots` and
/// `delivery`. This is the shape `circuit_dispatch.rs` builds.
fn local_queue(
    route: Arc<GridSendRoute>,
    roots: Arc<LocalRoots>,
    delivery: Arc<AwayDelivery>,
) -> Arc<GroupNoticeAway> {
    GroupNoticeAway::new(Some(route), Some(GroupNoticeDelivery::new(roots, delivery)))
}

/// 174-180's child send against 183's post: **a member the region holds is reached
/// here, and the route takes the one it does not.**
///
/// Two recipients and one of them local. The local one is sent to and counted
/// handed at 596-598, the other is posted to the route at 614, so `handed` reaches
/// two while the listener accepts exactly **one** connection — a route that took
/// both messages would carry the child to the grid as well, which is the mistake
/// the arm exists to prevent: 524 asked for a root, so a member seated as a child
/// was collected onto the away list at 527-528 by a walk that had no reason to look
/// here, and `ToRootOnly = false` at `IMessageTransferModule.cs` 49 is what admits
/// it at 174-180.
///
/// The message the local send was given is the one the queue took and not a copy of
/// it: 527-528 collects the message 522 built and 523 re-addressed, and nothing
/// between the list and 174-180's send restamps it, so all thirteen fields are the
/// fan-out's.
///
/// [`Hold`] and not [`dead_route`] is what makes the second recipient's row
/// legible: with a dead route the far message would be posted, answered undeliverable
/// and handed over inside the same instant, and the one connection the listener
/// accepted would be indistinguishable from two.
#[tokio::test]
async fn a_member_the_region_holds_is_reached_here_and_the_route_takes_the_other() {
    let hold = Hold::start().await;
    let route = route_at(hold.port);
    let here = Uuid::from_u128(0x768_4001);
    let elsewhere = Uuid::from_u128(0x768_4002);
    let roots = LocalRoots::new([here]);
    let delivery = AwayDelivery::new();

    let away = local_queue(
        Arc::clone(&route),
        Arc::clone(&roots),
        Arc::clone(&delivery),
    );
    away.send([message(here), message(elsewhere)]);

    settle(
        "both hand-overs to end, one at the local send and one at the route",
        || away.handed() == 2,
    )
    .await;
    settle(
        "the route's worker to park in front of the listener with its one message",
        || hold.count() == 1,
    )
    .await;

    assert_eq!(
        away.dropped(),
        0,
        "neither a refusal at 596 nor a refusal by the route"
    );
    let sent = delivery.sent();
    assert_eq!(
        sent.len(),
        1,
        "174-180's send and 183's post are one or the other, and only the far \
         member reached the post"
    );
    assert_eq!(
        sent[0].0, here,
        "the local one is the member this region holds"
    );
    assert_eq!(
        sent[0].1,
        message(here),
        "the message is the one the queue took, unchanged"
    );
    assert_eq!(
        hold.count(),
        1,
        "one connection for one posted message, so the child was not posted too"
    );
    let mut asked = roots.asked();
    let mut want = vec![here, elsewhere];
    asked.sort();
    want.sort();
    assert_eq!(
        asked, want,
        "the loosened question once per message and for both of them: the wave \
         takes its two concurrently, so the order the two arrived in is not \
         asserted"
    );

    hold.release();
    route.close();
    away.close();
}

/// 596's `Err`: **a send the region refuses is a drop and not a post to the grid.**
///
/// The pin's 526 returns void and cannot fail, because the client the walk found
/// exists; Ferroan's refuses for the two reasons [`DeliveryError`] names, and the
/// arm reads a refusal as 418's counterpart does — logged, counted, and the member
/// left with the line when the next notice is sent. The route here is a dead one,
/// which is what makes the witness: had the refusal fallen through to 183 the
/// message would have been posted and `handed` would have climbed to one, so
/// `dropped` at one with `handed` at zero says the arm ended the message as 174-180
/// did.
///
/// [`DeliveryError::NoPermit`] and not [`DeliveryError::Stopped`] stands for both,
/// because the two differ in the region's business and not in this arm's.
#[tokio::test]
async fn a_local_send_that_is_refused_is_a_drop_and_not_a_post_to_the_grid() {
    let route = dead_route().await;
    let here = Uuid::from_u128(0x768_4011);
    let roots = LocalRoots::new([here]);
    let delivery = AwayDelivery::refusing(DeliveryError::NoPermit);

    let away = local_queue(
        Arc::clone(&route),
        Arc::clone(&roots),
        Arc::clone(&delivery),
    );
    away.send([message(here)]);

    settle("the refusal to be counted", || away.dropped() == 1).await;

    assert_eq!(
        away.handed(),
        0,
        "183's post was not reached: 174-180's send answered and the arm returned"
    );
    assert!(delivery.sent().is_empty(), "and the seam took nothing");
    assert_eq!(away.waiting(), 0, "the queue empties behind the refusal");
    assert_eq!(
        roots.asked(),
        vec![here],
        "the loosened question, once, and the root question never"
    );

    route.close();
    away.close();
}
