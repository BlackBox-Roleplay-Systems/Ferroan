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

use std::time::{Duration, Instant};

use ferroan_llsd::Llsd;
use ferroan_protocol::Msg;
use ferroan_protocol::msgs::{ActivateGroup, AgentDataUpdate, ObjectUpdate, activate_group};
use uuid::Uuid;

use super::observer::ObserverSession;
use super::{AbortPoll, Harness, STEP, enter_observed_pair, finish_observed_walk, world};
use crate::caps::EqPollError;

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

pub(super) async fn run(http: &reqwest::Client, harness: &Harness) -> Result<String, String> {
    let (mut actor, mut observer) =
        enter_observed_pair(http, harness, &harness.chat, &harness.owner).await?;
    let driven = drive(http, &mut actor, &mut observer).await;
    let rows = match &driven {
        Ok(rows) => *rows,
        Err(_) => 0,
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
        "group-activate: pass (the 387 carried the title {TITLE:?} and the group {GROUP_NAME:?} for {GROUP_ID}, the poster's queued {MEMBERSHIP_EVENT} event carried {rows} membership row(s), and the watcher saw the title line \"{TITLE_LINE_PREFIX}{TITLE}\")"
    ))
}

/// Wait for the watcher to know the poster, post the activate, then wait for
/// the three things the clause names: the poster's own (387), the membership
/// rows on its event queue — the path the module header records an open queue
/// taking in place of the (389) — and the watcher's full avatar update carrying
/// the new title line. Both circuits are driven throughout and the poster's
/// queue is polled beside them, and the poster's (387) and its event are
/// refused the moment they disagree with the seed.
async fn drive(
    http: &reqwest::Client,
    actor: &mut ObserverSession,
    observer: &mut ObserverSession,
) -> Result<usize, String> {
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
    let message = ActivateGroup {
        agent_data: activate_group::AgentData {
            agent_id: agent.agent_id,
            session_id: agent.session_id,
            group_id: GROUP_ID,
        },
    };
    actor
        .session
        .send(&message, true)
        .await
        .map_err(|error| error.to_string())?;
    let actor_id = agent.agent_id;
    // The rows leave on the poster's own queue, and the post is answered while
    // a poll is already in flight: the queue holds an empty poll and wakes it
    // when an event lands, so this one answers as soon as the rows are queued
    // rather than starting a second 58-second hold after them.
    let queue = actor
        .session
        .caps()
        .get("EventQueueGet")
        .cloned()
        .ok_or("the login supplied no EventQueueGet")?;
    let mut poll = AbortPoll::default();
    let mut ack: Option<i32> = None;
    poll.spawn(http, &queue, ack);
    let mut activated = false;
    let mut rows = 0;
    let mut title_seen = false;
    let deadline = Instant::now() + STEP_WAIT;
    while !(activated && rows != 0 && title_seen) {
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
                    // and the account's own names beside them.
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
                Ok(batch) => {
                    ack = Some(batch.id);
                    for event in &batch.events {
                        if event.message != MEMBERSHIP_EVENT || rows != 0 {
                            continue;
                        }
                        let (owner, count, name) = membership_event(&event.body, GROUP_ID)?;
                        if owner != actor_id {
                            return Err(format!(
                                "the membership event carried the rows of {owner}, not the poster's {actor_id}"
                            ));
                        }
                        let name = name.ok_or_else(|| {
                            format!(
                                "the membership event carried {count} row(s) and none for {GROUP_ID}"
                            )
                        })?;
                        if name != GROUP_NAME {
                            return Err(format!(
                                "the membership event's row for {GROUP_ID} carried the name {name:?}, not {GROUP_NAME:?}"
                            ));
                        }
                        rows = count;
                    }
                }
                // The queue had nothing yet, or the poll was held and dropped.
                // The ack has not moved, so the next poll asks from where this
                // one left off.
                Err(EqPollError::Retry) => {}
                Err(EqPollError::Stop) => {
                    return Err("the poster's event queue closed before the membership rows".into());
                }
                Err(EqPollError::Fatal(detail)) => return Err(detail),
            }
            if rows == 0 && Instant::now() < deadline {
                poll.spawn(http, &queue, ack);
            }
        }
        // The minimap is not this scenario's witness, and the departure check
        // resets it; the queues are drained so neither fills while the window
        // runs.
        let _ = actor.session.take_coarse();
        let _ = observer.session.take_coarse();
        if Instant::now() >= deadline {
            return Err(format!(
                "the activate window closed: 387 {}, the membership event {}, the watcher's title line {}",
                seen_word(activated),
                seen_word(rows != 0),
                seen_word(title_seen),
            ));
        }
    }
    Ok(rows)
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
        assert!(SEED.contains("8c4e1a70-2b59-4d6f-9e13-5a7c0d8b2f44"));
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
