// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The queue, the spam block and the reply shape, against
//! `fixtures/world-map`.
//!
//! Every expectation here comes from bytes the pinned C# wrote: the datagrams
//! are captured off a real `LLUDPClient` through a real `LLUDPServer`, the rows
//! are the pin's own `GridRegion` dictionary constructor's answer, and the queue
//! states are the module's own dictionaries read back by reflection. A Ferroan
//! value that only agreed with another Ferroan value would not match.
//!
//! `cargo xtask world-map generate` writes the fixture and
//! `cargo xtask world-map verify` repeats the observations.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use crate::circuit::CircuitServer;
use ferroan_protocol::{Msg, msgs::map_block_reply, packet::build_packet};
use serde_json::Value;
use sha2::{Digest, Sha256};
use uuid::Uuid;

/// The scope and the rectangle a source was asked for, in metres.
type Rectangle = (Uuid, i32, i32, i32, i32);

/// A source that answers the rows it was given, and counts the rectangles.
#[derive(Default)]
struct Fake {
    rows: Mutex<Vec<MapBlockRow>>,
    calls: AtomicUsize,
    last: Mutex<Option<Rectangle>>,
}

impl Fake {
    fn with(rows: Vec<MapBlockRow>) -> Arc<Self> {
        Arc::new(Self {
            rows: Mutex::new(rows),
            calls: AtomicUsize::new(0),
            last: Mutex::new(None),
        })
    }
}

impl MapBlockSource for Fake {
    fn range(
        &self,
        scope: Uuid,
        min_x: i32,
        max_x: i32,
        min_y: i32,
        max_y: i32,
    ) -> Pin<Box<dyn Future<Output = Vec<MapBlockRow>> + Send + '_>> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        *self
            .last
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) =
            Some((scope, min_x, max_x, min_y, max_y));
        let rows = self
            .rows
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone();
        Box::pin(std::future::ready(rows))
    }
}

/// One search the name source was asked for: the scope, the searched text and
/// the maximum, as `GetRegionsByName(m_stupidScope, mapName, 20)`
/// (MapSearchModule.cs 122) passes them.
type Search = (Uuid, String, usize);

/// A name source that answers the rows it was given and records the searches,
/// as [`Fake`] does for ranges. The recorded search is the recording's witness
/// that the module asks for what the pin asks for — the text itself, specials
/// and all — and for 20 and not some other cap.
#[derive(Default)]
struct FakeNames {
    rows: Mutex<Vec<MapBlockRow>>,
    calls: AtomicUsize,
    last: Mutex<Option<Search>>,
    /// Searches the source answers with nothing, whatever its rows.
    empty: bool,
}

impl FakeNames {
    fn with(rows: Vec<MapBlockRow>) -> Arc<Self> {
        Arc::new(Self {
            rows: Mutex::new(rows),
            calls: AtomicUsize::new(0),
            last: Mutex::new(None),
            empty: false,
        })
    }

    /// A source that answers nothing, the shape a failed grid call takes.
    fn empty() -> Arc<Self> {
        Arc::new(Self {
            empty: true,
            ..Self::default()
        })
    }
}

impl MapNameSource for FakeNames {
    fn names(
        &self,
        scope: Uuid,
        name: &str,
        max: usize,
    ) -> Pin<Box<dyn Future<Output = Vec<MapBlockRow>> + Send + '_>> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        *self
            .last
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = Some((scope, name.to_owned(), max));
        let rows = if self.empty {
            Vec::new()
        } else {
            self.rows
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .clone()
        };
        Box::pin(std::future::ready(rows))
    }
}

fn row(name: &str, loc_x: i32, loc_y: i32, size_x: i32, size_y: i32) -> MapBlockRow {
    MapBlockRow {
        region_name: name.to_owned(),
        loc_x,
        loc_y,
        size_x,
        size_y,
        access: 13,
        terrain_image: Uuid::from_u128(0x11),
        parcel_image: Uuid::from_u128(0xaa),
    }
}

fn request(min_x: u16, min_y: u16, flags: u32) -> MapBlockRequestData {
    spanned(min_x, min_y, min_x, min_y, flags)
}

/// A request over several cells, as the recording's `RequestMapBlocks` calls
/// make them: `(client, minX, minY, maxX, maxY, flag)`.
fn spanned(min_x: u16, min_y: u16, max_x: u16, max_y: u16, flags: u32) -> MapBlockRequestData {
    MapBlockRequestData {
        min_x,
        max_x,
        min_y,
        max_y,
        flags,
    }
}

fn empty() -> State {
    State {
        order: VecDeque::new(),
        blocked_order: VecDeque::new(),
        agents: HashMap::new(),
        blocked: HashMap::new(),
        names: VecDeque::new(),
    }
}

fn queued(state: &State, agent: Uuid) -> usize {
    state
        .agents
        .get(&agent)
        .map_or(0, |agent| agent.queue.len())
}

/// One recorded file, parsed.
fn fixture(name: &str) -> Value {
    let path = fixture_path(name);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path:?}: {error}"));
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("{path:?}: {error}"))
}

fn fixture_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("fixtures/world-map")
        .join(name)
}

fn unhex(text: &str) -> Vec<u8> {
    let text = text.as_bytes();
    assert!(
        text.len().is_multiple_of(2),
        "an odd hex length is not bytes"
    );
    (0..text.len() / 2)
        .map(|index| {
            let pair = &text[index * 2..index * 2 + 2];
            let high = (pair[0] as char).to_digit(16).expect("a hex digit");
            let low = (pair[1] as char).to_digit(16).expect("a hex digit");
            (high * 16 + low) as u8
        })
        .collect()
}

/// The datagram `build_packet` frames for one message, which is what the
/// circuit puts on the wire. Generic over the message, because the search
/// recording's Task-category datagrams are alerts rather than replies.
fn datagram<M: Msg>(message: &M) -> Vec<u8> {
    let mut out = Vec::new();
    build_packet(message, 1, true, false, &[], &mut out).unwrap();
    out
}

// ------------------------------------------------------------- the fixture ----

/// Every recording is the one the pinned C# wrote: the digest beside each is
/// the SHA-256 of the file, so an edited or half-regenerated fixture fails here
/// before any case does.
#[test]
fn every_recording_is_what_the_pin_wrote() {
    for (name, digest) in [
        ("blocks", "blocks-digest.txt"),
        ("queue", "queue-digest.txt"),
        ("search", "search-digest.txt"),
    ] {
        let recorded = std::fs::read_to_string(fixture_path(digest))
            .unwrap_or_else(|error| panic!("{digest:?}: {error}"));
        let bytes = std::fs::read(fixture_path(&format!("{name}.json")))
            .unwrap_or_else(|error| panic!("{name}.json: {error}"));
        let mut hasher = Sha256::new();
        hasher.update(&bytes);
        let computed = hasher.finalize();
        let expected = recorded.trim();
        assert_eq!(
            computed.iter().fold(String::new(), |mut text, byte| {
                use std::fmt::Write;
                let _ = write!(text, "{byte:02x}");
                text
            }),
            expected,
            "{name}.json is not the file {digest} names"
        );
    }
}

/// The revision is Pin10, the pin `docs/REFERENCES.md` names for everything
/// that is not Jolt or physics.
#[test]
fn the_recording_is_from_pin10() {
    let recorded = fixture("blocks.json");
    assert_eq!(
        recorded["revision"].as_str().expect("a revision"),
        "7dbaf74dd6d4c520d31875b7e37a31fade29323a"
    );
}

// ------------------------------------------------------------------- rows ----

/// Every recorded block, for every flag, from the row the pin read back. The
/// copy decides x, y, access, the name and which image the flag names; the size
/// pair is the region's own.
#[test]
fn every_recorded_row_copies_as_the_pin_copies() {
    let recorded = fixture("blocks.json");
    let mut checked = 0;
    for entry in recorded["rows"].as_array().expect("rows") {
        let id = entry["id"].as_str().expect("an id");
        if entry["source"].as_str() == Some("null") {
            // Recorded on its own: `a_null_row_answers_non_existent`.
            continue;
        }
        let Some(parsed) = entry.get("parsed").and_then(Value::as_object) else {
            // A row the pin's constructor threw on: the region side answers no
            // range at all, which `parse_range_row`'s test covers.
            assert!(
                entry["thrown"].is_string(),
                "{id} has neither a parsed row nor a thrown name"
            );
            continue;
        };
        let source = MapBlockRow {
            region_name: parsed["region_name"].as_str().expect("a name").to_owned(),
            loc_x: parsed["loc_x"].as_i64().expect("loc_x") as i32,
            loc_y: parsed["loc_y"].as_i64().expect("loc_y") as i32,
            size_x: parsed["size_x"].as_i64().expect("size_x") as i32,
            size_y: parsed["size_y"].as_i64().expect("size_y") as i32,
            access: parsed["access"].as_u64().expect("access") as u8,
            terrain_image: Uuid::parse_str(parsed["terrain_image"].as_str().expect("terrain"))
                .expect("a terrain id"),
            parcel_image: Uuid::parse_str(parsed["parcel_image"].as_str().expect("parcel"))
                .expect("a parcel id"),
        };
        for block in entry["blocks"].as_array().expect("blocks") {
            let flag = block["flag"].as_u64().expect("a flag") as u32;
            let made = map_block_from_grid_region(Some(&source), flag);
            assert_eq!(
                made.x,
                block["x"].as_u64().expect("x") as u16,
                "{id} flag {flag} x"
            );
            assert_eq!(
                made.y,
                block["y"].as_u64().expect("y") as u16,
                "{id} flag {flag} y"
            );
            assert_eq!(
                made.access,
                block["access"].as_u64().expect("access") as u8,
                "{id} flag {flag} access"
            );
            assert_eq!(
                made.map_image_id,
                Uuid::parse_str(block["map_image_id"].as_str().expect("an image id"))
                    .expect("an image id"),
                "{id} flag {flag} image"
            );
            // `MapBlockFromGridRegion` writes the region's name into the block
            // and cuts nothing (WorldMapModule.cs 1130); `SendMapBlock` cuts at
            // the field (LLClientView.cs 2167). Ferroan cuts at the copy, so the
            // recorded bytes are compared exactly where the name fits, and where
            // it does not the cut is checked to be a prefix of the recording that
            // ends on a character boundary.
            let captured = unhex(block["name_hex"].as_str().expect("a name hex"));
            assert_eq!(
                captured.as_slice(),
                block["name"].as_str().expect("a name").as_bytes(),
                "{id} flag {flag}: the recording's two names disagree"
            );
            if captured.is_empty() {
                // `ret > 0` gates the terminator (Util.cs 3063), so an empty
                // name is an empty field with none.
                assert!(made.name.is_empty(), "{id} flag {flag} name");
            } else if captured.len() < NAME_FIELD {
                let mut expected = captured.clone();
                expected.push(0);
                assert_eq!(made.name, expected, "{id} flag {flag} name");
            } else {
                assert_eq!(made.name.len(), NAME_FIELD, "{id} flag {flag} name length");
                assert_eq!(
                    made.name[NAME_FIELD - 1],
                    0,
                    "{id} flag {flag} name terminator"
                );
                let body = &made.name[..NAME_FIELD - 1];
                assert!(
                    captured.starts_with(body),
                    "{id} flag {flag}: the cut is not a prefix of the recording"
                );
                assert!(
                    std::str::from_utf8(body).is_ok(),
                    "{id} flag {flag}: the cut lands inside a character"
                );
            }
            // The copy never writes these, so `MapBlockData`'s zeros stay —
            // and the recording says so for every block it carries, which is
            // what makes the zeros the pin's answer (`MapBlockFromGridRegion`
            // writes Access, MapImageId, Name, X, Y, SizeX and SizeY and leaves
            // the rest at their defaults, WorldMapModule.cs 1110-1140 over
            // MapBlockData.cs 35-44) and not this port's. Read from the
            // recording rather than hardcoded, and widened on both sides so no
            // cast can turn a recorded value into agreement with a zero.
            assert_eq!(
                u64::from(made.region_flags),
                block["region_flags"].as_u64().expect("region_flags"),
                "{id} flag {flag} region flags"
            );
            assert_eq!(
                u64::from(made.water_height),
                block["water_height"].as_u64().expect("water_height"),
                "{id} flag {flag} water"
            );
            assert_eq!(
                u64::from(made.agents),
                block["agents"].as_u64().expect("agents"),
                "{id} flag {flag} agents"
            );
            let extent = map_block_size(Some(&source));
            assert_eq!(
                extent.size_x,
                block["size_x"].as_u64().expect("size_x") as u16
            );
            assert_eq!(
                extent.size_y,
                block["size_y"].as_u64().expect("size_y") as u16
            );
            checked += 1;
        }
    }
    assert!(checked > 100, "only {checked} blocks were checked");
}

/// A null region answers `NonExistent` and the zero id, and leaves the rest of
/// the block alone (WorldMapModule.cs 1112-1119).
///
/// Every field is read from the row the pin answered with and not from the
/// port's own constants. This test is the only reader of the `null-region` row,
/// because `every_recorded_row_copies_as_the_pin_copies` skips it, so an
/// assertion written against `SIM_ACCESS_NON_EXISTENT` or `Uuid::nil()` would
/// compare the port to itself and a constant moved off the pin's value would
/// still pass; AGENTS.md section 6 asks for the captured bytes rather than a
/// round trip of our own encoder. The recording carries the pin's answer for
/// all ten of the row's blocks: access 255, x and y 0, a nil image id, no name
/// and no name hex, and zeros for the three fields the copy never writes and
/// for the two sizes.
#[test]
fn a_null_row_answers_non_existent() {
    let recorded = fixture("blocks.json");
    let entry = recorded["rows"]
        .as_array()
        .expect("rows")
        .iter()
        .find(|entry| entry["id"].as_str() == Some("null-region"))
        .expect("a null-region row");
    assert!(entry.get("parsed").is_none_or(Value::is_null));
    let mut checked = 0;
    for block in entry["blocks"].as_array().expect("blocks") {
        let flag = block["flag"].as_u64().expect("a flag") as u32;
        let made = map_block_from_grid_region(None, flag);
        assert_eq!(
            made.access,
            block["access"].as_u64().expect("access") as u8,
            "flag {flag} access"
        );
        assert_eq!(
            made.map_image_id,
            Uuid::parse_str(block["map_image_id"].as_str().expect("an image id"))
                .expect("an image id"),
            "flag {flag} image"
        );
        assert_eq!(
            made.x,
            block["x"].as_u64().expect("x") as u16,
            "flag {flag} x"
        );
        assert_eq!(
            made.y,
            block["y"].as_u64().expect("y") as u16,
            "flag {flag} y"
        );
        // The pin wrote no name for a null region, so the recording carries
        // neither a name nor its hex, and the port answers the empty field.
        assert!(
            block["name"].is_null(),
            "flag {flag}: the recording carries a name for a null region"
        );
        assert!(
            block["name_hex"].is_null(),
            "flag {flag}: the recording carries a name hex for a null region"
        );
        assert!(made.name.is_empty(), "flag {flag} name");
        // `RegionFlags`, `WaterHeight` and `Agents` are never written on either
        // path, and the recording says so for this row's blocks as it does for
        // every other. Widened on both sides so no cast can turn a recorded
        // value into agreement with a zero.
        assert_eq!(
            u64::from(made.region_flags),
            block["region_flags"].as_u64().expect("region_flags"),
            "flag {flag} region flags"
        );
        assert_eq!(
            u64::from(made.water_height),
            block["water_height"].as_u64().expect("water_height"),
            "flag {flag} water"
        );
        assert_eq!(
            u64::from(made.agents),
            block["agents"].as_u64().expect("agents"),
            "flag {flag} agents"
        );
        let extent = map_block_size(None);
        assert_eq!(
            extent.size_x,
            block["size_x"].as_u64().expect("size_x") as u16,
            "flag {flag} size_x"
        );
        assert_eq!(
            extent.size_y,
            block["size_y"].as_u64().expect("size_y") as u16,
            "flag {flag} size_y"
        );
        checked += 1;
    }
    assert!(
        checked >= 10,
        "only {checked} of the row's blocks were checked"
    );
}

// --------------------------------------------------------------- datagrams ----

/// Every recorded datagram, byte for byte, from the blocks the pin was given.
/// This is the whole reply: the header, the agent id, the flag, the block count,
/// each block's field order, the name field's encoding and truncation, and the
/// Size block — including the cut a batch of long names makes.
#[test]
fn every_recorded_datagram_is_the_one_the_pin_sent() {
    let recorded = fixture("blocks.json");
    let mut checked = 0;
    for entry in recorded["packets"].as_array().expect("packets") {
        let id = entry["id"].as_str().expect("an id");
        let agent = Uuid::parse_str(entry["agent"].as_str().expect("an agent")).expect("an agent");
        let flags = entry["flags"].as_u64().expect("flags") as u32;
        let blocks: Vec<(map_block_reply::Data, map_block_reply::Size)> = entry["blocks"]
            .as_array()
            .unwrap_or_else(|| panic!("{id} has no blocks"))
            .iter()
            .map(block)
            .collect();
        let made: Vec<Vec<u8>> = reply(agent, flags, blocks).iter().map(datagram).collect();
        let sent: Vec<Vec<u8>> = entry["datagrams"]
            .as_array()
            .unwrap_or_else(|| panic!("{id} has no datagrams"))
            .iter()
            .map(|datagram| unhex(datagram["hex"].as_str().expect("hex")))
            .collect();
        assert_eq!(
            made.len(),
            sent.len(),
            "{id}: {} datagrams, the pin sent {}",
            made.len(),
            sent.len()
        );
        for (index, (ours, theirs)) in made.iter().zip(&sent).enumerate() {
            // The sequence number is this circuit's own, not the pin's.
            assert_eq!(ours.len(), theirs.len(), "{id} datagram {index} length");
            assert_eq!(ours[0], 0x40, "{id} datagram {index} is not reliable");
            assert_eq!(ours[5], 0, "{id} datagram {index} has an extra header");
            assert_eq!(
                &ours[6..],
                &theirs[6..],
                "{id} datagram {index} differs from the recording"
            );
        }
        checked += sent.len();
    }
    assert!(checked >= 20, "only {checked} datagrams were checked");
}

/// The cut the recording names: ten 200-character names cross `MAXPAYLOAD`
/// three times over, and the block that crossed starts the next datagram.
#[test]
fn a_long_named_batch_is_cut_where_the_pin_cuts_it() {
    let recorded = fixture("blocks.json");
    let entry = recorded["packets"]
        .as_array()
        .expect("packets")
        .iter()
        .find(|entry| entry["id"].as_str() == Some("split-long-names"))
        .expect("a split-long-names case");
    let lengths: Vec<u64> = entry["datagrams"]
        .as_array()
        .expect("datagrams")
        .iter()
        .map(|datagram| datagram["length"].as_u64().expect("a length"))
        .collect();
    assert_eq!(
        lengths.len(),
        3,
        "the pin cut a ten block batch into {lengths:?}"
    );
    let blocks: Vec<(map_block_reply::Data, map_block_reply::Size)> = entry["blocks"]
        .as_array()
        .expect("blocks")
        .iter()
        .map(block)
        .collect();
    let made: Vec<Vec<u8>> = reply(AGENT, 0, blocks).iter().map(datagram).collect();
    assert_eq!(made.len(), lengths.len());
    for (ours, length) in made.iter().zip(&lengths) {
        assert_eq!(ours.len() as u64, *length);
    }
    // Every block appears exactly once across the three datagrams.
    let count: usize = made
        .iter()
        .map(|bytes| {
            let message = MapBlockReply::decode(&bytes[10..]).expect("a reply");
            message.data.len()
        })
        .sum();
    assert_eq!(count, 10, "the cut lost or repeated a block");
}

/// One block on the wire is 28 bytes plus its name, which is what the capacity
/// check measures (LLClientView.cs 2164-2176).
#[test]
fn a_block_measures_its_own_bytes() {
    let mut block = map_block_reply::Data::default();
    assert_eq!(block_bytes(&block), 28);
    block.name = vec![0; 9];
    assert_eq!(block_bytes(&block), 37);
    block.name = vec![0; NAME_FIELD];
    assert_eq!(block_bytes(&block), 28 + NAME_FIELD);
}

/// The Size block's reserve is per entry, not per datagram (LLClientView.cs
/// 2155, 2178-2179 and 2213-2216): the pin arms a datagram at `MAXPAYLOAD`
/// less its header and takes four off it for every entry as that entry is
/// written, so the room the k-th block is checked against falls by four per
/// entry — 1165 for the first, 1129 for the tenth — and a cut re-arms the
/// carried entry's own four with the new datagram. The assertion this test
/// used to carry froze the once-per-datagram reading of 2178-2179, and the
/// recording's own `split-per-entry-reserve` case sits inside the window it
/// left open: ten 113-byte blocks where the pin cuts after nine.
#[test]
fn the_capacity_leaves_room_for_the_size_block() {
    let armed = MAX_PAYLOAD - REPLY_HEADER;
    // The arm itself carries no reserve (2155); the first entry's four comes
    // off as the first block is written (2178-2179).
    assert_eq!(armed, 1169);
    assert_eq!(armed - SIZE_OVERHEAD, 1165);
    assert_eq!(armed - 10 * SIZE_OVERHEAD, 1129);
    // The re-arm after a cut charges the carried entry's own four.
    assert_eq!(
        capacity_for(REPLY_HEADER, false),
        MAX_PAYLOAD - REPLY_HEADER
    );
    assert_eq!(
        capacity_for(REPLY_HEADER, true),
        MAX_PAYLOAD - REPLY_HEADER - SIZE_OVERHEAD
    );
    // A position past the bound cannot wrap: the comparison then simply fails.
    assert_eq!(capacity_for(MAX_PAYLOAD + 100, false), 0);
}

/// The two windows the per-entry reserve opens, recorded: the pin charges
/// every entry its own four Size bytes, so ten 84-character names (113-byte
/// blocks with their terminators) cut after nine and four 253-character names
/// (282-byte blocks) cut after three, while a once-per-datagram reserve fits
/// both batches into a single datagram — the first of them even past
/// `MAXPAYLOAD`, 1202 bytes for ten blocks' sizes and names. The cut points
/// below are the pin's, read off the recording's own datagrams, not computed
/// here.
#[test]
fn the_size_reserve_cuts_where_the_pin_cuts_it() {
    let recorded = fixture("blocks.json");
    for (id, pin_counts) in [
        ("split-per-entry-reserve", vec![9usize, 1]),
        ("split-four-long", vec![3, 1]),
    ] {
        let entry = recorded["packets"]
            .as_array()
            .expect("packets")
            .iter()
            .find(|entry| entry["id"].as_str() == Some(id))
            .unwrap_or_else(|| panic!("a {id} case"));
        // The pin's own cut, decoded from the datagrams it sent.
        let sent: Vec<usize> = entry["datagrams"]
            .as_array()
            .expect("datagrams")
            .iter()
            .map(|datagram| {
                let bytes = unhex(datagram["hex"].as_str().expect("hex"));
                MapBlockReply::decode(&bytes[10..])
                    .expect("a reply")
                    .data
                    .len()
            })
            .collect();
        assert_eq!(
            sent, pin_counts,
            "{id}: the pin's cut is not what the review names"
        );
        let blocks: Vec<(map_block_reply::Data, map_block_reply::Size)> = entry["blocks"]
            .as_array()
            .unwrap_or_else(|| panic!("{id} has no blocks"))
            .iter()
            .map(block)
            .collect();
        let made = reply(AGENT, 0, blocks);
        assert_eq!(
            made.len(),
            sent.len(),
            "{id}: Ferroan cut {} datagrams, the pin cut {}",
            made.len(),
            sent.len()
        );
        for (index, (ours, theirs)) in made.iter().zip(&sent).enumerate() {
            assert_eq!(
                ours.data.len(),
                *theirs,
                "{id} datagram {index} carries a different block count"
            );
        }
    }
}

// -------------------------------------------------------------- name field ----

/// `Util.osUTF8Getbytes` with a 255 byte destination: the terminator, the
/// 254 byte read limit and the 254 byte write limit each show.
#[test]
fn the_name_field_follows_osutf8getbytes() {
    assert!(
        name_field("", NAME_FIELD).is_empty(),
        "an empty name has no field"
    );
    assert_eq!(name_field("Home", NAME_FIELD), b"Home\0");
    // 300 characters: 254 are read and written, then the terminator.
    let long = name_field(&"n".repeat(300), NAME_FIELD);
    assert_eq!(long.len(), NAME_FIELD);
    assert_eq!(&long[..254], &[b'n'; 254], "254 are read and written");
    assert_eq!(long[254], 0, "and the terminator is the 255th byte");
    // Two- and three-byte characters fit inside the room, and the room is
    // checked before the write, so a character is never cut in half.
    assert_eq!(name_field("É", NAME_FIELD), [0xC3, 0x89, 0]);
    assert_eq!(name_field("région", NAME_FIELD), b"r\xc3\xa9gion\0");
    // An astral character is a surrogate pair in the source and four bytes here.
    assert_eq!(name_field("🦊", NAME_FIELD), [0xF0, 0x9F, 0xA6, 0x8A, 0]);
    // 254 bytes is the write limit: 127 two-byte characters fill it exactly and
    // the next one would need two more bytes, so the terminator is the 255th.
    let wide = name_field(&"É".repeat(200), NAME_FIELD);
    assert_eq!(wide.len(), NAME_FIELD);
    let pairs: Vec<u8> = (0..127).flat_map(|_| [0xC3, 0x89]).collect();
    assert_eq!(wide[..254], pairs[..], "127 two-byte characters");
    assert_eq!(wide[254], 0, "and the terminator");
    // One byte short of that, the next character still fits and is written.
    let nearly = name_field(&"É".repeat(126), NAME_FIELD);
    assert_eq!(nearly.len(), 253, "252 bytes plus a terminator");
}

// ------------------------------------------------------------------ queue ----

/// `agentq.Count < 150` keeps every request, and the 151st is refused and
/// starts the block (WorldMapModule.cs 975-981). The recorded states are the
/// module's own dictionaries.
#[test]
fn the_queue_bound_and_the_block_are_the_pins() {
    let recorded = fixture("queue.json");
    assert_eq!(
        recorded["bound"].as_u64().expect("a bound"),
        MAX_MAP_BLOCK_QUEUE as u64
    );
    assert_eq!(
        recorded["spam_block_ms"].as_f64().expect("a block"),
        SPAM_BLOCK_TIME.as_millis() as f64,
        "SPAMBLOCKTIMEms is read off the module, not typed here"
    );
    let now = Instant::now();
    for case in recorded["cases"].as_array().expect("cases") {
        let id = case["id"].as_str().expect("an id");
        if id != "queue-150" && id != "queue-151" {
            continue;
        }
        let count = case["count"].as_u64().expect("a count");
        let agent = Uuid::parse_str(case["agent"].as_str().expect("an agent")).expect("an id");
        let mut state = empty();
        let mut refused = 0;
        for _ in 0..count {
            if admit(&mut state, agent, spanned(1, 2, 3, 4, 0), now) != Admitted::Queued {
                refused += 1;
            }
        }
        let recorded_state = case["state"].as_object().expect("a state");
        assert_eq!(
            queued(&state, agent),
            recorded_state["queued"].as_u64().expect("queued") as usize,
            "{id}: the queue holds what the module held"
        );
        assert_eq!(
            state.blocked.contains_key(&agent),
            recorded_state["blocked"].as_bool().expect("blocked"),
            "{id}: the block is or is not set"
        );
        assert!(!recorded_state["expired"].as_bool().expect("expired"));
        assert_eq!(
            refused as u64,
            count.saturating_sub(MAX_MAP_BLOCK_QUEUE as u64)
        );
        // The stored request is the one recorded, field for field.
        for end in ["first", "last"] {
            let stored = case[end].as_object().expect("a stored request");
            let want = spanned(
                stored["min_x"].as_u64().expect("min_x") as u16,
                stored["min_y"].as_u64().expect("min_y") as u16,
                stored["max_x"].as_u64().expect("max_x") as u16,
                stored["max_y"].as_u64().expect("max_y") as u16,
                stored["flags"].as_u64().expect("flags") as u32,
            );
            let queue = state.agents[&agent].queue.clone();
            let stored_request = if end == "first" {
                queue.front().copied()
            } else {
                queue.back().copied()
            };
            assert_eq!(stored_request, Some(want), "{id}: {end}");
        }
    }
}

/// The past-cap request and the one inside the block are the two refusals the
/// pin logs nothing for and ferroan reports: `udp.map-block-queue` at the cap
/// and `udp.map-block-spam` while the agent is blocked. Both travel through
/// [`WorldMap::request`], the reporting wrapper around `admit`, which the bound
/// test above drives directly — so this test drives `request` itself, and only
/// this test raises either id, which is what makes the deltas below sound.
///
/// Nothing here awaits: the current-thread runtime never polls the worker this
/// map starts, so the queue holds every request until the test reads it back,
/// and the bound is met deterministically rather than raced against a pass.
#[tokio::test]
async fn the_bound_and_the_block_report_their_ids() {
    let queue_before = limit_refusals("udp.map-block-queue");
    let spam_before = limit_refusals("udp.map-block-spam");
    let source = Fake::with(vec![row("Home", 4096, 8192, 256, 256)]);
    let world = WorldMap::start(
        Arc::clone(&source) as Arc<dyn MapBlockSource>,
        Arc::new(FakeNames::default()) as Arc<dyn MapNameSource>,
        Uuid::nil(),
        "Region".to_owned(),
    );
    let agent = Uuid::from_u128(7);
    for _ in 0..MAX_MAP_BLOCK_QUEUE {
        assert_eq!(
            world.request(agent, request(16, 32, 0)),
            MapBlockRequested::Queued
        );
    }
    assert_eq!(
        world.request(agent, request(16, 32, 0)),
        MapBlockRequested::Blocked,
        "the 151st request is refused, not queued (975-981)"
    );
    assert_eq!(
        limit_refusals("udp.map-block-queue") - queue_before,
        1,
        "the refusal reports the queue bound at 150 seen as 151"
    );
    assert_eq!(
        world.request(agent, request(16, 32, 0)),
        MapBlockRequested::Blocked,
        "the request inside the block is refused (921-932)"
    );
    assert_eq!(
        limit_refusals("udp.map-block-spam") - spam_before,
        1,
        "the refusal inside the block reports the spam block"
    );
}

/// An expired block releases the agent only when its queue has drained
/// (921-932), and the slow expire pass examines the first blocked key only
/// (936-953). Both are recorded, so the clock is moved rather than waited out.
#[test]
fn the_release_rules_are_the_pins() {
    let recorded = fixture("queue.json");
    let cases: Vec<&Value> = recorded["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .collect();
    // `base` is the moment the recording's own requests were made, and the
    // deadline the module set beside them. `later` is past that deadline, so a
    // block reads as expired without waiting 30 seconds.
    let base = Instant::now();
    let later = base + SPAM_BLOCK_TIME + Duration::from_secs(1);
    for case in &cases {
        let id = case["id"].as_str().expect("an id");
        match id {
            "block-drops-with-a-queue" | "block-released-when-drained" => {
                let agent = Uuid::parse_str(case["agent"].as_str().expect("an agent")).expect("id");
                let drained = case["drained"].as_bool().expect("drained");
                let mut state = empty();
                if !drained {
                    assert_eq!(
                        admit(&mut state, agent, spanned(1, 2, 3, 4, 0), base),
                        Admitted::Queued
                    );
                }
                // The deadline 979 would have set, now read as expired.
                state.blocked.insert(agent, base);
                state.blocked_order.push_back(agent);
                let before = case["before"].as_object().expect("before");
                assert_eq!(
                    queued(&state, agent),
                    before["queued"].as_u64().expect("queued") as usize
                );
                assert_eq!(
                    admit(&mut state, agent, spanned(5, 6, 7, 8, 2), later),
                    if drained {
                        Admitted::Queued
                    } else {
                        Admitted::SpamBlocked(base)
                    },
                    "{id}"
                );
                let after = case["after"].as_object().expect("after");
                assert_eq!(
                    queued(&state, agent),
                    after["queued"].as_u64().expect("queued") as usize
                );
                assert_eq!(
                    state.blocked.contains_key(&agent),
                    after["blocked"].as_bool().expect("blocked"),
                    "{id}"
                );
                let stored = case["queued"].as_object().expect("queued");
                assert_eq!(
                    state.agents[&agent].queue.back().copied(),
                    Some(spanned(
                        stored["min_x"].as_u64().expect("min_x") as u16,
                        stored["min_y"].as_u64().expect("min_y") as u16,
                        stored["max_x"].as_u64().expect("max_x") as u16,
                        stored["max_y"].as_u64().expect("max_y") as u16,
                        stored["flags"].as_u64().expect("flags") as u32,
                    )),
                    "{id}: the request stored is the one recorded"
                );
            }
            "expire-one-releases-one" | "expire-one-releases-none" => {
                let first = id_value(case, "first");
                let second = id_value(case, "second");
                let asker = id_value(case, "asker");
                let drained = case["drained"].as_bool().expect("drained");
                let mut state = empty();
                if !drained {
                    assert_eq!(
                        admit(&mut state, first, request(1, 1, 0), base),
                        Admitted::Queued
                    );
                }
                assert_eq!(
                    admit(&mut state, second, request(2, 2, 0), base),
                    Admitted::Queued
                );
                state.blocked.insert(first, base);
                state.blocked_order.push_back(first);
                state.blocked.insert(second, base);
                state.blocked_order.push_back(second);
                let before: Vec<String> =
                    strings(case["blocked_before"].as_array().expect("before"));
                assert_eq!(
                    blocked_order(&state),
                    before,
                    "{id}: the order is the recorded one"
                );
                assert_eq!(
                    admit(&mut state, asker, request(3, 3, 0), later),
                    Admitted::Queued
                );
                let after: Vec<String> = strings(case["blocked_after"].as_array().expect("after"));
                assert_eq!(
                    blocked_order(&state),
                    after,
                    "{id}: one request releases one at most"
                );
            }
            "two-agents-independent" => {
                let blocked = id_value(case, "blocked");
                let other = id_value(case, "other");
                let mut state = empty();
                for _ in 0..151 {
                    let _ = admit(&mut state, blocked, request(1, 1, 0), base);
                }
                assert_eq!(
                    admit(&mut state, other, request(2, 2, 2), base),
                    Admitted::Queued
                );
                let theirs = case["other_state"].as_object().expect("other state");
                assert_eq!(
                    queued(&state, other),
                    theirs["queued"].as_u64().expect("queued") as usize
                );
                assert!(
                    !state.blocked.contains_key(&other),
                    "another agent is not blocked"
                );
                let ours = case["blocked_state"].as_object().expect("blocked state");
                assert_eq!(
                    queued(&state, blocked),
                    ours["queued"].as_u64().expect("queued") as usize
                );
                assert!(
                    state.blocked.contains_key(&blocked),
                    "the spammer is blocked"
                );
            }
            "client-logged-out" => {
                let agent = id_value(case, "agent");
                let mut state = empty();
                assert_eq!(
                    admit(&mut state, agent, spanned(1, 2, 3, 4, 0), base),
                    Admitted::Queued
                );
                state.blocked.insert(agent, base);
                state.blocked_order.push_back(agent);
                // `ClientLoggedOut` (330-340) removes the queue only.
                state.agents.remove(&agent);
                state.order.retain(|kept| *kept != agent);
                let removed = case["removed"].as_object().expect("removed");
                assert_eq!(
                    queued(&state, agent),
                    removed["queued"].as_u64().expect("queued") as usize
                );
                assert_eq!(
                    state.blocked.contains_key(&agent),
                    removed["blocked"].as_bool().expect("blocked"),
                    "the block survives the removal, as it does in C#"
                );
                assert_eq!(
                    admit(&mut state, agent, spanned(5, 6, 7, 8, 2), later),
                    Admitted::Queued
                );
                let after = case["after"].as_object().expect("after");
                assert_eq!(
                    queued(&state, agent),
                    after["queued"].as_u64().expect("queued") as usize
                );
                assert!(
                    !state.blocked.contains_key(&agent),
                    "the request released it"
                );
            }
            "client-logged-out-live" => {
                let agent = id_value(case, "agent");
                let mut state = empty();
                assert_eq!(
                    admit(&mut state, agent, spanned(1, 2, 3, 4, 0), base),
                    Admitted::Queued
                );
                // 979's deadline, still in the future. `later` would read it as
                // expired, which is the other case's job.
                let until = base + SPAM_BLOCK_TIME;
                state.blocked.insert(agent, until);
                state.blocked_order.push_back(agent);
                // `ClientLoggedOut` (330-340) removes the queue only.
                state.agents.remove(&agent);
                state.order.retain(|kept| *kept != agent);
                let removed = case["removed"].as_object().expect("removed");
                assert_eq!(
                    queued(&state, agent),
                    removed["queued"].as_u64().expect("queued") as usize
                );
                assert_eq!(
                    state.blocked.contains_key(&agent),
                    removed["blocked"].as_bool().expect("blocked"),
                    "the block survives the removal, as it does in C#"
                );
                assert!(
                    !removed["expired"].as_bool().expect("expired"),
                    "the recorded deadline has not run out"
                );
                assert_eq!(state.blocked.get(&agent).copied(), Some(until));
                // 921-931 reads `spamBlocked` before it reaches the queue at
                // 969-974 and returns at 931, so the request is refused.
                assert_eq!(
                    admit(&mut state, agent, spanned(5, 6, 7, 8, 2), base),
                    Admitted::SpamBlocked(until),
                    "{id}"
                );
                let refused = case["refused"].as_object().expect("refused");
                assert_eq!(
                    queued(&state, agent),
                    refused["queued"].as_u64().expect("queued") as usize
                );
                assert_eq!(
                    state.blocked.contains_key(&agent),
                    refused["blocked"].as_bool().expect("blocked")
                );
                assert!(!refused["expired"].as_bool().expect("expired"));
                assert_eq!(
                    state.blocked.get(&agent).copied(),
                    Some(until),
                    "{id}: a refusal does not move the deadline; 979 is the only assignment"
                );
                assert!(
                    !case["deadline_moved"].as_bool().expect("deadline_moved"),
                    "{id}: and the pin recorded no move either"
                );
            }
            // The bound itself is driven by `the_queue_bound_and_the_block_are_
            // the_pins`; every other case the recording holds is driven here, and
            // a case added to neither fails this test rather than passing silently.
            id => assert!(
                matches!(id, "queue-150" | "queue-151"),
                "a case the recording holds but no test drives: {id}"
            ),
        }
    }
}

/// The recorded `client-logged-out` case removes the agent by hand, and its
/// deadline has already run out, so it settles the release path alone. This one
/// goes through `drain_pass`, which is the only place a closed circuit takes an
/// agent with it, and is anchored in `client-logged-out-live`: the pin leaves an
/// empty queue under a live block and refuses the next request without moving the
/// deadline, because `RequestMapBlocks` reads `spamBlocked` at 921-931 before it
/// reaches the queue at 969-974. `ClientLoggedOut` (330-340) removes
/// `m_rootAgents` and `m_mapBlockRequests` and leaves `spamBlocked` alone, so an
/// agent that logs out inside its block is still blocked when it logs back in and
/// can fill 150 requests again only after the 30 seconds run out.
#[test]
fn a_pruned_agent_keeps_its_spam_block() {
    let recorded = fixture("queue.json");
    let live = recorded["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .find(|case| case["id"].as_str() == Some("client-logged-out-live"))
        .expect("a client-logged-out-live case");
    for field in ["removed", "refused"] {
        let state = &live[field];
        assert_eq!(
            state["queued"].as_u64(),
            Some(0),
            "{field}: the pin's queue is gone"
        );
        assert_eq!(
            state["blocked"].as_bool(),
            Some(true),
            "{field}: and its block stands"
        );
        assert_eq!(
            state["expired"].as_bool(),
            Some(false),
            "{field}: one that has not run out"
        );
    }
    assert_eq!(
        live["deadline_moved"].as_bool(),
        Some(false),
        "the refused request did not move the deadline"
    );

    let mut state = empty();
    let agent = Uuid::from_u128(11);
    let base = Instant::now();
    for index in 0..MAX_MAP_BLOCK_QUEUE {
        assert_eq!(
            admit(
                &mut state,
                agent,
                request(index as u16, index as u16, 0),
                base
            ),
            Admitted::Queued,
            "request {index}"
        );
    }
    assert_eq!(
        admit(&mut state, agent, request(999, 999, 0), base),
        Admitted::QueueFull
    );
    let until = state.blocked.get(&agent).copied().expect("a block");

    // The worker has taken the queue and the circuit has gone, so the next pass
    // prunes the entry.
    let agent_state = state.agents.get_mut(&agent).expect("an agent");
    agent_state.queue.clear();
    agent_state.replies = None;
    assert!(state.drain_pass().is_empty());
    assert!(!state.agents.contains_key(&agent), "the entry is pruned");
    assert!(!state.order.contains(&agent));
    assert_eq!(
        state.blocked.get(&agent).copied(),
        Some(until),
        "the block outlives the queue"
    );
    assert!(blocked_order(&state).contains(&agent.to_string()));

    // Inside the block a request from that agent is still refused, and the
    // deadline is not extended: the pin only assigns it on a full queue (979).
    let inside = base + SPAM_BLOCK_TIME / 2;
    assert_eq!(
        admit(&mut state, agent, request(1, 1, 0), inside),
        Admitted::SpamBlocked(until)
    );
    assert_eq!(state.blocked.get(&agent).copied(), Some(until));
    assert_eq!(queued(&state, agent), 0);

    // Past it, the pruned entry reads as drained and the request is queued.
    let after = until + Duration::from_secs(1);
    assert_eq!(
        admit(&mut state, agent, request(2, 2, 0), after),
        Admitted::Queued
    );
    assert!(!state.blocked.contains_key(&agent));
    assert_eq!(queued(&state, agent), 1);
}

fn id_value(case: &&Value, key: &str) -> Uuid {
    Uuid::parse_str(case[key].as_str().expect("an id")).expect("an id")
}

fn strings(values: &[Value]) -> Vec<String> {
    values
        .iter()
        .map(|value| value.as_str().expect("a string").to_owned())
        .collect()
}

fn blocked_order(state: &State) -> Vec<String> {
    state
        .blocked_order
        .iter()
        .map(|agent| agent.to_string())
        .collect()
}

/// What one pass does to each kind of agent: a queue that has drained is
/// removed even with its circuit still open (MapBlocksProcess 1017-1018,
/// removed at 1030-1031), a circuit that has gone away takes its queue with
/// it as `ClientLoggedOut` (330-340) takes `m_mapBlockRequests`, and one that
/// is still working keeps its place and its next request (1010-1033).
#[test]
fn a_pass_takes_one_request_per_agent_and_prunes_the_drained() {
    let mut state = empty();
    let first = Uuid::from_u128(1);
    let second = Uuid::from_u128(2);
    let now = Instant::now();
    // Two live circuits, so the pass has something it can answer for. Both
    // receivers are held to the end of the test: the drained removal below
    // must happen with the circuit still open, and the closed one below is
    // the third case.
    let (first_tx, _first_rx) = mpsc::channel(1);
    let (second_tx, _second_rx) = mpsc::channel(1);
    assert_eq!(
        admit(&mut state, first, request(1, 1, 0), now),
        Admitted::Queued
    );
    assert_eq!(
        admit(&mut state, first, request(2, 2, 0), now),
        Admitted::Queued
    );
    assert_eq!(
        admit(&mut state, second, request(3, 3, 0), now),
        Admitted::Queued
    );
    state.agents.get_mut(&first).expect("an agent").replies = Some(first_tx);
    state.agents.get_mut(&second).expect("an agent").replies = Some(second_tx);

    let pass = state.drain_pass();
    assert_eq!(
        pass,
        vec![(first, request(1, 1, 0)), (second, request(3, 3, 0)),],
        "one request per agent, in insertion order"
    );
    assert_eq!(queued(&state, first), 1);
    assert_eq!(queued(&state, second), 0, "one request each");

    // The second agent's queue has drained, so this pass removes it even with
    // its circuit still open: `MapBlocksProcess` adds an agent to `toRemove`
    // when its queue is empty (1017-1018) and removes it at 1030-1031, and
    // both receivers are held above. The first still holds a request and
    // stays.
    let pass = state.drain_pass();
    assert_eq!(pass, vec![(first, request(2, 2, 0))]);
    assert!(
        !state.agents.contains_key(&second),
        "a drained agent is removed with its circuit still open"
    );
    assert!(!state.order.contains(&second));
    assert!(
        state.agents.contains_key(&first),
        "one with a request and a live channel stays"
    );

    // A circuit that went away takes its queue with it, as `ClientLoggedOut`
    // (330-340) takes `m_mapBlockRequests`. The agent is removed on this pass
    // and its queued request is never answered, so it costs no grid range call
    // and no refused send: waiting for the queue to drain first would spend one
    // of each per request, up to the 150 the queue admits. The two passes above
    // left the first agent's queue empty, so one more request is admitted here
    // to make the queue what the bound allows it to be when the channel closes.
    assert_eq!(
        admit(&mut state, first, request(4, 4, 0), now),
        Admitted::Queued
    );
    let (closed_tx, closed_rx) = mpsc::channel(1);
    drop(closed_rx);
    state.agents.get_mut(&first).expect("an agent").replies = Some(closed_tx);
    assert_eq!(queued(&state, first), 1, "the queue is still full");
    let pass = state.drain_pass();
    assert!(
        pass.is_empty(),
        "a closed circuit is not answered for, got {pass:?}"
    );
    assert!(
        !state.agents.contains_key(&first),
        "a closed circuit with a full queue is removed in one pass"
    );
    assert!(!state.order.contains(&first));
}

// ---------------------------------------------------------------- replies ----

/// An empty range answers one `NonExistent` block only for a single-cell click
/// that asked for it (WorldMapModule.cs 1068-1081), and the reply carries the
/// low 16 bits of the flag.
#[tokio::test]
async fn an_empty_range_answers_non_existent_only_for_a_single_cell_click() {
    let source = Fake::with(Vec::new());
    let agent = Uuid::from_u128(7);
    let scope = Uuid::from_u128(9);

    let click = replies_for(
        source.as_ref() as &dyn MapBlockSource,
        scope,
        agent,
        &MapBlockRequestData {
            min_x: 3,
            max_x: 3,
            min_y: 4,
            max_y: 4,
            flags: 0x10002,
        },
    )
    .await;
    assert_eq!(click.len(), 1);
    assert_eq!(click[0].agent_data.agent_id, agent);
    assert_eq!(
        click[0].agent_data.flags, 2,
        "the reply carries the low 16 bits"
    );
    assert_eq!(click[0].data.len(), 1);
    assert_eq!(click[0].data[0].x, 3);
    assert_eq!(click[0].data[0].y, 4);
    assert_eq!(click[0].data[0].access, SIM_ACCESS_NON_EXISTENT);
    assert_eq!(click[0].data[0].map_image_id, Uuid::nil());
    assert!(click[0].size.is_empty());

    // The same empty range without the single-cell bit, or over several cells,
    // answers nothing at all.
    let drag = replies_for(
        source.as_ref() as &dyn MapBlockSource,
        scope,
        agent,
        &MapBlockRequestData {
            min_x: 3,
            max_x: 3,
            min_y: 4,
            max_y: 4,
            flags: 2,
        },
    )
    .await;
    assert!(drag.is_empty());
    let spread = replies_for(
        source.as_ref() as &dyn MapBlockSource,
        scope,
        agent,
        &MapBlockRequestData {
            min_x: 1,
            max_x: 5,
            min_y: 1,
            max_y: 5,
            flags: 0x10000,
        },
    )
    .await;
    assert!(spread.is_empty());

    // The rectangle reaches the grid service in metres (1059-1063).
    let last = *source
        .last
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(
        last,
        Some((scope, 256, 1280, 256, 1280)),
        "minX * RegionSize, maxX * RegionSize, minY * RegionSize, maxY * RegionSize"
    );
}

/// Ten regions make one reply and eleven make two, with the batch pause between
/// them (WorldMapModule.cs 1095-1099).
#[tokio::test]
async fn the_batch_bound_is_ten_regions_per_reply() {
    let rows: Vec<MapBlockRow> = (0..11)
        .map(|index| row(&format!("Region {index}"), index * 256, 0, 256, 256))
        .collect();
    let source = Fake::with(rows);
    let replies = replies_for(
        source.as_ref() as &dyn MapBlockSource,
        Uuid::nil(),
        Uuid::from_u128(1),
        &request(0, 0, 0),
    )
    .await;
    assert_eq!(replies.len(), 2, "ten in one, one in the next");
    assert_eq!(replies[0].data.len(), BLOCKS_PER_REPLY);
    assert_eq!(replies[1].data.len(), 1);
    assert_eq!(
        source.calls.load(Ordering::SeqCst),
        1,
        "one query, not one per block"
    );
    for message in &replies {
        assert!(message.size.is_empty(), "every size is within 256");
    }
}

/// One size above 256 turns the Size block on for the whole batch, including
/// the blocks before it (LLClientView.cs 2121-2141).
#[tokio::test]
async fn one_large_region_sizes_the_whole_batch() {
    let rows: Vec<MapBlockRow> = (0..3)
        .map(|index| {
            row(
                "R",
                index * 256,
                0,
                if index == 2 { 1024 } else { 256 },
                256,
            )
        })
        .collect();
    let source = Fake::with(rows);
    let replies = replies_for(
        source.as_ref() as &dyn MapBlockSource,
        Uuid::nil(),
        Uuid::from_u128(1),
        &request(0, 0, 0),
    )
    .await;
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0].data.len(), 3);
    let sizes: Vec<(u16, u16)> = replies[0]
        .size
        .iter()
        .map(|extent| (extent.size_x, extent.size_y))
        .collect();
    assert_eq!(
        sizes,
        vec![(256, 256), (256, 256), (1024, 256)],
        "every block's pair, in block order"
    );
}

/// A worker answers the agents it was given, and drops one whose circuit has
/// stopped reading rather than blocking on it (D6: one task for the region).
#[tokio::test]
async fn the_worker_answers_and_prunes_a_closed_circuit() {
    let source = Fake::with(vec![row("Home", 4096, 8192, 256, 256)]);
    let world = WorldMap::start(
        Arc::clone(&source) as Arc<dyn MapBlockSource>,
        Arc::new(FakeNames::default()) as Arc<dyn MapNameSource>,
        Uuid::nil(),
        "Region".to_owned(),
    );
    let agent = Uuid::from_u128(4);
    let mut handle = CircuitWorldMap::new(world.clone(), agent);
    assert_eq!(
        handle.request(request(16, 32, 0)),
        MapBlockRequested::Queued
    );
    let received = until_answered(&mut handle).await;
    assert_eq!(received.len(), 1, "one reply batch arrived");
    assert_eq!(received[0].agent, agent);
    assert_eq!(received[0].messages.len(), 1);
    assert_eq!(source.calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        received[0].messages[0].data[0].x, 16,
        "the row's cell, not the request's"
    );

    // The circuit is gone, so its channel is closed, and `ClientLoggedOut`
    // (330-340) takes the queue with it: the request queued below is never
    // answered and costs no second grid range call (1010-1033).
    drop(handle);
    assert_eq!(
        world.request(agent, request(16, 32, 0)),
        MapBlockRequested::Queued
    );
    for _ in 0..200 {
        if !lock(&world.inner.state).agents.contains_key(&agent) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(
        !lock(&world.inner.state).agents.contains_key(&agent),
        "an agent whose circuit went away is pruned"
    );
    assert_eq!(
        source.calls.load(Ordering::SeqCst),
        1,
        "a closed circuit costs no further grid range call"
    );
}

/// A circuit that stops reading is a bound this crate put on the reply channel,
/// not one the pin has: `MapBlocksProcess` hands each batch of ten to
/// `SendMapBlock` as it finishes it, so nothing waits per region. A batch the
/// channel refuses therefore reports, and this reads the readout back rather
/// than trusting the call site.
#[tokio::test]
async fn a_refused_reply_batch_reports_the_bound() {
    let source = Fake::with(vec![row("Home", 4096, 8192, 256, 256)]);
    let world = WorldMap::start(
        Arc::clone(&source) as Arc<dyn MapBlockSource>,
        Arc::new(FakeNames::default()) as Arc<dyn MapNameSource>,
        Uuid::nil(),
        "Region".to_owned(),
    );
    let agent = Uuid::from_u128(5);
    // Held for the whole test, so the channel never closes and the agent stays
    // enrolled while its replies pile up unread.
    let handle = CircuitWorldMap::new(world.clone(), agent);
    let before = map_block_reply_drops();
    for index in 0..=REPLY_DEPTH {
        assert_eq!(
            world.request(agent, request(index as u16, index as u16, 0)),
            MapBlockRequested::Queued,
            "request {index}"
        );
    }
    // One request per agent per pass and the batch pause between passes, so the
    // seventeenth send lands about REPLY_DEPTH * BATCH_PAUSE after the first.
    for _ in 0..600 {
        if map_block_reply_drops() > before {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(
        map_block_reply_drops() > before,
        "the {}-th batch was refused with no readout",
        REPLY_DEPTH + 1
    );
    drop(handle);
}

/// A map that is never installed must not keep its worker alive: the worker
/// holds its own reference to the shared state, so dropping the map does not
/// end it, and only [`WorldMap::stop`] does. This is the half
/// `CircuitServer::install_world_map` relies on when it discards a second
/// map, and the leak the first-pass review found in `enable_world_map`,
/// which starts a worker on every call.
#[tokio::test]
async fn stop_ends_the_idle_worker() {
    let source = Fake::with(vec![row("Home", 0, 0, 256, 256)]);
    let world = WorldMap::start(
        Arc::clone(&source) as Arc<dyn MapBlockSource>,
        Arc::new(FakeNames::default()) as Arc<dyn MapNameSource>,
        Uuid::nil(),
        "Region".to_owned(),
    );
    let probe = Arc::clone(&world.inner);
    assert_eq!(
        Arc::strong_count(&probe),
        4,
        "the map, its two workers and the probe each hold the state"
    );
    // Let the workers reach their idle waits before the stop, the way
    // `StopThreads` (WorldMapModule.cs 362-367) finds a parked `WaitOne` and
    // wakes it. A stop that arrives before the first poll is answered by the
    // loop-top check alone and would not prove the wait ends on the stop.
    tokio::time::sleep(Duration::from_millis(100)).await;
    world.stop();
    assert!(
        wait_for_refs(&probe, 2).await,
        "a worker outlived the stop and holds the shared state"
    );
}

/// `install_world_map` keeps the first map and ends the second's worker: the
/// discarded map's task holds a reference to its own state, and without the
/// stop it would run for the life of the process. The installed map's worker
/// is untouched.
#[tokio::test]
async fn a_discarded_install_stops_its_worker_and_keeps_the_installed_one() {
    let server = CircuitServer::bind().await.unwrap();
    let first = WorldMap::start(
        Fake::with(vec![row("Home", 0, 0, 256, 256)]) as Arc<dyn MapBlockSource>,
        Arc::new(FakeNames::default()) as Arc<dyn MapNameSource>,
        Uuid::nil(),
        "Region".to_owned(),
    );
    let probe_first = Arc::clone(&first.inner);
    server.install_world_map(first.clone());
    let second = WorldMap::start(
        Fake::with(vec![row("Far", 1024, 0, 256, 256)]) as Arc<dyn MapBlockSource>,
        Arc::new(FakeNames::default()) as Arc<dyn MapNameSource>,
        Uuid::nil(),
        "Region".to_owned(),
    );
    let probe_second = Arc::clone(&second.inner);
    assert_eq!(
        Arc::strong_count(&probe_second),
        4,
        "the map, its two workers and the probe, before the install"
    );
    server.install_world_map(second);
    assert!(
        wait_for_refs(&probe_second, 1).await,
        "a discarded map's worker was orphaned"
    );
    assert_eq!(
        Arc::strong_count(&probe_first),
        5,
        "the installed map lost its workers: map, slot, two workers and probe"
    );
}

/// The circuit's teardown ends the installed map's workers, the way the pin's
/// `WorldMapModule.RemoveRegion` ends `MapBlocksProcess` with the scene
/// (`WorldMapModule.cs` 187-197, 250-252, 362-367): dropping the map alone
/// does not, because both workers hold the shared state the stop sender lives
/// in. Without the stop in `CircuitInner::drop`, every restart would leave them
/// and their grid clients running for the life of the process (Q819).
#[tokio::test]
async fn dropping_the_server_stops_the_installed_workers() {
    let server = CircuitServer::bind().await.unwrap();
    let world = WorldMap::start(
        Fake::with(vec![row("Home", 0, 0, 256, 256)]) as Arc<dyn MapBlockSource>,
        Arc::new(FakeNames::default()) as Arc<dyn MapNameSource>,
        Uuid::nil(),
        "Region".to_owned(),
    );
    let probe = Arc::clone(&world.inner);
    server.install_world_map(world);
    assert_eq!(
        Arc::strong_count(&probe),
        4,
        "the slot's map, its two workers and the probe each hold the state"
    );
    // Let the workers reach their idle waits before the drop, the way
    // `StopThreads` (WorldMapModule.cs 362-367) finds a parked `WaitOne` and
    // wakes it: a stop that arrives before the first poll is answered by the
    // loop-top check alone and would not prove the wait ends on the stop.
    tokio::time::sleep(Duration::from_millis(100)).await;
    drop(server);
    assert!(
        wait_for_refs(&probe, 1).await,
        "the circuit's teardown left a map worker running"
    );
}

/// A clone of the installed map shares its workers. Installing a clone
/// over the slot discards the clone and must not end the workers the slot is
/// serving: the discard ends a discarded map's workers, not the shared ones.
#[tokio::test]
async fn installing_a_clone_does_not_stop_the_installed_worker() {
    let server = CircuitServer::bind().await.unwrap();
    let source = Fake::with(vec![row("Home", 4096, 8192, 256, 256)]);
    let first = WorldMap::start(
        Arc::clone(&source) as Arc<dyn MapBlockSource>,
        Arc::new(FakeNames::default()) as Arc<dyn MapNameSource>,
        Uuid::nil(),
        "Region".to_owned(),
    );
    let probe = Arc::clone(&first.inner);
    server.install_world_map(first.clone());
    server.install_world_map(first.clone());
    // A wrongly stopped worker ends within milliseconds of its stop; the
    // bound is long enough for a loaded host and far under the 4900 ms idle
    // wait a worker that never ends would fall back to.
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(
        Arc::strong_count(&probe),
        5,
        "installing a clone stopped a worker the slot serves"
    );
    let agent = Uuid::from_u128(11);
    let mut handle = CircuitWorldMap::new(first, agent);
    assert_eq!(
        handle.request(request(16, 32, 0)),
        MapBlockRequested::Queued
    );
    let received = until_answered(&mut handle).await;
    assert_eq!(received.len(), 1, "the installed worker still answers");
}

/// After a second install is discarded, the installed map still answers on
/// the path the region wires: `install_world_map` over the server, the queue
/// on the installed map, and the worker's reply.
#[tokio::test]
async fn the_installed_map_still_answers_after_a_discarded_install() {
    let server = CircuitServer::bind().await.unwrap();
    let installed_source = Fake::with(vec![row("Home", 4096, 8192, 256, 256)]);
    let installed = WorldMap::start(
        Arc::clone(&installed_source) as Arc<dyn MapBlockSource>,
        Arc::new(FakeNames::default()) as Arc<dyn MapNameSource>,
        Uuid::nil(),
        "Region".to_owned(),
    );
    server.install_world_map(installed.clone());
    let discarded = WorldMap::start(
        Fake::with(vec![row("Far", 0, 0, 256, 256)]) as Arc<dyn MapBlockSource>,
        Arc::new(FakeNames::default()) as Arc<dyn MapNameSource>,
        Uuid::nil(),
        "Region".to_owned(),
    );
    server.install_world_map(discarded);
    let agent = Uuid::from_u128(12);
    let mut handle = CircuitWorldMap::new(installed, agent);
    assert_eq!(
        handle.request(request(16, 32, 0)),
        MapBlockRequested::Queued
    );
    let received = until_answered(&mut handle).await;
    assert_eq!(received.len(), 1, "the installed worker still answers");
    assert_eq!(
        installed_source.calls.load(Ordering::SeqCst),
        1,
        "the installed source answered the one request"
    );
}

/// The pass retires an agent whose queue has drained, and the next request
/// from the same agent must still be answered: the sender is re-attached on
/// every request, as the pin's `RequestMapBlocks` re-registers the agent with
/// its client (970-974). Three rounds, each waiting for the entry the last
/// answer drained to be retired, so every round after the first asks again on
/// a re-enrolled entry.
#[tokio::test]
async fn the_worker_answers_repeated_requests_from_one_agent() {
    let source = Fake::with(vec![row("Home", 4096, 8192, 256, 256)]);
    let world = WorldMap::start(
        Arc::clone(&source) as Arc<dyn MapBlockSource>,
        Arc::new(FakeNames::default()) as Arc<dyn MapNameSource>,
        Uuid::nil(),
        "Region".to_owned(),
    );
    let probe = Arc::clone(&world.inner);
    let agent = Uuid::from_u128(21);
    let mut handle = CircuitWorldMap::new(world, agent);
    for round in 0..3 {
        if round > 0 {
            assert!(
                retired(&probe, &agent).await,
                "round {round}: the retired entry never went"
            );
        }
        assert_eq!(
            handle.request(request((16 + round) as u16, 32, 0)),
            MapBlockRequested::Queued,
            "round {round}"
        );
        let received = until_answered(&mut handle).await;
        assert_eq!(received.len(), 1, "round {round}: the worker answered");
        assert_eq!(
            received[0].messages.len(),
            1,
            "round {round}: one reply batch"
        );
    }
    assert_eq!(
        source.calls.load(Ordering::SeqCst),
        3,
        "one grid range call per request"
    );
}

/// An idle pass between `CircuitWorldMap::new` and the first request retires
/// the attached entry — the pin retires a drained key the same way,
/// 1017-1018 — and the first request must still be answered. Without the
/// re-attach the worker fetches the rows and drops them, because the
/// re-enrolled entry has no channel.
#[tokio::test]
async fn the_first_request_is_answered_after_an_idle_pass_retires_the_entry() {
    let source = Fake::with(vec![row("Home", 4096, 8192, 256, 256)]);
    let world = WorldMap::start(
        Arc::clone(&source) as Arc<dyn MapBlockSource>,
        Arc::new(FakeNames::default()) as Arc<dyn MapNameSource>,
        Uuid::nil(),
        "Region".to_owned(),
    );
    let probe = Arc::clone(&world.inner);
    let agent = Uuid::from_u128(22);
    let mut handle = CircuitWorldMap::new(world, agent);
    assert!(
        retired(&probe, &agent).await,
        "the idle pass never retired the attached entry"
    );
    assert_eq!(
        handle.request(request(16, 32, 0)),
        MapBlockRequested::Queued
    );
    let received = until_answered(&mut handle).await;
    assert_eq!(
        received.len(),
        1,
        "the first request is answered after the retirement"
    );
    assert_eq!(
        source.calls.load(Ordering::SeqCst),
        1,
        "one grid range call for the one request"
    );
}

/// The sender rides the request inside the one critical section: the pin
/// re-enrols the agent and queues its request under its single lock
/// (919-983), and a request that arrives after a pass retired the entry
/// (1017-1018) re-enrols with its client in the same step (970-981). The
/// passes below run directly, and nothing awaits, so the worker is never
/// polled and each retirement lands exactly where this test places it — the
/// interleaving the split acquisitions allowed cannot be reproduced any other
/// way on one thread, and the test that proves the shape is the one above,
/// whose request stops being answered when the registration is dropped.
#[tokio::test]
async fn the_sender_rides_the_request_into_a_retired_entry() {
    let source = Fake::with(vec![row("Home", 4096, 8192, 256, 256)]);
    let world = WorldMap::start(
        Arc::clone(&source) as Arc<dyn MapBlockSource>,
        Arc::new(FakeNames::default()) as Arc<dyn MapNameSource>,
        Uuid::nil(),
        "Region".to_owned(),
    );
    let agent = Uuid::from_u128(9);
    let (tx, _rx) = mpsc::channel(REPLY_DEPTH);
    assert_eq!(
        world.request_with_sender(agent, tx.clone(), request(16, 32, 0)),
        MapBlockRequested::Queued
    );
    {
        let mut state = lock(&world.inner.state);
        let first = state.drain_pass();
        assert_eq!(first.len(), 1, "the queued request runs on the first pass");
        let second = state.drain_pass();
        assert!(
            second.is_empty(),
            "the drained entry is retired, as the pin's toRemove retires it"
        );
    }
    assert_eq!(
        world.request_with_sender(agent, tx, request(16, 32, 0)),
        MapBlockRequested::Queued
    );
    let run = lock(&world.inner.state).drain_pass();
    assert_eq!(
        run.len(),
        1,
        "the re-enrolled entry carries its sender, so the next pass answers \
         the request instead of dropping it"
    );
}

/// Wait for the pass to retire an agent's entry. A retirement lands within
/// one pass of the queue draining — or, for an entry attached and never asked,
/// within the worker's first pass — and the bound covers the 4900 ms idle
/// wait a worker could be parked in.
async fn retired(probe: &Arc<Inner>, agent: &Uuid) -> bool {
    for _ in 0..400 {
        if !lock(&probe.state).agents.contains_key(agent) {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    !lock(&probe.state).agents.contains_key(agent)
}

/// Wait for the shared state's reference count to reach `wanted`, which the
/// worker's own task ending does. An idle worker is parked on the stop
/// channel, so this is milliseconds; the bound of 3 s is well under the
/// 4900 ms [`PASS_WAIT`] a worker that never saw the stop would fall back
/// to, so a test passing inside it proves the worker ended on the stop.
async fn wait_for_refs(probe: &Arc<Inner>, wanted: usize) -> bool {
    for _ in 0..300 {
        if Arc::strong_count(probe) == wanted {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    Arc::strong_count(probe) == wanted
}

/// The `region.map-block-replies` drop counter. Only this test raises it, so a
/// delta is sound (a process-global counter is only comparable where no other
/// test raises the same id).
fn map_block_reply_drops() -> u64 {
    let prefix = "ferroan_limit_hits_total{limit=\"region.map-block-replies\",action=\"drop\"} ";
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(prefix)?.parse().ok())
        .unwrap_or(0)
}

/// The refusals ferroan-diag has reported under one limit id. A test reads the
/// delta around the requests it drives, which is sound only where no other
/// test raises the same id concurrently.
fn limit_refusals(id: &str) -> u64 {
    let prefix = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"refuse\"}} ");
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
        .unwrap_or(0)
}

/// The worker's first pass, waited for. An idle worker waits [`PASS_WAIT`] on
/// its wake channel, so this cannot be a single yield.
async fn until_answered(handle: &mut CircuitWorldMap) -> Vec<Replies> {
    let mut received = Vec::new();
    for _ in 0..200 {
        while let Some(replies) = handle.next_set() {
            received.push(replies);
        }
        if !received.is_empty() {
            return received;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    received
}

fn block(value: &Value) -> (map_block_reply::Data, map_block_reply::Size) {
    let data = map_block_reply::Data {
        x: value["x"].as_u64().expect("x") as u16,
        y: value["y"].as_u64().expect("y") as u16,
        name: name_field(value["name"].as_str().expect("name"), NAME_FIELD),
        access: value["access"].as_u64().expect("access") as u8,
        region_flags: value["region_flags"].as_u64().expect("region flags") as u32,
        water_height: value["water_height"].as_u64().expect("water") as u8,
        agents: value["agents"].as_u64().expect("agents") as u8,
        map_image_id: Uuid::parse_str(value["map_image_id"].as_str().expect("an image id"))
            .expect("an image id"),
    };
    let size = map_block_reply::Size {
        size_x: value["size_x"].as_u64().expect("size_x") as u16,
        size_y: value["size_y"].as_u64().expect("size_y") as u16,
    };
    (data, size)
}

const AGENT: Uuid = Uuid::from_u128(0xcccc_cccc_cccc_cccc_cccc_cccc_cccc);

// ------------------------------------------------------------ name search ----

/// One recorded grid row, in the shape the worker takes it.
fn name_row(value: &Value) -> MapBlockRow {
    MapBlockRow {
        region_name: value["region_name"].as_str().expect("a name").to_owned(),
        loc_x: value["loc_x"].as_i64().expect("loc_x") as i32,
        loc_y: value["loc_y"].as_i64().expect("loc_y") as i32,
        size_x: value["size_x"].as_i64().expect("size_x") as i32,
        size_y: value["size_y"].as_i64().expect("size_y") as i32,
        access: value["access"].as_u64().expect("access") as u8,
        terrain_image: Uuid::parse_str(value["terrain_image"].as_str().expect("terrain"))
            .expect("a terrain id"),
        parcel_image: Uuid::parse_str(value["parcel_image"].as_str().expect("parcel"))
            .expect("a parcel id"),
    }
}

/// Every recorded search, answered from the rows the pin's grid double
/// returned. The Land datagrams are the ones `name_replies_for` framed, byte
/// for byte; the alerts are the datagrams the pin's two alert senders wrote on
/// the Task category; the call the source took is the one the recording says
/// the double took — the searched text itself, specials and all, and the 20
/// the module asks for (MapSearchModule.cs 122).
///
/// The three cases the handler answers with silence are asserted from the
/// recording rather than replayed, because each is a guard the Rust shape
/// models elsewhere or not at all: `no-grid` is a module the region never
/// installs (`request_map_name` answers nothing without one), `inactive` and
/// `throws` are the handler's own guards after and above the grid call
/// (`a_closed_circuit_gets_no_search_answer` is the worker's half of the
/// first, and the region's grid client answers `Err` where the double threw,
/// which `GridMapNames` turns into the empty answer the `null` case replays).
///
/// The short-name cases witness the UTF-16 unit count from both sides:
/// `short-astral` is one character and four bytes but two units, so it is
/// short where a byte count would search it, and `astral-two` is two
/// characters but four units, so it is long where a character count would not
/// search it.
///
/// The `#` arm of 104 is witnessed at its own boundary: `hash4-flags2` is
/// exactly four units ending in `#` and reaches the grid, which a `<= 4` or
/// `< 5` reading of the arm would answer short, and `hash5-flags2` is the same
/// name one unit longer.
#[tokio::test]
async fn every_recorded_search_is_answered_as_the_pin_answers() {
    use crate::entity_feed::{agent_alert, alert_message};

    let recorded = fixture("search.json");
    let scope = Uuid::parse_str(recorded["scope"].as_str().expect("a scope")).expect("a scope");
    let agent = Uuid::parse_str(recorded["agent"].as_str().expect("an agent")).expect("an agent");
    let land = recorded["land_category"].as_u64().expect("Land");
    let task = recorded["task_category"].as_u64().expect("Task");
    assert_eq!(scope.to_string(), "eeeeeeee-eeee-eeee-eeee-eeeeeeeeeeee");
    assert_eq!(agent.to_string(), "cccccccc-cccc-cccc-cccc-cccccccccccc");

    let cases: Vec<&Value> = recorded["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .collect();
    assert_eq!(cases.len(), 31, "the case count the recording holds");
    let mut replayed = 0;
    let mut silenced = 0;
    for entry in &cases {
        let id = entry["id"].as_str().expect("an id");
        let name = entry["name"].as_str().expect("a name");
        let flags = entry["flags"].as_u64().expect("flags") as u32;
        let grid = entry["grid"].as_str().expect("a grid mode");
        let active = entry["active"].as_bool().expect("active");
        let calls = entry["calls"].as_array().expect("calls");
        let datagrams: Vec<&Value> = entry["datagrams"]
            .as_array()
            .unwrap_or_else(|| panic!("{id} has no datagrams"))
            .iter()
            .collect();
        // The double records every member it was not asked for, so a handler
        // that reached one would fail here instead of hiding behind the
        // handler's own catch.
        assert!(
            entry["unexpected"]
                .as_array()
                .expect("unexpected")
                .is_empty(),
            "{id}: the handler reached a grid member the pin's handler never calls"
        );
        // The recording's two spellings of the searched name agree, as the
        // rows recording's two names do.
        assert_eq!(
            unhex(entry["name_hex"].as_str().expect("name hex")),
            name.as_bytes(),
            "{id}: the recording's two names disagree"
        );

        if !active {
            // The pin fetched the rows and then returned without sending
            // (124-125): the call is recorded and nothing is sent.
            assert!(
                datagrams.is_empty(),
                "{id}: an inactive client was answered"
            );
            assert_eq!(calls.len(), 1, "{id}: the call the pin made is recorded");
            silenced += 1;
            continue;
        }
        match grid {
            "throws" => {
                // The handler's catch (162) swallows it: nothing is sent, and
                // the double still took the call.
                assert!(datagrams.is_empty(), "{id}: a throw was answered");
                assert_eq!(
                    calls.len(),
                    1,
                    "{id}: the call is recorded before the throw"
                );
                silenced += 1;
            }
            "absent" => {
                // No grid service (98-99): the handler returns before
                // anything, with no call and nothing sent.
                assert!(
                    datagrams.is_empty(),
                    "{id}: an unattached module was answered"
                );
                assert!(calls.is_empty(), "{id}: the absent grid was called");
                silenced += 1;
            }
            "rows" | "null" => {
                let rows: Vec<MapBlockRow> = entry["rows"]
                    .as_array()
                    .unwrap_or_else(|| panic!("{id} has no rows"))
                    .iter()
                    .map(name_row)
                    .collect();
                let source = if grid == "rows" {
                    FakeNames::with(rows)
                } else {
                    // A Rust `Vec` cannot be the null the pin's list can, and
                    // both reach the same answer: the closing block and the
                    // alert (130, 158).
                    FakeNames::empty()
                };
                let request = MapNameRequestData {
                    name: name.to_owned(),
                    flags,
                };
                let replies = name_replies_for(&*source, scope, agent, &request).await;

                let sent_land: Vec<Vec<u8>> = datagrams
                    .iter()
                    .filter(|d| d["category"].as_u64().expect("category") == land)
                    .map(|d| unhex(d["hex"].as_str().expect("hex")))
                    .collect();
                let sent_task: Vec<Vec<u8>> = datagrams
                    .iter()
                    .filter(|d| d["category"].as_u64().expect("category") == task)
                    .map(|d| unhex(d["hex"].as_str().expect("hex")))
                    .collect();
                assert_eq!(
                    sent_land.len() + sent_task.len(),
                    datagrams.len(),
                    "{id}: a datagram on a category neither side names"
                );

                // The Land datagrams, in order, byte for byte — the reply the
                // worker framed against the one the pin's client sent.
                let made: Vec<Vec<u8>> = replies.messages.iter().map(datagram).collect();
                assert_eq!(
                    made.len(),
                    sent_land.len(),
                    "{id}: {} land datagrams, the pin sent {}",
                    made.len(),
                    sent_land.len()
                );
                for (index, (ours, theirs)) in made.iter().zip(&sent_land).enumerate() {
                    assert_eq!(ours.len(), theirs.len(), "{id} datagram {index} length");
                    assert_eq!(ours[0], 0x40, "{id} datagram {index} is not reliable");
                    assert_eq!(ours[5], 0, "{id} datagram {index} has an extra header");
                    assert_eq!(
                        &ours[6..],
                        &theirs[6..],
                        "{id} datagram {index} differs from the recording"
                    );
                }

                // The alerts, in order, as the bytes the pin's two alert
                // senders wrote: `SendAlertMessage` for the short name
                // (112) and `SendAgentAlertMessage(text, true)` for the empty
                // search (159).
                let expected: Vec<Vec<u8>> = replies
                    .alerts
                    .iter()
                    .map(|alert| match alert {
                        MapSearchAlert::ShortName => datagram(&alert_message(SHORT_NAME_ALERT)),
                        MapSearchAlert::NoMatches => {
                            datagram(&agent_alert(agent, NO_MATCHES_ALERT, true))
                        }
                    })
                    .collect();
                assert_eq!(
                    expected.len(),
                    sent_task.len(),
                    "{id}: {} alerts, the pin sent {}",
                    expected.len(),
                    sent_task.len()
                );
                for (index, (ours, theirs)) in expected.iter().zip(&sent_task).enumerate() {
                    assert_eq!(ours.len(), theirs.len(), "{id} alert {index} length");
                    assert_eq!(ours[0], 0x40, "{id} alert {index} is not reliable");
                    assert_eq!(
                        &ours[6..],
                        &theirs[6..],
                        "{id} alert {index} differs from the recording"
                    );
                }

                // The call, against the one the recording says the double
                // took: the scope, the searched text — specials and all, not
                // a normalized form — and the 20 the module asks for. A short
                // name never reaches the call, and the recording says so with
                // an empty list.
                if calls.is_empty() {
                    assert_eq!(
                        source.calls.load(Ordering::SeqCst),
                        0,
                        "{id}: a short name asked the grid"
                    );
                } else {
                    assert_eq!(
                        source.calls.load(Ordering::SeqCst),
                        1,
                        "{id}: the source was called {} times",
                        source.calls.load(Ordering::SeqCst)
                    );
                    assert_eq!(
                        calls.len(),
                        1,
                        "{id}: the grid was asked {} times",
                        calls.len()
                    );
                    let call = &calls[0];
                    assert_eq!(
                        call["scope"].as_str().expect("scope"),
                        scope.to_string(),
                        "{id}: the call's scope"
                    );
                    assert_eq!(
                        call["name"].as_str().expect("name"),
                        name,
                        "{id}: the call's name"
                    );
                    assert_eq!(
                        unhex(call["name_hex"].as_str().expect("name hex")),
                        name.as_bytes(),
                        "{id}: the call's two names disagree"
                    );
                    assert_eq!(
                        call["max"].as_u64().expect("max") as usize,
                        MAX_NAME_SEARCH,
                        "{id}: the maximum the module asks for"
                    );
                    let asked = source
                        .last
                        .lock()
                        .unwrap_or_else(|poison| poison.into_inner())
                        .clone()
                        .expect("a recorded search");
                    assert_eq!(
                        asked,
                        (scope, name.to_owned(), MAX_NAME_SEARCH),
                        "{id}: the search the source took"
                    );
                }
                replayed += 1;
            }
            other => panic!("{id}: a grid mode no arm reads, {other}"),
        }
    }
    assert_eq!(
        replayed, 28,
        "the cases a Rust source can answer: 31 minus the three silences"
    );
    assert_eq!(silenced, 3, "the cases the recording answers with silence");
}

/// The pin's decode of the packet's name field
/// (`HandleMapNameRequest`, LLClientView.cs 10700-10707), through
/// [`search_name`]: the last byte goes whatever it is — a NUL or not — and the
/// rest decodes as UTF-8 with replacement. The empty field's arm, the region's
/// own name, needs a scene the recording does not build; the worker test below
/// witnesses it against the region name the map holds.
#[test]
fn the_search_decode_is_the_pins_decode() {
    let recorded = fixture("search.json");
    let entries: Vec<&Value> = recorded["decode"]
        .as_array()
        .expect("decode cases")
        .iter()
        .collect();
    assert_eq!(entries.len(), 4, "the decode cases the recording holds");
    for entry in entries {
        let id = entry["id"].as_str().expect("an id");
        let field = unhex(entry["field_hex"].as_str().expect("field hex"));
        let captured = entry["captured_name"]
            .as_str()
            .unwrap_or_else(|| panic!("{id}: the pin captured no name for a non-empty field"));
        assert_eq!(
            search_name("A region name the case never reaches", &field),
            captured,
            "{id}: the decode differs"
        );
        assert_eq!(
            unhex(entry["captured_name_hex"].as_str().expect("captured hex")),
            captured.as_bytes(),
            "{id}: the recording's two names disagree"
        );
        assert_eq!(
            entry["captured_flags"].as_u64().expect("flags"),
            entry["flags"].as_u64().expect("flags"),
            "{id}: the flags the event carried"
        );
    }
}

/// The region's name queue holds [`MAX_MAP_NAME_QUEUE`] searches and refuses
/// the next with a readout. The pin has no queue — its handler runs on the
/// client's own thread and its grid call blocks that thread — so this bound is
/// Ferroan's, and the refusal is the one observable difference between the two
/// shapes: the pin would run the 65th search too, and slowly.
///
/// Nothing here awaits: the current-thread runtime never polls the name worker
/// this map starts, so the queue holds every search until the test reads it
/// back, and the bound is met deterministically rather than raced against a
/// pass.
#[tokio::test]
async fn the_name_queue_bound_reports_its_id() {
    let before = limit_refusals(UDP_MAP_NAME_QUEUE);
    let world = WorldMap::start(
        Fake::with(vec![]) as Arc<dyn MapBlockSource>,
        Arc::new(FakeNames::default()) as Arc<dyn MapNameSource>,
        Uuid::nil(),
        "Region".to_owned(),
    );
    let (sender, _receiver) = mpsc::channel::<Replies>(REPLY_DEPTH);
    let agent = Uuid::from_u128(13);
    for _ in 0..MAX_MAP_NAME_QUEUE {
        assert_eq!(
            world.request_name(agent, sender.clone(), b"Home", 2),
            MapNameRequested::Queued
        );
    }
    assert_eq!(
        world.request_name(agent, sender.clone(), b"Home", 2),
        MapNameRequested::QueueFull,
        "the 65th search is refused, not queued"
    );
    assert_eq!(
        limit_refusals(UDP_MAP_NAME_QUEUE) - before,
        1,
        "the refusal reports the queue bound at 64 seen as 65"
    );
    let queued = lock(&world.inner.state).names.len();
    assert_eq!(
        queued, MAX_MAP_NAME_QUEUE,
        "the refused search joined nothing"
    );
}

/// The name worker answers a queued search through the circuit's channel, and
/// the empty name field becomes the region's own name before the grid is
/// asked — `HandleMapNameRequest`'s substitution (LLClientView.cs 10704) read
/// at the queue's door, where the region's name lives.
#[tokio::test]
async fn the_name_worker_answers_a_search_and_substitutes_the_region_name() {
    let source = FakeNames::with(vec![row("Home", 4096, 8192, 256, 256)]);
    let world = WorldMap::start(
        Fake::with(vec![]) as Arc<dyn MapBlockSource>,
        Arc::clone(&source) as Arc<dyn MapNameSource>,
        Uuid::nil(),
        "Test Region".to_owned(),
    );
    let agent = Uuid::from_u128(14);
    let mut handle = CircuitWorldMap::new(world, agent);
    // The field a viewer writes: the terminator goes, the search is "Home".
    assert_eq!(handle.request_name(b"Home\0", 0), MapNameRequested::Queued);
    let received = until_answered(&mut handle).await;
    assert_eq!(received.len(), 1, "the worker answered the search");
    assert_eq!(received[0].alerts.len(), 0, "a match sends no alert");
    assert!(
        !received[0].messages.is_empty(),
        "the match and the closing block"
    );
    assert_eq!(received[0].agent, agent);
    let asked = source
        .last
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .clone()
        .expect("a recorded search");
    assert_eq!(
        asked,
        (Uuid::nil(), "Home".to_owned(), MAX_NAME_SEARCH),
        "the search the source took"
    );

    // An empty field is the region's name, as the pin's decode substitutes it
    // before the handler ever sees the search.
    assert_eq!(handle.request_name(b"", 2), MapNameRequested::Queued);
    let received = until_answered(&mut handle).await;
    assert_eq!(received.len(), 1, "the worker answered the substitution");
    let asked = source
        .last
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .clone()
        .expect("a recorded search");
    assert_eq!(
        asked,
        (Uuid::nil(), "Test Region".to_owned(), MAX_NAME_SEARCH),
        "the region name reached the grid in place of the empty field"
    );
}

/// A circuit that has gone answers nobody. The pin's `!remoteClient.IsActive`
/// return (124-125) comes after its grid call, so the pin pays for a call the
/// answer never reaches; the worker here checks the closed sender first and
/// the source is not asked — the one place the two shapes differ in what they
/// do rather than what they send, and the difference is a grid call saved.
/// Nothing is reported for the dropped search, as the pin's silent return
/// reports nothing.
#[tokio::test]
async fn a_closed_circuit_gets_no_search_answer() {
    let source = FakeNames::with(vec![row("Home", 4096, 8192, 256, 256)]);
    let world = WorldMap::start(
        Fake::with(vec![]) as Arc<dyn MapBlockSource>,
        Arc::clone(&source) as Arc<dyn MapNameSource>,
        Uuid::nil(),
        "Region".to_owned(),
    );
    let agent = Uuid::from_u128(15);
    let (sender, receiver) = mpsc::channel::<Replies>(REPLY_DEPTH);
    drop(receiver);
    assert_eq!(
        world.request_name(agent, sender, b"Home", 0),
        MapNameRequested::Queued
    );
    // The worker takes the job and skips it; the bound covers the idle wait a
    // worker that never saw the job would sit in.
    let probe = Arc::clone(&world.inner);
    let mut drained = false;
    for _ in 0..400 {
        if lock(&probe.state).names.is_empty() {
            drained = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(drained, "the worker never took the queued search");
    // The skip runs in the worker's next poll after the queue empties, so a
    // short bound here still lands well inside the idle wait.
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(
        source.calls.load(Ordering::SeqCst),
        0,
        "a closed circuit is not worth a grid call"
    );
}
