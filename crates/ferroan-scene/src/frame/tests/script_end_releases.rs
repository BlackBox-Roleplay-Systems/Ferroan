// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q841 (P4.20c): the listen release the drain runs before its post, raised by
//! the production `llListen` door and read back off the region's own manager.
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
//! test in it green; deleting the listen release leaves every test green but
//! this one, so the permissions half is the gap, and the section below states
//! why no run of this shape can close it.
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
//! What this run does not witness, and why. `Scene::scene_script_end` is the
//! other release and neither leg can be driven from a scene of this shape. Its
//! question removal needs an open permission question, and
//! `Scene::scene_request_permissions` opens one only for a granter that is a
//! presence — `scene_permissions.rs` ends every permission and posts the zero
//! mask without asking when the granter is absent — so the run needs the viewer
//! pipeline's attach, handshake and login. Its grant leg is a no-op in both of
//! the row's own doors and not only here: `StoredScene::set_item_grant` writes
//! the two words onto the item row itself, and both doors retire the row or hide
//! the part before the drain runs, so `Scene::end_permissions` reads no grant
//! and returns before it reaches the holder. What does bite is the leg before
//! that return — the holder scan, which unregisters the avatar's taken controls
//! for the item and sends the pin's two `ScriptControlChange` packets — and it
//! needs a presence holding a granted `llTakeControls` registration, the harness
//! `controls_state.rs` builds.
//! `crates/ferroan-scene/entries/script-end-with-object-q841.md` carries both.

use super::{Scene, object_scene};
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

/// The two channels, one per registration. Neither is spoken to: the run reads
/// the manager's count and not a delivery, because a delivery needs a sink and
/// the count is the manager's own record of what a script holds.
const CHANNEL: i32 = 71;
const NEIGHBOUR_CHANNEL: i32 = 72;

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
