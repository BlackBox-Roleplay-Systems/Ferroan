// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q753's group chat session tests, and Q754's fan-out, in three halves.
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
//! The third half replays the fan-out rows the same oracle recorded from the
//! pin's `SendMessageToGroup`, and it is the only place in the crate whose
//! expected values come from a C# run rather than from a C# reading: the
//! recipients, their order, the presence ask and the bucket's bytes are read off
//! `fixtures/group-chat/session.json`, and the groups store each row is driven
//! over is built from the same rows, so the ids, the powers and the group name
//! are the pin's and are never transcribed.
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

use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU32};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine;
use ferroan_client::{
    CapsRegistry, DIALOG_SESSION_ADD, DIALOG_SESSION_DROP, DIALOG_SESSION_GROUP_START,
    DIALOG_SESSION_SEND, GroupChatPacket,
};
use ferroan_config::Config;
use ferroan_scene::{
    AvatarLook, AvatarPacket, DeleteRights, ViewerLink, instant_message::OutboundMessage,
    terse::ViewerFeed,
};
use ferroan_services::groups::{ALL_POWERS, JOIN_CHAT};
use serde_json::Value;
use tokio::sync::OwnedSemaphorePermit;
use uuid::Uuid;

use super::{
    Delivery, DeliveryBudget, DeliveryError, EstateAsk, FrameDelivery, FrameEstate, Gate,
    GridSender, GroupChat, Identity, MAX_DELIVERIES, MAX_FANOUT, MAX_PRESENCE_CACHE,
    MAX_SESSION_MEMBERS, MAX_SESSIONS, MESSAGING_MODULE, NoSeams, Outcome, PRESENCE_CACHE_SECONDS,
    Presence, TransferSender, agent_list_updates, start_reply, unix_seconds,
};

use crate::grid::PresenceRow;
use crate::groups::GroupsClient;
use crate::instant_message::{GridInstantMessage, MESSAGE_BYTE_CAP};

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

/// A Chat role for East carrying `GroupPowers.JoinChat` for **one** principal
/// only, so a fan-out holds a sender who may chat and a member of the same group
/// who may not. `CHAT_ROLE` grants it to both East members, which leaves 372
/// with nobody to skip and the row's closing clause with nothing to measure.
const CHAT_ROLE_ONE: &str = "\
INSERT INTO os_groups_roles(GroupID,RoleID,Name,Title,Powers)
VALUES ('00000000-0000-0000-0000-00000000000a','00000000-0000-0000-0000-000000000030','Chat','Chat',65536);
INSERT INTO os_groups_rolemembership(GroupID,RoleID,PrincipalID)
VALUES ('00000000-0000-0000-0000-00000000000a','00000000-0000-0000-0000-000000000030','00000000-0000-0000-0000-000000000001');";

/// A third principal in East holding no `GroupPowers` bit at all, so 372 has
/// somebody to skip. The seed's two East members cannot serve: the owner holds
/// every power (`the_groups_owner_holds_every_power_on_the_seed`) and the member
/// holds `JoinChat` under [`CHAT_ROLE_ONE`], which 713-718 needs the sender to
/// hold before the fan-out runs at all. East's `Everyone` role carries 8
/// (`fixtures/group-memberships/seed.sql`), which is not the bit 372 tests.
const SILENT_MEMBER: &str = "\
INSERT INTO os_groups_membership(GroupID,PrincipalID,SelectedRoleID)
VALUES ('00000000-0000-0000-0000-00000000000a','00000000-0000-0000-0000-000000000003','00000000-0000-0000-0000-000000000000');
INSERT INTO os_groups_rolemembership(GroupID,RoleID,PrincipalID)
VALUES ('00000000-0000-0000-0000-00000000000a','00000000-0000-0000-0000-000000000000','00000000-0000-0000-0000-000000000003');";

/// A third principal in East holding `GroupPowers.JoinChat` under the same Chat
/// role, so a fan-out has three members the loop can reach and can refuse one of
/// them in the middle. [`SILENT_MEMBER`] cannot serve: it holds no powers at all,
/// so 372 skips it before 584 is ever reached and the refusal would have nothing
/// to be refused for.
const CHAT_ROLE_THREE: &str = "\
INSERT INTO os_groups_membership(GroupID,PrincipalID,SelectedRoleID)
VALUES ('00000000-0000-0000-0000-00000000000a','00000000-0000-0000-0000-000000000003','00000000-0000-0000-0000-000000000030');
INSERT INTO os_groups_rolemembership(GroupID,RoleID,PrincipalID)
VALUES ('00000000-0000-0000-0000-00000000000a','00000000-0000-0000-0000-000000000030','00000000-0000-0000-0000-000000000003');";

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

/// The avatar half of [`VISITOR`]'s universal identifier: the head
/// `Util.ParseUniversalUserIdentifier` leaves in `out uuid` and the id 311, 319
/// and 386 read. The seed stores no membership row for it, which is what makes
/// [`VISITOR`] the row that puts one there under a text rather than under an id.
fn visitor() -> Uuid {
    Uuid::from_u128(4)
}

/// A hypergrid visitor of East, stored the way the service's own write path
/// stores one: both principal columns hold the universal identifier's whole
/// text and not the avatar's uuid, because `hg.rs` 651 writes
/// `principal_id: agent_id.to_string()` and the column is text
/// (`crates/ferroan-services/src/groups/store.rs` 1217 reads it back with
/// `text`, never `omv_uuid`). `MemberRecord.agent_id` is that text unchanged
/// (`crates/ferroan-services/src/groups/service.rs` 543), so 298's member list
/// carries it and the narrowing to an avatar is the fan-out's own.
///
/// The name part matters: `id_key` (`crates/ferroan-services/src/groups/service.rs`
/// 2338) folds both columns with one ASCII rule, so the role the visitor holds
/// is found through the same text and 372 sees the powers below rather than zero.
const VISITOR: &str = "\
INSERT INTO os_groups_roles(GroupID,RoleID,Name,Title,Powers)
VALUES ('00000000-0000-0000-0000-00000000000a','00000000-0000-0000-0000-000000000031','Visitor','Visitor',65536);
INSERT INTO os_groups_membership(GroupID,PrincipalID,SelectedRoleID)
VALUES ('00000000-0000-0000-0000-00000000000a','00000000-0000-0000-0000-000000000004;https://away.example/;Visitor Resident','00000000-0000-0000-0000-000000000031');
INSERT INTO os_groups_rolemembership(GroupID,RoleID,PrincipalID)
VALUES ('00000000-0000-0000-0000-00000000000a','00000000-0000-0000-0000-000000000031','00000000-0000-0000-0000-000000000004;https://away.example/;Visitor Resident');";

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
        // The six Q754's fan-out carries, at the values a viewer packet with none
        // of them decodes to: `LLClientView.cs` 9132-9145 reads each off the
        // block, and an absent one is the empty text, the false flag, the zero
        // byte, the zero position and the empty bucket.
        from_agent_name: String::new(),
        from_group: false,
        message: String::new(),
        offline: 0,
        position: [0.0; 3],
        bucket: Vec::new(),
    }
}

/// A `SessionSend` carrying the six, at the values
/// `ferroan_client`'s `a_group_chat_session_dialog_posts_the_scene_call`
/// asserts its decoder produces from a viewer packet: a name, a line, the
/// viewer's own `Offline` byte read as the pin's 1 (`MessageBlock.Offline != 0`,
/// 9143), a position and a bucket. `bucket` is what 334 tests and 338 replaces
/// from the group's name when it is empty or a lone zero byte, so the two cases
/// the fan-out's own bucket rule turns on are both reachable from here.
fn sent(by: Uuid, to: Uuid, group: Uuid, bucket: Vec<u8>) -> GroupChatPacket {
    GroupChatPacket {
        dialog: DIALOG_SESSION_SEND,
        from_agent: by,
        to_agent: to,
        session: group,
        from_agent_name: "Viewer".to_owned(),
        from_group: true,
        message: "hello".to_owned(),
        offline: 1,
        position: [96.0, 128.0, 20.0],
        bucket,
    }
}

/// A module over the seeded connector with all three Q754 seams silent. The
/// tests that predate the fan-out drive 13, 15 and 18 or call
/// [`GroupChat::from_group_session`] directly, and none of them reaches 312 or
/// 584; [`seamed`] is what the fan-out's own tests build. The estate is
/// [`NoSeams`]'s, which answers the stock default and is the value these tests
/// carried before the estate became a per-line read.
fn quiet(gate: Gate, region: &Seeded, caps: &CapsRegistry) -> GroupChat {
    GroupChat::new(
        gate,
        region.client(),
        caps.clone(),
        Arc::new(NoSeams),
        Arc::new(NoSeams),
        Arc::new(NoSeams),
        Arc::new(NoSeams),
        Identity { region_id: REGION },
    )
}

/// The region id every test's identity carries. The pin stamps
/// `Scene.RegionInfo.RegionID` (`GridInstantMessage.cs` 98) and Ferroan holds it
/// as the configured one, which `crates/ferroan-region/src/main.rs` 283-295
/// proves is the same value; nothing here reads it back, so a fixed id is the
/// whole of what a test needs.
const REGION: Uuid = Uuid::from_u128(0x754);

/// Two regions that are not this one, for the rows 398 reads a member's
/// `PresenceInfo.RegionID` off. Neither is a real region: 394-403 compares the id
/// and nothing else, and no test resolves either to an address, because the
/// address is the outbound transport Q868 owns and not this row's.
const NORTH: Uuid = Uuid::from_u128(0x901);
const SOUTH: Uuid = Uuid::from_u128(0x902);

/// Q754's two seams and Q755's third, recorded. `asked` is one entry per fan-out:
/// the agents 311 put to presence. `online` is what the fake answers them with,
/// and `fail` is what makes the ask answer nothing at all. `delivered` is what 584
/// handed to the frame, in the pin's own order — 344's self delivery first, then
/// the member loop at 350-421 — and `forwarded` is what 410 was handed for the
/// members of that same loop this region holds no client for.
///
/// None of the three is a wire. The bytes a recipient hears are witnessed once,
/// in `ferroan_client`'s `the_captured_csharp_instant_message_is_the_packet_the_door_builds`,
/// against a C# standalone's own 191-byte datagram; what this book witnesses is
/// *who* is reached, in what order, and with which of the thirteen fields.
#[derive(Default)]
struct Seams {
    asked: Mutex<Vec<Vec<Uuid>>>,
    /// What 312 answers online, one entry per member: the agent and the
    /// `PresenceInfo.RegionID` the pin's row carries (398 reads it for the grid
    /// forward's dedup). [`Seams::seat_online`] stamps the region's own;
    /// [`Seams::seat_online_in`] stamps the region a test names, which is the
    /// only way two members can be on two different regions.
    online: Mutex<Vec<(Uuid, Uuid)>>,
    /// What 410 was handed, in the order the member loop reached it: one copy per
    /// region, each with the timestamp `GridInstantMessage.cs` 68-71 re-stamped.
    forwarded: Mutex<Vec<GridInstantMessage>>,
    fail: Mutex<bool>,
    delivered: Mutex<Vec<(Uuid, OutboundMessage)>>,
    /// Every agent 584 was asked to deliver to, refused ones among them, in the
    /// order the loop reached them. [`Seams::delivered`] holds only the ones that
    /// answered `Ok`, so the two together are what tells a member the loop never
    /// reached from one it reached and could not hand the packet to.
    attempted: Mutex<Vec<Uuid>>,
    /// The agents [`RecordingDelivery`] answers `Err(DeliveryError::NoPermit)`
    /// for instead of recording. Empty for every test but
    /// `a_refused_delivery_does_not_stop_the_line_for_the_rest`, which is the
    /// only one that needs 584 to fail.
    refuse: Mutex<Vec<Uuid>>,
    /// A wait the **first** delivery makes before it records, taken off the
    /// option so later ones do not repeat it. Only
    /// `one_line_is_stamped_once_and_every_recipient_is_told_the_same_instant`
    /// sets it, and it sets it to more than a second because that is what puts
    /// the two deliveries of one line on opposite sides of a whole-second
    /// boundary without anybody reading a clock to find out.
    delivery_stall: Mutex<Option<Duration>>,
    /// The same wait on 312's ask, for the same one test and for the other half
    /// of its claim: a stamp taken at `GroupChat::send_line`'s entry is read
    /// before the ask at 312 runs, and a stamp read after it is not.
    ask_stall: Mutex<Option<Duration>>,
    /// The second 312's **first** ask of the run began in, recorded here rather
    /// than read in the test body. It is what that test compares a delivered
    /// stamp against: a clock the test reads itself leaves the comparison's
    /// margin to however long the host takes between the two reads, while this
    /// one leaves it to the wait above, which is asked for and guaranteed.
    ask_second: Mutex<Option<u32>>,
}

impl Seams {
    /// The agents 311-312 asked presence about, one entry per fan-out.
    fn asked(&self) -> Vec<Vec<Uuid>> {
        self.asked
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }

    /// How many times presence was asked. 309-314's cache is the only thing
    /// between two lines and one ask.
    fn asks(&self) -> usize {
        self.asked
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .len()
    }

    /// The recipients 584 reached, in order.
    fn delivered(&self) -> Vec<Uuid> {
        self.delivered
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .iter()
            .map(|(to, _)| *to)
            .collect()
    }

    /// Every recipient 584 was asked about, in the order the loop reached them,
    /// whether or not the delivery answered.
    fn attempted(&self) -> Vec<Uuid> {
        self.attempted
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }

    /// Every message 584 handed over, in the pin's order — the recipients
    /// without the ids beside them, which is what a test reading a field across
    /// the whole fan-out needs.
    fn messages(&self) -> Vec<OutboundMessage> {
        self.delivered
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .iter()
            .map(|(_, message)| message.clone())
            .collect()
    }

    /// The message 584 last handed to one recipient, or none.
    fn message(&self, to: Uuid) -> Option<OutboundMessage> {
        self.delivered
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .iter()
            .rev()
            .find(|(agent, _)| *agent == to)
            .map(|(_, message)| message.clone())
    }

    /// Who 312 answers online, each on this region. 303-304: "In V2 we always
    /// only send to online members. Sending to offline members is not an option."
    fn seat_online(&self, agents: &[Uuid]) {
        self.seat_online_in(
            &agents
                .iter()
                .map(|agent| (*agent, REGION))
                .collect::<Vec<_>>(),
        )
    }

    /// Who 312 answers online, each on the region named beside them. 398 reads
    /// `PresenceInfo.RegionID` off these rows, and a member the pin would forward
    /// to is one whose row names a region this one is not — so a test about the
    /// per-region dedup has to say which region each is on, and this is the door
    /// that says it.
    fn seat_online_in(&self, agents: &[(Uuid, Uuid)]) {
        self.online
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .extend_from_slice(agents);
    }

    /// What 410 was handed, in the order the member loop reached it.
    fn forwards(&self) -> Vec<GridInstantMessage> {
        self.forwarded
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }

    /// The recipients 410 was handed, in order.
    fn forwarded_to(&self) -> Vec<Uuid> {
        self.forwards()
            .iter()
            .map(|message| message.to_agent_id)
            .collect()
    }

    /// Answer `Err(DeliveryError::NoPermit)` for these agents at 584 rather than
    /// recording them. The real [`FrameDelivery`] answers that for one reason and
    /// one only, `region.group-chat-deliveries`'s 4096 places all being held, and
    /// a fan-out of 1024 cannot hold them inside one line, so the arm that reacts
    /// to the answer is reachable through the real delivery only from a test that
    /// exhausts the budget first; this is the other door and it reaches the same
    /// arm.
    fn refuse_delivery(&self, agents: &[Uuid]) {
        self.refuse
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .extend_from_slice(agents);
    }

    /// 312's ask answers nothing at all, which is what the pin's connector does
    /// when it throws and the module does not catch.
    fn fail(&self) {
        *self
            .fail
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = true;
    }

    /// Make 584's first delivery of the run wait `gap` before it records, so the
    /// deliveries that follow it land in a later whole second than it did.
    fn stall_first_delivery(&self, gap: Duration) {
        *self
            .delivery_stall
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = Some(gap);
    }

    /// Make 312's first ask of the run wait `gap`, so anything read after it
    /// lands in a later whole second than anything read before.
    fn stall_first_ask(&self, gap: Duration) {
        *self
            .ask_stall
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = Some(gap);
    }

    /// The second 312's first ask of the run began in, which is what the stamp
    /// test compares a delivered stamp against instead of a clock of its own.
    fn first_ask_second(&self) -> Option<u32> {
        *self
            .ask_second
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }
}

/// One limit's hit count, read the way the crate's other counter tests read
/// theirs — `main.rs` 24370-24376 — as the metrics text's one line per
/// (limit, action) pair. Read before and after and never absolute: the store is
/// process-global, and a delta between two reads is only a delta if nothing else in
/// this binary reported that id between them.
///
/// Three of the four ids this file reports are driven by exactly one test each, so
/// no counter can move under a test running alongside it and those three take no
/// lock. `region.group-chat-bucket`'s truncate is
/// `a_group_name_past_the_cut_delivers_the_bytes_the_oracle_recorded`, the one
/// test that renames a group past the 254-byte cut — every other line here
/// fills its bucket from the seed's four-letter name and reports nothing.
/// `region.group-chat-fanout`'s drop is
/// `a_group_past_the_fanout_bound_asks_presence_for_the_cut_list_only`, and
/// `region.group-chat-presence-cache`'s refuse is
/// `the_online_cache_holds_its_bound_and_asks_again_past_it`; neither renames a
/// group, so neither trips the bucket's bound either.
///
/// The fourth is not, and Q942 made it so. `region.group-chat-deliveries`'s refuse
/// was driven by `a_frame_that_does_not_read_holds_every_place_and_one_past_it_is_refused`
/// alone, it being the only test here that posted with every place held: the other
/// one that reaches [`FrameDelivery`], `a_closed_frame_gives_its_place_back`, posts
/// a single delivery into a budget of one and is accepted, and the fan-out rows
/// drive [`NoSeams`], which posts nothing at all. Q942's
/// `one_budget_behind_two_handles_refuses_either_path_when_it_is_spent` has to
/// spend a budget to show two handles sharing one refuse, so it drives the same id
/// and became a second driver. The two now take [`deliveries_guard`] across every
/// refusal they drive, whether or not they read the delta — a mover left unguarded
/// reddens the measuring test on one run and greens on the next. Any test here that
/// spends a budget takes the guard too.
fn limit_hits(limit: &str, action: &str) -> u64 {
    let needle = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"{action}\"}} ");
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(&needle)?.parse().ok())
        .unwrap_or(0)
}

/// The serial guard on `region.group-chat-deliveries`'s refusal counter, the shape
/// `admin_fetch.rs`'s `BOUND_GUARD` and `object_in.rs`'s `CROSS_IN_METRICS` take.
/// Tokio's and not std's because a window here may grow an await, and a std guard
/// held across one is a lint this workspace turns into an error. It is held from
/// before the first `before` read to after the last one in each of the two tests
/// named above, and not around the whole test: the guard serialises the counters
/// and nothing else.
static DELIVERIES_GUARD: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn deliveries_guard() -> tokio::sync::MutexGuard<'static, ()> {
    DELIVERIES_GUARD.lock().await
}

/// 312: `m_presenceService.GetAgents`, answered from [`Seams::online`] and
/// recorded in [`Seams::asked`]. The row's `region_id` is the one the member was
/// seated on, which [`Seams::seat_online`] makes this region's own and
/// [`Seams::seat_online_in`] makes whatever a test names; 398 reads it for the
/// grid forward's per-region dedup.
struct RecordingPresence(Arc<Seams>);

impl Presence for RecordingPresence {
    fn get_agents(
        &self,
        agents: &[Uuid],
    ) -> Pin<Box<dyn Future<Output = Option<Vec<PresenceRow>>> + Send + '_>> {
        let asked = agents.to_vec();
        let book = Arc::clone(&self.0);
        Box::pin(async move {
            // Recorded before the wait below and on the run's first ask only,
            // so the second is the one the ask began in: a stamp taken after the
            // wait lands at least the wait's whole seconds past it, and a stamp
            // taken before lands in it or earlier. The test sets the wait after
            // its two starts because 659-682 asks for a group record and not for
            // presence, which is what makes this first ask the line's.
            let mut second = book
                .ask_second
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            if second.is_none() {
                *second = Some(super::unix_seconds());
            }
            drop(second);
            // The ask is the last thing 298 and 312 run before the fan-out, so
            // a wait here separates a stamp read at `send_line`'s entry from one
            // read after them. It is taken, not copied, and it is a blocking wait
            // because [`Presence::get_agents`] is a seam a test can hold and not
            // a timer a test can run.
            let stall = book
                .ask_stall
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .take();
            if let Some(gap) = stall {
                std::thread::sleep(gap);
            }
            book.asked
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .push(asked.clone());
            if *book
                .fail
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
            {
                return None;
            }
            let online = book
                .online
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            Some(
                online
                    .iter()
                    .filter(|(agent, _)| asked.contains(agent))
                    .map(|(agent, region)| PresenceRow {
                        user_id: agent.to_string(),
                        region_id: *region,
                    })
                    .collect(),
            )
        })
    }
}

/// 584: `client.SendInstantMessage(im)`, recorded rather than sent. The pin's
/// `LLClientView.SendInstantMessage` (1167-1256) returns void, so there is no
/// answer to give and [`DeliveryError`] has nothing to say of the pin; the two
/// arms below are Ferroan's own, the attempt being recorded for
/// `a_refused_delivery_does_not_stop_the_line_for_the_rest` and the refusal
/// standing in for [`FrameDelivery`]'s exhausted budget.
struct RecordingDelivery(Arc<Seams>);

impl Delivery for RecordingDelivery {
    fn send(&self, to: Uuid, message: &OutboundMessage) -> Result<(), DeliveryError> {
        // The attempt is recorded before the wait and before the refusal, so a
        // member the loop reached and could not hand the packet to is still
        // distinguishable from one it never reached.
        self.0
            .attempted
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(to);
        // The wait is taken, not copied, so one run stalls once. It happens
        // here and not in the caller because the message is already built by
        // the time 584 is reached: the stall has to sit between the two
        // deliveries and not before the first one is made.
        let stall = self
            .0
            .delivery_stall
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .take();
        if let Some(gap) = stall {
            std::thread::sleep(gap);
        }
        if self
            .0
            .refuse
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .contains(&to)
        {
            return Err(DeliveryError::NoPermit);
        }
        self.0
            .delivered
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push((to, message.clone()));
        Ok(())
    }
}

/// 410: `m_msgTransferModule.SendInstantMessage(im, delegate(bool success) { })`,
/// recorded rather than sent. The pin's callback body is empty, so there is no
/// answer to give and [`GridSender::send`] returns nothing; what this records is
/// the copy 405-408 built, which is the whole of what a test can read about the
/// hand-off.
///
/// It does not run Q331's core. [`super::TransferSender`] is that core, and
/// `the_grid_forward_reaches_the_regions_own_sender` drives it for real over a
/// message it bounds and one it does not; this rig is for the fan-out's own
/// questions — which members reached 410, in what order, and with which fields —
/// and it answers them without the sender in the way.
struct RecordingSender(Arc<Seams>);

impl GridSender for RecordingSender {
    fn send(&self, message: &GridInstantMessage) {
        self.0
            .forwarded
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(message.clone());
    }
}

/// A module with the three recorded seams and the stock-default estate, and the
/// book it writes into. The estate is [`NoSeams`]'s because the tests that read
/// it care who is reached and not which estate they were told about;
/// `a_live_estate_reload_between_two_lines_moves_the_second_one` builds the real
/// one over a real frame.
fn seamed(gate: Gate, region: &Seeded, caps: &CapsRegistry) -> (GroupChat, Arc<Seams>) {
    let book = Arc::new(Seams::default());
    let chat = GroupChat::new(
        gate,
        region.client(),
        caps.clone(),
        Arc::new(RecordingPresence(Arc::clone(&book))),
        Arc::new(RecordingDelivery(Arc::clone(&book))),
        Arc::new(NoSeams),
        Arc::new(RecordingSender(Arc::clone(&book))),
        Identity { region_id: REGION },
    );
    (chat, book)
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
    seeded_with(if chat_power { CHAT_ROLE } else { "" }).await
}

/// [`seeded`] with `extra` applied over the committed seed. Q754's fan-out needs
/// a group whose members do not all hold the same powers, which the seed's three
/// East roles and `CHAT_ROLE` between them cannot give: 372 skips a member whose
/// roles lack `JoinChat`, and every seeded member has to hold it or 713-718
/// refuses the sender before the fan-out runs at all.
async fn seeded_with(extra: &str) -> Seeded {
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
    if !extra.is_empty() {
        apply_sql(&groups, extra).await;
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
        let chat = quiet(parsed, &region, &caps);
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
    let chat = quiet(gate, &region, &caps);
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
    let chat = quiet(gate(""), &region, &caps);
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
/// says the owner holds nothing — but `membership_of` in
/// `crates/ferroan-services/src/groups/service.rs` answers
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
    let chat = quiet(gate(""), &region, &caps);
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
    let chat = quiet(gate(""), &region, &caps);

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
    let chat = quiet(gate(""), &region, &caps);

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
    // `AddAgentToSession`, whose 603 invites, whose 619-635 queues the
    // invitation carrying this line and whose 637-639 queues the list update,
    // both to `new UUID(msg.toAgentID)` — the recipient, and not the sender.
    // `sent` rather than `send`, so the element carries a line to carry.
    assert_eq!(
        chat.from_group_session(&sent(member(), owner(), east(), Vec::new()))
            .await,
        Outcome::Taken
    );
    assert!(chat.invited(owner(), east()), "582 did not invite");
    let queued = caps.queued_events(owner()).expect("the queue reads");
    assert_eq!(queued.len(), 2, "619-635 and 637-639 queue two elements");
    // The order the recorded case names, and the reason it is recorded: the
    // invitation with the text first, then the member list saying who is now in
    // the session. Each element names its own event, which is the name the pin
    // wrote into it at 219 and 236.
    // The queue stores the document `EndEventToBytes` (68-73) returned, which
    // carries no `<llsd>` wrapper, so the stored bytes are the pin's own and
    // `to_xml_builder`'s wrapper is the only thing between them.
    let text =
        |index: usize| String::from_utf8(queued[index].clone()).expect("the queue stores UTF-8");
    assert!(
        text(0).starts_with("<map><key>message</key><string>ChatterBoxInvitation</string>"),
        "619-635 did not queue the invitation first: {}",
        text(0)
    );
    assert!(
        text(1).starts_with(
            "<map><key>message</key><string>ChatterBoxSessionAgentListUpdates</string>"
        ),
        "637-639 did not queue the list second: {}",
        text(1)
    );
    // What 580-581's comment claims the invitation carries: 623's `msg.message`
    // at 192, 625's name at 194 and 221, and 185's recipient. The event's own
    // `message` key is the element's name, so the line's is told apart by its
    // value and not by its key.
    let invitation = text(0);
    for carried in [
        "<key>message</key><string>hello</string>",
        "<key>from_name</key><string>Viewer</string>",
        &format!("<key>to_id</key><uuid>{}</uuid>", owner()),
    ] {
        assert!(
            invitation.contains(carried),
            "the element lost {carried}: {invitation}"
        );
    }
    // 195's `uint`, which is four big-endian bytes inside `<binary>` and not the
    // number the same field carries on the packet's wire.
    assert!(
        invitation.contains("<key>timestamp</key><binary>"),
        "195 wrote the timestamp as anything but a binary: {invitation}"
    );
    assert!(
        !invitation.contains("<key>timestamp</key><integer>"),
        "195's uint reached the wire as an integer: {invitation}"
    );
    assert!(
        caps.queued_events(member())
            .expect("the queue reads")
            .is_empty(),
        "619-635 and 637-639 addressed the sender too"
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
        2,
        "577 queued anything past 619-635 and 637-639"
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
        4,
        "583-584 queued an element of its own"
    );
    region.finish().await;
}

/// 561's `SessionAdd` arm, and 685-724 on the viewer's own line. The viewer's
/// line answers [`Outcome::Line`] and queues nothing, because 723's
/// `SendMessageToGroup` is P5.23g's; the fan-out's `SessionAdd` answers
/// [`Outcome::Invited`] and queues nothing either, because 561 is the whole of
/// the arm: the invitation belongs to `AddAgentToSession`, which 582 calls and
/// 561 does not.
#[tokio::test]
async fn an_add_and_a_viewer_line_invite_without_queueing() {
    let region = seeded(true).await;
    let caps = seated(&[member(), owner()]);
    let chat = quiet(gate(""), &region, &caps);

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
    let chat = quiet(gate(""), &region, &caps);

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
    // 619-635's invitation and 639's element instead of 583-584 handing the line
    // over: two more, on top of 672 and 679.
    assert_eq!(
        chat.from_group_session(&send(member(), member(), east()))
            .await,
        Outcome::Taken,
        "579-582 did not re-invite"
    );
    assert_eq!(
        caps.queued_events(member()).expect("the queue reads").len(),
        4,
        "582 queued its two elements"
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
    let chat = quiet(gate(""), &region, &caps);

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

/// The `<real>` text this writer produces for one component of 183's `Vector3`,
/// read back through the encoder the invitation really goes through and not
/// through [`ferroan_llsd::format_real`] directly, so a change in either half of
/// the pair shows here.
fn position_real_text(value: f32) -> String {
    let element = ferroan_llsd::Llsd::Array(vec![super::position_component(value)]);
    let text = String::from_utf8(ferroan_llsd::to_xml_builder(&element))
        .expect("the builder writes UTF-8");
    let open = text
        .find("<real>")
        .unwrap_or_else(|| panic!("no real in {text}"))
        + "<real>".len();
    let close = open
        + text[open..]
            .find("</real>")
            .unwrap_or_else(|| panic!("no closing real in {text}"));
    text[open..close].to_owned()
}

/// The components 183's overload writes and this writer agrees with, byte for
/// byte. The witness for the row the fixture carries is
/// `crates/ferroan-region/tests/group_chat_session.rs`'s
/// `the_invitation_is_the_bytes_the_pin_enqueued`, which compares the whole
/// element; a recording holds one value and one value only, so the rule is
/// measured over the rest here against the assembly that wrote that row —
/// `UtopiaSkye.OpenMetaverse.StructuredData` 1.2.9,
/// `LLSDxmlEncode2.AddElem(string, Vector3, osUTF8)` called the way
/// `InstantMessageBody` 183 calls it and its buffer read back the way
/// `InstantMessageBody` reads it. Every right-hand side below is that assembly's
/// own text under the invariant, `de-DE` and `en-US` cultures alike, and
/// `docs/found/Q754.md`'s entry of 29 December 2026 carries the measurement.
///
/// The first row is the recorded one: the rig drove `96.1f` and the pin enqueued
/// `<real>96.1</real>`, where widening the component to a double and rendering
/// that double wrote `<real>96.0999984741211</real>` — seventeen digits of the
/// exact widening instead of the nine of the single.
#[test]
fn each_position_component_is_written_as_the_pinned_overload_writes_it() {
    // The recorded row and the two whole numbers beside it.
    assert_eq!(
        position_real_text(96.1),
        "96.1",
        "the component the fixture records"
    );
    assert_eq!(position_real_text(128.0), "128");
    assert_eq!(position_real_text(20.0), "20");
    // The two sides of the tie rule, both measured through the rig above. The
    // fixture's `128.01562` component is bits `0x43000400`, exactly
    // 128.015625: the decimal midpoint between the two equally short spellings
    // `128.01562` and `128.01563`, which the assembly keeps on the even digit.
    // The second is bits `0x43000003`, exactly 128.0000457763671875, whose two
    // equally short spellings `128.00004` and `128.00005` both read back as it
    // and which sits nearer the second by 1.55e-6 — not a midpoint, so the
    // assembly keeps the nearer spelling and no digit moves.
    assert_eq!(
        position_real_text(f32::from_bits(0x4300_0400)),
        "128.01562",
        "the exact decimal midpoint keeps the even-digit spelling"
    );
    assert_eq!(
        position_real_text(f32::from_bits(0x4300_0003)),
        "128.00005",
        "128.0000457763671875 is not a midpoint and keeps the nearer spelling"
    );
    // The overload's zero rule, which the widening does not reach: the assembly
    // answers `0` for `-0f` and `format_real` answers `-0` for the `-0.0` that
    // `f64::from` makes of it.
    assert_eq!(position_real_text(0.0), "0");
    assert_eq!(position_real_text(-0.0), "0");
    // Fractions, where the widening is what the finding was about.
    assert_eq!(position_real_text(0.1), "0.1");
    assert_eq!(position_real_text(1.0 / 3.0), "0.33333334");
    assert_eq!(position_real_text(1234.5678), "1234.5677");
    // The two ends of the window the single's general format keeps in fixed
    // notation, and the largest fixed-notation whole number there is.
    assert_eq!(position_real_text(1e-4), "0.0001");
    assert_eq!(position_real_text(1e8), "100000000");
    // The one non-finite shape the round trip carries, and it is carried for a
    // reason worth naming rather than left to agree by luck: `format_single`
    // writes the ASCII word `NaN`, `f64::from_str` reads it, and `format_real`
    // answers `NaN` for a NaN double, so the assembly and this writer spell it
    // the same. The infinity beside it in the test below does not, which is why
    // the count of shapes this writer does not carry is three and not four.
    assert_eq!(position_real_text(f32::NAN), "NaN");
}

/// The components this writer does not carry, asserted as what it writes with the
/// assembly's text beside each, so the difference is recorded where a change to
/// it fails and is not left for a reader to find. Three shapes, and
/// `docs/found/Q754.md` carries the measurement behind all three.
///
/// The case of the exponent marker is the builder writer's own pre-existing
/// difference and not the position's: `LLSDxmlEncode2` writes `E`,
/// [`ferroan_llsd::format_real`] writes `e`, and the same package's
/// `OSDParser.SerializeLLSDXmlToBytes` — which wrote
/// `fixtures/oracle/llsd/xml/real-max.bin` — writes `e` too. The notation window
/// is the single's and the double's disagreeing, .NET turning scientific at an
/// exponent of 9 for a `Single` and at 17 for a `Double`, so the digits agree at
/// 1e9 and the notation does not. And the infinity is `format_real`'s U+221E,
/// which the writer reduces to the single byte 0x1E, where the assembly writes the
/// ASCII word; that shape **is** reachable from the wire, the position being an
/// `LLVector3` of three raw little-endian `f32`s and no bit pattern one the reader
/// refuses, `dotnet.rs` 60-72 being an LLSD document reader it never reaches.
/// `-Infinity` takes the same shape with a sign.
#[test]
fn the_position_components_this_writer_does_not_carry_are_named() {
    // component, what the assembly wrote, what this writer answers.
    let rows: [(f32, &str, &str); 8] = [
        (1e-5, "1E-05", "1e-05"),
        (-4.371139e-8, "-4.371139E-08", "-4.371139e-08"),
        // The smallest positive subnormal, `float.Epsilon` in the assembly's own
        // spelling and not `f32::EPSILON`, which is 2^-23 and a different value.
        (f32::from_bits(1), "1E-45", "1e-45"),
        (f32::MAX, "3.4028235E+38", "3.4028235e+38"),
        (f32::MIN, "-3.4028235E+38", "-3.4028235e+38"),
        // The notation window's edge, beside the 1e8 the test above carries: the
        // digits agree and the notation does not, the assembly turning scientific
        // at an exponent of 9 for a `Single` where a `Double` turns at 17.
        (1e9, "1E+09", "1000000000"),
        (1234567890.0, "1.234568E+09", "1234568000"),
        (f32::INFINITY, "Infinity", "\u{1e}"),
    ];
    for (component, pin, here) in rows {
        assert_eq!(
            position_real_text(component),
            here,
            "the assembly wrote {pin} for {component} and this writer changed"
        );
    }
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
    let chat = quiet(gate(""), &region, &caps);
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

// ---------------------------------------------------------------------------
// Q754's fan-out: `SendMessageToGroup` (289-427) and the delivery at 584.
//
// Every expectation below names the line of
// `Addons/OpenSim.Addons.Groups/GroupsMessagingModule.cs` at Pin10
// `7dbaf74dd6d4c520d31875b7e37a31fade29323a` that produced it. None of them is
// a round trip through Ferroan's own encoder: the book records *who* 584 reached
// and *which* of the thirteen fields, and the bytes those fields become are
// witnessed once elsewhere, by `ferroan_client`'s
// `the_captured_csharp_instant_message_is_the_packet_the_door_builds` against a
// C# standalone's own 191-byte datagram.
// ---------------------------------------------------------------------------

/// The row's closing clause: "a session message delivered to an online member in
/// this process."
///
/// The recipient has to be in the invited list for this to be 584 and not 582's
/// `AddAgentToSession`: 579 asks it, and the pin's own comment at 581-582 says
/// that path "actually sends the message too" — through 616-640's
/// `ChatterboxInvitation` element, which is queued to the recipient's event
/// queue and is not a delivery 584 makes, so this book records nothing for it.
/// So both parties open the session first, as viewers do, and the line then goes
/// to the sender at 344 and to the member at 418.
#[tokio::test]
async fn a_session_line_reaches_an_online_member_in_this_process() {
    let region = seeded_with(CHAT_ROLE).await;
    let caps = seated(&[member(), owner()]);
    let (chat, book) = seamed(gate(""), &region, &caps);
    book.seat_online(&[member(), owner()]);
    assert_eq!(
        chat.on_instant_message(member(), &start(member(), east()))
            .await,
        Outcome::Started,
        "the sender did not open the session"
    );
    assert_eq!(
        chat.on_instant_message(owner(), &start(owner(), east()))
            .await,
        Outcome::Started,
        "the member did not open the session"
    );

    assert_eq!(
        chat.on_instant_message(member(), &sent(member(), member(), east(), Vec::new()))
            .await,
        Outcome::Line,
        "685-724 did not run to its end"
    );
    // 341-344 first, then 350-421.
    let delivered = book.delivered();
    assert_eq!(
        delivered[0],
        member(),
        "344 did not send to self first of all"
    );
    assert!(
        delivered[1..].contains(&owner()),
        "the online member was not reached: {delivered:?}"
    );
    assert_eq!(
        delivered.len(),
        2,
        "somebody else was reached: {delivered:?}"
    );
    region.finish().await;
}

/// The capture the refusal's readout test installs. Each module in this crate
/// carries its own copy and none is exported, the way `attachment_save.rs`'s and
/// `grid.rs`'s do.
struct CapturedLines(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for CapturedLines {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for CapturedLines {
    type Writer = CapturedLines;

    fn make_writer(&'a self) -> CapturedLines {
        CapturedLines(Arc::clone(&self.0))
    }
}

/// 418's own outcome for a member the region could not hand the packet to:
/// logged and skipped, and the loop goes on to the next member.
///
/// The log is the observable and not a detail. [`Delivery`] answers `Err` in
/// production for one reason, the region's delivery budget being held, and the arm
/// that reacts carries no state: `deliver` returns nothing and 350's loop discards
/// `process_line`'s `Outcome`, so no change inside that arm can stop the fan-out,
/// and a test reading only who was delivered would stay green with the arm cut out
/// entirely. What the arm does is say so, and saying so is the pin's own outcome.
/// So the warning naming the member is asserted, which is what reddens when the
/// arm loses its log, and the delivery after it is asserted beside it, which is
/// what reddens when the arm grows a way to stop.
///
/// Three members and not two, because with two the refused one is the last and
/// "goes on" has nothing to go on to. The three are seated, online and invited
/// for the reasons `a_member_whose_roles_lack_join_chat_is_skipped` gives: 388
/// and 571 both test the registry's presence, 316-319 filters before the loop
/// runs, and an uninvited member takes 582's branch and is queued an invitation
/// instead of delivered a line, which would leave the refusal untested twice over.
///
/// [`RecordingDelivery`] stands in for [`FrameDelivery`] because the real one
/// answers `Err` for one reason only, `region.group-chat-deliveries`'s 4096
/// places all being held, and a fan-out cuts at 1024 so one line cannot hold
/// them. `a_frame_that_does_not_read_holds_every_place_and_one_past_it_is_refused`
/// drives the real delivery to that refusal and reads the report off the counter,
/// and this drives the arm beside it, the two together being the whole of the
/// path from an exhausted budget to a line that still reaches its other members.
#[tokio::test]
async fn a_refused_delivery_does_not_stop_the_line_for_the_rest() {
    let region = seeded_with(&format!("{CHAT_ROLE}\n{CHAT_ROLE_THREE}")).await;
    let caps = seated(&[member(), owner(), stranger()]);
    let (chat, book) = seamed(gate(""), &region, &caps);
    book.seat_online(&[member(), owner(), stranger()]);
    for agent in [member(), owner(), stranger()] {
        assert_eq!(
            chat.on_instant_message(agent, &start(agent, east())).await,
            Outcome::Started,
            "{agent} did not open the session, so 582 would queue an invitation for it"
        );
    }

    // The first of the two the loop walks is refused. The order is the store's
    // own, which 350's loop walks and which the pin walks the same way, and it is
    // asserted rather than assumed: were the order to change, a refusal of the
    // last member would leave every assertion below true of a fan-out that had
    // stopped at the first, and this test would pass while witnessing nothing.
    book.refuse_delivery(&[owner()]);

    let lines = Arc::new(Mutex::new(Vec::<u8>::new()));
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::DEBUG)
        .with_writer(CapturedLines(Arc::clone(&lines)))
        .finish();
    let _guard = ferroan_testkit::log_capture::set_default(subscriber);

    assert_eq!(
        chat.on_instant_message(member(), &sent(member(), member(), east(), Vec::new()))
            .await,
        Outcome::Line,
        "685-724 did not run to its end"
    );
    drop(_guard);

    // 344 first, then 350-421 skipping the sender at 352.
    assert_eq!(
        book.attempted(),
        vec![member(), owner(), stranger()],
        "the loop did not reach every online member, so a refusal stopped it"
    );
    let delivered = book.delivered();
    assert_eq!(
        delivered,
        vec![member(), stranger()],
        "the member after the refused one was not delivered, or the refused one was: {delivered:?}"
    );

    let text = String::from_utf8_lossy(
        &lines
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone(),
    )
    .into_owned();
    let warned: Vec<&str> = text
        .lines()
        .filter(|line| line.contains("could not be delivered to"))
        .collect();
    assert_eq!(
        warned.len(),
        1,
        "418's readout is one warning per refused member and no more: {text}"
    );
    assert!(
        warned[0].contains(&owner().to_string()),
        "the warning does not name the member the packet could not reach: {}",
        warned[0]
    );
    region.finish().await;
}

/// The row's own refusal: "A member whose roles lack JoinChat is skipped (372)."
///
/// Three things have to be true for 372 to be the only thing that can stop this
/// delivery, and the test says each of them out loud:
///
/// * the member is **invited**, because 582's `AddAgentToSession` — the path an
///   uninvited member takes — does not deliver at this pin, so an uninvited
///   member would be skipped twice over and the test would stay green with 372
///   cut out. The invited state is put there by 560-562's `SessionAdd`, which at
///   this pin the grid fan-out is the only caller of (TB444): `im.dialog` is
///   never assigned on a viewer packet, so 13 cannot arrive from one. The state
///   372 reads is the same state either way.
/// * the member is **seated**, because 388 and 571 both test `CapsRegistry`'s
///   presence and would skip an agent this region holds no client for.
/// * the member is **online**, because 316-319 filters the list before the loop
///   runs and an offline member never reaches 372.
///
/// The member is not the seeded owner: the owner holds every power
/// (`the_groups_owner_holds_every_power_on_the_seed`), and 372 tests a mask.
#[tokio::test]
async fn a_member_whose_roles_lack_join_chat_is_skipped() {
    let region = seeded_with(&format!("{CHAT_ROLE_ONE}\n{SILENT_MEMBER}")).await;
    let caps = seated(&[member(), stranger()]);
    let (chat, book) = seamed(gate(""), &region, &caps);
    book.seat_online(&[member(), stranger()]);
    // 560-562 for the member 372 will skip, and 659-682 for the sender.
    assert_eq!(
        chat.from_group_session(&packet(DIALOG_SESSION_ADD, stranger(), stranger(), east()))
            .await,
        Outcome::Invited
    );
    assert_eq!(
        chat.on_instant_message(member(), &start(member(), east()))
            .await,
        Outcome::Started
    );
    assert!(
        chat.invited(stranger(), east()),
        "560-562 did not invite, so 372 is not the only thing that can skip"
    );

    assert_eq!(
        chat.on_instant_message(member(), &sent(member(), member(), east(), Vec::new()))
            .await,
        Outcome::Line
    );
    // 372: `member.AgentPowers & (ulong)GroupPowers.JoinChat) == 0` → continue.
    assert_eq!(
        book.delivered(),
        vec![member()],
        "372 did not skip the member whose roles lack JoinChat"
    );
    region.finish().await;
}

/// 352-353 and 341-344, which is what the local store can actually measure.
///
/// The pin's own witness for the self delivery —
/// `ASessionSendForAGroupIsStillDeliveredToTheSender`
/// (`Tests/OpenSim.Region.CoreModules.Tests/Avatar/Groups/Tests/GroupsMessagingSessionSendTests.cs`
/// 143-157) — answers `GetGroupMembers` with an empty list (72-73) and measures
/// `Assert.Single(m_received)`, `Assert.Equal("hello", im.message)` and
/// `Assert.Equal(GroupId.Guid, im.imSessionID)`. That empty list is the fake
/// connector's and not the store's: `SendMessageToGroup` runs only from 723,
/// which 713-718 reached, and `MayChat` needs a membership row for the sender in
/// this very group — and that row *is* a member, because 298's read is
/// `RetrieveMembers(GroupID)` with no other predicate (`SQLiteGroupsData.cs`
/// 88-91). So through a real store the sender is always in the list 301 asks
/// presence about, and the empty-list shape cannot be reached. `docs/found/Q754.md`
/// records the divergence.
///
/// What the store does give is 352-353: the sender is in the list, is asked
/// about, and is delivered to once — at 344 and not again in the loop.
#[tokio::test]
async fn the_sender_is_asked_about_and_delivered_to_once() {
    let region = seeded_with(CHAT_ROLE).await;
    let caps = seated(&[member(), owner()]);
    let (chat, book) = seamed(gate(""), &region, &caps);
    // Only the sender is online, so the one other member cannot stand in for
    // the loop's own skip of them.
    book.seat_online(&[member()]);

    assert_eq!(
        chat.on_instant_message(member(), &sent(member(), member(), east(), Vec::new()))
            .await,
        Outcome::Line
    );
    let asked = book.asked();
    assert_eq!(
        asked.len(),
        1,
        "presence was asked more than once: {asked:?}"
    );
    assert!(
        asked[0].contains(&member()),
        "352-353 skipped the sender before the presence ask, which reads 301's list and not the loop's"
    );
    let delivered = book.delivered();
    assert_eq!(
        delivered.iter().filter(|agent| **agent == member()).count(),
        1,
        "352-353 did not skip the sender in the member loop, so 344's delivery went twice: {delivered:?}"
    );
    assert_eq!(
        delivered,
        vec![member()],
        "somebody else was reached: {delivered:?}"
    );
    let message = book.message(member()).expect("the sender was reached");
    assert_eq!(message.message, "hello", "9133's text did not arrive");
    assert_eq!(
        message.im_session_id,
        east(),
        "326's `im.imSessionID = groupID.Guid` did not arrive"
    );
    region.finish().await;
}

/// 303-319: "In V2 we always only send to online members. Sending to offline
/// members is not an option." The ask at 311-312 names every member; 316-319
/// filters the list to the ones presence answered.
#[tokio::test]
async fn a_member_who_is_not_online_is_not_sent() {
    let region = seeded_with(CHAT_ROLE).await;
    let caps = seated(&[member(), owner()]);
    let (chat, book) = seamed(gate(""), &region, &caps);
    // Only the sender is online.
    book.seat_online(&[member()]);
    assert_eq!(
        chat.on_instant_message(member(), &start(member(), east()))
            .await,
        Outcome::Started
    );
    assert_eq!(
        chat.on_instant_message(owner(), &start(owner(), east()))
            .await,
        Outcome::Started
    );

    assert_eq!(
        chat.on_instant_message(member(), &sent(member(), member(), east(), Vec::new()))
            .await,
        Outcome::Line
    );
    // 311: both members were asked about, the store's own two.
    let asked = book.asked();
    assert_eq!(
        asked.len(),
        1,
        "presence was asked more than once: {asked:?}"
    );
    assert_eq!(asked[0].len(), 2, "311 did not ask for every member");
    // 319: only the online one survived the filter.
    assert_eq!(
        book.delivered(),
        vec![member()],
        "an offline member was sent the line"
    );
    region.finish().await;
}

/// 377-384: `hasAgentDroppedGroupChatSession(member.AgentID.ToString(), groupID)`
/// → continue, with the debug line at 379-382. The drop is 564-566's, reached
/// here through `from_group_session` as the grid fan-out reaches it.
#[tokio::test]
async fn a_member_who_dropped_the_session_is_skipped() {
    let region = seeded_with(CHAT_ROLE).await;
    let caps = seated(&[member(), owner()]);
    let (chat, book) = seamed(gate(""), &region, &caps);
    book.seat_online(&[member(), owner()]);
    assert_eq!(
        chat.on_instant_message(owner(), &start(owner(), east()))
            .await,
        Outcome::Started
    );
    assert_eq!(
        chat.from_group_session(&packet(DIALOG_SESSION_DROP, owner(), owner(), east()))
            .await,
        Outcome::Dropped
    );
    assert_eq!(
        chat.on_instant_message(member(), &start(member(), east()))
            .await,
        Outcome::Started
    );

    assert_eq!(
        chat.on_instant_message(member(), &sent(member(), member(), east(), Vec::new()))
            .await,
        Outcome::Line
    );
    assert_eq!(
        book.delivered(),
        vec![member()],
        "377-384 did not skip the member who dropped the session"
    );
    region.finish().await;
}

/// 388's local half: an online member this region holds no client for is not
/// delivered to.
///
/// It is not *skipped* either, which is what this test said before Q755: 389-411
/// hands the line to the region's instant-message sender, once for the region 398
/// names, and the last assertion below is that hand-off. What 388 stops is the
/// local route — 413-419 — and 571 in `ProcessMessageFromGroupSession`, the arm
/// every delivery goes through, asks the same question again, so cutting 388 out
/// alone still delivers nothing here. What the test isolates is that duplication
/// rather than either check on its own: it asserts 389-411's hand-off and the
/// absence of a delivery in one run, so a reader can see that neither route
/// carried the line. It was the only test in the file with an online member
/// nobody is seated for when Q754 wrote it, which is why it was the only one that
/// could see 662 answer `Absent` where 388 had answered "skip"; Q755's forward
/// tests seat such a member too, and each asserts its own hand-off instead.
///
/// The member is invited first, through 560-562 as the grid fan-out reaches it,
/// so that 579's `AddAgentToSession` is not a second reason they are not reached.
#[tokio::test]
async fn an_online_member_this_region_holds_no_client_for_is_not_sent() {
    let region = seeded_with(CHAT_ROLE).await;
    // The sender is seated and the member is not.
    let caps = seated(&[member()]);
    let (chat, book) = seamed(gate(""), &region, &caps);
    // Both online, so 316-319 lets the member through and 388 is the only stop.
    book.seat_online(&[member(), owner()]);
    assert_eq!(
        chat.from_group_session(&packet(DIALOG_SESSION_ADD, owner(), owner(), east()))
            .await,
        Outcome::Invited
    );
    assert_eq!(
        chat.on_instant_message(member(), &start(member(), east()))
            .await,
        Outcome::Started
    );

    assert_eq!(
        chat.on_instant_message(member(), &sent(member(), member(), east(), Vec::new()))
            .await,
        Outcome::Line
    );
    // 311 asked for both, and 344 reached the sender and nobody else.
    assert_eq!(book.asked()[0].len(), 2, "311 did not ask for every member");
    assert_eq!(
        book.delivered(),
        vec![member()],
        "388 delivered to a member this region holds no client for"
    );
    // 389-411: the same member, handed to the sender once. `seat_online` stamps
    // this region, so 398 names it and 399's list takes it.
    assert_eq!(
        book.forwarded_to(),
        vec![owner()],
        "389-411 did not hand the line over for the region 398 names"
    );
    region.finish().await;
}

/// 394-403's dedup, and the row's own clause: one message per region that holds
/// online members, and not one per member.
///
/// Two members of East are online and this region holds no client for either.
/// Both rows name [`NORTH`], so 399 already holds it by the time the second is
/// reached and `reallySend` goes false at 400: one hand-off, to the member the
/// loop reached first. [`SOUTH`] is absent from the answer, so nothing else is in
/// the list and the count is one and not two.
#[tokio::test]
async fn a_forward_is_handed_over_once_per_region_and_not_once_per_member() {
    let region = seeded_with(&format!("{CHAT_ROLE}\n{VISITOR}")).await;
    // The sender is seated and neither of the two members the loop reaches is.
    let caps = seated(&[member()]);
    let (chat, book) = seamed(gate(""), &region, &caps);
    book.seat_online_in(&[(owner(), NORTH), (visitor(), NORTH), (member(), REGION)]);

    assert_eq!(
        chat.on_instant_message(member(), &sent(member(), owner(), east(), Vec::new()))
            .await,
        Outcome::Line
    );
    assert_eq!(
        book.forwarded_to(),
        vec![owner()],
        "394-403 handed over one copy per member and not one per region"
    );
    assert_eq!(
        book.delivered(),
        vec![member()],
        "388's local route ran for a member this region holds no client for"
    );
    region.finish().await;
}

/// The same two members on two regions, which is the other half of 399-402: a
/// region the list does not hold yet is added to it and the member is handed a
/// copy, so the count follows the regions and not the members.
#[tokio::test]
async fn two_members_on_two_regions_are_handed_two_copies() {
    let region = seeded_with(&format!("{CHAT_ROLE}\n{VISITOR}")).await;
    let caps = seated(&[member()]);
    let (chat, book) = seamed(gate(""), &region, &caps);
    book.seat_online_in(&[(owner(), NORTH), (visitor(), SOUTH), (member(), REGION)]);

    assert_eq!(
        chat.on_instant_message(member(), &sent(member(), owner(), east(), Vec::new()))
            .await,
        Outcome::Line
    );
    assert_eq!(
        book.forwarded_to(),
        vec![owner(), visitor()],
        "394-403 did not hand over one copy per region the answer names"
    );
    region.finish().await;
}

/// 405-408's copy, field by field, against the line 344 delivered to the sender.
///
/// The two are built from the same two values — the viewer's packet and the one
/// [`Stamp`] — so eleven of the thirteen agree by construction and the test says
/// so rather than assuming it: what it witnesses is that the copy takes every one
/// of them, that 386's recipient is the member and not the sender, and that the
/// thirteenth field is **not** taken from the line. `GridInstantMessage.cs` 68-71
/// re-reads the clock inside the copy constructor, so a forward carries its own
/// instant and not the line's, which is the opposite of 344 and 418 and the one
/// difference between the two builders.
///
/// That difference needs a wait to be visible. Without one the line's stamp and
/// the forward's re-stamp usually land in the same second and a copy would pass
/// for a re-stamp, so 584's first delivery — 344's, which runs before the member
/// loop — is held past a whole-second boundary: the stamp is read at
/// `send_line`'s entry, the delivery is recorded a second and a half later, and
/// the forward is stamped after it. `one_line_is_stamped_once_and_every_recipient_is_told_the_same_instant`
/// holds the other half of the same claim, that 344 and 418 agree.
#[tokio::test]
async fn the_forward_carries_the_twelve_fields_and_its_own_instant() {
    let region = seeded_with(CHAT_ROLE).await;
    let caps = seated(&[member()]);
    let (chat, book) = seamed(gate(""), &region, &caps);
    book.seat_online_in(&[(owner(), NORTH), (member(), REGION)]);
    book.stall_first_delivery(Duration::from_millis(1500));

    assert_eq!(
        chat.on_instant_message(member(), &sent(member(), owner(), east(), vec![7, 8, 9]))
            .await,
        Outcome::Line
    );

    let line = book
        .message(member())
        .expect("344 did not reach the sender");
    let forward = book
        .forwards()
        .into_iter()
        .next()
        .expect("410 was handed nothing");
    assert_eq!(forward.from_agent_id, line.from_agent_id);
    assert_eq!(forward.from_agent_name, line.from_agent_name);
    assert_eq!(forward.dialog, line.dialog);
    assert!(forward.from_group, "327 did not set fromGroup on the copy");
    assert_eq!(forward.message, line.message);
    assert_eq!(forward.im_session_id, line.im_session_id);
    assert_eq!(forward.offline, line.offline);
    assert_eq!(forward.position, line.position);
    assert_eq!(forward.binary_bucket, line.binary_bucket);
    assert_eq!(forward.parent_estate_id, line.parent_estate_id);
    assert_eq!(
        forward.region_id, line.region_id,
        "331's region id is not the copy's"
    );
    assert_eq!(
        forward.to_agent_id,
        owner(),
        "386 did not address the copy to the member"
    );
    assert_ne!(
        forward.timestamp, line.timestamp,
        "405-408 copied the line's instant instead of re-stamping it"
    );
    assert!(forward.timestamp >= line.timestamp);
    region.finish().await;
}

/// [`TransferSender`] is Q331's core and not a second sender, and its one count
/// says which of the two answers a forward met.
///
/// A message the sender finds nobody for is counted; a message the sender
/// *refuses* on one of its bounds is not, because a refusal is Q331's core
/// answering and the grid walk never ran. The second half is the one a mutation
/// can reach: counting every `Err` as well, or every report, would leave the
/// first assertion true and move this one.
#[test]
fn the_sender_counts_what_it_cannot_place_and_not_what_it_refuses() {
    let sender = TransferSender::new();
    sender.send(&GridInstantMessage::new(member(), owner()));
    assert_eq!(
        sender.lost(),
        1,
        "a forward the sender placed nobody for was not counted"
    );

    let refused = GridInstantMessage {
        message: "x".repeat(MESSAGE_BYTE_CAP + 1),
        ..GridInstantMessage::new(member(), owner())
    };
    sender.send(&refused);
    assert_eq!(
        sender.lost(),
        1,
        "a message the sender refused on a bound was counted as undeliverable"
    );
}

/// The hand-off at 410, over the seam the region installs and not over a rig:
/// a viewer's `SessionSend` runs the fan-out, 388 answers absent, 394-403 names a
/// region, and Q331's core is what answers.
///
/// This is the whole of the row's closing clause that a unit test can witness.
/// What it cannot witness is the message leaving the process: the sender's grid
/// walk needs a region table and an XML-RPC client, both of which are the
/// outbound send Q868's row owns, so the count moves and the line stays here.
#[tokio::test]
async fn the_grid_forward_reaches_the_regions_own_sender() {
    let region = seeded_with(CHAT_ROLE).await;
    let caps = seated(&[member()]);
    let book = Arc::new(Seams::default());
    let sender = Arc::new(TransferSender::new());
    let chat = GroupChat::new(
        gate(""),
        region.client(),
        caps.clone(),
        Arc::new(RecordingPresence(Arc::clone(&book))),
        Arc::new(RecordingDelivery(Arc::clone(&book))),
        Arc::new(NoSeams),
        // The coercion to the trait object the other call sites get from a
        // literal argument, written out because the concrete handle is what reads
        // the count below.
        Arc::clone(&sender) as Arc<dyn GridSender>,
        Identity { region_id: REGION },
    );
    book.seat_online_in(&[(owner(), NORTH)]);

    assert_eq!(sender.lost(), 0);
    assert_eq!(
        chat.on_instant_message(member(), &sent(member(), owner(), east(), Vec::new()))
            .await,
        Outcome::Line
    );
    assert_eq!(
        sender.lost(),
        1,
        "410 did not hand the forward to the region's instant-message sender"
    );
    region.finish().await;
}

/// 334-339's three branches, and the name they fill from. The viewer's own
/// bucket wins whenever it carries one; an empty one and a lone zero byte are
/// both "none", and both are answered with `Util.StringToBytes256` of the group's
/// name (338), which the create-update text field encodes as the text and one
/// NUL.
#[tokio::test]
async fn the_bucket_is_the_group_name_when_the_viewer_carries_none() {
    let region = seeded_with(CHAT_ROLE).await;
    let caps = seated(&[member(), owner()]);
    let (chat, book) = seamed(gate(""), &region, &caps);
    book.seat_online(&[member(), owner()]);
    assert_eq!(
        chat.on_instant_message(member(), &start(member(), east()))
            .await,
        Outcome::Started
    );
    assert_eq!(
        chat.on_instant_message(owner(), &start(owner(), east()))
            .await,
        Outcome::Started
    );
    // 336's answer, read off the same connector the module read it from and not
    // typed here: the bucket is 338's `groupInfo.GroupName`.
    let name = region
        .client()
        .group_record(Uuid::nil(), east(), None)
        .await
        .expect("the lookup answers")
        .expect("the seed stores East")
        .group_name;
    assert_eq!(name, "East", "the seed's group name moved");

    for (label, bucket) in [("empty", Vec::new()), ("a lone zero byte", vec![0])] {
        book.delivered.lock().unwrap().clear();
        assert_eq!(
            chat.on_instant_message(member(), &sent(member(), member(), east(), bucket))
                .await,
            Outcome::Line
        );
        let message = book.message(owner()).expect("the member was reached");
        assert_eq!(
            message.binary_bucket,
            b"East\0".to_vec(),
            "334-339 did not fill a {label} bucket from the group's name"
        );
    }
    // The viewer's own bucket is copied byte for byte and never re-encoded.
    book.delivered.lock().unwrap().clear();
    assert_eq!(
        chat.on_instant_message(
            member(),
            &sent(member(), member(), east(), b"Mine\0".to_vec())
        )
        .await,
        Outcome::Line
    );
    assert_eq!(
        book.message(owner())
            .expect("the member was reached")
            .binary_bucket,
        b"Mine\0".to_vec(),
        "334 let the viewer's own bucket be replaced"
    );
    region.finish().await;
}

/// 338's cut and the report it makes. The test above fills a bucket from a
/// four-letter name and so never reaches the bound: nothing there can tell a
/// group whose name is over the cap from one that is not, and nothing counts a
/// hit. This renames East to the text `tools/object-say-oracle` fed the pin's
/// own `Util.StringToBytes256` when it recorded the fixture (`Program.cs` 198,
/// `new string('R', 300) + "/1/2/3"`) and compares what 584 delivered with that
/// fixture's bytes, so the expectation is the pinned C#'s output read off a file
/// and not Ferroan's encoder read back.
///
/// The conversion itself is witnessed twice already — `create_update.rs` 384's
/// own test for the rule and `ferroan-scene`'s instant-message bucket test for
/// the same fixture — and neither of them goes through 338. What this one adds
/// is the wiring: that the fan-out calls the conversion over 336's name and
/// under **this** row's id and route, and that the truncate is reported.
///
/// The name is outside input on the pin's side too: it arrives from the
/// groups service's `GetGroupRecord` at 336 and no cap of the service's own
/// bounds it, which is why the bound exists and why the report is here rather
/// than a silent cut.
#[tokio::test]
async fn a_group_name_past_the_cut_delivers_the_bytes_the_oracle_recorded() {
    let name = "R".repeat(300) + "/1/2/3";
    let region = seeded_with(&format!(
        "{CHAT_ROLE}\nUPDATE os_groups_groups SET Name = '{name}' WHERE \
         GroupID = '00000000-0000-0000-0000-00000000000a';"
    ))
    .await;
    let caps = seated(&[member(), owner()]);
    let (chat, book) = seamed(gate(""), &region, &caps);
    book.seat_online(&[member(), owner()]);
    assert_eq!(
        chat.on_instant_message(member(), &start(member(), east()))
            .await,
        Outcome::Started,
        "the sender did not open the session"
    );
    assert_eq!(
        chat.on_instant_message(owner(), &start(owner(), east()))
            .await,
        Outcome::Started,
        "the member did not open the session"
    );
    // 336's answer carries the long name, read off the same connector the module
    // read it from and not typed here, so the assertion below measures the rename
    // and not the test's own string.
    let stored = region
        .client()
        .group_record(Uuid::nil(), east(), None)
        .await
        .expect("the lookup answers")
        .expect("the seed stores East")
        .group_name;
    assert_eq!(stored, name, "the rename did not reach the group record");

    let recorded = std::fs::read(fixture("object-say/bucket-long.bin"))
        .expect("the oracle's own recording of StringToBytes256 reads");
    assert_eq!(
        (
            recorded.len(),
            recorded.last().copied(),
            recorded.iter().filter(|b| **b == 0).count()
        ),
        (255, Some(0), 1),
        "the fixture is not the 255-byte, one-NUL recording the limit file names"
    );

    let before = limit_hits(ferroan_diag::REGION_GROUP_CHAT_BUCKET, "truncate");
    book.delivered.lock().unwrap().clear();
    assert_eq!(
        chat.on_instant_message(member(), &sent(member(), member(), east(), Vec::new()))
            .await,
        Outcome::Line,
        "685-724 did not run to its end"
    );
    let message = book.message(owner()).expect("the member was reached");
    assert_eq!(
        message.binary_bucket, recorded,
        "338 did not cut the group's name the way the pinned conversion did"
    );
    assert_eq!(
        limit_hits(ferroan_diag::REGION_GROUP_CHAT_BUCKET, "truncate") - before,
        1,
        "the truncate was not reported under region.group-chat-bucket"
    );
    region.finish().await;
}

/// 309-314: the cache. A group whose entry has not expired is answered from
/// `m_usersOnlineCache` and presence is not asked again; 306-308 records what
/// that costs a member who comes online in the meantime.
#[tokio::test]
async fn two_lines_ask_presence_once() {
    let region = seeded_with(CHAT_ROLE).await;
    let caps = seated(&[member(), owner()]);
    let (chat, book) = seamed(gate(""), &region, &caps);
    book.seat_online(&[member(), owner()]);
    assert_eq!(
        chat.on_instant_message(member(), &start(member(), east()))
            .await,
        Outcome::Started
    );
    assert_eq!(
        chat.on_instant_message(owner(), &start(owner(), east()))
            .await,
        Outcome::Started
    );
    assert_eq!(
        chat.on_instant_message(member(), &sent(member(), member(), east(), Vec::new()))
            .await,
        Outcome::Line
    );
    assert_eq!(book.asks(), 1, "the first line did not ask presence");
    assert_eq!(
        chat.on_instant_message(member(), &sent(member(), member(), east(), Vec::new()))
            .await,
        Outcome::Line
    );
    assert_eq!(
        book.asks(),
        1,
        "309-314 asked presence again for a cached group"
    );
    // The second line still reaches both, which is what the cache decides and
    // what it does not.
    assert_eq!(book.delivered().len(), 4, "the second line reached fewer");
    region.finish().await;
}

/// 309-310's expiry, the half of the cache [`two_lines_ask_presence_once`] does
/// not reach. A room that keeps talking hits the cached branch every line and
/// never reaches 313's `Add`, so an entry nothing expires is served forever and
/// the cost 306-308 names — "members coming online will not see all group
/// members until after `m_usersOnlineCacheExpirySeconds` has elapsed" — never
/// elapses, which is the price the pin's own comment names for having a cache at
/// all. The read therefore prunes, and an old entry is a miss like any other;
/// what the cache 309 reads does inside is not cited, because `ExpiringCache` is
/// declared nowhere in the pin's tree. The entry is back-dated and not waited out,
/// because the bound is twenty seconds and no test may sleep it.
#[tokio::test]
async fn an_entry_past_its_twenty_seconds_asks_presence_again() {
    let region = seeded_with(CHAT_ROLE).await;
    let caps = seated(&[member(), owner()]);
    let (chat, book) = seamed(gate(""), &region, &caps);
    book.seat_online(&[member(), owner()]);
    // The two starts are [`two_lines_ask_presence_once`]'s, kept so that the aged
    // entry is the only difference between the two tests: without them 579-582
    // takes the recipient on the first line and 583-584 delivers to them on the
    // second, which would put one delivery in the first line and two in the
    // second and measure the invitation rather than the cache.
    assert_eq!(
        chat.on_instant_message(member(), &start(member(), east()))
            .await,
        Outcome::Started
    );
    assert_eq!(
        chat.on_instant_message(owner(), &start(owner(), east()))
            .await,
        Outcome::Started
    );
    assert_eq!(
        chat.on_instant_message(member(), &sent(member(), member(), east(), Vec::new()))
            .await,
        Outcome::Line
    );
    assert_eq!(book.asks(), 1, "the first line did not ask presence");

    // Age the cached entry past the twenty seconds, keeping the rows 312
    // answered: an entry carrying nobody online would make the ask count below
    // rise for the wrong reason, and the delivery count after it would fall.
    let aged = Instant::now()
        .checked_sub(Duration::from_secs(PRESENCE_CACHE_SECONDS + 1))
        .expect("a monotonic clock older than twenty-one seconds");
    let rows = {
        let online = chat
            .online
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        online
            .entries
            .get(&east())
            .map(|(_, rows)| rows.clone())
            .expect("the first line cached an answer")
    };
    assert!(
        !rows.is_empty(),
        "the presence stand-in answered nobody, so this test measures nothing"
    );
    {
        let mut online = chat
            .online
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        online.entries.insert(east(), (aged, rows));
    }

    assert_eq!(
        chat.on_instant_message(member(), &sent(member(), member(), east(), Vec::new()))
            .await,
        Outcome::Line
    );
    assert_eq!(
        book.asks(),
        2,
        "an entry past PRESENCE_CACHE_SECONDS was served instead of asked again"
    );
    assert_eq!(
        book.delivered().len(),
        4,
        "the line after the re-ask reached fewer than the one before it"
    );
    region.finish().await;
}

/// [`Presence`] answering nothing at all: the pin's connector throws and the
/// module does not catch, so the packet is lost there; Ferroan logs, answers
/// nobody online — 316-319 filters every member out — and still delivers to the
/// sender at 341-344. That asymmetry is the whole of 584's reach on a grid whose
/// presence service is down, and it is the row's closing clause surviving the
/// failure.
#[tokio::test]
async fn a_presence_ask_that_answers_nothing_still_reaches_the_sender() {
    let region = seeded_with(CHAT_ROLE).await;
    let caps = seated(&[member(), owner()]);
    let (chat, book) = seamed(gate(""), &region, &caps);
    book.seat_online(&[member(), owner()]);
    book.fail();
    assert_eq!(
        chat.on_instant_message(member(), &start(member(), east()))
            .await,
        Outcome::Started
    );
    assert_eq!(
        chat.on_instant_message(owner(), &start(owner(), east()))
            .await,
        Outcome::Started
    );

    assert_eq!(
        chat.on_instant_message(member(), &sent(member(), member(), east(), Vec::new()))
            .await,
        Outcome::Line
    );
    assert_eq!(book.asks(), 1, "311-312 did not ask at all");
    assert_eq!(
        book.delivered(),
        vec![member()],
        "341-344 did not deliver to the sender when presence answered nothing"
    );
    region.finish().await;
}

/// The thirteen fields 584 hands over, each to the line of
/// `LLClientView.SendInstantMessage` (1167-1256) or of `SendMessageToGroup`
/// (289-427) that writes it. The two the scene constructor stamps
/// (`GridInstantMessage.cs` 97 and 98) come from the module's `Identity` for the
/// region id and from the estate the frame answers per line for the parent, and
/// the third from the clock (101-102), because the circuit holds the viewer's
/// packet and not the region's `RegionInfo`.
#[tokio::test]
async fn the_delivered_message_carries_the_thirteen_fields() {
    let region = seeded_with(CHAT_ROLE).await;
    let caps = seated(&[member(), owner()]);
    let (chat, book) = seamed(gate(""), &region, &caps);
    book.seat_online(&[member(), owner()]);
    assert_eq!(
        chat.on_instant_message(member(), &start(member(), east()))
            .await,
        Outcome::Started
    );
    assert_eq!(
        chat.on_instant_message(owner(), &start(owner(), east()))
            .await,
        Outcome::Started
    );

    let before = super::unix_seconds();
    assert_eq!(
        chat.on_instant_message(member(), &sent(member(), owner(), east(), Vec::new()))
            .await,
        Outcome::Line
    );
    let message = book.message(owner()).expect("the member was reached");
    // 9132, 9133, 9140, 9143, 9144, 9145: the six the fan-out carries.
    assert_eq!(message.from_agent_name, "Viewer", "9132");
    assert_eq!(message.message, "hello", "9133");
    assert!(message.from_group, "327 and 343 assign fromGroup true");
    assert_eq!(message.offline, 1, "9143 reads the byte as the pin's 1");
    assert_eq!(message.position, [96.0, 128.0, 20.0], "9144");
    assert_eq!(message.binary_bucket, b"East\0".to_vec(), "334-339");
    // 326, 386 and the circuit's own two.
    assert_eq!(message.im_session_id, east(), "326");
    assert_eq!(message.to_agent_id, owner(), "386");
    assert_eq!(message.from_agent_id, member(), "9136");
    assert_eq!(message.dialog, DIALOG_SESSION_SEND, "9134");
    // `GridInstantMessage.cs` 95-102, through the module's identity and clock.
    assert_eq!(message.region_id, REGION, "98");
    assert_eq!(message.parent_estate_id, 1, "97");
    assert!(
        message.timestamp >= before.saturating_sub(2)
            && message.timestamp <= before.saturating_add(2),
        "101-102's timestamp is {} and the clock read {before}",
        message.timestamp
    );
    region.finish().await;
}

/// `region.group-chat-fanout`, and the only bound in this row the pin does not
/// have. `GETGROUPMEMBERS` carries no cap of the service's own
/// (`docs/limits/groups.reply-rows.md`, Q824), so the only bound above the
/// fan-out is the store's `groups.store-rows` — 100,000 rows in one read — and
/// the frame's request channel is unbounded (`frame.rs` 12977-12979). One
/// viewer's `SessionSend` must not become 100,000 packets.
///
/// The cut is reported with `drop_bound`, whose action is `drop`, and the count
/// is read before and after this one test's line: no other test in this file
/// drives a group past the bound, so the difference is this cut and not another
/// lane's.
#[tokio::test]
async fn a_group_past_the_fanout_bound_asks_presence_for_the_cut_list_only() {
    let mut extra = String::from(CHAT_ROLE);
    extra.push_str("INSERT INTO os_groups_membership(GroupID,PrincipalID,SelectedRoleID) VALUES ");
    // The figure `docs/limits/region.group-chat-fanout.md` registers, written out
    // as a literal and not read off `MAX_FANOUT`: the store is seeded from it and
    // the cut is measured against it, so a bound read off the constant moves with
    // it and this test stays green while the registered figure goes unwitnessed —
    // the defect `cdd50d39e3` fixed for `MAX_DELIVERIES`. The assertion ties the
    // two together, so the number is written once and a change to either side has
    // to say so here.
    const BOUND: usize = 1024;
    assert_eq!(
        MAX_FANOUT, BOUND,
        "the fan-out's cut is the figure the limit file registers"
    );
    for index in 0..(BOUND as u32 + 8) {
        if index > 0 {
            extra.push(',');
        }
        let principal = Uuid::from_u128(u128::from(index) + 0x5000_0000);
        extra.push_str(&format!(
            "('{}','{}','00000000-0000-0000-0000-000000000000')",
            east(),
            principal
        ));
    }
    extra.push(';');
    let region = seeded_with(&extra).await;
    let caps = seated(&[member()]);
    let (chat, book) = seamed(gate(""), &region, &caps);

    let before = limit_hits(ferroan_diag::REGION_GROUP_CHAT_FANOUT, "drop");
    assert_eq!(
        chat.on_instant_message(member(), &sent(member(), member(), east(), Vec::new()))
            .await,
        Outcome::Line
    );
    let asked = book.asked();
    assert_eq!(
        asked.len(),
        1,
        "the cut list was asked of presence more than once: {asked:?}"
    );
    assert_eq!(
        asked[0].len(),
        BOUND,
        "the fan-out walked past its bound, or short of it"
    );
    assert_eq!(
        limit_hits(ferroan_diag::REGION_GROUP_CHAT_FANOUT, "drop") - before,
        1,
        "the cut did not report itself"
    );
    region.finish().await;
}

/// The group keys the online cache holds, read off the table itself.
///
/// A bound is witnessed by the state that holds it and not only by the refusal it
/// produces: a refusal is also what a table nothing was ever put into looks like,
/// and the count is what tells the two apart.
fn cached_keys(chat: &GroupChat) -> Vec<Uuid> {
    chat.online
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .entries
        .keys()
        .copied()
        .collect()
}

/// `region.group-chat-presence-cache`, the second of Q754's two bounds and the
/// other one the pin does not have: `m_usersOnlineCache` (74-76) is an
/// `ExpiringCache<UUID, PresenceInfo[]>` unbounded in its keys, so a viewer
/// sending one line into a different group each time grows it without end.
/// Ferroan holds [`MAX_PRESENCE_CACHE`] group keys and refuses the next, and the
/// refusal costs that group nothing a viewer can see: an uncached group is
/// answered exactly as the pin answers a cache miss, by asking presence again
/// (309-314). The stop is `Action::Refuse` and soft for that reason, and not
/// `drop_bound` as the fan-out's is — nothing is dropped here.
///
/// The fill is of the cache and not of the store, and the lines that run the
/// whole path are the five that decide what the test is about. The first version
/// sent a line into each of 257 groups, and that made its verdict a question
/// about the host and not about the bound: 257 lines take about eighty seconds on
/// a CI runner that is running this branch's private-message tests at the same
/// time, the first entries are past [`PRESENCE_CACHE_SECONDS`] by the time the
/// last one arrives, the prune takes them out, and the 257th group is admitted
/// into the room they left instead of being refused — which is what three
/// `checks (windows-latest)` runs came back with, "the group past the bound did
/// not report itself once", left 0, right 1. Twenty seconds and 256 keys are the
/// module's and not the machine's, so neither is left to the machine here.
///
/// Two groups have to exist in the store, because 705-710 refuses a session that
/// is no group and 713-718 refuses a sender who may not chat in it. The 255 that
/// fill the cache need no row: the cache is keyed on the group id and 313's `Add`
/// reads nothing but the table. They are built here and not committed:
/// `fixtures/group-memberships/seed.sql` is the pin's own seed and other rows
/// read it, and two hundred extra rows of a fact only this test reads would not
/// belong in it.
#[tokio::test]
async fn the_online_cache_holds_its_bound_and_asks_again_past_it() {
    // The figure `docs/limits/region.group-chat-presence-cache.md` registers,
    // written out as a literal and not read off `MAX_PRESENCE_CACHE`: the fill
    // below runs over it, the table is read against it and the two groups' lines
    // are refused past it, so a bound read off the constant moves with all three
    // and this test stays green while the registered figure goes unwitnessed. The
    // assertion ties the two together.
    const BOUND: usize = 256;
    assert_eq!(
        MAX_PRESENCE_CACHE, BOUND,
        "the online cache's bound is the figure the limit file registers"
    );
    let zero = "00000000-0000-0000-0000-000000000000";
    // The two groups whose lines run the whole path: the one the cache holds and
    // then ages, and the one that arrives past the bound.
    let held = Uuid::from_u128(0x1_0000);
    let past = Uuid::from_u128(0x1_0001);
    let mut extra = String::new();
    for (index, group) in [held, past].into_iter().enumerate() {
        let role = Uuid::from_u128(0x2_0000 + u128::try_from(index).expect("an index fits"));
        let name = format!("Chat{index:05}");
        // The three UUID columns are written because `_GroupDataToRecord`
        // (`GroupsService.cs` 1164-1186) parses each of them as a UUID and a
        // column left at its `''` default throws: `FounderID`, `InsigniaID` and
        // `OwnerRoleID`. The seed writes all three
        // (`fixtures/group-memberships/seed.sql` 3-4); a group row without them
        // answers no record, and 705-710 refuses the line before the fan-out
        // runs. The first version of this test did not write them and every one
        // of its 257 groups came back `Refused`.
        extra.push_str(&format!(
            "INSERT INTO os_groups_groups(GroupID,Name,FounderID,InsigniaID,OwnerRoleID) \
VALUES ('{group}','{name}','{zero}','{zero}','{zero}');\n\
             INSERT INTO os_groups_roles(GroupID,RoleID,Name,Title,Powers) \
VALUES ('{group}','{role}','{name}','{name}',65536);\n\
             INSERT INTO os_groups_rolemembership(GroupID,RoleID,PrincipalID) \
VALUES ('{group}','{role}','00000000-0000-0000-0000-000000000001');\n\
             INSERT INTO os_groups_membership(GroupID,PrincipalID,SelectedRoleID) \
VALUES ('{group}','00000000-0000-0000-0000-000000000001','{role}');\n"
        ));
    }
    let region = seeded_with(&extra).await;
    let caps = seated(&[member()]);
    let (chat, book) = seamed(gate(""), &region, &caps);
    let before = limit_hits(ferroan_diag::REGION_GROUP_CHAT_PRESENCE_CACHE, "refuse");

    // 255 keys through 313's own `Add`. No line runs and no row is read, so the
    // fill costs the test no host time and cannot expire while it runs, and each
    // key is admitted by the same first-write-wins and bound test the lines below
    // meet. The answer they carry is the empty one nobody is seated online in
    // this test gives, which is the state the 257 lines of the first version left
    // the table in. `0x3_0000` is a range no other test in this file stores.
    for index in 0..(BOUND - 1) {
        let group = Uuid::from_u128(0x3_0000 + u128::try_from(index).expect("an index fits"));
        chat.online_store(group, &[]);
    }
    assert_eq!(
        cached_keys(&chat).len(),
        BOUND - 1,
        "the fill was refused before it reached the bound"
    );

    // The first line: a group with room is asked of presence once and 313's `Add`
    // caches the answer, which leaves the table at its bound.
    assert_eq!(
        chat.on_instant_message(member(), &sent(member(), member(), held, Vec::new()))
            .await,
        Outcome::Line,
        "a group with room in the cache did not reach the fan-out"
    );
    assert_eq!(book.asks(), 1, "the first line did not ask presence");
    assert_eq!(
        cached_keys(&chat).len(),
        BOUND,
        "the line into a group with room did not bring the cache to its bound"
    );
    assert!(
        cached_keys(&chat).contains(&held),
        "the line's own group is not among the keys the table holds"
    );

    // Age that entry past the twenty seconds, back-dated and not waited out, the
    // way `an_entry_past_its_twenty_seconds_asks_presence_again` ages its own.
    let aged = Instant::now()
        .checked_sub(Duration::from_secs(PRESENCE_CACHE_SECONDS + 1))
        .expect("a monotonic clock older than twenty-one seconds");
    let rows = {
        let online = chat
            .online
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        online
            .entries
            .get(&held)
            .map(|(_, rows)| rows.clone())
            .expect("the first line cached an answer")
    };
    {
        let mut online = chat
            .online
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        online.entries.insert(held, (aged, rows));
    }

    // The second line: the aged entry is a miss like any other, so 309-310 asks
    // again — and the key the prune took out is the room 313's `Add` needs, the
    // table having been at its bound. The absence of a refusal is the two
    // together: a group whose entry expired but whose key stayed would be refused
    // here, and one that was never cached would have asked on the first line too.
    assert_eq!(
        chat.on_instant_message(member(), &sent(member(), member(), held, Vec::new()))
            .await,
        Outcome::Line,
        "the line into the aged group did not reach the fan-out"
    );
    assert_eq!(
        book.asks(),
        2,
        "an entry past PRESENCE_CACHE_SECONDS was served instead of asked again"
    );
    assert_eq!(
        limit_hits(ferroan_diag::REGION_GROUP_CHAT_PRESENCE_CACHE, "refuse") - before,
        0,
        "a group whose expired key made room was refused anyway"
    );
    assert_eq!(
        cached_keys(&chat).len(),
        BOUND,
        "the group asked again after its entry expired was not cached a second time"
    );

    // 309-314: a live entry is answered from the cache.
    assert_eq!(
        chat.on_instant_message(member(), &sent(member(), member(), held, Vec::new()))
            .await,
        Outcome::Line
    );
    assert_eq!(
        book.asks(),
        2,
        "309-314 asked presence again for a group the cache holds"
    );

    // The fourth and fifth lines: a group that arrives past the bound is refused,
    // and the refusal costs it nothing a viewer can see — it is not cached, so its
    // next line asks again, which is what the pin does on a miss.
    assert_eq!(
        chat.on_instant_message(member(), &sent(member(), member(), past, Vec::new()))
            .await,
        Outcome::Line,
        "the group past the bound did not reach the fan-out"
    );
    assert_eq!(
        book.asks(),
        3,
        "the group past the bound was answered without asking presence"
    );
    assert_eq!(
        limit_hits(ferroan_diag::REGION_GROUP_CHAT_PRESENCE_CACHE, "refuse") - before,
        1,
        "the group past the bound did not report itself once"
    );
    assert_eq!(
        chat.on_instant_message(member(), &sent(member(), member(), past, Vec::new()))
            .await,
        Outcome::Line
    );
    assert_eq!(book.asks(), 4, "the group past the bound was cached anyway");
    assert_eq!(
        limit_hits(ferroan_diag::REGION_GROUP_CHAT_PRESENCE_CACHE, "refuse") - before,
        2,
        "the second line for the refused group did not report again"
    );
    region.finish().await;
}

// ---------------------------------------------------------------------------
// Q754's fan-out replayed: the five rows `tools/group-chat-oracle` recorded from
// the pin's own module, driven through this crate's path over a store built from
// each row's own membership.
//
// None of it is a round trip. The recipients, their order, the presence ask and
// the bucket's bytes are read off `fixtures/group-chat/session.json`, which the
// oracle wrote from `GroupsMessagingModule` at Pin10, and the store is built
// *from* the same rows — the ids, the powers and the group name are the pin's and
// are never transcribed here. What the pin cannot witness is named in each test
// rather than left implied: the three fields it stamps off its own scene and
// clock, and the six it copies off the viewer's packet.
// ---------------------------------------------------------------------------

/// One role per member, so a row's powers reach the store exactly as the row
/// records them and not as a role its three members happen to share. The ids are
/// this row's own and no seeded one's: `0754…` names Q754 and keeps clear of the
/// `0x1_0000`, `0x2_0000`, `0x3_0000` and `0x5000_0000` ranges the two bound
/// tests above use.
fn fanout_role(index: usize) -> Uuid {
    Uuid::from_u128(
        0x0754_0000_0000_0000_0000_0000_0000_0000 + u128::try_from(index).expect("an index fits"),
    )
}

/// The SQL that puts one recorded row's group into the store: the group, one role
/// per member carrying that member's own powers, and the membership and role
/// membership 298's `RetrieveMembers` and 263's `GetAgentGroupMembership` both
/// read. Built from the row, so the fixture and the store cannot drift apart.
///
/// The three UUID columns are written because `_GroupDataToRecord`
/// (`GroupsService.cs` 1164-1186) parses each as a UUID and a column left at its
/// `''` default throws — the note `the_online_cache_holds_its_bound_and_asks_again_past_it`
/// records, and the reason the first version of that test answered `Refused` for
/// all 257 of its groups.
///
/// `OwnerRoleID` is the nil id on purpose. `powers_of`
/// (`crates/ferroan-services/src/groups/rules.rs` 159-175) answers `ALL_POWERS`
/// to whoever holds the owner role, so naming one would give a row that records
/// powers 0 a member 372 skips and a row that records 65536 one it skips for a
/// reason the row does not state.
fn fanout_sql(row: &Value) -> String {
    let group = row["group"].as_str().expect("the row's group");
    let name = row["group_name"].as_str().expect("the row's group name");
    let sender = row["sender"].as_str().expect("the row's sender");
    let zero = "00000000-0000-0000-0000-000000000000";
    let mut sql = format!(
        "INSERT INTO os_groups_groups(GroupID,Name,FounderID,InsigniaID,OwnerRoleID) \
VALUES ('{group}','{name}','{sender}','{zero}','{zero}');\n"
    );
    for (index, member) in row["members"]
        .as_array()
        .expect("the row's members")
        .iter()
        .enumerate()
    {
        let agent = member["agent"].as_str().expect("the member's agent");
        let powers = member["powers"].as_i64().expect("the member's powers");
        let role = fanout_role(index);
        sql.push_str(&format!(
            "INSERT INTO os_groups_roles(GroupID,RoleID,Name,Title,Powers) \
VALUES ('{group}','{role}','Chat{index}','Chat',{powers});\n\
             INSERT INTO os_groups_membership(GroupID,PrincipalID,SelectedRoleID) \
VALUES ('{group}','{agent}','{role}');\n\
             INSERT INTO os_groups_rolemembership(GroupID,RoleID,PrincipalID) \
VALUES ('{group}','{role}','{agent}');\n"
        ));
    }
    sql
}

/// The fixture's `fanout` rows, with the pin and the dialog byte asserted first.
fn fanout_rows() -> Vec<Value> {
    let path = fixture("group-chat/session.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|error| {
        panic!(
            "{}: {error}. Run `cargo xtask group-chat generate`.",
            path.display()
        )
    });
    let fixture: Value = serde_json::from_str(&text).expect("the fixture parses");
    assert_eq!(fixture["pin"].as_str(), Some(PIN), "the fixture moved pins");
    let rows = fixture["fanout"]
        .as_array()
        .expect("the fixture's fanout rows are an array")
        .clone();
    assert!(!rows.is_empty(), "the oracle recorded no fan-out rows");
    // The dialog byte the rig's `GridInstantMessage` carries and the one this
    // crate's decoder produces from a viewer packet have to be the same byte or
    // every row below drives a dialog the pin never drove.
    for row in &rows {
        assert_eq!(
            row["dialog"].as_u64(),
            Some(u64::from(DIALOG_SESSION_SEND)),
            "the row's dialog is not ferroan-client's SessionSend"
        );
    }
    rows
}

fn row_id(value: &Value, key: &str) -> Uuid {
    let text = value[key]
        .as_str()
        .unwrap_or_else(|| panic!("{key} carries text, not {value}"));
    Uuid::parse_str(text).unwrap_or_else(|error| panic!("{key} is not a UUID: {error}"))
}

fn flag(member: &Value, key: &str) -> bool {
    member[key]
        .as_bool()
        .unwrap_or_else(|| panic!("the member's {key} is a bool, not {member}"))
}

/// The agents of one recorded member list whose `key` is true, in the row's own
/// order. The order matters twice over: 311's ask names them in it and 350-421
/// walks them in it, and `RetrieveMembers` (`crates/ferroan-services/src/groups/store.rs`
/// 296-308) carries no `ORDER BY`, so SQLite answers the rows in the order
/// `fanout_sql` wrote them — the row's own.
fn pick(members: &[Value], agents: &[Uuid], key: &str) -> Vec<Uuid> {
    members
        .iter()
        .zip(agents)
        .filter(|(member, _)| flag(member, key))
        .map(|(_, agent)| *agent)
        .collect()
}

/// The members of one recorded row whose `key` is true, each paired with the
/// region the row says they are on.
///
/// [`pick`] answers one region for all of them, which is right for Q754's five
/// rows and wrong for Q755's two: 398 reads `PresenceInfo.RegionID` off the
/// presence answer and 399-402 dedups the hand-offs on it, so a row that puts two
/// members on one other region and a row that puts them on two have to be seated
/// that way here or the dedup has nothing to read and every member looks like it
/// is on a region of its own.
fn pick_in(members: &[Value], agents: &[Uuid], key: &str) -> Vec<(Uuid, Uuid)> {
    members
        .iter()
        .zip(agents)
        .filter(|(member, _)| flag(member, key))
        .map(|(member, agent)| (*agent, row_id(member, "region")))
        .collect()
}

/// The viewer's `SessionSend` at the six values the rig's `GridInstantMessage`
/// carries, read off the first recorded delivery rather than typed here. One
/// message is built per row from the rig's own constants, so the row that records
/// a delivery witnesses them for all five and the row that records none takes
/// them from it.
///
/// Two of the six are deliberately *not* the pin's. `to_agent` is the group id,
/// which is what the pin's own test sends and what 344 overwrites with the
/// sender's id before the first delivery, so the row witnesses 341-344 instead of
/// assuming it. `bucket` is empty, which is what 334 tests and 338 replaces from
/// the group's name — the bytes the pin's `Util.StringToBytes256` wrote are the
/// point of the comparison below.
fn recorded_send(source: &Value, from: Uuid, group: Uuid) -> GroupChatPacket {
    let line = &source["delivered"][0];
    let position = line["position"].as_array().expect("the position");
    GroupChatPacket {
        dialog: DIALOG_SESSION_SEND,
        from_agent: from,
        to_agent: group,
        session: group,
        from_agent_name: line["from_agent_name"]
            .as_str()
            .expect("the sender's name")
            .to_owned(),
        // 327 and 343 write it, and the viewer's own packet never carries it.
        from_group: false,
        message: line["message"].as_str().expect("the message").to_owned(),
        offline: line["offline"].as_u64().expect("the offline byte") as u8,
        position: [
            position[0].as_f64().expect("the x") as f32,
            position[1].as_f64().expect("the y") as f32,
            position[2].as_f64().expect("the z") as f32,
        ],
        bucket: Vec::new(),
    }
}

/// The row's own record of 713-718's answer, which is the outcome 685-724 has to
/// reach: a sender who may not chat is refused at the gate and 723 never runs, and
/// a sender who may is invited at 721 and hands the line to `SendMessageToGroup`.
fn expected_outcome(row: &Value) -> Outcome {
    if row["sender_may_chat"]
        .as_bool()
        .expect("the row says whether the sender may chat")
    {
        Outcome::Line
    } else {
        Outcome::Refused
    }
}

/// Every recorded row, driven over a store built from it: the recipients and
/// their order, the grid hand-offs and their order, the presence ask, and the
/// outcome.
///
/// The seven rows are the pin's five answers to Q754's closing clause, its one
/// refusal, and Q755's two answers to this row's — and each runs on its own
/// region here for the reason the rig's own doc gives: the pin's tracking
/// dictionaries and its `m_usersOnlineCache` outlive one line, and a row that
/// inherited the last row's state would record a fan-out the pin did not perform.
#[tokio::test]
async fn the_recorded_fanout_reaches_the_agents_the_pin_reached() {
    let rows = fanout_rows();
    assert_eq!(rows.len(), 7, "the oracle records seven fan-out rows");
    for row in &rows {
        let label = row["label"].as_str().expect("the row's label");
        let group = row_id(row, "group");
        let sender = row_id(row, "sender");
        let members = row["members"].as_array().expect("the row's members");
        let agents: Vec<Uuid> = members
            .iter()
            .map(|member| row_id(member, "agent"))
            .collect();

        let region = seeded_with(&fanout_sql(row)).await;
        let caps = seated(&pick(members, &agents, "seated"));
        let (chat, book) = seamed(gate(""), &region, &caps);
        // Each online member on the region the row says they are on, which is
        // `REGION` for Q754's five rows and something else for Q755's two.
        book.seat_online_in(&pick_in(members, &agents, "online"));

        // 560-562 and 564-566, set through the two public methods those branches
        // call, exactly as the rig sets them: at this pin the grid fan-out is the
        // only caller of `SessionAdd` and `SessionDrop` (TB444), because
        // `OnInstantMessage` never assigns `im.dialog` on a viewer packet.
        for (member, agent) in members.iter().zip(&agents) {
            if flag(member, "invited") {
                assert_eq!(
                    chat.from_group_session(&packet(DIALOG_SESSION_ADD, *agent, *agent, group))
                        .await,
                    Outcome::Invited,
                    "{label}: 560-562 did not invite, so 377 and 579 are not the \
                     only things that can decide this row"
                );
            }
            if flag(member, "dropped") {
                assert_eq!(
                    chat.from_group_session(&packet(DIALOG_SESSION_DROP, *agent, *agent, group))
                        .await,
                    Outcome::Dropped,
                    "{label}: 564-566 did not drop, so 377 has nobody to skip"
                );
            }
        }

        let line = recorded_send(&rows[0], sender, group);
        assert_eq!(
            chat.on_instant_message(sender, &line).await,
            expected_outcome(row),
            "{label}: 685-724 did not reach the outcome the pin reached"
        );

        // 344 then 350-421, in the store's order and cut by 352, 355, 372, 377
        // and 388 as the row says they were.
        let reached: Vec<Uuid> = row["delivered"]
            .as_array()
            .expect("the row's deliveries")
            .iter()
            .map(|line| row_id(line, "to_agent"))
            .collect();
        assert_eq!(
            book.delivered(),
            reached,
            "{label}: 344 and 350-421 did not reach what the pin reached"
        );

        // 389-411: one hand-off per region that holds a member this region has no
        // client for, and not one per member. The count and the order are the
        // pin's answer and nothing here re-derives them; 399-402's list is what
        // makes the first of two members on one other region the only hand-off of
        // the pair, and the fixture carries each member's region beside them so a
        // reader can see what the dedup read.
        let forwarded: Vec<Uuid> = row["grid_forwards"]
            .as_array()
            .expect("the row's grid forwards are an array")
            .iter()
            .map(|forward| row_id(forward, "to_agent"))
            .collect();
        assert_eq!(
            book.forwarded_to(),
            forwarded,
            "{label}: 389-411 did not hand over what the pin handed over"
        );

        // 311's ask, which names every member of 298's list and not only the ones
        // 319 lets through — the row that records an offline member still records
        // all three ids in the ask, and that is the witness 316-319 filters after
        // the ask rather than before it.
        let asked = book.asked();
        let recorded_asks = row["presence_asks"]
            .as_array()
            .expect("the row's presence asks");
        assert_eq!(
            asked.len(),
            recorded_asks.len(),
            "{label}: 311 asked presence {} time(s) and the pin asked {}",
            asked.len(),
            recorded_asks.len()
        );
        for (ask, recorded) in asked.iter().zip(recorded_asks) {
            let named: Vec<Uuid> = recorded
                .as_array()
                .expect("an ask is an array of ids")
                .iter()
                .map(|id| {
                    Uuid::parse_str(id.as_str().expect("an id is text"))
                        .expect("it parses as a UUID")
                })
                .collect();
            assert_eq!(ask, &named, "{label}: 311 did not name what the pin named");
        }
        region.finish().await;
    }
}

/// Row one's three deliveries field by field against the pin's own record.
///
/// Four of these are not copies of what went in, and the test says which:
///
/// * `to_agent` — 386 writes the recipient the loop is on. The packet carried the
///   group id there, as the pin's own test sends it.
/// * `from_group` — the viewer's packet carries false and 327 and 343 write true.
/// * `binary_bucket` — the packet carried none and 338 filled it from the group's
///   name with `Util.StringToBytes256`, whose bytes are OpenMetaverse's
///   `Utils.StringToBytes(str, 255)` and are decoded off the row below. This is
///   the one field where a byte-level divergence between the pin and the port
///   would show, and `ferroan_scene`'s `text_field_with` is what writes it here.
/// * `im_session_id` — 326 writes the group's id into the session field.
///
/// The other six are what the viewer's packet carried and `deliver` copies, and
/// the three the pin stamps off its own scene and clock (`region_id`,
/// `parent_estate_id`, `timestamp`) are not comparable at all: the rig had to
/// invent all three, so a fixture row witnesses the rule and not the value.
/// `docs/found/Q754.md` records that.
#[tokio::test]
async fn the_recorded_fanout_line_carries_the_bytes_the_pin_carried() {
    let rows = fanout_rows();
    let row = &rows[0];
    let label = row["label"].as_str().expect("the row's label");
    let group = row_id(row, "group");
    let sender = row_id(row, "sender");
    let members = row["members"].as_array().expect("the row's members");
    let agents: Vec<Uuid> = members
        .iter()
        .map(|member| row_id(member, "agent"))
        .collect();

    let region = seeded_with(&fanout_sql(row)).await;
    let caps = seated(&pick(members, &agents, "seated"));
    let (chat, book) = seamed(gate(""), &region, &caps);
    book.seat_online(&pick(members, &agents, "online"));
    for (member, agent) in members.iter().zip(&agents) {
        if flag(member, "invited") {
            assert_eq!(
                chat.from_group_session(&packet(DIALOG_SESSION_ADD, *agent, *agent, group))
                    .await,
                Outcome::Invited
            );
        }
    }

    let line = recorded_send(row, sender, group);
    assert_eq!(
        chat.on_instant_message(sender, &line).await,
        Outcome::Line,
        "{label}: 685-724 did not run to its end"
    );

    // 338's bytes, decoded off the row: the group's name and one NUL, which is
    // what `Util.StringToBytes256` writes and what `text_field_with` writes. The
    // name is read off the row and not typed, so a group whose name moved fails
    // here and not as a bucket mismatch somewhere else.
    let pin_bucket = base64::engine::general_purpose::STANDARD
        .decode(
            row["delivered"][0]["binary_bucket_base64"]
                .as_str()
                .expect("the row's bucket"),
        )
        .expect("the pin's bucket decodes");
    let mut expected_bucket = row["group_name"]
        .as_str()
        .expect("the row's group name")
        .as_bytes()
        .to_vec();
    expected_bucket.push(0);
    assert_eq!(
        pin_bucket, expected_bucket,
        "the pin's bucket is not the group's name and one NUL, so 338's \
         `Util.StringToBytes256` moved"
    );

    let deliveries = row["delivered"].as_array().expect("the row's deliveries");
    assert_eq!(
        book.delivered().len(),
        deliveries.len(),
        "the fan-out reached {} and the pin reached {}",
        book.delivered().len(),
        deliveries.len()
    );
    let before = super::unix_seconds();
    for recorded in deliveries {
        let to = row_id(recorded, "to_agent");
        let message = book
            .message(to)
            .unwrap_or_else(|| panic!("{label}: {to} was not reached"));
        // 386, then 327 and 343, then 334-339, then 326.
        assert_eq!(message.to_agent_id, to, "386 wrote another recipient");
        assert_eq!(
            message.from_group,
            recorded["from_group"].as_bool().expect("from_group"),
            "327 and 343 did not write fromGroup"
        );
        assert_eq!(
            message.binary_bucket, pin_bucket,
            "334-339 did not fill the bucket with the bytes the pin wrote"
        );
        assert_eq!(
            message.im_session_id,
            row_id(recorded, "im_session_id"),
            "326 did not write the group's id into the session field"
        );
        // 9132-9145: the six the viewer's packet carries and `deliver` copies.
        assert_eq!(
            message.from_agent_id,
            row_id(recorded, "from_agent"),
            "9136"
        );
        assert_eq!(
            message.from_agent_name,
            recorded["from_agent_name"]
                .as_str()
                .expect("the sender's name"),
            "9132"
        );
        assert_eq!(
            message.message,
            recorded["message"].as_str().expect("the message"),
            "9133"
        );
        assert_eq!(
            message.dialog,
            recorded["dialog"].as_u64().expect("the dialog") as u8,
            "9134"
        );
        assert_eq!(
            message.offline,
            recorded["offline"].as_u64().expect("the offline byte") as u8,
            "9143"
        );
        let position = recorded["position"].as_array().expect("the position");
        assert_eq!(
            message.position,
            [
                position[0].as_f64().expect("the x") as f32,
                position[1].as_f64().expect("the y") as f32,
                position[2].as_f64().expect("the z") as f32,
            ],
            "9144"
        );
        // `GridInstantMessage.cs` 95-102 through the module's identity and clock.
        // The rig's `region_id` is its scene's `RegionInfo.RegionID` and its
        // `timestamp` a constant it chose, so neither value is comparable; what
        // is compared is that 328-332 stamps the region's own id rather than
        // leaving the viewer's empty one, and that 101-102 reads the clock.
        assert_eq!(
            message.region_id, REGION,
            "328-332 did not stamp the region"
        );
        assert_ne!(message.region_id, Uuid::nil(), "328-332 left it empty");
        assert_eq!(
            message.parent_estate_id, 1,
            "97 through the module's identity; the rig's 1 is its scene's and \
             the agreement is the rig's constant, not a witness"
        );
        assert!(
            message.timestamp >= before.saturating_sub(2)
                && message.timestamp <= before.saturating_add(2),
            "101-102's timestamp is {} and the clock read {before}",
            message.timestamp
        );
    }
    region.finish().await;
}

/// Q755's two rows, the hand-off at 410 field by field against what the port
/// handed its sender seam.
///
/// 409 builds the copy with `new GridInstantMessage(im, true)`, and
/// `GridInstantMessage.cs` 55-72 names the twelve fields that copy constructor
/// takes off the line it was handed. Every one of the twelve is asserted below
/// against the rig's own record, and the two keys that are not fields of the
/// message are asserted beside them:
///
/// * `timestamp_restamped` — 409 passes `true` for `addTimestamp`, so 70-71
///   throws the line's stamp away and reads the clock. The rig cannot record the
///   value (it is minted per run, and a fixture carrying it would not verify
///   against a second run of the same pin), so it records that the stamp moved,
///   and this test compares the port's stamp against a clock read around the
///   call for the same reason the delivery test above does.
/// * `to_root_only` — 410's third argument, which the interface declares
///   `bool ToRootOnly = false` (`IMessageTransferModule.cs` 49) and 410 leaves
///   at its default. The rig records what the pin passed; the port passes `false`
///   at its one call to `MessageTransfer::send`, and a pin that moved to `true`
///   reddens here rather than passing as a forward nobody asked for.
///
/// What is *not* witnessed is the far end. Ferroan has no outbound XML-RPC
/// region transport yet — Q868's row (P5.114) owns it — so `TransferSender`
/// hands the copy to Q331's sender, which finds no scene and no region to post
/// it to, and `TransferSender::lost` counts that. The fixture witnesses the
/// hand-off; it cannot witness the delivery, and nothing here claims otherwise.
#[tokio::test]
async fn the_recorded_grid_forward_carries_the_bytes_the_pin_carried() {
    let rows = fanout_rows();
    assert_eq!(rows.len(), 7, "the oracle records seven fan-out rows");
    // Q754's five rows hand nothing over — every online member is seated, so 388
    // answers non-null for all of them — and they are the row above's business.
    // These two are the only ones that mark a member online and unseated.
    for row in rows.iter().skip(5) {
        let label = row["label"].as_str().expect("the row's label");
        let group = row_id(row, "group");
        let sender = row_id(row, "sender");
        let members = row["members"].as_array().expect("the row's members");
        let agents: Vec<Uuid> = members
            .iter()
            .map(|member| row_id(member, "agent"))
            .collect();
        let recorded = row["grid_forwards"]
            .as_array()
            .expect("the row's grid forwards are an array");
        assert!(
            !recorded.is_empty(),
            "{label}: the pin handed nothing over on a row that marks a member \
             online and unseated, so 388 answered non-null for them and the rig's \
             seating failed"
        );

        let region = seeded_with(&fanout_sql(row)).await;
        let caps = seated(&pick(members, &agents, "seated"));
        let (chat, book) = seamed(gate(""), &region, &caps);
        book.seat_online_in(&pick_in(members, &agents, "online"));
        for (member, agent) in members.iter().zip(&agents) {
            if flag(member, "invited") {
                assert_eq!(
                    chat.from_group_session(&packet(DIALOG_SESSION_ADD, *agent, *agent, group))
                        .await,
                    Outcome::Invited,
                    "{label}: 560-562 did not invite, so 377 is not the only thing \
                     that can decide this row"
                );
            }
        }

        let line = recorded_send(&rows[0], sender, group);
        assert_eq!(
            chat.on_instant_message(sender, &line).await,
            Outcome::Line,
            "{label}: 685-724 did not run to its end"
        );

        // 338's bytes, decoded off a delivery row and not off a forward: the
        // forward is a copy of the same line and 409 copies `binaryBucket` by
        // reference (66), so the two must agree byte for byte.
        let pin_bucket = base64::engine::general_purpose::STANDARD
            .decode(
                row["delivered"][0]["binary_bucket_base64"]
                    .as_str()
                    .expect("the row's bucket"),
            )
            .expect("the pin's bucket decodes");
        let far = row_id(&members[1], "region");

        let forwards = book.forwards();
        assert_eq!(
            forwards.len(),
            recorded.len(),
            "{label}: 389-411 handed over {} copy(ies) and the pin handed over {}",
            forwards.len(),
            recorded.len()
        );
        let before = super::unix_seconds();
        for (forward, entry) in forwards.iter().zip(recorded) {
            // 386 wrote this before 388 answered null, and 59 copies it.
            assert_eq!(
                forward.to_agent_id,
                row_id(entry, "to_agent"),
                "{label}: 59 did not copy toAgentID"
            );
            assert_eq!(
                forward.from_agent_id,
                row_id(entry, "from_agent"),
                "{label}: 57 did not copy fromAgentID"
            );
            assert_eq!(
                forward.from_agent_name,
                entry["from_agent_name"]
                    .as_str()
                    .expect("the sender's name"),
                "{label}: 58 did not copy fromAgentName"
            );
            assert_eq!(
                forward.dialog,
                entry["dialog"].as_u64().expect("the dialog") as u8,
                "{label}: 60 did not copy dialog"
            );
            assert_eq!(
                forward.from_group,
                entry["from_group"].as_bool().expect("fromGroup"),
                "{label}: 61 did not copy fromGroup"
            );
            assert_eq!(
                forward.message,
                entry["message"].as_str().expect("the message"),
                "{label}: 62 did not copy message"
            );
            assert_eq!(
                forward.im_session_id,
                row_id(entry, "im_session_id"),
                "{label}: 63 did not copy imSessionID"
            );
            assert_eq!(
                forward.offline,
                entry["offline"].as_u64().expect("the offline byte") as u8,
                "{label}: 64 did not copy offline"
            );
            let position = entry["position"].as_array().expect("the position");
            assert_eq!(
                forward.position,
                [
                    position[0].as_f64().expect("the x") as f32,
                    position[1].as_f64().expect("the y") as f32,
                    position[2].as_f64().expect("the z") as f32,
                ],
                "{label}: 65 did not copy Position"
            );
            assert_eq!(
                forward.binary_bucket, pin_bucket,
                "{label}: 66 did not copy binaryBucket, so the far region would be \
                 told a different bucket than this one sent"
            );
            assert_eq!(
                forward.parent_estate_id, 1,
                "{label}: 68 through the module's identity; the rig's 1 is its \
                 scene's and the agreement is the rig's constant, not a witness"
            );
            // 67 copies the *sender's* line, which 328-332 stamped off
            // GetActiveClient(fromAgentID).Scene.RegionInfo — this region's own id
            // and not the recipient's. A forward carrying the far region's id
            // would tell the next region the line was written here, and 399-402's
            // dedup on the far side would then read the wrong region.
            assert_eq!(
                forward.region_id, REGION,
                "{label}: 67 did not copy the sender's line's own region"
            );
            assert_ne!(
                forward.region_id, far,
                "{label}: 67 copied the recipient's region and not the sender's"
            );
            assert!(
                entry["timestamp_restamped"]
                    .as_bool()
                    .expect("the rig records whether the stamp moved"),
                "{label}: the pin forwarded a line still carrying the viewer's own \
                 stamp, so 409's copy constructor did not re-stamp it \
                 (GridInstantMessage.cs 70-71)"
            );
            assert!(
                !entry["to_root_only"]
                    .as_bool()
                    .expect("the rig records 410's third argument"),
                "{label}: the pin asked the sender for the root region alone, and \
                 the port asks for the whole grid"
            );
            assert!(
                forward.timestamp >= before.saturating_sub(2)
                    && forward.timestamp <= before.saturating_add(2),
                "{label}: 409's stamp is {} and the clock read {before}",
                forward.timestamp
            );
        }
        region.finish().await;
    }
}

// ---------------------------------------------------------------------------
// The review's third and fourth FIXes and its second, each with the check that
// reddens on the code before it. None of the four below is a round trip: the
// first reads the clock the module stamps, the second reads the cache 309-314
// keeps, and the third and fourth read a member the store holds under a text.
// ---------------------------------------------------------------------------

/// `LLClientView.cs` 9135 builds **one** `GridInstantMessage` for the line,
/// before `OnInstantMessage` dispatches at 685, and `SendMessageToGroup` hands
/// that same object to both local delivery sites — 344 for the sender and 418
/// for each member — so every viewer a fan-out reaches is told the line was
/// written at one instant. Ferroan's packet carries neither stamped value, so
/// the stamp is a separate value taken at `send_line`'s entry and threaded to
/// both sites; reading the clock inside `deliver` instead told each recipient a
/// different one, and read it after 298 and 312 had run.
///
/// Two waits make both halves of that claim land, and neither half's margin is
/// left to how fast the host runs.
///
/// * 312's ask waits 2.2 s, and the seam records the second that ask began in.
///   A stamp taken at the entry is read before the ask, so it lands in that
///   second or an earlier one; a stamp read after it lands at least two whole
///   seconds past it, because the wait guarantees the clock moved. The
///   assertion compares against that recorded second and not against one the
///   test body reads itself, which would leave a second of the comparison's
///   margin to whatever the host spends between the two reads — and on a
///   machine running other lanes' builds, a second is not free.
/// * 584's first delivery waits 1.1 s, which is more than the clock's resolution.
///   Two readings a second apart cannot be the same whole second, so a
///   per-delivery read reddens the agreement assertion and a single stamp cannot.
///   A shorter wait would leave them equal by luck and the test would pass with
///   the bug in it.
#[tokio::test]
async fn one_line_is_stamped_once_and_every_recipient_is_told_the_same_instant() {
    let region = seeded_with(CHAT_ROLE).await;
    let caps = seated(&[member(), owner()]);
    let (chat, book) = seamed(gate(""), &region, &caps);
    book.seat_online(&[member(), owner()]);
    assert_eq!(
        chat.on_instant_message(member(), &start(member(), east()))
            .await,
        Outcome::Started,
        "the sender did not open the session"
    );
    assert_eq!(
        chat.on_instant_message(owner(), &start(owner(), east()))
            .await,
        Outcome::Started,
        "the member did not open the session"
    );
    // Set after the two starts, so neither of them can be the ask the wait is
    // aimed at: 659-682 asks for a group record and not for presence.
    book.stall_first_ask(Duration::from_millis(2200));
    book.stall_first_delivery(Duration::from_millis(1100));

    assert_eq!(
        chat.on_instant_message(member(), &sent(member(), owner(), east(), Vec::new()))
            .await,
        Outcome::Line,
        "685-724 did not run to its end"
    );

    let delivered = book.delivered();
    assert_eq!(
        delivered,
        vec![member(), owner()],
        "344 and 418 did not both run in the pin's order"
    );
    let stamps: Vec<u32> = book
        .messages()
        .iter()
        .map(|message| message.timestamp)
        .collect();
    assert_eq!(
        stamps[0], stamps[1],
        "9135's one message became two instants: {stamps:?}"
    );
    let ask_second = book
        .first_ask_second()
        .expect("312 was asked, so the seam recorded the second its ask began in");
    assert!(
        stamps[0] <= ask_second,
        "the stamp is {} and 312's first ask began in second {ask_second}, so \
         the stamp was read after the ask that ran 2.2 s and not at the line's \
         receipt",
        stamps[0]
    );
    region.finish().await;
}

/// The estate parent is read **per line**, off the live frame, and not once per
/// region start.
///
/// `GridInstantMessage.cs` 97 stamps `ParentEstateID` off
/// `scene.RegionInfo.EstateSettings.ParentEstateID` in the constructor, and
/// `LLClientView.cs` 9135 builds one message per line before
/// `OnInstantMessage` dispatches, so the pin reads the estate's parent as often
/// as a line arrives and an estate whose parent changes is followed on the next
/// line. The frame is asked once here, the way `circuit_dispatch.rs` asked it
/// before this row, and the estate is reloaded between the two lines: the first
/// carries what the frame said when the module was built, and the second must
/// carry what the frame answers now.
///
/// The reload goes through `set_region_info_model`, the door the estate's own
/// write takes, so this is one live region and not a second module.
#[tokio::test]
async fn a_live_estate_reload_between_two_lines_moves_the_second_one() {
    const FIRST: u32 = 41;
    const SECOND: u32 = 77;

    let region = seeded_with(CHAT_ROLE).await;
    let caps = seated(&[member(), owner()]);
    let frame = Arc::new(
        ferroan_scene::TerrainFrame::with_objects(None, Arc::new(vec![]), None)
            .expect("the frame opens"),
    );
    let estate = |parent: u32| ferroan_scene::RegionInfoModel {
        estate: ferroan_scene::EstateInfo {
            parent_estate_id: parent,
            ..Default::default()
        },
        ..Default::default()
    };
    frame
        .set_region_info_model(estate(FIRST))
        .expect("the estate is set")
        .wait()
        .await
        .expect("the frame took the estate");

    // The premise: the frame answers the estate the test set, before any line.
    // Neither constant is the stock default 1, so a module that read the estate
    // anywhere but here cannot reach either.
    let answered = frame
        .region_info_state()
        .expect("the estate is asked")
        .wait()
        .await
        .expect("the frame answers it")
        .0
        .estate
        .parent_estate_id;
    assert_eq!(answered, FIRST, "the frame did not take the estate");

    let book = Arc::new(Seams::default());
    let chat = GroupChat::new(
        gate(""),
        region.client(),
        caps.clone(),
        Arc::new(RecordingPresence(Arc::clone(&book))),
        Arc::new(RecordingDelivery(Arc::clone(&book))),
        Arc::new(FrameEstate::new(Arc::clone(&frame))),
        Arc::new(RecordingSender(Arc::clone(&book))),
        Identity { region_id: REGION },
    );
    book.seat_online(&[member(), owner()]);
    for who in [member(), owner()] {
        assert_eq!(
            chat.on_instant_message(who, &start(who, east())).await,
            Outcome::Started,
            "{who} did not open the session"
        );
    }

    let line = || sent(member(), member(), east(), Vec::new());
    assert_eq!(
        chat.on_instant_message(member(), &line()).await,
        Outcome::Line,
        "the first line did not run to its end"
    );

    frame
        .set_region_info_model(estate(SECOND))
        .expect("the estate is reloaded")
        .wait()
        .await
        .expect("the frame took the reload");

    assert_eq!(
        chat.on_instant_message(member(), &line()).await,
        Outcome::Line,
        "the second line did not run to its end"
    );

    let parents: Vec<u32> = book.messages().iter().map(|m| m.parent_estate_id).collect();
    assert_eq!(parents.len(), 4, "the two lines reached {parents:?}");
    assert_eq!(
        parents[0], FIRST,
        "the first line did not carry the estate the frame answers"
    );
    assert_eq!(
        parents[2], SECOND,
        "the second line still carries {} and not the estate the frame answers \
         now, so the parent is read once per region start and not once per line",
        parents[2]
    );
    assert_eq!(
        parents[3], parents[2],
        "one line told its two recipients two estates: {parents:?}"
    );
    region.finish().await;
}

/// A frame that does not answer the estate, which is the one thing
/// `region_info_state` refuses and the one reason the pin has no case for: it
/// reads the scene it is standing in.
struct SilentEstate;

impl EstateAsk for SilentEstate {
    fn parent_estate(&self) -> Pin<Box<dyn Future<Output = Option<u32>> + Send + '_>> {
        Box::pin(async { None })
    }
}

/// The estate parent the round trip answers, and the two cells that say whether
/// the clock was read before it or after it: `entered` is the second the ask
/// began in and `took` how long the answer was made to wait.
///
/// The cells are `Arc`s because the module holds this ask behind a trait object
/// and `Arc::clone` will not infer the unsize from an expected type, so the test
/// and the module have to be handed the same two cells by [`SlowEstate::seamed`].
#[derive(Default)]
struct SlowEstate {
    entered: Arc<Mutex<Option<u32>>>,
    took: Arc<Mutex<Option<Duration>>>,
}

impl SlowEstate {
    fn entered(&self) -> Option<u32> {
        *self
            .entered
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    fn took(&self) -> Option<Duration> {
        *self
            .took
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    /// This estate behind a trait object, sharing the two cells above.
    fn seamed(&self) -> Arc<dyn EstateAsk> {
        Arc::new(SlowEstate {
            entered: Arc::clone(&self.entered),
            took: Arc::clone(&self.took),
        })
    }
}

/// More than a second, so that an ask beginning at `entered` is answered in a
/// second at least one later: a clock read after the round trip cannot land in
/// the second the round trip began in.
const ESTATE_TAKES: Duration = Duration::from_millis(1500);

/// The estate the round trip answers.
const ESTATE_ANSWER: u32 = 63;

impl EstateAsk for SlowEstate {
    fn parent_estate(&self) -> Pin<Box<dyn Future<Output = Option<u32>> + Send + '_>> {
        // The future borrows `self` for the `'_` the signature already carries,
        // so nothing is cloned into it, and both guards below are dropped before
        // the sleep, which is what keeps the future `Send`.
        Box::pin(async move {
            let began = Instant::now();
            *self
                .entered
                .lock()
                .unwrap_or_else(|poison| poison.into_inner()) = Some(unix_seconds());
            tokio::time::sleep(ESTATE_TAKES).await;
            *self
                .took
                .lock()
                .unwrap_or_else(|poison| poison.into_inner()) = Some(began.elapsed());
            Some(ESTATE_ANSWER)
        })
    }
}

/// The clock is taken on receipt and the estate is asked after it, so the round
/// trip on the frame's own channel does not move the instant a line carries.
///
/// `LLClientView.cs` 9135 builds the message before `OnInstantMessage` dispatches
/// at 9148, and 9146's `addTimestamp` stamps it there, so the pin's instant is
/// the line's arrival and nothing between the arrival and the delivery can move
/// it. The ask here waits more than a second, which is what makes the two orders
/// disagree: read after it, the stamp lands in a second at least one past the one
/// the ask began in.
#[tokio::test]
async fn the_estate_round_trip_does_not_move_the_line_s_instant() {
    let region = seeded_with(CHAT_ROLE).await;
    let caps = seated(&[member(), owner()]);
    let book = Arc::new(Seams::default());
    let slow = SlowEstate::default();
    let estate = slow.seamed();
    let chat = GroupChat::new(
        gate(""),
        region.client(),
        caps.clone(),
        Arc::new(RecordingPresence(Arc::clone(&book))),
        Arc::new(RecordingDelivery(Arc::clone(&book))),
        Arc::clone(&estate),
        Arc::new(RecordingSender(Arc::clone(&book))),
        Identity { region_id: REGION },
    );
    book.seat_online(&[member(), owner()]);
    for who in [member(), owner()] {
        assert_eq!(
            chat.on_instant_message(who, &start(who, east())).await,
            Outcome::Started
        );
    }
    assert_eq!(
        chat.on_instant_message(member(), &sent(member(), member(), east(), Vec::new()))
            .await,
        Outcome::Line
    );

    let took = slow.took().expect("the estate was asked");
    assert!(
        took > Duration::from_secs(1),
        "the round trip took {took:?}, so this test would not tell the two \
         orders apart"
    );
    let entered = slow.entered().expect("the estate recorded its ask");
    let stamps: Vec<u32> = book.messages().iter().map(|m| m.timestamp).collect();
    assert_eq!(stamps.len(), 2, "the line reached {stamps:?}");
    for stamp in &stamps {
        assert!(
            *stamp <= entered,
            "the line is stamped {stamp} and the estate ask began in second \
             {entered} and took {took:?}, so the clock was read after the round \
             trip and not on receipt"
        );
    }
    region.finish().await;
}

/// The line is dropped, and the drop is the whole of it: nothing is delivered and
/// nothing is queued. A session the same module opened still opens, because
/// 659-682 stamps no estate and takes no stamp, so this measures the line path
/// and not the module.
#[tokio::test]
async fn a_frame_that_does_not_answer_the_estate_drops_the_line() {
    let region = seeded_with(CHAT_ROLE).await;
    let caps = seated(&[member(), owner()]);
    let book = Arc::new(Seams::default());
    let chat = GroupChat::new(
        gate(""),
        region.client(),
        caps.clone(),
        Arc::new(RecordingPresence(Arc::clone(&book))),
        Arc::new(RecordingDelivery(Arc::clone(&book))),
        Arc::new(SilentEstate),
        Arc::new(RecordingSender(Arc::clone(&book))),
        Identity { region_id: REGION },
    );
    book.seat_online(&[member(), owner()]);
    for who in [member(), owner()] {
        assert_eq!(
            chat.on_instant_message(who, &start(who, east())).await,
            Outcome::Started,
            "{who} did not open the session, and the estate read is not the \
             module's gate"
        );
    }
    assert_eq!(
        chat.on_instant_message(member(), &sent(member(), member(), east(), Vec::new()))
            .await,
        Outcome::Stopping,
        "a line whose estate the frame refused was not dropped"
    );
    let delivered = book.delivered();
    assert!(
        delivered.is_empty(),
        "a dropped line still delivered to {delivered:?}"
    );
    region.finish().await;
}

/// `ExpiringCache.Add` is **first-write-wins**: `OpenMetaverse.Types/ExpiringCache.cs`
/// 113 answers false and leaves the stored value when the key is live, and 313's
/// `Add(groupID, onlineAgents, m_usersOnlineCacheExpirySeconds)` is that call.
/// Two lines whose cache misses overlap both reach 313, and the two answers can
/// disagree — a member who logged in between the two reads is online in one and
/// not the other — so a late reply that overwrote the first would change who
/// receives every later line for the rest of the cache's twenty seconds.
///
/// The overlap is put here directly rather than raced for. Which of two asks in
/// flight reaches 313 first is the scheduler's, and the rule is about the second
/// insert and not about an order: `online_store` is what 313 runs and
/// `online_lookup` is what 309 runs, so the pair is the whole of 309-314.
#[tokio::test]
async fn the_first_presence_answer_stands_when_two_overlap() {
    let region = seeded_with(CHAT_ROLE).await;
    let caps = seated(&[member(), owner()]);
    let (chat, _book) = seamed(gate(""), &region, &caps);

    let first = vec![PresenceRow {
        user_id: member().to_string(),
        region_id: REGION,
    }];
    let second = vec![
        PresenceRow {
            user_id: member().to_string(),
            region_id: REGION,
        },
        PresenceRow {
            user_id: owner().to_string(),
            region_id: REGION,
        },
    ];
    chat.online_store(east(), &first);
    chat.online_store(east(), &second);
    assert_eq!(
        chat.online_lookup(east()),
        Some(first),
        "313's Add is first-write-wins and the second answer replaced the first"
    );

    // The guard is on the key and not on the cache: a group it does not hold is
    // still filled, which is what keeps this from passing on a cache that
    // refuses every insert.
    let elsewhere = vec![PresenceRow {
        user_id: owner().to_string(),
        region_id: REGION,
    }];
    chat.online_store(no_such_group(), &elsewhere);
    assert_eq!(
        chat.online_lookup(no_such_group()),
        Some(elsewhere),
        "the guard refused a key the cache did not hold"
    );
    region.finish().await;
}

/// The review's second FIX end to end: a member the store holds under a
/// universal user identifier is reached at the avatar its head narrows to.
///
/// 298's member list carries `MemberRecord.agent_id`, which is the store's
/// `PrincipalID` text unchanged (`crates/ferroan-services/src/groups/service.rs`
/// 543), and 311, 319, 372, 386 and 388 all read it. A strict read of that text
/// answers no uuid at all, so before the narrowing the visitor never entered the
/// list 311 asked about and no line of 350-421 could address them.
///
/// The visitor is **invited** before the line, by 560-562's `SessionAdd` and for
/// the reason `a_member_whose_roles_lack_join_chat_is_skipped` gives: 579-582
/// sends a line to a member who has not opened the session through
/// `AddAgentToSession` and not through 584, because there the line's only carrier
/// is the `ChatterboxInvitation` element (619-635), which is queued to the
/// recipient's event queue and is not a delivery 584 makes.
/// That is the review's first FIX and not this one. Leaving the visitor
/// uninvited here measures it instead — the fan-out was watched reaching 388 with
/// the narrowed avatar and then stopping at 579 — so the invite is what keeps this
/// row about the narrowing alone.
#[tokio::test]
async fn a_member_stored_under_a_universal_identifier_is_reached_under_their_avatar() {
    let region = seeded_with(&format!("{CHAT_ROLE}\n{VISITOR}")).await;
    let caps = seated(&[member(), owner(), visitor()]);
    let (chat, book) = seamed(gate(""), &region, &caps);
    book.seat_online(&[member(), owner(), visitor()]);
    assert_eq!(
        chat.on_instant_message(member(), &start(member(), east()))
            .await,
        Outcome::Started
    );
    assert_eq!(
        chat.on_instant_message(owner(), &start(owner(), east()))
            .await,
        Outcome::Started
    );
    assert_eq!(
        chat.from_group_session(&packet(DIALOG_SESSION_ADD, visitor(), visitor(), east()))
            .await,
        Outcome::Invited,
        "the visitor did not open the session, so 579-582 would take the line"
    );
    assert_eq!(
        chat.on_instant_message(member(), &sent(member(), owner(), east(), Vec::new()))
            .await,
        Outcome::Line
    );

    let asked = book.asked();
    assert!(
        asked.iter().flatten().any(|agent| *agent == visitor()),
        "311 did not put the visitor's avatar in the ask: {asked:?}"
    );
    let delivered = book.delivered();
    assert!(
        delivered.contains(&visitor()),
        "418 did not reach the visitor: {delivered:?}"
    );
    assert_eq!(
        delivered.len(),
        3,
        "344 and 418 reached somebody else: {delivered:?}"
    );
    // The narrowed head is what 386 addressed, and not the nil id a refused
    // parse would leave: 319 filters the zero id out, so a member who reached
    // the loop under it would have been skipped there rather than delivered to.
    let reached = book.message(visitor()).expect("the visitor was reached");
    assert_eq!(reached.to_agent_id, visitor(), "386");
    assert_ne!(reached.to_agent_id, Uuid::nil(), "386 addressed the nil id");
    region.finish().await;
}

/// `Util.ParseUniversalUserIdentifier`'s six-argument form (`Util.cs`
/// 3928-4009) as `member_avatar` reads it — the `out uuid` and nothing else —
/// branch by branch, against the code units the pin counts and not the bytes
/// this side holds. The two rows near the end are the pair the form's **bool**
/// refuses without resetting `uuid`, which `ForeignImporter.cs` 52 discards and
/// so keeps the head for.
#[test]
fn the_member_narrows_a_stored_identifier_the_way_the_pin_narrows_it() {
    let head = "00000000-0000-0000-0000-000000000004";
    let avatar = Uuid::from_u128(4);
    // 3932-3938: exactly 36 units is the whole parse.
    assert_eq!(super::member_avatar(head), Some(avatar), "3932-3938");
    assert_eq!(
        super::member_avatar("00000000-0000-0000-0000-00000000004X"),
        None,
        "3934's TryParse"
    );
    // 3940-3947: 37 units is neither the 36 above nor the 38 below, and a
    // 32-unit text is refused here even though `parse_uuid_strict` would take it.
    assert_eq!(super::member_avatar(&format!("{head}x")), None, "3940-3947");
    assert_eq!(
        super::member_avatar("00000000000000000000000000000004"),
        None,
        "3940-3947"
    );
    // 3949-3955: the head must parse.
    assert_eq!(
        super::member_avatar(&format!(
            "{};https://away.example/;Visitor Resident",
            "x".repeat(36)
        )),
        None,
        "3949-3955"
    );
    // A cut through a surrogate pair. The stored text is Rust's and cannot hold a
    // lone surrogate, so the pair is put at units 35 and 36 and it is the head's
    // own cut at 36 that splits it: 35 `a`s and the high half, which
    // `from_utf16_lossy` decodes to one replacement character and no hex parse
    // accepts. The pin reaches the same refusal through `value[..36]`'s cut.
    assert_eq!(
        super::member_avatar(&format!("{}\u{1f600};x;y", "a".repeat(35))),
        None,
        "3949-3955 through a cut surrogate pair"
    );
    // 3957-3972: fewer than two `;` after unit 36 is no id at all.
    assert_eq!(
        super::member_avatar(&format!("{head};https://away.example/")),
        None,
        "3957-3972"
    );
    // The Hypergrid form, and one carrying more separators than 3957-3966 counts:
    // the loop stops at three, so a fourth changes nothing about the head.
    assert_eq!(
        super::member_avatar(&format!("{head};https://away.example/;Visitor Resident")),
        Some(avatar),
        "ForeignImporter.cs 52"
    );
    assert_eq!(
        super::member_avatar(&format!("{head};a;b;c;d")),
        Some(avatar),
        "3957-3966 counts three"
    );
    // 3974-3979 and 3989-4005: the bool is false and `uuid` still holds the head.
    assert_eq!(
        super::member_avatar(&format!("{head};https://away.example/;")),
        Some(avatar),
        "3974-3979"
    );
    assert_eq!(
        super::member_avatar(&format!("{head};https://away.example/; ")),
        Some(avatar),
        "3989-4005"
    );
}

/// One line's packet, for the two tests below that post through
/// [`FrameDelivery`] rather than through the fan-out.
fn delivery_message() -> OutboundMessage {
    OutboundMessage {
        from_agent_id: member(),
        from_agent_name: String::new(),
        to_agent_id: owner(),
        dialog: DIALOG_SESSION_SEND,
        from_group: true,
        message: String::new(),
        im_session_id: east(),
        offline: 0,
        position: [0.0; 3],
        binary_bucket: Vec::new(),
        parent_estate_id: 1,
        region_id: REGION,
        timestamp: 0,
    }
}

/// The region's delivery bound at its own figure, and the one delivery past it
/// (Q754, the manager's ruling's second point: "a frame that does not read,
/// posts until the limit, one refusal reported; let the frame read, and the next
/// line arrives").
///
/// The first half is written as the state that sentence describes and not as a
/// frame that stalls, and the reason is worth recording because it is the reason
/// no test here can stall one: every [`ferroan_scene::TerrainFrame`] constructor
/// spawns the loop that drains the request channel
/// (`crates/ferroan-scene/src/frame/scene_open.rs` 677-700), that channel
/// refuses nothing while the loop lives (`frame.rs` 12977-12979), and the loop
/// drains as fast as the deliveries arrive — so a live frame gives every place
/// back before the next post, and a test that posted at one would read the
/// scheduler rather than the bound. What a stalled loop leaves behind is the
/// places spent by requests it has not reached, and that is what this holds:
/// [`DeliveryBudget::take`] is the acquisition the delivery itself makes, and
/// the place a delivery holds until the loop's `drop(guard)` is this same place.
/// The half that runs against a frame which does read is
/// `the_frame_gives_the_place_back_once_the_packet_is_on_the_recipient_s_feed`.
#[tokio::test]
async fn a_frame_that_does_not_read_holds_every_place_and_one_past_it_is_refused() {
    let frame = Arc::new(
        ferroan_scene::TerrainFrame::with_objects(None, Arc::new(vec![]), None)
            .expect("the frame opens"),
    );
    let budget = DeliveryBudget::new();
    let delivery = FrameDelivery::with_budget(Arc::clone(&frame), budget.clone());
    // The figure `docs/limits/region.group-chat-deliveries.md` registers, written
    // out as a literal and not as `4 * MAX_FANOUT`: that expression is the one
    // `MAX_DELIVERIES` is defined by, so a bound read off it moves with the
    // constant and stays green while the registered figure goes unwitnessed. The
    // assertion below ties the two together, so the number is written once and a
    // change to either side has to say so here.
    const BOUND: usize = 4096;
    assert_eq!(
        MAX_DELIVERIES, BOUND,
        "the region's budget is the figure the limit file registers"
    );
    // Posts until the limit: every place spent by a request the loop has not
    // reached, which is four lines' worth of fan-out and past this region's
    // `MaxAgents` (100 by default, `RegionInfo.cs` 698) by a factor of forty.
    let mut held: Vec<_> = (0..BOUND).filter_map(|_| budget.take()).collect();
    assert_eq!(
        held.len(),
        BOUND,
        "the region's budget holds every one of its {} places",
        BOUND
    );
    let guard = deliveries_guard().await;
    let before = limit_hits(ferroan_diag::REGION_GROUP_CHAT_DELIVERIES, "refuse");
    let refused = delivery.send(owner(), &delivery_message());
    let reported = limit_hits(ferroan_diag::REGION_GROUP_CHAT_DELIVERIES, "refuse") - before;
    assert_eq!(
        refused,
        Err(DeliveryError::NoPermit),
        "one past the limit is refused, and not posted"
    );
    assert_eq!(
        reported, 1,
        "the one refusal is reported once, under its own id"
    );
    // Released before the frame is let read below: that delivery is accepted and
    // reports nothing, so it is not part of what the guard serialises.
    drop(guard);
    // Let the frame read: one place comes back and the next line arrives.
    drop(held.pop());
    assert_eq!(
        delivery.send(owner(), &delivery_message()),
        Ok(()),
        "the next line arrives once a place is free"
    );
}

/// The region's two delivery paths spend from **one** budget and not from one
/// each (Q942's second finding).
///
/// Group chat and the group notice create path each built their own
/// [`FrameDelivery`], and every construction allocates a fresh
/// [`DeliveryBudget`] of [`MAX_DELIVERIES`] places, so a region whose chat had
/// spent all 4,096 could still deliver 4,096 notices. That is the first half of
/// this test, and it is the defect held as a state rather than argued about:
/// chat's budget is spent, chat refuses, and the notice path posts against a
/// region that has none left. The second half is the shape `circuit_dispatch.rs`
/// now builds — one `Arc` handle cloned into both paths, the clone sharing the
/// budget's `Arc<Semaphore>` — and the review's own test of it: exhausting the
/// budget through one path prevents the other from posting.
///
/// The two handles here stand in for the two paths. What makes them one path's
/// figure is the `Arc<DeliveryBudget>` inside, and the review's ask is answered
/// at that seam: `DeliveryBudget::take` is private to this module, so a test that
/// holds every place by hand can only be written here, and the create path's own
/// half of the claim is
/// `the_notice_path_spends_from_the_handle_it_was_given` in the binary's tests.
///
/// Not recorded, and the source is [docs/limits/region.group-chat-deliveries.md](../../../../docs/limits/region.group-chat-deliveries.md),
/// which registers one aggregate for the region and names no per-path figure.
/// [`MAX_DELIVERIES`] is checked against the registered 4096 by the test above
/// and is not repeated here.
#[tokio::test]
async fn one_budget_behind_two_handles_refuses_either_path_when_it_is_spent() {
    let frame = Arc::new(
        ferroan_scene::TerrainFrame::with_objects(None, Arc::new(vec![]), None)
            .expect("the frame opens"),
    );

    // ---- the defect: two constructions, two budgets ----
    let chat_budget = DeliveryBudget::new();
    let chat = FrameDelivery::with_budget(Arc::clone(&frame), chat_budget.clone());
    let notices = FrameDelivery::with_budget(Arc::clone(&frame), DeliveryBudget::new());
    let held: Vec<OwnedSemaphorePermit> = (0..MAX_DELIVERIES)
        .filter_map(|_| chat_budget.take())
        .collect();
    assert_eq!(
        held.len(),
        MAX_DELIVERIES,
        "the region's budget holds every one of its {} places",
        MAX_DELIVERIES
    );
    // The guard starts here and not at the `before` read below. This test drives
    // `region.group-chat-deliveries`'s refusal three times — once per half's `chat`
    // handle and once for the `notices` handle it counts — and the first two are
    // outside the span it measures, so releasing the guard only around that span
    // would still let one of them land inside the other test's window.
    let guard = deliveries_guard().await;
    assert_eq!(
        chat.send(owner(), &delivery_message()),
        Err(DeliveryError::NoPermit),
        "chat, having spent the budget, is refused"
    );
    assert_eq!(
        notices.send(owner(), &delivery_message()),
        Ok(()),
        "the defect, and the reason the two paths now share one handle: the notice \
         path builds its own budget and posts against a region that has none left"
    );
    drop(held);

    // ---- the fix: one handle, cloned into both ----
    let budget = DeliveryBudget::new();
    let delivery: Arc<dyn Delivery> = Arc::new(FrameDelivery::with_budget(
        Arc::clone(&frame),
        budget.clone(),
    ));
    let chat: Arc<dyn Delivery> = Arc::clone(&delivery);
    let notices: Arc<dyn Delivery> = Arc::clone(&delivery);
    let mut held: Vec<OwnedSemaphorePermit> =
        (0..MAX_DELIVERIES).filter_map(|_| budget.take()).collect();
    assert_eq!(held.len(), MAX_DELIVERIES, "every place is held again");
    assert_eq!(
        chat.send(owner(), &delivery_message()),
        Err(DeliveryError::NoPermit),
        "chat is refused, as before"
    );
    let before = limit_hits(ferroan_diag::REGION_GROUP_CHAT_DELIVERIES, "refuse");
    assert_eq!(
        notices.send(owner(), &delivery_message()),
        Err(DeliveryError::NoPermit),
        "exhausted through chat, the notice path posts nothing: one aggregate for \
         the region, not one per path"
    );
    assert_eq!(
        limit_hits(ferroan_diag::REGION_GROUP_CHAT_DELIVERIES, "refuse") - before,
        1,
        "the refusal is reported once, under the region's one id"
    );
    // Released here: the last delivery below is accepted and reports nothing, so it
    // is not part of what the guard serialises.
    drop(guard);
    // And it is the budget and not the handle: one place comes back and the path
    // that was refused posts.
    drop(held.pop());
    assert_eq!(
        notices.send(owner(), &delivery_message()),
        Ok(()),
        "the notice path posts once a place is free"
    );
}

/// Attach a viewer so the frame's delivery is observable. The attach registers
/// the viewer in the scene's registry and `Scene.send` checks nothing but that
/// registry (`frame.rs` 20820-20824), so a packet rides with no presence behind
/// it; this is `attachment_save.rs`'s helper, which the crate's other delivery
/// tests copy.
async fn attached(frame: &ferroan_scene::TerrainFrame, agent: Uuid) -> Arc<ViewerFeed> {
    let feed = frame.new_feed();
    let link = ViewerLink {
        feed: Arc::clone(&feed),
        seeds_sent: Arc::new(AtomicBool::new(false)),
        circuit_open: Arc::new(AtomicBool::new(true)),
        look: Arc::new(AvatarLook {
            outfit: Default::default(),
            first_name: "Chat".to_owned(),
            last_name: "Member".to_owned(),
            title: String::new(),
            visual_params: Vec::new(),
            texture: Vec::new(),
            height: 1.9,
            hover: 0.0,
        }),
        teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
        rights: DeleteRights::default(),
        god: ferroan_scene::GodController::default(),
    };
    frame.attach(agent, link).unwrap().wait().await.unwrap();
    feed
}

/// A delivery guard that reads the recipient's feed at the moment the frame
/// gives it back.
///
/// The place it holds is the one [`DeliveryBudget::take`] hands out and
/// [`FrameDelivery::send`] puts in the request's guard, so what this witnesses
/// is the frame's own arm and not a stand-in for it: the arm cannot tell a
/// region's permit from a permit with a feed reading attached, and the reading
/// is the only way to see the order the two happen in.
struct FeedWitness {
    /// The region's place, held until the body below has read the feed and then
    /// given back by hand.
    place: Option<OwnedSemaphorePermit>,
    feed: Arc<ViewerFeed>,
    seen: Arc<Mutex<Option<usize>>>,
}

impl Drop for FeedWitness {
    fn drop(&mut self) {
        // Taken here and given back at the end of the body, so the order below is
        // the order this states and not the order the struct's fields happen to
        // drop in: the feed is read while the region still holds its place for
        // this delivery, and the place goes back after the read.
        let place = self.place.take();
        let instant = self
            .feed
            .take_avatar_packets(usize::MAX)
            .into_iter()
            .filter(|packet| matches!(packet, AvatarPacket::InstantMessage(_)))
            .count();
        *self
            .seen
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = Some(instant);
        drop(place);
    }
}

/// The place comes back only after the frame handed the packet on (Q754, the
/// ruling's second point: the frame "only drops it after it has handed the
/// packet to the circuit").
///
/// This is the half of the bound that a count cannot witness. The deliveries
/// limit says the place is spent from the post until the loop hands the packet
/// on, and a test that only counts places cannot tell that order from the
/// other one: a guard dropped *before* `scene.send` would give every place back
/// just as readily, and the bound would then be spending places on packets that
/// had not left. So the guard reads the recipient's feed as it is given back,
/// and `Some(1)` below is the packet being there at that moment — `Some(0)` is
/// what the other order leaves.
///
/// The wait is bounded rather than a fixed sleep because the frame delivers on
/// its own thread and the post is not the delivery (`attachment_save.rs`'s note
/// on the same window); it ends the moment the guard has run.
#[tokio::test]
async fn the_frame_gives_the_place_back_once_the_packet_is_on_the_recipient_s_feed() {
    let frame = Arc::new(
        ferroan_scene::TerrainFrame::with_objects(None, Arc::new(vec![]), None)
            .expect("the frame opens"),
    );
    let message = delivery_message();
    let feed = attached(&frame, message.to_agent_id).await;
    let budget = DeliveryBudget::with_total(1);
    let seen = Arc::new(Mutex::new(None));
    let Some(place) = budget.take() else {
        panic!("a budget of one starts with its place free");
    };
    let witness = FeedWitness {
        place: Some(place),
        feed: Arc::clone(&feed),
        seen: Arc::clone(&seen),
    };
    frame
        .send_instant_message(
            message.to_agent_id,
            Box::new(ferroan_scene::instant_message::viewer_message(&message)),
            Some(Box::new(witness)),
        )
        .expect("the open frame takes the delivery");

    let began = Instant::now();
    while seen
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .is_none()
    {
        assert!(
            began.elapsed() < Duration::from_secs(20),
            "the frame never handed the packet on, so the guard never ran"
        );
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
    assert_eq!(
        *seen.lock().unwrap_or_else(|poison| poison.into_inner()),
        Some(1),
        "the packet was on the recipient's feed when the frame gave the place \
         back; a guard dropped before `scene.send` would have read none"
    );
    assert!(
        budget.take().is_some(),
        "the place came back with the packet, so the next line has one to take"
    );
}

/// A closed frame gives its permits back (Q754, the ruling's third sentence).
///
/// The place a delivery holds rides the request as its guard, so both ways a
/// request can end without being answered have to give it back: the channel's
/// own `Err` consumes the request, and a stop drops the requests still queued at
/// `crates/ferroan-scene/src/frame/run.rs` 764's `drop(rx)`. The join in
/// [`ferroan_scene::TerrainFrame`]'s `Drop` makes the *question* deterministic
/// — by the time the last handle is dropped the loop has run and 764 has
/// executed — but not which of the two exits gave the place back: the loop is a
/// thread of its own and may answer the request before it sees the stop.
#[tokio::test]
async fn a_closed_frame_gives_its_place_back() {
    let frame = Arc::new(
        ferroan_scene::TerrainFrame::with_objects(None, Arc::new(vec![]), None)
            .expect("the frame opens"),
    );
    let budget = DeliveryBudget::with_total(1);
    let delivery = FrameDelivery::with_budget(Arc::clone(&frame), budget.clone());
    assert_eq!(
        delivery.send(owner(), &delivery_message()),
        Ok(()),
        "the open frame takes the delivery, and the region's only place rides it"
    );
    frame.stop();
    // Both handles, or the frame's `Drop` does not run and nothing is joined.
    drop(delivery);
    drop(frame);
    assert!(
        budget.take().is_some(),
        "the closed frame gave the place back"
    );
}
