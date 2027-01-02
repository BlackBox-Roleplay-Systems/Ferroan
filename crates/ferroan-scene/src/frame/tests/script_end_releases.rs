// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q841 (P4.20c): the two releases the drain runs before its post — the listen
//! the production `llListen` door raised, read back off the region's own
//! manager, and the taken controls the walk releases off every root presence
//! holding the departing item's registration.
//!
//! `frame/script_ends.rs`'s `drain_script_ends` releases the two holds the
//! frame thread owns before it posts the ends to the script thread, because the
//! pin makes both first: `ReleaseScriptResources` (`LSLSystemAPI.cs` 807-839 at
//! Pin10 `7dbaf74dd6`) forgets the item's listens first of all, and
//! `ReleaseCoreHoldsOnRemove` (`PhloxEngine.cs` 915-927) takes the controls off
//! every root presence that holds the script's. Nothing else in the tree drove
//! either: the region's end-to-end run's scripts set a timer and `llSay`, and
//! `script_end_post_replay.rs`'s script is an empty `state_entry`. Deleting the
//! permissions release was measured against the whole workspace and left every
//! test in it green, and deleting the listen release leaves every test green but
//! the first run below; the second run is what closes the first gap, and the
//! section after it states what the second still does not witness.
//!
//! The listen half is the one a scene with no viewer and no script thread can
//! reach, and this run drives it. The listen is raised by `Scene::scene_listen`,
//! the frame's own `llListen` door — the pin's body at `LSLSystemAPI.cs`
//! 5324-5330 — and not by a call into the manager, so what is released is what
//! a script's own `llListen` registered; the read is `ListenManager::listen_count`,
//! the manager's own count of the registrations it holds. The scene carries no
//! script thread, so the drain's no-thread arm runs after the releases and the
//! count is the releases' alone: nothing else in this run can move it.
//!
//! Two departures, so the witness is per item and not per scene. The first
//! retires the subject's row and the count falls from two to one, which a
//! release that took every listen in the region would also do — and the second
//! departure is what settles it: the count reaches zero only when the
//! *neighbour's* own end is recorded, so the one that went first was the
//! subject's. Deleting the `scene_listen_release` call from the drain leaves the
//! count at two after the first departure and this run red on its first
//! assertion; a release that forgot every item leaves it at zero after the same
//! departure and red there too.
//!
//! The controls half is the one a scene of presences and no viewer can reach,
//! and the second run drives it: `Scene::scene_script_end` no longer resolves one
//! holder through the pin's `ControlsHolder` but walks every root presence with a
//! registration for the item (`PhloxEngine.cs` 915-927), so the run puts two root
//! presences on the one item and a third on an unrelated one, departs the first
//! pair's item and reads all three back. The registration is the state half of
//! `RegisterControlEventsToScript` written directly rather than raised by
//! `llTakeControls`, because the take's own gate reads the grant off the stored
//! row and the door answers through the frame's request channel, which needs a
//! running frame and a viewer; `controls_state.rs` drives the door itself and
//! this drives the release the drain makes of what the door leaves. The two
//! `ScriptControlChange` packets the release sends are not read here: the scene
//! carries no feed, so `send_take_controls` finds no viewer.
//!
//! What is still not witnessed, and why. `Scene::scene_script_end`'s other two
//! legs. Its question removal needs an open permission question, and
//! `Scene::scene_request_permissions` opens one only for a granter that is a
//! presence — `scene_permissions.rs` ends every permission and posts the zero
//! mask without asking when the granter is absent — so the run needs the viewer
//! pipeline's attach, handshake and login. Its grant leg is a no-op in both of
//! the row's own doors and not only in a run: `StoredScene::set_item_grant`
//! writes the two words onto the item row itself, and both doors retire the row
//! or hide the part before the drain runs, so `end_item_grant` reads no row and
//! returns before the write. The grant row the second run does carry is there
//! for the take's gate and for `part_item_grant` to read as absent, which is the
//! state both doors leave.
//! `crates/ferroan-scene/entries/script-end-with-object-q841.md` carries both.

use super::{Avatar, Scene, object_scene, pose_at, serials};
use crate::culling;
use crate::frame::script_ends::drain_script_ends;
use crate::stored_scene::ASSET_TYPE_LSL_TEXT;
use crate::xml;
use ferroan_scripting::scene_ids::SCENE_LISTEN;
use ferroan_scripting::{SceneAnswer, SceneArgs, SceneCall, SceneOwner, SceneValue, SessionId};
use uuid::Uuid;

/// The ids of the run, in the row's 0x841 block and past every id the region's
/// end-to-end run, the frame's refused-post run and the store's own tests
/// already carry, so no two runs in the tree share one.
const PART: u128 = 0x841_000C;
const NEIGHBOUR_PART: u128 = 0x841_000D;
const ITEM: u128 = 0x841_020A;
const NEIGHBOUR_ITEM: u128 = 0x841_020B;

/// The three holders of the controls run and the unrelated script's row on the
/// same prim, in the same block.
const HOLDER_A: u128 = 0x841_000E;
const HOLDER_B: u128 = 0x841_000F;
const OTHER_HOLDER: u128 = 0x841_0010;
const OTHER_ITEM: u128 = 0x841_020C;

/// The two channels, one per registration. Neither is spoken to: the run reads
/// the manager's count and not a delivery, because a delivery needs a sink and
/// the count is the manager's own record of what a script holds.
const CHANNEL: i32 = 71;
const NEIGHBOUR_CHANNEL: i32 = 72;

/// `SlConst.PERMISSION_TAKE_CONTROLS` (SlConst.cs 218, Q475), the bit the
/// granted take's registration is gated on.
const PERM_TAKE: i32 = 4;

/// `ScriptControlled.CONTROL_FWD` (49) — the departing script's two holders take
/// it, the way `controls_state.rs`'s granted take does.
const CONTROL_FWD: u32 = 1;

/// `ScriptControlled.CONTROL_RIGHT` (52), the unrelated registration's word, so
/// the two registrations cannot be told apart by their controls alone.
const CONTROL_RIGHT: u32 = 8;

/// One LSL row in a part, the shape the store's contents door reads.
fn lsl_row(item: u128) -> crate::InventoryItem {
    let mut row = xml::blank_item(1);
    row.item_id = Uuid::from_u128(item);
    row.inv_type = crate::INV_TYPE_LSL;
    row.asset_type = ASSET_TYPE_LSL_TEXT;
    row
}

/// Two one-part groups, each holding one LSL row, and the local id of each.
/// Two groups and not one linkset so each part is its own group's root: the
/// contents door retires a part by its own local id, and a linkset's child would
/// resolve to the root's.
fn two_script_scene() -> (Scene, u32, u32) {
    let mut subject = xml::blank_part();
    subject.uuid = Uuid::from_u128(PART);
    subject.items.push(lsl_row(ITEM));
    let mut neighbour = xml::blank_part();
    neighbour.uuid = Uuid::from_u128(NEIGHBOUR_PART);
    neighbour.items.push(lsl_row(NEIGHBOUR_ITEM));
    let scene = object_scene(
        vec![
            crate::ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![subject],
            },
            crate::ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![neighbour],
            },
        ],
        culling::settings(true, true, 5000.0, 32.0),
    );
    let subject_root = scene
        .objects
        .root_of_uuid(Uuid::from_u128(PART))
        .expect("the subject's part is in the scene");
    let neighbour_root = scene
        .objects
        .root_of_uuid(Uuid::from_u128(NEIGHBOUR_PART))
        .expect("the neighbour's part is in the scene");
    (scene, subject_root, neighbour_root)
}

/// One `llListen` on `part`'s item, in the shape the generated arm builds: the
/// channel as the one integer and the name, the key and the message as the
/// three texts (`LSLSystemAPI.cs` 5324-5330 at Pin10 `7dbaf74dd6`). The key is
/// empty, which the door's own parse answers as the nil key.
fn listen_call(part: u128, item: u128, channel: i32) -> SceneCall {
    SceneCall {
        func: SCENE_LISTEN,
        owner: SceneOwner::Part(Uuid::from_u128(part)),
        session: SessionId::Item(Uuid::from_u128(item)),
        item: Some(Uuid::from_u128(item)),
        args: SceneArgs {
            texts: vec![Vec::new(), Vec::new(), Vec::new()],
            ints: vec![channel],
            ..SceneArgs::default()
        },
    }
}

/// The handle the door answered, which is the pin's own `int` from `Add`.
fn handle(answer: SceneAnswer) -> i32 {
    match answer {
        SceneAnswer::Value(SceneValue::Int(value)) => value,
        other => panic!("llListen answered {other:?}, not a handle"),
    }
}

#[test]
fn a_departure_forgets_its_own_listen_and_leaves_the_neighbours() {
    let (mut scene, subject, neighbour) = two_script_scene();
    assert!(
        scene.script_clock.thread.is_none(),
        "the region's frame started no script thread, so the drain runs the \
         two releases and finds nothing to post to"
    );

    let subject_item = Uuid::from_u128(ITEM);
    let neighbour_item = Uuid::from_u128(NEIGHBOUR_ITEM);

    // Both listens are raised by the production door and answered with a
    // handle, and the manager holds both before any end is recorded. The two
    // handles are not distinct and the run does not read them for that: each
    // script numbers its own listens from the lowest free one at 1
    // (`listens.rs`'s `next_free_handle`, scoped to the item), and the two
    // registrations are two items, so both answer 1. The manager's count is
    // the read, and a refusal at either cap answers -1 and fails here.
    assert!(handle(scene.scene_listen(&listen_call(PART, ITEM, CHANNEL))) >= 1);
    assert!(
        handle(scene.scene_listen(&listen_call(
            NEIGHBOUR_PART,
            NEIGHBOUR_ITEM,
            NEIGHBOUR_CHANNEL
        ))) >= 1
    );
    assert_eq!(scene.listens.listen_count(), 2);

    // The subject's row leaves its prim and the drain forgets its item's
    // listen. The neighbour's stands.
    assert_eq!(
        scene.objects.remove_task_items(subject, &[subject_item]),
        1,
        "the contents door removed the row and recorded its end"
    );
    drain_script_ends(&mut scene);
    assert_eq!(
        scene.listens.listen_count(),
        1,
        "the departing item's listen is forgotten and the neighbour's stands"
    );

    // The survivor is the neighbour's: the count reaches zero only when the
    // neighbour's own end is recorded, so the first departure took the
    // subject's and not both, and not neither.
    assert_eq!(
        scene
            .objects
            .remove_task_items(neighbour, &[neighbour_item]),
        1,
        "the neighbour's contents door removed its row and recorded its end"
    );
    drain_script_ends(&mut scene);
    assert_eq!(
        scene.listens.listen_count(),
        0,
        "the neighbour's own departure is what forgets the listen that stood"
    );
}

/// One part holding two LSL rows — the subject's and an unrelated script's —
/// each carrying the take-controls grant the pin's `ApiCallRig.Grant` writes
/// (`ApiCallRig.cs` 59-64 at Pin10 `7dbaf74dd6`), and the part's local id.
fn granted_script_scene() -> (Scene, u32) {
    let mut part = xml::blank_part();
    part.uuid = Uuid::from_u128(PART);
    part.items.push(granted_row(ITEM));
    part.items.push(granted_row(OTHER_ITEM));
    let scene = object_scene(
        vec![crate::ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part],
        }],
        culling::settings(true, true, 5000.0, 32.0),
    );
    let root = scene
        .objects
        .root_of_uuid(Uuid::from_u128(PART))
        .expect("the part is in the scene");
    (scene, root)
}

/// One LSL row under the test's id with the take-controls grant on it, the two
/// words `StoredScene::set_item_grant` writes onto the row itself.
fn granted_row(item: u128) -> crate::InventoryItem {
    let mut row = xml::blank_item(1);
    row.item_id = Uuid::from_u128(item);
    row.inv_type = crate::INV_TYPE_LSL;
    row.asset_type = ASSET_TYPE_LSL_TEXT;
    row.perms_granter = Uuid::from_u128(HOLDER_A);
    row.perms_mask = PERM_TAKE;
    row
}

/// A root presence holding a registration for `item`, the state half of
/// `RegisterControlEventsToScript` (`ScenePresence.cs` 6455-6512 at Pin10
/// `7dbaf74dd6`) with the viewer's packets going nowhere: the scene carries no
/// feed, so `send_take_controls` finds no viewer and the registration is what
/// the run reads. `new_actor` is what makes the presence a root — a fresh body
/// is not an actor, so `Body::is_child` answers true for it and the pin's walk
/// over root presences would skip it.
fn rooted_holder(scene: &mut Scene, agent: u128, item: u128, controls: u32) {
    let mut avatar = Avatar::new(
        Uuid::from_u128(agent),
        pose_at([128.0, 128.0, 22.0]),
        false,
        serials(),
    );
    avatar.body.new_actor();
    avatar
        .controls
        .register(controls, 1, 0, Uuid::from_u128(PART), Uuid::from_u128(item));
    scene.presences.insert(Uuid::from_u128(agent), avatar);
}

/// The items one presence holds a registration for, in enumeration order.
fn held(scene: &Scene, agent: u128) -> Vec<Uuid> {
    scene
        .presences
        .get(&Uuid::from_u128(agent))
        .expect("the presence is in the scene")
        .controls
        .registrations()
        .iter()
        .map(|(item, _)| *item)
        .collect()
}

/// The controls one presence keeps the viewer's movement from, the ignore union
/// the pin recomputes as the registrations it has left (`6666-6670`).
fn ignored(scene: &Scene, agent: u128) -> u32 {
    scene
        .presences
        .get(&Uuid::from_u128(agent))
        .expect("the presence is in the scene")
        .controls
        .ignored_controls
}

/// The controls release the drain runs before its post releases **every** root
/// presence holding a registration for the departing item, and no other:
/// `ReleaseCoreHoldsOnRemove` (`PhloxEngine.cs` 915-927 at Pin10
/// `7dbaf74dd6`) walks `ForEachRootScenePresence` and unregisters wherever
/// `HasScriptControls(itemID)` holds, while a reset's `ControlsHolder`
/// (3505-3521) resolves one. `HasScriptControls` is per presence, so two avatars
/// taking the one script's controls is the state the two routes differ on, and
/// this is that state: A and B both hold the subject's row, and the third holds
/// an unrelated script's on the same prim.
#[test]
fn a_departure_releases_the_controls_of_every_holder_and_leaves_the_others() {
    let (mut scene, part) = granted_script_scene();
    assert!(
        scene.script_clock.thread.is_none(),
        "the region's frame started no script thread, so the drain runs the \
         two releases and finds nothing to post to"
    );

    let item = Uuid::from_u128(ITEM);
    let other = Uuid::from_u128(OTHER_ITEM);

    rooted_holder(&mut scene, HOLDER_A, ITEM, CONTROL_FWD);
    rooted_holder(&mut scene, HOLDER_B, ITEM, CONTROL_FWD);
    rooted_holder(&mut scene, OTHER_HOLDER, OTHER_ITEM, CONTROL_RIGHT);
    assert_eq!(held(&scene, HOLDER_A), vec![item]);
    assert_eq!(held(&scene, HOLDER_B), vec![item]);
    assert_eq!(held(&scene, OTHER_HOLDER), vec![other]);
    assert_eq!(
        ignored(&scene, OTHER_HOLDER),
        CONTROL_RIGHT,
        "the unrelated registration keeps its own ignore word before the drain"
    );

    // The subject's row leaves its prim and the drain runs the walk.
    assert_eq!(
        scene.objects.remove_task_items(part, &[item]),
        1,
        "the contents door removed the row and recorded its end"
    );
    drain_script_ends(&mut scene);

    // Both holders lost it. Whichever one a resolution of the single holder
    // would have picked — and the grant row is gone by now, so the pin's
    // `ControlsHolder` falls to its `had_record` arm and finds the first root
    // presence with a registration in hash order — the other still holds it and
    // one of the two assertions below goes red either way.
    assert_eq!(
        held(&scene, HOLDER_A),
        Vec::<Uuid>::new(),
        "every root presence holding the departing item's controls loses them"
    );
    assert_eq!(
        held(&scene, HOLDER_B),
        Vec::<Uuid>::new(),
        "and the second holder is not left behind by a resolution of one"
    );
    assert_eq!(
        ignored(&scene, HOLDER_A),
        0,
        "the ignore union recomputes empty on a presence with nothing left"
    );

    // The unrelated registration survives on the presence that never held the
    // departing item, with its own ignore word untouched: the unregister is keyed
    // by the item, as `scriptedcontrols.TryGetValue` is.
    assert_eq!(
        held(&scene, OTHER_HOLDER),
        vec![other],
        "a registration for another item survives the walk"
    );
    assert_eq!(
        ignored(&scene, OTHER_HOLDER),
        CONTROL_RIGHT,
        "and the survivor's ignore word is untouched"
    );
}
