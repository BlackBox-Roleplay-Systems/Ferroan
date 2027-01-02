// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q942's create path, replayed against every case of
//! [fixtures/group-notices/group-notices.txt](../../../../fixtures/group-notices/group-notices.txt)
//! this row owns: 0a-0c, 1a-1d, 2, 3, 4, 5 and 6. **The list of cases not
//! replayed is empty.** The fifteen the fixture holds beyond them are named at the
//! foot of this module with the row that owns each.
//!
//! Twenty-three of the 36 tests below read their expectations out of that file at run
//! time by [`recorded`], [`rig_value`] and [`env_value`] and not transcribed, so a
//! fixture change fails the test rather than passing a stale number. **The other
//! thirteen take theirs from somewhere else** — the C# at the pin, this row's own
//! `docs/limits/` files, or another fixture — because each witnesses a bound, a
//! refusal or a conversion no recorded case holds. The reader is the shape
//! `crates/ferroan-region/src/group_notices.rs`'s own test module carries and is a
//! copy of it: the two are sibling modules of one binary, neither is a helper
//! module the other may reach into, and `AGENTS.md` 8 asks for one file per entry
//! rather than a shared test harness.
//!
//! # What is real and what is a stand-in
//!
//! **The store is real.** Every case opens a copy of
//! `fixtures/db/sqlite/os_groups_Store.db` with
//! `fixtures/group-memberships/seed.sql` and the rig's own rows applied over it,
//! and the connector is the local one, so 433's membership read, 503's write and
//! 515's member list are the service's own SQL and not a recording of it.
//! **The frame is real.** Each agent is arrived and attached, so 524's root read is
//! [`TerrainFrame::seated`] and 526's send lands on a [`ViewerFeed`] this file
//! reads back. **The inventory service is a listener** that records the `METHOD` of
//! every form it is handed, which is what makes `inventory_calls` a witness here
//! and not the absence of one: [`Region::calls`] reads the recording off it and
//! every case holds it to the fixture's own line.
//!
//! Three things the rig recorded are not reproduced, and each is named where it
//! would otherwise be read as a pass.
//!
//! *The datagram bytes.* `wire_N_datagram` and `wire_N_length` are what the pin's
//! `LLClientView` put on the socket. Ferroan's circuit writes that packet from the
//! [`AvatarPacket`] the frame queued, and the two halves are witnessed separately:
//! the alert through [`ferroan_client::agent_alert`], which is the mapping
//! `crates/ferroan-region/src/main.rs` applies, byte for byte against
//! `wire_N_alert_message`; the instant message off the
//! [`ImprovedInstantMessage`] the frame carries, field for field against
//! `wire_N_im_*`. The UDP framing itself is `ferroan_client`'s encoder's business —
//! `LLUDPServer.SendPacketFinal`'s sequence number at `Data[1..4]`, which the
//! fixture's own header says counts the packets that client has already sent, and
//! `header_sequence_at_1` which records it instead of hiding it — and the encoder's
//! own fixture witnesses it.
//!
//! *The walk order.* Case 5's `delivered_order` is `Rig.OrderedClients`: the
//! oracle's `RunNotice` returns
//! `OrderedClients.SelectMany(client => client.InstantMessages)`, so that order is
//! the order the rig built its fake clients and not the order 517 answered them.
//! The store answers `os_groups_membership` through its `(GroupID, PrincipalID)`
//! index, which sorts by principal, so the rig's A, B, C, D, Sender walks here as
//! Sender, A, B, C, D. What the pin walks is whatever its service answered and the
//! fixture fixes no order for it. **No test here asserts a cross-recipient order.**
//! Case 5's five `member_N_*` rows are matched on their own `agent_id`, each
//! carries its own `member_N_verdict`, and each delivered message is witnessed
//! against the `wire_N_*` block whose own `wire_N_to_agent` names that member
//! ([`wire_prefix`]) — so the fixture's destinations are witnesses and its order is
//! not one.
//!
//! *The sender's place in the member list.* Cases 4 and 6 hand the pin a
//! membership of `SendNotices` alone and a member list holding `MemberA` only
//! (oracle `Program.cs` 772-774 and 871-873), so the sender is not in the list the
//! pin walks and `delivered=1` counts `MemberA` alone. A store cannot say that: a
//! sender who passed 433 has a membership row and is therefore a member. Both cases
//! are replayed with the sender holding `SendNotices` and no `ReceiveNotices`,
//! which is the refusal 518 makes for the same reason and gives the same
//! `delivered=1` to the same `MemberA`. Case 5's rig does put the sender in its
//! list — its `member_4` row is the sender, and the oracle's comment at 809-811
//! says the pin does not exclude a sender from its own notice — so that case is
//! replayed as it was built and delivers three.
//!
//! # What this file does not reach
//!
//! *The inbound decode.* `crates/ferroan-client/src/circuit.rs`'s dialog switch is
//! the only reader of `MessageBlock.Dialog` 32, and it sits behind a live circuit's
//! private `handle`, which **this file** cannot reach. What is witnessed here is
//! everything behind it, from [`group_notice_post`] — the post the switch makes —
//! through the service call, the messages to two members and the stored row. The
//! switch is witnessed in `ferroan-client` by
//! `a_group_notice_dialog_posts_the_scene_call`, and the join is witnessed one file
//! further out: `a_group_notice_a_viewer_sends_is_stored_and_reaches_two_members` in
//! `src/main.rs` puts a real viewer's `ImprovedInstantMessage` on a real socket, so
//! the packet is decoded by the switch, dispatched by `circuit_dispatch.rs`, stored
//! by the connector and fanned out to two members who are not the sender, and that
//! test holds the stored row and both members' messages to case 4's own recorded
//! lines.
//!
//! *`notice_sender_created=1` (0a-0c).* The module's `GroupNoticeSender`, whose
//! away queue is 527-531; Q768 (P5.28b) ports it as [`GroupNoticeAway`] in
//! `src/group_notice_away.rs`, and this file replays case 15 over one. What the
//! gate test below opens is a region naming no route, so it builds none — the
//! window `GroupNoticeSender.cs` 84-85's null test covers — and it names the third
//! recorded fact as one it cannot replay.
//!
//! *`attachment_hold_attempted=1` (case 6).* `HoldNoticeAttachment` (685-719),
//! which Q771 (P5.29) owns. The divergence is the three inventory calls the hold
//! would have made — `GetFolder`, `AddFolder` and `AddItem`, which case 6 records
//! in `inventory_calls` and which nothing here asks — and
//! [`case_6_the_delivered_message_carries_the_attachment`] witnesses the stored row
//! against the fixture's own `stored_*` lines while naming those three.
//!
//! Cases 7a, 7b, 8, 9, 10 and 12a-12d are Q767's read side and its list request
//! and reply; 11a-11e are the grid arm in
//! [`ferroan_region::group_notice_delivery`], whose own test module replays them
//! against a fake seam; 13a-13d and 14a-14f are Q760's (P5.26) invitations in
//! `src/group_invites.rs`; and case 15 is Q768's (P5.28b) away queue, replayed here
//! by [`case_15_the_away_queue_takes_the_members_with_no_root`] over a
//! [`Region::open_routed`] and again end to end in `src/main.rs`. None of the
//! fifteen is in this row's set.

use std::sync::atomic::{AtomicBool, AtomicU32};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ferroan_region::grid_send::{GridSendRoute, GridSendSettings};
use ferroan_region::group_chat::{DeliveryBudget, FrameDelivery};
use ferroan_region::group_notice_away::GroupNoticeAway;
use ferroan_scene::instant_message::OutboundMessage;
use ferroan_scene::{
    AvatarLook, AvatarPacket, DeleteRights, Presence, ViewerLink, terse::ViewerFeed,
};
use ferroan_services::groups::MEMBER_VISIBLE;
use uuid::Uuid;

use super::*;

// ---------------------------------------------------------------- the rig

/// The fixture's `rig` block, as identifiers. Every one is an id the oracle chose
/// and then handed the pin; the cases quote them back and
/// [`the_rig_ids_are_the_fixture_s_own`] holds these to the block.
fn rig_group() -> Uuid {
    Uuid::parse_str(&rig_value("group")).expect("the recorded group parses")
}

fn rig_sender() -> Uuid {
    Uuid::parse_str(&rig_value("sender")).expect("the recorded sender parses")
}

/// `rig item`, the item cases 1c, 1d and 6 name in their buckets.
fn rig_item() -> Uuid {
    Uuid::parse_str(&rig_value("item")).expect("the recorded item parses")
}

/// `rig asset_type_value`, 7, the rig's Notecard: what cases 1c, 1d and 6 name and
/// what the pin's own `GetItem` answer carried for them.
fn rig_asset_type() -> i32 {
    rig_value("asset_type_value")
        .parse()
        .expect("the recorded asset type is a number")
}

/// `rig foreign`, the owner case 1c's bucket names.
fn rig_foreign() -> Uuid {
    Uuid::parse_str(&rig_value("foreign")).expect("the recorded foreign id parses")
}

/// Case 5's `member_<index>_agent_id`, read out of the fixture rather than
/// transcribed. The index is the rig's own counter over `rig.Connector.Members`,
/// which the oracle fills in the order at `Program.cs` 816-823.
fn member_agent(index: usize) -> Uuid {
    Uuid::parse_str(recorded("5").value(&format!("member_{index}_agent_id")))
        .unwrap_or_else(|error| panic!("case 5's member {index} is not an identifier: {error}"))
}

/// `MemberA`, the one member cases 4 and 6 deliver to. Case 5's first member row and
/// both cases' `wire_0_to_agent` and `im_to_agent_id` name the same id, which
/// [`the_rig_ids_are_the_fixture_s_own`] holds.
fn member_a() -> Uuid {
    member_agent(0)
}

/// `MemberD`, case 5's `member_3`: accepts notices, holds `ReceiveNotices`, is
/// delivered to, and is the third of the three the fan-out reaches.
fn member_d() -> Uuid {
    member_agent(3)
}

/// Case 15's `member_<index>_agent_id`, read out of the fixture rather than
/// transcribed, for the reason [`member_agent`] is. Index 0, 4 and 5 are case 5's
/// `MemberA`, `MemberC` and `Sender`; 1 to 3 are the rig's three, of which the
/// first two pass 518 and take 528's `else` and the third fails 518's first test.
fn away_agent(index: usize) -> Uuid {
    Uuid::parse_str(recorded("15").value(&format!("member_{index}_agent_id")))
        .unwrap_or_else(|error| panic!("case 15's member {index} is not an identifier: {error}"))
}

/// The role whose mask is the one case 15 records for `index`.
///
/// The five role rows [`RIG`] seeds carry the five unions the oracle builds, so
/// which role a member holds is read out of the fixture and not chosen here, and
/// [`AWAY`] is held to it by [`the_away_seed_is_case_15`]. The comparisons are
/// parenthesised because `==` binds tighter than `|`.
fn away_role(index: usize) -> Uuid {
    let mask: u64 = recorded("15")
        .value(&format!("member_{index}_agent_powers"))
        .parse()
        .expect("the recorded mask is a number");
    let send = env_value("power_send_notices");
    let receive = env_value("power_receive_notices");
    let visible = env_value("power_member_visible");
    if mask == (send | receive | visible) {
        role_all()
    } else if mask == (send | receive) {
        role_send_receive()
    } else if mask == (send | visible) {
        role_send_visible()
    } else if mask == send {
        role_send()
    } else if mask == receive {
        role_receive()
    } else {
        panic!(
            "case 15's member {index} holds the mask {mask}, which is no union of the three \
             bits the fixture's env block names"
        )
    }
}

/// The five role ids this file adds. The fixture's `rig` block names none: the rig
/// hands the pin powers it built as numbers and no role rows at all, so the roles
/// are Ferroan's and only their masks are the pin's.
fn role(unit: u128) -> Uuid {
    Uuid::from_u128(0x76700010_0000_4000_8000_000000000000 | unit)
}

/// `GroupPowers.SendNotices` alone, which cases 1c, 1d, 3, 4 and 6 give the sender
/// (`Membership(Group, (ulong)GroupPowers.SendNotices)`, oracle 561, 572, 762, 773
/// and 872) and which case 5's `MemberC` carries with `MemberVisible`.
fn role_send() -> Uuid {
    role(1)
}

/// `GroupPowers.ReceiveNotices` alone, which cases 4 and 6 give `MemberA`
/// (oracle 774 and 873).
fn role_receive() -> Uuid {
    role(2)
}

/// `SendNotices | ReceiveNotices`, the oracle's `MemberD` and `Sender` rows at
/// 821-822 — case 5's `member_3` and `member_4`, both delivered.
fn role_send_receive() -> Uuid {
    role(3)
}

/// The oracle's `AllPowers()` (2090-2091),
/// `SendNotices | ReceiveNotices | MemberVisible`, which case 5 gives `MemberA`
/// and `MemberB`.
fn role_all() -> Uuid {
    role(4)
}

/// `SendNotices | MemberVisible`, the oracle's `MemberC` at 820: the row that shows
/// `MemberVisible` is not part of 518's filter in either direction.
fn role_send_visible() -> Uuid {
    role(5)
}

/// The rig group's id as text, which every row of the SQL below names.
const GROUP: &str = "76700002-0000-4000-8000-000000000001";

/// The rig group and its five roles, as the store's two tables.
///
/// `OwnerRoleID` is the zero id on purpose. `powers_of` (`GroupRules.cs` 161-175,
/// ported at `crates/ferroan-services/src/groups/rules.rs`) answers
/// `ALL_POWERS` for a principal holding the group's owners role, and a group that
/// named one would hand case 5's `MemberA` and `MemberB` every bit whatever their
/// stored mask — the one figure those two rows record. The zero id matches no held
/// role, so the masks below are the whole answer, and
/// [`the_rig_group_names_no_owners_role`] holds that.
///
/// The name is the rig's own: `Membership(...)` sets `GroupName = "Notice Group
/// One"` (oracle 2093-2100) and the group's name rides on the connector's
/// membership reply. The five `Powers` literals are the fixture's `env` bits and
/// the oracle's unions, and [`the_five_roles_are_the_fixture_s_own_powers`] holds
/// each to them.
///
/// `InsigniaID` and `FounderID` are written although the rig's fake connector
/// carries neither, because `membership_of` parses both as UUIDs
/// (`crates/ferroan-services/src/groups/service.rs`) and the schema's
/// default for a `char(36)` column is the empty string, which does not parse. A
/// group row that left them out would fail the membership read every case depends
/// on, and the failure would arrive as the arm's unregistered-connector exit
/// rather than as the cause.
const RIG: &str = "\
INSERT INTO os_groups_groups(GroupID,Name,InsigniaID,FounderID,OwnerRoleID)
VALUES ('76700002-0000-4000-8000-000000000001','Notice Group One','00000000-0000-0000-0000-000000000000','76700001-0000-4000-8000-000000000001','00000000-0000-0000-0000-000000000000');
INSERT INTO os_groups_roles(GroupID,RoleID,Name,Title,Powers) VALUES
 ('76700002-0000-4000-8000-000000000001','76700010-0000-4000-8000-000000000001','Send','Send',4398046511104),
 ('76700002-0000-4000-8000-000000000001','76700010-0000-4000-8000-000000000002','Receive','Receive',8796093022208),
 ('76700002-0000-4000-8000-000000000001','76700010-0000-4000-8000-000000000003','Send Receive','Send Receive',13194139533312),
 ('76700002-0000-4000-8000-000000000001','76700010-0000-4000-8000-000000000004','Send Receive Visible','Send Receive Visible',153931627888640),
 ('76700002-0000-4000-8000-000000000001','76700010-0000-4000-8000-000000000005','Send Visible','Send Visible',145135534866432);";

/// One membership row: the principal, the role they hold and the member's own
/// choice, which is `os_groups_membership.AcceptNotices` — the value 518's first
/// test reads, and the value Q759 (row P5.24c, lane G) writes through
/// `SetGroupAcceptNotices`. Q759 is not merged into this branch's base, so the
/// reader here is the stored column and not that row's setter; the brief names the
/// reader and [`the_accept_notices_column_is_the_member_s_own_choice`] holds the
/// column to the two verdicts case 5 records.
fn member_sql(principal: &str, held: &str, accept: bool) -> String {
    // `held` is the role the membership row names and is always a full identifier:
    // `membership_of` parses `SelectedRoleID` with `uuid()` (service.rs) and
    // the empty string the schema defaults it to does not parse. A member with no
    // powers at all — case 1b — holds the **zero** role id and no
    // `os_groups_rolemembership` row, which is `held.is_empty()` and answers 0
    // from the other branch.
    format!(
        "INSERT INTO os_groups_membership(GroupID,PrincipalID,SelectedRoleID,AcceptNotices) \
         VALUES ('{GROUP}','{principal}','{held}',{});",
        u8::from(accept)
    )
}

/// The role row that gives a principal `held`. A membership row alone answers
/// `group_powers = 0`, which is `membership_of`'s `held.is_empty()` branch and is
/// what case 1b records — so a case that wants powers holds the role and one that
/// wants none does not.
fn holds(principal: &str, held: &str) -> String {
    format!(
        "INSERT INTO os_groups_rolemembership(GroupID,RoleID,PrincipalID) \
         VALUES ('{GROUP}','{held}','{principal}');"
    )
}

/// One member of the group and the role that gives them their powers, which is the
/// shape every case that reaches the fan-out seeds.
fn member(principal: &str, held: &str, accept: bool) -> String {
    format!(
        "{}{}",
        member_sql(principal, held, accept),
        holds(principal, held)
    )
}

/// The role case 5 gives `member_<index>`: the oracle's `AllPowers()` for its
/// first two members, `SendNotices | MemberVisible` for its third and
/// `SendNotices | ReceiveNotices` for its last two (`Program.cs` 816-823).
fn member_role(index: usize) -> Uuid {
    match index {
        0 | 1 => role_all(),
        2 => role_send_visible(),
        _ => role_send_receive(),
    }
}

/// Case 5's five members, in the rig's order (oracle 816-823) with the rig's
/// accept flags and masks. The sender is last, as the oracle's comment says the pin
/// does not exclude a sender from its own notice.
///
/// The principals and the masks are the fixture's own `member_N_*` rows;
/// [`the_fan_out_seed_is_case_5`] holds each row of this SQL to them.
const FAN_OUT: &str = "\
INSERT INTO os_groups_membership(GroupID,PrincipalID,SelectedRoleID,AcceptNotices) VALUES
 ('76700002-0000-4000-8000-000000000001','76700007-0000-4000-8000-000000000001','76700010-0000-4000-8000-000000000004',1),
 ('76700002-0000-4000-8000-000000000001','76700007-0000-4000-8000-000000000002','76700010-0000-4000-8000-000000000004',0),
 ('76700002-0000-4000-8000-000000000001','76700007-0000-4000-8000-000000000003','76700010-0000-4000-8000-000000000005',1),
 ('76700002-0000-4000-8000-000000000001','76700007-0000-4000-8000-000000000004','76700010-0000-4000-8000-000000000003',1),
 ('76700002-0000-4000-8000-000000000001','76700001-0000-4000-8000-000000000001','76700010-0000-4000-8000-000000000003',1);
INSERT INTO os_groups_rolemembership(GroupID,RoleID,PrincipalID) VALUES
 ('76700002-0000-4000-8000-000000000001','76700010-0000-4000-8000-000000000004','76700007-0000-4000-8000-000000000001'),
 ('76700002-0000-4000-8000-000000000001','76700010-0000-4000-8000-000000000004','76700007-0000-4000-8000-000000000002'),
 ('76700002-0000-4000-8000-000000000001','76700010-0000-4000-8000-000000000005','76700007-0000-4000-8000-000000000003'),
 ('76700002-0000-4000-8000-000000000001','76700010-0000-4000-8000-000000000003','76700007-0000-4000-8000-000000000004'),
 ('76700002-0000-4000-8000-000000000001','76700010-0000-4000-8000-000000000003','76700001-0000-4000-8000-000000000001');";

/// Case 15's six members and their six role rows, in the order the rig's connector
/// answers them. The first, fifth and sixth are case 5's `MemberA`, `MemberC` and
/// `Sender`; the three `7670000e` ids are the ones Q768's case adds, and the rig
/// builds no client for any of the three and holds no presence under any of them,
/// which is the whole of what 524's walk reads.
///
/// Each row names the role whose mask the fixture records for that member, so the
/// SQL and the record cannot drift apart: [`the_away_seed_is_case_15`] holds every
/// row to the `member_N_*` lines and to [`away_role`]. `OwnerRoleID` is the zero id
/// for the reason [`RIG`]'s doc gives.
///
/// The three `e` runs are **lowercase**, which is the form `Uuid::to_string` renders
/// them in and the form the fixture records them in — `away_agents` is
/// `7670000e-…`, not `7670000E-…`. [`FAN_OUT`]'s ids carry no letter and so never
/// showed it, and the seed test compares a literal, so an uppercase run here would
/// have reddened the seed and nothing else: the store reads `PrincipalID` as text
/// and hands it to `member_avatar`, which parses it either way.
const AWAY: &str = "\
INSERT INTO os_groups_membership(GroupID,PrincipalID,SelectedRoleID,AcceptNotices) VALUES
 ('76700002-0000-4000-8000-000000000001','76700007-0000-4000-8000-000000000001','76700010-0000-4000-8000-000000000004',1),
 ('76700002-0000-4000-8000-000000000001','7670000e-0000-4000-8000-000000000001','76700010-0000-4000-8000-000000000003',1),
 ('76700002-0000-4000-8000-000000000001','7670000e-0000-4000-8000-000000000002','76700010-0000-4000-8000-000000000004',1),
 ('76700002-0000-4000-8000-000000000001','7670000e-0000-4000-8000-000000000003','76700010-0000-4000-8000-000000000004',0),
 ('76700002-0000-4000-8000-000000000001','76700007-0000-4000-8000-000000000003','76700010-0000-4000-8000-000000000005',1),
 ('76700002-0000-4000-8000-000000000001','76700001-0000-4000-8000-000000000001','76700010-0000-4000-8000-000000000003',1);
INSERT INTO os_groups_rolemembership(GroupID,RoleID,PrincipalID) VALUES
 ('76700002-0000-4000-8000-000000000001','76700010-0000-4000-8000-000000000004','76700007-0000-4000-8000-000000000001'),
 ('76700002-0000-4000-8000-000000000001','76700010-0000-4000-8000-000000000003','7670000e-0000-4000-8000-000000000001'),
 ('76700002-0000-4000-8000-000000000001','76700010-0000-4000-8000-000000000004','7670000e-0000-4000-8000-000000000002'),
 ('76700002-0000-4000-8000-000000000001','76700010-0000-4000-8000-000000000004','7670000e-0000-4000-8000-000000000003'),
 ('76700002-0000-4000-8000-000000000001','76700010-0000-4000-8000-000000000005','76700007-0000-4000-8000-000000000003'),
 ('76700002-0000-4000-8000-000000000001','76700010-0000-4000-8000-000000000003','76700001-0000-4000-8000-000000000001');";

// ------------------------------------------------------------- the fixture

/// The fixture, compiled in. `include_str!` and not a read at run time, so a
/// fixture that moves fails the build and not twenty tests.
const FIXTURE: &str = include_str!("../../../../fixtures/group-notices/group-notices.txt");

/// One recorded case, read the way that file's own header says: a
/// `case <id> <title>` line, then `in` and `out` lines of `key=value` pairs whose
/// value runs to the end of the line. An `in` line carries several pairs at once
/// and one of the rig's values holds a space, so a pair ends where the next `key=`
/// begins.
struct Recorded {
    pairs: Vec<(String, String)>,
}

impl Recorded {
    fn value(&self, key: &str) -> &str {
        self.pairs
            .iter()
            .find(|(found, _)| found == key)
            .unwrap_or_else(|| panic!("the recorded case has no {key}"))
            .1
            .as_str()
    }

    fn number(&self, key: &str) -> u32 {
        self.value(key).parse().unwrap_or_else(|error| {
            panic!("the recorded {key} is not a number: {error}");
        })
    }

    fn id(&self, key: &str) -> Uuid {
        Uuid::parse_str(self.value(key))
            .unwrap_or_else(|error| panic!("the recorded {key} is not an identifier: {error}"))
    }

    /// A recorded byte array. The file's header says uppercase hex with no
    /// separator and `-` for an empty or a null one.
    fn bytes(&self, key: &str) -> Vec<u8> {
        let value = self.value(key);
        let value = value.strip_prefix('-').unwrap_or(value);
        assert_eq!(
            value.len() % 2,
            0,
            "the recorded {key} holds an odd digit count"
        );
        value
            .as_bytes()
            .chunks(2)
            .map(|pair| {
                let text = std::str::from_utf8(pair).expect("the recorded hex is ascii");
                u8::from_str_radix(text, 16)
                    .unwrap_or_else(|error| panic!("the recorded {key} is not hex: {error}"))
            })
            .collect()
    }

    fn flag(&self, key: &str) -> bool {
        match self.value(key) {
            "1" => true,
            "0" => false,
            other => panic!("the recorded {key} is neither 1 nor 0: {other}"),
        }
    }

    /// `(empty)` as the rig writes it: the text, or an empty string for a null or
    /// an empty one. Case 4's `stored_attachment_name` is the one that carries it.
    fn empty_or(&self, key: &str) -> String {
        match self.value(key) {
            "(empty)" => String::new(),
            text => text.to_owned(),
        }
    }

    /// A key the case may not carry: the no-attachment cases record no attachment
    /// name or type at all, which is the pin's own shape.
    fn optional(&self, key: &str) -> Option<&str> {
        self.pairs
            .iter()
            .find(|(found, _)| found == key)
            .map(|(_, value)| value.as_str())
    }

    /// A comma-separated call list, which the rig writes `-` for none and the C#
    /// verb names otherwise (`GetAgentGroupMembership`, `AddGroupNotice`,
    /// `GetGroupMembers`, `GetGroupNotice`, `GetItem`). Lowercased, so that it can
    /// be compared with what a Ferroan request actually carried.
    fn calls(&self, key: &str) -> Vec<String> {
        self.value(key)
            .split(',')
            .map(str::trim)
            .filter(|verb| !verb.is_empty() && *verb != "-")
            .map(|verb| verb.to_lowercase())
            .collect()
    }

    /// How many times one verb appears in a call list. Case 5's three
    /// `GetGroupNotice` are the witness that 522 reads once per delivered member
    /// and not once for the walk, and the count is the only figure of that list a
    /// running region can produce.
    fn call_count(&self, key: &str, verb: &str) -> usize {
        self.calls(key)
            .iter()
            .filter(|found| *found == verb)
            .count()
    }
}

fn recorded(name: &str) -> Recorded {
    let mut pairs = Vec::new();
    let mut inside = false;
    for line in FIXTURE.lines() {
        if let Some(rest) = line.strip_prefix("case ") {
            inside = rest == name || rest.starts_with(&format!("{name} "));
            continue;
        }
        if !inside {
            continue;
        }
        // `in` is written with two spaces after it in every case the rig emits, so
        // the body is trimmed and not taken at a fixed offset.
        let Some(body) = line
            .strip_prefix("in ")
            .or_else(|| line.strip_prefix("out "))
            .map(str::trim)
        else {
            continue;
        };
        let mut current: Option<(String, String)> = None;
        for word in body.split(' ') {
            match word.split_once('=') {
                Some((key, value)) => {
                    if let Some(done) = current.replace((key.to_owned(), value.to_owned())) {
                        pairs.push(done);
                    }
                }
                None => {
                    let Some((_, value)) = current.as_mut() else {
                        panic!("a recorded value that begins with a space");
                    };
                    value.push(' ');
                    value.push_str(word);
                }
            }
        }
        if let Some(done) = current {
            pairs.push(done);
        }
    }
    assert!(!pairs.is_empty(), "the fixture holds no case {name}");
    Recorded { pairs }
}

/// One value of the fixture's `rig` block: an input the oracle chose and then
/// handed the pin, which the case's own lines quote back.
fn rig_value(key: &str) -> String {
    block_value("rig ", key)
}

/// One value of the fixture's `env` block as the text the rig wrote it in.
fn env_raw(key: &str) -> String {
    block_value("env ", key)
}

/// One value of the fixture's `env` block: a number measured off the pin's own
/// assembly, which the roles above are built from and no test transcribes.
///
/// Every `env` key this file reads through here is one of the fixture's numeric
/// ones. The block's two text values — `openmetaverse=1.2.0.0` and
/// `module_name=Groups Module V2` — are read by [`env_raw`] and not here.
fn env_value(key: &str) -> u64 {
    env_raw(key)
        .parse()
        .unwrap_or_else(|error| panic!("the recorded {key} is not a number: {error}"))
}

fn block_value(prefix: &str, key: &str) -> String {
    let mut found = FIXTURE
        .lines()
        .filter_map(|line| line.strip_prefix(prefix))
        .filter_map(|body| body.split_once('='))
        .filter(|(name, _)| *name == key)
        .map(|(_, value)| value.to_owned());
    let value = found
        .next()
        .unwrap_or_else(|| panic!("the fixture's {prefix}block has no {key}"));
    assert!(
        found.next().is_none(),
        "the fixture's {prefix}block holds {key} twice"
    );
    value
}

/// The bucket the rig sent: the fifteen `A` bytes `env bucket_prefix_length` and
/// `env bucket_prefix_hex` name, and the LLSD document 464 deserialises.
///
/// Composed and not copied out of a case's `bucket=` hex, and then compared with
/// that hex byte for byte by
/// [`the_bucket_this_builds_is_the_recorded_one`], so the shape below is the shape
/// the pin was handed and not a shape that happens to agree with it.
fn attachment_bucket(item: Uuid, owner: Uuid) -> Vec<u8> {
    let mut bytes = vec![b'A'; env_value("bucket_prefix_length") as usize];
    bytes.extend_from_slice(
        format!(
            "<llsd><map><key>item_id</key><uuid>{item}</uuid>\
             <key>owner_id</key><uuid>{owner}</uuid></map></llsd>"
        )
        .as_bytes(),
    );
    bytes
}

/// The viewer's packet, as `circuit.rs`'s dialog switch hands the region: the
/// fields `LLClientView.cs` 9132-9145 read off the block, with the sender being the
/// circuit's own agent (354) and not a field of it.
fn packet(body: &str, bucket: Vec<u8>) -> ferroan_client::GroupNoticeSendPacket {
    ferroan_client::GroupNoticeSendPacket {
        from_agent: rig_sender(),
        to_group: rig_group(),
        from_agent_name: rig_value("from_name"),
        message: body.to_owned(),
        bucket,
    }
}

/// `rig body`, `Subject One|Message`, which cases 1a-1d, 2, 3, 5 and 6 send.
fn body() -> String {
    rig_value("body")
}

/// The `wire_N_*` block of a case that carries a message to `agent`.
///
/// Case 5 records three delivered messages as `wire_0_`, `wire_1_` and `wire_2_`
/// and each carries its own `wire_N_to_agent`, so the block is found by the
/// destination the fixture recorded and not by an index this file would have to
/// assume. The order those three come out in is the rig's client-creation order and
/// not the pin's walk, for the reason the module doc gives.
fn wire_prefix(case: &Recorded, agent: Uuid) -> String {
    for index in 0.. {
        let prefix = format!("wire_{index}_");
        let Some(to) = case.optional(&format!("{prefix}to_agent")) else {
            break;
        };
        if to == agent.to_string() {
            return prefix;
        }
    }
    panic!("no recorded datagram of this case is addressed to {agent}");
}

/// The `away_N_*` block of case 15's away list that carries a message to `agent`.
///
/// [`wire_prefix`] finds a delivered message the same way and for the same reason,
/// with one difference that is Q768's own. The `wire_N_` blocks are the rig's
/// `OrderedClients` order, which a single-threaded rig fixes; the `away_N_` blocks
/// are the pin's **four workers** reading one queue at once (`GroupNoticeSender.cs`
/// 69, whose `InFlight` case 15 records as `notice_sender_in_flight=4`), so their
/// order is a race the rig settled only by sorting the list ordinally by
/// `toAgentID` before writing it. Matching on the destination rather than on an
/// index is therefore not a convenience here but the only reading that holds: a
/// message the rig wrote as `away_1_` may be handed over first, and the fixture
/// fixes no order the hand-over has to agree with.
fn away_prefix(case: &Recorded, agent: Uuid) -> String {
    for index in 0..case.number("away_count") {
        let prefix = format!("away_{index}_");
        if case.id(&format!("{prefix}to_agent_id")) == agent {
            return prefix;
        }
    }
    panic!("no recorded away message of this case is addressed to {agent}");
}

// ------------------------------------------------------------- the harness

/// What the inventory listener answers 485's `GetItem`.
#[derive(Clone, Copy)]
enum Answer {
    /// The service answers null, which 486's `if (item != null)` admits and which
    /// leaves 495's claim standing.
    Null,
    /// The service answers the rig's item carrying these permissions and this asset
    /// type. The type is a field and not the rig's own because 505's cast reads it,
    /// and the one value the pin's own create path can put there that does not fit a
    /// `u8` is `AssetType.Unknown`.
    Item { permissions: u32, asset_type: i32 },
}

/// The listener 485 asks. `attachment_save.rs`'s mock is the shape and the verbs
/// differ, because 485 asks `GetItem` and nothing else the hold would have asked.
struct Inventory {
    calls: Mutex<Vec<String>>,
    item: Answer,
}

impl Inventory {
    /// The `METHOD` of every form this listener was handed, in arrival order.
    fn calls(&self) -> Vec<String> {
        self.calls
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

async fn listen(item: Answer) -> (String, Arc<Inventory>) {
    let book = Arc::new(Inventory {
        calls: Mutex::new(Vec::new()),
        item,
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("a port is free");
    let base = format!("http://{}", listener.local_addr().expect("the address"));
    let state = Arc::clone(&book);
    let app = axum::Router::new().route(
        "/xinventory",
        axum::routing::post(move |request: axum::extract::Request| {
            let state = Arc::clone(&state);
            async move {
                let bytes = axum::body::to_bytes(request.into_body(), 1024 * 1024)
                    .await
                    .expect("the form reads");
                let body = String::from_utf8_lossy(&bytes).into_owned();
                let method = form_field(&body, "METHOD");
                state
                    .calls
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .push(method);
                let reply = match state.item {
                    Answer::Null => result_reply(false),
                    Answer::Item {
                        permissions,
                        asset_type,
                    } => item_row(permissions, asset_type),
                };
                (axum::http::StatusCode::OK, reply)
            }
        }),
    );
    tokio::spawn(async move {
        axum::serve(listener, app)
            .await
            .expect("the service serves");
    });
    (base, book)
}

/// The listener [`listen`] builds, except that the first form it is handed waits
/// on a one-shot before its answer goes out. The call is recorded first, so a
/// test can see the arm arrive at 485's `GetItem` and park there, and the
/// returned sender is the door that lets it on. A second form behind the first
/// answers at once, so one parked call cannot wedge the listener.
async fn listen_held(item: Answer) -> (String, Arc<Inventory>, tokio::sync::oneshot::Sender<()>) {
    let book = Arc::new(Inventory {
        calls: Mutex::new(Vec::new()),
        item,
    });
    let (tx, rx) = tokio::sync::oneshot::channel();
    let gate = Arc::new(Mutex::new(Some(rx)));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("a port is free");
    let base = format!("http://{}", listener.local_addr().expect("the address"));
    let state = Arc::clone(&book);
    let app = axum::Router::new().route(
        "/xinventory",
        axum::routing::post(move |request: axum::extract::Request| {
            let state = Arc::clone(&state);
            let gate = Arc::clone(&gate);
            async move {
                let bytes = axum::body::to_bytes(request.into_body(), 1024 * 1024)
                    .await
                    .expect("the form reads");
                let body = String::from_utf8_lossy(&bytes).into_owned();
                let method = form_field(&body, "METHOD");
                state
                    .calls
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .push(method);
                // The guard ends with the `let` and not across the await: the
                // park is the one wait in this listener and it holds no lock.
                let pending = gate
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .take();
                if let Some(pending) = pending {
                    let _ = pending.await;
                }
                let reply = match state.item {
                    Answer::Null => result_reply(false),
                    Answer::Item {
                        permissions,
                        asset_type,
                    } => item_row(permissions, asset_type),
                };
                (axum::http::StatusCode::OK, reply)
            }
        }),
    );
    tokio::spawn(async move {
        axum::serve(listener, app)
            .await
            .expect("the service serves");
    });
    (base, book, tx)
}

fn result_reply(success: bool) -> String {
    format!(
        "<?xml version=\"1.0\"?><ServerResponse><RESULT>{}</RESULT></ServerResponse>",
        if success { "True" } else { "False" }
    )
}

/// One form field's value, searching every pair. The requests lead with `METHOD`,
/// so a first-pair-only read returns the empty string for the rest.
fn form_field(body: &str, key: &str) -> String {
    body.split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(name, _)| *name == key)
        .map(|(_, value)| value.to_owned())
        .unwrap_or_default()
}

/// The rig's item as a `GETITEM` answer. The five fields 488-508 read are the rig's
/// own — `rig item_name`, `rig asset_type_value`, `rig item`, `rig sender` — and the
/// two the case decides are its permissions and its asset type, the type being a
/// parameter so that 505's cast can be read on a value the rig's own 7 is not. The
/// other fields [`InventoryClient::get_item`] builds carry values no assertion here
/// depends on, and `attachment_save.rs`'s `item_row` is the shape this follows.
fn item_row(permissions: u32, asset_type: i32) -> String {
    format!(
        r#"<?xml version="1.0"?><ServerResponse><RESULT>True</RESULT><item type="List"><AssetID>{asset}</AssetID><AssetType>{kind}</AssetType><BasePermissions>1</BasePermissions><CreationDate>1700000000</CreationDate><CreatorId>{creator}</CreatorId><CreatorData></CreatorData><CurrentPermissions>{permissions}</CurrentPermissions><Description>the rig's item</Description><EveryOnePermissions>4</EveryOnePermissions><ExperienceID>{experience}</ExperienceID><Flags>0</Flags><Folder>{folder}</Folder><GroupID>{nil}</GroupID><GroupOwned>False</GroupOwned><GroupPermissions>8</GroupPermissions><ID>{item}</ID><InvType>6</InvType><Name>{name}</Name><NextPermissions>16</NextPermissions><Owner>{owner}</Owner><SalePrice>137</SalePrice><SaleType>2</SaleType></item></ServerResponse>"#,
        asset = Uuid::from_u128(0x76700020_0000_4000_8000_000000000001),
        kind = asset_type,
        creator = rig_sender(),
        experience = Uuid::nil(),
        folder = Uuid::from_u128(0x76700021_0000_4000_8000_000000000001),
        nil = Uuid::nil(),
        item = rig_item(),
        name = rig_value("item_name"),
        owner = rig_sender(),
        permissions = permissions,
    )
}

/// `[Messaging] MessageKey` for [`Region::open_routed`]'s route, a value this
/// module invented. The route never posts — `locate` asks the presence service
/// first and that service is not there — so no assertion carries one.
const ROUTE_KEY: &str = "not-a-real-key";

/// One region: the seeded store, the frame, the create path built over both, and
/// the inventory listener it asked.
struct Region {
    seeded: Seeded,
    frame: Arc<TerrainFrame>,
    notices: GroupNoticeSend,
    /// Q768: 530-531's away queue, the handle [`Region::notices`] holds. Every
    /// region gets one; [`Region::open`] gives it no route and
    /// [`Region::open_routed`] gives it one.
    away: Arc<GroupNoticeAway>,
    /// Q768: the messages the route took and could not place, read off the
    /// undeliverable hook [`Region::open_routed`] subscribes. Always empty for a
    /// region opened without a route, which has nowhere to place anything.
    seen: Arc<Mutex<Vec<OutboundMessage>>>,
    /// Q768: the route itself, kept beside the queue that hands to it so that
    /// [`Region::finish`] can end both. `None` for a region opened without one.
    route: Option<Arc<GridSendRoute>>,
    inventory: Option<Arc<Inventory>>,
    /// The parked listener's release door, `Some` only for [`Region::open_held`].
    park: Option<tokio::sync::oneshot::Sender<()>>,
}

impl Region {
    /// A region over a copy of the groups fixture with `sql` applied over the
    /// committed seed and the rig's own rows, delivered through the region's whole
    /// budget of places.
    ///
    /// `notices` is the `[Groups] NoticesEnabled` key, left out for case 0a's
    /// unset state. `item` is `None` for a region that names no inventory service
    /// and therefore holds no client at all, `Some(Answer::Null)` for one whose
    /// service answers null, and `Some(Answer::Item { .. })` for one whose service
    /// answers the rig's item.
    async fn open(sql: &str, notices: Option<&str>, item: Option<Answer>) -> Region {
        Self::open_over(sql, notices, item, DeliveryBudget::new()).await
    }

    /// The same, over a delivery budget of `budget` places.
    ///
    /// The handle is built here and **passed in**, which is the shape
    /// `circuit_dispatch.rs` builds and the shape `GroupNoticeSend::new` now takes:
    /// the create path builds no delivery of its own, because a construction is a
    /// budget and a second budget is a second aggregate where
    /// `docs/limits/region.group-chat-deliveries.md` registers one.
    /// [`DeliveryBudget::new`] is the region's own figure, so `open` above is the
    /// shape production builds and `budget` is the door
    /// `the_notice_path_spends_from_the_handle_it_was_given` opens.
    async fn open_over(
        sql: &str,
        notices: Option<&str>,
        item: Option<Answer>,
        budget: DeliveryBudget,
    ) -> Region {
        Self::open_inner(sql, notices, item, budget, false, None).await
    }

    /// The same, with a route in the away queue (Q768).
    ///
    /// [`Region::open`] hands the queue `None`, which is 84-85's null transfer
    /// module: the messages are collected, queued and dropped, and the witness is
    /// the queue's `dropped` count. This builds a route over a loopback port nothing
    /// listens on and subscribes its undeliverable hook, so a message the fan-out
    /// collects is handed to the route, the route takes it, fails to place its
    /// recipient and raises the hook with the whole [`OutboundMessage`] — which is
    /// the only witness here of **which** messages the away list carried and what
    /// each one said. The route's post is never reached: `locate` asks the presence
    /// service first and that service is not there.
    async fn open_routed(sql: &str, notices: Option<&str>, item: Option<Answer>) -> Region {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a loopback port answers");
        let port = listener.local_addr().expect("the address is known").port();
        drop(listener);
        let base = format!("http://127.0.0.1:{port}");
        Self::open_inner(
            sql,
            notices,
            item,
            DeliveryBudget::new(),
            false,
            Some(GridSendRoute::build(GridSendSettings {
                grid_server_uri: base.clone(),
                presence_server_uri: base,
                user_account_server_uri: String::new(),
                scope_id: Uuid::nil(),
                message_key: ROUTE_KEY.to_owned(),
                hypergrid: false,
            })),
        )
        .await
    }

    /// The same as [`Region::open`], except the inventory listener holds its
    /// answer until [`Region::release_park`] sends. The arm parks inside 485's
    /// `GetItem` with the call recorded and the reply not sent, which is the door
    /// [`the_hold_stays_marked_while_the_driver_is_parked_midway_through_the_arm`]
    /// holds the driver open behind.
    async fn open_held(sql: &str, notices: Option<&str>, item: Option<Answer>) -> Region {
        Self::open_inner(sql, notices, item, DeliveryBudget::new(), true, None).await
    }

    async fn open_inner(
        sql: &str,
        notices: Option<&str>,
        item: Option<Answer>,
        budget: DeliveryBudget,
        held: bool,
        route: Option<Arc<GridSendRoute>>,
    ) -> Region {
        let seeded = Seeded::new(sql, notices).await;
        let mut park = None;
        let (inventory, book) = match item {
            None => (None, None),
            Some(answer) => {
                let (base, book) = if held {
                    let (base, book, tx) = listen_held(answer).await;
                    park = Some(tx);
                    (base, book)
                } else {
                    listen(answer).await
                };
                let http = reqwest::Client::builder()
                    .timeout(Duration::from_secs(10))
                    .build()
                    .expect("the client builds");
                (
                    ferroan_region::inventory::InventoryClient::new(&base, http),
                    Some(book),
                )
            }
        };
        let frame = Arc::new(
            TerrainFrame::start_without_map()
                .expect("a region with no heightmap still starts a frame"),
        );
        let delivery = Arc::new(FrameDelivery::with_budget(Arc::clone(&frame), budget));
        // Q768: the away queue and the book of what the route could not place. The
        // hook is subscribed before the queue is built, so the first message the
        // fan-out collects has somewhere to be recorded and not only counted.
        let seen: Arc<Mutex<Vec<OutboundMessage>>> = Arc::new(Mutex::new(Vec::new()));
        if let Some(route) = route.as_ref() {
            let heard = Arc::clone(&seen);
            route.subscribe(Arc::new(move |message: &OutboundMessage| {
                heard
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .push(message.clone());
            }));
        }
        // `None` for the walk in front of the route: this rig witnesses the
        // fan-out's list and the route's book, and a hand-over that found a
        // recipient seated here would take the message off the route the `seen`
        // hook reads. The wiring is `circuit_dispatch.rs`'s and the binary's circuit
        // test is where both of its outcomes are walked.
        let away = GroupNoticeAway::new(route.clone(), None);
        // Built before the struct: a struct literal's fields are evaluated in
        // order, so reading `seeded.client` after moving `seeded` into it is a
        // move-before-use.
        let notices = GroupNoticeSend::new(
            seeded.client.clone(),
            Arc::clone(&frame),
            inventory,
            delivery,
            Arc::clone(&away),
        );
        Region {
            seeded,
            frame: Arc::clone(&frame),
            notices,
            away,
            seen,
            route,
            inventory: book,
            park,
        }
    }

    /// Let the parked listener answer, the door the mid-arm witness opens. A
    /// region opened without [`Region::open_held`] holds no door and this does
    /// nothing.
    fn release_park(&mut self) {
        if let Some(tx) = self.park.take() {
            let _ = tx.send(());
        }
    }

    /// Q768: every message the route took and could not place, in the order the
    /// hook raised them. The queue's own three figures — 62's `Waiting` and the
    /// `handed` and `dropped` counts — are read off [`Region::away`] directly,
    /// because they are the queue's and not the route's.
    fn away_messages(&self) -> Vec<OutboundMessage> {
        self.seen
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /// Wait for `held` to answer true about the away queue, bounded, and fail with
    /// `what` when it does not.
    ///
    /// The wave is a task and the fan-out is the caller, so a message the fan-out
    /// queued is not yet handed over when [`Region::send`] answers: the frame's
    /// barrier witnesses the frame's queue and not this one. The bound turns a slow
    /// machine into a longer wait and not into a failure.
    async fn settle_away(&self, what: &str, held: impl Fn() -> bool) {
        let until = tokio::time::Instant::now() + Duration::from_secs(30);
        while !held() {
            assert!(
                tokio::time::Instant::now() < until,
                "{what} did not happen within 30 s"
            );
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    }

    /// Seat `agent` the way a login leaves it and return the feed its packets ride,
    /// drained of everything the login itself queued.
    ///
    /// Two facts make both calls necessary. `post_login` alone is a pose and
    /// answers `actor: false`, so it seats an agent that is not a root; `arrive`
    /// gives the presence its physics actor
    /// (`crates/ferroan-region/src/region_info_write.rs` names the same
    /// two facts and does the same two calls in the same order). And the alert and
    /// the delivery only reach a viewer the frame holds, so a feed is attached for
    /// every agent a case alerts or delivers to.
    async fn seat(&self, agent: Uuid) -> Arc<ViewerFeed> {
        self.frame
            .arrive(agent, presence(), [0.0; 3])
            .expect("the frame is running")
            .wait()
            .await
            .expect("the arrival lands");
        let feed = attached(&self.frame, agent).await;
        // The frame's queue is drained here so that what a test reads afterwards is
        // the arm's own and not the login's.
        self.barrier(agent).await;
        drop(feed.take_avatar_packets(usize::MAX));
        feed
    }

    /// One notice, as the arm runs it, with the frame's own barrier behind it.
    ///
    /// The frame holds one FIFO queue
    /// (`crates/ferroan-scene/src/frame.rs` is `mpsc::Sender::send`) and
    /// [`FrameDelivery::send`] posts synchronously, so every request the arm made —
    /// each alert and each delivery, to any recipient — is ahead of this read on it.
    /// When the read answers, the feeds hold what the arm sent and a negative
    /// assertion is not a race.
    async fn send(&self, agent: Uuid, packet: ferroan_client::GroupNoticeSendPacket) -> Outcome {
        let outcome = self.notices.on_instant_message(agent, &packet).await;
        self.barrier(agent).await;
        outcome
    }

    async fn barrier(&self, agent: Uuid) {
        self.frame
            .seated(agent)
            .expect("the frame is running")
            .wait()
            .await
            .expect("the seat read answers");
    }

    /// Every `METHOD` the inventory listener was handed, lowercased so that it can
    /// be compared with a case's `inventory_calls` line, which [`Recorded::calls`]
    /// reads the same way. The listener records the form value verbatim and the C#
    /// verb it carries is uppercase.
    fn calls(&self) -> Vec<String> {
        self.inventory
            .as_ref()
            .map(|book| {
                book.calls()
                    .into_iter()
                    .map(|method| method.to_lowercase())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The rows the store holds, read back out of the SQLite file the connector
    /// wrote.
    ///
    /// The fixture's `stored_*` lines are the arguments the pin passed
    /// `AddGroupNotice` (503-508), recorded by the rig's connector; the row is the
    /// same eleven values as the store wrote them, and reading it back is the only
    /// witness here of what a viewer's next read would find.
    async fn stored(&self) -> Vec<StoredNotice> {
        read_notices(&self.seeded.path()).await
    }

    async fn finish(self) {
        // Q768: end the wave and the route with it. `close` is 104's `Dispose` on
        // the queue and the route's own end, and both drain what they hold before
        // their tasks return, so a region this test is done with leaves no task
        // parked on a queue nothing will fill again.
        self.away.close();
        if let Some(route) = self.route.as_ref() {
            route.close();
        }
        self.seeded.finish().await;
    }
}

/// A region with the local connector open over the committed seed, the rig's rows
/// and a copy of the grid user fixture beside it, because the local service opens
/// both pools (`GroupsServiceBase.cs` 36-37, 84-90). The recipe is
/// `group_chat`'s and `groups.rs`'s own local-connector tests.
struct Seeded {
    client: GroupsClient,
    dir: ferroan_testkit::TempDir,
}

impl Seeded {
    async fn new(sql: &str, notices: Option<&str>) -> Seeded {
        let dir = ferroan_testkit::TempDir::new("ferroan-q942");
        let groups = dir.path().join("groups.db");
        let user = dir.path().join("griduser.db");
        std::fs::copy(fixture_path("db/sqlite/os_groups_Store.db"), &groups)
            .expect("the groups fixture copies");
        std::fs::copy(fixture_path("db/sqlite/GridUserStore.db"), &user)
            .expect("the grid user fixture copies");
        apply_sql(
            &groups,
            include_str!("../../../../fixtures/group-memberships/seed.sql"),
        )
        .await;
        apply_sql(&groups, RIG).await;
        if !sql.is_empty() {
            apply_sql(&groups, sql).await;
        }
        let mut config = Config::parse(
            "[Groups]\nEnabled=true\nModule=Groups Module V2\n\
             ServicesConnectorModule=Groups Local Service Connector\n",
        )
        .expect("the region config parses");
        // `MessagingModule` and `MessagingEnabled` are deliberately not written:
        // this row is the notice arm and not the chat module, and a second copy of
        // a key in one section would lose to the first, as `ferroan_config` answers
        // a repeated key with its first.
        if let Some(notices) = notices {
            config.set("Groups", "NoticesEnabled", notices);
        }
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

    fn path(&self) -> std::path::PathBuf {
        self.dir.path().join("groups.db")
    }

    async fn finish(self) {
        self.client.close().await;
        self.dir.assert_removed();
    }
}

fn fixture_path(path: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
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

/// One stored notice, as the eleven columns hold it.
struct StoredNotice {
    group_id: String,
    notice_id: String,
    stamp: i64,
    from_name: String,
    subject: String,
    message: String,
    has_attachment: i64,
    attachment_type: i64,
    attachment_name: String,
    attachment_item_id: String,
    attachment_owner_id: String,
}

impl StoredNotice {
    fn notice_id(&self) -> Uuid {
        Uuid::parse_str(&self.notice_id).expect("the stored notice id parses")
    }

    /// Both `im_timestamp_is_the_stored_timestamp` (case 6) and
    /// `delivered_notice_id_is_stored_notice_id` (case 4) read the stored row, and
    /// neither reads the rig's absolute stamp: the row's `TMStamp` is
    /// `GroupsService.cs` 1156's wall-clock second and the fixture's `1767225600`
    /// is the second the rig ran on.
    fn timestamp(&self) -> u32 {
        u32::try_from(self.stamp).expect("the stored stamp fits the wire")
    }
}

async fn read_notices(path: &std::path::Path) -> Vec<StoredNotice> {
    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(
            sqlx::sqlite::SqliteConnectOptions::new()
                .filename(path)
                .create_if_missing(false),
        )
        .await
        .expect("the scratch database opens");
    let rows = sqlx::query_as::<
        _,
        (
            String,
            String,
            i64,
            String,
            String,
            String,
            i64,
            i64,
            String,
            String,
            String,
        ),
    >(
        "SELECT GroupID, NoticeID, TMStamp, FromName, Subject, Message, HasAttachment, \
         AttachmentType, AttachmentName, AttachmentItemID, AttachmentOwnerID \
         FROM os_groups_notices ORDER BY NoticeID",
    )
    .fetch_all(&pool)
    .await
    .expect("the notices read");
    ferroan_db::close_sqlx_pool(&pool).await;
    rows.into_iter()
        .map(
            |(
                group_id,
                notice_id,
                stamp,
                from_name,
                subject,
                message,
                has_attachment,
                attachment_type,
                attachment_name,
                attachment_item_id,
                attachment_owner_id,
            )| StoredNotice {
                group_id,
                notice_id,
                stamp,
                from_name,
                subject,
                message,
                has_attachment,
                attachment_type,
                attachment_name,
                attachment_item_id,
                attachment_owner_id,
            },
        )
        .collect()
}

fn presence() -> Presence {
    Presence {
        position: [0.0; 3],
        rotation: [0.0, 0.0, 0.0, 1.0],
        velocity: [0.0; 3],
        control_flags: 0,
        draw_distance: 16.0,
    }
}

/// Attach a viewer so the frame's delivery is observable. The attach registers the
/// viewer in the scene's registry and `Scene.send` checks nothing but that registry,
/// so a packet rides with no presence behind it; this is `group_chat`'s and
/// `region_info_write.rs`'s own helper.
async fn attached(frame: &TerrainFrame, agent: Uuid) -> Arc<ViewerFeed> {
    let feed = frame.new_feed();
    let link = ViewerLink {
        feed: Arc::clone(&feed),
        seeds_sent: Arc::new(AtomicBool::new(false)),
        circuit_open: Arc::new(AtomicBool::new(true)),
        look: Arc::new(AvatarLook {
            first_name: "Notice".to_owned(),
            last_name: "Rig".to_owned(),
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
    frame
        .attach(agent, link)
        .expect("the frame is running")
        .wait()
        .await
        .expect("the viewer attaches");
    feed
}

/// The alerts one feed has been read to carry, as the frame wrote them: the text
/// 436, 442, 482 or 491 passed `SendAgentAlertMessage` and the modal flag it passed
/// with it. The "/" a non-modal alert keeps is written on the circuit's side and not
/// here, which is what [`the_alert_matches_the_record`] witnesses.
fn alerts(feed: &ViewerFeed) -> Vec<(String, bool)> {
    feed.take_avatar_packets(usize::MAX)
        .iter()
        .filter_map(|packet| match packet {
            AvatarPacket::AgentAlertModal(text, modal) => Some((text.clone(), *modal)),
            _ => None,
        })
        .collect()
}

/// The instant messages one feed has been read to carry, as the frame holds them.
fn messages(feed: &ViewerFeed) -> Vec<ferroan_protocol::msgs::ImprovedInstantMessage> {
    feed.take_avatar_packets(usize::MAX)
        .iter()
        .filter_map(|packet| match packet {
            AvatarPacket::InstantMessage(message) => Some((**message).clone()),
            _ => None,
        })
        .collect()
}

/// What one readout of the diagnostics store says about a bound, which is where a
/// bound reports. Read before and after, never absolute: the store is
/// process-global and the tests in this binary run in parallel. A test that
/// brackets a read of an id another test in this file also drives takes
/// [`fanout_guard`] for the span; see the guard's own note for which ids that is.
fn limit_hits(limit: &str, action: &str) -> u64 {
    let needle = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"{action}\"}} ");
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(&needle)?.parse().ok())
        .unwrap_or(0)
}

/// The serial guard on `region.group-notice-fanout`'s drop counter, the shape
/// `admin_fetch.rs`'s `BOUND_GUARD` and `object_in.rs`'s `CROSS_IN_METRICS` take:
/// an async mutex, because the span it guards holds an await, and a std guard held
/// across one is a lint this workspace turns into an error.
///
/// Two tests in this binary drive that id, and they must not interleave.
/// `the_fan_out_bound_cuts_the_member_list_and_reports` builds a list of
/// `MAX_NOTICE_FANOUT + 1` members and reports one drop; `a_list_within_the_cut_reports_nothing`
/// walks five and reports none. Left to run side by side the second reads the
/// first's hit inside its own span and asserts `0` against a `1`, reddening a tree
/// that is correct and greening one that is not.
///
/// A guard and not a change of witness, because the second test has no other
/// witness to take. A bound that always fired would cut five members to a bound of
/// 1024 and leave every observable outcome — the three delivered, the stored row,
/// the empty alert feed — exactly as it is, so the delta against this counter is
/// the only thing that tells the bound above apart from a bound that fires every
/// time. Any new test whose member list can pass 1024 takes this guard too, whether
/// or not it reads the delta.
static FANOUT_GUARD: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn fanout_guard() -> tokio::sync::MutexGuard<'static, ()> {
    FANOUT_GUARD.lock().await
}

// ---------------------------------------------------------------- witnesses

/// The alert 436, 442, 482 or 491 sent, witnessed against the datagram the rig
/// recorded for it.
///
/// The frame queues `AvatarPacket::AgentAlertModal(text, modal)`
/// (`crates/ferroan-scene/src/frame.rs`) and the region's circuit writes
/// it with [`ferroan_client::agent_alert`]
/// (`crates/ferroan-region/src/main.rs`), so the two halves are compared
/// separately and against the fixture's own bytes: the literal and the flag here,
/// the wire field there. What is **not** compared is the datagram's framing and
/// length, which are `ferroan_client`'s encoder's and are witnessed by the crate's
/// own fixtures for `AgentAlertMessage`.
fn the_alert_matches_the_record(case: &Recorded, got: &[(String, bool)]) {
    let want = (
        case.value("alert_literal").to_owned(),
        case.flag("alert_modal"),
    );
    assert_eq!(got, std::slice::from_ref(&want), "the alert the arm sent");
    let agent = case.id("alert_to_agent");
    assert_eq!(agent, rig_sender(), "the alert went to the sender");
    assert_eq!(case.value("wire_0_alert_agent_id"), agent.to_string());
    assert_eq!(case.value("wire_0_packet"), "AgentAlertMessagePacket");
    assert!(case.flag("wire_0_alert_message_is_a_recorded_literal_slash_prefixed"));
    let wire = ferroan_client::agent_alert(agent, &want.0, want.1);
    assert_eq!(
        wire.agent_data.agent_id, agent,
        "the wire names the recipient"
    );
    assert_eq!(
        wire.alert_data.modal, want.1,
        "the wire carries the modal flag"
    );
    assert_eq!(
        case.flag("wire_0_alert_modal"),
        want.1,
        "the recorded modal flag is the one the arm passed"
    );
    assert_eq!(
        wire.alert_data.message,
        case.bytes("wire_0_alert_message"),
        "the alert's wire bytes are the recorded ones"
    );
    let text = String::from_utf8_lossy(&wire.alert_data.message);
    assert_eq!(
        text.trim_end_matches('\0'),
        case.value("wire_0_alert_message_text"),
        "the recorded text keeps the slash a non-modal alert carries"
    );
    // The alert's own literal is one of the four the arm holds, and the fixture
    // records it verbatim, so the two agree and neither is transcribed.
    assert!(
        [
            ALERT_NO_MEMBERSHIP,
            ALERT_NO_SEND_NOTICES,
            ALERT_FOREIGN_ITEM,
            ALERT_ITEM_NO_RIGHTS,
        ]
        .contains(&want.0.as_str()),
        "the alert text is one of the arm's four"
    );
}

/// One delivered instant message against the case's `wire_N_im_*` lines, with the
/// two relations the fixture records about it.
///
/// The notice id is 453's `UUID.Random()` and the fixture masks it out of every
/// datagram, recording where the mask was
/// (`wire_N_datagram_masked_at`), so [`witness_message`] asserts the relation
/// `wire_N_im_session_id_is_the_minted_notice_id` against the stored row and not
/// against a literal. The same is true of the timestamp: `wire_N_im_timestamp` is
/// the rig's own second and the row's is the store's, so the message's stamp is
/// held to the row's and not to the fixture's.
fn witness_message(
    message: &ferroan_protocol::msgs::ImprovedInstantMessage,
    case: &Recorded,
    prefix: &str,
    stored: &StoredNotice,
) {
    let block = &message.message_block;
    assert_eq!(
        block.to_agent_id,
        case.id(&format!("{prefix}im_to_agent_id")),
        "the message is addressed to the recorded agent"
    );
    assert_eq!(
        message.agent_data.agent_id,
        case.id(&format!("{prefix}im_agent_id")),
        "the message comes from the recorded agent, which is the group"
    );
    assert_eq!(
        message.agent_data.session_id,
        Uuid::nil(),
        "1183's zero session id on the agent block"
    );
    assert_eq!(
        block.from_group,
        case.flag(&format!("{prefix}im_from_group")),
        "fromGroup"
    );
    assert_eq!(
        block.dialog,
        case.number(&format!("{prefix}im_dialog")) as u8,
        "the dialog"
    );
    assert_eq!(
        block.offline,
        case.value(&format!("{prefix}im_offline"))
            .parse::<u8>()
            .expect("the recorded offline is a byte"),
        "offline"
    );
    assert_eq!(
        block.parent_estate_id,
        case.value(&format!("{prefix}im_parent_estate_id"))
            .parse::<u32>()
            .expect("the recorded parent estate is a u32"),
        "ParentEstateID"
    );
    assert_eq!(
        block.region_id,
        case.id(&format!("{prefix}im_region_id")),
        "RegionID"
    );
    let position = case
        .value(&format!("{prefix}im_position"))
        .split(',')
        .map(|axis| {
            axis.trim()
                .parse::<f32>()
                .unwrap_or_else(|error| panic!("the recorded position is not a number: {error}"))
        })
        .collect::<Vec<f32>>();
    assert_eq!(position.len(), 3, "the recorded position has three axes");
    assert_eq!(
        block.position.to_array(),
        [position[0], position[1], position[2]],
        "Position"
    );
    assert_eq!(
        block.from_agent_name,
        case.bytes(&format!("{prefix}im_from_agent_name")),
        "fromAgentName"
    );
    assert_eq!(
        String::from_utf8_lossy(&block.from_agent_name),
        format!(
            "{}\0",
            case.value(&format!("{prefix}im_from_agent_name_text"))
        ),
        "the recorded name text, NUL-terminated as `osUTF8Getbytes` terminates it"
    );
    assert_eq!(
        block.message,
        case.bytes(&format!("{prefix}im_message")),
        "message"
    );
    assert_eq!(
        block.binary_bucket,
        case.bytes(&format!("{prefix}im_binary_bucket")),
        "the bucket 1177-1194 built"
    );
    assert_eq!(
        block.id,
        stored.notice_id(),
        "the session id is the notice 453 minted and 503 stored"
    );
    assert!(
        case.flag(&format!("{prefix}im_session_id_is_the_minted_notice_id")),
        "the fixture records the session id as the minted notice"
    );
    assert_eq!(
        block.timestamp,
        stored.timestamp(),
        "1173 stamps the message with the stored TMStamp, and the fixture records \
         that relation and not the rig's absolute second"
    );
}

/// One away message against the fixture's `away_N_*` block, which is the same
/// thirteen fields [`witness_message`] reads off a delivered one plus the three the
/// case puts beside them.
///
/// The two witnesses are different readings of one object and not two messages. 522
/// builds the message, 523 stamps the member's id on it, and 526 and 528 only decide
/// whether it goes to a root's client or into 514's list, so every field of an away
/// message is a field the local delivery carries too. What only the away reading
/// has is `to_root_only` and `result_notification_passed`: `GroupNoticeSender.cs`
/// 90 calls `SendInstantMessage` with two arguments, so `IMessageTransferModule.cs`
/// 49's third takes its default, and the result notification is the sender's own
/// completion and not `GroupsModule.cs` 1671's. Ferroan hands the message to the
/// route and has neither, which is why the case records them as the pin's figures
/// and this reads them as the pin's figures.
fn witness_away(im: &OutboundMessage, case: &Recorded, prefix: &str, stored: &StoredNotice) {
    assert_eq!(
        im.to_agent_id,
        case.id(&format!("{prefix}to_agent_id")),
        "523's destination"
    );
    assert_eq!(
        im.dialog,
        case.number(&format!("{prefix}dialog")) as u8,
        "522's dialog"
    );
    assert_eq!(
        im.from_group,
        case.flag(&format!("{prefix}from_group")),
        "1160's fromGroup"
    );
    assert_eq!(
        im.offline,
        case.value(&format!("{prefix}offline"))
            .parse::<u8>()
            .expect("the recorded offline is a byte"),
        "1161's offline"
    );
    assert_eq!(
        im.parent_estate_id,
        case.value(&format!("{prefix}parent_estate_id"))
            .parse::<u32>()
            .expect("the recorded parent estate is a u32"),
        "1163's ParentEstateID"
    );
    let position = case
        .value(&format!("{prefix}position"))
        .split(',')
        .map(|axis| {
            axis.trim()
                .parse::<f32>()
                .unwrap_or_else(|error| panic!("the recorded position is not a number: {error}"))
        })
        .collect::<Vec<f32>>();
    assert_eq!(position.len(), 3, "the recorded position has three axes");
    assert_eq!(
        im.position,
        [position[0], position[1], position[2]],
        "1165's Position"
    );
    assert_eq!(
        im.region_id,
        case.id(&format!("{prefix}region_id")),
        "1166's RegionID"
    );
    assert_eq!(
        im.from_agent_id,
        case.id(&format!("{prefix}from_agent_id")),
        "1174's GroupID, which is the group and not the sender"
    );
    // 1173's stamp is the **stored** one and not the rig's fixed second, which is
    // the divergence [`witness_message`] already names for a delivered message: the
    // rig's connector defaults `GroupNoticeData.Timestamp` to the second it ran on
    // and Ferroan's store writes the wall clock, so the fixture's `away_N_timestamp`
    // reads `1767225600` and no Ferroan run reproduces it. What that figure does
    // witness is read in the test instead — that the away block carries the same
    // stamp the delivered blocks carry, which is 522 having built them the same way.
    assert_eq!(
        im.timestamp,
        stored.timestamp(),
        "1173's TMStamp: the second the store's row holds and the second the two \
         delivered messages carry"
    );
    assert_eq!(
        im.from_agent_name,
        case.value(&format!("{prefix}from_agent_name")),
        "1175's FromName"
    );
    assert_eq!(
        im.message,
        case.value(&format!("{prefix}message")),
        "1176's Subject|Message pair"
    );
    assert_eq!(
        im.binary_bucket,
        case.bytes(&format!("{prefix}binary_bucket")),
        "the nineteen-byte bucket 1177-1194 built"
    );
    assert_eq!(
        im.binary_bucket.len(),
        case.number(&format!("{prefix}binary_bucket_length")) as usize,
        "the length the fixture states beside the bytes"
    );
    assert_eq!(
        im.im_session_id,
        stored.notice_id(),
        "the notice id 453 minted and 503 stored, which the away message carries \
         the same as the delivered ones"
    );
    assert!(
        case.flag(&format!("{prefix}im_session_id_is_a_delivered_notice_id")),
        "and the fixture records that relation rather than the number"
    );
    assert!(
        !case.flag(&format!("{prefix}to_root_only")),
        "`IMessageTransferModule.cs` 49's ToRootOnly defaults to false, and 90 \
         passes two arguments; only `GroupsModule.cs` 1672's eject literal sets it"
    );
    assert!(
        case.flag(&format!("{prefix}result_notification_passed")),
        "90's completion is passed to the transfer module"
    );
}

// ------------------------------------------------------------------ cases

/// The rig's identifiers and case 5's member ids, held to the fixture's own block
/// so that a transcription in `RIG`, in `FAN_OUT` or in the `member_*` ids cannot
/// drift from the record.
#[test]
fn the_rig_ids_are_the_fixture_s_own() {
    assert_eq!(GROUP, rig_group().to_string());
    assert_eq!(
        rig_sender().to_string(),
        "76700001-0000-4000-8000-000000000001"
    );
    assert_eq!(
        rig_item().to_string(),
        "76700005-0000-4000-8000-000000000001"
    );
    assert_eq!(
        rig_foreign().to_string(),
        "76700006-0000-4000-8000-000000000001"
    );
    let five = recorded("5");
    assert_eq!(
        five.number("members") as usize,
        five.with_member_rows(),
        "case 5's member count and its member rows agree"
    );
    for index in 0..5 {
        assert_eq!(
            member_agent(index).to_string(),
            five.value(&format!("member_{index}_agent_id"))
        );
    }
    assert_eq!(
        member_agent(4),
        rig_sender(),
        "case 5's fifth member is the sender, which the oracle's comment at \
         809-811 says the pin does not exclude from its own notice"
    );
    // The two cases that hand the pin one member name it, and the three ways each
    // of them records that name. Case 4 carries the destination as a datagram field
    // alone; case 6 carries it twice more, as a bare `im_` relation and as the same
    // datagram field.
    for name in ["4", "6"] {
        let case = recorded(name);
        assert_eq!(
            case.value("wire_0_to_agent"),
            case.value("wire_0_im_to_agent_id"),
            "case {name}: the datagram's destination is its own field"
        );
        assert_eq!(
            case.value("wire_0_to_agent"),
            member_a().to_string(),
            "case {name}: the one member is MemberA"
        );
    }
    let six = recorded("6");
    assert_eq!(
        six.value("wire_0_to_agent"),
        six.value("im_to_agent_id"),
        "case 6: the relation and the datagram agree"
    );
    assert!(six.flag("im_to_agent_id_is_the_member"));
}

impl Recorded {
    /// The distinct `member_N_` rows a case carries, counted through the keys the
    /// fixture itself wrote and not through a count this file assumed.
    fn with_member_rows(&self) -> usize {
        let mut seen: Vec<String> = Vec::new();
        for (key, _) in &self.pairs {
            if let Some(rest) = key.strip_prefix("member_") {
                let Some(index) = rest.split('_').next() else {
                    continue;
                };
                let field = format!("member_{index}_agent_id");
                if self.pairs.iter().any(|(found, _)| *found == field)
                    && !seen.contains(&index.to_owned())
                {
                    seen.push(index.to_owned());
                }
            }
        }
        seen.len()
    }
}

/// The five role masks are the fixture's own `env` bits and the oracle's own
/// unions, and not five numbers copied out of a C# assembly.
#[test]
fn the_five_roles_are_the_fixture_s_own_powers() {
    let send = env_value("power_send_notices");
    let receive = env_value("power_receive_notices");
    let visible = env_value("power_member_visible");
    assert_eq!(SEND_NOTICES, send, "GroupPowers.SendNotices");
    assert_eq!(RECEIVE_NOTICES, receive, "GroupPowers.ReceiveNotices");
    assert_eq!(MEMBER_VISIBLE, visible, "GroupPowers.MemberVisible");
    // The five literals in `RIG`, each one the union the oracle's own case names.
    for literal in [
        send,
        receive,
        send | receive,
        send | receive | visible,
        send | visible,
    ] {
        assert!(
            RIG.contains(&literal.to_string()),
            "the rig holds the mask {literal}"
        );
    }
    // Case 5's five recorded masks, which the oracle fills with `AllPowers()`,
    // `AllPowers()`, `SendNotices | MemberVisible`, `SendNotices | ReceiveNotices`
    // and `SendNotices | ReceiveNotices`.
    let five = recorded("5");
    let masks: Vec<u64> = (0..5)
        .map(|index| {
            five.value(&format!("member_{index}_agent_powers"))
                .parse()
                .expect("the recorded mask is a number")
        })
        .collect();
    assert_eq!(
        masks,
        vec![
            send | receive | visible,
            send | receive | visible,
            send | visible,
            send | receive,
            send | receive,
        ],
        "case 5's recorded masks are the unions the oracle built"
    );
    // And the two bits 488-489 require, whose sum is case 6's item.
    assert_eq!(PERMISSION_TRANSFER, env_value("permission_transfer") as u32);
    assert_eq!(PERMISSION_COPY, env_value("permission_copy") as u32);
    assert_eq!(
        recorded("6").number("item_current_permissions"),
        PERMISSION_TRANSFER | PERMISSION_COPY,
        "case 6's item carries both"
    );
    assert_eq!(
        recorded("1d").number("item_current_permissions"),
        PERMISSION_TRANSFER,
        "case 1d's item carries Transfer alone"
    );
}

/// The bucket this file composes is the bucket the rig handed the pin, byte for
/// byte, in all three cases that carry one.
#[test]
fn the_bucket_this_builds_is_the_recorded_one() {
    for name in ["1c", "1d", "6"] {
        let case = recorded(name);
        let item = match case.optional("bucket_item_id") {
            Some(item) => Uuid::parse_str(item).expect("the recorded item parses"),
            // Case 6 records the two identifiers it read back rather than the two
            // it sent, and the rig's block names both.
            None => rig_item(),
        };
        let owner = match case.optional("bucket_owner_id") {
            Some(owner) => Uuid::parse_str(owner).expect("the recorded owner parses"),
            None => case.id("attachment_owner_id"),
        };
        assert_eq!(
            attachment_bucket(item, owner),
            case.bytes("bucket"),
            "case {name}'s bucket"
        );
        // The owner the bucket names is the one 480 compares against the sender.
        if name == "1c" {
            assert_eq!(owner, rig_foreign());
            assert_ne!(owner, rig_sender());
        } else {
            assert_eq!(owner, rig_sender(), "case {name}: the item is the sender's");
        }
    }
    // The offsets the fixture measures are the ones `notice_bucket` writes and
    // `decode_bucket` cuts, and the prefix the cut takes is fifteen bytes of `A`.
    assert_eq!(env_value("bucket_attachment_flag_offset"), 0);
    assert_eq!(env_value("bucket_asset_type_offset"), 1);
    assert_eq!(env_value("bucket_group_id_offset"), 2);
    assert_eq!(env_value("bucket_name_offset"), 18);
    assert_eq!(env_value("bucket_plain_length"), 19);
    assert_eq!(BUCKET_PREFIX, env_value("bucket_prefix_length") as usize);
    assert_eq!(
        env_raw("bucket_prefix_hex"),
        "414141414141414141414141414141",
        "the fifteen A bytes the rig prefixed"
    );
    assert_eq!(
        env_raw("bucket_prefix_hex").len() / 2,
        env_value("bucket_prefix_length") as usize,
        "the recorded prefix is the length the cut takes"
    );
    // The nineteen-byte bucket of a notice with no attachment, which is what
    // case 4 and case 5's three delivered messages carry.
    let five = recorded("5");
    assert_eq!(
        no_attachment_bucket(),
        recorded("4").bytes("wire_0_im_binary_bucket"),
        "case 4's recorded bucket"
    );
    assert_eq!(
        no_attachment_bucket(),
        five.bytes("wire_1_im_binary_bucket"),
        "case 5's recorded bucket"
    );
    assert_eq!(
        five.bytes("wire_0_im_binary_bucket"),
        five.bytes("wire_2_im_binary_bucket"),
        "case 5's three carry the same bucket"
    );
    // And the nineteen-byte bucket a notice with no attachment carries, which is
    // what case 4, case 5's three and case 6's relation all record.
    let plain = no_attachment_bucket();
    assert_eq!(plain.len(), env_value("bucket_plain_length") as usize);
    assert_eq!(plain[0], 0, "the attachment flag is clear");
    assert_eq!(plain[1], 0, "the asset type is clear");
    assert_eq!(
        &plain[2..18],
        rig_group().as_bytes(),
        "the group id at offset 2"
    );
    assert_eq!(plain[18], 0, "the NUL at the end, `name.len()` being zero");
}

/// The no-attachment bucket 1177-1194 writes: the nineteen bytes `env
/// bucket_plain_length` names, built the way `notice_bucket` builds them from a row
/// that claims nothing.
///
/// Compared with a recorded bucket by [`the_bucket_this_builds_is_the_recorded_one`]
/// and used as the input of
/// [`a_bucket_with_no_claim_stores_no_attachment`], which is what makes the three
/// offsets the fixture measures worth holding to.
fn no_attachment_bucket() -> Vec<u8> {
    let plain = env_value("bucket_plain_length") as usize;
    let head = 2 + 16;
    assert!(
        head < plain,
        "the fixture's figure leaves room for the flag, the type, the group id and the NUL"
    );
    let mut bucket = vec![0u8; plain];
    bucket[2..head].copy_from_slice(rig_group().as_bytes());
    bucket
}

/// 0a, 0b and 0c: `GroupsModule.NoticesEnabled`, the connector's registration and
/// the module's `m_groupNoticesEnabled`.
///
/// The third recorded fact, `notice_sender_created=1`, is the module's
/// `GroupNoticeSender`, whose away queue is 527-531. Q768 (P5.28b) ports it as
/// [`GroupNoticeAway`], and [`Region::open_routed`] builds one over a route; the
/// [`Region::open`] this test takes builds one over `None`, which is 84-85's null
/// transfer module. The module doc names the fact and no test here claims it.
#[tokio::test]
async fn the_gate_reads_the_module_and_the_key() {
    for (name, expected) in [("0a", true), ("0b", false), ("0c", true)] {
        let case = recorded(name);
        let key = case.value("notices_enabled_key");
        let notices = (key != "unset").then_some(key);
        let region = Region::open("", notices, Some(Answer::Null)).await;
        let client = region.seeded.client.clone();
        assert_eq!(
            case.number("declares_IGroupsModule"),
            u32::from(client.registered()),
            "case {name}: the connector registered"
        );
        assert_eq!(
            case.number("m_group_notices_enabled"),
            u32::from(client.notices_enabled()),
            "case {name}: the key answers {key}"
        );
        assert_eq!(
            case.number("notice_sender_created"),
            1,
            "case {name} records the sender as created; the region this test opens \
             names no route, so the queue it builds drops every message and the \
             module is Q768's to witness in its own file"
        );
        assert_eq!(
            client.notices_enabled(),
            expected,
            "case {name}: the key's answer"
        );
        assert_eq!(
            case.value("enabled"),
            "true",
            "case {name}: the module loaded"
        );
        assert_eq!(
            case.value("module"),
            "Groups Module V2",
            "case {name}: the module the config names"
        );
        // The gate is the arm's own first test (429-430), so a region with the key
        // false answers `Off` without reading anything and without alerting anyone,
        // and a region with the key true or unset reaches 433.
        //
        // 0a-0c record the gate's own three figures and nothing behind it, so what
        // is witnessed here is this file's: no alert, no stored row, and for 0a and
        // 0c an arm that got past 429. The fixture's witness that a disabled module
        // reads nothing at all — `connector_calls=-`, `membership_read=0`,
        // `member_list_read=0` — is case 2's, and
        // [`case_2_a_disabled_module_reads_nothing_and_stores_nothing`] holds it.
        let sender = rig_sender();
        let feed = region.seat(sender).await;
        let outcome = region.send(sender, packet(&body(), Vec::new())).await;
        if expected {
            // 0a and 0c reach 433 with a sender the rig's seed gives no membership
            // of, which is case 1a's alert and not this case's fact.
            assert_eq!(outcome, Outcome::NoMembership, "case {name}: past the gate");
        } else {
            assert_eq!(outcome, Outcome::Off, "case {name}: the arm is off");
            assert!(alerts(&feed).is_empty(), "case {name}: nothing alerted");
            assert!(
                region.stored().await.is_empty(),
                "case {name}: nothing stored"
            );
            assert!(
                region.calls().is_empty(),
                "case {name}: the inventory listener was never asked"
            );
        }
        region.finish().await;
    }
    // `group_notices_enabled_default` is 1, so the unset key answers true and not
    // the false a missing boolean would answer.
    assert_eq!(env_value("group_notices_enabled_default"), 1);
    assert_eq!(recorded("0a").value("notices_enabled_key"), "unset");
    assert_eq!(recorded("0b").value("notices_enabled_key"), "false");
    assert_eq!(recorded("0c").value("notices_enabled_key"), "true");
}

/// 1a: the sender holds no membership of the group, so 434-438 alerts and returns
/// before 446, before 485 and before 515.
#[tokio::test]
async fn case_1a_a_sender_with_no_membership_is_alerted_and_stops() {
    let case = recorded("1a");
    assert_eq!(case.value("membership"), "null");
    assert_eq!(case.value("send_notices"), "none");
    let region = Region::open("", None, Some(Answer::Null)).await;
    let sender = rig_sender();
    let feed = region.seat(sender).await;
    let outcome = region
        .send(sender, packet(case.value("body"), Vec::new()))
        .await;
    assert_eq!(outcome, Outcome::NoMembership);
    the_alert_matches_the_record(&case, &alerts(&feed));
    assert_eq!(
        case.number("membership_read"),
        1,
        "433 read and answered null"
    );
    assert_eq!(case.number("member_list_read"), 0, "515 never ran");
    assert_eq!(case.number("notice_stored"), 0);
    assert_eq!(case.number("delivered"), 0);
    assert!(
        region.calls().is_empty(),
        "case 1a records inventory_calls=-, and 480 was never reached"
    );
    assert_eq!(region.calls(), case.calls("inventory_calls"));
    assert!(region.stored().await.is_empty(), "nothing was stored");
    region.finish().await;
}

/// 1b: a membership row with no roles answers `group_powers = 0`, which is
/// `membership_of`'s `held.is_empty()` branch, so 440-444 refuses.
#[tokio::test]
async fn case_1b_a_membership_with_no_roles_carries_no_powers() {
    let case = recorded("1b");
    let sender = rig_sender().to_string();
    // A row naming no role and holding none: the membership read answers a record
    // whose `held` is empty, which is `membership_of`'s `group_powers: 0` branch,
    // and 440's test fails on it. Case 1b records `membership=present
    // group_powers=0`.
    let region = Region::open(
        &member_sql(&sender, &Uuid::nil().to_string(), true),
        None,
        Some(Answer::Null),
    )
    .await;
    let record = region
        .notices
        .groups
        .group_membership(rig_sender(), &sender, rig_group())
        .await
        .expect("the membership reads")
        .expect("the row exists");
    assert_eq!(record.group_powers, 0, "case 1b: no roles, no powers");
    assert_eq!(
        case.value("group_powers"),
        "0",
        "the fixture records the powers as zero"
    );
    let agent = rig_sender();
    let feed = region.seat(agent).await;
    let outcome = region
        .send(agent, packet(case.value("body"), Vec::new()))
        .await;
    assert_eq!(outcome, Outcome::NoPower);
    the_alert_matches_the_record(&case, &alerts(&feed));
    assert_eq!(case.number("membership_read"), 1);
    assert_eq!(case.number("member_list_read"), 0);
    assert_eq!(region.calls(), case.calls("inventory_calls"));
    assert!(region.stored().await.is_empty(), "nothing was stored");
    region.finish().await;
}

/// 1c: the bucket names an item owned by someone else, and 480-483 answers before
/// 485 asks anything — which is what the fixture's `inventory_calls=-` witnesses.
#[tokio::test]
async fn case_1c_an_item_owned_by_another_is_alerted_before_the_read() {
    let case = recorded("1c");
    assert_eq!(case.id("bucket_owner_id"), rig_foreign());
    assert_ne!(case.id("bucket_owner_id"), rig_sender());
    let sender = rig_sender();
    let region = Region::open(
        &member(&sender.to_string(), &role_send().to_string(), true),
        None,
        Some(Answer::Null),
    )
    .await;
    let feed = region.seat(sender).await;
    let outcome = region
        .send(sender, packet(case.value("body"), case.bytes("bucket")))
        .await;
    assert_eq!(outcome, Outcome::ForeignItem);
    the_alert_matches_the_record(&case, &alerts(&feed));
    assert_eq!(case.number("membership_read"), 1, "433 read first");
    assert_eq!(case.number("member_list_read"), 0);
    assert!(
        region.calls().is_empty(),
        "case 1c records `inventory_calls=-`, and 480 answers before 485 asks"
    );
    assert_eq!(region.calls(), case.calls("inventory_calls"));
    assert!(region.stored().await.is_empty(), "nothing was stored");
    region.finish().await;
}

/// 1d: the item is the sender's but carries `Transfer` alone, so 488-491's pair is
/// not met and the arm refuses. The read happened — `inventory_calls=GetItem` —
/// which is what tells this case apart from 1c.
#[tokio::test]
async fn case_1d_an_item_without_both_rights_is_alerted_and_not_stored() {
    let case = recorded("1d");
    assert!(case.flag("item_lacks_copy"));
    let sender = rig_sender();
    let region = Region::open(
        &member(&sender.to_string(), &role_send().to_string(), true),
        None,
        Some(Answer::Item {
            permissions: case.number("item_current_permissions"),
            asset_type: rig_asset_type(),
        }),
    )
    .await;
    let feed = region.seat(sender).await;
    let outcome = region
        .send(sender, packet(case.value("body"), case.bytes("bucket")))
        .await;
    assert_eq!(outcome, Outcome::NoRights);
    the_alert_matches_the_record(&case, &alerts(&feed));
    assert_eq!(
        region.calls(),
        case.calls("inventory_calls"),
        "case 1d records one GetItem"
    );
    assert_eq!(case.number("notice_stored"), 0);
    assert!(region.stored().await.is_empty(), "nothing was stored");
    region.finish().await;
}

/// 2: with the key false the arm answers at 429-430 and reads nothing at all —
/// which is the whole difference between this case and 3, and what the fixture's
/// `connector_calls=-` and `membership_read=0` record.
#[tokio::test]
async fn case_2_a_disabled_module_reads_nothing_and_stores_nothing() {
    let case = recorded("2");
    assert_eq!(case.value("notices_enabled_key"), "false");
    assert_eq!(case.value("membership"), "present");
    assert_eq!(case.value("send_notices"), "yes");
    let sender = rig_sender();
    // Seeded with case 5's five members so that a region which did read the member
    // list would deliver three and this case would fail rather than pass on an
    // empty group.
    let region = Region::open(FAN_OUT, Some("false"), Some(Answer::Null)).await;
    let feed = region.seat(sender).await;
    let outcome = region
        .send(sender, packet(case.value("body"), Vec::new()))
        .await;
    assert_eq!(outcome, Outcome::Off);
    assert!(alerts(&feed).is_empty(), "case 2 records no alert");
    assert_eq!(case.number("wire_datagrams"), 0);
    assert!(region.stored().await.is_empty(), "case 2 stored nothing");
    assert_eq!(case.number("notice_stored"), 0);
    assert_eq!(case.number("delivered"), 0);
    assert_eq!(case.calls("connector_calls"), Vec::<String>::new());
    region.finish().await;
}

/// 3: a body with no `|` is the arm's one refusal with no alert, and the one that
/// reads the membership first — 446-448 sits after 433-444 and before 515.
#[tokio::test]
async fn case_3_a_body_without_a_pipe_is_refused_silently() {
    let case = recorded("3");
    assert_eq!(case.value("body"), "Hello World");
    assert!(!case.value("body").contains('|'));
    let sender = rig_sender();
    let region = Region::open(
        &member(&sender.to_string(), &role_send().to_string(), true),
        None,
        Some(Answer::Null),
    )
    .await;
    let feed = region.seat(sender).await;
    let outcome = region
        .send(sender, packet(case.value("body"), Vec::new()))
        .await;
    assert_eq!(outcome, Outcome::NoSeparator);
    assert!(
        alerts(&feed).is_empty(),
        "case 3 records wire_datagrams=0: the refusal answers nothing"
    );
    assert_eq!(case.number("wire_datagrams"), 0);
    assert_eq!(case.number("membership_read"), 1, "the membership was read");
    assert_eq!(
        case.number("member_list_read"),
        0,
        "the member list was not, so 446 sits before 515"
    );
    assert_eq!(case.number("notice_stored"), 0);
    assert!(region.stored().await.is_empty(), "nothing was stored");
    region.finish().await;
}

/// 4: the split is at the **first** `|`, the subject takes everything before it and
/// the message everything after, and 1175 rejoins the two on the read.
///
/// The stored row is read back out of the store and compared with all nine of the
/// fixture's `stored_*` lines, which are the arguments the rig recorded the pin
/// passing `AddGroupNotice` (503-508).
#[tokio::test]
async fn case_4_the_split_is_at_the_first_pipe() {
    let case = recorded("4");
    let body = case.value("body").to_owned();
    assert_eq!(case.value("from_agent_name"), rig_value("from_name"));
    let sender = rig_sender();
    let region = Region::open(
        &format!(
            "{}{}",
            member(&sender.to_string(), &role_send().to_string(), true),
            member(&member_a().to_string(), &role_receive().to_string(), true),
        ),
        None,
        Some(Answer::Null),
    )
    .await;
    let to_feed = region.seat(member_a()).await;
    let from_feed = region.seat(sender).await;
    let outcome = region.send(sender, packet(&body, Vec::new())).await;
    let Outcome::Stored {
        delivered: delivered_count,
    } = outcome
    else {
        panic!("case 4 stored a notice, got {outcome:?}");
    };
    assert_eq!(
        delivered_count as u32,
        case.number("delivered"),
        "case 4 delivered one"
    );
    assert_eq!(case.number("notice_stored"), 1);
    assert_eq!(case.number("membership_read"), 1);
    assert_eq!(case.number("member_list_read"), 1);
    assert_eq!(
        case.call_count("connector_calls", "addgroupnotice"),
        1,
        "503 wrote once"
    );
    assert_eq!(
        case.call_count("connector_calls", "getgroupnotice"),
        delivered_count,
        "522 reads the notice back once per delivered member"
    );

    // The stored row against the fixture's nine `stored_*` lines.
    let rows = region.stored().await;
    assert_eq!(rows.len(), 1, "case 4 stored exactly one notice");
    let stored = &rows[0];
    assert_eq!(stored.group_id, case.value("stored_group_id"));
    assert_eq!(stored.from_name, case.empty_or("stored_from_name"));
    assert_eq!(stored.subject, case.empty_or("stored_subject"));
    assert_eq!(stored.message, case.empty_or("stored_message"));
    assert_eq!(
        stored.has_attachment,
        i64::from(case.flag("stored_has_attachment")),
        "case 4 carries no attachment"
    );
    assert_eq!(
        stored.attachment_type,
        case.number("stored_attachment_type") as i64
    );
    assert_eq!(
        stored.attachment_name,
        case.empty_or("stored_attachment_name")
    );
    // The two id columns are the one place a case's `stored_*` lines and the store's
    // row differ, and the reason is the pin's own. 507 passes
    // `attached == null ? UUID.Zero : attached.ID` and 508 passes
    // `attached.Owner.ToString()`, which is what the rig recorded; but
    // `add_notice_unchecked` writes the four attachment columns only inside
    // `if (hasAttachment)` (`crates/ferroan-services/src/groups/service.rs`
    // 1738-1749), so a notice with no attachment leaves them at the schema's empty
    // `char(36)` and `varchar(255)` defaults rather than at the zero id's text.
    // Case 6 is the other side of that branch and its row equals its fixture's
    // lines exactly. Recorded in `docs/found/Q942.md`.
    assert!(!case.flag("stored_has_attachment"));
    assert_eq!(
        case.value("stored_attachment_item_id"),
        Uuid::nil().to_string(),
        "case 4 records 507's zero id as the argument the pin passed"
    );
    assert_eq!(
        case.value("stored_attachment_owner_id"),
        Uuid::nil().to_string(),
        "case 4 records 508's zero id as the argument the pin passed"
    );
    assert_eq!(
        stored.attachment_item_id, "",
        "the column takes the schema's default, not the argument's text"
    );
    assert_eq!(stored.attachment_owner_id, "", "and so does this one");
    assert!(case.flag("subject_stops_at_first_pipe"));
    assert!(case.flag("message_keeps_second_pipe"));
    assert_eq!(
        case.value("stored_requesting_agent"),
        rig_sender().to_string(),
        "433's own requester, which 503 carries"
    );

    // The delivered message against the fixture's `wire_0_im_*` lines.
    let delivered = messages(&to_feed);
    assert_eq!(
        delivered.len(),
        delivered_count,
        "one message to one member"
    );
    witness_message(
        &delivered[0],
        &case,
        &wire_prefix(&case, member_a()),
        stored,
    );
    assert!(case.flag("delivered_notice_id_is_stored_notice_id"));
    let rejoined = format!("{}|{}", stored.subject, stored.message);
    assert_eq!(
        String::from_utf8_lossy(&delivered[0].message_block.message),
        format!("{rejoined}\0"),
        "1175 rejoins the two stored fields"
    );
    assert_eq!(case.empty_or("rejoined_message"), rejoined);
    assert!(case.flag("rejoined_is_subject_pipe_message"));
    // The body carried a second pipe and the subject stopped at the first, so the
    // rejoined pair is the whole body and not the body up to its last pipe.
    assert_eq!(rejoined, body, "the split is at the first and not the last");

    // The sender is not delivered to: it holds `SendNotices` and no
    // `ReceiveNotices`, which is the refusal 518 makes and the reason this case's
    // `delivered` is 1 and not 2. The module doc names the difference between this
    // and the rig's member list, which held the sender out altogether.
    assert!(
        messages(&from_feed).is_empty(),
        "the sender holds no ReceiveNotices and 518 skips it"
    );
    assert_eq!(region.calls(), case.calls("inventory_calls"));
    region.finish().await;
}

/// 5: the fan-out's two tests, in the pin's order and with the two verdicts the
/// fixture records. Five members walk, three are delivered, and the two skipped
/// carry their own reason.
///
/// No assertion here is about the order the three arrived in, and the module doc
/// names why: the fixture's `delivered_order` is the rig's client-creation order
/// and the store answers its member list sorted by principal. What is asserted is
/// the set, each member's own verdict, and each delivered message against the
/// `wire_N_*` block whose own `wire_N_to_agent` names that member.
#[tokio::test]
async fn case_5_the_fan_out_filters_on_the_choice_and_the_power() {
    let case = recorded("5");
    let sender = rig_sender();
    let region = Region::open(FAN_OUT, None, Some(Answer::Null)).await;
    let mut feeds = Vec::new();
    for index in 0..5 {
        feeds.push((
            index,
            member_agent(index),
            region.seat(member_agent(index)).await,
        ));
    }
    let outcome = region.send(sender, packet(&body(), Vec::new())).await;
    let Outcome::Stored {
        delivered: delivered_count,
    } = outcome
    else {
        panic!("case 5 stored a notice, got {outcome:?}");
    };
    assert_eq!(
        delivered_count as u32,
        case.number("delivered"),
        "case 5 delivered three"
    );
    assert_eq!(
        case.call_count("connector_calls", "getgroupnotice"),
        delivered_count,
        "522 reads once per delivered member and not once for the walk"
    );

    let rows = region.stored().await;
    assert_eq!(rows.len(), 1);
    let stored = &rows[0];

    // The five rows, matched on their own agent id and not by index.
    let mut reached = Vec::new();
    for (index, agent, feed) in &feeds {
        let got = messages(feed);
        assert_eq!(
            got.len() as u32,
            case.number(&format!("member_{index}_delivered")),
            "member {index} ({agent})"
        );
        // The verdict the rig computed from the same two tests 518 makes, and the two
        // recorded lines beside it. All three are read for every member and not only
        // for the three that arrived, so they sit *above* the `got.is_empty()` test
        // below rather than under it. Case 5 records all five members, including
        // `member_1_verdict=skipped_accept_notices_false` and
        // `member_2_verdict=skipped_agent_powers_lack_receive_notices`; a skipped
        // member is by definition one with nothing delivered, so a comparison placed
        // under that test never reaches either, and the two skip branches and
        // `not_delivered` are unreachable. The doc's "each member's own verdict" then
        // covered three of five. What stays below is only what indexes `got`: the
        // set the three arrived to, and the message itself.
        let accept = case.flag(&format!("member_{index}_accept_notices"));
        let powers: u64 = case
            .value(&format!("member_{index}_agent_powers"))
            .parse()
            .expect("the recorded mask is a number");
        let want = if !accept {
            "skipped_accept_notices_false"
        } else if powers & RECEIVE_NOTICES == 0 {
            "skipped_agent_powers_lack_receive_notices"
        } else if !got.is_empty() {
            "delivered"
        } else {
            "not_delivered"
        };
        assert_eq!(
            case.value(&format!("member_{index}_verdict")),
            want,
            "member {index}'s recorded verdict is the one 518 gives"
        );
        assert_eq!(
            case.flag(&format!("member_{index}_has_receive_notices")),
            powers & RECEIVE_NOTICES != 0,
            "member {index}: the recorded power test"
        );
        assert_eq!(
            case.value(&format!("member_{index}_presence")),
            "root",
            "every member of case 5 holds a root, which the fixture's closing line records"
        );
        if got.is_empty() {
            continue;
        }
        reached.push(*agent);
        witness_message(&got[0], &case, &wire_prefix(&case, *agent), stored);
    }

    assert!(case.flag("delivered_set_is_the_filter_passing_set"));
    assert!(case.flag("every_filter_passing_member_has_a_root_presence"));
    // The set the three arrived to, and not the order they arrived in: the sender,
    // A and D.
    let mut set: Vec<String> = reached.iter().map(Uuid::to_string).collect();
    set.sort();
    let mut want: Vec<String> = [member_a(), member_d(), sender]
        .iter()
        .map(Uuid::to_string)
        .collect();
    want.sort();
    assert_eq!(set, want, "the delivered set");
    // And the recorded order is the rig's, which this file does not reproduce.
    assert_eq!(
        case.value("delivered_order")
            .split(',')
            .collect::<Vec<&str>>()
            .len(),
        delivered_count,
        "the recorded order carries one id per delivered message"
    );
    // The nineteen-byte bucket 1177-1194 writes for a notice with no attachment.
    assert_eq!(
        case.value("wire_0_im_binary_bucket"),
        case.value("wire_2_im_binary_bucket"),
        "all three carry the same no-attachment bucket"
    );
    assert_eq!(
        case.bytes("wire_0_im_binary_bucket").len(),
        env_value("bucket_plain_length") as usize,
        "1177-1194 writes `19 + name.len()` bytes and the name is empty"
    );
    assert_eq!(region.calls(), case.calls("inventory_calls"));
    region.finish().await;
}

/// The seed `FAN_OUT` is case 5's five rows, held to the fixture's own
/// `member_N_*` lines so that the SQL above cannot drift from the record it replays.
#[test]
fn the_fan_out_seed_is_case_5() {
    let case = recorded("5");
    for index in 0..5 {
        let principal = member_agent(index).to_string();
        let held = member_role(index);
        assert!(
            FAN_OUT.contains(&format!("'{GROUP}','{principal}','{held}'")),
            "member {index} ({principal}) holds {}",
            held
        );
        let accept = if case.flag(&format!("member_{index}_accept_notices")) {
            1
        } else {
            0
        };
        assert!(
            FAN_OUT.contains(&format!("'{principal}','{held}',{accept})")),
            "member {index}'s accept flag is the recorded one"
        );
    }
    assert_eq!(
        FAN_OUT.matches("INSERT INTO os_groups_membership").count(),
        1,
        "one membership statement, five rows"
    );
    assert_eq!(
        FAN_OUT
            .matches("INSERT INTO os_groups_rolemembership")
            .count(),
        1,
        "one role statement, five rows"
    );
}

/// 15: the away queue. Six members, four outcomes, one notice.
///
/// The rig's member list holds `MemberA`, `MemberC` and the sender **with a root
/// client** and `AwayOne`, `AwayTwo` and `SkippedAbsent` without one, which is
/// 524's `GetActiveRootClient` answering null and not 518's filter: `SkippedAbsent`
/// is absent *and* carries `AcceptNotices = 0`, so it is turned down by 518 first
/// and never reaches 524 at all, and the case records the difference between the
/// three in `member_N_presence`. `MemberC` is rooted and skipped on the power, so
/// the frame's answer and the filter's are two readings and not one.
///
/// This region seats the three rooted members and **no one else**, and the route
/// behind the away queue is a loopback port nothing listens on, so 527-528's list is
/// carried by [`Region::open_routed`]'s own undeliverable hook: a message the queue
/// hands to the route is taken, fails to place its recipient, and comes back whole
/// in [`Region::away_messages`]. What that witnesses is the queue's own behaviour —
/// which members it took, how many it handed over, what each message said — and not
/// the far region's; the far region is Q944's `GridSendRoute` and
/// `grid_send.rs`'s own tests.
///
/// Four things case 5 does not have are asserted here, because each is a way a
/// wrong implementation could still match case 5:
///
/// * **`GetGroupNotice` is read four times for two delivered members.** 522 sits
///   *inside* the walk and *above* 524, so a member who passes 518 and has no root
///   is read for too. Case 5 records three reads for three delivered members and
///   cannot tell the two apart; case 15's `connector_calls` carries four, and
///   `delivered + away_count` is the figure that has to equal it. A walk that moved
///   522 below 524, or that built one message for the whole list, reads twice.
/// * **The delivered set and the away set are disjoint and together cover every
///   member who passed 518.** Four flags record that, and this test recomputes all
///   four from the two sets it observed rather than reading them back, so the flags
///   are a claim the fixture makes and not a claim it dictates.
/// * **The queue drained.** `away_queue_drained=1` is the rig's `Waiting == 0`
///   after its own workers ran; here it is [`GroupNoticeAway::waiting`] after the
///   settle, with `handed` at the away count and `dropped` at nothing, which is the
///   same figure read off the queue that has to produce it.
/// * **Every away message carries the delivered notice.** `imSessionID` is 453's
///   `UUID.Random()` and cannot be pinned, so the rig records the *relation*
///   `away_N_im_session_id_is_a_delivered_notice_id` and [`witness_away`] requires
///   it against the stored row — the same id the two delivered messages carry.
///
/// Two of the pin's figures have **no analogue here** and are read as the pin's
/// figures rather than reproduced: `to_root_only` is `IMessageTransferModule.cs`
/// 49's defaulted third parameter, which `GroupNoticeSender.cs` 90 leaves at its
/// default by passing two arguments, and `result_notification_passed` is the
/// sender's own completion. Ferroan hands the message to the route and has neither;
/// the route's `send` has no such parameter and the queue holds no task-completion
/// source, for the reason the away module's "What is not here" gives. And
/// `notice_sender_in_flight=4` is the width of the pin's wave, which two messages
/// cannot witness — one worker taking both would record the same list — so it is
/// held by `the_wave_carries_four_at_a_time_and_no_more` in
/// [`ferroan_region::group_notice_away`] and not here.
///
/// The stored row is case 15's own as well: one notice, stored once, and the two
/// away messages read back out of it through [`Region::stored`].
#[tokio::test]
async fn case_15_the_away_queue_takes_the_members_with_no_root() {
    let case = recorded("15");
    let rows = case.with_member_rows();
    let away_count = case.number("away_count") as usize;
    let region = Region::open_routed(AWAY, None, Some(Answer::Null)).await;
    // The members 524 answers a root for, read off the fixture's own per-member
    // `presence` figure and not off an index this file would have to assume: the rig
    // built a client for each of them and none for the rest. Seating one of the
    // absent three would put it on the delivered side of 524 and turn case 15 into
    // case 5.
    let mut feeds = Vec::new();
    for index in 0..rows {
        if case.value(&format!("member_{index}_presence")) != "root" {
            continue;
        }
        let agent = away_agent(index);
        feeds.push((index, agent, region.seat(agent).await));
    }
    assert_eq!(
        feeds.len() as u32,
        case.number("roots"),
        "the frame holds a root for exactly the members the rig built a client for"
    );
    assert_eq!(
        (rows as u32) - feeds.len() as u32,
        case.number("absent"),
        "and holds none for the rest"
    );

    let sender = rig_sender();
    assert_eq!(
        away_agent(rows - 1),
        sender,
        "the sender is case 15's last member, as it is case 5's: the pin does not \
         exclude one from its own notice"
    );
    let outcome = region.send(sender, packet(&body(), Vec::new())).await;
    let Outcome::Stored {
        delivered: delivered_count,
    } = outcome
    else {
        panic!("case 15 stored a notice, got {outcome:?}");
    };
    assert_eq!(
        delivered_count as u32,
        case.number("delivered"),
        "the two rooted members who pass 518"
    );
    assert_eq!(
        case.call_count("connector_calls", "getgroupnotice"),
        delivered_count + away_count,
        "522 sits inside the walk and above 524, so a member with no root is read \
         for too: four reads for two delivered and two away"
    );

    // The wave is a task and the fan-out is the caller, so the settle is on both
    // the queue's own figure and the hook's: `handed` counts a message the route
    // accepted and the route places it afterwards.
    region
        .settle_away("both away messages to reach the route", || {
            region.away.handed() == away_count as u64 && region.away_messages().len() == away_count
        })
        .await;
    assert_eq!(
        region.away.handed(),
        away_count as u64,
        "530-531's list was handed to the route whole"
    );
    assert_eq!(
        region.away.dropped(),
        0,
        "nothing was refused on the way out: 84-85's null transfer module and the \
         route's own queue-full are both answered by the hand-over, and neither \
         happened"
    );
    assert_eq!(
        region.away.waiting(),
        0,
        "the queue is empty once the wave has run"
    );
    assert!(case.flag("away_queue_drained"));

    let rows_stored = region.stored().await;
    assert_eq!(rows_stored.len(), 1);
    let stored = &rows_stored[0];

    // The away list, in the rig's own ordinal order, and the set this test read off
    // the hook.
    let recorded_away: Vec<Uuid> = case
        .value("away_agents")
        .split(',')
        .filter(|text| !text.trim().is_empty())
        .map(|text| {
            Uuid::parse_str(text.trim()).unwrap_or_else(|error| {
                panic!("the recorded away id is not an identifier: {error}")
            })
        })
        .collect();
    assert_eq!(recorded_away.len(), away_count);
    let mut ordinal = recorded_away
        .iter()
        .map(Uuid::to_string)
        .collect::<Vec<String>>();
    ordinal.sort();
    assert_eq!(
        ordinal,
        recorded_away
            .iter()
            .map(Uuid::to_string)
            .collect::<Vec<String>>(),
        "the rig sorts the list ordinally before writing it, which is the only \
         order it fixes for four concurrent workers"
    );
    // The away block's own stamp figure is the rig's fixed second, which no Ferroan
    // run reproduces for the reason [`witness_away`] gives. What it does fix is that
    // 522 built the away messages the same way it built the delivered ones: both
    // blocks carry the same figure, so the stamp is one and not two.
    let delivered_stamp = case.value("wire_0_im_timestamp");
    for index in 0..away_count {
        assert_eq!(
            case.value(&format!("away_{index}_timestamp")),
            delivered_stamp,
            "the away message carries the delivered message's stamp"
        );
    }

    let mut reached: Vec<Uuid> = Vec::new();
    let mut queued: Vec<Uuid> = Vec::new();
    for index in 0..rows {
        let agent = away_agent(index);
        let found = feeds.iter().find(|(_, seen, _)| *seen == agent);
        let rooted = found.is_some();
        let got = found.map(|(_, _, feed)| messages(feed)).unwrap_or_default();
        let accept = case.flag(&format!("member_{index}_accept_notices"));
        let powers: u64 = case
            .value(&format!("member_{index}_agent_powers"))
            .parse()
            .expect("the recorded mask is a number");

        // 518's two tests in the pin's order, then 524, then 527. The away branch
        // sits where case 5's had `not_delivered`, because a member this case puts
        // in the away list is by definition one with nothing delivered *here*.
        let want = if !accept {
            "skipped_accept_notices_false"
        } else if powers & RECEIVE_NOTICES == 0 {
            "skipped_agent_powers_lack_receive_notices"
        } else if !got.is_empty() {
            "delivered"
        } else if recorded_away.contains(&agent) {
            "away_queued"
        } else {
            "not_delivered"
        };
        assert_eq!(
            case.value(&format!("member_{index}_verdict")),
            want,
            "member {index} ({agent})"
        );
        assert_eq!(
            case.flag(&format!("member_{index}_has_receive_notices")),
            powers & RECEIVE_NOTICES != 0,
            "member {index}: the recorded power test"
        );
        assert_eq!(
            case.value(&format!("member_{index}_presence")),
            if rooted { "root" } else { "absent" },
            "member {index}: the rig's presence figure is the frame's own, and it \
             is 524's answer and not 518's"
        );
        assert_eq!(
            case.number(&format!("member_{index}_delivered")) as usize,
            got.len(),
            "member {index} ({agent})"
        );
        if !got.is_empty() {
            reached.push(agent);
            witness_message(&got[0], &case, &wire_prefix(&case, agent), stored);
        }
        assert_eq!(
            case.flag(&format!("member_{index}_away_queued")),
            recorded_away.contains(&agent),
            "member {index} ({agent})"
        );
        if recorded_away.contains(&agent) {
            queued.push(agent);
        }
    }

    // The away messages themselves, each matched to the block whose own
    // `to_agent_id` names its destination.
    let handed = region.away_messages();
    assert_eq!(handed.len(), away_count);
    for agent in &queued {
        let message = handed
            .iter()
            .find(|candidate| candidate.to_agent_id == *agent)
            .unwrap_or_else(|| panic!("the route took no message addressed to {agent}"));
        witness_away(message, &case, &away_prefix(&case, *agent), stored);
    }

    // The four set relations, recomputed from the two sets above and then required
    // to be the fixture's own claims.
    let passing: Vec<Uuid> = (0..rows)
        .filter(|index| {
            case.flag(&format!("member_{index}_accept_notices"))
                && case.flag(&format!("member_{index}_has_receive_notices"))
        })
        .map(away_agent)
        .collect();
    assert_eq!(
        passing.len(),
        delivered_count + away_count,
        "four of the six pass 518: member 3 (`SkippedAbsent`) is turned down by the \
         acceptNotices test and member 4 (`MemberC`) by the powers one, and the four \
         that pass are the two delivered and the two away"
    );
    for agent in &passing {
        assert!(
            reached.contains(agent) || queued.contains(agent),
            "{agent} passed 518 and is neither delivered nor away"
        );
    }
    assert!(
        reached.iter().all(|agent| !queued.contains(agent)),
        "the two sets are disjoint: a member is delivered here **or** away, never \
         both"
    );
    assert!(case.flag("away_agents_are_the_filter_passing_absent_members"));
    assert!(case.flag("delivered_agents_are_the_filter_passing_root_members"));
    assert!(case.flag("delivered_and_away_are_disjoint"));
    assert!(case.flag("delivered_and_away_cover_the_filter_passing_members"));

    assert_eq!(region.calls(), case.calls("inventory_calls"));
    region.finish().await;
}

/// The seed `AWAY` is case 15's six rows, held to the fixture's own `member_N_*`
/// lines and to [`away_role`]'s reading of each recorded mask, so that the SQL above
/// cannot drift from the record it replays.
#[test]
fn the_away_seed_is_case_15() {
    let case = recorded("15");
    let rows = case.with_member_rows();
    assert_eq!(rows, 6, "case 15 holds six members");
    for index in 0..rows {
        let principal = away_agent(index).to_string();
        let held = away_role(index);
        assert!(
            AWAY.contains(&format!("'{GROUP}','{principal}','{held}'")),
            "member {index} ({principal}) holds {}",
            held
        );
        let accept = if case.flag(&format!("member_{index}_accept_notices")) {
            1
        } else {
            0
        };
        assert!(
            AWAY.contains(&format!("'{principal}','{held}',{accept})")),
            "member {index}'s accept flag is the recorded one"
        );
    }
    assert_eq!(
        AWAY.matches("INSERT INTO os_groups_membership").count(),
        1,
        "one membership statement, six rows"
    );
    assert_eq!(
        AWAY.matches("INSERT INTO os_groups_rolemembership").count(),
        1,
        "one role statement, six rows"
    );
    assert_eq!(
        case.number("roots") + case.number("absent"),
        rows as u32,
        "every member is one or the other"
    );
}

/// 6: the delivered message carries the attachment, and the stored row carries the
/// sender's own item — which is the pin's `?? item` fallback at 501,
/// `HoldNoticeAttachment` (685-719) not being ported. Q771 (P5.29) owns the copy.
#[tokio::test]
async fn case_6_the_delivered_message_carries_the_attachment() {
    let case = recorded("6");
    let sender = rig_sender();
    let region = Region::open(
        &format!(
            "{}{}",
            member(&sender.to_string(), &role_send().to_string(), true),
            member(&member_a().to_string(), &role_receive().to_string(), true),
        ),
        None,
        Some(Answer::Item {
            permissions: case.number("item_current_permissions"),
            asset_type: rig_asset_type(),
        }),
    )
    .await;
    let to_feed = region.seat(member_a()).await;
    let from_feed = region.seat(sender).await;
    let outcome = region
        .send(sender, packet(case.value("body"), case.bytes("bucket")))
        .await;
    let Outcome::Stored {
        delivered: delivered_count,
    } = outcome
    else {
        panic!("case 6 stored a notice, got {outcome:?}");
    };
    assert_eq!(delivered_count as u32, case.number("delivered"));
    assert_eq!(case.call_count("connector_calls", "getgroupnotice"), 1);

    let rows = region.stored().await;
    assert_eq!(rows.len(), 1);
    let stored = &rows[0];
    assert_eq!(
        stored.has_attachment,
        i64::from(case.flag("stored_has_attachment")),
        "495's claim"
    );
    assert_eq!(
        stored.attachment_type,
        case.number("stored_attachment_type") as i64,
        "505's `attached.AssetType`, the rig's Notecard"
    );
    assert_eq!(
        case.value("stored_attachment_type").to_string(),
        rig_value("asset_type_value"),
        "the rig's asset type is the fixture's own"
    );
    assert_eq!(
        stored.attachment_name,
        case.empty_or("stored_attachment_name"),
        "506's `attached.Name`"
    );
    assert_eq!(
        stored.attachment_name,
        rig_value("item_name"),
        "the item's name is the rig's"
    );
    assert_eq!(
        stored.attachment_item_id,
        case.value("stored_attachment_item_id"),
        "507's `attached.ID`"
    );
    assert_eq!(
        stored.attachment_owner_id,
        case.value("stored_attachment_owner_id"),
        "508's `attached.Owner`"
    );
    assert!(case.flag("stored_item_is_the_sender_item"));
    assert_eq!(
        case.id("attachment_owner_id"),
        rig_sender(),
        "case 6's bucket names the sender as the owner, which 480 proved"
    );

    // 522's read names the zero agent, which is the witness the correction to
    // `crates/ferroan-region/src/group_notices.rs`'s doc paragraph rests on: the
    // fan-out passes `UUID.Zero` to `CreateGroupNoticeIM` and not the member.
    let requests = case.value("get_group_notice_requests");
    let (key, agent) = requests
        .split_once('=')
        .expect("the recorded request names its agent");
    assert_eq!(key, "requesting_agent");
    assert_eq!(agent, Uuid::nil().to_string());
    assert!(case.flag("id_is_the_one_just_stored"));
    assert!(case.flag("id_is_a_notice_the_rig_holds"));

    let delivered = messages(&to_feed);
    assert_eq!(delivered.len(), delivered_count);
    witness_message(
        &delivered[0],
        &case,
        &wire_prefix(&case, member_a()),
        stored,
    );
    assert!(case.flag("im_to_agent_id_is_the_member"));
    assert!(case.flag("im_dialog_is_group_notice"));
    assert!(case.flag("im_from_agent_id_is_the_group"));
    assert!(case.flag("im_from_agent_id_is_not_the_sender"));
    assert!(case.flag("im_from_agent_name_is_the_stored_from_name"));
    assert!(case.flag("im_message_is_the_stored_pair"));
    assert!(case.flag("im_im_session_id_is_the_stored_notice_id"));
    assert!(case.flag("im_timestamp_is_the_stored_timestamp"));
    assert_eq!(
        case.value("im_from_agent_id"),
        stored.group_id,
        "the message comes from the group the row belongs to"
    );
    assert_ne!(
        case.id("im_from_agent_id"),
        rig_sender(),
        "1172 stamps the group and not the sender"
    );
    assert_eq!(
        case.empty_or("im_message"),
        format!("{}|{}", stored.subject, stored.message),
        "the message is the stored pair rejoined"
    );
    assert_eq!(
        delivered[0].message_block.binary_bucket.len(),
        case.number("im_binary_bucket_length") as usize,
        "1177-1194's `19 + name.len()`"
    );
    assert!(case.flag("attachment_hold_attempted"));
    assert!(
        messages(&from_feed).is_empty(),
        "the sender is skipped by 518"
    );
    // The three calls the hold would have made and which nothing here asks. The
    // fixture records four; the divergence is the last three, and the module doc,
    // `docs/found/Q942.md` and `docs/limits/` all name them.
    assert_eq!(
        region.calls(),
        vec!["getitem".to_string()],
        "485's read only: the fixture records GetItem, GetFolder, AddFolder and \
         AddItem, and the hold that asks the last three is Q771's"
    );
    region.finish().await;
}

/// The branch 485's null answers and 486's `if (item != null)` guards: a notice
/// stored with 495's claim and the four defaults, and no alert.
#[tokio::test]
async fn a_null_item_stores_the_claim_without_the_item() {
    let sender = rig_sender();
    let region = Region::open(
        &member(&sender.to_string(), &role_send().to_string(), true),
        None,
        Some(Answer::Null),
    )
    .await;
    let feed = region.seat(sender).await;
    let outcome = region
        .send(
            sender,
            packet(&body(), attachment_bucket(rig_item(), rig_sender())),
        )
        .await;
    let Outcome::Stored {
        delivered: delivered_count,
    } = outcome
    else {
        panic!("a null item still stores the notice, got {outcome:?}");
    };
    assert_eq!(delivered_count, 0, "the sender holds no ReceiveNotices");
    assert!(
        alerts(&feed).is_empty(),
        "486 admits a null item without an alert"
    );
    let rows = region.stored().await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].has_attachment, 1, "495's claim stands");
    assert_eq!(rows[0].attachment_type, 0);
    assert_eq!(rows[0].attachment_name, "");
    assert_eq!(rows[0].attachment_item_id, Uuid::nil().to_string());
    assert_eq!(rows[0].attachment_owner_id, Uuid::nil().to_string());
    assert_eq!(region.calls(), vec!["getitem".to_string()]);
    region.finish().await;
}

/// The same shape over a region that names no inventory service at all: 485 has no
/// client to ask, the arm answers the caller's null branch and stores the notice.
#[tokio::test]
async fn a_region_naming_no_inventory_service_stores_the_claim_without_the_item() {
    let sender = rig_sender();
    let region = Region::open(
        &member(&sender.to_string(), &role_send().to_string(), true),
        None,
        None,
    )
    .await;
    assert!(
        region.inventory.is_none(),
        "no listener and no client: the region names no inventory service"
    );
    let feed = region.seat(sender).await;
    let outcome = region
        .send(
            sender,
            packet(&body(), attachment_bucket(rig_item(), rig_sender())),
        )
        .await;
    assert!(matches!(outcome, Outcome::Stored { .. }), "got {outcome:?}");
    assert!(
        alerts(&feed).is_empty(),
        "the missing service is not an alert"
    );
    let rows = region.stored().await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].has_attachment, 1);
    assert_eq!(rows[0].attachment_item_id, Uuid::nil().to_string());
    region.finish().await;
}

/// A bucket whose first byte claims nothing takes no attachment, which is case 4's
/// and case 5's bucket and not an error: 458's test fails and the notice is stored
/// without one.
#[tokio::test]
async fn a_bucket_with_no_claim_stores_no_attachment() {
    let sender = rig_sender();
    let region = Region::open(
        &member(&sender.to_string(), &role_send().to_string(), true),
        None,
        Some(Answer::Null),
    )
    .await;
    let outcome = region
        .send(sender, packet(&body(), no_attachment_bucket()))
        .await;
    let Outcome::Stored { .. } = outcome else {
        panic!("a claim-free bucket still stores the notice, got {outcome:?}");
    };
    let rows = region.stored().await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].has_attachment, 0);
    assert!(
        region.calls().is_empty(),
        "458's test fails and 485 is never asked"
    );
    region.finish().await;
}

/// `region.group-notice-posts`: eight create paths in flight and the ninth reports
/// the bound and starts no task. The post is the answer `circuit.rs`'s switch
/// expects, which is what makes the refusal invisible to the viewer and visible in
/// the diagnostics.
#[tokio::test]
// As `avatar_picker`'s two gated readers: the hold spans this body's awaits and
// the lint denies the span.
#[allow(clippy::await_holding_lock)]
async fn the_post_bound_spends_eight_places_and_reports_the_ninth() {
    // Q958's gate, held for the whole body. The store both reads below bracket is
    // process-global, and this binary's other tests *clear* it with
    // `ferroan_diag::reset_run` — `group_notices`' four bound tests directly and
    // `the_start_clears_the_readout_before_it_loads` through
    // `region_restart::prepare`. A clear landing between a snapshot and its
    // re-read answers zero for the entry, because the metric line is simply gone
    // and `limit_hits`' `unwrap_or(0)` turns that into zero, so `after - before`
    // subtracts with overflow. `crate::diag_serial` says why one gate and not a
    // copy per module.
    let _diag = crate::diag_serial::hold();
    let sender = rig_sender();
    let region = Region::open(
        &member(&sender.to_string(), &role_send().to_string(), true),
        None,
        Some(Answer::Null),
    )
    .await;
    let feed = region.seat(sender).await;
    let posts = Arc::new(Semaphore::new(MAX_NOTICE_POSTS));

    // The eight places the semaphore holds, taken here and held for the whole test:
    // a permit the test owns is the same eight the dispatch would own.
    let mut held = Vec::new();
    for _ in 0..MAX_NOTICE_POSTS {
        held.push(
            posts
                .clone()
                .try_acquire_owned()
                .expect("the first eight places are free"),
        );
    }
    let before = limit_hits(ferroan_diag::REGION_GROUP_NOTICE_POSTS, "drop");
    let answer = group_notice_post(&region.notices, &posts, sender, packet(&body(), Vec::new()));
    assert!(
        matches!(answer, SceneAnswer::Ready(Ok(SceneReply::Applied))),
        "the refusal is the pin's own answer: the viewer reads none"
    );
    region.barrier(sender).await;
    assert_eq!(
        limit_hits(ferroan_diag::REGION_GROUP_NOTICE_POSTS, "drop") - before,
        1,
        "the ninth post reported the bound once"
    );
    assert!(region.stored().await.is_empty(), "the ninth ran no work");
    assert!(alerts(&feed).is_empty(), "and sent nothing");

    // With the places free the same post runs, which is what tells the refusal
    // apart from a region that is simply off.
    drop(held);
    let before = limit_hits(ferroan_diag::REGION_GROUP_NOTICE_POSTS, "drop");
    let answer = group_notice_post(&region.notices, &posts, sender, packet(&body(), Vec::new()));
    // Q942's FIX 1: an accepted post answers the marked parts shape — the hold is
    // marked with the post and the driver is what the circuit's worker drives.
    // Driving it to its end is running the arm: the store write and the member walk
    // are over when it returns, and the test waits on the driver and not on the
    // store the way the spawned task it replaced could not be waited on.
    let SceneAnswer::Parts(mut driver, mut parts, hold) = answer else {
        panic!("an accepted post answers the shape the worker drives");
    };
    assert!(
        hold.as_ref().is_some_and(WriteHold::holding),
        "the hold is marked with the post, so a circuit that goes away before the \
         driver's first poll still has the arm waited out"
    );
    driver.as_mut().await;
    assert!(
        matches!(parts.recv().await, Some(Ok(SceneReply::Applied))),
        "the driver leaves the arm's end as the one part"
    );
    let rows = region.stored().await;
    assert_eq!(rows.len(), 1, "the ninth ran after all");
    assert_eq!(
        limit_hits(ferroan_diag::REGION_GROUP_NOTICE_POSTS, "drop") - before,
        0,
        "the post that got a place reported nothing"
    );
    region.finish().await;
}

/// Q942's self-review round, finding 6: the hold stays marked across the whole
/// arm, and the midpoint is witnessed and not only the post. The mutation this
/// test exists for moves `notice_arm`'s `hold.release()` above the
/// `on_instant_message` await — giving the wait up before the work runs — which
/// every other test in the change leaves green while a viewer who sends a notice
/// and logs out has the notice cancelled halfway through the store or the member
/// walk, the exact caution both READMEs and `region.group-notice-posts.md` claim
/// is handled. The rig drives the region's own `group_notice_post` answer with
/// the connector parked inside 485's `GetItem`: the call is recorded, the reply
/// is held, and the hold is read at the midpoint. The client-side ordering test
/// substitutes a hand-built copy of the answer shape and cannot see this, and the
/// post tests above await the driver themselves and can only read the hold at the
/// post.
///
/// The packet carries the rig's attachment bucket and not an empty one, because
/// 485 is only reached on the attachment path: 458's test fails on a bucket that
/// claims nothing and the arm never asks, which
/// [`a_bucket_with_no_claim_stores_no_attachment`] already records. An empty
/// bucket here would leave the listener never called, so the arrival wait below
/// would time out on an arm that had run to its end without ever parking — the
/// first form of this test, and the reason the wait is a witness and not a formality.
#[tokio::test]
async fn the_hold_stays_marked_while_the_driver_is_parked_midway_through_the_arm() {
    let sender = rig_sender();
    let mut region = Region::open_held(
        &member(&sender.to_string(), &role_send().to_string(), true),
        None,
        Some(Answer::Null),
    )
    .await;
    region.seat(sender).await;
    let posts = Arc::new(Semaphore::new(MAX_NOTICE_POSTS));

    let answer = group_notice_post(
        &region.notices,
        &posts,
        sender,
        packet(&body(), attachment_bucket(rig_item(), rig_sender())),
    );
    let SceneAnswer::Parts(mut driver, mut parts, hold) = answer else {
        panic!("an accepted post answers the shape the worker drives");
    };
    assert!(
        hold.as_ref().is_some_and(WriteHold::holding),
        "the hold is marked with the post, as the bound test reads it"
    );

    // The worker plays the circuit's group worker: the driver runs on its own
    // task so the test can read the hold at the midpoint, the way a circuit that
    // goes away mid-arm would find it.
    let worker = tokio::spawn(async move { driver.as_mut().await });
    // The arrival wait is bounded by wall time and not by a count of polls. A
    // count is a bound that moves with the host — each poll costs its sleep plus a
    // scheduling turn — and this arm's first two steps are a store read and a
    // connect to the listener, both of which a loaded box stretches. Ten seconds is
    // far past what those cost on an idle one, so a timeout here is a real failure
    // and not a slow host.
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    let mut arrived = false;
    while std::time::Instant::now() < deadline {
        if !region.calls().is_empty() {
            arrived = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    assert!(
        arrived,
        "the driver never reached 485's GetItem inside the ten-second bound, so \
         the midpoint below would witness nothing"
    );

    // The midpoint: the driver is parked inside the arm's await, 503's write is
    // not reached and the arm's end has not been left. A hold released before
    // the work ran reads `false` here, and that read is the mutation.
    assert!(
        hold.as_ref().is_some_and(WriteHold::holding),
        "the hold is still marked while the driver is parked part-way through \
         on_instant_message: the mark spans the whole arm, so a circuit that goes \
         away now still has the store write and the member walk waited out"
    );
    assert!(
        region.stored().await.is_empty(),
        "503's write is past the parked call and not reached"
    );
    assert!(
        parts.try_recv().is_err(),
        "the arm's end is the one part and it has not been left"
    );

    region.release_park();
    worker.await.expect("the driver's task runs to its end");
    assert!(
        matches!(parts.recv().await, Some(Ok(SceneReply::Applied))),
        "the driver leaves the arm's end as the one part, after the release"
    );
    assert!(
        !hold.as_ref().is_some_and(WriteHold::holding),
        "the hold is given up after the work and not before"
    );
    let rows = region.stored().await;
    assert_eq!(rows.len(), 1, "503's write ran after the release");
    region.finish().await;
}

/// `region.group-notice-fanout`: 515's answer is cut before the walk and the cut
/// reports the count the list held, which is what the pin's uncapped list would
/// have walked.
#[tokio::test]
// As `avatar_picker`'s two gated readers: the hold spans this body's awaits and
// the lint denies the span.
#[allow(clippy::await_holding_lock)]
async fn the_fan_out_bound_cuts_the_member_list_and_reports() {
    // Q958's gate, held for the whole body, and taken before `fanout_guard` below
    // everywhere in this file. The two answer different hazards: this one is a
    // *clear* of the process-global store by another module's test, which a lock
    // private to this file cannot answer, and that one is two drivers of one id
    // inside it. `crate::diag_serial` says why one gate and not a copy per module.
    let _diag = crate::diag_serial::hold();
    let mut sql = member(&rig_sender().to_string(), &role_send().to_string(), true);
    // One more member than the cut holds, so the list is over it. Every one of them
    // answers `AcceptNotices = 0` and holds no role, so the walk the bound leaves is
    // cheap and delivers nothing: this test measures the report and not the
    // delivery.
    for index in 0..MAX_NOTICE_FANOUT {
        sql.push_str(&member_sql(
            &format!("76700030-0000-4000-8000-{index:012x}"),
            &Uuid::nil().to_string(),
            false,
        ));
    }
    let region = Region::open(&sql, None, Some(Answer::Null)).await;
    let feed = region.seat(rig_sender()).await;
    let asked = region
        .notices
        .groups
        .group_members(rig_sender(), rig_group())
        .await
        .expect("the member list reads")
        .len();
    assert_eq!(
        asked,
        MAX_NOTICE_FANOUT + 1,
        "the list holds one more than the cut"
    );
    let guard = fanout_guard().await;
    let before = limit_hits(ferroan_diag::REGION_GROUP_NOTICE_FANOUT, "drop");
    let outcome = region.send(rig_sender(), packet(&body(), Vec::new())).await;
    let Outcome::Stored {
        delivered: delivered_count,
    } = outcome
    else {
        panic!("the cut still stores the notice, got {outcome:?}");
    };
    assert_eq!(delivered_count, 0, "every member declined notices");
    assert_eq!(
        limit_hits(ferroan_diag::REGION_GROUP_NOTICE_FANOUT, "drop") - before,
        1,
        "the over-long list reported the bound once"
    );
    // Released here and not at the end of the test: what the guard serialises is the
    // two counter spans, and the two assertions below read the feed and the stored
    // row rather than the store.
    drop(guard);
    assert!(alerts(&feed).is_empty(), "and alerted nobody");
    assert_eq!(region.stored().await.len(), 1, "the notice was stored");
    region.finish().await;
}

/// A list within the cut reports nothing, which is what tells the bound above apart
/// from a bound that always fires.
#[tokio::test]
// As `avatar_picker`'s two gated readers: the hold spans this body's awaits and
// the lint denies the span.
#[allow(clippy::await_holding_lock)]
async fn a_list_within_the_cut_reports_nothing() {
    // Q958's gate, held for the whole body, and taken before `fanout_guard` below
    // as the test above takes it. See that comment for what the two answer.
    let _diag = crate::diag_serial::hold();
    // `FAN_OUT` alone: it already holds the sender, holding
    // `SendNotices | ReceiveNotices`, so 440's test passes and six members walk —
    // one more than the cut's bound is about and five fewer than it.
    let region = Region::open(FAN_OUT, None, Some(Answer::Null)).await;
    let guard = fanout_guard().await;
    let before = limit_hits(ferroan_diag::REGION_GROUP_NOTICE_FANOUT, "drop");
    region.send(rig_sender(), packet(&body(), Vec::new())).await;
    assert_eq!(
        limit_hits(ferroan_diag::REGION_GROUP_NOTICE_FANOUT, "drop") - before,
        0,
        "case 5's five members are within the cut"
    );
    drop(guard);
    region.finish().await;
}

/// The accept flag 518's first test reads is the member's own column, and the two
/// verdicts case 5 records are the two the column answers. Q759 (row P5.24c, lane
/// G) writes it through `SetGroupAcceptNotices` and is not merged into this
/// branch's base; the brief names the reader and this is it —
/// `os_groups_membership.AcceptNotices`, read at `GetGroupMembers`'
/// `record.accept_notices` and at `membership_of`'s same field.
#[tokio::test]
async fn the_accept_notices_column_is_the_member_s_own_choice() {
    let case = recorded("5");
    for index in 0..5 {
        let agent = member_agent(index);
        let want = case.flag(&format!("member_{index}_accept_notices"));
        let region = Region::open(
            &member(&agent.to_string(), &member_role(index).to_string(), want),
            None,
            Some(Answer::Null),
        )
        .await;
        let members = region
            .notices
            .groups
            .group_members(agent, rig_group())
            .await
            .expect("the member list reads");
        assert_eq!(members.len(), 1, "one member of one group");
        assert_eq!(
            members[0].accept_notices, want,
            "member {index}: the column answers what the rig recorded"
        );
        // The powers the same row gives are the recorded mask, which is the second
        // half of 518's filter and is read from the same member list.
        assert_eq!(
            members[0].agent_powers,
            case.value(&format!("member_{index}_agent_powers"))
                .parse::<u64>()
                .expect("the recorded mask is a number"),
            "member {index}: the roles give the recorded powers"
        );
        region.finish().await;
    }
}

/// The post the switch makes answers what `circuit.rs`'s group worker drives, in
/// both of the states it can be in. Q942's FIX 1: an accepted post answers the
/// marked parts shape — the hold is marked with the post, the driver runs the arm
/// to its end and leaves the one part, and the worker takes the next request only
/// after it has, which is the order the pin's one job queue gives
/// (`JobEngine.cs` 246). A post the region is off for answers
/// `Ready(Ok(SceneReply::Applied))` at once and spends no place, because there is
/// no work to hold — as 429-430's return answers nothing.
#[tokio::test]
async fn the_post_answer_leaves_when_the_work_is_done() {
    let sender = rig_sender();
    let sql = member(&sender.to_string(), &role_send().to_string(), true);
    let on = Region::open(&sql, None, Some(Answer::Null)).await;
    let posts = Arc::new(Semaphore::new(MAX_NOTICE_POSTS));
    let answer = group_notice_post(&on.notices, &posts, sender, packet(&body(), Vec::new()));
    let SceneAnswer::Parts(mut driver, mut parts, hold) = answer else {
        panic!("an accepted post answers the shape the worker drives");
    };
    assert!(
        hold.as_ref().is_some_and(WriteHold::holding),
        "the hold is marked with the post, so a circuit that goes away before the \
         driver's first poll still has the arm waited out"
    );
    driver.as_mut().await;
    assert!(
        matches!(parts.recv().await, Some(Ok(SceneReply::Applied))),
        "the driver leaves the arm's end as the one part"
    );
    let rows = on.stored().await;
    assert_eq!(
        rows.len(),
        1,
        "the post ran the arm, and the answer left when the work was done"
    );
    on.finish().await;

    let off = Region::open(&sql, Some("false"), Some(Answer::Null)).await;
    let answer = group_notice_post(&off.notices, &posts, sender, packet(&body(), Vec::new()));
    assert!(
        matches!(answer, SceneAnswer::Ready(Ok(SceneReply::Applied))),
        "a region with notices off answers the same and spends no place"
    );
    assert_eq!(posts.available_permits(), MAX_NOTICE_POSTS);
    assert!(off.stored().await.is_empty(), "and ran no work");
    off.finish().await;
}

/// The rig group names no owners role, which is why `RIG` gives it the zero id: a
/// group that named one would hand every member `ALL_POWERS` and case 5's two
/// recorded masks would be wrong.
#[test]
fn the_rig_group_names_no_owners_role() {
    assert!(
        RIG.contains("'00000000-0000-0000-0000-000000000000');"),
        "the rig group's OwnerRoleID is the zero id"
    );
    // The five roles are distinct, and none of them is the group's owners role.
    let roles = [
        role_send(),
        role_receive(),
        role_send_receive(),
        role_all(),
        role_send_visible(),
    ];
    let mut seen: Vec<Uuid> = Vec::new();
    for role in roles {
        assert_ne!(role, Uuid::nil());
        assert!(!seen.contains(&role), "the five roles are distinct");
        seen.push(role);
    }
}

/// The message the fan-out builds is Q767's `notice_im` and not a second builder,
/// which is what the brief's "use it" asks for. One assertion that the two agree on
/// the shape, so a change in either is caught here and not only in Q767's own.
#[test]
fn the_fan_out_builds_the_message_q767_ported() {
    // A recipient that is not the sender and a notice the rig does not hold, so
    // that the not-found branch at 1196-1204 is the one taken. The fan-out passes
    // `Uuid::nil()` as the requester (case 6's
    // `get_group_notice_requests=requesting_agent=00000000-...`), and 523 then
    // overwrites the destination with the member.
    let recipient = member_a();
    let notice = Uuid::from_u128(0x0e);
    let message = notice_im(recipient, notice, DIALOG_GROUP_NOTICE, None);
    assert_eq!(
        message.from_agent_id,
        Uuid::nil(),
        "1172 stamps the group's id, and a read that answered nothing has none"
    );
    assert_eq!(
        message.to_agent_id, recipient,
        "523 overwrites the destination"
    );
    assert_eq!(
        message.dialog,
        env_value("dialog_group_notice") as u8,
        "the fixture records dialog 32"
    );
    assert_eq!(message.dialog, DIALOG_GROUP_NOTICE);
    assert_eq!(
        message.im_session_id, notice,
        "1160 keeps the notice's session id even on the not-found branch"
    );
    assert!(message.from_group, "1163 sets fromGroup on both branches");
    assert_eq!(message.offline, 1, "1201 keeps offline on both branches");
    assert_eq!(message.position, [0.0; 3], "1166's zero position");
    assert_eq!(message.parent_estate_id, 0);
    assert_eq!(message.region_id, Uuid::nil());
    assert_eq!(message.from_agent_name, "");
    // The not-found branch at 1196-1204 is what a read that answers nothing gives,
    // and the pin's own answer: the empty message, the empty bucket and the wall
    // clock, which the fixture's header says it proves against the run window and
    // records nothing.
    assert!(message.message.is_empty());
    assert!(message.binary_bucket.is_empty());
    assert!(message.timestamp > 0, "1200's wall-clock second");
    // The invitation the grid arm also forwards is a second number and the fixture
    // records both.
    assert_eq!(
        env_value("dialog_group_invitation"),
        u64::from(ferroan_region::group_notice_delivery::DIALOG_GROUP_INVITATION)
    );
}

// --------------------------------------------- the arm's own, not recorded below

/// 458-475: the bucket's first byte claims an item and the document past the
/// fifteen-byte prefix does not decode, so 471 catches and 474 returns — no alert,
/// nothing stored and no fan-out.
///
/// **Not recorded.** Every case the fixture holds either claims nothing — case 4's
/// nineteen-byte bucket starts with the zero flag byte 458 tests, so it never
/// reaches 462 — or decodes to a map, cases 1c, 1d and 6 — and no case puts a
/// document 467 cannot cast in front of the arm. The two shapes below are the two
/// throws inside that one `try`, read off the pin's branch and not off a recording:
/// 465's `binBucket.Substring(15)` running past the end of a short text, and 467's
/// `DeserializeLLSDXml` answering undef where the `(OSDMap)` cast then throws.
///
/// The prefix is the length the fixture measures — `env bucket_prefix_length`, 15,
/// which [`the_bucket_this_builds_is_the_recorded_one`] holds to the recorded hex —
/// and the group is case 5's five rows with all five seated, the fifth being the
/// sender. So a region that decoded the document, stored the notice and walked 515
/// would deliver to three of them and this test would fail rather than pass on an
/// empty group.
#[tokio::test]
async fn a_bucket_that_does_not_decode_stores_nothing_and_reaches_no_member() {
    let sender = rig_sender();
    let region = Region::open(FAN_OUT, None, Some(Answer::Null)).await;
    let mut feeds = Vec::new();
    for index in 0..5 {
        let agent = member_agent(index);
        let feed = region.seat(agent).await;
        feeds.push((agent, feed));
    }
    assert!(
        feeds.iter().any(|(agent, _)| *agent == sender),
        "case 5's fifth row is the sender, so the alert leg has a feed to read"
    );

    let mut not_llsd = vec![b'A'; env_value("bucket_prefix_length") as usize];
    not_llsd.extend_from_slice(b"this is not an LLSD document");
    for (name, bucket) in [
        ("467's document is not a map", not_llsd),
        ("465's Substring(15) runs past the end", vec![1u8, 2, 3]),
    ] {
        let outcome = region.send(sender, packet(&body(), bucket)).await;
        assert_eq!(outcome, Outcome::Undecodable, "{name}");
    }

    assert!(
        region.calls().is_empty(),
        "480 and 485 sit past 471's catch, so the inventory service was never \
         asked, got {:?}",
        region.calls()
    );
    assert!(region.stored().await.is_empty(), "503 was never reached");

    // Both readers below drain the feed, so one read serves both: a test that called
    // [`alerts`] and then [`messages`] on the same feed would find the second empty
    // whatever the arm did, and the negative assertion would witness nothing.
    for (agent, feed) in &feeds {
        let packets = feed.take_avatar_packets(usize::MAX);
        let mut alert = Vec::new();
        let mut message = 0;
        for packet in &packets {
            match packet {
                AvatarPacket::AgentAlertModal(text, modal) => alert.push((text.clone(), *modal)),
                AvatarPacket::InstantMessage(_) => message += 1,
                _ => {}
            }
        }
        assert!(
            alert.is_empty(),
            "{agent}: 474 returns and 473 is a debug line, so none of the four \
             alert texts went out, got {alert:?}"
        );
        assert_eq!(
            message, 0,
            "{agent}: 515 never ran, so no member was reached"
        );
    }
    region.finish().await;
}

// ------------------------------------------------ the bucket's map, 468-469

/// A bucket carrying `document` past the fixture's own prefix, its first byte being
/// 458's non-zero claim. [`attachment_bucket`] is the fixture's shape and this is
/// the six shapes no case holds.
fn bucket_with(document: &str) -> Vec<u8> {
    let mut bucket = vec![b'A'; env_value("bucket_prefix_length") as usize];
    bucket.extend_from_slice(document.as_bytes());
    bucket
}

/// 468-469's two indexer reads on the seven shapes of value no recorded case holds,
/// and 477's zero test on the pair each of them leaves.
///
/// **Not recorded.** Cases 1c, 1d and 6 each hold a map whose two keys are present
/// and whose two values are `<uuid>` elements, the one shape the fixture reaches, and
/// case 4 claims nothing at 458 and never enters the `try`. No case puts an absent
/// key, a non-uuid value, a 16-byte binary value or a uuid text in one of the four
/// shapes `UUID.TryParse` refuses in front of the arm.
///
/// Every expectation below is read off the pinned C# and off the OpenMetaverse source
/// the pin calls, and not off a recording: `GroupsModule.cs` 460-461, which declare
/// both ids the zero id *before* the `try` and so answer 477's false with no
/// statement having thrown; 468-469, the two reads; and `StructuredData.cs` 92
/// (`OSDType.Unknown`, which `new OSD()`'s field initialiser gives the indexer's
/// answer), 478 (the base `AsUUID` and its `default: return UUID.Zero`), 1430, 1524
/// and 1571 (the three overrides, `OSDUTF8`, `OSDString` and `OSDUUID`) and 1635 and
/// 1666 (`OSDUri` and `OSDBinary`, which override nothing). The reviewer's own run of
/// Pin10 saw the first two documents below stored and delivered as ordinary notices.
///
/// The seed is case 5's five rows with all five seated, as
/// [`a_bucket_that_does_not_decode_stores_nothing_and_reaches_no_member`] uses it:
/// three of the five hold `ReceiveNotices` and accept, so a document that *did*
/// decode to two real ids would store an attachment and deliver three messages, and
/// this test would fail rather than pass on a group nobody was reached.
#[tokio::test]
async fn a_bucket_whose_map_holds_no_uuid_stores_an_ordinary_notice() {
    use base64::Engine as _;
    let binary = |id: Uuid| base64::engine::general_purpose::STANDARD.encode(id.as_bytes());
    let (item, owner) = (rig_item(), rig_sender());
    // Each document and the pair 468-469 must answer for it. Five leave one id the
    // zero id and two leave both, and 477 tests the pair, so every one of the seven
    // takes its false branch.
    let documents = [
        (
            "468's map holds neither key",
            "<llsd><map></map></llsd>".to_owned(),
            (Uuid::nil(), Uuid::nil()),
        ),
        (
            "468's item_id is 16 bytes of binary",
            format!(
                "<llsd><map><key>item_id</key><binary>{}</binary>\
                 <key>owner_id</key><uuid>{owner}</uuid></map></llsd>",
                binary(item)
            ),
            (Uuid::nil(), owner),
        ),
        (
            "468's owner_id is 16 bytes of binary",
            format!(
                "<llsd><map><key>item_id</key><uuid>{item}</uuid>\
                 <key>owner_id</key><binary>{}</binary></map></llsd>",
                binary(owner)
            ),
            (item, Uuid::nil()),
        ),
        (
            "468's item_id is a string that names no uuid",
            format!(
                "<llsd><map><key>item_id</key><string>not a uuid</string>\
                 <key>owner_id</key><uuid>{owner}</uuid></map></llsd>"
            ),
            (Uuid::nil(), owner),
        ),
        (
            "468's item_id is a uri",
            format!(
                "<llsd><map><key>item_id</key><uri>/grid/0/{item}</uri>\
                 <key>owner_id</key><uuid>{owner}</uuid></map></llsd>"
            ),
            (Uuid::nil(), owner),
        ),
        (
            "468's item_id is an integer",
            format!(
                "<llsd><map><key>item_id</key><integer>7</integer>\
                 <key>owner_id</key><uuid>{owner}</uuid></map></llsd>"
            ),
            (Uuid::nil(), owner),
        ),
        // The seventh is not a type the pin refuses but a *text* it refuses, and it
        // is the one that separates this arm from `Uuid::parse_str`: the parser
        // carries a braced shape among its four and the pin's `UUID.TryParse` takes
        // two, so under it this pair decoded to two real ids, 477 passed, 480 found
        // the owner is the sender and 485 was asked — and 495's claim went up on a
        // notice the pin stores without an attachment. Both keys carry the shape and
        // not one, because 477 tests the pair: a single braced key leaves the other
        // nil, and there both sides answer the same ordinary notice and the
        // divergence is invisible.
        (
            "468's two ids are braced uuid texts the pin refuses",
            format!(
                "<llsd><map><key>item_id</key><string>{{{item}}}</string>\
                 <key>owner_id</key><string>{{{owner}}}</string></map></llsd>"
            ),
            (Uuid::nil(), Uuid::nil()),
        ),
    ];

    let sender = rig_sender();
    let region = Region::open(FAN_OUT, None, Some(Answer::Null)).await;
    let mut feeds = Vec::new();
    for index in 0..5 {
        let agent = member_agent(index);
        let feed = region.seat(agent).await;
        feeds.push((agent, feed));
    }
    let (to_agent, to_feed) = feeds
        .iter()
        .find(|(agent, _)| *agent == member_a())
        .expect("case 5's first member row is seated")
        .clone();

    for (index, (name, document, expected)) in documents.iter().enumerate() {
        // The document itself is decoded first, so a failure names the shape and not
        // only the row.
        assert_eq!(
            super::decode_bucket(&bucket_with(document)).as_ref(),
            Some(expected),
            "{name}: 468-469 answer what the pinned `AsUUID` answers for this type"
        );

        let outcome = region
            .send(sender, packet(&body(), bucket_with(document)))
            .await;
        let Outcome::Stored { delivered } = outcome else {
            panic!("{name}: 477's false branch stores the notice, got {outcome:?}");
        };
        assert_eq!(delivered as u32, 3, "{name}: 515 walked the same five rows");

        let rows = region.stored().await;
        assert_eq!(rows.len(), index + 1, "{name}: one row per document");
        // Every row is read and not the last: `read_notices` orders by `NoticeID`,
        // which 453 mints at random, so the order says nothing about which document
        // wrote which row. All seven carry the same four columns, so the assertion is
        // the same for each.
        //
        // The four attachment columns are written only inside
        // `GroupsService.cs` 1148-1156's `if (hasAttachment)`, so with 495's claim
        // false the arguments 505-508 passed never reach the row and all four read
        // back as the schema's defaults. Case 4's own test records this, and the
        // fixture's `stored_attachment_item_id=00000000-…` is the *argument*, which
        // 507's null branch answers with the zero id.
        for stored in &rows {
            assert_eq!(
                stored.has_attachment, 0,
                "{name}: 495's claim stays false, so the row records no attachment"
            );
            assert_eq!(stored.attachment_type, 0, "{name}: the column's default");
            assert!(
                stored.attachment_name.is_empty(),
                "{name}: the column's default"
            );
            assert_eq!(
                stored.attachment_item_id, "",
                "{name}: the column takes the schema's default, not 507's zero id"
            );
            assert_eq!(stored.attachment_owner_id, "", "{name}: and not 508's");
        }

        assert!(
            region.calls().is_empty(),
            "{name}: 477's false branch returns past 485, so the inventory service \
             was never asked, got {:?}",
            region.calls()
        );

        let delivered = messages(&to_feed);
        assert_eq!(delivered.len(), 1, "{name}: one message to {to_agent}");
        // 1193's `info.GroupID.ToBytes(bucket, 2)` runs on both of 1177-1191's
        // branches, so the bucket a no-attachment row builds is the nineteen fixed
        // bytes and not an empty array; only the not-found branch at 1203 sends
        // nothing. Case 4 is the same row — stored with 495's claim false, in the
        // same group — and its recorded datagram is this bucket byte for byte.
        assert_eq!(
            delivered[0].message_block.binary_bucket.len() as u64,
            env_value("bucket_plain_length"),
            "{name}: 1193 runs on both branches"
        );
        assert_eq!(
            delivered[0].message_block.binary_bucket,
            recorded("4").bytes("wire_0_im_binary_bucket"),
            "{name}: the bucket case 4 recorded for the same shape of row"
        );
        assert_eq!(
            delivered[0].message_block.dialog,
            ferroan_client::DIALOG_GROUP_NOTICE,
            "{name}: the dialog the fan-out stamps"
        );
    }
    region.finish().await;
}

/// 468-469's two reads on the one non-`<uuid>` shape `OSDString`'s override does
/// read: a string holding a uuid in text form.
///
/// **Not recorded**, for the reason the test above gives. The expectation is
/// `StructuredData.cs` 1524-1531 — `OSDString.AsUUID` is `UUID.TryParse` of its text
/// or `UUID.Zero` — reached through `OpenMetaverse.Types/UUID.cs` 851, which trims
/// U+0020 at both ends and then takes 36 hyphenated or 32 plain characters, case
/// insensitive, and nothing after them. [`ferroan_region::xmlrpc::try_parse_uuid`]
/// is that rule and is what the arm answers; [`Uuid::parse_str`] is not, since it
/// also reads a braced and a `urn:uuid:` text and `str::trim` takes a tab the pin
/// refuses.
///
/// This is the control the test above needs: `osd_uuid` answering the nil id for
/// every type would pass it, and so would one answering the nil id for a string. Only
/// a document that stores an attachment and reaches 485 separates the two.
#[tokio::test]
async fn a_bucket_whose_ids_are_uuid_text_is_still_an_attachment() {
    let sender = rig_sender();
    let case = recorded("6");
    let region = Region::open(
        FAN_OUT,
        None,
        Some(Answer::Item {
            permissions: case.number("item_current_permissions"),
            asset_type: rig_asset_type(),
        }),
    )
    .await;
    let mut feeds = Vec::new();
    for index in 0..5 {
        let agent = member_agent(index);
        feeds.push((agent, region.seat(agent).await));
    }

    // 468-469 read the two ids as text and 480 then compares the owner against the
    // sender, so the document names the rig's own item and the rig's own sender.
    let document = format!(
        "<llsd><map><key>item_id</key><string>{}</string>\
         <key>owner_id</key><string>{}</string></map></llsd>",
        rig_item(),
        rig_sender()
    );
    assert_eq!(
        super::decode_bucket(&bucket_with(&document)),
        Some((rig_item(), rig_sender())),
        "1524's `UUID.TryParse` of the text"
    );

    let outcome = region
        .send(sender, packet(&body(), bucket_with(&document)))
        .await;
    let Outcome::Stored { delivered } = outcome else {
        panic!("477's true branch stored a notice, got {outcome:?}");
    };
    assert_eq!(delivered as u32, 3, "515 walked the same five rows");

    assert_eq!(
        region.calls(),
        vec!["getitem".to_owned()],
        "485 was asked once, for the item 477 admitted"
    );
    let rows = region.stored().await;
    assert_eq!(rows.len(), 1);
    let stored = &rows[0];
    assert_eq!(stored.has_attachment, 1, "495's claim");
    assert_eq!(
        stored.attachment_type,
        rig_value("asset_type_value")
            .parse::<i64>()
            .expect("the rig's type parses"),
        "505's `attached.AssetType`, the rig's Notecard"
    );
    assert_eq!(
        stored.attachment_name,
        rig_value("item_name"),
        "506's `attached.Name`"
    );
    assert_eq!(
        stored.attachment_item_id,
        rig_item().to_string(),
        "507's `attached.ID`"
    );
    assert_eq!(
        stored.attachment_owner_id,
        rig_sender().to_string(),
        "508's `attached.Owner`"
    );

    let (to_agent, to_feed) = feeds
        .iter()
        .find(|(agent, _)| *agent == member_a())
        .expect("case 5's first member row is seated")
        .clone();
    let delivered = messages(&to_feed);
    assert_eq!(delivered.len(), 1, "{to_agent}: one message");
    // The bucket case 6 recorded, which a uuid-typed pair of ids stored: 1177's
    // flag, 1178's type, 1193's group id and 1181-1190's name. The row here was
    // stored from a *string*-typed pair and it builds the same bytes, which is what
    // says `osd_uuid` read the two ids and did not answer the nil id for them.
    assert_eq!(
        delivered[0].message_block.binary_bucket,
        recorded("6").bytes("wire_0_im_binary_bucket"),
        "{to_agent}: the attachment 477 admitted reached the message"
    );
    region.finish().await;
}

/// The string arm of `osd_uuid` against every spelling the pin answers, and not
/// against the two the tests above try. The record is
/// `fixtures/remote-admin/reset-land.json`'s `uuid_probes` — the eighteen spellings
/// taken from the pinned OpenMetaverse — read at run time rather than transcribed,
/// for the reason this module's own header gives: an expectation written out here
/// would keep passing when the pin's answer moved. `OSDString.AsUUID`
/// (`StructuredData.cs` 1524-1531) is a `UUID.TryParse` of the text or the zero id,
/// so the arm answers `Uuid::nil()` on every refused row and the recorded id on every
/// accepted one.
///
/// This is the witness the two tests above are not. Each drives a single spelling, a
/// canonical uuid text and one that names no uuid at all, and both answers survive a
/// conversion that reads more than the pin does: [`Uuid::parse_str`] also takes a
/// braced `{…}` and a `urn:uuid:`, and `str::trim` takes a tab where the pin takes
/// U+0020 alone. Four of the eighteen rows are those faces, and each decodes to a
/// real id here where the pin answers `UUID.Zero`.
///
/// What that costs is not this arm's to decide. 477 tests the **pair**, so a single
/// divergent key leaves the other nil and both sides store an ordinary notice and
/// the divergence is invisible; the end-to-end figure is the seventh document of
/// [`a_bucket_whose_map_holds_no_uuid_stores_an_ordinary_notice`], which puts a
/// braced text in both keys, and it is fired at the reverted arm on its own.
#[test]
fn the_string_arm_reads_every_spelling_the_pin_answers() {
    let fixtures: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../fixtures/remote-admin/reset-land.json"
    ))
    .expect("the reset-land fixture");
    let probes = fixtures["uuid_probes"].as_array().expect("the uuid probes");
    // An empty or short section would satisfy every assert below while comparing
    // nothing, so the count is asserted first.
    assert_eq!(probes.len(), 18, "the fixture carries 18 uuid probes");
    for probe in probes {
        let text = probe["text"].as_str().expect("a probe text");
        let parsed = probe["parsed"].as_bool().expect("a parsed flag");
        let got = super::osd_uuid(&ferroan_llsd::Llsd::String(text.to_owned()));
        if !parsed {
            assert_eq!(
                got,
                Uuid::nil(),
                "the pin refuses {text:?} to the zero id and 468's read must too"
            );
            continue;
        }
        let value = probe["value"].as_str().expect("a parsed value");
        assert_eq!(got.to_string(), value, "the pin parses {text:?} to {value}");
    }
}

// --------------------------------------------- 505's cast, and its low byte

/// `OpenMetaverse.Types/Enums.cs` 52-55's `Unknown`, -1.
const ASSET_TYPE_UNKNOWN: i32 = -1;

/// The item 505 reads its type off, built here because the assertion is about one
/// field and not about the twenty-two the service carries. Every field is the rig's
/// item's own — [`item_row`] names them — except the type, which is the parameter.
fn item_of_type(asset_type: i32) -> ferroan_region::inventory::InvItem {
    ferroan_region::inventory::InvItem {
        id: rig_item(),
        asset_id: Uuid::from_u128(0x76700020_0000_4000_8000_000000000001),
        folder: Uuid::from_u128(0x76700021_0000_4000_8000_000000000001),
        name: rig_value("item_name"),
        description: String::new(),
        asset_type,
        inv_type: 6,
        current_permissions: PERMISSION_TRANSFER | PERMISSION_COPY,
        next_permissions: 16,
        everyone_permissions: 4,
        base_permissions: 1,
        group_permissions: 8,
        flags: 0,
        creator_id: rig_sender().to_string(),
        creator_data: String::new(),
        owner: rig_sender(),
        group_id: Uuid::nil(),
        group_owned: false,
        sale_price: 137,
        sale_type: 2,
        creation_date: 1_700_000_000,
        experience_id: Uuid::nil(),
    }
}

/// 505's `(byte)(attached == null ? 0 : attached.AssetType)` keeps the low byte of an
/// `int` that can hold a negative number.
///
/// **Not recorded**, and the source is the C# at the pin in three places.
/// `OpenMetaverse.Types/Enums.cs` 52-55 declares `public enum AssetType : sbyte`
/// with `Unknown = -1`; `OpenSim.Framework/InventoryItemBase.cs` 260-271 holds it in
/// a plain `int` (`protected int m_assetType`, and `AssetType` a property over it), so
/// nothing narrows the value on the way to the arm; and
/// `Source/OpenSim.Region.ClientStack.LindenCaps/AIS/AisHandler.cs` 945 puts
/// `(int)AssetType.Unknown` on a non-link item whose create body omits `type`,
/// assigning it at 956. `GroupsModule.cs` 505 then casts that `int` to a `byte`,
/// which in C# keeps the low byte, so -1 stores and sends as 255.
///
/// Rust's `as u8` is that same truncation, and this is the test that says so at every
/// end of the range. A checked conversion is not the same: the `u8::try_from` this
/// port carried before 31 December 2026 answered the default for an out-of-range
/// value, storing `AssetType.Texture` on a notice that carries no texture — a
/// divergence the pin cannot make, because 0 is what `Texture` is and 255 is what an
/// unknown type is.
#[test]
fn the_attachment_type_keeps_the_low_byte_of_the_pins_int() {
    // (the item's type as the pin holds it, what 505 stores)
    let cases = [
        (ASSET_TYPE_UNKNOWN, 255u8),
        (0, 0),
        (rig_asset_type(), 7),
        (255, 255),
        (256, 0),
        (i32::MIN, 0),
        (i32::MAX, 255),
    ];
    for (asset_type, kind) in cases {
        let attachment = super::Attachment::of(Some(item_of_type(asset_type)));
        assert_eq!(
            attachment.kind, kind,
            "505's `(byte)` on {asset_type} keeps the low byte"
        );
        assert!(
            attachment.has,
            "{asset_type}: 495's claim is not the type's business"
        );
        assert_eq!(
            attachment.name,
            rig_value("item_name"),
            "{asset_type}: 506 reads the name whatever the type is"
        );
    }
}

/// The same value driven through the arm, so that the stored column and the
/// delivered bucket are witnessed and not only the conversion.
///
/// **Not recorded.** Case 6 is the shape this drives and it records type 7, the
/// rig's Notecard; no case in the fixture names an item whose type is out of a
/// `byte`'s range, and the oracle's own rig builds its item with a literal 7. The
/// source is therefore `GroupsModule.cs` 505 reached through the three files the test
/// above names, and the recorded figure is used only as the shape: case 6's own
/// bucket with its type byte replaced, which holds the nineteen fixed bytes, the
/// group id, the name and its terminator unchanged, because 505's value reaches
/// 1178's byte and nothing else.
#[tokio::test]
async fn an_unknown_attachment_type_is_stored_and_sent_as_two_hundred_fifty_five() {
    let sender = rig_sender();
    let region = Region::open(
        FAN_OUT,
        None,
        Some(Answer::Item {
            // 488's test: the item is the sender's and carries both bits.
            permissions: PERMISSION_TRANSFER | PERMISSION_COPY,
            asset_type: ASSET_TYPE_UNKNOWN,
        }),
    )
    .await;
    let mut feeds = Vec::new();
    for index in 0..5 {
        let agent = member_agent(index);
        feeds.push((agent, region.seat(agent).await));
    }

    let outcome = region
        .send(
            sender,
            packet(&body(), attachment_bucket(rig_item(), rig_sender())),
        )
        .await;
    let Outcome::Stored { delivered } = outcome else {
        panic!("477's true branch stored a notice, got {outcome:?}");
    };
    assert_eq!(delivered as u32, 3, "515 walked the same five rows");
    assert_eq!(
        region.calls(),
        vec!["getitem".to_owned()],
        "485 was asked once, for the item 477 admitted"
    );

    let rows = region.stored().await;
    assert_eq!(rows.len(), 1);
    let stored = &rows[0];
    assert_eq!(stored.has_attachment, 1, "495's claim");
    assert_eq!(
        stored.attachment_type, 255,
        "505's `(byte)` on `AssetType.Unknown`, stored as the pin stores it"
    );
    assert_eq!(
        stored.attachment_name,
        rig_value("item_name"),
        "506's `attached.Name`"
    );
    assert_eq!(
        stored.attachment_item_id,
        rig_item().to_string(),
        "507's `attached.ID`"
    );
    assert_eq!(
        stored.attachment_owner_id,
        rig_sender().to_string(),
        "508's `attached.Owner`"
    );

    let (to_agent, to_feed) = feeds
        .iter()
        .find(|(agent, _)| *agent == member_a())
        .expect("case 5's first member row is seated")
        .clone();
    let delivered_messages = messages(&to_feed);
    assert_eq!(delivered_messages.len(), 1, "{to_agent}: one message");
    let bucket = &delivered_messages[0].message_block.binary_bucket;
    let mut expected = recorded("6").bytes("wire_0_im_binary_bucket");
    let offset = env_value("bucket_asset_type_offset") as usize;
    assert!(
        offset < expected.len(),
        "the fixture names a type byte this bucket holds"
    );
    expected[offset] = 255;
    assert_eq!(
        bucket.len() as u64,
        expected.len() as u64,
        "{to_agent}: 505's value changes one byte and not the length"
    );
    assert_eq!(
        bucket, &expected,
        "{to_agent}: 1178's type byte is 255 and the rest is case 6's own"
    );
    assert_eq!(
        bucket[offset], 255,
        "{to_agent}: the byte `env bucket_asset_type_offset` names"
    );
    region.finish().await;
}

// --------------------------------------------------- 510's event, not recorded

/// 510's subscriber. It records the two ids the pin's delegate carries and, beside
/// them, what the member walk had reached by the time the callback ran — which is
/// the only synchronous witness that 510 precedes 515, because the raise and the
/// walk are on one task's stack and nothing else separates them.
///
/// [`messages`] **takes** the feed's packets, so the callback's read is not a peek
/// and the test's later read is not a second look at the same queue: what the
/// callback took and what the test took are two disjoint halves of one order, and
/// a raise moved after the walk would swap them.
struct NoticeRecorder {
    feed: Arc<ViewerFeed>,
    calls: Mutex<Vec<(Uuid, Uuid)>>,
    seen: Mutex<Vec<usize>>,
}

impl NoticeRecorder {
    fn new(feed: Arc<ViewerFeed>) -> Arc<Self> {
        Arc::new(Self {
            feed,
            calls: Mutex::new(Vec::new()),
            seen: Mutex::new(Vec::new()),
        })
    }

    fn calls(&self) -> Vec<(Uuid, Uuid)> {
        self.calls
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }

    fn seen(&self) -> Vec<usize> {
        self.seen
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }
}

impl super::NewGroupNotice for NoticeRecorder {
    fn on_new_group_notice(&self, group: Uuid, notice: Uuid) {
        self.calls
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push((group, notice));
        self.seen
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(messages(&self.feed).len());
    }
}

/// 510 raises once per successful store, with the row already written and the
/// member walk not yet run.
///
/// **Not recorded.** The fixture holds no event and the oracle's rig subscribes
/// nothing: `tools/group-notices-oracle/Program.cs` drives `GroupsModule` and reads
/// the store, and `OnNewGroupNotice` appears nowhere in it. The source is the C# at
/// the pin — `Source/OpenSim.Region.Framework/Interfaces/IGroupsModule.cs` 33's
/// delegate and 37's declaration on the interface,
/// `Addons/OpenSim.Addons.Groups/GroupsModule.cs` 759's event, 509's `if` over
/// 503-508's `AddGroupNotice`, 510's invoke as its first statement and 515's walk
/// after it — and the pin's own tree holds no subscriber, the only other mention
/// being a test double declaring an empty event. The three figures this test holds
/// are therefore the pin's structure and not a recording: one callback for three
/// deliveries, the two arguments equal to the stored row's own group and id, and
/// the walk's message absent from the feed at callback time.
#[tokio::test]
async fn a_successful_store_raises_the_new_notice_event_once_and_before_the_walk() {
    let sender = rig_sender();
    let region = Region::open(FAN_OUT, None, Some(Answer::Null)).await;
    let mut feeds = Vec::new();
    for index in 0..5 {
        let agent = member_agent(index);
        feeds.push((agent, region.seat(agent).await));
    }
    let (to_agent, to_feed) = feeds
        .iter()
        .find(|(agent, _)| *agent == member_a())
        .expect("case 5's first member row is seated")
        .clone();
    let recorder = NoticeRecorder::new(Arc::clone(&to_feed));
    region
        .notices
        .events
        .subscribe(Arc::clone(&recorder) as Arc<dyn super::NewGroupNotice>);

    let outcome = region.send(sender, packet(&body(), Vec::new())).await;
    let Outcome::Stored { delivered } = outcome else {
        panic!("503's true branch stored a notice, got {outcome:?}");
    };
    assert_eq!(delivered as u32, 3, "515 walked the same five rows");

    assert_eq!(
        recorder.seen(),
        vec![0],
        "510 runs before 515's walk, so the message the walk builds was not in the \
         feed yet; {to_agent} is the member it delivers to"
    );
    let calls = recorder.calls();
    assert_eq!(
        calls.len(),
        1,
        "510 raises once per successful store and not once per message, and {delivered} \
         messages went out"
    );
    let (group, notice) = calls[0];

    let rows = region.stored().await;
    assert_eq!(rows.len(), 1);
    let stored = &rows[0];
    assert_eq!(
        stored.group_id,
        group.to_string(),
        "510's first argument is 509's `GroupID`, which is the row's own"
    );
    assert_eq!(
        stored.notice_id(),
        notice,
        "510's second is 453's minted id, which is the row's own and the one every \
         delivered message carries"
    );

    let delivered_messages = messages(&to_feed);
    assert_eq!(
        delivered_messages.len(),
        1,
        "{to_agent}: one message, and it arrived after the raise the callback found the \
         feed empty of"
    );
    region.finish().await;
}

/// 510 is inside 509's `if`, so a refusal above the store raises nothing and stores
/// nothing.
///
/// **Not recorded**, for the reason the test above gives. The seed is case 1b's: a
/// membership row whose `SelectedRoleID` is the zero id and no
/// `os_groups_rolemembership` row, which is `membership_of`'s `held.is_empty()`
/// branch answering 0 powers, so 440's test fails and the arm answers before 453
/// mints an id, before 503 writes and before 510 raises.
#[tokio::test]
async fn a_sender_without_send_notices_raises_nothing() {
    let sender = rig_sender();
    let region = Region::open(
        &member_sql(&sender.to_string(), &Uuid::nil().to_string(), true),
        None,
        Some(Answer::Null),
    )
    .await;
    let feed = region.seat(sender).await;
    let recorder = NoticeRecorder::new(Arc::clone(&feed));
    region
        .notices
        .events
        .subscribe(Arc::clone(&recorder) as Arc<dyn super::NewGroupNotice>);

    let outcome = region.send(sender, packet(&body(), Vec::new())).await;
    assert_eq!(outcome, Outcome::NoPower, "440-444's refusal");
    assert!(
        recorder.calls().is_empty(),
        "510 is the first statement inside 509's `if`, and 440 returns before it"
    );
    assert!(
        region.stored().await.is_empty(),
        "453's id was never written"
    );
    assert!(
        messages(&feed).is_empty(),
        "442's alert is an alert and not an instant message, and 515 never ran"
    );
    region.finish().await;
}

// ------------------------------------------------- the region's one budget

/// The create path spends from the delivery handle it was **given** and not from a
/// budget of its own.
///
/// Q942's second finding. `GroupNoticeSend::new` built its own `FrameDelivery`, and
/// every construction of one spends from a fresh [`DeliveryBudget`] of
/// `MAX_DELIVERIES` places, so a region whose group chat had spent all 4,096 could
/// still deliver 4,096 notices: two bounds where
/// [docs/limits/region.group-chat-deliveries.md](../../../../docs/limits/region.group-chat-deliveries.md)
/// registers one aggregate for the region. The handle is now a parameter and
/// `circuit_dispatch.rs` builds one for both paths.
///
/// **Not recorded**, and the source is that limits row and the C# it describes —
/// `GroupsModule.cs` 526's `local.SendInstantMessage(msg)`, which the pin makes
/// through a client the region holds and which therefore spends nothing the region
/// counts. The bound is Ferroan's, Q754's, and what this test holds is that the
/// notice path answers it out of the region's one figure.
///
/// The budget is given **zero** places rather than spent by posting, and the reason
/// is the one `group_chat`'s own
/// `a_frame_that_does_not_read_holds_every_place_and_one_past_it_is_refused`
/// records: every [`TerrainFrame`] constructor spawns the loop that drains the
/// request channel, that channel refuses nothing while the loop lives, and the loop
/// drains as fast as the deliveries arrive — so a live frame gives every place back
/// before the next post and a test that posted at 4,096 would be reading the
/// scheduler rather than the bound. A budget with none in it refuses on the same
/// `take` the spent one does, and refuses deterministically.
#[tokio::test]
// As `avatar_picker`'s two gated readers: the hold spans this body's awaits and
// the lint denies the span.
#[allow(clippy::await_holding_lock)]
async fn the_notice_path_spends_from_the_handle_it_was_given() {
    // Q958's gate, held for the whole body. The hazard here is not another driver
    // of this id — the others are in `group_chat/tests.rs`, a module of the
    // library and so a different process — but a *clear*: this binary's
    // `group_notices` bound tests and `the_start_clears_the_readout_before_it_loads`
    // both reach `ferroan_diag::reset_run`, and a clear inside the span below
    // answers zero for the entry and makes `after - before` subtract with
    // overflow. `crate::diag_serial` says why one gate and not a copy per module.
    let _diag = crate::diag_serial::hold();
    let sender = rig_sender();
    let region = Region::open_over(
        FAN_OUT,
        None,
        Some(Answer::Null),
        DeliveryBudget::with_total(0),
    )
    .await;
    let mut feeds = Vec::new();
    for index in 0..5 {
        let agent = member_agent(index);
        feeds.push((agent, region.seat(agent).await));
    }

    let before = limit_hits(ferroan_diag::REGION_GROUP_CHAT_DELIVERIES, "refuse");
    let outcome = region.send(sender, packet(&body(), Vec::new())).await;
    let Outcome::Stored { delivered } = outcome else {
        panic!("503's true branch stored a notice, got {outcome:?}");
    };
    assert_eq!(
        delivered, 0,
        "515's three admitted members were all refused at 526, and a refusal is not a \
         delivery"
    );
    assert_eq!(
        limit_hits(ferroan_diag::REGION_GROUP_CHAT_DELIVERIES, "refuse") - before,
        3,
        "one refusal per member 518 admitted, each reported under the one id the row \
         registers rather than under one of this path's own"
    );

    // The store is not the delivery: 503 wrote the row before 515 walked, and a
    // region whose budget is spent still stores.
    let rows = region.stored().await;
    assert_eq!(rows.len(), 1, "503's write is ahead of 526's send");
    for (agent, feed) in &feeds {
        assert!(
            messages(feed).is_empty(),
            "{agent}: nothing was posted, and the frame's queue was empty when the \
             arm answered"
        );
    }
    region.finish().await;
}
