// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The terrain download's closing chain (Q737, P5.18e) over a hand-built
//! scene: the post [`TerrainFrame::request_terrain`] pushes, applied the way
//! the frame thread applies every inbound, against a region's own heightmap and
//! a viewer whose feed is the one the scene sends to.
//!
//! What the pin does with the bytes is Q731's, Q733's and Q735's, and all three
//! are already witnessed against the pin's own recordings: the Q733 fixture test
//! in `crates/ferroan-scene/src/terrain_formats.rs` holds the pin's `.raw` save
//! of a 256×256 scene at 851968 bytes and its sha, and the Q731 test in
//! `crates/ferroan-scene/src/llraw.rs` holds the pin's `terrain.raw` body
//! decoding to the pin's recorded channel and cells and its re-save to the
//! pin's recorded sha, while the Q735 tests walk a registered file out through
//! the feed. What is added here is the handler's own chain, which none of the
//! three can see: that the request saves *this* region's terrain under the pin's
//! `terrain.raw`, that the body it registers is the saver's own at the length
//! the pin's recording names, that those bytes read back as the region's own
//! heights, and that the viewer is told which of the two outcomes it reached
//! before the opening packet names the registered file. The registered body's
//! contents are not compared here, because the readout carries no payload to
//! compare: what a registered file serves byte for byte is `xfer_wiring.rs`'s
//! witness, the walk the paragraph above already hands Q735.
//!
//! The scene is hand-built and the post applied inline rather than pushed
//! through a live frame, as the terrain bake's tests do: the handler is one
//! synchronous pass on the frame thread, so the pass is what is under test, and
//! a frame thread would add a wait and no assertion.

use super::*;

use ferroan_protocol::{field_str, msgs};

const AGENT: Uuid = Uuid::from_u128(0x7337_0000_0000_0000_0000_0000_0000_0001);
const OTHER: Uuid = Uuid::from_u128(0x7337_0000_0000_0000_0000_0000_0000_0002);

/// The region's edge, the size every pin terrain recording in
/// `fixtures/terrain-formats` is cut at.
const REGION: i32 = 256;
const CELLS: usize = (REGION * REGION) as usize;
/// A height the LLRAW lookup table holds exactly — `i * j / 128` at `i = 21`,
/// `j = 128` — so a channel of it reads back cell for cell and the file's
/// heights are the region's without rounding anywhere.
const TERRAIN: f32 = 21.0;
/// The pin's save name (`EstateManagementModule.cs` 1871), repeated here
/// because the handler's own copy is private to its module.
const SAVE_NAME: &str = "terrain.raw";
/// The pin's two alerts, 1881 and 1885.
const ERROR_ALERT: &str = "Terrain error";
const WRITTEN_ALERT: &str = "Terrain file written, starting download...";
/// The LLRAW body's length for this region: thirteen bytes a cell
/// (`LLRAW.cs` 233-245), so a 256×256 channel is 851968 — the length the pin's
/// recording names for its own `.raw` save of a 256×256 scene
/// (`fixtures/terrain-formats/cases.txt`, `module save low .raw`).
const RAW_BODY: usize = 851_968;
/// The room the viewer's name has in its `Variable 1` field: 254 text bytes and
/// the terminator, which is what `terrain.download-name-bytes` records.
const NAME_ROOM: usize = 254;

/// The region's terrain: a flat 256×256 channel, the shape the other terrain
/// hand tests build.
fn terrain() -> Heightmap {
    Heightmap::from_cells(REGION, REGION, vec![TERRAIN; CELLS])
}

/// A channel the LLRAW height gate refuses. `SaveToStream`'s gate compares
/// every loader's `SupportedHeight` against the channel's `max_height()`
/// strictly (`TerrainModule.cs` 568) and `.raw`'s is 4096, so a region whose
/// highest cell is past it matches no row and the saver writes nothing at all —
/// the pin's `bdata == null` (1879).
fn tall_terrain() -> Heightmap {
    Heightmap::from_cells(16, 16, vec![5000.0; 16 * 16])
}

/// A region whose channel holds no cells: the saver's loops write nothing
/// (`LLRAW.cs` 189-250 over an empty channel), so the save answers an empty
/// body — the pin's `bdata.Length == 0` half of the same test (1879).
fn empty_terrain() -> Heightmap {
    Heightmap::from_cells(0, 0, vec![])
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

/// The opening packets the feed holds, in queue order.
fn downloads(packets: &[AvatarPacket]) -> Vec<&msgs::InitiateDownload> {
    packets
        .iter()
        .filter_map(|packet| match packet {
            AvatarPacket::InitiateDownload(packet) => Some(packet.as_ref()),
            _ => None,
        })
        .collect()
}

/// The success path in the pin's order (1885-1890): the written alert, the
/// registration of the region's own terrain under a fresh key, and the opening
/// packet naming that key and the viewer's own file name.
#[test]
fn the_download_saves_the_regions_terrain_and_opens_the_transfer() {
    let mut scene = bare_scene();
    let feed = open_stored_viewer(&mut scene, AGENT);
    let other = open_stored_viewer(&mut scene, OTHER);
    let mut map = terrain();
    // The bytes the Q733 saver writes for this region under the download's own
    // name, read before the post so the borrow of `map` ends here: what the
    // handler registers is this, and nothing of its own.
    let saved = crate::terrain_formats::save_to_stream(SAVE_NAME, &map)
        .expect("the `.raw` row answers")
        .expect("a region of 21 m is under the LLRAW height gate");
    assert_eq!(
        saved.len(),
        RAW_BODY,
        "the length the pin's recording names for a 256×256 `.raw` save"
    );
    // The downloaded file's heights are the region's: LLRAW holds 21.0 exactly,
    // so the body reads back cell for cell through the same row flip the save
    // wrote (`LLRAW.cs` 172, 201).
    let read_back = crate::llraw::load_llraw(&saved).expect("the body is a whole channel");
    assert_eq!(
        read_back.cells(),
        map.cells(),
        "the file's heights are the region's"
    );

    // Whatever the two attaches themselves queued is not this download's.
    let _ = packets(&feed);
    let _ = packets(&other);

    apply_inbound(
        Inbound::RequestTerrain {
            agent: AGENT,
            client_filename: "my terrain".to_owned(),
        },
        &mut scene,
        Some(&mut map),
    );

    let seen = packets(&feed);
    assert_eq!(
        seen.len(),
        2,
        "the pin sends the alert and the opening packet, and nothing else"
    );
    assert_eq!(
        alerts(&seen),
        [WRITTEN_ALERT],
        "the written alert (1885) is the only thing the viewer is told"
    );
    let packet = downloads(&seen)
        .first()
        .copied()
        .expect("the opening packet");
    assert_eq!(
        packet.agent_data.agent_id, AGENT,
        "1890's `AgentData.AgentID` is the agent that asked"
    );
    assert_eq!(
        packet.file_data.viewer_filename.as_slice(),
        b"my terrain\0".as_slice(),
        "the viewer's own file name, terminator included"
    );

    // The registered key: a fresh random one per download (1886), and the one
    // the packet's `SimFilename` names.
    let files = scene.xfer.files_readout();
    assert_eq!(files.len(), 1, "one file registered per download");
    let key = files[0].name.clone();
    assert_eq!(
        Uuid::parse_str(&key)
            .expect("the key is a UUID")
            .get_version_num(),
        4,
        "1886's `(UUID.Random())` is a version 4"
    );
    assert_eq!(
        files[0].data_len,
        saved.len(),
        "the whole body is registered"
    );
    assert_eq!(files[0].refs, 1, "a new name registers with one reference");
    assert_eq!(
        field_str(&packet.file_data.sim_filename),
        key,
        "the packet names the file the module registered"
    );
    assert_ne!(
        key, "my terrain",
        "the download's own file is not the viewer's name"
    );

    // `SendInitiateDownload` (1890) reaches the client that asked, never the
    // room: the second viewer is sent nothing.
    assert!(
        packets(&other).is_empty(),
        "another viewer is sent nothing of this download"
    );
}

/// 1863's `terr != null`: a region with no terrain channel has no terrain to
/// save, and the post is dropped as a brush post without a map is — no alert,
/// no registration and no packet, because the pin's handler returns nothing to
/// its caller either way.
#[test]
fn a_region_without_a_terrain_channel_drops_the_post() {
    let mut scene = bare_scene();
    let feed = open_stored_viewer(&mut scene, AGENT);
    apply_inbound(
        Inbound::RequestTerrain {
            agent: AGENT,
            client_filename: "my terrain".to_owned(),
        },
        &mut scene,
        None,
    );
    assert!(
        packets(&feed).is_empty(),
        "the post is dropped, not answered with an alert"
    );
    assert!(
        scene.xfer.files_readout().is_empty(),
        "nothing is registered for a region with no terrain"
    );
}

/// The viewer's own name is the one external byte the handler carries, and the
/// pin fills its `Variable 1` field through TB298's uncapped one-argument
/// `StringToBytes` (`UtilsConversions.cs` 1976-1987). Ferroan cuts at the
/// field's width and reports the cut under `terrain.download-name-bytes`
/// instead, because the download's own file is named by `SimFilename` and
/// `ViewerFilename` only tells that viewer what to save the bytes as.
#[test]
fn the_viewers_own_name_is_cut_at_the_fields_width_and_reported() {
    let mut scene = bare_scene();
    let feed = open_stored_viewer(&mut scene, AGENT);
    let mut map = terrain();
    let before = crate::parcels::limit_hits(ferroan_diag::TERRAIN_DOWNLOAD_NAME_BYTES, "truncate");

    apply_inbound(
        Inbound::RequestTerrain {
            agent: AGENT,
            client_filename: "x".repeat(300),
        },
        &mut scene,
        Some(&mut map),
    );

    let seen = packets(&feed);
    let packet = downloads(&seen)
        .first()
        .copied()
        .expect("the cut still opens the download");
    assert_eq!(
        packet.file_data.viewer_filename.len(),
        NAME_ROOM + 1,
        "254 text bytes and the terminator, the widest `Variable 1` holds"
    );
    assert!(
        packet.file_data.viewer_filename[..NAME_ROOM]
            .iter()
            .all(|&byte| byte == b'x'),
        "the first 254 bytes are the viewer's name"
    );
    assert_eq!(
        packet.file_data.viewer_filename[NAME_ROOM], 0,
        "the field ends at its terminator"
    );
    assert_eq!(
        crate::parcels::limit_hits(ferroan_diag::TERRAIN_DOWNLOAD_NAME_BYTES, "truncate") - before,
        1,
        "the cut reports once under its own id"
    );
    // The cut costs the save name only: it lands on the packet's own field, and
    // the alert and the registration are untouched by it.
    assert_eq!(alerts(&seen), [WRITTEN_ALERT]);
    assert_eq!(scene.xfer.files_readout().len(), 1);
}

/// The pin's `bdata == null || bdata.Length == 0` (1879-1883), in the shape a
/// region can actually reach: the LLRAW height gate refuses a channel taller
/// than its 4096, so the saver writes nothing and the viewer is told `Terrain
/// error` with no transfer opened behind it.
#[test]
fn a_terrain_the_raw_gate_refuses_answers_the_error_alert() {
    let mut scene = bare_scene();
    let feed = open_stored_viewer(&mut scene, AGENT);
    let mut map = tall_terrain();
    assert!(
        crate::terrain_formats::save_to_stream(SAVE_NAME, &map)
            .expect("the gate answers")
            .is_none(),
        "the saver writes nothing for a channel past the LLRAW gate"
    );

    apply_inbound(
        Inbound::RequestTerrain {
            agent: AGENT,
            client_filename: "my terrain".to_owned(),
        },
        &mut scene,
        Some(&mut map),
    );

    let seen = packets(&feed);
    assert_eq!(alerts(&seen), [ERROR_ALERT], "1881's `Terrain error`");
    assert!(
        downloads(&seen).is_empty(),
        "a save that produced nothing opens no transfer"
    );
    assert!(
        scene.xfer.files_readout().is_empty(),
        "nothing is registered for a save that produced nothing"
    );
}

/// The other half of 1879: a save that answers an empty body rather than none.
/// A region whose channel holds no cells writes no bytes at all, and the
/// handler treats the two the same way the pin does.
#[test]
fn an_empty_terrain_body_answers_the_error_alert() {
    let mut scene = bare_scene();
    let feed = open_stored_viewer(&mut scene, AGENT);
    let mut map = empty_terrain();
    // The precondition that makes this the `Length == 0` half of 1879 rather
    // than a second run of the gate refusal above: an empty channel's save
    // answers an empty body and not none, so the guard at 1879 is the arm
    // this test reaches and the sibling above does not.
    let saved_empty = crate::terrain_formats::save_to_stream(SAVE_NAME, &map)
        .expect("the `.raw` row answers an empty channel")
        .expect("a channel with no cells answers Some rather than None");
    assert!(
        saved_empty.is_empty(),
        "the body is empty, so the no-bytes arm of 1879 is the one reached"
    );

    apply_inbound(
        Inbound::RequestTerrain {
            agent: AGENT,
            client_filename: "my terrain".to_owned(),
        },
        &mut scene,
        Some(&mut map),
    );

    let seen = packets(&feed);
    assert_eq!(alerts(&seen), [ERROR_ALERT]);
    assert!(downloads(&seen).is_empty());
    assert!(scene.xfer.files_readout().is_empty());
}

/// 1886's `(UUID.Random()).ToString()` is a fresh key per download, so two
/// requests register two files, each opening packet names its own, and each
/// carries the viewer name of the request that opened it.
#[test]
fn a_second_download_registers_its_own_key() {
    let mut scene = bare_scene();
    let feed = open_stored_viewer(&mut scene, AGENT);
    let mut map = terrain();

    for name in ["first terrain", "second terrain"] {
        apply_inbound(
            Inbound::RequestTerrain {
                agent: AGENT,
                client_filename: name.to_owned(),
            },
            &mut scene,
            Some(&mut map),
        );
    }

    let seen = packets(&feed);
    assert_eq!(
        alerts(&seen),
        [WRITTEN_ALERT, WRITTEN_ALERT],
        "each download answers with the written alert"
    );
    let packets = downloads(&seen);
    assert_eq!(packets.len(), 2, "each download opens its own transfer");
    let named: Vec<String> = packets
        .iter()
        .map(|packet| field_str(&packet.file_data.sim_filename))
        .collect();
    assert_ne!(named[0], named[1], "each download registers its own key");
    let viewer_names: Vec<String> = packets
        .iter()
        .map(|packet| field_str(&packet.file_data.viewer_filename))
        .collect();
    assert_eq!(
        viewer_names,
        ["first terrain", "second terrain"],
        "each packet carries the name of the request that opened it"
    );

    let files = scene.xfer.files_readout();
    assert_eq!(files.len(), 2, "two downloads register two files");
    for name in &named {
        assert!(
            files.iter().any(|file| &file.name == name),
            "the packet names a file the module registered"
        );
    }
    assert_eq!(
        files.iter().map(|file| file.data_len).sum::<usize>(),
        RAW_BODY * 2,
        "each registration holds the whole body"
    );
}
