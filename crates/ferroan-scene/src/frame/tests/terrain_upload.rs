// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The terrain upload's estate case (Q738, P5.18g) over a hand-built scene:
//! the posts `TerrainFrame::upload_terrain`, `TerrainFrame::xfer_upload_packet`
//! and `TerrainFrame::terrain_decoded` push, applied the way the frame thread
//! applies every inbound, against a region's own heightmap and a viewer whose
//! feed is the one the scene sends to.
//!
//! **Where each expectation comes from.** The upload machine itself — packet
//! numbering, the two size refusals and their texts, the re-confirm of a packet
//! taken, the last-packet bit — is Q736's `crate::xfer_upload`, already
//! witnessed against the pin's own `EstateTerrainTests.cs` cases
//! (`AFileComesInItsPacketsOrder` 79-91, `AFileTooLargeForTheRegionIsRefused`
//! 111-126, `AFirstPacketTooShortIsRefused` 129-137) and replayed datagram for
//! datagram by `crates/ferroan-scene/tests/xfer_upload_fixture.rs`. Nothing
//! here re-decides it, and no test below decodes an input to learn what it
//! should become. What is added is the handler's own chain, which none of the
//! three can see: that the ask carries the five fields `SendXferRequest`
//! (6047-6057) writes over `RequestStartXfer`'s arguments (78-82); that the
//! region holds one place and tells a second viewer to wait its turn
//! (1851-1854); that a place whose viewer left or went quiet for two minutes is
//! freed when the next upload asks (1831-1836, 1793); that an abort ends the
//! upload only on its own id (1725); that a refusal sends the hand-built abort,
//! frees the place and alerts the reason (144-145, 1815-1824); that a completed
//! file is handed off whole under the viewer's own name with the place already
//! free (125-134, 1737-1739, 1750-1751); and that the merged ground is the ground
//! the pin's module recorded, reaching every open viewer and the row store.
//!
//! The ground is measured against a recording, not against Ferroan. The body is
//! `fixtures/terrain-formats/body.raw`, the pin's own `LLRAW.SaveStream` over
//! the ladder map at Pin10, committed whole at the length and sha
//! `fixtures/terrain-formats/cases.txt`'s `body raw` line names; the region's
//! ground before the upload is the zeroed 256×256 channel that file's
//! `module channel after .raw load` line was measured over; and what the merge
//! must leave is that line's digest and its eleven recorded cells.
//! `terrain_formats.rs`'s own harness reads the same two lines for the same
//! body, so the two witnesses agree by construction and a body that stopped
//! matching would fail both.
//!
//! The scene is hand-built and the posts applied inline rather than pushed
//! through a live frame, as the terrain download's and bake's tests do:
//! `HandleUploadTerrain`, `XferReceive`, `AbortTerrainXferHandler` and
//! `HandleTerrainApplication` are one synchronous pass on the frame thread, so
//! the pass is what is under test, and a frame thread would add a wait and no
//! assertion. The decode worker between the hand-off and the merge is
//! `crates/ferroan-region/src/terrain_decode.rs` — `decode_from_stream` and a post
//! back — and the test plays its half, because a unit test of this crate has no
//! region to spawn one.

use super::*;

use std::sync::atomic::Ordering;

use ferroan_protocol::msgs;

const AGENT: Uuid = Uuid::from_u128(0x7338_0000_0000_0000_0000_0000_0000_0001);
const OTHER: Uuid = Uuid::from_u128(0x7338_0000_0000_0000_0000_0000_0000_0002);

/// The region's edge: the size every pin terrain recording in
/// `fixtures/terrain-formats` is cut at, and the size a hand-built scene's
/// geometry carries.
const REGION: i32 = 256;
const CELLS: usize = (REGION * REGION) as usize;
/// The viewer's own file name. Its last dot is what selects the loader row and
/// what the pin's closing alert reports (1753-1754).
const CLIENT_NAME: &str = "my terrain.raw";
/// The pin's six alerts, at 1853, 1728, 1742, 1785, 1759 and 1780. Spelled out
/// here rather than read from the module's constants: `scene_terrain_upload.rs`'s
/// own test pins those constants against these same texts, so a drift fails one
/// of the two and the reader of either sees which.
const ANOTHER_ALERT: &str = "Another Terrain Upload is in progress.  Please wait your turn!";
const ABORTED_ALERT: &str = "Terrain Upload aborted by the client";
const LOADING_ALERT: &str = "Terrain Upload Complete. Loading....";
const NO_MODULE_ALERT: &str =
    "Unable to apply terrain.  Cannot get an instance of the terrain module";
const IO_ALERT: &str = "There was an IO Exception loading your terrain.  Please check free space.";
const GENERAL_ALERT: &str =
    "There was a general error loading your terrain.  Please fix the terrain file and try again";
/// `MaxTerrainFileSize` (1799-1803) over this region: `max(13 * 65536, 16L <<
/// 20) + 65536`. Thirteen bytes a point does not reach the floor until a square
/// region is 1137 on a side, and `REGION` is 256, so this region's figure is the
/// floor plus the header. `scene_terrain_upload.rs`'s test holds the expression.
const DECLARED_MAX: i64 = 16_842_752;
/// 118's text, with the size the first packet declared and the region's figure.
const DECLARED_TOO_LARGE: &str =
    "The terrain file is too large for this region (16842753 bytes, 16842752 at most).";
/// 123's text, which names the region's figure and not the file's size.
const REAL_TOO_LARGE: &str =
    "The terrain file is too large for this region (16842752 bytes at most).";
/// One `SendXferPacket` body's worth of file. The viewer chooses its own
/// chunking and the circuit bounds one datagram; the scene layer takes whatever
/// the circuit let through, so the count here is the machine's and not a wire
/// claim. 832 packets for the pin's 851,968-byte body is inside the feed's
/// `crate::avatars::MAX_AVATAR_PACKETS` bound of 4096.
const CHUNK: usize = 1024;
/// The size the real-size refusal's packets are cut at. The region's figure has
/// a floor no region size lowers, so a file past it cannot be built small: four
/// 4 MiB packets and a 65,537-byte last one are 16,842,753 bytes, one past
/// [`DECLARED_MAX`].
const BIG_CHUNK: usize = 4 * 1024 * 1024;
/// The pin's channel digest line and cell line for a `.raw` load.
const RAW_CHANNEL_LINE: &str = "module channel after .raw load";
const RAW_CELLS_LINE: &str = "module cells after .raw load";

/// The region's terrain before the upload: a flat zeroed 256×256 channel, the
/// precondition `fixtures/terrain-formats/cases.txt`'s `module channel after
/// .raw load` line was measured over and the one `terrain_formats.rs`'s
/// `zero_scene` builds for the same comparison.
fn zero_terrain() -> Heightmap {
    Heightmap::from_cells(REGION, REGION, vec![0.0; CELLS])
}

/// The packets the feed holds, in queue order.
fn packets(feed: &ViewerFeed) -> Vec<AvatarPacket> {
    feed.take_avatar_packets(usize::MAX)
}

/// The alerts the feed holds, in queue order.
fn alerts(packets: &[AvatarPacket]) -> Vec<&str> {
    packets
        .iter()
        .filter_map(|packet| match packet {
            AvatarPacket::Alert(text) => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

/// The `RequestXfer` asks the feed holds, in queue order.
fn asks(packets: &[AvatarPacket]) -> Vec<&msgs::RequestXfer> {
    packets
        .iter()
        .filter_map(|packet| match packet {
            AvatarPacket::RequestXfer(ask) => Some(ask),
            _ => None,
        })
        .collect()
}

/// The `ConfirmXferPacket` acks the feed holds, in queue order.
fn confirms(packets: &[AvatarPacket]) -> Vec<&msgs::ConfirmXferPacket> {
    packets
        .iter()
        .filter_map(|packet| match packet {
            AvatarPacket::XferConfirm(confirm) => Some(confirm),
            _ => None,
        })
        .collect()
}

/// The `AbortXfer` packets the feed holds, in queue order.
fn aborts(packets: &[AvatarPacket]) -> Vec<&msgs::AbortXfer> {
    packets
        .iter()
        .filter_map(|packet| match packet {
            AvatarPacket::XferAbort(abort) => Some(abort),
            _ => None,
        })
        .collect()
}

/// The `ferroan_limit_hits_total` row `limit` carries in a `ferroan_diag`
/// snapshot, the read `stored_scene.rs`'s `refuse_count` makes: absent counts
/// zero, so every assertion below is a delta and not an absolute, and a bound
/// another test in the process hit cannot move it.
fn refuse_count(snapshot: &str, limit: &str) -> u64 {
    let prefix = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"refuse\"}} ");
    snapshot
        .lines()
        .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
        .unwrap_or(0)
}

/// The held place's `m_nextPacket` (53), the number of the packet expected next:
/// what an upload has taken, and what a packet that was dropped or refused did
/// not.
fn taken(scene: &Scene) -> u32 {
    scene
        .terrain_upload
        .as_ref()
        .expect("the place is held")
        .upload
        .next_packet()
}

/// Age the held place back by a minute and return the stamp as it now stands, so
/// that a refresh a packet caused moves it by the whole age and cannot hide
/// inside the millisecond several posts in one test share. The stamp is what
/// 1832's two-minute bound reads, so a test of it measures against a stamp it
/// moved itself rather than against a wall clock.
fn aged_back(scene: &mut Scene) -> i64 {
    scene.age_terrain_upload(60_000);
    scene.terrain_upload_stamp().expect("the place is held")
}

/// The pin's committed `.raw` body, `fixtures/terrain-formats/body.raw`:
/// `LLRAW.SaveStream` over the ladder map at Pin10. `cases.txt`'s
/// `body raw 851968 65f47aea…` line names its length and sha, and the length is
/// asserted where it is used so a fixture that stopped being the one the
/// recording measured fails there rather than in a digest comparison.
fn pin_raw_body() -> Vec<u8> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/terrain-formats/body.raw");
    std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// The whitespace-separated fields of the line of `fixtures/terrain-formats/cases.txt`
/// that starts with `prefix`, counted from the line's first field — the same
/// rule `terrain_formats.rs`'s harness reads its own lines by. Panics when no
/// line does or when the field is not there, so a renamed or dropped
/// measurement fails the test instead of quietly skipping it.
fn cases() -> String {
    std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/terrain-formats/cases.txt"),
    )
    .unwrap_or_else(|error| panic!("cases.txt: {error}"))
}

/// One recorded line, as its whitespace-separated fields.
fn recorded_line(cases: &str, prefix: &str) -> Vec<String> {
    cases
        .lines()
        .find(|line| line.starts_with(prefix))
        .unwrap_or_else(|| panic!("the recording has no line starting {prefix:?}"))
        .split_whitespace()
        .map(str::to_owned)
        .collect()
}

/// One field of one recorded line.
fn recorded(prefix: &str, field: usize) -> String {
    let fields = recorded_line(&cases(), prefix);
    fields
        .get(field)
        .unwrap_or_else(|| panic!("the line for {prefix:?} has no field {field}"))
        .clone()
}

/// The `(x,y)=value` entries of a recorded cells line: everything from the
/// first entry on, which is the rule `terrain_formats.rs`'s `cells_after` takes,
/// since the two recording families differ in where `cells` sits.
fn recorded_cells(prefix: &str) -> Vec<String> {
    let fields = recorded_line(&cases(), prefix);
    let at = fields
        .iter()
        .position(|field| field.starts_with('('))
        .unwrap_or_else(|| panic!("the line for {prefix:?} has no cells"));
    fields[at..].to_vec()
}

/// `Oracle.ChannelDigest`: SHA-256 over every cell's little-endian float bits, y
/// outer and x inner — the order [`Heightmap::cells`] keeps and the rule
/// `terrain_formats.rs`'s harness digests by.
fn channel_digest(map: &Heightmap) -> String {
    use sha2::{Digest, Sha256};
    let mut bytes = Vec::with_capacity(map.cells().len() * 4);
    for value in map.cells() {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Compare a channel's cells with the `(x,y)=value` entries a recording line
/// wrote. The values are the oracle's shortest round-tripping spelling, so
/// parsing them back reproduces the pin's bits and the comparison is on values;
/// the digest beside it carries the bits, including the sign of a zero. The same
/// comparison `terrain_formats.rs`'s `assert_recorded_cells` makes.
fn assert_recorded_cells(map: &Heightmap, entries: &[String]) {
    assert!(!entries.is_empty(), "the recording named no cells");
    for entry in entries {
        let (point, value) = entry
            .split_once('=')
            .unwrap_or_else(|| panic!("cell {entry} has no '='"));
        let (x, y) = point
            .trim_start_matches('(')
            .trim_end_matches(')')
            .split_once(',')
            .unwrap_or_else(|| panic!("point {point} has no ','"));
        let x: i32 = x.parse().unwrap_or_else(|error| panic!("x {x}: {error}"));
        let y: i32 = y.parse().unwrap_or_else(|error| panic!("y {y}: {error}"));
        let expected: f32 = value
            .parse()
            .unwrap_or_else(|error| panic!("value {value}: {error}"));
        assert_eq!(
            map.cell_height(x, y),
            expected,
            "cell ({x},{y}) is not the {value} the pin answered"
        );
    }
}

/// The viewer's upload begun and driven to its last packet, the way the pin's
/// `AFileComesInItsPacketsOrder` (EstateTerrainTests.cs 79-91) does it: the
/// first packet carries the file's size in its four leading bytes and the first
/// chunk behind them, the rest carry the body, and the last one's number has
/// the high bit on (130). Returns the xfer id the ask carried, so a caller
/// drives any further packet against the id the region actually issued.
fn upload(
    body: &[u8],
    scene: &mut Scene,
    feed: &ViewerFeed,
    map: &mut Option<&mut Heightmap>,
) -> u64 {
    let id = asks(&packets(feed))
        .first()
        .copied()
        .expect("the upload's ask")
        .xfer_id
        .id;
    let mut first = i32::try_from(body.len())
        .expect("the pin's body fits an int")
        .to_le_bytes()
        .to_vec();
    first.extend_from_slice(&body[..CHUNK.min(body.len())]);
    apply_inbound(
        Inbound::XferUploadPacket {
            agent: AGENT,
            xfer_id: id,
            packet: 0,
            data: first,
        },
        scene,
        map.as_deref_mut(),
    );
    let mut number = 1_u32;
    let mut offset = CHUNK;
    while offset < body.len() {
        let end = (offset + CHUNK).min(body.len());
        let last = end == body.len();
        apply_inbound(
            Inbound::XferUploadPacket {
                agent: AGENT,
                xfer_id: id,
                packet: if last {
                    number | crate::xfer_upload::LAST_PACKET
                } else {
                    number
                },
                data: body[offset..end].to_vec(),
            },
            scene,
            map.as_deref_mut(),
        );
        number += 1;
        offset = end;
    }
    id
}

/// 1826-1856's path that begins an upload. The ask carries the five fields
/// `SendXferRequest` (6047-6057) writes over `RequestStartXfer`'s arguments
/// (78-82), the region holds one place for the viewer who asked, and the place
/// matches the id the ask carries so the first packet is matched against it. No
/// alert on this path: the handler returns nothing to its caller and the pin's
/// only send here is 1849's ask.
#[test]
fn the_upload_ask_opens_the_transfer_and_holds_the_regions_place() {
    let mut scene = bare_scene();
    let feed = open_stored_viewer(&mut scene, AGENT);
    // Whatever the attach itself queued is not this upload's.
    let _ = packets(&feed);

    apply_inbound(
        Inbound::UploadTerrain {
            agent: AGENT,
            client_filename: CLIENT_NAME.to_owned(),
        },
        &mut scene,
        None,
    );

    let seen = packets(&feed);
    assert_eq!(
        seen.len(),
        1,
        "the ask is the only thing the viewer is sent"
    );
    assert!(
        alerts(&seen).is_empty(),
        "the path that begins an upload raises no alert"
    );
    let ask = asks(&seen).first().copied().expect("the ask");
    assert_eq!(
        ask.xfer_id.id,
        crate::xfer_upload::FIRST_XFER_ID,
        "`Util.GetNextXferID` (`Util.cs` 159, 691-700) hands out 5000 first, \
         and the pin's `mXferID` is that value (80)"
    );
    assert_eq!(
        ask.xfer_id.filename, b"my terrain.raw\0",
        "1844's `clientFileName`, which `Utils.StringToBytes` (81) writes with \
         the counted length carrying its one terminator"
    );
    assert_eq!(ask.xfer_id.file_path, 0, "6053's argument");
    assert_eq!(ask.xfer_id.v_file_id, Uuid::nil(), "6052's `UUID.Zero`");
    assert_eq!(ask.xfer_id.v_file_type, 0, "6051's `0`");
    assert!(
        !ask.xfer_id.delete_on_completion && !ask.xfer_id.use_big_packets,
        "6047-6057 sets neither, and the pin leaves both at their defaults"
    );

    let place = scene
        .terrain_upload
        .as_ref()
        .expect("the region holds the place from 1844");
    assert_eq!(place.client, AGENT, "1844's `remote_client`");
    assert_eq!(
        place.upload.xfer_id(),
        ask.xfer_id.id,
        "the place is set before the ask goes out (1849), so the id it carries \
         is the id the first packet is matched against"
    );
    assert_eq!(
        place.upload.max_size(),
        DECLARED_MAX,
        "1844's third argument is `MaxTerrainFileSize()` (1799-1803) over this \
         region's own size"
    );
}

/// 1851-1854: the region takes one upload at a time. A second viewer asking
/// while the place is held is told to wait its turn and gets no ask, and the
/// place is untouched — still the first viewer's, still the same id, so the
/// first upload carries on. The refusal is the asker's alone: 1853 alerts the
/// viewer that asked, and the viewer whose upload holds the place hears nothing.
#[test]
fn a_second_upload_while_one_holds_is_told_to_wait_its_turn() {
    let mut scene = bare_scene();
    let feed = open_stored_viewer(&mut scene, AGENT);
    let other = open_stored_viewer(&mut scene, OTHER);
    let _ = packets(&feed);
    let _ = packets(&other);

    apply_inbound(
        Inbound::UploadTerrain {
            agent: AGENT,
            client_filename: CLIENT_NAME.to_owned(),
        },
        &mut scene,
        None,
    );
    let id = asks(&packets(&feed))
        .first()
        .copied()
        .expect("the first ask")
        .xfer_id
        .id;

    apply_inbound(
        Inbound::UploadTerrain {
            agent: OTHER,
            client_filename: "other.raw".to_owned(),
        },
        &mut scene,
        None,
    );

    let seen = packets(&other);
    assert_eq!(
        seen.len(),
        1,
        "1853's alert is the only thing the second viewer is sent"
    );
    assert_eq!(
        alerts(&seen),
        [ANOTHER_ALERT],
        "the pin's own text, with the two spaces after the period"
    );
    assert!(
        asks(&seen).is_empty(),
        "a refused upload is not begun: no ask and no second place"
    );
    let place = scene
        .terrain_upload
        .as_ref()
        .expect("the first upload still holds the place");
    assert_eq!(place.client, AGENT, "the place is still the first viewer's");
    assert_eq!(
        place.upload.xfer_id(),
        id,
        "the refused ask took no id, so the first upload's id is unmoved"
    );
    assert!(
        packets(&feed).is_empty(),
        "the viewer whose upload holds the place is sent nothing"
    );
}

/// 1831-1836's first half: a place whose viewer has left no longer holds the
/// place, and the next upload asks for it. The pin's one test is
/// `!Client.IsActive`; `Scene::upload_is_stale` reads it as
/// `ViewerLink::circuit_open`, and closing the circuit is the half a test can
/// reach — a viewer that detaches leaves `Scene::viewers` altogether and the
/// predicate answers the same way. The stale place is dropped at 1835 *before*
/// the busy test at 1838, so the next viewer is not told to wait.
#[test]
fn a_place_whose_viewer_left_is_freed_for_the_next_upload() {
    let mut scene = bare_scene();
    let feed = open_stored_viewer(&mut scene, AGENT);
    let other = open_stored_viewer(&mut scene, OTHER);
    let _ = packets(&feed);
    let _ = packets(&other);

    apply_inbound(
        Inbound::UploadTerrain {
            agent: AGENT,
            client_filename: CLIENT_NAME.to_owned(),
        },
        &mut scene,
        None,
    );
    let gone = asks(&packets(&feed))
        .first()
        .copied()
        .expect("the first ask")
        .xfer_id
        .id;

    // The viewer's circuit closes: it has left the region.
    scene
        .viewers
        .get(&AGENT)
        .expect("the viewer is in the region")
        .link
        .circuit_open
        .store(false, Ordering::Release);

    apply_inbound(
        Inbound::UploadTerrain {
            agent: OTHER,
            client_filename: "other.raw".to_owned(),
        },
        &mut scene,
        None,
    );

    let seen = packets(&other);
    assert!(
        alerts(&seen).is_empty(),
        "the stale place went at 1835, so 1853's alert is not reached"
    );
    let ask = asks(&seen).first().copied().expect("the next ask");
    assert_ne!(
        ask.xfer_id.id, gone,
        "the region's counter moved on, so the new upload's id is a fresh one"
    );
    assert_eq!(
        scene
            .terrain_upload
            .as_ref()
            .expect("the place is held again")
            .client,
        OTHER,
        "the place belongs to the viewer who asked"
    );
    assert!(
        packets(&feed).is_empty(),
        "the viewer that left is sent nothing"
    );
}

/// 1831-1836's second half and 1793's bound: a place nothing has arrived from
/// for `TerrainUploadIdle` — two minutes — is given up when the next upload
/// asks, and one inside the bound is not. The bound is strict, the pin's
/// `DateTime.UtcNow - LastActivity > TerrainUploadIdle` (1832), so exactly two
/// minutes holds and one millisecond past it does not; both readings are the
/// production predicate fed an explicit `now`, because the frame's own clock
/// moves between two posts and a test that aged the place by exactly the bound
/// would be a race. The pin holds no timer, so the check runs only when the
/// next upload asks, and so does this.
#[test]
fn a_place_inside_the_two_minute_bound_holds_and_one_past_it_is_freed() {
    let mut scene = bare_scene();
    let feed = open_stored_viewer(&mut scene, AGENT);
    let other = open_stored_viewer(&mut scene, OTHER);
    let _ = packets(&feed);
    let _ = packets(&other);

    apply_inbound(
        Inbound::UploadTerrain {
            agent: AGENT,
            client_filename: CLIENT_NAME.to_owned(),
        },
        &mut scene,
        None,
    );
    let _ = packets(&feed);

    let idle = super::scene_terrain_upload::TERRAIN_UPLOAD_IDLE_MS;
    assert_eq!(idle, 2 * 60 * 1000, "1793's `TimeSpan.FromMinutes(2)`");
    let stamp = scene.terrain_upload_stamp().expect("the place is held");
    assert!(
        !scene
            .terrain_upload_stale_at(stamp + idle)
            .expect("the place is held"),
        "exactly two minutes is inside the bound"
    );
    assert!(
        scene
            .terrain_upload_stale_at(stamp + idle + 1)
            .expect("the place is held"),
        "one millisecond past the bound the place is stale"
    );
    assert!(
        !scene
            .terrain_upload_stale_at(stamp)
            .expect("the place is held"),
        "a place just touched is not stale"
    );

    // Age the place past the bound and let the next upload ask.
    scene.age_terrain_upload(idle + 1000);
    apply_inbound(
        Inbound::UploadTerrain {
            agent: OTHER,
            client_filename: "other.raw".to_owned(),
        },
        &mut scene,
        None,
    );
    let seen = packets(&other);
    assert!(
        alerts(&seen).is_empty(),
        "the stale place went at 1835, so 1853's alert is not reached"
    );
    assert_eq!(asks(&seen).len(), 1, "the next viewer's upload begins");
    assert_eq!(
        scene
            .terrain_upload
            .as_ref()
            .expect("the place is held again")
            .client,
        OTHER
    );

    // And the half of 1832 the bound shares: the place the viewer who asked
    // about is not, so the region is busy with a fresh upload and 1853 answers.
    apply_inbound(
        Inbound::UploadTerrain {
            agent: AGENT,
            client_filename: CLIENT_NAME.to_owned(),
        },
        &mut scene,
        None,
    );
    assert_eq!(
        alerts(&packets(&feed)),
        [ANOTHER_ALERT],
        "AGENT's own upload holds the place"
    );
}

/// 1721-1731: the viewer ended a transfer. The place goes only when the id is
/// the upload's (1725), the place is dropped (1727) and the viewer is told
/// (1728) — and a packet for another transfer, or for one already finished,
/// leaves it alone and tells nobody. `HandleAbortXfer`
/// (`LLClientView.cs` 10366-10370) is the route, and the download machine's own
/// abort runs beside it on the same post (`inbound.rs` 1514-1526).
#[test]
fn an_abort_ends_the_upload_only_on_its_own_id() {
    let mut scene = bare_scene();
    let feed = open_stored_viewer(&mut scene, AGENT);
    let _ = packets(&feed);

    apply_inbound(
        Inbound::UploadTerrain {
            agent: AGENT,
            client_filename: CLIENT_NAME.to_owned(),
        },
        &mut scene,
        None,
    );
    let id = asks(&packets(&feed))
        .first()
        .copied()
        .expect("the ask")
        .xfer_id
        .id;

    // Another transfer's id: 1725's test fails, so nothing happens at all.
    apply_inbound(
        Inbound::XferAbort {
            agent: AGENT,
            xfer_id: id + 1,
        },
        &mut scene,
        None,
    );
    assert!(
        packets(&feed).is_empty(),
        "an abort for another id sends nothing and leaves the place (1725)"
    );
    assert_eq!(
        scene
            .terrain_upload
            .as_ref()
            .expect("the place is still held")
            .upload
            .xfer_id(),
        id
    );

    // The upload's own id: the place goes and the viewer is told.
    apply_inbound(
        Inbound::XferAbort {
            agent: AGENT,
            xfer_id: id,
        },
        &mut scene,
        None,
    );
    let seen = packets(&feed);
    assert_eq!(
        alerts(&seen),
        [ABORTED_ALERT],
        "1728's text, and no packet: the pin's handler sends the alert alone"
    );
    assert!(
        asks(&seen).is_empty() && confirms(&seen).is_empty() && aborts(&seen).is_empty(),
        "the viewer sent the abort, so nothing comes back but the alert"
    );
    assert!(
        scene.terrain_upload.is_none(),
        "1727's `DropTerrainUploader`"
    );

    // A second abort on the same id, now that the upload is over: 1725's null
    // test, and the place is not there to end.
    apply_inbound(
        Inbound::XferAbort {
            agent: AGENT,
            xfer_id: id,
        },
        &mut scene,
        None,
    );
    assert!(
        packets(&feed).is_empty(),
        "an abort after the upload ended tells nobody"
    );
}

/// 1846 subscribes `AbortTerrainXferHandler` on the client that asked, and
/// `DropTerrainUploader` takes that subscription off again at 1809, so an
/// `AbortXfer` any other viewer sends fires no handler and leaves the owner's
/// upload alone whatever id it carries — the pin's absent subscription on that
/// client doing the work, and not a test in the handler. The download beside it
/// is the pin's other case: `XferModule.NewClient` 201-203 subscribes
/// `AbortXfer` on every client, so the download answers any client's id
/// (`XferModule.cs` 306) and `docs/found/Q735.md` 11 registers that; this is the
/// upload's half only, and changing the download's would diverge from both. The
/// mutant this kills frees the owner's place and sends them 1728's alert for a
/// packet they never sent, which no other test in this file can see because
/// every abort it posts is the owner's.
#[test]
fn a_strangers_abort_for_the_regions_upload_id_leaves_the_place_alone() {
    let mut scene = bare_scene();
    let feed = open_stored_viewer(&mut scene, AGENT);
    let stranger = open_stored_viewer(&mut scene, OTHER);
    let _ = packets(&feed);
    let _ = packets(&stranger);

    apply_inbound(
        Inbound::UploadTerrain {
            agent: AGENT,
            client_filename: CLIENT_NAME.to_owned(),
        },
        &mut scene,
        None,
    );
    let id = asks(&packets(&feed))
        .first()
        .copied()
        .expect("the upload's ask")
        .xfer_id
        .id;

    // The owner has taken no packet, and the place is aged back so that a stamp
    // the stranger's abort moved would move by the whole age and not by the
    // millisecond two posts in one test share.
    let before = aged_back(&mut scene);
    assert_eq!(taken(&scene), 0, "the owner has taken no packet");

    // The upload's own id, sent by somebody else. 1846's absent subscription on
    // that client is what answers it, so 1725's id test and 1727's drop both
    // stay unrun.
    apply_inbound(
        Inbound::XferAbort {
            agent: OTHER,
            xfer_id: id,
        },
        &mut scene,
        None,
    );

    assert!(
        packets(&stranger).is_empty(),
        "1846's subscription is on the owner, so the stranger is told nothing"
    );
    assert!(
        packets(&feed).is_empty(),
        "and the owner is told nothing either: the packet fired no handler at all"
    );
    assert_eq!(
        scene.terrain_upload_stamp().expect("the place is held"),
        before,
        "the place is untouched, so its stamp is as it was"
    );
    assert_eq!(
        scene
            .terrain_upload
            .as_ref()
            .expect("the place is still held")
            .upload
            .xfer_id(),
        id,
        "and the place still holds the owner's upload on its own id"
    );

    // The owner's own abort on that same id then ends it, on 1727's drop and
    // 1728's alert — so the stranger's packet cost the upload nothing.
    apply_inbound(
        Inbound::XferAbort {
            agent: AGENT,
            xfer_id: id,
        },
        &mut scene,
        None,
    );
    let seen = packets(&feed);
    assert_eq!(
        alerts(&seen),
        [ABORTED_ALERT],
        "1728's text, and none of it earned by the stranger"
    );
    assert!(
        asks(&seen).is_empty() && confirms(&seen).is_empty() && aborts(&seen).is_empty(),
        "no packet besides the alert"
    );
    assert!(
        scene.terrain_upload.is_none(),
        "1727's `DropTerrainUploader`, now and only now"
    );
    assert!(
        packets(&stranger).is_empty(),
        "and the stranger is told nothing at the end either"
    );
}

/// 1815-1824 through 115-123: the machine refused the upload by its declared
/// size. The hand-built abort goes out first (144), then the place is freed
/// (1819-1820), the warning is logged (1822) and the reason is the alert
/// (1823). The refusal lands before a single body byte is written, so the whole
/// case is six bytes of packet and the ground cannot have moved.
#[test]
fn a_file_too_large_by_its_declared_size_is_refused_with_the_pins_text() {
    let mut scene = bare_scene();
    let feed = open_stored_viewer(&mut scene, AGENT);
    let mut map = zero_terrain();
    let _ = packets(&feed);

    apply_inbound(
        Inbound::UploadTerrain {
            agent: AGENT,
            client_filename: CLIENT_NAME.to_owned(),
        },
        &mut scene,
        None,
    );
    let id = asks(&packets(&feed))
        .first()
        .copied()
        .expect("the ask")
        .xfer_id
        .id;
    let _ = packets(&feed);

    // One byte past the region's figure, declared in the first packet's four
    // size bytes (114-118).
    let mut data = (DECLARED_MAX + 1).to_le_bytes().to_vec();
    data.extend_from_slice(&[1, 2]);
    apply_inbound(
        Inbound::XferUploadPacket {
            agent: AGENT,
            xfer_id: id,
            packet: 0,
            data,
        },
        &mut scene,
        Some(&mut map),
    );

    let seen = packets(&feed);
    assert_eq!(
        aborts(&seen).len(),
        1,
        "144's `SendAbortXferPacket`, the hand-built 22 bytes"
    );
    assert_eq!(
        aborts(&seen)[0].xfer_id.id,
        id,
        "the abort names the upload it ended"
    );
    assert_eq!(
        aborts(&seen)[0].xfer_id.result,
        0,
        "3056's reason 0, which the pin's own `TODO` leaves"
    );
    assert_eq!(
        alerts(&seen),
        [DECLARED_TOO_LARGE],
        "118's text with the declared size and the region's figure in it, sent \
         as the alert at 1823"
    );
    assert!(
        confirms(&seen).is_empty(),
        "a refused packet is not confirmed: 129 sits inside the taken arm"
    );
    assert!(
        scene.terrain_upload.is_none(),
        "1819-1820 freed the place, so the next upload begins"
    );
    assert!(
        map.cells().iter().all(|&cell| cell == 0.0),
        "the refused packet wrote nothing"
    );
}

/// 122-123's half of the same refusal: the declared size is inside the region's
/// figure and the file grows past it. The figure cannot be lowered —
/// `MaxTerrainFileSize`'s floor is `16L << 20` (1802) and thirteen bytes a point
/// does not reach it until a square region is 1137 on a side — so this case
/// carries the figure's own weight in five packets and asserts the text at 123,
/// which names the region's figure and not the file's size, that the packets
/// inside the bound were confirmed and the one past it was not, and that the
/// refused file wrote no ground.
#[test]
fn a_file_too_large_by_its_real_size_is_refused_with_the_pins_text() {
    let mut scene = bare_scene();
    let feed = open_stored_viewer(&mut scene, AGENT);
    let mut map = zero_terrain();
    let _ = packets(&feed);

    apply_inbound(
        Inbound::UploadTerrain {
            agent: AGENT,
            client_filename: CLIENT_NAME.to_owned(),
        },
        &mut scene,
        None,
    );
    let id = asks(&packets(&feed))
        .first()
        .copied()
        .expect("the ask")
        .xfer_id
        .id;
    let _ = packets(&feed);

    // The declared size is exactly the figure, so 117 passes and the refusal
    // can only come from 122's running total.
    let mut declared = (DECLARED_MAX as i32).to_le_bytes().to_vec();
    declared.resize(4 + BIG_CHUNK, 0);
    apply_inbound(
        Inbound::XferUploadPacket {
            agent: AGENT,
            xfer_id: id,
            packet: 0,
            data: declared,
        },
        &mut scene,
        Some(&mut map),
    );
    for number in 1..4 {
        apply_inbound(
            Inbound::XferUploadPacket {
                agent: AGENT,
                xfer_id: id,
                packet: number,
                data: vec![0_u8; BIG_CHUNK],
            },
            &mut scene,
            Some(&mut map),
        );
    }
    // One byte past the figure: 4 × 4,194,304 + 65,537 = 16,842,753. The last
    // packet carries the high bit, so the refusal is not reached before the
    // viewer has sent what it believes is the whole file.
    apply_inbound(
        Inbound::XferUploadPacket {
            agent: AGENT,
            xfer_id: id,
            packet: 4 | crate::xfer_upload::LAST_PACKET,
            data: vec![0_u8; 65_537],
        },
        &mut scene,
        Some(&mut map),
    );

    let seen = packets(&feed);
    assert_eq!(
        alerts(&seen),
        [REAL_TOO_LARGE],
        "123's text, which names the region's figure and not the file's size"
    );
    assert_eq!(aborts(&seen).len(), 1, "144's abort");
    assert_eq!(
        confirms(&seen).len(),
        4,
        "the four packets inside the bound were confirmed (129) and the fifth \
         was not"
    );
    assert_eq!(
        confirms(&seen)
            .last()
            .expect("the last confirm")
            .xfer_id
            .packet,
        3,
        "the confirms stop at the last packet taken"
    );
    assert!(
        scene.terrain_upload.is_none(),
        "the refusal freed the place"
    );
    assert!(
        map.cells().iter().all(|&cell| cell == 0.0),
        "the refused file wrote no ground"
    );
}

/// 125-134, 147-156 and 1733-1787's whole chain over the pin's own committed
/// `.raw` body: every packet confirmed with the number the viewer sent, the
/// place freed before the load (1737-1739), the loading alert (1742), the whole
/// file handed to the decode worker under the viewer's own name (1750-1751), the
/// merged ground the pin's module recorded for a `.raw` load, the baked
/// baseline the load's `UpdateBakedMap` (`TerrainModule.cs` 463) moves and the
/// row write it queues, the closing alert naming the extension (1753-1754), the
/// changed ground on every open viewer's feed, and the tick's save flag raised
/// for the store worker.
#[test]
fn a_complete_upload_merges_the_pins_ground_and_answers_the_viewer() {
    let mut scene = bare_scene();
    let feed = open_stored_viewer(&mut scene, AGENT);
    let other = open_stored_viewer(&mut scene, OTHER);
    let mut map = zero_terrain();
    let _ = packets(&feed);
    let _ = packets(&other);
    let body = pin_raw_body();
    assert_eq!(
        body.len(),
        851_968,
        "the length `cases.txt`'s `body raw` line names for the pin's `.raw` \
         save of a 256×256 scene"
    );

    apply_inbound(
        Inbound::UploadTerrain {
            agent: AGENT,
            client_filename: CLIENT_NAME.to_owned(),
        },
        &mut scene,
        None,
    );
    let mut maybe_map = Some(&mut map);
    let id = upload(&body, &mut scene, &feed, &mut maybe_map);

    let seen = packets(&feed);
    let sent = 1 + body.len().saturating_sub(CHUNK).div_ceil(CHUNK);
    assert_eq!(
        confirms(&seen).len(),
        sent,
        "one confirm per packet taken, the last one with the high bit on"
    );
    assert_eq!(
        confirms(&seen)
            .last()
            .expect("the last confirm")
            .xfer_id
            .packet,
        (sent as u32 - 1) | crate::xfer_upload::LAST_PACKET,
        "129's confirm carries the number the viewer sent, high bit intact"
    );
    assert!(
        confirms(&seen)
            .iter()
            .all(|confirm| confirm.xfer_id.id == id),
        "every confirm names the upload's own id"
    );
    assert!(
        asks(&seen).is_empty() && aborts(&seen).is_empty(),
        "the upload's own packets are sent nothing but their confirms"
    );
    assert_eq!(
        alerts(&seen),
        [LOADING_ALERT],
        "1742's loading alert rides the completion and not the load, in the \
         pin's order: 1737-1739 frees the place, 1741 logs, 1742 alerts, 1744 \
         finds the module and only then does 1750-1751 load"
    );
    assert!(
        scene.terrain_upload.is_none(),
        "1737-1739 freed the place before the load, so a second upload may \
         begin while this one is being decoded"
    );

    // The hand-off (1750-1751): the whole file, under the viewer's own name.
    let mut inbox = scene
        ._terrain_decode_hold
        .take()
        .expect("the hand-built scene holds the decode queue");
    let job = inbox
        .try_recv()
        .expect("the completed file was handed over");
    assert_eq!(job.agent, AGENT, "1733's `remoteClient`");
    assert_eq!(job.name, CLIENT_NAME, "1733's `filename`");
    assert_eq!(
        job.bytes, body,
        "the load (1750-1751) is given the whole file"
    );

    // The worker's half: the load, then the post back.
    let decoded = crate::terrain_formats::decode_from_stream(&job.name, &job.bytes)
        .expect("the pin's own body loads through the pin's own row");
    apply_inbound(
        Inbound::TerrainDecoded {
            agent: job.agent,
            name: job.name,
            decoded: Ok(decoded),
        },
        &mut scene,
        Some(&mut map),
    );

    let seen = packets(&feed);
    assert_eq!(
        alerts(&seen),
        ["Your terrain was loaded as a .raw file. It may take a few moments to appear."],
        "1753-1754's closing alert, the extension the viewer's own name carries. \
         The loading alert went with the completion above, so this feed holds the \
         one the load answers with."
    );
    assert_eq!(
        channel_digest(&map),
        recorded(RAW_CHANNEL_LINE, 5),
        "the merged ground is the channel the pin's module recorded for a `.raw` \
         load at Pin10"
    );
    assert_recorded_cells(&map, &recorded_cells(RAW_CELLS_LINE));
    assert!(
        map.cells().iter().any(|&cell| cell != 0.0),
        "the merge wrote: the region's zeroed ground is gone"
    );
    assert!(
        map.any_patch_tainted(),
        "every changed cell tainted its 16 m patch, which is what the frame's \
         own terrain check walks to send the ground to every open viewer and \
         whose save flag its tick reads to store the row"
    );

    // 463's `UpdateBakedMap`: the estate-limit baseline follows the loaded
    // ground, and the row write rides the same bounded queue as the tick's.
    assert_eq!(scene.baked.as_ref().expect("the bake ran").width(), REGION);
    let mut hold = scene
        ._terrain_hold
        .take()
        .expect("the hand-built scene holds the store queue");
    assert!(
        matches!(hold.try_recv(), Ok(TerrainSaveJob::Baked(_))),
        "the baked row write the load queued"
    );

    // The frame's two existing passes then carry the ground: the check puts a
    // `LayerData` patch on every open viewer, and the tick hands the region's
    // ground to the store worker. This file sends no `LayerData` and writes no
    // row.
    scene.terrain_check(&mut map);
    let mine = feed.take_terrain_patches(usize::MAX);
    let theirs = other.take_terrain_patches(usize::MAX);
    assert!(
        !mine.is_empty(),
        "the uploading viewer's feed carries the changed ground"
    );
    assert_eq!(
        mine.len(),
        theirs.len(),
        "and so does every other open viewer's — the check walks the clients, \
         not the uploader (`TerrainModule.cs` 1157)"
    );
    assert!(
        mine.iter()
            .all(|layer| layer.kind == 0x4c && !layer.data.is_empty()),
        "each patch is a `Land` body for a region map (`LLClientView.cs` \
         1800-1801)"
    );
    scene.terrain_tick(&mut map);
    assert!(
        matches!(hold.try_recv(), Ok(TerrainSaveJob::Tick(_))),
        "the tick handed the region's ground to the store worker"
    );
    assert!(
        !map.terrain_tick_pending(),
        "and cleared the flag once the copy was queued (957)"
    );
}

/// 1746 and 1783-1786: a region with no terrain channel has no terrain module
/// to load into. The viewer is already told it is loading (1742) and then told
/// the module is missing, and the file is not decoded at all — the pin's `else`
/// sends the alert and loads nothing either.
#[test]
fn a_region_with_no_terrain_channel_answers_the_module_alert_and_decodes_nothing() {
    let mut scene = bare_scene();
    let feed = open_stored_viewer(&mut scene, AGENT);
    let _ = packets(&feed);

    apply_inbound(
        Inbound::UploadTerrain {
            agent: AGENT,
            client_filename: CLIENT_NAME.to_owned(),
        },
        &mut scene,
        None,
    );
    let id = asks(&packets(&feed))
        .first()
        .copied()
        .expect("the ask")
        .xfer_id
        .id;
    let _ = packets(&feed);

    // One packet, whole and small, with the last-packet bit on: the file
    // completes and the completion reaches 1746 with no channel to load into.
    let body = [7_u8; 16];
    let mut declared = i32::try_from(body.len())
        .expect("small")
        .to_le_bytes()
        .to_vec();
    declared.extend_from_slice(&body);
    apply_inbound(
        Inbound::XferUploadPacket {
            agent: AGENT,
            xfer_id: id,
            packet: crate::xfer_upload::LAST_PACKET,
            data: declared,
        },
        &mut scene,
        None,
    );

    let seen = packets(&feed);
    assert_eq!(
        alerts(&seen),
        [LOADING_ALERT, NO_MODULE_ALERT],
        "1742 then 1785's, in the pin's order"
    );
    assert_eq!(
        confirms(&seen).len(),
        1,
        "the packet itself was still confirmed (129) before the completion ran"
    );
    assert!(
        scene.terrain_upload.is_none(),
        "the place is freed at 1737-1739 before the module test"
    );
    // The held receiver is `Some` from the scene's construction and only a
    // test that means to drain takes it, so `is_some()` over it is true
    // whether or not the completion queued a job and witnesses nothing.
    // The queue itself is the witness: 1746's `else` returns before the
    // hand-off to the worker, so nothing is in it.
    let held = scene
        ._terrain_decode_hold
        .as_mut()
        .expect("the hand-built scene holds the decode queue");
    assert!(
        matches!(
            held.try_recv(),
            Err(tokio::sync::mpsc::error::TryRecvError::Empty)
        ),
        "1746's `else` returns before the hand-off, so the file was \
         never handed to the decode queue and nothing is decoded"
    );
}

/// 1756-1781's two reachable catches and the line between them. A loader
/// refusal the pin's own loader answers with an `IOException` reaches 1759's
/// alert, and [`TerrainError::is_io_exception`] is that mapping: the image
/// family's null decode (`GenericSystemDrawing.cs` 106-107) and the three
/// loaders' runs out of stream — LLRAW's `ReadByte` (`LLRAW.cs` 164-176),
/// RAW32's `ReadSingle` (`RAW32.cs` 122-141) and a `.ter` walk's `ReadInt32`
/// (`Terragen.cs` 178-205) — which are all `EndOfStreamException`, whose base
/// is `IOException`. Every other refusal is a `SystemException` or an
/// `Exception` and reaches 1780's, and the table holds the two the split turns
/// on: a loader's length, edge, overflow and taint-word guard is beside it and
/// must not be read as a stream-end refusal. The ground is untouched either
/// way, because the merge is the only writer and a refused decode never reaches
/// it: 461 assigns and 462 merges in the pin, and `decode_from_stream` refuses before
/// it writes anything here. The pin's two further catches, 1763's
/// `SecurityException` and 1770's `UnauthorizedAccessException`, are .NET's own
/// from a file-system or code-access path this load does not reach — the bytes
/// are already in memory and `FileInfo` is built and not read — so neither has
/// a constant here, and both derive from `SystemException` rather than
/// `IOException`, so neither would take an `EndOfStreamException` either.
/// `docs/found/Q738.md` records both.
#[test]
fn a_broken_file_leaves_the_old_ground_and_answers_the_pins_alert() {
    for (error, want, why) in [
        (
            crate::TerrainError::ImageDecode,
            IO_ALERT,
            "the image family's null decode, the pin's own IOException (1759)",
        ),
        (
            crate::TerrainError::LlrawTruncated,
            IO_ALERT,
            "a .raw that ran out at ReadByte: EndOfStreamException is an IOException (1759)",
        ),
        (
            crate::TerrainError::Raw32Truncated,
            IO_ALERT,
            "a .r32 that ran out at ReadSingle: the same IOException (1759)",
        ),
        (
            crate::TerrainError::TerragenTruncated,
            IO_ALERT,
            "a .ter whose chunk walk ran out at ReadInt32: the same IOException (1759)",
        ),
        (
            crate::TerrainError::Llraw,
            GENERAL_ALERT,
            "LLRAW's unrepresentable length, which no IOException answers for (1780)",
        ),
        (
            crate::TerrainError::Raw32,
            GENERAL_ALERT,
            "RAW32's edge, overflow and taint-word guards, an IndexOutOfRangeException at the pin (1780)",
        ),
        (
            crate::TerrainError::NoLoader,
            GENERAL_ALERT,
            "a name no loader row matches, the pin's TerrainException (476-477)",
        ),
        (
            crate::TerrainError::ParserUnsupported("JPEG".to_owned()),
            GENERAL_ALERT,
            "the NotImplementedException wrap, a TerrainException from Exception alone (465-468)",
        ),
    ] {
        let mut scene = bare_scene();
        let feed = open_stored_viewer(&mut scene, AGENT);
        let mut map = zero_terrain();
        let before = map.cells().to_vec();
        let _ = packets(&feed);

        apply_inbound(
            Inbound::UploadTerrain {
                agent: AGENT,
                client_filename: CLIENT_NAME.to_owned(),
            },
            &mut scene,
            None,
        );
        let _ = packets(&feed);

        apply_inbound(
            Inbound::TerrainDecoded {
                agent: AGENT,
                name: CLIENT_NAME.to_owned(),
                decoded: Err(error),
            },
            &mut scene,
            Some(&mut map),
        );

        assert_eq!(
            alerts(&packets(&feed)),
            [want],
            "{why}: the alert the viewer reads"
        );
        assert_eq!(
            map.cells(),
            before.as_slice(),
            "the old ground is as it was: a refused decode never reaches the merge"
        );
        assert!(
            map.taints_are_clear(),
            "and nothing was tainted, so the frame's passes carry no patch and \
             the tick stores no row"
        );
        assert!(
            scene.baked.is_none(),
            "and no bake ran, so no baked row was queued either"
        );
    }
}

/// 1844-1849's refusal the pin cannot reach, and Ferroan's own window closing
/// with it: a viewer name past `crate::xfer_upload::MAX_NAME_BYTES` is refused
/// by `begin` and begins nothing. The pin puts all of it into the ask's
/// `Filename` field with no cap (TB394); Ferroan reports the refusal through the
/// machine's own bound and sends no alert, because the pin has no refusal here
/// to match, and holds no place, because there is no upload to hold.
#[test]
fn a_name_past_the_machine_s_bound_begins_nothing_and_sends_no_alert() {
    let mut scene = bare_scene();
    let feed = open_stored_viewer(&mut scene, AGENT);
    let _ = packets(&feed);

    apply_inbound(
        Inbound::UploadTerrain {
            agent: AGENT,
            client_filename: "x".repeat(crate::xfer_upload::MAX_NAME_BYTES + 1),
        },
        &mut scene,
        None,
    );

    assert!(
        packets(&feed).is_empty(),
        "no ask and no alert: the refusal is the machine's, and its bound is \
         the readout"
    );
    assert!(
        scene.terrain_upload.is_none(),
        "no place is held for an upload that never began"
    );
}

/// 1845 subscribes `XferReceive` on the client that asked, so a packet any other
/// viewer sends never fires it — whatever id it carries. Ferroan has one place
/// and one frame thread, so the frame compares the client the circuit received
/// the packet on against the place and drops it: no confirm to the stranger,
/// nothing to the owner, no append and no `LastActivity`, and the owner's upload
/// exactly where the stranger left it. The mutant this kills appends the
/// stranger's bytes to the owner's file, which no other test in this file can
/// see because every packet it sends is the owner's.
#[test]
fn a_strangers_packet_for_the_regions_upload_id_is_dropped() {
    let mut scene = bare_scene();
    let feed = open_stored_viewer(&mut scene, AGENT);
    let stranger = open_stored_viewer(&mut scene, OTHER);
    let _ = packets(&feed);
    let _ = packets(&stranger);

    apply_inbound(
        Inbound::UploadTerrain {
            agent: AGENT,
            client_filename: CLIENT_NAME.to_owned(),
        },
        &mut scene,
        None,
    );
    let id = asks(&packets(&feed))
        .first()
        .copied()
        .expect("the upload's ask")
        .xfer_id
        .id;

    // The owner has sent nothing yet, and the place is aged back so that a stamp
    // the stranger's packet refreshed would move by the whole age and not by the
    // millisecond two posts in one test share.
    let before = aged_back(&mut scene);
    assert_eq!(taken(&scene), 0, "the owner has taken no packet");

    // The owner's own first packet, small and whole behind its size, sent by
    // somebody else.
    let mut data = 4_i32.to_le_bytes().to_vec();
    data.extend_from_slice(&[9, 8, 7, 6]);
    apply_inbound(
        Inbound::XferUploadPacket {
            agent: OTHER,
            xfer_id: id,
            packet: 0,
            data: data.clone(),
        },
        &mut scene,
        None,
    );

    assert!(
        packets(&stranger).is_empty(),
        "1845's subscription is on the owner, so the stranger is sent no confirm"
    );
    assert!(
        packets(&feed).is_empty(),
        "and the owner is sent nothing either: the packet fired no handler at all"
    );
    assert_eq!(
        scene.terrain_upload_stamp().expect("the place is held"),
        before,
        "96 runs only after 89-90's id test, and here neither ran"
    );
    assert_eq!(
        taken(&scene),
        0,
        "the owner's file took nothing from the stranger"
    );
    assert!(
        !scene
            .terrain_upload
            .as_ref()
            .expect("the place is held")
            .upload
            .is_done(),
        "and the upload is still open"
    );

    // The owner's own packet is then taken at the number it expects, so the
    // stranger's did not spend it.
    apply_inbound(
        Inbound::XferUploadPacket {
            agent: AGENT,
            xfer_id: id,
            packet: 0,
            data,
        },
        &mut scene,
        None,
    );
    assert_eq!(
        confirms(&packets(&feed)).len(),
        1,
        "the owner's first packet is confirmed, taken and not re-confirmed"
    );
    assert_eq!(
        taken(&scene),
        1,
        "one packet taken, the stranger's having taken none"
    );
    assert!(
        scene.terrain_upload_stamp().expect("the place is held") > before,
        "and the owner's own packet is the one 96 stamps"
    );
}

/// 96 after 89-90: `LastActivity` is set on every packet the upload *took* and
/// on none it refused, so the stamp the two-minute bound (1832) reads is moved by
/// a taken packet and left alone by one carrying another transfer's id. The three
/// readings differ only in the id and in where the number sits, and each is taken
/// against a stamp aged back by the same amount, so a refresh cannot hide inside
/// the millisecond three posts in one test share. `Awaited` is the one that
/// separates 96's place from 89-90's: 108-109 sends nothing, but 96 has already
/// run by then.
#[test]
fn only_a_packet_the_upload_took_moves_the_stamp_it_is_measured_by() {
    let mut scene = bare_scene();
    let feed = open_stored_viewer(&mut scene, AGENT);
    let _ = packets(&feed);

    apply_inbound(
        Inbound::UploadTerrain {
            agent: AGENT,
            client_filename: CLIENT_NAME.to_owned(),
        },
        &mut scene,
        None,
    );
    let id = asks(&packets(&feed))
        .first()
        .copied()
        .expect("the upload's ask")
        .xfer_id
        .id;
    let mut data = 4_i32.to_le_bytes().to_vec();
    data.extend_from_slice(&[9, 8, 7, 6]);

    // 89-90: another transfer's id. The handler returns before 96.
    let before = aged_back(&mut scene);
    apply_inbound(
        Inbound::XferUploadPacket {
            agent: AGENT,
            xfer_id: id + 1,
            packet: 0,
            data: data.clone(),
        },
        &mut scene,
        None,
    );
    assert!(
        packets(&feed).is_empty(),
        "89-90 sends nothing: no confirm and no abort"
    );
    assert_eq!(
        scene.terrain_upload_stamp().expect("the place is held"),
        before,
        "96 is after the id test, so a packet the upload refused does not refresh the stamp"
    );
    assert!(
        scene
            .terrain_upload
            .as_ref()
            .expect("the place is held")
            .upload
            .assembled()
            .is_empty(),
        "and nothing was appended"
    );

    // The upload's own id at the number expected: taken, so 96 runs.
    let before = aged_back(&mut scene);
    apply_inbound(
        Inbound::XferUploadPacket {
            agent: AGENT,
            xfer_id: id,
            packet: 0,
            data: data.clone(),
        },
        &mut scene,
        None,
    );
    assert_eq!(confirms(&packets(&feed)).len(), 1, "129's confirm");
    assert!(
        scene.terrain_upload_stamp().expect("the place is held") > before,
        "96 sets `LastActivity` on every packet the upload took"
    );

    // 108-109: ahead of the one expected, so nothing is sent — but 96 has run.
    let before = aged_back(&mut scene);
    apply_inbound(
        Inbound::XferUploadPacket {
            agent: AGENT,
            xfer_id: id,
            packet: 2,
            data,
        },
        &mut scene,
        None,
    );
    assert!(
        packets(&feed).is_empty(),
        "108-109 waits for the confirm of the packet before it"
    );
    assert!(
        scene.terrain_upload_stamp().expect("the place is held") > before,
        "96 precedes 108-109 at the pin, so an awaited packet still refreshes"
    );
    assert_eq!(
        scene
            .terrain_upload
            .as_ref()
            .expect("the place is held")
            .upload
            .next_packet(),
        1,
        "and the awaited packet appended nothing"
    );
}

/// `region.terrain-decode-jobs`: the queue is one job deep, so a second
/// completion inside the first decode is refused. The bound reports, the file is
/// dropped, the ground is untouched and the viewer keeps the 1742 alert they were
/// already sent with no answer after it — which is what
/// `docs/limits/region.terrain-decode-jobs.md` records. The pin cannot reach this
/// arm, because 1750-1751 decodes synchronously on the thread that received the
/// last packet; the mutant this kills deletes the `Full` arm and leaves every
/// other test in this file green.
#[test]
fn a_second_completion_inside_one_decode_is_refused_and_reports_the_bound() {
    let mut scene = bare_scene();
    let feed = open_stored_viewer(&mut scene, AGENT);
    let mut map = zero_terrain();
    let mut maybe_map = Some(&mut map);
    let _ = packets(&feed);
    // A body past `CHUNK`, which is what the driver's last packet needs to carry
    // the high bit; the bytes are the machine's and not a decode claim, since the
    // worker that decodes them is this crate's absent counterpart.
    let first_body = vec![7_u8; CHUNK + 1];
    let second_body = vec![8_u8; CHUNK + 1];

    let before = ferroan_diag::metrics();
    apply_inbound(
        Inbound::UploadTerrain {
            agent: AGENT,
            client_filename: CLIENT_NAME.to_owned(),
        },
        &mut scene,
        None,
    );
    upload(&first_body, &mut scene, &feed, &mut maybe_map);
    assert_eq!(
        alerts(&packets(&feed)),
        [LOADING_ALERT],
        "the first completion answers 1742 and hands the file to the worker"
    );
    assert!(
        scene.terrain_upload.is_none(),
        "1737-1739 freed the place before the load, so the second upload may begin"
    );

    apply_inbound(
        Inbound::UploadTerrain {
            agent: AGENT,
            client_filename: "second.raw".to_owned(),
        },
        &mut scene,
        None,
    );
    upload(&second_body, &mut scene, &feed, &mut maybe_map);
    let seen = packets(&feed);
    assert_eq!(
        alerts(&seen),
        [LOADING_ALERT],
        "1742 is the last answer the viewer gets: the refusal sends nothing"
    );
    assert_eq!(
        confirms(&seen).len(),
        1 + second_body.len().saturating_sub(CHUNK).div_ceil(CHUNK),
        "one confirm per packet of the second upload, every one of them taken"
    );
    assert!(
        aborts(&seen).is_empty(),
        "and no abort: the refused hand-off answers the viewer nothing"
    );

    let after = ferroan_diag::metrics();
    assert_eq!(
        refuse_count(&after, ferroan_diag::REGION_TERRAIN_DECODE_JOBS),
        refuse_count(&before, ferroan_diag::REGION_TERRAIN_DECODE_JOBS) + 1,
        "the refusal reports region.terrain-decode-jobs"
    );

    // The two `upload` calls above are the last use of the borrow, so NLL has
    // already released `map` for the readings below and no explicit release is
    // owed: `drop` over an `Option<&mut Heightmap>` is clippy's `drop_non_drop`
    // and drops nothing.
    assert!(
        map.cells().iter().all(|&cell| cell == 0.0),
        "the ground is as it was: neither file reached the merge"
    );
    assert!(
        map.taints_are_clear(),
        "and nothing was tainted, so the frame's passes carry no patch"
    );
    assert!(scene.baked.is_none(), "and no bake ran");

    let held = scene
        ._terrain_decode_hold
        .as_mut()
        .expect("the test scene holds the receiver");
    let queued = held.try_recv().expect("the first file is still queued");
    assert_eq!(
        queued.name, CLIENT_NAME,
        "the queue holds the first upload's file and not the refused second one"
    );
    assert_eq!(
        queued.bytes, first_body,
        "whole, and the second was dropped"
    );
    assert!(
        matches!(
            held.try_recv(),
            Err(tokio::sync::mpsc::error::TryRecvError::Empty)
        ),
        "so the queue holds exactly one job, its bound"
    );
}
