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
//! **The membership rows the window waits for no longer leave on the (389).**
//! `LLClientView.SendAgentGroupDataUpdate` (4216-4247) asks the scene for
//! `IEventQueue` (4221) and hands the rows to
//! `EventQueueGetHandlers.GroupMembershipData` (307-349) while that is not
//! null, building the packet only in its `else` (4228-4246), which the message
//! template marks `UDPDeprecated`. A region whose caps event queue is open
//! delivers them as the queued `AgentGroupDataUpdate` event instead, and that
//! is every region this row's circuit serves, the queue being created at login;
//! where the agent has no queue the pin's own `Enqueue` warns and sends nothing
//! at all (`EventQueueGetModule.cs` 244-255, the `bool` discarded at
//! `EventQueueGetHandlers.cs` 348). The witness the window therefore owes is
//! the event read off the poster's queue through `caps::poll_event_queue`, and
//! that poll is held for `EventQueueGetModule`'s 58 seconds where this window
//! allows `STEP_WAIT`. Replacing it is its own round — the scenario has never
//! run against a grid — and `docs/found/Q758.md` records the change and the
//! debt.

use std::time::{Duration, Instant};

use ferroan_protocol::Msg;
use ferroan_protocol::msgs::{
    ActivateGroup, AgentDataUpdate, AgentGroupDataUpdate, ObjectUpdate, activate_group,
};
use uuid::Uuid;

use super::observer::ObserverSession;
use super::{Harness, STEP, enter_observed_pair, finish_observed_walk, world};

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

/// How long each wait gets: the arrival exchange and the activate's three
/// packets, login settle included.
const STEP_WAIT: Duration = Duration::from_secs(15);

pub(super) async fn run(http: &reqwest::Client, harness: &Harness) -> Result<String, String> {
    let (mut actor, mut observer) =
        enter_observed_pair(http, harness, &harness.chat, &harness.owner).await?;
    let driven = drive(&mut actor, &mut observer).await;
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
        "group-activate: pass (the 387 carried the title {TITLE:?} and the group {GROUP_NAME:?} for {GROUP_ID}, the 389 carried {rows} membership row(s), and the watcher saw the title line \"{TITLE_LINE_PREFIX}{TITLE}\")"
    ))
}

/// Wait for the watcher to know the poster, post the activate, then wait for
/// the three packets the clause names: the poster's own (387), the (389) that
/// carries its membership rows — the packet's path being the one the module
/// header records as no longer the one an open event queue takes — and the
/// watcher's full avatar update carrying the new title line. Both circuits are
/// driven throughout, and the poster's (387) and (389) are refused the moment
/// they disagree with the seed.
async fn drive(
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
            if packet.id == AgentGroupDataUpdate::ID && rows == 0 {
                let memberships = packet
                    .decode::<AgentGroupDataUpdate>()
                    .map_err(|error| error.to_string())?;
                if memberships.agent_data.agent_id == actor_id {
                    // The first 389 is the activate's membership list; the
                    // seeded group's row must be in it, under the seed's name.
                    let row = memberships
                        .group_data
                        .iter()
                        .find(|row| row.group_id == GROUP_ID)
                        .ok_or_else(|| {
                            let listed: Vec<String> = memberships
                                .group_data
                                .iter()
                                .map(|row| row.group_id.to_string())
                                .collect();
                            format!(
                                "the 389 for the poster carried no row for {GROUP_ID}, only {listed:?}"
                            )
                        })?;
                    let name = ferroan_protocol::field_str(&row.group_name);
                    if name != GROUP_NAME {
                        return Err(format!(
                            "the 389's row for {GROUP_ID} carried the name {name:?}, not {GROUP_NAME:?}"
                        ));
                    }
                    rows = memberships.group_data.len();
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
        // The minimap is not this scenario's witness, and the departure check
        // resets it; the queues are drained so neither fills while the window
        // runs.
        let _ = actor.session.take_coarse();
        let _ = observer.session.take_coarse();
        if Instant::now() >= deadline {
            return Err(format!(
                "the activate window closed: 387 {}, 389 {}, the watcher's title line {}",
                seen_word(activated),
                seen_word(rows != 0),
                seen_word(title_seen),
            ));
        }
    }
    Ok(rows)
}

/// One word of the window's refusal: what arrived and what did not.
fn seen_word(seen: bool) -> &'static str {
    if seen { "seen" } else { "missing" }
}

/// The title line of an avatar block's `name_value`: the third of the three
/// lines the pin writes (`LLClientView.cs` 7488-7494, and the same three in
/// `crates/ferroan-client/src/appearance.rs` 269-274), read up to the block's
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
