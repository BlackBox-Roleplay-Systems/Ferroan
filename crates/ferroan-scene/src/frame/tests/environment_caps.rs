// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q569f (P5.80f) — the frame half of the two environment capabilities: the
//! three keys `EnvironmentModule`'s two gets resolve to (460-480 and
//! 682-700), the estate flag that gates two of them (475, 694), and the parcel
//! clear the delete runs (429-437, through `LandObject.StoreEnvironment`
//! 2152-2168).
//!
//! What those reads answer at the pin is recorded in
//! `fixtures/environment-caps/cases.txt`, which `tools/environment-caps-oracle`
//! writes from the pinned `ViewerEnvironment` and the pinned LLSD writers. The
//! cell this file puts on a parcel is one of that fixture's own, so the parse
//! below is checked against the bytes the pin produced from it and not against
//! a restatement.
//!
//! The handler statuses, the query's `parcelid` and the bodies the cap answers
//! are `crates/ferroan-region/src/environment_caps.rs`'s own tests. The region
//! environment is not here at all: the region's cap layer holds the module's
//! handle and reads `GetRegionEnvironment()` (1007-1010) itself.

use super::*;

use crate::environment_caps::{EnvironmentCapsDeleteOutcome, EnvironmentCapsParcel};
use crate::parcels::ParcelMap;

/// The viewer every read below is made as. Its id is not the fixture's: the rig
/// records no agent, and the presence test at 460 and 682 is a null test and
/// nothing else.
const VIEWER: Uuid = Uuid::from_u128(0x569f);
/// A second viewer, for the walk the delete's moved version runs.
const NEIGHBOUR: Uuid = Uuid::from_u128(0x569e);
/// The rig's region id, so a body this file compares against the fixture names
/// the same uuid the pin was given.
const REGION: Uuid = Uuid::from_u128(0x1111_1111_1111_1111_1111_1111_1111_1111);
const REGION_TEXT: &str = "11111111-1111-1111-1111-111111111111";

/// Over the west half of a split region, and over the one-parcel cover.
const WEST: [f32; 3] = [64.0, 64.0, 20.0];
/// Over the east half of a split region, which the cover has no east half of.
const OVER_EAST: [f32; 3] = [192.0, 64.0, 20.0];

const CASES: &str = include_str!("../../../../../fixtures/environment-caps/cases.txt");

/// The recorded line of `kind` whose `key=value` pairs all match. `kind`
/// carries its trailing space, because `cap` is a prefix of `capcache`.
fn record(kind: &str, pairs: &[(&str, &str)]) -> String {
    for line in CASES.lines() {
        if !line.starts_with(kind) {
            continue;
        }
        let head = line.split(" bytes=").next().unwrap_or(line);
        let matched = pairs.iter().all(|(key, value)| {
            let needle = format!("{key}={value}");
            head.contains(needle.as_str())
        });
        if matched {
            return line.to_owned();
        }
    }
    panic!("the fixture carries no {kind}record matching {pairs:?}");
}

/// The body a [`record`] returned and the length the rig recorded beside it.
/// Both are read: the length is what makes a body carrying a newline visible
/// here rather than in a diff, the way the rig's own comment states.
fn body(line: &str) -> (String, usize) {
    let (head, bytes) = line
        .split_once(" bytes=")
        .unwrap_or_else(|| panic!("the record {line} carries no body"));
    let length = head
        .split(' ')
        .find_map(|field| field.strip_prefix("len="))
        .and_then(|text| text.parse().ok())
        .unwrap_or_else(|| panic!("the record {line} carries no length"));
    (bytes.to_owned(), length)
}

/// The cell the rig recorded under `name`, which is the text
/// `ViewerEnvironment.FromOSDString` (513-526) takes. The rig records
/// no length beside a cell, because a cell is the input and not a
/// reply, so this reads the body and not [`body`].
fn cell(name: &str) -> String {
    let line = record("cell ", &[("name", name)]);
    let (_, bytes) = line
        .split_once(" bytes=")
        .unwrap_or_else(|| panic!("the cell record for {name} carries no body"));
    bytes.to_owned()
}

/// The cap body the pin's `ToCapBytes(regionID, parcelID)` (468-492) answers.
fn cap_of(name: &str, parcel: i32) -> (String, usize) {
    body(&record(
        "cap ",
        &[
            ("cell", name),
            ("region", REGION_TEXT),
            ("parcel", &parcel.to_string()),
        ],
    ))
}

/// The parcel `test_parcel_cover` seeded, carrying `cell` at `version`. The
/// version is set rather than left at the `-1` the `Parcel` initialiser writes
/// (parcels.rs 228), because 2153's read and 2163's comparison are the two
/// halves of what the delete's `moved` means.
fn cover(cell: Option<&str>, version: i32) -> Arc<ParcelMap> {
    let mut map = crate::parcels::test_parcel_cover(REGION, 0);
    let mut parcel = map.parcels()[0].clone();
    parcel.environment = cell.map(str::to_owned);
    parcel.environment_version = version;
    map = map
        .replaced(parcel.local_id, parcel)
        .expect("the parcel `test_parcel_cover` seeded");
    map.update_geometry(None);
    Arc::new(map)
}

/// A 256 m region split by a parcel line at x = 128: west is local id 1, east
/// local id 2, and `cells` says which of the two carries a cell. The
/// one-parcel cover cannot answer a positional read, because every position in
/// the region is over its one parcel.
fn split(cells: [Option<&str>; 2]) -> Arc<ParcelMap> {
    let rect = |min_x: i32, name: &str| crate::parcels::ParcelRect {
        min_x,
        min_y: 0,
        max_x: min_x + 128,
        max_y: 256,
        owner: Uuid::nil(),
        group: Uuid::nil(),
        group_owned: false,
        name: name.to_owned(),
    };
    let mut map = crate::parcels::test_parcel_rects(&[rect(0, "West"), rect(128, "East")]);
    for (index, cell) in cells.into_iter().enumerate() {
        let existing = map
            .by_local_id(index as i32 + 1)
            .expect("`test_parcel_rects` seeds local ids 1 and 2")
            .clone();
        let mut parcel = existing;
        parcel.environment = cell.map(str::to_owned);
        parcel.environment_version = if cell.is_some() { 3 } else { -1 };
        map = map
            .replaced(parcel.local_id, parcel)
            .expect("the parcel `test_parcel_rects` seeded");
    }
    map.update_geometry(None);
    Arc::new(map)
}

/// A hand-driven scene: the map, the estate flag and the viewers, in the order
/// the pin's handlers would meet them. Each viewer is attached and then
/// arrived, because the delete's walk reads `viewer_order` and the scene's read
/// reads `presences` and the two are installed by different requests. No frame
/// thread, so a read is the scene's own and not a post's answer.
fn scene_at(
    map: Option<Arc<ParcelMap>>,
    allow_override: bool,
    viewers: &[(Uuid, [f32; 3])],
) -> Scene {
    let mut scene = bare_scene();
    scene.parcels = map;
    scene.region_info.estate.allow_environment_override = allow_override;
    for (agent, position) in viewers {
        let (_feed, _open) = open_viewer(&mut scene, *agent, true);
        arrive_in(&mut scene, *agent, *position);
    }
    scene
}

fn read(scene: &Scene, agent: Uuid, parcel: EnvironmentCapsParcel) -> bool {
    let facts = scene.environment_caps_read(agent, parcel);
    assert!(!facts.absent, "the viewer arrived, so 460 is not null");
    facts.parcel_environment.is_some()
}

/// 460-466 and 682-688: the test is `GetScenePresence(agentID)` and null and
/// nothing else, and it runs before the estate flag and before the lookup. A
/// viewer who never arrived therefore reads no cell whatever the region holds,
/// and the handler turns that into its 503.
#[test]
fn an_absent_viewer_reads_no_cell_whatever_the_region_holds() {
    let text = cell("single");
    let scene = scene_at(Some(cover(Some(text.as_str()), 3)), true, &[]);
    let facts = scene.environment_caps_read(VIEWER, EnvironmentCapsParcel::Id(1));
    assert!(facts.absent, "no presence is the pin's null at 460");
    assert!(
        facts.parcel_environment.is_none(),
        "the cell behind the gate is not read for an absent viewer"
    );
}

/// 475-480: the flag on, the parcel held, the cell parsed. The byte comparison
/// is the parse's own proof — the cell went in as the rig's text and comes out
/// as the bytes the rig recorded from the same text through the pin's
/// `ToCapBytes`, so a field the port dropped or renamed on the way through
/// differs here and not only in a field-level assertion.
#[test]
fn the_cell_behind_the_flag_parses_into_the_environment() {
    let text = cell("single");
    let scene = scene_at(Some(cover(Some(text.as_str()), 3)), true, &[(VIEWER, WEST)]);
    let environment = scene
        .environment_caps_read(VIEWER, EnvironmentCapsParcel::Id(1))
        .parcel_environment
        .expect("the cell behind the flag");
    let (recorded, length) = cap_of("single", 1);
    let built = ferroan_llsd::to_xml(&environment.to_cap_bytes(REGION, 1));
    assert_eq!(
        String::from_utf8(built).expect("the port's own XML"),
        recorded,
        "the parsed cell serializes to the bytes the pin recorded"
    );
    assert_eq!(
        length,
        recorded.len(),
        "the recorded length is the recorded body's"
    );
}

/// 475 and 694: the gate wraps the `GetLandObject` call inside the `if`, so a
/// region whose estate does not allow the override reads no cell at all. The
/// presence test above it still runs, which is why the answer is an empty
/// parcel environment and not the absent viewer's.
#[test]
fn the_estate_flag_off_reads_no_cell() {
    let text = cell("single");
    let scene = scene_at(
        Some(cover(Some(text.as_str()), 3)),
        false,
        &[(VIEWER, WEST)],
    );
    let facts = scene.environment_caps_read(VIEWER, EnvironmentCapsParcel::Id(1));
    assert!(!facts.absent);
    assert!(
        facts.parcel_environment.is_none(),
        "475 gates the lookup, so the cell is not read"
    );
}

/// 477: `GetLandObject(parcel)` answering null. The map holds local id 1 and
/// nothing else, so a local id past its end, the `0` the query's unparseable
/// value leaves and a negative one all answer no land object, and the handler's
/// parcel arm then answers `DefaultToOSD` (481-487) rather than a 500.
#[test]
fn a_parcel_id_the_land_channel_does_not_hold_reads_no_cell() {
    let text = cell("single");
    let scene = scene_at(Some(cover(Some(text.as_str()), 3)), true, &[(VIEWER, WEST)]);
    for local_id in [0, 7, -1] {
        let facts = scene.environment_caps_read(VIEWER, EnvironmentCapsParcel::Id(local_id));
        assert!(
            !facts.absent,
            "local id {local_id} is behind a live presence"
        );
        assert!(
            facts.parcel_environment.is_none(),
            "local id {local_id} is not in the map, so 477 answers null"
        );
    }
}

/// 471: `parcelid == -1` answers the region arm before 475 runs, so the region
/// key reads no cell and no flag. This port checks the gate above the key,
/// which makes the two agree on the answer and differ on nothing observable:
/// with the flag off and the key `Region` the pin skips the gate and this reads
/// no cell at the gate, and both answer none.
#[test]
fn the_region_key_reads_no_cell_even_behind_the_flag() {
    let text = cell("single");
    for allow_override in [true, false] {
        let scene = scene_at(
            Some(cover(Some(text.as_str()), 3)),
            allow_override,
            &[(VIEWER, WEST)],
        );
        let facts = scene.environment_caps_read(VIEWER, EnvironmentCapsParcel::Region);
        assert!(!facts.absent);
        assert!(
            facts.parcel_environment.is_none(),
            "the region key does no lookup at 471, flag {allow_override}"
        );
    }
}

/// 696-697: `GetLandObject(sp.AbsolutePosition.X, sp.AbsolutePosition.Y)`, the
/// key `GetEnvironmentSettings` uses because it takes no request. The two
/// parcels below carry the cell on opposite halves, so the answer names the
/// parcel the viewer stands on and not the one an id key would have been given.
#[test]
fn the_positional_key_reads_the_parcel_the_viewer_stands_on() {
    let text = cell("single");
    let west_only = split([Some(text.as_str()), None]);
    let scene = scene_at(Some(west_only), true, &[(VIEWER, WEST)]);
    assert!(
        read(&scene, VIEWER, EnvironmentCapsParcel::AtPosition),
        "west carries the cell and the viewer stands at [64, 64]"
    );

    // The same viewer, the same place, and the cell moved east.
    let east_only = split([None, Some(text.as_str())]);
    let scene = scene_at(Some(east_only), true, &[(VIEWER, WEST)]);
    assert!(
        !read(&scene, VIEWER, EnvironmentCapsParcel::AtPosition),
        "east carries the cell and the viewer still stands west"
    );
}

/// 429-437 and `StoreEnvironment` 2152-2168: the cell assigned null, the
/// version assigned `-1`, the comparison at 2163 true so both 2165's persist
/// and 2166's walk run, and the handler still answering its success body.
#[test]
fn the_delete_clears_the_cell_moves_the_version_and_queues_the_row() {
    let text = cell("single");
    let mut scene = scene_at(Some(cover(Some(text.as_str()), 3)), true, &[(VIEWER, WEST)]);
    let records = record_parcels_by_agent(&mut scene);
    let outcome: EnvironmentCapsDeleteOutcome = scene.environment_caps_delete(1);
    assert!(outcome.found, "the map holds local id 1");
    assert!(outcome.moved, "the version was 3, so 2163 compares unequal");

    let parcel = scene
        .parcels
        .as_ref()
        .and_then(|map| map.by_local_id(1))
        .expect("the cleared parcel")
        .clone();
    assert!(parcel.environment.is_none(), "2155 assigns the null cell");
    assert_eq!(parcel.environment_version, -1, "2157 assigns `-1`");
    // 2165's persist leaves the queue inside `queue_land_write`, which flushes
    // as it pushes, so the witness is the message off the hold channel and not
    // the list's length: that list is non-empty only behind a writer that has
    // not moved, and a test asserting a length here would pass on a store that
    // was never queued at all.
    let queued = take_queued(&mut scene).expect("2165's `UpdateLandObject` queues the store");
    let land = queued.land.expect("the row the delete persists");
    assert_eq!(land.parcel.local_id, 1, "the one parcel the delete names");
    assert!(
        land.parcel.environment.is_none(),
        "2155's null cell is what 2165 stores"
    );
    assert_eq!(land.parcel.environment_version, -1, "2157's `-1`");
    assert!(take_queued(&mut scene).is_none(), "one store, not two");
    assert_eq!(
        records.lock().unwrap().len(),
        1,
        "2166's walk sent the one viewer standing over the parcel"
    );
}

/// 2163's comparison is against the version the method read at 2153 and not
/// against a cell having been there: a parcel carrying a cell with `-1` already
/// stored is cleared like every other and walks no viewer.
#[test]
fn the_delete_of_a_version_that_did_not_move_walks_no_viewer() {
    let text = cell("single");
    let mut scene = scene_at(
        Some(cover(Some(text.as_str()), -1)),
        true,
        &[(VIEWER, WEST)],
    );
    let records = record_parcels_by_agent(&mut scene);
    let outcome: EnvironmentCapsDeleteOutcome = scene.environment_caps_delete(1);
    assert!(outcome.found, "the parcel exists");
    assert!(
        !outcome.moved,
        "2153 read `-1` and 2157 wrote `-1`, so 2163 compares equal"
    );
    let parcel = scene
        .parcels
        .as_ref()
        .and_then(|map| map.by_local_id(1))
        .expect("the cleared parcel")
        .clone();
    assert!(parcel.environment.is_none(), "the cell is still cleared");
    assert!(
        scene.land_queue.pending.is_empty(),
        "2165 did not run, so no row was queued"
    );
    assert!(
        records.lock().unwrap().is_empty(),
        "2166 did not run, so no viewer heard it"
    );
}

/// A parcel that never carried an environment: the fresh `Parcel`
/// initialiser's `-1` with a null cell (parcels.rs 228), which the store load
/// writes the same way (`SQLiteSimulationData.cs` 2077-2081). Found, stored,
/// and neither call below it run.
#[test]
fn the_delete_of_a_parcel_that_never_carried_one_stores_and_moves_nothing() {
    let mut scene = scene_at(None, true, &[(VIEWER, WEST)]);
    scene.parcels = Some(crate::parcels::test_parcel_cover(REGION, 0).into());
    let records = record_parcels_by_agent(&mut scene);
    let outcome: EnvironmentCapsDeleteOutcome = scene.environment_caps_delete(1);
    assert!(outcome.found);
    assert!(!outcome.moved);
    assert!(scene.land_queue.pending.is_empty());
    assert!(records.lock().unwrap().is_empty());
}

/// 431-432: `GetLandObject` answering null leaves both null, nothing is stored
/// and no walk runs — and 439 is outside the `if`, so the handler still answers
/// its success body. The body is the region's cap layer's; this is the
/// `found: false` half of it.
#[test]
fn the_delete_of_a_parcel_the_channel_does_not_hold_finds_nothing() {
    let text = cell("single");
    let mut scene = scene_at(Some(cover(Some(text.as_str()), 3)), true, &[(VIEWER, WEST)]);
    let records = record_parcels_by_agent(&mut scene);
    let before = scene
        .parcels
        .as_ref()
        .and_then(|map| map.by_local_id(1))
        .expect("the seeded parcel")
        .clone();
    let outcome: EnvironmentCapsDeleteOutcome = scene.environment_caps_delete(7);
    assert!(!outcome.found, "local id 7 is not in the map");
    assert!(!outcome.moved);
    assert!(scene.land_queue.pending.is_empty());
    assert!(records.lock().unwrap().is_empty());
    let after = scene
        .parcels
        .as_ref()
        .and_then(|map| map.by_local_id(1))
        .expect("the seeded parcel")
        .clone();
    assert_eq!(
        after.environment, before.environment,
        "no land object, so nothing was stored"
    );
}

/// The pin's null land channel (`EnvironmentModule.cs` 144-149 proves one can
/// exist): no map, so `GetLandObject` has nothing to answer from.
#[test]
fn the_delete_with_no_land_channel_finds_nothing() {
    let mut scene = scene_at(None, true, &[(VIEWER, WEST)]);
    let outcome: EnvironmentCapsDeleteOutcome = scene.environment_caps_delete(1);
    assert!(!outcome.found);
    assert!(!outcome.moved);
    assert!(scene.parcels.is_none(), "nothing was installed");
}

/// 2166 and `SendLandUpdateToAvatarsOverMe` 1002-1026: the walk reaches only
/// the root presences over the parcel the delete named. The neighbour stands
/// over the east half of a split region and the delete names the west, so it
/// hears nothing; the region-wide clear Q716 runs is not this row's.
#[test]
fn the_delete_walks_only_the_viewers_over_the_parcel() {
    let text = cell("single");
    let mut scene = scene_at(
        Some(split([Some(text.as_str()), None])),
        true,
        &[(VIEWER, WEST), (NEIGHBOUR, OVER_EAST)],
    );
    let records = record_parcels_by_agent(&mut scene);
    let outcome: EnvironmentCapsDeleteOutcome = scene.environment_caps_delete(1);
    assert!(outcome.found && outcome.moved);
    let sent = records.lock().unwrap();
    let to = |agent: Uuid| sent.iter().filter(|(a, _)| *a == agent).count();
    assert_eq!(to(VIEWER), 1, "the root over local id 1 heard the clear");
    assert_eq!(to(NEIGHBOUR), 0, "the root over local id 2 did not");
    assert_eq!(sent.len(), 1, "no other viewer heard it");
}
