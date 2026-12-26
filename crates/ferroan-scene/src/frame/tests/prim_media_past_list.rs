// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q490's review round: `FaceEntry::PastList`, the branch the prim media
//! recording cannot reach and this file builds through the door that makes it
//! reachable.
//!
//! The pin's `GetMediaEntry` reads `media[face]` (`MoapModule.cs` 155 at
//! Pin10 7dbaf74dd6), and neither `GetPrimMediaParams` (`LSLSystemAPI.cs`
//! 14917-14962, the read at 14925) nor `SetPrimMediaParams` (14964-15022, the
//! read at 14977) catches the `IndexOutOfRangeException` that read throws when
//! the stored list is shorter than the face while the face is inside the side
//! count — so the engine stops the script, and `SceneAnswer::Failed` is the
//! bridge's shape for a pin throw (`frame/scene_prim_media.rs`'s
//! `FaceEntry::PastList`).
//!
//! A short stored list is reachable through the capability and persists.
//! `HandleObjectMediaUpdate`'s listless branch assigns the request's own list
//! at the request's length (`MoapModule.cs` 383, behind a guard at 370-375
//! that refuses only *more* faces than the prim has sides), so one face of an
//! update on a six-sided listless prim stores a list of one — while the
//! script's own door pads to the side count (`MoapModule.cs` 188). The
//! script-oracle recording cannot build that state: a script has no door to
//! the capability, and the replay's fresh prim exercises `NoList` and its
//! in-list faces only. A regression that made `PastList` answer 1003 or the
//! empty list, or one that made the update door pad the request's list, would
//! pass the recording silently.
//!
//! The three cases below run on one six-sided box — a blank part reads six
//! sides, `media_write.rs`'s own `the_blank_part_reads_six_sides` — through
//! `Request::ScriptScene`, the bridge's own request shape, dispatched through
//! `Scene::scene_call`'s arm at the id the marker names, with the stored state
//! read back off the store the handlers read before every call:
//!
//! - the face past the stored list (1, of a list of one over six sides) stops
//!   the script on both the get and the set, and the two refusals leave the
//!   stored state alone, as the pin's throw before the store at 15020 does;
//! - the face inside the stored list (0) answers as the pin does — the get
//!   reads the stored entry back through `PRIM_MEDIA_CURRENT_URL`, the set
//!   answers 0 and stores — the control that proves the stop above is the
//!   list's length and not a handler refusing every face;
//! - a part whose `media_entries` is `None` answers as the pin does on no list
//!   at all — the empty list on the get (14925-14926) and 0 on the set, which
//!   builds the pin's default (14978) — the `NoList` control beside it.

use super::*;
use ferroan_scripting::SceneArgs;
use std::time::Duration;
use uuid::Uuid;

/// `PRIM_MEDIA_CURRENT_URL` (`SlConst.cs` 251 at Pin10), the one code the
/// rules carry: the get reads the stored entry's URL back through it, so the
/// in-list case compares the entry the door stored and not a default, and the
/// set's write is readable back through the same code.
const PRIM_MEDIA_CURRENT_URL: i32 = 2;

/// The six-sided box every case runs on.
const BOX: u128 = 0x4900_0301;

/// The agent the update door runs as. The listless branch of the pin's
/// `HandleObjectMediaUpdate` runs no permission check (`MoapModule.cs`
/// 379-397), so the identity reaches no gate here; it is the write's acting
/// agent and the version's stamp.
const AGENT: Uuid = Uuid::from_u128(0x4900_0302);

/// The six bodies' `ScriptSleep(1000)` (`LSLSystemAPI.cs` 14880 and the five
/// beside it), which every answer of the two prim forms rides.
const MEDIA_SLEEP_MS: u32 = 1000;

/// One face of the stored list, carrying the URL the cases read back.
fn stored_face(url: &str) -> crate::MediaFace {
    crate::MediaFace {
        alt_image_enable: false,
        auto_loop: false,
        auto_play: false,
        auto_scale: false,
        auto_zoom: false,
        controls: 0,
        current_url: Some(url.to_owned()),
        first_click_interact: false,
        height_pixels: 0,
        home_url: None,
        perms_control: 0,
        perms_interact: 0,
        whitelist: None,
        whitelist_enable: false,
        width_pixels: 0,
    }
}

/// A scene holding the box.
fn box_scene() -> Scene {
    object_scene(
        vec![cube(BOX, [0.0, 0.0, 22.0])],
        crate::culling::settings(true, true, 5000.0, 32.0),
    )
}

/// The stored part's side count and its media list's length, read back off the
/// store the handlers read: the side count is the bound the pin's face check
/// runs against (14919, 14971) and the list's length is the bound `media[face]`
/// (155) throws past.
fn stored_state(scene: &Scene) -> (i32, Option<usize>) {
    let local = scene
        .objects
        .local_id_of_uuid(Uuid::from_u128(BOX))
        .expect("the store admitted the box");
    let part = scene.objects.view(local).expect("the view answers").part;
    (
        crate::prim_appearance::number_of_sides(&part.shape),
        part.shape.media_entries.as_ref().map(Vec::len),
    )
}

/// Q609's update door over the box with one face of the request: the pin's
/// `HandleObjectMediaUpdate` listless branch (`MoapModule.cs` 383), which
/// stores the request's own list at the request's length and so leaves the
/// stored list shorter than the side count.
fn store_one_face(scene: &Scene) {
    let stored = scene.object_media_write(
        AGENT,
        Uuid::from_u128(BOX),
        crate::media_write::MediaWrite::Update {
            faces: Some(vec![Some(stored_face("https://stored.example/a"))]),
        },
    );
    assert!(
        stored.is_ok(),
        "the update door stored the one face: {stored:?}"
    );
    assert_eq!(
        stored_state(scene),
        (6, Some(1)),
        "one face of an update on a six-sided prim stores a list of one"
    );
}

/// One prim media call through the bridge's own request shape — the
/// `Request::ScriptScene` the frame's loop answers through `Scene::scene_call`'s
/// dispatch arm — and the answer it gave.
fn media_call(scene: &mut Scene, func: i32, face: i32, rules: Vec<ListValue>) -> SceneAnswer {
    let call = SceneCall {
        func,
        owner: SceneOwner::Part(Uuid::from_u128(BOX)),
        // The nil form the sibling replays hold for a handler that never
        // reads the call's session (Q510).
        session: SessionId::Item(Uuid::nil()),
        item: None,
        args: SceneArgs {
            ints: vec![face],
            lists: vec![rules],
            ..SceneArgs::default()
        },
    };
    let (tx, rx) = mpsc::channel();
    assert!(answer(
        Request::ScriptScene { call, reply: tx },
        scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    rx.recv_timeout(Duration::from_secs(10))
        .expect("the frame answered the scene call")
}

/// The rules list reading one code, and the one writing it.
fn url_rules(value: Option<&str>) -> Vec<ListValue> {
    let mut rules = vec![ListValue::Int(PRIM_MEDIA_CURRENT_URL)];
    if let Some(value) = value {
        rules.push(ListValue::Text(value.as_bytes().to_vec()));
    }
    rules
}

/// The face past the stored list stops the script on both the get and the
/// set, and the two refusals store nothing.
#[test]
fn a_face_past_the_stored_list_stops_the_get_and_the_set() {
    let mut scene = box_scene();
    store_one_face(&scene);
    // The get: `GetPrimMediaParams`'s face check (14919) admits face 1 of six
    // sides, the read at 14925 throws past the list of one and nothing in the
    // body catches it, so the engine stops the script.
    assert_eq!(
        media_call(
            &mut scene,
            SCENE_GET_PRIM_MEDIA_PARAMS,
            1,
            url_rules(None),
        ),
        SceneAnswer::Failed(
            "llGetPrimMediaParams: the stored media list is shorter than its face, which the pin's media[face] throws on".into()
        ),
    );
    // The set: `SetPrimMediaParams`'s face check (14971) admits face 1, the
    // read at 14977 throws, and the walk and the store at 15020 never run.
    assert_eq!(
        media_call(
            &mut scene,
            SCENE_SET_PRIM_MEDIA_PARAMS,
            1,
            url_rules(Some("https://written.example/b")),
        ),
        SceneAnswer::Failed(
            "llSetPrimMediaParams: the stored media list is shorter than its face, which the pin's media[face] throws on".into()
        ),
    );
    // The pin's throw runs before the store, so both refusals leave the state
    // the door left: six sides and the list of one, unchanged.
    assert_eq!(
        stored_state(&scene),
        (6, Some(1)),
        "the two refusals stored nothing"
    );
}

/// The face inside the stored list answers as the pin does: the get reads the
/// stored entry back, the set answers 0 and its write reads back through the
/// same code, and the list keeps its own length. The control that proves the
/// stop above is the list's length and not a handler refusing every face.
#[test]
fn a_face_inside_the_stored_list_answers_as_the_pin_does() {
    let mut scene = box_scene();
    store_one_face(&scene);
    // The get on face 0: the entry the door stored, through the pin's read at
    // 14939-14940 and the body's sleep (14892).
    assert_eq!(
        media_call(&mut scene, SCENE_GET_PRIM_MEDIA_PARAMS, 0, url_rules(None),),
        SceneAnswer::ValueDelayed {
            value: SceneValue::List(vec![ListValue::Text(b"https://stored.example/a".to_vec())]),
            sleep_ms: MEDIA_SLEEP_MS,
            shout: None,
        },
    );
    // The set on face 0: the pin's 0 (14966, answered at 15021) over the walk
    // and the store at 15020.
    assert_eq!(
        media_call(
            &mut scene,
            SCENE_SET_PRIM_MEDIA_PARAMS,
            0,
            url_rules(Some("https://written.example/b")),
        ),
        SceneAnswer::ValueDelayed {
            value: SceneValue::Int(0),
            sleep_ms: MEDIA_SLEEP_MS,
            shout: None,
        },
    );
    // The store ran: face 0 reads the written entry back, and the pin's write
    // happens in place (`MoapModule.cs` 194-195), so the list keeps its
    // length of one.
    assert_eq!(
        media_call(&mut scene, SCENE_GET_PRIM_MEDIA_PARAMS, 0, url_rules(None),),
        SceneAnswer::ValueDelayed {
            value: SceneValue::List(vec![ListValue::Text(b"https://written.example/b".to_vec())]),
            sleep_ms: MEDIA_SLEEP_MS,
            shout: None,
        },
    );
    assert_eq!(
        stored_state(&scene),
        (6, Some(1)),
        "the set kept the stored list's own length"
    );
}

/// A part whose `media_entries` is `None` answers as the pin does on no list
/// at all: the empty list on the get and 0 on the set, which builds the pin's
/// default entry (14978) and stores it. The `NoList` control beside the two
/// cases above.
#[test]
fn a_part_with_no_stored_list_answers_as_the_pin_does() {
    let mut scene = box_scene();
    // No update ran: the blank part holds no list at all.
    assert_eq!(
        stored_state(&scene),
        (6, None),
        "the blank part holds no list"
    );
    // The get on a listless part: 14925-14926's empty list, with the sleep.
    assert_eq!(
        media_call(&mut scene, SCENE_GET_PRIM_MEDIA_PARAMS, 0, url_rules(None),),
        SceneAnswer::ValueDelayed {
            value: SceneValue::List(Vec::new()),
            sleep_ms: MEDIA_SLEEP_MS,
            shout: None,
        },
    );
    // The set on a listless part: the pin's default built, the walk run and
    // the store at 15020 answering 0.
    assert_eq!(
        media_call(
            &mut scene,
            SCENE_SET_PRIM_MEDIA_PARAMS,
            0,
            url_rules(Some("https://written.example/b")),
        ),
        SceneAnswer::ValueDelayed {
            value: SceneValue::Int(0),
            sleep_ms: MEDIA_SLEEP_MS,
            shout: None,
        },
    );
    // The set ran the store: face 0 reads the written entry back through the
    // same code. Q609's `run_set_entry` pads the list to the side count here
    // (`MoapModule.cs` 188), which is that door's own behaviour and not this
    // case's claim; what this case claims is that the write landed.
    assert_eq!(
        media_call(&mut scene, SCENE_GET_PRIM_MEDIA_PARAMS, 0, url_rules(None),),
        SceneAnswer::ValueDelayed {
            value: SceneValue::List(vec![ListValue::Text(b"https://written.example/b".to_vec())]),
            sleep_ms: MEDIA_SLEEP_MS,
            shout: None,
        },
    );
}
