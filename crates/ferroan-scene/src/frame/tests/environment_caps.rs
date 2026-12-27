// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q569f (P5.80f) — the frame half of the two environment capabilities: the
//! three keys `EnvironmentModule`'s two gets resolve to (460-480 and
//! 682-700), the estate flag that gates two of them (475, 694), the parcel
//! clear the delete runs (429-437, through `LandObject.StoreEnvironment`
//! 2152-2168), and the gates the two setters run before the region builds
//! anything — 517-577 for `SetExtEnvironmentSettings`, 729-753 for
//! `SetEnvironmentSettings` — plus the store the first setter's parcel arm
//! reaches at 625.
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

use crate::client_flags::PermissionMode;
use crate::environment_caps::{
    EnvironmentCapsDeleteOutcome, EnvironmentCapsParcel, EnvironmentCapsParcelStore,
    EnvironmentCapsQuery, EnvironmentCapsRegionWrite, EnvironmentCapsWrite,
};
use crate::parcels::ParcelMap;
use crate::viewer_environment::ViewerEnvironment;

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
/// A viewer who owns nothing, administers nothing and holds no group power —
/// the agent 571-574 refuses. Not `NEIGHBOUR`: that one stands over the east
/// half of a split region in the delete's walk, and a second hand-built scene
/// reusing it would read as two different agents in two different places.
const STRANGER: Uuid = Uuid::from_u128(0x569d);
/// The group the write's group-member case seats `VIEWER` in.
const GROUP: Uuid = Uuid::from_u128(0x9569);

/// 512's `int parcel = -1`: the query the region's parse leaves behind when
/// neither `parcelid` nor `trackno` was in the request, which is 552's region
/// arm. `track` is 513's `-1`, the only value a parsed query can carry — 542
/// has already refused every other.
const REGION_QUERY: EnvironmentCapsQuery = EnvironmentCapsQuery::Parsed {
    parcel: -1,
    track: -1,
};
/// The one-parcel cover's local id, which `test_parcel_cover` seeds.
const PARCEL_QUERY: EnvironmentCapsQuery = EnvironmentCapsQuery::Parsed {
    parcel: 1,
    track: -1,
};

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
/// (parcels.rs 230), because 2154's read and 2163's comparison are the two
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

/// [`cover`]'s one-parcel cover with the three fields 571-574's
/// `CanEditParcelProperties` reads set on it. `GenericParcelOwnerPermission`
/// (`PermissionsModule.cs` 1138-1152) answers true for the owner, for a member
/// of a group-owned parcel's group holding the power, and for an administrator,
/// and nothing in a hand-built scene installs an administrator — the map's
/// default answers false — so `owner` and the group pair are the whole of what
/// a test can grant. Owner and group do not touch the geometry, so no second
/// `update_geometry` follows the `replaced`.
fn owned(
    cell: Option<&str>,
    version: i32,
    owner: Uuid,
    group: Uuid,
    group_owned: bool,
) -> Arc<ParcelMap> {
    let map = cover(cell, version);
    let mut parcel = map
        .by_local_id(1)
        .expect("the parcel `cover` seeded")
        .clone();
    parcel.owner = owner;
    parcel.group = group;
    parcel.group_owned = group_owned;
    Arc::new(
        map.replaced(parcel.local_id, parcel)
            .expect("the parcel `cover` seeded"),
    )
}

/// The viewer's login membership map takes `group` at `powers`, the state the
/// region installs at attach and `login_groups` (frame.rs 35582-35587) answers
/// — the map 571's `CanEditParcelProperties` reads through
/// `PermissionsModule.IsGroupMember`. Unlike `ban_enforcement.rs`'s helper of
/// the same name this one carries a power, because 571 asks for one bit and the
/// witness is that bit: `IsGroupMember` is `(held & power) == power`, so a
/// membership holding a neighbouring bit does not admit.
fn member(scene: &mut Scene, agent: Uuid, group: Uuid, powers: u64) {
    scene
        .viewers
        .get_mut(&agent)
        .expect("the viewer `scene_at` seated")
        .link
        .rights
        .groups
        .insert(group, powers);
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

/// 2163's comparison is against the version the method read at 2154 and not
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
        "2154 read `-1` and 2157 wrote `-1`, so 2163 compares equal"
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
/// initialiser's `-1` with a null cell (parcels.rs 230), which the store load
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

/// 517-522 runs ahead of the query block at 524-547 and of the arm at 552-577,
/// so an absent agent answers `Absent` whatever the query carried and whatever
/// the estate answer was. The pin sets `Could not locate your avatar` (520) and
/// `goto Error`s at 521, reaching neither `Failed to decode request` (530, 538)
/// nor `Insufficient estate permissions` (556). The estate answer is swept both
/// ways: `true` would have opened the region arm at 554 and `false` would have
/// refused it there.
#[test]
fn the_write_of_an_absent_agent_answers_absent_before_the_query_and_the_estate() {
    let text = cell("single");
    let scene = scene_at(Some(cover(Some(text.as_str()), 3)), true, &[]);
    for query in [
        EnvironmentCapsQuery::Decode,
        EnvironmentCapsQuery::Track,
        REGION_QUERY,
        PARCEL_QUERY,
    ] {
        for estate in [true, false] {
            let answer = scene.environment_caps_write(VIEWER, query, estate);
            assert!(
                matches!(answer, EnvironmentCapsWrite::Absent),
                "517's null test answers before the query {query:?} and the estate \
                 answer {estate} were read; got {answer:?}"
            );
        }
    }
}

/// 524-547: the region parses the query before either arm runs, and both
/// `Int32.TryParse` failures (528-532 for `parcelid`, 536-540 for `trackno`) and
/// 542-546's unsupported track are refusals. The estate answer is `true`
/// throughout, so what answers is the query's own refusal and not 554's.
#[test]
fn the_write_of_a_query_the_region_could_not_parse_answers_its_own_refusal() {
    let text = cell("single");
    let scene = scene_at(Some(cover(Some(text.as_str()), 3)), true, &[(VIEWER, WEST)]);
    let decode = scene.environment_caps_write(VIEWER, EnvironmentCapsQuery::Decode, true);
    assert!(
        matches!(decode, EnvironmentCapsWrite::Decode),
        "530's `Failed to decode request`; got {decode:?}"
    );
    let track = scene.environment_caps_write(VIEWER, EnvironmentCapsQuery::Track, true);
    assert!(
        matches!(track, EnvironmentCapsWrite::Track),
        "544's `Environment Track not supported`; got {track:?}"
    );
}

/// 552-557: `parcel == -1` takes the region arm, and its
/// `CanIssueEstateCommand(agentID, false)` test is the first thing in it — 554's
/// false answer refuses with `Insufficient estate permissions, settings has not
/// been saved.` and `goto Error`s before 559 reads `m_scene.RegionEnvironment`.
/// The same query with the command admitted opens the arm, and 559-560 leave
/// `VEnv` seeded from the module's raw slot and `lchannel` null, so
/// [`EnvironmentCapsWrite::Open`] answers `region: true` with no cell and 512's
/// `-1` as the local id 617's own test reads as null.
///
/// The parcel the map holds carries a cell here and the region arm still answers
/// `None`: 559 reads the module, not the channel, and the cap layer holds the
/// module's handle and not this frame's map.
#[test]
fn the_region_write_opens_on_the_estate_command_and_carries_no_cell() {
    let text = cell("single");
    let scene = scene_at(Some(cover(Some(text.as_str()), 3)), true, &[(VIEWER, WEST)]);
    let refused = scene.environment_caps_write(VIEWER, REGION_QUERY, false);
    assert!(
        matches!(refused, EnvironmentCapsWrite::Estate),
        "554's false answer; got {refused:?}"
    );

    match scene.environment_caps_write(VIEWER, REGION_QUERY, true) {
        EnvironmentCapsWrite::Open {
            region,
            local_id,
            cell: seed,
        } => {
            assert!(region, "552's `parcel == -1` arm");
            assert_eq!(local_id, -1, "512's initialiser, which 617 reads as null");
            assert!(
                seed.is_none(),
                "559 seeds from the module's slot, which the frame does not answer"
            );
        }
        other => panic!("the estate command was admitted, so 554 passes: {other:?}"),
    }
}

/// 562-577: the parcel arm. 564 resolves the land object, 571 admits its owner,
/// and 576 reads `lchannel.LandData.Environment` — the cell the parcel carries —
/// into `VEnv`, which 587's `VEnv ??= m_DefaultEnv.Clone()` then seeds from. The
/// local id answered is the query's own and not `-1`, because 617 stores against
/// it.
///
/// The cell is run both ways round between the fixture's two, so the read is
/// witnessed as *this* parcel's and not as a default or as another parcel's.
#[test]
fn the_parcel_write_answers_the_owner_and_the_parcel_s_own_cell() {
    let single = cell("single");
    let blend = cell("blend");
    for (text, contrast) in [(&single, &blend), (&blend, &single)] {
        let scene = scene_at(
            Some(owned(Some(text), 3, VIEWER, Uuid::nil(), false)),
            true,
            &[(VIEWER, WEST)],
        );
        match scene.environment_caps_write(VIEWER, PARCEL_QUERY, true) {
            EnvironmentCapsWrite::Open {
                region,
                local_id,
                cell: seed,
            } => {
                assert!(!region, "562's else arm: the query named a parcel");
                assert_eq!(local_id, 1, "the local id 564 resolved");
                let seed = *seed.expect("576 read the cell the parcel carries");
                assert_eq!(
                    seed,
                    ViewerEnvironment::from_osd_string(text).expect("the cell parses"),
                    "576 reads this parcel's cell"
                );
                assert_ne!(
                    seed,
                    ViewerEnvironment::from_osd_string(contrast).expect("the other parses"),
                    "and not the other cell's, so the read is the parcel's own"
                );
            }
            other => panic!("the owner is admitted at 571, so 573 passes: {other:?}"),
        }
    }
}

/// 576's read is **not** gated on `AllowEnvironmentOverride`: 475 and 694 put
/// that flag on the two gets only, and 564's `GetLandObject` carries nothing in
/// front of it. So a parcel whose cell [`Scene::environment_caps_read`] would
/// have refused still answers `Some` here, which is the whole reason
/// [`EnvironmentCapsWrite::Open`] carries a cell at all — 587 seeds `VEnv` from
/// it, and a gate here would store the region's default over a parcel the caller
/// was just allowed to edit at 571. The gate is swept both ways so the
/// divergence is witnessed and not merely absent, and the get above it is read
/// on the same scene so the two answers are compared and not restated.
#[test]
fn the_parcel_write_carries_the_cell_the_estate_flag_would_have_refused() {
    let text = cell("single");
    for allow_override in [true, false] {
        let scene = scene_at(
            Some(owned(Some(text.as_str()), 3, VIEWER, Uuid::nil(), false)),
            allow_override,
            &[(VIEWER, WEST)],
        );
        let gated = scene.environment_caps_read(VIEWER, EnvironmentCapsParcel::Id(1));
        assert_eq!(
            gated.parcel_environment.is_some(),
            allow_override,
            "475 wraps 477's lookup in the flag, so the get follows it"
        );
        match scene.environment_caps_write(VIEWER, PARCEL_QUERY, true) {
            EnvironmentCapsWrite::Open { cell: seed, .. } => assert!(
                seed.is_some(),
                "564 carries no gate, so 576 answers the cell whatever the flag; \
                 flag {allow_override}, got {seed:?}"
            ),
            other => panic!("the owner is admitted at 571: {other:?}"),
        }
    }

    // A parcel with no cell of its own answers `None` on the same arm, which is
    // the state 587's `??=` replaces with `m_DefaultEnv.Clone()`.
    let bare = scene_at(
        Some(owned(None, -1, VIEWER, Uuid::nil(), false)),
        false,
        &[(VIEWER, WEST)],
    );
    match bare.environment_caps_write(VIEWER, PARCEL_QUERY, true) {
        EnvironmentCapsWrite::Open { cell: seed, .. } => assert!(
            seed.is_none(),
            "576 reads the null cell, so 587 seeds from the default"
        ),
        other => panic!("the owner is admitted at 571: {other:?}"),
    }
}

/// 564-568: `GetLandObject(parcel)` answering null, or its `LandData` null, is
/// `Could not locate requested parcel`. The frame's map stands in for the land
/// channel, so a local id past the cover's end and a negative one that is not
/// 552's `-1` both answer it — the latter also witnessing that 552's test is
/// `== -1` and not `< 0`, which is the difference between the region arm and
/// this refusal — and a frame with no map at all is the pin's null channel,
/// which `EnvironmentModule.cs` 144-149 proves one can be.
#[test]
fn the_write_of_a_parcel_the_channel_does_not_hold_answers_parcel() {
    let text = cell("single");
    let scene = scene_at(Some(cover(Some(text.as_str()), 3)), true, &[(VIEWER, WEST)]);
    for local_id in [0, 7, -2] {
        let query = EnvironmentCapsQuery::Parsed {
            parcel: local_id,
            track: -1,
        };
        let answer = scene.environment_caps_write(VIEWER, query, true);
        assert!(
            matches!(answer, EnvironmentCapsWrite::Parcel),
            "local id {local_id} is not in the map, so 565 answers; got {answer:?}"
        );
    }
    let bare = scene_at(None, true, &[(VIEWER, WEST)]);
    let answer = bare.environment_caps_write(VIEWER, PARCEL_QUERY, true);
    assert!(
        matches!(answer, EnvironmentCapsWrite::Parcel),
        "no land channel, so 564 has nothing to answer from; got {answer:?}"
    );
}

/// 571-574 under `PermissionMode::Enforce`:
/// `CanEditParcelProperties(agentID, lchannel, GroupPowers.AllowEnvironment,
/// true)` over `GenericParcelOwnerPermission` (1138-1152). A stranger on someone
/// else's parcel — not the owner at 1140, not a member of a group-owned parcel's
/// group at 1143, and not an administrator at 1149, which no hand-built scene
/// installs because the map's default answers false — is refused with `No
/// permission to change parcel environment`. The owner is admitted.
///
/// The group case is what witnesses the power's *value*: `IsGroupMember` is
/// `(held & power) == power` (539), so bit 46 admits and the bits
/// `LandEjectAndFreeze` (2^32) and `LandDivideJoin` (2^15) occupy do not, and a
/// membership with no power at all does not either.
#[test]
fn the_parcel_write_refuses_a_stranger_and_admits_the_owner_and_bit_46() {
    let text = cell("single");
    let scene = scene_at(
        Some(owned(Some(text.as_str()), 3, STRANGER, Uuid::nil(), false)),
        true,
        &[(VIEWER, WEST)],
    );
    assert_eq!(
        scene.permission_mode,
        PermissionMode::Enforce,
        "571's rule runs only under Enforce; 1408 answers before it otherwise"
    );
    let answer = scene.environment_caps_write(VIEWER, PARCEL_QUERY, true);
    assert!(
        matches!(answer, EnvironmentCapsWrite::Right),
        "573's `No permission to change parcel environment`; got {answer:?}"
    );

    // 1143-1144: a group-owned parcel admits a member holding the power.
    for (powers, admitted) in [
        (crate::parcels::edit::powers::ALLOW_ENVIRONMENT, true),
        (crate::parcels::edit::powers::LAND_EJECT_AND_FREEZE, false),
        (crate::parcels::edit::powers::LAND_DIVIDE_JOIN, false),
        (0, false),
    ] {
        let mut scene = scene_at(
            Some(owned(Some(text.as_str()), 3, STRANGER, GROUP, true)),
            true,
            &[(VIEWER, WEST)],
        );
        member(&mut scene, VIEWER, GROUP, powers);
        let answer = scene.environment_caps_write(VIEWER, PARCEL_QUERY, true);
        assert_eq!(
            matches!(answer, EnvironmentCapsWrite::Open { region: false, .. }),
            admitted,
            "a membership holding {powers} is not bit 46's, so 1143 refuses it; \
             got {answer:?}"
        );
    }
}

/// 735-753, `SetEnvironmentSettings`'s gates. A viewer standing over a parcel
/// with no cell of its own is admitted to 754's body: 749's three disjuncts —
/// the land, its `LandData`, and a `LandData.Environment` — all fail. The
/// viewer is seated over the west half of a split region and the cell is on the
/// east, so the answer is not an accident of a one-parcel cover.
#[test]
fn the_region_write_opens_for_a_viewer_on_a_parcel_with_no_cell() {
    let text = cell("single");
    let scene = scene_at(
        Some(split([None, Some(text.as_str())])),
        true,
        &[(VIEWER, WEST)],
    );
    assert_eq!(
        scene.environment_caps_region_write(VIEWER),
        EnvironmentCapsRegionWrite::Open,
        "749 finds no cell under [64, 64]"
    );
}

/// 735-740: `GetScenePresence(agentID)` and null is a bare 404 — 738 sets the
/// status and 739 `return`s, before the error block at 796 and with
/// `fail_reason` still the empty string 727 initialised. It is the one refusal of
/// the four with no body at all, and it runs after 729-733's estate gate, which
/// is the caller's and has already run by the time this door is asked.
#[test]
fn the_region_write_of_an_absent_viewer_answers_absent() {
    let text = cell("single");
    let scene = scene_at(Some(split([Some(text.as_str()), None])), true, &[]);
    assert_eq!(
        scene.environment_caps_region_write(VIEWER),
        EnvironmentCapsRegionWrite::Absent,
        "736's null test, whatever the parcel under the seat would have held"
    );
}

/// The three states 518's and 736's `sp.IsChildAgent || sp.IsNPC` name over a
/// presence the map does hold, and that the two gets' null test does not carry.
#[derive(Clone, Copy, Debug)]
enum Seat {
    /// A login the arrival has not sampled. `Request::Pose` seats the presence
    /// with its actor down (`frame.rs` 11815-11822), which is the pin's
    /// constructor state — `IsChildAgent = true` at `ScenePresence.cs` 1185 — and
    /// not `MakeRootAgent`'s at 1484, so `CompleteMovement` has not run. This is
    /// the state that tells `Body::is_child` from `child_agent()` alone: the
    /// culled-child flag is still at its `Avatar::new` default and reads root,
    /// while `is_child()`'s `!actor` half reads the child the pin reads.
    Posted,
    /// `MakeChildAgent` (1789): a root presence downgraded after a teleport, the
    /// flag back on and the actor still up, holding the cap URL it was granted
    /// before the downgrade.
    Downgraded,
    /// `AddNpc`'s: `PresenceType.Npc`, which `ScenePresence.cs` 137 turns into
    /// `IsNPC`. A created NPC is a root presence, so this disjunct is not a
    /// consequence of the two above and neither predicate's child half reaches
    /// it.
    Npc,
}

/// A scene with `VIEWER` attached and posed and **not** arrived, so the presence
/// is in the state `Seat::Posted` names. `scene_at` runs `arrive_in` as well,
/// which is `CompleteMovement` and clears the pin's flag.
fn scene_posted(map: Option<Arc<ParcelMap>>) -> Scene {
    let mut scene = bare_scene();
    scene.parcels = map;
    scene.region_info.estate.allow_environment_override = true;
    let (_feed, _open) = open_viewer(&mut scene, VIEWER, true);
    let (reply, _posed) = oneshot::channel();
    assert!(answer(
        Request::Pose {
            agent: VIEWER,
            pose: pose_at(WEST),
            owner: Uuid::nil(),
            reply,
        },
        &mut scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    scene
}

fn seat(scene: &mut Scene, state: Seat) {
    let avatar = scene
        .presences
        .get_mut(&VIEWER)
        .expect("the presence `scene_at` and `scene_posted` seat");
    match state {
        Seat::Posted => {}
        Seat::Downgraded => avatar.body.set_child(true),
        Seat::Npc => avatar.presence = crate::npc::PresenceType::Npc,
    }
}

/// The three states over one scene each. `Seat::Posted` cannot come from
/// `scene_at`, which arrives the viewer and so clears the flag; the other two are
/// applied to an arrived, rooted presence, so neither the child half nor the NPC
/// half of 518 is carried by the other and each disjunct has a state that turns
/// on it alone.
fn seated(state: Seat, map: Option<Arc<ParcelMap>>) -> Scene {
    let mut scene = if matches!(state, Seat::Posted) {
        scene_posted(map)
    } else {
        scene_at(map, true, &[(VIEWER, WEST)])
    };
    seat(&mut scene, state);
    scene
}

/// 517-522 refuses a child agent and an NPC before it reads the query or the
/// estate answer, and 461 and 683 do not: the two gets test the null alone, so
/// all three states read as present to a get and are refused by the setter. That
/// split is the pin's own, and the sweep is over the query and the estate answer
/// both, because 517-522 runs ahead of 524-547 and of 552-557 and the refusal
/// must arrive as `Absent` and not as `Decode`, `Track`, `Estate` or `Open`.
///
/// The cover carries the cell in one pass and no cell in the other, so the cell
/// behind 461 is witnessed as read for the seated state and not as an accident of
/// the map.
#[test]
fn a_child_agent_and_an_npc_are_refused_by_the_extended_setter_and_read_by_both_gets() {
    let text = cell("single");
    for state in [Seat::Posted, Seat::Downgraded, Seat::Npc] {
        for with_cell in [true, false] {
            let map = if with_cell {
                cover(Some(text.as_str()), 3)
            } else {
                cover(None, -1)
            };
            let scene = seated(state, Some(map));

            for query in [
                EnvironmentCapsQuery::Decode,
                EnvironmentCapsQuery::Track,
                REGION_QUERY,
                PARCEL_QUERY,
            ] {
                for estate in [true, false] {
                    let answer = scene.environment_caps_write(VIEWER, query, estate);
                    assert!(
                        matches!(answer, EnvironmentCapsWrite::Absent),
                        "518 refuses {state:?} before the query {query:?} and the estate \
                         answer {estate}; got {answer:?}"
                    );
                }
            }

            let facts = scene.environment_caps_read(VIEWER, EnvironmentCapsParcel::Id(1));
            assert!(!facts.absent, "460 is a null test and 461 admits {state:?}");
            assert_eq!(
                facts.parcel_environment.is_some(),
                with_cell,
                "the cell behind 461 is read for {state:?} and not for the map"
            );
            let settings = scene.environment_caps_read(VIEWER, EnvironmentCapsParcel::Region);
            assert!(
                !settings.absent,
                "682 is a null test and 683 admits {state:?}"
            );
        }
    }
}

/// 735-740 refuses the same three states, and it runs before 748-753's parcel
/// lookup, so the answer is `Absent` and not `Cell` or `Open` whichever the map
/// holds under the seat — including no map at all, where 748 answers null and the
/// settings setter would otherwise open at 754.
#[test]
fn the_settings_setter_refuses_the_three_states_before_the_parcel_lookup() {
    let text = cell("single");
    for state in [Seat::Posted, Seat::Downgraded, Seat::Npc] {
        for map in [
            Some(cover(Some(text.as_str()), 3)),
            Some(cover(None, -1)),
            None,
        ] {
            let scene = seated(state, map);
            assert_eq!(
                scene.environment_caps_region_write(VIEWER),
                EnvironmentCapsRegionWrite::Absent,
                "736 refuses {state:?} whatever the parcel under [64, 64] held"
            );
        }
    }
}

/// 748-753: `GetLandObject(sp.AbsolutePosition.X, sp.AbsolutePosition.Y)`, and a
/// parcel under the viewer carrying a cell is `The parcel where you are has own
/// environment set.` The lookup resolves the presence's own pose, so the answer
/// follows the parcel and the viewer in turn: the cell moved east and the viewer
/// did not, and then the viewer moved and the cell did not.
#[test]
fn the_region_write_refuses_a_viewer_standing_on_a_parcel_with_a_cell() {
    let text = cell("single");
    let west = scene_at(
        Some(split([Some(text.as_str()), None])),
        true,
        &[(VIEWER, WEST)],
    );
    assert_eq!(
        west.environment_caps_region_write(VIEWER),
        EnvironmentCapsRegionWrite::Cell,
        "749 finds the cell under [64, 64] and 751 refuses"
    );

    let east = scene_at(
        Some(split([None, Some(text.as_str())])),
        true,
        &[(VIEWER, WEST)],
    );
    assert_eq!(
        east.environment_caps_region_write(VIEWER),
        EnvironmentCapsRegionWrite::Open,
        "the cell is over local id 2 and the viewer still stands west"
    );

    let moved = scene_at(
        Some(split([Some(text.as_str()), None])),
        true,
        &[(VIEWER, OVER_EAST)],
    );
    assert_eq!(
        moved.environment_caps_region_write(VIEWER),
        EnvironmentCapsRegionWrite::Open,
        "748 reads `sp.AbsolutePosition`, which is now over local id 2"
    );
}

/// 625 and `LandObject.StoreEnvironment` 2152-2168's value half: the version the
/// parcel held is incremented at 2160, written into the environment's own
/// `version` at 2161 before 2162 encodes the cell, compared at 2163, and —
/// unequal — persisted at 2165 and walked at 2166.
///
/// The seed is the fixture's own cell, which records `env_version: 3`, and the
/// parcel holds `3` too, so the `4` the store answers is a version nothing in the
/// input held: a store that dropped 2161's write-back would leave the encoded
/// cell at `3` and the comparison below would fail on it. A second store runs
/// 2160 again over what the first wrote.
#[test]
fn the_store_bumps_the_version_writes_it_into_the_cell_and_runs_the_row_and_the_walk() {
    let text = cell("single");
    let mut scene = scene_at(Some(cover(Some(text.as_str()), 3)), true, &[(VIEWER, WEST)]);
    let records = record_parcels_by_agent(&mut scene);
    let seed = ViewerEnvironment::from_osd_string(text.as_str()).expect("the fixture's cell");
    assert_eq!(
        seed.version, 3,
        "the cell the rig recorded carries the version"
    );

    let outcome: EnvironmentCapsParcelStore = scene.environment_caps_store_parcel(1, seed.clone());
    assert_eq!(
        outcome,
        EnvironmentCapsParcelStore {
            found: true,
            moved: true,
        },
        "2160's `++` over 3 writes a version 2154 did not hold, so 2163 compares \
         unequal"
    );

    let parcel = scene
        .parcels
        .as_ref()
        .and_then(|map| map.by_local_id(1))
        .expect("the stored parcel")
        .clone();
    assert_eq!(parcel.environment_version, 4, "2160's `++`");
    let stored = parcel.environment.expect("2155 assigned the cell");
    let parsed = ViewerEnvironment::from_osd_string(&stored).expect("the stored cell parses");
    assert_eq!(
        parsed.version, 4,
        "2161's write-back is inside the encoded cell"
    );
    // 2161 assigns the object and 2162 encodes it, so the stored text is the
    // seed's own encoding with the version in it. That is compared as text and
    // not as a re-parsed object, because `ViewerSky.cs` 335 reads the second
    // element of `absorption_config` into `abscoefA` again and a cell carrying
    // sky frames is therefore not a fixed point of its own text form — the
    // asymmetry `viewer_environment.rs`'s own replay test records, and not one
    // this row may smooth over.
    let mut expected = seed.clone();
    expected.version = 4;
    assert_eq!(
        stored,
        expected.to_osd_string(),
        "2161 wrote the version into the object and 2162 encoded it"
    );

    // 2165's persist leaves the queue inside `queue_land_write`, so the witness
    // is the message off the hold channel and not the list's length, as the
    // delete's own test records.
    let queued = take_queued(&mut scene).expect("2165's `UpdateLandObject` queues the store");
    let land = queued.land.expect("the row the store persists");
    assert_eq!(land.parcel.local_id, 1, "the one parcel the store names");
    assert_eq!(land.parcel.environment_version, 4, "2160's version, stored");
    let row = land.parcel.environment.expect("the row carries the cell");
    assert_eq!(
        ViewerEnvironment::from_osd_string(&row)
            .expect("the row's cell parses")
            .version,
        4,
        "the row and the map hold the same version"
    );
    assert!(take_queued(&mut scene).is_none(), "one store, not two");
    assert_eq!(
        records.lock().unwrap().len(),
        1,
        "2166's walk sent the one viewer standing over the parcel"
    );

    let again: EnvironmentCapsParcelStore = scene.environment_caps_store_parcel(1, seed);
    assert_eq!(
        again,
        EnvironmentCapsParcelStore {
            found: true,
            moved: true,
        },
        "a value cell always moves, so 2163 has no false branch here"
    );
    let parcel = scene
        .parcels
        .as_ref()
        .and_then(|map| map.by_local_id(1))
        .expect("the stored parcel")
        .clone();
    assert_eq!(parcel.environment_version, 5, "the second `++` runs over 4");
}

/// 565's test again at the store. The region only reaches 625 after
/// [`EnvironmentCapsWrite::Open`] answered, so a parcel the map does not hold is
/// still 565's null — nothing stored, and neither 2165 nor 2166 run — and a frame
/// with no land channel at all is the same null.
#[test]
fn the_store_of_a_parcel_the_channel_does_not_hold_finds_nothing() {
    let text = cell("single");
    let mut scene = scene_at(Some(cover(Some(text.as_str()), 3)), true, &[(VIEWER, WEST)]);
    let records = record_parcels_by_agent(&mut scene);
    let seed = ViewerEnvironment::from_osd_string(text.as_str()).expect("the fixture's cell");
    let outcome: EnvironmentCapsParcelStore = scene.environment_caps_store_parcel(7, seed.clone());
    assert_eq!(
        outcome,
        EnvironmentCapsParcelStore {
            found: false,
            moved: false,
        },
        "local id 7 is not in the map"
    );
    assert!(scene.land_queue.pending.is_empty());
    assert!(records.lock().unwrap().is_empty());
    let parcel = scene
        .parcels
        .as_ref()
        .and_then(|map| map.by_local_id(1))
        .expect("the seeded parcel")
        .clone();
    assert_eq!(
        parcel.environment_version, 3,
        "no land object, so nothing was stored"
    );

    let mut bare = scene_at(None, true, &[(VIEWER, WEST)]);
    let outcome = bare.environment_caps_store_parcel(1, seed);
    assert!(!outcome.found && !outcome.moved);
    assert!(bare.parcels.is_none(), "nothing was installed");
}
