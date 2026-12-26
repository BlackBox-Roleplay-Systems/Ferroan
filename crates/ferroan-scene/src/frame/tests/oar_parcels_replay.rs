// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q221, row P2.0e4.6b: an OAR load's parcels through the frame's own request,
//! against the recording the pin's land channel made of the same archive.
//!
//! Every expectation is the pin's own, under `install` in
//! `fixtures/oar-parcels/parcels.json`, recorded by `tools/oar-parcels-oracle`
//! running `LandChannel.Clear` (`ArchiveReadRequest.cs` 1012,
//! `LandManagementModule.cs` 874-897) and the handler
//! `TriggerIncomingLandDataFromStorage` raises there,
//! `EventManagerOnIncomingLandDataFromStorage` (1905-1984), over a second region
//! seeded with the parcels the first held, at the revision the fixture names.
//!
//! The map an install leaves is
//! `crate::parcels::oar::tests::every_install_matches_pin8`'s: the grid, every
//! recorded field of every installed parcel and the D80 departures. This file
//! does not repeat that. What it owns is the frame half — that the two land
//! events reach the writer in the pin's order, that a viewer standing in the
//! region hears the new About Land without logging in again, that the rows a
//! restart reads back are the parcels the pin's region holds, and that the
//! store drain offers only the room `region.land-stores` leaves.

use super::*;

use std::collections::{HashMap, HashSet};
use std::future::Future;

use base64::Engine;
use serde_json::Value;

use crate::oar_owners::{OwnerLookups, OwnerOptions, OwnerResolver};
use crate::parcels::{Parcel, ParcelLoad, ParcelOptions, load_parcels};

/// The pin's recording, the same file `parcels/oar/tests.rs` reads.
const FIXTURE: &str = include_str!("../../../../../fixtures/oar-parcels/parcels.json");

/// The region the restart test writes into: a uuid the persist fixture's own
/// store carries no row for, so what comes back is what this test put there.
const RESTARTED: Uuid = Uuid::from_u128(0x221);

fn fixture() -> Value {
    serde_json::from_str(FIXTURE).expect("the recorded fixture reads")
}

/// One case by the name the oracle gave it.
fn named_case(fixture: &Value, name: &str) -> Value {
    fixture["cases"]
        .as_array()
        .expect("the fixture carries cases")
        .iter()
        .find(|case| case["input"]["name"] == *name)
        .unwrap_or_else(|| panic!("the fixture has no case named {name}"))
        .clone()
}

fn parse_id(value: &Value, field: &str) -> Uuid {
    let text = value[field]
        .as_str()
        .unwrap_or_else(|| panic!("{field} is not text: {value}"));
    Uuid::parse_str(text).unwrap_or_else(|error| panic!("{text} is not a uuid: {error}"))
}

/// A bare string, as the fixture's uuid lists hold them.
fn listed(fixture: &Value, field: &str) -> Vec<Uuid> {
    fixture[field]
        .as_array()
        .unwrap_or_else(|| panic!("the fixture names {}", &field[1..]))
        .iter()
        .map(|value| {
            Uuid::parse_str(value.as_str().expect("a uuid list holds text"))
                .expect("the fixture's uuid lists parse")
        })
        .collect()
}

fn text<'a>(value: &'a Value, field: &str) -> &'a str {
    value[field]
        .as_str()
        .unwrap_or_else(|| panic!("{field} is not text: {value}"))
}

fn number(value: &Value, field: &str) -> i64 {
    let entry = &value[field];
    entry
        .as_i64()
        .or_else(|| entry.as_u64().and_then(|entry| i64::try_from(entry).ok()))
        .unwrap_or_else(|| panic!("{field} is not a number: {value}"))
}

/// A recorded field that is a fraction rather than a count, which
/// [`number`] cannot read: `passHours` arrives as 1.5 and `as_i64` on it is
/// None.
fn fraction(value: &Value, field: &str) -> f32 {
    value[field]
        .as_f64()
        .unwrap_or_else(|| panic!("{field} is not a number: {value}")) as f32
}
fn number_at(items: &[Value], at: usize) -> u64 {
    items[at]
        .as_u64()
        .unwrap_or_else(|| panic!("a run holds numbers: {items:?}"))
}

fn truth(value: &Value, field: &str) -> bool {
    value[field]
        .as_bool()
        .unwrap_or_else(|| panic!("{field} is not a boolean"))
}

fn array(value: &Value) -> &[Value] {
    value.as_array().expect("the fixture records an array")
}

fn triple(items: &[Value]) -> [f32; 3] {
    let mut out = [0.0f32; 3];
    for (slot, item) in out.iter_mut().zip(items) {
        *slot = item.as_f64().expect("a triple is numbers") as f32;
    }
    out
}

/// The ids the fixture spells out: the parcel files' own and the parcels the
/// region held. Everything else is a `LandData` the pin generated, whose uuid
/// `LandData`'s constructor makes fresh on every run and the verifier would
/// therefore refuse, so the oracle records the word `random` for it.
fn known(fixture: &Value) -> HashSet<Uuid> {
    let mut known: HashSet<Uuid> = fixture["fileIds"]
        .as_object()
        .expect("the fixture names its file ids")
        .values()
        .filter_map(|value| Uuid::parse_str(value.as_str()?).ok())
        .collect();
    known.extend(rows(fixture).iter().map(|row| row.id));
    known
}

/// A uuid the way the fixture spells it.
fn spelled(value: Uuid, known: &HashSet<Uuid>) -> String {
    if known.contains(&value) {
        value.to_string()
    } else {
        "random".to_owned()
    }
}

/// The grid the fixture's own accounts live on. `LoadParcels` asks whether each
/// owner and each group exists and drops a parcel whose owner is a stranger or
/// whose group the grid does not know, which is what the fixture's `stranger`
/// and `unknown-group-owned` files record.
struct Grid {
    users: HashSet<Uuid>,
    groups: Option<HashSet<Uuid>>,
}

impl OwnerLookups for Grid {
    fn user_exists(&mut self, target: Uuid) -> impl Future<Output = bool> + Send {
        let exists = self.users.contains(&target);
        async move { exists }
    }

    fn group_exists(&mut self, target: Uuid) -> impl Future<Output = bool> + Send {
        let exists = self
            .groups
            .as_ref()
            .is_some_and(|groups| groups.contains(&target));
        async move { exists }
    }

    async fn alias_user(&mut self, _alias: Uuid) -> Option<Uuid> {
        panic!("LoadParcels never asks for an alias")
    }

    fn add_creator_user(&mut self, _id: Uuid, _creator_data: &str) {
        panic!("LoadParcels never adds a creator")
    }
}

fn estate(fixture: &Value, input: &Value) -> Uuid {
    let owner = parse_id(fixture, "estateOwner");
    if truth(input, "zeroEstateOwner") {
        Uuid::nil()
    } else {
        owner
    }
}

fn side(input: &Value) -> u32 {
    u32::try_from(number(input, "regionSize")).expect("a region size fits a u32")
}

/// The fixture's old parcels as the rows [`crate::parcels::seeded_region`]
/// takes, so the region this test starts from is the one the pin's own install
/// leg seeded.
fn rows(fixture: &Value) -> Vec<crate::parcels::StoredRow> {
    fixture["existing"]
        .as_array()
        .expect("the fixture records the parcels the region held")
        .iter()
        .map(|row| crate::parcels::StoredRow {
            id: parse_id(row, "globalId"),
            local_id: i32::try_from(number(row, "localId")).expect("a local id fits an i32"),
            name: text(row, "name").to_owned(),
            owner: parse_id(row, "ownerId"),
            bitmap: base64::engine::general_purpose::STANDARD
                .decode(text(row, "bitmap"))
                .expect("the recorded bitmap is base64"),
        })
        .collect()
}

/// Whether the case hands the load its old parcels at all: `merge` and
/// `merge-no-land` do, and the rest leave the region's own out of the load.
fn hands_existing(input: &Value) -> bool {
    !input["existing"].is_null()
}

/// The map the region starts from. [`crate::parcels::seeded_region`] refuses an
/// overlap the way `AddLandObject` does (`LandManagementModule.cs` 769-793), so
/// the row that overlaps one already seeded is not in the map and `Clear` does
/// not remove it: that is the seed the pin's own leg records.
fn starting(fixture: &Value, input: &Value) -> crate::parcels::ParcelMap {
    let held = hands_existing(input).then(|| rows(fixture));
    crate::parcels::seeded_region(
        [side(input); 2],
        estate(fixture, input),
        held.as_deref().unwrap_or_default(),
    )
}

fn options(fixture: &Value, input: &Value) -> ParcelOptions {
    let mut options = ParcelOptions::new([side(input); 2], estate(fixture, input));
    options.merge = truth(input, "merge");
    options.merge_parcels = truth(input, "mergeParcels");
    options.displacement = input["displacement"]
        .as_array()
        .map_or([0.0; 3], |items| triple(items));
    options.rotation = input["rotation"]
        .as_f64()
        .expect("a case records a rotation") as f32;
    if input["boundingOrigin"].is_array() {
        options = options.bounding_origin(triple(array(&input["boundingOrigin"])));
    }
    if input["boundingSize"].is_array() {
        options = options.bounding_size(triple(array(&input["boundingSize"])));
    }
    options
}

/// One case's archive through the pin's `LoadParcels`, off this thread as the
/// region runs it: the archive is read and resolved before the frame is asked
/// to install anything.
async fn load_archive(fixture: &Value, input: &Value) -> ParcelLoad {
    let users: HashSet<Uuid> = listed(fixture, "users").into_iter().collect();
    let groups =
        truth(input, "groupsModule").then(|| listed(fixture, "groups").into_iter().collect());
    let mut resolver =
        OwnerResolver::new(Grid { users, groups }, OwnerOptions::new(None, Uuid::nil()));
    let files: Vec<&[u8]> = input["files"]
        .as_array()
        .expect("a case names its files")
        .iter()
        .map(|value| {
            let name = value.as_str().expect("a file is a name");
            fixture["files"][name]
                .as_str()
                .unwrap_or_else(|| panic!("the fixture has no file named {name}"))
                .as_bytes()
        })
        .collect();
    let existing = if hands_existing(input) {
        crate::parcels::stored_parcels(&rows(fixture))
    } else {
        Vec::new()
    };
    let result = load_parcels(&mut resolver, &files, existing, &options(fixture, input)).await;
    result.unwrap_or_else(|error| panic!("{}: {error}", text(input, "name")))
}

/// The install through the frame's own request arm — the path Q384's console
/// command takes — and its answer.
fn install(scene: &mut Scene, load: ParcelLoad) -> OarParcelApplied {
    let (reply, mut done) = oneshot::channel();
    assert!(answer(
        Request::OarParcelsInstall { load, reply },
        scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    // The frame answers inside `answer`, on the same call: the dispatch arm is
    // synchronous and sends the reply before it returns, so the answer is
    // already there and no await is needed to collect it.
    done.try_recv().expect("the frame answered the install")
}

/// Every message the writer takes, in order. The channel is four deep, so a
/// load with more stores than that leaves its tail on the frame's pending list;
/// draining a message and flushing again is the frame loop's own rhythm.
fn drain(scene: &mut Scene) -> Vec<crate::persist::QueuedBackup> {
    let mut out = Vec::new();
    loop {
        scene.flush_pending_land();
        let Some(message) = take_queued(scene) else {
            return out;
        };
        out.push(message);
    }
}

/// The land events the messages carry, spelled the way the fixture spells them.
/// A message's removals run before its store, which is `write_land`'s order in
/// `ferroan-region`.
fn events(messages: &[crate::persist::QueuedBackup], known: &HashSet<Uuid>) -> Vec<String> {
    let mut out = Vec::new();
    for message in messages {
        for removed in &message.removals {
            out.push(format!("removed:{}", spelled(*removed, known)));
        }
        if let Some(land) = &message.land {
            out.push(format!("added:{}", spelled(land.parcel.id, known)));
        }
    }
    out
}

/// The install record one case carries. A load that never reached `Clear` has
/// no install to compare against and [`named_case`] has already said which one
/// it is.
fn install_record(case: &Value) -> &Value {
    let record = &case["expected"]["install"];
    assert!(
        !record.is_null(),
        "{}: the pin never reached Clear, so there is no install to compare",
        text(&case["input"], "name")
    );
    record
}

fn recorded_events(case: &Value) -> Vec<String> {
    install_record(case)["events"]
        .as_array()
        .expect("the pin records its land events")
        .iter()
        .map(|event| event.as_str().expect("an event is text").to_owned())
        .collect()
}

fn recorded_parcels(case: &Value) -> &[Value] {
    install_record(case)["parcels"]
        .as_array()
        .expect("the pin records the parcels its region holds")
}

fn count(events: &[String], kind: &str) -> usize {
    events
        .iter()
        .filter(|event| event.starts_with(kind))
        .count()
}

/// `m_landIDList` run-length decoded back to one cell: the local id at (x, y) in
/// 4 m cells, the runs laid row by row from the south west. `ParcelMap::cells`
/// is indexed `y * width + x`, which is the pin's `grid[x, y]` read y-outer and
/// x-inner, so the two are the same walk.
fn cell_at(grid: &[Value], width: usize, x: usize, y: usize) -> i32 {
    let mut index = y * width + x;
    for run in grid {
        let items = run.as_array().expect("a run is a pair");
        let id = i32::try_from(number_at(items, 0)).expect("a local id fits an i32");
        let length = usize::try_from(number_at(items, 1)).expect("a run's length fits");
        if index < length {
            return id;
        }
        index -= length;
    }
    panic!("the recorded runs do not cover cell {x},{y}");
}

/// Q221: a replacing load clears the parcels the region held and installs the
/// archive's, and both of the pin's events reach the writer — one removal per
/// parcel `Clear` removed (890-895) and one store per parcel the handler
/// added (1974-1978), the removals first.
///
/// `replace-over-held` and `merge` are the same archive over the same held
/// parcels with the two merge flags apart, so this pair is what separates
/// 1011-1026's two branches. Here `domerge` is false: the archive's parcels
/// keep the GlobalIDs they came in with, no old parcel is subtracted from, and
/// the load keeps none of them — which is the assertion the merge test does not
/// make and this one can.
#[tokio::test]
async fn a_replacing_load_clears_the_old_parcels_and_the_events_reach_the_writer() {
    let fixture = fixture();
    let case = named_case(&fixture, "replace-over-held");
    let input = &case["input"];
    assert!(
        !truth(install_record(&case), "setupDefaultParcel"),
        "the archive held land parcels, so Clear sets no default up"
    );
    let load = load_archive(&fixture, input).await;
    let map = starting(&fixture, input);
    let held: Vec<Uuid> = map.parcels().iter().map(|parcel| parcel.id).collect();
    assert_eq!(
        held.len(),
        2,
        "the seed refuses the row that overlaps one it already holds, as AddLandObject does"
    );
    let mut scene = scene_with(&Arc::new(map));
    let known = known(&fixture);

    let applied = install(&mut scene, load);
    let messages = drain(&mut scene);
    let recorded = recorded_events(&case);
    assert_eq!(
        events(&messages, &known),
        recorded,
        "the frame's events are the pin's, in the pin's order"
    );
    assert_eq!(
        applied,
        OarParcelApplied {
            installed: recorded_parcels(&case).len(),
            removed: held.len(),
        },
        "one removal per parcel Clear collected, one store per parcel the install added"
    );
    assert_eq!(
        held.len(),
        count(&recorded, "removed:"),
        "and the pin removed exactly the parcels this region held"
    );
    let stored: Vec<Uuid> = messages
        .iter()
        .filter_map(|message| message.land.as_ref())
        .map(|land| land.parcel.id)
        .collect();
    assert!(
        !stored.iter().any(|id| held.contains(id)),
        "and a replace stores nothing the region held before the load: it keeps no parcel"
    );
    assert_eq!(
        scene
            .parcels
            .as_ref()
            .expect("the scene holds a map")
            .parcels()
            .len(),
        recorded_parcels(&case).len(),
        "the region holds as many parcels as the pin's region does"
    );
}

/// Q221: a merging load keeps the old parcels, as 1014-1026 does — the
/// archive's and then the region's own, handed to
/// `TriggerIncomingLandDataFromStorage` at 1028. A kept parcel's `GlobalID` is
/// therefore in both event lists: `Clear` removes every old parcel and the
/// trigger adds the kept ones back, so the row is deleted and stored again and
/// `write_land`'s removals-before-store leaves it standing.
#[tokio::test]
async fn a_merging_load_keeps_the_old_parcels() {
    let fixture = fixture();
    let case = named_case(&fixture, "merge");
    let input = &case["input"];
    let load = load_archive(&fixture, input).await;
    let map = starting(&fixture, input);
    let held: Vec<Uuid> = map.parcels().iter().map(|parcel| parcel.id).collect();
    assert_eq!(
        held.len(),
        2,
        "the seed refuses the row that overlaps one it already holds, as AddLandObject does"
    );
    let mut scene = scene_with(&Arc::new(map));
    let known = known(&fixture);

    let applied = install(&mut scene, load);
    let messages = drain(&mut scene);
    let recorded = recorded_events(&case);
    assert_eq!(
        events(&messages, &known),
        recorded,
        "the merge's removals lead and its adds follow, archive's and kept alike"
    );
    assert_eq!(
        applied,
        OarParcelApplied {
            installed: recorded_parcels(&case).len(),
            removed: held.len(),
        },
        "the kept ones are installed and the old ones removed"
    );
    let removals: Vec<Uuid> = messages
        .iter()
        .flat_map(|message| message.removals.iter().copied())
        .collect();
    let stores: Vec<Uuid> = messages
        .iter()
        .filter_map(|message| message.land.as_ref())
        .map(|land| land.parcel.id)
        .collect();
    let both: Vec<&Uuid> = removals
        .iter()
        .filter(|removed| stores.contains(removed))
        .collect();
    assert_eq!(
        both.len(),
        1,
        "exactly one parcel is both removed and stored: the one the merge kept"
    );
    assert!(
        held.contains(both[0]),
        "and it is a parcel the region held before the load"
    );
    let kept = recorded_parcels(&case)
        .iter()
        .find(|parcel| parcel["name"] == "South strip")
        .expect("the merge keeps the fixture's south strip");
    assert_eq!(
        *both[0],
        parse_id(kept, "globalId"),
        "which is the parcel the pin's own install record names as kept"
    );
}

/// Q221, the order `Clear` keeps and the parcel join does not.
/// `CreateDefaultParcel` (888) ends in `AddLandObject`'s
/// `TriggerLandObjectAdded` (825), which `Scene.cs` 953 stores, so the default
/// parcel `Clear` sets up is written **before** the removal loop at 890-895
/// runs; `setupDefaultParcel` is true exactly when the archive held no land
/// parcel (1011), which leaves the map holding that parcel and nothing else —
/// every kept one is refused as an overlap (769-793), the gap the pin's own
/// record shows between `offered` and its adds.
#[tokio::test]
async fn a_load_with_no_archive_parcels_stores_the_default_before_it_removes() {
    let fixture = fixture();
    let case = named_case(&fixture, "merge-no-land");
    let input = &case["input"];
    assert!(
        truth(install_record(&case), "setupDefaultParcel"),
        "the archive held no land parcel, so Clear sets the default one up"
    );
    let load = load_archive(&fixture, input).await;
    let mut scene = scene_with(&Arc::new(starting(&fixture, input)));
    let known = known(&fixture);

    let applied = install(&mut scene, load);
    let messages = drain(&mut scene);
    let recorded = recorded_events(&case);
    assert_eq!(
        recorded.first().map(String::as_str),
        Some("added:random"),
        "the pin's own recording puts the default parcel's add first"
    );
    assert_eq!(
        events(&messages, &known),
        recorded,
        "and so does the frame's: the default parcel's store precedes the removals"
    );
    assert_eq!(
        applied,
        OarParcelApplied {
            installed: 1,
            removed: 2,
        },
        "the region ends holding the one parcel Clear set up"
    );
    let first = messages.first().expect("the store goes out first");
    assert!(
        first.land.is_some() && first.removals.is_empty(),
        "the first message carries the default parcel and no removal"
    );
    let second = messages.get(1).expect("the removals follow");
    assert!(
        second.land.is_none() && second.removals.len() == 2,
        "the second carries the two removals and no store"
    );
}

/// Q221: an archive with no parcels in it. Two of them — a file list that is
/// empty, which the pin answers before it reaches `Clear` (886-890) and so
/// leaves the region's parcels alone, and a parcel file holding no `LandData`,
/// which reaches `Clear` with `setupDefaultParcel` true and installs the one
/// whole-region parcel.
#[tokio::test]
async fn an_archive_with_no_parcels_installs_nothing_or_only_the_default() {
    let fixture = fixture();

    let case = named_case(&fixture, "no-parcels");
    let input = &case["input"];
    assert!(
        case["expected"]["install"].is_null(),
        "the pin never reached Clear for an empty file list"
    );
    let load = load_archive(&fixture, input).await;
    assert!(
        matches!(load, ParcelLoad::Unchanged),
        "so Ferroan's load answers Unchanged and the frame installs nothing"
    );
    // The case's own region holds no parcels, so it is seeded with the
    // fixture's old parcels here: the claim is that a load with no parcels
    // leaves whatever the region held alone, and a bare map would make that
    // trivial. The pin's `null` is what licenses expecting it.
    let mut scene = scene_with(&Arc::new(crate::parcels::seeded_region(
        [side(input); 2],
        estate(&fixture, input),
        &rows(&fixture),
    )));
    let before = Arc::clone(scene.parcels.as_ref().expect("the scene holds a map"));
    assert!(
        !before.parcels().is_empty(),
        "the region holds parcels to leave alone"
    );

    let applied = install(&mut scene, load);
    assert_eq!(
        applied,
        OarParcelApplied::default(),
        "nothing installed and nothing removed"
    );
    let after = Arc::clone(scene.parcels.as_ref().expect("the scene holds a map"));
    assert!(
        Arc::ptr_eq(&before, &after),
        "the pin ran no Clear, so the frame never replaced the map"
    );
    assert!(
        drain(&mut scene).is_empty(),
        "and the writer is asked for nothing"
    );

    let case = named_case(&fixture, "no-land");
    let input = &case["input"];
    let load = load_archive(&fixture, input).await;
    let mut scene = scene_with(&Arc::new(starting(&fixture, input)));
    let applied = install(&mut scene, load);
    assert_eq!(
        applied,
        OarParcelApplied {
            installed: recorded_parcels(&case).len(),
            removed: 0,
        },
        "a parcel file holding no LandData still installs the default"
    );
    assert_eq!(
        events(&drain(&mut scene), &known(&fixture)),
        recorded_events(&case),
        "and fires the one add the pin fired"
    );
}

/// Q221 at the region size the fixture's own 512 m case names: the
/// auto-create remainder is sized from the grid the region holds, and the areas
/// the install leaves sum to the region's square metres.
#[tokio::test]
async fn a_512_m_region_installs_its_parcels() {
    let fixture = fixture();
    let case = named_case(&fixture, "region-512");
    let input = &case["input"];
    assert_eq!(
        number(input, "regionSize"),
        512,
        "the case is the 512 m one"
    );
    let load = load_archive(&fixture, input).await;
    let mut scene = scene_with(&Arc::new(starting(&fixture, input)));
    let known = known(&fixture);

    let applied = install(&mut scene, load);
    assert_eq!(
        events(&drain(&mut scene), &known),
        recorded_events(&case),
        "the 512 m install fires the pin's events in the pin's order"
    );
    assert_eq!(
        applied,
        OarParcelApplied {
            installed: recorded_parcels(&case).len(),
            removed: 0,
        }
    );
    let installed = scene.parcels.as_ref().expect("the scene holds a map");
    let area: i64 = installed
        .parcels()
        .iter()
        .map(|parcel| i64::from(parcel.area))
        .sum();
    let side = number(input, "regionSize");
    assert_eq!(
        area,
        side * side,
        "the parcels tile the 512 m region, remainder included"
    );
}

/// Q221, what must work third: a viewer standing in the region sees the new
/// borders and the new About Land without logging in again. The pin's tail is
/// `foreach (ILandObject lo in AllParcels())
///     lo.SendLandUpdateToAvatarsOverMe();` (1982-1983) — every parcel in the
/// new map, and the viewer over it hears that one's properties.
#[tokio::test]
async fn a_viewer_in_the_region_hears_the_new_about_land_without_logging_in_again() {
    let fixture = fixture();
    let case = named_case(&fixture, "default");
    let input = &case["input"];
    let load = load_archive(&fixture, input).await;
    let mut scene = scene_with(&Arc::new(starting(&fixture, input)));
    let sent = record_parcels_by_agent(&mut scene);
    let viewer = Uuid::from_u128(221);
    let (_feed, _circuit) = open_viewer_flags(&mut scene, viewer, true, 1 << 7);
    let stand = [64.0f32, 64.0, 25.0];
    arrive_in(&mut scene, viewer, stand);
    // What the arrival itself sent is not this test's subject.
    sent.lock().expect("the record is not poisoned").clear();

    // The parcel the pin's grid puts under those feet, and the row it recorded
    // for it: the viewer must hear that one and not another.
    let width = usize::try_from(number(input, "regionSize")).expect("a region size fits") / 4;
    let cell = [stand[0] as usize / 4, stand[1] as usize / 4];
    let local_id = cell_at(
        install_record(&case)["grid"]
            .as_array()
            .expect("the pin records its cell map"),
        width,
        cell[0],
        cell[1],
    );
    let pin = recorded_parcels(&case)
        .iter()
        .find(|parcel| number(parcel, "localId") == i64::from(local_id))
        .unwrap_or_else(|| panic!("the pin recorded no parcel at local id {local_id}"));

    install(&mut scene, load);

    let heard: Vec<String> = sent
        .lock()
        .expect("the record is not poisoned")
        .iter()
        .filter(|(to, _)| *to == viewer)
        .map(|(_, element)| String::from_utf8_lossy(element).into_owned())
        .collect();
    assert_eq!(
        heard.len(),
        1,
        "the viewer hears the parcel over its feet once and no other"
    );
    let escaped = text(pin, "name")
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    for needle in [
        format!("<key>LocalID</key><integer>{local_id}</integer>"),
        format!("<key>Area</key><integer>{}", number(pin, "area")),
        format!("<key>Name</key><string>{escaped}</string>"),
    ] {
        assert!(
            heard[0].contains(&needle),
            "the viewer hears the pin's own figures: {needle} was not in {}",
            heard[0]
        );
    }
}

/// The fields a restarted row owes, which is what the item asks for: owner,
/// group, access lists, media, flags and bitmap, beside the name, the
/// description, the two areas that say which parcel it is and the sale and
/// auction group the archive's own parcel carries.
fn assert_restored(got: &Parcel, pin: &Value) {
    let name = text(pin, "name");
    assert_eq!(got.name, name, "{name}: the name");
    assert_eq!(
        got.description,
        text(pin, "description"),
        "{name}: the description"
    );
    assert_eq!(got.owner, parse_id(pin, "ownerId"), "{name}: the owner");
    assert_eq!(got.group, parse_id(pin, "groupId"), "{name}: the group");
    assert_eq!(
        got.group_owned,
        truth(pin, "isGroupOwned"),
        "{name}: group owned"
    );
    assert_eq!(
        got.area,
        i32::try_from(number(pin, "area")).expect("an area fits"),
        "{name}: the area"
    );
    assert_eq!(
        got.simwide_area,
        i32::try_from(number(pin, "simwideArea")).expect("an area fits"),
        "{name}: the simwide area"
    );
    assert_eq!(
        got.flags,
        u32::try_from(number(pin, "flags")).expect("flags fit a u32"),
        "{name}: the flags"
    );
    assert_eq!(
        got.media_type,
        text(pin, "mediaType"),
        "{name}: the media type"
    );
    assert_eq!(
        got.media_description,
        text(pin, "mediaDescription"),
        "{name}: the media description"
    );
    assert_eq!(
        got.media_size,
        [
            i32::try_from(number(pin, "mediaWidth")).expect("a width fits"),
            i32::try_from(number(pin, "mediaHeight")).expect("a height fits"),
        ],
        "{name}: the media size"
    );
    assert_eq!(
        got.media_loop,
        truth(pin, "mediaLoop"),
        "{name}: the media loop"
    );
    assert_eq!(
        got.media_url,
        text(pin, "mediaUrl"),
        "{name}: the media url"
    );
    assert_eq!(
        &*got.music_url,
        text(pin, "musicUrl"),
        "{name}: the music url"
    );
    assert_eq!(
        got.media_auto_scale,
        u8::try_from(number(pin, "mediaAutoScale")).expect("a scale fits"),
        "{name}: the media auto scale"
    );
    assert_eq!(
        got.media_id,
        parse_id(pin, "mediaId"),
        "{name}: the media id"
    );
    assert_eq!(
        got.obscure_media,
        truth(pin, "obscureMedia"),
        "{name}: obscure media"
    );
    assert_eq!(
        got.obscure_music,
        truth(pin, "obscureMusic"),
        "{name}: obscure music"
    );
    // The sale and auction group, because the row's columns carry them and the
    // archive's own parcel does: `local` arrives for sale with an auction id and
    // an authorised buyer, and nothing on the load path touches any of it —
    // `IncomingLandObjectFromStorage` (1986-1992) hands the `LandData` to
    // `AddLandObject` whole, and the clearing at 1744, 1766 and 1794 belongs to
    // the god force-owner, abandon and reclaim handlers and not to this one.
    // `every_install_matches_pin8` compares every field the oracle records,
    // these five of them in the map; what is here is the store round trip.
    assert_eq!(
        got.auction,
        u32::try_from(number(pin, "auctionId")).expect("an auction id fits"),
        "{name}: the auction id"
    );
    assert_eq!(
        got.sale_price,
        i32::try_from(number(pin, "salePrice")).expect("a sale price fits"),
        "{name}: the sale price"
    );
    assert_eq!(
        got.pass_price,
        i32::try_from(number(pin, "passPrice")).expect("a pass price fits"),
        "{name}: the pass price"
    );
    assert_eq!(
        got.pass_hours,
        fraction(pin, "passHours"),
        "{name}: the pass hours"
    );
    assert_eq!(
        got.auth_buyer,
        parse_id(pin, "authBuyerId"),
        "{name}: the authorised buyer"
    );
    let want: Vec<(Uuid, u32, i32)> = pin["access"]
        .as_array()
        .unwrap_or_else(|| panic!("{name}: the pin records an access list"))
        .iter()
        .map(|entry| {
            (
                parse_id(entry, "agentId"),
                u32::try_from(number(entry, "flags")).expect("flags fit a u32"),
                i32::try_from(number(entry, "expires")).expect("an expiry fits"),
            )
        })
        .collect();
    let got_access: Vec<(Uuid, u32, i32)> = got
        .access
        .iter()
        .map(|entry| (entry.agent, entry.flags, entry.expires))
        .collect();
    assert_eq!(got_access, want, "{name}: the access list");
    let bitmap = base64::engine::general_purpose::STANDARD
        .decode(text(pin, "bitmap"))
        .expect("the recorded bitmap is base64");
    assert_eq!(
        got.stored_bitmap.as_deref(),
        Some(bitmap.as_slice()),
        "{name}: the bitmap bytes"
    );
}

/// Q221, what must work second: the add and remove events reach the store, and
/// after a restart the region has the archive's parcels with owner, group,
/// access lists, media, flags and bitmap. The messages are the frame's own; the
/// rows are written by `store_land_object` and `remove_land_object`, the two
/// statements `write_land` runs in `ferroan-region`, in its order — a message's
/// removals before its store — and read back by the loader the region's startup
/// uses.
#[tokio::test]
async fn the_rows_a_restart_reads_back_are_the_parcels_the_pin_installed() {
    let fixture = fixture();
    let case = named_case(&fixture, "merge");
    let input = &case["input"];
    let load = load_archive(&fixture, input).await;
    let mut scene = scene_with(&Arc::new(starting(&fixture, input)));
    let held: Vec<Parcel> = scene
        .parcels
        .as_ref()
        .expect("the scene holds a map")
        .parcels()
        .to_vec();

    install(&mut scene, load);
    let messages = drain(&mut scene);
    assert!(!messages.is_empty(), "the load handed the writer something");

    let dir = ferroan_testkit::TempDir::new("ferroan-scene-oar-parcels-restart");
    let path = dir.path().join("store.db");
    std::fs::copy(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/persist/seeded.db"),
        &path,
    )
    .expect("the fixture store copied");
    let connection = format!("Data Source={};Version=3", path.display());
    let pool = ferroan_db::Pool::open(ferroan_db::Backend::Sqlite, &connection, &["RegionStore"])
        .await
        .expect("the pool opens");

    // The rows the region held before the load: the parcels `Clear` collected
    // (876-882) and removed, stored the way a running region would have stored
    // them. Without these the removals would delete nothing and the test would
    // not witness one.
    for parcel in &held {
        crate::persist::store_land_object(
            &pool,
            RESTARTED,
            &crate::persist::StoredLand {
                parcel: parcel.clone(),
                bitmap: parcel.stored_bitmap.as_deref().map(<[u8]>::to_vec),
            },
        )
        .await
        .expect("the row the region held stores");
    }
    for message in &messages {
        for removed in &message.removals {
            crate::persist::remove_land_object(&pool, *removed)
                .await
                .expect("the removal runs");
        }
        if let Some(land) = &message.land {
            crate::persist::store_land_object(&pool, RESTARTED, land)
                .await
                .expect("the store runs");
        }
    }

    let reloaded = crate::parcels::open_stored_parcels_at(
        Some(&connection),
        crate::objects::ObjectStoreKind::Sqlite,
        RESTARTED,
        [side(input); 2],
        estate(&fixture, input),
        1_700_000_000,
    )
    .await
    .expect("the store loads");

    let mut by_name: HashMap<&str, &Parcel> = HashMap::new();
    for parcel in reloaded.parcels() {
        let previous = by_name.insert(&parcel.name, parcel);
        assert!(
            previous.is_none(),
            "the restarted region holds two parcels named {}",
            parcel.name
        );
    }
    let recorded = recorded_parcels(&case);
    assert_eq!(
        by_name.len(),
        recorded.len(),
        "the restarted region holds as many parcels as the pin's region does"
    );
    for parcel in reloaded.parcels() {
        let pin = recorded
            .iter()
            .find(|entry| entry["name"] == *parcel.name)
            .unwrap_or_else(|| panic!("the pin recorded no parcel named {}", parcel.name));
        assert_restored(parcel, pin);
    }
    // A parcel the region held and the load did not keep has no row left.
    for parcel in &held {
        if recorded.iter().any(|entry| entry["name"] == parcel.name) {
            continue;
        }
        assert!(
            reloaded
                .parcels()
                .iter()
                .all(|standing| standing.id != parcel.id),
            "the parcel the load removed is gone: {}",
            parcel.name
        );
    }
    // The local ids after a restart are the order `LoadLandObjects` read the
    // rows in, and either way they run from one without a gap: the load
    // renumbered them (746-828) and the upsert kept the original row, so what
    // comes back is the store's own order and not the load's.
    let mut local_ids: Vec<i32> = reloaded
        .parcels()
        .iter()
        .map(|parcel| parcel.local_id)
        .collect();
    local_ids.sort_unstable();
    assert_eq!(
        local_ids,
        (1..=i32::try_from(local_ids.len()).expect("a parcel count fits")).collect::<Vec<i32>>(),
        "the restarted region's local ids run from one"
    );
    drop(pool);
    drop(dir);
}

/// Q221's bound: the stores are offered to `LandQueue::pending` a bounded number
/// at a time, so `region.land-stores` never refuses on this path and reports
/// nothing it did not have to. A load that meets a full list waits on the
/// frame's own queue instead, and a frame with room offers what the bound leaves.
#[tokio::test]
async fn the_store_drain_offers_only_the_room_the_bound_leaves() {
    let fixture = fixture();
    let case = named_case(&fixture, "merge");
    let input = &case["input"];
    let load = load_archive(&fixture, input).await;
    // The lock goes on after that await and covers the install, which is the
    // only part of this test that could report a bound: reading an archive
    // offers no store, and the frame's own offers are all below.
    let _limits = crate::parcels::limits_lock();
    let before = crate::parcels::limit_hits("region.land-stores", "refuse");
    let mut scene = scene_with(&Arc::new(starting(&fixture, input)));
    let bound = usize::try_from(crate::persist::MAX_PENDING_LAND_STORES).expect("the bound fits");
    let seed = scene
        .parcels
        .as_ref()
        .expect("the scene holds a map")
        .parcels()[0]
        .clone();

    // A writer that has not moved: the channel full and the pending list at the
    // bound, which is the only state in which the bound can be reached at all.
    for index in 0..4 {
        scene
            .backup_tx
            .try_send(crate::persist::QueuedBackup {
                batch: crate::persist::BackupBatch::default(),
                land: None,
                removals: vec![Uuid::from_u128(0x8000 + index as u128)],
                done: None,
                finish: false,
            })
            .expect("the channel holds four");
    }
    scene.land_queue.pending = (0..bound)
        .map(|index| {
            let mut parcel = seed.clone();
            // Not one the load removes: `queue_land_removals` drops a pending
            // store whose parcel it is removing (Q224), and this test is about
            // the room the bound leaves and not about that.
            parcel.id = Uuid::from_u128(0x9000 + index as u128);
            crate::persist::StoredLand {
                parcel,
                bitmap: None,
            }
        })
        .collect();

    let applied = install(&mut scene, load);
    assert_eq!(applied.installed, recorded_parcels(&case).len());
    assert_eq!(
        scene.land_queue.pending.len(),
        bound,
        "a full bound refuses nothing this path offers and drops nothing it holds"
    );
    assert_eq!(
        scene.land_queue.removals.len(),
        applied.removed,
        "and the removals came back from the full channel rather than going out"
    );
    assert_eq!(
        scene.oar_parcels.len(),
        applied.installed,
        "the whole load waits on the frame's own queue"
    );

    // A frame with room: the flush empties the channel's four and the tick then
    // offers stores until the bound is reached again, and no further.
    for _ in 0..4 {
        take_queued(&mut scene).expect("the held messages come back");
    }
    scene.flush_pending_land();
    scene.oar_parcels_tick();
    assert_eq!(
        scene.oar_parcels.len(),
        0,
        "every store of the load was offered once there was room"
    );
    assert_eq!(
        scene.land_queue.pending.len(),
        bound,
        "and the list ended at the bound, not past it"
    );
    assert_eq!(
        crate::parcels::limit_hits("region.land-stores", "refuse"),
        before,
        "the bound reported nothing it did not have to"
    );
}
