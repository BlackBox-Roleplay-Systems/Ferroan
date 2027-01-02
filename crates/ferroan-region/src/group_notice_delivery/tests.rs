// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Cases 11a-11e of `fixtures/group-notices/group-notices.txt`, the grid arm's
//! five, read against a fake seam.
//!
//! What is real here and what is not, because the module under test has no
//! production caller and the difference matters. The arm's own order is the pin's
//! and is replayed branch for branch: 728's eject dialog, 738's `fromGroup`, the
//! switch at 740-751 whose two cases are 742's `GroupInvitation` and 743's
//! `GroupNotice`, 745's root walk, and 748's send. What is fake is the two seams the
//! arm reaches through, and each is fake for a reason the fixture gives:
//!
//! * [`ActiveRoots`] is a list and not a walk of `m_sceneList` (1466-1477), because
//!   the rig's three `target_presence` values — `root`, `child_agent` and
//!   `deleted` — are the three states the pin's walk distinguishes and nothing here
//!   holds a scene to walk. [`Presence`] keeps the three apart so that 11d and 11e
//!   are two cases and not one written twice, and the fake answers them the way
//!   1471's `sp != null && !sp.IsChildAgent && !sp.IsDeleted` answers: one bool, and
//!   `false` for two of the three. It records every agent it was asked about, so
//!   11c's `send_count=0` is witnessed as a switch that fell through *before* the
//!   walk and not as a walk that found nobody.
//! * [`Delivery`] is a list and not the frame, because a message on a frame needs a
//!   viewer to receive it and cases 11a-11e hand the pin one `GridInstantMessage`
//!   and read back what the module forwarded.
//!
//! The wire block is the one witness that is not faked. `viewer_message`
//! (`crates/ferroan-scene/src/instant_message.rs`) is the pin's
//! `LLClientView.SendInstantMessage` (1167-1256) as Ferroan encodes it, and
//! `wire_N_im_*` is the recorded datagram read back through the pin's own
//! `Packet.BuildPacket` — so a forwarded message that encodes to every recorded
//! `wire_N_im_*` field has been through the pin's encoder and not only through
//! Ferroan's. That is the check D150 asks for, and it is what lets the identity
//! claim below be made twice over: `sent_is_the_same_object=1` is a
//! `ReferenceEquals` in the rig, and here the same object is witnessed by address
//! and by all thirteen of its fields.
//!
//! Two figures the fixture records are **not** the arm's and are not asserted as
//! though they were. `sent_im_session_id` is the zero id and `wire_0_im_session_id`
//! is not: the encoder's nil branch (1196-1200, the pin's own `// this is odd`) XORs
//! the sender with the recipient, and
//! `a_nil_session_id_is_the_arm_s_and_the_xor_is_the_encoder_s` holds both halves of
//! that. And `wire_N_datagram` with its header sequence is the socket's, which is
//! `ferroan_client`'s encoder's business — the create path's tests witness it in two
//! halves for the same reason.
//!
//! Case 11a's `connector_calls=-` and `notice_stored=0` are 735's return and not the
//! switch's, so this module has no groups client and no store to ask; the two keys
//! are asserted as what the fixture says they are, and the reason is in the parent
//! module's doc.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use uuid::Uuid;

use ferroan_scene::instant_message::{OutboundMessage, viewer_message};

use super::{
    ActiveRoots, DIALOG_GROUP_INVITATION, DeliveryError, EJECT_NOTICE_DIALOG, GroupNoticeDelivery,
};
use crate::group_chat::Delivery;

/// The recorded fixture. Read at run time and not transcribed: every figure a test
/// below holds the arm to is taken from a line of this file.
const FIXTURE: &str = include_str!("../../../../fixtures/group-notices/group-notices.txt");

/// One case's `in` and `out` lines, as `key=value` pairs.
///
/// A value runs to end of line, so a `|` inside one is literal and the split is on
/// the first `=` only; a word carrying no `=` continues the value before it. This is
/// the shape `group_notices.rs` and the create path's own tests read, and each of
/// the three carries its own copy beside its own cases.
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

    /// A key the fixture may or may not carry, `None` where it carries none. Cases
    /// 11c-11e print no `sent_*` and no `wire_0_*` lines, because nothing was sent
    /// and no datagram went out, so a test that reads one of those keys through
    /// this method and not through [`Recorded::value`] is reading what is there.
    fn optional(&self, key: &str) -> Option<&str> {
        self.pairs
            .iter()
            .find(|(found, _)| found == key)
            .map(|(_, value)| value.as_str())
    }

    fn number(&self, key: &str) -> u64 {
        self.value(key)
            .parse()
            .unwrap_or_else(|error| panic!("the recorded {key} is not a number: {error}"))
    }

    /// A recorded 1 or 0.
    fn flag(&self, key: &str) -> bool {
        match self.value(key) {
            "1" => true,
            "0" => false,
            other => panic!("the recorded {key} is neither 1 nor 0: {other}"),
        }
    }

    fn id(&self, key: &str) -> Uuid {
        self.value(key)
            .parse()
            .unwrap_or_else(|error| panic!("the recorded {key} is not a UUID: {error}"))
    }

    /// An uppercase hex array with no separator, `-` being the empty one.
    fn bytes(&self, key: &str) -> Vec<u8> {
        let text = self.value(key);
        if text == "-" {
            return Vec::new();
        }
        assert!(
            text.len().is_multiple_of(2),
            "the recorded {key} has an odd number of hex digits"
        );
        (0..text.len() / 2)
            .map(|index| {
                u8::from_str_radix(&text[index * 2..index * 2 + 2], 16)
                    .unwrap_or_else(|error| panic!("the recorded {key} is not hex: {error}"))
            })
            .collect()
    }

    /// The connector calls the case records, lowercased, with `-` and the empty
    /// string dropping out.
    fn calls(&self, key: &str) -> Vec<String> {
        self.value(key)
            .split(',')
            .map(str::trim)
            .filter(|call| !call.is_empty() && *call != "-")
            .map(str::to_lowercase)
            .collect()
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

// ------------------------------------------------------------------- the fakes

/// What the rig's `target_presence` said about the agent 745 asked about. The three
/// are kept apart so that the two cases which are not roots are two cases, and the
/// fake answers them as 1471's three tests answer them: [`Presence::Root`] is
/// `true`, and the other two are `false` — which is also what Ferroan's own read
/// answers, `TerrainFrame::seated` returning `Ok(None)` for a deleted presence and
/// `Ok(Some(seat))` with `seat.child || !seat.actor` for a child.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Presence {
    Root,
    ChildAgent,
    Deleted,
}

impl Presence {
    /// The fixture's own word, so a case's `target_presence` is read and not typed.
    fn from_record(text: &str) -> Self {
        match text {
            "root" => Self::Root,
            "child_agent" => Self::ChildAgent,
            "deleted" => Self::Deleted,
            other => panic!("the rig recorded a target presence this test does not know: {other}"),
        }
    }

    /// 1471: `sp != null && !sp.IsChildAgent && !sp.IsDeleted`.
    fn is_root(self) -> bool {
        matches!(self, Self::Root)
    }

    /// The same walk with its second test loosened, which is what
    /// [`ActiveRoots::is_local`] asks: a presence the region holds at all, so a
    /// child is a recipient here and only a deleted one is not.
    fn is_local(self) -> bool {
        !matches!(self, Self::Deleted)
    }
}

/// `GetActiveRootClient`'s walk over one agent's presence, recording every agent it
/// was asked about.
struct FakeRoots {
    presence: Presence,
    asked: Mutex<Vec<Uuid>>,
}

impl FakeRoots {
    fn new(presence: Presence) -> Arc<Self> {
        Arc::new(Self {
            presence,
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

impl ActiveRoots for FakeRoots {
    fn is_root(&self, agent: Uuid) -> Pin<Box<dyn Future<Output = bool> + Send + '_>> {
        self.asked
            .lock()
            .expect("the test holds no other lock")
            .push(agent);
        Box::pin(std::future::ready(self.presence.is_root()))
    }

    /// Recorded in the same `asked` list, because it is the same walk over the same
    /// presence with one test of 1471 loosened, and a test that reads the list is
    /// reading the agents the arm asked about and not which of its two questions it
    /// asked them.
    fn is_local(&self, agent: Uuid) -> Pin<Box<dyn Future<Output = bool> + Send + '_>> {
        self.asked
            .lock()
            .expect("the test holds no other lock")
            .push(agent);
        Box::pin(std::future::ready(self.presence.is_local()))
    }
}

/// One forward the fake delivery took, with the address of the message it was
/// handed. The address is the identity witness: the two pointers are the same only
/// if nothing copied between 745 and 748.
#[derive(Clone)]
struct Sent {
    to: Uuid,
    message: OutboundMessage,
    address: usize,
}

struct FakeDelivery {
    sent: Mutex<Vec<Sent>>,
    refuse: Option<DeliveryError>,
}

impl FakeDelivery {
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

    fn sent(&self) -> Vec<Sent> {
        self.sent
            .lock()
            .expect("the test holds no other lock")
            .clone()
    }
}

impl Delivery for FakeDelivery {
    fn send(&self, to: Uuid, message: &OutboundMessage) -> Result<(), DeliveryError> {
        if let Some(error) = self.refuse {
            return Err(error);
        }
        self.sent
            .lock()
            .expect("the test holds no other lock")
            .push(Sent {
                to,
                message: message.clone(),
                address: message as *const OutboundMessage as usize,
            });
        Ok(())
    }
}

/// The arm under test over the two fakes, with both kept so a case can read what
/// they took.
struct Rig {
    roots: Arc<FakeRoots>,
    delivery: Arc<FakeDelivery>,
    arm: GroupNoticeDelivery,
}

impl Rig {
    fn new(presence: Presence, delivery: Arc<FakeDelivery>) -> Self {
        let roots = FakeRoots::new(presence);
        let arm = GroupNoticeDelivery::new(roots.clone(), delivery.clone());
        Self {
            roots,
            delivery,
            arm,
        }
    }

    fn root() -> Self {
        Self::new(Presence::Root, FakeDelivery::new())
    }

    /// The message the rig handed the pin. Its four `in` fields come from the case's
    /// own line; its name, body and timestamp are the rig's fixture message, which
    /// only 11a and 11b print back, so they are taken from 11a and held to 11b's own
    /// wire block by [`the_wire_block_matches`]. Its session id is the recorded one
    /// where a case prints it and the nil the encoder's XOR branch exists for where
    /// none prints one.
    fn arrived(case: &Recorded) -> OutboundMessage {
        let source = recorded("11a");
        let session = match case.optional("sent_im_session_id") {
            Some(text) => text
                .parse()
                .unwrap_or_else(|error| panic!("the recorded session id is not a UUID: {error}")),
            None => Uuid::nil(),
        };
        OutboundMessage {
            from_agent_id: case.id("from_agent"),
            from_agent_name: format!("{}\0", source.value("wire_0_im_from_agent_name_text")),
            to_agent_id: case.id("to_agent"),
            dialog: case.number("dialog") as u8,
            from_group: case.flag("from_group"),
            message: source.value("sent_message").to_owned(),
            im_session_id: session,
            // 1698-1702 and the fixture's own reading: `wire_0_im_offline=1`.
            offline: 1,
            position: [0.0; 3],
            binary_bucket: Vec::new(),
            parent_estate_id: 0,
            region_id: Uuid::nil(),
            timestamp: source.number("wire_0_im_timestamp") as u32,
        }
    }
}

/// Every `wire_0_im_*` field of the case, held to `viewer_message`'s reading of the
/// message the arm forwarded. This is the check against the pin and not a round
/// trip: `viewer_message` is 1167-1256 and the recorded block is that datagram read
/// back through the pin's own `Packet.BuildPacket`.
fn the_wire_block_matches(case: &Recorded, forwarded: &OutboundMessage) {
    let encoded = viewer_message(forwarded);
    let block = &encoded.message_block;
    let prefix = "wire_0_";
    assert_eq!(
        block.to_agent_id,
        case.id(&format!("{prefix}im_to_agent_id")),
        "the message is addressed to the recorded agent"
    );
    assert_eq!(
        encoded.agent_data.agent_id,
        case.id(&format!("{prefix}im_agent_id")),
        "the message comes from the recorded agent"
    );
    assert_eq!(
        encoded.agent_data.session_id,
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
        "the dialog the switch admitted"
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
        block.message,
        case.bytes(&format!("{prefix}im_message")),
        "message"
    );
    assert_eq!(
        block.binary_bucket,
        case.bytes(&format!("{prefix}im_binary_bucket")),
        "the bucket, which the grid arm never sets"
    );
    assert_eq!(
        block.timestamp,
        case.number(&format!("{prefix}im_timestamp")) as u32,
        "the timestamp the arm forwarded and did not re-stamp"
    );
    assert_eq!(
        block.id,
        case.id(&format!("{prefix}im_session_id")),
        "the encoder's nil branch XORs the sender with the recipient, and the recorded \
         figure is that XOR"
    );
}

/// The XOR the encoder's nil branch writes, computed here and not imported:
/// `xor_uuid` is private to `crates/ferroan-scene/src/instant_message.rs` and this
/// test's own arithmetic against the fixture's own figure is the witness that the
/// two agree.
fn xor(left: Uuid, right: Uuid) -> Uuid {
    Uuid::from_u128(left.as_u128() ^ right.as_u128())
}

// ------------------------------------------------------------------ cases 11a-e

/// **11a** `grid-group-notice-forwarded`: dialog 32, from a group, to a root avatar
/// in this region. The pin forwards it once, to the recorded agent, as the message
/// that arrived.
#[tokio::test]
async fn case_11a_a_group_notice_from_the_grid_reaches_the_root_avatar() {
    let case = recorded("11a");
    let arrived = Rig::arrived(&case);
    let to = case.id("to_agent");
    let rig = Rig::root();

    rig.arm.on_grid_instant_message(&arrived).await;

    assert!(case.flag("module_sent"), "the rig says the module sent");
    let sent = rig.delivery.sent();
    assert_eq!(
        sent.len() as u64,
        case.number("send_count"),
        "one forward, which is the recorded count"
    );
    assert_eq!(sent[0].to, case.id("sent_to_agent_id"), "the destination");
    assert_eq!(
        sent[0].message.dialog,
        case.number("sent_dialog") as u8,
        "the dialog is the one the rig sent and not one rewritten"
    );
    assert_eq!(
        sent[0].message.from_group,
        case.flag("sent_from_group"),
        "fromGroup"
    );
    assert_eq!(
        sent[0].message.im_session_id,
        case.id("sent_im_session_id"),
        "the session id the message arrived with"
    );
    assert_eq!(
        sent[0].message.message,
        case.value("sent_message"),
        "the subject and the message, joined as they arrived"
    );
    assert_eq!(
        sent[0].message.message,
        case.value("wire_0_im_message_text"),
        "the rig's two figures for the body agree"
    );
    assert_eq!(
        rig.roots.asked(),
        vec![to],
        "745 asked about the agent once"
    );
    the_wire_block_matches(&case, &sent[0].message);
    assert_eq!(
        case.calls("connector_calls"),
        Vec::<String>::new(),
        "11a records `connector_calls=-`: 735's `OnInstantMessage(null, msg)` returns \
         at 347-348 and reaches no connector call"
    );
    assert_eq!(
        case.number("notice_stored"),
        0,
        "11a records no stored notice: this arm forwards and does not create"
    );
}

/// **11b** `grid-group-invitation-forwarded`: the switch's other case, 742's
/// `GroupInvitation`, dialog 3. Everything else about it is 11a's.
#[tokio::test]
async fn case_11b_the_switch_admits_the_group_invitation_too() {
    let case = recorded("11b");
    let arrived = Rig::arrived(&case);
    let rig = Rig::root();

    rig.arm.on_grid_instant_message(&arrived).await;

    assert_eq!(
        case.number("dialog"),
        u64::from(DIALOG_GROUP_INVITATION),
        "the constant is the figure the rig recorded and not a number typed here"
    );
    assert!(case.flag("module_sent"));
    let sent = rig.delivery.sent();
    assert_eq!(sent.len() as u64, case.number("send_count"));
    assert_eq!(sent[0].to, case.id("sent_to_agent_id"));
    assert_eq!(
        sent[0].message.dialog,
        case.number("sent_dialog") as u8,
        "dialog 3 goes out as 3 and is not normalised to the notice's 32"
    );
    assert_eq!(
        sent[0].message.message,
        case.value("sent_message"),
        "an invitation carries the same joined subject and message"
    );
    the_wire_block_matches(&case, &sent[0].message);
}

/// **11c** `grid-other-dialog-not-forwarded`: dialog 33, which the fixture's own
/// README names as one of the two Q771 owns. The switch at 740-751 has two cases and
/// this reaches neither, so nothing is sent.
#[tokio::test]
async fn case_11c_another_dialog_reaches_no_case_and_nothing_is_sent() {
    let case = recorded("11c");
    let arrived = Rig::arrived(&case);
    // The rig says the target *is* a root here, so a send would have happened had the
    // switch admitted the dialog: the refusal is the switch's and not the walk's.
    let rig = Rig::root();

    rig.arm.on_grid_instant_message(&arrived).await;

    assert!(
        !case.flag("module_sent"),
        "the rig says the module did not send"
    );
    assert_eq!(case.number("send_count"), 0);
    assert!(
        rig.delivery.sent().is_empty(),
        "nothing was handed to the delivery seam"
    );
    assert_eq!(
        rig.roots.asked(),
        Vec::<Uuid>::new(),
        "the fixture records only `send_count=0` and not the walk, so the order this \
         witnesses is the arm's own: 740-751's switch falls through before 744-745 \
         asks 1466. The walk is not the reason nothing was sent here."
    );
    assert_eq!(
        case.optional("wire_0_to_agent"),
        None,
        "11c records no wire block at all, only `wire_datagrams=0`"
    );
    assert_eq!(case.number("wire_datagrams"), 0, "11c records no datagram");
}

/// **11d** `grid-child-agent-not-chosen`: the agent holds a presence in this region
/// and it is a child. 1471's `!sp.IsChildAgent` refuses it and 747's null forwards
/// nothing.
#[tokio::test]
async fn case_11d_a_child_agent_is_not_a_root_and_is_forwarded_nothing() {
    let case = recorded("11d");
    assert_eq!(
        case.value("target_presence"),
        "child_agent",
        "the rig's own word, which [`Presence::from_record`] reads"
    );
    let arrived = Rig::arrived(&case);
    let rig = Rig::new(
        Presence::from_record(case.value("target_presence")),
        FakeDelivery::new(),
    );

    rig.arm.on_grid_instant_message(&arrived).await;

    assert!(!case.flag("module_sent"));
    assert_eq!(case.number("send_count"), 0);
    assert!(rig.delivery.sent().is_empty());
    assert_eq!(
        rig.roots.asked(),
        vec![case.id("to_agent")],
        "the walk was asked about the recorded agent, and answered no"
    );
    assert_eq!(case.number("wire_datagrams"), 0);
}

/// **11e** `grid-deleted-presence-not-chosen`: the agent's presence is deleted,
/// which 1471's `!sp.IsDeleted` refuses and which Ferroan reads as the frame holding
/// no presence for it at all.
#[tokio::test]
async fn case_11e_a_deleted_presence_is_not_chosen() {
    let case = recorded("11e");
    assert_eq!(case.value("target_presence"), "deleted");
    let arrived = Rig::arrived(&case);
    let rig = Rig::new(
        Presence::from_record(case.value("target_presence")),
        FakeDelivery::new(),
    );

    rig.arm.on_grid_instant_message(&arrived).await;

    assert!(!case.flag("module_sent"));
    assert_eq!(case.number("send_count"), 0);
    assert!(rig.delivery.sent().is_empty());
    assert_eq!(rig.roots.asked(), vec![case.id("to_agent")]);
    assert_eq!(case.number("wire_datagrams"), 0);
}

// --------------------------------------------- the arm's own, not recorded below

/// `sent_is_the_same_object=1`, witnessed twice over: the delivery was handed the
/// message's own address and all thirteen of its fields are the ones that arrived.
/// Nothing is re-stamped on this path — no new timestamp, no new session id, no
/// rewrite of `fromAgentID` — which is what tells it apart from the create path's
/// fan-out, where 522 builds a fresh `CreateGroupNoticeIM` per member and 523 then
/// overwrites its destination.
#[tokio::test]
async fn the_forward_is_the_message_that_arrived_and_not_a_copy_of_it() {
    let case = recorded("11a");
    assert_eq!(
        case.value("sent_is_the_same_object"),
        "1",
        "the rig records the identity and this test is its witness"
    );
    let arrived = Rig::arrived(&case);
    let address = &arrived as *const OutboundMessage as usize;
    let rig = Rig::root();

    rig.arm.on_grid_instant_message(&arrived).await;

    let sent = rig.delivery.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(
        sent[0].address, address,
        "the delivery was handed the message's own address, so nothing copied between \
         745 and 748"
    );
    assert_eq!(
        sent[0].message, arrived,
        "all thirteen fields are the ones that arrived"
    );
}

/// 738's `if (msg.fromGroup == true)`: a message that did not come from a group is
/// forwarded by nobody, whatever its dialog. **Not recorded** — all five cases carry
/// `from_group=1` — and read off the pin's own branch.
#[tokio::test]
async fn a_message_not_from_a_group_is_forwarded_by_nothing() {
    let case = recorded("11a");
    let mut arrived = Rig::arrived(&case);
    arrived.from_group = false;
    let rig = Rig::root();

    rig.arm.on_grid_instant_message(&arrived).await;

    assert!(rig.delivery.sent().is_empty());
    assert!(
        rig.roots.asked().is_empty(),
        "738 returns before 744-745, so the walk is not even asked"
    );
}

/// 728-732's eject notice, which is **not ported** — `HandleEjectNotice` (658-674)
/// belongs to the eject row, P5.27c (Q766) — and whose return is, so that a dialog
/// 210 arriving through the seam is not read as a notice by the switch under it. The
/// fixture carries no such case: `fixtures/group-notices/README.md` lists dialog 210
/// under "What this fixture does not carry", which is why the constant is private to
/// the parent and why this test is Ferroan's own and not a replay.
#[tokio::test]
async fn the_eject_dialog_is_returned_before_the_switch() {
    let case = recorded("11a");
    let mut arrived = Rig::arrived(&case);
    arrived.dialog = EJECT_NOTICE_DIALOG;
    let rig = Rig::root();

    rig.arm.on_grid_instant_message(&arrived).await;

    assert!(rig.delivery.sent().is_empty());
    assert!(rig.roots.asked().is_empty());
}

/// A refusal at 748 is logged and the arm ends, as 526's is: the pin's call returns
/// void because the client it found exists, and Ferroan's can refuse for the two
/// reasons [`DeliveryError`] names. **Not recorded**, and both refusals are
/// Ferroan's own.
#[tokio::test]
async fn a_refused_forward_ends_the_arm_and_is_not_the_walk_s_refusal() {
    for error in [DeliveryError::Stopped, DeliveryError::NoPermit] {
        let case = recorded("11a");
        let arrived = Rig::arrived(&case);
        let rig = Rig::new(Presence::Root, FakeDelivery::refusing(error));

        rig.arm.on_grid_instant_message(&arrived).await;

        assert!(
            rig.delivery.sent().is_empty(),
            "{error:?} is refused and nothing reached the seam"
        );
        assert_eq!(
            rig.roots.asked(),
            vec![case.id("to_agent")],
            "{error:?} is the send's refusal and not the walk's: 745 already answered"
        );
    }
}

/// The nil session id the arm forwards and the XOR the encoder then writes: 11a
/// records `sent_im_session_id=00000000-…` and `wire_0_im_session_id=00000005-…`.
/// Held here so that the two figures are read as one fact and not as a discrepancy
/// between them.
#[test]
fn a_nil_session_id_is_the_arm_s_and_the_xor_is_the_encoder_s() {
    for name in ["11a", "11b"] {
        let case = recorded(name);
        let arrived = Rig::arrived(&case);
        assert_eq!(
            arrived.im_session_id,
            Uuid::nil(),
            "case {name}: the message the rig handed the pin carries no session id, \
             which is the `sent_im_session_id` the module forwarded"
        );
        assert_eq!(
            viewer_message(&arrived).message_block.id,
            case.id("wire_0_im_session_id"),
            "case {name}: the encoder's nil branch (1196-1200) writes a figure the arm \
             never set"
        );
        assert_eq!(
            viewer_message(&arrived).message_block.id,
            xor(arrived.from_agent_id, arrived.to_agent_id),
            "case {name}: and that figure is the recorded sender XORed with the \
             recorded recipient"
        );
    }
}

/// The **other** question of 1466-1477, asked of the fixture's own three
/// `target_presence` values: [`GroupNoticeDelivery::is_local`], the same walk with
/// 1471's second test out. **Not recorded** — 745 asks the root question only, and
/// the one caller that asks the loosened one is `crate::group_notice_away`'s
/// hand-over, which has no case in this fixture.
///
/// Cases 11a-11e witness the root question once per presence through
/// `on_grid_instant_message`, and `asked` witnesses that the walk was reached at
/// all. What no case witnesses is what the loosened question answers for the same
/// three presences, so the two answers are held side by side here and the expected
/// pair is written as a literal per presence and **not** read back from
/// [`Presence`]'s own helpers: [`FakeRoots`] answers through those helpers, so a
/// comparison against them would be the fake compared with itself and would keep
/// passing if 1471's second test were dropped out of one and not the other.
///
/// A child is the row where the two part, and it is the row Q768's review found:
/// 524 asked for a root, so a member seated as a child was collected onto the away
/// list at 527-528 by a walk that had no reason to look here, and the hand-over asks
/// the loosened question — 174-180's child send, which `ToRootOnly = false` at
/// `IMessageTransferModule.cs` 49 admits — and finds them. A deleted presence is
/// `false` to both, and the reason is the frame's: `TerrainFrame::seated` answers
/// `Ok(None)`.
#[tokio::test]
async fn the_loosened_walk_answers_a_child_which_the_root_walk_refuses() {
    for name in ["11a", "11b", "11c", "11d", "11e"] {
        let case = recorded(name);
        let presence = Presence::from_record(case.value("target_presence"));
        let rig = Rig::new(presence, FakeDelivery::new());
        let agent = case.id("to_agent");
        // 1471's three tests, and then the same walk with `!sp.IsChildAgent` out.
        let want = match presence {
            Presence::Root => (true, true),
            Presence::ChildAgent => (false, true),
            Presence::Deleted => (false, false),
        };

        let root = rig.arm.is_root(agent).await;
        let local = rig.arm.is_local(agent).await;

        assert_eq!(
            root, want.0,
            "case {name} ({presence:?}): 745 asks for an active root"
        );
        assert_eq!(
            local, want.1,
            "case {name} ({presence:?}): the hand-over asks for a presence the region \
             holds at all"
        );
        assert_eq!(
            rig.roots.asked(),
            vec![agent, agent],
            "case {name}: one walk over one presence, asked twice and recorded twice"
        );
    }
}
