// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q911's create facts read through the frame's own request channel, so the six
//! fields the `CreateInventoryItem` packet (305) carries are witnessed against
//! the frame and not against a fixture.
//!
//! [`crate::frame::scene_inventory_create`] is the frame side's only reader of
//! `InventoryCreateFacts`, and every test on the worker side builds the struct
//! by hand: `crates/ferroan-region/src/inventory_ops_drive.rs`'s `fn facts()`
//! feeds `perform_create` at ten sites — seven calls pass `facts()` directly and
//! three a local binding of that same call. The one test that drives a whole
//! create — `a_packet_305_over_a_real_circuit_stores_the_item_and_answers_the_267`
//! in `crates/ferroan-region/src/main.rs` — sends a notecard, so of the six
//! fields only `present` is ever observed: a mis-mapped `pose.position` (the
//! pin's `AbsolutePosition`, `InventoryAccessModule.cs` 308), `im_region_id`
//! (310), `region_handle` (312) or the `environment`/`settings_asset` pair
//! (226-232) would leave the landmark's stored text and the whole Settings
//! branch wrong with every test green. This file closes that gap.
//!
//! What is pinned here is the frame's answer and not the worker's, which
//! `inventory_ops_drive`'s own tests already carry. Each test stands up a real
//! [`TerrainFrame`], seats the state through the doors the region's startup
//! drives (`post_login`, `set_im_region`, `set_region_handle`,
//! `set_environment_module`), reads the facts back through
//! [`TerrainFrame::inventory_create_facts`] — the same post the worker's
//! `Request::InventoryCreateFacts` rides — and compares every field to the
//! literal it installed. The literals are deliberately **not** the fixture's
//! (`[256.0, 128.0, 30.0]`, `0x911_0200`, `1_234_567_890`), and the handle's
//! halves are swapped against `Util.UIntsToLong`'s own order, so a read that
//! answered the hand-built struct or transposed a field could not pass.
//!
//! The region id has no read-back door of its own — `set_im_region` installs
//! `Scene::im_region_id` and nothing answers it — so the assertion compares
//! against the literal the door took. That is the frame's state and not a
//! fixture's: the post is applied on the frame thread and the answer is read
//! back over the channel, so dropping the assignment at `frame.rs` 14591 or the
//! field at `scene_inventory_create.rs` 74 reddens it.
//!
//! Every test is a plain `#[test]` and none is a `#[tokio::test]`:
//! `Pending::blocking_wait` panics on a tokio worker, and the frame answers the
//! post from its own thread (D6).
//!
//! [docs/found/Q911.md]: ../../../../../docs/found/Q911.md

use super::*;

use crate::environment_module::{
    DEFAULT_DAY_ASSET, DEFAULT_SKY_ASSET, DEFAULT_WATER_ASSET, EnvironmentModule,
};
use crate::inventory_ops::InventoryCreateFacts;

/// The creator, seated. Not the fixture's agent and not another test's.
const AGENT: u128 = 0x911_3f01;
/// An agent the frame has never seated: the pin's false at `TryGetScenePresence`
/// (199), which wraps every branch in the error log at 296-301 and creates
/// nothing.
const ABSENT: u128 = 0x911_3f02;
/// The region the `set_im_region` door installs, read at 310 as
/// `presence.Scene.RegionInfo.RegionID`.
const REGION: u128 = 0x911_0300;
/// `RegionInfo.RegionHandle`, the world X in the high half and the world Y in
/// the low (`Util.UIntsToLong`, `Util.cs` 398-401), read at 312 as
/// `presence.RegionHandle`. The fixture's `1_234_567_890` is a plain decimal;
/// this one packs two halves that a transposition would exchange.
const HANDLE: u64 = (4096u64 << 32) | 8192;
/// The seated pose's position, the pin's `AbsolutePosition` (308). Every
/// component differs from the fixture's and from its own permutation.
const SEATED: [f32; 3] = [64.5, 192.25, 24.75];

/// A frame with the creator seated and the region installed, and no environment
/// module: the state every test below reads from.
fn seated_frame(agent: u128) -> TerrainFrame {
    let frame = TerrainFrame::start_without_map().unwrap();
    login(&frame, Uuid::from_u128(agent), pose_at(SEATED));
    frame
        .set_im_region(Uuid::from_u128(REGION))
        .expect("the post")
        .blocking_wait()
        .expect("the region id installed");
    frame
        .set_region_handle(HANDLE)
        .expect("the post")
        .blocking_wait()
        .expect("the handle installed");
    frame
}

/// The facts for one asker and one sub type, over the door the worker's own
/// request goes through.
fn facts_of(frame: &TerrainFrame, agent: u128, sub_type: u8) -> InventoryCreateFacts {
    frame
        .inventory_create_facts(Uuid::from_u128(agent), sub_type)
        .expect("the post")
        .blocking_wait()
        .expect("the frame answers")
}

/// Install a module through the region's own door, the way startup does, and
/// wait for the frame to take it.
fn install(frame: &TerrainFrame, module: EnvironmentModule) {
    frame
        .set_environment_module(Arc::new(tokio::sync::Mutex::new(module)))
        .expect("the post")
        .blocking_wait()
        .expect("the frame answers");
}

/// The three fields `GenerateLandmark` formats the asset text from (304-313),
/// and the pair the null module answers: each one is the literal this test
/// installed and not a fresh frame's default, so a field left unread — the nil
/// region a new scene holds, the 0 handle `region_handle` reports before the
/// install, the `[0.0; 3]` the no-presence arm answers — reddens.
#[test]
fn the_facts_a_seated_creator_gets_are_the_frames_own() {
    let frame = seated_frame(AGENT);
    // Sub type 3, past the module's three kinds: with no module installed the
    // pair answers nil whatever the kind is, which is what 229-231 stops on.
    let facts = facts_of(&frame, AGENT, 3);

    assert!(
        facts.present,
        "TryGetScenePresence (199) is true for a seated creator"
    );
    assert_eq!(
        facts.position, SEATED,
        "AbsolutePosition (308) is the pose post_login seated, not the zero the no-presence arm answers"
    );
    assert_eq!(
        facts.region_id,
        Uuid::from_u128(REGION),
        "RegionInfo.RegionID (310) is the one set_im_region installed, not the nil a fresh scene holds"
    );
    assert_eq!(
        facts.region_handle, HANDLE,
        "RegionHandle (312) is the one set_region_handle installed, not the 0 a fresh frame reports"
    );
    assert!(
        !facts.environment,
        "no module was installed, so the pin's null at 229-231 stops the Settings branch"
    );
    assert_eq!(
        facts.settings_asset,
        Uuid::nil(),
        "a null module answers no default asset, and no branch reads the pair"
    );
}

/// The Settings branch's table read through the frame (226-232): one installed
/// module answers all four kinds, and the kind the frame was asked for decides
/// which constant comes back. `GetDefaultAsset` is `EnvironmentModule.cs`
/// 846-855, whose fourth arm is the pin's `UUID.Zero` the branch logs and
/// refuses at 233-238.
#[test]
fn the_settings_pair_reads_the_installed_module_s_table() {
    let frame = seated_frame(AGENT);
    install(
        &frame,
        EnvironmentModule::new(Uuid::from_u128(REGION), "q911-create-facts"),
    );

    for (sub_type, want) in [
        (0u8, DEFAULT_SKY_ASSET),
        (1, DEFAULT_WATER_ASSET),
        (2, DEFAULT_DAY_ASSET),
        (3, Uuid::nil()),
        (255, Uuid::nil()),
    ] {
        let facts = facts_of(&frame, AGENT, sub_type);
        assert!(
            facts.environment,
            "the module is installed, so the branch reaches GetDefaultAsset (232)"
        );
        assert_eq!(
            facts.settings_asset, want,
            "GetDefaultAsset({sub_type}) is the module's own table, not the same constant for every kind"
        );
        // The presence half of the same snapshot is unaffected by the module,
        // which is the divergence the module's doc comment records: the read
        // happens for every create and not only the Settings branch.
        assert_eq!(
            facts.position, SEATED,
            "installing the module changes the Settings pair and nothing else"
        );
    }
}

/// An agent the frame has never seated: the pin's false at 199, which the
/// worker gates on alone (`inventory_ops_drive.rs` 688) and which is therefore
/// the one field the notecard test already witnesses. The other five answer
/// anyway, and are pinned here so that a snapshot short-circuiting on the
/// missing presence — returning `InventoryCreateFacts::default()` — reddens.
#[test]
fn a_creator_with_no_presence_gets_the_pin_s_false_and_a_zero_position() {
    let frame = seated_frame(AGENT);
    let facts = facts_of(&frame, ABSENT, 0);

    assert!(
        !facts.present,
        "TryGetScenePresence (199) is false for an agent the frame has never seated"
    );
    assert_eq!(
        facts.position, [0.0; 3],
        "no presence, so no AbsolutePosition (308) to read; no branch reaches it either"
    );
    assert_eq!(
        facts.region_id,
        Uuid::from_u128(REGION),
        "the region's own id, which is the scene's and not the asker's"
    );
    assert_eq!(
        facts.region_handle, HANDLE,
        "the region's own handle, which the frame answers for any asker; the pin reaches 312 only inside the presence gate"
    );
    assert!(
        !facts.environment,
        "the seated frame carries no module, as in the first test"
    );
}
