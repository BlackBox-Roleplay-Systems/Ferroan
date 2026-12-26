// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The Q734 admin doors' frame half over hand-built scenes: the heightmap
//! gate and its drain apply, and the XML load and save walks. Every
//! expectation is the pin's own, cited to the line it answers; the evidence
//! channel — C# loads the files Ferroan wrote, and the other way round — is
//! the commit-5 oracle, not these tests.

use super::*;

const ONE: &str = "71234567-89ab-cdef-0123-456789abcdef";
const TWO: &str = "71234567-89ab-cdef-0123-456789abcde0";

fn v1_group(uuid: &str) -> String {
    format!(
        "<SceneObjectGroup><RootPart><SceneObjectPart>\
         <UUID>{uuid}</UUID>\
         </SceneObjectPart></RootPart><OtherParts /></SceneObjectGroup>"
    )
}

fn v2_group(uuid: &str) -> String {
    format!(
        "<SceneObjectGroup><SceneObjectPart>\
         <UUID>{uuid}</UUID>\
         </SceneObjectPart></SceneObjectGroup>"
    )
}

fn scene_doc(groups: &[String]) -> Vec<u8> {
    format!("<scene>\n{}\n</scene>\n", groups.join("\n")).into_bytes()
}

/// A v2 group whose two parts carry the ids the document wrote: the root at 17
/// under a parent the walk must zero, the child at 18 parented to it. Both sit
/// far above what a bare scene's allocator answers — its counter starts at the
/// current nanosecond — so a walk that drew unconditionally would place the
/// group somewhere else entirely and the reads below would find nothing.
fn v2_linked_group() -> String {
    format!(
        "<SceneObjectGroup><SceneObjectPart>\
         <UUID>{ONE}</UUID><LocalId>17</LocalId><ParentID>99</ParentID>\
         </SceneObjectPart>\
         <SceneObjectPart>\
         <UUID>{TWO}</UUID><LocalId>18</LocalId><ParentID>17</ParentID>\
         </SceneObjectPart>\
         <OtherParts /></SceneObjectGroup>"
    )
}

/// A 16-metre map: small enough to build, large enough that
/// `compress::land_layers` answers one patch, so the layers re-read is not
/// vacuous, and its extent (16, 16) differs from the bare scene's default
/// (256, 256), so the extent re-read is not either.
fn small_map(value: f32) -> Heightmap {
    Heightmap::from_cells(16, 16, vec![value; 16 * 16])
}

/// The gate answers, and only a gated install queues
/// (`TerrainModule.cs` 366-371 and 462).
#[test]
fn the_gate_answers_and_only_a_gated_install_queues() {
    let mut scene = bare_scene();
    let live = small_map(0.0);
    // The size gate names the live map's own target.
    assert_eq!(
        scene.admin_install_heightmap(
            HeightmapInstall::Replace(Heightmap::from_cells(8, 8, vec![0.0; 64])),
            Some(&live),
        ),
        Err(HeightmapInstallRefusal::WrongSize {
            width: 16,
            height: 16
        })
    );
    assert!(
        scene.pending_terrain_install.is_none(),
        "a refused install must not queue"
    );
    // The merge's null channel is the pin's null-reference.
    assert_eq!(
        scene.admin_install_heightmap(HeightmapInstall::Merge(live.clone()), None),
        Err(HeightmapInstallRefusal::NoChannel)
    );
    assert!(scene.pending_terrain_install.is_none());
    // A like-sized replace gates and queues.
    scene
        .admin_install_heightmap(HeightmapInstall::Replace(live.clone()), Some(&live))
        .expect("a like-sized replace gates");
    assert!(scene.pending_terrain_install.is_some());
}

/// The drain's replace: the channel swaps whole, and the layers, the extent
/// and the bake re-read off what it left (`UpdateBakedMap`, 752-758).
#[test]
fn a_replace_swaps_the_map_and_re_reads_the_layers_extent_and_bake() {
    let mut scene = bare_scene();
    assert!(scene.baked.is_none());
    let mut map = Some(small_map(0.0));
    let mut layers = Vec::new();
    super::super::scene_admin_heightmap::apply_install(
        &mut map,
        &mut layers,
        &mut scene,
        HeightmapInstall::Replace(small_map(2.5)),
    );
    let map = map.expect("the replace installs a map");
    assert!(
        map.cells().iter().all(|cell| *cell == 2.5),
        "the replace swaps the whole channel"
    );
    assert_eq!(
        layers.len(),
        1,
        "the layers re-read off the installed map, one patch for 16 metres"
    );
    assert_eq!(layers, compress::land_layers(&map));
    assert_eq!(
        scene.character_extent,
        (16.0, 16.0),
        "the extent re-reads off the installed map, not the startup default"
    );
    assert_eq!(
        scene.baked.as_ref().expect("the bake lands").cells().len(),
        16 * 16,
        "UpdateBakedMap's copy lands"
    );
}

/// A RAW32 body with one non-zero sample in each of five patches of a 256 by
/// 256 square, and nothing else: the shape the recording's channel node cannot
/// carry, because the replay reads the live frame map and the frame's terrain
/// check has spent its taints by then.
fn sparse_body() -> Vec<u8> {
    let mut cells = vec![0.0f32; 256 * 256];
    for (x, y) in [(0, 0), (255, 0), (16, 32), (0, 255), (255, 255)] {
        cells[y * 256 + x] = 12.5;
    }
    let mut body = Vec::with_capacity(cells.len() * 4);
    for value in &cells {
        body.extend_from_slice(&value.to_le_bytes());
    }
    body
}

/// The file branch end to end: the decoded channel's taints reach the installed
/// map, the frame's terrain check spends them into the patches the viewers are
/// sent and the save flag, and the tick hands the live terrain row to the store
/// (`TerrainModule.cs` 355-400 installs, 907-942 sends, 949-971 stores). The
/// all-zero half is the same walk with nothing to send: the pin's indexer taints
/// no cell the `ClearLand(0f)` base already held, so the check finds no patch
/// and the tick stores nothing.
#[test]
fn a_file_load_leaves_the_map_tainted_and_the_tick_stores_the_row() {
    let run = |body: Vec<u8>| {
        let mut scene = bare_scene();
        let (tx, mut rx) = super::super::terrain_channel();
        scene.terrain_tx = tx;
        let mut map = Some(Heightmap::from_cells(256, 256, vec![0.0; 256 * 256]));
        let mut layers = Vec::new();
        let decoded = crate::load_raw32(&body).expect("the body decodes");
        super::super::scene_admin_heightmap::apply_install(
            &mut map,
            &mut layers,
            &mut scene,
            HeightmapInstall::Replace(decoded),
        );
        // The install queues the baked row and nothing else: `UpdateBakedMap`
        // stores the bake on its own, and the tick is what stores the live row.
        let baked = match rx.try_recv() {
            Ok(super::super::TerrainSaveJob::Baked(baked)) => baked.cells().to_vec(),
            Ok(job) => panic!("the install handed off {job:?}, not the baked row"),
            Err(error) => panic!("the install queued nothing: {error:?}"),
        };
        let map = map.as_mut().expect("the replace installs a map");
        let tainted = map.tainted_patches();
        scene.terrain_check(map);
        let spent = map.tainted_patches() == 0;
        let raised = map.terrain_tick_pending();
        scene.terrain_tick(map);
        let cleared = !map.terrain_tick_pending();
        let stored = match rx.try_recv() {
            Ok(super::super::TerrainSaveJob::Tick(stored)) => Some(stored.cells().to_vec()),
            Ok(job) => panic!("the tick handed off {job:?}, not the terrain row"),
            Err(tokio::sync::mpsc::error::TryRecvError::Empty) => None,
            Err(error) => panic!("the tick's channel: {error:?}"),
        };
        (tainted, baked, spent, raised, cleared, stored)
    };

    let (tainted, baked, spent, raised, cleared, stored) = run(sparse_body());
    assert_eq!(
        tainted, 5,
        "the installed channel carries the taints the file's samples earned"
    );
    assert_eq!(baked[0], 12.5, "the bake lands whatever the taints are");
    assert!(spent, "the check cleared every taint");
    assert!(raised, "the check raised the save flag");
    assert!(cleared, "the tick spent the flag");
    let stored = stored.expect("the tick handed the live terrain row to the store");
    assert_eq!(stored[0], 12.5, "the row is the installed map's");
    assert_eq!(stored[255], 12.5);
    assert_eq!(stored[1], 0.0, "the flat ground stayed flat");

    // The same walk over an all-zero file. The bake still lands, as the pin's
    // `UpdateBakedMap` runs whatever the channel holds — and that is the gap a
    // clear installed map left: no patch is sent, the flag stays clear, the tick
    // stores no row, and the next start reloads the previous live terrain.
    let (tainted, baked, _spent, raised, _cleared, stored) = run(vec![0u8; 256 * 256 * 4]);
    assert_eq!(
        tainted, 0,
        "an all-zero file taints nothing, as the pin's indexer taints nothing"
    );
    assert_eq!(baked[0], 0.0, "the bake lands either way");
    assert!(!raised, "the check found no patch, so the flag stays clear");
    assert!(stored.is_none(), "the tick stored no terrain row");
}

/// The drain's merge: the zero-rotation branch assigns the incoming heights
/// over the live cells — not adds to them (`merge.rs` 122-133, the pin's
/// `m_channel.Merge` at 462).
#[test]
fn a_merge_writes_the_incoming_cells_over_the_live_map() {
    let mut scene = bare_scene();
    let mut map = Some(small_map(7.0));
    let mut layers = Vec::new();
    let mut cells = vec![1.5f32; 16 * 16];
    // The layout is `y * width + x` (height.rs 501), so cell (1, 1) is index 17.
    cells[17] = 3.25;
    let incoming = Heightmap::from_cells(16, 16, cells);
    super::super::scene_admin_heightmap::apply_install(
        &mut map,
        &mut layers,
        &mut scene,
        HeightmapInstall::Merge(incoming),
    );
    let map = map.as_ref().expect("the merge keeps the live map");
    assert_eq!(
        map.cell_height(1, 1),
        3.25,
        "the incoming cell's height is assigned, not added"
    );
    assert_eq!(map.cell_height(0, 0), 1.5);
    assert_eq!(map.cell_height(15, 15), 1.5);
    assert_eq!(layers, compress::land_layers(map));
}

/// The v1 load adds every group with fresh uuids, because the admin path
/// hardcodes `newIDS: true` (`RemoteAdminPlugin.cs` 1859 →
/// `SceneXmlLoader.cs` 65).
#[test]
fn the_v1_load_adds_every_group_with_fresh_uuids() {
    let mut scene = bare_scene();
    let document = scene_doc(&[v1_group(ONE), v1_group(TWO)]);
    scene
        .admin_load_xml(&document, SceneXmlFormat::Original)
        .expect("the document loads");
    let roots = scene.objects.live_roots();
    assert_eq!(roots.len(), 2, "both groups of the document are live");
    for root in roots {
        let (part, _) = scene.objects.parts_of(root).expect("a root reads");
        assert_ne!(part.uuid.to_string(), ONE, "the reset replaces the uuid");
        assert_ne!(part.uuid.to_string(), TWO, "the reset replaces the uuid");
        assert_eq!(part.local_id, root, "the root's local id is its address");
    }
}

/// The v2 load has no reset (`SceneXmlLoader.cs` 274-275): the uuids stand as
/// written.
#[test]
fn the_v2_load_adds_every_group_with_the_uuids_it_was_written_with() {
    let mut scene = bare_scene();
    let document = scene_doc(&[v2_group(ONE), v2_group(TWO)]);
    scene
        .admin_load_xml(&document, SceneXmlFormat::Xml2)
        .expect("the document loads");
    let mut uuids: Vec<String> = scene
        .objects
        .live_roots()
        .iter()
        .map(|root| {
            let (part, _) = scene.objects.parts_of(*root).expect("a root reads");
            part.uuid.to_string()
        })
        .collect();
    uuids.sort();
    let mut expected = vec![ONE.to_string(), TWO.to_string()];
    expected.sort();
    assert_eq!(uuids, expected, "the v2 walk keeps the document's uuids");
}

/// The v2 add walk draws an id only for a zero: `AttachToScene` keeps the
/// `LocalId` the document wrote for the root (SceneObjectGroup.cs 2385-2386)
/// and for each child (2391-2406), zeroes the root's own parent (2383-2384)
/// and parents every child to the root (2404). The v1 walk resets the ids
/// before the walk runs, so this is the v2 half of the guard the two formats
/// share, read back off the placed group rather than off the document.
#[test]
fn a_v2_load_keeps_the_local_ids_the_document_wrote() {
    let mut scene = bare_scene();
    let document = scene_doc(&[v2_linked_group()]);
    scene
        .admin_load_xml(&document, SceneXmlFormat::Xml2)
        .expect("the document loads");
    assert_eq!(
        scene.objects.live_roots(),
        vec![17],
        "the root is placed under the local id the document wrote"
    );
    let (root, root_of_root) = scene.objects.parts_of(17).expect("the root reads");
    assert_eq!(root.local_id, 17, "the root keeps its own local id");
    assert_eq!(root.parent_id, 0, "the root's own parent is zeroed");
    assert_eq!(root_of_root.local_id, 17, "the root is its own root");
    let (child, child_root) = scene.objects.parts_of(18).expect("the child reads");
    assert_eq!(child.local_id, 18, "the child keeps its own local id");
    assert_eq!(child.parent_id, 17, "the child is parented to the root");
    assert_eq!(
        child_root.local_id, 17,
        "the child reports the linkset's root, not itself"
    );
}

/// A malformed document is the parse refusal in both formats, and the scene
/// is untouched — the empty save proves it.
#[test]
fn a_malformed_document_refuses_and_leaves_the_scene_untouched() {
    let mut scene = bare_scene();
    for format in [SceneXmlFormat::Original, SceneXmlFormat::Xml2] {
        assert!(matches!(
            scene.admin_load_xml(b"<scene>", format),
            Err(SceneXmlLoadRefusal::Parse(_))
        ));
    }
    assert!(scene.objects.live_roots().is_empty());
    assert_eq!(
        scene.admin_save_xml(SceneXmlFormat::Original),
        "<scene>\n\n</scene>\n\n",
        "SavePrimsToXml 87 and 98 with no group between them"
    );
    assert_eq!(
        scene.admin_save_xml(SceneXmlFormat::Xml2),
        "<scene>\n</scene>\n",
        "SavePrimListToXml2 193 and 217 with no group between them"
    );
}

/// A node that reads as null is fatal on v1 — the pin's `newIDS` reset
/// dereferences it — and skipped on v2, whose null rides
/// `AddSceneObject`'s gate (`SceneGraph.cs` 446-450); neither rolls back.
#[test]
fn a_null_node_is_fatal_on_v1_and_skipped_on_v2_and_neither_rolls_back() {
    let mut scene = bare_scene();
    let document = scene_doc(&[v1_group(ONE), "<NotAGroup />".to_string(), v1_group(TWO)]);
    assert_eq!(
        scene.admin_load_xml(&document, SceneXmlFormat::Original),
        Err(SceneXmlLoadRefusal::NullNode)
    );
    assert_eq!(
        scene.objects.live_roots().len(),
        1,
        "the first group stays, as the pin's loop leaves it"
    );

    let mut scene = bare_scene();
    let document = scene_doc(&[v2_group(ONE), "<NotAGroup />".to_string(), v2_group(TWO)]);
    scene
        .admin_load_xml(&document, SceneXmlFormat::Xml2)
        .expect("the v2 walk skips the null node and goes on");
    assert_eq!(
        scene.objects.live_roots().len(),
        2,
        "the skipped node costs nothing"
    );
}

/// A uuid the scene already holds is refused and the walk goes on
/// (`SceneGraph.cs` 458-463): the refusal is logged, not thrown.
#[test]
fn a_uuid_the_scene_already_holds_refuses_the_group_and_the_load_goes_on() {
    let mut scene = bare_scene();
    let document = scene_doc(&[v2_group(ONE), v2_group(ONE)]);
    scene
        .admin_load_xml(&document, SceneXmlFormat::Xml2)
        .expect("the refusal is logged, not thrown");
    assert_eq!(scene.objects.live_roots().len(), 1);
}

/// The save writes the pin's own text in both formats, and either document
/// round-trips: v2 keeps the uuid and the name, v1 resets the uuid and keeps
/// the name.
#[test]
fn the_save_writes_both_formats_and_either_round_trips() {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::parse_str(ONE).expect("a uuid");
    part.name = "admin round".to_string();
    let mut scene = scene_with_group(vec![part]);
    scene.region_handle = 4242;

    let v1 = scene.admin_save_xml(SceneXmlFormat::Original);
    assert!(v1.starts_with("<scene>\n\n"), "SavePrimsToXml 87");
    assert!(v1.ends_with("</scene>\n\n"), "its 98");
    assert!(
        v1.contains("<RegionHandle>4242</RegionHandle>"),
        "the handle the scene stamps (AttachToScene 2381)"
    );
    assert!(v1.contains("<Name>admin round</Name>"));

    let v2 = scene.admin_save_xml(SceneXmlFormat::Xml2);
    assert!(v2.starts_with("<scene>\n"), "SavePrimListToXml2 193");
    assert!(v2.ends_with("</scene>\n"), "its 217");
    assert!(
        !v2.contains("<RootPart>"),
        "the v2 form writes the root part directly"
    );
    assert!(v2.contains("<RegionHandle>4242</RegionHandle>"));

    let mut loaded = bare_scene();
    loaded
        .admin_load_xml(v2.as_bytes(), SceneXmlFormat::Xml2)
        .expect("the saved v2 document loads");
    let roots = loaded.objects.live_roots();
    assert_eq!(roots.len(), 1);
    let (part, _) = loaded.objects.parts_of(roots[0]).expect("a root reads");
    assert_eq!(part.uuid.to_string(), ONE);
    assert_eq!(part.name, "admin round");

    let mut loaded = bare_scene();
    loaded
        .admin_load_xml(v1.as_bytes(), SceneXmlFormat::Original)
        .expect("the saved v1 document loads");
    let roots = loaded.objects.live_roots();
    assert_eq!(roots.len(), 1);
    let (part, _) = loaded.objects.parts_of(roots[0]).expect("a root reads");
    assert_ne!(part.uuid.to_string(), ONE, "the v1 read resets the uuid");
    assert_eq!(part.name, "admin round");
}
