// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The frame-side script-rez path (Q450d): the admission, the queue's two
//! refusals, and the placement's re-resolution, removal and the two assets the
//! scene cannot hold.
//!
//! `script_rez.rs`'s own tests cover the pure checks and the plan against the
//! pin's texts and order, and `fixtures/script-oracle/script-rez.txt` records
//! what the pinned region does with a real scene. Neither reaches the wiring
//! between them — `TerrainFrame::script_rez`'s request, `Scene::script_rez_call`'s
//! queue, `Scene::script_rez_place`'s stored writes — so this does.
//!
//! The scene is the hand-built one the culling tests use, with its queue
//! replaced by one the test holds: keeping the receiver is the admitted case,
//! dropping it is the closed case and filling it without reading is the full
//! one. That is the whole of the region's worker as far as these guards care,
//! and it needs no runtime, because every answer is read with `try_recv`.
//!
//! Every placement here passes an empty group-service map (Q876's second review
//! finding). The region's worker fetches the job owner's memberships beside the
//! asset and these scenes hold no groups client, so the empty map answers what
//! the viewer-keyed copy answered before: no push has landed for an owner who is
//! not a viewer, and the parcel's own arms decide. The gate that reads a
//! carried map is covered in `tests/permission_facts.rs`.

use super::*;

use crate::inventory_rez::RezAsset;
use crate::script_rez::{Refusal, ScriptRezAnswer, ScriptRezRequest};

const HOST: u128 = 0x5101;
const ROOT: u128 = 0x5105;
const OWNER: u128 = 0x5202;
const ITEM: u128 = 0x5103;
const ASSET: u128 = 0x5104;
const AT: [f32; 3] = [128.0, 128.0, 25.0];
/// The group the parcel is deeded to, and the stranger who owns it instead of
/// the item's owner, so the rez gate's owner arm stays closed
/// ([`the_carried_group_answer_reaches_the_rez_gate`]'s parcel).
const GROUP: u128 = 0x5203;
const STRANGER: u128 = 0x5204;
/// `PermissionsModule.cs` 72 and 70: `CreateGroupObjects` is `1 << 26` on the
/// parcel and `AllowRez` is `1 << 25` in the group's powers.
/// `object_permissions.rs` holds both privately; `tests/permission_facts.rs`
/// quotes them the same way.
const CREATE_GROUP_OBJECTS: u32 = 1 << 26;
const ALLOW_REZ: u64 = 1 << 25;

/// The object item the prim holds: an `InventoryType.Object` row named `box`,
/// copyable, which is what `RezChecked`'s lookup and type check admit.
fn object_item() -> crate::objects::InventoryItem {
    crate::objects::InventoryItem {
        item_id: Uuid::from_u128(ITEM),
        asset_id: Uuid::from_u128(ASSET),
        inv_type: crate::INV_TYPE_OBJECT,
        asset_type: crate::take::ASSET_TYPE_OBJECT,
        name: "box".to_owned(),
        owner_id: Uuid::from_u128(OWNER),
        current_permissions: ferroan_types::PERM_ALL_EFFECTIVE,
        next_permissions: ferroan_types::PERM_ALL_EFFECTIVE,
        everyone_permissions: ferroan_types::PERM_ALL_EFFECTIVE,
        group_permissions: ferroan_types::PERM_ALL_EFFECTIVE,
        running: true,
        perms_granter: Uuid::nil(),
        perms_mask: 0,
        owner_changed: false,
        ..crate::xml::blank_item(0)
    }
}

/// A scene with one prim holding one object item, and the queue the frame
/// thread admits into.
///
/// The prim carries the name the pin's failure text quotes (`m_host.ParentGroup`
/// at Scene.Inventory.cs 3472); the parcel the placement needs is
/// [`scene_with_parts`]'s.
fn rez_scene() -> (Scene, ScriptRezQueue) {
    let mut prim = cube(HOST, AT);
    prim.parts[0].shape.pcode = 9;
    prim.parts[0].name = "Prim".to_owned();
    prim.parts[0].owner_id = Uuid::from_u128(OWNER);
    prim.parts[0].items = vec![object_item()];
    scene_with_parts(prim.parts)
}

/// A linkset whose **root holds nothing** and whose child holds the item, the
/// shape the pin reads: `FindInventoryItem` searches `m_host.TaskInventory`
/// (`LSLSystemAPI.cs` 19522-19523) and `Scene.RezObject` removes from
/// `sourcePart.Inventory` (`Scene.Inventory.cs` 3366-3368), the same part both
/// times. `StoredScene::admit` takes the group's first part as the root and
/// gives the rest `parent_id = root_id` (`stored_scene.rs` 1610-1619), so the
/// order is the whole of the linkset.
fn child_scene() -> (Scene, ScriptRezQueue) {
    let mut root = cube(ROOT, AT);
    root.parts[0].name = "Root".to_owned();
    root.parts[0].owner_id = Uuid::from_u128(OWNER);
    let mut child = cube(HOST, AT);
    child.parts[0].shape.pcode = 9;
    child.parts[0].name = "Child".to_owned();
    child.parts[0].owner_id = Uuid::from_u128(OWNER);
    child.parts[0].items = vec![object_item()];
    let parts = vec![root.parts.remove(0), child.parts.remove(0)];
    scene_with_parts(parts)
}

/// One group's parts as a scene with the queue the frame thread admits into.
fn scene_with_parts(parts: Vec<crate::ObjectPart>) -> (Scene, ScriptRezQueue) {
    let (tx, rx) = script_rez_channel();
    let mut scene = object_scene(
        vec![crate::ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts,
        }],
        crate::culling::settings(true, false, 5000.0, 32.0),
    );
    // The region carries the one parcel the item's owner holds: `Scene::can_rez_at`
    // (frame.rs 13357) answers false with no parcel map at all, its guard at
    // 13370–13372, so without one the placement refuses before it reads the
    // asset. Line numbers move; the symbol is the citation.
    scene.parcels = Some(Arc::new(crate::parcels::test_parcel_cover(
        Uuid::from_u128(OWNER),
        0,
    )));
    scene.script_rez_tx = tx;
    (scene, rx)
}

fn request(item: &str, position: [f32; 3]) -> ScriptRezRequest {
    ScriptRezRequest {
        caller: SceneOwner::Part(Uuid::from_u128(HOST)),
        item: item.to_owned(),
        item_unpaired_unit: false,
        position,
        velocity: [0.0; 3],
        rotation: [0.0, 0.0, 0.0, 1.0],
        parameter: 7,
        at_root: false,
    }
}

fn oneshot_pair() -> (
    tokio::sync::oneshot::Sender<ScriptRezAnswer>,
    tokio::sync::oneshot::Receiver<ScriptRezAnswer>,
) {
    tokio::sync::oneshot::channel()
}

/// The bytes Q73's oracle recorded for one of its cases: the `xml` the pinned
/// code wrote, with the NUL `Utils.StringToBytes` terminates it with when the
/// recording flags one, so the plan reads what the C# region read and not what
/// Ferroan's writer would. The case is named rather than the SHA-256 key the
/// asset is filed under, and a case the fixture no longer holds fails here
/// rather than quietly handing back some other document.
fn recorded_asset_bytes(name: &str) -> Vec<u8> {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../../../../../fixtures/rez/cases.json"))
            .expect("the rez fixture is JSON");
    let recorded = fixture["cases"]
        .as_array()
        .expect("the fixture holds a case list")
        .iter()
        .find(|entry| entry["input"]["name"].as_str() == Some(name))
        .unwrap_or_else(|| panic!("the fixture holds no {name} case"));
    let key = recorded["expected"]["asset"]
        .as_str()
        .unwrap_or_else(|| panic!("{name} recorded no asset key"));
    let asset = &fixture["assets"][key];
    let mut data = asset["xml"]
        .as_str()
        .unwrap_or_else(|| panic!("{key}: the asset holds no xml"))
        .to_owned()
        .into_bytes();
    if asset["nul"].as_bool().expect("the asset's nul flag") {
        data.push(0);
    }
    data
}

/// The asset [`recorded_asset_bytes`] names, as the worker hands it back.
fn recorded_asset(name: &str) -> RezAsset {
    RezAsset::Data(recorded_asset_bytes(name))
}

/// The object document the worker hands back: the pin's own plain
/// `<SceneObjectGroup>`, the asset the `took-single` case's C# rez read.
fn pin_asset() -> RezAsset {
    recorded_asset("took-single")
}

/// One request through the frame loop's own dispatcher (frame.rs 7435–7441),
/// the way `TerrainFrame::request` drives it: no heightmap, no terrain layers,
/// no frame, no physics.
fn dispatch(request: Request, scene: &mut Scene) -> bool {
    answer(request, scene, None, &[], 0, no_physics(), None)
}

/// `ferroan_limit_hits_total{limit="<id>",action="refuse"}`.
fn refusals(id: &str) -> u64 {
    let prefix = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"refuse\"}} ");
    for line in ferroan_diag::metrics().lines() {
        if let Some(rest) = line.strip_prefix(&prefix) {
            return rest.parse().expect("the counter is a number");
        }
    }
    0
}

#[test]
fn a_refusal_answers_at_once_and_the_queue_stays_empty() {
    let (mut scene, mut queue) = rez_scene();
    let (tx, mut rx) = oneshot_pair();
    scene.script_rez_call(request("nowhere", AT), tx);
    let got = rx.try_recv().expect("a refusal answers without the queue");
    assert_eq!(got.refusal, Some(Refusal::ItemNotFound));
    assert!(
        queue.try_recv().is_err(),
        "a refusal must not reach the worker"
    );
}

#[test]
fn an_admitted_call_queues_the_hosts_facts_and_the_scenes_answers() {
    let (mut scene, mut queue) = rez_scene();
    scene.objects.set_bypass_permissions(false);
    scene.objects.set_propagate_permissions(false);
    let (tx, _rx) = oneshot_pair();
    scene.script_rez_call(request("box", AT), tx);
    let Ok((job, reply)) = queue.try_recv() else {
        panic!("an admitted call must reach the worker");
    };
    assert_eq!(job.source_part, Uuid::from_u128(HOST));
    assert_eq!(job.owner, Uuid::from_u128(OWNER));
    assert_eq!(job.item.name, "box");
    assert_eq!(job.item.asset_id, Uuid::from_u128(ASSET));
    assert_eq!(job.position, AT);
    assert_eq!(job.parameter, 7);
    assert_eq!(job.group_name, "Prim");
    // The three the scene answers, read at the call and carried on the job.
    assert!(!job.bypass, "the stored bypass answer rides the job");
    assert!(!job.propagate);
    assert!(!job.die_at_edge);
    // The reply is the caller's, and it is still open: the worker answers it.
    assert!(reply.send(ScriptRezAnswer::job_queue()).is_ok());
}

#[test]
fn the_queue_caps_at_sixteen_jobs_and_a_closed_queue_answers_the_same() {
    // The refusal counter is process-global, so this test takes the lock in
    // turn, as the buy and crossing bound tests do.
    static SCRIPT_REZ_METRICS: Mutex<()> = Mutex::new(());
    let _guard = SCRIPT_REZ_METRICS.lock().unwrap();

    let (mut scene, mut queue) = rez_scene();
    let before = refusals(ferroan_diag::REGION_SCRIPT_REZ_JOBS);
    // The documented value, so moving the constant leaves this red rather than
    // green: `docs/limits/region.script-rez-jobs.md` says 16 jobs, and the
    // fill loop and the readback below are both written against it.
    assert_eq!(SCRIPT_REZ_JOBS, 16);
    // The bound counts jobs in flight and not jobs buffered, so nothing is read
    // while the loop runs: the sixteen go in and stay.
    for _ in 0..SCRIPT_REZ_JOBS {
        let (tx, _rx) = oneshot_pair();
        scene.script_rez_call(request("box", AT), tx);
    }
    // Sixteen jobs are in flight; the seventeenth is refused and reported.
    let (tx, mut rx) = oneshot_pair();
    scene.script_rez_call(request("box", AT), tx);
    let got = rx.try_recv().expect("a full queue answers at once");
    assert_eq!(got.refusal, Some(Refusal::JobQueue));
    assert_eq!(got.error, None, "the pin has no text for Ferroan's queue");
    assert_eq!(got.sleep_ms, 0);
    assert!(!got.rezzed());
    assert_eq!(
        refusals(ferroan_diag::REGION_SCRIPT_REZ_JOBS),
        before + 1,
        "the bound reports"
    );
    let mut held = 0;
    while queue.try_recv().is_ok() {
        held += 1;
    }
    assert_eq!(
        held, SCRIPT_REZ_JOBS,
        "the bound is jobs in flight, not jobs refused"
    );

    // A closed queue — the worker gone — answers the same refusal, and the
    // caller is not left holding an answer nobody will send.
    let (mut scene, queue) = rez_scene();
    drop(queue);
    let (tx, mut rx) = oneshot_pair();
    scene.script_rez_call(request("box", AT), tx);
    let got = rx.try_recv().expect("a closed queue answers at once");
    assert_eq!(got.refusal, Some(Refusal::JobQueue));
}

#[test]
fn the_placement_refuses_a_part_or_an_item_that_left_the_scene() {
    // The queue is a window the pin does not have: `Scene.RezObject` reads
    // `sourcePart.Inventory` on the calling thread. A part or an item that left
    // inside it answers the pin's null rather than rezzing what the script never
    // asked for.
    //
    // The asset is a real one, and the last case places with it: a missing
    // asset refuses on its own (`a_missing_asset_is_the_pins_null`), so a test
    // that refused for that reason would stay green with the guard deleted.
    let (mut scene, mut queue) = rez_scene();
    let job = {
        let (tx, _rx) = oneshot_pair();
        scene.script_rez_call(request("box", AT), tx);
        queue.try_recv().expect("the job").0
    };

    // The item gone out of the prim: the job's snapshot names an item that is
    // no longer there.
    let mut gone_item = job.clone();
    gone_item.item.id = Uuid::from_u128(0x9999);
    let refused = scene.script_rez_place(gone_item, pin_asset(), &BTreeMap::new());
    assert_eq!(refused.refusal, Some(Refusal::RezFailed));
    assert!(!refused.rezzed());

    // The prim gone: its local id no longer resolves.
    let mut gone_part = job.clone();
    gone_part.caller = SceneOwner::Part(Uuid::from_u128(0x8888));
    let refused = scene.script_rez_place(gone_part, pin_asset(), &BTreeMap::new());
    assert_eq!(refused.refusal, Some(Refusal::RezFailed));

    // The same job with both still there places, so the two refusals above are
    // the guard's and not the asset's.
    let placed = scene.script_rez_place(job, pin_asset(), &BTreeMap::new());
    assert!(placed.rezzed(), "the asset must place on its own");
    assert_eq!(placed.roots.len(), 1);
}

#[test]
fn a_no_copy_item_leaves_the_prim_only_where_the_region_does_not_bypass() {
    // 3364–3368 takes a no-copy item out before anything is placed, and the
    // stored write is the frame's: the item leaves the prim and its inventory
    // serial steps.
    let asset = pin_asset();
    for bypass in [true, false] {
        let (mut scene, mut queue) = rez_scene();
        scene.objects.set_bypass_permissions(bypass);
        let job = {
            let (tx, _rx) = oneshot_pair();
            scene.script_rez_call(request("box", AT), tx);
            let (mut job, _reply) = queue.try_recv().expect("the job");
            // The item the call found is no-copy: `RezChecked`'s snapshot is
            // the prim's own row, so clear Copy on it and on the row.
            job.item.current_permissions &= !ferroan_types::PERM_COPY;
            job.bypass = bypass;
            job
        };
        let placed = scene.script_rez_place(job.clone(), asset.clone(), &BTreeMap::new());
        assert!(
            placed.rezzed(),
            "the object must place under bypass {bypass}"
        );
        assert_eq!(placed.roots.len(), 1);
        let local = scene
            .objects
            .local_id_of_uuid(Uuid::from_u128(HOST))
            .expect("the prim is in the scene");
        let items = scene
            .objects
            .parts_of(local)
            .map(|(part, _)| part.items.len())
            .expect("the prim is in the scene");
        if bypass {
            assert_eq!(items, 1, "a bypassed region keeps the item");
            assert!(!placed.consumed);
        } else {
            assert_eq!(items, 0, "3364–3368 took the item out");
            assert!(placed.consumed);
            assert_eq!(placed.consumed_id, Some(Uuid::from_u128(ITEM)));
        }
    }
}

/// The two dispatch arms a region's worker and a scene-call handler reach
/// through, driven the way the frame loop drives them. Every test above calls
/// the `Scene` methods directly; this one goes through `answer`, the frame
/// loop's own dispatcher, so the wiring between the request, the queue and the
/// stored write is covered as well — and the answer the caller holds is the one
/// the worker sent on the reply the call carried.
#[test]
fn the_dispatch_arms_carry_a_call_and_the_workers_asset() {
    let (mut scene, mut queue) = rez_scene();
    scene.objects.set_bypass_permissions(false);

    // A refusal leaves on the caller's own reply and never reaches the queue.
    let (caller, got) = oneshot_pair();
    assert!(dispatch(
        Request::ScriptRez {
            request: Box::new(request("nowhere", AT)),
            reply: caller,
        },
        &mut scene,
    ));
    let refused = got.blocking_recv().expect("the refusal answers the caller");
    assert_eq!(refused.refusal, Some(Refusal::ItemNotFound));
    assert!(
        queue.try_recv().is_err(),
        "a refusal must not reach the worker"
    );

    // An admitted call reaches the queue carrying the caller's reply, and the
    // worker's asset comes back through the second arm as the rezzed group.
    let (caller, got) = oneshot_pair();
    assert!(dispatch(
        Request::ScriptRez {
            request: Box::new(request("box", AT)),
            reply: caller,
        },
        &mut scene,
    ));
    let (job, reply) = queue.try_recv().expect("the admitted job");
    let (scripts, hand_off) = oneshot::channel();
    assert!(dispatch(
        Request::ScriptRezAsset {
            job: Box::new(job),
            reply,
            asset: pin_asset(),
            memberships: BTreeMap::new(),
            scripts,
        },
        &mut scene,
    ));
    let placed = got.blocking_recv().expect("the worker answers the caller");
    assert!(placed.rezzed());
    assert_eq!(placed.roots.len(), 1);
    // Q450e's hand-off follows the answer on the same dispatch: the recorded
    // object stores no LSL item, so the list is empty and the parameter is the
    // call's own. `the_hand_off_carries_what_the_placement_rezzed` reads a
    // non-empty list.
    let hand_off = hand_off.blocking_recv().expect("the frame hands over");
    assert_eq!(hand_off.start_parameter, 7);
    assert!(hand_off.is_empty());
    // 6496's `ScriptSleep(100)`, read as the pin's literal rather than as the
    // constant the code under test defines.
    assert_eq!(
        placed.sleep_ms, 100,
        "6496 leaves the sleep on a success too"
    );
    let local = scene
        .objects
        .local_id_of_uuid(Uuid::from_u128(HOST))
        .expect("the prim is in the scene");
    assert_eq!(
        scene
            .objects
            .parts_of(local)
            .map(|(part, _)| part.items.len()),
        Some(1),
        "a copyable item stays in the prim whatever the bypass answer"
    );
}

/// Divergence 2 ([docs/found/Q450d.md](../../../../../docs/found/Q450d.md))
/// through the production placement, which is where the review's harm lands:
/// [`crate::script_rez::plan`] refuses an asset the scene cannot hold, and the
/// frame must answer the pin's null and put **nothing** in the region rather
/// than insert the document's first member as a fresh single root.
///
/// Both recorded documents go through `script_rez_place`, the frame's own
/// worker arm: the linked one, one group of two parts, and the coalesced one,
/// two groups of one part each. Each answers [`Refusal::RezFailed`] with the
/// text `RezChecked` 6490–6495 shouts, sleeps nothing, takes no item — the
/// pin's consumption at 3364–3368 runs after the null at 3355 — and leaves the
/// region's prim count where it was.
#[test]
fn a_linked_or_coalesced_asset_answers_the_failure_text_and_places_nothing() {
    for case in ["linked-single", "took-coalesced"] {
        let (mut scene, mut queue) = rez_scene();
        scene.objects.set_bypass_permissions(false);
        let before = scene.objects.live_prim_count();
        let (tx, _rx) = oneshot_pair();
        scene.script_rez_call(request("box", AT), tx);
        let (job, _reply) = queue.try_recv().expect("the admitted job");
        let placed = scene.script_rez_place(job, recorded_asset(case), &BTreeMap::new());
        assert!(!placed.rezzed(), "{case}: nothing is placed");
        assert!(
            placed.roots.is_empty(),
            "{case}: the pin's result carries no key"
        );
        assert_eq!(placed.refusal, Some(Refusal::RezFailed), "{case}");
        assert_eq!(
            placed.error.as_deref(),
            Some(
                "Object 'Prim' is unable to create object 'box' at <128,128,25>. \
                 The object failed to rez"
            ),
            "{case}: 6492–6493 rounds each coordinate and joins with a bare comma"
        );
        assert_eq!(placed.sleep_ms, 0, "{case}: 6490–6495 leaves no sleep");
        assert!(!placed.consumed, "{case}: 3364–3368 never runs");
        assert_eq!(
            placed.scripts.len(),
            0,
            "{case}: Q450b's seam carries nothing"
        );
        assert_eq!(
            scene.objects.live_prim_count(),
            before,
            "{case}: no fresh single root entered the region"
        );
    }
}

/// The pin reads and writes the calling part's own inventory twice:
/// `FindInventoryItem` searches `m_host.TaskInventory` (`LSLSystemAPI.cs`
/// 19520–19527) and `Scene.RezObject` 3364–3368 takes the no-copy row out of
/// `sourcePart.Inventory` before placing. The stored removal takes the calling
/// part's local id, so the row leaves the child that holds it, the answer
/// reports the consumption, and the row's next call answers the lookup's miss
/// — the pin's close on rezzing the same no-copy item twice.
#[test]
fn a_no_copy_item_a_child_holds_is_rezzed_and_taken_from_the_child() {
    let (mut scene, mut queue) = child_scene();
    scene.objects.set_bypass_permissions(false);
    let child = scene
        .objects
        .local_id_of_uuid(Uuid::from_u128(HOST))
        .expect("the child is in the scene");
    let root = scene
        .objects
        .root_local(child)
        .expect("the linkset has a root");
    assert_ne!(root, child, "the fixture must be a linkset, not one prim");
    let serial_before = scene
        .objects
        .parts_of(child)
        .map(|(part, _)| part.inventory_serial)
        .expect("the child is in the scene");
    let crc_before = wire_crc_of(&scene, child);
    let job = {
        let (tx, _rx) = oneshot_pair();
        scene.script_rez_call(request("box", AT), tx);
        let (mut job, _reply) = queue.try_recv().expect("the job");
        // The item the call found is no-copy, so 3366 reads Copy clear.
        job.item.current_permissions &= !ferroan_types::PERM_COPY;
        job
    };
    let placed = scene.script_rez_place(job, pin_asset(), &BTreeMap::new());
    assert!(placed.rezzed(), "the object must still place");
    assert_eq!(placed.roots.len(), 1);
    assert!(placed.consumed, "3364–3368 took the row out of the child");
    assert_eq!(placed.consumed_id, Some(Uuid::from_u128(ITEM)));

    // The row left the part that held it and stepped that part's two counters:
    // the inventory serial once per removal (1490) and the block's wire CRC by
    // the removal's `ScheduleFullUpdate` (1494). The root, which never held
    // the row, is untouched.
    let child_after = scene
        .objects
        .parts_of(child)
        .map(|(part, _)| (part.items.len(), part.inventory_serial))
        .expect("the child is in the scene");
    assert_eq!(child_after.0, 0, "the child no longer holds the item");
    assert_eq!(
        child_after.1,
        Some(serial_before.unwrap_or(0).wrapping_add(1)),
        "the removal stepped the child's serial"
    );
    assert_eq!(
        wire_crc_of(&scene, child),
        crc_before.wrapping_add(1),
        "the child's revised block carries the full-update step"
    );
    assert_eq!(
        scene
            .objects
            .parts_of(root)
            .map(|(part, _)| part.items.len()),
        Some(0),
        "the root never held it"
    );

    // The pin's close on the unlimited rez: the row is gone from the calling
    // part's inventory, so the next call answers the lookup's miss — the
    // not-found text and the sleep of `RezChecked` 6472–6477 — and nothing
    // reaches the queue.
    let (tx, mut rx) = oneshot_pair();
    scene.script_rez_call(request("box", AT), tx);
    let answer = rx
        .try_recv()
        .expect("the refusal answers without the queue");
    assert_eq!(answer.refusal, Some(Refusal::ItemNotFound));
    assert_eq!(
        answer.error.as_deref(),
        Some("Unable to create requested object. Inventory item 'box' not found.")
    );
    assert_eq!(answer.sleep_ms, 100);
    assert!(
        queue.try_recv().is_err(),
        "the second call must not reach the worker"
    );
}

/// The wire CRC of one part's pending full update, read through the same view
/// the stored removal writes.
fn wire_crc_of(scene: &Scene, local_id: u32) -> u32 {
    scene
        .objects
        .view(local_id)
        .expect("the part is in the scene")
        .update
        .as_ref()
        .as_ref()
        .expect("the block builds")
        .wire_crc()
}

/// 6493 quotes `m_host.ParentGroup.Name`, and `SceneObjectGroup.Name` is
/// `RootPart.Name` (`SceneObjectGroup.cs` 590-598, whose own comment says the
/// name of an object grouping is always the same as its root part). For a
/// script in a linkset child the two differ, and the failure text must name the
/// root: the fixture's child is called "Child" and its root "Root", so reading
/// the calling part's own name answers "Child" and fails here.
#[test]
fn the_groups_name_the_failure_text_quotes_is_the_roots() {
    let (mut scene, mut queue) = child_scene();
    let (caller, _got) = oneshot_pair();
    scene.script_rez_call(request("box", AT), caller);
    let (job, _reply) = queue.try_recv().expect("the admitted job");
    assert_eq!(
        job.group_name, "Root",
        "6493 quotes ParentGroup.Name, which is the root part's name"
    );
    // The text the placement shouts from that field, composed the way
    // `script_rez_place` composes it, so the two halves are checked together.
    assert_eq!(
        Refusal::RezFailed.error("box", &job.group_name, [12.5, 40.0, 23.0]),
        Some(
            "Object 'Root' is unable to create object 'box' at <12,40,23>. The object failed to rez"
                .to_owned()
        )
    );
}

/// The group-service answer the region's worker carries beside the asset reaches
/// the placement's rez gate, and an empty one refuses (Q876's second review
/// finding).
///
/// The pin's `Scene.RezObject` hands `PermissionsModule.CanRezObject` the source
/// part's `OwnerID` (`Scene.Inventory.cs` 3498) and 1814 asks the service for
/// that owner's membership of the parcel's group by UUID, with no presence and
/// no client cache — so an owner who is not in the region still rez's on a
/// group-deeded parcel. The parcel here belongs to a stranger and carries
/// `CreateGroupObjects`, which closes the owner, `CreateObject` and
/// administrator arms, so the answer turns on the carried map alone; the owner
/// is in no scene at all, the shape a departure leaves. Red on the code before
/// the finding, whose `ScriptRezPlace` read the viewer-keyed copy and denied
/// this owner.
#[test]
fn the_carried_group_answer_reaches_the_rez_gate() {
    let (mut scene, mut queue) = rez_scene();
    scene.objects.set_bypass_permissions(false);
    let mut parcels =
        crate::parcels::test_parcel_cover(Uuid::from_u128(STRANGER), CREATE_GROUP_OBJECTS);
    parcels.set_group(Uuid::from_u128(GROUP));
    scene.parcels = Some(Arc::new(parcels));

    let (tx, _rx) = oneshot_pair();
    scene.script_rez_call(request("box", AT), tx);
    let (job, _reply) = queue.try_recv().expect("the admitted job");
    assert_eq!(
        job.owner,
        Uuid::from_u128(OWNER),
        "3498 passes the source part's OwnerID, and the job carries it"
    );

    // The owner holds no membership: 1814 answers false and the plan returns the
    // pin's null, which the placement answers with `RezFailed`'s text and places
    // nothing for.
    let before = scene.objects.live_prim_count();
    let refused = scene.script_rez_place(job.clone(), pin_asset(), &BTreeMap::new());
    assert_eq!(refused.refusal, Some(Refusal::RezFailed));
    assert!(!refused.rezzed());
    assert_eq!(
        scene.objects.live_prim_count(),
        before,
        "3355's null places nothing"
    );

    // The carried answer is the service's for that owner, so the same parcel
    // admits the same rez with the owner nowhere in the scene.
    let carried: BTreeMap<Uuid, u64> = [(Uuid::from_u128(GROUP), ALLOW_REZ)].into();
    let placed = scene.script_rez_place(job, pin_asset(), &carried);
    assert!(
        placed.rezzed(),
        "the owner's membership of the parcel's group must open the gate"
    );
    assert_eq!(placed.roots.len(), 1);
}

/// The recorded `given-legacy` document with its one stored inventory row
/// retyped as `InventoryType.LSL`.
///
/// No recorded case stores a script inside a rezzed object: the rez oracle's
/// cases rezzed the objects the pin's own tests built, and none of them carried
/// an LSL item, so the carrying is proved against a recorded document with one
/// field changed, and the change is the whole of the difference: the row's
/// `<InvType>` becomes the type `region_start.rs` records from the pin and
/// asserts, so [`crate::script_rez::plan`]'s `script_items` files the row among
/// the scripts it starts. The second assert is what keeps that true — a
/// document with another inventory row would make the rewrite no longer the
/// whole change. When this walk was written every section of
/// `fixtures/script-oracle/script-rez.txt` held `rez scripts 0` and a Ferroan
/// that dropped the list matched it; Q450e's own `scripted` section now holds
/// `rez scripts 1` beside the rezzed item's name.
fn lsl_carrying_asset() -> RezAsset {
    let bytes = recorded_asset_bytes("given-legacy");
    let text = String::from_utf8(bytes).expect("the recorded document is UTF-8");
    let (left, rest) = text
        .split_once("<InvType>7</InvType>")
        .expect("the recorded document holds its one inventory row");
    assert!(
        !rest.contains("<InvType>"),
        "the document holds a second inventory row, so the rewrite is no longer the whole change"
    );
    RezAsset::Data(format!("{left}<InvType>10</InvType>{rest}").into_bytes())
}

/// Q450e's hand-off through the frame's own worker arm: the answer carries the
/// placed group's script items and the call's parameter, and the hand-off
/// carries the same two things to the region's worker.
///
/// The list is compared against the answer's rather than hardcoded, because
/// `plan` re-keys the group's task inventory before it collects the scripts —
/// `reset_ids` before `script_items`, the pin's own order, `ResetIDs` at
/// `SceneObjectPartInventory.cs` 1265 and the call that starts them at 3472 —
/// so the ids the hand-off names are the reset ones and not the document's.
/// What the test pins is that the two carry one list, that the list is the
/// document's one LSL row by the name the document gave it, and that the
/// parameter is the call's and not a zero.
#[test]
fn the_hand_off_carries_what_the_placement_rezzed() {
    let (mut scene, mut queue) = rez_scene();
    scene.objects.set_bypass_permissions(false);
    let (caller, got) = oneshot_pair();
    assert!(dispatch(
        Request::ScriptRez {
            request: Box::new(request("box", AT)),
            reply: caller,
        },
        &mut scene,
    ));
    let (job, reply) = queue.try_recv().expect("the admitted job");
    let (scripts, hand_off) = oneshot::channel();
    assert!(dispatch(
        Request::ScriptRezAsset {
            job: Box::new(job),
            reply,
            asset: lsl_carrying_asset(),
            memberships: BTreeMap::new(),
            scripts,
        },
        &mut scene,
    ));
    let placed = got.blocking_recv().expect("the worker answers the caller");
    assert!(placed.rezzed(), "the recorded document rezzed nothing");
    assert_eq!(
        placed.scripts.len(),
        1,
        "the document holds one LSL row and the plan collected it"
    );
    let item = placed.scripts[0].clone();
    assert_eq!(
        item.name, "note",
        "the row the plan collected is not the document's own"
    );
    let hand_off = hand_off.blocking_recv().expect("the frame hands over");
    assert_eq!(hand_off.start_parameter, 7, "the call's parameter");
    assert_eq!(hand_off.start_parameter, placed.start_parameter);
    assert_eq!(
        hand_off.scripts.len(),
        placed.scripts.len(),
        "the hand-off and the answer carry one list"
    );
    let carried = hand_off.scripts[0].clone();
    assert_eq!(carried.part, item.part);
    assert_eq!(carried.item, item.item);
    assert_eq!(carried.name, item.name);
    assert_eq!(carried.asset_id, item.asset_id);
    assert_eq!(carried.running, item.running);
}

/// The hand-off is sent whether or not anyone is left to read the answer.
///
/// By the time the frame answers, `Scene.RezObject` has run: the object is in
/// the scene and the pin's `CreateScriptInstances` (3472) has been called. A
/// caller whose script died, or whose reply channel was dropped on the way back,
/// must not take the rezzed object's scripts with it — the pin starts them
/// whether or not the calling script is still there to hear `object_rez`. The
/// caller's end is dropped here, which is the shape that case takes: the answer's
/// `send` fails and is ignored, and the hand-off still arrives. What that rules
/// out is the arm answering with `reply.send(answer)?`, where a failed send would
/// end the arm before the hand-off was made.
#[test]
fn the_scripts_are_handed_over_even_when_the_caller_is_gone() {
    let (mut scene, mut queue) = rez_scene();
    scene.objects.set_bypass_permissions(false);
    let (caller, got) = oneshot_pair();
    drop(got);
    assert!(dispatch(
        Request::ScriptRez {
            request: Box::new(request("box", AT)),
            reply: caller,
        },
        &mut scene,
    ));
    let (job, reply) = queue.try_recv().expect("the admitted job");
    let (scripts, hand_off) = oneshot::channel();
    assert!(dispatch(
        Request::ScriptRezAsset {
            job: Box::new(job),
            reply,
            asset: lsl_carrying_asset(),
            memberships: BTreeMap::new(),
            scripts,
        },
        &mut scene,
    ));
    let hand_off = hand_off
        .blocking_recv()
        .expect("the hand-off is sent whatever became of the answer");
    assert_eq!(hand_off.scripts.len(), 1);
    assert_eq!(hand_off.start_parameter, 7);
}
