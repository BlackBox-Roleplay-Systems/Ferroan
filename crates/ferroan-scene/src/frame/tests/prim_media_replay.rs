// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q490's prim media recording against the pin:
//! `fixtures/script-oracle/prim-media.txt`, written by `tools/script-oracle`
//! from a real Phlox engine on the Tranquillity pin, replayed here on the
//! Ferroan frame through the region-start path (D39: the frame owns the scene
//! state, and the script thread blocks for the answer while this frame thread
//! answers its own request loop).
//!
//! The recording holds three sections — `solo`, `link` and `child` — and every
//! one of them compares two things, because the row's closing evidence is the
//! stored media and not only what a script reads back, and reads the resting
//! session's own run state and queue against the recording's last two lines
//! beside them:
//!
//! - the `said` lines, the script's own observation of each of the six
//!   functions: the status an integer answer carries (0, 1000, 1003) and the
//!   list a get answers, rendered by the script's own `J` as every element
//!   escaped through `llEscapeURL` and joined with a comma, so an empty answer
//!   is the empty text and an empty element inside a non-empty one is a comma
//!   with nothing between it and its neighbour. `llEscapeURL` escapes every
//!   comma an element carries, so a comma in the line is always a separator and
//!   the element count is the comma count plus one.
//! - the `root` and `child` state lines, read off the two parts after the run:
//!   `sides`, one `media <face>` line per face with the fifteen stored fields,
//!   `flags` the `MediaFlags` bit of every face in one line, and `mediaurl`
//!   the part's `x-mv:` version. These are the row's live clause — the bot
//!   fetches the media through `ObjectMedia` on both servers — recorded at the
//!   source the fetch reads, so a handler that answered correctly and stored
//!   something else, or stored it without the texture bit or without the
//!   version, fails here.
//!
//! The three sections are the row's three shapes. `solo` runs the six calls on
//! one prim and covers each `PRIM_MEDIA_*` code, a face past the count, an
//! unknown code, a one-element list whose trailing code the pin drops, an empty
//! list, the two permission codes' `(byte)(int)` truncation, the whitelist's
//! split-and-trim on the way in and its escape-and-join on the way out,
//! `PRIM_MEDIA_ALT_IMAGE_ENABLE`'s literal 0 read against a stored 1, and
//! `ALL_SIDES`. `link` runs them through `llSetLinkMedia`, `llGetLinkMedia` and
//! `llClearLinkMedia` with the script in the root: `LINK_THIS`, `LINK_ROOT`,
//! the child's number 2, `LINK_SET` over two prims, a number past the count and
//! `LINK_ALL_OTHERS`. `child` runs them with the script in the child, so the
//! prim form's host is the child and not the root, and it seeds the root,
//! clears the root through `LINK_ROOT` and then reads the child's own face —
//! still holding what the child set — which is what proves the clear went to
//! the root and the prim form follows the caller.
//!
//! Two parts are stored for every section, at the link numbers
//! `SceneObjectGroup.AddPart` leaves a root and one child (2912-2915: the child
//! takes `m_parts.Count`, 2, and the root is then set to 1), and the root is
//! the group's first part, which is the root the frame's own selections take.
//! The recording proves both numbers from the other side: the link section's
//! `set_child` and `clear_child` name link 2 and reach the child, and
//! `LINK_ROOT`'s cases reach the root.
//!
//! `queue` is zero in all three sections and the replay asserts the zero. The
//! pin's half is its own gate: `SetMediaEntry` ends with
//! `TriggerScriptChangedEvent(Changed.MEDIA)` (`MoapModule.cs` 200), but that
//! body posts only when the part's `ScriptEvents` carries the `changed` bit
//! (`SceneObjectPart.cs` 4748-4754, the gate at 4752); the bit is the
//! aggregation of the script's own subscriptions (`aggregateScriptEvents`
//! 5451-5463, the field's only other write a reset) and none of the three
//! scripts subscribes to anything, so the pin queues nothing. Ferroan's half is
//! no longer a gap — Q848 wired the scene's media post — and the zero still
//! reads on that side for its own reason: none of the three scripts carries a
//! `changed` handler, so the post raises no say and the resting queue is empty
//! when the section is read.
//! [docs/found/Q490.md](../../../../../docs/found/Q490.md) keeps the pin's gate
//! apart, and [docs/found/Q609.md](../../../../../docs/found/Q609.md) records
//! the scene's posts as unwired on the day it was written.

use super::*;
use ferroan_scripting::{RegionNote, RunState};
use std::time::Instant;

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const PM_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for a section's script to finish. Every one of
/// the six bodies opens with `ScriptSleep(1000)` (`LSLSystemAPI.cs` 14880 and
/// the five beside it), so a section's wall time is its media call count in
/// seconds and not its say count: twenty-eight calls for `solo` — the
/// `get_after_all` line reads two faces and so sleeps twice — fifteen for
/// `link` and eight for `child`. The bound is a minute and a half against the
/// twenty-eight seconds `solo` measures at: the sleeps ride the thread's own
/// clock, but every answer crosses the frame's request loop and every wake is
/// served by a scheduler a loaded host stretches.
const PM_WAIT: Duration = Duration::from_secs(90);

/// One poll of the sink while the run is driven to rest. The thread's own
/// scheduler serves each sleep wake without help from here, so this only
/// collects what the sink was handed between two readings of the session.
const PM_TICK: Duration = Duration::from_millis(5);

/// How long the sink must stay silent, unbroken, before a reading of `Waiting`
/// with no wake is one of the readings that count the run's end rather than a
/// pause inside it. It guards the note that is in flight and not the drive
/// that is still owed — the recording's say count is the second of those — but
/// a say that arrived after the compare began would fail the compare, and the
/// compare is only a compare if the run's whole sequence is in hand before it
/// reads.
const PM_QUIET: Duration = Duration::from_millis(1000);

/// The two prims of the recording (the oracle's PmRoot/PmChild).
const PM_ROOT_UUID: u128 = 0x4900_0001;
const PM_CHILD_UUID: u128 = 0x4900_0002;

/// The three sections' script items. The oracle rezzes at a random item and
/// asset id and records neither, so the replay's own ids are pinned here and
/// nowhere else; nothing in the recording reads them.
const PM_SOLO_ITEM: u128 = 0x4900_010b;
const PM_LINK_ITEM: u128 = 0x4900_010c;
const PM_CHILD_ITEM: u128 = 0x4900_010d;

/// The script row's asset, one for all three sections, and its asset type
/// (`AssetType.LSLText`, 10, the number libomv's `Enums.cs` gives and the one
/// Q557's set spells beside the frame's own `region_start::INV_TYPE_LSL`, which
/// is the inventory type and not the asset type). The oracle rezzes at a random
/// asset and records neither, so the replay's own asset is pinned here.
const PM_ASSET: u128 = 0x4900_0201;
const PM_LSL_TEXT: i32 = 10;

/// One recorded prim's stored media state, in the lines the recording holds.
#[derive(Default)]
struct PmPart {
    sides: Option<i64>,
    media: Vec<String>,
    flags: Option<String>,
    media_url: Option<String>,
}

/// One recorded section.
#[derive(Default)]
struct PmSection {
    name: String,
    script: Option<String>,
    says: Vec<(i32, Vec<u8>)>,
    root: PmPart,
    child: PmPart,
    queue: Option<i64>,
    run_state: Option<String>,
}

fn pm_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn pm_hex(text: &str) -> Vec<u8> {
    assert!(text.len().is_multiple_of(2), "a half byte in the recording");
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

/// The section's script source, by the recording's own section name.
fn pm_source(name: &str) -> &'static str {
    match name {
        "solo" => include_str!("../../../../../fixtures/script-oracle/prim-media-solo.lsl"),
        "link" => include_str!("../../../../../fixtures/script-oracle/prim-media-link.lsl"),
        "child" => include_str!("../../../../../fixtures/script-oracle/prim-media-child.lsl"),
        other => panic!("the recording holds a section this replay does not run: {other}"),
    }
}

fn pm_item(name: &str) -> u128 {
    match name {
        "solo" => PM_SOLO_ITEM,
        "link" => PM_LINK_ITEM,
        "child" => PM_CHILD_ITEM,
        other => panic!("the recording holds a section this replay does not run: {other}"),
    }
}

/// `prim-media.txt`, after checking its digest, the pin and the engine.
fn pm_recording() -> Vec<PmSection> {
    let text = include_str!("../../../../../fixtures/script-oracle/prim-media.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/prim-media.sha256");
    assert_eq!(
        digest.trim(),
        pm_sha256(text.as_bytes()),
        "prim-media.sha256 is not the digest of prim-media.txt"
    );
    let mut pin = String::new();
    let mut engine = String::new();
    let mut sections: Vec<PmSection> = Vec::new();
    let mut current: Option<PmSection> = None;
    for line in text.lines() {
        if line.is_empty() {
            continue;
        }
        let (key, rest) = line
            .split_once(' ')
            .unwrap_or_else(|| panic!("a prim-media.txt line has no value: {line}"));
        match key {
            "pin" => pin = rest.to_owned(),
            "engine" => engine = rest.to_owned(),
            "section" => {
                if let Some(section) = current.take() {
                    sections.push(section);
                }
                current = Some(PmSection {
                    name: rest.to_owned(),
                    ..Default::default()
                });
            }
            "script" => {
                current
                    .as_mut()
                    .expect("a script line outside a section")
                    .script = Some(rest.to_owned())
            }
            "said" => {
                let (channel, bytes) = rest
                    .split_once(' ')
                    .unwrap_or_else(|| panic!("a said line has no channel: {line}"));
                current
                    .as_mut()
                    .expect("a said line outside a section")
                    .says
                    .push((channel.parse().unwrap(), pm_hex(bytes)));
            }
            "queue" => {
                current
                    .as_mut()
                    .expect("a queue line outside a section")
                    .queue = Some(rest.parse().unwrap())
            }
            "run-state" => {
                current
                    .as_mut()
                    .expect("a run-state line outside a section")
                    .run_state = Some(rest.to_owned())
            }
            "root" | "child" => {
                let section = current.as_mut().expect("a state line outside a section");
                let part = if key == "root" {
                    &mut section.root
                } else {
                    &mut section.child
                };
                pm_state_line(part, rest, line);
            }
            other => panic!("an unknown prim-media.txt line kind {other}: {line}"),
        }
    }
    if let Some(section) = current.take() {
        sections.push(section);
    }
    assert_eq!(
        pin, PM_PIN,
        "the recording is of a different pin than REFERENCES.md names"
    );
    assert_eq!(
        engine, "InWorldz.Phlox",
        "the recording is not of the Phlox engine"
    );
    assert_eq!(
        sections.len(),
        3,
        "the recording holds three sections, not {}",
        sections.len()
    );
    sections
}

/// One `root`/`child` state line's value.
fn pm_state_line(part: &mut PmPart, rest: &str, line: &str) {
    let (field, value) = rest
        .split_once(' ')
        .unwrap_or_else(|| panic!("a state line has no value: {line}"));
    match field {
        "sides" => part.sides = Some(value.parse().unwrap()),
        "media" => part.media.push(value.to_owned()),
        "flags" => part.flags = Some(value.to_owned()),
        "mediaurl" => part.media_url = Some(value.to_owned()),
        other => panic!("an unknown state field {other}: {line}"),
    }
}

fn pm_bool(value: bool) -> &'static str {
    if value { "1" } else { "0" }
}

/// The lowercase hex of a string's UTF-8 bytes, which is what the oracle's
/// `Hex` writes for the two URL fields and for every whitelist entry.
fn pm_hex_text(text: &str) -> String {
    text.as_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// One stored entry in the recording's own field order: the fifteen fields the
/// pin's getter reads off `MediaEntry` (`LSLSystemAPI.cs` 14929-14961), handed
/// over by `MoapModule.GetMediaEntry` (140-169). The two URL fields go through
/// the read's own `?? string.Empty` fallback, so a null and an empty URL are
/// one line.
fn pm_render_entry(face: Option<&crate::MediaFace>) -> String {
    let Some(face) = face else {
        return "null".to_owned();
    };
    let whitelist = match face.whitelist.as_deref() {
        None => "null".to_owned(),
        Some(list) => list
            .iter()
            .map(|url| pm_hex_text(url))
            .collect::<Vec<String>>()
            .join(","),
    };
    format!(
        "alt={} loop={} play={} scale={} zoom={} controls={} current={} home={} click={} \
         height={} pcontrol={} pinteract={} wlist={} wenable={} width={}",
        pm_bool(face.alt_image_enable),
        pm_bool(face.auto_loop),
        pm_bool(face.auto_play),
        pm_bool(face.auto_scale),
        pm_bool(face.auto_zoom),
        face.controls,
        pm_hex_text(face.current_url.as_deref().unwrap_or("")),
        pm_hex_text(face.home_url.as_deref().unwrap_or("")),
        pm_bool(face.first_click_interact),
        face.height_pixels,
        face.perms_control,
        face.perms_interact,
        whitelist,
        pm_bool(face.whitelist_enable),
        face.width_pixels,
    )
}

/// What Ferroan's stored part holds after the run, in the recording's own
/// lines. The read is the one `MoapModule.GetMediaEntry` (140-169) and the
/// capability's get (`media_facts`, `stored_scene.rs` 3539-3587) both run: the
/// side count off the shape, the stored list, the texture's `MediaFlags` bit
/// per face and the version column.
fn pm_render_part(frame: &TerrainFrame, uuid: u128) -> PmPart {
    let local = frame
        .objects
        .local_id_of_uuid(Uuid::from_u128(uuid))
        .expect("the frame holds the part");
    let part = frame.objects.view(local).expect("the view answers").part;
    let sides = crate::prim_appearance::number_of_sides(&part.shape);
    let faces = usize::try_from(sides.max(0)).unwrap_or(0);
    let mut rendered = PmPart {
        sides: Some(i64::from(sides)),
        media: Vec::with_capacity(faces),
        flags: None,
        media_url: Some(part.media_url.clone()),
    };
    for face in 0..faces {
        let entry = part
            .shape
            .media_entries
            .as_ref()
            .and_then(|list| list.get(face))
            .cloned()
            .flatten();
        rendered
            .media
            .push(format!("{face} {}", pm_render_entry(entry.as_ref())));
    }
    let textures = crate::prim_appearance::parsed_entry(&part.shape.texture);
    rendered.flags = Some(
        (0..faces)
            .map(|face| pm_bool(crate::prim_appearance::face_media_flags(&textures, face)))
            .collect::<Vec<&str>>()
            .join(","),
    );
    rendered
}

fn pm_part(uuid: u128, link_num: i32, script_item: Option<u128>) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(uuid);
    part.link_num = link_num;
    if let Some(item) = script_item {
        // The script's own stored row, and the only inventory any section
        // carries: the region start re-reads the item off the stored scene
        // before it starts (`frame.rs` 8327) and answers `Stopped` for a part
        // or item it does not find, so a prim with no row never runs. Nothing
        // in the recording reads an inventory, and the row's fields are the
        // ones the frame's script paths read — the inventory type, the asset
        // type and the running flag `blank_item` sets.
        let mut row = crate::xml::blank_item(1);
        row.item_id = Uuid::from_u128(item);
        row.asset_id = Uuid::from_u128(PM_ASSET);
        row.asset_type = PM_LSL_TEXT;
        row.inv_type = crate::region_start::INV_TYPE_LSL;
        row.name = "Q490Script".to_owned();
        part.items.push(row);
    }
    part
}

/// A frame holding the recording's two prims, the root first so it is the root
/// the frame's own selections take, and the script's row in the prim the
/// section rezzes into.
fn pm_frame(host: u128, script_item: u128) -> TerrainFrame {
    let on_root = (host == PM_ROOT_UUID).then_some(script_item);
    let on_child = (host == PM_CHILD_UUID).then_some(script_item);
    TerrainFrame::with_objects(
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![
                pm_part(PM_ROOT_UUID, 1, on_root),
                pm_part(PM_CHILD_UUID, 2, on_child),
            ],
        }]),
        None,
    )
    .unwrap()
}

/// What one section's run left behind: the says the sink was handed in arrival
/// order, and the resting session's own read-back of its queue and run state.
struct PmRun {
    says: Vec<HostSay>,
    queue: Vec<&'static str>,
    run_state: String,
}

/// One sink drain: every note the channel holds now, in arrival order. The
/// run's whole say sequence is what the sink was handed and one note per drive
/// (`hand_says`, `thread.rs` 2402), so a compare over anything else compares a
/// prefix of it. A `Killed` note is the session's own fault and stops the run,
/// so it panics here with the engine's message rather than resting.
fn pm_drain(rx: &mpsc::Receiver<RegionNote>, says: &mut Vec<HostSay>, ran: &mut Vec<String>) {
    while let Ok(note) = rx.try_recv() {
        match note {
            RegionNote::Says(more) => says.extend(more),
            // The recording holds no event trace for this set, so the trace is
            // not compared; it is collected because a run that stops early is
            // the failure this file is most likely to hit, and the trace names
            // the last event one.
            RegionNote::Ran(events) => {
                for (event, _ran_or_dropped) in events {
                    ran.push(format!("{event}"));
                }
            }
            other => panic!("the session was killed: {other:?}"),
        }
    }
}

/// The region start of one stored item through the frame, and the run it starts
/// driven to rest.
///
/// The start's answer carries only the first drive's says, and the first drive
/// does not run `state_entry` to the end: every one of the six bodies takes the
/// pin's `ScriptSleep(1000)` with its answer (`LSLSystemAPI.cs` 14880 and the
/// five beside it), so the engine parks the session on the sleep heap and the
/// frame answers the start while the script is asleep — which is also why the
/// start runs as a completion on the script thread instead of waiting on the
/// frame (`frame.rs` 8319-8323: a wait there deadlocks it). The answer's
/// `ran_state_entry` is therefore `false` and is not asserted here: it names
/// `state_entry` run **to completion** (`executor.rs` 514), and the first drive
/// is suspended inside it. What runs the rest
/// is the script thread's own scheduler waking the session once per sleep
/// against its own clock, so nothing here pumps the thread; this waits on the
/// real clock for the session to rest and collects what it said on the way.
///
/// Rest is three readings agreeing: `RunState::Waiting` with no wake in the
/// heap, [`PM_QUIET`] of unbroken silence on the sink, and `want` said lines —
/// the recording's own count of them. The first two cannot see an owed drive on
/// their own. A session put back on the run queue after a spent slice reads at
/// rest while its next drive is still outstanding, and that queue is the script
/// thread's own: `Command::SessionState` answers the timer, the sleep heap, the
/// posted queue and the run state, and carries no run-queue depth
/// (`thread.rs` 607-640 is the whole of what it answers). The count is the pin's
/// number of lines and is what "the run is over" means here, so it is the third
/// reading and not a compare: a run that stopped early is waited for, and a run
/// that never reaches the count fails the deadline below with both numbers.
fn pm_start(frame: &TerrainFrame, host: u128, item: u128, source: &str, want: usize) -> PmRun {
    let script_item = RegionScriptItem {
        item_id: Uuid::from_u128(item),
        part_id: Uuid::from_u128(host),
        asset_id: Uuid::nil(),
    };
    let thread = frame
        .script_thread_handle()
        .unwrap()
        .blocking_wait()
        .unwrap()
        .expect("the frame started a script thread");
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(script_item, source.as_bytes(), true, sink, shipped_layout())
        .unwrap()
        .blocking_wait()
        .unwrap();
    let first_says = match outcome {
        RegionScriptOutcome::Started { says, .. } => says,
        other => panic!("the section did not start: {other:?}"),
    };
    let mut says = Vec::new();
    let mut ran = Vec::new();
    let deadline = Instant::now() + PM_WAIT;
    // Rest is three readings agreeing and not two. A drive that spends its
    // slice is put back on the run queue rather than onto the sleep heap, and
    // such a session reads `Waiting` with no wake while its next drive is still
    // owed — which is what the release profile's first run of this file caught:
    // the child section's last say and its `STATE_ENTRY` completion arrived
    // after a reading that looked like the end. The silence bound was the guard
    // against that, and it is too weak on its own: both runs of the solo section
    // at the reported tip broke out with twenty-two of the pin's twenty-three
    // lines while the host carried five other lanes' builds and tests, so the
    // gap between the reading and the next drive outlasted a full second. The
    // run queue's depth is not in the answer above, so the count is: the run
    // rests only when the session reads at rest, the sink has then been silent
    // for [`PM_QUIET`] without a break, and every line the pin recorded has been
    // said. Any note restarts the silence.
    let mut quiet_from = Instant::now();
    let state = loop {
        let before = says.len() + ran.len();
        pm_drain(&rx, &mut says, &mut ran);
        if says.len() + ran.len() != before {
            quiet_from = Instant::now();
        }
        let state = thread
            .session_state(script_item.item_id)
            .expect("the session state reads")
            .expect("the session is held");
        let at_rest = state.runstate == RunState::Waiting && state.wake.is_none();
        if at_rest && says.len() >= want && quiet_from.elapsed() >= PM_QUIET {
            break state;
        }
        assert!(
            Instant::now() < deadline,
            "the section's run did not come to rest inside {}: {} of {} said \
             lines, last event {:?}, {state:?}",
            PM_WAIT.as_secs(),
            says.len(),
            want,
            ran.last(),
        );
        // The session is parked on a sleep wake the thread's own scheduler is
        // going to serve. Polling faster than the tick only floods its command
        // queue behind the readings this one takes.
        std::thread::sleep(PM_TICK);
    };
    assert!(
        says.starts_with(&first_says),
        "the sink's sequence does not begin with the first drive's {} says: the sink is not carrying every drive",
        first_says.len(),
    );
    PmRun {
        says,
        queue: state.queue,
        run_state: state.runstate.name().to_owned(),
    }
}

/// Every said line against the recording in the order the pin spoke them: the
/// channel and the bytes both. A say on the wrong channel or an answer of the
/// wrong bytes fails the compare.
fn pm_assert_said(what: &str, recorded: &[(i32, Vec<u8>)], got: &[HostSay]) {
    assert_eq!(
        got.len(),
        recorded.len(),
        "the {what} said {} lines, the pin recorded {}. Ferroan's were {:?}",
        got.len(),
        recorded.len(),
        got.iter()
            .map(|say| (
                say.channel,
                String::from_utf8_lossy(&say.message).into_owned()
            ))
            .collect::<Vec<_>>(),
    );
    for (index, (say, (channel, want))) in got.iter().zip(recorded).enumerate() {
        assert_eq!(
            say.channel, *channel,
            "the {what} say {index} rode channel {}, the pin recorded {}",
            say.channel, channel
        );
        assert_eq!(
            &say.message,
            want,
            "the {what} say {index}: Ferroan says {:?}, the pin recorded {:?}",
            String::from_utf8_lossy(&say.message),
            String::from_utf8_lossy(want),
        );
    }
}

/// One part's four state lines against the recording's.
fn pm_assert_part(what: &str, label: &str, recorded: &PmPart, got: &PmPart) {
    assert_eq!(
        got.sides,
        recorded.sides,
        "the {what} {label} reads {} sides, the pin recorded {:?}",
        got.sides.unwrap_or(-1),
        recorded.sides,
    );
    assert_eq!(
        got.media, recorded.media,
        "the {what} {label} stored different media; the first face that differs is the first line that does",
    );
    for (index, (want, got_line)) in recorded.media.iter().zip(&got.media).enumerate() {
        assert_eq!(
            got_line, want,
            "the {what} {label} media line {index} differs"
        );
    }
    assert_eq!(
        got.flags.as_deref(),
        recorded.flags.as_deref(),
        "the {what} {label} texture's MediaFlags bits differ"
    );
    assert_eq!(
        got.media_url.as_deref(),
        recorded.media_url.as_deref(),
        "the {what} {label} version differs"
    );
}

/// One section: the recording's script and hash, the run through the region
/// start, every said line, both parts' stored state, the run's state and the
/// queue's zero.
fn pm_run_section(name: &str) {
    let sections = pm_recording();
    let section = sections
        .iter()
        .find(|section| section.name == name)
        .unwrap_or_else(|| panic!("the recording holds no {name} section"));
    let source = pm_source(name);
    assert_eq!(
        section.script.as_deref(),
        Some(pm_sha256(source.as_bytes()).as_str()),
        "the {name} section's script hash is not the hash of the file the replay runs"
    );
    let host = if name == "child" {
        PM_CHILD_UUID
    } else {
        PM_ROOT_UUID
    };
    let frame = pm_frame(host, pm_item(name));
    let run = pm_start(&frame, host, pm_item(name), source, section.says.len());
    pm_assert_said(&format!("{name} section"), &section.says, &run.says);
    pm_assert_part(
        &format!("{name} section"),
        "root",
        &section.root,
        &pm_render_part(&frame, PM_ROOT_UUID),
    );
    pm_assert_part(
        &format!("{name} section"),
        "child",
        &section.child,
        &pm_render_part(&frame, PM_CHILD_UUID),
    );
    // The recording's last two lines against the resting session's own
    // read-back, which is the only place Ferroan's side of them can be read:
    // the run state the pin left the script in, and the queue's zero. The pin's
    // own gate answers zero — `SetMediaEntry` ends with
    // `TriggerScriptChangedEvent(Changed.MEDIA)` (`MoapModule.cs` 200) but that
    // body posts only when the part's `ScriptEvents` carries the `changed` bit
    // (`SceneObjectPart.cs` 4748-4754), and the bit aggregates the script's own
    // subscriptions, of which none of the three scripts has any. Ferroan posts
    // the media changed event since Q848, and its half of the zero is that none
    // of the three carries a `changed` handler, so the post raises no say and
    // the resting queue reads empty.
    assert_eq!(
        Some(run.run_state.as_str()),
        section.run_state.as_deref(),
        "Ferroan left the {name} section's session {} and the pin recorded {:?}",
        run.run_state,
        section.run_state,
    );
    assert_eq!(
        Some(run.queue.len()),
        section.queue.and_then(|count| usize::try_from(count).ok()),
        "Ferroan's resting session held {} queued event(s) for the {name} \
         section and the pin recorded {:?}. The pin's gate answers zero for a \
         script that subscribes to nothing, and Ferroan posts the media changed \
         event since Q848 but these three carry no `changed` handler, so the \
         zero holds on both sides (docs/found/Q490.md); the queue was {:?}",
        run.queue.len(),
        section.queue,
        run.queue,
    );
}

/// The solo section: the six calls on one prim, every `PRIM_MEDIA_*` code, the
/// face past the count, the unknown code, the dropped trailing code, the empty
/// list, the two permissions' byte truncation, the whitelist both ways, the
/// alt-image literal and `ALL_SIDES`.
#[test]
fn the_solo_section_matches_the_phlox_recording() {
    pm_run_section("solo");
}

/// The link section: the same three calls through `llSetLinkMedia`,
/// `llGetLinkMedia` and `llClearLinkMedia` with the script in the root, over
/// `LINK_THIS`, `LINK_ROOT`, the child's number, `LINK_SET`, a number past the
/// count and `LINK_ALL_OTHERS`.
#[test]
fn the_link_section_matches_the_phlox_recording() {
    pm_run_section("link");
}

/// The child section: the same linkset with the script in the child, so the
/// prim form's host is the child. It seeds the root, clears the root through
/// `LINK_ROOT` and then reads the child's own face, which still holds what the
/// child set.
#[test]
fn the_child_section_matches_the_phlox_recording() {
    pm_run_section("child");
}
