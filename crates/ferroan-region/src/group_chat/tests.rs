// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q753's group chat session tests, in two halves.
//!
//! The gate and the session state machine are tested here, against the
//! committed groups seed, because both turn on a fact the groups service
//! answers and not on a packet. The two event-queue elements' bytes are
//! witnessed against the pin in `crates/ferroan-region/tests/group_chat_session.rs`,
//! which compares the element builders with the bytes `tools/group-chat-oracle`
//! recorded from the pin's own module; an assertion about a key order made by
//! the encoder that writes it would be a round trip, which AGENTS.md 6 refuses,
//! and the one order assertion below is transcribed from the C# calls and says
//! so.
//!
//! The last test closes the gap the first-pass review found in that split: it
//! drives a start through `on_instant_message` over the seeded connector and
//! compares the bytes the agent's queue *stores* with that same recorded
//! fixture. That is not a round trip — the expected bytes are the pin's own
//! record with the rig's three constants replaced, each replacement asserted to
//! find exactly the occurrences the shape says — and it is the only witness of
//! which encoder 672's reply goes through, because every other assertion on the
//! queue in this file reads its length.
//!
//! Every expectation names the line of
//! `Addons/OpenSim.Addons.Groups/GroupsMessagingModule.cs` at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a` that produced it, except where
//! it names `EventQueue/EventQueueGetHandlers.cs`, which is the same partial
//! class and carries the two element builders.

use std::path::PathBuf;

use base64::Engine;
use ferroan_client::{
    CapsRegistry, DIALOG_SESSION_ADD, DIALOG_SESSION_DROP, DIALOG_SESSION_GROUP_START,
    DIALOG_SESSION_SEND, GroupChatPacket,
};
use ferroan_config::Config;
use ferroan_services::groups::{ALL_POWERS, JOIN_CHAT};
use serde_json::Value;
use uuid::Uuid;

use super::{
    Gate, GroupChat, MAX_SESSION_MEMBERS, MAX_SESSIONS, MESSAGING_MODULE, Outcome,
    agent_list_updates, start_reply,
};

use crate::groups::GroupsClient;

/// The listener a seated agent's caps live on. Nothing binds it: the registry
/// holds the queue and the seed path, and this row never serves HTTP.
const BASE: &str = "http://127.0.0.1:9100";

/// A Chat role for East carrying `GroupPowers.JoinChat`, and the member's and
/// the owner's membership of it. The committed seed's East roles carry 8,
/// 33554432 and 0 (`fixtures/group-memberships/seed.sql`), none of which is the
/// bit `MayChat` (261-265) tests, so on the seed alone the member is refused —
/// the owner is not, for the reason
/// `the_groups_owner_holds_every_power_on_the_seed` records. The role is added
/// here and not to the fixture, which other rows
/// read; `the_chat_power_is_the_bit_the_seed_lacks` holds the constant and the
/// literal in this string to each other.
const CHAT_ROLE: &str = "\
INSERT INTO os_groups_roles(GroupID,RoleID,Name,Title,Powers)
VALUES ('00000000-0000-0000-0000-00000000000a','00000000-0000-0000-0000-000000000030','Chat','Chat',65536);
INSERT INTO os_groups_rolemembership(GroupID,RoleID,PrincipalID)
VALUES ('00000000-0000-0000-0000-00000000000a','00000000-0000-0000-0000-000000000030','00000000-0000-0000-0000-000000000001'),
       ('00000000-0000-0000-0000-00000000000a','00000000-0000-0000-0000-000000000030','00000000-0000-0000-0000-000000000002');";

/// The ids `fixtures/group-memberships/seed.sql` stores.
fn east() -> Uuid {
    Uuid::from_u128(0x0a)
}

/// A member of East holding Everyone and Land, and of West holding Everyone.
fn member() -> Uuid {
    Uuid::from_u128(1)
}

/// East's owner, whose only seeded role carries zero powers.
fn owner() -> Uuid {
    Uuid::from_u128(2)
}

/// A principal the seed stores no membership row for.
fn stranger() -> Uuid {
    Uuid::from_u128(3)
}

/// A group id the seed stores no row for.
fn no_such_group() -> Uuid {
    Uuid::from_u128(0x63)
}

fn packet(dialog: u8, from: Uuid, to: Uuid, session: Uuid) -> GroupChatPacket {
    GroupChatPacket {
        dialog,
        from_agent: from,
        to_agent: to,
        session,
    }
}

/// The viewer's `SessionGroupStart` (659-682). The viewer's packet carries the
/// group id in `MessageBlock.ID` and the group name nowhere: the name comes
/// from 666's `GetGroupRecord`.
fn start(by: Uuid, group: Uuid) -> GroupChatPacket {
    packet(DIALOG_SESSION_GROUP_START, by, by, group)
}

/// A `SessionSend` into `group`, addressed to `to`. The viewer's own line
/// carries the session id in `MessageBlock.ID` too (685-724); the fan-out's
/// carries the sender in `fromAgentID` (568-591).
fn send(by: Uuid, to: Uuid, group: Uuid) -> GroupChatPacket {
    packet(DIALOG_SESSION_SEND, by, to, group)
}

/// A drop for `agent` in `group`, as the grid fan-out delivers it (564-566).
fn drop_agent(by: Uuid, group: Uuid) -> GroupChatPacket {
    packet(DIALOG_SESSION_DROP, by, by, group)
}

/// `[Groups]` with the module turned on, plus whatever `keys` adds or overrides.
/// The shipped default leaves `MessagingModule` commented out
/// (`RegionServerDefaults.ini` 2733) and `Enabled = false` (2709), so every test
/// that expects the module to run has to say so, as a region that enabled it
/// would.
///
/// `MessagingEnabled` is deliberately not written here: 100-103 defaults it
/// true, so leaving it out is what turns the module on, and writing it would put
/// a second copy of the key in the section for any caller that overrides it —
/// and `ferroan_config` answers a repeated key with its first, so the override
/// would silently lose.
fn gate(keys: &str) -> Gate {
    let text = format!("[Groups]\nEnabled = true\nMessagingModule = {MESSAGING_MODULE}\n{keys}");
    Gate::from_config(&Config::parse(&text).expect("the gate config parses"))
        .expect("the gate reads")
}

fn fixture(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(path)
}

fn connection(path: &std::path::Path) -> String {
    format!("Data Source={};Version=3", path.display())
}

async fn apply_sql(path: &std::path::Path, sql: &str) {
    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(
            sqlx::sqlite::SqliteConnectOptions::new()
                .filename(path)
                .create_if_missing(false),
        )
        .await
        .expect("the scratch database opens");
    sqlx::raw_sql(sql)
        .execute(&pool)
        .await
        .expect("the seed applies");
    ferroan_db::close_sqlx_pool(&pool).await;
}

/// One agent seated the way a login leaves it: a caps registration, which is
/// what [`CapsRegistry::present`] answers at 571 and what the two elements are
/// queued on. Every seed path is distinct, because a second registration of one
/// path is `CapsError::Occupied`.
fn seated(agents: &[Uuid]) -> CapsRegistry {
    let caps = CapsRegistry::new(BASE).expect("the registry builds");
    for agent in agents {
        caps.register_agent(&format!("/CAPS/{agent}-0000/"), *agent)
            .expect("the agent registers");
    }
    caps
}

/// A region with the local groups connector open over the committed seed, and
/// the module's gate on. `chat_power` adds the Chat role above.
///
/// The recipe is `groups.rs`'s own local-connector tests: a copy of the SQLite
/// groups fixture with the seed applied over it, and a copy of the grid user
/// fixture beside it, because the local service opens both pools
/// (`GroupsServiceBase.cs` 36-37, 84-90).
async fn seeded(chat_power: bool) -> Seeded {
    let dir = ferroan_testkit::TempDir::new("ferroan-q753");
    let groups = dir.path().join("groups.db");
    let user = dir.path().join("griduser.db");
    std::fs::copy(fixture("db/sqlite/os_groups_Store.db"), &groups)
        .expect("the groups fixture copies");
    std::fs::copy(fixture("db/sqlite/GridUserStore.db"), &user)
        .expect("the grid user fixture copies");
    apply_sql(
        &groups,
        include_str!("../../../../fixtures/group-memberships/seed.sql"),
    )
    .await;
    if chat_power {
        apply_sql(&groups, CHAT_ROLE).await;
    }
    let mut config = Config::parse(
        "[Groups]\nEnabled=true\nModule=Groups Module V2\n\
         ServicesConnectorModule=Groups Local Service Connector\n\
         MessagingModule=Groups Messaging Module V2\nMessagingEnabled=true\n",
    )
    .expect("the region config parses");
    config.set(
        "DatabaseService",
        "StorageProvider",
        "OpenSim.Data.SQLite.dll",
    );
    config.set("Groups", "ConnectionString", &connection(&groups));
    config.set("Groups", "Realm", "os_groups");
    config.set("GridUserService", "ConnectionString", &connection(&user));
    let client = GroupsClient::open(&config)
        .await
        .expect("the local groups connector opens");
    assert!(client.registered(), "the local connector did not open");
    Seeded { client, dir }
}

/// The connector and the folder it opened over, so the folder outlives the
/// client. [`Seeded::finish`] ends every test that uses it: docs/TESTING.md
/// asks a test that opens a temporary database to leave no handle behind.
struct Seeded {
    client: GroupsClient,
    dir: ferroan_testkit::TempDir,
}

impl Seeded {
    /// A handle for one module. `GroupsClient` is `Clone` and holds no lock a
    /// second copy contends with.
    fn client(&self) -> GroupsClient {
        self.client.clone()
    }

    async fn finish(self) {
        self.client.close().await;
        self.dir.assert_removed();
    }
}

/// `GroupPowers.JoinChat` is the bit the seed's East roles lack, so the Chat
/// role above is what turns a refusal into a start and not a coincidence of the
/// seed's own powers.
#[test]
fn the_chat_power_is_the_bit_the_seed_lacks() {
    assert_eq!(JOIN_CHAT, 1 << 16);
    // 65536 is the literal in `CHAT_ROLE`.
    assert_eq!(JOIN_CHAT, 65536);
    // The seed's three East roles: Everyone 8, Land 1 << 25, Owners 0.
    let seeded: u64 = 8 | (1 << 25);
    assert_eq!(seeded & JOIN_CHAT, 0, "the seed already carries JoinChat");
    // `DefaultEveryonePowers` (`Addons/OpenSim.Addons.Groups/Service/GroupsService.cs`
    // 44-51) names `JoinChat` as one of its seven bits, so a group the pin
    // created carries it and a member of its Everyone role may chat. East is
    // not such a group, which is why the seed alone answers the refusal.
}

/// 93-98: `Enabled` defaults false and `MessagingModule` defaults "", and
/// either miss leaves the module off. The shipped region is off twice —
/// `Enabled = false` (`RegionServerDefaults.ini` 2709) and `MessagingModule`
/// commented out (2733) — and uncommenting 2733 still leaves it off, because
/// its value is the Flotsam module's name and the V2 module's `Name` (227) is
/// `Groups Messaging Module V2`.
#[tokio::test]
async fn the_module_is_off_on_a_stock_region() {
    let region = seeded(true).await;
    let cases = [
        ("no [Groups] section at all", ""),
        ("the shipped Enabled", "[Groups]\nEnabled = false\n"),
        (
            "Enabled with no MessagingModule",
            "[Groups]\nEnabled = true\n",
        ),
        (
            "MessagingModule with no Enabled",
            "[Groups]\nMessagingModule = Groups Messaging Module V2\n",
        ),
        (
            "2733 uncommented, the Flotsam name",
            "[Groups]\nEnabled = true\nMessagingModule = GroupsMessagingModule\n",
        ),
        (
            "the V2 name with MessagingEnabled false",
            "[Groups]\nEnabled = true\nMessagingModule = Groups Messaging Module V2\nMessagingEnabled = false\n",
        ),
        (
            "the module on",
            "[Groups]\nEnabled = true\nMessagingModule = Groups Messaging Module V2\nMessagingEnabled = true\n",
        ),
    ];
    for (label, text) in cases {
        let parsed = Gate::from_config(&Config::parse(text).expect("the config parses"))
            .expect("the gate reads");
        let want = label == "the module on";
        assert_eq!(parsed.enabled(), want, "{label}");
        let caps = seated(&[member()]);
        let chat = GroupChat::new(parsed, region.client(), caps.clone());
        // `active` is the pin's own two tests: `AddRegion`'s
        // `m_groupMessagingEnabled` (131-132) and `RegionLoaded`'s connector
        // test (154-167). Both answer here, and nothing the viewer sees tells
        // the two apart.
        assert_eq!(chat.active(), want, "{label} made the module active");
        if want {
            assert_eq!(
                chat.on_instant_message(member(), &start(member(), east()))
                    .await,
                Outcome::Started,
                "{label} did not open the session"
            );
            // The member is invited by the start above, so the fan-out's line
            // reaches 583-584 and queues nothing of its own.
            assert_eq!(
                chat.from_group_session(&send(member(), member(), east()))
                    .await,
                Outcome::Ready,
                "{label} did not reach 583-584"
            );
            assert_eq!(
                caps.queued_events(member()).expect("the queue reads").len(),
                2,
                "{label} queued anything but 672 and 679"
            );
        } else {
            assert_eq!(
                chat.on_instant_message(member(), &start(member(), east()))
                    .await,
                Outcome::Off,
                "{label} ran an arm it should not have"
            );
            assert_eq!(
                chat.from_group_session(&send(member(), member(), east()))
                    .await,
                Outcome::Off,
                "{label} ran the fan-out arm it should not have"
            );
            assert!(
                caps.queued_events(member())
                    .expect("the queue reads")
                    .is_empty(),
                "{label} queued an element with the module off"
            );
            assert_eq!(chat.tracked_sessions(), 0, "{label} tracked a group");
        }
    }
    region.finish().await;
}

/// 93-98 reads its keys through the region's boolean reader, so a value that is
/// neither true nor false stops startup instead of answering false. The config
/// is outside input and this row adds no `unwrap` to it.
#[test]
fn a_malformed_gate_key_stops_startup() {
    for key in [
        "Enabled",
        "MessagingEnabled",
        "MessagingDebugEnabled",
        "DebugMessagingEnabled",
    ] {
        // `Enabled` is written last and alone: the section starts from the
        // module-on text only for the other three, because a repeated key
        // answers with its first and the malformed value would never be read.
        let mut text = String::from("[Groups]\nMessagingModule = ");
        text.push_str(MESSAGING_MODULE);
        text.push('\n');
        if key != "Enabled" {
            text.push_str("Enabled = true\n");
        }
        text.push_str(&format!("{key} = maybe\n"));
        match Gate::from_config(&Config::parse(&text).expect("the config parses")) {
            Ok(gate) => panic!("{key} = maybe answered {gate:?}"),
            Err(error) => assert!(
                error.to_string().contains("expected true or false"),
                "{key} = maybe refused with {error}"
            ),
        }
    }
}

/// 100-103: `MessagingEnabled` defaults true, and when it is false the module
/// is off before the debug keys are read, so an on debug flag beside an off
/// module answers false and not true.
#[tokio::test]
async fn messaging_enabled_false_stops_the_module_before_the_debug_keys() {
    let gate = gate("MessagingEnabled = false\nMessagingDebugEnabled = true\n");
    assert!(!gate.enabled());
    assert!(!gate.debug());
    let region = seeded(true).await;
    let caps = seated(&[member()]);
    let chat = GroupChat::new(gate, region.client(), caps.clone());
    assert!(!chat.active());
    assert_eq!(
        chat.on_instant_message(member(), &start(member(), east()))
            .await,
        Outcome::Off
    );
    assert!(
        caps.queued_events(member())
            .expect("the queue reads")
            .is_empty()
    );
    region.finish().await;
}

/// 122: `MessagingDebugEnabled` falls back to `DebugMessagingEnabled`, which
/// falls back to the field's own false. The fallback is the outer call's
/// *argument*, so C# evaluates the inner read first and an outer key that is
/// present wins whatever the inner one says; `a || b` would answer true where
/// the outer key says false.
#[test]
fn the_debug_flag_reads_the_outer_key_when_both_are_present() {
    let cases = [
        ("neither key", "", false),
        ("the outer key on", "MessagingDebugEnabled = true\n", true),
        (
            "the outer key off",
            "MessagingDebugEnabled = false\n",
            false,
        ),
        ("the inner key on", "DebugMessagingEnabled = true\n", true),
        (
            "the inner key off",
            "DebugMessagingEnabled = false\n",
            false,
        ),
        (
            "outer off, inner on: 122's order",
            "MessagingDebugEnabled = false\nDebugMessagingEnabled = true\n",
            false,
        ),
        (
            "outer on, inner off: 122's order",
            "MessagingDebugEnabled = true\nDebugMessagingEnabled = false\n",
            true,
        ),
    ];
    for (label, keys, want) in cases {
        assert_eq!(gate(keys).debug(), want, "{label}");
    }
}

/// 666 and 668, and the absence of an `else`: a viewer who may not open a
/// session is answered with nothing at all. Three refusals, three different
/// tests failing, and no element and no tracking key for any of them.
#[tokio::test]
async fn a_viewer_who_may_not_open_a_session_is_answered_with_nothing() {
    let region = seeded(false).await;
    let caps = seated(&[member(), owner(), stranger()]);
    let chat = GroupChat::new(gate(""), region.client(), caps.clone());
    assert!(
        chat.active(),
        "the module is on and the connector is registered"
    );

    // 666: no group record. The pin's `GetGroupRecord` answers null and the
    // module returns without queueing.
    for (label, who) in [
        ("a stranger", stranger()),
        ("the member", member()),
        ("the owner", owner()),
    ] {
        assert_eq!(
            chat.on_instant_message(who, &start(who, no_such_group()))
                .await,
            Outcome::Refused,
            "{label} opening a group that does not exist"
        );
    }

    // 668's second test, `MayChat` (261-265): East exists, the member holds a
    // membership in it, and neither the member's two roles (8 and 33554432) nor
    // the stranger's absence of one carries `GroupPowers.JoinChat`.
    for (label, who) in [("the member", member()), ("a stranger", stranger())] {
        assert_eq!(
            chat.on_instant_message(who, &start(who, east())).await,
            Outcome::Refused,
            "{label} opening East without the JoinChat power"
        );
    }

    // 705-718, the viewer's `SessionSend`: the same two tests in the same
    // order, and the same silence.
    assert_eq!(
        chat.on_instant_message(member(), &send(member(), owner(), east()))
            .await,
        Outcome::Refused
    );
    assert_eq!(
        chat.on_instant_message(member(), &send(member(), owner(), no_such_group()))
            .await,
        Outcome::Refused
    );

    // 670 and 721 are past both refusals, so no tracking key was created and
    // no element was queued for anyone.
    assert_eq!(
        chat.tracked_sessions(),
        0,
        "a refusal created a tracking key"
    );
    assert!(!chat.invited(member(), east()));
    for who in [member(), owner(), stranger()] {
        assert!(
            caps.queued_events(who).expect("the queue reads").is_empty(),
            "a refused viewer was queued an element"
        );
    }
    region.finish().await;
}

/// Why the owner is not one of the refusals above, and why the seed's Owners
/// role cannot be read as a zero-power role. East's Owners role stores
/// `Powers = 0` (`fixtures/group-memberships/seed.sql`), so the seed read alone
/// says the owner holds nothing — but `membership_of`
/// (`crates/ferroan-services/src/groups/service.rs` 786-792) answers
/// `ALL_POWERS` for whoever holds the group's `OwnerRoleID`, whatever that
/// role's own column says, and `JOIN_CHAT` is one of `ALL_POWERS`'s bits. The
/// rule belongs to the groups row and is not changed here; this records that it
/// reaches 668, so a test that picks "the owner" as its no-power case is
/// asking about the wrong agent.
#[tokio::test]
async fn the_groups_owner_holds_every_power_on_the_seed() {
    assert_eq!(ALL_POWERS & JOIN_CHAT, JOIN_CHAT, "the bit is in the set");
    let region = seeded(false).await;
    let caps = seated(&[owner()]);
    let chat = GroupChat::new(gate(""), region.client(), caps.clone());
    assert_eq!(
        chat.on_instant_message(owner(), &start(owner(), east()))
            .await,
        Outcome::Started,
        "the owner was refused East on the seed alone"
    );
    region.finish().await;
}

/// 670, then 564-566, then 670 again. `AgentInvitedToGroupChatSession`
/// (851-865) removes the agent from the dropped list (856-860) before it adds
/// them to the invited one (862-864), and `AgentDroppedFromGroupChatSession`
/// (839-849) only appends, so a drop leaves the agent invited and a new start
/// un-drops them. Neither write's result is tested (565, 670), so the second
/// start answers the viewer its two elements a second time and not once.
///
/// The drop here is the grid fan-out's and not the viewer's. The viewer's own
/// `SessionDrop` never reaches this module: `LLClientView.cs`
/// `HandlerImprovedInstantMessage` (9126-9149) raises only `OnInstantMessage`
/// at 9148 and never `EventManager.OnIncomingInstantMessage`, V2's
/// `OnInstantMessage` (649-725) has no `SessionDrop` arm, and the module
/// rewrites no `im.dialog`. `docs/found/Q753.md` records it.
#[tokio::test]
async fn a_drop_followed_by_a_new_start_invites_the_agent_again() {
    let region = seeded(true).await;
    let caps = seated(&[member()]);
    let chat = GroupChat::new(gate(""), region.client(), caps.clone());

    // 564-566 for a group nobody was ever invited to: `CreateGroupChatSession
    // Tracking` (867-875) runs only from 854, so the key does not exist and
    // `AgentDroppedFromGroupChatSession` (841) returns. The pin answers the
    // same way — 565 ignores the result — and
    // `hasAgentDroppedGroupChatSession` (831-837) reads the same missing key
    // and answers false.
    assert_eq!(
        chat.from_group_session(&drop_agent(member(), east())).await,
        Outcome::Dropped
    );
    assert!(
        !chat.dropped(member(), east()),
        "an untracked drop recorded"
    );
    assert_eq!(chat.tracked_sessions(), 0);
    assert!(
        caps.queued_events(member())
            .expect("the queue reads")
            .is_empty()
    );

    // 659-682, with the JoinChat power the seed above adds.
    assert_eq!(
        chat.on_instant_message(member(), &start(member(), east()))
            .await,
        Outcome::Started
    );
    assert!(chat.invited(member(), east()), "670 did not invite");
    assert!(!chat.dropped(member(), east()));
    assert_eq!(chat.tracked_sessions(), 1, "867-875 created two keys");
    assert_eq!(
        caps.queued_events(member()).expect("the queue reads").len(),
        2,
        "672 then 679"
    );

    // 564-566 now that the key exists.
    assert_eq!(
        chat.from_group_session(&drop_agent(member(), east())).await,
        Outcome::Dropped
    );
    assert!(chat.dropped(member(), east()), "843-848 did not record");
    assert!(
        chat.invited(member(), east()),
        "839-849 un-invited, which the pin does not do"
    );

    // 670 again: 856-860 removes them from the dropped list, and the viewer is
    // answered twice over because 670 tests nothing.
    assert_eq!(
        chat.on_instant_message(member(), &start(member(), east()))
            .await,
        Outcome::Started
    );
    assert!(!chat.dropped(member(), east()), "856-860 did not remove");
    assert!(chat.invited(member(), east()));
    assert_eq!(
        caps.queued_events(member()).expect("the queue reads").len(),
        4,
        "the second start queued two more elements"
    );
    assert_eq!(chat.tracked_sessions(), 1, "867-875 ran twice");

    // `ResetAgentGroupChatSessions` (815-822) is what `OnNewClient` (436-441)
    // calls on the next login: the agent leaves every list in both dictionaries
    // and every key stays. Not wired to Ferroan's arrival seat — the module doc
    // records why — so it is asserted here as the function and not as a login.
    chat.reset_agent(member());
    assert!(!chat.invited(member(), east()));
    assert!(!chat.dropped(member(), east()));
    assert_eq!(chat.tracked_sessions(), 1, "815-822 leaves every key");
    region.finish().await;
}

/// 568-591, the fan-out's line, in the order its four tests run: 571's
/// presence, 577's drop, 579-582's invite-and-list-update, then 583-584's
/// delivery. The delivery is P5.23g's on every arm, so the last one answers
/// [`Outcome::Ready`] and queues nothing new.
#[tokio::test]
async fn a_group_session_line_reaches_the_recipient_it_was_not_already_in() {
    let region = seeded(true).await;
    let caps = seated(&[member(), owner()]);
    let chat = GroupChat::new(gate(""), region.client(), caps.clone());

    // 571: `GetActiveClient(new UUID(msg.toAgentID))` is null for a recipient
    // with no registration here, and the pin warns and does nothing else.
    assert!(!caps.present(stranger()));
    assert_eq!(
        chat.from_group_session(&send(member(), stranger(), east()))
            .await,
        Outcome::Absent
    );
    assert!(
        caps.queued_events(stranger()).is_err(),
        "an absent recipient was seated"
    );

    // 579-582: present, not dropped, not invited. 582 runs
    // `AddAgentToSession`, whose 603 invites and whose 637-639 queues the list
    // update to `new UUID(msg.toAgentID)` — the recipient, and not the sender.
    assert_eq!(
        chat.from_group_session(&send(member(), owner(), east()))
            .await,
        Outcome::Taken
    );
    assert!(chat.invited(owner(), east()), "582 did not invite");
    assert_eq!(
        caps.queued_events(owner()).expect("the queue reads").len(),
        1,
        "639 queues one element"
    );
    assert!(
        caps.queued_events(member())
            .expect("the queue reads")
            .is_empty(),
        "639 addressed the sender too"
    );

    // 577: the recipient dropped, so the line is neither delivered nor sent
    // back into the session for them.
    assert_eq!(
        chat.from_group_session(&drop_agent(owner(), east())).await,
        Outcome::Dropped
    );
    assert_eq!(
        chat.from_group_session(&send(member(), owner(), east()))
            .await,
        Outcome::Dropped
    );
    assert_eq!(
        caps.queued_events(owner()).expect("the queue reads").len(),
        1,
        "577 queued a second element"
    );

    // 583-584: undropped by 856-860 through a new start, and invited since
    // 582, so the pin hands the line to the client.
    assert_eq!(
        chat.on_instant_message(owner(), &start(owner(), east()))
            .await,
        Outcome::Started
    );
    assert_eq!(
        chat.from_group_session(&send(member(), owner(), east()))
            .await,
        Outcome::Ready
    );
    assert_eq!(
        caps.queued_events(owner()).expect("the queue reads").len(),
        3,
        "583-584 queued an element of its own"
    );
    region.finish().await;
}

/// 561's `SessionAdd` arm, and 685-724 on the viewer's own line. The viewer's
/// line answers [`Outcome::Line`] and queues nothing, because 723's
/// `SendMessageToGroup` is P5.23g's; the fan-out's `SessionAdd` answers
/// [`Outcome::Invited`] and queues nothing either, because 561 is the whole of
/// the arm and 619-635's invitation element is not built here.
#[tokio::test]
async fn an_add_and_a_viewer_line_invite_without_queueing() {
    let region = seeded(true).await;
    let caps = seated(&[member(), owner()]);
    let chat = GroupChat::new(gate(""), region.client(), caps.clone());

    // 560-562.
    assert_eq!(
        chat.from_group_session(&packet(DIALOG_SESSION_ADD, member(), member(), east()))
            .await,
        Outcome::Invited
    );
    assert!(chat.invited(member(), east()));
    assert!(
        caps.queued_events(member())
            .expect("the queue reads")
            .is_empty()
    );

    // 685-724 on the viewer's own line, to a group the viewer may chat in.
    assert_eq!(
        chat.on_instant_message(owner(), &send(owner(), member(), east()))
            .await,
        Outcome::Line
    );
    assert!(chat.invited(owner(), east()), "721 did not invite");
    assert!(
        caps.queued_events(owner())
            .expect("the queue reads")
            .is_empty()
    );

    // 593-595: a dialog neither entry point has an arm for. The pin warns and
    // does nothing, and so does this.
    for dialog in [0u8, 12, 19] {
        assert_eq!(
            chat.from_group_session(&packet(dialog, member(), owner(), east()))
                .await,
            Outcome::Unhandled,
            "dialog {dialog} has an arm it should not have"
        );
        assert_eq!(
            chat.on_instant_message(member(), &packet(dialog, member(), owner(), east()))
                .await,
            Outcome::Unhandled,
            "dialog {dialog} reached OnInstantMessage"
        );
    }
    // 13 and 18 reach `OnInstantMessage`, which V2 has no arm for, so a
    // viewer's drop is not a drop here and no element is queued for it. The
    // fan-out's own 564-566 arm is a different entry point, and P5.23h's.
    for dialog in [DIALOG_SESSION_ADD, DIALOG_SESSION_DROP] {
        assert_eq!(
            chat.on_instant_message(member(), &packet(dialog, member(), owner(), east()))
                .await,
            Outcome::Unhandled,
            "dialog {dialog} reached OnInstantMessage"
        );
        assert!(
            caps.queued_events(member())
                .expect("the queue reads")
                .is_empty(),
            "dialog {dialog} queued an element"
        );
    }
    region.finish().await;
}

/// `region.group-chat-sessions`, which the pin has no bound for: one key per
/// group id, and `ResetAgentGroupChatSessions` (815-822) removes none, so the
/// count only grows for the life of the process.
///
/// The bound is reached through the fan-out's `SessionAdd` arm, which reads no
/// group record and so cannot be refused by 666 first. The refusal is soft and
/// the viewer is still answered: 670 does not test the write, so the start
/// reply and the list update go out, and the consequence is the one
/// `docs/limits/region.group-chat-sessions.md` records — a later `SessionSend`
/// takes 579-582 and re-invites instead of 583-584 handing the line over.
#[tokio::test]
async fn the_session_key_bound_refuses_a_new_group_and_leaves_the_viewer_answered() {
    let region = seeded(true).await;
    let caps = seated(&[member()]);
    let chat = GroupChat::new(gate(""), region.client(), caps.clone());

    // One past the bound, so the 257th key is the one refused.
    for index in 0..=(MAX_SESSIONS as u32) {
        let group = Uuid::from_u128(u128::from(index) + 0x1000);
        assert_eq!(
            chat.from_group_session(&packet(DIALOG_SESSION_ADD, member(), member(), group))
                .await,
            Outcome::Invited,
            "565 answers the same whatever the tracking write did"
        );
    }
    assert_eq!(
        chat.tracked_sessions(),
        MAX_SESSIONS,
        "the key bound did not stop"
    );

    // The refused id is not tracked, so its agent is not invited.
    let over = Uuid::from_u128(u128::from(MAX_SESSIONS as u32) + 0x1000);
    assert!(!chat.invited(member(), over), "the refused key was created");

    // A group that does exist is answered in full past the bound.
    assert_eq!(
        chat.on_instant_message(member(), &start(member(), east()))
            .await,
        Outcome::Started
    );
    assert!(!chat.invited(member(), east()), "670's write was refused");
    assert_eq!(
        caps.queued_events(member()).expect("the queue reads").len(),
        2,
        "672 and 679 went out past the bound"
    );

    // 579's test is false because the write was refused, so 582 runs and queues
    // 639's element instead of 583-584 handing the line over.
    assert_eq!(
        chat.from_group_session(&send(member(), member(), east()))
            .await,
        Outcome::Taken,
        "579-582 did not re-invite"
    );
    assert_eq!(
        caps.queued_events(member()).expect("the queue reads").len(),
        3,
        "582 queued a second element"
    );
    region.finish().await;
}

/// `region.group-chat-members`, which the pin has no bound for: 256 agents per
/// group id in each of the two lists. The consequence is the same shape as the
/// session bound's and is recorded in `docs/limits/region.group-chat-members.md`.
#[tokio::test]
async fn the_member_list_bound_refuses_a_new_agent_and_leaves_the_viewer_answered() {
    let region = seeded(true).await;
    let caps = seated(&[member()]);
    let chat = GroupChat::new(gate(""), region.client(), caps.clone());

    let mut agents = Vec::new();
    for index in 0..(MAX_SESSION_MEMBERS as u32 + 40) {
        let agent = Uuid::from_u128(u128::from(index) + 0x9000);
        agents.push(agent);
        chat.from_group_session(&packet(DIALOG_SESSION_ADD, agent, agent, east()))
            .await;
    }
    let inside = agents
        .iter()
        .copied()
        .filter(|agent| chat.invited(*agent, east()))
        .count();
    assert_eq!(inside, MAX_SESSION_MEMBERS, "the member bound did not stop");
    assert!(
        !chat.invited(agents[MAX_SESSION_MEMBERS], east()),
        "the {}th agent was added",
        MAX_SESSION_MEMBERS + 1
    );
    assert_eq!(chat.tracked_sessions(), 1, "one group, one key");

    // The bound refuses the write and not the answer: 670 does not test it.
    assert_eq!(
        chat.on_instant_message(member(), &start(member(), east()))
            .await,
        Outcome::Started
    );
    assert!(!chat.invited(member(), east()), "670's write was refused");
    assert_eq!(
        caps.queued_events(member()).expect("the queue reads").len(),
        2,
        "672 and 679 went out past the bound"
    );
    region.finish().await;
}

/// The two elements' key order, and the one element of the start reply on
/// which the pin's two encoders part, transcribed from the pin's own builder
/// calls:
/// `GroupsMessagingModule.ChatterBoxSessionStartReplyViaCaps` (729-750) and
/// `EventQueueGetHandlers.ChatterBoxSessionAgentListUpdates` (232-257).
///
/// This is a shape guard and not the witness. The witness is
/// `crates/ferroan-region/tests/group_chat_session.rs`, which compares the same
/// two elements against the bytes the oracle recorded from the pin's module;
/// what is asserted here is only that a refactor of the Rust side does not
/// quietly reorder a key the C# writes in a fixed order, that each element is
/// read back through the encoder it really goes through, and that the two
/// encoders' documents differ at that one integer and nowhere else.
#[test]
fn the_two_elements_are_built_in_the_pins_order() {
    let at = |text: &str, key: &str| {
        text.find(&format!("<key>{key}</key>"))
            .unwrap_or_else(|| panic!("no {key} key in {text}"))
    };
    let assert_order = |text: &str, order: &[&str], cited: &str| {
        let positions: Vec<usize> = order.iter().map(|key| at(text, key)).collect();
        assert!(
            positions.windows(2).all(|pair| pair[0] < pair[1]),
            "{cited} writes {order:?} in this order, and the element wrote {positions:?}"
        );
    };

    // The start reply reaches the queue through `BuildEvent`'s encoder, so it
    // is read back here as `ferroan_llsd::to_xml_inner_string` writes it and
    // not as the queue's builder form does.
    let element = start_reply(east(), "East");
    let text = ferroan_llsd::to_xml_inner_string(&element);
    // 731-748's order, read off the element rather than off the builder:
    // `message` before `body` (583-590's `BuildEvent`), then the four keys
    // 743-746 writes, and inside `session_info` the four 737-740.
    assert_order(
        &text,
        &[
            "message",
            "body",
            "session_id",
            "temp_session_id",
            "success",
            "session_info",
            "moderated_mode",
            "voice",
            "session_name",
            "type",
            "voice_enabled",
        ],
        "729-750",
    );
    // 734's `false`, 740's `false` and 745's `true` are booleans, and 739's
    // `0` an integer. The recorded bytes carry them as `<boolean>1</boolean>`,
    // `<boolean>0</boolean>` and `<integer>0</integer>`: the serializer's
    // forms, and not the builder family's `<integer />`.
    assert!(
        text.contains("<key>success</key><boolean>1</boolean>"),
        "{text}"
    );
    assert!(
        text.contains("<key>voice</key><boolean>0</boolean>"),
        "{text}"
    );
    assert!(
        text.contains("<key>voice_enabled</key><boolean>0</boolean>"),
        "{text}"
    );
    assert!(
        text.contains("<key>type</key><integer>0</integer>"),
        "{text}"
    );
    // 743-744's two UUIDs are the group id, written twice and nowhere else.
    assert_eq!(
        text.matches(&east().to_string()).count(),
        2,
        "743 and 744 wrote anything but two UUIDs"
    );
    assert!(
        text.contains(&format!("<key>session_id</key><uuid>{}</uuid>", east())),
        "{text}"
    );

    let list = agent_list_updates(east(), &[(member(), true), (owner(), false)]);
    let text =
        String::from_utf8(ferroan_llsd::to_xml_builder(&list)).expect("the builder writes UTF-8");
    // 234-256's order: `agent_updates`, then the empty map 253 adds, then
    // `session_id`. Inside one update, `info` before `transition` (239-249),
    // and inside `info` `mutes` after the two flags (240-244).
    assert_order(
        &text,
        &[
            "message",
            "body",
            "agent_updates",
            "info",
            "can_voice_chat",
            "is_moderator",
            "mutes",
            "text",
            "transition",
            "updates",
            "session_id",
        ],
        "232-257",
    );
    // 240-243's three booleans and 246-249's two strings, in the pin's own
    // key spelling. `mutedText` is a `bool` despite the name
    // (`IEventQueue.cs` 40), so 243 writes a boolean and not a string.
    assert!(
        text.contains("<key>can_voice_chat</key><boolean>0</boolean>"),
        "{text}"
    );
    assert!(
        text.contains("<key>is_moderator</key><boolean>0</boolean>"),
        "{text}"
    );
    assert!(
        text.contains("<key>text</key><boolean>0</boolean>"),
        "{text}"
    );
    assert!(
        text.contains("<key>transition</key><string>ENTER</string>"),
        "{text}"
    );
    assert!(
        text.contains("<key>transition</key><string>LEAVE</string>"),
        "{text}"
    );
    // 238 keys each update by `up.agentID.ToString()`, which is the lowercase
    // hyphenated form a `Uuid` prints.
    assert!(text.contains(&format!("<key>{}</key>", member())), "{text}");
    assert!(text.contains(&format!("<key>{}</key>", owner())), "{text}");
    // 253's `AddEmptyMap("updates", sb)` is an empty map and not an empty
    // string. The pin's builder family wrote it `<key>updates</key><map />`
    // and this writer holds no marker for the call that produced an empty map,
    // so the two documents differ at this one key and the integration test
    // names it.
    assert!(text.contains("<key>updates</key><map></map>"), "{text}");

    // The two encoders part at the start reply's one integer and nowhere else,
    // and each element is stored by the path it really takes: the queue strips
    // `to_xml_builder`'s wrapper for the list update, and
    // `CapsRegistry::enqueue_raw_for` stores `to_xml_inner_string`'s document
    // as it is for the reply.
    let builder = String::from_utf8(ferroan_llsd::to_xml_builder(&element))
        .expect("the builder writes UTF-8");
    let builder = &builder[6..builder.len() - 7];
    assert_eq!(builder.matches("<integer />").count(), 1, "{builder}");
    assert_eq!(
        builder.replacen("<integer />", "<integer>0</integer>", 1),
        ferroan_llsd::to_xml_inner_string(&element),
        "the two encoders differ at more than the one integer"
    );

    let caps = seated(&[member()]);
    let wrapped = ferroan_llsd::to_xml_builder(&list);
    caps.enqueue_for(member(), list)
        .expect("the element queues");
    let queued = caps.queued_events(member()).expect("the queue reads");
    assert_eq!(queued.len(), 1);
    assert_eq!(queued[0], wrapped[6..wrapped.len() - 7].to_vec());
}

/// The pin `fixtures/group-chat/session.json` records, and the one case whose
/// two elements the driven path below is compared against. The fixture's own
/// field guide is `fixtures/group-chat/README.md` and the rig's notes are
/// `tools/group-chat-oracle/README.md`.
const PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";
const START_CASE: &str = "start, member may chat";

/// 253's `AddEmptyMap("updates", sb)` wrote the self-closing form and
/// [`ferroan_llsd`]'s writer holds no marker for which C# call produced an
/// empty map, so this is the one key the pin's document and Ferroan's differ
/// at. TB444 records it and the integration test names it; the substitution
/// below is asserted to find it exactly once, so it cannot carry a second
/// difference.
const PIN_EMPTY_MAP: &str = "<key>updates</key><map />";
const FERROAN_EMPTY_MAP: &str = "<key>updates</key><map></map>";

/// The pin's recorded document for each of the two elements one start queues,
/// and the three rig constants those bytes carry and the committed seed does
/// not.
struct Recorded {
    group: String,
    agent: String,
    name: String,
    reply: String,
    list: String,
}

fn recorded() -> Recorded {
    let path = fixture("group-chat/session.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|error| {
        panic!(
            "{}: {error}. Run `cargo xtask group-chat generate`.",
            path.display()
        )
    });
    let fixture: Value = serde_json::from_str(&text).expect("the fixture parses");
    assert_eq!(fixture["pin"].as_str(), Some(PIN), "the fixture moved pins");
    let case = fixture["cases"]
        .as_array()
        .expect("the fixture's cases are an array")
        .iter()
        .find(|row| row["label"].as_str() == Some(START_CASE))
        .unwrap_or_else(|| panic!("the fixture records no case {START_CASE:?}"));
    let document = |message: &str| {
        let bytes = case["queued"]
            .as_array()
            .expect("the case queued elements")
            .iter()
            .find(|row| row["message"].as_str() == Some(message))
            .unwrap_or_else(|| panic!("the pin queued no {message}"))["bytes_base64"]
            .as_str()
            .unwrap_or_else(|| panic!("the {message} row carries bytes_base64"));
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(bytes)
            .expect("the recorded bytes decode");
        String::from_utf8(bytes).expect("the recorded bytes are UTF-8")
    };
    Recorded {
        group: case["group"].as_str().expect("the group").to_string(),
        agent: case["from_agent"].as_str().expect("the agent").to_string(),
        name: case["group_name"]
            .as_str()
            .expect("the group name")
            .to_string(),
        reply: document("ChatterBoxSessionStartReply"),
        list: document("ChatterBoxSessionAgentListUpdates"),
    }
}

/// One substitution into the pin's recorded document, with the occurrence count
/// the element's own shape says asserted first: a constant the bytes do not
/// carry, or one they carry twice where the shape says once, fails here and not
/// as a byte diff somewhere else in the document.
fn swapped(text: &str, from: &str, to: &str, times: usize) -> String {
    assert_eq!(
        text.matches(from).count(),
        times,
        "the pin's document carries {from} {times} time(s), and not more"
    );
    text.replacen(from, to, times)
}

/// 672 and 679 driven through the real path, and the bytes the agent's queue
/// stores compared against the bytes the pin's own module recorded for the same
/// two elements.
///
/// This is the witness for the choice of encoder at 672, which the module doc
/// calls the likely mistake and which no other test in the row can see: every
/// other assertion on a queue this module filled reads its length or its
/// emptiness, and `crates/ferroan-region/tests/group_chat_session.rs` builds
/// the two elements directly instead of driving the module. Storing the reply
/// through `enqueue` instead of `enqueue_inner` puts the builder family's
/// `<integer />` where 739's `OSD.FromInteger(0)` reached the pin's wire as
/// `<integer>0</integer>`, and leaves every one of those tests green.
///
/// The comparison is not a round trip, which AGENTS.md 6 refuses: the expected
/// bytes are the pin's own record with the rig's three constants replaced by
/// this test's, and each replacement is counted. The agent list cannot witness
/// the choice on its own — it carries no integer, and the two forms differ on
/// `Integer(0)` alone (`ferroan-llsd`'s `Form::Builder` against its
/// `Form::Bytes`) — so the reply's one integer is the only byte either encoder
/// writes differently, and 739 is the only place this module's path produces
/// one.
#[tokio::test]
async fn the_driven_start_stores_the_bytes_the_pin_enqueued() {
    let region = seeded(true).await;
    let caps = seated(&[member()]);
    let chat = GroupChat::new(gate(""), region.client(), caps.clone());
    assert_eq!(
        chat.on_instant_message(member(), &start(member(), east()))
            .await,
        Outcome::Started,
        "the member did not open the session"
    );

    let stored = caps.queued_events(member()).expect("the queue reads");
    assert_eq!(stored.len(), 2, "672 then 679 queue two elements");
    let reply = std::str::from_utf8(&stored[0]).expect("the queue stores UTF-8");
    let list = std::str::from_utf8(&stored[1]).expect("the queue stores UTF-8");

    // 672's reply first, then 679's list, both to `remoteClient.AgentId` and in
    // that order, which is the order the queue stored them.
    assert!(
        reply.starts_with("<map><key>message</key><string>ChatterBoxSessionStartReply</string>"),
        "672 did not store the start reply first: {reply}"
    );
    assert!(
        list.starts_with(
            "<map><key>message</key><string>ChatterBoxSessionAgentListUpdates</string>"
        ),
        "679 did not store the agent list second: {list}"
    );

    // The two forms the encoder choice turns on, both read off the pin's
    // recorded document: 589's `SerializeLLSDInnerXmlString` wrote 739's
    // `OSD.FromInteger(0)` as this, and the `LLSDxmlEncode2` int overload that
    // `enqueue` stores would write the self-closing form instead.
    assert!(
        reply.contains("<key>type</key><integer>0</integer>"),
        "739's zero did not reach the wire as the serializer wrote it: {reply}"
    );
    assert!(
        !reply.contains("<integer />"),
        "the builder family's zero reached the wire where 589's serializer wrote one: {reply}"
    );
    // `Enqueue(byte[], UUID)` (`EventQueueGetModule.cs` 231-256) stores the
    // document 589 serialized and nothing around it: the recorded bytes carry no
    // `<llsd>` element, and neither stored element does.
    for element in &stored {
        let text = std::str::from_utf8(element).expect("the queue stores UTF-8");
        assert!(
            !text.contains("<llsd"),
            "the queue stored a wrapper: {text}"
        );
    }

    // 666's answer is the name the reply carries, read off the same connector
    // the module read it from and not typed here.
    let groups = region.client();
    let name = groups
        .group_record(Uuid::nil(), east(), None)
        .await
        .expect("the lookup answers")
        .expect("the seed stores East")
        .group_name;
    let recorded = recorded();
    // 743-744 write the group id twice and 738 the group's name once; 238 keys
    // the update by the agent's text and 254 writes the group id once.
    let east_text = east().to_string();
    let member_text = member().to_string();
    let mut expected_reply = swapped(&recorded.reply, &recorded.group, &east_text, 2);
    expected_reply = swapped(&expected_reply, &recorded.name, &name, 1);
    let mut expected_list = swapped(&recorded.list, &recorded.agent, &member_text, 1);
    expected_list = swapped(&expected_list, &recorded.group, &east_text, 1);
    expected_list = swapped(&expected_list, PIN_EMPTY_MAP, FERROAN_EMPTY_MAP, 1);
    assert_eq!(
        reply, expected_reply,
        "672 through 729-750 stored something else"
    );
    assert_eq!(
        list, expected_list,
        "679 through 232-257 stored something else"
    );
    region.finish().await;
}
