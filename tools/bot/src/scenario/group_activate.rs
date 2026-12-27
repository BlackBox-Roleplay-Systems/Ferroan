// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! `group-activate`: the two-bot check Q758's evidence clause names — "live,
//! two bots: one changes its active group and the other sees the title
//! change, on both servers." The posting bot is the harness's chat account,
//! the one member of the group `fixtures/parcel-overlay/membership.sql` seeds
//! into every run's groups store; the watching bot is the estate owner, who
//! holds no membership and therefore sees only the broadcast.
//!
//! The post is one `ActivateGroup` (368). The pin answers it in
//! `GroupsModule.ActivateGroup` (788-799 at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`): the choice is stored, then
//! `SendAgentGroupDataUpdate(remoteClient, true)` (1529-1556) sends the
//! poster's own (387) `AgentDataUpdate` and the membership rows, and
//! `SendDataUpdate`'s tellOthers branch (1644-1645) calls
//! `SendScenePresenceUpdate` (1507-1527), which stores the title on the
//! presence and broadcasts one full avatar update to every open viewer, the
//! subject's own included (`ScenePresence.SendAvatarDataToAllAgents`
//! 4455-4472, behind `SendEntityFullUpdateImmediate` 4527). The watcher's
//! witness is that update's `name_value`: `LLClientView.cs` 7488-7494 writes
//! `Title STRING RW SV {title}` as the block's third line, and the title the
//! broadcast carries is the membership's `GroupTitle` — "Member", the
//! seeded Everyone role's title.
//!
//! Both servers run this same scenario. The row carries `Seed::Empty` and no
//! `groups_always`, so `remote_groups` splits it the way the parcel rows
//! split: the C# region reads the Local in-process connector over the
//! `groups.db` its own store install seeded, and the Ferroan region reads the
//! Remote connector over the C# Robust groups service on the run root's
//! seeded `groups.db`. One run per side is the clause's "on both servers".
//!
//! The window reads both circuits' inboxes directly: `step` records no group
//! packet and drops the title block's name, so the witness would be gone
//! before it was read. The watcher's `seen` resumes inside
//! `finish_observed_walk`, whose departure kills arrive after the window.
//!
//! **The membership rows leave on the poster's event queue, not on the (389).**
//! `LLClientView.SendAgentGroupDataUpdate` (4216-4247) asks the scene for
//! `IEventQueue` (4221) and hands the rows to
//! `EventQueueGetHandlers.GroupMembershipData` (307-349) while that is not
//! null, building the packet only in its `else` (4228-4246), which the message
//! template marks `UDPDeprecated`. A region whose caps event queue is open
//! delivers them as the queued `AgentGroupDataUpdate` event instead, and that
//! is every region this row's circuit serves, the region registering the
//! agent's queue when it creates the agent; where the agent has no queue
//! the pin's own `Enqueue` warns and sends nothing at all
//! (`EventQueueGetModule.cs` 244-255, the `bool` discarded at
//! `EventQueueGetHandlers.cs` 348).
//!
//! So the poster's witness is the event read off its own queue, and the window
//! runs that poll as a task beside the UDP driving instead of after it.
//! `EventQueueGetModule` holds an empty poll for 58 seconds and wakes it when
//! an event lands, so a poll already in flight across the post answers as soon
//! as the rows are queued; a poll started once the 387 had arrived would still
//! be held when this window's own 15 seconds ran out. The element's shape is
//! recorded and not guessed: `fixtures/group-events/events.txt` carries the
//! `AgentGroupDataUpdate` element the handler enqueues for five row shapes,
//! written by the `LLSDxmlEncode2` overloads of the assembly the pin references,
//! and `the_rows_are_read_from_the_recorded_event` reads every one of them back
//! through the window's own reader.
//!
//! **The window credits only what the activate itself queued.** The pin queues
//! the poster's rows twice for a member who was already a member before it
//! logged in. `GroupsModule.OnMakeRoot` (237-250) calls
//! `SendAgentGroupDataUpdate(client, false)` for a fresh root presence,
//! `ActivateGroup` (788-799) calls the same method with true, and both reach
//! `remoteClient.SendAgentGroupDataUpdate(agentID, membershipArray)` (1549-1555)
//! with the poster's complete rows — `GetProfileListedGroupMemberships` (1564)
//! filters nothing here, the requester being the agent itself. The seed makes
//! the poster a member before it logs in
//! (`fixtures/parcel-overlay/membership.sql`), so the two events carry one group
//! id and one name and nothing in either body tells them apart. A window that
//! credited the first matching event it read would therefore pass on the C#
//! region with the activate's own event withheld, because the login's is still
//! in the queue and the first poll asks from nothing.
//!
//! So the queue is drained before the post goes out. Every batch it returns
//! inside [`BOUNDARY_WAIT`] is consumed without credit, and only a batch read
//! after the post is a witness; [`QueueWindow`] holds that rule, and the tests
//! fold batches through it — the poster's own event, built in the shape the
//! recording carries, since no recorded case belongs to the poster. The drain is
//! not a drain to emptiness, which the
//! pin cannot answer cheaply: `EventQueueGetModule.GetEvents` (439-530)
//! dequeues whatever the queue holds, and an empty queue is held for
//! `VIEWERKEEPALIVE` (57), 58 seconds, before its 502. A region that queued the
//! login's rows answers the first poll at once and the boundary is that batch's
//! id; one that queued nothing — the Ferroan region queues the rows on the
//! (368) alone, its `GroupRequest::Activate` arm (`circuit.rs` 8686) being the
//! only production caller of `send_group_memberships` — leaves the poll parked
//! and the boundary is the quiet period.
//!
//! **The drain has to prove something before the post may go out.** A poll the
//! region refused at the transport and a poll it held and answered with nothing
//! are different facts, and [`EqPollError`] tells them apart as
//! [`EqPollError::Unreachable`] and [`EqPollError::Retry`]. A drain whose every
//! poll was refused reached
//! nothing, so it holds no evidence of what the queue holds: the login's event
//! is still sitting in it, and the first batch read after the post would be
//! that event credited as the activate's. So [`QueueWindow::require_boundary`]
//! seals the boundary only on evidence and the post goes out after the seal. On
//! the C# region the evidence is the login's own membership rows, read and
//! consumed; on the Ferroan region, which queues nothing at login, it is that
//! the queue was reached at all — a batch or a `NoEvents` the region answered,
//! or a drain whose every poll was still parked when the wait expired and that
//! refused nothing. One answer carries the seal however many refusals came
//! beside it, so a blip mid-drain does not fail the run. An unsealed window
//! credits nothing whatever it reads, so a caller that skipped the seal cannot
//! pass on the login's event.

use std::time::{Duration, Instant};

use ferroan_llsd::Llsd;
use ferroan_protocol::Msg;
use ferroan_protocol::msgs::{ActivateGroup, AgentDataUpdate, ObjectUpdate, activate_group};
use uuid::Uuid;

use super::observer::ObserverSession;
use super::{AbortPoll, Harness, STEP, enter_observed_pair, finish_observed_walk, world};
use crate::caps::{EqBatch, EqPollError};

/// The seeded group: `fixtures/parcel-overlay/membership.sql` installs it in
/// every run's groups store — the C# region's own `groups.db` and the store
/// Robust serves — with the chat bot as its one member and the Everyone
/// role's title "Member". The unit tests pin the three constants to that file.
const GROUP_ID: Uuid = Uuid::from_u128(3);
const GROUP_NAME: &str = "Test parcel group";
const TITLE: &str = "Member";

/// The third line of the avatar block's `name_value`, the prefix the pin
/// writes before the title (`LLClientView.cs` 7488-7494).
const TITLE_LINE_PREFIX: &str = "Title STRING RW SV ";

/// The `message` name the poster's membership event carries: the element
/// `EventQueueGetHandlers.GroupMembershipData` (`EventQueueGetHandlers.cs`
/// 307-349) enqueues, whose bytes `fixtures/group-events/events.txt` records.
const MEMBERSHIP_EVENT: &str = "AgentGroupDataUpdate";

/// How long each wait gets: the arrival exchange and the activate's three
/// packets, login settle included.
const STEP_WAIT: Duration = Duration::from_secs(15);

/// How long the poster's queue is drained before the post goes out. A region
/// that queued the login's rows answers the first poll at once, so this bounds
/// only the region that queued nothing: the drain ends on it and the boundary is
/// the quiet period itself. Long enough to catch rows queued just after the
/// arrival the drain starts from, short enough to leave the window its
/// [`STEP_WAIT`].
const BOUNDARY_WAIT: Duration = Duration::from_secs(10);

pub(super) async fn run(http: &reqwest::Client, harness: &Harness) -> Result<String, String> {
    let (mut actor, mut observer) =
        enter_observed_pair(http, harness, &harness.chat, &harness.owner).await?;
    // Which region's login behavior the boundary is measured against. The
    // harness knows it from the run's own `--region ferroan`, and the two
    // regions queue the poster's rows at different times: the C# region at the
    // login's rootification, the Ferroan region on the (368) alone.
    let region = if harness.home_ferroan {
        Region::Ferroan
    } else {
        Region::Pin
    };
    let driven = drive(http, &mut actor, &mut observer, region).await;
    let (rows, boundary) = match &driven {
        Ok(window) => (window.rows(), window.boundary_word()),
        Err(_) => (0, String::new()),
    };
    // The departure is checked and both accounts logged out even when the
    // window failed: `finish_observed_walk` drives the leaving circuit to its
    // logout whatever the check holds.
    finish_observed_walk(
        harness,
        observer,
        &harness.owner,
        actor,
        &harness.chat,
        driven.map(|_| ()),
        false,
    )
    .await?;
    Ok(format!(
        "group-activate: pass (the 387 carried the title {TITLE:?} and the group {GROUP_NAME:?} for {GROUP_ID}, the poster's queued {MEMBERSHIP_EVENT} event read after the post carried {rows} membership row(s) — {boundary} — and the watcher saw the title line \"{TITLE_LINE_PREFIX}{TITLE}\")"
    ))
}

/// Which side of the post a batch was read on. The post is the only thing
/// between the two, and the queue's own ids do not tell the batches apart: the
/// pin's `GetEvents` (439-530) hands back `m_ids[agent]` and bumps it, and both
/// the login's event and the activate's carry one group id and one name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// Read before the post went out. A witness of the login and never of the
    /// activate: consumed, and recorded as the boundary, credited with nothing.
    Pre,
    /// Read after the post went out. The first matching event read here is the
    /// activate's own.
    Post,
}

/// Which region this run drives, and so what the boundary has to prove.
///
/// The two regions queue the poster's membership rows at different times, and
/// the difference is the whole of the boundary's evidence. It is read from
/// [`Harness::home_ferroan`], which the grid harness sets from the run's own
/// `--region ferroan`: the registration's `Pin8OrFerroan` flags allow only the
/// Pin8 shape and `grid --region ferroan`, so its two forms are a C# home
/// region and a Ferroan one and nothing else.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Region {
    /// The C# region. `GroupsModule.OnMakeRoot` (249-250 at Pin10
    /// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) calls
    /// `SendAgentGroupDataUpdate(sp.ControllingClient, false)` for a presence
    /// with no group information yet, and `ActivateGroup` (798) calls the same
    /// method with `true`; both reach
    /// `remoteClient.SendAgentGroupDataUpdate(agentID, membershipArray)` (1555).
    /// So the queue holds a login event before the post, and a drain that
    /// reached the queue read and consumed it.
    Pin,
    /// The Ferroan region. `send_group_memberships` has one production caller,
    /// the (368) handler's `GroupRequest::Activate` arm
    /// (`crates/ferroan-client/src/circuit.rs`), so nothing is queued at login,
    /// an empty poll is held for `event_queue.rs`'s `HOLD` — the pin's 58
    /// seconds — and a poll the region held and never woke is the evidence that
    /// the queue was empty.
    Ferroan,
}

/// The poster's event queue, and the rule for what on it is a witness.
///
/// The queue's contents are the whole question. At Pin10 the poster's rows are
/// queued twice for a member who was already a member before it logged in: once
/// when the presence becomes root (`GroupsModule.OnMakeRoot` 237-250) and once
/// by the activate (788-799), both reaching
/// `remoteClient.SendAgentGroupDataUpdate(agentID, membershipArray)` (1555) with
/// the same complete rows. So the window holds the boundary [`drain`] drew — the
/// id of the last batch consumed before the post, `None` when the region queued
/// nothing and the poll stayed parked — and credits only a matching event read
/// after it. A window that credited the first event it read would pass on the C#
/// region with the activate's own event withheld.
struct QueueWindow {
    /// The poster's agent id. An event carrying another agent's rows is a
    /// refusal, not a pass.
    actor_id: Uuid,
    /// The group the post names, and the name its row must carry.
    group: Uuid,
    group_name: &'static str,
    /// Whose login behavior the boundary is measured against.
    region: Region,
    /// The id of the last batch the boundary consumed, and how many batches it
    /// consumed. `None` and 0 together are the quiet period's answer.
    boundary: Option<i32>,
    consumed: usize,
    /// How many of the drain's polls the region answered, with a batch or with
    /// `NoEvents`. Either reply proves the queue was reached, because the region
    /// read the request and replied to it, so this is the Ferroan region's
    /// evidence and [`QueueWindow::require_boundary`] reads it first.
    answered: usize,
    /// How many of the drain's polls the region refused at the transport. Each
    /// one is a poll that learned nothing about the queue, so a drain that
    /// answered nothing and refused something has no evidence, and
    /// [`QueueWindow::require_boundary`] refuses it.
    unreachable: usize,
    /// Whether a batch read before the post carried the poster's membership
    /// rows for [`GROUP_ID`]. On [`Region::Pin`] that is the login's own event,
    /// read and consumed, and the evidence the boundary carries.
    login_membership: bool,
    /// Whether [`QueueWindow::require_boundary`] has sealed the boundary. Only
    /// a sealed window credits a post-side event, so a caller that skipped the
    /// seal cannot pass on the login's event.
    sealed: bool,
    /// The ack the next poll asks from: the id of the last batch read, so no
    /// batch is read twice. `None` until one is, which is what the first poll
    /// of a quiet queue sends.
    ack: Option<i32>,
    /// The rows the first post-side matching event carried. 0 until one does.
    rows: usize,
}

impl QueueWindow {
    fn new(actor_id: Uuid, group: Uuid, group_name: &'static str, region: Region) -> Self {
        Self {
            actor_id,
            group,
            group_name,
            region,
            boundary: None,
            consumed: 0,
            answered: 0,
            unreachable: 0,
            login_membership: false,
            sealed: false,
            ack: None,
            rows: 0,
        }
    }

    /// Fold one batch in, on whichever side of the post it was read.
    ///
    /// Every batch read before the post is the login's: consumed without credit
    /// and recorded as the boundary, whether or not it carried a membership
    /// event. Every membership event in it is read and checked against the seed
    /// on either side — an event that is not the poster's, or that carries no
    /// row for the group, or whose row carries another name is a divergence and
    /// stops the run rather than being passed over — and only the credit
    /// differs: a [`Phase::Pre`] event is consumed and is the login's witness on
    /// [`Region::Pin`], a [`Phase::Post`] event is the first witness once and
    /// later ones are the same rows again and are passed over.
    ///
    /// A post-side event on a window whose boundary was never sealed is a
    /// refusal and not a credit. [`drive`] seals before it posts, so this is a
    /// second lock on the same rule rather than a path the run takes: the event
    /// that a failed drain leaves in the queue is the one it would otherwise
    /// credit, and refusing it here means no caller can pass on it by forgetting
    /// the seal.
    fn observe(&mut self, phase: Phase, batch: &EqBatch) -> Result<(), String> {
        self.ack = Some(batch.id);
        if phase == Phase::Pre {
            self.consumed += 1;
            self.boundary = Some(batch.id);
        }
        for event in &batch.events {
            if event.message != MEMBERSHIP_EVENT {
                continue;
            }
            let (owner, count, name) = membership_event(&event.body, self.group)?;
            if owner != self.actor_id {
                return Err(format!(
                    "the membership event carried the rows of {owner}, not the poster's {}",
                    self.actor_id
                ));
            }
            let name = name.ok_or_else(|| {
                format!(
                    "the membership event carried {count} row(s) and none for {}",
                    self.group
                )
            })?;
            if name != self.group_name {
                return Err(format!(
                    "the membership event's row for {} carried the name {name:?}, not {:?}",
                    self.group, self.group_name
                ));
            }
            if phase == Phase::Post && !self.sealed {
                return Err(format!(
                    "a membership event for {} was read after the post on an unsealed boundary: {} batch(es) answered before it, {} poll(s) refused at the transport",
                    self.group, self.consumed, self.unreachable
                ));
            }
            if phase == Phase::Pre {
                self.login_membership = true;
            } else if self.rows == 0 {
                self.rows = count;
            }
        }
        Ok(())
    }

    /// Count one poll the region answered, whether with a batch or with
    /// `NoEvents`. Only the drain calls this, on both of those arms.
    fn note_answered(&mut self) {
        self.answered += 1;
    }

    /// Count one poll the region refused at the transport.
    ///
    /// Only the drain calls this. A refused poll learned nothing about the queue,
    /// so it is neither a consumed batch nor a quiet period, and the post-side
    /// window is already sealed by the time one can arrive there.
    fn note_unreachable(&mut self) {
        self.unreachable += 1;
    }

    /// Seal the boundary, or refuse to carry the post without it.
    ///
    /// The post may go out only on evidence that the drain reached the poster's
    /// queue and saw what the region had queued there. Without it the first
    /// batch read after the post can be the login's own — the run the review
    /// drove, where every pre-activation poll was refused at the transport and
    /// the queue held a login event the whole time — and the window would credit
    /// it as the activate's. Sealing is once: a second call finds it sealed and
    /// succeeds without measuring again, so a post-side refusal cannot undo it.
    fn require_boundary(&mut self) -> Result<(), String> {
        if self.sealed {
            return Ok(());
        }
        let proved = match self.region {
            // The C# region queues the poster's rows when the presence becomes
            // root, so a drain that reached the queue read them. A batch
            // carrying something else proves only that the queue answered, and
            // no batch at all proves nothing.
            Region::Pin => self.login_membership,
            // The Ferroan region queues nothing at login, so the evidence is
            // that the queue was reached: a batch or a `NoEvents` the region
            // answered, or a drain whose every poll was still parked when the
            // wait expired and that refused nothing, the quiet period. A poll
            // refused at the transport says nothing about the queue, so a drain
            // that answered only refusals has none and refuses. One answer is
            // enough however many refusals came beside it, and a refusal after
            // the answer proves nothing against it.
            Region::Ferroan => self.answered >= 1 || self.unreachable == 0,
        };
        if !proved {
            return Err(self.unproved_word());
        }
        self.sealed = true;
        Ok(())
    }

    /// Why the boundary carries no evidence, for the run's refusal.
    fn unproved_word(&self) -> String {
        match self.region {
            Region::Pin => format!(
                "the pre-activation drain proved nothing about the poster's event queue: {} batch(es) answered, {} poll(s) refused at the transport, and the login's membership for {} {}",
                self.consumed,
                self.unreachable,
                self.group,
                seen_word(self.login_membership),
            ),
            Region::Ferroan => format!(
                "the pre-activation drain never reached the poster's event queue: {} poll(s) were refused at the transport and not one was answered, so the quiet period is not evidence that this region queued nothing at login",
                self.unreachable,
            ),
        }
    }

    /// Whether the post-side membership event has arrived.
    fn satisfied(&self) -> bool {
        self.rows != 0
    }

    /// The ack the next poll asks from.
    fn ack(&self) -> Option<i32> {
        self.ack
    }

    /// How many batches the boundary consumed.
    fn consumed(&self) -> usize {
        self.consumed
    }

    /// The rows the activate's own event carried.
    fn rows(&self) -> usize {
        self.rows
    }

    /// The boundary, for the run's result line: whose queue it was drawn on,
    /// what ended the drain, what was consumed on the way, and how many polls
    /// were refused. The refusal count matters on the quiet period's answer,
    /// which is the Ferroan region's evidence when nothing was answered: it
    /// would mean nothing at all if every poll had been refused rather than
    /// held, and that drain does not reach this line.
    fn boundary_word(&self) -> String {
        let region = match self.region {
            Region::Pin => "the C# region's",
            Region::Ferroan => "the Ferroan region's",
        };
        match self.boundary {
            Some(id) => format!(
                "{region} queue: {} batch(es) consumed without credit before the post, the last at id {id}",
                self.consumed
            ),
            None => format!(
                "{region} queue: no batch answered within the {}-second drain, so the poll was parked and the post's own event is the first on it, {} poll(s) refused at the transport",
                BOUNDARY_WAIT.as_secs(),
                self.unreachable,
            ),
        }
    }
}

/// Consume the poster's queued rows before the post goes out, so the boundary
/// the window credits is a batch read after it.
///
/// The drain runs for [`BOUNDARY_WAIT`] and consumes every batch that answers,
/// rather than stopping at the first. One batch answering says the queue was not
/// empty when the poll arrived, not that the region has finished queueing: the
/// rootification that draws the login's rows is the one the arrival is still
/// finishing, and the pin sends it then and not later on purpose
/// (`GroupsModule.cs` 245-248, the Mantis 7920 and 7915 note behind it). The
/// (386) handler at 310-322 calls the same method for an agent asking for its
/// own data, which this bot never does, so that path is dormant here and the
/// quiet period is what bounds the drain rather than any one batch. Both
/// circuits are stepped throughout, so the packets the arrival left in either
/// inbox are read and refused while the window can still act on them, and the
/// last thing before the post is a step that has drained both — a login (387)
/// still sitting in the poster's inbox cannot be read as the post's.
///
/// It is not a drain to emptiness. `EventQueueGetModule.GetEvents` (439-530)
/// dequeues whatever the queue holds, and an empty queue is held for
/// `VIEWERKEEPALIVE` (57), 58 seconds, before its 502 — so polling to emptiness
/// costs a minute per side. A region that queued nothing leaves the poll parked,
/// [`AbortPoll`]'s own drop aborts it at the deadline, and the boundary is the
/// quiet period.
///
/// A poll the region refused at the transport is counted and not consumed: it
/// learned nothing about the queue, so it is neither a batch nor a quiet period,
/// and a drain made only of them has nothing to seal. The drain therefore does
/// not return `Ok` at its deadline on the strength of the deadline alone: its
/// last act is [`QueueWindow::require_boundary`], so a drain that reached nothing
/// returns the refusal and [`drive`] sends no activate. That is the review's own
/// case — "returns success at its deadline even if it never reached the queue" —
/// closed in the function it named rather than in the caller.
async fn drain(
    http: &reqwest::Client,
    queue: &str,
    actor: &mut ObserverSession,
    observer: &mut ObserverSession,
    window: &mut QueueWindow,
) -> Result<(), String> {
    let deadline = Instant::now() + BOUNDARY_WAIT;
    let mut poll = AbortPoll::default();
    poll.spawn(http, queue, window.ack());
    loop {
        actor.step().await?;
        observer.step().await?;
        if poll.is_finished() {
            let batch = match poll.take() {
                Some(task) => task
                    .await
                    .map_err(|_| "the event poll task failed".to_string())?,
                None => return Err("the event poll task vanished".to_string()),
            };
            match batch {
                // Consumed without credit, whether or not it carried a
                // membership event. Answered, so the queue was reached.
                Ok(batch) => {
                    window.note_answered();
                    window.observe(Phase::Pre, &batch)?
                }
                // The region answered `NoEvents`: it held the poll and had
                // nothing, so the queue was reached. The ack has not moved, so
                // the next poll asks from where this one left off.
                Err(EqPollError::Retry) => window.note_answered(),
                // The region never answered. Counted, not consumed: the queue
                // may still hold the login's event, and a drain of nothing but
                // these has no evidence to seal on.
                Err(EqPollError::Unreachable) => window.note_unreachable(),
                Err(EqPollError::Stop) => {
                    return Err("the poster's event queue closed before the boundary".into());
                }
                Err(EqPollError::Fatal(detail)) => return Err(detail),
            }
            // A fresh poll, from the ack this batch moved when there was one,
            // so the drain goes on over whatever the region queues next.
            poll.spawn(http, queue, window.ack());
        }
        if Instant::now() >= deadline {
            break;
        }
    }
    // The seal is the drain's own last act, so its `Ok` means the boundary
    // proved something and not merely that the wait expired.
    window.require_boundary()
}

/// Wait for the watcher to know the poster, draw the queue boundary, post the
/// activate, then wait for the three things the clause names: the poster's own
/// (387), the membership rows the post itself queued — the path the module
/// header records an open queue taking in place of the (389) — and the
/// watcher's full avatar update carrying the new title line. Both circuits are
/// driven throughout and the poster's queue is polled beside them, and the
/// poster's (387) and its event are refused the moment they disagree with the
/// seed.
///
/// The activate is sent only after the drain's boundary is sealed, on
/// [`Region`]'s own evidence: a post sent from a drain that never reached the
/// queue would leave the login's event in it for the first post-side poll to
/// read and the window to credit as the activate's.
async fn drive(
    http: &reqwest::Client,
    actor: &mut ObserverSession,
    observer: &mut ObserverSession,
    region: Region,
) -> Result<QueueWindow, String> {
    // The departure check needs the watcher's local id for the poster, which
    // the arrival's full update carries. The arrival updates carry no title,
    // so they cannot be mistaken for the change.
    let deadline = Instant::now() + STEP_WAIT;
    while observer.seen.local_id.is_none() {
        actor.step().await?;
        observer.step().await?;
        if Instant::now() >= deadline {
            return Err("the watcher never saw the poster's full update".into());
        }
    }
    let agent = actor.session.agent();
    let actor_id = agent.agent_id;
    // The rows leave on the poster's own queue, and the login fetched the
    // capability at `session.rs` 278 without consuming the rows queued behind
    // it. The URL is read before the post so the drain can draw the boundary.
    let queue = actor
        .session
        .caps()
        .get("EventQueueGet")
        .cloned()
        .ok_or("the login supplied no EventQueueGet")?;
    let mut window = QueueWindow::new(actor_id, GROUP_ID, GROUP_NAME, region);
    drain(http, &queue, actor, observer, &mut window).await?;
    // [`drain`] seals as its last act, and this says the same thing again at the
    // point of the send: nothing goes out on a boundary that proved nothing. The
    // second call is the no-op it already is, so the guarantee stays visible
    // where the packet is built rather than only inside the drain.
    window.require_boundary()?;
    let message = ActivateGroup {
        agent_data: activate_group::AgentData {
            agent_id: actor_id,
            session_id: agent.session_id,
            group_id: GROUP_ID,
        },
    };
    actor
        .session
        .send(&message, true)
        .await
        .map_err(|error| error.to_string())?;
    // The post is answered while a poll is already in flight: the queue holds
    // an empty poll and wakes it when an event lands, so this one answers as
    // soon as the rows are queued rather than starting a second 58-second hold
    // after them.
    let mut poll = AbortPoll::default();
    poll.spawn(http, &queue, window.ack());
    let mut activated = false;
    let mut title_seen = false;
    let deadline = Instant::now() + STEP_WAIT;
    while !(activated && window.satisfied() && title_seen) {
        actor
            .session
            .drive(STEP)
            .await
            .map_err(|error| error.to_string())?;
        observer
            .session
            .drive(STEP)
            .await
            .map_err(|error| error.to_string())?;
        while let Some(packet) = actor.session.poll_inbox() {
            if packet.id == AgentDataUpdate::ID && !activated {
                let update = packet
                    .decode::<AgentDataUpdate>()
                    .map_err(|error| error.to_string())?;
                if update.agent_data.agent_id == actor_id {
                    // The first 387 on this circuit is the one the post draws:
                    // the choice read back, the membership's title and name,
                    // and the account's own names beside them. The drain read
                    // the login's, so this one cannot be it.
                    let title = ferroan_protocol::field_str(&update.agent_data.group_title);
                    let name = ferroan_protocol::field_str(&update.agent_data.group_name);
                    if update.agent_data.active_group_id != GROUP_ID
                        || title != TITLE
                        || name != GROUP_NAME
                    {
                        return Err(format!(
                            "the 387 carried active group {}, title {title:?} and name {name:?}, not {GROUP_ID}, {TITLE:?} and {GROUP_NAME:?}",
                            update.agent_data.active_group_id
                        ));
                    }
                    activated = true;
                }
            }
        }
        while let Some(packet) = observer.session.poll_inbox() {
            if packet.id == ObjectUpdate::ID && !title_seen {
                let update = packet
                    .decode::<ObjectUpdate>()
                    .map_err(|error| error.to_string())?;
                for object in &update.object_data {
                    // The avatar block the broadcast sends: the same shape
                    // `require_avatar` reads at login — pcode 47, the flesh
                    // material, the poster's full id, the 76-byte block —
                    // with the seed's title on its `name_value` line. An
                    // update carrying any other title is not the change and
                    // is passed over.
                    if object.p_code == world::PCODE_AVATAR
                        && object.material == 4
                        && object.full_id == actor_id
                        && object.object_data.len() == 76
                        && title_of(&object.name_value) == Some(TITLE)
                    {
                        title_seen = true;
                    }
                }
            }
        }
        // The poster's queue is where the rows leave, so a finished poll is
        // read here and a fresh one started while the window still has time
        // for it. The poll task is aborted on every way out of the window,
        // including a refusal, by `AbortPoll`'s own drop.
        if poll.is_finished() {
            let batch = match poll.take() {
                Some(task) => task
                    .await
                    .map_err(|_| "the event poll task failed".to_string())?,
                None => return Err("the event poll task vanished".to_string()),
            };
            match batch {
                Ok(batch) => window.observe(Phase::Post, &batch)?,
                // The queue had nothing yet, the poll was held and dropped, or
                // the region refused it. The boundary is sealed by now, so none
                // of the three changes what is a witness; the ack has not moved,
                // so the next poll asks from where this one left off.
                Err(EqPollError::Retry | EqPollError::Unreachable) => {}
                Err(EqPollError::Stop) => {
                    return Err("the poster's event queue closed before the membership rows".into());
                }
                Err(EqPollError::Fatal(detail)) => return Err(detail),
            }
            if !window.satisfied() && Instant::now() < deadline {
                poll.spawn(http, &queue, window.ack());
            }
        }
        // The minimap is not this scenario's witness, and the departure check
        // resets it; the queues are drained so neither fills while the window
        // runs.
        let _ = actor.session.take_coarse();
        let _ = observer.session.take_coarse();
        if Instant::now() >= deadline {
            return Err(format!(
                "the activate window closed: 387 {}, the membership event {} ({} batch(es) consumed at the boundary, {} row(s) credited after the post), the watcher's title line {}",
                seen_word(activated),
                seen_word(window.satisfied()),
                window.consumed(),
                window.rows(),
                seen_word(title_seen),
            ));
        }
    }
    Ok(window)
}

/// What one queued [`MEMBERSHIP_EVENT`] event carries, read the way
/// `fixtures/group-events/events.txt` records the pin's handler writing it: the
/// agent whose rows they are, the count of its `GroupData` block, and the name
/// of the row for `group`, which is `None` when the block holds no row for it.
///
/// `GroupData` is an array of maps, each carrying `GroupID`, read as a UUID,
/// and `GroupName`, read as text. `GroupPowers` is eight big-endian bytes under
/// `<binary>` here where the (389) writes an integer, so nothing compares it,
/// and `NewGroupData`'s per-row `ListInProfile` flag has no counterpart in the
/// packet at all. A body that is not that shape is a refusal and not an empty
/// answer, because empty reads as "the rows never came" and would hide a body
/// the pin's handler does not write.
fn membership_event(body: &Llsd, group: Uuid) -> Result<(Uuid, usize, Option<String>), String> {
    let Llsd::Array(agents) = body.get("AgentData") else {
        return Err("the membership event carried no AgentData array".to_string());
    };
    let Some(agent) = agents.first() else {
        return Err("the membership event's AgentData array was empty".to_string());
    };
    if !agent.is_map() {
        return Err("the membership event's AgentData row is not a map".to_string());
    }
    let agent = agent.get("AgentID").as_uuid();
    let Llsd::Array(rows) = body.get("GroupData") else {
        return Err("the membership event carried no GroupData array".to_string());
    };
    let mut name = None;
    for row in rows {
        if !row.is_map() {
            return Err("a membership event GroupData row is not a map".to_string());
        }
        if row.get("GroupID").as_uuid() == group {
            name = Some(row.get("GroupName").to_string_value());
        }
    }
    Ok((agent, rows.len(), name))
}

/// One word of the window's refusal: what arrived and what did not.
fn seen_word(seen: bool) -> &'static str {
    if seen { "seen" } else { "missing" }
}

/// The title line of an avatar block's `name_value`: the third of the three
/// lines the pin writes (`LLClientView.cs` 7488-7494, and the same three in
/// `crates/ferroan-client/src/appearance.rs`), read up to the block's
/// NUL terminator the way `name_has` reads it. `None` when the block carries
/// no Title line; the hidden-title shape reads as the empty string, which
/// never equals [`TITLE`].
fn title_of(name_value: &[u8]) -> Option<&str> {
    let end = name_value
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(name_value.len());
    let text = std::str::from_utf8(&name_value[..end]).ok()?;
    text.lines()
        .find_map(|line| line.strip_prefix(TITLE_LINE_PREFIX))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::caps::EqMessage;

    /// The seed every run's groups store carries. `Seed::install` applies it
    /// to the C# region's own `groups.db`, and `seed_memberships` applies the
    /// same script to the store Robust serves the Ferroan region, so both
    /// sides of the split read this one group.
    const SEED: &str = include_str!("../../../../fixtures/parcel-overlay/membership.sql");

    /// The constants are the seed's own, so a rename in the fixture surfaces
    /// here rather than as a live refusal. The posting bot must be the seeded
    /// member: the founder is the one PrincipalID the membership and the
    /// role-membership rows name, and the harness's chat account is that id.
    #[test]
    fn the_constants_match_the_seed() {
        assert!(SEED.contains(&GROUP_ID.to_string()));
        assert!(SEED.contains(GROUP_NAME));
        assert!(SEED.contains("'Everyone','Member'"));
        assert!(SEED.contains(
            "SELECT GroupID,FounderID,InsigniaID FROM os_groups_groups WHERE Name='Test parcel group'"
        ));
        // The poster is the seed's one member, and the window's events are
        // checked against this id.
        assert!(SEED.contains(&POSTER.to_string()));
    }

    /// The recording `fixtures/group-events/events.txt` carries: each case's
    /// name and the bytes `tools/group-event-oracle` recorded from the assembly
    /// the pin references. The file's own header is checked, so a fixture from
    /// another assembly fails here rather than inside a lookup.
    fn recording() -> Vec<(String, Vec<u8>)> {
        let text = include_str!("../../../../fixtures/group-events/events.txt");
        assert!(
            text.starts_with("env structured-data=1.2.0.0\n"),
            "the recording is not the assembly the pin references"
        );
        text.lines()
            .filter_map(|line| line.strip_prefix("case "))
            .map(|rest| {
                let (name, fields) = rest
                    .split_once(" in=")
                    .expect("a case line without an input field");
                let (_, out) = fields
                    .split_once(" out=")
                    .unwrap_or_else(|| panic!("case {name} without an output field"));
                assert_ne!(out, "-", "case {name} recorded no event to read");
                (name.to_owned(), unhex(name, out))
            })
            .collect()
    }

    fn unhex(name: &str, hex: &str) -> Vec<u8> {
        let bytes = hex.as_bytes();
        assert!(
            bytes.len().is_multiple_of(2),
            "case {name}'s output hex is odd in length"
        );
        bytes
            .chunks(2)
            .map(|pair| {
                let text = std::str::from_utf8(pair).expect("a case's output hex is not ascii");
                u8::from_str_radix(text, 16).expect("a case's output hex is not hexadecimal")
            })
            .collect()
    }

    /// What each recorded case answers, read off the file's own `in=` and `out=`
    /// fields and not off [`membership_event`]: the agent it was recorded for,
    /// the count its `GroupData` block carries, and the lookups a reader must
    /// make of it.
    ///
    /// The lookups are what tell a wrong reader from a right one. `seeded-rows`
    /// carries two rows under two ids, so a reader answering the first row's
    /// name for any group answers "East" for 0xb and fails; `markup-name`
    /// carries the five escapes the serializer writes, so a reader taking the
    /// raw bytes fails; `empty-name` carries the `<string />` the pin writes for
    /// an empty name; and `no-rows` carries neither block filled, so a reader
    /// inventing a row fails. The seed's own group is looked up in all five and
    /// none of them carries it, so a reader answering a row for a group the
    /// event does not hold fails too, and the agent is compared beside the count
    /// because the window refuses an event that is not the poster's.
    #[test]
    fn the_rows_are_read_from_the_recorded_event() {
        // One group id and the name a reader must answer for it, `None` where
        // the recording carries no row under that id.
        type Lookup<'a> = (u128, Option<&'a str>);
        // One recorded case: its name in the recording, the agent its
        // `AgentData` row names, the count its `GroupData` block carries, and
        // the lookups a reader must answer for it.
        type Case<'a> = (&'a str, u128, usize, &'a [Lookup<'a>]);
        let expected: &[Case<'_>] = &[
            ("no-rows", 3, 0, &[]),
            (
                "seeded-rows",
                1,
                2,
                &[(0x0A, Some("East")), (0x0B, Some("West")), (3, None)],
            ),
            ("wide-powers", 1, 1, &[(0x0A, Some("Test Group"))]),
            ("markup-name", 1, 1, &[(0x0B, Some("A & B <c> \"d\" 'e'"))]),
            ("empty-name", 1, 1, &[(0x0B, Some(""))]),
        ];
        let recorded = recording();
        assert_eq!(
            recorded
                .iter()
                .map(|(name, _)| name.as_str())
                .collect::<Vec<_>>(),
            expected.iter().map(|(name, ..)| *name).collect::<Vec<_>>(),
            "the recording and this test's cases are not the same list"
        );
        for (case, agent, count, lookups) in expected {
            let entry = recorded
                .iter()
                .find(|(name, _)| *name == *case)
                .unwrap_or_else(|| panic!("the recording carries no case {case}"));
            let element = ferroan_llsd::from_xml(&entry.1)
                .unwrap_or_else(|error| panic!("case {case} does not parse: {error}"));
            // The recording carries the whole element the queue stores, its
            // `message` beside its `body`. The window compares the message and
            // reads the body, which is what `parse_event_queue` hands it, so
            // both are checked here rather than assumed.
            assert_eq!(
                element.get("message").to_string_value(),
                MEMBERSHIP_EVENT,
                "case {case} is not the event the window waits for"
            );
            let body = element.get("body");
            let read = |group: Uuid| {
                membership_event(body, group).unwrap_or_else(|error| panic!("case {case}: {error}"))
            };
            let (owner, rows, seeded) = read(GROUP_ID);
            assert_eq!(owner, Uuid::from_u128(*agent), "{case}'s agent");
            assert_eq!(rows, *count, "{case}'s row count");
            assert!(
                seeded.is_none(),
                "case {case} answered a row for the seed's group {GROUP_ID}"
            );
            for &(group, wanted) in *lookups {
                let answered = read(Uuid::from_u128(group)).2;
                assert_eq!(
                    answered.as_deref(),
                    wanted,
                    "case {case}'s row for group {group:x}"
                );
            }
        }
    }

    /// The poster: the seed's one member, and the harness account the row posts
    /// as. `the_constants_match_the_seed` ties this id to the fixture.
    const POSTER: Uuid = Uuid::from_u128(0x8c4e1a70_2b59_4d6f_9e13_5a7c0d8b2f44);

    /// One `AgentGroupDataUpdate` event the way the pin's handler enqueues it,
    /// built from the element `fixtures/group-events/events.txt` records: the
    /// `message` beside the `body`, the body's one `AgentData` row naming the
    /// agent the rows belong to, one `GroupData` map per membership carrying
    /// the `GroupPowers`, `AcceptNotices`, `GroupInsigniaID`, `Contribution`
    /// and `GroupName` the handler writes, and one `NewGroupData` map per row.
    /// Every recorded case belongs to another agent and to groups the seed does
    /// not carry, so the window's own rule needs an event that is the poster's;
    /// its shape is the recording's.
    fn poster_batch(id: i32, agent: Uuid, rows: &[(Uuid, &str)]) -> EqBatch {
        let mut xml = format!(
            "<map><key>message</key><string>{MEMBERSHIP_EVENT}</string><key>body</key>\
             <map><key>AgentData</key><array><map><key>AgentID</key><uuid>{agent}</uuid></map></array>\
             <key>GroupData</key><array>"
        );
        for (group, name) in rows {
            xml.push_str(&format!(
                "<map><key>GroupID</key><uuid>{group}</uuid><key>GroupPowers</key>\
                 <binary>AAAAAAAAAAA=</binary><key>AcceptNotices</key><boolean>1</boolean>\
                 <key>GroupInsigniaID</key><uuid /><key>Contribution</key><integer />\
                 <key>GroupName</key><string>{name}</string></map>"
            ));
        }
        xml.push_str("</array><key>NewGroupData</key><array>");
        for _ in rows {
            xml.push_str("<map><key>ListInProfile</key><boolean>1</boolean></map>");
        }
        xml.push_str("</array></map></map>");
        let element = ferroan_llsd::from_xml(xml.as_bytes())
            .unwrap_or_else(|error| panic!("the poster's event does not parse: {error}"));
        assert_eq!(
            element.get("message").to_string_value(),
            MEMBERSHIP_EVENT,
            "the built event is not the one the window waits for"
        );
        EqBatch {
            id,
            events: vec![EqMessage {
                message: element.get("message").to_string_value(),
                body: element.get("body").clone(),
            }],
        }
    }

    /// The rows the seed gives the poster: its one group, beside a second group
    /// so the credited count is the block's row count and not an index.
    fn poster_rows() -> Vec<(Uuid, &'static str)> {
        vec![(GROUP_ID, GROUP_NAME), (Uuid::from_u128(0xA), "East")]
    }

    /// The review's case, at the rule's own level: the login's event is in the
    /// queue and the activate's is withheld. The boundary consumes the login's
    /// and credits nothing, so the window stays open with the 387 and the
    /// watcher's title line already seen, and a batch read after the post is
    /// what closes it. A window that credited the first matching event it read
    /// passed here on the login's alone.
    #[test]
    fn the_boundary_consumes_the_login_event_and_only_a_later_one_credits() {
        let mut window = QueueWindow::new(POSTER, GROUP_ID, GROUP_NAME, Region::Pin);
        let login = poster_batch(7, POSTER, &poster_rows());
        window
            .observe(Phase::Pre, &login)
            .expect("the login's event is the poster's");
        // The drain reached the queue and read the login's rows, so the boundary
        // seals and the post may go out.
        window
            .require_boundary()
            .expect("the login's membership was consumed before the post");
        assert!(
            !window.satisfied(),
            "the login's membership event was credited as the activate's"
        );
        assert_eq!(window.rows(), 0, "the login's rows were credited");
        assert_eq!(window.consumed(), 1, "the boundary consumed no batch");
        assert_eq!(
            window.boundary,
            Some(7),
            "the boundary is not the batch's id"
        );
        assert_eq!(window.ack(), Some(7), "the next poll would read it again");
        // The activate answered with its 387 and the watcher saw the title
        // line, but withheld its own event: nothing on the queue is a witness.
        let silent = EqBatch {
            id: 8,
            events: vec![],
        };
        window
            .observe(Phase::Post, &silent)
            .expect("a batch with no event is not a refusal");
        assert!(
            !window.satisfied(),
            "a batch carrying no membership event satisfied the window"
        );
        assert_eq!(window.rows(), 0, "the silent batch credited rows");
        // The activate's own event, read after the post.
        let activate = poster_batch(9, POSTER, &poster_rows());
        window
            .observe(Phase::Post, &activate)
            .expect("the activate's event is the poster's");
        assert!(
            window.satisfied(),
            "the activate's own event did not close the window"
        );
        assert_eq!(
            window.rows(),
            2,
            "the credited count is not the block's row count"
        );
        // A second post-side event is the same rows again and is passed over,
        // so the count stays the activate's own.
        let repeat = poster_batch(10, POSTER, &[(GROUP_ID, GROUP_NAME)]);
        window
            .observe(Phase::Post, &repeat)
            .expect("a repeat event is the poster's");
        assert_eq!(
            window.rows(),
            2,
            "a repeat event overwrote the credited count"
        );
    }

    /// The boundary is the batch's id and not the event's: a batch the drain
    /// read that carried no membership event still ends the login's turn, and a
    /// window the drain never answered leaves the boundary at the quiet period,
    /// which is the Ferroan region's answer — it queues the rows on the (368)
    /// alone.
    ///
    /// The two halves are the two seals. A quiet period on the Ferroan region
    /// seals, because nothing was queued at login and a poll the region held and
    /// never woke says the queue was empty; an answered batch on the C# region
    /// that carried no membership event does not seal, because that region
    /// queues the poster's rows at the login and a batch without them means the
    /// drain read something else or read nothing the rows were in.
    #[test]
    fn the_boundary_is_the_batch_and_the_quiet_period_has_none() {
        let mut quiet = QueueWindow::new(POSTER, GROUP_ID, GROUP_NAME, Region::Ferroan);
        assert_eq!(quiet.boundary, None, "an unanswered queue has a boundary");
        assert_eq!(quiet.ack(), None, "the first poll would carry an ack");
        assert!(!quiet.satisfied(), "an unanswered queue is satisfied");
        let word = quiet.boundary_word();
        assert!(
            word.contains("parked"),
            "the quiet period's word does not say the poll was parked: {word}"
        );
        assert!(
            word.contains("Ferroan"),
            "the quiet period's word does not say whose queue it was: {word}"
        );
        quiet
            .require_boundary()
            .expect("the Ferroan quiet period is the boundary's evidence");
        assert!(quiet.sealed, "the quiet period did not seal");

        let mut window = QueueWindow::new(POSTER, GROUP_ID, GROUP_NAME, Region::Pin);
        let unrelated = EqBatch {
            id: 3,
            events: vec![EqMessage {
                message: "AgentLinkMessage".to_owned(),
                body: ferroan_llsd::from_xml(b"<string>hello</string>").expect("the filler parses"),
            }],
        };
        window
            .observe(Phase::Pre, &unrelated)
            .expect("an unrelated event is not a refusal");
        assert_eq!(
            window.boundary,
            Some(3),
            "the batch did not set the boundary"
        );
        assert_eq!(window.consumed(), 1, "the unrelated batch was not consumed");
        assert_eq!(window.ack(), Some(3), "the next poll would read it again");
        assert!(
            !window.satisfied(),
            "an unrelated event satisfied the window"
        );
        let refused = window
            .require_boundary()
            .expect_err("an answered batch with no membership event sealed");
        assert!(
            refused.contains("batch(es) answered") && refused.contains("missing"),
            "the refusal does not name what the drain proved: {refused}"
        );
        assert!(!window.sealed, "a refused boundary sealed anyway");
    }

    /// An event that is not the poster's, that carries no row for the group, or
    /// whose row carries another name disagrees with the seed and stops the run.
    /// It is a refusal on either side of the post, so an event the boundary
    /// consumed cannot hide a divergence behind the drain.
    #[test]
    fn an_event_that_disagrees_with_the_seed_is_a_refusal() {
        let mine = poster_rows();
        let other_agent = vec![(Uuid::from_u128(1), "East")];
        let cases = [
            (
                "another agent's rows, before the post",
                poster_batch(1, Uuid::from_u128(1), &mine),
                Phase::Pre,
            ),
            (
                "another agent's rows, after the post",
                poster_batch(2, Uuid::from_u128(1), &mine),
                Phase::Post,
            ),
            (
                "no row for the group",
                poster_batch(3, POSTER, &other_agent),
                Phase::Post,
            ),
            (
                "another name for the group",
                poster_batch(4, POSTER, &[(GROUP_ID, "East")]),
                Phase::Post,
            ),
            ("no rows at all", poster_batch(5, POSTER, &[]), Phase::Pre),
        ];
        for (what, batch, phase) in cases {
            let mut window = QueueWindow::new(POSTER, GROUP_ID, GROUP_NAME, Region::Pin);
            let refused = window
                .observe(phase, &batch)
                .expect_err(&format!("{what} was not refused"));
            assert!(
                !refused.is_empty(),
                "{what} was refused with no reason: {refused:?}"
            );
            assert!(
                !refused.contains("unsealed"),
                "{what} was refused for the seal and not for the seed: {refused:?}"
            );
            assert!(
                !window.satisfied() && window.rows() == 0,
                "{what} was credited before it was refused"
            );
        }
    }

    /// The review's own reproduction, at the rule's own level. Two loopback
    /// viewer circuits, one login event in the poster's queue before the test
    /// began, its connection closed on every pre-activation poll, and then the
    /// region reachable again after the activation packet with **no** membership
    /// event added.
    ///
    /// The drain reached nothing, so the boundary carries no evidence and the
    /// seal refuses; the post is not sent, and had it been, the batch read after
    /// it would have been the login's own event credited as the activate's. Both
    /// locks are asserted: the seal refuses before the post, and the window
    /// refuses to credit afterwards, so a caller that skipped the seal cannot
    /// pass on the login's event either.
    #[test]
    fn a_drain_that_reached_nothing_neither_seals_nor_credits() {
        let mut window = QueueWindow::new(POSTER, GROUP_ID, GROUP_NAME, Region::Pin);
        // Every poll the drain made was refused at the transport. The queue
        // still holds the login's event; nothing was read from it.
        for _ in 0..50 {
            window.note_unreachable();
        }
        let refused = window
            .require_boundary()
            .expect_err("a drain that reached nothing sealed");
        assert!(
            refused.contains("50 poll(s) refused") && refused.contains("0 batch(es) answered"),
            "the refusal does not name the drain's own counts: {refused}"
        );
        assert!(!window.sealed, "a refused boundary sealed anyway");
        // The region becomes reachable after the post and sends the agent update
        // and the title, with no membership event added: the queue answers with
        // the login's event, which is not the activate's.
        let login = poster_batch(11, POSTER, &poster_rows());
        let credited = window
            .observe(Phase::Post, &login)
            .expect_err("the login's event was credited after the post");
        assert!(
            credited.contains("unsealed"),
            "the refusal is not the seal's: {credited}"
        );
        assert!(
            !window.satisfied() && window.rows() == 0,
            "the unsealed window credited the login's rows"
        );
        // The refusal stands on a second call: nothing about the queue changed
        // between the two, and a seal that succeeded the second time would let a
        // caller retry its way past the check.
        assert!(
            window.require_boundary().is_err(),
            "the seal succeeded on retry"
        );
    }

    /// The Ferroan separate case, four ways. The region queues nothing at login,
    /// so the evidence is that the queue was reached: a drain whose polls were
    /// held and never woke seals on the quiet period and a post-side event
    /// credits; a drain whose polls were every one refused does not seal, because
    /// a refusal is not evidence of an empty queue; and one answer of either kind
    /// carries the seal whatever refusals came beside it, a batch or a `NoEvents`
    /// alike, so a blip mid-drain fails nothing. The fourth case is the one the
    /// first form of the rule got wrong: it read the *batch* count rather than
    /// the answer count, so a drain that had been answered with `NoEvents` and
    /// had one refusal along the way refused too, failing a run whose queue had
    /// plainly been reached.
    #[test]
    fn the_ferroan_quiet_period_seals_and_a_refused_poll_does_not() {
        let mut held = QueueWindow::new(POSTER, GROUP_ID, GROUP_NAME, Region::Ferroan);
        held.require_boundary()
            .expect("the Ferroan quiet period sealed");
        assert!(held.sealed);
        let activate = poster_batch(12, POSTER, &poster_rows());
        held.observe(Phase::Post, &activate)
            .expect("the Ferroan post-side event is the poster's");
        assert!(held.satisfied(), "the Ferroan window never closed");
        assert_eq!(
            held.rows(),
            2,
            "the Ferroan rows were not the block's count"
        );

        let mut refused = QueueWindow::new(POSTER, GROUP_ID, GROUP_NAME, Region::Ferroan);
        refused.note_unreachable();
        let word = refused
            .require_boundary()
            .expect_err("a refused Ferroan poll sealed");
        assert!(
            word.contains("never reached"),
            "the refusal does not say the queue was not reached: {word}"
        );
        assert!(!refused.sealed);

        // One refusal along the way, and a batch answered: the queue was reached
        // after all, so the boundary seals on the batch. `drain` counts the
        // answer and then folds the batch in, and the test does the same.
        let mut mixed = QueueWindow::new(POSTER, GROUP_ID, GROUP_NAME, Region::Ferroan);
        mixed.note_unreachable();
        mixed.note_answered();
        mixed
            .observe(
                Phase::Pre,
                &EqBatch {
                    id: 4,
                    events: vec![],
                },
            )
            .expect("an empty batch is not a refusal");
        mixed
            .require_boundary()
            .expect("an answered batch reached the queue whatever else was refused");

        // The case the batch count missed. The region answered with `NoEvents`
        // and nothing else, after one refusal: no batch was consumed, so a rule
        // reading the batch count refuses, while the queue was answered and the
        // rule reading the answer count seals. The refusal came before the
        // answer, which is the order a reconnecting region produces.
        let mut nothing = QueueWindow::new(POSTER, GROUP_ID, GROUP_NAME, Region::Ferroan);
        nothing.note_unreachable();
        nothing.note_answered();
        assert_eq!(nothing.consumed(), 0, "the drain consumed no batch");
        nothing
            .require_boundary()
            .expect("an answered NoEvents reached the queue whatever else was refused");
        assert!(nothing.sealed);
        // And the order the other way proves the same thing: the answer is what
        // carries the seal, not the refusal's position beside it.
        let mut after = QueueWindow::new(POSTER, GROUP_ID, GROUP_NAME, Region::Ferroan);
        after.note_answered();
        after.note_unreachable();
        after
            .require_boundary()
            .expect("an answer before a refusal still reached the queue");
    }

    /// The title line is read from the block the pin writes: three lines,
    /// NUL-terminated, the title the third line carries. The hidden-title
    /// shape reads as the empty string and a block with no Title line as
    /// nothing, so neither can pass for the seed's title.
    #[test]
    fn the_title_line_is_read_from_the_avatar_block() {
        let block = |title: &str| {
            let mut bytes = format!(
                "FirstName STRING RW SV Chat\nLastName STRING RW SV Bot\nTitle STRING RW SV {title}"
            )
            .into_bytes();
            bytes.push(0);
            bytes
        };
        assert_eq!(title_of(&block("Member")), Some("Member"));
        assert_eq!(title_of(&block("")), Some(""));
        // Bytes after the terminator are not the block's.
        let mut trailing = block("Member");
        trailing.extend_from_slice(b"\nTitle STRING RW SV Other");
        assert_eq!(title_of(&trailing), Some("Member"));
        assert_eq!(title_of(b"FirstName STRING RW SV Chat"), None);
    }
}
