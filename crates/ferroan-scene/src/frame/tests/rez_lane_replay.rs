// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q450f's (P4.G6.4 part (b)) two bound calls through a running script: the
//! observable result of a rez that lands, the pause the pin leaves on it, the one
//! refusal the recording was missing, the name a script builds one UTF-16 unit at
//! a time rather than writing out, the two names a four-unit cut leaves behind —
//! a lone high surrogate half and a genuine U+FFFD, which the engine renders to
//! the same six bytes and the pin's lookup tells apart — the rotation holding
//! one NaN component that `RezChecked` refuses before both the distance rule and
//! the lookup, and both of the places the frame speaks a refusal —
//! `script_rez_call`'s `Stage::Refused` arm and the `Request::ScriptRezAsset`
//! arm's, which is the asset's and not the checks'.
//!
//! # What the pin does, and what is witnessable where
//!
//! `LSLSystemAPI.cs` at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`: the
//! two bodies are 6403-6407, five operands each, both delegating to
//! `RezObjectInternal` 6409 and differing in nothing but the `atRoot` flag;
//! behind them `RezChecked` 6456-6497 and the two shims `SyscallShim.cs`
//! 2198-2211 and 3869-3882, each of which pops the operands
//! last-argument-first and hands the body to `RunAsync`. `RezChecked`'s six
//! branches, in its own order: a NaN rotation shouts and costs nothing (6463), a
//! position more than 10 m out shouts and costs nothing (6466-6469), a missing
//! inventory item shouts **and sleeps 100 ms** (6472-6477), an item that is not
//! an object shouts and costs nothing (6479-6483), a rez the world refuses shouts
//! and costs nothing (6485-6494), and success sleeps **100 ms** (6496).
//!
//! The recording carries the texts and none of the pauses. `Sets/Rez.cs`'s own
//! header states that the harness's sleep counter counts reset throttles only
//! (`SchedulerHarness.cs` `ResetSleepCount`, `Program.cs` 236), so neither
//! `ScriptSleep(100)` is in `fixtures/script-oracle/script-rez.txt` and none ever
//! will be. The pauses are therefore read where they land and not where they are
//! produced: `LaneOutcome::delay_ms` becomes `host.sleep(held_id, now +
//! delay_ms, Wake::None)` in the lane step, so on a frozen clock the sleep heap
//! holds a wake at the mark, a pump sitting on the mark does not spend it, and a
//! pump past it resumes the script and its `state_entry` completes. Three readings
//! carry that and each is needed. `RunState` has two variants only — `Waiting`
//! means "idle or queued", so a session still parked inside the call answers the
//! same word as a resumed one — so the resume is witnessed by the `state_entry`
//! completion the sink is handed and not by the state. And the mark is waited for
//! and not assumed: the frame answers on its own thread, the body wakes and hands
//! the outcome back, and the thread drains it on a pass of its own, so a test that
//! read the state straight after the answer was racing all three. A body that
//! answered at once, and a lane that dropped the delay, arm no wake and time out
//! at [`rz_asleep`] rather than passing on a state word.
//!
//! What the recording does carry is compared against the recording's own bytes:
//! the fixture is read whole, its digest checked and its pin line asserted before
//! a single byte is compared, and a section is found by its own
//! `section <name>` line, the form the tool writes. Seven of the nine sources
//! below are the fixtures' own files and not retyped copies, so the script that
//! runs is the script the pin ran.
//!
//! A section's `said` list is one list in the recording and two doors here, and
//! the split is by channel: the script's own lines ride the region sink's outbox
//! and the frame's shout rides the scene-chat sink, the two being handed over by
//! two threads in an order neither side promises. Each door is settled against
//! the lines the recording put on its own channel, which keeps the claim on the
//! channel and off the interleaving.
//!
//! # The rig, and the one piece it adds
//!
//! `damage_health_replay.rs`'s: a real [`TerrainFrame`], a real script thread
//! started through the region start's own entry on a clock frozen before the
//! start, and two sinks — the region's, which carries what the script says, and
//! the frame's scene-chat sink, which carries what the frame speaks. What it
//! adds is the region's script-rez worker, which no frame test has had. The
//! production taker is `ferroan_region::script_rez_drive::spawn`, which needs an
//! `AssetClient`, a `GroupsClient` and an `EngineLayout` that this crate cannot
//! name, so a frame in a test holds a queue nothing drains and a lane body that
//! blocks on it blocks forever rather than failing. [`TerrainFrame::script_rez_inbox`]
//! is the seam: it hands the queue's one receiver to whoever takes it, and the
//! four tests below that answer a job take it and play the worker's half of one
//! job — read the item's asset, post it back through the frame's own
//! [`TerrainFrame::script_rez_asset`], forward the answer to the reply the job
//! carried — which is the same two reads the drive makes and the same arm the
//! drive answers through. What that leaves unwitnessed is the fetch itself and
//! the group-service read beside it, both `ferroan-region`'s and both covered by
//! Q450d's replay, so the split is a boundary and not a hole.
//!
//! Two of the nine sources are this replay's own and are disclosed as such. The
//! recorded `RezSource` has no statement after the call, and the success branch
//! is the one branch whose pause this file has to read off the clock, so it gains
//! one line; `llRezAtRoot`'s is the same call under the other name, because the
//! review's FIX 1 names the two declarations at `LSLSystemAPI.cs` 6403 and 6406
//! as differing in nothing but the root-placement flag and no marker test reaches
//! a body. The other seven are the recording's.

use super::*;

use crate::chat::{DEBUG_CHANNEL, DEBUG_CHAT_TYPE, ScriptChat, ScriptChatSink};
use crate::inventory_rez::RezAsset;
use crate::script_rez::{Refusal, RezJob, RezScriptStart, ScriptRezAnswer};
use ferroan_scripting::{RanEvent, RegionNote, RunState, SessionState};
use std::sync::Mutex;

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`), as the
/// recording's own first line names it.
const RZ_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The bound a settle polls under, as `derez_transfer_ownership_replay.rs`'s
/// `DTO_WAIT` is: a frame that never answers is a failure to report and not a
/// slow machine.
const RZ_WAIT: Duration = Duration::from_secs(60);

/// The gap between polls of a settle.
const RZ_POLL: Duration = Duration::from_millis(5);

/// The clock every drive in this file reads. A sleep is an absolute mark on it,
/// so a frozen clock holds a sleep the way a real one does and advancing it
/// spends it.
const RZ_BASE_MS: u64 = 5_000;

/// The owner the parcel belongs to and the prim and its items are deeded to.
const RZ_OWNER: u128 = 0x450f_0010;

/// The prim the script runs on, at the recording's own `PrimAt`
/// (`tools/script-oracle/Program.cs` 46), which is also the position the
/// recording's success section rezzes at.
const RZ_HOST: u128 = 0x450f_0001;
const RZ_AT: [f32; 3] = [12.5, 40.0, 23.0];

/// The running LSL item whose script calls, the object item it rezzes, and the
/// asset the object's document is stored under.
const RZ_CALLER_ITEM: u128 = 0x450f_0000_0000_0000_0100;
const RZ_OBJECT_ITEM: u128 = 0x450f_0000_0000_0000_0101;
const RZ_OBJECT_ASSET: u128 = 0x450f_0000_0000_0000_0102;

/// The object item's name in the eight of the eleven sections that store `box`,
/// and the name the rig's prim holds unless [`rz_frame_named`] says otherwise.
/// `pair` is the eighth section and the only one whose name holds a code point
/// outside the BMP, which is [`RZ_PAIR_ITEM_NAME`], and the tenth and eleventh
/// hold a name outside neither, which is [`RZ_LONE_ITEM_NAME`].
const RZ_ITEM_NAME: &str = "box";

/// The `pair` section's item name (Q450f): `box` and U+1F600, one code point
/// outside the BMP and therefore five UTF-16 units, the two surrogate units
/// being what `llGetSubString` hands back one at a time and what `Op_Concat`
/// (`Source/InWorldz.Phlox/VM/Interpreter.Actions.cs` 1756) rejoins. The rig's
/// object item carries it and the recording's `source items` line holds the same
/// bytes, which is the tie between the name the script copies and the name
/// `checked` looks up: neither side is allowed to name a different code point.
const RZ_PAIR_ITEM_NAME: &str = "box\u{1F600}";

/// The `lone` and `genuine` sections' item name (Q450f): `box` and U+FFFD, four
/// UTF-16 units and six UTF-8 bytes — and the same six bytes a lone high
/// surrogate renders to once the engine writes it in its three-byte form, which
/// is the whole of what the two sections say. Both store the item under it and
/// both cut four units, and they differ in the fourth unit alone: `lone` cuts a
/// literal `box` and U+1F600 and so names a half the prim does not hold, and
/// `genuine` cuts the stored name back and so names the prim's own. The
/// recording's `added` line is the only figure in the file that tells the two
/// sections apart, and [`rz_shout_line`] the only line: the shout the pin speaks
/// for a miss carries the stored name's six bytes either way, because .NET's
/// UTF-8 encoder answers a lone half with the replacement character too.
const RZ_LONE_ITEM_NAME: &str = "box\u{FFFD}";

/// The recording's own distance-refusal source: a position 20 m out in Y from
/// the prim, which `RezChecked` 6466-6469 refuses before it reads the inventory.
const RZ_FAR_SOURCE: &str =
    include_str!("../../../../../fixtures/script-oracle/script-rez-far.lsl");

/// The recording's own missing-item source, which is the other of the two
/// branches that sleep: 6472-6477 shouts the not-found text and leaves
/// `ScriptSleep(100)` on the return.
const RZ_MISSING_SOURCE: &str =
    include_str!("../../../../../fixtures/script-oracle/script-rez-missing.lsl");

/// The recording's own `RezSource`, which the `noasset` section runs: the item
/// the prim holds at a position inside the 10 m rule, so `checked` admits the
/// call and the refusal the test reads is the asset's, which is `plan`'s and not
/// one `checked` answers. Its `object_rez` handler is why the section holds two
/// `said` lines and not three — nothing was rezzed, so the post never arrives.
const RZ_NOASSET_SOURCE: &str =
    include_str!("../../../../../fixtures/script-oracle/script-rez.lsl");

/// The recording's own `pair` source, and the first of the nine whose call does
/// not write its item name out: it reads the stored name back with
/// `llGetInventoryName(INVENTORY_OBJECT, 0)`, copies it one `llGetSubString`
/// unit at a time with `+=` and hands the copy to `llRezObject`. Five UTF-16
/// units are copied as five single-unit substrings, so the six bytes the call
/// carries are two three-byte surrogate encodings side by side and not the four
/// bytes of the code point the pin's .NET string holds. The source says the unit
/// count as well, which is the pin's own figure for the copy. [`RZ_GENUINE_SOURCE`]
/// is the second, and cuts rather than copying.
const RZ_PAIR_SOURCE: &str =
    include_str!("../../../../../fixtures/script-oracle/script-rez-pair.lsl");

/// The recording's own `nan` source, and the only one whose rotation is not
/// `ZERO_ROTATION`: a four-component literal whose first component is
/// `llSqrt(-1.0)`, which `RezChecked` tests at 6463 through `RezRotationIsNaN`
/// (6530-6535) before the null host at 6464, the 10 m rule at 6466 and the
/// lookup at 6472. The NaN is made at run time and not written as a literal,
/// because LSL source carries no literal for one (`Sets/PartCamera.cs`
/// 122-131), and both engines answer the same bits for it — the pin's
/// `(float)Math.Sqrt` and the engine's own `ll_sqrt`, which runs the same
/// hardware and returns `0xffc00000` on x86-64 (`executor.cpp` 3916-3926).
const RZ_NAN_SOURCE: &str =
    include_str!("../../../../../fixtures/script-oracle/script-rez-nan.lsl");

/// The recording's own `lone` source: four units cut out of a five-unit name
/// written as a literal, so the cut ends on the high surrogate half and the call
/// carries `box`, `ED A0 BD` and six bytes in all. The item the prim holds is
/// stored under [`RZ_LONE_ITEM_NAME`], which is also six bytes and ends on the
/// same three, and the pin's ordinal comparison at 19524 tells U+D83D from
/// U+FFFD where a byte-for-byte read cannot: it answers null, and 6472-6477
/// shouts the stored name back in the refusal.
const RZ_LONE_SOURCE: &str =
    include_str!("../../../../../fixtures/script-oracle/script-rez-lone.lsl");

/// The recording's own `genuine` source, and the control the section above needs:
/// the same four-unit cut over a name read back out of the prim's inventory and
/// not written out, so the units it carries are the four the stored name has and
/// the lookup at 19524 finds it. It says the same two lines `lone` says and
/// places the object, which is what makes `lone`'s miss the unit behind the
/// fourth byte pair and not the rig, the source or the name.
const RZ_GENUINE_SOURCE: &str =
    include_str!("../../../../../fixtures/script-oracle/script-rez-genuine.lsl");

/// This replay's own success source: the recorded `RezSource`'s call with one
/// statement after it, because the success branch's 100 ms at 6496 is read here
/// off the frame's clock and a statement is how a pause is read.
const RZ_LAND_SOURCE: &str = r#"// Q450f: the recorded RezSource plus one statement after the call.
default
{
    state_entry()
    {
        llSay(0, "start");
        llRezObject("box", <12.5, 40.0, 23.0>, ZERO_VECTOR, ZERO_ROTATION, 7);
        llSay(0, "after");
    }
}
"#;

/// This replay's own `llRezAtRoot` source, the landing test's call under the
/// other name and with the same five operands. The two declarations at
/// `LSLSystemAPI.cs` 6403 and 6406 differ in nothing but the root-placement flag
/// the review's FIX 1 names, and the flag crosses on the wire the lane packs, so
/// only a running script shows it crossed: the marker test holds the two names and
/// the two ids and neither reaches a body.
const RZ_AT_ROOT_SOURCE: &str = r#"// Q450f: llRezAtRoot, the same five operands as the landing test's call.
default
{
    state_entry()
    {
        llSay(0, "start");
        llRezAtRoot("box", <12.5, 40.0, 23.0>, ZERO_VECTOR, ZERO_ROTATION, 7);
    }
}
"#;

// ── The recording ────────────────────────────────────────────────────────────

/// One section of `fixtures/script-oracle/script-rez.txt`, as the tool wrote it.
struct RzSection {
    /// Every `said` line, in the recording's order, as `(channel, bytes)`. The
    /// tool writes the channel as a decimal and the message as hex, and the
    /// shout rides here on `DEBUG_CHANNEL` like any other say, because the pin
    /// delivers it through `HostSimChat` (670-683) and not through a channel of
    /// its own.
    said: Vec<(i32, Vec<u8>)>,
    /// The section's `added` line: how many groups the run placed.
    added: usize,
    /// The section's `source items` line: the inventory the calling prim still
    /// holds at the settle, as name/asset hex pairs.
    items: Vec<Vec<u8>>,
}

/// The recording's `<name>` section, or a failure naming the section.
///
/// The fixture is read whole and its digest and its pin line checked first, as
/// `damage_health_replay.rs`'s reader does, so the bytes compared against are the
/// pinned region's own and not a copy that drifted from it. A section is found by
/// its own `section <name>` line and runs to the next one; the file holds no
/// blank lines between sections, which is why the split is on that prefix and not
/// on a paragraph.
fn rz_section(name: &str) -> RzSection {
    let bytes = include_bytes!("../../../../../fixtures/script-oracle/script-rez.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/script-rez.sha256");
    assert_eq!(
        rz_sha256(bytes),
        digest.trim(),
        "script-rez.sha256 does not cover the recording"
    );
    let text = std::str::from_utf8(bytes).expect("the recording is UTF-8");
    assert!(
        text.starts_with(&format!("pin {RZ_PIN}\n")),
        "the recording was not written at the pin this file cites"
    );
    let mut inside = false;
    let mut found = false;
    let mut said = Vec::new();
    let mut items = Vec::new();
    let mut added = None;
    for line in text.lines() {
        if let Some(section) = line.strip_prefix("section ") {
            inside = section.trim() == name;
            found |= inside;
            continue;
        }
        if !inside {
            continue;
        }
        if let Some(rest) = line.strip_prefix("said ") {
            let (channel, hex) = rest.split_once(' ').unwrap_or_else(|| {
                panic!("the recording's `{name}` said line has no channel: {line}")
            });
            let channel = channel.trim().parse::<i32>().unwrap_or_else(|error| {
                panic!("the recording's `{name}` channel is not a number: {error}")
            });
            said.push((channel, rz_unhex(hex.trim())));
        } else if let Some(count) = line.strip_prefix("added ") {
            added = Some(count.trim().parse::<usize>().unwrap_or_else(|error| {
                panic!("the recording's `{name}` added count is not a number: {error}")
            }));
        } else if let Some(rest) = line.strip_prefix("source items ") {
            for pair in rest.split_whitespace().skip(1) {
                items.push(rz_unhex(pair));
            }
        }
    }
    assert!(found, "the recording holds no `{name}` section");
    let Some(added) = added else {
        panic!("the recording's `{name}` section holds no added line");
    };
    assert!(
        !items.is_empty(),
        "the `{name}` section holds no source items line"
    );
    RzSection { said, added, items }
}

fn rz_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn rz_unhex(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the recorded bytes are not a whole number of pairs: {text}"
    );
    (0..text.len() / 2)
        .map(|index| {
            u8::from_str_radix(&text[index * 2..index * 2 + 2], 16)
                .unwrap_or_else(|error| panic!("the recorded byte is not hexadecimal: {error}"))
        })
        .collect()
}

/// The recording's says that are the script's own: every line it said on a
/// channel that is not `DEBUG_CHANNEL`.
///
/// The split is the one Ferroan's two doors make. The pin's harness hears every
/// line a run speaks and records them in one list, but in the frame a script's
/// `llSay` rides the region sink's outbox and the refusal rides the scene-chat
/// sink, and the two are handed over by two different threads in an order
/// neither side promises. Comparing one list against the recording would put a
/// claim on that interleaving; comparing each door against the lines it carried
/// puts the claim on the channel, which both sides do keep.
fn rz_script_says(section: &RzSection) -> Vec<(i32, Vec<u8>)> {
    section
        .said
        .iter()
        .filter(|(channel, _)| *channel != DEBUG_CHANNEL)
        .cloned()
        .collect()
}

/// The recording's `DEBUG_CHANNEL` line — the refusal `ShoutError` spoke
/// (659-661) — as the scene-chat sink carries it: the kind the pin's `HostSimChat`
/// speaks with, the channel, and the message's bytes as text.
///
/// A section holding no shout, or two, is a failure and not a filter: five of
/// `RezChecked`'s six branches are refusals and each of the five calls
/// `ShoutError`, and the sixth is the success at 6496, which shouts nothing, so
/// a section of a rez run that refused holds exactly one.
fn rz_shout_line(section: &RzSection) -> (u8, i32, String) {
    let shouts: Vec<&(i32, Vec<u8>)> = section
        .said
        .iter()
        .filter(|(channel, _)| *channel == DEBUG_CHANNEL)
        .collect();
    assert_eq!(
        shouts.len(),
        1,
        "the recording's section holds {} debug-channel lines and the pin shouts one",
        shouts.len()
    );
    let (channel, message) = shouts[0];
    (
        DEBUG_CHAT_TYPE,
        *channel,
        String::from_utf8_lossy(message).into_owned(),
    )
}

// ── The frame rig ────────────────────────────────────────────────────────────

/// The region ini the frame opens on, the damage replay's own: physics on, no
/// zone key, and nothing here reads a clock of its own.
fn rz_config() -> Config {
    Config::parse(
        "[Startup]\nphysics = Jolt\n\n[ClientStack.LindenUDP]\nSupportViewerObjectsCache = false\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n",
    )
    .expect("the region ini parses")
}

/// A frame holding one prim at the recording's `PrimAt`, over the parcel its
/// owner holds, with the running LSL item and the object item named
/// [`RZ_ITEM_NAME`] in it.
///
/// The parcel is not decoration: the script-rez path's `can_rez` (frame.rs
/// 19969) reads `Scene::can_rez_at_with` (28166), whose `rez_gate` (28177)
/// answers false with no parcel map at all — the guard at 28182-28184, and its
/// doc at 28175-28176 names the pin's `landdata` null at 1798 as the same
/// answer — so without one every placement refuses before it reads the asset and
/// the landing test below would read a refusal as a placement that never
/// happened. The object row is an `InventoryType.Object` under an asset id, which
/// is what `RezChecked`'s lookup and type check admit and what `FindInventoryItem`
/// (`LSLSystemAPI.cs` 19519-19527) compares ordinally.
fn rz_frame() -> TerrainFrame {
    rz_frame_named(RZ_ITEM_NAME)
}

/// [`rz_frame`] with the object item stored under `item_name`, which is the one
/// thing that separates the `pair`, `lone` and `genuine` sections from `rez`: the
/// same id, the same asset, the same position and the same call, under a name
/// holding one code point outside the BMP in `pair`'s case and a replacement
/// character in the other two.
fn rz_frame_named(item_name: &str) -> TerrainFrame {
    let map = Heightmap::from_cells(256, 256, vec![20.0; 256 * 256]);
    let mut prim = cube(RZ_HOST, RZ_AT);
    prim.parts[0].name = "Prim".to_owned();
    prim.parts[0].owner_id = Uuid::from_u128(RZ_OWNER);
    prim.parts[0].items = vec![rz_caller_item(), rz_object_item(item_name)];
    TerrainFrame::with_object_settings(
        Some(map),
        Some(crate::parcels::test_parcel_cover(
            Uuid::from_u128(RZ_OWNER),
            0,
        )),
        Arc::new(vec![prim]),
        None,
        PhysicsScaleLimits::default(),
        true,
        false,
        String::new(),
        rz_config(),
    )
    .expect("the frame opened")
}

/// The running LSL item the frame starts, as `dh_part` builds one.
fn rz_caller_item() -> crate::objects::InventoryItem {
    crate::objects::InventoryItem {
        item_id: Uuid::from_u128(RZ_CALLER_ITEM),
        inv_type: INV_TYPE_LSL,
        asset_type: ASSET_TYPE_LSL_TEXT,
        running: true,
        ..crate::xml::blank_item(0)
    }
}

/// The object item the call rezzes, as `script_rez_queue.rs`'s `object_item`
/// builds one and under the name the section stores it by.
fn rz_object_item(name: &str) -> crate::objects::InventoryItem {
    crate::objects::InventoryItem {
        item_id: Uuid::from_u128(RZ_OBJECT_ITEM),
        asset_id: Uuid::from_u128(RZ_OBJECT_ASSET),
        inv_type: crate::INV_TYPE_OBJECT,
        asset_type: crate::take::ASSET_TYPE_OBJECT,
        name: name.to_owned(),
        owner_id: Uuid::from_u128(RZ_OWNER),
        current_permissions: ferroan_types::PERM_ALL_EFFECTIVE,
        next_permissions: ferroan_types::PERM_ALL_EFFECTIVE,
        everyone_permissions: ferroan_types::PERM_ALL_EFFECTIVE,
        group_permissions: ferroan_types::PERM_ALL_EFFECTIVE,
        running: true,
        ..crate::xml::blank_item(0)
    }
}

/// The frame's own script thread, as the drives reach it.
fn rz_thread(frame: &TerrainFrame) -> Arc<ScriptThread> {
    frame
        .script_thread_handle()
        .unwrap()
        .blocking_wait()
        .unwrap()
        .expect("the frame's worker started no script thread")
}

/// Start one script through the frame's region-start entry, the entry the
/// production region start runs and the one a rezzed object's script takes, on a
/// clock already frozen at [`RZ_BASE_MS`], and hand back the thread whose
/// sessions the start held.
///
/// The freeze comes **first**, where `iw_notecard_remote_script_replay.rs`'s
/// `IwRun::open` puts it, and it is what makes the pause readable at all. A
/// session no freeze covers runs on the thread's own clock, and the thread's own
/// passes keep driving it — `set_region_clock`'s own comment (thread.rs
/// 9044-9051) says so — so a sleep the lane armed against a wall reading is
/// served in real time and the script is back on the run queue before this test
/// can read it: `Waiting` where the claim is `Sleeping`. Frozen at
/// [`RZ_BASE_MS`], the mark a return's `delay_ms` writes is
/// `RZ_BASE_MS + sleep_ms` and the session stays parked until a drive steps past
/// it. The freeze is also why the start's first drive is the one that parks: with
/// no clock set yet there is no reading for a sleep to be armed against.
///
/// The start's own readout is not the claim here, and `finished` is deliberately
/// unread. Every source in this file ends on the lane call, and the lane parks
/// the script inside `state_entry`, so the first drive answers holding the
/// session; `finished` is also false when the drive's own work bound
/// (`script.region-start-slices`, Q630a) stops it first, which is why
/// `iw_inventory_replay.rs`'s `start_li_script` reads the two flags as a pair and
/// not as a run's verdict. What this file claims is read after the start instead:
/// [`rz_asleep`] for the sleep the call owes and the mark it wrote,
/// [`rz_wait_resumed`] for the completion that proves the script ran on, and
/// [`rz_settled`] for the run's own lines, all three of which the sink and the
/// scheduler hand over on later drives.
fn rz_start(frame: &TerrainFrame, source: &str, sink: RegionSink) -> Arc<ScriptThread> {
    let thread = rz_thread(frame);
    rz_drive(&thread, RZ_BASE_MS, "the rez start");
    let request = RegionScriptItem {
        item_id: Uuid::from_u128(RZ_CALLER_ITEM),
        part_id: Uuid::from_u128(RZ_HOST),
        asset_id: Uuid::nil(),
    };
    let outcome = frame
        .start_region_script(request, source.as_bytes(), true, sink, shipped_layout())
        .expect("the region start was accepted")
        .blocking_wait()
        .expect("the region start answered");
    match outcome {
        RegionScriptOutcome::Started {
            ran_state_entry,
            says,
            ..
        } => {
            assert!(
                ran_state_entry || !says.is_empty(),
                "the rez script never entered its state and said nothing on the first drive"
            );
        }
        other => panic!("the rez script did not start: {other:?}"),
    }
    thread
}

/// One drive on the frozen clock, as `damage_health_replay.rs`'s settle does: the
/// pump runs the passes the clock admits inside this one command, so the
/// scheduler's state after it is the state at `now` and not one still being
/// worked towards.
///
/// What the drive does **not** promise is that everything a test wants to read has
/// arrived. The lane's drain is one of those passes, and a pass the thread runs on
/// its own may have run it already or may not have run it yet — which is why the
/// two readings that depend on it, [`rz_asleep`] and [`rz_wait_resumed`], poll and
/// this one does not.
fn rz_drive(thread: &ScriptThread, now: u64, what: &str) {
    let report = thread
        .set_region_clock(Some(now))
        .unwrap_or_else(|error| panic!("the {what} pump failed: {error}"));
    assert!(
        !report.capped,
        "the {what} drain hit a cap after {} passes and {} drives",
        report.passes, report.drives
    );
}

/// The caller's held session's state as the thread reads it: the run state, the
/// sleep-heap wake and the clock reading the observation was taken at.
fn rz_state(thread: &ScriptThread, what: &str) -> SessionState {
    thread
        .session_state(Uuid::from_u128(RZ_CALLER_ITEM))
        .unwrap_or_else(|error| panic!("the {what} session could not be read: {error}"))
        .unwrap_or_else(|| panic!("the {what} session is not held"))
}

/// The run state the caller's held session reads, as the pin spells it
/// (`RunState.name`).
fn rz_runstate(thread: &ScriptThread, what: &str) -> String {
    rz_state(thread, what).runstate.name().to_owned()
}

/// Wait for the held session to be asleep with the sleep heap's earliest wake at
/// `mark`, and hand back the observation.
///
/// **The wait is the claim's foundation and not a convenience**, and the first
/// version of this file did not have it: a test that answered a job and then read
/// the session assumed the lane's outcome had already reached the script thread
/// and been drained. The frame answers on its own thread, the body then wakes and
/// hands the outcome back, and the thread drains it on a pass of its own, so the
/// three are in step with nobody holding them. Read too early the session is
/// still parked inside the call — and `RunState` has two variants, `Waiting`
/// meaning "idle or queued: not in a handler and not parked in a sleep", so a
/// parked session and a resumed one answer the same word. That is not
/// hypothetical: five runs in twenty reddened on it at a host load average near
/// 40, and `--test-threads=1` reddened none in fifteen, the interference being
/// this file's own tests' threads competing for the host.
///
/// What is waited for is the stronger of the two readings: the wake the sleep
/// heap holds, which is the mark the return wrote and nothing else could put
/// there. A body that answered at once, and a lane that dropped the delay, never
/// arm a wake and time out here rather than passing on a state word.
fn rz_asleep(thread: &ScriptThread, mark: u64, what: &str) -> SessionState {
    let deadline = Instant::now() + RZ_WAIT;
    loop {
        let state = rz_state(thread, what);
        if state.runstate == RunState::Sleeping && state.wake == Some(mark) {
            return state;
        }
        if Instant::now() >= deadline {
            panic!(
                "{what}: the session read {} with wake {:?} at clock {}, and no sleep was armed at {mark}",
                state.runstate.name(),
                state.wake,
                state.now
            );
        }
        std::thread::sleep(RZ_POLL);
    }
}

/// Every say a drive handed over, in order, as `(channel, message bytes)`.
type RzSays = Arc<Mutex<Vec<(i32, Vec<u8>)>>>;

/// Every event completion a drive handed over, in the pin's order, as the event
/// and whether its handler ran to completion.
type RzRan = Arc<Mutex<Vec<(RanEvent, bool)>>>;

/// A sink handing every note to two logs, as the pin's harness keeps one list per
/// harness and reads it at the settle. A fault or a kill is reported rather than
/// swallowed: a rez that faulted would otherwise read as a rez that was quiet.
///
/// The completions are collected and not dropped, which the first version of this
/// file did. `RegionNote::Ran`'s `state_entry` completion is the one observable
/// here that tells a session **resumed** from one still parked inside the call,
/// and `RunState` cannot, having two variants — so without it "the call did not
/// pause" is a claim no reading in this file can make. A resumed handler keeps
/// the event it started, so the completion lands on the drive that finished it.
fn rz_sink() -> (RzSays, RzRan, RegionSink) {
    let log: RzSays = Arc::new(Mutex::new(Vec::new()));
    let ran: RzRan = Arc::new(Mutex::new(Vec::new()));
    let sink_log = Arc::clone(&log);
    let ran_log = Arc::clone(&ran);
    let sink: RegionSink = Box::new(move |note: RegionNote| match note {
        RegionNote::Says(says) => {
            let mut log = sink_log.lock().unwrap_or_else(|error| error.into_inner());
            for say in says {
                log.push((say.channel, say.message));
            }
        }
        RegionNote::Ran(ran) => {
            let mut log = ran_log.lock().unwrap_or_else(|error| error.into_inner());
            log.extend(ran);
        }
        RegionNote::Fault(text) => panic!("the rez drive faulted: {text}"),
        RegionNote::Killed { message } => panic!("the rez session was killed: {message}"),
    });
    (log, ran, sink)
}

/// The says the log holds, in order.
fn rz_takes(log: &RzSays) -> Vec<(i32, Vec<u8>)> {
    log.lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone()
}

/// Whether the caller's `state_entry` has been handed over as run to completion,
/// which is to say whether the script resumed and ran on past the call.
fn rz_resumed(ran: &RzRan) -> bool {
    ran.lock()
        .unwrap_or_else(|error| error.into_inner())
        .iter()
        .any(|(event, completed)| *event == RanEvent::StateEntry && *completed)
}

/// The count of completions the log holds, for a failure's own readout.
fn rz_ran_count(ran: &RzRan) -> usize {
    ran.lock().unwrap_or_else(|error| error.into_inner()).len()
}

/// Wait for the caller's `state_entry` to be handed over as run to completion.
fn rz_wait_resumed(ran: &RzRan, what: &str) {
    let deadline = Instant::now() + RZ_WAIT;
    while !rz_resumed(ran) {
        assert!(
            Instant::now() < deadline,
            "{what}: the state entry never completed, so the call never resumed the script, \
             and {} completions arrived",
            rz_ran_count(ran)
        );
        std::thread::sleep(RZ_POLL);
    }
}

/// Wait for the log to hold exactly `want`, and hand back what it holds.
///
/// The frame speaks the refusal on its own thread and this test reads the log on
/// another, so the two meet on a poll and not on an assumption; the poll is the
/// settle and its bound is [`RZ_WAIT`]. Exact equality is the claim: the pin's
/// section holds the script's own line and the shout and nothing else, so a
/// second refusal, a kill shout or a say the frame added is a difference and not
/// a tolerance.
fn rz_settled(log: &RzSays, want: &[(i32, Vec<u8>)], what: &str) -> Vec<(i32, Vec<u8>)> {
    let deadline = Instant::now() + RZ_WAIT;
    loop {
        let got = rz_takes(log);
        if got == want {
            return got;
        }
        if Instant::now() >= deadline {
            panic!(
                "{what}: the run said {} lines and the pin recorded {}: Ferroan [{}], the pin [{}]",
                got.len(),
                want.len(),
                rz_readable(&got),
                rz_readable(want)
            );
        }
        std::thread::sleep(RZ_POLL);
    }
}

fn rz_readable(says: &[(i32, Vec<u8>)]) -> String {
    says.iter()
        .map(|(channel, message)| format!("{channel} {:?}", String::from_utf8_lossy(message)))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Every chat the frame handed the scene-chat sink, in the order it handed them.
type RzChats = Arc<Mutex<Vec<ScriptChat>>>;

/// The scene-chat sink one run installs, and the list it fills.
///
/// This is the door the refusal speaks through and not the region sink above.
/// `HostSimChat` is `Scene.SimChat` (`LSLSystemAPI.cs` 670-683), the region's own
/// delivery to the viewer audience, and Ferroan's counterpart is
/// [`TerrainFrame::set_chat_sink`] (frame.rs 8324), which the region installs
/// over the audience and the listen manager. A script's `llSay` never reaches it
/// — that rides the outbox and comes back over the region sink — so the two logs
/// are the recording's two doors and not one list read twice.
fn rz_chat_sink() -> (RzChats, Arc<dyn ScriptChatSink>) {
    let chats: RzChats = Arc::new(Mutex::new(Vec::new()));
    let sink_chats = Arc::clone(&chats);
    let sink: Arc<dyn ScriptChatSink> = Arc::new(RzCollect(sink_chats));
    (chats, sink)
}

struct RzCollect(RzChats);

impl ScriptChatSink for RzCollect {
    fn deliver(&self, chat: ScriptChat) {
        self.0
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push(chat);
    }
}

/// The three fields a spoken line is compared on: the kind, the channel and the
/// cut message. The speaker's identity and pose ride beside them and
/// [`rz_spoke_from`] reads those, because they are the pin's own four arguments
/// to `SimChat` (681) and not part of the text.
fn rz_chat_line(chat: &ScriptChat) -> (u8, i32, String) {
    (chat.kind, chat.channel, chat.message.clone())
}

/// Wait for the sink to hold exactly `want` lines, and hand back what it holds.
///
/// The frame speaks the refusal on its own thread and this test reads the sink on
/// another, so the two meet on a poll and not on an assumption, under the same
/// bound [`rz_settled`] uses.
///
/// The two tests that read a *silence* — a run that landed the object must leave
/// this log empty, the success branch of the six being the one that shouts
/// nothing — do not come through here, and the reason is worth stating because
/// the obvious call looks as though it works: a poll against an empty `want`
/// ends on its first look, so it witnesses nothing about a line that has not
/// arrived yet. Those two read the lock after every drive has run, where "still
/// empty" is the claim and not a coincidence of timing.
fn rz_chats_settled(chats: &RzChats, want: &[(u8, i32, String)], what: &str) -> Vec<ScriptChat> {
    let deadline = Instant::now() + RZ_WAIT;
    loop {
        let held = chats
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .iter()
            .map(rz_chat_line)
            .collect::<Vec<_>>();
        if held == want.to_vec() {
            break;
        }
        if Instant::now() >= deadline {
            let readable = held
                .iter()
                .map(|(kind, channel, message)| format!("{kind}/{channel} {message:?}"))
                .collect::<Vec<_>>()
                .join(", ");
            panic!(
                "{what}: the scene chat holds {} lines and the pin recorded {}: Ferroan [{}], the pin [{:?}]",
                held.len(),
                want.len(),
                readable,
                want
            );
        }
        std::thread::sleep(RZ_POLL);
    }
    chats
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone()
}

/// The shout was spoken **from the calling prim**: the pin's `SimChat` carries
/// `m_host.AbsolutePosition`, `m_host.Name`, `m_host.UUID` and `false` (681), and
/// the first three are the chat's own pose and identity. A refusal spoken from
/// the region, from the script's item or from no one at all is a different
/// observable and is red here.
fn rz_spoke_from(chats: &[ScriptChat]) {
    for chat in chats {
        assert_eq!(
            chat.speaker,
            Uuid::from_u128(RZ_HOST),
            "the shout's speaker"
        );
        assert_eq!(chat.name, "Prim", "the shout carries another part's name");
        assert_eq!(chat.owner, Uuid::from_u128(RZ_OWNER), "the shout's owner");
        assert_eq!(chat.position, RZ_AT, "the shout carries another position");
    }
}

/// Nothing was placed, from both sides the scene and the queue can show it: the
/// job never reached the region's worker, and the calling prim still holds every
/// item it held before the call, which is the recording's own `source items` line
/// read from the other side.
///
/// The group count is not the witness and was not one. `StoredScene::groups` is
/// the list the frame opened on — an `Arc<Vec<ObjectGroup>>`, stored_scene.rs
/// 2516 — and a placement writes the runtime layer beside it, so that count does
/// not move for a rez that landed either. The door that does is
/// `StoredScene::root_of_uuid`, whose runtime branch exists for exactly this: its
/// own comment at 4852-4854 names `admit` as the uuid map's only insert.
fn rz_placed_nothing(frame: &TerrainFrame, inbox: &mut ScriptRezQueue, what: &str) {
    assert!(
        inbox.try_recv().is_err(),
        "{what}: the call reached the region's rez queue, and a refusal returns before World.RezObject"
    );
    let host = frame
        .objects
        .local_id_of_uuid(Uuid::from_u128(RZ_HOST))
        .expect("the calling prim is in the scene");
    let (part, _) = frame
        .objects
        .parts_of(host)
        .expect("the scene holds no part under the calling prim");
    assert_eq!(
        part.items.len(),
        2,
        "{what}: the refusal took an item out of the prim, and the recording's source items line still holds two"
    );
}

/// The scene holds what the answer says it rezzed, read through the door that
/// sees a part this session placed.
fn rz_placed_one(frame: &TerrainFrame, root: Uuid, what: &str) {
    let local = frame
        .objects
        .root_of_uuid(root)
        .unwrap_or_else(|| panic!("{what}: the placed group's root {root} is not in the scene"));
    let (part, group_root) = frame
        .objects
        .parts_of(local)
        .unwrap_or_else(|| panic!("{what}: the scene holds no part under root {root}"));
    assert_eq!(
        part.uuid, root,
        "{what}: the part under that root is another"
    );
    assert_eq!(
        group_root.uuid, root,
        "{what}: the group's root is another part than the one the answer named"
    );
}

// ── The worker's half ────────────────────────────────────────────────────────

/// The object document the worker hands back: the pin's own plain
/// `<SceneObjectGroup>`, the asset `case`'s C# rez read (`fixtures/rez/cases.json`),
/// taken the way `script_rez_queue.rs` takes it, so the plan reads what the C#
/// region read and not what Ferroan's writer would.
fn rz_pin_asset(case: &str) -> RezAsset {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../../../../../fixtures/rez/cases.json"))
            .expect("the rez fixture is JSON");
    let recorded = fixture["cases"]
        .as_array()
        .expect("the fixture holds a case list")
        .iter()
        .find(|entry| entry["input"]["name"].as_str() == Some(case))
        .unwrap_or_else(|| panic!("the fixture holds no {case} case"));
    let key = recorded["expected"]["asset"]
        .as_str()
        .unwrap_or_else(|| panic!("{case} recorded no asset key"));
    let asset = &fixture["assets"][key];
    let mut data = asset["xml"]
        .as_str()
        .unwrap_or_else(|| panic!("{key}: the asset holds no xml"))
        .to_owned()
        .into_bytes();
    if asset["nul"].as_bool().expect("the asset's nul flag") {
        data.push(0);
    }
    RezAsset::Data(data)
}

/// The queue's one receiver, taken out of the frame the way the region's worker
/// takes it (`ferroan_region::script_rez_drive::spawn`'s second argument).
fn rz_inbox(frame: &TerrainFrame) -> ScriptRezQueue {
    frame
        .script_rez_inbox()
        .expect("the frame handed its script-rez queue to no one yet")
}

/// One job off the queue, polled rather than awaited: the frame thread admits the
/// call before this test can ask, and a blocking receive on a channel nothing has
/// filled is a hang and not a wait.
fn rz_take_one(
    inbox: &mut ScriptRezQueue,
    what: &str,
) -> (RezJob, tokio::sync::oneshot::Sender<ScriptRezAnswer>) {
    let deadline = Instant::now() + RZ_WAIT;
    loop {
        if let Ok(slot) = inbox.try_recv() {
            return slot;
        }
        assert!(
            Instant::now() < deadline,
            "{what}: the frame admitted no script-rez job"
        );
        std::thread::sleep(RZ_POLL);
    }
}

/// Answer one job the way the region's worker does, and hand back the job the
/// worker took, the frame's answer and the hand-off it sent after it.
///
/// The job comes back because its fields are the call's own operands where the
/// lane packed them, and the answer is the frame's because the placement, the
/// refusal and the sleep are all the frame's to decide: `roots` is what the scene
/// holds afterwards, `refusal` is what `script_rez_place` refused with and
/// `sleep_ms` the pause the call owes.
///
/// The reply the job carried is forwarded **last**, so the lane body stays parked
/// until this test has read what came back; that is also why the pause can be
/// read at all, because the drain that turns `sleep_ms` into a sleep is a pass at
/// the frozen clock and not the frame's.
///
/// The asset is the caller's and not fixed here, because the one refusal this
/// file's second shout site produces is the asset's: [`RezAsset::Missing`] is the
/// pin's `GetRezReadySceneObjects` answering false, which `plan` returns `None`
/// for at its first arm and which `script_rez_place` answers
/// [`Refusal::RezFailed`] — the recording's own `noasset` section.
fn rz_answer_one(
    frame: &TerrainFrame,
    inbox: &mut ScriptRezQueue,
    asset: RezAsset,
    what: &str,
) -> (RezJob, ScriptRezAnswer, RezScriptStart) {
    let (job, reply) = rz_take_one(inbox, what);
    let (scripts_tx, scripts_rx) = tokio::sync::oneshot::channel();
    let (answer_tx, answer_rx) = tokio::sync::oneshot::channel();
    frame
        .script_rez_asset(job.clone(), answer_tx, asset, BTreeMap::new(), scripts_tx)
        .expect("the frame is running");
    let answer = answer_rx
        .blocking_recv()
        .expect("the frame did not answer the placement");
    let hand_off = scripts_rx
        .blocking_recv()
        .expect("the frame did not hand over the placed scripts");
    let _ = reply.send(answer.clone());
    (job, answer, hand_off)
}

// ── The tests ────────────────────────────────────────────────────────────────

/// The review's FIX 2, replayed through the bound call: a position more than 10 m
/// from the calling prim, against the recording's own `far` section.
///
/// Everything read here is the pin's. The says are the recording's line for line —
/// the script's `start` and one shout on `DEBUG_CHANNEL` — so a port that shouted
/// a different text, or that shouted the position-quoting text of 6492-6493
/// instead, is red here and not merely different. The shout is the pin's distance
/// text under the `Script error: ` prefix `ShoutError` (659-661) puts on it,
/// written out rather than read from the constant the code under test defines.
/// Nothing reached the queue and the scene holds no new group, because 6469
/// returns before `World.RezObject` and before `FindInventoryItem` both, and the
/// recording's `added 0` with its `source items` still holding `box` is the same
/// zero from the other side. And the call did not pause: 6469 returns before the
/// `ScriptSleep(100)` at 6476, so the body's `delay_ms` is 0, the lane enqueues
/// the session instead of sleeping it, and its `state_entry` completes with no
/// wake ever armed — the missing-item test below reading 6476 the other way.
/// `far` is not the only refusal that leaves no pause — of the five,
/// 6463's, 6483's and 6494's returns sit before 6476 too, and the missing item
/// and the success are the two that leave one — and the claim here is not that it
/// is. It is that the recording now holds a refusal that resumes at once beside
/// the one that waits, stopped at 6469 by an item name the prim does hold, which
/// no section held before. A third review run narrowed the sentence that followed
/// it. That sentence said a port which read the inventory first would rez the
/// object the pin refuses and differ on `added`, and that is too strong: an
/// implementation could find the item, *then* test the distance, and speak these
/// same two lines, because both orders refuse. What `far` establishes is the
/// observable refusal for an item the prim holds beyond 10 m, and not the order
/// of the two checks — a recording witnesses the lines a run spoke, and two
/// orders that speak the same lines are one recording.
#[test]
fn the_over_distance_rez_says_what_the_recording_says_places_nothing_and_pauses_nothing() {
    let recorded = rz_section("far");
    assert_eq!(
        recorded.added, 0,
        "the recording's far section placed {} groups",
        recorded.added
    );
    assert_eq!(
        recorded.said.len(),
        2,
        "the recording's far section said {} lines, not the script's and the shout",
        recorded.said.len()
    );
    assert_eq!(
        recorded.items,
        vec![b"box".to_vec(), b"script1".to_vec()],
        "the recording's far section no longer holds the item in the prim"
    );
    let shout = recorded
        .said
        .iter()
        .find(|(channel, _)| *channel == DEBUG_CHANNEL)
        .unwrap_or_else(|| panic!("the far section holds no debug-channel shout"));
    assert_eq!(
        shout.1,
        b"Script error: Unable to create requested object. Position exceeds 10m distance limit."
            .to_vec(),
        "the recording's far shout is not `ShoutError`'s prefix over the 10 m text (6468, 659-661)"
    );
    assert_eq!(
        Refusal::Distance.error("box", "Prim", [12.5, 60.0, 23.0]),
        Some("Unable to create requested object. Position exceeds 10m distance limit.".to_owned()),
        "the pin's distance text moved, and the recording's far section is stale"
    );
    assert_eq!(
        Refusal::Distance.sleep_ms(),
        0,
        "6469 returns before the ScriptSleep at 6476"
    );

    let frame = rz_frame();
    let mut inbox = rz_inbox(&frame);
    let (chats, chat_sink) = rz_chat_sink();
    frame
        .set_chat_sink(Some(chat_sink))
        .expect("the frame is running")
        .blocking_wait()
        .expect("the scene-chat sink was not installed");
    let (log, ran, sink) = rz_sink();
    let thread = rz_start(&frame, RZ_FAR_SOURCE, sink);

    // The recording's two doors, each against the lines it carried: the script's
    // own say over the region sink and the shout over the scene-chat sink.
    rz_settled(&log, &rz_script_says(&recorded), "the over-distance rez");
    let shouted = rz_chats_settled(&chats, &[rz_shout_line(&recorded)], "the over-distance rez");
    rz_spoke_from(&shouted);

    // Zero placements, from both sides the scene and the queue can show it.
    rz_placed_nothing(&frame, &mut inbox, "the over-distance rez");

    // And the absence of the pause, whose witness is the completion and not the
    // state word: `RunState` has two variants, so a session still parked inside
    // the call reads `Waiting` exactly as a resumed one does. A `state_entry`
    // completion with no wake ever armed is the claim — 6469 returns before the
    // `ScriptSleep(100)` at 6476, so the body's `delay_ms` is 0, the lane
    // enqueues the session instead of sleeping it, and the script runs to the end
    // of its state.
    rz_drive(&thread, RZ_BASE_MS, "the over-distance rez");
    rz_wait_resumed(&ran, "the over-distance rez");
    assert_eq!(
        rz_state(&thread, "the over-distance rez").wake,
        None,
        "the over-distance call armed a sleep, and 6469 returns before the ScriptSleep at 6476"
    );
    assert_eq!(
        rz_runstate(&thread, "the over-distance rez"),
        RunState::Waiting.name(),
        "the resumed session is not on the run queue"
    );
}

/// The other branch that sleeps, on the recording's own source: a missing
/// inventory item shouts the not-found text and leaves `ScriptSleep(100)` on the
/// return at 6476, which is the pause the success branch carries and the one no
/// recording can show.
///
/// The says are the recording's `missing` section line for line, so the text and
/// the pause are witnessed on one run and not on two. The pause is then read off
/// the clock: the session is parked on the mark and the drive that spends it
/// leaves it `Waiting`, and a body that answered at once — or a lane that dropped
/// `sleep_ms` — reads `Waiting` on the first drive and is red here.
#[test]
fn the_missing_item_rez_says_what_the_recording_says_and_pauses_for_the_pins_hundred_milliseconds()
{
    let recorded = rz_section("missing");
    assert_eq!(
        recorded.added, 0,
        "the missing section placed {} groups",
        recorded.added
    );

    let frame = rz_frame();
    let mut inbox = rz_inbox(&frame);
    let (chats, chat_sink) = rz_chat_sink();
    frame
        .set_chat_sink(Some(chat_sink))
        .expect("the frame is running")
        .blocking_wait()
        .expect("the scene-chat sink was not installed");
    let (log, ran, sink) = rz_sink();
    let thread = rz_start(&frame, RZ_MISSING_SOURCE, sink);

    rz_settled(&log, &rz_script_says(&recorded), "the missing-item rez");
    let shouted = rz_chats_settled(&chats, &[rz_shout_line(&recorded)], "the missing-item rez");
    rz_spoke_from(&shouted);
    rz_placed_nothing(&frame, &mut inbox, "the missing-item rez");

    // The pause, with its mark waited for and not assumed: `rz_asleep` holds
    // until the sleep heap carries a wake at `RZ_BASE_MS + 100`, which is 6476's
    // `ScriptSleep(100)` read as a mark on the frame's clock and not as the
    // constant the code under test defines. A pump sitting on the mark does not
    // spend it and the state entry has not completed; a pump past it does both.
    rz_asleep(&thread, RZ_BASE_MS + 100, "the missing-item rez");
    rz_drive(&thread, RZ_BASE_MS, "the missing-item rez");
    assert_eq!(
        rz_runstate(&thread, "the missing-item rez"),
        RunState::Sleeping.name(),
        "a pump at the mark spent a sleep whose wake is 100 ms past it"
    );
    assert!(
        !rz_resumed(&ran),
        "the state entry completed inside a 100 ms sleep, and 6476 leaves the pause on it"
    );
    rz_drive(&thread, RZ_BASE_MS + 150, "the missing-item rez");
    rz_wait_resumed(&ran, "the missing-item rez");
    assert_eq!(
        rz_runstate(&thread, "the missing-item rez"),
        RunState::Waiting.name(),
        "the session is still parked 150 ms past a 100 ms sleep"
    );
}

/// The review's FIX 1, on the one branch of the six that is not a refusal: the
/// call reaches the scene's rez path, the object lands, and the call carries the
/// pin's 100 ms.
///
/// The observable result is the frame's own answer and not a counter. The job
/// carries the operands the script named, `roots` holds what `script_rez_place`
/// placed and the scene holds it afterwards, `refusal` is `None`, and `sleep_ms`
/// is the `ScriptSleep(100)` at 6496 — read as the pin's literal rather than as
/// the constant the code under test defines, as `script_rez_queue.rs`'s own
/// placement test reads it.
///
/// The pause is read on the frame's clock for the reason the file's header gives:
/// no recording carries it. The sleep heap carries a wake at `RZ_BASE_MS + 100`,
/// which is 6496's hundred milliseconds read as a mark on the clock and not as the
/// constant the assertion above names; a pump at the mark leaves the session
/// asleep, the statement after the call unsaid and the state entry uncompleted;
/// and a pump past it resumes all three.
#[test]
fn the_rez_lands_the_object_and_the_call_pauses_for_the_pins_hundred_milliseconds() {
    let frame = rz_frame();
    let mut inbox = rz_inbox(&frame);
    let (chats, chat_sink) = rz_chat_sink();
    frame
        .set_chat_sink(Some(chat_sink))
        .expect("the frame is running")
        .blocking_wait()
        .expect("the scene-chat sink was not installed");
    let (log, ran, sink) = rz_sink();
    let thread = rz_start(&frame, RZ_LAND_SOURCE, sink);

    let (job, answer, hand_off) = rz_answer_one(
        &frame,
        &mut inbox,
        rz_pin_asset("took-single"),
        "the landing rez",
    );

    // The operands, as the wire carried them and as the script named them.
    assert_eq!(job.item.name, "box", "the job did not carry the item");
    assert_eq!(
        job.item.id,
        Uuid::from_u128(RZ_OBJECT_ITEM),
        "the job resolved another item"
    );
    assert_eq!(job.position, RZ_AT, "the job did not carry the position");
    assert_eq!(job.velocity, [0.0; 3], "the job did not carry the velocity");
    assert_eq!(
        job.rotation,
        [0.0, 0.0, 0.0, 1.0],
        "the job did not carry the rotation"
    );
    assert_eq!(job.parameter, 7, "the job did not carry the parameter");
    assert!(
        !job.at_root,
        "llRezObject is the false arm of the flag (6403-6404)"
    );
    assert_eq!(
        job.caller,
        SceneOwner::Part(Uuid::from_u128(RZ_HOST)),
        "the job did not carry the part the script runs on"
    );

    // The observable result: one group placed, no refusal, and the pin's sleep.
    assert!(
        answer.rezzed(),
        "the placement refused: {:?} / {:?}",
        answer.refusal,
        answer.error
    );
    assert_eq!(
        answer.roots.len(),
        1,
        "the placement landed {} groups",
        answer.roots.len()
    );
    assert_eq!(
        answer.sleep_ms, 100,
        "6496 sleeps 100 ms on success and the answer carries {}",
        answer.sleep_ms
    );
    assert_eq!(
        hand_off.start_parameter, 7,
        "the hand-off did not carry the call's parameter (3472)"
    );
    assert!(
        hand_off.is_empty(),
        "the recorded object stores no LSL item, and the hand-off carries {}",
        hand_off.scripts.len()
    );

    // The scene holds it, read through the door that sees a part this session
    // placed, and the queue is empty behind it.
    rz_placed_one(&frame, answer.roots[0], "the landing rez");
    assert!(inbox.try_recv().is_err(), "the queue holds a second job");

    // The pause, on the clock, with its mark waited for and not assumed — see
    // `rz_asleep` for why the wait is the claim's foundation. The answer's own
    // `sleep_ms` is the frame's figure and the wake is the mark the lane wrote,
    // and the two are read apart so a body that dropped the delay in crossing is
    // red here and not merely different.
    rz_asleep(&thread, RZ_BASE_MS + 100, "the landing rez");
    rz_drive(&thread, RZ_BASE_MS, "the landing rez");
    assert_eq!(
        rz_runstate(&thread, "the landing rez"),
        RunState::Sleeping.name(),
        "a pump at the mark spent a sleep whose wake is 100 ms past it"
    );
    assert!(
        !rz_resumed(&ran),
        "the state entry completed inside a 100 ms sleep, and 6496 leaves the pause on it"
    );
    assert!(
        !rz_takes(&log)
            .iter()
            .any(|(_, message)| message.as_slice() == b"after"),
        "the statement after the call ran before the pause ended"
    );

    // Past the mark the session is back, the state entry has completed and the
    // statement has run.
    rz_drive(&thread, RZ_BASE_MS + 150, "the landing rez");
    rz_wait_resumed(&ran, "the landing rez");
    assert_eq!(
        rz_runstate(&thread, "the landing rez"),
        RunState::Waiting.name(),
        "the session is still parked 150 ms past a 100 ms sleep"
    );
    assert!(
        rz_takes(&log)
            .iter()
            .any(|(_, message)| message.as_slice() == b"after"),
        "the statement after the call never ran"
    );

    // And the success branch shouts nothing. Of the six branches only the five
    // refusals call `ShoutError` (659-662), so a run that landed the object leaves
    // the scene-chat sink empty through every drive, and a port that shouted the
    // refusal text on a success — or shouted an empty line for one — is red here.
    let spoke = chats.lock().unwrap_or_else(|error| error.into_inner());
    assert!(
        spoke.is_empty(),
        "the landing rez spoke {} lines to the scene chat, and the success branch of the six shouts nothing",
        spoke.len()
    );
}

/// The review's FIX 1 on the second of the two names: `llRezAtRoot` reaches the
/// scene's rez path carrying the opposite flag, lands the same object and carries
/// the same pause.
///
/// The flag is the whole of the difference between the two calls. Both delegate to
/// `RezObjectInternal` (`LSLSystemAPI.cs` 6409) and differ in nothing but the
/// `atRoot` value the declarations at 6403 and 6406 pass, and that value moves the
/// position only for a group of more than one prim (`Scene.Inventory.cs`
/// 3376-3420), which the scene cannot add after startup — so the placement is the
/// landing test's and the witness is the job's own field. A binding registered
/// under the wrong name, or a factory seating one `at_root` for both arms, is red
/// here and green under every marker and registration test in the crate, none of
/// which reaches a body.
#[test]
fn the_at_root_call_carries_the_opposite_flag_and_lands_the_same_object() {
    let frame = rz_frame();
    let mut inbox = rz_inbox(&frame);
    let (chats, chat_sink) = rz_chat_sink();
    frame
        .set_chat_sink(Some(chat_sink))
        .expect("the frame is running")
        .blocking_wait()
        .expect("the scene-chat sink was not installed");
    let (log, ran, sink) = rz_sink();
    let thread = rz_start(&frame, RZ_AT_ROOT_SOURCE, sink);

    let (job, answer, _) = rz_answer_one(
        &frame,
        &mut inbox,
        rz_pin_asset("took-single"),
        "the at-root rez",
    );

    assert!(
        job.at_root,
        "llRezAtRoot did not carry the flag the declaration at 6406 passes, and llRezObject's arm answered for it"
    );
    assert_eq!(
        job.item.name, "box",
        "the at-root job did not carry the item the script named"
    );
    assert_eq!(
        job.position, RZ_AT,
        "the at-root job did not carry the position"
    );
    assert_eq!(
        job.parameter, 7,
        "the at-root job did not carry the parameter"
    );
    assert!(
        answer.rezzed(),
        "the at-root placement refused: {:?} / {:?}",
        answer.refusal,
        answer.error
    );
    assert_eq!(
        answer.sleep_ms, 100,
        "6496 leaves the sleep on the at-root arm too"
    );
    rz_placed_one(&frame, answer.roots[0], "the at-root rez");
    assert!(inbox.try_recv().is_err(), "the queue holds a second job");

    // The script ran and said its one line, and the run spoke nothing else.
    rz_settled(&log, &[(0, b"start".to_vec())], "the at-root rez");

    // The pause, on the clock the landing test reads it on, with the mark waited
    // for and not assumed for the reason `rz_asleep` gives.
    rz_asleep(&thread, RZ_BASE_MS + 100, "the at-root rez");
    rz_drive(&thread, RZ_BASE_MS, "the at-root rez");
    assert_eq!(
        rz_runstate(&thread, "the at-root rez"),
        RunState::Sleeping.name(),
        "a pump at the mark spent a sleep whose wake is 100 ms past it"
    );
    assert!(
        !rz_resumed(&ran),
        "the state entry completed inside a 100 ms sleep, and 6496 leaves the pause on it"
    );
    rz_drive(&thread, RZ_BASE_MS + 150, "the at-root rez");
    rz_wait_resumed(&ran, "the at-root rez");
    assert_eq!(
        rz_runstate(&thread, "the at-root rez"),
        RunState::Waiting.name(),
        "the session is still parked 150 ms past a 100 ms sleep"
    );

    let spoke = chats.lock().unwrap_or_else(|error| error.into_inner());
    assert!(
        spoke.is_empty(),
        "the at-root rez spoke {} lines to the scene chat, and the success branch of the six shouts nothing",
        spoke.len()
    );
}

/// The second of the two places a refusal is produced, and the one the row's own
/// tests left unexercised: a job the frame admitted, whose **asset** refuses.
///
/// `script_rez_call`'s `Stage::Refused` arm is the first shout site and the
/// `far` test above drives it. This one is the `Request::ScriptRezAsset` arm, and
/// the cases in `script_rez_queue.rs` that reach it hold a bare `Scene` with no
/// chat sink and read `answer.error` alone — so a frame that placed nothing and
/// said nothing would leave them green. The recording already carries this case:
/// `noasset` is the pin's `GetRezReadySceneObjects` answering false
/// (`SceneObjectPartInventory.cs` 1241-1254), `Scene.RezObject` returning null at
/// 3354-3355 and the 6490-6495 shout — the one refusal text of the five that
/// quotes a position, `(int)Math.Round` of each coordinate joined by a bare
/// comma — and `RezAsset::Missing` is `plan`'s first arm, so the same observable
/// is driven through the same arm the production worker answers through.
///
/// The text is the recording's and not the constant's. The literal below is the
/// fixture's own claim that those bytes are 6492-6493's shape, written out
/// separately so a change to `Refusal::error` that moved the text would be red
/// against the recording rather than merely different from a second copy of
/// itself.
#[test]
fn the_placement_refusal_is_spoken_from_the_calling_prim_and_the_recording_holds_it() {
    let recorded = rz_section("noasset");
    assert_eq!(
        recorded.added, 0,
        "the recording's noasset section placed {} groups",
        recorded.added
    );
    assert_eq!(
        rz_shout_line(&recorded),
        (
            DEBUG_CHAT_TYPE,
            DEBUG_CHANNEL,
            "Script error: Object 'Prim' is unable to create object 'box' at <12,40,23>. The object failed to rez"
                .to_owned()
        ),
        "the recording's noasset shout is not 6492-6493's text under `ShoutError`'s prefix"
    );

    let frame = rz_frame();
    let mut inbox = rz_inbox(&frame);
    let (chats, chat_sink) = rz_chat_sink();
    frame
        .set_chat_sink(Some(chat_sink))
        .expect("the frame is running")
        .blocking_wait()
        .expect("the scene-chat sink was not installed");
    let (log, ran, sink) = rz_sink();
    let thread = rz_start(&frame, RZ_NOASSET_SOURCE, sink);

    let (job, answer, _) = rz_answer_one(
        &frame,
        &mut inbox,
        RezAsset::Missing,
        "the placement refusal",
    );

    assert_eq!(
        job.item.name, "box",
        "the admitted job did not carry the item the script named"
    );
    assert!(
        !answer.rezzed(),
        "the placement rezzed something the recording holds as nothing"
    );
    assert_eq!(
        answer.refusal,
        Some(Refusal::RezFailed),
        "the asset refusal is not the pin's null at 3354-3355"
    );
    assert_eq!(
        answer.sleep_ms, 0,
        "6494's refusal sleeps nothing: only 6476 and 6496 leave a pause"
    );

    // The shout is in the sink **before** the reply this test is holding, and
    // that is the arm's order and not a poll's: `speak_script_rez_refusal` runs
    // at frame.rs 17699 and `reply.send(answer)` at 17716, on one thread, so a
    // read of the sink after `rz_answer_one` returns is a read after both. A
    // frame that spoke after answering, or not at all, is red here rather than
    // merely late, which is the claim `script_rez_queue.rs` cannot make.
    let held = chats
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone();
    let spoke: Vec<(u8, i32, String)> = held.iter().map(rz_chat_line).collect();
    assert_eq!(
        spoke,
        vec![rz_shout_line(&recorded)],
        "the placement refusal was not spoken before the reply this test holds"
    );
    rz_spoke_from(&held);

    // The script's own line, and nothing else over the region sink: nothing was
    // rezzed, so the source's `object_rez` handler never fired and the section
    // holds the two lines the pin recorded.
    rz_settled(&log, &rz_script_says(&recorded), "the placement refusal");

    rz_placed_nothing(&frame, &mut inbox, "the placement refusal");

    // The refusal resumed the script without a pause, which is what 6494 shares
    // with 6469 and differs from 6476: the completion arrives and no wake was
    // ever armed. Read off the completion and not off the state word, for the
    // reason `rz_asleep`'s own comment gives.
    rz_drive(&thread, RZ_BASE_MS, "the placement refusal");
    rz_wait_resumed(&ran, "the placement refusal");
    assert_eq!(
        rz_state(&thread, "the placement refusal").wake,
        None,
        "the asset refusal armed a sleep, and 6494 returns before the ScriptSleep at 6476"
    );
}

/// The review's FIX, replayed through the bound call: the item is in the prim
/// under a name holding one code point outside the BMP, the script never writes
/// that name out, and the object lands.
///
/// The pin's half of the crossing is `ConvToString` (`SyscallShim.cs` 53-58),
/// whose first arm is `if (o is string s) return s;` — the shim converts nothing
/// because the engine's stack already holds the argument as one .NET string, five
/// `char`s for `box` and U+1F600. The script rebuilds that string from its own
/// units instead of naming it: `llGetInventoryName` (`LSLSystemAPI.cs`
/// 5373-5377) reads the stored name, `llStringLength` counts it in units, and
/// each `llGetSubString(source, i, i)` yields one, so five concatenations produce
/// the copy and the two surrogate units are two of them. `Op_Concat`
/// (`Interpreter.Actions.cs` 1756) is what rejoins the pair and `FindInventoryItem`
/// 19524 what compares the rejoined name against the inventory, so the run places
/// the object and the recording holds `added 1`, the rezzed root named with the
/// bytes `GetRezReadySceneObjects` 1277 copies out of the item, the item still in
/// the prim, and `units 5` — the pin's own figure for the copy.
///
/// Ferroan's engine holds the same string as bytes and writes each unit in the
/// three-byte form, so the copy arrives as six bytes where the pin holds four and
/// `text_arg` (`frame/scene_rez_object.rs`) is where the two meet. A lossy read
/// alone answers each of those six bytes with a replacement character of its
/// own — `ED` is a three-byte lead only with a second byte in `80..=9F`, so
/// every byte of the form is its own invalid part and not one per unit — and the
/// shout the unfixed run spoke held `box` and six U+FFFD, measured. `checked`
/// does not find the item, and the call takes 6472-6477's branch: the same
/// refusal the `missing` test above reads for a name nobody holds, spoken for a
/// name the prim does hold. **Where that fails is `rz_answer_one` and not the
/// assertion below it** — a refusal returns before `World.RezObject`, so no job
/// ever reaches the queue and the wait ends at its own bound with "the frame
/// admitted no script-rez job". The assertions after it are the claim the fixed
/// decode makes; the refusal's own text and pause are `missing`'s and `far`'s
/// claims and are not restated here.
///
/// The recording's `source items` line is the tie that keeps the two sides from
/// drifting: the rig's item carries [`RZ_PAIR_ITEM_NAME`] and the pin stored the
/// same bytes, so a name changed on one side alone is red on that line before any
/// lookup runs.
#[test]
fn the_name_copied_one_unit_at_a_time_rezzes_the_item_the_prim_holds() {
    let recorded = rz_section("pair");
    assert_eq!(
        recorded.added, 1,
        "the recording's pair section placed {} groups",
        recorded.added
    );
    assert_eq!(
        recorded.items,
        vec![RZ_PAIR_ITEM_NAME.as_bytes().to_vec(), b"script1".to_vec()],
        "the recording's pair section does not hold the item the rig stores under the same name"
    );
    assert!(
        !recorded
            .said
            .iter()
            .any(|(channel, _)| *channel == DEBUG_CHANNEL),
        "the recording's pair section holds a shout, and a success branch of the six shouts nothing"
    );

    let frame = rz_frame_named(RZ_PAIR_ITEM_NAME);
    let mut inbox = rz_inbox(&frame);
    let (chats, chat_sink) = rz_chat_sink();
    frame
        .set_chat_sink(Some(chat_sink))
        .expect("the frame is running")
        .blocking_wait()
        .expect("the scene-chat sink was not installed");
    let (log, _ran, sink) = rz_sink();
    let _thread = rz_start(&frame, RZ_PAIR_SOURCE, sink);

    // The script's own two lines, the recording's and not retyped: the marker and
    // the unit count. `llStringLength` counts UTF-16 units, so the pin's figure
    // is five for a name of four code points and seven UTF-8 bytes, and a port
    // that counted code points says four here or bytes says seven — red on this
    // line and not somewhere downstream of the rez.
    rz_settled(&log, &rz_script_says(&recorded), "the pair rez");

    let (job, answer, _) = rz_answer_one(
        &frame,
        &mut inbox,
        rz_pin_asset("took-single"),
        "the pair rez",
    );

    // The name as the wire carried it and as the script built it, beside the item
    // it resolved to: the FIX's own claim is that six bytes in, the code point
    // out, and that the item the copy names is the item the prim holds.
    assert_eq!(
        job.item.name, RZ_PAIR_ITEM_NAME,
        "the job did not carry the item under the name the script copied"
    );
    assert_eq!(
        job.item.id,
        Uuid::from_u128(RZ_OBJECT_ITEM),
        "the job resolved another item than the one the copy names"
    );
    assert_eq!(
        job.position, RZ_AT,
        "the job did not carry the position the recording rezzes at"
    );
    assert_eq!(job.parameter, 7, "the job did not carry the parameter");
    assert!(
        answer.rezzed(),
        "the placement refused: {:?} / {:?}",
        answer.refusal,
        answer.error
    );
    assert_eq!(
        answer.sleep_ms, 100,
        "6496 sleeps 100 ms on success; the clock read of that pause is the landing test's and is not restated here"
    );
    rz_placed_one(&frame, answer.roots[0], "the pair rez");
    assert!(inbox.try_recv().is_err(), "the queue holds a second job");

    // The success branch shouts nothing, so the sink is still empty — which is
    // also where an unfixed decode would leave its not-found line, read here
    // after the reply and not on a poll, for the reason `rz_chats_settled`'s doc
    // gives about a poll against an empty `want`.
    let spoke = chats.lock().unwrap_or_else(|error| error.into_inner());
    assert!(
        spoke.is_empty(),
        "the pair rez spoke {} lines to the scene chat: {:?}",
        spoke.len(),
        spoke.iter().map(rz_chat_line).collect::<Vec<_>>()
    );
}

/// The rotation the pin refuses first, on the recording's own `nan` section: a
/// rotation holding one NaN component, against an item the prim holds at the
/// position the prim stands on.
///
/// Everything read here is the pin's and the recording's. The says are the
/// recording's line for line — the script's `start` and one shout on
/// `DEBUG_CHANNEL` — and the shout is the pin's 6533 text under the
/// `Script error: ` prefix `ShoutError` (659-661) puts on it, written out rather
/// than read from the constant the code under test defines, so a port that
/// shouted 6468's distance text or 6475's not-found text instead is red here and
/// not merely different. `RezRotationIsNaN` 6530-6535 answers a rotation with
/// the position text, which is the pin's own and not a slip this row corrects;
/// its text is the one of the five refusal texts that names no item, no group and
/// no position, 6468's being the other.
///
/// **What the section adds is the branch, and the crossing with it.** The
/// over-distance test above is also a refusal that leaves no pause, but its item
/// is 20 m out, so 6469 refuses whatever order the two checks run in and the
/// rotation never matters. Here the position is the prim's own, so 6466's rule is
/// satisfied at zero distance, and the name is the one the prim holds, so 6472's
/// lookup is satisfied too, and 6463 is the only gate left that can refuse. A port
/// that turned the NaN into a number on the way through — `rotation_arg`
/// narrowing a component, or the wire carrying one — would answer the success
/// branch's own path and reach `World.RezObject` at 6485, and the frame would
/// admit the call into the region's queue instead of answering it. That is what
/// `rz_placed_nothing`'s first assertion shows, the queue holding nothing, and the
/// shout is the second: a call admitted and queued is a call nobody spoke for, so
/// `rz_chats_settled` waits out its bound on a line that never comes. Neither is a
/// difference to be read; both are the branch going missing.
///
/// The NaN is the tree's own route to one and not a literal: LSL source carries
/// no literal for a NaN and the pin's compiler cannot be handed one for an
/// infinity either (`Sets/PartCamera.cs` 122-131, TB309), so the source evaluates
/// `llSqrt(-1.0)`, which `lookat-om-nan.lsl` and `part-camera-non-finite.lsl`
/// already carry. Both engines answer the same bits for it — the pin's
/// `(float)Math.Sqrt` and the engine's own `ll_sqrt`, which runs the same hardware
/// with no domain check and returns the sign-set `0xffc00000` on x86-64, measured
/// against the built pin's own `LSLSystemAPI` (`executor.cpp` 3916-3926,
/// docs/found/Q335.md) — so the recording and this run hold the same number and
/// not two that happen to agree.
///
/// And the call did not pause: 6463 returns before the `ScriptSleep(100)` at 6476,
/// so the body's `delay_ms` is 0, the lane enqueues the session instead of sleeping
/// it, and its `state_entry` completes with no wake ever armed — read off the
/// completion and not off the state word, as the over-distance test reads it.
#[test]
fn the_nan_rotation_rez_says_what_the_recording_says_places_nothing_and_pauses_nothing() {
    let recorded = rz_section("nan");
    assert_eq!(
        recorded.added, 0,
        "the recording's nan section placed {} groups",
        recorded.added
    );
    assert_eq!(
        recorded.said.len(),
        2,
        "the recording's nan section said {} lines, not the script's and the shout",
        recorded.said.len()
    );
    assert_eq!(
        recorded.items,
        vec![b"box".to_vec(), b"script1".to_vec()],
        "the recording's nan section no longer holds the item in the prim"
    );
    let shout = recorded
        .said
        .iter()
        .find(|(channel, _)| *channel == DEBUG_CHANNEL)
        .unwrap_or_else(|| panic!("the nan section holds no debug-channel shout"));
    assert_eq!(
        shout.1,
        b"Script error: Unable to create requested object. Position is invalid.".to_vec(),
        "the recording's nan shout is not `ShoutError`'s prefix over 6533's text (659-661)"
    );
    assert_eq!(
        Refusal::InvalidRotation.error("box", "Prim", RZ_AT),
        Some("Unable to create requested object. Position is invalid.".to_owned()),
        "the pin's 6533 text moved, and the recording's nan section is stale"
    );
    assert_eq!(
        Refusal::InvalidRotation.sleep_ms(),
        0,
        "6463 returns before the ScriptSleep at 6476"
    );

    let frame = rz_frame();
    let mut inbox = rz_inbox(&frame);
    let (chats, chat_sink) = rz_chat_sink();
    frame
        .set_chat_sink(Some(chat_sink))
        .expect("the frame is running")
        .blocking_wait()
        .expect("the scene-chat sink was not installed");
    let (log, ran, sink) = rz_sink();
    let thread = rz_start(&frame, RZ_NAN_SOURCE, sink);

    // The recording's two doors, each against the lines it carried: the script's
    // own say over the region sink and the shout over the scene-chat sink. The
    // second is the crossing's witness as well, a call admitted and queued being
    // a call nobody spoke for.
    rz_settled(&log, &rz_script_says(&recorded), "the nan rotation rez");
    let shouted = rz_chats_settled(&chats, &[rz_shout_line(&recorded)], "the nan rotation rez");
    rz_spoke_from(&shouted);

    // Zero placements from both sides the scene and the queue can show it, and
    // the queue side is the one that says the NaN crossed as its bits.
    rz_placed_nothing(&frame, &mut inbox, "the nan rotation rez");

    // And the absence of the pause, whose witness is the completion and not the
    // state word: `RunState` has two variants, so a session still parked inside
    // the call reads `Waiting` exactly as a resumed one does.
    rz_drive(&thread, RZ_BASE_MS, "the nan rotation rez");
    rz_wait_resumed(&ran, "the nan rotation rez");
    assert_eq!(
        rz_state(&thread, "the nan rotation rez").wake,
        None,
        "the nan rotation call armed a sleep, and 6463 returns before the ScriptSleep at 6476"
    );
    assert_eq!(
        rz_runstate(&thread, "the nan rotation rez"),
        RunState::Waiting.name(),
        "the resumed session is not on the run queue"
    );
}

/// The four-unit cut of a five-unit name against an item stored under a
/// replacement character: the recording's own `lone` section, and the one of the
/// two new sections that misses.
///
/// `llGetSubString` cuts .NET strings by UTF-16 unit with an inclusive end
/// (`LSLSystemAPI.cs` 15588-15601, the `src.Substring(s, e - s + 1)` at 15596),
/// so `"box` and U+1F600` cut at (0, 3) is four units whose last is the high
/// surrogate half `U+D83D` and not the code point. `SyscallShim.cs`'s
/// `ConvToString` (53-58, its first arm at 55) hands the .NET string through
/// unchanged, `FindInventoryItem` (19519-19527) compares .NET strings ordinally
/// at 19524, and the prim holds `box` and U+FFFD — a genuine replacement
/// character and not half of a pair — so 19524 compares `U+D83D` against
/// `U+FFFD` and answers null. `RezChecked` 6472-6477 then shouts the name and
/// sleeps 100 ms, the one refusal of the six that does both.
///
/// **Ferroan's side of the same six bytes is where the section bites.** The
/// engine writes the lone half in its three-byte form, `ED A0 BD`, and the strict
/// read rejoins a well-formed pair and answers a lone unit with U+FFFD, so the
/// call arrives as `62 6f 78 ef bf bd` — the six bytes the stored name already
/// has. A lookup that compared those bytes would find the item, place the object
/// and take the success branch at 6496, which shouts nothing, where the pin
/// missed. What tells the two apart is the unit behind the fourth byte pair, and
/// the fix carries it on the request rather than reading it back out of the bytes.
/// **Where an unfixed read fails is `rz_chats_settled` and not an assertion below
/// it**, for the reason `pair`'s doc gives: the miss returns before `World.RezObject`
/// on the pin's side and after it on an unfixed one, so the queue holds a job
/// where the pin's held none and the scene chat holds a shout where the pin's
/// spoke one, and the shout is the line read first.
///
/// The recording's `source items` line is the tie that keeps the two sides from
/// drifting, as in `pair`: the rig's item carries [`RZ_LONE_ITEM_NAME`] and the
/// pin stored the same bytes, so a name changed on one side alone is red on that
/// line before any lookup runs.
#[test]
fn the_lone_surrogate_half_the_cut_names_is_not_the_item_the_prim_holds() {
    let recorded = rz_section("lone");
    assert_eq!(
        recorded.added, 0,
        "the recording's lone section placed {} groups",
        recorded.added
    );
    assert_eq!(
        recorded.said.len(),
        3,
        "the recording's lone section said {} lines, and the section is the one whose script says a marker, a unit count and a refusal shout together",
        recorded.said.len()
    );
    assert_eq!(
        recorded.items,
        vec![RZ_LONE_ITEM_NAME.as_bytes().to_vec(), b"script1".to_vec()],
        "the recording's lone section no longer holds the item in the prim"
    );
    let shout = recorded
        .said
        .iter()
        .find(|(channel, _)| *channel == DEBUG_CHANNEL)
        .unwrap_or_else(|| panic!("the lone section holds no debug-channel shout"));
    // Written out and not read from the constant the code under test defines, as
    // the `nan` test above reads 6533's text, and a string literal and not a
    // `b"…"` because a byte string cannot carry a unicode escape. The name inside
    // it is the six bytes both sides hold: the pin's shout is .NET's UTF-8
    // encoder over a string holding a lone half, which answers the replacement
    // character too, so the shout is byte-for-byte what a genuine miss of a
    // genuine name would speak and `added` is the only figure that tells them
    // apart.
    assert_eq!(
        shout.1,
        "Script error: Unable to create requested object. Inventory item 'box\u{FFFD}' not found."
            .as_bytes(),
        "the recording's lone shout is not `ShoutError`'s prefix over 6475's text with the name in it (659-661)"
    );
    assert_eq!(
        Refusal::ItemNotFound.error(RZ_LONE_ITEM_NAME, "Prim", RZ_AT),
        Some(
            "Unable to create requested object. Inventory item 'box\u{FFFD}' not found.".to_owned()
        ),
        "the pin's 6475 text moved, and the recording's lone section is stale"
    );
    assert_eq!(
        Refusal::ItemNotFound.sleep_ms(),
        100,
        "6472-6477 is the one refusal of the six that sleeps"
    );

    let frame = rz_frame_named(RZ_LONE_ITEM_NAME);
    let mut inbox = rz_inbox(&frame);
    let (chats, chat_sink) = rz_chat_sink();
    frame
        .set_chat_sink(Some(chat_sink))
        .expect("the frame is running")
        .blocking_wait()
        .expect("the scene-chat sink was not installed");
    let (log, ran, sink) = rz_sink();
    let thread = rz_start(&frame, RZ_LONE_SOURCE, sink);

    // The recording's two doors, each against the lines it carried, as the `nan`
    // test reads them. The second is the miss's witness: a lookup that found the
    // item takes 6496, which shouts nothing, and the bound is waited out on a
    // line the pin spoke and Ferroan did not.
    rz_settled(&log, &rz_script_says(&recorded), "the lone rez");
    let shouted = rz_chats_settled(&chats, &[rz_shout_line(&recorded)], "the lone rez");
    rz_spoke_from(&shouted);
    rz_placed_nothing(&frame, &mut inbox, "the lone rez");

    // The pause, read as `missing` reads it and with its mark waited for and not
    // assumed: 6476's `ScriptSleep(100)` on the frame's clock, a pump sitting on
    // the mark spending neither the sleep nor the state entry's completion.
    rz_asleep(&thread, RZ_BASE_MS + 100, "the lone rez");
    rz_drive(&thread, RZ_BASE_MS, "the lone rez");
    assert_eq!(
        rz_runstate(&thread, "the lone rez"),
        RunState::Sleeping.name(),
        "a pump at the mark spent a sleep whose wake is 100 ms past it"
    );
    assert!(
        !rz_resumed(&ran),
        "the state entry completed inside a 100 ms sleep, and 6476 leaves the pause on it"
    );
    rz_drive(&thread, RZ_BASE_MS + 150, "the lone rez");
    rz_wait_resumed(&ran, "the lone rez");
    assert_eq!(
        rz_runstate(&thread, "the lone rez"),
        RunState::Waiting.name(),
        "the session is still parked 150 ms past a 100 ms sleep"
    );
}

/// The control, on the recording's own `genuine` section: the same stored name
/// and the same four-unit cut, over a name the script reads back out of the
/// prim's inventory and does not write out — so the units it carries are the four
/// the stored name has, the lookup at 19524 finds it, and the run places the
/// object and takes the success branch at 6496.
///
/// **What the section witnesses is that `lone`'s miss is the unit and not the
/// rig.** Both sections store [`RZ_LONE_ITEM_NAME`], both cut (0, 3), both say
/// `start` and `units 4`, and the recording holds the same `source items` line
/// in each; they differ in `added`, in the one `DEBUG_CHANNEL` line `lone`
/// carries, and in the unit behind the fourth byte pair. A rig that could not
/// place an object under a replacement character would put both sections on the
/// same side of that figure and the pair would witness nothing, which is why the
/// two are asserted against each other below and not each against the recording
/// alone.
///
/// It witnesses the fix's other half as well. A genuine U+FFFD arrives as
/// `EF BF BD` and holds no `ED` byte, so the strict read's fast path borrows the
/// text back unchanged and the unpaired-unit flag the request now carries stays
/// false. A predicate that fired on the input's own replacement character would
/// refuse here, place nothing and say the same two lines, and only this section
/// would show it.
///
/// The placement and the reply are read as `pair`'s are; the success branch's own
/// clock reading is the landing test's and is not restated here.
#[test]
fn the_genuine_replacement_character_the_cut_names_rezzes_the_item_the_prim_holds() {
    let recorded = rz_section("genuine");
    let lone = rz_section("lone");
    assert_eq!(
        recorded.added, 1,
        "the recording's genuine section placed {} groups",
        recorded.added
    );
    assert_eq!(
        (lone.added, recorded.added),
        (0, 1),
        "the two sections no longer differ in the figure that tells them apart"
    );
    assert_eq!(
        recorded.items, lone.items,
        "the two sections no longer store the item under the same name"
    );
    assert_eq!(
        rz_script_says(&recorded),
        rz_script_says(&lone),
        "the two sections no longer say the same two lines"
    );
    assert_eq!(
        recorded.items,
        vec![RZ_LONE_ITEM_NAME.as_bytes().to_vec(), b"script1".to_vec()],
        "the recording's genuine section no longer holds the item in the prim"
    );
    assert!(
        !recorded
            .said
            .iter()
            .any(|(channel, _)| *channel == DEBUG_CHANNEL),
        "the recording's genuine section holds a shout, and a success branch of the six shouts nothing"
    );
    assert_eq!(
        lone.said
            .iter()
            .filter(|(channel, _)| *channel == DEBUG_CHANNEL)
            .count(),
        1,
        "the recording's lone section holds a shout count other than one, and `rz_shout_line` asserts one"
    );

    let frame = rz_frame_named(RZ_LONE_ITEM_NAME);
    let mut inbox = rz_inbox(&frame);
    let (chats, chat_sink) = rz_chat_sink();
    frame
        .set_chat_sink(Some(chat_sink))
        .expect("the frame is running")
        .blocking_wait()
        .expect("the scene-chat sink was not installed");
    let (log, _ran, sink) = rz_sink();
    let _thread = rz_start(&frame, RZ_GENUINE_SOURCE, sink);

    // The script's own two lines, the recording's and not retyped: the marker and
    // the unit count. Both sections' cut holds four units and both say four, so
    // the figure cannot be what separates them and the section says it anyway.
    rz_settled(&log, &rz_script_says(&recorded), "the genuine rez");

    let (job, answer, _) = rz_answer_one(
        &frame,
        &mut inbox,
        rz_pin_asset("took-single"),
        "the genuine rez",
    );

    // The name as the wire carried it and as the script cut it, beside the item
    // it resolved to: the claim is that four units of a read-back name are the
    // stored name's four units, and that the item the cut names is the item the
    // prim holds.
    assert_eq!(
        job.item.name, RZ_LONE_ITEM_NAME,
        "the job did not carry the item under the name the script cut"
    );
    assert_eq!(
        job.item.id,
        Uuid::from_u128(RZ_OBJECT_ITEM),
        "the job resolved another item than the one the cut names"
    );
    assert_eq!(
        job.position, RZ_AT,
        "the job did not carry the position the recording rezzes at"
    );
    assert_eq!(job.parameter, 7, "the job did not carry the parameter");
    assert!(
        answer.rezzed(),
        "the placement refused: {:?} / {:?}",
        answer.refusal,
        answer.error
    );
    assert_eq!(
        answer.sleep_ms, 100,
        "6496 sleeps 100 ms on success; the clock read of that pause is the landing test's and is not restated here"
    );
    rz_placed_one(&frame, answer.roots[0], "the genuine rez");
    assert!(inbox.try_recv().is_err(), "the queue holds a second job");

    // The success branch shouts nothing, so the sink is still empty — which is
    // also where a predicate that fired on the genuine character would leave its
    // not-found line, read here after the reply and not on a poll, for the reason
    // `rz_chats_settled`'s doc gives.
    let spoke = chats.lock().unwrap_or_else(|error| error.into_inner());
    assert!(
        spoke.is_empty(),
        "the genuine rez spoke {} lines to the scene chat: {:?}",
        spoke.len(),
        spoke.iter().map(rz_chat_line).collect::<Vec<_>>()
    );
}
