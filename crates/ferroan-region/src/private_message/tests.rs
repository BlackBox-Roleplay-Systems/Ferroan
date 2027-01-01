// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q943's tests: the five dialogs a viewer's private message rides, the two
//! arms of `MessageTransferModule.SendInstantMessage` (140-184 at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`), the one packet the pin's
//! callback puts on the sender's feed when the delivery fails, and the two
//! bounds this row adds.
//!
//! Every delivery below runs over a real [`TerrainFrame`] and is read off the
//! recipient's own [`ViewerFeed`], so what is witnessed is the packet the frame
//! handed to that viewer and not a return value. The over-the-wire half — a
//! viewer's `ImprovedInstantMessage` on UDP into the region's own circuit and
//! the packet out of the other viewer's socket — is
//! `a_viewer_s_private_message_reaches_the_other_viewer_over_the_wire` in
//! `crates/ferroan-region/src/main.rs`, which is the only place in the row that
//! crosses the circuit's dialog switch and the login-scene closure. The client's
//! own tests drive the same decode against a scene that only records the post.
//!
//! The last test closes the row against the C# instead of against a reading of
//! it: `every_case_the_pinned_region_recorded_is_what_ferroan_delivers` replays
//! all eighteen cases of `fixtures/private-message/receipts.json`, which
//! `tools/private-message-oracle` wrote from the pin's own three modules, and
//! matches every field the recording carries.
//!
//! Every expectation names the line of `InstantMessageModule.cs`,
//! `MessageTransferModule.cs`, `GridInstantMessage.cs` or `LLClientView.cs` at
//! that pin that produced it. The two values no run shares — the timestamp and
//! the region's estate parent — are bounded against the wall clock and against
//! what the frame answers rather than compared to a constant in the tests above;
//! the recording's own cases give the frame the estate parent the rig's scene
//! carried, so that one is matched. The test that follows a place from the gate
//! to the feed counts it on the module's own table and not by reading a refusal
//! off [`PrivateMessage::accept`], so the bound's state is the witness and no
//! test that is not about a limit moves a limit's counter.

use std::path::PathBuf;

use std::sync::Arc;
use std::sync::PoisonError;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ferroan_client::{
    DIALOG_BUSY_AUTO_RESPONSE, DIALOG_MESSAGE_FROM_AGENT, DIALOG_MESSAGE_FROM_OBJECT,
    DIALOG_START_TYPING, DIALOG_STOP_TYPING, PrivateMessagePacket, SYSTEM_NAME, UNDELIVERED_TEXT,
    is_answered_dialog, is_private_dialog,
};
use ferroan_protocol::msgs::ImprovedInstantMessage;
// For `ImprovedInstantMessage::ID`, which the recording's packet id is matched
// against.
use ferroan_protocol::Msg;
use ferroan_scene::terse::ViewerFeed;
use ferroan_scene::{
    AvatarLook, AvatarPacket, DeleteRights, GodController, Presence, RegionInfoModel, TerrainFrame,
    ViewerLink,
};
use uuid::Uuid;

use super::{
    Accepted, DELIVERY_QUEUE, Lane, MAX_UNDER_WAY_PER_RECIPIENT, MAX_VIEWERS_TRACKED, Outcome,
    PrivateMessage, run_deliveries,
};

/// The sender. Attached, and the id the circuit would stamp.
const SENDER: u128 = 0x943_0001;
/// The recipient who is here.
const RECIPIENT: u128 = 0x943_0002;
/// The recipient who is not: no presence in the frame at all.
const ABSENT: u128 = 0x943_0003;
/// A third recipient, for the test that holds one recipient's places and spends
/// another's.
const BYSTANDER: u128 = 0x943_0004;
/// The region the module is built with, which is `config.id` in a shipped
/// region and the packet's `region_id` here.
const REGION: u128 = 0x943_0005;
/// The session the viewer named, `MessageBlock.ID` (9142). Distinct from both
/// ids so the XOR branch at `LLClientView.cs` 1196-1200 cannot be what a test
/// reads.
const SESSION: u128 = 0x943_0006;
/// The claimed name. The pin sends what the viewer wrote and not the client's
/// own, because `OnViewerInstantMessage` is commented out at 134-140.
const CLAIMED: &str = "Claimed Name";
/// The text, distinct from the name and from the region's name.
const TEXT: &str = "a private message";
/// The position, which is the packet's `Position` (9144) and not the origin.
const POSITION: [f32; 3] = [96.0, 96.0, 20.0];
/// Where the recipient stands. Deliberately not [`POSITION`]: the pin writes
/// `im.Position` and not the presence's, so a handler that read the seat's own
/// position would carry these three numbers and fail the assertion below.
const STANDING: [f32; 3] = [10.0, 11.0, 12.0];
/// The bucket's bytes, which reach the packet whole.
const BUCKET: [u8; 4] = [1, 2, 3, 4];

fn frame() -> Arc<TerrainFrame> {
    Arc::new(TerrainFrame::with_objects(None, Arc::new(vec![]), None).expect("the frame opens"))
}

fn module(frame: &Arc<TerrainFrame>) -> PrivateMessage {
    PrivateMessage::new(Arc::clone(frame), Uuid::from_u128(REGION))
}

/// Seat and attach a viewer, so both halves of a delivery are observable.
///
/// The two are separate records in the frame and a viewer needs both. The
/// arrival makes the presence `Request::Seat` answers from — which is the pin's
/// `GetScenePresence` at `MessageTransferModule.cs` 160, and the lookup this
/// module's delivery is gated on — and the attach registers the viewer in the
/// scene's registry, which is all `Scene.send` checks. `group_chat::tests`'s
/// helper does the second alone, because a group chat line's delivery is not
/// gated on a presence and only the registry is read; a private message is
/// gated on both, so a test that attached alone would read every recipient as
/// absent and every one of the delivery assertions below would pass for the
/// wrong reason.
async fn attached(frame: &TerrainFrame, agent: u128) -> Arc<ViewerFeed> {
    attached_id(frame, Uuid::from_u128(agent)).await
}

/// [`attached`] for an id that is not a `u128`, which is what the recording's
/// own agent ids are.
/// Seat a presence for `id` and attach no viewer to it.
///
/// The arrival is the half `Request::Seat` answers from and the pin's
/// `GetScenePresence` reads at `MessageTransferModule.cs` 160; the attach is the
/// half `Scene::send` reads. [`attached`] does both, and this does the first
/// alone, which is the state a recipient is in between the two — and the state a
/// delivery used to report as delivered with nothing on any feed.
async fn arrived(frame: &TerrainFrame, id: Uuid) {
    frame
        .arrive(
            id,
            Presence {
                position: STANDING,
                rotation: [0.0, 0.0, 0.0, 1.0],
                velocity: [0.0; 3],
                control_flags: 0,
                draw_distance: 255.0,
            },
            [0.0, 1.0, 0.0],
        )
        .expect("the open frame takes the arrival")
        .wait()
        .await
        .expect("the frame seated the viewer");
}

async fn attached_id(frame: &TerrainFrame, id: Uuid) -> Arc<ViewerFeed> {
    let feed = frame.new_feed();
    arrived(frame, id).await;
    let link = ViewerLink {
        feed: Arc::clone(&feed),
        seeds_sent: Arc::new(AtomicBool::new(false)),
        circuit_open: Arc::new(AtomicBool::new(true)),
        look: Arc::new(AvatarLook {
            first_name: "Private".to_owned(),
            last_name: "Message".to_owned(),
            title: String::new(),
            visual_params: Vec::new(),
            texture: Vec::new(),
            height: 1.9,
            hover: 0.0,
        }),
        teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
        rights: DeleteRights::default(),
        god: GodController::default(),
    };
    frame
        .attach(id, link)
        .expect("the open frame takes the attach")
        .wait()
        .await
        .expect("the frame answered the attach");
    feed
}

/// One packet of `dialog` from [`SENDER`] to `to`, every field distinct from
/// every other field's so a handler that read the wrong one is caught.
fn packet(to: u128, dialog: u8) -> PrivateMessagePacket {
    PrivateMessagePacket {
        dialog,
        from_agent: Uuid::from_u128(SENDER),
        to_agent: Uuid::from_u128(to),
        session: Uuid::from_u128(SESSION),
        from_agent_name: CLAIMED.to_owned(),
        from_group: false,
        message: TEXT.to_owned(),
        // The viewer's raw byte, which 158-159 clears. A packet that claims to
        // be offline is the case that proves it.
        offline: 1,
        position: POSITION,
        bucket: BUCKET.to_vec(),
    }
}

/// Every instant message on a feed, in the order the frame put them.
fn instant_messages(feed: &ViewerFeed) -> Vec<ImprovedInstantMessage> {
    feed.take_avatar_packets(usize::MAX)
        .into_iter()
        .filter_map(|packet| match packet {
            AvatarPacket::InstantMessage(boxed) => Some(*boxed),
            _ => None,
        })
        .collect()
}

/// The instant messages on a feed, polled until it holds `want` of them. The
/// delivery runs on the frame's own thread and the post is not the delivery, so
/// nothing hands the test the moment the packet lands; the timeout is the
/// assertion's failure message.
async fn heard(feed: &ViewerFeed, want: usize) -> Vec<ImprovedInstantMessage> {
    poll(feed, want, Duration::from_secs(20)).await
}

/// The instant messages on a feed for `window`, however many arrive. A window
/// of silence is the assertion for a message the pin delivers nothing and
/// answers nothing, and it is bounded rather than fixed by a sleep because the
/// frame delivers on its own thread.
async fn heard_within(
    feed: &ViewerFeed,
    want: usize,
    window: Duration,
) -> Vec<ImprovedInstantMessage> {
    poll(feed, want, window).await
}

async fn poll(feed: &ViewerFeed, want: usize, window: Duration) -> Vec<ImprovedInstantMessage> {
    let began = std::time::Instant::now();
    loop {
        let seen = instant_messages(feed);
        if seen.len() >= want || began.elapsed() >= window {
            return seen;
        }
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
}

/// `_fromAgentID ^ _toAgentID`, `GridInstantMessage.cs` 110: the eight-argument
/// constructor's session id, byte for byte the way `viewer_message` writes it
/// when the session it was given is nil.
fn xor(left: Uuid, right: Uuid) -> Uuid {
    let (left, right) = (left.as_bytes(), right.as_bytes());
    Uuid::from_bytes(std::array::from_fn(|index| left[index] ^ right[index]))
}

/// Seconds past the Unix epoch, read from `SystemTime` here and not through
/// [`super::unix_seconds`], the helper production stamps with.
///
/// A check whose expected interval is measured with the same function the code
/// under test calls has no fixed point: change that function and both ends of the
/// interval move with it, so the check passes on a stamp it should have refused.
/// The region's own socket test measures the same way for the same reason.
fn wall_seconds() -> u32 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as u32
}

/// How many times a limit id has reported in this process, read from
/// `ferroan_diag::metrics()` in the shape the crate's other limit tests use.
/// The rendered ring is not the evidence: `ferroan_diag` logs at most one line
/// per id per interval and counts the rest as suppressed, while the count runs
/// before that check and always increments.
fn limit_hits(id: &str, action: &str) -> u64 {
    let needle = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"{action}\"}} ");
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(&needle)?.parse().ok())
        .unwrap_or(0)
}

/// The lock the two tests asserting an exact delta on `im.viewer-under-way` take
/// around the whole of theirs. The counter is process-global, so two tests
/// reading it at once do not see two deltas but one interleaved with the other;
/// `give_drive::WALK_METRICS` is the same shape for the same reason.
///
/// This module now holds a test that refuses admissions on purpose and in
/// quantity — hundreds of thousands of them across a run — so without the lock
/// the ninth-message test's delta of one is read with the leak test's hundreds
/// of thousands in it and fails on the number rather than on anything either
/// test changed.
static UNDER_WAY_METRICS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// The lock the two tests asserting an exact delta on `im.delivery-queue` take
/// around the whole of theirs, for the reason `UNDER_WAY_METRICS` gives.
///
/// The second failure is worth naming because it is not the obvious one. A test
/// that reads nothing shared can still break a test that reads the counter:
/// `a_refused_post_puts_nothing_on_the_frame` posts three packets past the bound
/// to prove they cost the frame nothing, and each of those three refusals is a
/// hit on `im.delivery-queue`, the counter the other test measures its deltas of
/// zero, one and two against. Held in parallel the delta reads four and five,
/// and the readout test fails on the number rather than on the bound.
static QUEUE_METRICS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// How many places one recipient's slot holds, read off the module's own table.
///
/// The count is the bound's own state and not an inference from a refusal:
/// `accept` returning `None` at the under-way bound is also a hit on
/// `im.viewer-under-way`, and that counter is process-global, so a test that
/// refused in order to make some other point would move the delta the two limit
/// tests read. Reading the slot moves nothing.
fn places(module: &PrivateMessage, agent: u128) -> usize {
    let table = module
        .viewers
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    table
        .slots
        .get(&Uuid::from_u128(agent))
        .map(|slot| slot.held.load(Ordering::Acquire))
        .unwrap_or(0)
}

/// [`places`] polled until it reads `want`, or until a window has run.
///
/// The frame's loop is its own thread and the count moves on it: the guard is
/// dropped in the iteration that put the packet on the feed, one statement after
/// `scene.send`, so a read straight after [`heard`] can land in between. The
/// window ends the wait and the count is the assertion, so a place that never
/// came back fails on the number rather than on a timeout alone.
async fn places_settle(module: &PrivateMessage, agent: u128, want: usize) -> usize {
    let began = std::time::Instant::now();
    let window = Duration::from_secs(20);
    loop {
        let held = places(module, agent);
        if held == want || began.elapsed() >= window {
            return held;
        }
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
}

/// Each of the five dialogs the module's switch admits reaches the recipient
/// (146-156), and each of the dialogs beside them is refused at the gate
/// without a place being taken (154-155's `default: return`).
///
/// The five are run over one frame and one pair of viewers each, so a dialog
/// the switch dropped fails on its own row and not on a count. The packet the
/// recipient hears is compared field by field against what the viewer sent: the
/// dialog byte, the sender's id and its claimed name, the session, the text,
/// the position and the bucket, and the two the module stamps itself — the
/// offline byte cleared at 158-159 against the `1` the packet claimed, and the
/// region id and estate parent the scene constructor stamps at 97-98.
#[tokio::test]
async fn each_of_the_five_dialogs_reaches_the_recipient() {
    for dialog in [
        DIALOG_MESSAGE_FROM_AGENT,
        DIALOG_MESSAGE_FROM_OBJECT,
        DIALOG_BUSY_AUTO_RESPONSE,
        DIALOG_START_TYPING,
        DIALOG_STOP_TYPING,
    ] {
        let frame = frame();
        let recipient = attached(&frame, RECIPIENT).await;
        let sender = attached(&frame, SENDER).await;
        let accepted = module(&frame)
            .accept(packet(RECIPIENT, dialog))
            .unwrap_or_else(|| panic!("dialog {dialog} is one of the five and takes a place"));
        assert_eq!(
            accepted.deliver().await,
            Outcome::Delivered { child: false },
            "dialog {dialog} was not delivered to a root presence here"
        );

        let heard = heard(&recipient, 1).await;
        assert_eq!(
            heard.len(),
            1,
            "dialog {dialog} put {} packet(s) on the recipient's feed",
            heard.len()
        );
        let packet = &heard[0];
        assert_eq!(
            packet.message_block.dialog, dialog,
            "dialog {dialog} arrived"
        );
        assert_eq!(
            packet.agent_data.agent_id,
            Uuid::from_u128(SENDER),
            "the recipient heard the sender's id and not another"
        );
        assert_eq!(
            ferroan_protocol::field_to_string(&packet.message_block.from_agent_name),
            CLAIMED,
            "the recipient heard the name the viewer claimed: 9132 reads it and \
             134-140's replacement is commented out"
        );
        assert_eq!(
            packet.message_block.id,
            Uuid::from_u128(SESSION),
            "the session is `MessageBlock.ID` (9142) and not the XOR of the two ids"
        );
        assert_eq!(
            ferroan_protocol::field_to_string(&packet.message_block.message),
            TEXT
        );
        assert_eq!(
            packet.message_block.position.to_array(),
            POSITION,
            "the position is 9144's and not the origin"
        );
        assert_eq!(packet.message_block.binary_bucket, BUCKET, "9145's bucket");
        assert_eq!(
            packet.message_block.offline, 0,
            "158-159 cleared the byte a viewer set to 1"
        );
        assert_eq!(
            packet.message_block.region_id,
            Uuid::from_u128(REGION),
            "the region id 98 stamps off the scene"
        );
        assert!(
            !packet.message_block.from_group,
            "9140's `FromGroup` passed through as false"
        );
        // The sender heard nothing: the pin's callback answers the sender only
        // when the delivery failed (168-169's `if (success || client == null)
        // return;`).
        assert!(
            instant_messages(&sender).is_empty(),
            "a delivery that succeeded put {} packet(s) on the sender's feed",
            instant_messages(&sender).len()
        );
    }
}

/// A dialog outside the five is refused at the gate and takes no place
/// (154-155's `default: return`), which is what keeps the group chat session's
/// four and the inventory offers off this module's budget.
#[tokio::test]
async fn a_dialog_outside_the_five_takes_no_place_and_delivers_nothing() {
    let frame = frame();
    let recipient = attached(&frame, RECIPIENT).await;
    let accepted = module(&frame);
    for dialog in [4u8, 13, 15, 17, 18, 25, 43] {
        assert!(
            accepted.accept(packet(RECIPIENT, dialog)).is_none(),
            "dialog {dialog} is outside 146-152's five and the gate must refuse it"
        );
    }
    assert!(
        heard_within(&recipient, 1, Duration::from_millis(300))
            .await
            .is_empty(),
        "a refused dialog put a packet on the recipient's feed"
    );
}

/// A message to oneself comes back to the sender (152-160's presence lookup
/// knows no rule against it), and the packet carries the sender's own id twice.
#[tokio::test]
async fn a_message_to_the_sender_s_own_id_comes_back_to_the_sender() {
    let frame = frame();
    let feed = attached(&frame, SENDER).await;
    let accepted = module(&frame)
        .accept(packet(SENDER, DIALOG_MESSAGE_FROM_AGENT))
        .expect("a message to oneself takes a place");
    assert_eq!(
        accepted.deliver().await,
        Outcome::Delivered { child: false },
        "a viewer's own presence is the presence 160 finds"
    );
    let heard = heard(&feed, 1).await;
    assert_eq!(heard.len(), 1, "the sender heard its own message");
    assert_eq!(heard[0].agent_data.agent_id, Uuid::from_u128(SENDER));
    assert_eq!(heard[0].message_block.to_agent_id, Uuid::from_u128(SENDER));
    assert_eq!(heard[0].message_block.dialog, DIALOG_MESSAGE_FROM_AGENT);
}

/// A recipient who is not here is not delivered, and the sender is answered
/// only for the two dialogs the callback answers (171-179's switch returns for
/// `StartTyping`, `StopTyping` and `MessageFromObject`, and 181-187 builds the
/// one packet for the rest).
///
/// The grid send the pin falls through to at 183 is Q944 and is not here, so
/// "not here" is the whole of what this row can say about an absent recipient.
#[tokio::test]
async fn a_recipient_who_is_not_here_is_answered_only_for_the_two_dialogs_that_ask() {
    for (dialog, answered) in [
        (DIALOG_MESSAGE_FROM_AGENT, true),
        (DIALOG_BUSY_AUTO_RESPONSE, true),
        (DIALOG_MESSAGE_FROM_OBJECT, false),
        (DIALOG_START_TYPING, false),
        (DIALOG_STOP_TYPING, false),
    ] {
        let frame = frame();
        let sender = attached(&frame, SENDER).await;
        let accepted = module(&frame)
            .accept(packet(ABSENT, dialog))
            .expect("an absent recipient still takes a place");
        assert_eq!(
            accepted.deliver().await,
            Outcome::NotHere { answered },
            "dialog {dialog} with no presence here"
        );
        let heard = heard_within(&sender, 1, Duration::from_millis(300)).await;
        if answered {
            assert_eq!(
                heard.len(),
                1,
                "dialog {dialog} owes the sender the pin's answer and heard {} packet(s)",
                heard.len()
            );
            let answer = &heard[0];
            assert_eq!(
                answer.message_block.dialog, DIALOG_BUSY_AUTO_RESPONSE,
                "184's dialog"
            );
            assert_eq!(
                ferroan_protocol::field_to_string(&answer.message_block.from_agent_name),
                SYSTEM_NAME,
                "182's `\"System\"`"
            );
            assert_eq!(
                ferroan_protocol::field_to_string(&answer.message_block.message),
                UNDELIVERED_TEXT,
                "185's text"
            );
            // 182 and 183: the answer names the sender as its own `fromAgentID`
            // and the absent recipient as its `toAgentID`. The first is the
            // Tranquillity bug this row reproduces and records; see the file
            // header and `docs/tranquillity-bugs/`.
            assert_eq!(
                answer.agent_data.agent_id,
                Uuid::from_u128(SENDER),
                "182's `fromAgentID` is the sender's own id"
            );
            assert_eq!(
                answer.message_block.to_agent_id,
                Uuid::from_u128(ABSENT),
                "183's `toAgentID` is the recipient who was not here"
            );
            // The eight-argument constructor at 105-112 passes no scene, so 95's
            // guard leaves both stamps at their defaults, and `addTimestamp` at
            // 110 is true so the timestamp is fresh rather than zero.
            assert_eq!(answer.message_block.parent_estate_id, 0, "95-99's guard");
            assert_eq!(
                answer.message_block.region_id,
                Uuid::nil(),
                "95-99's guard leaves `RegionID` the nil guid"
            );
            assert_eq!(
                answer.message_block.offline, 0,
                "186's `false` for `_offline`"
            );
            assert!(
                answer.message_block.binary_bucket.is_empty(),
                "110's empty bucket"
            );
            assert_eq!(
                answer.message_block.id,
                xor(Uuid::from_u128(SENDER), Uuid::from_u128(ABSENT)),
                "110's `_fromAgentID ^ _toAgentID`"
            );
            assert!(
                answer.message_block.timestamp > 0,
                "110's `true` for `addTimestamp` stamped a fresh one"
            );
            assert!(
                !answer.message_block.from_group,
                "109's `false` for `fromGroup`"
            );
        } else {
            assert!(
                heard.is_empty(),
                "176 returns without an answer for dialog {dialog}, and {} packet(s) arrived",
                heard.len()
            );
        }
    }
}

/// A presence the scene holds no viewer for is a recipient the pin's loop cannot
/// write to. `MessageTransferModule.cs` 160 selects `sp = GetScenePresence(id)`
/// and 168 writes through `sp.ControllingClient`, and Ferroan holds the presence
/// (`Scene.presences`) and the viewer whose feed is that client
/// (`Scene.viewers`) in two maps. Reading them in two frame round trips let a
/// recipient whose viewer was gone while its presence lingered be reported
/// `Delivered` with nothing on any feed and the sender owed no answer at all.
///
/// The witness is the sender's own feed, and nothing here is a race:
/// [`arrived`] is awaited before the post, so the delivery always reads the
/// presence and always misses the viewer.
#[tokio::test]
async fn a_presence_with_no_viewer_is_answered_and_not_reported_delivered() {
    let frame = frame();
    let sender = attached(&frame, SENDER).await;
    arrived(&frame, Uuid::from_u128(RECIPIENT)).await;

    let accepted = module(&frame)
        .accept(packet(RECIPIENT, DIALOG_MESSAGE_FROM_AGENT))
        .expect("a recipient here takes a place");
    assert_eq!(
        accepted.deliver().await,
        Outcome::NotHere { answered: true },
        "a presence with no viewer was reported delivered although the packet reached nobody"
    );

    let answered = heard(&sender, 1).await;
    assert_eq!(
        answered.len(),
        1,
        "166-189 owes the sender an answer for a message that reached nobody, and {} packet(s) \
         arrived",
        answered.len()
    );
    assert_eq!(
        answered[0].message_block.dialog, DIALOG_BUSY_AUTO_RESPONSE,
        "184's dialog"
    );
    assert_eq!(
        ferroan_protocol::field_to_string(&answered[0].message_block.message),
        UNDELIVERED_TEXT,
        "185's text"
    );
}

/// The answer belongs to the circuit that posted. `InstantMessageModule.cs` 181
/// at Pin10 writes it to the `LLClientView` that raised `OnInstantMessage`, and a
/// Ferroan delivery sits in a queue and spends two frame round trips before the
/// answer is built, so a sender who relogs in that window holds a different
/// client by then. Looking the agent's id up again at that point handed the
/// previous circuit's answer to the replacement one.
///
/// The worker is left unstarted so the relog lands wholly inside the window: the
/// post is queued, the posting circuit's feed is taken at the post, and only then
/// does the delivery run and build the answer. The expectation is the pin's — the
/// answer reaches the client that raised the event — and the pin's own client,
/// closed by then, writes it nowhere.
#[tokio::test]
async fn a_sender_who_relogged_is_answered_on_the_circuit_that_posted() {
    let frame = frame();
    let first = attached(&frame, SENDER).await;
    let (lane, inbox) = Lane::queued(module(&frame));
    // ABSENT holds no presence and no viewer, so 153-173 finds nothing and
    // 166-189 owes the sender its answer.
    lane.post(packet(ABSENT, DIALOG_MESSAGE_FROM_AGENT));

    // The sender relogs while the packet is still queued: the viewer goes, and a
    // new one takes the same agent id with a feed of its own.
    frame
        .remove(Uuid::from_u128(SENDER))
        .expect("the open frame takes the departure")
        .wait()
        .await
        .expect("the frame took the viewer out");
    let replacement = attached(&frame, SENDER).await;

    // Now the worker runs. Dropping the lane closes the queue, so it drains this
    // one post and ends, and the await is the whole of the wait.
    drop(lane);
    run_deliveries(inbox).await;

    // The await above has finished the delivery, answer included: `deliver`
    // carries the retained feed into `answer`, which awaits it and writes the
    // reply to the feed itself and not through the frame, so neither assertion
    // below races anything this test posted. The probe stays for the shape the
    // code had before that, where the reply rode the frame's send request and
    // the frame applied it whenever its loop got to it: the first run of that
    // reproduction, without the probe, named the absence of a reply on the
    // posting circuit instead of its presence on the wrong one, and a witness
    // that only sometimes witnesses the misrouting is not one.
    let _probe = frame
        .seated(Uuid::from_u128(SENDER))
        .expect("the open frame answers the probe")
        .wait()
        .await
        .expect("the frame answered the probe");

    assert!(
        instant_messages(&replacement).is_empty(),
        "the answer reached the circuit that replaced the one that posted, so a relog moved a \
         previous session's reply onto the new one"
    );
    let answered = heard(&first, 1).await;
    assert_eq!(
        answered.len(),
        1,
        "181 owes the answer to the circuit that posted, and {} packet(s) arrived on it",
        answered.len()
    );
    assert_eq!(
        answered[0].message_block.dialog, DIALOG_BUSY_AUTO_RESPONSE,
        "184's dialog"
    );
}

/// A nil recipient returns before any callback (143-144), so nothing is
/// delivered **and no answer follows** — the one failure the pin does not reply
/// to, and the reason `Outcome::NoRecipient` carries no `answered`.
#[tokio::test]
async fn a_nil_recipient_is_dropped_and_answered_with_nothing() {
    let frame = frame();
    let sender = attached(&frame, SENDER).await;
    let accepted = module(&frame)
        .accept(packet(0, DIALOG_MESSAGE_FROM_AGENT))
        .expect("a nil recipient still takes a place, keyed on the nil id");
    assert_eq!(
        accepted.deliver().await,
        Outcome::NoRecipient,
        "143-144 returns before the callback runs"
    );
    assert!(
        heard_within(&sender, 1, Duration::from_millis(300))
            .await
            .is_empty(),
        "143-144 returns before any callback, so the sender is owed no answer"
    );
}

/// A child agent here takes 174-180's second arm: the loop at 155-173 remembers
/// a child presence instead of delivering to it, and the arm after the loop
/// delivers to the one it remembered. `ToRootOnly` is the parameter's default
/// `false` and `InstantMessageModule` 165 passes no argument for it, so a child
/// is reached.
#[tokio::test]
async fn a_child_agent_recipient_takes_the_second_arm() {
    let frame = frame();
    let recipient = attached(&frame, RECIPIENT).await;
    frame
        .make_child(Uuid::from_u128(RECIPIENT))
        .expect("the open frame takes the child")
        .wait()
        .await
        .expect("the frame answered");
    let seat = frame
        .seated(Uuid::from_u128(RECIPIENT))
        .expect("the open frame answers the seat")
        .wait()
        .await
        .expect("the frame answered")
        .expect("the presence is there");
    assert!(seat.child, "the seat this test drives is not a child");

    let accepted = module(&frame)
        .accept(packet(RECIPIENT, DIALOG_MESSAGE_FROM_AGENT))
        .expect("a child presence takes a place");
    assert_eq!(
        accepted.deliver().await,
        Outcome::Delivered { child: true },
        "174-180's arm is the one a child presence takes"
    );
    let heard = heard(&recipient, 1).await;
    assert_eq!(
        heard.len(),
        1,
        "177 sent the packet to the child's controlling client"
    );
    assert_eq!(heard[0].message_block.dialog, DIALOG_MESSAGE_FROM_AGENT);
}

/// An empty message and one at the length limit both arrive whole. The limit is
/// `LLClientView.cs` 1211's 1024 bytes, terminator included, so 1023 characters
/// of text is the whole of it; the cut past that is `viewer_message`'s and is
/// witnessed by the instant-message door's own test, not here.
#[tokio::test]
async fn an_empty_message_and_one_at_the_length_limit_arrive_whole() {
    for (label, text) in [("empty", String::new()), ("at the limit", "a".repeat(1023))] {
        let frame = frame();
        let recipient = attached(&frame, RECIPIENT).await;
        let mut packet = packet(RECIPIENT, DIALOG_MESSAGE_FROM_AGENT);
        packet.message = text.clone();
        let accepted = module(&frame).accept(packet).expect("a place is free");
        assert_eq!(
            accepted.deliver().await,
            Outcome::Delivered { child: false }
        );
        let heard = heard(&recipient, 1).await;
        assert_eq!(heard.len(), 1, "the {label} message arrived");
        assert_eq!(
            ferroan_protocol::field_to_string(&heard[0].message_block.message),
            text,
            "the {label} message did not arrive whole"
        );
    }
}

/// A recipient past [`MAX_UNDER_WAY_PER_RECIPIENT`] under way is refused with the
/// readout and the packet is dropped, and the refusal costs no task because the
/// place is taken at the gate and not inside the delivery. The slot is keyed on
/// the recipient and not on the sender, which the last half of this test proves:
/// a second recipient's first message is still taken.
#[tokio::test]
async fn the_ninth_message_for_one_viewer_is_refused_and_reports() {
    let frame = frame();
    let _recipient = attached(&frame, RECIPIENT).await;
    let module = module(&frame);
    let _metrics = UNDER_WAY_METRICS.lock().await;
    let before = limit_hits(ferroan_diag::IM_VIEWER_UNDER_WAY, "drop");

    let mut held = Vec::new();
    for _ in 0..MAX_UNDER_WAY_PER_RECIPIENT {
        held.push(
            module
                .accept(packet(RECIPIENT, DIALOG_MESSAGE_FROM_AGENT))
                .expect("a free place is taken"),
        );
    }
    assert!(
        module
            .accept(packet(RECIPIENT, DIALOG_MESSAGE_FROM_AGENT))
            .is_none(),
        "the place past the cap was handed out"
    );
    assert_eq!(
        limit_hits(ferroan_diag::IM_VIEWER_UNDER_WAY, "drop") - before,
        1,
        "the refusal left no readout"
    );

    // Another recipient's budget is untouched: the cap is keyed on the recipient
    // and not region-wide, so a flood that fills one recipient's window leaves
    // another's first message free.
    let other = attached(&frame, BYSTANDER).await;
    let _ = other;
    assert!(
        module
            .accept(packet(BYSTANDER, DIALOG_MESSAGE_FROM_AGENT))
            .is_some(),
        "one recipient's full budget refused another recipient's first message"
    );
    drop(held);
}

/// A recipient past [`MAX_VIEWERS_TRACKED`] is refused with the readout. The
/// table's key is `MessageBlock.ToAgentID`, an id from outside, so this is the
/// bound on its depth and not on how many viewers a region has served.
#[tokio::test]
async fn the_sixty_fifth_viewer_is_refused_and_reports() {
    let frame = frame();
    let module = module(&frame);
    let before = limit_hits(ferroan_diag::IM_VIEWERS_TRACKED, "drop");

    let mut held = Vec::new();
    for index in 0..MAX_VIEWERS_TRACKED {
        let to = 0x10_0000u128 + index as u128;
        held.push(
            module
                .accept(packet(to, DIALOG_MESSAGE_FROM_AGENT))
                .expect("a viewer inside the table is given a place"),
        );
    }
    let one_past = 0x10_0000u128 + MAX_VIEWERS_TRACKED as u128;
    assert!(
        module
            .accept(packet(one_past, DIALOG_MESSAGE_FROM_AGENT))
            .is_none(),
        "the viewer past the table was given a place"
    );
    assert_eq!(
        limit_hits(ferroan_diag::IM_VIEWERS_TRACKED, "drop") - before,
        1,
        "the refusal left no readout"
    );

    // A viewer already in the table keeps its place: the bound is on the table's
    // depth and not on a viewer it has already counted.
    assert!(
        module
            .accept(packet(0x10_0001, DIALOG_MESSAGE_FROM_AGENT))
            .is_some(),
        "a viewer already in the table was refused"
    );
    drop(held);
}

/// A region queueing past [`DELIVERY_QUEUE`] is refused with the readout.
///
/// The queue is filled with [`Lane`]'s worker left unstarted, which is what
/// [`Lane::queued`] is for. A started worker drains as fast as this loop posts —
/// one delivery is two frame round trips — so a test that raced it would be
/// measuring the frame and not the bound, and on a loaded machine the fill could
/// be gone before the thirty-third post arrived.
///
/// The fill is spread over four recipients because the gate is in front of the
/// queue: [`PrivateMessage::accept`] refuses a ninth message for one recipient
/// under `im.viewer-under-way`, so four recipients at [`MAX_UNDER_WAY_PER_RECIPIENT`]
/// each is exactly [`DELIVERY_QUEUE`] accepted deliveries and no more, and a
/// fifth recipient's first post is the one that reaches the full queue. Nothing
/// here posts a ninth to any of the four, so the test moves
/// `im.viewer-under-way` not at all and needs no share of `UNDER_WAY_METRICS`.
/// It does take `QUEUE_METRICS`, because the other test that refuses past this
/// bound reads nothing and still moves the counter the deltas below are taken
/// from.
#[tokio::test]
async fn a_full_delivery_queue_is_refused_and_reports() {
    let _metrics = QUEUE_METRICS.lock().await;
    let frame = frame();
    let (lane, _inbox) = Lane::queued(module(&frame));
    let before = limit_hits(ferroan_diag::IM_DELIVERY_QUEUE, "refuse");

    let fillers = [RECIPIENT, BYSTANDER, 0x20_0000u128, 0x20_0001u128];
    assert_eq!(
        fillers.len() * MAX_UNDER_WAY_PER_RECIPIENT,
        DELIVERY_QUEUE,
        "the fill no longer spans the queue's whole depth, so what it tests moved"
    );
    for _ in 0..MAX_UNDER_WAY_PER_RECIPIENT {
        for to in fillers {
            lane.post(packet(to, DIALOG_MESSAGE_FROM_AGENT));
        }
    }
    assert_eq!(
        limit_hits(ferroan_diag::IM_DELIVERY_QUEUE, "refuse") - before,
        0,
        "a queue at its bound rather than past it was refused"
    );

    // The queue holds four recipients' whole budgets, so this fifth recipient
    // has a place free and is refused by the queue and not by the gate.
    lane.post(packet(0x20_0002, DIALOG_MESSAGE_FROM_AGENT));
    assert_eq!(
        limit_hits(ferroan_diag::IM_DELIVERY_QUEUE, "refuse") - before,
        1,
        "the post past the bound left no readout"
    );

    // And the queue is still exactly full: a refusal takes nothing out of it,
    // so the next post is refused the same way and the readout counts both.
    lane.post(packet(0x20_0003, DIALOG_MESSAGE_FROM_AGENT));
    assert_eq!(
        limit_hits(ferroan_diag::IM_DELIVERY_QUEUE, "refuse") - before,
        2,
        "the second post past the bound left no readout"
    );
}

/// A post the delivery queue refuses puts nothing on the frame's request channel
/// (Q943's review FIX 1), which is the check that test's readout cannot make.
///
/// The frame's request channel is unbounded — `crates/ferroan-scene/src/frame/scene_open.rs`
/// 297 opens it with `mpsc::channel()` and no capacity, and
/// [`TerrainFrame::seated_feed`] posts through a send that refuses nothing while
/// the frame's loop lives — so it has no depth and no readout, and nothing outside
/// this module can see what went onto it. The count on the module is the whole
/// witness, which is why [`PrivateMessage::lookups_posted`] exists and why it is
/// test-only: the channel it counts into cannot be asked how full it is.
///
/// The three steps are the three a flood runs, and the first is what makes the
/// number a witness rather than a zero that would stay zero whatever `post` did:
///
/// 1. the queue is filled with four recipients' whole budgets and the count reads
///    [`DELIVERY_QUEUE`], so a post that reached the frame is visible;
/// 2. three posts to a fifth recipient, who has a place free, are refused by the
///    queue and leave both numbers where they were. Under the order the review
///    found, each of the three took its place, posted its sender's feed and was
///    then dropped, and the count would read thirty-five with a request still
///    queued for each — the release of the place did not take the request back;
/// 3. one delivery is taken out of the queue, so there is room, and the next post
///    reaches the frame and moves the count to thirty-three.
///
/// The refusal is witnessed through the queue's own depth and not through
/// `im.delivery-queue`'s counter: that counter is process-global, this test and
/// `a_full_delivery_queue_is_refused_and_reports` both move it, and the readout
/// this test does not take is the one the other measures its deltas against.
/// `Receiver::len` and the module's count are each this test's own, so the
/// witness costs the other test nothing — though the three refusals below do
/// move the shared counter, which is why the two share `QUEUE_METRICS` instead
/// of running in parallel.
///
/// The fifth recipient is never attached and no delivery in this test is read off
/// a feed; the gate is not exercised here either, since a packet the queue refuses
/// never reaches it. The two refusals that do run ahead of the lookup — a ninth
/// message for one recipient and a sixty-fifth viewer — posted nothing on the
/// frame before the review's fix and still post nothing now, which is what
/// `the_ninth_message_for_one_viewer_is_refused_and_reports` and
/// `the_sixty_fifth_viewer_is_refused_and_reports` hold by reading the table.
#[tokio::test]
async fn a_refused_post_puts_nothing_on_the_frame() {
    let _metrics = QUEUE_METRICS.lock().await;
    let frame = frame();
    let module = module(&frame);
    let (lane, mut inbox) = Lane::queued(module.clone());

    let fillers = [RECIPIENT, BYSTANDER, 0x20_0000u128, 0x20_0001u128];
    assert_eq!(
        fillers.len() * MAX_UNDER_WAY_PER_RECIPIENT,
        DELIVERY_QUEUE,
        "the fill no longer spans the queue's whole depth, so what it tests moved"
    );
    for _ in 0..MAX_UNDER_WAY_PER_RECIPIENT {
        for to in fillers {
            lane.post(packet(to, DIALOG_MESSAGE_FROM_AGENT));
        }
    }
    assert_eq!(
        module.lookups_posted(),
        DELIVERY_QUEUE as u64,
        "the accepted posts did not each put one sender-feed lookup on the frame, \
         so the count below is not witnessing anything"
    );
    assert_eq!(
        inbox.len(),
        DELIVERY_QUEUE,
        "the fill did not fill the queue"
    );

    // The queue is at its bound, so these three are refused and must cost the
    // frame nothing at all.
    for to in [0x20_0002u128, 0x20_0003, 0x20_0004] {
        lane.post(packet(to, DIALOG_MESSAGE_FROM_AGENT));
    }
    assert_eq!(
        module.lookups_posted(),
        DELIVERY_QUEUE as u64,
        "a post the delivery queue refused put a sender-feed lookup on the frame"
    );
    assert_eq!(
        inbox.len(),
        DELIVERY_QUEUE,
        "a post the delivery queue refused was queued anyway"
    );

    // One delivery out, so there is room, and the next post is accepted: it takes
    // its place, posts its lookup and is queued.
    let _first = inbox
        .recv()
        .await
        .expect("the fill left a delivery to take");
    lane.post(packet(0x20_0005, DIALOG_MESSAGE_FROM_AGENT));
    assert_eq!(
        module.lookups_posted(),
        (DELIVERY_QUEUE + 1) as u64,
        "a post with room reserved did not reach the frame"
    );
    assert_eq!(
        inbox.len(),
        DELIVERY_QUEUE,
        "the post that was accepted did not fill the room the drained delivery left"
    );
}

/// How many slots in the table hold a place, and how many hold none.
///
/// [`places`] answers zero both for "the table has no slot for this recipient"
/// and for "the table has a slot for it with nothing under way", and those two
/// are the whole difference between a bound that reclaims and one that leaks.
/// Read together at a quiet moment the pair is the table's whole state: a slot
/// is created under the lock with its count already raised and leaves it only
/// through a release, so once nothing is in flight a slot holding no place is
/// one a release left behind.
fn table(module: &PrivateMessage) -> (usize, usize) {
    let viewers = module
        .viewers
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    viewers.slots.values().fold((0, 0), |(idle, busy), slot| {
        if slot.held.load(Ordering::Acquire) == 0 {
            (idle + 1, busy)
        } else {
            (idle, busy + 1)
        }
    })
}

/// One recipient's holder count, or `None` when the table holds no slot for it.
///
/// [`places`] answers the same `0` for both, and the difference is the whole of
/// what the leak test below watches: a slot that is *absent* is one a release
/// took out, and a slot that is *present and reading zero* is one nothing holds
/// and nothing will take out.
fn slot(module: &PrivateMessage, agent: u128) -> Option<usize> {
    let table = module
        .viewers
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    table
        .slots
        .get(&Uuid::from_u128(agent))
        .map(|slot| slot.held.load(Ordering::Acquire))
}

/// The id the round numbered `n` uses as its recipient.
///
/// A different id every round, and the reason is the leak itself. A slot the
/// table keeps for a recipient nothing asks for again is never taken out again
/// either, because the release that would take it out is a place being given
/// back and there are none left to give. One id reused would let the next
/// round's admission find the idle slot, take a place out of it and hand it back
/// through a release that removes it, and the leak would heal between the round
/// that made it and the round that read it.
const RECIPIENT_BASE: u128 = 0x943_1000;

fn recipient_of(round: u64) -> u128 {
    RECIPIENT_BASE + round as u128
}

/// A door a round's threads sleep at while they have nothing to do.
///
/// Both kinds of round thread gate on a flag: the holders on `take`, the flood
/// on `go`. A thread that finds its flag closed and yields has to be handed the
/// core back to read it again, and on a runner with fewer cores than threads
/// that leaves every core spent reading a flag nobody has opened yet. Measured
/// on four cores with the flood at sixteen, a round spent 10 ms waiting for its
/// eight holders to be admitted, 9 ms waiting for the thirty-odd refusals that
/// start the burst and 6 ms waiting for those eight to release. For all of it
/// the recipient was full or empty while the flood carried on: 3,442 lookups
/// posted to the frame's channel per round, against 27 on a machine that gave
/// the holders a core. The frame's own door closes behind a queue it works
/// through one request at a time and its join has no bound, so a run that posts
/// three million lookups spends ten minutes closing it after the round budget
/// ended the run.
///
/// The flags stay atomics and are still read on every turn. The door carries no
/// state but "somebody rang", and a thread that wakes reads its own flag again,
/// so a ring that was not for it costs one re-read. What changes is only that a
/// thread with nothing to do sleeps instead of yielding.
///
/// The wait is bounded, for the reason `ferroan_scripting`'s own test gate gives:
/// a door that blocked forever would keep a thread out of the pool for the rest
/// of the test binary's run, and the tests beside these share that pool. Every
/// state change below rings the door beside it, so the bound is a backstop for a
/// ring lost to a panic and not part of the handshake.
struct Door {
    /// Counted rather than flagged, so a ring that lands while a waiter is being
    /// woken by another is still a ring it has not seen: the waiter compares
    /// against the count it arrived at and not against a state of its own.
    rings: std::sync::Mutex<u64>,
    woke: std::sync::Condvar,
}

/// How long a waiter sleeps before it reads `stop` again. Not a handshake: the
/// ring is, and this only ends a wait that nobody signalled.
const DOOR_SLICE: Duration = Duration::from_millis(100);

impl Door {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            rings: std::sync::Mutex::new(0),
            woke: std::sync::Condvar::new(),
        })
    }

    /// Sleeps until [`Self::ring`] is called or `stop` is set. Returns nothing:
    /// the caller reads its own flag once this comes back and acts on that.
    fn wait(&self, stop: &AtomicBool) {
        let mut rings = self.rings.lock().unwrap_or_else(PoisonError::into_inner);
        let arrived = *rings;
        let until = std::time::Instant::now() + DOOR_SLICE;
        loop {
            if *rings != arrived || stop.load(Ordering::Relaxed) {
                return;
            }
            let left = until.saturating_duration_since(std::time::Instant::now());
            if left.is_zero() {
                return;
            }
            rings = self
                .woke
                .wait_timeout(rings, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    /// Wakes every thread waiting at this door. The caller has already made the
    /// change the waiters are going to read.
    fn ring(&self) {
        let mut rings = self.rings.lock().unwrap_or_else(PoisonError::into_inner);
        *rings += 1;
        self.woke.notify_all();
    }
}

/// The instant one of a round's waits ends on: its own bound, or the run's
/// budget, whichever comes first.
///
/// The budget is read inside every wait and not only at the top of the round. A
/// round on a runner with fewer cores than threads can spend seconds inside one
/// of them, and a budget consulted once per round lets the round that finds it
/// already spent run on to the end of its own bound as well.
fn wait_bound(began: std::time::Instant, budget: Duration, own: Duration) -> std::time::Instant {
    let left = budget.saturating_sub(began.elapsed());
    std::time::Instant::now() + own.min(left)
}

/// How many threads flood a full recipient, from the cores the run is given.
///
/// The flood is what the leak needs -- a refusal's count has to be up while the
/// recipient's places go, and only a flood keeps counts going up -- and it is
/// also what makes a round expensive, so the number follows the machine instead
/// of being a constant a four-core runner has to carry. Sixteen to a core rather
/// than one: the race is a handful of instructions wide and what makes it land
/// is a core changing thread inside it, which needs more runnable threads than
/// there are cores. Clamped at both ends, and the two ends are not the same
/// sort of bound. The floor is the flood the test was written with, so no host
/// is given fewer flooders than the rounds below were measured against; the
/// ceiling is the frame's channel, which the run feeds at the flood's own rate
/// and works through one request at a time, so a wide host given hundreds of
/// threads spends the run's tail closing a door the run opened.
fn flooders() -> usize {
    const PER_CORE: usize = 16;
    const MIN: usize = 16;
    const MAX: usize = 64;
    std::thread::available_parallelism()
        .map(|cores| cores.get())
        .unwrap_or(1)
        .saturating_mul(PER_CORE)
        .clamp(MIN, MAX)
}

/// One of the eight threads that hold a recipient's places open and let them go
/// together.
///
/// The shape this stands in for is eight deliveries finishing at eight tokio
/// workers. `deliver` rides its place across two frame round trips, so the guard
/// goes out on whichever worker the last `await` resumed on and not on the thread
/// that took it. That matters to the interleaving below more than anything else
/// here does: a refusal's window is a handful of instructions wide, and eight
/// releases taken one after another by a single thread are several times wider
/// than that window, so a burst of that shape cannot fit inside it however long
/// the run. Eight threads passing one another is the shape that can.
#[allow(clippy::too_many_arguments)]
fn holder(
    module: PrivateMessage,
    round: Arc<AtomicU64>,
    take: Arc<AtomicBool>,
    fire: Arc<AtomicBool>,
    go: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    taken: Arc<AtomicU64>,
    done: Arc<AtomicU64>,
    door: Arc<Door>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut served = u64::MAX;
        loop {
            if stop.load(Ordering::Relaxed) {
                return;
            }
            let current = round.load(Ordering::Relaxed);
            if current == served || !take.load(Ordering::Relaxed) {
                // No round for this thread. Sleep at the door rather than
                // yielding round after round, for the reason [`Door`] gives: on
                // a runner with fewer cores than threads these eight are what
                // keeps the cores from the round the driver is handing out. The
                // spin below on `fire` is left alone -- that one is the release
                // instant, and a thread that slept its way there would arrive
                // after its neighbours instead of with them.
                door.wait(&stop);
                continue;
            }
            served = current;
            // One place each: the semaphore holds [`MAX_UNDER_WAY_PER_RECIPIENT`]
            // and there are as many of these threads as it holds, so the retry is
            // for the one case where another thread reached the map first and took
            // the last place. A thread that is refused here and then offered a
            // place takes exactly one and no more.
            let mut place = None;
            for _ in 0..4096 {
                if let Some(accepted) =
                    module.accept(packet(recipient_of(current), DIALOG_MESSAGE_FROM_AGENT))
                {
                    let Accepted { place: guard, .. } = accepted;
                    place = Some(guard);
                    break;
                }
                std::thread::yield_now();
            }
            taken.fetch_add(1, Ordering::Relaxed);
            while !fire.load(Ordering::Relaxed) {
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                std::hint::spin_loop();
            }
            drop(place);
            if done.fetch_add(1, Ordering::Relaxed) + 1 == MAX_UNDER_WAY_PER_RECIPIENT as u64 {
                // Parked here and now, by the thread whose place went last, and
                // not by the round's own thread watching a counter: a flood that
                // runs against a recipient with nothing under way takes a place
                // and hands it back through a release that removes the slot, so
                // every admission that lands before the park is one chance the
                // leak has of being taken away again.
                go.store(false, Ordering::Relaxed);
            }
        }
    })
}

/// One thread that keeps asking [`PrivateMessage::accept`] for a place the
/// recipient under test already holds every one of, and gives back at once any
/// place it is offered instead.
///
/// These are the flood. A place is only ever refused while the recipient holds
/// every one of them, so a thread that runs against a recipient with a place free
/// is not testing the refusal at all — it is taking a place, which is the one
/// thing this test cannot afford while it is measuring the release.
///
/// The recipient is read from `round` on every turn rather than fixed, for the
/// reason [`recipient_of`] gives.
///
/// The gate closes on `fire` and not on the release being *finished*, which is
/// the difference between a round that costs a dozen lookups and one that costs
/// thousands. A flood parked only once the eighth place had gone is a flood
/// running through the whole release against a recipient that is emptying: it
/// takes each place as it comes free and hands it back through a release that
/// removes the slot, and every hand-back posts a lookup to the frame. On a
/// runner with fewer cores than threads the release is slow enough for that to
/// be the round rather than an incident in it -- measured on four cores, 3,442
/// lookups posted per round against 27 on a machine that gave the holders a
/// core, with the frame's `Stop` queued behind all of them and its join without
/// a bound. Closing on `fire` leaves the flood threads that were already inside
/// an admission, and those are the ones the round's `inflight` wait is for.
#[allow(clippy::too_many_arguments)]
fn hammer(
    module: PrivateMessage,
    round: Arc<AtomicU64>,
    go: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    inflight: Arc<AtomicU64>,
    refusals: Arc<AtomicU64>,
    fire: Arc<AtomicBool>,
    door: Arc<Door>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        while !stop.load(Ordering::Relaxed) {
            // The gate is read every turn, so a round can hold the flood off
            // while it hands the places out and then let it run against a
            // recipient that is full.
            while !go.load(Ordering::Relaxed) {
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                // Held off: sleep at the door instead of yielding at it, for
                // the reason [`Door`] gives. The flag is still re-read on every
                // wake, so a ring that was not for this round costs one re-read
                // and nothing else.
                door.wait(&stop);
            }
            // The release is starting, so this thread parks too, beside the
            // round's own park from the holder whose place went last -- which
            // cannot reach a thread that is between one admission and the next
            // and has not yet been counted as in flight.
            if fire.load(Ordering::Relaxed) {
                go.store(false, Ordering::Relaxed);
                continue;
            }
            let recipient = recipient_of(round.load(Ordering::Relaxed));
            let built = packet(recipient, DIALOG_MESSAGE_FROM_AGENT);
            // The gate is read again after the packet is built and before the
            // admission is made. A round parks the flood the instant its places
            // go, and a flood that had already built its packet would otherwise
            // spend the round's reading taking a place out of the slot the round
            // had just left and handing it back — which is a release that removes
            // the slot, and would take away the very thing being watched for.
            if !go.load(Ordering::Relaxed) || stop.load(Ordering::Relaxed) {
                continue;
            }
            // Raised on the way in and lowered on the way out, so a round can
            // tell "the flood is parked" from "the flood is parked and nothing
            // it started is still inside an admission". The second is what the
            // table reading needs: a flood thread that had already passed the
            // gate when the round parked it can take one of the eight places as
            // they go, and the moment it hands that place back is a moment when
            // the slot is briefly there and briefly empty without anything being
            // wrong.
            inflight.fetch_add(1, Ordering::Relaxed);
            // Read again now that the counter is up. A thread that passes the
            // gate above and is then counted here would otherwise be admitted to
            // the round the gate has already closed, and the round waiting for
            // the counter to fall would see zero while that thread was still
            // inside an admission.
            //
            // `fire` is read here too, and not only at the gate above, because the
            // gate is one this thread passed before the release began. A thread
            // between the two spends its whole admission against a recipient that
            // is coming apart under it: it takes one of the places as it goes,
            // hands it back through a release that removes the slot, and that
            // hand-back is a decrement on the same count the leak is about — one
            // that can land after the refusal's and take the leak away again. The
            // check cannot close the window outright, since `fire` can land between
            // it and the admission; what it closes is the far wider one of a thread
            // that saw the gate open and never looked again.
            if !go.load(Ordering::Relaxed) || stop.load(Ordering::Relaxed) {
                inflight.fetch_sub(1, Ordering::Relaxed);
                continue;
            }
            if fire.load(Ordering::Relaxed) {
                inflight.fetch_sub(1, Ordering::Relaxed);
                continue;
            }
            match module.accept(built) {
                Some(accepted) => drop(accepted),
                None => {
                    refusals.fetch_add(1, Ordering::Relaxed);
                }
            }
            inflight.fetch_sub(1, Ordering::Relaxed);
        }
    })
}

/// How long a round waits for the eight places, for the eight releases and for
/// the table to go quiet. Every one of them is bounded: a thread that never runs
/// ends the round as a short one and not as a hang.
const WAIT: Duration = Duration::from_secs(5);
/// How long the table is given to go quiet before its reading is taken.
const QUIET: Duration = Duration::from_millis(50);
/// How long the whole run is given, on every machine and with every core it is
/// given. A round is the same interleaving everywhere, but on a runner with
/// fewer cores than threads it costs a hundred times what it costs on one with
/// enough: the eight holders, the flood and the frame's own thread all want the
/// same cores, and what a round waits for inside is other threads being run.
///
/// The bound is a run's and not a round's, and it is read inside every wait
/// below rather than once at the top of the round. A cap read once lets the
/// round that finds it spent run on to the end of its own waits as well, and on
/// a slow runner that round is the one that is still spending.
const BUDGET: Duration = Duration::from_secs(15);
/// How many rounds the run is given before the budget ends it.
///
/// The two bounds are not the same bound and they do not bound the same thing.
/// The budget bounds the run: a round on four cores costs a hundred times what it
/// costs where there are enough, and such a run ends on the clock long before it
/// ends on the count. The clock does not bound what the run leaves behind, though,
/// because the faster the machine the more rounds fit inside it and the longer the
/// queue the frame then has to work through. The frame's channel is unbounded and
/// its door closes behind that queue, the frame answering one request at a time
/// -- a run measured leaving the frame nine seconds of draining after two of
/// looping -- and the join has no bound, so a queue left behind is paid for after
/// the run is over and the tail of the test is the test. A ceiling on the rounds
/// is a ceiling on the queue. With the flood wide enough to turn over inside a
/// round the ceiling is slack on a machine with cores to spare and the clock binds
/// first, which is the shape the run wants: the budget is then spent on refusals
/// and not on rounds the frame has no chance of answering before its door closes.
const MAX_ROUNDS: usize = 16_000;

/// A refused admission hands its count back through the same release a delivered
/// place uses, so a recipient whose last holder was a refusal still leaves the
/// table: no idle recipient may occupy a slot in it.
///
/// The interleaving is the one this row's review found, and what has to be true
/// for it is worth stating because the test is built around it and because it is
/// rare enough that the round count below is not decoration. `take_place` raises
/// the holder count under the table's lock before it tries the permit, so a
/// refusal's count is still up while the recipient's places are released. Every
/// release then reads another holder and returns at its own `held > 1` test
/// without looking at the map, and the refusal's decrement brings the count to
/// zero with nothing behind it. So a round leaks when the refusal's decrement is
/// the last one on that recipient's count.
///
/// Three conditions follow and the test is built to satisfy all three. The
/// refusal's permit attempt has to fail, which means the recipient has to hold
/// every place when it is made — so [`holder`] takes all eight and a flood runs
/// against the full recipient. The refusal's count has to be up before the first
/// place releases its *permit*, which is what makes the attempt fail at all: a
/// place gives its permit back before it gives its count back, so a refusal that
/// reaches the semaphore after the first release is offered a place and is no
/// longer a refusal. And the refusal's window — the space between its count going
/// up and coming back down — has to outlast the whole release, so the count is
/// still up when the last place reads it and still up when that place has
/// finished. Eight releases taken one after another by a single thread are wider
/// than that window, which is why [`holder`] puts them on eight threads and
/// lets them go together off one flag; the measured span of a round's release is
/// a few hundred nanoseconds and the window is of the same order, which is what
/// makes this a long shot rather than a certainty.
///
/// A flood that runs against a recipient with nothing under way takes a place and
/// hands it back through a release that removes the slot, so the flood is parked
/// twice: by the thread whose place went last, and by every flood thread that
/// reaches its own gate once the release has started. The second park is what
/// makes the run affordable on a runner with fewer cores than threads -- between
/// the two, a flood still running against a recipient that is emptying takes and
/// hands back places at the round's own rate, and every hand-back posts a lookup
/// to the frame's channel. [`hammer`] gives the measurement.
///
/// The run is bounded twice over, by [`BUDGET`] and by [`MAX_ROUNDS`], and the
/// two are for opposite machines. Both are read where a slow round would otherwise
/// run on past them.
///
/// The slot then sits in a table bounded at [`MAX_VIEWERS_TRACKED`] entries
/// holding no places at all. The depth test in `take_place` counts entries rather
/// than holders, so enough of them refuse every *new* recipient for the rest of
/// the region. Each round below uses a fresh recipient id, for the reason
/// [`recipient_of`] gives, and the table is read once the round's own threads are
/// parked and nothing is in flight: a slot still reading zero then is one nothing
/// will take out.
#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
#[cfg_attr(windows, ignore = "over half an hour on a four-core runner, see Q963")]
async fn a_refused_admission_leaves_no_idle_recipient_in_the_table() {
    /// Threads holding the recipient's places and releasing them together.
    const HOLDERS: usize = MAX_UNDER_WAY_PER_RECIPIENT;
    /// Admissions from each thread in the flood to wait for before the release.
    /// The wait exists so the flood is inside a cycle when the places go rather
    /// than still starting, and how many refusals that takes is a question about
    /// the flood's width and not about the machine: a count fixed while the flood
    /// follows the core count stops meaning the same thing on both. It runs for
    /// the whole of the burst, so this is a start-up wait and not a depth. The
    /// wait's bound scales with the count for the same reason the count does,
    /// and a round whose flood did not turn over inside the bound is counted as
    /// a short one: the precondition is the round's, and a runner that cannot
    /// meet it says so through the tolerance instead of passing on rounds that
    /// witnessed nothing.
    const WARM_PER_FLOODER: u64 = 8;

    let flooders = flooders();
    // Eight from every thread in the flood, which is the flood turned over rather
    // than half of it. Measured: thirty-two refusals against a flood of sixty-four
    // ends the wait before the other half has started, the release then lands in a
    // flood that is barely running, and the run ends on the round ceiling with the
    // budget still unspent -- a few hundred thousand refusals instead of four
    // million, and the defect it was written for missed in half the runs.
    let warm = flooders as u64 * WARM_PER_FLOODER;
    let frame = frame();
    let module = module(&frame);
    let holder_door = Door::new();
    let flood_door = Door::new();
    // Held for the whole run: every refusal below is a hit on a counter the
    // ninth-message test measures, and a hit landing inside its delta would
    // fail it on a number neither test moved.
    let _metrics = UNDER_WAY_METRICS.lock().await;
    let round = Arc::new(AtomicU64::new(0));
    let take = Arc::new(AtomicBool::new(false));
    let fire = Arc::new(AtomicBool::new(false));
    let go = Arc::new(AtomicBool::new(false));
    let stop = Arc::new(AtomicBool::new(false));
    let taken = Arc::new(AtomicU64::new(0));
    let done = Arc::new(AtomicU64::new(0));
    let inflight = Arc::new(AtomicU64::new(0));
    let refusals = Arc::new(AtomicU64::new(0));

    let mut threads: Vec<std::thread::JoinHandle<()>> = (0..HOLDERS)
        .map(|_| {
            holder(
                module.clone(),
                Arc::clone(&round),
                Arc::clone(&take),
                Arc::clone(&fire),
                Arc::clone(&go),
                Arc::clone(&stop),
                Arc::clone(&taken),
                Arc::clone(&done),
                Arc::clone(&holder_door),
            )
        })
        .chain((0..flooders).map(|_| {
            hammer(
                module.clone(),
                Arc::clone(&round),
                Arc::clone(&go),
                Arc::clone(&stop),
                Arc::clone(&inflight),
                Arc::clone(&refusals),
                Arc::clone(&fire),
                Arc::clone(&flood_door),
            )
        }))
        .collect();

    let began = std::time::Instant::now();
    let mut rounds = 0usize;
    let mut short = 0usize;
    let mut leaked: Vec<u128> = Vec::new();
    let mut clean = 0usize;
    let mut busy = 0usize;
    for n in 0..MAX_ROUNDS {
        if began.elapsed() >= BUDGET {
            break;
        }
        rounds = n + 1;
        let recipient = recipient_of(n as u64);
        // Park everything and hand the round out. The flood is held off while the
        // places are taken: a flood that ran then would take places of its own,
        // and a round in which a flood holds one of the eight is a round whose
        // release is not the last decrement.
        take.store(false, Ordering::Relaxed);
        fire.store(false, Ordering::Relaxed);
        go.store(false, Ordering::Relaxed);
        taken.store(0, Ordering::Relaxed);
        done.store(0, Ordering::Relaxed);
        round.store(n as u64, Ordering::Relaxed);
        take.store(true, Ordering::Relaxed);
        // The holders sleep at the door while the round is not theirs, so it is
        // rung now that `take` says otherwise. Every wait below is given its own
        // bound and the run's budget, whichever comes first.
        holder_door.ring();
        let until = wait_bound(began, BUDGET, WAIT);
        while taken.load(Ordering::Relaxed) < HOLDERS as u64 && std::time::Instant::now() < until {
            std::thread::yield_now();
        }
        if taken.load(Ordering::Relaxed) != HOLDERS as u64 {
            short += 1;
            continue;
        }
        // The flood runs against a recipient that holds every place, so every
        // admission it makes is refused and every one of them is inside the
        // window some part of the time.
        let before = refusals.load(Ordering::Relaxed);
        go.store(true, Ordering::Relaxed);
        flood_door.ring();
        // The bound follows the flood's width for the reason the target does:
        // twenty milliseconds was the headroom a wait of thirty-two refusals
        // was chosen with, and a bound left fixed while the target grows with
        // the core count stops meaning the same thing on both. The measured
        // runs turn the widest flood over in a few milliseconds, so what the
        // extra headroom is for is a loaded runner's wake-up and not the
        // steady rate, and a miss below is counted rather than passed over.
        let warm_bound = Duration::from_millis(20 * (flooders / 16) as u64);
        let until = wait_bound(began, BUDGET, warm_bound);
        while refusals.load(Ordering::Relaxed).saturating_sub(before) < warm
            && std::time::Instant::now() < until
        {
            std::thread::yield_now();
        }
        if refusals.load(Ordering::Relaxed).saturating_sub(before) < warm {
            // The bound expired before the flood turned over, so the release
            // would land in a flood that is not inside its cycle -- the exact
            // condition the wait exists to rule out. The places go anyway and
            // the round is counted as a short one: a holder left spinning on a
            // fire that never comes holds its place into the next round, and a
            // run that cannot meet its own precondition says so through the
            // tolerance beside the readings instead of passing on rounds that
            // witnessed nothing.
            fire.store(true, Ordering::Relaxed);
            let until = wait_bound(began, BUDGET, WAIT);
            while done.load(Ordering::Relaxed) < HOLDERS as u64 && std::time::Instant::now() < until
            {
                std::thread::yield_now();
            }
            short += 1;
            continue;
        }
        // The eight places go together while the flood is still running, and the
        // reason is the shape of the leak: the refusal that leaves the slot
        // behind is one whose count was raised before the last place went and
        // handed back after it. A flood parked at the fire instant has handed
        // every count it held back by the time the eighth place goes, so there is
        // nothing left to be the last decrement.
        fire.store(true, Ordering::Relaxed);
        let until = wait_bound(began, BUDGET, WAIT);
        while done.load(Ordering::Relaxed) < HOLDERS as u64 && std::time::Instant::now() < until {
            std::thread::yield_now();
        }
        if done.load(Ordering::Relaxed) != HOLDERS as u64 {
            short += 1;
            continue;
        }
        // The flood parked itself, from the thread whose place went last. What is
        // left here is the holders' own gate, so none of them takes another place
        // while the round is read.
        take.store(false, Ordering::Relaxed);
        // Wait for the flood that was already through the gate when this round
        // parked it. A thread inside an admission can hold one of the eight
        // places or be handing it back, and either moment reads as a slot that is
        // there with nothing under it. Nothing is in flight here, so the reading
        // below is of a table at rest.
        let until = wait_bound(began, BUDGET, WAIT);
        while inflight.load(Ordering::Relaxed) != 0 && std::time::Instant::now() < until {
            std::thread::yield_now();
        }
        if inflight.load(Ordering::Relaxed) != 0 {
            short += 1;
            continue;
        }
        // Then let the table go quiet and read it. A place still going out reads
        // its count down to zero before it reaches the map to take the slot out,
        // so a reading taken at once is not yet a leak; what is still reading zero
        // once nothing is in flight is a slot nothing will ever take out.
        let mut seen = slot(&module, recipient);
        let mut quiet = 0;
        let until = wait_bound(began, BUDGET, QUIET);
        while std::time::Instant::now() < until {
            if seen.is_none() || quiet >= 2 {
                break;
            }
            std::thread::sleep(Duration::from_micros(200));
            let next = slot(&module, recipient);
            quiet = if next == Some(0) { quiet + 1 } else { 0 };
            seen = next;
        }
        match seen {
            Some(0) => leaked.push(recipient),
            // Nothing is in flight at this point, so a slot with places under it
            // would mean the waits above did not hold and this round witnessed
            // nothing.
            Some(_) => busy += 1,
            None => clean += 1,
        }
    }

    stop.store(true, Ordering::Relaxed);
    // Ringed beside the flag: a thread asleep at either door reads `stop` on the
    // wake and leaves, so the joins below do not wait out [`DOOR_SLICE`].
    holder_door.ring();
    flood_door.ring();
    for thread in threads.drain(..) {
        thread.join().expect("a round thread did not panic");
    }
    let (idle_slots, busy_slots) = table(&module);
    let named = leaked
        .iter()
        .take(3)
        .map(|r| format!("{r:#x}"))
        .collect::<Vec<_>>()
        .join(", ");
    assert!(
        leaked.is_empty(),
        "{rounds} round(s) of eight admissions held by eight threads and released \
         together while {flooded} admissions were refused left {} recipient(s) \
         occupying a slot in the table with nothing under way — the first {named}: a \
         refusal's holder count was still up when the last place was released, so \
         every release read another holder and returned at its own `held > 1` \
         test, and the refusal's decrement brought the count to zero with no \
         cleanup behind it. Those slots occupy entries of a table bounded at \
         {MAX_VIEWERS_TRACKED} with nothing under way, and the depth test counts \
         entries rather than holders, so a new recipient is refused for the rest \
         of the region unless one of them sends again",
        leaked.len(),
        flooded = refusals.load(Ordering::Relaxed),
    );
    assert!(
        short <= rounds / 20,
        "{short} of {rounds} round(s) ended before their eight places went or came \
         back, or before their flood turned over inside its wait, which is more \
         than a twentieth of the run: a thread that did not run ends its round as \
         a short one and not as a hang, but a run that is mostly short rounds \
         witnessed little"
    );
    assert_eq!(
        (busy, idle_slots, busy_slots),
        (0, 0, 0),
        "the run itself did not hold: {short} round(s) ended before their eight \
         places went or came back, {busy} reading(s) found places under way at a \
         moment nothing was in flight, and the table still held {idle_slots} idle \
         and {busy_slots} busy slot(s) after every thread was joined"
    );
    // The four counts are the whole of the loop's outcomes: every round it
    // attempted ended as a short one, a busy reading, a clean one or a leak, and
    // `busy` is zero by the assertion above. So this is not a claim about the run
    // — the three above are — but the claim those four add up to, and it has to be
    // the one that holds. An assertion that `clean + leaked.len()` equals
    // `rounds` would require `short` to be zero, which is the very thing the
    // tolerance above declares acceptable: a host too busy to run a thread inside
    // `WAIT` would then fail the test on a number its own author said it would
    // tolerate, and would fail it on a message blaming the readings. What the
    // identity still catches is an edit that adds a `continue` and counts nothing,
    // which would make the leak count and the tolerance describe different runs.
    assert_eq!(
        short + busy + clean + leaked.len(),
        rounds,
        "{short} short, {busy} busy, {clean} clean and {leaked_count} leaked reading(s) \
         against {rounds} round(s) the loop attempted, which is a round counted twice \
         or not at all",
        leaked_count = leaked.len(),
    );
}

/// A place is taken at the gate, held across the delivery, and given back once
/// the frame has put the packet on the recipient's feed: one back per packet,
/// none leaked on the way and none given back twice.
///
/// The count is read off the module's own table by [`places`] and not by reading
/// a refusal off [`PrivateMessage::accept`], for the reason that helper gives,
/// and it is polled because the frame's loop is its own thread.
///
/// What this does not witness is where inside that iteration the drop falls —
/// after the send and not before it. `deliver_instant_message` posts and
/// returns and the frame's loop is the only thing that drops the guard, so no
/// test can hold the window open; the order is read off `frame.rs`'s
/// `Request::InstantMessageDelivery` arm, where the `drop(guard)` sits between
/// the send it follows and the answer it precedes, so a place is spent until the
/// packet is on the feed and is not spent twice by the reply the failure answer
/// may still owe.
#[tokio::test]
async fn the_place_comes_back_once_the_packet_is_on_the_recipient_s_feed() {
    let frame = frame();
    let recipient = attached(&frame, RECIPIENT).await;
    let module = module(&frame);

    // Spend the whole budget on packets that have not been delivered, so every
    // place that comes back below came back from a delivery and not from a
    // refusal, and so a place the gate had handed out twice cannot hide here.
    let mut held = Vec::new();
    for _ in 0..MAX_UNDER_WAY_PER_RECIPIENT {
        held.push(
            module
                .accept(packet(RECIPIENT, DIALOG_MESSAGE_FROM_AGENT))
                .expect("a free place is taken"),
        );
    }
    assert_eq!(places(&module, RECIPIENT), MAX_UNDER_WAY_PER_RECIPIENT);

    // One delivered: exactly one place is back and the other seven are still
    // spent, which is what a bound giving its place back when the task ended
    // rather than when the packet left would not read.
    let one = held.pop().expect("the budget holds a place to deliver");
    assert_eq!(one.deliver().await, Outcome::Delivered { child: false });
    assert_eq!(
        places_settle(&module, RECIPIENT, MAX_UNDER_WAY_PER_RECIPIENT - 1).await,
        MAX_UNDER_WAY_PER_RECIPIENT - 1,
        "the place did not come back with the packet, or came back twice"
    );

    // The other seven land, and then every place is back. The count is read
    // before the feed and not after because a guard is dropped in the frame's
    // own iteration that sent its packet: nothing held means all eight sends
    // ran, so all eight packets are on the feed at once. A feed read taken
    // while they were still arriving would drain the few that had landed and
    // then wait for eight to arrive together, which they never do.
    for accepted in held {
        assert_eq!(
            accepted.deliver().await,
            Outcome::Delivered { child: false }
        );
    }
    assert_eq!(
        places_settle(&module, RECIPIENT, 0).await,
        0,
        "a place leaked, so the viewer stays short for the rest of the region"
    );
    assert_eq!(
        heard(&recipient, MAX_UNDER_WAY_PER_RECIPIENT).await.len(),
        MAX_UNDER_WAY_PER_RECIPIENT,
        "a delivered packet never reached the feed"
    );

    // Every place is back, so a whole budget of eight can be taken again and
    // held at once: none leaked on the way and none was given back twice. They
    // are held in a vector and not dropped as they are taken, because a place
    // given back at the end of its statement leaves the count at zero however
    // many were handed out.
    let mut taken = Vec::new();
    for _ in 0..MAX_UNDER_WAY_PER_RECIPIENT {
        taken.push(
            module
                .accept(packet(RECIPIENT, DIALOG_MESSAGE_FROM_AGENT))
                .expect("the budget did not come back whole"),
        );
    }
    assert_eq!(places(&module, RECIPIENT), MAX_UNDER_WAY_PER_RECIPIENT);
    drop(taken);
}

/// The stamp the recipient reads is this region's own clock at the moment the
/// message was built, and not zero and not anything older.
///
/// `LLClientView.cs` 9135-9146's `HandlerImprovedInstantMessage` builds the
/// `GridInstantMessage` with `addTimestamp: true`, so `GridInstantMessage.cs`
/// 101-102 stamps `(uint)Util.UnixTimeSinceEpoch()` there and
/// `LLClientView.cs` 1204 writes it four bytes into the datagram. The wire block
/// carries no timestamp of its own — 9135-9146 reads eleven fields and none of
/// them is one — so `OnInstantMessage`'s `im.timestamp == 0` at 162 never holds
/// for a viewer's packet and the stamp is always the server's.
///
/// The witness is an interval measured on this process's clock around the
/// delivery and not a constant in the test: a stamp of zero falls below it and a
/// stamp copied from anywhere older than the delivery falls below it too, while
/// one stamped after the delivery would fall above it. The recording's own cases
/// cannot carry this, because the rig injects the timestamp so the pin's stamp is
/// reproducible and `match_fields` deliberately does not compare it.
///
/// Both ends of that interval are read with `SystemTime` directly and not with
/// [`super::unix_seconds`], the helper production stamps with (Q943's review
/// FIX 2). Measured with the same function, a clock that is wrong moves the
/// interval with it and the check passes on the wrong stamp: the review
/// subtracted a day from that helper alone in its own worktree and the recipient
/// got yesterday's timestamp and this test stayed green.
#[tokio::test]
async fn the_recipient_gets_the_server_s_stamp_and_not_a_zero_or_an_older_one() {
    let frame = frame();
    let recipient = attached(&frame, RECIPIENT).await;
    let module = module(&frame);

    // The interval is measured around the delivery and not around the feed
    // read: the stamp is taken inside `deliver` at 162's own site, before the
    // seat lookup and before the frame posts the packet, so anything the frame
    // does afterwards is outside the interval by construction.
    let before = wall_seconds();
    let accepted = module
        .accept(packet(RECIPIENT, DIALOG_MESSAGE_FROM_AGENT))
        .expect("a free place is taken");
    assert_eq!(
        accepted.deliver().await,
        Outcome::Delivered { child: false }
    );
    let after = wall_seconds();

    let heard = heard(&recipient, 1).await;
    assert_eq!(
        heard.len(),
        1,
        "the message did not reach the recipient's feed"
    );
    let stamp = heard[0].message_block.timestamp;
    assert_ne!(
        stamp, 0,
        "101-102 stamps the current time and 1204 writes it, so a zero here is \
         a stamp no handler wrote"
    );
    assert!(
        (before..=after).contains(&stamp),
        "the recipient was given {stamp}, outside the {before}..{after} interval \
         the delivery ran in, so the stamp is not this region's clock at the \
         moment the message was built"
    );
}

/// A message whose dialog the switch does not admit is refused before any
/// presence is looked for, so a flood of group chat session packets costs the
/// module nothing and spends none of a viewer's budget.
#[tokio::test]
async fn a_group_chat_dialog_spends_nothing_of_a_viewer_s_budget() {
    let frame = frame();
    let _recipient = attached(&frame, RECIPIENT).await;
    let module = module(&frame);
    for _ in 0..(MAX_UNDER_WAY_PER_RECIPIENT * 3) {
        assert!(
            module
                .accept(packet(RECIPIENT, ferroan_client::DIALOG_SESSION_SEND))
                .is_none(),
            "a session dialog reached this module's budget"
        );
    }
    assert!(
        module
            .accept(packet(RECIPIENT, DIALOG_MESSAGE_FROM_AGENT))
            .is_some(),
        "the budget was spent by dialogs the switch refuses"
    );
}
// ---------------------------------------------------------------------------
// The pinned region's own recording, matched case for case
// ---------------------------------------------------------------------------

/// The pin `fixtures/private-message/receipts.json` was written at, which is the
/// pin this row follows and the one `status.rs` holds its recorded pin against.
const PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The recording's path, the `group_chat::tests` pattern: the fixtures sit at the
/// repository root and this crate is two levels below them.
fn fixture(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(path)
}

fn uuid(text: &str) -> Uuid {
    text.parse()
        .unwrap_or_else(|error| panic!("{text} is a guid: {error}"))
}

/// A field the recording carries as hex.
fn bytes(hex: &str) -> Vec<u8> {
    assert!(
        hex.len().is_multiple_of(2),
        "the recording's {hex} is not a byte string"
    );
    (0..hex.len() / 2)
        .map(|index| {
            u8::from_str_radix(&hex[index * 2..index * 2 + 2], 16)
                .unwrap_or_else(|error| panic!("{hex} is hex: {error}"))
        })
        .collect()
}

/// The whole document. Only the fields this row matches are named; the rest —
/// the notes, the rig's description, the digests — are the oracle's and are not
/// read here.
#[derive(serde::Deserialize)]
struct Receipts {
    pin: String,
    viewer_name_override_present: bool,
    packet_shape: PacketShape,
    cases: Vec<Case>,
}

#[derive(serde::Deserialize)]
struct PacketShape {
    id: u16,
    need_validate_ids: bool,
}

#[derive(serde::Deserialize)]
struct Case {
    name: String,
    delivered_to: String,
    input: Input,
    seated: Seated,
    handler_message: Handler,
    timestamp_injected: u32,
    recipient_packet: Option<Recorded>,
    sender_reply: Option<Recorded>,
}

#[derive(serde::Deserialize)]
struct Input {
    agent_id: String,
    from_group: bool,
    to_agent_id: String,
    parent_estate_id: u32,
    region_id: String,
    position: Vec3,
    offline: u8,
    dialog: u8,
    id: String,
    from_agent_name: String,
    message: String,
    binary_bucket: String,
}

#[derive(serde::Deserialize)]
struct Seated {
    recipient: String,
    recipient_agent: String,
    recipient_is_sender: bool,
}

/// The `GridInstantMessage` the pin's own handler built (9126-9149), which is
/// the shape Ferroan's circuit hands this module.
#[derive(serde::Deserialize)]
struct Handler {
    agent_id: String,
    to_agent_id: String,
    dialog: u8,
    from_group: bool,
    message: String,
    im_session_id: String,
    offline: u8,
    position: Vec3,
    from_agent_name: String,
    binary_bucket: String,
}

#[derive(serde::Deserialize)]
struct Recorded {
    fields: Fields,
}

/// The fourteen fields a recorded datagram decodes to. `timestamp` is `None`
/// where the pin stamped a wall clock and the rig could not inject one.
#[derive(serde::Deserialize)]
struct Fields {
    agent_id: String,
    session_id: String,
    from_group: bool,
    to_agent_id: String,
    parent_estate_id: u32,
    region_id: String,
    position: Vec3,
    offline: u8,
    dialog: u8,
    id: String,
    timestamp: Option<u32>,
    from_agent_name: String,
    message: String,
    binary_bucket: String,
}

#[derive(serde::Deserialize)]
struct Vec3 {
    x: f32,
    y: f32,
    z: f32,
}

/// Every case the pinned region recorded, replayed on Ferroan and matched field
/// for field. This is the row's closing evidence: the packet the recipient of
/// the pinned C# gets, out of `tools/private-message-oracle`, against what
/// Ferroan puts on the same viewer's feed.
///
/// Each case runs on its own frame, so a dialog the switch dropped, an arm that
/// delivered to the wrong presence or a field read from somewhere other than
/// where the pin reads it fails on its own row and not on a count. The document
/// is asserted to be at this pin and to carry cases at all before any of them
/// run, because an empty recording would pass every assertion below.
///
/// Two things are deliberately not matched. `timestamp` is the wall clock on
/// both sides — the rig injects one so the pin's stamp is reproducible, Ferroan
/// stamps its own — so it is matched against the rig's injection and never
/// against this row's. The datagram's own bytes are not matched either: the
/// rig's `LLUDPServer` assigns the header's sequence number and `ferroan-client`
/// stamps its own, so the match is on the decoded packet the two sides agree
/// about, which is also what a viewer reads.
#[tokio::test]
async fn every_case_the_pinned_region_recorded_is_what_ferroan_delivers() {
    let text = std::fs::read_to_string(fixture("private-message/receipts.json"))
        .expect("the private-message recording reads");
    let receipts: Receipts =
        serde_json::from_str(&text).expect("the private-message recording parses");

    assert_eq!(
        receipts.pin, PIN,
        "the recording was written at another pin"
    );
    assert!(
        !receipts.viewer_name_override_present,
        "134-140 is live again, so the pin no longer sends a sender's claimed name"
    );
    assert_eq!(
        receipts.packet_shape.id, 254,
        "the recording's packet is not the one Ferroan sends"
    );
    assert_eq!(
        ferroan_protocol::MsgId::Low(receipts.packet_shape.id),
        ImprovedInstantMessage::ID,
        "the id the recording names is not the template's"
    );
    assert!(
        receipts.packet_shape.need_validate_ids,
        "the template's NeedValidateIDs is not what `valid_packet_ids` reads"
    );
    assert!(
        ferroan_protocol::id_check(ImprovedInstantMessage::ID).is_some(),
        "Ferroan does not apply the agent and session gate the template asks for"
    );
    assert!(
        !receipts.cases.is_empty(),
        "an empty recording would pass every assertion above"
    );

    for case in &receipts.cases {
        // The rig injects one timestamp so the pin's stamp is reproducible and
        // records `null` where the packet carries a clock reading instead.
        // Neither value is this row's, so the field is matched against the rig.
        for recorded in [case.recipient_packet.as_ref(), case.sender_reply.as_ref()]
            .into_iter()
            .flatten()
        {
            if let Some(stamped) = recorded.fields.timestamp {
                assert_eq!(
                    stamped, case.timestamp_injected,
                    "{}: the recording's timestamp is the rig's injection",
                    case.name
                );
            }
        }
        replay(case).await;
    }
}

/// One recorded case: seat what the rig seated, run the module over the packet
/// Ferroan's circuit would build from the recording's input, and match what the
/// case says arrived.
async fn replay(case: &Case) {
    let name = &case.name;
    let frame = frame();
    // `GridInstantMessage.cs` 97 reads the estate's parent off the scene, and
    // the rig's scene carries the recording's number while a stock frame carries
    // the default of 1. The frame is given the same value, so what is matched is
    // the carry and not a default that would be there either way.
    let mut model = RegionInfoModel::default();
    model.estate.parent_estate_id = case.input.parent_estate_id;
    frame
        .set_region_info_model(model)
        .expect("the open frame takes the estate model")
        .wait()
        .await
        .expect("the frame installed the estate model");

    let sender_id = uuid(&case.input.agent_id);
    let sender = attached_id(&frame, sender_id).await;
    let recipient_id = uuid(&case.seated.recipient_agent);
    let recipient = if case.seated.recipient_is_sender {
        // `to-oneself`: the sender is its own recipient and is already seated, so
        // the two feeds below are one feed and the sender-silence assertion does
        // not apply to it.
        Some(Arc::clone(&sender))
    } else {
        match case.seated.recipient.as_str() {
            "absent" => None,
            "root" | "child" => Some(attached_id(&frame, recipient_id).await),
            other => panic!("{name} seats its recipient as {other}"),
        }
    };
    if case.seated.recipient == "child" {
        frame
            .make_child(recipient_id)
            .expect("the open frame takes the child")
            .wait()
            .await
            .expect("the frame answered the child");
    }

    let packet = PrivateMessagePacket {
        dialog: case.input.dialog,
        from_agent: sender_id,
        to_agent: uuid(&case.input.to_agent_id),
        session: uuid(&case.input.id),
        from_agent_name: case.input.from_agent_name.clone(),
        from_group: case.input.from_group,
        message: case.input.message.clone(),
        // 9143 reads `MessageBlock.Offline != 0`, and the recording carries the
        // viewer's raw byte: 2 in `offline-byte-set`, which no path in the pin's
        // own offline storage writes.
        offline: u8::from(case.input.offline != 0),
        position: [
            case.input.position.x,
            case.input.position.y,
            case.input.position.z,
        ],
        bucket: bytes(&case.input.binary_bucket),
    };

    // The packet Ferroan's circuit hands this module is the `GridInstantMessage`
    // the pin's handler built, field for field. The circuit's own decode is
    // witnessed by `crates/ferroan-client/src/circuit_tests.rs` over a real
    // packet; what is matched here is the shape it has to arrive in.
    let handler = &case.handler_message;
    assert_eq!(packet.dialog, handler.dialog, "{name}: 9139");
    assert_eq!(packet.from_agent, uuid(&handler.agent_id), "{name}: 9136");
    assert_eq!(packet.to_agent, uuid(&handler.to_agent_id), "{name}: 9138");
    assert_eq!(packet.session, uuid(&handler.im_session_id), "{name}: 9142");
    assert_eq!(packet.from_group, handler.from_group, "{name}: 9140");
    assert_eq!(packet.message, handler.message, "{name}: 9133");
    assert_eq!(
        packet.offline, handler.offline,
        "{name}: 9143 reads `Offline != 0`, so the raw byte {} arrives as {}",
        case.input.offline, handler.offline
    );
    assert_eq!(
        packet.position,
        [handler.position.x, handler.position.y, handler.position.z],
        "{name}: 9144"
    );
    assert_eq!(
        packet.from_agent_name, handler.from_agent_name,
        "{name}: 9132 sends the claimed name, 134-140 being commented out"
    );
    assert_eq!(packet.bucket, bytes(&handler.binary_bucket), "{name}: 9145");

    let module = PrivateMessage::new(Arc::clone(&frame), uuid(&case.input.region_id));
    if !is_private_dialog(case.input.dialog) {
        assert!(
            module.accept(packet).is_none(),
            "{name}: 154-155's default returns, so no place is taken"
        );
    } else {
        let expected = if uuid(&case.input.to_agent_id).is_nil() {
            Outcome::NoRecipient
        } else if case.seated.recipient == "absent" {
            Outcome::NotHere {
                answered: is_answered_dialog(case.input.dialog),
            }
        } else {
            Outcome::Delivered {
                child: case.seated.recipient == "child",
            }
        };
        let accepted = module
            .accept(packet)
            .unwrap_or_else(|| panic!("{name} is one of the five and takes a place"));
        assert_eq!(accepted.deliver().await, expected, "{name}");
    }

    match case.delivered_to.as_str() {
        "recipient" => {
            let feed = recipient
                .as_ref()
                .unwrap_or_else(|| panic!("{name} delivers to a viewer the rig seated"));
            let heard = heard(feed, 1).await;
            assert_eq!(
                heard.len(),
                1,
                "{name}: {} packet(s) on the recipient's feed",
                heard.len()
            );
            let recorded = case
                .recipient_packet
                .as_ref()
                .unwrap_or_else(|| panic!("{name} delivers but records no packet"));
            match_fields(name, recorded, &heard[0]);
            if !case.seated.recipient_is_sender {
                assert!(
                    instant_messages(&sender).is_empty(),
                    "{name}: 168-169 returns on a success, so the sender is owed nothing"
                );
            }
        }
        "sender" => {
            let heard = heard(&sender, 1).await;
            assert_eq!(
                heard.len(),
                1,
                "{name}: {} packet(s) on the sender's feed",
                heard.len()
            );
            let recorded = case
                .sender_reply
                .as_ref()
                .unwrap_or_else(|| panic!("{name} is answered but records no reply"));
            match_fields(name, recorded, &heard[0]);
        }
        "none" => {
            let window = Duration::from_millis(300);
            assert!(
                heard_within(&sender, 1, window).await.is_empty(),
                "{name}: the sender was answered"
            );
            if let Some(feed) = recipient.as_ref() {
                assert!(
                    heard_within(feed, 1, window).await.is_empty(),
                    "{name}: a viewer who was not addressed heard one"
                );
            }
        }
        other => panic!("{name} says it went to {other}"),
    }
}

/// The decoded packet against what the recording carries, plus the unused
/// estate block's zeros. `timestamp` is not matched here: both sides stamp a wall
/// clock, and the test matches the rig's injection against the pin's.
fn match_fields(name: &str, want: &Recorded, got: &ImprovedInstantMessage) {
    let want = &want.fields;
    let block = &got.message_block;
    assert_eq!(
        got.agent_data.agent_id,
        uuid(&want.agent_id),
        "{name}: AgentData.AgentID, the circuit's own and not a field a sender \
         could put in the block"
    );
    assert_eq!(
        got.agent_data.session_id,
        uuid(&want.session_id),
        "{name}: 1183 writes the agent block's session id as zero whatever the \
         session was"
    );
    assert_eq!(block.from_group, want.from_group, "{name}: 1188");
    assert_eq!(block.to_agent_id, uuid(&want.to_agent_id), "{name}: 1189");
    assert_eq!(
        block.parent_estate_id, want.parent_estate_id,
        "{name}: GridInstantMessage.cs 97, and 0 on the reply because 181 passes \
         no scene"
    );
    assert_eq!(
        block.region_id,
        uuid(&want.region_id),
        "{name}: GridInstantMessage.cs 98, and the nil guid on the reply"
    );
    assert_eq!(
        block.position.to_array(),
        [want.position.x, want.position.y, want.position.z],
        "{name}: 1192, the message's position and not the recipient's"
    );
    assert_eq!(
        block.offline, want.offline,
        "{name}: 1193, cleared to 0 at 158-159 for every packet a client sends"
    );
    assert_eq!(block.dialog, want.dialog, "{name}: 1194");
    assert_eq!(
        block.id,
        uuid(&want.id),
        "{name}: 1196-1200, the session the viewer named or the sender xored \
         with the recipient when it was nil"
    );
    assert_eq!(
        ferroan_protocol::field_to_string(&block.from_agent_name),
        want.from_agent_name,
        "{name}: 1206's cut, terminator included"
    );
    assert_eq!(
        ferroan_protocol::field_to_string(&block.message),
        want.message,
        "{name}: 1211's cut, terminator included"
    );
    assert_eq!(
        block.binary_bucket,
        bytes(&want.binary_bucket),
        "{name}: the bucket reaches the recipient whole"
    );
    assert_eq!(
        got.estate_block.estate_id, 0,
        "{name}: 1248-1251 writes the unused EstateBlock as four zero bytes"
    );
}
