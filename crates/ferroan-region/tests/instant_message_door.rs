// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Q847 (row P4.F3.5a): the running region, a real script and a real viewer.
//!
//! Q369 (P4.F3.5) proved the `llInstantMessage` body against the pin's own
//! recording on the frame's request channel (`frame/tests/instant_message_replay.rs`)
//! and installed nothing, so every call in a shipped region returned at the nil
//! door (`docs/found/Q838.md`). This test is the proof this row asks for, and
//! it is deliberately not that test moved: it starts a region the way the
//! region start does, installs the door through the same entry
//! [`ScriptInstantMessage::install`] `startup.rs` calls, starts a real Phlox
//! script on a stored part, and reads the packet off the recipient's own viewer
//! feed. Nothing here calls the door, the frame's handler or
//! `viewer_message` directly — the message the recipient gets arrived because a
//! script said it.
//!
//! Every field the pin's body sets is compared (`LSLSystemAPI.cs` 1688-1708 at
//! Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`), against values the rig
//! makes distinct on purpose: the prim's owner is not the recipient, the prim's
//! name is not the message, the region id is not the estate's parent, and the
//! position is not the origin. A handler that read the creator instead of the
//! owner, the item instead of the prim, a constant instead of the loaded region
//! settings, or the frame's own placeholder reads a different value here. The
//! one field no two runs share, the timestamp, is bounded against the wall clock
//! the test read before the start rather than compared to a constant, because
//! `set_wallclock_override` is the frame's own test hook and not part of its
//! public API.
//!
//! The second recipient holds no presence, which is the pin's second and third
//! arm's input — the hypergrid send and the offline store, neither installed
//! (`docs/found/Q847.md`). That call is made *first*, so the delivery thread's
//! FIFO order means the recipient's packet is proof it was already counted:
//! nothing arrives for it and `undelivered` reads one.
//!
//! The sink's two answers a running region cannot reach — a full queue and a
//! closed route — are the two unit tests beside
//! `crate::instant_message_door`.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::AtomicU32;
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ferroan_region::instant_message_door::ScriptInstantMessage;
use ferroan_scene::terse::ViewerFeed;
use ferroan_scene::{
    AvatarLook, AvatarPacket, DeleteRights, EngineLayout, INV_TYPE_LSL, InventoryItem, ObjectGroup,
    ObjectPart, Presence, RegionNote, RegionScriptItem, RegionScriptOutcome, RegionSink,
    TerrainFrame, ViewerLink, blank_part,
};
use uuid::Uuid;

/// The recipient who is here: attached and logged in below.
const RECIPIENT: Uuid = Uuid::from_u128(0x847_0001);
/// The recipient who is not, the one whose message is counted and dropped.
const ABSENT: Uuid = Uuid::from_u128(0x847_0002);
/// The prim's owner, which the pin sends as `fromAgentID` (1690).
const OWNER: u128 = 0x847_0003;
/// The stored prim the script runs on. Its UUID is the pin's `imSessionID`
/// (1692) and reaches the packet's `id`, which is why it is not nil: the XOR
/// branch at `LLClientView.cs` 1196-1200 is unreachable from a script caller.
const PRIM: u128 = 0x847_0010;
/// The prim's one running LSL item, the script's own.
const ITEM: u128 = 0x847_0011;
/// The region the frame was told it is (`set_im_region`), which is the packet's
/// `region_id` and not the estate's.
const REGION: Uuid = Uuid::from_u128(0x847_0020);
/// The region name the bucket's text is built from, read off the frame's region
/// settings and not a constant in the handler.
const SIM_NAME: &str = "Q847 Region";
/// The estate's parent id, read off the same settings.
const ESTATE: u32 = 7;
/// The prim's position, which is both the packet's `position` and the last
/// three numbers of the bucket's text.
const POSITION: [f32; 3] = [96.0, 96.0, 20.0];
/// The prim's name, which the pin sends as `fromAgentName` (1694) — the viewer
/// shows the object's profile from it.
const PRIM_NAME: &str = "Q847 Sender";
/// The script's text. The pin cuts it at 1023 bytes (`CapInstantMessage`, 1695,
/// over `MaxInstantMessageBytes` at 1713) and terminates it with a NUL on the
/// wire (`Util.osUTF8Getbytes`, `LLClientView.cs` 1211); both cuts are Q369's
/// and are not what this test is for.
const TEXT: &str = "hello from the script";

/// The script the region starts: the absent recipient first, the present one
/// second, so the delivery thread's order makes the second arrival proof the
/// first was already counted. Each call puts the pin's 2000 ms on the clock
/// before it sends (1680), which is why the wait below is measured in seconds.
///
/// The two keys are the constants above rather than literals of their own, so
/// the key the script passes and the key the packet is compared against are one
/// value and cannot drift apart.
fn source() -> String {
    format!(
        "default {{\n    state_entry() {{\n        \
         llInstantMessage(\"{ABSENT}\", \"nobody here\");\n        \
         llInstantMessage(\"{RECIPIENT}\", \"{TEXT}\");\n    }}\n}}\n"
    )
}

/// The stored part the region rezzes into: a blank prim carrying the sender's
/// name, the owner and the position above, and one running LSL item.
fn sender_part() -> ObjectPart {
    let mut part = blank_part();
    part.uuid = Uuid::from_u128(PRIM);
    part.owner_id = Uuid::from_u128(OWNER);
    part.name = PRIM_NAME.to_owned();
    part.group_position = POSITION;
    part.items.push(InventoryItem {
        item_id: Uuid::from_u128(ITEM),
        parent_part_id: Uuid::nil(),
        asset_id: Uuid::nil(),
        parent_id: Uuid::nil(),
        inv_type: INV_TYPE_LSL,
        asset_type: 7,
        name: "script".to_owned(),
        description: String::new(),
        creation_date: 0,
        creator_id: Uuid::nil().to_string(),
        xml_creator_data: None,
        owner_id: Uuid::nil(),
        last_owner_id: Uuid::nil(),
        group_id: Uuid::nil(),
        next_permissions: 0,
        current_permissions: 0,
        base_permissions: 0,
        everyone_permissions: 0,
        group_permissions: 0,
        flags: 0,
        experience_id: Uuid::nil(),
        running: true,
        perms_granter: Uuid::nil(),
        perms_mask: 0,
        owner_changed: false,
    });
    part
}

/// A running region holding the stored prim and the region settings the
/// handler reads: the name the bucket is built from and the estate's parent,
/// and the region id the packet carries.
async fn region() -> Arc<TerrainFrame> {
    let frame = Arc::new(
        TerrainFrame::with_objects(
            None,
            Arc::new(vec![ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![sender_part()],
            }]),
            None,
        )
        .unwrap(),
    );
    frame
        .set_region_info_model(ferroan_scene::RegionInfoModel {
            sim_name: SIM_NAME.to_owned(),
            estate: ferroan_scene::EstateInfo {
                parent_estate_id: ESTATE,
                ..Default::default()
            },
            ..Default::default()
        })
        .unwrap()
        .wait()
        .await
        .unwrap();
    frame.set_im_region(REGION).unwrap().wait().await.unwrap();
    frame
}

/// Attach `agent` to `feed` and log them in, the way a viewer's login leaves
/// them: a presence the frame's `seated` answers for and an open circuit whose
/// feed the test reads.
async fn seat(frame: &Arc<TerrainFrame>, agent: Uuid, feed: &Arc<ViewerFeed>) {
    frame
        .attach(
            agent,
            ViewerLink {
                feed: Arc::clone(feed),
                seeds_sent: Arc::new(AtomicBool::new(false)),
                circuit_open: Arc::new(AtomicBool::new(true)),
                look: Arc::new(AvatarLook {
                    outfit: Default::default(),
                    first_name: "Rita".into(),
                    last_name: "Receiver".into(),
                    title: String::new(),
                    visual_params: vec![1],
                    texture: vec![2],
                    height: 1.8,
                    hover: 0.0,
                }),
                teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
                rights: DeleteRights::default(),
                god: ferroan_scene::GodController::default(),
            },
        )
        .unwrap()
        .wait()
        .await
        .unwrap();
    frame
        .post_login(
            agent,
            Presence {
                position: POSITION,
                rotation: [0.0, 0.0, 0.0, 1.0],
                velocity: [0.0, 0.0, 0.0],
                control_flags: 0,
                draw_distance: 255.0,
            },
            Uuid::nil(),
        )
        .unwrap()
        .wait()
        .await
        .unwrap();
}

/// The first instant-message packet off `feed` before `deadline`, or `None`.
///
/// Every other packet the frame sent is taken and dropped: the arrival seeds
/// the feed too, and this test reads one packet off it.
async fn wait_for_message(
    feed: &ViewerFeed,
    deadline: Instant,
) -> Option<ferroan_protocol::msgs::ImprovedInstantMessage> {
    while Instant::now() < deadline {
        for packet in feed.take_avatar_packets(64) {
            if let AvatarPacket::InstantMessage(message) = packet {
                return Some(*message);
            }
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    None
}

/// A region whose script messages a viewer who is here, and a viewer who is
/// not: the packet the first gets, field by field, and the count the second
/// leaves.
#[tokio::test]
async fn the_running_region_delivers_a_scripts_message() {
    let before = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();

    let frame = region().await;
    let feed = frame.new_feed();
    seat(&frame, RECIPIENT, &feed).await;

    // The same entry the region start runs, before the script is started: a
    // script that calls on its first drive finds the door already on the frame.
    let mut route = ScriptInstantMessage::install(&frame, None)
        .await
        .expect("the door installs on a running region");
    assert!(route.is_open());
    assert_eq!(route.undelivered(), 0);

    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let started = frame
        .start_region_script(
            RegionScriptItem {
                item_id: Uuid::from_u128(ITEM),
                part_id: Uuid::from_u128(PRIM),
                asset_id: Uuid::nil(),
            },
            source().as_bytes(),
            true,
            sink,
            EngineLayout::new("InWorldz.Phlox"),
        )
        .unwrap()
        .wait()
        .await
        .unwrap();
    assert!(
        matches!(started, RegionScriptOutcome::Started { .. }),
        "the script did not start: {started:?}"
    );

    // Two 2000 ms sleeps ahead of the second send, then the queue's hop and the
    // frame's own post. The deadline is generous because the machine this runs
    // on carries twelve other lanes.
    let Some(message) = wait_for_message(&feed, Instant::now() + Duration::from_secs(30)).await
    else {
        panic!("the recipient never got the script's message");
    };

    // `LLClientView.cs` 1167-1256: the agent block is the sender and a zero
    // session (1183), and everything below it is the body `llInstantMessage`
    // built at 1688-1708.
    let (agent, block) = (&message.agent_data, &message.message_block);
    assert_eq!(
        agent.agent_id,
        Uuid::from_u128(OWNER),
        "the prim's owner, not its creator"
    );
    assert_eq!(agent.session_id, Uuid::nil(), "1183 writes UUID.Zero here");
    assert_eq!(block.to_agent_id, RECIPIENT);
    assert_eq!(
        block.dialog, 19,
        "InstantMessageDialog.MessageFromObject (1696)"
    );
    assert!(!block.from_group, "1697 hardcodes false");
    assert_eq!(block.offline, 1, "1702");
    assert_eq!(block.id, Uuid::from_u128(PRIM), "1692, the prim's own UUID");
    assert_eq!(block.parent_estate_id, ESTATE);
    assert_eq!(block.region_id, REGION);
    assert_eq!(block.position.to_array(), POSITION);
    assert_eq!(
        block.from_agent_name,
        format!("{PRIM_NAME}\0").into_bytes(),
        "the name at LSLSystemAPI.cs 1694 and its NUL at LLClientView.cs 1206"
    );
    assert_eq!(
        block.message,
        format!("{TEXT}\0").into_bytes(),
        "the text at LSLSystemAPI.cs 1695 and its NUL at LLClientView.cs 1211"
    );
    assert_eq!(
        block.binary_bucket,
        format!(
            "{SIM_NAME}/{}/{}/{}\0",
            POSITION[0] as i32, POSITION[1] as i32, POSITION[2] as i32
        )
        .into_bytes(),
        "the pin's bucket text and its NUL (1706-1707): the recording's own bucket \
         is `ImRegion/12/40/23` plus `00` \
         (`fixtures/script-oracle/instant-message.txt` 16)"
    );
    assert_eq!(message.omitted_trailing_blocks, 0);

    // The timestamp is the only field no two runs share and the only one the
    // frame's public API cannot be pinned to (`set_wallclock_override` is the
    // scene's own test hook): bounded against the wall clock read before the
    // start, which witnesses it is the frame's clock and not a constant.
    let after = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    assert!(
        u64::from(block.timestamp) >= before && u64::from(block.timestamp) <= after,
        "the timestamp {} is outside the run's {before}..{after}",
        block.timestamp
    );

    // The absent recipient: the delivery thread took its message before the
    // recipient's, found no presence, and counted it. The pin would have sent
    // it to the grid and then to the offline store (183, 186-205); neither arm
    // is installed, so this count is the readout of what the row leaves open.
    assert_eq!(
        route.undelivered(),
        1,
        "the second call's recipient holds no presence here"
    );

    let mut notes = Vec::new();
    while let Ok(note) = rx.recv_timeout(Duration::from_millis(200)) {
        notes.push(note);
    }
    assert!(
        notes
            .iter()
            .all(|note| !matches!(note, RegionNote::Killed { .. } | RegionNote::Fault(_))),
        "the script died instead of delivering: {notes:?}"
    );

    route.close();
    assert!(!route.is_open(), "close joined the delivery thread");
}

/// A region with the door installed and no recipient seated: the call still
/// answers, the message is counted, and the region is still running. This is
/// the state Q369 shipped in — every call in a shipped region returned at the
/// nil door and no recipient could tell that apart from a message the grid took
/// — and the count is what tells the two apart.
#[tokio::test]
async fn a_message_to_nobody_is_counted_and_the_region_goes_on() {
    let frame = region().await;
    let feed = frame.new_feed();

    let mut route = ScriptInstantMessage::install(&frame, None)
        .await
        .expect("the door installs on a running region");

    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let started = frame
        .start_region_script(
            RegionScriptItem {
                item_id: Uuid::from_u128(ITEM),
                part_id: Uuid::from_u128(PRIM),
                asset_id: Uuid::nil(),
            },
            source().as_bytes(),
            true,
            sink,
            EngineLayout::new("InWorldz.Phlox"),
        )
        .unwrap()
        .wait()
        .await
        .unwrap();
    assert!(
        matches!(started, RegionScriptOutcome::Started { .. }),
        "the script did not start: {started:?}"
    );

    // Both recipients are absent here and the route was installed with no offline
    // module, so the count is two and nothing is on any feed. The wait is the
    // count reaching two, not a sleep: the delivery thread raises it after it has
    // taken both messages.
    let deadline = Instant::now() + Duration::from_secs(30);
    while route.undelivered() < 2 && Instant::now() < deadline {
        for packet in feed.take_avatar_packets(64) {
            if let AvatarPacket::InstantMessage(_) = packet {
                panic!("an instant message reached a region with nobody in it");
            }
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert_eq!(route.undelivered(), 2, "neither recipient holds a presence");

    let mut notes = Vec::new();
    while let Ok(note) = rx.recv_timeout(Duration::from_millis(200)) {
        notes.push(note);
    }
    assert!(
        notes
            .iter()
            .all(|note| !matches!(note, RegionNote::Killed { .. } | RegionNote::Fault(_))),
        "the script died: {notes:?}"
    );

    route.close();
}
