// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q703: `land clear` end to end through the frame's own door — the request the
//! region's console handler posts, the reset `Scene::apply_land_clear` swaps in,
//! the two queues it offers the writer, the sends a viewer standing on the
//! region gets, and the rows a restart reads back out of a copied SQLite
//! fixture.
//!
//! The evidence is the pin's own. `tools/oar-parcels-oracle` ran
//! `LandChannel.Clear(setupDefaultParcel: true)` over a `FixtureScene` and wrote
//! what the region was left holding into `fixtures/oar-parcels/parcels.json`
//! under `expected.install`. The `no-land` case is the one whose archive held no
//! land parcel, so its record is the reset alone and not a reset followed by an
//! install: the same reset `land clear` runs. `ResetSimLandObjects`
//! (`LandManagementModule.cs` 291-306) replaces the grid and empties the land
//! list, so what the region held before never reaches the answer, and that is
//! what lets this file start from a region holding two parcels and still compare
//! against a record taken from a different start.
//!
//! `crate::parcels::oar::tests::every_install_matches_pin8` compares the same
//! record field for field against `installed_oar`, the archive path. It cannot
//! see this one, because [`ParcelMap::cleared`] is a different function behind a
//! different door, so the comparison is repeated here over the fields a reset
//! can get wrong: the owner, the flags, the landing type, the two areas, the
//! grid and the bitmap bytes.

use super::*;
use crate::height::DEFAULT_HEIGHT;
use base64::Engine as _;
use serde_json::Value;

use crate::parcels::{Parcel, ParcelMap};

/// The pin's recording of a land channel's `Clear(true)`.
const FIXTURE: &str = include_str!("../../../../../fixtures/oar-parcels/parcels.json");

/// The region's name, the text `m_scene.Name` (2724, 2729, 2733) puts in the
/// pin's question and its two answers and the text the frame's answer carries.
const REGION: &str = "Q703 Land Console";

/// The region handle the restart case writes its rows under. A handle of its
/// own, so the fixture store's own rows are not part of what reads back.
const RESTARTED: Uuid = Uuid::from_u128(0x703);

/// The claim time the reset stamps, which is not the recording's: the pin's
/// record spells a generated parcel's `ClaimDate` as `"generated"` (322), and
/// the comparison goes around that one field the way `every_install_matches_pin8`
/// does.
const CLAIM: i32 = 1_800_000_000;

/// The estate owner the recording names, read from the recording and not typed
/// in, so the comparison cannot drift from it.
fn pin_estate_owner(record: &Value) -> Uuid {
    let text = record["parcels"][0]["ownerId"]
        .as_str()
        .expect("the recording names the default parcel's owner");
    Uuid::parse_str(text).expect("the recording's owner is a UUID")
}

/// The `no-land` case's install record: the pin's `Clear(true)` over a region
/// whose archive held no land parcel, which is the reset alone.
fn pin_reset() -> Value {
    let fixture: Value = serde_json::from_str(FIXTURE).expect("the recording parses");
    assert_eq!(
        fixture["revision"].as_str(),
        Some(ferroan_diag::TRANQUILLITY_PIN),
        "the recording is of another revision than the pin this crate ports against"
    );
    let case = fixture["cases"]
        .as_array()
        .expect("the recording holds cases")
        .iter()
        .find(|case| case["input"]["name"].as_str() == Some("no-land"))
        .expect("the recording holds the no-land case");
    let record = &case["expected"]["install"];
    assert_eq!(
        record["setupDefaultParcel"].as_bool(),
        Some(true),
        "the case is a clear that set a default parcel up"
    );
    assert_eq!(
        record["offered"].as_u64(),
        Some(0),
        "and an archive that offered no parcel, so the record is the reset alone"
    );
    assert_eq!(
        record["events"].as_array().map(Vec::len),
        Some(1),
        "one land event: the add, with nothing to remove"
    );
    record.clone()
}

/// A 256 m region holding the two parcels [`ParcelMap::test_east_west`] makes,
/// over the estate owner the recording names, and a hand-driven frame with a
/// viewer attached to it and standing inside the west half.
///
/// The arrival's own packets leave the feed and the recorder before this returns,
/// so what a test reads afterwards is what the clear sent and nothing else.
fn scene_before_the_clear(estate: Uuid) -> (Scene, ParcelRecords, Arc<ViewerFeed>, Arc<ParcelMap>) {
    let map = ParcelMap::test_east_west(default_parcel_owner(), 0);
    map.set_estate(Some(estate), Vec::new(), false);
    let parcels = Arc::new(map);
    let mut scene = scene_with(&parcels);
    scene.region_info.sim_name = REGION.to_owned();
    let sent = record_parcels_by_agent(&mut scene);
    let (feed, _open) = open_viewer_flags(&mut scene, default_parcel_owner(), true, 1 << 7);
    arrive_in(&mut scene, default_parcel_owner(), [64.0, 64.0, 25.0]);
    let _ = overlays(&feed);
    sent.lock().unwrap().clear();
    (scene, sent, feed, parcels)
}

/// `land clear` through the frame's own request arm, which is the door
/// [`TerrainFrame::land_clear`] posts through, over no terrain.
///
/// The arm is synchronous and sends the reply before it returns, so the answer is
/// already in the channel and no await collects it. `None` is the heightmap the
/// arm's `map` parameter carries for a region whose terrain is flat or unread:
/// the reset's parcel box then answers the ground height on both corners, which
/// [`hilly_regions_reset_over_their_own_terrain`] is the test for.
fn run_land_clear(scene: &mut Scene) -> crate::land_console::LandCleared {
    run_land_clear_over(scene, None)
}

/// `run_land_clear` over the region's own terrain, which is what
/// `frame/run.rs:697` hands the dispatcher on a live region and what
/// `LandObject.UpdateGeometryValues` samples for both box corners (`LandObject.cs`
/// 1309 and 1327 at Pin10).
fn run_land_clear_over(
    scene: &mut Scene,
    heightmap: Option<&Heightmap>,
) -> crate::land_console::LandCleared {
    let (reply, mut done) = oneshot::channel();
    assert!(answer(
        Request::LandClear { reply },
        scene,
        heightmap,
        &[],
        0,
        no_physics(),
        None
    ));
    done.try_recv().expect("the frame answered the clear")
}

/// `land show`'s one live read through the frame's own request arm, the door
/// [`TerrainFrame::land_snapshot`] posts through (Q703).
fn run_land_snapshot(scene: &mut Scene) -> Option<crate::land_console::LandSnapshot> {
    let (reply, mut done) = oneshot::channel();
    assert!(answer(
        Request::LandSnapshot { reply },
        scene,
        None,
        &[],
        0,
        no_physics(),
        None
    ));
    done.try_recv().expect("the frame answered the read")
}

/// A 256 m region's terrain, one sample per metre the way the region's own
/// heightmap is sized (`height.rs`'s `BLOB_CAP`), with the two corners a
/// whole-region parcel's box samples standing at `low` and `high`.
fn hilly_terrain(low: f32, high: f32) -> Heightmap {
    let mut heights = vec![DEFAULT_HEIGHT; 256 * 256];
    heights[0] = low;
    heights[255 * 256 + 255] = high;
    Heightmap::from_cells(256, 256, heights)
}

/// The frame's own door over the scene's live parcel map: `Request::ParcelKnown`,
/// whose arm in the frame's `answer` dispatch answers whether `scene.parcels`
/// holds a parcel with this local id, through `ParcelMap::by_local_id`.
///
/// It is **not** the call `land show`'s detail leg makes. `HandleShowCommand`
/// (2737-2768) looks the id up in the module's own list at 2755-2761 —
/// `TryGetValue` at 2757, and the `No parcel found with local ID` answer at 2759
/// — and Ferroan's handler never posts `ParcelKnown`: `read_parcel_by_id` in
/// `crates/ferroan-region/src/land_console.rs` reads the map through
/// `TerrainFrame::parcels` and calls `ParcelMap::by_local_id` itself, answering
/// 2759's line when the map holds no such id and when the region holds no map at
/// all. That leg is witnessed end to end in
/// `crates/ferroan-region/tests/land_console_parcels.rs`, which serves
/// `land show 1` and `land show 99` through the real console dispatch.
///
/// What this helper witnesses is the map's id set, which is the fact the test
/// below is about: both doors read one `ParcelMap` through one method, so what
/// `ParcelKnown` answers before and after a reset is what `land show`'s lookup
/// finds. The pin's module holds its land list beside itself and has no leg where
/// that read fails; Ferroan's has one, and the handler answers it with the pin's
/// own not-found line rather than with a refusal.
fn run_parcel_known(scene: &mut Scene, local_id: i32) -> bool {
    let (reply, mut done) = oneshot::channel();
    assert!(answer(
        Request::ParcelKnown { local_id, reply },
        scene,
        None,
        &[],
        0,
        no_physics(),
        None
    ));
    done.try_recv().expect("the frame answered the lookup")
}

/// One number the recording's parcel names.
fn number(parcel: &Value, name: &str) -> i64 {
    parcel[name]
        .as_i64()
        .unwrap_or_else(|| panic!("the recording's {name} is a number"))
}

/// One string the recording's parcel names.
fn text<'a>(parcel: &'a Value, name: &str) -> &'a str {
    parcel[name]
        .as_str()
        .unwrap_or_else(|| panic!("the recording's {name} is a string"))
}

/// One boolean the recording's parcel names.
fn flag(parcel: &Value, name: &str) -> bool {
    parcel[name]
        .as_bool()
        .unwrap_or_else(|| panic!("the recording's {name} is a boolean"))
}

/// Q703: `land clear` leaves the parcel the pin's recording names, offers the
/// writer the store and the removals in `Clear`'s own order, and tells the avatar
/// standing on the region about it.
///
/// The two messages' shapes are the order witness. `Clear` stores the default
/// parcel at 888 and only then fires the removals at 890-895, and each queue
/// call flushes what it is given, so the row leaves alone and the deletions leave
/// after it. A clear that queued its removals first would hand back the reverse —
/// a message with deletions and no row, then one with a row and none — and
/// `first.removals.is_empty()` with `second.land.is_none()` below is what reddens
/// that mutation.
#[tokio::test]
async fn a_clear_leaves_the_parcel_the_recording_names_and_offers_its_events() {
    let record = pin_reset();
    let estate = pin_estate_owner(&record);
    let (mut scene, sent, feed, seeded) = scene_before_the_clear(estate);
    let held: Vec<Parcel> = seeded.parcels().to_vec();
    assert_eq!(held.len(), 2, "the region starts holding two parcels");

    let cleared = run_land_clear(&mut scene);

    // The five fields the console handler prints its line from.
    assert_eq!(cleared.region, REGION, "`m_scene.Name` (2729)");
    assert!(cleared.reset, "a scene holding a map resets it");
    assert_eq!(cleared.parcels, 1, "one parcel after the reset");
    assert_eq!(
        cleared.local_id, 1,
        "`m_lastLandLocalID = START_LAND_LOCAL_ID - 1` (302), so the next add is 1"
    );
    assert_eq!(
        cleared.removed,
        held.iter().map(|parcel| parcel.id).collect::<Vec<_>>(),
        "every global id 876-882 collected, in the map's own order"
    );

    // The map the frame swapped in, against the recording's one parcel.
    let map = scene.parcels.as_ref().expect("the scene holds a map");
    assert_eq!(map.parcels().len(), 1, "one parcel, not two halves");
    let land = &map.parcels()[0];
    let want = &record["parcels"][0];
    assert_eq!(land.local_id as i64, number(want, "localId"));
    assert_eq!(land.name.as_str(), text(want, "name"));
    assert_eq!(land.description.as_str(), text(want, "description"));
    assert_eq!(
        land.owner, estate,
        "`ldata.OwnerID = EstateSettings.EstateOwner` (321), and not the owner the two seeded parcels carried"
    );
    assert_eq!(land.owner.to_string(), text(want, "ownerId"));
    assert_eq!(land.group, Uuid::nil());
    assert_eq!(land.group.to_string(), text(want, "groupId"));
    assert_eq!(land.group_owned, flag(want, "isGroupOwned"));
    assert_eq!(land.auth_buyer, Uuid::nil());
    assert_eq!(land.auth_buyer.to_string(), text(want, "authBuyerId"));
    assert_eq!(land.area as i64, number(want, "area"));
    assert_eq!(land.simwide_area as i64, number(want, "simwideArea"));
    assert_eq!(land.auction as i64, number(want, "auctionId"));
    assert_eq!(land.category as i64, number(want, "category"));
    assert_eq!(land.claim_price as i64, number(want, "claimPrice"));
    assert_eq!(land.sale_price as i64, number(want, "salePrice"));
    assert_eq!(land.status as i64, number(want, "status"));
    assert_eq!(land.flags as i64, number(want, "flags"));
    assert_eq!(land.landing_type as i64, number(want, "landingType"));
    assert_eq!(land.media_auto_scale as i64, number(want, "mediaAutoScale"));
    assert_eq!(land.media_id.to_string(), text(want, "mediaId"));
    assert_eq!(land.media_url.as_str(), text(want, "mediaUrl"));
    assert_eq!(land.music_url.as_ref(), text(want, "musicUrl"));
    assert_eq!(land.pass_price as i64, number(want, "passPrice"));
    assert_eq!(land.snapshot.to_string(), text(want, "snapshotId"));
    assert_eq!(land.media_type.as_str(), text(want, "mediaType"));
    assert_eq!(
        land.media_description.as_str(),
        text(want, "mediaDescription")
    );
    assert_eq!(land.media_size[0] as i64, number(want, "mediaWidth"));
    assert_eq!(land.media_size[1] as i64, number(want, "mediaHeight"));
    assert_eq!(land.media_loop, flag(want, "mediaLoop"));
    assert_eq!(land.obscure_media, flag(want, "obscureMedia"));
    assert_eq!(land.obscure_music, flag(want, "obscureMusic"));
    assert_eq!(land.see_avs, flag(want, "seeAvs"));
    assert_eq!(land.any_av_sounds, flag(want, "anyAvSounds"));
    assert_eq!(land.group_av_sounds, flag(want, "groupAvSounds"));
    assert_eq!(land.other_clean_time as i64, number(want, "otherCleanTime"));
    assert_eq!(
        land.environment_version as i64,
        number(want, "environmentVersion")
    );
    assert_eq!(
        f64::from(land.dwell),
        want["dwell"].as_f64().expect("the recording's dwell")
    );
    assert_eq!(
        f64::from(land.pass_hours),
        want["passHours"]
            .as_f64()
            .expect("the recording's pass hours")
    );
    for (name, got) in [
        ("userLocation", land.location),
        ("userLookAt", land.look_at),
    ] {
        let recorded = want[name]
            .as_array()
            .unwrap_or_else(|| panic!("the recording's {name}"));
        assert_eq!(recorded.len(), got.len(), "{name}");
        for (component, value) in recorded.iter().zip(got) {
            assert_eq!(component.as_f64(), Some(f64::from(value)), "{name}");
        }
    }
    assert!(
        land.access.is_empty(),
        "the recording's access list is empty: `CreateDefaultParcel` (312-325) sets no access entry"
    );
    // 323 stamps `Util.UnixTimeSinceEpoch`, which the recording spells
    // `"generated"` because the pin's clock is not a fixed field. What the reset
    // stamps is this region's clock, so the witness is that it is now and not
    // either seeded parcel's claim time.
    let now = i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("the clock is set")
            .as_secs(),
    )
    .expect("the seconds fit an i64");
    assert!(
        (i64::from(land.claim_date) - now).unsigned_abs() <= 120,
        "the reset stamped this region's clock: {} against {now}",
        land.claim_date
    );
    assert!(
        held.iter()
            .all(|parcel| parcel.claim_date != land.claim_date),
        "and not the claim time either parcel it replaced carried"
    );
    assert_eq!(text(want, "claimDate"), "generated");
    // The grid: one run, local id 1, every one of the 4096 cells.
    let runs = record["grid"].as_array().expect("the recording's grid");
    assert_eq!(runs.len(), 1, "one run of cells");
    assert_eq!(runs[0][0].as_u64(), Some(1), "the run is local id 1");
    assert_eq!(runs[0][1].as_u64(), Some(4096), "and it covers every cell");
    // The recording's grid is one run of 4096 cells at local id 1, which is
    // every cell of a 64 x 64 grid read row by row. `ParcelMap::cells` is
    // private to `crate::parcels`, so the run is witnessed through the lookup
    // the pin's own `ContainsPoint` and the overlay both make.
    for y in 0..64i32 {
        for x in 0..64i32 {
            assert!(
                map.contains_point(1, x * 4, y * 4),
                "cell ({x}, {y}) is not the new parcel"
            );
        }
    }

    // The two messages off the writer's channel, in the order `Clear` fires them.
    let first = take_queued(&mut scene).expect("888's store reaches the writer");
    assert!(
        first.removals.is_empty(),
        "888 stores before 890-895 removes, so the row leaves with no deletion on it"
    );
    let store = first.land.as_ref().expect("the default parcel is stored");
    assert!(
        !store.parcel.id.is_nil(),
        "`LandData`'s `_globalID = UUID.Random()` (LandData.cs 748)"
    );
    assert!(
        !cleared.removed.contains(&store.parcel.id),
        "the stored parcel is not one of the removals, so 890-895 deletes no row 888 wrote"
    );
    let second = take_queued(&mut scene).expect("890-895's removals reach the writer");
    assert!(
        second.land.is_none(),
        "the removal loop stores nothing of its own"
    );
    assert_eq!(
        second.removals, cleared.removed,
        "the ids 876-882 collected, once each, in their order"
    );
    assert!(
        take_queued(&mut scene).is_none(),
        "two parcels' worth of events and nothing else"
    );
    assert!(
        scene.land_queue.pending.is_empty() && scene.land_queue.removals.is_empty(),
        "and the frame's own queue is empty again"
    );
    let bitmap = base64::engine::general_purpose::STANDARD
        .decode(text(want, "bitmap"))
        .expect("the recording's bitmap is base64");
    assert_eq!(
        store.bitmap.as_deref(),
        Some(bitmap.as_slice()),
        "the row carries the whole-region bytes `SetLandBitmap(GetSquareLandBitmap(...))` set (318)"
    );

    // The avatar standing on the region hears the new parcel once and gets the
    // overlay 4096 cells make: four packets of 1024.
    let heard: Vec<String> = sent
        .lock()
        .unwrap()
        .iter()
        .filter(|(to, _)| *to == default_parcel_owner())
        .map(|(_, element)| String::from_utf8(element.clone()).expect("a parcel element is UTF-8"))
        .collect();
    assert_eq!(
        heard.len(),
        1,
        "one send to the root standing over the parcel"
    );
    assert!(
        heard[0].contains("<key>LocalID</key><integer>1</integer>"),
        "{}",
        heard[0]
    );
    assert!(
        heard[0].contains("<key>Area</key><integer>65536</integer>"),
        "{}",
        heard[0]
    );
    let (chunks, _alerts) = drain(&feed);
    assert_eq!(
        chunk_sequences(&chunks),
        vec![0, 1, 2, 3],
        "four overlay packets for 4096 cells"
    );
}
/// Q703, the row's second half: after a restart the region holds the one parcel
/// the clear left. The messages are the frame's own; the rows are written by
/// `store_land_object` and `remove_land_object`, the two statements `write_land`
/// runs in `ferroan-region`, in its order — a message's removals before its
/// store — and read back by the loader the region's startup uses.
///
/// The row count is the witness the map alone cannot give. `ParcelMap::insert`
/// answers an overlapping row by dropping it, so a restart that read three rows
/// back could still hand a map holding one, and that one would be whichever the
/// loader reached first — a parcel the clear had removed. Counting the region's
/// own `land` rows is what says the removals ran.
#[tokio::test]
async fn a_restart_reads_back_the_one_parcel_the_clear_left() {
    let record = pin_reset();
    let estate = pin_estate_owner(&record);
    let (mut scene, _sent, _feed, seeded) = scene_before_the_clear(estate);
    run_land_clear(&mut scene);

    let dir = ferroan_testkit::TempDir::new("ferroan-scene-land-console-restart");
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

    // The rows the region held before the clear, stored through the frame's own
    // writer so each carries its own cells and not the fallback bytes a `None`
    // payload goes out as. Without these the removals would delete nothing and
    // the test would not witness one.
    for local_id in [1, 2] {
        let land = Scene::stored_land_write(&seeded, local_id).expect("a held parcel stores");
        crate::persist::store_land_object(&pool, RESTARTED, &land)
            .await
            .expect("the row the region held stores");
    }
    let sqlite = pool.sqlite().expect("the pool is SQLite");
    assert_eq!(
        land_rows(sqlite, RESTARTED).await,
        2,
        "the region starts holding the two rows the clear will remove"
    );

    // The messages the clear offered, applied the way the region's writer applies
    // each: in the order the frame sent them, and within one message its removals
    // before its store.
    let mut messages = 0;
    while let Some(queued) = take_queued(&mut scene) {
        messages += 1;
        for removed in &queued.removals {
            crate::persist::remove_land_object(&pool, *removed)
                .await
                .expect("the removal runs");
        }
        if let Some(store) = &queued.land {
            crate::persist::store_land_object(&pool, RESTARTED, store)
                .await
                .expect("the store runs");
        }
    }
    assert_eq!(
        messages, 2,
        "888's store and 890-895's removals, both applied"
    );
    assert_eq!(land_rows(sqlite, RESTARTED).await, 1, "one row left");

    let reloaded = crate::parcels::open_stored_parcels_at(
        Some(&connection),
        crate::objects::ObjectStoreKind::Sqlite,
        RESTARTED,
        [256, 256],
        estate,
        CLAIM,
    )
    .await
    .expect("the store loads");

    assert_eq!(reloaded.parcels().len(), 1, "one row, so one parcel");
    let parcel = &reloaded.parcels()[0];
    let want = &record["parcels"][0];
    assert_eq!(parcel.local_id as i64, number(want, "localId"));
    assert_eq!(parcel.owner.to_string(), text(want, "ownerId"));
    assert_eq!(parcel.name.as_str(), text(want, "name"));
    assert_eq!(parcel.area as i64, number(want, "area"));
    assert_eq!(parcel.simwide_area as i64, number(want, "simwideArea"));
    assert_eq!(parcel.flags as i64, number(want, "flags"));
    for y in 0..64i32 {
        for x in 0..64i32 {
            assert!(
                reloaded.contains_point(1, x * 4, y * 4),
                "cell ({x}, {y}) is not the row's parcel"
            );
        }
    }
}

/// How many `land` rows one region holds, counted the way
/// [`crate::persist::store_default_parcel_if_absent`] counts them: the column
/// holds the hyphenated text and the comparison is case-insensitive.
async fn land_rows(sqlite: &sqlx::sqlite::SqlitePool, region: Uuid) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM land WHERE RegionUUID = ?1 COLLATE NOCASE")
        .bind(crate::persist::uuid_text(region))
        .fetch_one(sqlite)
        .await
        .expect("the count runs")
}

/// Q703, the live map's id set across the reset. Before the clear the region
/// holds two local ids and answers both; after it, local id 1 is the parcel the
/// clear left and local id 2 is the one the pin's `No parcel found with local ID`
/// answers at 2759, inside the lookup at 2755-2761. The name keeps `land show`
/// because the map this watches is the one that leg reads — through
/// `ParcelKnown` here and through `TerrainFrame::parcels` in the handler, one
/// `ParcelMap` and one `by_local_id`, as `run_parcel_known`'s doc says.
#[tokio::test]
async fn land_show_reads_the_live_map_before_and_after_a_clear() {
    let record = pin_reset();
    let estate = pin_estate_owner(&record);
    let (mut scene, _sent, _feed, _seeded) = scene_before_the_clear(estate);
    assert!(run_parcel_known(&mut scene, 1), "the west half");
    assert!(run_parcel_known(&mut scene, 2), "the east half");
    assert!(
        !run_parcel_known(&mut scene, 3),
        "an id the region never held"
    );
    run_land_clear(&mut scene);
    assert!(run_parcel_known(&mut scene, 1), "the parcel the clear left");
    assert!(
        !run_parcel_known(&mut scene, 2),
        "the id the clear removed: `m_landList.TryGetValue` (2757) answers nothing"
    );
    // The id the lookup answers for is the recording's and not one this file
    // typed: `ResetSimLandObjects` (302) puts `m_lastLandLocalID` back at
    // `START_LAND_LOCAL_ID - 1` (`LandChannel.cs` 72, so 0), `CreateDefaultParcel`
    // takes the next one, and a region that read the same recording back would ask
    // for the id the recording names.
    let local_id = i32::try_from(number(&record["parcels"][0], "localId"))
        .expect("the recording's local id fits an i32");
    assert!(
        run_parcel_known(&mut scene, local_id),
        "the local id the pin's recording names is the one the clear left"
    );
}

/// Q703 FIX 1: `land show`'s two report legs read **one live snapshot** per call,
/// and a clear followed by both forms answers with the parcel the clear left.
///
/// The test the review names as insufficient (`run_parcel_known`'s own, above)
/// watches the parcel-capability lookup, a different door. What this one watches
/// is the read both report legs go through — `Request::LandSnapshot`, the arm
/// `Scene::land_snapshot` answers — and the fact that makes the door necessary:
/// the scene's map is the **same `Arc`** the region started with before the clear
/// and a **different** one after it, so a report built from
/// [`TerrainFrame::parcels`] would go on printing the two seeded halves and
/// refuse local id 1, which is what the review's probe recorded at
/// `crates/ferroan-region/src/land_console.rs:721`, `:762` and `:680`.
///
/// The endpoints are the pin's `LandObject.StartPoint` and `EndPoint`
/// (`LandObject.cs` 1236-1239 and 1274-1275): the first and last marked cells of
/// the parcel's bitmap times `Constants.LandUnit`, the last one plus a whole cell.
/// `test_east_west` splits the 64 × 64 grid at x = 32, so the west half spans
/// cells (0, 0) to (31, 63) and answers `<0, 0>` to `<128, 256>`, and the east
/// half answers `<128, 0>` to `<256, 256>`. After the clear the one parcel spans
/// the region and answers the two corners the god-land capture records at
/// `fixtures/god-land/observations.json`'s `landConsole.parcel`.
#[tokio::test]
async fn land_show_reads_the_live_snapshot_after_a_clear() {
    let record = pin_reset();
    let estate = pin_estate_owner(&record);
    let (mut scene, _sent, _feed, seeded) = scene_before_the_clear(estate);

    let before = run_land_snapshot(&mut scene).expect("the scene holds a map");
    assert!(
        Arc::ptr_eq(&before.map, &seeded),
        "before the clear the live map is the one the region started with"
    );
    assert_eq!(before.map.parcels().len(), 2);
    assert_eq!(
        before.rows().count(),
        before.map.parcels().len(),
        "every parcel zips an endpoint pair"
    );
    let (west, west_ends) = before.row(1).expect("the west half");
    assert_eq!(west.local_id, 1);
    assert_eq!(west_ends.start, [0.0, 0.0], "`m_startPoint` (1236-1239)");
    assert_eq!(west_ends.end, [128.0, 256.0], "`m_endPoint` (1274-1275)");
    let (_east, east_ends) = before.row(2).expect("the east half");
    assert_eq!(east_ends.start, [128.0, 0.0]);
    assert_eq!(east_ends.end, [256.0, 256.0]);
    assert!(
        before.row(3).is_none(),
        "`m_landList.TryGetValue` (2757) answers nothing for an id the map holds no parcel for"
    );

    run_land_clear(&mut scene);

    let after = run_land_snapshot(&mut scene).expect("the scene holds a map");
    assert!(
        !Arc::ptr_eq(&after.map, &seeded),
        "the clear replaced the scene's map, which is the leg a report built off \
         `TerrainFrame::parcels` never sees"
    );
    let local_id = i32::try_from(number(&record["parcels"][0], "localId"))
        .expect("the recording's local id fits an i32");
    assert_eq!(after.map.parcels().len(), 1);
    assert_eq!(after.rows().count(), 1);
    let (parcel, ends) = after.row(local_id).expect("the parcel the clear left");
    assert_eq!(parcel.owner, estate);
    assert_eq!(
        ends.start,
        [0.0, 0.0],
        "the whole-region parcel's first cell, the capture's `startPoint`"
    );
    assert_eq!(
        ends.end,
        [256.0, 256.0],
        "the last cell plus one `LandUnit`, the capture's `endPoint`"
    );
    assert!(
        after.row(2).is_none(),
        "the id the clear removed: 2759's `No parcel found with local ID`"
    );
}

/// A two-band map with `Join` (1347-1414) run over (64, 0)-(256, 256), so one
/// band is the master and the other the slave whose cells move to it and whose
/// slot stays in the vector with its local id zeroed (`parcels/join.rs` 67-74,
/// `performFinalLandJoin` 916). The same shape `ban_enforcement.rs`'s
/// `joined_master_and_slave` builds, minus its ban list, and built here rather
/// than imported from that module because the state is this test's subject and
/// not its setup.
///
/// `test_parcel_bands` marks the cells and leaves `LandData.Area` at zero, and
/// `Join`'s largest-by-area rule (1381-1382) reads that field, so each band's
/// area is set to its own cells times sixteen square metres before the join or
/// no master is chosen and `joined` answers nothing.
fn joined_map_with_a_zeroed_slot() -> ParcelMap {
    let owner = default_parcel_owner();
    let bands = [
        crate::parcels::ParcelBand {
            min_x: 0,
            max_x: 128,
            owner,
            group: Uuid::nil(),
            flags: 0,
            name: "west".to_owned(),
        },
        crate::parcels::ParcelBand {
            min_x: 128,
            max_x: 256,
            owner,
            group: Uuid::nil(),
            flags: 0,
            name: "east".to_owned(),
        },
    ];
    let mut map = crate::parcels::test_parcel_bands(&bands);
    let (_, rows) = map.extents();
    for (index, band) in bands.iter().enumerate() {
        let mut parcel = map.parcels()[index].clone();
        let columns = (band.max_x - band.min_x) / 4;
        parcel.area = columns * rows * 16;
        map = map.replaced(parcel.local_id, parcel).expect("the band");
    }
    map.update_geometry(None);
    let memberships = |_agent: Uuid| -> Option<u64> { None };
    let join = map
        .joined(
            64,
            0,
            256,
            256,
            &crate::parcels::divide::DivideContext {
                agent: owner,
                memberships: &memberships,
                administrator: false,
                permissions: crate::client_flags::PermissionMode::Enforce,
                estate_staff: false,
                // The region's own setting on, the state every case that is not
                // about the gate starts from.
                allow_land_join_divide: true,
            },
        )
        .expect("the join");
    assert_eq!(join.removed.len(), 1, "the slave is the one removed");
    assert!(
        join.map.parcels().iter().any(|parcel| parcel.local_id == 0),
        "the slave's slot stays in the vector, zeroed"
    );
    join.map
}

/// `land show` — both legs — over a map a join left a zeroed slot in (Q703).
///
/// 2757 is `m_landList.TryGetValue(landLocalId)`, and the pin's dictionary never
/// holds a key below 1: `AddLandObject` (755) assigns from `m_lastLandLocalID + 1`
/// so the first parcel is 1, and `removeLandObject` (916) drops the slave's key
/// rather than renumbering the rest. Ferroan's vector keeps the slot, so
/// [`ParcelMap::by_local_id`] refuses an id below 1 for exactly that reason
/// (632-646) and [`LandSnapshot::row`] — which serves the same lookup — has to
/// refuse it too. A bare scan over `parcels()` finds the zeroed slot for the id 0
/// and serves the whole detail report for a parcel the pin answers
/// `No parcel found with local ID 0` (2759).
///
/// Both legs are witnessed here because only one of them was fixed first. The
/// summary's walk (2783) reads the same dictionary and took every entry of the
/// vector, slot included, so a joined region printed a second row carrying the id
/// 0, the removed parcel's name and a fake id derived from no cell — a row the
/// pin's dictionary cannot produce, and one that reached
/// `fake_id_for_parcel`'s no-cell leg from a region that was running.
///
/// The map is a real join and not a slot written to zero by hand, because the
/// state is the claim: `ban_enforcement.rs:257` asserts the same zeroed slot at
/// the same index for the same reason, and a hand-zeroed slot would leave the
/// question of where one comes from to the reader.
#[tokio::test]
async fn land_show_refuses_the_ids_a_join_never_gave_a_parcel() {
    let parcels = Arc::new(joined_map_with_a_zeroed_slot());
    let mut scene = scene_with(&parcels);
    let snapshot = run_land_snapshot(&mut scene).expect("the scene holds a map");

    // The slot is in the map, which is what makes the refusals below witnesses
    // and not vacuous passes: a map holding no zeroed slot answers `row(0)`
    // nothing with or without the refusal.
    assert_eq!(
        snapshot
            .map
            .parcels()
            .iter()
            .filter(|parcel| parcel.local_id == 0)
            .count(),
        1,
        "the join left one zeroed slot for the id 0 to be found in"
    );
    for refused in [0, -1, i32::MIN] {
        assert!(
            snapshot.row(refused).is_none(),
            "`m_landList.TryGetValue` (2757) holds no key below 1, so {refused} \
             answers 2759's line and not a report"
        );
    }
    // The master is still answered, so what the three above refuse is the id and
    // not the map. Its local id is read off the map and not typed, because which
    // band the tie at equal area keeps (1381-1382) is the join's answer and not
    // this test's claim.
    let survivor = snapshot
        .map
        .parcels()
        .iter()
        .find(|parcel| parcel.local_id != 0)
        .expect("the master is still a parcel");
    assert!(
        snapshot.row(survivor.local_id).is_some(),
        "the surviving band is still a parcel the detail leg can report, so the \
         three refusals above are the id's and not the map's"
    );

    // The summary leg walks the same dictionary and must not print the slot
    // either. 2783 is `foreach (ILandObject lo in m_landList.Values)`, and a
    // removed parcel is no longer a value in that dictionary — `removeLandObject`
    // (916) drops its key before 917 stores the master — while Ferroan's vector
    // keeps the slot. `rows()` is what `append_parcels_summary_report` collects
    // and the one line it writes per entry is the row the operator reads, so its
    // contents are the whole of that leg's claim about the map.
    let walked: Vec<i32> = snapshot.rows().map(|(parcel, _)| parcel.local_id).collect();
    assert_eq!(
        walked,
        vec![survivor.local_id],
        "the summary walks the surviving parcel and not the join's zeroed slot"
    );
    assert!(
        snapshot
            .map
            .parcel_fake_id(snapshot.region_handle, 0)
            .is_none(),
        "the id 0 names no cell, so a row built from the slot would have carried \
         a nil fake id and the warn `fake_id_for_parcel` logs for it"
    );
}

/// Q703 FIX 5: a clear samples the region's own terrain for the new parcel's two
/// box corners (`LandObject.cs` 1309 and 1327 at Pin10), so the parcel
/// properties a standing viewer is sent after the reset carry the corner heights
/// and not a zero. The review's probe put 22 m and 31 m on the two corners and
/// observed 0 m at both, because the clear arm dropped the heightmap the
/// dispatcher already holds (`frame/run.rs:697`) on the floor at
/// `crates/ferroan-scene/src/parcels/clear.rs:133`.
#[tokio::test]
async fn hilly_regions_reset_over_their_own_terrain() {
    let estate = pin_estate_owner(&pin_reset());
    let (mut scene, _sent, _feed, _seeded) = scene_before_the_clear(estate);

    let terrain = hilly_terrain(22.0, 31.0);
    let cleared = run_land_clear_over(&mut scene, Some(&terrain));
    assert!(cleared.reset);
    let map = scene.parcels.as_ref().expect("the scene holds a map");
    let parcel = map.by_local_id(cleared.local_id);
    let parcel = parcel.expect("the parcel the clear left");
    assert_eq!(
        parcel.aabb_min,
        [0.0, 0.0, 22.0],
        "`AABBMin`'s Z is `m_scene.Heightmap[tx, ty]` (1309)"
    );
    assert_eq!(
        parcel.aabb_max,
        [256.0, 256.0, 31.0],
        "`AABBMax`'s Z is `m_scene.Heightmap[tx - 1, ty - 1]` (1327)"
    );

    // The same clear over no terrain answers the ground height on both corners,
    // which is the divergence the review measured and what `sample` gives an
    // absent heightmap.
    let (mut flat, _sent, _feed, _seeded) = scene_before_the_clear(estate);
    run_land_clear(&mut flat);
    let map = flat.parcels.as_ref().expect("the scene holds a map");
    let parcel = map.by_local_id(1).expect("the parcel the clear left");
    assert_eq!(parcel.aabb_min[2], 0.0);
    assert_eq!(parcel.aabb_max[2], 0.0);
}

/// Q703 FIX 4: a `land clear` behind a persistence writer that has not moved
/// refuses **before** it publishes the new map, so the old rows are neither
/// deleted nor left superseded by a store the writer will not take.
///
/// The defect the review's probe recorded: the arm installed the new map first
/// and offered its store second, a full channel refused the store on
/// `region.land-stores`, `queue_land_removals` then cancelled the pending writes
/// for the parcels the clear drops, and the console still answered success —
/// two old ids queued for deletion and zero replacement stores, so a restart
/// lost the new parcel's global id.
///
/// The second half is the drain and the reload the review asks for: once the
/// channel has room the same clear runs, its two messages are applied to a
/// copied fixture store the way the region's writer applies them, and the reload
/// reads back the one parcel the refusal had protected.
#[tokio::test]
async fn a_full_writer_refuses_the_reset_before_it_publishes_the_map() {
    let record = pin_reset();
    let estate = pin_estate_owner(&record);
    let (mut scene, _sent, _feed, seeded) = scene_before_the_clear(estate);

    // The writer's four-slot channel is full and the pending list is at
    // `MAX_PENDING_LAND_STORES`, so `land_stores_accepted` has no room for the
    // reset's one store.
    for _ in 0..4 {
        scene
            .backup_tx
            .try_send(crate::persist::QueuedBackup {
                batch: crate::persist::BackupBatch::default(),
                land: None,
                removals: Vec::new(),
                done: None,
                finish: false,
            })
            .expect("the four-slot channel takes its fillers");
    }
    let bound =
        usize::try_from(crate::persist::MAX_PENDING_LAND_STORES).expect("the bound fits a usize");
    let west = Scene::stored_land_write(&seeded, 1).expect("a held parcel stores");
    let east = Scene::stored_land_write(&seeded, 2).expect("a held parcel stores");
    for index in 0..bound {
        scene.land_queue.pending.push(if index % 2 == 0 {
            west.clone()
        } else {
            east.clone()
        });
    }

    let refused = run_land_clear(&mut scene);
    assert!(!refused.reset, "the reset ran no reset");
    assert_eq!(
        refused.refusal,
        Some(crate::land_console::LandClearRefusal::WriterFull),
        "the refusal names the leg"
    );
    assert!(refused.removed.is_empty(), "no parcel was dropped");
    assert!(
        Arc::ptr_eq(
            scene.parcels.as_ref().expect("the scene holds a map"),
            &seeded
        ),
        "the map the region started with is still the live one"
    );
    assert!(
        scene.land_queue.removals.is_empty(),
        "the old parcels' rows are neither deleted nor scheduled"
    );
    assert_eq!(
        scene.land_queue.pending.len(),
        bound,
        "the 64 stores the writer has not taken are untouched"
    );

    // The drain: the channel takes its fillers again, so the next flush has room.
    for _ in 0..4 {
        take_queued(&mut scene).expect("the four fillers leave");
    }
    let cleared = run_land_clear(&mut scene);
    assert!(cleared.reset);
    assert_eq!(cleared.refusal, None);
    assert_eq!(cleared.removed.len(), 2, "the two parcels the clear drops");

    // The messages, applied the way the region's writer applies each.
    let dir = ferroan_testkit::TempDir::new("ferroan-scene-land-console-full-writer");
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
    let mut messages = 0;
    loop {
        // Drain the channel, then offer the frame more: the channel holds four,
        // so the stores the refusal protected leave four at a time and the
        // reset's own store rides behind them with the removals glued to it, the
        // pairing `queue_land_removals`'s doc and `write_land`'s order describe.
        let mut drained = 0;
        while let Some(queued) = take_queued(&mut scene) {
            drained += 1;
            messages += 1;
            for removed in &queued.removals {
                crate::persist::remove_land_object(&pool, *removed)
                    .await
                    .expect("the removal runs");
            }
            if let Some(store) = &queued.land {
                crate::persist::store_land_object(&pool, RESTARTED, store)
                    .await
                    .expect("the store runs");
            }
        }
        if drained == 0
            && scene.land_queue.pending.is_empty()
            && scene.land_queue.removals.is_empty()
        {
            break;
        }
        scene.flush_pending_land();
    }
    assert!(
        messages >= 2,
        "the reset's store and its removals both left"
    );
    let sqlite = pool.sqlite().expect("the pool is SQLite");
    assert_eq!(
        land_rows(sqlite, RESTARTED).await,
        1,
        "one row: the reset's parcel, its store never refused"
    );

    let reloaded = crate::parcels::open_stored_parcels_at(
        Some(&connection),
        crate::objects::ObjectStoreKind::Sqlite,
        RESTARTED,
        [256, 256],
        estate,
        CLAIM,
    )
    .await
    .expect("the store loads");
    assert_eq!(reloaded.parcels().len(), 1);
    let parcel = &reloaded.parcels()[0];
    let want = &record["parcels"][0];
    assert_eq!(parcel.local_id as i64, number(want, "localId"));
    assert_eq!(parcel.owner.to_string(), text(want, "ownerId"));
    assert_eq!(parcel.name.as_str(), text(want, "name"));
    assert!(
        !seeded.parcels().iter().any(|old| old.id == parcel.id),
        "the reloaded parcel is the clear's own new global id, not one of the two \
         the refusal protected: a restart reads back the replacement, which is the \
         leg the dropped store lost"
    );
}

/// Q703 FIX A: a `land clear` whose removals would not fit behind the pending
/// list refuses **before** it publishes the map, the way the store's own bound
/// refuses it.
///
/// The defect the review's probe recorded: the arm reserved the reset's store
/// but not its deletions, so a clear behind 65,535 unrelated pending removals
/// published the map and answered success naming both parcels while
/// `requeue_removals` kept only the prefix that fit on `region.land-removals` —
/// the second parcel's row was never deleted, survived the drain and came back
/// on the reload. Pin10 removes every old id (`LandManagementModule.cs`
/// 890-895), so the reservation covers the store **and** all the deletions
/// before the map is published, and a refusal there costs nothing.
///
/// The second half is the drain and the reload the review asks for: once the
/// channel has room the same clear runs, both of its removals are applied to a
/// copied fixture store that holds both old rows first, and the reload reads
/// back the one parcel the reset leaves.
#[tokio::test]
async fn a_full_removals_list_refuses_the_reset_before_it_publishes_the_map() {
    let record = pin_reset();
    let estate = pin_estate_owner(&record);
    let (mut scene, _sent, _feed, seeded) = scene_before_the_clear(estate);

    // The writer's four-slot channel is blocked, and the pending removals list
    // is one short of `region.land-removals`, so the clear's two removals do
    // not fit: 65,535 + 2 > 65,536.
    for _ in 0..4 {
        scene
            .backup_tx
            .try_send(crate::persist::QueuedBackup {
                batch: crate::persist::BackupBatch::default(),
                land: None,
                removals: Vec::new(),
                done: None,
                finish: false,
            })
            .expect("the four-slot channel takes its fillers");
    }
    let bound =
        usize::try_from(crate::persist::MAX_LAND_REMOVALS - 1).expect("the bound fits a usize");
    let fillers: Vec<Uuid> = (0..bound)
        .map(|i| Uuid::from_u128(0x1415_9296_0000_0000_0000_0000_0000 + i as u128))
        .collect();
    let filler_set: std::collections::HashSet<Uuid> = fillers.iter().copied().collect();
    assert!(
        !seeded
            .parcels()
            .iter()
            .any(|parcel| filler_set.contains(&parcel.id)),
        "the filler ids collide with the seeded parcels"
    );
    scene.land_queue.removals.extend(fillers.iter().copied());

    let west = Scene::stored_land_write(&seeded, 1).expect("a held parcel stores");
    let east = Scene::stored_land_write(&seeded, 2).expect("a held parcel stores");

    let refused = run_land_clear(&mut scene);
    assert!(!refused.reset, "the reset ran no reset");
    assert_eq!(
        refused.refusal,
        Some(crate::land_console::LandClearRefusal::WriterFull),
        "the refusal names the leg"
    );
    assert!(refused.removed.is_empty(), "no parcel was dropped");
    assert!(
        Arc::ptr_eq(
            scene.parcels.as_ref().expect("the scene holds a map"),
            &seeded
        ),
        "the map the region started with is still the live one"
    );
    assert_eq!(
        scene.land_queue.removals.len(),
        bound,
        "the unrelated removals the writer has not taken are untouched"
    );
    assert!(
        scene.land_queue.pending.is_empty(),
        "the reset's store was never queued"
    );

    // The drain: the channel takes its fillers again, so the flush below has
    // room and the removals list leaves the frame as one message.
    for _ in 0..4 {
        take_queued(&mut scene).expect("the four fillers leave");
    }
    scene.flush_pending_land();
    assert!(
        scene.land_queue.removals.is_empty(),
        "the unrelated removals left the frame"
    );

    let cleared = run_land_clear(&mut scene);
    assert!(cleared.reset);
    assert_eq!(cleared.refusal, None);
    assert_eq!(cleared.removed.len(), 2, "the two parcels the clear drops");

    // The messages, applied the way the region's writer applies each. Both old
    // rows are seeded first, so the two deletions have something to delete and
    // the row the truncation used to drop is a fact this test catches rather
    // than assumes.
    let dir = ferroan_testkit::TempDir::new("ferroan-scene-land-console-full-removals");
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
    let sqlite = pool.sqlite().expect("the pool is SQLite");
    crate::persist::store_land_object(&pool, RESTARTED, &west)
        .await
        .expect("the west row stores");
    crate::persist::store_land_object(&pool, RESTARTED, &east)
        .await
        .expect("the east row stores");
    assert_eq!(
        land_rows(sqlite, RESTARTED).await,
        2,
        "both old rows exist before the drain"
    );

    // Every message the frame queued, applied the way the writer applies it.
    // The filler removals target no row this store holds — their ids are
    // asserted disjoint from the seeded map above, and the rows are counted and
    // read back from the table below — so they are counted and not executed:
    // 65,535 no-op transactions would prove the same fact far slower.
    let mut applied = Vec::new();
    let mut skipped = 0usize;
    let mut messages = 0;
    loop {
        let mut drained = 0;
        while let Some(queued) = take_queued(&mut scene) {
            drained += 1;
            messages += 1;
            for removed in &queued.removals {
                if filler_set.contains(removed) {
                    skipped += 1;
                    continue;
                }
                crate::persist::remove_land_object(&pool, *removed)
                    .await
                    .expect("the removal runs");
                applied.push(*removed);
            }
            if let Some(store) = &queued.land {
                crate::persist::store_land_object(&pool, RESTARTED, store)
                    .await
                    .expect("the store runs");
            }
        }
        if drained == 0
            && scene.land_queue.pending.is_empty()
            && scene.land_queue.removals.is_empty()
        {
            break;
        }
        scene.flush_pending_land();
    }
    assert_eq!(skipped, bound, "every unrelated removal left untouched");
    assert_eq!(
        applied,
        vec![west.parcel.id, east.parcel.id],
        "both of the clear's removals ran — the review's dropped row is the one \
         `requeue_removals` used to truncate away"
    );
    assert!(
        messages >= 2,
        "the reset's store and its removals both left"
    );
    assert_eq!(
        land_rows(sqlite, RESTARTED).await,
        1,
        "one row: the reset's parcel, both old rows deleted"
    );

    let reloaded = crate::parcels::open_stored_parcels_at(
        Some(&connection),
        crate::objects::ObjectStoreKind::Sqlite,
        RESTARTED,
        [256, 256],
        estate,
        CLAIM,
    )
    .await
    .expect("the store loads");
    assert_eq!(reloaded.parcels().len(), 1);
    let parcel = &reloaded.parcels()[0];
    let want = &record["parcels"][0];
    assert_eq!(parcel.local_id as i64, number(want, "localId"));
    assert_eq!(parcel.owner.to_string(), text(want, "ownerId"));
    assert_eq!(parcel.name.as_str(), text(want, "name"));
    assert!(
        !seeded.parcels().iter().any(|old| old.id == parcel.id),
        "the reloaded parcel is the clear's own new global id, not one of the two \
         the refusal protected: a restart reads back the replacement, which is the \
         leg the truncation used to leave behind"
    );
}
