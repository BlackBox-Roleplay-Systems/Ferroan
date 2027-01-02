// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q837's viewer touch replayed through the packet doors: the pin's own
//! recording, `fixtures/script-oracle/touchcollision.txt`, pushed on the
//! region's inbound queue as the region's packet post pushes it —
//! `TerrainFrame::object_grab`, `TerrainFrame::object_grab_update` and
//! `TerrainFrame::object_de_grab` — and compared line for line against what
//! the pin recorded of the same three packets.
//!
//! This is the frame side of the row, and the difference from Q272's
//! `touchcollision.rs` run of the same recording is the whole of it: that run
//! posts through `ScriptThread::post_object` with a detect record the test
//! builds, so it witnesses the scheduler's queue, fold and repeat rules and
//! not one line of the region. Here the record is built by `scene_grab.rs`'s
//! `touch_detect_record` from a seated avatar and a stored part, the route by
//! its `post_touch`, and the events reach the thread only through the three
//! doors — so a part the store does not hold, a root branch the pass rule
//! should not take, a surface field landing in another's slot or a gate that
//! lets an unsubscribed event through all fail here, and nothing else in the
//! tree would.
//!
//! The three recorded touch sections are the row's evidence and this file
//! replays all three: `touch` (the grab's start over a script that carries
//! `touch_start` and no `touch`), `fold` (the held drag's update folded onto
//! the repeat already waiting, whose offset the next repeat carries) and
//! `repeat` (the 100 ms repeat, stopped by the degrab). The recording's other
//! two sections are Q272's collision and land cases and are replayed there.
//!
//! Three cases the recording does not hold are here beside them, each against
//! the pin's own line and not against a recording: the surface block's six
//! fields into the record's six touch fields (`Helpers.cs` 169–188's
//! `SurfaceTouchArgs` setter), a part the region does not hold
//! (`Scene.PacketHandlers.cs` 317–320's null), and the gate over an event the
//! part's scripts do not subscribe (`Scene.PacketHandlers.cs` 338, 384, 417's
//! `part.ScriptEvents & scriptEvents.X`).
//!
//! What the replay does not carry is the drag's movement: the pin's
//! `ReleaseGrab`/`ReleaseSpin` (325–326, 408–409), `ObjectGrabHandler` (334),
//! `CanMoveObject`/`GrabMovement` (366–368) and `SendGroupTerseUpdate` (375)
//! move the object, and no row of this recording holds a position after the
//! grab. `scene_grab_movement.rs` beside this file carries the movement through
//! the same three doors, and the eight drag and turn cases in
//! `fixtures/link/cases.json` carry it against the pin's own recording (Q859).
//! `docs/found/Q859.md` records what the movement left open.

use super::*;
use ferroan_scripting::{
    DETECT_TYPE_AGENT, NIL_KEY, ObjectEvent, POSTED_EVENTS, PostedObjectEvent, PostedOutcome,
    RanEvent, RegionNote, TOUCH_INVALID_FACE, TOUCH_INVALID_TEXCOORD,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const GRAB_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The engine the recording's own header names. The pin's harness runs the
/// Phlox interpreter, and the region ini this frame opens on ships it.
const GRAB_ENGINE: &str = "InWorldz.Phlox";

/// The longest the replay waits for a sink note.
const GRAB_WAIT: Duration = Duration::from_secs(60);

/// The recorded part and item of the replay. The recording's own prim uuid is
/// the harness's and is not compared: the replay builds its own part, and what
/// it has in common with the run's is the place, the toucher and the records.
const GRAB_ROOT_UUID: u128 = 0x837_0001;
const GRAB_ITEM: u128 = 0x837_0011;

/// The toucher: the recording's `toucher` line's key and place, and the
/// avatar the replay seats under it. The key is the agent the doors carry, and
/// the name the two parts of are what the seat wears, so the record's key and
/// name are the fixture's and not the test's.
const GRAB_TOUCHER_ID: u128 = 0x5555;
const GRAB_TOUCHER: &str = "00000000-0000-0000-0000-000000005555";
const GRAB_TOUCHER_FIRST: &str = "testfirstname";
const GRAB_TOUCHER_LAST: &str = "testlastname";
const GRAB_TOUCHER_AT: [f32; 3] = [12.5, 50.0, 23.0];

/// Where the replay builds the part. The recording's three touch sections name
/// no prim place — only its `land` section does — so this is the replay's own,
/// and what makes it the replay's is that 381's subtraction answers the
/// recording's offset from it.
const GRAB_PRIM_AT: [f32; 3] = [12.5, 40.0, 23.0];

/// The region's flat ground, and why the replay carries a map at all. The
/// frame's own kinematic step places a standing avatar at
/// `terrain + AVATAR_SIZE_Z` (`walk.rs` 82), and the record's position is the
/// presence's pose (`Helpers.cs` 203), so with no map the seat settles at 2.1
/// and the record does not carry the recording's 23. The ground under the
/// toucher is therefore `GRAB_TOUCHER_AT`'s z less the avatar's own height, and
/// the const assertion below is what makes that a fact of the build rather than
/// a float the test hopes for: 20.9 and 2.1 are not exactly representable and
/// their sum is, exactly, `GRAB_TOUCHER_AT[2]`.
const GRAB_GROUND: f32 = 20.9;
const _: () = assert!(GRAB_GROUND + AVATAR_SIZE_Z == GRAB_TOUCHER_AT[2]);
const GRAB_CELLS: usize = 256 * 256;

/// The grab offset the recording's `fold` section names, and the position the
/// replay pushes the update at, which measures that offset from
/// `GRAB_PRIM_AT`. All six floats are exactly representable and the three
/// differences are exact, so the fold test asserts the arithmetic below rather
/// than trusting it, and the comparison against the recording is of floats
/// with no ulp between them.
const GRAB_OFFSET: [f32; 3] = [1.5, -2.5, 3.5];
const GRAB_MOVED_AT: [f32; 3] = [14.0, 37.5, 26.5];

/// The three sections this file replays, in the recording's own order.
const GRAB_SECTIONS: [&str; 3] = ["touch", "fold", "repeat"];

/// The frozen clock's base. The repeat section's readings are 100 ms apart
/// from it, as the pin's `TOUCH_INTERVAL` is from its own run's.
const GRAB_BASE_MS: u64 = 5_000;
const GRAB_INTERVAL_MS: u64 = 100;

/// One `SurfaceInfo` block the surface case injects. The six values are all
/// distinct and none is the invalid default, so a field landing in another's
/// slot fails: the pin's setter copies STCoord into `touchST`, UVCoord into
/// `touchUV`, Normal, Binormal and Position into their own and FaceIndex into
/// `touchFace` (`Helpers.cs` 181–186), and the record the replay reads back is
/// compared field by field against this.
const GRAB_SURFACE: GrabSurface = GrabSurface {
    uv_coord: [0.5, 0.25, 0.0],
    st_coord: [0.25, 0.75, 0.0],
    face_index: 2,
    position: [13.75, 41.25, 24.5],
    normal: [0.0, 0.0, 1.0],
    binormal: [-1.0, 0.0, 0.0],
};

/// The recording's script file: six halves behind a `// == <name> ==` marker,
/// each hashed into the recording's own `script` line.
const GRAB_LSL: &str = include_str!("../../../../../fixtures/script-oracle/touchcollision.lsl");

// ── The recording ────────────────────────────────────────────────────────────

/// One `record` line's fields: the index, the key, the name bytes, the type
/// flag, the position, the grab offset and the link number. The recorder writes
/// the position and the offset as the tokens it dumped, so they are compared as
/// floats and nothing else here.
struct GrabRecord {
    index: String,
    key: String,
    name: Vec<u8>,
    kind: String,
    pos: Vec<String>,
    grab: Vec<String>,
    link: String,
}

/// One recorded event with the detect count and the arguments the engine
/// posted with it: the `event` line's rest, then its `detect` line, its
/// `record` lines and its `arg` line.
#[derive(Default)]
struct GrabEvent {
    line: String,
    detect: Option<(String, usize)>,
    records: Vec<GrabRecord>,
    args: Vec<String>,
}

/// One reading of the repeat section's touch count, in the recording's line
/// order: a clock step (`touches at <ms> <count>`) or the count read after the
/// degrab (`touches after end <count>`). The order is the harness's sequence —
/// the degrab happens between the last step before it and the step after — so
/// the replay reads the lines as written.
#[derive(Debug, Clone, PartialEq)]
enum GrabTouchStep {
    At(u64, usize),
    AfterEnd(usize),
}

/// One recorded section: the header facts the replay reproduces, the event
/// trace, the says and the queue line.
struct GrabSection {
    name: String,
    toucher: Option<(String, [f32; 3])>,
    grab_offset: Option<[f32; 3]>,
    touches: Vec<GrabTouchStep>,
    folded: Option<usize>,
    events: Vec<GrabEvent>,
    says: Vec<String>,
    /// The section's queue lines with the recorder's `queue ` prefix stripped,
    /// so a line reads `after 0` and `grab_compare_queue` reads the count off
    /// the end of it.
    queues: Vec<String>,
}

/// The parsed recording.
struct GrabRecording {
    pin: String,
    engine: String,
    sections: Vec<GrabSection>,
}

/// The recording, parsed: its digest, its pin and engine, its six script lines
/// against the halves of `touchcollision.lsl`, its five section names and
/// every line of the three touch sections.
fn grab_recording() -> GrabRecording {
    let bytes = include_bytes!("../../../../../fixtures/script-oracle/touchcollision.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/touchcollision.sha256");
    assert_eq!(
        grab_sha256(bytes),
        digest.trim(),
        "the recording's digest does not cover it"
    );

    let text = String::from_utf8(bytes.to_vec()).expect("the recording is UTF-8");
    let mut pin = String::new();
    let mut engine = String::new();
    let mut scripts: Vec<(String, String)> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    let mut bodies: Vec<Vec<String>> = Vec::new();
    let mut open = false;
    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        match words.first().copied() {
            Some("pin") => {
                assert_eq!(words.len(), 2, "a pin line has extra words: {line}");
                pin = words[1].to_owned();
            }
            Some("engine") => {
                assert_eq!(words.len(), 2, "an engine line has extra words: {line}");
                engine = words[1].to_owned();
            }
            Some("script") => {
                assert_eq!(words.len(), 3, "a script line has extra words: {line}");
                scripts.push((words[1].to_owned(), words[2].to_owned()));
            }
            Some("section") => {
                assert_eq!(words.len(), 2, "a section line has extra words: {line}");
                names.push(words[1].to_owned());
                bodies.push(Vec::new());
                open = true;
            }
            _ if line.trim().is_empty() => {}
            _ => {
                assert!(open, "a line before the first section: {line}");
                bodies
                    .last_mut()
                    .expect("a section is open")
                    .push(line.to_owned());
            }
        }
    }

    assert_eq!(pin, GRAB_PIN, "the recording is of another pin");
    assert_eq!(engine, GRAB_ENGINE, "the recording ran another engine");
    assert_eq!(
        names,
        ["touch", "fold", "repeat", "no-handler", "land"],
        "the recording's sections are not the five the row's harness wrote"
    );
    // Every script the recording names is the half of `touchcollision.lsl` the
    // replay starts, hashed the way the tool hashed it: the recording's own
    // `script` lines are what tie a run to its source.
    assert_eq!(
        scripts.len(),
        6,
        "the recording names {} scripts",
        scripts.len()
    );
    for (name, hash) in &scripts {
        assert_eq!(
            grab_sha256(&grab_script(name)),
            *hash,
            "the {} half of touchcollision.lsl is not the script the recording hashed",
            name
        );
    }

    // The recording carries five sections and this file replays three:
    // `no-handler` and `land` are Q272's collision and land cases, which
    // `touchcollision.rs` runs, and their header lines (`collider`, `prim at`)
    // are not this parser's vocabulary. The assert above is what witnesses the
    // other two are there.
    let sections = GRAB_SECTIONS
        .iter()
        .map(|name| {
            let index = names
                .iter()
                .position(|held| held == name)
                .unwrap_or_else(|| panic!("the recording holds no {name} section"));
            grab_parse_section(name, &bodies[index])
        })
        .collect();
    GrabRecording {
        pin,
        engine,
        sections,
    }
}

/// One section's lines as facts. A line the recorder does not write stops the
/// run, as the scripting side's own parser stops it.
fn grab_parse_section(name: &str, lines: &[String]) -> GrabSection {
    let mut section = GrabSection {
        name: name.to_owned(),
        toucher: None,
        grab_offset: None,
        touches: Vec::new(),
        folded: None,
        events: Vec::new(),
        says: Vec::new(),
        queues: Vec::new(),
    };
    let mut current: Option<GrabEvent> = None;
    for line in lines {
        if let Some(rest) = line.strip_prefix("event ") {
            if let Some(finished) = current.take() {
                section.events.push(finished);
            }
            current = Some(GrabEvent {
                line: rest.to_owned(),
                ..Default::default()
            });
        } else if let Some(rest) = line.strip_prefix("detect ") {
            let (kind, count) = rest
                .split_once(' ')
                .unwrap_or_else(|| panic!("a detect line counts its records: {line}"));
            let open = current
                .as_mut()
                .expect("a detect line follows an event line");
            open.detect = Some((kind.to_owned(), count.parse().expect("a detect count")));
        } else if let Some(rest) = line.strip_prefix("record ") {
            let record = grab_parse_record(&format!("record {rest}"));
            current
                .as_mut()
                .expect("a record line follows an event line")
                .records
                .push(record);
        } else if let Some(rest) = line.strip_prefix("arg ") {
            current
                .as_mut()
                .expect("an arg line follows an event line")
                .args
                .push(rest.to_owned());
        } else if let Some(rest) = line.strip_prefix("said ") {
            if let Some(finished) = current.take() {
                section.events.push(finished);
            }
            section.says.push(rest.to_owned());
        } else if let Some(rest) = line.strip_prefix("queue ") {
            if let Some(finished) = current.take() {
                section.events.push(finished);
            }
            section.queues.push(rest.to_owned());
        } else {
            grab_parse_header(&mut section, line);
        }
    }
    if let Some(finished) = current.take() {
        section.events.push(finished);
    }
    section
}

/// One header line of a touch section: the toucher and its place, the fold's
/// offset and count, and the repeat's readings. The recording's other two
/// sections carry a collider and a prim place instead, and this parser is not
/// run over them.
fn grab_parse_header(section: &mut GrabSection, line: &str) {
    let words: Vec<&str> = line.split(' ').collect();
    match words.as_slice() {
        ["toucher", key, "at", x, y, z] => {
            section.toucher = Some(((*key).to_owned(), grab_floats(&[x, y, z])))
        }
        ["grab-offset", x, y, z] => section.grab_offset = Some(grab_floats(&[x, y, z])),
        ["touches", "at", offset, count] => section.touches.push(GrabTouchStep::At(
            offset.parse().expect("an offset"),
            count.parse().expect("a count"),
        )),
        ["touches", "after", "end", count] => section
            .touches
            .push(GrabTouchStep::AfterEnd(count.parse().expect("a count"))),
        ["folded", count] => section.folded = Some(count.parse().expect("a count")),
        _ => panic!(
            "unknown header line in the {} section: {}",
            section.name, line
        ),
    }
}

/// One `record` line's eighteen words, in the recorder's own order.
fn grab_parse_record(line: &str) -> GrabRecord {
    // record <i> key <k> name <hex> type <t> pos <x> <y> <z> grab <x> <y> <z> link <n>
    let words: Vec<&str> = line.split(' ').collect();
    assert_eq!(words.len(), 18, "a record line has 18 words: {line}");
    assert_eq!(words[0], "record");
    assert_eq!(words[2], "key");
    assert_eq!(words[4], "name");
    assert_eq!(words[6], "type");
    assert_eq!(words[8], "pos");
    assert_eq!(words[12], "grab");
    assert_eq!(words[16], "link");
    GrabRecord {
        index: words[1].to_owned(),
        key: words[3].to_owned(),
        name: grab_hex_bytes(words[5]),
        kind: words[7].to_owned(),
        pos: words[9..12].iter().map(|word| (*word).to_owned()).collect(),
        grab: words[13..16]
            .iter()
            .map(|word| (*word).to_owned())
            .collect(),
        link: words[17].to_owned(),
    }
}

/// A hex token over the bytes and not over string offsets: a byte-offset slice
/// into a `str` panics with "not a char boundary" when an offset lands inside a
/// multi-byte character, which names nothing about the token.
fn grab_hex_bytes(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    assert!(
        bytes.len().is_multiple_of(2),
        "the recording's hex has a half byte: {text}"
    );
    bytes
        .chunks(2)
        .map(|pair| {
            let pair = std::str::from_utf8(pair)
                .unwrap_or_else(|error| panic!("the recording's hex is not ASCII: {error}"));
            u8::from_str_radix(pair, 16)
                .unwrap_or_else(|error| panic!("the recording's hex is not a byte: {error}"))
        })
        .collect()
}

fn grab_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// One half of `touchcollision.lsl`, by the marker line the tool writes — the
/// exact text the run hashed into the recording's `script` line.
fn grab_script(name: &str) -> Vec<u8> {
    let marker = format!("// == {name} ==");
    let mut source = String::new();
    let mut inside = false;
    for line in GRAB_LSL.lines() {
        if line == marker {
            inside = true;
            continue;
        }
        if inside && line.starts_with("// == ") {
            break;
        }
        if inside {
            source.push_str(line);
            source.push('\n');
        }
    }
    assert!(inside, "touchcollision.lsl holds no {name} script");
    source.into_bytes()
}

/// Three floats from a recording line's tokens.
fn grab_floats(words: &[impl AsRef<str>]) -> [f32; 3] {
    assert_eq!(words.len(), 3, "a position is three floats");
    let mut parsed = [0f32; 3];
    for (slot, word) in parsed.iter_mut().zip(words) {
        *slot = word
            .as_ref()
            .parse()
            .unwrap_or_else(|_| panic!("not a float: {}", word.as_ref()));
    }
    parsed
}

/// The distance in representable f32 steps between two floats, across the sign
/// boundary — the detect compare's own rule, which the recording's floats were
/// dumped to satisfy exactly.
fn grab_ulps_between(got: f32, want: f32) -> u32 {
    fn ordered(bits: u32) -> i64 {
        if bits & 0x8000_0000 != 0 {
            i64::from(!bits)
        } else {
            i64::from(bits) + (1_i64 << 31)
        }
    }
    let difference = ordered(got.to_bits()) - ordered(want.to_bits());
    difference.unsigned_abs() as u32
}

fn grab_position_matches(got: [f32; 3], want: [f32; 3]) -> bool {
    got.iter()
        .copied()
        .zip(want)
        .all(|(g, w)| grab_ulps_between(g, w) == 0)
}

// ── The frame, the thread and the seat ───────────────────────────────────────

/// One stored part for the replay: a blank part at `GRAB_PRIM_AT` holding one
/// running LSL item. The asset type is what the touch route reads: the item
/// lists `scene_grab.rs`'s `post_touch` walks are the store's own LSL rows
/// (`StoredScene::script_item_ids`), which filter on the asset type and not on
/// the inventory type, so a row naming no asset type would leave the part
/// without a script and every door would post nothing.
fn grab_part() -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(GRAB_ROOT_UUID);
    part.group_position = GRAB_PRIM_AT;
    let mut row = crate::xml::blank_item(1);
    row.item_id = Uuid::from_u128(GRAB_ITEM);
    row.inv_type = INV_TYPE_LSL;
    row.asset_type = crate::stored_scene::ASSET_TYPE_LSL_TEXT;
    row.running = true;
    part.items.push(row);
    part
}

/// The region ini the frame opens on: the startup keys the probes' frames
/// carry, and no zone key — this row reads no clock.
fn grab_config() -> Config {
    Config::parse(
        "[Startup]\nphysics = Jolt\n\n[ClientStack.LindenUDP]\nSupportViewerObjectsCache = false\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n",
    )
    .expect("the region ini parses")
}

/// A frame holding the replay's one part over flat ground, as
/// `GRAB_GROUND`'s comment says: the map is what keeps the seat at the
/// recording's place instead of settling it on a groundless region's zero.
fn grab_frame() -> TerrainFrame {
    let groups = Arc::new(vec![ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts: vec![grab_part()],
    }]);
    TerrainFrame::with_object_settings(
        Some(Heightmap::from_cells(
            256,
            256,
            vec![GRAB_GROUND; GRAB_CELLS],
        )),
        None,
        groups,
        None,
        PhysicsScaleLimits::default(),
        true,
        false,
        String::new(),
        grab_config(),
    )
    .expect("the frame opened")
}

/// The script thread's handle, as the replay drives it: the frozen clock and
/// the posted object events run on the thread, as the pin's harness runs them.
fn grab_thread(frame: &TerrainFrame) -> Arc<ScriptThread> {
    frame
        .script_thread_handle()
        .unwrap()
        .blocking_wait()
        .unwrap()
        .expect("the frame's worker started no script thread")
}

/// The touched part's local id, resolved the way the door resolves it: the
/// store's own uuid lookup, which is what 358–364's `GetSceneObjectPart`
/// answers and what the update's own resolution goes through.
fn grab_local(frame: &TerrainFrame) -> u32 {
    frame
        .objects
        .local_of_uuid(Uuid::from_u128(GRAB_ROOT_UUID))
        .expect("the frame stored the replay's part")
}

/// The seat: a viewer wearing the recording's toucher's name, logged in and
/// arrived at its place. The detect record's name is the viewer's look
/// (`ScenePresence.cs` 1200–1201's two parts off the controlling client, which
/// is what `Populate` spells at `Helpers.cs` 200) and its position, rotation
/// and velocity are the presence's pose (203–205), so all three are the
/// fixture's and not the test's only because the seat is.
fn grab_seat(frame: &TerrainFrame, agent: Uuid) {
    let feed = frame.new_feed();
    let seeds = Arc::new(AtomicBool::new(false));
    let link = ViewerLink {
        feed: Arc::clone(&feed),
        seeds_sent: Arc::clone(&seeds),
        circuit_open: Arc::new(AtomicBool::new(true)),
        look: Arc::new(AvatarLook {
            outfit: Default::default(),
            first_name: GRAB_TOUCHER_FIRST.to_owned(),
            last_name: GRAB_TOUCHER_LAST.to_owned(),
            title: String::new(),
            visual_params: vec![1, 2, 3],
            texture: vec![4, 5],
            height: 1.9,
            hover: 0.0,
        }),
        teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
        rights: DeleteRights::default(),
        god: crate::GodController::default(),
    };
    frame
        .attach(agent, link)
        .unwrap()
        .blocking_wait()
        .expect("the viewer attached");
    let stored = login(frame, agent, pose_at(GRAB_TOUCHER_AT));
    assert_eq!(
        stored.position, GRAB_TOUCHER_AT,
        "the login did not store the toucher's place"
    );
    let arrived = frame
        .arrive(agent, pose_at(GRAB_TOUCHER_AT), EAST)
        .unwrap()
        .blocking_wait()
        .expect("the arrival answered");
    assert_eq!(
        arrived.position, GRAB_TOUCHER_AT,
        "the arrival moved the toucher off its place"
    );
    seeds.store(true, Ordering::Release);
    frame.handshake_reply(agent, 0x7).expect("the handshake");
    wait_frames(frame, 2);
    let _ = feed.take_avatar_packets(usize::MAX);
}

/// The region start of the replay item through the frame, frozen at the base
/// before it runs. Returns the start's says and the sink's channel. The sink
/// carries the start's own says too, as the pin's harness's does, so the
/// recorded say list is read off it whole.
fn grab_start(frame: &TerrainFrame, name: &str) -> (Vec<HostSay>, mpsc::Receiver<RegionNote>) {
    let item = RegionScriptItem {
        item_id: Uuid::from_u128(GRAB_ITEM),
        part_id: Uuid::from_u128(GRAB_ROOT_UUID),
        asset_id: Uuid::nil(),
    };
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let source = grab_script(name);
    let outcome = frame
        .start_region_script(item, &source, true, sink, shipped_layout())
        .expect("the region start was accepted")
        .blocking_wait()
        .expect("the region start answered");
    let says = match outcome {
        RegionScriptOutcome::Started { says, finished, .. } => {
            assert!(finished, "the region start did not finish");
            says
        }
        other => panic!("the section did not start: {other:?}"),
    };
    (says, rx)
}

/// The pump: freeze at the reading and drain. A capped drain would leave the
/// comparison resting on a half-run session.
fn grab_pump(thread: &ScriptThread, item: Uuid, now: u64, what: &str) {
    let report = thread
        .set_region_clock(Some(now))
        .unwrap_or_else(|error| panic!("the {what} pump failed: {error}"));
    assert!(
        !report.capped,
        "the {what} drain hit a cap after {} passes and {} drives",
        report.passes, report.drives
    );
    assert!(
        thread.session_state(item).unwrap().is_some(),
        "the {what} session is not held at {now}"
    );
}

/// The session's posted-object-event log, drained: the entries since the last
/// readout, with the assertion that the bound cut nothing and the readout
/// carries the bound.
fn grab_log(thread: &ScriptThread, item: Uuid, what: &str) -> Vec<PostedObjectEvent> {
    let log = thread
        .posted_events(item)
        .unwrap_or_else(|error| panic!("the {what} readout was refused: {error}"))
        .expect("the session is held");
    assert_eq!(log.dropped, 0, "the {what} log's bound cut an entry");
    assert_eq!(log.bound, POSTED_EVENTS as u64);
    log.events
}

/// The ran notes' trace lines: the events that are not object events, which the
/// recording's trace carries beside the object events' own lines.
fn grab_push_trace(ran: &[(RanEvent, bool)], trace: &mut Vec<String>) {
    for (event, ran_ok) in ran {
        if *ran_ok && event.object_event().is_none() {
            trace.push(format!("{event} ran"));
        }
    }
}

/// The phase's notes: the first `want` says in order and the ran-event lines
/// that are not object events. The object events' own Ran notes are filtered
/// out, as the recording's trace is the tap's and the posted log carries what
/// the tap saw.
fn grab_collect(
    rx: &mpsc::Receiver<RegionNote>,
    want: usize,
    what: &str,
) -> (Vec<String>, Vec<String>) {
    let mut got = Vec::new();
    let mut trace = Vec::new();
    while got.len() < want {
        match rx.recv_timeout(GRAB_WAIT) {
            Ok(RegionNote::Says(more)) => {
                for say in more {
                    assert_eq!(
                        say.channel, 0,
                        "the {what} drive said on channel {}",
                        say.channel
                    );
                    got.push(String::from_utf8(say.message).expect("a say's text"));
                }
            }
            Ok(RegionNote::Ran(ran)) => grab_push_trace(&ran, &mut trace),
            Ok(RegionNote::Fault(fault)) => panic!("the {what} session faulted: {fault}"),
            Ok(RegionNote::Killed { message }) => {
                panic!("the {what} script was killed: {message}")
            }
            Err(error) => panic!(
                "only {} of the {what} {want} says arrived: {error}",
                got.len()
            ),
        }
    }
    // Nothing more arrives: the command the caller ran last returns after the
    // final drive, and the sink is handed every note inside a drive. A `Says`
    // here is the witness for the fold phase — a fourth say would be the
    // update's, which the pin folds without an event of its own.
    while let Ok(note) = rx.try_recv() {
        match note {
            RegionNote::Ran(ran) => grab_push_trace(&ran, &mut trace),
            note => panic!("an extra note reached the {what} sink: {note:?}"),
        }
    }
    (got, trace)
}

/// The three doors, each followed by the frames that drain it: the packet's own
/// post is one inbound slot with no answer, so the replay waits for the frame
/// loop to take it before it pumps, as the region's tick does.
fn grab_start_door(frame: &TerrainFrame, agent: Uuid, local: u32) {
    frame
        .object_grab(agent, local, None)
        .expect("the grab door took the post");
    wait_frames(frame, 2);
}

fn grab_update_door(frame: &TerrainFrame, agent: Uuid, at: [f32; 3]) {
    frame
        .object_grab_update(agent, Uuid::from_u128(GRAB_ROOT_UUID), at, None)
        .expect("the grab update door took the post");
    wait_frames(frame, 2);
}

fn grab_end_door(frame: &TerrainFrame, agent: Uuid, local: u32) {
    frame
        .object_de_grab(agent, local, None)
        .expect("the degrab door took the post");
    wait_frames(frame, 2);
}

// ── The comparison ───────────────────────────────────────────────────────────

/// The outcome the recording's trace line spells: a fold is the drop the tap
/// reads (`FoldGrabUpdate` completes the post without an event of its own).
fn grab_outcome_word(outcome: PostedOutcome) -> &'static str {
    match outcome {
        PostedOutcome::Ran => "ran",
        PostedOutcome::Dropped | PostedOutcome::Folded => "dropped",
    }
}

/// The touches that ran: the repeat section's count at each reading.
fn grab_touch_runs(entries: &[PostedObjectEvent]) -> usize {
    entries
        .iter()
        .filter(|entry| entry.event == ObjectEvent::Touch && entry.outcome == PostedOutcome::Ran)
        .count()
}

/// The run's trace: the non-object ran-event lines from the notes, then the
/// log's object events in completion order — the tap's list, which the
/// recording's event lines are.
fn grab_run_trace(note_trace: &[String], entries: &[PostedObjectEvent]) -> Vec<String> {
    let mut lines = note_trace.to_vec();
    for entry in entries {
        lines.push(format!(
            "{} {}",
            entry.event.name(),
            grab_outcome_word(entry.outcome)
        ));
    }
    lines
}

/// One object event against its recorded lines: the trace line, the detect
/// count, every record field the recorder writes, the arguments the post
/// carried, and the six the recorder does not write against the pin's own
/// defaults for a touch with no surface block.
fn grab_compare_event(event: &GrabEvent, entry: &PostedObjectEvent, what: &str) {
    let name = entry.event.name();
    assert_eq!(
        event.line,
        format!("{name} {}", grab_outcome_word(entry.outcome)),
        "the {what} trace line"
    );
    assert_eq!(
        event.detect,
        Some((name.to_owned(), entry.detect.len())),
        "the {what} detect count"
    );
    assert_eq!(
        event.records.len(),
        entry.detect.len(),
        "the {what} record count"
    );
    for (index, record) in event.records.iter().enumerate() {
        let got = entry
            .detect
            .get(index as i32)
            .expect("the recording's record is within the count");
        assert_eq!(record.index, index.to_string(), "record {index}'s index");
        assert_eq!(record.key, got.key, "record {index}'s key");
        assert_eq!(record.name, got.name.as_bytes(), "record {index}'s name");
        assert_eq!(
            record.kind.parse::<i32>().expect("a type flag"),
            got.kind,
            "record {index}'s type"
        );
        assert!(
            grab_position_matches(got.pos, grab_floats(&record.pos)),
            "record {index}'s position {:?} is not the recording's {:?}",
            got.pos,
            record.pos
        );
        assert!(
            grab_position_matches(got.grab, grab_floats(&record.grab)),
            "record {index}'s grab {:?} is not the recording's {:?}",
            got.grab,
            record.grab
        );
        assert_eq!(
            record.link.parse::<i32>().expect("a link number"),
            got.link_number,
            "record {index}'s link"
        );
        // The six fields the recorder's line does not name, against the pin's
        // own: the owner is the key (`Helpers.cs` 202), the rotation the
        // presence's normalised (204) and the velocity its own (205) — the
        // seat's identity and zero — and the type the agent alone, the pin's
        // overwrite at `PhloxEngine.cs` 1181 standing over `Populate`'s seated
        // nuance (213–219). The group is the one the frame cannot read: the pin
        // carries the presence's active group (221) and the frame answers nil,
        // which `docs/found/Q837.md` records.
        assert_eq!(got.owner, got.key, "record {index}'s owner");
        assert_eq!(got.group, NIL_KEY, "record {index}'s group");
        assert_eq!(got.rot, [0.0, 0.0, 0.0, 1.0], "record {index}'s rotation");
        assert_eq!(got.vel, [0.0; 3], "record {index}'s velocity");
        assert_eq!(
            got.kind, DETECT_TYPE_AGENT,
            "record {index}'s type flag is not the agent alone"
        );
        // And the touch with no surface block, which keeps
        // `initializeSurfaceTouch`'s defaults (`Helpers.cs` 156–164): the
        // invalid face and texture coordinates, and the zero point, normal and
        // binormal.
        assert_eq!(got.touch_face, TOUCH_INVALID_FACE, "record {index}'s face");
        assert_eq!(
            got.touch_st, TOUCH_INVALID_TEXCOORD,
            "record {index}'s texture point"
        );
        assert_eq!(got.touch_uv, TOUCH_INVALID_TEXCOORD, "record {index}'s uv");
        assert_eq!(got.touch_pos, [0.0; 3], "record {index}'s surface point");
        assert_eq!(got.touch_normal, [0.0; 3], "record {index}'s normal");
        assert_eq!(got.touch_binormal, [0.0; 3], "record {index}'s binormal");
    }
    // The argument line is the record count for the three touch kinds, which
    // post `new object[] { 1 }` (`PhloxEngine.cs` 1189–1190).
    assert_eq!(event.args.len(), 1, "one argument line");
    let (arg_name, values) = event.args[0]
        .split_once(' ')
        .unwrap_or_else(|| panic!("an argument line carries its argument: {}", event.args[0]));
    assert_eq!(arg_name, name, "the argument's event");
    assert_eq!(
        values,
        entry.count.to_string(),
        "the argument is the detect count"
    );
}

/// The section's whole trace and every recorded event against the run's log.
fn grab_compare_run(
    section: &GrabSection,
    note_trace: &[String],
    entries: &[PostedObjectEvent],
    what: &str,
) {
    let run = grab_run_trace(note_trace, entries);
    assert_eq!(
        run.len(),
        section.events.len(),
        "the {what} trace is not the recording's: {run:?}"
    );
    for (index, (event, line)) in section.events.iter().zip(&run).enumerate() {
        assert_eq!(&event.line, line, "the {what} trace line {index}");
    }
    let object_facts: Vec<&GrabEvent> = section
        .events
        .iter()
        .filter(|event| event.detect.is_some())
        .collect();
    assert_eq!(
        object_facts.len(),
        entries.len(),
        "the {what} section recorded {} detect events and the run posted {}",
        object_facts.len(),
        entries.len()
    );
    for (event, entry) in object_facts.iter().copied().zip(entries.iter()) {
        grab_compare_event(event, entry, what);
    }
}

/// The section's queue line against the session's queue after the run.
fn grab_compare_queue(thread: &ScriptThread, item: Uuid, section: &GrabSection, what: &str) {
    assert_eq!(
        section.queues.len(),
        1,
        "the {what} section carries {} queue lines",
        section.queues.len()
    );
    let line = &section.queues[0];
    let count: usize = line
        .rsplit(' ')
        .next()
        .and_then(|word| word.parse().ok())
        .unwrap_or_else(|| panic!("a queue line counts: {line}"));
    let state = thread
        .session_state(item)
        .unwrap()
        .expect("the session is held");
    assert_eq!(
        state.queue.len(),
        count,
        "the {what} queue line {line} reads the queue at {:?}",
        state.queue
    );
}

/// The start's own says, as the outcome carries them.
fn grab_say_texts(says: &[HostSay]) -> Vec<String> {
    says.iter()
        .map(|say| {
            assert_eq!(say.channel, 0, "the start said on channel {}", say.channel);
            String::from_utf8(say.message.clone()).expect("the start's text")
        })
        .collect()
}

/// The agent the doors carry, as the fixture's toucher key spells it.
fn grab_agent() -> Uuid {
    let agent = Uuid::from_u128(GRAB_TOUCHER_ID);
    assert_eq!(
        agent.to_string(),
        GRAB_TOUCHER,
        "the replay's agent is not the recording's toucher"
    );
    agent
}

// ── The runs ─────────────────────────────────────────────────────────────────

/// The recording's shape: the pin, the engine, the five sections and the six
/// scripts, the three touch sections' header facts, and the record lines' own
/// key and name — the fixture's toucher, which the seat wears.
#[test]
fn the_touchcollision_recording_carries_the_three_packet_sections() {
    let recording = grab_recording();
    assert_eq!(recording.pin, GRAB_PIN);
    assert_eq!(recording.engine, GRAB_ENGINE);
    assert_eq!(
        recording.sections.len(),
        GRAB_SECTIONS.len(),
        "this file replays three of the recording's five sections"
    );

    let touch = &recording.sections[0];
    assert_eq!(touch.name, "touch");
    assert_eq!(
        touch.toucher,
        Some((GRAB_TOUCHER.to_owned(), GRAB_TOUCHER_AT)),
        "the touch section's toucher"
    );
    assert_eq!(
        touch.says,
        ["entry", "tstart 1"],
        "the touch section's says"
    );
    assert_eq!(touch.queues, ["after 0"], "the touch section's queue");
    assert_eq!(
        touch
            .events
            .iter()
            .map(|event| event.line.as_str())
            .collect::<Vec<_>>(),
        ["STATE_ENTRY ran", "TOUCH_START ran"],
        "the touch section's trace"
    );
    assert_eq!(
        touch.events[0].detect, None,
        "a state entry carries no detect"
    );
    assert_eq!(
        touch.events[1].detect,
        Some(("TOUCH_START".to_owned(), 1)),
        "the touch section's detect count"
    );

    let fold = &recording.sections[1];
    assert_eq!(fold.name, "fold");
    assert_eq!(fold.grab_offset, Some(GRAB_OFFSET), "the fold's offset");
    assert_eq!(fold.folded, Some(1), "the fold's count");
    assert_eq!(
        fold.toucher,
        Some((GRAB_TOUCHER.to_owned(), GRAB_TOUCHER_AT)),
        "the fold section's toucher"
    );
    assert_eq!(
        fold.events
            .iter()
            .map(|event| event.line.as_str())
            .collect::<Vec<_>>(),
        [
            "STATE_ENTRY ran",
            "TOUCH_START ran",
            "TOUCH ran",
            "TOUCH dropped",
            "TOUCH ran"
        ],
        "the fold section's trace: the repeat, the update folded onto the one \
         waiting, and the repeat carrying the folded offset"
    );
    assert_eq!(
        fold.says,
        ["entry", "tstart", "touch", "touch"],
        "the fold section's says: the fold itself says nothing"
    );
    assert_eq!(fold.queues, ["after 0"], "the fold section's queue");

    let repeat = &recording.sections[2];
    assert_eq!(repeat.name, "repeat");
    assert_eq!(
        repeat.touches,
        vec![
            GrabTouchStep::At(99, 0),
            GrabTouchStep::At(100, 1),
            GrabTouchStep::At(199, 1),
            GrabTouchStep::At(200, 2),
            GrabTouchStep::AfterEnd(2),
            GrabTouchStep::At(400, 2),
        ],
        "the repeat section's readings"
    );
    assert_eq!(
        repeat.toucher,
        Some((GRAB_TOUCHER.to_owned(), GRAB_TOUCHER_AT)),
        "the repeat section's toucher"
    );
    assert_eq!(
        repeat
            .events
            .iter()
            .map(|event| event.line.as_str())
            .collect::<Vec<_>>(),
        [
            "STATE_ENTRY ran",
            "TOUCH_START ran",
            "TOUCH ran",
            "TOUCH ran",
            "TOUCH_END ran"
        ],
        "the repeat section's trace"
    );
    assert_eq!(
        repeat.says,
        ["entry", "tstart", "touch", "touch", "tend"],
        "the repeat section's says"
    );
    assert_eq!(repeat.queues, ["after 0"], "the repeat section's queue");

    // Every record line of the three sections names the fixture's toucher, and
    // its name bytes are the two parts the seat wears — the hex the recorder
    // wrote, decoded.
    let name = format!("{GRAB_TOUCHER_FIRST} {GRAB_TOUCHER_LAST}").into_bytes();
    let mut records = 0;
    for section in &recording.sections {
        for event in &section.events {
            for record in &event.records {
                assert_eq!(record.key, GRAB_TOUCHER, "record {}'s key", record.index);
                assert_eq!(record.name, name, "record {}'s name", record.index);
                records += 1;
            }
        }
    }
    assert_eq!(
        records, 9,
        "the three sections carry nine records: one in `touch`, four in `fold` \
         and four in `repeat`"
    );
}

/// The `touch` section through the doors: the grab's start over a script that
/// carries `touch_start` and no `touch`, its one say compared byte for byte,
/// and the record the frame built from the seat.
#[test]
fn the_touch_section_matches_the_recording_through_the_packet_doors() {
    let recording = grab_recording();
    let section = &recording.sections[0];

    let frame = grab_frame();
    let thread = grab_thread(&frame);
    let item = Uuid::from_u128(GRAB_ITEM);
    let agent = grab_agent();
    thread
        .set_region_clock(Some(GRAB_BASE_MS))
        .expect("the clock froze");
    grab_seat(&frame, agent);
    let local = grab_local(&frame);

    let (says, rx) = grab_start(&frame, "touch");
    assert_eq!(
        grab_say_texts(&says),
        section.says[..1],
        "the start's says are not the recording's"
    );

    grab_start_door(&frame, agent, local);
    grab_pump(&thread, item, GRAB_BASE_MS, "the grab");

    let entries = grab_log(&thread, item, "the grab");
    let (got, trace) = grab_collect(&rx, section.says.len(), "touch");
    assert_eq!(got, section.says, "the touch section's says");
    grab_compare_run(section, &trace, &entries, "touch");
    grab_compare_queue(&thread, item, section, "touch");
}

/// The `fold` section through the doors: the grab's start, the first repeat
/// with the touch's own zero offset, the held drag's update folded onto the
/// repeat waiting for +200 — which runs nothing and says nothing — and the
/// second repeat carrying the folded offset. The fold's own log entry is the
/// drop the recording's trace spells, and its count is the section's `folded`.
#[test]
fn the_fold_section_matches_the_recording_through_the_packet_doors() {
    let recording = grab_recording();
    let section = &recording.sections[1];
    let offset = section.grab_offset.expect("the grab-offset line");
    let folded = section.folded.expect("the folded line");
    assert_eq!(
        offset, GRAB_OFFSET,
        "the recording's offset is not the replay's"
    );
    assert_eq!(folded, 1, "the recording folded more than once");
    // 381's subtraction, in the floats the two constants name: exact in both
    // directions, so the comparison against the recording rests on no ulp.
    assert_eq!(
        [
            GRAB_MOVED_AT[0] - GRAB_PRIM_AT[0],
            GRAB_MOVED_AT[1] - GRAB_PRIM_AT[1],
            GRAB_MOVED_AT[2] - GRAB_PRIM_AT[2],
        ],
        GRAB_OFFSET,
        "the moved position does not measure the recording's offset"
    );

    let frame = grab_frame();
    let thread = grab_thread(&frame);
    let item = Uuid::from_u128(GRAB_ITEM);
    let agent = grab_agent();
    thread
        .set_region_clock(Some(GRAB_BASE_MS))
        .expect("the clock froze");
    grab_seat(&frame, agent);
    let local = grab_local(&frame);

    let (says, rx) = grab_start(&frame, "fold");
    assert_eq!(
        grab_say_texts(&says),
        section.says[..1],
        "the start's says are not the recording's"
    );

    // The grab: `touch_start` with the zero offset opens the sequence and arms
    // the first repeat.
    grab_start_door(&frame, agent, local);
    grab_pump(&thread, item, GRAB_BASE_MS, "the grab");
    // The first repeat, with the touch's own zero offset.
    grab_pump(
        &thread,
        item,
        GRAB_BASE_MS + GRAB_INTERVAL_MS,
        "the first repeat",
    );

    // The held drag's update, folded onto the repeat waiting for +200. Nothing
    // runs and nothing says: the three says so far — the start, `tstart` and
    // the first repeat — are all this phase may carry, and a fourth would be
    // the update's.
    grab_update_door(&frame, agent, GRAB_MOVED_AT);
    grab_pump(&thread, item, GRAB_BASE_MS + GRAB_INTERVAL_MS, "the update");
    let (first, mut trace) = grab_collect(&rx, 3, "the fold");

    // The second repeat, carrying the folded offset.
    grab_pump(
        &thread,
        item,
        GRAB_BASE_MS + 2 * GRAB_INTERVAL_MS,
        "the second repeat",
    );
    let entries = grab_log(&thread, item, "the fold");
    let fold_count = entries
        .iter()
        .filter(|entry| entry.outcome == PostedOutcome::Folded)
        .count();
    assert_eq!(fold_count, folded, "the fold count");
    let (second, more_trace) = grab_collect(&rx, 1, "the second repeat");
    trace.extend(more_trace);

    let mut got = first;
    got.extend(second);
    assert_eq!(got, section.says, "the fold section's says");
    grab_compare_run(section, &trace, &entries, "fold");
    grab_compare_queue(&thread, item, section, "fold");
}

/// The `repeat` section through the doors: the recording's own readings in its
/// own line order, each a frozen-clock step and a log read, with the degrab
/// posted through its door between the two readings the recording separates it
/// by. Nothing repeats after the end, and none at 400.
#[test]
fn the_repeat_section_matches_the_recording_through_the_packet_doors() {
    let recording = grab_recording();
    let section = &recording.sections[2];
    assert!(
        !section.touches.is_empty(),
        "the repeat section reads nothing"
    );

    let frame = grab_frame();
    let thread = grab_thread(&frame);
    let item = Uuid::from_u128(GRAB_ITEM);
    let agent = grab_agent();
    thread
        .set_region_clock(Some(GRAB_BASE_MS))
        .expect("the clock froze");
    grab_seat(&frame, agent);
    let local = grab_local(&frame);

    let (says, rx) = grab_start(&frame, "repeat");
    assert_eq!(
        grab_say_texts(&says),
        section.says[..1],
        "the start's says are not the recording's"
    );

    grab_start_door(&frame, agent, local);
    grab_pump(&thread, item, GRAB_BASE_MS, "the grab");

    let mut entries: Vec<PostedObjectEvent> = Vec::new();
    let mut now = GRAB_BASE_MS;
    for step in &section.touches {
        match step {
            GrabTouchStep::At(offset, expected) => {
                now = GRAB_BASE_MS + offset;
                let what = format!("the touch at {offset}");
                grab_pump(&thread, item, now, &what);
                entries.extend(grab_log(&thread, item, &what));
                assert_eq!(
                    grab_touch_runs(&entries),
                    *expected,
                    "the touches at {offset}"
                );
            }
            GrabTouchStep::AfterEnd(expected) => {
                grab_end_door(&frame, agent, local);
                grab_pump(&thread, item, now, "the degrab");
                entries.extend(grab_log(&thread, item, "the degrab"));
                assert_eq!(
                    grab_touch_runs(&entries),
                    *expected,
                    "the touches after the end"
                );
            }
        }
    }

    let (got, trace) = grab_collect(&rx, section.says.len(), "repeat");
    assert_eq!(got, section.says, "the repeat section's says");
    grab_compare_run(section, &trace, &entries, "repeat");
    grab_compare_queue(&thread, item, section, "repeat");
}

/// The surface block through the door, against the pin's own setter and not
/// against a recording: the recording's three touch sections inject no surface
/// data, so the block's six fields are compared field by field with the record
/// the frame built, and the rest of that record is the seat's and the zero
/// offset the start posts.
#[test]
fn a_grab_with_a_surface_block_carries_it_into_the_record() {
    let frame = grab_frame();
    let thread = grab_thread(&frame);
    let item = Uuid::from_u128(GRAB_ITEM);
    let agent = grab_agent();
    thread
        .set_region_clock(Some(GRAB_BASE_MS))
        .expect("the clock froze");
    grab_seat(&frame, agent);
    let local = grab_local(&frame);

    let (says, rx) = grab_start(&frame, "touch");
    assert_eq!(grab_say_texts(&says), ["entry"], "the start's says");

    frame
        .object_grab(agent, local, Some(GRAB_SURFACE))
        .expect("the grab door took the post");
    wait_frames(&frame, 2);
    grab_pump(&thread, item, GRAB_BASE_MS, "the surface grab");

    let entries = grab_log(&thread, item, "the surface grab");
    assert_eq!(
        entries.len(),
        1,
        "the surface grab posted {} events",
        entries.len()
    );
    let record = entries[0]
        .detect
        .get(0)
        .expect("the surface grab carried no record");
    // The pin's setter copies the block's six fields into the record's six
    // (`Helpers.cs` 181–186), and the region's handler takes the packet's first
    // block alone (`Scene.PacketHandlers.cs` 328–330).
    assert_eq!(record.touch_face, GRAB_SURFACE.face_index, "the face");
    assert_eq!(record.touch_st, GRAB_SURFACE.st_coord, "the texture point");
    assert_eq!(record.touch_uv, GRAB_SURFACE.uv_coord, "the uv");
    assert_eq!(record.touch_pos, GRAB_SURFACE.position, "the surface point");
    assert_eq!(record.touch_normal, GRAB_SURFACE.normal, "the normal");
    assert_eq!(record.touch_binormal, GRAB_SURFACE.binormal, "the binormal");
    // The rest of the record is untouched by the block: the toucher's key and
    // place, the zero offset the start posts (`PhloxEngine.cs` 1123) and the
    // touched part's own link number (1182).
    assert_eq!(record.key, agent.to_string(), "the record's key");
    assert_eq!(record.owner, agent.to_string(), "the record's owner");
    assert_eq!(record.pos, GRAB_TOUCHER_AT, "the record's position");
    assert_eq!(record.grab, [0.0; 3], "the start carries an offset");
    assert_eq!(record.link_number, 0, "the record's link number");

    let (got, _trace) = grab_collect(&rx, 2, "the surface grab");
    assert_eq!(
        got,
        ["entry", "tstart 1"],
        "the surface grab's says are not the recording's"
    );
}

/// A part the region does not hold: 317–320's null is silence. An object gone,
/// hidden or never admitted posts nothing and answers nothing, so the held
/// session's log stays empty and the sink carries the start's say and no other.
#[test]
fn a_grab_on_a_part_the_region_does_not_hold_posts_nothing() {
    let frame = grab_frame();
    let thread = grab_thread(&frame);
    let item = Uuid::from_u128(GRAB_ITEM);
    let agent = grab_agent();
    thread
        .set_region_clock(Some(GRAB_BASE_MS))
        .expect("the clock froze");
    grab_seat(&frame, agent);

    let (_says, rx) = grab_start(&frame, "touch");
    frame
        .object_grab(agent, u32::MAX, None)
        .expect("the grab door took the post");
    wait_frames(&frame, 2);
    grab_pump(&thread, item, GRAB_BASE_MS, "the gone part");

    let entries = grab_log(&thread, item, "the gone part");
    assert!(
        entries.is_empty(),
        "the gone part posted {} events",
        entries.len()
    );
    let (got, _trace) = grab_collect(&rx, 1, "the gone part");
    assert_eq!(
        got,
        ["entry"],
        "the gone part's say is not the start's alone"
    );
}

/// The gate over an event the part's scripts do not subscribe. The recording's
/// own `touch` script carries `touch_start` and no `touch`, so the pin's
/// `part.ScriptEvents & scriptEvents.touch` (338, 384, 417) is clear for the
/// held drag's update and the post is not made; and with no `touch` handler the
/// pin never arms the repeat either (`CheckAndResetTouchWait`, 1634–1664, sets
/// `TouchActive` on `TOUCH_START` only when `HandlesTouch`), so nothing reaches
/// a handler at +100 either. Whether or not the repeat is armed, the log and
/// the sink stay where the start left them.
#[test]
fn a_grab_update_the_part_scripts_do_not_subscribe_never_reaches_a_handler() {
    let frame = grab_frame();
    let thread = grab_thread(&frame);
    let item = Uuid::from_u128(GRAB_ITEM);
    let agent = grab_agent();
    thread
        .set_region_clock(Some(GRAB_BASE_MS))
        .expect("the clock froze");
    grab_seat(&frame, agent);
    let local = grab_local(&frame);

    let (says, rx) = grab_start(&frame, "touch");
    assert_eq!(grab_say_texts(&says), ["entry"], "the start's says");

    grab_start_door(&frame, agent, local);
    grab_pump(&thread, item, GRAB_BASE_MS, "the grab");
    let entries = grab_log(&thread, item, "the grab");
    assert_eq!(entries.len(), 1, "the grab posted {} events", entries.len());
    assert_eq!(
        entries[0].event,
        ObjectEvent::TouchStart,
        "the grab's event is not the start"
    );

    // The held drag's update, and the reading a repeat would take at.
    grab_update_door(&frame, agent, GRAB_MOVED_AT);
    grab_pump(&thread, item, GRAB_BASE_MS + GRAB_INTERVAL_MS, "the update");
    let entries = grab_log(&thread, item, "the update");
    assert!(
        entries.is_empty(),
        "the unsubscribed update posted {} events",
        entries.len()
    );

    let (got, _trace) = grab_collect(&rx, 2, "the gate");
    assert_eq!(
        got,
        ["entry", "tstart 1"],
        "the unsubscribed update said lines"
    );
}
