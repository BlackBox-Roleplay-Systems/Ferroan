// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q721's revocation walk driven through a **running frame**, which is the only
//! place its post can be heard.
//!
//! `frame/tests/experience_revoke.rs` holds a hand-built `Scene` and calls
//! [`Scene::update_script_experience_perms`] directly. That rig reads the grant
//! the walk leaves and nothing else: a hand-built scene holds
//! `FrameScriptClock::idle()` and so `script_clock.thread == None`
//! (`scene_state.rs` 1806), and `Scene::post_experience_denied` answers at its
//! `thread.as_ref()` guard without posting — the gap its own doc records and
//! `ferroan-scripting`'s
//! `a_denial_reaches_the_handler_that_asked_with_the_granter_and_the_reason`
//! closes from the other side, by posting a denial by hand and reading the two
//! words back out of a delivered handler. Neither compares a **recorded cause**
//! against a **delivered post**, which is Q721's review FIX 6: the granter, the
//! mask, the recipient and the reason of one revocation, through the frame.
//!
//! Every cause here is raised by the production entry point and read off the
//! sink the region start was handed:
//!
//! - the **block** cause, through [`TerrainFrame::experience_revoke`] — the door
//!   the region's `ExperiencePreferences` PUT awaits (Q721's review FIX 3), and
//!   the pin's 382 call inside `SetExperiencePermissions` at Pin10
//!   `7dbaf74dd6d4c520d31875b7e37a31fade29323a`;
//! - the **parcel-entry** cause, by landing the avatar on one half of the parcel
//!   map and teleporting it to the other. That is what
//!   `EventManagerOnClientMovement` (`LandManagementModule.cs` 536–554, the
//!   raise at 550) does for a moving root, what `note_parcel_crossings`
//!   (`frame.rs` 43029) ports, and what the frame's own tick calls
//!   (`run.rs` 891) — no test call raises it;
//! - the **deferred-list** cause, by replacing the region's estate model through
//!   [`TerrainFrame::set_region_info_model`], the door the region calls when a
//!   write replaces the estate row, and showing that the change raises nothing
//!   and lands at the next entry. The pin has no trigger for it: both lists are
//!   read fresh at 660 inside every call.
//!
//! The expectations are the recording's and not decoded here. [`Case::capture`]
//! reads one case out of `fixtures/experience/revoke.json` by its label, holds
//! the pin and the backend the way `scene_experience_revoke`'s own reader does,
//! and compares the `facts` block against the constants this crate carries; every
//! uuid, mask, reason and list below is a row's own value, and the say a case
//! expects is the row's `events[0]` rendered the way the engine renders it.
//!
//! **Why the frame is built the way it is.** [`TerrainFrame::with_object_settings`]
//! with a heightmap of `None`, which is also what makes the teleport survive to
//! be seen: every door but `with_region_ini` resolves the pose owner with
//! `region_ini: false` (`scene_open.rs` 397), so D38's stand-in owns the pose and
//! `step_avatars` integrates the presence's own position (`frame.rs`
//! 43086-43099). A frame on Jolt characters would keep the actor where `arrive`
//! put it and write it back over the teleport on the next drain, and the
//! crossing would never be raised. The avatar's z falls from 25 toward the flat
//! default height over those frames, which cannot change x and raises nothing
//! while the parcel is unchanged — `note_parcel_crossings` writes `last_move` and
//! computes a step only where the parcel id changed.
//!
//! **What these cases witness, and what they do not.** The item's two stored
//! permission words after the drive are read back out of the running frame's own
//! store by `stored_words` and compared with the recording's `cleared` row, which
//! is Q721's review FIX 4 and which the delivered post could not stand in for: 705
//! reads the mask **before** 707-708's clear, so the mask the post carries is the
//! word the item came in with and stays right whatever the clear left behind. The
//! granter is witnessed twice over — by the key the delivered handler is handed,
//! which is 710-716's `agent.ToString()` and 675's own `perms_granter`, one value
//! under two names, and by the store's word beside it. Two things are still not
//! witnessed here: the stored `ExperienceID` after the clear, which
//! `StoredScene::part_item_grant` does not return, and `llGetPermissions`'s
//! answer, which is the session's own request record and not the stored word
//! (`ferroan-scripting`'s `permissions.rs` 900-985) and belongs to that crate's
//! case.
//!
//! [docs/found/Q721.md](../../../../../docs/found/Q721.md) records the split
//! between this file, its sibling and the engine's own case.

use super::*;
use crate::parcels::access::EXPERIENCE_ALLOW;
use crate::parcels::{LandAccess, ParcelMap};
use crate::region_info::{EstateInfo, RegionInfoModel};
use crate::{EXPERIENCE_GRANT_MASK, XP_ERROR_NOT_PERMITTED, XP_ERROR_NOT_PERMITTED_LAND};
use ferroan_scripting::{RanEvent, RegionNote};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use uuid::Uuid;

/// The pin the recording was generated at (REFERENCES.md, Pin10), held the way
/// `terrain_brush.rs` and `scene_experience_revoke` hold their own: a fixture
/// from another revision fails here first, and `cargo xtask experience
/// revoke-verify` rebuilds the document byte for byte at the same pin.
const FIXTURE_REVISION: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The six recorded labels this file drives, named by the row and not by an
/// index, so a regenerated document that reordered its cases still reads.
const LABEL_BLOCK: &str = "a block ends the grant at the grant mask";
const LABEL_PARCEL: &str =
    "an entry into a parcel that does not allow the experience ends the grant";
const LABEL_REPEAT: &str = "a second entry over the cleared grant posts nothing";
const LABEL_LISTS: &str =
    "a change to the estate's lists raises nothing and lands at the next entry";
const LABEL_ORDINARY: &str = "an ordinary grant stands on the parcel path";
const LABEL_BLOCK_ORDINARY: &str = "a block ends a grant the engine recorded at another mask";

/// The west half of [`ParcelMap::test_east_west`]'s map: below x = 128, local id
/// 1. The avatar arrives here and the parcel it is stamped with is this half's.
const WEST_HALF: [f32; 3] = [64.0, 128.0, 25.0];
/// The east half, local id 2. Crossing to it is what changes the parcel id and
/// so what raises the cause.
const EAST_HALF: [f32; 3] = [192.0, 128.0, 25.0];
/// The look both the arrival and the teleport turn to.
const FACE: [f32; 3] = [1.0, 0.0, 0.0];

/// The script's own entry line, which every case's say stream carries ahead of
/// the denial and which the denials are read against by exclusion.
const ARMED: &[u8] = b"armed";

/// The one script every case runs. It declares the denial handler and nothing
/// else besides `state_entry`, so the engine's event index 38
/// (`EXPERIENCE_PERMISSIONS_DENIED_EVENT`) is the only bit its session's handler
/// mask sets and the admission gate at `thread.rs` 11681 can only be satisfied
/// by a post addressed to it.
///
/// There is no `llSleep` and no `timer`, unlike the engine's own case: a sleeping
/// session parks until the host moves the clock, and here the frame's tick and
/// the thread's own passes are the host. The arrival the region start posts is
/// dropped for this script exactly as
/// `a_denial_for_a_script_that_never_asked_is_dropped_before_it_queues` records —
/// the state declares no `changed` handler, so 1811-1813 drops it ahead of the
/// depth cap at 1828 and it spends none of the queue's 64 slots.
const SOURCE: &[u8] = b"default {\
    state_entry() { llSay(0, \"armed\"); }\
    experience_permissions_denied(key agent_id, integer reason) {\
        llSay(0, (string)agent_id + \" \" + (string)reason);\
    }\
}";

/// How long a delivered post may take. The walk runs on the frame thread inside
/// the tick that raised it, the post is queued on the script thread's command
/// channel there, and the thread's own pass runs the handler; the frame's tick
/// is tens of milliseconds and the engine's case allows itself thirty seconds for
/// a parked session, so this is ample and still bounded.
const DELIVERY_WAIT: Duration = Duration::from_secs(20);

/// How long the sink must stay silent for a cause the recorded row says raises
/// nothing. `changed_flags.rs` allows five seconds for a settle of the same kind;
/// a denial is queued in the same frame as the walk that raised it and not behind
/// a sleep, so this is past it.
const QUIET_WINDOW: Duration = Duration::from_millis(1_500);

/// The frames a cause is pumped over before the sink is read for silence.
const QUIET_FRAMES: u64 = 4;

/// The frames the viewer's initial data needs before `note_parcel_crossings`
/// stops skipping the presence. `terse.rs` 297-310 runs `need` 2→3→4→5→6 and
/// answers `Send` at six, so four would do; eight is what the sibling rigs allow
/// themselves and costs nothing.
const INITIAL_FRAMES: u64 = 8;

// ---- The recording ----

fn key(value: &serde_json::Value) -> Uuid {
    Uuid::parse_str(value.as_str().expect("the row carries a uuid as a string"))
        .unwrap_or_else(|error| panic!("the row's uuid does not parse: {error}"))
}

fn uuid_list(value: &serde_json::Value) -> Vec<Uuid> {
    value
        .as_array()
        .expect("the row carries a list")
        .iter()
        .map(key)
        .collect()
}

/// The estate's three lists and the parcel's access rows as one row's `lists`
/// block carries them.
#[derive(Clone)]
struct Lists {
    estate_allowed: Vec<Uuid>,
    estate_key: Vec<Uuid>,
    estate_blocked: Vec<Uuid>,
    parcel_access: Vec<LandAccess>,
}

impl Lists {
    fn read(value: &serde_json::Value) -> Self {
        Self {
            estate_allowed: uuid_list(&value["estate_allowed"]),
            estate_key: uuid_list(&value["estate_key"]),
            estate_blocked: uuid_list(&value["estate_blocked"]),
            parcel_access: value["parcel_access"]
                .as_array()
                .expect("the row carries the parcel's access rows")
                .iter()
                .map(|row| LandAccess {
                    agent: key(&row["agent"]),
                    flags: u32::try_from(row["flags"].as_u64().expect("the row's flags"))
                        .expect("the access row's flags fit a u32"),
                    expires: i32::try_from(row["expires"].as_i64().expect("the row's expiry"))
                        .expect("the access row's expiry fits an i32"),
                })
                .collect(),
        }
    }

    /// The estate half, as [`TerrainFrame::set_region_info_model`] takes it. The
    /// pin reads 660's union out of `EstateSettings`' three lists and nothing
    /// else here: the walk does not read the estate's blocked list, which is
    /// 660's own shape and `scene_experience_revoke`'s doc records it.
    fn estate(&self) -> EstateInfo {
        EstateInfo {
            allowed_experiences: self.estate_allowed.clone(),
            key_experiences: self.estate_key.clone(),
            blocked_experiences: self.estate_blocked.clone(),
            ..Default::default()
        }
    }
}

/// `revoked[0]`: the grant the walk ended, as the pin's 701-708 recorded it.
struct Revoked {
    part: Uuid,
    item: Uuid,
    granter: Uuid,
    experience: Uuid,
    revoked_mask: i32,
    reason: i32,
}

/// `cleared[0]`: the item's five words after the drive.
struct Cleared {
    group: Uuid,
    item: Uuid,
    granter: Uuid,
    mask: i32,
    experience: Uuid,
}

/// `events[0]`: the one post the recorded drive delivered.
struct Event {
    module: i64,
    item: Uuid,
    name: String,
    agent: Uuid,
    reason: i32,
}

/// `quiet`: the row's record of a drive that raised nothing.
struct Quiet {
    events: usize,
    revoked: usize,
    detach: usize,
    land_requests: i64,
    cleared: Vec<Cleared>,
}

/// What one recorded row says a drive made of the region.
struct Row {
    revoked: Option<Revoked>,
    cleared: Vec<Cleared>,
    event: Option<Event>,
    drives: usize,
    quiet: Option<Quiet>,
}

fn read_cleared(value: &serde_json::Value) -> Cleared {
    Cleared {
        group: key(&value["group"]),
        item: key(&value["item"]),
        granter: key(&value["granter"]),
        mask: i32::try_from(value["mask"].as_i64().expect("the row carries a mask"))
            .expect("the recorded mask fits an i32"),
        experience: key(&value["experience"]),
    }
}

/// One recorded row's single entry in a list, or `None` when the list is empty.
/// A row carrying two is a panic and not a first-of-many: this rig holds one item
/// and drives one cause, and a document that grew a second would be a document
/// this file does not read.
fn one_row(case: &serde_json::Value, field: &str, what: &str) -> Option<serde_json::Value> {
    let rows = case[field].as_array().expect("the row carries the list");
    match rows.len() {
        0 => None,
        1 => Some(rows[0].clone()),
        other => panic!("the recorded {what} carries {other} rows; this rig drives one"),
    }
}

/// One recorded case, read whole: the rig's inputs and the outcomes it owes.
struct Case {
    agent: Uuid,
    /// `groups[0].owner`, which is the part's `owner_id` and the parcel map's
    /// owner — the fixture's owner is the avatar itself in every case here.
    owner: Uuid,
    part: Uuid,
    item: Uuid,
    experience: Uuid,
    granter: Uuid,
    mask: i32,
    /// `cache_after`: the permission cache as it stands when the drive runs, so
    /// the block row's `false` and the parcel row's `true` are both the
    /// recording's and not a choice made here.
    cache: Vec<(Uuid, Vec<Uuid>)>,
    lists: Lists,
    lists_after: Option<Lists>,
    row: Row,
}

impl Case {
    fn read(case: &serde_json::Value) -> Case {
        let groups = case["groups"].as_array().expect("the row carries a group");
        let items = case["items"].as_array().expect("the row carries an item");
        assert_eq!(
            groups.len(),
            1,
            "the rig holds one stored part and this row's group is it"
        );
        assert_eq!(
            items.len(),
            1,
            "the rig holds one script item and this row's item is it"
        );
        let group = &groups[0];
        let item = &items[0];
        assert_eq!(
            group["group"], item["group"],
            "the item sits in the group the row names"
        );
        assert_eq!(
            item["attachment"].as_bool(),
            Some(false),
            "the detach rows are the DISCUSS split and not this file's"
        );
        let quiet = case["quiet"].as_object().map(|_| Quiet {
            events: case["quiet"]["events"]
                .as_array()
                .expect("quiet events")
                .len(),
            revoked: case["quiet"]["revoked"]
                .as_array()
                .expect("quiet revoked")
                .len(),
            detach: case["quiet"]["detach"]
                .as_array()
                .expect("quiet detach")
                .len(),
            land_requests: case["quiet"]["land_requests"]
                .as_i64()
                .expect("quiet land requests"),
            cleared: case["quiet"]["cleared"]
                .as_array()
                .expect("quiet cleared")
                .iter()
                .map(read_cleared)
                .collect(),
        });
        Case {
            agent: key(&case["agent"]),
            owner: key(&group["owner"]),
            part: key(&group["group"]),
            item: key(&item["item"]),
            experience: key(&item["experience"]),
            granter: key(&item["granter"]),
            mask: i32::try_from(item["mask"].as_i64().expect("the row carries a mask"))
                .expect("the recorded mask fits an i32"),
            cache: case["cache_after"]
                .as_object()
                .expect("the row carries the cache after the drive")
                .iter()
                .map(|(agent, permissions)| {
                    let allowed = permissions
                        .as_object()
                        .expect("the cache's entry maps an experience to a bool")
                        .iter()
                        .filter(|(_, allowed)| allowed.as_bool() == Some(true))
                        .map(|(experience, _)| {
                            Uuid::parse_str(experience).unwrap_or_else(|error| {
                                panic!("the cache's experience key does not parse: {error}")
                            })
                        })
                        .collect();
                    (
                        Uuid::parse_str(agent).unwrap_or_else(|error| {
                            panic!("the cache's agent key does not parse: {error}")
                        }),
                        allowed,
                    )
                })
                .collect(),
            lists: Lists::read(&case["lists"]),
            lists_after: case["lists_after"]
                .as_object()
                .map(|_| Lists::read(&case["lists_after"])),
            row: Row {
                revoked: one_row(case, "revoked", "revoked").map(|row| Revoked {
                    part: key(&row["part"]),
                    item: key(&row["item"]),
                    granter: key(&row["granter"]),
                    experience: key(&row["experience"]),
                    revoked_mask: i32::try_from(row["revoked_mask"].as_i64().expect("the mask"))
                        .expect("the revoked mask fits an i32"),
                    reason: i32::try_from(row["reason"].as_i64().expect("the reason"))
                        .expect("the revoked reason fits an i32"),
                }),
                cleared: case["cleared"]
                    .as_array()
                    .expect("the row carries the cleared words")
                    .iter()
                    .map(read_cleared)
                    .collect(),
                event: one_row(case, "events", "event").map(|row| Event {
                    module: row["module"].as_i64().expect("the event's module index"),
                    item: key(&row["item"]),
                    name: row["name"].as_str().expect("the event's name").to_owned(),
                    agent: key(&row["agent"]),
                    reason: i32::try_from(row["reason"].as_i64().expect("the reason"))
                        .expect("the event's reason fits an i32"),
                }),
                drives: case["drives"]
                    .as_array()
                    .expect("the row carries drives")
                    .len(),
                quiet,
            },
        }
    }

    /// The case behind a label, with the document's own pin and backend held and
    /// its `facts` block compared against the constants this crate carries.
    fn capture(label: &str) -> Case {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/experience/revoke.json"
        );
        let fixture: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap())
            .expect("the Q721 recording parses");
        assert_eq!(
            fixture["pin"],
            serde_json::json!(FIXTURE_REVISION),
            "the capture was not generated at the pin this file was ported at"
        );
        assert_eq!(
            fixture["backend"],
            serde_json::json!("in-process"),
            "the capture is not the pin's own module driven in process"
        );
        let facts = &fixture["facts"];
        assert_eq!(
            facts["grant_mask"],
            serde_json::json!(EXPERIENCE_GRANT_MASK),
            "675's literal and the recording's mask are two numbers"
        );
        assert_eq!(
            facts["ordinary_mask"], 22,
            "the ordinary mask the block path's row reaches by reflection"
        );
        assert_eq!(
            facts["reason_block"],
            serde_json::json!(XP_ERROR_NOT_PERMITTED),
            "704's `via_agent ? 4 : 17` and the recording's two reasons"
        );
        assert_eq!(
            facts["reason_parcel"],
            serde_json::json!(XP_ERROR_NOT_PERMITTED_LAND),
            "704's `via_agent ? 4 : 17` and the recording's two reasons"
        );
        assert_eq!(
            facts["access_list_allowed"],
            serde_json::json!(EXPERIENCE_ALLOW),
            "649's const and the recording's access bit"
        );
        let cases = fixture["cases"]
            .as_array()
            .expect("the recording carries cases");
        let found = cases
            .iter()
            .find(|case| case["label"].as_str() == Some(label))
            .unwrap_or_else(|| panic!("the recording carries no case labelled {label:?}"));
        Case::read(found)
    }
}

// ---- The cache stand-in ----

/// The region's experience permission cache, read off the recorded
/// `cache_after`. The production implementation is `ExperienceClient`'s
/// `impl ferroan_scene::ExperienceAllowed`, installed on the frame at the
/// region's startup; the walk reads only `allowed_experiences` (664), so a
/// stand-in answers the whole of what it needs. An experience the recording holds
/// `false` is left out, which is 664's own answer for an entry the cache does not
/// hold as allowed.
struct RecordedCache {
    rows: Vec<(Uuid, Vec<Uuid>)>,
}

impl crate::ExperienceAllowed for RecordedCache {
    fn allowed_experiences(&self, agent: Uuid) -> Vec<Uuid> {
        self.rows
            .iter()
            .find(|(known, _)| *known == agent)
            .map(|(_, ids)| ids.clone())
            .unwrap_or_default()
    }
}

// ---- What the sink handed over ----

/// Everything the sink carried, and the two notes a recorded `events` row is read
/// against: the say the delivered handler made and the completion the drive
/// reported.
#[derive(Default)]
struct Heard {
    says: Vec<HostSay>,
    ran: Vec<(RanEvent, bool)>,
}

impl Heard {
    /// The says that are not the script's own entry line. The kill shout rides
    /// `DEBUG_CHANNEL` and not channel 0, and a fault or a kill panics the read
    /// below rather than landing here.
    fn denials(&self) -> Vec<String> {
        self.says
            .iter()
            .filter(|say| say.channel == 0 && say.message.as_slice() != ARMED)
            .map(|say| String::from_utf8_lossy(&say.message).into_owned())
            .collect()
    }

    fn armed(&self) -> bool {
        self.says.iter().any(|say| say.message.as_slice() == ARMED)
    }
}

/// What a **delivered** denial looks like on the sink: the handler's own say and
/// the completion the drive reported for it, both present.
///
/// The two ride separate notes and the order between them is not fixed — the
/// engine's own case reads them together over a quiet window
/// (`ferroan-scripting`'s `collect_says_and_ran`), and `wait_for_state_entry`
/// breaks on the trace and then settles over whatever follows it
/// (`frame.rs` 50456's break and the 50472-50478 settle window), which is the
/// same admission from the other side. A reader that stopped at the first half
/// would therefore race the other and pass or fail on which note the thread
/// happened to send first.
fn delivered(heard: &Heard) -> bool {
    !heard.denials().is_empty()
        && heard
            .ran
            .iter()
            .any(|(event, _)| *event == RanEvent::ExperiencePermissionsDenied)
}

fn take(heard: &mut Heard, note: RegionNote) {
    match note {
        RegionNote::Says(batch) => heard.says.extend(batch),
        RegionNote::Ran(entries) => heard.ran.extend(entries),
        RegionNote::Fault(text) => panic!("the session faulted: {text}"),
        RegionNote::Killed { message } => panic!("the script was killed: {message}"),
    }
}

/// Read the sink until `until` holds, panicking on a fault, a kill or a silence
/// that outlasts `wait`.
fn hear(
    notes: &mpsc::Receiver<RegionNote>,
    until: impl Fn(&Heard) -> bool,
    wait: Duration,
    what: &str,
) -> Heard {
    let mut heard = Heard::default();
    let deadline = Instant::now() + wait;
    loop {
        if until(&heard) {
            return heard;
        }
        assert!(
            Instant::now() < deadline,
            "{what} did not arrive within {wait:?}"
        );
        match notes.recv_timeout(Duration::from_millis(50)) {
            Ok(note) => take(&mut heard, note),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                panic!("{what}: the sink's sender was dropped, so its silence witnesses nothing")
            }
        }
    }
}

/// Read the sink for a window and answer what it carried. A cause the recorded
/// row says raises nothing is silent here, and the silence is only a witness
/// because the sender is still open: the disconnect arm below is the same in both
/// readers, and every case that asserts silence posts on this same sink
/// somewhere in the same test.
fn quiet(notes: &mpsc::Receiver<RegionNote>, window: Duration, what: &str) -> Heard {
    let mut heard = Heard::default();
    let deadline = Instant::now() + window;
    while Instant::now() < deadline {
        match notes.recv_timeout(Duration::from_millis(50)) {
            Ok(note) => take(&mut heard, note),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                panic!("{what}: the sink's sender was dropped, so its silence witnesses nothing")
            }
        }
    }
    heard
}

// ---- The rig ----

/// One stored part holding the recorded script item with the recorded grant.
fn recorded_part(case: &Case) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = case.part;
    part.owner_id = case.owner;
    part.name = "Q721 part".to_owned();
    let mut script = crate::xml::blank_item(1);
    script.item_id = case.item;
    script.inv_type = crate::region_start::INV_TYPE_LSL;
    script.asset_type = crate::stored_scene::ASSET_TYPE_LSL_TEXT;
    script.running = true;
    script.perms_granter = case.granter;
    script.perms_mask = case.mask;
    script.experience_id = case.experience;
    part.items.push(script);
    part
}

/// The two halves with the recorded access rows in **both** of them. A row's
/// `AgentID` is an Experience id and not a person — 648's own comment says the
/// two flags "need to be added to the existing AccessList enum!" — so the row's
/// agent is the experience the parcel admits. Every case here carries no row at
/// all, and the rows are pushed anyway so a regenerated document that carries one
/// drives the same parcel on both sides of the crossing: the fixture's
/// `at_drive.parcel_access` and its `lists_after.parcel_access` are one list, and
/// a crossing that changed it would change 662's answer between the two halves.
fn recorded_parcels(case: &Case) -> ParcelMap {
    let mut map = ParcelMap::test_east_west(case.owner, 0);
    for local_id in [1, 2] {
        let mut parcel = map.by_local_id(local_id).expect("the seeded half").clone();
        parcel.access = case.lists.parcel_access.clone();
        map = map.replaced(local_id, parcel).expect("the seeded half");
    }
    map
}

fn install_estate(frame: &TerrainFrame, lists: &Lists) {
    frame
        .set_region_info_model(RegionInfoModel {
            estate: lists.estate(),
            ..Default::default()
        })
        .expect("the frame is running")
        .blocking_wait()
        .expect("the estate model installed");
}

/// A running frame holding the recorded part, the recorded cache, the recorded
/// estate, the recorded parcel map and the recorded script started on the
/// region's own script thread, with the avatar attached, logged in, arrived on
/// the west half and its viewer past the initial data.
struct Rig {
    frame: TerrainFrame,
    notes: mpsc::Receiver<RegionNote>,
    case: Case,
}

impl Rig {
    fn start(case: Case) -> Rig {
        let frame = TerrainFrame::with_object_settings(
            None,
            Some(recorded_parcels(&case)),
            Arc::new(vec![ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![recorded_part(&case)],
            }]),
            None,
            PhysicsScaleLimits::default(),
            true,
            true,
            String::new(),
            default_jolt_config().expect("the rig's config parses"),
        )
        .expect("the frame starts");

        frame
            .set_experience_allowed(Some(Arc::new(RecordedCache {
                rows: case.cache.clone(),
            })))
            .expect("the frame is running")
            .blocking_wait()
            .expect("the cache installed");
        // Q721's review FIX 1's gate. The pin's `AddRegion` 70-71 returns before
        // it subscribes `OnAvatarEnteringNewParcel` at 75 when `m_Enabled` is
        // false, so a region with no `[Experience]` section has no handler
        // subscribed and the crossing below has no subscriber to be. The rig's
        // region has the module on, as the fixture's rows all assume.
        frame
            .set_experience_module(true)
            .expect("the frame is running")
            .blocking_wait()
            .expect("the module installed");
        install_estate(&frame, &case.lists);

        let (tx, notes) = mpsc::channel();
        let sink: RegionSink = Box::new(move |moved| {
            let _ = tx.send(moved);
        });
        let outcome = frame
            .start_region_script(
                RegionScriptItem {
                    item_id: case.item,
                    part_id: case.part,
                    asset_id: Uuid::nil(),
                },
                SOURCE,
                true,
                sink,
                shipped_layout(),
            )
            .expect("the frame is running")
            .blocking_wait()
            .expect("the region start answered");
        match outcome {
            RegionScriptOutcome::Started {
                ran_state_entry,
                says,
                ..
            } => {
                assert!(
                    ran_state_entry,
                    "the recorded script's state entry did not run"
                );
                assert!(
                    says.iter().any(|say| say.message.as_slice() == ARMED),
                    "the start's own first drive said neither {:?} nor anything else",
                    ARMED
                );
            }
            other => {
                panic!("the recorded script did not start on the region's script thread: {other:?}")
            }
        }

        // The viewer, then the arrival. `controls_state.rs`'s `rooted` is the
        // order: attach, let the seeds through, answer the handshake, seat a
        // child, then promote it to a root with an actor at rest. The
        // initial-data gate in `note_parcel_crossings` skips a presence whose
        // viewer is still waiting, so the last two calls are what make the
        // crossing reachable at all.
        let feed = frame.new_feed();
        let seeds = Arc::new(AtomicBool::new(false));
        let link = ViewerLink {
            feed: Arc::clone(&feed),
            seeds_sent: Arc::clone(&seeds),
            circuit_open: Arc::new(AtomicBool::new(true)),
            look: look_of(&case.agent.as_u128().to_string()),
            teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
            rights: DeleteRights::default(),
            god: crate::GodController::default(),
        };
        frame
            .attach(case.agent, link)
            .expect("the frame is running")
            .blocking_wait()
            .expect("the viewer attached");
        seeds.store(true, Ordering::Release);
        frame
            .handshake_reply(case.agent, 0x7)
            .expect("the handshake");
        frame
            .post_login(case.agent, pose_at(WEST_HALF), Uuid::nil())
            .expect("the frame is running")
            .blocking_wait()
            .expect("the login answered");
        frame
            .arrive(case.agent, pose_at(WEST_HALF), FACE)
            .expect("the frame is running")
            .blocking_wait()
            .expect("the arrival answered");
        wait_frames(&frame, INITIAL_FRAMES);
        feed.take_avatar_packets(usize::MAX);

        Rig { frame, notes, case }
    }

    /// Wait for the script's own entry line on the sink, so the session exists
    /// before any cause is raised. A post for a session that is not held is
    /// dropped at `thread.rs` 11681's `started.get_mut(&item)`, and a test that
    /// drove a cause before the start landed would then be silent for the wrong
    /// reason.
    fn armed(&self) -> Heard {
        hear(
            &self.notes,
            |heard| heard.armed(),
            DELIVERY_WAIT,
            "the recorded script's state entry",
        )
    }

    /// Raise the block cause through the door the region's PUT awaits, and answer
    /// what the walk made of it (Q721's review FIX 3: the reply is sent after
    /// 382's walk has run, as the pin's caller answers after 386 returns).
    fn block(&self, experience: Uuid) -> RevokeWalk {
        // No reservation: this rig spends no bound of its own, and `None` is the
        // shape a caller without one posts (Q721's review FIX B).
        self.frame
            .experience_revoke(self.case.agent, experience, None)
            .expect("the frame is running")
            .blocking_wait()
            .expect("the walk answered")
    }

    /// Cross to the other half of the parcel map. The teleport writes the pose
    /// and leaves `last_move` and `avatar.parcel` alone, which is what makes the
    /// next tick's `significant_move` and parcel-id tests both pass; the frame's
    /// own tick raises the cause from there.
    fn cross(&self, to: [f32; 3]) {
        let stored = self
            .frame
            .teleport_local(self.case.agent, local(to, FACE))
            .expect("the frame is running")
            .blocking_wait()
            .expect("the teleport answered");
        assert_eq!(
            stored.pose.position[0], to[0],
            "the landing kept the request's x, so the parcel under the avatar is the half this asks for"
        );
        assert_eq!(
            stored.pose.position[1], to[1],
            "the landing kept the request's y"
        );
        wait_frames(&self.frame, QUIET_FRAMES);
    }

    /// Replace the estate model, the door the region calls when a write replaces
    /// the estate row.
    fn install(&self, lists: &Lists) {
        install_estate(&self.frame, lists);
    }
}

// ---- The comparisons ----

/// The item's two stored permission words, read back out of the running frame's
/// own store after the drive (Q721's review FIX 4).
///
/// The two doors are the sibling rig's: [`StoredScene::root_of_uuid`] resolves the
/// recorded part and [`StoredScene::part_item_grant`] reads the row it holds under
/// the recorded item, through the runtime copy `707-708`'s clear wrote and the
/// stored snapshot behind it.
fn stored_words(frame: &TerrainFrame, part: Uuid, item: Uuid) -> (Uuid, i32) {
    let local = frame
        .objects
        .root_of_uuid(part)
        .expect("the rig's stored part resolved");
    frame
        .objects
        .part_item_grant(local, item)
        .expect("the rig's stored item carries a grant row")
}

/// The recording's `cleared` row against the words the frame's store now holds.
///
/// Every mask this file compares until now is 705's read **before** 707-708's
/// clear, so it is the word the item carried *into* the walk and stays right
/// whatever the clear left behind: a clear that zeroed `PermsMask` and left
/// `PermsGranter` standing — or that wrote neither — still delivered the same post
/// and still passed [`assert_delivered`]. `cleared` is what the oracle read back
/// off the pinned `TaskInventoryItem` after the same clear, so both words are the
/// pin's and not this port's, and this is the first place they are compared.
///
/// The third word is held against the rig's own input and not read back: the pin
/// stores no reader of it and [`StoredScene::part_item_grant`] returns the two
/// grant words alone, so what is witnessed of `ExperienceID` is that the recording
/// says 707-708 left it at the value the walk found.
fn assert_cleared(case: &Case, frame: &TerrainFrame, when: &str) {
    let cleared = case.row.cleared.first().expect(
        "the rig holds one item and every recorded row it drives carries the words its drive left",
    );
    assert_eq!(
        (cleared.group, cleared.item, cleared.experience),
        (case.part, case.item, case.experience),
        "{when}: the recorded clear is of this rig's item, and 707-708 leaves \
         `ExperienceID` alone"
    );
    assert_words(
        frame,
        case.part,
        case.item,
        cleared.granter,
        cleared.mask,
        when,
    );
}

/// The store's two words against a recorded pair, for the drives a row's `quiet`
/// block witnesses: a grant that stands is a pair of words the store still holds,
/// and silence over a cause is not evidence they are the words it walked in with.
fn assert_words(
    frame: &TerrainFrame,
    part: Uuid,
    item: Uuid,
    granter: Uuid,
    mask: i32,
    when: &str,
) {
    assert_eq!(
        stored_words(frame, part, item),
        (granter, mask),
        "{when}: the item's two stored permission words are not the recording's"
    );
}

/// The recorded row's `events[0]` against what the running frame delivered: the
/// handler's two words, the completion, and the grant's own record.
///
/// The say is the whole of the granter and the recipient. 710-716 posts
/// `new Object[] { agent.ToString(), reason }` to the one item whose grant ended,
/// and the `agent` it posts is 675's own `item.PermsGranter` — the value the row
/// records twice, as `revoked[0].granter` and as `events[0].agent`, which are one
/// value under two names and are asserted equal here. The engine formats the
/// sixteen bytes as lowercase 8-4-4-4-12 hex in string order (`llsl.cpp`
/// 51-74), which is the form `Uuid::to_string` produces and the form the pin's
/// `agent.ToString()` produces, so the text below is comparable to the row's.
fn assert_delivered(case: &Case, heard: &Heard) {
    let event = case
        .row
        .event
        .as_ref()
        .expect("the recorded row's drive posts");
    assert_eq!(
        event.name, "experience_permissions_denied",
        "the recorded event's name is the LSL event the frame posts"
    );
    assert_eq!(
        event.module, 0,
        "the pin's `m_ScriptModules` index 0; Ferroan holds one script thread and one module"
    );
    assert_eq!(
        event.item, case.item,
        "the post is addressed by item id and only that item's session holds it, so \
         the recorded item is the item the frame posted to"
    );
    let revoked = case
        .row
        .revoked
        .as_ref()
        .expect("the recorded row's drive ended a grant");
    assert_eq!(
        revoked.part, case.part,
        "701 received the root part, and 718's first argument is that part's UUID"
    );
    assert_eq!(
        revoked.granter, event.agent,
        "675 matches `perms_granter == avatar.UUID` and 710-716 posts that same agent"
    );
    assert_eq!(
        revoked.item, event.item,
        "the item the grant ended on is the item the post was addressed to"
    );
    assert_eq!(
        revoked.experience, case.experience,
        "the grant the row ended carries the item's own Experience"
    );
    assert_eq!(
        revoked.revoked_mask, case.mask,
        "705 read the mask before 707-708 zeroed it, so the recorded mask is the \
         word the item carried into the walk"
    );
    assert_eq!(
        revoked.reason, event.reason,
        "704 chose the reason the post carried"
    );
    assert_eq!(
        heard.denials(),
        vec![format!("{} {}", event.agent, event.reason)],
        "the delivered handler did not hear the granter and the reason the post carried"
    );
    assert!(
        heard
            .ran
            .contains(&(RanEvent::ExperiencePermissionsDenied, true)),
        "the denial did not run as the completion the recording's event names: {:?}",
        heard.ran
    );
}

/// The sink stayed silent over a cause the recording says raises nothing, and no
/// denial ran. A count alone is not a proof of absence, so the window is
/// [`QUIET_WINDOW`] wide and the caller has already posted on this same sink at
/// least once.
fn assert_silent(heard: &Heard, what: &str) {
    assert!(
        heard.denials().is_empty(),
        "{what}: the sink said {:?} over a drive the recording says raised nothing",
        heard.denials()
    );
    assert!(
        !heard
            .ran
            .iter()
            .any(|(event, _)| *event == RanEvent::ExperiencePermissionsDenied),
        "{what}: the recording says no event ran, and {:?} did",
        heard.ran
    );
}

// ---- The cases ----

/// The block cause, through the door the region's `ExperiencePreferences` PUT
/// awaits, against the recording's row "a block ends the grant at the grant
/// mask".
///
/// 675's equality holds here — the item carries 408628 and the avatar's own id as
/// its granter — so the row ends through 677-678 and not through 682's `else`,
/// and 704 reads `via_agent` true as 4. The cache's entry for the blocked
/// Experience is `false` in the recording's `cache_after`, which the PUT stored at
/// 375 before 382's walk ran, so 666's intersection is empty on both counts the
/// row's own note names.
///
/// The second block is the quiet repeat. 707-708 zero `PermsGranter` and
/// `PermsMask` and leave `ExperienceID`, so the walk still runs to 698 — the door
/// still answers [`RevokeWalk::Walked`], which is what FIX 3's ordering is about —
/// and finds nothing at either 675 or 682.
#[test]
fn the_block_cause_through_the_running_frame_hears_the_recorded_granter_and_reason() {
    let case = Case::capture(LABEL_BLOCK);
    assert_eq!(
        case.mask, EXPERIENCE_GRANT_MASK,
        "675's equality is the branch this row takes"
    );
    assert_eq!(
        case.row.drives, 1,
        "the recording's row drives the block once"
    );
    let rig = Rig::start(case);
    assert!(rig.armed().armed(), "the script entered its state");

    let walked = rig.block(rig.case.experience);
    assert_eq!(
        walked,
        RevokeWalk::Walked,
        "382's walk ran to 698 and the door the PUT awaits answers after it, as \
         the pin's caller answers after 386 returns"
    );
    let heard = hear(
        &rig.notes,
        delivered,
        DELIVERY_WAIT,
        "the block cause's denial",
    );
    assert_delivered(&rig.case, &heard);
    assert_cleared(&rig.case, &rig.frame, "the block");

    let again = rig.block(rig.case.experience);
    assert_eq!(
        again,
        RevokeWalk::Walked,
        "the second block still walks: 658 finds the presence and 662 the land, \
         and the loop runs to 698 with nothing left to end"
    );
    wait_frames(&rig.frame, QUIET_FRAMES);
    let silent = quiet(&rig.notes, QUIET_WINDOW, "the block over the cleared grant");
    assert_silent(&silent, "the block over the cleared grant");
    // The repeat is silent and the words are still the cleared pair: a quiet
    // drive says nothing about what the store holds, and a first drive that had
    // cleared one word and not the other would be quiet here too.
    assert_cleared(&rig.case, &rig.frame, "the block over the cleared grant");
}

/// The parcel-entry cause, raised by the frame's own tick and not by a test call,
/// against the recording's rows "an entry into a parcel that does not allow the
/// experience ends the grant" and "a second entry over the cleared grant posts
/// nothing".
///
/// The first row is the entry: 660 finds neither estate list, 662 finds the parcel
/// and no access row in it, 664 finds the fill's `true`, so 666's intersection is
/// empty; 675 matches and 677 finds the exclusion, and 704 reads `via_agent`
/// false — 80's own argument — as 17.
///
/// The second row is the repeat: two drives, one post. The second entry's 675
/// equality fails on the granter and on the mask and 682 fails on `via_agent`, so
/// nothing ends and nothing posts. The block drive after it is the third
/// admission the recording does not carry and the walk's own shape does:
/// 680-686 needs a non-zero `PermsMask`, and 707-708 left zero, so a block over
/// the same item finds nothing either. That the walk still answers
/// [`RevokeWalk::Walked`] is what tells the two apart from a walk that never ran.
#[test]
fn the_parcel_cause_through_the_running_frame_hears_the_recorded_granter_and_reason() {
    let case = Case::capture(LABEL_PARCEL);
    let repeat = Case::capture(LABEL_REPEAT);
    assert_eq!(
        case.mask, EXPERIENCE_GRANT_MASK,
        "675's equality is the branch this row takes"
    );
    assert_eq!(
        (
            case.row.drives,
            case.row.event.as_ref().map(|event| event.reason)
        ),
        (1, Some(XP_ERROR_NOT_PERMITTED_LAND)),
        "the recording's entry row drives the parcel once and posts 17"
    );
    assert_eq!(
        (
            repeat.row.drives,
            repeat.row.event.as_ref().map(|event| event.reason)
        ),
        (2, Some(XP_ERROR_NOT_PERMITTED_LAND)),
        "the recording's repeat row drives the parcel twice and posts once"
    );
    let rig = Rig::start(case);
    assert!(rig.armed().armed(), "the script entered its state");

    rig.cross(EAST_HALF);
    let heard = hear(
        &rig.notes,
        delivered,
        DELIVERY_WAIT,
        "the parcel-entry cause's denial",
    );
    assert_delivered(&rig.case, &heard);
    assert_cleared(&rig.case, &rig.frame, "the parcel entry");

    // The repeat, as two more crossings. The recording's second row drives the
    // parcel twice and posts once; the rig's second and third entries stand in
    // for it, and each is a parcel id change the frame's own tick raises — back
    // to the west half and then east again, so every entry after the first finds
    // the same parcel map it has already been in. Each finds 675's granter
    // equality and 682's `via_agent` both false over the words 707-708 zeroed.
    rig.cross(WEST_HALF);
    let silent = quiet(&rig.notes, QUIET_WINDOW, "the second parcel entry");
    assert_silent(&silent, "the second parcel entry");

    rig.cross(EAST_HALF);
    let silent = quiet(&rig.notes, QUIET_WINDOW, "the third parcel entry");
    assert_silent(&silent, "the third parcel entry");

    let walked = rig.block(rig.case.experience);
    assert_eq!(
        walked,
        RevokeWalk::Walked,
        "the walk runs to 698 over an item whose two grant words 707-708 zeroed"
    );
    wait_frames(&rig.frame, QUIET_FRAMES);
    let silent = quiet(&rig.notes, QUIET_WINDOW, "the block over the cleared grant");
    assert_silent(&silent, "the block over the cleared grant");
    // Three quiet drives after the entry and the words are still the cleared
    // pair: 675's granter equality and 682's `via_agent` are both false over them,
    // and the store says so rather than the sink's silence saying it.
    assert_cleared(
        &rig.case,
        &rig.frame,
        "the parcel entry over the cleared grant",
    );
}

/// The deferred-list cause, against the recording's row "a change to the estate's
/// lists raises nothing and lands at the next entry": a change to the estate's
/// allowed list raises nothing, asks the land channel nothing and leaves the grant
/// standing, and the next parcel entry ends it.
///
/// Both lists are read fresh at 660 inside every call and nothing in the module
/// raises anything on a list write, so the change is not lost, it is deferred.
/// The rig installs the row's `lists` — the Experience **allowed** — and shows the
/// silence over it while the avatar stands still, then installs `lists_after` and
/// shows the silence over that too, and only then crosses. The crossing is what
/// witnesses the deferral from the other side: had the list change ended the
/// grant, the crossing would have found nothing at 675 and posted nothing.
///
/// The row's `quiet` block is read against the first silence and its `cleared`
/// row is the item's **uncleared** words, which is the recording's own record of
/// what the change left behind. Those two words are read back out of the store
/// after the change as well, because silence over a list write says nothing about
/// them; what witnesses that the change was deferred and not lost is the post the
/// crossing does deliver.
#[test]
fn a_change_to_the_estates_lists_through_the_running_frame_is_deferred_to_the_next_entry() {
    let case = Case::capture(LABEL_LISTS);
    let lists_after = case
        .lists_after
        .clone()
        .expect("the row changes the estate's lists between two drives");
    assert!(
        case.lists.estate_allowed.contains(&case.experience),
        "the row's first list allows the Experience"
    );
    assert!(
        !lists_after.estate_allowed.contains(&case.experience),
        "the row's second list does not"
    );
    let quiet_row = case
        .row
        .quiet
        .as_ref()
        .expect("the row records a quiet between its two drives");
    assert_eq!(
        (
            quiet_row.events,
            quiet_row.revoked,
            quiet_row.detach,
            quiet_row.land_requests
        ),
        (0, 0, 0, 0),
        "the recording's quiet: no event, no revocation, no detach and nothing asked \
         of the land channel"
    );
    assert_eq!(
        quiet_row.cleared.len(),
        1,
        "the recording's quiet carries the item's words as it found them"
    );
    assert_eq!(
        (
            quiet_row.cleared[0].group,
            quiet_row.cleared[0].item,
            quiet_row.cleared[0].experience
        ),
        (case.part, case.item, case.experience),
        "the quiet's words are this item's"
    );
    assert_eq!(
        (quiet_row.cleared[0].granter, quiet_row.cleared[0].mask),
        (case.granter, case.mask),
        "the grant stands at the quiet: 707-708 have not run"
    );

    let rig = Rig::start(case);
    assert!(rig.armed().armed(), "the script entered its state");

    // The install and the arrival raised nothing, and the avatar has not moved
    // since, so no tick has a significant move to test.
    wait_frames(&rig.frame, QUIET_FRAMES);
    let silent = quiet(&rig.notes, QUIET_WINDOW, "the estate's lists as installed");
    assert_silent(&silent, "the estate's lists as installed");

    rig.install(&lists_after);
    wait_frames(&rig.frame, QUIET_FRAMES);
    let silent = quiet(
        &rig.notes,
        QUIET_WINDOW,
        "the estate's lists after the change",
    );
    assert_silent(&silent, "the estate's lists after the change");
    // The row's `quiet` block records the two words the change left standing, and
    // the store is where they are read back. Silence over a list write says
    // nothing about them: a write that had ended the grant would be just as quiet
    // here, and the crossing below would then have found nothing at 675.
    assert_words(
        &rig.frame,
        rig.case.part,
        rig.case.item,
        rig.case.granter,
        rig.case.mask,
        "the estate's lists after the change",
    );

    rig.cross(EAST_HALF);
    let heard = hear(
        &rig.notes,
        delivered,
        DELIVERY_WAIT,
        "the entry after the list change",
    );
    assert_delivered(&rig.case, &heard);
    assert_cleared(&rig.case, &rig.frame, "the entry after the list change");
}

/// The mask, witnessed the only way a running frame can witness it.
///
/// The row "an ordinary grant stands on the parcel path" records an ordinary
/// grant — 22, three bits of `LSL_Constants.cs` 77-80 — standing on the parcel
/// path: 675's equality against 408628 refuses it and 682 is the `else` of that
/// equality, so with `via_agent` false nothing can reach it and the item keeps its
/// words whatever the estate stands.
///
/// The row "a block ends a grant the engine recorded at another mask" records the
/// same mask taken by the block path: 675 refuses it, 682's `else if` takes it
/// with `via_agent` true, a non-nil blocked Experience, a matching `ExperienceID`,
/// a matching granter and a non-zero `PermsMask`, and 705 reads 22 before
/// 707-708 zero it.
///
/// The block drive below names the item's **own** Experience and not that row's:
/// the pin's caller blocks whatever the viewer blocked (377's `!allow` and 382's
/// argument), and the item under this walk is the one the parcel path left
/// standing. What is compared is the other row's recorded shape — the reason 4 and
/// the revoked mask 22 — read off that row and asserted against this item.
#[test]
fn an_ordinary_mask_is_refused_by_the_parcel_path_and_taken_by_the_block_path() {
    let case = Case::capture(LABEL_ORDINARY);
    let blocked = Case::capture(LABEL_BLOCK_ORDINARY);
    assert_eq!(case.mask, 22, "the recording's ordinary mask");
    assert_ne!(
        case.mask, EXPERIENCE_GRANT_MASK,
        "675's equality against 408628 is what refuses it"
    );
    assert_eq!(
        (
            case.row.drives,
            case.row.event.is_some(),
            case.row.revoked.is_some()
        ),
        (1, false, false),
        "the recording's ordinary row drives the parcel once and ends nothing"
    );
    assert_eq!(
        case.row
            .cleared
            .first()
            .map(|row| (row.granter, row.mask, row.experience)),
        Some((case.granter, case.mask, case.experience)),
        "the row records the mask the ordinary grant survived at"
    );
    assert_eq!(
        blocked
            .row
            .revoked
            .as_ref()
            .map(|row| (row.revoked_mask, row.reason)),
        Some((22, XP_ERROR_NOT_PERMITTED)),
        "the other row records the block path ending a grant at the ordinary mask, \
         with 704's `via_agent ? 4 : 17` reading `via_agent` true as 4"
    );

    let rig = Rig::start(case);
    assert!(rig.armed().armed(), "the script entered its state");

    rig.cross(EAST_HALF);
    wait_frames(&rig.frame, QUIET_FRAMES);
    let silent = quiet(
        &rig.notes,
        QUIET_WINDOW,
        "the parcel entry over an ordinary grant",
    );
    assert_silent(&silent, "the parcel entry over an ordinary grant");
    // The row's own `cleared` says the ordinary grant survived the entry, and the
    // store says it: 675's equality refused the item, so nothing wrote these two
    // words and a parcel path that had taken them would read 0 and a nil granter.
    assert_cleared(
        &rig.case,
        &rig.frame,
        "the parcel entry over an ordinary grant",
    );

    let walked = rig.block(rig.case.experience);
    assert_eq!(
        walked,
        RevokeWalk::Walked,
        "682's `else if` is reachable only for an item 675's equality refused, and \
         the walk runs to 698 whichever branch took it"
    );
    let heard = hear(
        &rig.notes,
        delivered,
        DELIVERY_WAIT,
        "the block over an ordinary grant",
    );
    assert_eq!(
        heard.denials(),
        vec![format!("{} {}", rig.case.agent, XP_ERROR_NOT_PERMITTED)],
        "685 ended the grant with `via_agent` true, which 704 reads as 4"
    );
    assert!(
        heard
            .ran
            .contains(&(RanEvent::ExperiencePermissionsDenied, true)),
        "the denial did not run as the completion the other row's event names: {:?}",
        heard.ran
    );
    // 682's branch ends the grant through the same 707-708 clear, and the other
    // row records the two words it left. Only the grant words are compared: that
    // row's item carries another Experience id than this rig's, so its `cleared`
    // third word is not this item's.
    let other = blocked
        .row
        .cleared
        .first()
        .expect("the other row records the words its block left");
    assert_words(
        &rig.frame,
        rig.case.part,
        rig.case.item,
        other.granter,
        other.mask,
        "the block over an ordinary grant",
    );
}
