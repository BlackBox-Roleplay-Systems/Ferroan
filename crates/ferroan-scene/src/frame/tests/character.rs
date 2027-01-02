// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q153c: the pose owner, the reconcile, the feed and the answer. Q153e adds the
//! collision plane to this module: four rigs that drive a real worker and read
//! the plane off the presence the terse block reads, two that answer one by hand
//! to test the guard and the reset, and the constants they share.
//!
//! The owner's table is the row's first claim — the region's ini and only the
//! region's ini throws the switch, so D38's stand-in stays the default for every
//! frame a rig opens — and the four seams the row names are the four ways
//! `Body::steps` turns false. The exclusivity claim is the Z snap
//! `walk::integrate` makes: a presence with no map and no velocity lands on
//! `AVATAR_SIZE_Z` when the stand-in writes it and stays where the character
//! wrote it when the stand-in does not, so one test can show both halves.
//!
//! Every C# citation in this file is at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a` unless it names a pin of its own;
//! the `frame::character` module's doc gives each file's shift from Pin9
//! `41f18f983bb2bfc82e033fed410d361ba57d5aa4`.

use std::collections::HashMap;

use uuid::Uuid;

use super::{
    EAST, FRAME_TIME, REGION_SIZE, Scene, answer, arrive_at_rest, arrive_in, bare_scene,
    default_jolt_config, flat_map, hand_to_physics, hold_for_arrival, no_physics, object_scene,
    pose_at, step_avatars, sync_prim_bodies, take_physics_heartbeat, tick,
};
use crate::animation::{MOTION_JUMPING, MOTION_ON_SURFACE, MOTION_PREJUMPING};
use crate::frame::character::{
    CharacterSeat, PoseOwner, acknowledge, apply, arrival_centre, forget_unplaced, heartbeat_work,
    region_extent, state_is_usable, work_for, work_is_idle,
};
use crate::height::Heightmap;
use crate::motion::{
    CONTROL_AT_POS, CONTROL_FAST_AT, CONTROL_FINISH_ANIM, CONTROL_FLY, CONTROL_NUDGE_UP_POS,
    CONTROL_SIT_ON_GROUND, CONTROL_STAND_UP, CONTROL_UP_POS, MotionUpdate,
};
use ferroan_config::Config;
use ferroan_physics::{
    AvatarTuning, CharacterAnswer, CharacterMovement, CharacterOp, CharacterRefusal, CharacterWork,
    DEFAULT_AVATAR_SIZE, Intent, JoltConfig, Physics, REQUEST_QUEUE, Refusal, SceneCharacterState,
    StepRecord, desired_velocity, stand_half_for,
};

/// The frame clock the answers in this module that set no delayed stop hand to
/// [`apply`]. Zero cannot fire one: `Body::finish_step` needs a deadline above
/// zero and `now_ms` past it, and the only test that arms a deadline passes its
/// own. The constant is here rather than inline so a reader can see at each call
/// that the clock is not the point of that test, and so the one test where it is
/// stays visible as the exception it is.
const APPLY_NOW_MS: u64 = 0;

/// The worker's own tuning, as the region hands it over: `JoltConfig::default`'s
/// four speed factors and jump speed, the values `JoltCharacter.DesiredVelocity`
/// reads. None of the four is 1.0, so a feed that scaled by the wrong factor, or
/// by a constant of its own instead of the worker's, cannot pass the assertion
/// in `the_feed_scales_the_request_by_the_workers_tuning`. The arithmetic itself
/// is checked against the recorded `intent_desired` in
/// `motion::tests::the_scene_request_times_the_modifier_is_the_intent_the_pin_recorded`.
fn tuning() -> AvatarTuning {
    JoltConfig::default().avatar_tuning()
}

/// One drained state, as the worker's `BuildCharacterState` fills it. Both
/// velocity readings the record does not derive from `linear_velocity` start
/// out equal to `velocity`, because a state built by hand has no step behind it
/// to tell them apart; the two fields are distinct in the worker, and the test
/// that reads the `want` column sets them apart on purpose
/// (`the_step_and_spawn_lines_carry_the_numbers_that_were_just_written`).
fn state(
    user_data: u32,
    position: [f32; 3],
    velocity: [f32; 3],
    supported: bool,
) -> SceneCharacterState {
    SceneCharacterState {
        position,
        linear_velocity: velocity,
        asked_velocity: velocity,
        desired_velocity: velocity,
        ground: 0,
        ground_is_terrain: false,
        supported,
        sliding: false,
        ground_normal: [0.0, 0.0, 1.0],
        ground_state: if supported { 0 } else { 2 },
        marker: position,
        marker_handle: 0,
        marker_body: 0,
        active: 0,
        placed: false,
        user_data,
    }
}

/// A scene the character leg owns, with one arrived presence at `position`.
/// `Request::Arrive` runs `arrive_at_rest`, which makes the presence a physics
/// actor, so `Body::steps` is true and the reconcile has something to create.
fn character_scene(agent: Uuid, position: [f32; 3]) -> Scene {
    let mut scene = bare_scene();
    scene.pose_owner = PoseOwner::Characters;
    arrive_in(&mut scene, agent, position);
    scene
}

/// The local id the last reconcile gave a presence, and the one create it asked
/// for. The seat is unplaced until the worker answers, so every test that pushes
/// a movement or drains a state answers the create first. The presence must hold
/// no seat yet: a presence that already holds one is not asked again, which is
/// what `a_refused_post_asks_again_on_the_next_frame` is about.
fn place(scene: &mut Scene, agent: Uuid, handle: u32) -> u32 {
    let work = work_for(tuning(), scene, None);
    assert_eq!(work.create.len(), 1, "one arriving presence, one create");
    assert!(work.remove.is_empty(), "an arrival removes nothing");
    let local_id = scene.characters[&agent].local_id;
    answer_created(scene, agent, local_id, handle);
    local_id
}

/// The answer that places one character: the worker's handle for its local id.
fn answer_created(scene: &mut Scene, agent: Uuid, local_id: u32, handle: u32) {
    apply(
        scene,
        &CharacterAnswer {
            created: vec![(local_id, handle)],
            refused: Vec::new(),
            states: Vec::new(),
            planes: Vec::new(),
            steps_run: 1,
            step_records: Vec::new(),
        },
        APPLY_NOW_MS,
    );
    assert!(
        scene.characters[&agent].placed(),
        "the answer placed the character"
    );
}

/// A viewer's `UpdateAgent` walking forward, written the way the inbound path
/// writes it: `CONTROL_AT_POS` with the camera looking down +X.
fn walk(scene: &mut Scene, agent: Uuid) {
    walk_at(scene, agent, 1_000, 1);
}

/// A viewer's `UpdateAgent` at one frame's own clock, written the way the
/// inbound path writes it. A viewer's `sequence` only rises and `Body::apply`
/// reads the pair together and drops an update whose sequence did not rise, so
/// a leg that pushes an update every frame has to move both.
fn update_at(now_ms: u64, sequence: u32, control_flags: u32) -> MotionUpdate {
    MotionUpdate {
        now_ms,
        sequence,
        child: false,
        in_transit: false,
        body_rotation: [0.0, 0.0, 0.0, 1.0],
        head_rotation: [0.0, 0.0, 0.0, 1.0],
        state: 0,
        camera_center: [0.0; 3],
        camera_at: [1.0, 0.0, 0.0],
        camera_left: [0.0, 1.0, 0.0],
        camera_up: [0.0, 0.0, 1.0],
        far: 128.0,
        control_flags,
        flags: 0,
    }
}

/// One inbound update, onto the presence `frame/inbound.rs` would write it to.
fn inbound(scene: &mut Scene, agent: Uuid, update: &MotionUpdate) {
    let avatar = scene.presences.get_mut(&agent).expect("the presence");
    avatar.body.apply(update, 0, &mut avatar.pose);
}

/// [`walk`] at one frame's own clock.
fn walk_at(scene: &mut Scene, agent: Uuid, now_ms: u64, sequence: u32) {
    walk_flags_at(scene, agent, now_ms, sequence, CONTROL_AT_POS);
}

/// [`walk_at`] with the viewer's control flags of its own. The flags choose the
/// request the presence forms, and a recording closes only against the request
/// its own harness asked.
fn walk_flags_at(scene: &mut Scene, agent: Uuid, now_ms: u64, sequence: u32, flags: u32) {
    inbound(scene, agent, &update_at(now_ms, sequence, flags));
}

/// The owner [`crate::frame::physics_selection::select`] answers for one config.
/// Q924 removed `PoseOwner::resolve`, which was the only wrapper the rule had
/// and became dead in the lib build once the region's caller needed the whole
/// [`crate::frame::physics_selection::Selection`]; a question about the rule only
/// ever wanted its `owner`.
fn owner_of(region_ini: bool, config: &Config) -> PoseOwner {
    crate::frame::physics_selection::select(region_ini, config).owner
}

/// The owner is the region's ini and nothing else (Q153c, D38), and the values
/// that throw the switch are the pin's own collision engines (Q924, D-Q924).
///
/// Q924 changed the middle of this test and not its shape. `ubODE` was the case
/// that proved "a value that is not exactly `Jolt` leaves the stand-in", which
/// was the Jolt module's selection and not a rule about collisions; it is now
/// the shipped default's own value and an engine in which avatars do collide, so
/// it selects the characters. The two cases that carry Q153c's claim are the
/// ones that did not change: an absent key, and a config that is not the region's
/// ini however much it says.
#[test]
fn the_owner_is_the_regions_ini_and_only_the_regions_ini() {
    // `owner_named`, not `owner_of`: the module-level `owner_of(region_ini,
    // config)` at the top of this file is the function under test, and a closure
    // of the same name here would shadow it and make the two-argument calls
    // below resolve to this one.
    let owner_named = |value: &str| {
        owner_of(
            true,
            &Config::parse(&format!(
                "[Startup]\nphysics = {value}\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n"
            ))
            .expect("the ini parses"),
        )
    };
    let jolt =
        Config::parse("[Startup]\nphysics = Jolt\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n")
            .expect("the ini parses");
    let absent = Config::default();
    assert_eq!(
        owner_of(true, &jolt),
        PoseOwner::Characters,
        "the operator's ini naming Jolt selects the characters"
    );
    for engine in ["ubODE", "BulletSim"] {
        assert_eq!(
            owner_named(engine),
            PoseOwner::Characters,
            "`{engine}` is a name the pin's module answers to and its AddAvatar builds a \
             real character body, so an avatar in it collides (D-Q924)"
        );
    }
    for engine in ["basicphysics", "POS"] {
        assert_eq!(
            owner_named(engine),
            PoseOwner::StandIn,
            "`{engine}` is a name the pin's module answers to and its AddAvatar builds no \
             collision body, so the stand-in stays (D-Q924)"
        );
    }
    // `OpenDynamicsEngine` is the word the shipped example's metadata line lists
    // and no module at this pin answers to, so it is not an engine value at all.
    assert_eq!(
        owner_named("OpenDynamicsEngine"),
        PoseOwner::StandIn,
        "no module answers to this name, so the pin selects no engine and the stand-in stays"
    );
    // Ordinal and case-sensitive, as the pin's C# `==` is.
    assert_eq!(
        owner_named("jolt"),
        PoseOwner::StandIn,
        "a lowercase `jolt` is not the module's name and selects nothing on either side"
    );
    assert_eq!(
        owner_named("ubode"),
        PoseOwner::StandIn,
        "the comparison is ordinal, so a near-miss capitalisation selects nothing"
    );
    assert_eq!(
        owner_named(""),
        PoseOwner::StandIn,
        "a key present with no value reads as the empty string the pin's modules \
         default to, which equals no engine name"
    );
    assert_eq!(
        owner_of(true, &absent),
        PoseOwner::StandIn,
        "no key leaves the stand-in"
    );
    assert_eq!(
        owner_of(false, &jolt),
        PoseOwner::StandIn,
        "a config that is not the region's ini does not throw the switch"
    );
    assert_eq!(
        owner_of(
            false,
            &Config::parse("[Startup]\nphysics = ubODE\n\n\n[Ferroan]\nAvatarPhysics = standin\n")
                .expect("the ini parses")
        ),
        PoseOwner::StandIn,
        "neither key throws the switch on a config that is not the region's ini"
    );
    assert!(PoseOwner::Characters.uses_characters());
    assert!(!PoseOwner::StandIn.uses_characters());
    assert_eq!(
        PoseOwner::default(),
        PoseOwner::StandIn,
        "D38's default is the stand-in"
    );
}

/// The production default config already carries `physics = Jolt`, so this is
/// the regression guard on the discriminator: a rig that opens through
/// `default_jolt_config` keeps the stand-in whatever that config says.
#[test]
fn a_rig_handing_the_production_default_keeps_the_stand_in() {
    let config = default_jolt_config().expect("the rig's default config parses");
    assert_eq!(
        config.get("Startup", "physics"),
        Some("Jolt"),
        "the rig's config carries the production default, which is the whole \
         reason the owner asks where the config came from"
    );
    assert_eq!(owner_of(false, &config), PoseOwner::StandIn);
}

/// Q924: the two name tables are the pin's own five engine names, read from the
/// five modules and from nothing else.
///
/// This is the test that reddens when a name is added to a table without the
/// module behind it, and the one that keeps `OpenDynamicsEngine` out: the word
/// appears in the shipped example's metadata line and in `osCheckODE`'s
/// comparison, and a table built by reading those instead of the modules would
/// carry it. The pin's own list is `NotSelectedTests.cs` 40-42 at Pin10, which
/// names the four engines NGC ships besides Jolt and no key at all.
#[test]
fn the_two_name_tables_are_the_pins_own_five() {
    use crate::frame::physics_selection::{COLLISION_ENGINES, NO_COLLISION_ENGINES};

    let pin = ["Jolt", "ubODE", "BulletSim", "basicphysics", "POS"];
    let mut ferroan: Vec<&str> = COLLISION_ENGINES.to_vec();
    ferroan.extend_from_slice(&NO_COLLISION_ENGINES);
    ferroan.sort_unstable();
    let mut expected = pin;
    expected.sort_unstable();
    assert_eq!(
        ferroan, expected,
        "the tables must be the pin's five engine names and nothing else: a name \
         no module answers to would select an engine the C# server beside it \
         ignores, which is the divergence this row closes"
    );
    for name in NO_COLLISION_ENGINES {
        assert!(
            !COLLISION_ENGINES.contains(&name),
            "`{name}` is in both tables, so the order of the two arms decides the \
             answer and the table says nothing"
        );
    }
    // The word the item's own brief listed, and the one no module at this pin
    // answers to. D-Q924 records the departure.
    for not_an_engine in ["OpenDynamicsEngine", "modified_BulletX", "Nelib"] {
        assert!(
            !ferroan.contains(&not_an_engine),
            "`{not_an_engine}` is not a name any module at this pin answers to"
        );
    }
}

/// Q924: the selection carries three things out of one reading of the config, so
/// the owner, the start's line and the Ferroan-own key cannot disagree.
#[test]
fn the_selection_carries_the_owner_the_line_and_the_operators_key() {
    use crate::frame::character::JOLT_SELECTION_LINE;
    use crate::frame::physics_selection::{OperatorKey, select};

    let select_with = |ini: &str| select(true, &Config::parse(ini).expect("the ini parses"));

    let jolt = select_with("[Startup]\nphysics = Jolt\n");
    assert_eq!(jolt.owner, PoseOwner::Characters);
    assert_eq!(
        jolt.line,
        Some(JOLT_SELECTION_LINE),
        "only the exact value `Jolt` earns the witness, because the bytes name that \
         value and the live harness holds them as the Ferroan side of a `--physics jolt` run"
    );
    assert_eq!(jolt.operator, OperatorKey::Absent);

    // The shipped default's own value, and the case the item exists for.
    let ubode = select_with("[Startup]\nphysics = ubODE\n");
    assert_eq!(
        ubode.owner,
        PoseOwner::Characters,
        "an operator who brought the shipped files gets collisions on C# and must \
         get them here"
    );
    assert_eq!(
        ubode.line, None,
        "the witness names `Jolt` in its own text, so a region that got here on \
         `ubODE` must not log a claim about its own ini"
    );
    let bullets = select_with("[Startup]\nphysics = BulletSim\n");
    assert_eq!(bullets.owner, PoseOwner::Characters);
    assert_eq!(bullets.line, None);

    // The engine key the pin answers to whose avatars do not collide.
    for engine in ["basicphysics", "POS", "OpenDynamicsEngine", "jolt"] {
        let selection = select_with(&format!("[Startup]\nphysics = {engine}\n"));
        assert_eq!(
            selection.owner,
            PoseOwner::StandIn,
            "`{engine}` leaves the stand-in"
        );
        assert_eq!(selection.line, None);
    }

    // The way back, and its two failures.
    let forced = select_with("[Startup]\nphysics = ubODE\n\n[Ferroan]\nAvatarPhysics = standin\n");
    assert_eq!(
        forced.owner,
        PoseOwner::StandIn,
        "the Ferroan-own key wins over the engine key for one release"
    );
    assert_eq!(forced.line, None);
    assert_eq!(forced.operator, OperatorKey::StandIn);
    // The pairing that witnesses the ordering and not only the owner. `ubODE`
    // hands out no selection line whatever the order of the two rules, so the
    // case above cannot tell "checked first and returned on its own" from
    // "answered by the engine rule after the key took the owner": `Jolt` is the
    // one engine key whose rule does hand a line out, and the way back has to
    // suppress it. This row's second-pass review found the comment's reason
    // unexercised, and this case is the exercise.
    let forced_jolt =
        select_with("[Startup]\nphysics = Jolt\n\n[Ferroan]\nAvatarPhysics = standin\n");
    assert_eq!(
        forced_jolt.owner,
        PoseOwner::StandIn,
        "the way back beats `Jolt` as well as a substituted engine"
    );
    assert_eq!(
        forced_jolt.line, None,
        "and a forced stand-in logs no selection line, which is the reason the key is \
         checked first: on `ubODE` the engine rule hands out no line either, so only \
         this pairing tells a rule that leaks the engine's line from one that does not"
    );
    assert_eq!(forced_jolt.operator, OperatorKey::StandIn);
    let misspelt =
        select_with("[Startup]\nphysics = ubODE\n\n[Ferroan]\nAvatarPhysics = Standin\n");
    assert_eq!(
        misspelt.owner,
        PoseOwner::Characters,
        "a value Ferroan will not guess at warns and then follows the engine rule"
    );
    assert_eq!(misspelt.operator, OperatorKey::Other);
    let empty_key = select_with("[Startup]\nphysics = ubODE\n\n[Ferroan]\nAvatarPhysics = \n");
    assert_eq!(empty_key.operator, OperatorKey::Other);

    // A door that is not the region's ini reads neither key, whatever it says.
    let rig = select(
        false,
        &Config::parse("[Startup]\nphysics = ubODE\n\n[Ferroan]\nAvatarPhysics = Jolt\n")
            .expect("the ini parses"),
    );
    assert_eq!(rig.owner, PoseOwner::StandIn);
    assert_eq!(rig.line, None);
    assert_eq!(
        rig.operator,
        OperatorKey::Absent,
        "a rig's frame must not write a region's readout, and the operator key is \
         part of that readout"
    );
}

/// Q830: the region logs which owner of the pose it resolved, on the one line
/// the live harness reads back out of the region's own log.
///
/// Eight frames, because the claim has eight parts and each redds on a different
/// wrong implementation. The ini naming Jolt has to say `characters`, and not
/// `stand-in` as well - one start names one owner. The ini naming a substituted
/// collision engine has to say `characters` too, which is the part Q924 added and
/// the part a rule still reading "exactly `Jolt`" fails. The ini naming an engine
/// whose avatars do not collide has to say `stand-in`, which is what reddens a
/// selection that ignored the key. And a door that is not the region's ini has to
/// say *nothing*, which is the only part a rig can witness: `start_without_map`
/// hands the rig's config, and that config already carries the production default
/// for `[Startup] physics`, so a line written without the `region_ini` gate would
/// be a region's readout emitted by every test frame in the workspace.
///
/// The `POS` frame is the one the review of this row asked for. The pin's
/// POS engine does stop an avatar at a prim (`POSScene.cs` 170 and 225, measured
/// in `fixtures/walk/pos-cbcd-drop.json`), so the stand-in it selects has to name
/// the writer and say that it ignores prims, and must not repeat the tail's old
/// claim that the configured engine names no avatar collisions.
///
/// The forced-`Jolt` frame is the one this row's second-pass review asked for.
/// The operator key is checked first and returned on its own so that a forced
/// stand-in logs no selection line, and every other forced frame pairs the key
/// with `ubODE`, whose engine rule hands out no line either, so the ordering the
/// comment at `physics_selection.rs` 247 gives as its reason was witnessed by
/// nothing: a rule that took the owner from the key and then leaked the engine's
/// own line would have stayed green. `Jolt` is the engine key that does hand a
/// line out, and the positive control the `jolt` frame gained is what makes the
/// forced frame's silence a fact about the log rather than about a subscriber
/// that could not have seen the line.
///
/// The harness reads the two bracketed phrases and nothing after them, so the
/// tails are free to be true: Q924 reworded both because the old ones named the
/// value `Jolt` and stopped being so, and reworded the stand-in tail a second
/// time because the review found its second clause false for `POS`.
#[test]
fn the_region_names_the_owner_of_the_pose_it_resolved() {
    use crate::frame::character::JOLT_SELECTION_LINE;

    let opened = |config: Config| {
        crate::frame::TerrainFrame::with_region_ini(
            Some(flat_map(REGION_SIZE[0] as i32, 25.0)),
            None,
            std::sync::Arc::default(),
            None,
            crate::stored_scene::PhysicsScaleLimits::default(),
            true,
            true,
            String::new(),
            config,
        )
        .expect("the region frame opens")
    };
    // One region ini, and the Ferroan-own section only when the case asks for
    // it: an empty value there reads as a key present with nothing after it,
    // which is the enum's `Other` arm and would warn in a case that is not about
    // the key.
    let opened_with = |engine: &str, ferroan_key: &str| {
        let key_section = if ferroan_key.is_empty() {
            String::new()
        } else {
            format!("\n\n[Ferroan]\nAvatarPhysics = {ferroan_key}\n")
        };
        let ini = format!(
            "[Startup]\nphysics = {engine}\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n{key_section}"
        );
        capture_lines(|| {
            let _frame = opened(Config::parse(&ini).expect("the region ini"));
        })
    };
    let jolt = capture_lines(|| {
        let _frame = opened(
            Config::parse(
                "[Startup]\nphysics = Jolt\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n",
            )
            .expect("the region ini"),
        );
    });
    assert!(
        jolt.contains("[POSE OWNER] characters"),
        "the region ini naming Jolt must say characters; captured:\n{jolt}"
    );
    assert!(
        !jolt.contains("[POSE OWNER] stand-in"),
        "one start names one owner; captured:\n{jolt}"
    );
    // The positive control for the forced-`Jolt` frame below: this capture is at
    // INFO and the selection line is logged at INFO (`frame/scene_open.rs` 411),
    // so that frame's silence is a fact about the log and not about a subscriber
    // that could not have seen the line.
    assert!(
        jolt.contains(JOLT_SELECTION_LINE),
        "the capture cannot see the selection line at all, so a forced start's \
         silence would prove nothing; captured:\n{jolt}"
    );
    // Q924: the shipped default's own value. A rule still reading "exactly
    // `Jolt`" says `stand-in` here, and that is the whole of the divergence this
    // row closes - an operator who brought the shipped files gets collisions on
    // the C# server beside it and none here.
    let substituted = opened_with("ubODE", "");
    assert!(
        substituted.contains("[POSE OWNER] characters"),
        "the region ini naming ubODE must say characters, as the shipped default's \
         own value does; captured:\n{substituted}"
    );
    assert!(
        !substituted.contains("[POSE OWNER] stand-in"),
        "one start names one owner; captured:\n{substituted}"
    );
    let stand_in = opened_with("basicphysics", "");
    assert!(
        stand_in.contains("[POSE OWNER] stand-in"),
        "an engine whose avatars do not collide leaves the stand-in and must say so; \
         captured:\n{stand_in}"
    );
    assert!(
        !stand_in.contains("[POSE OWNER] characters"),
        "one start names one owner; captured:\n{stand_in}"
    );
    // The frame the review of this row asked for. `POS` is the one value the pin
    // answers to whose avatars do collide with prims: `POSScene` registers the
    // scene, stores the prims, tests the avatar's overlap inside `Simulate` and
    // restores its Z (`POSScene.cs` 89, 148, 170 and 225 at Pin10, measured in
    // `fixtures/walk/pos-cbcd-drop.json`), and Ferroan's stand-in ignores prims
    // anyway - the compatibility exception D-Q924 records. The stand-in stays
    // because the brief keeps D38's writer; what the line must not do is repeat
    // the tail's old claim about the configured engine.
    let pos = opened_with("POS", "");
    assert!(
        pos.contains("[POSE OWNER] stand-in"),
        "POS keeps the stand-in this row's brief asks for; captured:\n{pos}"
    );
    assert!(
        !pos.contains("[POSE OWNER] characters"),
        "one start names one owner; captured:\n{pos}"
    );
    assert!(
        pos.contains("leaves D38's walking stand-in writing an avatar's position"),
        "the tail has to name the writer it selected; captured:\n{pos}"
    );
    assert!(
        pos.contains("which ignores prims"),
        "and say what that writer does not do, because the pin's POS does; \
         captured:\n{pos}"
    );
    assert!(
        !pos.contains("names no engine whose avatars collide"),
        "the claim the review found false for POS has to stay out; captured:\n{pos}"
    );
    // Q924's way back: the key wins over the engine key, and its own tail is the
    // only place an operator can see that it took.
    let forced = opened_with("ubODE", "standin");
    assert!(
        forced.contains("[POSE OWNER] stand-in"),
        "[Ferroan] AvatarPhysics = standin must keep the stand-in whatever the engine \
         key says; captured:\n{forced}"
    );
    assert!(
        !forced.contains("[POSE OWNER] characters"),
        "the way back and the engine rule cannot both be named; captured:\n{forced}"
    );
    assert!(
        forced.contains("[Ferroan] AvatarPhysics = standin"),
        "the forced tail is the only readout an operator who wrote the key gets; \
         captured:\n{forced}"
    );
    // The same key over the one engine key whose rule hands out a selection line.
    // The `ubODE` frame above cannot witness the ordering: the engine rule gives
    // `ubODE` no line either, so a rule that took the owner from the key and then
    // leaked the engine's own line would stay silent there and loud only here.
    let forced_jolt = opened_with("Jolt", "standin");
    assert!(
        forced_jolt.contains("[POSE OWNER] stand-in"),
        "the way back beats `Jolt` in the log the harness reads; \
         captured:\n{forced_jolt}"
    );
    assert!(
        !forced_jolt.contains("[POSE OWNER] characters"),
        "one start names one owner; captured:\n{forced_jolt}"
    );
    assert!(
        !forced_jolt.contains(JOLT_SELECTION_LINE),
        "a forced stand-in logs no selection line, and the harness's witness is that \
         line: a start whose ini says `Jolt` and whose characters never wrote would \
         hand the harness a Ferroan side it did not produce; \
         captured:\n{forced_jolt}"
    );
    // A misspelling of the key is loud and then follows the engine rule.
    let typo = opened_with("ubODE", "Standin");
    assert!(
        typo.contains("[Ferroan] AvatarPhysics is not"),
        "a value Ferroan will not guess at has to warn, or a typo is silent for a \
         whole release; captured:\n{typo}"
    );
    assert!(
        typo.contains("[POSE OWNER] characters"),
        "a misspelled key warns and then follows the engine rule; captured:\n{typo}"
    );
    let rig = capture_lines(|| {
        let _frame = crate::frame::TerrainFrame::start_without_map().expect("the rig frame opens");
    });
    assert!(
        !rig.contains("[POSE OWNER]"),
        "a door that is not the region's ini logs no region readout, whatever \
         its config says; captured:\n{rig}"
    );
}

/// Everything a subscriber formats at INFO while `body` runs. The same shape as
/// `detach.rs`'s and `attachment_save.rs`'s capture: one per test module, because
/// a thread's default subscriber is that module's and not the binary's. Named for
/// what it captures and not for its first caller: Q909's fourth item reads the
/// per-step physics record out of it, and that record is written at INFO too.
fn capture_lines(body: impl FnOnce()) -> String {
    use std::io::Write;
    use std::sync::{Arc, Mutex};

    #[derive(Clone)]
    struct Lines(Arc<Mutex<Vec<u8>>>);

    impl Write for Lines {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Lines {
        type Writer = Lines;

        fn make_writer(&'a self) -> Lines {
            self.clone()
        }
    }

    let lines = Arc::new(Mutex::new(Vec::<u8>::new()));
    let subscriber = tracing_subscriber::fmt()
        .with_writer(Lines(Arc::clone(&lines)))
        .with_max_level(tracing::Level::INFO)
        .finish();
    ferroan_testkit::log_capture::with_default(subscriber, body);
    String::from_utf8(
        lines
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone(),
    )
    .expect("the captured lines are utf-8")
}

/// `ArrivalCentreZ` (`JoltScene.cs` 1214-1221): the asked Z unless it is not
/// finite or would put the body below its seat, and then the seat plus the
/// centimetre. Never lower than asked.
#[test]
fn arrival_centre_lifts_only_what_would_be_under_the_terrain() {
    let stand_half = stand_half_for(DEFAULT_AVATAR_SIZE);
    let asked = [10.0, 20.0, 30.0];
    assert_eq!(
        arrival_centre(asked, 5.0, stand_half, 0.0),
        asked,
        "above the seat, the ask stands"
    );
    let seat = 5.0 + stand_half;
    assert_eq!(
        arrival_centre([10.0, 20.0, seat], 5.0, stand_half, 0.0),
        [10.0, 20.0, seat],
        "exactly at the seat is not below it, and the un-bury is strict"
    );
    let lifted = arrival_centre([10.0, 20.0, 1.0], 5.0, stand_half, 0.0);
    assert_eq!(
        lifted[2],
        seat + 0.01,
        "below the seat, the character settles from a centimetre above it"
    );
    assert_eq!((lifted[0], lifted[1]), (10.0, 20.0), "only Z is lifted");
    assert_eq!(
        arrival_centre([10.0, 20.0, 1.0], f32::NAN, stand_half, 0.0),
        [10.0, 20.0, 1.0],
        "a non-finite terrain leaves the ask, as the pin's does with no field"
    );
    assert_eq!(
        arrival_centre([10.0, 20.0, f32::NAN], 5.0, stand_half, 0.0)[2],
        seat + 0.01,
        "a non-finite ask gets the terrain seat, as every arrival did before"
    );
    assert_eq!(
        arrival_centre([10.0, 20.0, 1.0], 5.0, stand_half, 0.5)[2],
        5.0 + stand_half + 0.5 + 0.01,
        "the feet offset carries into the seat"
    );
}

/// The arrival centre the C# region at the pin reported for a fresh login, read
/// off the committed capture in `fixtures/arrival-centre/`. The two tests below
/// anchor their expected centre here and not to a literal of their own: a
/// literal typed from `ArrivalCentreZ`'s formula is the number Ferroan's
/// arithmetic gives over the map they build, so a lift wrong in the same way as
/// the literal would pass, and the capture is the region's own measurement over
/// that cell.
fn captured_arrival_centre() -> [f32; 3] {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../fixtures/arrival-centre/exchanges.json"
    ))
    .expect("the arrival-centre capture parses");
    serde_json::from_value(fixture["online"]["arrival_position"].clone())
        .expect("the capture's arrival position is three decimals")
}

/// A rig scene on a region whose ini says `physics = Jolt`, so its pose owner is
/// the character leg (Q829).
///
/// A rig scene is hand-built and no door resolves an ini for it, so the owner is
/// resolved here through the one function `TerrainFrame::with_region_ini` calls
/// rather than written as a variant, and
/// `the_door_hands_open_scene_the_ini_it_was_given` proves that door resolves the
/// same ini to the same owner. The arrival tests below ask through both doors,
/// and the gate they exercise is the owner this resolves: on a scene left at
/// D38's default the lift does not run and each answer is the pose it asked
/// about, which is what `a_stand_in_region_answers_the_seat_at_both_doors`
/// asserts.
fn jolt_scene() -> Scene {
    let mut scene = bare_scene();
    scene.pose_owner = owner_of(true, &default_jolt_config().expect("the rig's config"));
    scene
}

/// Q829: the centre a region is told an arrival lands at, the centre the
/// arrival itself answers, and the centre the character the frame then spawns is
/// created at. The pin builds the actor in `JoltScene.CreateAvatar`
/// (`JoltScene.cs` 1164-1204) at `ArrivalCentreZ` over `TerrainHeightAt` and
/// `ActivityDetector` samples `SceneAgent.AbsolutePosition` after it, so the
/// arrival it reports is the centre on all three axes. Ferroan had no answer at
/// all: the region reported `terrain_login`'s seat, which on the generated
/// island is 0.25 m under the centre the character was created at, and the
/// packet carried the seat too, so the packet, the `GridUser` row and the spawn
/// were three numbers.
///
/// The map is the region's own — 256 cells at 25.0 m, the height of the generated
/// pinhead-island's cell (128, 128), which
/// `initial::tests::the_island_is_the_csharp_row_bit_for_bit` holds equal to the
/// committed C# terrain row bit for bit — and the arrival is asked at Z 0.0,
/// under it, so the lift is the one the live login takes. The expected centre is
/// [`captured_arrival_centre`] and not a literal written here: `ArrivalCentreZ`
/// (`JoltScene.cs` 1214-1221) returns `terrainZ + standHalf + feetOffset +
/// 0.01f` when `TryComputeUnbury` refuses the asked Z, and over this cell that is
/// terrain 25.0 + stand half 1.05 + feet offset 0.0 + the 0.01 lift, bits
/// `41d07ae1`, which is what the capture measured as `26.059999465942383`.
/// `fixtures/root-arrival/exchanges.json` stood at `f67db54399` over a 24.9 m
/// cell, one ULP above what an f32 24.9 m cell gives — a difference in the terrain
/// sample and not in the lift — and is why this test reads the newer capture. Q833
/// regenerated it at this pin with both logins of one run, so its first login now
/// carries this same centre and its second, which arrives a hair off a cell
/// corner, carries the blend a hair under this cell's height. The arrival over a
/// record the frame already holds has its own test,
/// `an_arrival_over_a_seated_record_answers_the_centre`.
///
/// The region is a Jolt one (Q829): [`jolt_scene`] resolves the owner from an ini
/// that says `physics = Jolt`, which is the region the pin's `ArrivalCentreZ`
/// belongs to. The same map and the same asked Z on a scene the stand-in owns
/// answer the seat instead, which is the other half of the gate.
#[test]
fn the_frame_answers_the_centre_the_character_is_created_at() {
    use crate::frame::Request;

    let agent = Uuid::from_u128(23);
    let mut scene = jolt_scene();
    let map = flat_map(REGION_SIZE[0] as i32, 25.0);
    let seat = [128.0, 128.0, 0.0];
    let captured = captured_arrival_centre();

    let (reply, mut answered) = tokio::sync::oneshot::channel();
    assert!(answer(
        Request::Arrive {
            agent,
            pose: pose_at(seat),
            look_at: EAST,
            active_group: None,
            reply,
        },
        &mut scene,
        Some(&map),
        &[],
        0,
        no_physics(),
        None,
    ));
    let reported = answered
        .try_recv()
        .expect("the arrival was answered")
        .position;
    assert_eq!(
        reported, captured,
        "the answer is `AbsolutePosition`, the centre `CreateAvatar` spawns the \
         actor at and not the pose the record keeps, because `CompleteMovement` \
         re-reads it after `MakeRootAgent` (`ScenePresence.cs` 2325-2331, 2375, \
         2451). The expected centre is the C# region's own measurement over \
         this cell and not a literal read off Ferroan's arithmetic"
    );

    let (centre_reply, mut centre_answer) = tokio::sync::oneshot::channel();
    assert!(answer(
        Request::ArrivalCentre {
            position: reported,
            reply: centre_reply,
        },
        &mut scene,
        Some(&map),
        &[],
        0,
        no_physics(),
        None,
    ));
    let centre = centre_answer.try_recv().expect("the centre was answered");
    assert_eq!(
        centre, captured,
        "the pin's arrival centre over a 25.0 m cell, asked back at itself and \
         still the capture's: the lift never lowers and a centre is never below \
         its own seat"
    );

    let config = default_jolt_config().expect("the rig's config");
    let physics = Physics::start(&config, FRAME_TIME).expect("the worker");
    // The owner the rig resolved above is the one the create leg runs under, so
    // the descriptor is posted and not skipped as idle.
    let work = heartbeat_work(&physics, &mut scene, Some(&map));
    assert_eq!(
        work.create.len(),
        1,
        "one arrival, one character: {:?}",
        work.create.len()
    );
    assert_eq!(
        work.create[0].desc.position, centre,
        "the descriptor the frame posts creates the character where the frame \
         told the region the arrival lands"
    );
}

/// Q829, the packet half: an arrival over a record the frame already holds. A
/// region that seats the avatar before it serves the login — the pin's own
/// `attach_chat` order, and what `circuit.attach_chat` does on this side —
/// leaves the presence at the seat, and `Request::Arrive`'s `entry` then keeps
/// that record, so the pose the region posted was discarded and the answer
/// carried the seat while `GridUser` was written the centre. The live login's
/// `AgentMovementComplete` read 25.81 against a stored 26.06 and the harness's
/// online check never held.
///
/// The pin does not discard it. `CompleteMovement` re-reads `AbsolutePosition`
/// for `MoveAgentIntoRegion` after `MakeRootAgent` created the actor, and that
/// getter reads `PhysicsActor.Position` and writes it over `m_pos`
/// (`ScenePresence.cs` 784-790, 2325-2331, 2375, 2451 at Pin10). The C# run at
/// the pin with `--physics jolt` logs `Complete movement of Test User into
/// Ferroan Test <128, 128, 0>` at entry and puts `26.059999465942383` on the
/// wire.
///
/// The pose posted here is 30.0 and not the centre, and the test measures that
/// choice through the gate the arm runs before it relies on it: the lift never
/// lowers, so a posted centre and a lifted seat answer the same centre and the
/// assertion could not tell the pose the arm lifts, the record's, from the pose
/// it discards. The expected centre is [`captured_arrival_centre`], the same
/// committed capture the test above reads.
///
/// The region is a Jolt one (Q829), as the test above is: on a scene the
/// stand-in owns the answer here is the seat the record keeps and not the centre.
///
/// Q910 read this test's second assertion as the row's step-3 instruction — "an
/// arrival that meets an existing presence takes the incoming pose when the pin
/// does" — and left the `entry` alone, because the pin does not take the incoming
/// pose here. `CompleteMovement` takes no position parameter (`ScenePresence.cs`
/// 2325 at Pin10), hands `MakeRootAgent` the presence's own `AbsolutePosition`
/// (2375), and `MakeRootAgent` returns false for an agent that is already root
/// (1441-1442), at which point `CompleteMovement` logs "Aborting CompleteMovement
/// call ... as they are already root" and returns without seating, announcing or
/// answering (2376-2381).
///
/// The suite already witnesses the same answer on this side.
/// `an_arrival_is_announced_and_the_newcomer_hears_of_the_others` (`frame.rs`
/// 67970) seats `second` at `[120, 128, 25]`, then arrives it with a pose of
/// `[1, 1, 1]` and asserts the block `announce` sends to a viewer already there
/// carries `[120.0, 128.0, 25.0]`. The incoming pose is discarded there and the
/// record's is sent; taking the incoming pose would put `[1, 1, 1]` on that wire
/// and redden the test. The discard this test measures is the port, not a gap in
/// it, and docs/found/Q910.md records the measurement.
///
/// What Q910 changed here is the **record**: the lift now lands on it and not on
/// a copy, so the last assertion reads the centre and not the seat. The pin
/// writes the lifted position back over `m_pos` (1615) before `AddToPhysicalScene`
/// reads it (5548) and `CreateAvatar` spawns from it (`JoltScene.cs` 1189-1190),
/// all on the login thread, so there is no window in which the record and the
/// packet part — and lifting a copy left every other reader of the record,
/// `announce`'s `full_of` among them, on the seat for the whole frame between the
/// arrival and the first drain.
#[test]
fn an_arrival_over_a_seated_record_answers_the_centre() {
    use crate::frame::Request;
    use crate::frame::character::arrival_centre_lifted;

    let agent = Uuid::from_u128(23);
    let owner = Uuid::from_u128(24);
    let mut scene = jolt_scene();
    let map = flat_map(REGION_SIZE[0] as i32, 25.0);
    let seat = [128.0, 128.0, 0.0];
    let centre = captured_arrival_centre();
    // Above the centre and so above the centre's own seat, which makes the lift
    // the identity over it: `arrival_centre` never lowers. The pose posted here
    // was the centre until this line, and then the two poses a frame could lift
    // — the seat the record keeps and this one — answered the same centre, so
    // nothing below could tell the arm's own arithmetic from one that ran over
    // the pose it discards. The assertion states the premise through the same
    // function the arm calls, so a centre that grew past 30.0 reddens here
    // rather than leaving the answer below unable to fail.
    let posted = [128.0, 128.0, 30.0];
    assert_eq!(
        arrival_centre_lifted(scene.pose_owner, Some(&map), posted),
        posted,
        "the premise, through the same gate the arm runs: the posted pose is not \
         below the terrain seat, so its lift answers it back and the only route \
         to `centre` below runs over the pose the record keeps"
    );

    let (pose_reply, mut seated) = tokio::sync::oneshot::channel();
    assert!(answer(
        Request::Pose {
            agent,
            pose: pose_at(seat),
            owner,
            reply: pose_reply,
        },
        &mut scene,
        Some(&map),
        &[],
        0,
        no_physics(),
        None,
    ));
    assert_eq!(
        seated
            .try_recv()
            .expect("the login pose was seated")
            .position,
        seat,
        "the login pose is seated at the seat with no actor, where chat reads it"
    );

    let (reply, mut answered) = tokio::sync::oneshot::channel();
    assert!(answer(
        Request::Arrive {
            agent,
            pose: pose_at(posted),
            look_at: EAST,
            active_group: None,
            reply,
        },
        &mut scene,
        Some(&map),
        &[],
        0,
        no_physics(),
        None,
    ));
    assert_eq!(
        answered
            .try_recv()
            .expect("the arrival was answered")
            .position,
        centre,
        "the answer carries the centre the character is created at, lifted over \
         the seat the record held when the arm read it, so the packet and the \
         `GridUser` row are one number and the record ends where the next \
         assertion puts it. The posted pose is 30.0 and the assertion above \
         measured its lift as the identity, so a frame that lifted the pose the \
         region posted would answer 30.0 here and redden"
    );
    assert_eq!(
        scene.presences[&agent].pose.position, centre,
        "Q910: the record carries the centre the answer carries. The pin writes \
         the lift back over `m_pos` at `ScenePresence.cs` 1615 before \
         `AddToPhysicalScene` reads it at 5548 and `CreateAvatar` spawns from it \
         (`JoltScene.cs` 1189-1190), all on the login thread, so there is no \
         window in which the record and the packet part; lifting a copy left \
         every other reader of the record — `announce`'s `full_of`, \
         `send_initial_data`, the `GridUser` row and the create loop's own \
         re-derivation — on the seat for the whole frame between the arrival and \
         the first drain, which on a 25.0 m cell is 26.06 m and not a centimetre"
    );
}

// ---------------------------------------------------------------------------
// Q910: the arrival the row measures, on a real worker. Four cases, the row's
// own list: the arrival with no presence the frame holds and with one, a login
// right after a logout, and the same arrival on each side of a frame boundary.
//
// Every expected centre here is [`captured_arrival_centre`], the committed C#
// capture at `fixtures/arrival-centre/exchanges.json` — `online.arrival_position`
// `26.059999465942383`, which is `ArrivalCentreZ` (`JoltScene.cs` 1214-1221 at
// Pin10) over the terrain `CreateAvatar` reads at 1187-1188. Nothing below reads
// a number off the code it is testing. The one literal that is not a capture is
// the residual's `27.1`: not a constant read off the code under test but the value
// the rig was observed to produce, and the assertion below names what produces it.
// ---------------------------------------------------------------------------

/// The cell every Q910 rig is built over, and the same 25.0 the tests above read:
/// the height of the generated pinhead-island's cell (128, 128). Flat over all
/// 256 × 256 cells, so the blend [`crate::frame::character::arrival_centre_for`]
/// takes is 25.0 anywhere in the region and the captured centre is the centre at
/// every x and y, which is what lets a test post an arrival away from 128 and
/// still expect that capture's z.
const Q910_TERRAIN: f32 = 25.0;

/// The settle one 90.9 ms step takes out of the centre. `ArrivalCentreZ` puts the
/// body 1 cm above its seat so the character settles from just above rather than
/// starting in penetration, which would resolve as a shove on its first step
/// (`JoltScene.cs` 1209-1210), and the first drained step takes that centimetre
/// back: the rig below reads `26.050009` against the capture's `26.06`, 9.991 mm.
/// The bound is the lift and a step's own travel and nothing more. A character
/// that fell instead of settling read 1.99 m under its centre, which is the
/// distance this bound is drawn to exclude.
const Q910_SETTLE: f32 = 0.02;

/// How far a stacked arrival may push the avatar under it on x and y. The bound
/// is the captured reference's own residual and not this rig's:
/// [fixtures/avatars/README.md](../../../../../fixtures/avatars/README.md) 5
/// records the C# owner "pushed 2 cm west (127.98) by the newcomer stacked on
/// it", so at the pin the avatar below a stacked landing does move, and a
/// tighter bound would be a number no reference gives. The review drew the same
/// 2 cm. What the bound excludes is the depenetration shove the unfixed tree
/// produced — `[127.862854, 127.53066, 26.050304]` against a login at
/// `[128, 128]`, 0.137 m in x and 0.469 m in y — which is 24 times it. Q910's
/// FIX 1.
const Q910_STACK_PUSH: f32 = 0.02;

/// The `teleportFlags` word a plain login carries, and the one every Q910 rig
/// attaches its viewers with. `MakeRootAgent`'s landing gate reads
/// `ViaLogin | ViaRegionID` as a pair (`ScenePresence.cs` 1556-1558 at Pin10),
/// and the login service's default branch joins the two onto `ViaLogin`
/// (`LLLoginService.cs` 737, 747, 768, 777-778) — a region's own test rig
/// default of `ViaLogin` alone is not a word a login ever sends, and it fails
/// that gate, so the arrival would cast nothing and this row would witness
/// nothing. Q910's FIX 1.
const Q910_LOGIN_FLAGS: u32 =
    ferroan_physics::TELEPORT_VIA_LOGIN | ferroan_physics::TELEPORT_VIA_REGION_ID;

/// A flat Jolt region on a real worker with no presence in it — the body
/// [`plane_rig_over`] runs, less the arrival, because Q910's cases each post
/// their own and the arrival is what is under test.
fn q910_rig(agent: u128) -> (Physics, Scene, Uuid, Heightmap) {
    q910_rig_at_rate(agent, "0")
}

/// [`q910_rig`] at a configured step rate. Every Q910 case and the first eight
/// Q981 routes run at rate 0, which is one step per heartbeat and no accumulator
/// at all — `effective_physics_step_rate` (`jolt_config.rs` 317) clamps a rate
/// whose product with the heartbeat falls under one step to zero — so a rig that
/// cannot name a rate cannot reach the accumulator. Q981's second trace is a
/// trace about the accumulator and its rig takes one.
fn q910_rig_at_rate(agent: u128, rate: &str) -> (Physics, Scene, Uuid, Heightmap) {
    let config = Config::parse(&format!(
        "[Startup]\nphysics = Jolt\n[Jolt]\nPhysicsStepRate = {rate}\n\n\n\
         [InWorldz.Phlox]\nChatThrottle = false\n"
    ))
    .expect("ini");
    let physics = Physics::start(&config, FRAME_TIME).expect("the worker");
    physics
        .set_scene_terrain(&vec![
            Q910_TERRAIN;
            (REGION_SIZE[0] * REGION_SIZE[1]) as usize
        ])
        .expect("the terrain");
    let mut scene = object_scene(Vec::new(), plane_cull());
    scene.pose_owner = PoseOwner::Characters;
    let map = flat_map(REGION_SIZE[0] as i32, Q910_TERRAIN);
    let agent = Uuid::from_u128(agent);
    (physics, scene, agent, map)
}

/// The tail [`plane_rig_over`] runs once its presence is in: the extent, the
/// prims and the hand-off, in that order.
fn q910_finish(physics: &Physics, scene: &mut Scene, map: &Heightmap) {
    scene.character_extent = region_extent(Some(map));
    sync_prim_bodies(physics, scene, true);
    hand_to_physics(physics, scene);
}

/// One arrival, answered the way `frame/run.rs` answers a request, and the pose
/// the region was told. The handle is the real worker the rig started and not
/// `None`, because the arrival's landing block casts on it
/// (`frame/run.rs` 712 passes `Some(&physics)`); a rig that passed `None` would
/// cast nothing and would not be the door the region answers through.
fn q910_arrive(
    physics: &Physics,
    scene: &mut Scene,
    agent: Uuid,
    map: &Heightmap,
    position: [f32; 3],
) -> [f32; 3] {
    use crate::frame::Request;
    let (reply, mut answered) = tokio::sync::oneshot::channel();
    assert!(answer(
        Request::Arrive {
            agent,
            pose: pose_at(position),
            look_at: EAST,
            active_group: None,
            reply,
        },
        scene,
        Some(map),
        &[],
        0,
        no_physics(),
        Some(physics),
    ));
    answered
        .try_recv()
        .expect("the arrival was answered")
        .position
}

/// One frame of the loop's own order and nothing else: the heartbeat at
/// `frame/run.rs` 627 and then the tick at 641. No walk input, which is the
/// posture the live course's avatar holds — `walk_course` is the only sender of
/// `CONTROL_AT_POS` in `tools/bot/src/scenario/physics_course.rs` and it runs
/// after `wait_arrival` — so what moves between these two calls is the region's
/// own physics and not the bot.
fn q910_frame(physics: &Physics, scene: &mut Scene, map: &mut Heightmap, frame: u32) {
    use std::sync::atomic::Ordering;
    let pose = take_physics_heartbeat(physics, scene, Some(map))
        .expect("the frame's post reaches the worker");
    scene
        .time_dilation
        .store(pose.time_dilation_bits, Ordering::Release);
    tick(scene, Some(map), u64::from(frame) + 1);
}

/// Q910's repair, witnessed at the door a second viewer reads. The arrival
/// answers the centre and leaves the centre on the record, so the two are one
/// number: `announce` (`frame.rs` 24843) sends `full_of` (`frame.rs` 21102) to
/// every other open viewer, and a standing presence's position in that block is
/// the record's (`frame.rs` 21125).
///
/// Lifting a copy of the pose left that reader on the seat through the whole
/// frame between the arrival and the first drain. Measured on a 25.0 m cell, the
/// arriving viewer's packet said `26.06` and every other viewer's first block
/// said `0.0`: two numbers on one wire, 26.06 m apart, and the newcomer inside
/// the terrain for whoever looked first.
#[test]
fn the_arrival_puts_one_number_on_the_wire() {
    let (physics, mut scene, agent, mut map) = q910_rig(0x910_0001);
    let centre = captured_arrival_centre();
    let seat = [128.0, 128.0, 0.0];
    // Load-bearing and never read: `full_of` returns `None` without a viewer
    // (`frame.rs` 21122), so the arriving agent needs one of its own before the
    // block below can be built. The second viewer is a different agent, because
    // `announce` filters this one out.
    let _arriving_viewer =
        super::open_stored_viewer_with_flags(&mut scene, agent, Q910_LOGIN_FLAGS);

    // Q910 FIX 2: the neighbour subscribes **before** the request, so the block
    // asserted below is the one the production `announce` inside
    // `Request::Arrive` (`frame.rs` 13832) delivers and not one this test drives
    // by hand. Subscribing after the arrival made the assertion pass whatever the
    // record held — the arrival had already announced, and the hand-driven second
    // `announce` reported the record as it stood at the call. A neighbour
    // subscribed before the request read `[128, 128, 0]` against the captured
    // `[128, 128, 26.06]` while this test stayed green.
    let neighbour = Uuid::from_u128(0x910_0002);
    let neighbour_feed =
        super::open_stored_viewer_with_flags(&mut scene, neighbour, Q910_LOGIN_FLAGS);
    let subscribed = neighbour_feed.take_avatar_packets(usize::MAX);
    assert!(
        subscribed.is_empty(),
        "the neighbour subscribed to an empty region and holds nothing yet, so \
         the block below can only have come from the arrival: {subscribed:?}"
    );

    let reported = q910_arrive(&physics, &mut scene, agent, &map, seat);
    assert_eq!(reported, centre, "the arriving viewer's packet");
    assert_eq!(
        scene.presences[&agent].pose.position, centre,
        "and the record, which is every other reader's number: the block \
         `announce` sends, the block `send_initial_data` (`frame.rs` 24953) sends \
         a newcomer, the `GridUser` row, and the descriptor the create loop \
         re-derives at `frame/character.rs` 944-947"
    );

    // The production door, in the window the repair closes: between the arrival
    // and the first drain, which is the whole gap lifting a copy of the pose left
    // open. `announce` filters the arriving agent out of its own list
    // (`frame.rs` 24859), so the neighbour has to be another one or the block
    // never goes out.
    let announced = neighbour_feed.take_avatar_packets(usize::MAX);
    let Some(crate::AvatarPacket::Full(full)) = announced
        .iter()
        .find(|packet| matches!(packet, crate::AvatarPacket::Full(_)))
    else {
        panic!(
            "the neighbour got no full block for the arrival: its feed held {} \
             other packet(s)",
            announced.len()
        );
    };
    assert_eq!(full.agent, agent, "the block is the arrival's");
    assert_eq!(
        full.position, centre,
        "and it carries the centre the arriving viewer was told, which is the \
         record and nothing else: `announce` reads `full_of`, whose standing \
         position is `avatar.pose.position`. Lifting a copy left this block at \
         the seat, `0.0` over a 25.0 m cell, while the arriving viewer's own \
         packet said `26.06` — two numbers on one wire"
    );

    q910_finish(&physics, &mut scene, &map);
    for frame in 0..4u32 {
        q910_frame(&physics, &mut scene, &mut map, frame);
    }
    let standing = scene.presences[&agent].pose.position;
    assert_eq!(
        scene.full_of(agent).map(|full| full.position),
        Some(standing),
        "the block a second viewer is sent is the record and nothing else"
    );
    assert_eq!(standing[0], centre[0], "x is the arrival's own");
    assert_eq!(standing[1], centre[1], "y is the arrival's own");
    assert!(
        (centre[2] - standing[2]).abs() <= Q910_SETTLE,
        "z settles the centimetre the centre sits above its seat and no \
         further: {standing:?} against {centre:?}"
    );
}

/// Q910 step 3, the half the repair delivers: **the pose sent does not depend on
/// which side of a frame boundary the arrival falls on.** Both rigs below get the
/// same arrival over the same cell, and in each the region is told the captured
/// centre and the record holds the captured centre before anything steps.
///
/// The loop's own order is the first one. `frame/run.rs` takes the heartbeat at
/// 627 before the tick at 641 in the `wait.is_zero()` branch, and the
/// `wait != 0` branch never ticks at all, so a production arrival cannot fall on
/// the second order; it needs a heartbeat the worker **refused** (634). Q910
/// measures that order rather than reaching it.
///
/// The second rig used to pin a residual where the assertions below now pin the
/// centre. A refused post drops the unplaced seat (`frame.rs` 17588), the frame
/// still ticks (`run.rs` 637), the avatar with no seat took the stand-in step and
/// `walk::integrate` snapped it to 27.1, and the create loop then re-derived the
/// spawn from the moved record — a character born a metre above the centre the
/// region had announced. Q910 FIX 3 closes it: `step_avatars` takes the pose
/// owner and skips every presence a characters region owns, seat or no seat.
#[test]
fn the_pose_sent_is_the_centre_on_either_side_of_a_frame_boundary() {
    let centre = captured_arrival_centre();
    let seat = [128.0, 128.0, 0.0];

    // The order the loop runs.
    let (physics, mut scene, agent, mut map) = q910_rig(0x910_0005);
    assert_eq!(
        q910_arrive(&physics, &mut scene, agent, &map, seat),
        centre,
        "heartbeat-first: the pose sent"
    );
    assert_eq!(
        scene.presences[&agent].pose.position, centre,
        "heartbeat-first: the record at the arrival"
    );
    q910_finish(&physics, &mut scene, &map);
    for frame in 0..4u32 {
        q910_frame(&physics, &mut scene, &mut map, frame);
    }
    let settled = scene.presences[&agent].pose.position;
    assert_eq!(settled[0], centre[0], "heartbeat-first: x");
    assert_eq!(settled[1], centre[1], "heartbeat-first: y");
    assert!(
        (centre[2] - settled[2]).abs() <= Q910_SETTLE,
        "heartbeat-first: the frames settle on the centre, {settled:?}"
    );

    // The order the loop cannot reach on its own. The pose sent and the record at
    // the arrival are the same as above — that is the assertion this second rig
    // exists for — and then the tick runs before the first heartbeat reaches the
    // avatar. Q910 FIX 3: the tick must not move the record, and the character
    // the arrival posted must be the one at the centre. Q910's review FIX 1 moved
    // that create off the heartbeat and onto the arrival, so the assertion below
    // reads the seat the arrival left rather than the work the next heartbeat
    // would have posted; what it witnesses is the same fact, the spawn being the
    // centre and not a function of which leg ran last.
    let (physics, mut scene, agent, mut map) = q910_rig(0x910_0006);
    // Load-bearing and never read: `full_of` returns `None` without a viewer
    // (`frame.rs` 21122), so the block the observer reads at the end is built
    // only if the arriving agent has a viewer of its own.
    let _arriving_viewer =
        super::open_stored_viewer_with_flags(&mut scene, agent, Q910_LOGIN_FLAGS);
    assert_eq!(
        q910_arrive(&physics, &mut scene, agent, &map, seat),
        centre,
        "tick-first: the pose sent is the centre the first rig was told"
    );
    assert_eq!(
        scene.presences[&agent].pose.position, centre,
        "tick-first: the record at the arrival, the same as the first rig's"
    );
    q910_finish(&physics, &mut scene, &map);
    // An observer subscribed before the tick, so the block asserted at the end is
    // one the region delivered and not one this test built.
    let observer = Uuid::from_u128(0x910_0007);
    let observer_feed =
        super::open_stored_viewer_with_flags(&mut scene, observer, Q910_LOGIN_FLAGS);
    let _ = observer_feed.take_avatar_packets(usize::MAX);
    tick(&mut scene, Some(&mut map), 1);
    assert_eq!(
        scene.presences[&agent].pose.position, centre,
        "tick-first: the record is the centre after the tick. A refused post \
         drops the unplaced seat (`frame.rs` 17588) and the frame still ticks \
         (`run.rs` 637), so this was the stand-in's window: `step_avatars` \
         stepped a presence that held no seat and `walk::integrate` set \
         `position[2] = terrain + AVATAR_SIZE_Z` on its standing branch (`walk.rs` 82, 94), \
         27.1 over this cell against the 26.06 the arrival answered, and the \
         create loop re-derived the spawn from the moved record. `step_avatars` \
         now takes the pose owner and skips every presence a characters region \
         owns, seat or no seat."
    );
    // Q910's review FIX 1 moved the create into the arrival, so there is no next
    // creation left to read: the character this rig's first heartbeat used to
    // post is posted, placed, and holding the centre the arrival answered. The
    // seat's `held` is the frame's record of the position the worker's character
    // holds and starts at what the descriptor carried, so this is the
    // descriptor's own centre and not the 27.1 the stand-in used to snap the
    // record to.
    assert!(
        scene.characters.contains_key(&agent),
        "the arrival created the character itself, so the reconcile has none to \
         post"
    );
    let created = scene.characters[&agent];
    assert!(
        created.placed(),
        "the create was answered on the arrival and not left unplaced for the \
         heartbeat"
    );
    assert_eq!(
        created.held, centre,
        "the character was born at the captured centre and not at the 27.1 the \
         stand-in used to snap the record to: `create_at_arrival` re-derives it \
         from the record through `arrival_centre_for`, as the create loop did"
    );
    assert!(
        heartbeat_work(&physics, &mut scene, Some(&map))
            .create
            .is_empty(),
        "and the next heartbeat posts no create for it, which is the half of the \
         old assertion that the fix falsifies rather than moves"
    );
    scene.announce(agent);
    let observed: Vec<[f32; 3]> = observer_feed
        .take_avatar_packets(usize::MAX)
        .iter()
        .filter_map(|packet| match packet {
            crate::AvatarPacket::Full(full) if full.agent == agent => Some(full.position),
            _ => None,
        })
        .collect();
    assert!(
        !observed.is_empty(),
        "the observer got no full block for the arrival"
    );
    assert_eq!(
        observed,
        vec![centre; observed.len()],
        "and the observer's block is the centre on all three axes, the number a \
         bystander reads on the pin out of the cached `m_pos` \
         (`LLClientView.cs` 7529, `ScenePresence.cs` 856-858). What leaves it in \
         the cache is not the reply's own read at 2451 but the parcel lookup the \
         land channel makes at 2485, which reads `AbsolutePosition` twice at \
         `LandManagementModule.cs` 499 and so refreshes it from the actor again at \
         790 before `SendInitialAvatarDataToAllAgents` sends at 2492. Ferroan steps \
         nothing in that window, so both numbers are the centre here; the pin's \
         are the same only while no step lands between the two reads"
    );
}

/// One two-presence case for [`the_second_arrival_does_not_move_the_first_avatar`]:
/// a walker arrived on the flat cell and settled for four frames, a watcher
/// arrived `gap` metres east of it, one frame ran, and the walker's block is read
/// out of the watcher's feed the way a newcomer's `SendInitialData` reads it
/// (`frame.rs` 24953, 24992). Returns the walker's settled position, the block the
/// watcher was sent, the watcher's own record after the frame, and the pose the
/// watcher's own arrival answered — which is the centre when nothing is under it
/// and a landing height when something is.
fn q910_two_presences(gap: f32) -> ([f32; 3], [f32; 3], [f32; 3], [f32; 3]) {
    let centre = captured_arrival_centre();
    let seat = [128.0, 128.0, 0.0];
    let (physics, mut scene, walker, mut map) = q910_rig(0x910_00f1);
    let walker_viewer = super::open_stored_viewer_with_flags(&mut scene, walker, Q910_LOGIN_FLAGS);
    let _ = walker_viewer.take_avatar_packets(usize::MAX);
    assert_eq!(
        q910_arrive(&physics, &mut scene, walker, &map, seat),
        centre,
        "the walker is told the centre"
    );
    q910_finish(&physics, &mut scene, &map);
    for frame in 0..4u32 {
        q910_frame(&physics, &mut scene, &mut map, frame);
    }
    let settled = scene.presences[&walker].pose.position;

    let watcher = Uuid::from_u128(0x910_00f2);
    let watcher_feed = super::open_stored_viewer_with_flags(&mut scene, watcher, Q910_LOGIN_FLAGS);
    let _ = watcher_feed.take_avatar_packets(usize::MAX);
    let watcher_seat = [seat[0] + gap, seat[1], seat[2]];
    let told = q910_arrive(&physics, &mut scene, watcher, &map, watcher_seat);
    assert_eq!(told[0], watcher_seat[0], "the watcher is told its own x");
    assert_eq!(told[1], watcher_seat[1], "the watcher is told its own y");
    q910_frame(&physics, &mut scene, &mut map, 4);
    scene.send_initial_data(watcher);
    let blocks: Vec<[f32; 3]> = watcher_feed
        .take_avatar_packets(usize::MAX)
        .iter()
        .filter_map(|packet| match packet {
            crate::AvatarPacket::Full(full) if full.agent == walker => Some(full.position),
            _ => None,
        })
        .collect();
    assert_eq!(blocks.len(), 1, "the watcher got the walker's block once");
    (
        settled,
        blocks[0],
        scene.presences[&watcher].pose.position,
        told,
    )
}

/// Q910 FIX 1: **both presences are physical, and the first avatar's block is
/// read at the door the second one's own initial data opens.** The review's
/// measurement, reproduced on the unfixed tree: the walker settled for four
/// frames on the flat cell, the watcher arrived at the same XY, one frame ran,
/// and the walker's full block through the watcher's initial-data path carried
/// `[127.862854, 127.53066, 26.050304]` — the arrival's own XY moved 0.137146 m
/// in x and 0.46934 m in y, 0.489 m in all. Moving only the watcher 6 m east gave
/// `[128, 128, 26.050009]`.
///
/// **The trace against Pin10, and the mechanism.** `MakeRootAgent` casts down
/// from `physTestHeight` with `RayFilterFlags.BackFaceCull |
/// RayFilterFlags.PrimsNonPhantomAgents` (`ScenePresence.cs` 1552-1613), which
/// carries the agent layer, takes the first hit and lifts the newcomer to
/// `hit.Z + localAVHalfHeight` (1608-1610) before it writes the position back
/// over `m_pos` (1615). A newcomer arriving over a settled avatar is therefore
/// placed **on top of it** and the two capsules never share a centre:
/// [fixtures/avatars](../../../../../fixtures/avatars/README.md) records exactly that,
/// the second bot arriving about two metres above the owner and pushing the owner
/// 2 cm west to 127.98. **Ferroan's arrival ran no ray.** `Request::Arrive`
/// lifted Z with `arrival_centre_lifted` and the create the next heartbeat built
/// posted at the same XY, so the two `CharacterVirtual` capsules started
/// interpenetrating and the first step depenetrated them, the older one taking
/// the shove.
///
/// The measured sweep put the threshold where the geometry put it.
/// `DEFAULT_AVATAR_SIZE` is `[0.45, 0.6, 2.1]` and `capsule_from_size` gives it a
/// radius of 0.225 m (`crates/ferroan-physics/src/character.rs` 82-89 against
/// `MIN_RADIUS` 0.2), so two capsules touch at 0.45 m of centre separation. Every
/// row below is the **unfixed** tree:
///
/// | watcher's x offset | walker's block after one frame | horizontal shove |
/// | --- | --- | --- |
/// | 0.0 m | `[127.862854, 127.53066, 26.050304]` | 0.489 m |
/// | 0.3 m | `[127.810005, 128.0, 26.050009]` | 0.190 m |
/// | 0.6 m | `[128.0, 128.0, 26.050009]` | none |
/// | 0.9, 1.2, 2.0, 6.0 m | `[128.0, 128.0, 26.050009]` | none |
///
/// **What closes it.** `Request::Arrive` now casts that ray. The landing policy
/// was already ported — `crates/ferroan-physics/src/landing_ray.rs` and
/// `Physics::arrival_ray` (`crates/ferroan-physics/src/thread.rs` 1172) — and
/// `frame::character::arrival_seated` is the pin's gate, not a copy of it: it
/// reads `teleport_flags` off the arriving agent's own link, which the circuit
/// attaches before the arrival, so a plain login's `ViaLogin | ViaRegionID` pair
/// opens the cast and this rig's default of `ViaLogin` alone would not have
/// (`ScenePresence.cs` 1556-1558, `LLLoginService.cs` 737, 747, 768, 777-778).
/// Of the six inputs the gate reads it substitutes five — `carried`,
/// `position_changed`, `supports_filtered`, the terrain height and
/// `Appearance.AvatarHeight` — and each substitution is named in that function's
/// own doc comment.
///
/// The raise is the capsule's own 2.1 m and not the wearer's 1.9 m, because
/// Ferroan's capsule is always `DEFAULT_AVATAR_SIZE` and nothing else sizes one;
/// 0.95 m of `localAVHalfHeight` would leave the newcomer 10 cm inside the one
/// below it, which is the interpenetration this row exists to remove. An arrival
/// the cast does not move is left exactly as the terrain lift had it: the landing
/// answer replaces the position only when a hit was selected, so a login over
/// open ground takes one association of the same seat rather than a third, and no
/// fixture this row reads moves by a digit.
///
/// With the cast in, the same-XY case tells the watcher
/// `[128.0, 128.0, 28.142712]` — 2.093 m over the walker's settled
/// `[128.0, 128.0, 26.050009]`, which is the captured "about two metres above the
/// owner" — and the walker's first block is its own settled record on all three
/// axes. The 0.6 m and 6.0 m cases still tell the centre, because at those
/// separations the cast starts outside the walker's 0.225 m radius and misses it;
/// that is the pin's own answer for a newcomer beside rather than over a settled
/// avatar, and the difference between the two cases is what the sweep above was
/// measuring.
///
/// **The C# comparison, and what stays pending.** The three recorded C# legs at
/// [docs/found/Q153d.md](../../../../../docs/found/Q153d.md) 82 arrive at
/// `127.9986 127.9986 26.0498`, identical to the printed fourth decimal, while
/// the three Ferroan legs there are bimodal — f1 at `127.6368 127.6575 26.0430`
/// against f2 and f3 at `128.1570 127.5370 26.0438`, 0.5202 m in x, 0.1205 m in y
/// and 0.0008 m in z apart. So the spread across the historical live runs is
/// recorded there and this rig reproduces its size in one frame. **The ten-login
/// comparison is still pending**: it needs the live harness and a grid, and
/// nothing in this file witnesses it.
#[test]
fn the_second_arrival_does_not_move_the_first_avatar() {
    let centre = captured_arrival_centre();

    // Far enough apart that the two capsules never meet. This is the case a
    // regression in the arrival or in the exclusivity between the two writers
    // would redden: the first avatar's block is the centre on all three axes and
    // the second arrival moves nothing. The ray the arrival casts finds nothing
    // under it 6 m from the walker, so the watcher is told its own centre.
    let (settled, block, watcher, told) = q910_two_presences(6.0);
    assert_eq!(settled[0], centre[0], "6 m: the walker's x");
    assert_eq!(settled[1], centre[1], "6 m: the walker's y");
    assert!(
        (centre[2] - settled[2]).abs() <= Q910_SETTLE,
        "6 m: the walker settles the centimetre the centre sits above its seat \
         and no further, {settled:?}"
    );
    assert_eq!(
        block, settled,
        "6 m: the block the watcher was sent is the record"
    );
    assert_eq!(block[0], centre[0], "6 m: the watcher's first block, x");
    assert_eq!(block[1], centre[1], "6 m: the watcher's first block, y");
    assert!(
        (centre[2] - block[2]).abs() <= Q910_SETTLE,
        "6 m: the watcher's first block, z, {block:?}"
    );
    assert_eq!(watcher[0], 134.0, "6 m: the watcher settled on its own x");
    assert_eq!(
        watcher[1], centre[1],
        "6 m: the watcher settled on its own y"
    );
    assert!(
        (centre[2] - watcher[2]).abs() <= Q910_SETTLE,
        "6 m: the watcher's own settle, {watcher:?}"
    );
    assert_eq!(
        told[2], centre[2],
        "6 m: the ray found nothing under the watcher, so it is told its own \
         centre and not a landing height"
    );

    // 0.6 m: past the 0.45 m at which the two capsules touch, so no contact and
    // no shove. This row is what puts the threshold where the geometry puts it.
    // It is also the row that puts the *ray's* reach there: the walker's capsule
    // is 0.225 m in radius, so a cast down the watcher's own x at 128.6 misses
    // it and the watcher is told its centre as at 6 m.
    let (settled, block, _, told) = q910_two_presences(0.6);
    assert_eq!(settled[0], centre[0], "0.6 m: the walker's x is unmoved");
    assert_eq!(settled[1], centre[1], "0.6 m: the walker's y is unmoved");
    assert_eq!(block, settled, "0.6 m: the block is the record");
    assert_eq!(
        told[2], centre[2],
        "0.6 m: the cast misses a capsule 0.225 m in radius, so the watcher is \
         told its own centre"
    );

    // The same XY, where the two capsules meet, and the assertion the review
    // asks for: the watcher's first block carries the walker on **all three
    // axes**. Two centimetres on x and y is the bound the review drew and the
    // one the captured reference witnesses --
    // [fixtures/avatars/README.md](../../../../../fixtures/avatars/README.md) 5
    // records the C# owner "pushed 2 cm west (127.98) by the newcomer stacked
    // on it", so the pin itself does not leave the avatar below untouched, and
    // a bound tighter than the reference's own residual would be a number no
    // reference gives. The defect this excludes is 24 times it: the unfixed tree
    // read `[127.862854, 127.53066, 26.050304]` here, 0.137146 m in x and
    // 0.46934 m in y. This rig's own output is exact immobility, and the block
    // is the record on the next line, so nothing here is fitted to it.
    let (settled, block, watcher, told) = q910_two_presences(0.0);
    assert!(
        (centre[0] - block[0]).abs() <= Q910_STACK_PUSH,
        "same XY: the walker's first block, x, {block:?}"
    );
    assert!(
        (centre[1] - block[1]).abs() <= Q910_STACK_PUSH,
        "same XY: the walker's first block, y, {block:?}"
    );
    assert!(
        (centre[2] - block[2]).abs() <= Q910_SETTLE,
        "same XY: the walker's first block, z, {block:?}"
    );
    assert_eq!(block, settled, "same XY: the block is the record");
    // The raise itself, and the source of its bound. The same captured line
    // records "the second bot arrives about two metres above the owner" and
    // names the cause -- `MakeRootAgent`'s landing ray "hits the owner's capsule
    // and stacks the newcomer on it". The arithmetic behind those words is
    // `ScenePresence.cs` 1608-1610, `dest = hit.Z + localAVHalfHeight`, over a
    // hit on the settled one's capsule, so the raise is the capsule's own 2.1 m
    // and the bound is drawn at the captured words and not at this rig's output.
    // The capture is Pin8 on ubODE and its compare masks Z, so it witnesses the
    // size of the raise and not its last digit.
    assert!(
        (2.0..=2.2).contains(&(told[2] - settled[2])),
        "same XY: the watcher is raised about two metres over the owner, the \
         capsule's own height, {told:?} against the owner's {settled:?}"
    );
    // And the watcher is stacked, not fallen. The ray's hit leaves the newcomer a
    // few millimetres inside the capsule below it and the contact resolves that
    // on the first step, so the rig reads the watcher 4.73 cm **above** the
    // height the arrival told it — `28.142712` becoming `28.190008` — and holds
    // it there through the eight frames after. That pair is recorded here and
    // not asserted, because both numbers are this rig's own output and no
    // reference gives either; what is asserted is the direction, with the same
    // settle slack the other two cases allow. A watcher that fell through the one
    // below it would read the capsule's own 2.1 m under, which is the distance
    // this is drawn to exclude.
    assert!(
        watcher[2] + Q910_SETTLE >= told[2],
        "same XY: the watcher did not fall through the one below it, {watcher:?} \
         against the {told:?} the arrival raised it to"
    );
}

/// Q910's review FIX 1: **two arrivals with no heartbeat between them.** The
/// case above settles the first avatar for four frames before admitting the
/// second, so its landing ray is cast at a character the worker already holds
/// and stacks the newcomer on it. The scene answers successive requests before
/// its next heartbeat (`frame/run.rs` drains at 603 and 667 and heartbeats at
/// 627, in the first branch only), and a ray cast at the first arrival's reply
/// cannot see a character the heartbeat has not posted yet (`frame/character.rs`
/// 621 against `frame.rs` 17557; the review read 613 and 17496 at its own
/// revision): both replies read
/// the same centre, the two capsules start interpenetrating, and the first step
/// resolves that by shoving them apart.
///
/// **The pin has no such window.** `MakeRootAgent` writes the lifted position
/// over `m_pos` (1615) and calls `AddToPhysicalScene` inside that same arrival
/// (`ScenePresence.cs` 1628 on the `Default`-flags branch and 1633 on the
/// other), which builds the avatar and inserts its query marker with it
/// (`JoltPhysicsBackend.cs` 3052-3064: a kinematic marker on the inert
/// `AvatarQuery` layer whose whole stated purpose is "so RayCast/Overlap/Shape
/// Cast can find the avatar"). The second login's `RayCastFiltered` therefore
/// meets the first avatar's marker and stacks the newcomer on it, before any
/// step has run and on a login thread that took no frame boundary.
///
/// The reproduction the review measured on the unfixed tree: the same-position
/// arrivals with the second request immediately after the first reply both
/// answered `[128, 128, 26.06]`, and four frames later the newcomer stood at
/// `[127.62278, 127.67335, 26.050009]`, about 0.50 m sideways.
#[test]
fn two_arrivals_with_no_heartbeat_between_them_stack_the_second() {
    let centre = captured_arrival_centre();
    let seat = [128.0, 128.0, 0.0];
    let (physics, mut scene, walker, mut map) = q910_rig(0x910_00f3);
    let walker_viewer = super::open_stored_viewer_with_flags(&mut scene, walker, Q910_LOGIN_FLAGS);
    let _ = walker_viewer.take_avatar_packets(usize::MAX);

    let first = q910_arrive(&physics, &mut scene, walker, &map, seat);
    assert_eq!(first, centre, "the first arrival is told the centre");

    // The second request, immediately after the first reply: no `q910_finish`,
    // no frame and no heartbeat between the two, which is the window the review
    // measured and the only difference from `q910_two_presences(0.0)` above.
    let watcher = Uuid::from_u128(0x910_00f4);
    let watcher_viewer =
        super::open_stored_viewer_with_flags(&mut scene, watcher, Q910_LOGIN_FLAGS);
    let _ = watcher_viewer.take_avatar_packets(usize::MAX);
    let stacked = q910_arrive(&physics, &mut scene, watcher, &map, seat);

    // The stack itself, and its bound: the same captured "about two metres above
    // the owner" and the same arithmetic the case above draws it from
    // (`ScenePresence.cs` 1608-1610, `dest = hit.Z + localAVHalfHeight`, over a
    // hit on the settled one's 2.1 m capsule). X and y are the watcher's own.
    assert_eq!(stacked[0], seat[0], "the watcher is told its own x");
    assert_eq!(stacked[1], seat[1], "the watcher is told its own y");
    assert!(
        (2.0..=2.2).contains(&(stacked[2] - first[2])),
        "the second arrival's landing ray saw the first avatar's character, so \
         it is stacked about two metres over it, {stacked:?} against the {first:?} \
         the first arrival was told. Both answers reading one centre is the \
         unfixed tree's: the ray is cast at a worker the heartbeat has not yet \
         told about the first character"
    );
    assert_eq!(
        scene.presences[&watcher].pose.position, stacked,
        "and the record carries the height the ray gave it, so the packet, the \
         `GridUser` row and the spawn are one number"
    );

    // The shove the interpenetration used to buy. The bound is the captured
    // reference's own residual and the one `Q910_STACK_PUSH` states: the pin's
    // avatar below a stacked landing does move, 2 cm west in
    // [fixtures/avatars/README.md](../../../../../fixtures/avatars/README.md) 5,
    // and what is excluded is the depenetration, 24 times it.
    q910_finish(&physics, &mut scene, &map);
    for frame in 0..4u32 {
        q910_frame(&physics, &mut scene, &mut map, frame);
    }
    let walker_after = scene.presences[&walker].pose.position;
    assert!(
        (walker_after[0] - centre[0]).abs() <= Q910_STACK_PUSH,
        "four frames on: the first avatar was not shoved sideways, {walker_after:?}"
    );
    assert!(
        (walker_after[1] - centre[1]).abs() <= Q910_STACK_PUSH,
        "four frames on: the first avatar was not shoved sideways, {walker_after:?}"
    );
    let watcher_after = scene.presences[&watcher].pose.position;
    assert!(
        watcher_after[2] + Q910_SETTLE >= stacked[2],
        "and the newcomer did not fall through the one below it, {watcher_after:?} \
         against the {stacked:?} the arrival raised it to"
    );
}

/// Q910's review FIX 2: **an existing root re-arriving on its own capsule.**
///
/// The review measured it with one resident settled at `[128, 128, 26.050009]`
/// and the scene arrival repeated for that same agent with the login flags
/// still attached: the reply was `[128, 128, 28.142712]`, a rise of 2.09 m in an
/// otherwise empty region. The arm reads the presence it already holds, but it
/// ran the landing query unconditionally and wrote the self-hit height onto the
/// record, the packet and the spawn.
///
/// **The pin never casts here.** `MakeRootAgent` opens with
/// `if (!IsChildAgent) return false;` (`ScenePresence.cs` 1441-1442 at Pin10),
/// which sits **above** the ground read at 1536, the first lift at 1548-1550,
/// the landing ray at 1552-1613, the write-back at 1615 and `AddToPhysicalScene`
/// at 1628-1633; `CompleteMovement` then logs "Aborting CompleteMovement call
/// for {0} in {1} as they are already root" and returns (2376-2381). So an
/// already-root agent has no landing block and no character created by this
/// path, and the position it holds is the one it keeps.
///
/// The newcomer in the test above cannot meet this case, and neither could the
/// old deferred create: a character is created **after** its own arrival's ray,
/// so the only presence whose capsule that ray can find is one an earlier
/// heartbeat published. An existing root is exactly that presence, which is why
/// FIX 1 and FIX 2 are one round and not two — the create moved into the
/// arrival, and the arrival now has to refuse to cast at a presence it already
/// holds.
///
/// `a_rearrival_on_a_root_presence_keeps_the_camera_the_viewer_sent`
/// (`frame/tests/viewer_effect.rs` 780) already exercises root re-arrival, on a
/// stand-in region where the lift answers the pose it was given and so cannot
/// show a rise. This is the characters-region half of the same 1441 line.
#[test]
fn an_existing_root_re_arrival_keeps_the_position_it_holds() {
    let centre = captured_arrival_centre();
    let seat = [128.0, 128.0, 0.0];
    let (physics, mut scene, walker, mut map) = q910_rig(0x910_00f5);
    let walker_viewer = super::open_stored_viewer_with_flags(&mut scene, walker, Q910_LOGIN_FLAGS);
    let _ = walker_viewer.take_avatar_packets(usize::MAX);

    assert_eq!(
        q910_arrive(&physics, &mut scene, walker, &map, seat),
        centre,
        "the first arrival is told the centre"
    );
    q910_finish(&physics, &mut scene, &map);
    for frame in 0..4u32 {
        q910_frame(&physics, &mut scene, &mut map, frame);
    }
    let settled = scene.presences[&walker].pose.position;
    assert_eq!(settled[0], centre[0], "the walker kept its own x");
    assert_eq!(settled[1], centre[1], "the walker kept its own y");
    assert!(
        (centre[2] - settled[2]).abs() <= Q910_SETTLE,
        "the walker settled on the centre, {settled:?}"
    );

    // The same agent, the same link, the same flags: a second `Request::Arrive`
    // for a presence the scene already holds as root. Nothing else is posted
    // between the two, so this is the review's case and not a crossing.
    let again = q910_arrive(&physics, &mut scene, walker, &map, seat);
    assert_eq!(
        again, settled,
        "a re-arrival on an existing root raised it onto its own capsule, \
         {again:?} against the {settled:?} it was settled at: 1441 sits above \
         the landing ray at 1552-1613, so the pin casts nothing here. The review \
         measured this rise at 2.09 m, [128, 128, 28.142712] over a resident at \
         [128, 128, 26.050009]"
    );
    assert_eq!(
        scene.presences[&walker].pose.position, settled,
        "and the record is the position it held, which is what the packet, the \
         `GridUser` row and the spawn carry"
    );

    // The frames still run, and the character the first arrival created is
    // still the one the worker steps: a refused landing block is not a refused
    // reconcile, and the presence never stopped stepping.
    for frame in 4..8u32 {
        q910_frame(&physics, &mut scene, &mut map, frame);
    }
    let after = scene.presences[&walker].pose.position;
    assert!(
        (after[0] - settled[0]).abs() <= Q910_STACK_PUSH
            && (after[1] - settled[1]).abs() <= Q910_STACK_PUSH,
        "four more frames: the re-arrival left the walker where it stood, {after:?}"
    );
    assert!(
        (centre[2] - after[2]).abs() <= Q910_SETTLE,
        "and it is still standing on the centre and not having fallen or risen, {after:?}"
    );
}

/// Q910 step 1's fourth case: a login right after a logout of the same agent.
/// The second session is posted 6 m away in x, so a record the frame kept from
/// the first session would show as an x the answer did not carry.
///
/// Its z is the raw `StartPos` a client sends and not a stored row's height,
/// because a stored row would leave the lift nothing to do. A row this rig has
/// logged out of reads `26.050009` — the settle the frames above leave the
/// record at — and `arrival_centre` compares an asked z against the seat
/// `terrain + stand_half + feet_offset`, `26.05` here, the `ARRIVAL_LIFT` `0.01`
/// going on to the answer and not into the seat (`frame/character.rs` 413-421).
/// That compare is `try_compute_unbury` with `eps` `0.0` (416), which answers
/// `Some` only below the seat and `None` at or above it
/// (`crates/ferroan-physics/src/character.rs` 291-304), and `26.050009` is above
/// `26.049999` by 8.8e-6 — 7 ULP, measured in f32 — so the row comes back
/// unchanged and the second session would be told the number it was already
/// given. The stand-in regime stores `27.1` instead and the same refusal answers
/// it; Q833 measured both
/// ([docs/found/Q833.md](../../../../../docs/found/Q833.md) 9).
///
/// The logout is followed by a frame, which is the production order: the remove
/// reaches the reconcile on the heartbeat the loop runs before the next arrival,
/// and `work_for` frees the handle before `CreateAvatar` takes another
/// (`frame/character.rs` 883-886). A logout with no frame before the re-login is
/// a different question and Q910 does not answer it; docs/found/Q910.md records
/// what it measured.
#[test]
fn a_login_after_a_logout_answers_its_own_centre() {
    use crate::frame::Request;

    let (physics, mut scene, agent, mut map) = q910_rig(0x910_0003);
    let _viewer = super::open_stored_viewer_with_flags(&mut scene, agent, Q910_LOGIN_FLAGS);
    let centre = captured_arrival_centre();

    let first = q910_arrive(&physics, &mut scene, agent, &map, [128.0, 128.0, 0.0]);
    assert_eq!(first, centre, "the first session's answer");
    q910_finish(&physics, &mut scene, &map);
    for frame in 0..12u32 {
        q910_frame(&physics, &mut scene, &mut map, frame);
    }

    let (remove_reply, mut removed) = tokio::sync::oneshot::channel();
    assert!(answer(
        Request::Remove {
            agent,
            owner: None,
            reply: remove_reply,
        },
        &mut scene,
        Some(&map),
        &[],
        0,
        no_physics(),
        None,
    ));
    let _ = removed.try_recv();
    assert!(
        !scene.presences.contains_key(&agent),
        "the logout left the presence"
    );
    // The frame the reconcile runs on, so the remove reaches the worker before
    // the next arrival asks for a character.
    let _ = take_physics_heartbeat(&physics, &mut scene, Some(&map));

    let second = [134.0, 128.0, 0.0];
    let reported = q910_arrive(&physics, &mut scene, agent, &map, second);
    assert_eq!(
        reported,
        [second[0], second[1], centre[2]],
        "the second session is told the centre over its own cell: x and y are the \
         pose the region posted and z is the capture's, the same 25.0 m cell \
         everywhere in this rig"
    );
    assert_eq!(
        scene.presences[&agent].pose.position,
        [second[0], second[1], centre[2]],
        "and the record carries it, so the block a second viewer is sent is the \
         same number the arriving viewer was told"
    );

    q910_finish(&physics, &mut scene, &map);
    for frame in 0..8u32 {
        q910_frame(&physics, &mut scene, &mut map, frame);
    }
    let settled = scene.presences[&agent].pose.position;
    assert_eq!(settled[0], second[0], "x survived the settle");
    assert_eq!(settled[1], second[1], "y survived the settle");
    assert!(
        (centre[2] - settled[2]).abs() <= Q910_SETTLE,
        "the second session settled on its own centre and not through the \
         terrain: {settled:?}"
    );
}

/// Q833: the terrain an arrival reads and the terrain the collision surface is
/// cooked from are one number. That is the invariant `CreateAvatar`'s own comment
/// states (`JoltScene.cs` 1180-1188 at Pin10) — "Heights agree with the collision
/// surface because both come from that one field" — and it is what lets a centre
/// and the ground the character then stands on be quoted as one fact.
///
/// Ferroan reaches that field by two routes, and the test is worth anything only
/// because they are two. The scene blends the map it holds through
/// [`ferroan_physics::terrain_height_at`], which clamps each of the four sample
/// indices to the last real one instead of cooking a padded square; the worker
/// answers through the square `pad_heightfield` cooked and posted, read by
/// `Physics::scene_terrain_height_at`. On a slope, at the far edge and past it,
/// the two agree bit for bit.
#[test]
fn the_arrivals_terrain_and_the_workers_cooked_field_are_one_number() {
    let cells: Vec<f32> = (0..REGION_SIZE[1])
        .flat_map(|_y| (0..REGION_SIZE[0]).map(move |x| 10.0 + x as f32 * 0.25))
        .collect();
    let config = Config::parse("[Startup]\nphysics = Jolt\n[Jolt]\nPhysicsStepRate = 0\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n")
        .expect("the rig's ini");
    let physics = Physics::start(&config, FRAME_TIME).expect("the worker");
    physics.set_scene_terrain(&cells).expect("the terrain");
    let map = Heightmap::from_cells(REGION_SIZE[0] as i32, REGION_SIZE[1] as i32, cells);
    let last = (REGION_SIZE[0] - 1) as f32;
    for (x, y) in [
        (0.0, 0.0),
        (104.5, 128.25),
        (128.0 + 1.0e-4, 128.0 + 1.0e-4),
        (last, 128.0),
        (last + 0.5, 128.75),
        (1024.0, -1024.0),
    ] {
        let scene_read =
            ferroan_physics::terrain_height_at(map.width(), map.height(), map.cells(), x, y);
        let cooked = physics
            .scene_terrain_height_at(x, y)
            .expect("the worker answers a terrain read");
        assert_eq!(
            scene_read.to_bits(),
            cooked.to_bits(),
            "the scene's blend and the worker's cooked field disagree at {x} {y}"
        );
    }
}

/// Q833's fault and its repair on a slope: the centre an arriving character is
/// created at is `ArrivalCentreZ` over `TerrainHeightAt`'s blend, and the seat
/// the stand-in's cell would have given is a different number here.
///
/// The expected terrain is the blend written out from the four samples the
/// clamped position falls in (`JoltScene.cs` 269-282 at Pin10) and not read off
/// the reader under test, and the expected cell seat is
/// [`crate::walk::terrain_height`]'s — the read the stand-in keeps. A map whose
/// four samples are all distinct, so a swapped corner moves the number, and
/// 4 m across so the whole map is the region's edge.
#[test]
fn the_arrival_on_a_slope_lifts_to_the_blend_and_not_to_the_cell() {
    use crate::frame::character::arrival_centre_lifted;

    let cells: Vec<f32> = (0..16)
        .map(|i| 8.0 + (i % 4) as f32 * 1.5 + (i / 4) as f32 * 0.37)
        .collect();
    let map = Heightmap::from_cells(4, 4, cells.clone());
    let stand_half = stand_half_for(DEFAULT_AVATAR_SIZE);
    let (extent_x, extent_y) = region_extent(Some(&map));
    let asked_z = -5.0;

    // Where the two reads answer different heights: a fractional cell, a slope
    // point, the far edge, a position outside the map that the clamp pulls in, a
    // hair off a corner — the shape a live run's second login takes — and the
    // far row at the clamp, where the cooked field's duplicate row is the one
    // the blend reads.
    let apart = [
        [0.5, 0.5, asked_z],
        [1.25, 2.5, asked_z],
        [2.999, 3.0, asked_z],
        [-5.0, 2.5, asked_z],
        [1.0001, 2.0001, asked_z],
        [0.5, 3.999, asked_z],
    ];
    for position in apart {
        let centre = arrival_centre_lifted(PoseOwner::Characters, Some(&map), position);
        let terrain = pin_blend(&cells, position[0], position[1]);
        assert_eq!(
            centre,
            [position[0], position[1], terrain + stand_half + 0.0 + 0.01],
            "at {position:?} the centre is `ArrivalCentreZ` over the blend"
        );
        let cell_seat =
            crate::walk::terrain_height(Some(&map), position, extent_x, extent_y) + stand_half;
        assert_ne!(
            centre[2],
            cell_seat + 0.0 + 0.01,
            "at {position:?} the blend and the stand-in's cell answer the same \
             height, so this position witnesses nothing about Q833"
        );
    }

    // Where the two agree, and each for a reason worth stating rather than by
    // luck: an exact cell corner has no fraction to blend, and the cooked field's
    // far row and far column both hold the last real sample, so the far corner
    // and the clamp's own edge collapse the blend onto one cell. A live run's
    // first login lands on the first of these, which is why its centre did not
    // move when Q833 changed the read and the second one did.
    let together = [
        [0.0, 0.0, asked_z],
        [3.5, 3.5, asked_z],
        [3.999, 0.0, asked_z],
    ];
    for position in together {
        let centre = arrival_centre_lifted(PoseOwner::Characters, Some(&map), position);
        let cell_seat =
            crate::walk::terrain_height(Some(&map), position, extent_x, extent_y) + stand_half;
        assert_eq!(
            centre[2],
            cell_seat + 0.0 + 0.01,
            "at {position:?} the blend and the cell answer one height"
        );
    }
}

/// `TerrainHeightAt` (`JoltScene.cs` 269-282 at Pin10) over a 4 m map, written
/// out from the C# for the test above: the clamp on the cooked side
/// `max(width, height) + 1`, the truncated cell and fraction, and the four
/// samples blended left to right. The far row and column of the cooked field
/// hold the last real sample, which is what the `min` below is.
fn pin_blend(cells: &[f32], x: f32, y: f32) -> f32 {
    let side = 5.0f32;
    let limit = side - 1.001;
    let x = x.clamp(0.0, limit);
    let y = y.clamp(0.0, limit);
    let x0 = x as usize;
    let y0 = y as usize;
    let fx = x - x0 as f32;
    let fy = y - y0 as f32;
    let at = |column: usize, row: usize| cells[row.min(3) * 4 + column.min(3)];
    let h00 = at(x0, y0);
    let h10 = at(x0 + 1, y0);
    let h01 = at(x0, y0 + 1);
    let h11 = at(x0 + 1, y0 + 1);
    h00 * (1.0 - fx) * (1.0 - fy) + h10 * fx * (1.0 - fy) + h01 * (1.0 - fx) * fy + h11 * fx * fy
}

/// Q829's other half, and the one the merge queue's chat leg turned on: a region
/// the stand-in owns answers the seat at both doors.
///
/// The pin applies `ArrivalCentreZ` only inside the Jolt module's `CreateAvatar`
/// (`JoltScene.cs` 1164-1221 at Pin10), whose own comment says BulletS and ubODE
/// take the position as given, so a region on D38's stand-in has no centre to
/// report. Gating the lift on the heightmap alone put the centre in the
/// `AgentMovementComplete` and in the `GridUser` row while the record — and so
/// the chat pose the viewer reads — stayed at the seat, which
/// `grid_capture::say_keeps_arrival_xy` refuses. The map and the asked Z below
/// are the Jolt-region tests' own, so the answers here witness the gate and not
/// the arithmetic: a frame that lifted on the map alone answers the captured
/// centre at both doors and reddens.
#[test]
fn a_stand_in_region_answers_the_seat_at_both_doors() {
    use crate::frame::Request;

    let agent = Uuid::from_u128(25);
    let mut scene = bare_scene();
    scene.pose_owner = PoseOwner::StandIn;
    let map = flat_map(REGION_SIZE[0] as i32, 25.0);
    // Under the terrain, so the lift is the one a Jolt region takes here.
    let seat = [128.0, 128.0, 0.0];
    assert_ne!(
        seat,
        captured_arrival_centre(),
        "the premise: the asked pose is not the centre a Jolt region answers, so \
         neither answer below can hold by arithmetic alone"
    );

    let (reply, mut answered) = tokio::sync::oneshot::channel();
    assert!(answer(
        Request::Arrive {
            agent,
            pose: pose_at(seat),
            look_at: EAST,
            active_group: None,
            reply,
        },
        &mut scene,
        Some(&map),
        &[],
        0,
        no_physics(),
        None,
    ));
    assert_eq!(
        answered
            .try_recv()
            .expect("the arrival was answered")
            .position,
        seat,
        "the packet carries the seat the record keeps and not the centre, \
         because chat reads the record and the two have to be one number"
    );

    let (centre_reply, mut centre_answer) = tokio::sync::oneshot::channel();
    assert!(answer(
        Request::ArrivalCentre {
            position: seat,
            reply: centre_reply,
        },
        &mut scene,
        Some(&map),
        &[],
        0,
        no_physics(),
        None,
    ));
    assert_eq!(
        centre_answer.try_recv().expect("the centre was answered"),
        seat,
        "the door the `GridUser` row is written from answers the seat too, so \
         the row and the packet agree on a region the stand-in owns"
    );
}

/// The owner's other half, and the one D38's default rests on: a region the
/// stand-in owns posts no character work, so its heartbeat takes the idle door
/// — the door the frame posts through today — and the reconcile does not run for
/// it at all. `the_owner_is_the_regions_ini_and_only_the_regions_ini` proves the
/// owner is resolved from the ini; this proves the resolved owner is what
/// [`heartbeat_work`] asks, so a stand-in region neither reaches the character
/// post nor pays for a second tuning parse.
#[test]
fn a_stand_in_region_posts_no_character_work() {
    let agent = Uuid::from_u128(21);
    let mut scene = bare_scene();
    scene.pose_owner = PoseOwner::StandIn;
    arrive_in(&mut scene, agent, [10.0, 20.0, 30.0]);
    assert!(
        scene.presences[&agent].body.steps(),
        "the presence is a walker the stand-in owns, so the reconcile would have something to do"
    );

    let config = default_jolt_config().expect("the rig's config");
    let physics = Physics::start(&config, FRAME_TIME).expect("the worker");
    let work = heartbeat_work(&physics, &mut scene, None);

    assert!(
        work_is_idle(&work),
        "a stand-in region's post carries no character work"
    );
    assert!(
        scene.characters.is_empty(),
        "the reconcile did not run for a stand-in region"
    );
}

/// A presence the worker could not step is not written: a NaN position would
/// reach the terse block and the wire, which assume a finite pose.
#[test]
fn a_state_that_is_not_finite_is_not_usable() {
    assert!(state_is_usable(&state(1, [1.0, 2.0, 3.0], [0.0; 3], true)));
    assert!(!state_is_usable(&state(
        1,
        [f32::NAN, 2.0, 3.0],
        [0.0; 3],
        true
    )));
    assert!(!state_is_usable(&state(
        1,
        [1.0, 2.0, 3.0],
        [0.0, f32::INFINITY, 0.0],
        true
    )));
}

/// The predicate above is not the claim; asking it is. Two characters drain on
/// one heartbeat and the unusable state is skipped without taking the answer
/// with it: the finite state beside it still writes its pose, its velocity and
/// its ground contact. The same drain also proves the two characters did not
/// draw one local id from the region's space, which is what keys an answer back
/// to a presence at all.
#[test]
fn a_state_that_is_not_finite_does_not_reach_the_pose() {
    let first = Uuid::from_u128(17);
    let second = Uuid::from_u128(18);
    let mut scene = bare_scene();
    scene.pose_owner = PoseOwner::Characters;
    arrive_in(&mut scene, first, [10.0, 20.0, 30.0]);
    arrive_in(&mut scene, second, [12.0, 22.0, 30.0]);

    let work = work_for(tuning(), &mut scene, None);
    assert_eq!(work.create.len(), 2, "both arrivals are created");
    let seats: Vec<(Uuid, u32)> = scene
        .characters
        .iter()
        .map(|(agent, seat)| (*agent, seat.local_id))
        .collect();
    assert_ne!(
        seats[0].1, seats[1].1,
        "the two characters drew one local id from the region's space"
    );
    apply(
        &mut scene,
        &CharacterAnswer {
            created: seats
                .iter()
                .enumerate()
                .map(|(index, (_, local_id))| (*local_id, index as u32 + 1))
                .collect(),
            refused: Vec::new(),
            states: Vec::new(),
            planes: Vec::new(),
            steps_run: 1,
            step_records: Vec::new(),
        },
        APPLY_NOW_MS,
    );

    let (bad_agent, bad_id) = seats[0];
    let (good_agent, good_id) = seats[1];
    let held_position = scene.presences[&bad_agent].pose.position;
    let held_velocity = scene.presences[&bad_agent].pose.velocity;
    let held_colliding = scene.presences[&bad_agent].body.is_colliding();

    apply(
        &mut scene,
        &CharacterAnswer {
            created: Vec::new(),
            refused: Vec::new(),
            states: vec![
                state(bad_id, [f32::NAN, 0.0, 0.0], [1.0, 2.0, 3.0], true),
                state(good_id, [40.0, 50.0, 60.0], [0.0, 0.0, 0.0], true),
            ],
            planes: Vec::new(),
            steps_run: 1,
            step_records: Vec::new(),
        },
        APPLY_NOW_MS,
    );

    let bad = &scene.presences[&bad_agent];
    assert_eq!(
        bad.pose.position, held_position,
        "the unusable state's position was written onto the pose"
    );
    assert_eq!(
        bad.pose.velocity, held_velocity,
        "the unusable state's velocity was written onto the pose"
    );
    assert_eq!(
        bad.body.is_colliding(),
        held_colliding,
        "the unusable state wrote the ground contact the animator reads"
    );
    assert_eq!(
        scene.presences[&good_agent].pose.position,
        [40.0, 50.0, 60.0],
        "the guard skipped one state and not the whole answer"
    );
}

/// The first seam: an arrival is a stepping presence, so it gets a character.
#[test]
fn a_stepping_presence_gets_a_character() {
    let agent = Uuid::from_u128(11);
    let mut scene = character_scene(agent, [10.0, 20.0, 30.0]);
    let work = work_for(tuning(), &mut scene, None);
    assert_eq!(work.create.len(), 1, "the arrival is created");
    assert!(work.remove.is_empty());
    assert!(work.movement.is_empty(), "an unplaced seat has no handle");
    let desc = &work.create[0].desc;
    assert_eq!(desc.user_data, scene.characters[&agent].local_id);
    assert_eq!(desc.jump_speed, tuning().jump_speed);
    // Q153e: the window is carried at construction, so the descriptor wants
    // contact events from its first frame (`ScenePresence.cs` 5557,
    // `pa.SubscribeEvents(100)`). This was the row's own divergence and the
    // collision plane needs it closed: an unsubscribed character is gated out
    // of every `Persist` report, so a resting avatar would be told once and
    // then have its plane reset every frame.
    assert!(
        desc.wants_contact_events,
        "subscribed at construction, so the Persist contacts reach the ring"
    );
    assert_eq!(
        desc.position,
        [10.0, 20.0, 30.0],
        "no map, so the terrain is 0.0 and 30.0 is above the seat: the ask stands"
    );
    assert!(
        desc.half_height.is_finite() && desc.half_height > 0.0,
        "the capsule came from the avatar's size"
    );
    assert!(desc.radius.is_finite() && desc.radius > 0.0);
    assert!(!scene.characters[&agent].placed());
    // The second frame asks for nothing new: the seat is the record that the
    // create was asked for, and asking again would make a second character.
    let again = work_for(tuning(), &mut scene, None);
    assert!(again.create.is_empty(), "one presence, one create");
    assert!(
        CharacterSeat::asked(4, [0.0; 3], 0).handle == 0,
        "the sentinel is zero"
    );
}

/// The same seam's first frame, which the pin has no gap in. The create carries
/// the intent inside itself, because `CreateCharacterInternal` pushes it straight
/// after `CreateCharacter` — "so frame 1 already has flying/desired set and
/// reports a valid state" (`JoltCharacter.cs` 155-174) — and `AddToPhysicalScene`
/// then sets `SetAlwaysRun`, whose setter pushes again
/// (`ScenePresence.cs` 5550-5559, `JoltCharacter.cs` 429-432). A handle-keyed
/// list cannot carry that: the handle does not exist until the worker answers and
/// the answer arrives after the step, so a create on this post would step with
/// zero desired velocity and `flying = false` — one `FRAME_TIME` of falling for
/// an arrival that flew, and the walk factor for an always-run avatar's first
/// step. [`work_for`]'s own comment carries the measurement; this is the test that
/// notices either half changing.
///
/// `CreateAvatar` then applies the caller's arrival velocity through
/// `SetMomentum` (`JoltScene.cs` 1192-1194 at Pin10, 1093-1095 at Pin9, the same
/// three lines in the same order). The overload `ScenePresence` uses passes zero
/// (`ScenePresence.cs` 5550-5552), so this does not ask for carry.
#[test]
fn a_created_character_carries_its_intent_on_the_create_post() {
    let agent = Uuid::from_u128(25);
    let mut scene = character_scene(agent, [10.0, 20.0, 30.0]);
    walk(&mut scene, agent);

    let asked = work_for(tuning(), &mut scene, None);
    assert_eq!(asked.create.len(), 1, "the arrival is created");
    assert!(
        asked.movement.is_empty(),
        "the seat has no handle until the worker answers, so the frame's own \
         push list is empty and the intent had to ride with the create"
    );
    assert!(asked.transforms.is_empty(), "a new seat moves to no one");
    let create = asked.create.first().expect("the create");
    assert_ne!(
        create.desired, [0.0; 3],
        "the create must carry the walk the presence asked for, which is the \
         intent the pin pushed on frame 1"
    );
    assert!(
        !create.jump,
        "the create carries no press: `push_of` passes the seat's latch and a \
         seat being created has none, which is the pin's `PhysicsActor?.` at \
         create (Q981)"
    );
    assert!(!create.flying, "the presence is not flying");

    let local_id = scene.characters[&agent].local_id;
    answer_created(&mut scene, agent, local_id, 7);

    let next = work_for(tuning(), &mut scene, None);
    assert!(next.create.is_empty(), "one presence, one create");
    assert_eq!(
        next.movement.len(),
        1,
        "the placed seat takes its own push from the next post"
    );
    assert_eq!(next.movement[0].handle, 7);
    assert_eq!(
        next.movement[0].desired, create.desired,
        "and pushes the same intent the create carried"
    );
}

/// The second seam: a presence that left is removed, and its handle is freed.
#[test]
fn a_leaving_presence_loses_its_character() {
    let agent = Uuid::from_u128(12);
    let mut scene = character_scene(agent, [10.0, 20.0, 30.0]);
    place(&mut scene, agent, 7);
    scene.presences.remove(&agent);
    let work = work_for(tuning(), &mut scene, None);
    assert_eq!(work.remove, vec![7], "the handle is freed");
    assert!(work.create.is_empty());
    assert!(work.movement.is_empty());
    assert!(
        scene.characters.contains_key(&agent),
        "the reconcile asks and keeps the seat: a post the worker refuses \
         carries the remove nowhere, and the next frame has to ask again"
    );
    acknowledge(&mut scene);
    assert!(
        scene.characters.is_empty(),
        "the seat leaves with the presence once the post is answered"
    );
}

/// The third seam: a region crossing is `set_child`, and a child has no actor.
#[test]
fn a_crossing_presence_loses_its_character() {
    let agent = Uuid::from_u128(13);
    let mut scene = character_scene(agent, [10.0, 20.0, 30.0]);
    place(&mut scene, agent, 7);
    scene
        .presences
        .get_mut(&agent)
        .unwrap()
        .body
        .set_child(true);
    let work = work_for(tuning(), &mut scene, None);
    assert_eq!(work.remove, vec![7]);
    acknowledge(&mut scene);
    assert!(scene.characters.is_empty());
    // And back: a root that arrives again is created again, with a new handle.
    scene
        .presences
        .get_mut(&agent)
        .unwrap()
        .body
        .set_child(false);
    let work = work_for(tuning(), &mut scene, None);
    assert_eq!(work.create.len(), 1, "the return is created again");
}

/// The fourth seam: a sit is `IsSatOnObject`, and a sitter has no actor.
#[test]
fn a_seated_presence_loses_its_character() {
    let agent = Uuid::from_u128(14);
    let mut scene = character_scene(agent, [10.0, 20.0, 30.0]);
    place(&mut scene, agent, 7);
    scene
        .presences
        .get_mut(&agent)
        .unwrap()
        .body
        .set_object_seat(true);
    let work = work_for(tuning(), &mut scene, None);
    assert_eq!(work.remove, vec![7]);
    acknowledge(&mut scene);
    assert!(scene.characters.is_empty());
    // A stand gives the actor back, as `Body::stand_up` does.
    scene
        .presences
        .get_mut(&agent)
        .unwrap()
        .body
        .set_object_seat(false);
    let work = work_for(tuning(), &mut scene, None);
    assert_eq!(work.create.len(), 1, "the stand is created again");
}

/// The sit seam the object-seat leg above does not reach. `Body::set_sit` sets
/// `seated` and leaves the actor alone — the pin takes the presence out of the
/// physical scene at 3817 and Ferroan's sit write does not clear the actor on
/// this side — so `Body::steps`' `!seated` clause is the whole of the removal
/// here, and a leg that dropped it would leave a sitter's character in the
/// worker's scene being stepped under them.
#[test]
fn a_sit_pose_loses_its_character() {
    let agent = Uuid::from_u128(15);
    let mut scene = character_scene(agent, [10.0, 20.0, 30.0]);
    place(&mut scene, agent, 7);
    assert!(
        scene.presences[&agent].body.steps(),
        "the arrival is a walker before the sit"
    );
    use crate::motion::SitSeat;
    scene
        .presences
        .get_mut(&agent)
        .expect("the presence")
        .body
        .set_sit(SitSeat {
            part: Uuid::from_u128(629),
            group_local_id: 117,
            offset: [0.0, 0.0, 0.0],
        });
    assert!(
        !scene.presences[&agent].body.steps(),
        "the sit takes the body out of the walkers"
    );
    let work = work_for(tuning(), &mut scene, None);
    assert_eq!(work.remove, vec![7], "the sit removes the character");
    assert!(
        work.movement.is_empty(),
        "and does not push the handle it is freeing on the same post: the \
         worker frees the handle before it applies the movements"
    );
    acknowledge(&mut scene);
    assert!(scene.characters.is_empty(), "and the seat goes with it");
    // `StandUp` gives the sitter back, so the seam is not permanent.
    scene
        .presences
        .get_mut(&agent)
        .expect("the presence")
        .body
        .stand_up();
    let work = work_for(tuning(), &mut scene, None);
    assert_eq!(work.create.len(), 1, "the stand is created again");
}

/// The feed: the movement request scaled by the worker's own tuning, with the
/// latch and the fly flag the character carries. The arithmetic is
/// [`desired_velocity`]'s, which
/// `motion::tests::the_scene_request_times_the_modifier_is_the_intent_the_pin_recorded`
/// already checks against the recorded `intent_desired`; what this test adds is
/// that the frame feeds it the request the movement wrote and not an integrated
/// velocity, and that it hands over the tuning rather than a constant.
#[test]
fn the_feed_scales_the_request_by_the_workers_tuning() {
    let agent = Uuid::from_u128(15);
    let mut scene = character_scene(agent, [10.0, 20.0, 30.0]);
    place(&mut scene, agent, 7);
    walk(&mut scene, agent);
    let request = scene.presences[&agent].body.request_velocity();
    assert_ne!(
        request, [0.0; 3],
        "the movement must ask for something or this proves nothing"
    );
    let work = work_for(tuning(), &mut scene, None);
    assert_eq!(work.movement.len(), 1, "one placed seat, one push");
    let pushed = &work.movement[0];
    assert_eq!(pushed.handle, 7);
    assert_eq!(
        pushed.desired,
        desired_velocity(Intent {
            target: request,
            flying: false,
            always_run: false,
            factors: tuning().factors,
        }),
        "the push carries the scaled request"
    );
    assert_ne!(
        pushed.desired, request,
        "the worker's walk factor is not 1.0, so the feed scaled the request"
    );
    assert!(
        !pushed.jump,
        "the push carries no press: a walk sets no up control, so the animator \
         reported none and the seat's latch stands at false (Q981)"
    );
    assert!(!pushed.flying, "the presence is not flying");
}

/// The same claim on the worker's side, which the test above cannot make: the
/// bundle `work_for` reads is the one the region's `[Jolt]` section carries and
/// not `JoltConfig::default`'s. That test builds its expectation from `tuning()`
/// — the function under test — so a factor swapped or dropped inside
/// [`AvatarTuning`] would pass it green, and so would a `Physics::start` that
/// handed back a default bundle instead of the one it loaded. Five distinct
/// values inside the loader's clamp, read back off a started worker, close both.
/// `ferroan_physics::jolt_config::tests` holds the same five values against
/// `JoltConfig::load` without a worker, and
/// `character_oracle::anchor_drop_factors` pins the defaults against the
/// recorded `fixtures/jolt-record/drop/config.txt`.
#[test]
fn the_worker_answers_the_tuning_the_ini_carried() {
    let config = Config::parse("[Startup]\nphysics = Jolt\n[Jolt]\nAvatarJumpSpeed = 7.5\nAvatarWalkSpeedFactor = 1.25\nAvatarRunSpeedFactor = 2.5\nAvatarFlySpeedFactor = 3.75\nAvatarFlyDownSpeedFactor = 4.25\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n").expect("the region's ini parses");
    let physics = Physics::start(&config, FRAME_TIME).expect("the worker");
    let tuning = physics.avatar_tuning();
    assert_eq!(
        tuning.jump_speed.to_bits(),
        7.5f32.to_bits(),
        "AvatarJumpSpeed"
    );
    assert_eq!(
        tuning.factors.walk.to_bits(),
        1.25f32.to_bits(),
        "AvatarWalkSpeedFactor"
    );
    assert_eq!(
        tuning.factors.run.to_bits(),
        2.5f32.to_bits(),
        "AvatarRunSpeedFactor"
    );
    assert_eq!(
        tuning.factors.fly.to_bits(),
        3.75f32.to_bits(),
        "AvatarFlySpeedFactor"
    );
    assert_eq!(
        tuning.factors.fly_down.to_bits(),
        4.25f32.to_bits(),
        "AvatarFlyDownSpeedFactor"
    );
}

/// The answer: the position through `KeepInRegion`, the velocity into the pose
/// and the body, and the ground contact into the body — all from the one state,
/// which is what makes "on ground" for an animation the same source as the pose.
#[test]
fn the_apply_writes_the_pose_the_velocity_and_the_ground_from_one_state() {
    let agent = Uuid::from_u128(16);
    let mut scene = character_scene(agent, [10.0, 20.0, 30.0]);
    let local_id = place(&mut scene, agent, 7);
    apply(
        &mut scene,
        &CharacterAnswer {
            created: Vec::new(),
            refused: Vec::new(),
            states: vec![state(local_id, [128.0, 64.0, 9.0], [1.0, -2.0, 0.5], false)],
            planes: Vec::new(),
            steps_run: 1,
            step_records: Vec::new(),
        },
        APPLY_NOW_MS,
    );
    let avatar = &scene.presences[&agent];
    assert_eq!(
        avatar.pose.position,
        [128.0, 64.0, 9.0],
        "inside the region, the clamp writes nothing"
    );
    assert_eq!(avatar.pose.velocity, [1.0, -2.0, 0.5]);
    assert!(
        !avatar.body.is_colliding(),
        "the state said unsupported, and the animator reads this field"
    );
    // The supported half, from the same source.
    apply(
        &mut scene,
        &CharacterAnswer {
            created: Vec::new(),
            refused: Vec::new(),
            states: vec![state(local_id, [128.0, 64.0, 9.0], [0.0, 0.0, 0.0], true)],
            planes: Vec::new(),
            steps_run: 1,
            step_records: Vec::new(),
        },
        APPLY_NOW_MS,
    );
    assert!(
        scene.presences[&agent].body.is_colliding(),
        "the state said supported"
    );
    // Outside the region, `KeepInRegion` clamps X and Y to the edge margin and
    // leaves Z, as `JoltScene.cs`'s `KeepInRegion` does.
    apply(
        &mut scene,
        &CharacterAnswer {
            created: Vec::new(),
            refused: Vec::new(),
            states: vec![state(local_id, [400.0, -20.0, 9.0], [0.0; 3], true)],
            planes: Vec::new(),
            steps_run: 1,
            step_records: Vec::new(),
        },
        APPLY_NOW_MS,
    );
    let low = ferroan_physics::EDGE_MARGIN;
    let high = crate::walk::DEFAULT_EXTENT - ferroan_physics::EDGE_MARGIN;
    assert_eq!(
        scene.presences[&agent].pose.position,
        [high, low, 9.0],
        "the clamp wrote both axes and left Z as it arrived"
    );
}

/// The tail of [`apply`]: the delayed stop. Its doc claims the stop runs here "as
/// it runs at the tail of `Body::step_physics`, so the two legs stop an avatar
/// the same way", and nothing drove a character-owned presence past its
/// deadline — [`walk_at`] never sets one — so the `finish_step` call could be
/// deleted from the loop and every test in this module would still pass. This
/// sets the stop the way `motion::tests` sets it, through the inbound flag: one
/// update that flies while `CONTROL_AT_POS` is held, then one that releases it,
/// which leaves the animator flying and `movement_flags` at 0 and lands
/// `delayed_stop_ms` instead of commanding a stop.
///
/// The deadline is driven rather than waited out. [`apply`] takes the frame clock
/// as an argument now, which is what `Body::step_physics` already did and
/// what `motion::tests` drives this same stop with, so the test hands it the frame
/// after the one that armed the deadline instead of sleeping until the wall clock
/// reaches it. The two inbound stamps are the process clock's substitute for the
/// same reason and are behaviourally identical to it: `Body::apply` reads only
/// differences, the first update taking the force branch from `last_update_ms`'s
/// `NEG_INFINITY` whatever it is stamped and the second's gap being 30 ms either
/// way. Nothing here waits, so nothing here can hang a suite or fail on a loaded
/// machine, and the stop is still the one `finish_step` runs.
///
/// The state answered with is moving, which is what makes the assertions below
/// witnesses: the loop writes that velocity into the pose and into the body, so
/// a leg without the stop leaves both non-zero. `target_velocity` is the purest
/// of the three, because no write in the loop touches it and the only thing that
/// can zero it here is the stop itself.
#[test]
fn the_character_leg_runs_the_delayed_stop_the_stand_in_leg_runs() {
    let agent = Uuid::from_u128(24);
    let mut scene = character_scene(agent, [10.0, 20.0, 30.0]);
    let local_id = place(&mut scene, agent, 7);

    // The module's own frame clock, which `walk` stamps, in place of the process
    // clock: `Body::apply` reads only differences from these two, so the deadline
    // the second one arms is the same instant of a frame whether the stamps are
    // 1_000 and 1_030 or the process's own milliseconds.
    let stamped = 1_000;
    inbound(
        &mut scene,
        agent,
        &update_at(stamped, 1, CONTROL_FLY | CONTROL_AT_POS),
    );
    inbound(&mut scene, agent, &update_at(stamped + 30, 2, CONTROL_FLY));
    let deadline = scene.presences[&agent].body.view().delayed_stop_ms;
    assert!(
        deadline > 0,
        "releasing the direction bit while flying did not set a delayed stop: \
         {deadline}"
    );
    let held = scene.presences[&agent].body.view().target_velocity;
    assert_ne!(held, [0.0; 3], "the flyer was already at rest");

    // The frame after the deadline, in the units `finish_step` compares in. The
    // deadline is positive — asserted above — so the cast is exact, and one past
    // it is the first frame the stop runs on: `now_ms as i64 > deadline`.
    let past_deadline = (deadline as u64).saturating_add(1);

    apply(
        &mut scene,
        &CharacterAnswer {
            created: Vec::new(),
            refused: Vec::new(),
            states: vec![state(local_id, [12.0, 20.0, 30.0], [2.0, 0.0, 0.0], true)],
            planes: Vec::new(),
            steps_run: 1,
            step_records: Vec::new(),
        },
        past_deadline,
    );

    let avatar = &scene.presences[&agent];
    assert_eq!(
        avatar.pose.velocity,
        [0.0, 0.0, 0.0],
        "the drained velocity rode past a deadline the stop had already called"
    );
    assert_eq!(
        avatar.body.step_velocity(),
        [0.0; 3],
        "the body kept the drained velocity past its own stop"
    );
    assert_eq!(
        avatar.body.view().target_velocity,
        [0.0; 3],
        "the request the inbound leg left is the one field no write in the loop \
         touches, so only the stop can zero it"
    );
    assert_eq!(
        avatar.body.view().delayed_stop_ms,
        -1,
        "the stop ran once and disarmed itself, as it does at the tail of \
         `Body::step_physics`"
    );
}

/// The exclusivity claim, in all four halves. A presence that holds a seat had
/// its pose written from the worker's drain, and the tick's stand-in leg must not
/// overwrite it; a characters region owns its presence before any seat exists, so
/// the same call moves nothing there either; a stand-in region's presence is the
/// stand-in's, where the same call does move it — so the first two assertions are
/// not passing because the stand-in never runs; and the seat check on its own,
/// which is the one half no characters-region witness can reach.
///
/// Q910 FIX 3 moved the second half here from the third. It used to be a
/// characters region with no seat, which was the window an arrival fell into
/// between its arrival and its first heartbeat: the refused post dropped the
/// unplaced seat, the tick ran, and `walk::integrate` snapped the avatar to
/// `terrain + AVATAR_SIZE_Z`. The witness for "the stand-in runs" has to be a
/// region the stand-in owns, because in a characters region it does not.
#[test]
fn the_stand_in_does_not_write_a_presence_that_holds_a_seat() {
    let agent = Uuid::from_u128(17);
    let mut scene = character_scene(agent, [10.0, 20.0, 30.0]);
    let local_id = place(&mut scene, agent, 7);
    apply(
        &mut scene,
        &CharacterAnswer {
            created: Vec::new(),
            refused: Vec::new(),
            states: vec![state(local_id, [10.0, 20.0, 7.5], [0.0; 3], true)],
            planes: Vec::new(),
            steps_run: 1,
            step_records: Vec::new(),
        },
        APPLY_NOW_MS,
    );
    let written = scene.presences[&agent].pose.position;
    assert_eq!(written, [10.0, 20.0, 7.5], "the character wrote the pose");
    // The tick runs on the same frame the heartbeat answered.
    step_avatars(
        scene.pose_owner,
        &mut scene.presences,
        None,
        &scene.characters,
    );
    assert_eq!(
        scene.presences[&agent].pose.position, written,
        "the stand-in overwrote the character's pose: both writers ran on one \
         presence, which is what this row exists to prevent"
    );
    // A characters region owns its presence from the arrival, seat or no seat.
    let mut seatless = character_scene(agent, [10.0, 20.0, 30.0]);
    assert!(seatless.characters.is_empty());
    assert!(seatless.pose_owner.uses_characters());
    step_avatars(
        seatless.pose_owner,
        &mut seatless.presences,
        None,
        &seatless.characters,
    );
    assert_eq!(
        seatless.presences[&agent].pose.position,
        [10.0, 20.0, 30.0],
        "a seatless presence in a characters region is the character leg's, and \
         the stand-in's ground snap is not its mark"
    );
    // The other half. In a stand-in region the same call snaps Z to the
    // stand-in's ground, `terrain + AVATAR_SIZE_Z` with no map, so the two
    // assertions above are not passing because the stand-in never runs at all.
    let mut alone = bare_scene();
    arrive_in(&mut alone, agent, [10.0, 20.0, 30.0]);
    assert!(alone.characters.is_empty());
    assert!(!alone.pose_owner.uses_characters());
    step_avatars(
        alone.pose_owner,
        &mut alone.presences,
        None,
        &alone.characters,
    );
    assert_eq!(
        alone.presences[&agent].pose.position[2],
        crate::walk::AVATAR_SIZE_Z,
        "in a stand-in region the stand-in writes, and the ground snap is its mark"
    );
    // The seat half on its own, which is the only combination that reaches it.
    // Every other witness in this file that populates the seat map runs on a
    // characters region, where `characters` already skips the presence and the
    // seat check is never consulted -- so without this half, deleting
    // `seats.contains_key` would redden nothing. Production does not build the
    // combination today, because `heartbeat_work` answers default work without
    // reconciling in a stand-in region and so `Scene::characters` stays empty
    // there; the check is kept for a test or a later row that populates the map
    // without the pose owner, which is what this half is. The seat is an
    // unplaced one, which is the state a refused create leaves it in and the
    // state the check has to hold, since the worker has no `CharacterVirtual`
    // to write back either way.
    let mut seated = bare_scene();
    arrive_in(&mut seated, agent, [10.0, 20.0, 30.0]);
    assert!(!seated.pose_owner.uses_characters());
    let work = work_for(tuning(), &mut seated, None);
    assert_eq!(work.create.len(), 1, "one arriving presence, one create");
    assert!(
        seated.characters.contains_key(&agent),
        "the seat is in the map the stand-in is handed"
    );
    assert_eq!(
        seated.presences[&agent].pose.position,
        [10.0, 20.0, 30.0],
        "and the arrival pose is what the tick is handed"
    );
    step_avatars(
        seated.pose_owner,
        &mut seated.presences,
        None,
        &seated.characters,
    );
    assert_eq!(
        seated.presences[&agent].pose.position,
        [10.0, 20.0, 30.0],
        "a presence holding a seat is the character leg's in a stand-in region \
         too, so the ground snap above is not its mark"
    );
}

/// A create the worker refused leaves the seat unplaced, the avatar holds its
/// last pose, and the frame does not ask again — the pin's `CreateAvatar`
/// answers `PhysicsActor.Null` when the backend cannot make one
/// (`JoltScene.cs` 1166-1168) and that avatar does not move either.
///
/// Q153c first-pass review, check 4: the refusal below is the worker's own
/// answer and not a literal this test wrote. Every rule asserted here reads the
/// [`CharacterAnswer`] the reconcile gets back, so a hand-built one proves the
/// rules read a refusal and nothing proves the worker sends one. The other
/// half — that the worker answers a refused create, remove and movement with
/// the op and the id the work carried — is
/// `a_refused_character_work_answers_one_refusal_per_entry_with_its_id` in
/// `ferroan-physics`' thread tests, and this is the join between them.
///
/// The work posted is the reconcile's own with the descriptor's position made
/// non-finite, because that is the create the worker refuses and the scene
/// cannot make one itself: `work_for` builds the position from a presence's,
/// which the inbound path has already checked finite.
#[test]
fn a_refused_create_leaves_the_avatar_on_its_last_pose() {
    let agent = Uuid::from_u128(18);
    let mut scene = character_scene(agent, [10.0, 20.0, 30.0]);

    let config = default_jolt_config().expect("the rig's config");
    let physics = Physics::start(&config, FRAME_TIME).expect("the worker");
    // The worker answers a post only against a scene: with none it answers
    // nothing at all, which would fail the assertion below for the wrong
    // reason.
    physics
        .sync_scene_prims(Vec::new(), Vec::new())
        .expect("the scene");
    let mut work = work_for(tuning(), &mut scene, None);
    assert_eq!(work.create.len(), 1, "one arriving presence, one create");
    let local_id = scene.characters[&agent].local_id;
    assert_eq!(
        work.create[0].desc.user_data, local_id,
        "the descriptor carries the id the refusal has to name"
    );
    work.create[0].desc.position = [f32::NAN, 20.0, 30.0];

    let (_pose, answer) = physics
        .frame_tick_held_characters(f64::from(FRAME_TIME), Vec::new(), work)
        .expect("the post reaches the worker");
    assert!(
        answer.created.is_empty(),
        "a descriptor the scene cannot cook answered a handle: {answer:?}"
    );
    assert_eq!(
        answer.refused,
        vec![CharacterRefusal {
            id: local_id,
            op: CharacterOp::Create,
        }],
        "the worker refused the create and named the local id"
    );

    apply(&mut scene, &answer, APPLY_NOW_MS);
    assert!(
        !scene.characters[&agent].placed(),
        "the refusal leaves the seat unplaced"
    );
    let asked = work_for(tuning(), &mut scene, None);
    assert!(
        asked.create.is_empty(),
        "a presence that already holds a seat is not asked again"
    );
    assert!(asked.movement.is_empty(), "an unplaced seat has no handle");
    step_avatars(
        scene.pose_owner,
        &mut scene.presences,
        None,
        &scene.characters,
    );
    assert_eq!(
        scene.presences[&agent].pose.position,
        [10.0, 20.0, 30.0],
        "the stand-in still skips a refused seat, as the pin's null actor does \
         not move"
    );
}

/// A post that never reached the worker answers nothing, so every seat still
/// unplaced is a create it never saw. Leaving it would freeze the avatar,
/// because the reconcile does not ask again for a presence that holds a seat.
#[test]
fn a_refused_post_asks_again_on_the_next_frame() {
    let agent = Uuid::from_u128(19);
    let mut scene = character_scene(agent, [10.0, 20.0, 30.0]);
    let work = work_for(tuning(), &mut scene, None);
    assert_eq!(work.create.len(), 1);
    assert!(!scene.characters[&agent].placed());
    forget_unplaced(&mut scene);
    assert!(
        scene.characters.is_empty(),
        "the unasked seat is dropped, so the next frame asks again"
    );
    let again = work_for(tuning(), &mut scene, None);
    assert_eq!(again.create.len(), 1, "and it does");
    // A placed seat survives the sweep: it is the worker's, not the frame's.
    let local_id = scene.characters[&agent].local_id;
    answer_created(&mut scene, agent, local_id, 7);
    forget_unplaced(&mut scene);
    assert_eq!(scene.characters.len(), 1, "a placed seat is kept");
}

/// The same rule through the real path rather than the unit's: the line that
/// forgets the unplaced seats lives in `take_physics_heartbeat`'s refusal arm,
/// and a test that calls [`forget_unplaced`] itself cannot see it. The queue is
/// the door — more held rays than the worker takes, so `heartbeat_held` refuses
/// with [`Refusal::Full`] and returns the held work instead of answering it,
/// which is the one failure that answers nothing. The post carries the
/// character work the reconcile made inside it, so the refusal arm is reached
/// through the character door and not the idle one.
#[test]
fn a_refused_post_forgets_the_seats_it_never_placed() {
    let agent = Uuid::from_u128(22);
    let mut scene = bare_scene();
    scene.pose_owner = PoseOwner::Characters;
    arrive_in(&mut scene, agent, [10.0, 20.0, 30.0]);
    assert!(scene.characters.is_empty(), "no seat before the post");

    let config = default_jolt_config().expect("the rig's config");
    let physics = Physics::start(&config, FRAME_TIME).expect("the worker");
    for _ in 0..REQUEST_QUEUE.saturating_add(1) {
        let (sender, _receiver) = tokio::sync::oneshot::channel();
        scene.held_rays.push(sender);
    }

    let refused = take_physics_heartbeat(&physics, &mut scene, None);
    assert!(
        matches!(refused, Err(Refusal::Full)),
        "the post was refused and answered nothing: {refused:?}"
    );
    assert!(
        scene.characters.is_empty(),
        "the seat the refused post asked for is unplaced, so the refusal arm \
         forgets it and the next frame asks again"
    );
    assert_eq!(
        scene.held_rays.len(),
        REQUEST_QUEUE.saturating_add(1),
        "and the held work came back rather than being dropped on the floor"
    );
    let again = work_for(tuning(), &mut scene, None);
    assert_eq!(again.create.len(), 1, "the next frame does ask again");
}

/// The remove's half of the same rule, reached the same way: the remove rides
/// the post, so a post the worker refused carries it nowhere. The seat has to
/// stay for the next frame to ask again, or the worker steps a
/// `CharacterVirtual` for a sitter for the life of the region with no record
/// left on this side to free it with. The queue is the door, as in the test
/// above; the remove alone makes the post non-idle, so it reaches the character
/// door and not the idle one.
#[test]
fn a_refused_post_keeps_the_remove_to_ask_again() {
    let agent = Uuid::from_u128(23);
    let mut scene = character_scene(agent, [10.0, 20.0, 30.0]);
    place(&mut scene, agent, 9);
    use crate::motion::SitSeat;
    scene
        .presences
        .get_mut(&agent)
        .expect("the presence")
        .body
        .set_sit(SitSeat {
            part: Uuid::from_u128(630),
            group_local_id: 118,
            offset: [0.0, 0.0, 0.0],
        });

    let asked = work_for(tuning(), &mut scene, None);
    assert_eq!(
        asked.remove,
        vec![9],
        "the sit asks for the character's handle"
    );
    assert!(
        scene.characters.contains_key(&agent),
        "and keeps the seat until the post carrying the remove is answered"
    );

    let config = default_jolt_config().expect("the rig's config");
    let physics = Physics::start(&config, FRAME_TIME).expect("the worker");
    for _ in 0..REQUEST_QUEUE.saturating_add(1) {
        let (sender, _receiver) = tokio::sync::oneshot::channel();
        scene.held_rays.push(sender);
    }
    let refused = take_physics_heartbeat(&physics, &mut scene, None);
    assert!(
        matches!(refused, Err(Refusal::Full)),
        "the post was refused and answered nothing: {refused:?}"
    );
    assert!(
        scene.characters.contains_key(&agent),
        "the refused post carried the remove nowhere, so the seat stays and \
         the worker's character is not orphaned"
    );
    let again = work_for(tuning(), &mut scene, None);
    assert_eq!(again.remove, vec![9], "the next frame asks again");
    assert!(
        again.movement.is_empty(),
        "and still does not push the handle it is freeing"
    );
    acknowledge(&mut scene);
    assert!(
        scene.characters.is_empty(),
        "an answered post is what lets the seat go"
    );
}

/// The extent one source feeds: `KeepInRegion`'s clamp, the stand-in's border
/// fail and the arrival's terrain read all read it.
#[test]
fn region_extent_follows_the_map() {
    let map = flat_map(4, 3.0);
    assert_eq!(region_extent(Some(&map)), (4.0, 4.0));
    assert_eq!(
        region_extent(None),
        (crate::walk::DEFAULT_EXTENT, crate::walk::DEFAULT_EXTENT),
        "a region with no terrain keeps the stand-in's default extent"
    );
}
/// The brief's evidence line, end to end: a frame whose avatar walks on Jolt
/// terrain and onto a prim, on a real Jolt worker, through the frame's own
/// post, the frame's own drain and the frame's own `tick`.
///
/// The rig is the order `run`'s loop runs every frame
/// (`crates/ferroan-scene/src/frame/run.rs` 602-641: `drain_inbound`,
/// `hand_to_physics`, `take_physics_heartbeat` under `scene.physics_enabled`,
/// then `tick`), with the last three driven by hand. The frame *thread* is not
/// driven because its own loop needs an attached viewer and a bot's pose is not
/// this row's subject, and the pose owner is set rather than resolved because
/// [`crate::frame::physics_selection::select`] is the unit's claim
/// (`the_owner_is_the_regions_ini_and_only_the_regions_ini`); everything the row
/// adds to the frame — the work list, the one post, the drain, the pose write
/// and the stand-in's skip — runs here for real.
///
/// The compare is the recorded C# character and not a round trip.
/// `fixtures/jolt-record/avatar-walk.txt` and `avatar-platform.txt` are the
/// pin's own harness scenarios, replayed sample for sample against the same
/// Jolt library at `crates/ferroan-physics/src/native.rs` 33915 and 37980, and
/// the seat heights asserted below are the expression
/// `avatar_platform_matches_the_recording` asserts at 38012-38016: the
/// support's top plus `stand_half_for(DEFAULT_AVATAR_SIZE)`. The live
/// two-session compare is Q153d.
///
/// The platform is the worker's own wood box (`Physics::add_scene_box`) and not
/// a rezzed group. A group's world extents come out of `aurora-prim`'s cook,
/// which is another row's subject and would put this test's numbers at the
/// mercy of a mesher; the box door is the one the native channel's own drop
/// test uses (`native.rs` 17418). What the frame contributes is unchanged.
#[test]
fn a_frame_walks_its_avatar_on_jolt_terrain_and_onto_a_prim() {
    use std::sync::atomic::Ordering;

    const TERRAIN: f32 = 25.0;
    /// The platform's half extents and centre. Its top is 0.3 m above the
    /// terrain, inside the character's 0.45 m step
    /// (`crates/ferroan-physics/src/native/avatar.rs` 123), and it is wide
    /// enough in X that an avatar that steps up stays on it for the rest of
    /// the run.
    const PLATFORM: ([f32; 3], [f32; 3]) = ([12.0, 12.0, 0.15], [128.0, 128.0, 25.15]);
    const FRAMES: u32 = 200;

    let config = Config::parse("[Startup]\nphysics = Jolt\n[Jolt]\nPhysicsStepRate = 0\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n").unwrap();
    let physics = Physics::start(&config, FRAME_TIME).unwrap();
    let cells = REGION_SIZE[0] as usize * REGION_SIZE[1] as usize;
    physics.set_scene_terrain(&vec![TERRAIN; cells]).unwrap();
    physics
        .add_scene_box(PLATFORM.0, PLATFORM.1, false, 1.0)
        .unwrap();

    let mut scene = object_scene(
        Vec::new(),
        crate::culling::CullSettings {
            enabled: false,
            interval_ms: 5000.0,
            distance: 32.0,
            region_x: 256,
            region_y: 256,
            viewer_cache: true,
        },
    );
    scene.pose_owner = PoseOwner::Characters;
    let mut map = Some(flat_map(256, TERRAIN));
    let agent = Uuid::from_u128(0x153c_0001);
    arrive_in(&mut scene, agent, [104.0, 128.0, 28.0]);

    sync_prim_bodies(&physics, &mut scene, true);
    hand_to_physics(&physics, &mut scene);

    let stand_half = stand_half_for(DEFAULT_AVATAR_SIZE);
    let terrain_seat = TERRAIN + stand_half;
    let platform_seat = PLATFORM.1[2] + PLATFORM.0[2] + stand_half;

    let mut trajectory = Vec::with_capacity(FRAMES as usize);
    for frame in 0..FRAMES {
        walk_at(&mut scene, agent, 1_000 + u64::from(frame) * 91, frame + 1);
        let pose = take_physics_heartbeat(&physics, &mut scene, map.as_ref())
            .expect("the frame's post reaches the worker");
        scene
            .time_dilation
            .store(pose.time_dilation_bits, Ordering::Release);
        tick(&mut scene, map.as_mut(), 1);
        trajectory.push(scene.presences[&agent].pose.position);
    }

    // The seat formed through the real post: no test in this module answers a
    // create by hand, so a placed seat here is the worker's own handle.
    assert!(
        scene.characters[&agent].placed(),
        "no character was placed: {trajectory:?}"
    );
    let first = trajectory[0];
    let last = *trajectory.last().expect("one frame ran");
    assert!(
        last[0] - first[0] > 1.0,
        "the avatar did not walk: {first:?} to {last:?}"
    );
    assert!(
        (last[2] - platform_seat).abs() < 0.05,
        "the avatar did not end on the prim: platform seat {platform_seat}, \
         terrain seat {terrain_seat}, stand half {stand_half}, first {first:?}, \
         last {last:?}, trajectory {trajectory:?}"
    );
    // It walked on the terrain first, at the terrain's own seat, and the
    // terrain's seat is not the one it ends on: the support really changed.
    assert!(
        trajectory
            .iter()
            .any(|position| (position[2] - terrain_seat).abs() < 0.05),
        "the avatar never stood on the terrain: {trajectory:?}"
    );
    assert!(
        terrain_seat < platform_seat - 0.2,
        "the two seats are too close to tell apart: {terrain_seat} and {platform_seat}"
    );

    // The stand-in never rewrites it. `step_avatars` is the tick's own leg and
    // it skips every presence that holds a seat, so running it again over the
    // finished scene moves nothing.
    let before = scene.presences[&agent].pose.position;
    step_avatars(
        scene.pose_owner,
        &mut scene.presences,
        map.as_ref(),
        &scene.characters,
    );
    assert_eq!(
        scene.presences[&agent].pose.position, before,
        "the stand-in wrote over the character"
    );

    // The removal's half of the same real path, and the reason the reconcile
    // keeps the seat: the remove rides the post, so the frame may only let the
    // seat go on the answer. A reconcile that dropped it before posting would
    // leave the worker stepping a character for a sitter for the life of the
    // region with no record left on this side to free it with.
    use crate::motion::SitSeat;
    scene
        .presences
        .get_mut(&agent)
        .expect("the presence")
        .body
        .set_sit(SitSeat {
            part: Uuid::from_u128(0x153c_0002),
            group_local_id: 120,
            offset: [0.0, 0.0, 0.0],
        });
    let held = scene.characters[&agent].handle;
    take_physics_heartbeat(&physics, &mut scene, map.as_ref())
        .expect("the remove post reaches the worker");
    assert!(
        scene.characters.is_empty(),
        "the answered post is the frame's acknowledgment, so the seat for \
         handle {held} goes"
    );
    let again = work_for(tuning(), &mut scene, map.as_ref());
    assert!(
        again.remove.is_empty() && again.create.is_empty(),
        "and the next frame asks for nothing: {:?} and {:?}",
        again.remove,
        again.create
    );
}

/// The plane's own numbers, read off a rig's constants and not off a run: the
/// pin builds `Vector4(negated contact normal, contact point · negated normal)`
/// (`ScenePresence.cs` 5708-5733 at Pin9 `41f18f983bb2bfc82e033fed410d361ba57d5aa4`,
/// 5718-5743 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a` — the range the
/// recording's own header names at line 19), so on a level support the plane's Z
/// is 1 and its W is the contact point's Z, which for a character resting on a
/// surface is that surface's own height.
///
/// The captured file is the expectation every plane assertion here is checked
/// against, and its fifteen `plane` rows split three ways. Four are the unit W,
/// the four nothing qualified for — `avatar-pair`'s second recipient,
/// `avatar-no-feet` on both its frames and `avatar-sleeps` on the frame whose set
/// is empty. Nine are that shape: `avatar-pair`'s contact point Z 3.0 answers
/// W 3.0 and `avatar-repeat-window`'s 1.0 answers 1.0 among them. Two are
/// neither, `avatar-feet-threshold` at a normal Z of 0.51 and `avatar-two-points`
/// at 0.9, the strict-threshold probe and the lowest-of-two probe. None of the
/// fifteen carries a normal with a non-zero X or Y, so no recorded case is tilted
/// and the slope below is witnessed by the worker alone. `cargo xtask
/// jolt file` writes it from compiled pinned C# and `collision.rs`'s replay test
/// compares Rust's `ActorSets::dispatch` against every row of it, so a rig that
/// drives the same dispatch lands on the recording's numbers and not merely on
/// numbers that could be made to agree.
///
/// How far the contact point can sit from the surface it rests on is the one
/// number these tests allow themselves, and it is the tolerance the terse
/// threshold already uses for a position: the pin's `POSITION_SMALLTOLERANCE` is
/// 0.05 m (`ScenePresence.cs` 4117-4119 at Pin10) and `crate::terse` carries it
/// under the Rust name. The solver leaves a character a few microns inside the
/// surface it rests on, so a 25.0 terrain answered 25.000017 and a platform whose
/// top is 25.3 answered 25.3.
const PLANE_W_TOLERANCE: f32 = 0.05;

/// The settings every rig in this module that needs a worker hands
/// [`object_scene`], spelled out once so the plane tests read as the plane tests
/// and not as eleven lines of culling.
fn plane_cull() -> crate::culling::CullSettings {
    crate::culling::CullSettings {
        enabled: false,
        interval_ms: 5000.0,
        distance: 32.0,
        region_x: 256,
        region_y: 256,
        viewer_cache: true,
    }
}

/// A flat region on a real Jolt worker, with the characters leg owning it and one
/// presence arrived 3 m above the terrain so the first frames are a fall.
fn plane_rig(agent: u128, terrain: f32) -> (Physics, Scene, Uuid, Heightmap) {
    plane_rig_over(
        agent,
        vec![terrain; (REGION_SIZE[0] * REGION_SIZE[1]) as usize],
        terrain,
    )
}

/// The same region on a terrain that rises [`SLOPE`] metres per metre in X, so
/// the support under the avatar is a slope and not a level plane. `BASE` is the
/// height of the X 0 column and is chosen by the caller so the cell under the
/// arrival is the height it wants.
///
/// Both sides get the same cells: the worker's heightfield and the scene's map
/// have to agree or the stand-in's ground answer and the character's seat read
/// two different terrains, which is the disagreement [`arrival_centre`] records
/// the pin does not have.
fn slope_rig(agent: u128, base: f32, slope: f32, seat_x: f32) -> (Physics, Scene, Uuid, Heightmap) {
    let cells = slope_cells(base, slope);
    let seat = base + seat_x * slope;
    plane_rig_over(agent, cells, seat)
}

/// One cell per metre, `y * REGION_SIZE[0] + x`, the ordering
/// [`Heightmap::cell_height`] and the worker's `pad_heightfield` both read.
fn slope_cells(base: f32, slope: f32) -> Vec<f32> {
    (0..REGION_SIZE[1])
        .flat_map(|_y| (0..REGION_SIZE[0]).map(move |x| base + x as f32 * slope))
        .collect()
}

/// The body both rigs above share: a worker over `cells`, the scene's map over
/// the same cells, and one presence arrived 3 m above the cell under its seat.
fn plane_rig_over(agent: u128, cells: Vec<f32>, seat: f32) -> (Physics, Scene, Uuid, Heightmap) {
    let config =
        Config::parse("[Startup]\nphysics = Jolt\n[Jolt]\nPhysicsStepRate = 0\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n").expect("ini");
    let physics = Physics::start(&config, FRAME_TIME).expect("the worker");
    physics.set_scene_terrain(&cells).expect("the terrain");
    let mut scene = object_scene(Vec::new(), plane_cull());
    scene.pose_owner = PoseOwner::Characters;
    let map = Heightmap::from_cells(REGION_SIZE[0] as i32, REGION_SIZE[1] as i32, cells);
    let agent = Uuid::from_u128(agent);
    arrive_in(&mut scene, agent, [104.0, 128.0, seat + 3.0]);
    scene.character_extent = region_extent(Some(&map));
    sync_prim_bodies(&physics, &mut scene, true);
    hand_to_physics(&physics, &mut scene);
    (physics, scene, agent, map)
}

/// One frame of the production loop over [`plane_rig`], and the plane and the
/// animator's ground flag the presence carries after it.
fn plane_frame(
    physics: &Physics,
    scene: &mut Scene,
    map: &mut Heightmap,
    agent: Uuid,
    frame: u32,
) -> ([f32; 4], bool) {
    use std::sync::atomic::Ordering;

    walk_at(scene, agent, 1_000 + u64::from(frame) * 91, frame + 1);
    let pose = take_physics_heartbeat(physics, scene, Some(map))
        .expect("the frame's post reaches the worker");
    scene
        .time_dilation
        .store(pose.time_dilation_bits, Ordering::Release);
    tick(scene, Some(map), 1);
    let avatar = scene.presences.get(&agent).expect("the presence");
    (avatar.collision_plane, avatar.body.is_colliding())
}

/// Q153e's own evidence on a real Jolt worker: the plane the dispatch chose for
/// the contact this avatar lands on is on the presence, the terse block built
/// from that presence carries it, and the flag the animator reads flips on the
/// same frame.
///
/// This is the terrain case and the landing case of the brief's list, and it is
/// the whole production caller and not a piece of it: `take_physics_heartbeat`
/// posts the work, the worker's `ReportStep` drains the characters and runs
/// `DispatchContacts` over the reports the step pushed, and `character::apply`
/// writes what came back. Nothing here answers an answer by hand.
///
/// The expectations are the pin's and the recording's. An avatar in the air
/// carries [`UNIT_W`], because nothing qualified and the pin's last branch says
/// so (`ScenePresence.cs` 5741-5742 at Pin10, 5731-5732 at Pin9); once it rests
/// on the terrain the plane is the negated contact normal of the lowest feet
/// contact with its W the contact point's Z, so on flat terrain it is
/// `[0, 0, 1, terrain]` to within the penetration the solver leaves. The feet
/// flag is `SceneCharacterState::supported`, which is `CharacterVirtual.IsSupported`
/// and not a contact report at all (`JoltCharacter.cs` 198-200, the same at both
/// pins), so the two halves of the brief arrive from two different drains of the
/// same step and the claim here is only that they flip together.
///
/// The last third is the jump's observable. Ferroan presses no jump yet —
/// `a_frame_walks_its_avatar_state_for_state_against_the_recording` asserts the
/// recording's `intent_jump` is 0 and that nothing on this side latches one — so
/// what a jump does to the plane is reached here the one way this row can: lift
/// the avatar off the ground with the production position set and watch the
/// contact end. The pin's own `End` report and its empty set are the same fact
/// (`JoltPhysicsBackend.cs` 3119-3120 at Pin10, 3152-3153 at Pin9;
/// `ScenePresence.cs` 5718-5719 at Pin10, 5708-5709 at Pin9).
#[test]
fn the_plane_of_the_contact_it_lands_on_reaches_the_terse_update() {
    const TERRAIN: f32 = 25.0;
    const FRAMES: u32 = 20;

    let (physics, mut scene, agent, mut map) = plane_rig(0x153e_0001, TERRAIN);
    let mut run = Vec::with_capacity(FRAMES as usize);
    for frame in 0..FRAMES {
        run.push(plane_frame(&physics, &mut scene, &mut map, agent, frame));
    }
    let planes: Vec<[f32; 4]> = run.iter().map(|(plane, _)| *plane).collect();
    let colliding: Vec<bool> = run.iter().map(|(_, flag)| *flag).collect();

    // Airborne first. The avatar starts 3 m above the terrain, so the first
    // frames have no contact to qualify and the plane is the constant.
    assert_eq!(
        planes[0],
        crate::terse::UNIT_W,
        "the avatar starts in the air, so nothing has told it a plane yet: {planes:?}"
    );
    let landed = planes
        .iter()
        .position(|plane| *plane != crate::terse::UNIT_W)
        .expect("the avatar never got a plane off the terrain: {planes:?}");
    assert!(
        colliding[landed],
        "the plane arrived on frame {landed} and the animator's ground flag on a \
         different one: {colliding:?}"
    );
    let last = planes[FRAMES as usize - 1];
    let (normal_z, plane_w) = (last[2], last[3]);
    assert!(
        normal_z > ferroan_physics::AVATAR_FEET_NORMAL_Z,
        "the answered plane's normal Z is {normal_z:?}, which is not above the \
         pin's feet threshold: {planes:?}"
    );
    assert!(
        (plane_w - TERRAIN).abs() < PLANE_W_TOLERANCE,
        "the plane's W is {plane_w:?} and the terrain it rests on is {TERRAIN}: \
         {planes:?}"
    );

    // The terse block reads the presence's own plane, which is the deliverable:
    // the viewer's `CreateAvatartImprovedTerseBlock` puts `CollisionPlane` in the
    // block (`LLClientView.cs` 7300-7304) and this is the value it would carry.
    let avatar = scene.presences.get(&agent).expect("the presence");
    let local_id = scene.characters[&agent].local_id;
    let terse = crate::frame::terse_of(local_id, avatar);
    assert_eq!(
        terse.collision_plane, last,
        "the terse block did not carry the plane the presence holds"
    );
    assert_ne!(
        terse.collision_plane,
        crate::terse::UNIT_W,
        "and it carried the constant instead"
    );

    // Now the jump's observable: the production position set lifts the avatar
    // clear of the terrain, the contact ends, and the plane goes back to the
    // constant while the seat is still this avatar's.
    let stand_half = stand_half_for(DEFAULT_AVATAR_SIZE);
    let lifted = [
        avatar.pose.position[0],
        avatar.pose.position[1],
        TERRAIN + stand_half + 3.0,
    ];
    scene.teleport_bot(agent, lifted);
    let airborne = (0..6u32)
        .map(|frame| plane_frame(&physics, &mut scene, &mut map, agent, FRAMES + frame))
        .collect::<Vec<_>>();
    assert!(
        scene.characters.contains_key(&agent),
        "a same-region lift is not a leave, so the seat stays and the next frames \
         still answer for this avatar"
    );
    assert!(
        airborne
            .iter()
            .any(|(plane, _)| *plane == crate::terse::UNIT_W),
        "the avatar was lifted 3 m clear of the terrain and still carries a \
         plane: {airborne:?}"
    );
}

/// The prim case of the brief's list and its edge of a step, on the same worker
/// and the same post: the support changes under the avatar and the plane follows
/// it, which is the claim the constant-plane stand-in could never make, and then
/// the avatar walks off the far edge and the plane follows it back down.
///
/// The platform is the worker's own box door and not a rezzed group, for the
/// reason the rig above gives, and its top is 0.3 m above the terrain — inside
/// the character's 0.45 m step, so the avatar walks up rather than bouncing off
/// the riser. The recorded comparison is the same fixture the native channel's
/// own platform test reads: `fixtures/jolt-record/avatar-platform.txt`.
#[test]
fn the_plane_follows_the_avatar_onto_a_prim() {
    const TERRAIN: f32 = 25.0;
    /// Half extents and centre. Its top is 25.3, its near edge is 4 m past the
    /// arrival so the avatar lands on the terrain first, and it is wide enough in
    /// X that an avatar which steps up stays on it for the rest of the run.
    const PLATFORM: ([f32; 3], [f32; 3]) = ([16.0, 12.0, 0.15], [124.0, 128.0, 25.15]);
    const FRAMES: u32 = 150;
    /// How far the walk runs in all. The platform's far edge is at X 140 and the
    /// avatar covers about 0.175 m a frame, so this is the budget that gets it off
    /// the step and onto the terrain past it.
    const TAIL_FRAMES: u32 = 320;

    let (physics, mut scene, agent, mut map) = plane_rig(0x153e_0002, TERRAIN);
    physics
        .add_scene_box(PLATFORM.0, PLATFORM.1, false, 1.0)
        .expect("the platform");
    let platform_top = PLATFORM.1[2] + PLATFORM.0[2];

    let mut planes = Vec::with_capacity(FRAMES as usize);
    for frame in 0..FRAMES {
        planes.push(plane_frame(&physics, &mut scene, &mut map, agent, frame).0);
    }

    let terrain_seat = planes
        .iter()
        .position(|plane| {
            *plane != crate::terse::UNIT_W && (plane[3] - TERRAIN).abs() < PLANE_W_TOLERANCE
        })
        .unwrap_or_else(|| panic!("the avatar never stood on the terrain: {planes:?}"));
    let platform_seat = planes
        .iter()
        .position(|plane| {
            *plane != crate::terse::UNIT_W && (plane[3] - platform_top).abs() < PLANE_W_TOLERANCE
        })
        .unwrap_or_else(|| panic!("the avatar never stood on the prim: {planes:?}"));
    assert!(
        platform_seat > terrain_seat,
        "the prim's plane came before the terrain's: {planes:?}"
    );
    let last = *planes.last().expect("one frame ran");
    assert!(
        (last[3] - platform_top).abs() < PLANE_W_TOLERANCE,
        "the avatar ended on neither support: last {last:?}, platform top \
         {platform_top}, terrain {TERRAIN}, {planes:?}"
    );
    assert!(
        last[2] > ferroan_physics::AVATAR_FEET_NORMAL_Z,
        "the plane the prim answered is not above the feet threshold: {last:?}"
    );

    // The edge of a step, which is the last geometry of the brief's list this
    // worker can be asked for. The avatar keeps walking and leaves the platform's
    // far edge, so the support under it is the terrain again and the plane follows
    // it off the step. The platform's top is 0.3 m above the terrain and the
    // tolerance the plane's W is read at is 0.05, so the two seats cannot be
    // confused for one another.
    let mut tail = Vec::new();
    for frame in FRAMES..TAIL_FRAMES {
        tail.push(plane_frame(&physics, &mut scene, &mut map, agent, frame).0);
    }
    let off = tail
        .iter()
        .position(|plane| {
            *plane != crate::terse::UNIT_W && (plane[3] - TERRAIN).abs() < PLANE_W_TOLERANCE
        })
        .unwrap_or_else(|| panic!("the avatar never left the step: {tail:?}"));
    assert!(
        tail[off] != last,
        "the avatar walked off the platform and the plane never changed: {tail:?}"
    );
}

/// The slope case of the brief's list, on a real worker and on the same post, and
/// the one geometry the level rigs above cannot witness.
///
/// A level support answers `[0, 0, 1, height]`: the negated contact normal is
/// straight up and the contact point's Z is the surface's own height, so the
/// plane's W reads as the ground under the avatar. That is a coincidence of a
/// level surface and not the pin's rule. The pin builds
/// `Vector4(negated contact normal, contact point · negated normal)`
/// (`ScenePresence.cs` 5718-5743 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`,
/// 5708-5733 at Pin9 `41f18f983bb2bfc82e033fed410d361ba57d5aa4`), and on a
/// surface that tilts the two halves part company: the normal is no longer
/// `[0, 0, 1]`, so the terse block's compared components X and Y are no longer
/// zero, and the W is a projection of the contact point and not that point's
/// height.
///
/// The recording cannot show that difference, and `collision::dot`'s doc says so.
/// Measured over all 15 `plane` rows of `fixtures/jolt-file/collision/replay.txt`:
/// four are the unit W, nine carry a normal of Z exactly 1, and the last two are
/// the strict-threshold and lowest-of-two probes at Z 0.51 (`avatar-feet-threshold`,
/// W 4.08 from a contact point Z 8.0) and 0.9 (`avatar-two-points`, W 2.7 from a
/// contact point Z 3.0). **Not one of the fifteen has a non-zero X or Y**, so no
/// recorded C# plane can tell a projection from a height. This test is the
/// repository's first measurement of it, and the expectation it pins is the pin's
/// rule over the rig's own heightmap and not a number read off a run.
///
/// The rig rises 0.125 m per metre in X, which is 7.1 degrees and well inside the
/// character's walkable slope, so the avatar walks up it rather than sliding off.
/// The arrival is at X 104, where the cell is 25.0, so the fall that lands it is
/// the same 3 m the flat rigs use.
#[test]
fn the_plane_of_a_slope_is_tilted_and_its_w_is_the_projection() {
    /// The height of the X 0 column. Chosen so the cell under the arrival at
    /// X 104 is 25.0, the same terrain height the flat rigs use.
    const BASE: f32 = 12.0;
    /// Metres of rise per metre of X.
    const SLOPE: f32 = 0.125;
    const ARRIVAL_X: f32 = 104.0;
    const FRAMES: u32 = 40;

    let (physics, mut scene, agent, mut map) = slope_rig(0x153e_0004, BASE, SLOPE, ARRIVAL_X);
    let mut run = Vec::with_capacity(FRAMES as usize);
    for frame in 0..FRAMES {
        run.push(plane_frame(&physics, &mut scene, &mut map, agent, frame));
    }

    // The fall first: the avatar starts 3 m above the slope, so the opening
    // frames have no contact to qualify and carry the constant.
    assert_eq!(
        run[0].0,
        crate::terse::UNIT_W,
        "the avatar starts in the air: {run:?}"
    );
    let landed = run
        .iter()
        .position(|(plane, _)| *plane != crate::terse::UNIT_W)
        .unwrap_or_else(|| panic!("the avatar never got a plane off the slope: {run:?}"));
    assert!(
        run[landed].1,
        "the plane arrived on frame {landed} and the animator's ground flag on a \
         different one: {run:?}"
    );

    let last = run[FRAMES as usize - 1].0;
    let (x, y, z, w) = (last[0], last[1], last[2], last[3]);

    // The pin's rule negates the contact normal, and a contact normal is unit,
    // so the plane's normal is unit too. That is the one thing about it the level
    // rigs cannot be wrong about and this can.
    let length = (x * x + y * y + z * z).sqrt();
    assert!(
        (length - 1.0).abs() < 1e-3,
        "the plane's normal is not unit: {last:?}, length {length}"
    );

    // It qualifies as feet, which is the pin's strict test on the report's own Z
    // (`collision.rs`'s `into_b.feet`, `JoltScene.cs` 3511 at Pin10, 3353 at
    // Pin9): a 7.1 degree slope is still a floor and not a wall.
    assert!(
        z > ferroan_physics::AVATAR_FEET_NORMAL_Z,
        "the slope's normal Z is {z:?}, which is not above the pin's feet \
         threshold: {last:?}"
    );

    // It is tilted, and tilted downhill. The terrain rises in X, so the surface
    // pushes back toward -X and the negated normal carries that; Y carries none of
    // it, because the slope is in X alone.
    assert!(
        x < -0.05,
        "the slope's plane does not tilt downhill in X: {last:?}"
    );
    assert!(
        z < 1.0 - 0.005,
        "the slope answered a level plane, so the normal was never read off the \
         contact: {last:?}"
    );
    assert!(
        y.abs() < 0.01,
        "a slope that rises in X answered a tilt in Y: {last:?}"
    );

    // And the tilt is the rig's own, read through the pin's rule rather than read
    // off the run: a surface rising `SLOPE` metres per metre in X has a unit normal
    // of `(-SLOPE, 0, 1) / sqrt(1 + SLOPE^2)`, so the negated normal the plane
    // carries satisfies `-x / z == SLOPE`. This is a tolerance and not an equality
    // because Jolt answers the contact normal of the heightfield triangle the point
    // landed on and not of the ideal plane; 2e-3 covers both triangles this run
    // produced, which sit on either side of the ideal.
    let tilt = -x / z;
    assert!(
        (tilt - SLOPE).abs() < 2e-3,
        "the plane's tilt is {tilt:?} and the rig rises {SLOPE} metres per metre: \
         {last:?}"
    );

    // And the W is the projection and not the height. The projection does not move
    // with the contact point: the avatar's X cancels out of it, so the W reads as a
    // height near the foot of the slope and not as the height under the avatar, and
    // the gap between the two grows by `SLOPE` for every metre the avatar walks up.
    // That is the whole difference this test exists to measure: read the W as a
    // ground height and a viewer standing on this slope is told the ground is below
    // its feet by however far up the slope it stands. The assertion below is the
    // floor the rig guarantees and not a figure this run answers.
    let pose = scene.presences.get(&agent).expect("the presence").pose;
    let cell = map.cell_height(pose.position[0] as i32, pose.position[1] as i32);
    assert!(
        (w - cell).abs() > 1.0,
        "the plane's W {w:?} reads as the ground height {cell:?} under the avatar \
         at {:?}, so this slope answered a level plane's arithmetic: {last:?}",
        pose.position
    );
    assert!(
        w < cell,
        "the projection sat above the surface it was projected from: W {w:?}, cell \
         {cell:?}"
    );

    // The deliverable: the terse block built from this presence carries the tilted
    // plane, and not the constant and not a level one.
    let avatar = scene.presences.get(&agent).expect("the presence");
    let local_id = scene.characters[&agent].local_id;
    let terse = crate::frame::terse_of(local_id, avatar);
    assert_eq!(
        terse.collision_plane, last,
        "the terse block did not carry the plane the presence holds"
    );
    assert_ne!(
        terse.collision_plane,
        crate::terse::UNIT_W,
        "and it carried the constant instead"
    );
}

/// The full block's head, on a plane a real worker answered.
/// `CreateAvatarUpdateBlock` writes `data.CollisionPlane` into the first sixteen
/// bytes of the 76-byte block (`LLClientView.cs` 7429 at Pin10) with no zero
/// substitution, and the terse builder tests for zero and puts `Vector4.UnitW` in
/// its place instead (7300-7304). [`Scene::full_of`] is the scene half of that
/// block, and the plane tests above read [`crate::frame::terse_of`], the other
/// builder; this reads this one on the same frame and the same answered plane, so
/// a builder that wrote the constant or a zero of its own reddens here and not
/// only in the terse half.
///
/// The bytes belong to the client, which writes `LiveAvatar.collision_plane` at
/// `blob[0..16]` (`AvatarWire::live_update`, pinned by
/// `a_live_update_writes_the_presence_values`), and the region copies the field
/// across in `SceneFeed::take_avatar_packets`. What only this test can witness is
/// the half the presence owns: that the plane the dispatch answered is the one the
/// block leads with.
///
/// The seated read is not a second plane to answer. The pin's
/// `PhysicsCollisionUpdate` returns early for a child agent, and a sit that removes
/// the seat puts the plane back, so a seated presence carries the constant — which
/// `the_seat_going_puts_the_plane_back` and the sit tests witness — and the
/// standing read below is the only branch a character answers.
#[test]
fn the_full_block_leads_with_the_plane_the_worker_answered() {
    const TERRAIN: f32 = 25.0;
    const FRAMES: u32 = 20;

    let (physics, mut scene, agent, mut map) = plane_rig(0x153e_0005, TERRAIN);
    let _viewer = super::open_stored_viewer(&mut scene, agent);

    let mut last = crate::terse::UNIT_W;
    for frame in 0..FRAMES {
        last = plane_frame(&physics, &mut scene, &mut map, agent, frame).0;
    }
    assert_ne!(
        last,
        crate::terse::UNIT_W,
        "the avatar never landed on the terrain, so there is no plane for the \
         block to lead with"
    );

    let full = scene.full_of(agent).expect("the viewer is attached");
    assert_eq!(
        full.collision_plane, last,
        "the full block did not lead with the plane the presence holds: {:?}",
        full.collision_plane
    );
    assert_ne!(
        full.collision_plane,
        crate::terse::UNIT_W,
        "and it led with the constant instead"
    );
    // The standing read, which is the branch above: the world position and no
    // parent. Read here so a builder that took the seated read's offset for a
    // standing avatar cannot pass on the plane alone.
    assert_eq!(full.position, scene.presences[&agent].pose.position);
    assert_eq!(full.parent, 0);
}

/// With the switch off nothing changes: the stand-in owns the pose, posts through
/// the door it uses today, is answered no plane, and keeps the constant
/// `ScenePresence.cs` 311 gives it.
///
/// This is the brief's "a test says so" and it says it on a real worker rather
/// than on a stub: the region is a walker the stand-in owns, the post runs for
/// real, and the plane is still [`UNIT_W`] at the end of it. The reconcile does
/// not run for this region, so there is no character, no contact report and no
/// dispatch — which is the same thing as saying the plane the worker would have
/// answered never reaches a presence that has no seat.
#[test]
fn the_stand_in_keeps_its_constant_plane_with_the_switch_off() {
    let (physics, mut scene, agent, mut map) = plane_rig(0x153e_0003, 25.0);
    scene.pose_owner = PoseOwner::StandIn;
    let _viewer = super::open_stored_viewer(&mut scene, agent);
    assert!(
        scene.presences[&agent].body.steps(),
        "the presence is a walker the stand-in owns, so the switch is the only \
         thing keeping the character leg out"
    );

    for frame in 0..20u32 {
        plane_frame(&physics, &mut scene, &mut map, agent, frame);
    }

    assert!(
        scene.characters.is_empty(),
        "the stand-in region created no character, so there was nothing to \
         dispatch: {:?}",
        scene.characters
    );
    let avatar = scene.presences.get(&agent).expect("the presence");
    assert_eq!(
        avatar.collision_plane,
        crate::terse::UNIT_W,
        "the stand-in wrote a plane of its own"
    );
    // The id is not the point here: a stand-in region has no character and so no
    // local id of its own, and `terse_of` copies the one it is handed straight
    // into the block.
    let terse = crate::frame::terse_of(1, avatar);
    assert_eq!(
        terse.collision_plane,
        crate::terse::UNIT_W,
        "and the terse block carried it"
    );
    // And the other builder. `CreateAvatarUpdateBlock` writes the plane at the
    // head of the 76-byte block and substitutes nothing (`LLClientView.cs` 7429),
    // so the stand-in's full block leads with the same constant and not with the
    // zeros of a plane nobody wrote.
    let full = scene.full_of(agent).expect("the viewer is attached");
    assert_eq!(
        full.collision_plane,
        crate::terse::UNIT_W,
        "and the full block carried it"
    );
}

/// A plane the worker answered that is not finite is refused, exactly as a state
/// that is not finite is: a NaN in the plane would reach the terse threshold,
/// which compares three of its four components, and then the wire.
#[test]
fn an_answered_plane_that_is_not_finite_is_refused() {
    let agent = Uuid::from_u128(31);
    let mut scene = character_scene(agent, [10.0, 20.0, 30.0]);
    let local_id = place(&mut scene, agent, 7);
    for bad in [
        [f32::NAN, 0.0, 0.0, 1.0],
        [0.0, 0.0, f32::INFINITY, 1.0],
        [0.0, 0.0, 1.0, f32::NAN],
    ] {
        apply(
            &mut scene,
            &CharacterAnswer {
                created: Vec::new(),
                refused: Vec::new(),
                states: Vec::new(),
                planes: vec![(local_id, bad)],
                steps_run: 1,
                step_records: Vec::new(),
            },
            APPLY_NOW_MS,
        );
        assert_eq!(
            scene.presences[&agent].collision_plane,
            crate::terse::UNIT_W,
            "the unusable plane {bad:?} was written onto the presence"
        );
    }
    // The guard is per plane and not per answer: a usable one beside an unusable
    // one still writes.
    apply(
        &mut scene,
        &CharacterAnswer {
            created: Vec::new(),
            refused: Vec::new(),
            states: Vec::new(),
            planes: vec![(local_id, [f32::NAN; 4]), (local_id, [0.0, 0.0, 1.0, 3.0])],
            steps_run: 1,
            step_records: Vec::new(),
        },
        APPLY_NOW_MS,
    );
    assert_eq!(
        scene.presences[&agent].collision_plane,
        [0.0, 0.0, 1.0, 3.0],
        "the guard skipped one plane and not the whole answer"
    );
}

/// The seat going puts the plane back, which is `ScenePresence.MakeChildAgent`'s
/// `CollisionPlane = Vector4.UnitW` (`ScenePresence.cs` 1802) and the reason a
/// crossed or seated avatar does not report a grounded plane across a teleport.
/// The terse threshold reads the plane's X, Y and W, so a stale plane is a stale
/// update, not a cosmetic one.
#[test]
fn the_seat_going_puts_the_plane_back() {
    let agent = Uuid::from_u128(41);
    let mut scene = character_scene(agent, [10.0, 20.0, 30.0]);
    let local_id = place(&mut scene, agent, 9);
    apply(
        &mut scene,
        &CharacterAnswer {
            created: Vec::new(),
            refused: Vec::new(),
            states: Vec::new(),
            planes: vec![(local_id, [-0.0, -0.0, 1.0, 30.0])],
            steps_run: 1,
            step_records: Vec::new(),
        },
        APPLY_NOW_MS,
    );
    assert_ne!(
        scene.presences[&agent].collision_plane,
        crate::terse::UNIT_W,
        "the setup did not give the presence a plane to lose"
    );

    // The sit: the presence stops stepping, so the reconcile asks for a remove
    // and `acknowledge` lets the seat go.
    use crate::motion::SitSeat;
    scene
        .presences
        .get_mut(&agent)
        .expect("the presence")
        .body
        .set_sit(SitSeat {
            part: Uuid::from_u128(0x153e_0004),
            group_local_id: 120,
            offset: [0.0, 0.0, 0.0],
        });
    acknowledge(&mut scene);
    assert!(
        scene.characters.is_empty(),
        "the seat is what the acknowledgment reads"
    );
    assert_eq!(
        scene.presences[&agent].collision_plane,
        crate::terse::UNIT_W,
        "the presence kept the plane the worker chose for a scene it is no longer in"
    );
}

/// One word of a fixture line, read as the eight hex digits of float bits it
/// carries.
fn hex_bits(word: &str) -> u32 {
    u32::from_str_radix(word, 16).unwrap_or_else(|error| panic!("{word}: {error}"))
}

/// A word cursor over one recorded line, reading the structure and refusing
/// anything else. A recording is text from outside, so the parser checks the key
/// it reads rather than trusting the column.
struct Words {
    words: Vec<String>,
    at: usize,
}

impl Words {
    fn new(line: &str) -> Self {
        Self {
            words: line.split_whitespace().map(str::to_owned).collect(),
            at: 0,
        }
    }

    fn take(&mut self) -> String {
        let word = self
            .words
            .get(self.at)
            .cloned()
            .unwrap_or_else(|| panic!("the line ran out after {} words", self.at));
        self.at += 1;
        word
    }

    /// The next word must be this key.
    fn key(&mut self, key: &str) {
        assert_eq!(self.take(), key, "the line's own key");
    }

    fn bits(&mut self) -> u32 {
        hex_bits(&self.take())
    }

    fn hex(&mut self) -> f32 {
        f32::from_bits(self.bits())
    }

    fn number(&mut self) -> u32 {
        let word = self.take();
        word.parse()
            .unwrap_or_else(|error| panic!("{word} is not a count: {error}"))
    }

    fn flag(&mut self) -> bool {
        self.number() != 0
    }

    /// One keyed vector: each lane names itself.
    fn vector(&mut self, keys: [&str; 3]) -> [f32; 3] {
        let mut lanes = [0.0f32; 3];
        for (lane, key) in lanes.iter_mut().zip(keys) {
            self.key(key);
            *lane = self.hex();
        }
        lanes
    }

    /// Three values with no keys of their own. The recording's marker group and
    /// every sample line carry their numbers positionally.
    fn triple(&mut self) -> [f32; 3] {
        [self.hex(), self.hex(), self.hex()]
    }
}

/// One `state` line: every field the pin's drain read after the step.
struct WalkState {
    index: usize,
    position: [f32; 3],
    velocity: [f32; 3],
    asked: [f32; 3],
    ground: u32,
    terrain: bool,
    supported: bool,
    sliding: bool,
    normal: [f32; 3],
    gstate: String,
    marker: [f32; 3],
    marker_body: u32,
    active: u32,
    placed: bool,
}

fn parse_walk_state(line: &str) -> WalkState {
    let mut words = Words::new(line);
    words.key("state");
    let index = words.number() as usize;
    let position = words.vector(["px", "py", "pz"]);
    let velocity = words.vector(["vx", "vy", "vz"]);
    let asked = words.vector(["ax", "ay", "az"]);
    words.key("ground");
    let ground = match words.take().as_str() {
        "none" => 0,
        word => word
            .parse()
            .unwrap_or_else(|error| panic!("ground {word}: {error}")),
    };
    words.key("terrain");
    let terrain = words.flag();
    words.key("supported");
    let supported = words.flag();
    words.key("sliding");
    let sliding = words.flag();
    let normal = words.vector(["nx", "ny", "nz"]);
    words.key("gstate");
    let gstate = words.take();
    words.key("marker");
    let marker = words.triple();
    words.key("marker_body");
    let marker_body = words.bits();
    words.key("active");
    let active = words.number();
    words.key("placed");
    let placed = words.flag();
    WalkState {
        index,
        position,
        velocity,
        asked,
        ground,
        terrain,
        supported,
        sliding,
        normal,
        gstate,
        marker,
        marker_body,
        active,
        placed,
    }
}

/// One `sample` line: what the harness read after its own drain.
struct WalkSample {
    position: [f32; 3],
    velocity: [f32; 3],
    touching: bool,
    active: u32,
}

fn parse_walk_sample(line: &str) -> WalkSample {
    let mut words = Words::new(line);
    words.key("sample");
    let position = words.triple();
    let velocity = words.triple();
    words.key("touching");
    let touching = words.flag();
    words.key("active");
    let active = words.number();
    WalkSample {
        position,
        velocity,
        touching,
        active,
    }
}

/// The pin's own ground-state names, which the recording writes and the drain
/// reports as `JPH_GroundState`.
fn walk_ground_state(code: u8) -> &'static str {
    match code {
        0 => "OnGround",
        1 => "OnSteepGround",
        2 => "NotSupported",
        3 => "InAir",
        other => panic!("ground state {other}"),
    }
}

/// One recorded walk channel: `fixtures/jolt-record/avatar-walk.txt`, the C#
/// harness's `avatar-walk` scenario at physics rate 0 — one step per 1/11 s
/// heartbeat, on the deterministic linux-x64 joltc the pin records.
///
/// The physics crate's own replay closes this file against `CreateAvatar`,
/// `StepCharacter` and `RemoveCharacter` called directly
/// (`run_avatar_channel_with` in `crates/ferroan-physics/src/native.rs`). That
/// replay never runs [`work_for`], the post or [`apply`], so a create that steps
/// without the intent the presence already holds and a position set the drain
/// writes back over are both invisible to it. These two tests run the frame's own
/// legs against the same file.
struct WalkRecord {
    /// `rate_hz`: the beats per second the run holds.
    rate_hz: u32,
    /// `frames`: the beats, and the count of state and sample lines.
    frames: usize,
    /// `row <y> <bits>`: one course height per row of the 256 × 256 map.
    rows: Vec<u32>,
    /// The header lines the run is under, by key.
    fields: HashMap<String, String>,
    /// One `state` line each, in file order.
    states: Vec<WalkState>,
    /// One `sample` line each, in file order.
    samples: Vec<WalkSample>,
}

impl WalkRecord {
    fn parse(text: &str) -> Self {
        let mut fields = HashMap::new();
        let mut rows = Vec::new();
        let mut states = Vec::new();
        let mut samples = Vec::new();
        let mut rate_hz = None;
        let mut frames = None;
        for line in text.lines() {
            let first = line.split_whitespace().next().unwrap_or_default();
            match first {
                "row" => {
                    let mut words = Words::new(line);
                    words.key("row");
                    words.number();
                    rows.push(words.bits());
                }
                "state" => states.push(parse_walk_state(line)),
                "sample" => samples.push(parse_walk_sample(line)),
                "rate_hz" => rate_hz = Some(line.split_once(' ').expect("rate_hz").1.trim()),
                "frames" => frames = Some(line.split_once(' ').expect("frames").1.trim()),
                _ => {
                    if let Some((key, rest)) = line.split_once(' ') {
                        fields.insert(key.to_owned(), rest.trim().to_owned());
                    }
                }
            }
        }
        let rate_hz: u32 = rate_hz
            .expect("rate_hz")
            .parse()
            .unwrap_or_else(|error| panic!("rate_hz: {error}"));
        let frames: usize = frames
            .expect("frames")
            .parse()
            .unwrap_or_else(|error| panic!("frames: {error}"));
        // The duration line describes the span the stored lines cover, exactly:
        // `frames` heartbeats at the recording's own rate.
        let duration: usize = fields
            .get("duration")
            .expect("duration")
            .parse()
            .unwrap_or_else(|error| panic!("duration: {error}"));
        assert_eq!(frames, duration * rate_hz as usize, "frames vs duration");
        assert_eq!(rows.len(), 256, "terrain rows");
        assert_eq!(states.len(), frames, "state lines");
        assert_eq!(samples.len(), frames, "sample lines");
        for (at, state) in states.iter().enumerate() {
            assert_eq!(state.index, at, "state line order");
        }
        Self {
            rate_hz,
            frames,
            rows,
            fields,
            states,
            samples,
        }
    }

    fn field(&self, key: &str) -> &str {
        self.fields
            .get(key)
            .map(String::as_str)
            .unwrap_or_else(|| panic!("the recording holds no {key} line"))
    }
}

/// One axis of one recorded float. D150's rule for a recording, and the same
/// gate and bound the physics crate's replay uses: the bits on the host the pin
/// recorded on, and 0.01 per axis elsewhere, since the terrain tangent and the
/// solver may round differently off the pin.
fn walk_near(label: &str, name: &str, got: f32, want: f32, axis: usize) {
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        assert_eq!(got.to_bits(), want.to_bits(), "{label} {name} axis {axis}");
    } else {
        assert!(
            (got - want).abs() <= 0.01,
            "{label} {name} axis {axis}: {got} vs {want}"
        );
    }
}

fn walk_vector(label: &str, name: &str, got: [f32; 3], want: [f32; 3]) {
    for axis in 0..3 {
        walk_near(label, name, got[axis], want[axis], axis);
    }
}

/// One recorded intent triple against the intent the frame's feed formed. Lane 0
/// is the lane the avatar moves in and the bits are the claim; the other two are
/// zeros the feed forms as a product, so a `-0.0` there is the same velocity as
/// the harness's literal `0f` and only the sign differs.
fn walk_intent(label: &str, got: [f32; 3], want: &str) {
    let words: Vec<&str> = want.split_whitespace().collect();
    assert_eq!(words.len(), 3, "{label}");
    for (lane, (got_lane, word)) in got.iter().zip(&words).enumerate() {
        let held = f32::from_bits(hex_bits(word));
        if lane == 0 {
            assert_eq!(got_lane.to_bits(), held.to_bits(), "{label} lane {lane}");
        } else {
            assert_eq!(*got_lane, held, "{label} lane {lane}");
            assert_eq!(held, 0.0, "{label} lane {lane} is not zero");
        }
    }
}

/// One drained state against one recorded `state` line, over every field the two
/// sides share.
///
/// The two body ids are in. `ground` and `marker_body` are the backend's own
/// registration numbers, and both paths register the same three bodies in the
/// same order — the terrain, the warm-up beat, then the character and its query
/// marker together — so the numbers are the same claim here as they are in the
/// physics crate's replay of this file.
fn walk_state(label: &str, got: &SceneCharacterState, want: &WalkState) {
    walk_vector(label, "position", got.position, want.position);
    walk_vector(label, "velocity", got.linear_velocity, want.velocity);
    walk_vector(label, "asked", got.asked_velocity, want.asked);
    walk_vector(label, "normal", got.ground_normal, want.normal);
    walk_vector(label, "marker", got.marker, want.marker);
    assert_eq!(got.ground, want.ground, "{label} ground body");
    assert_eq!(got.marker_body, want.marker_body, "{label} marker body");
    assert_eq!(got.ground_is_terrain, want.terrain, "{label} terrain");
    assert_eq!(got.supported, want.supported, "{label} supported");
    assert_eq!(got.sliding, want.sliding, "{label} sliding");
    assert_eq!(
        walk_ground_state(got.ground_state),
        want.gstate,
        "{label} gstate"
    );
    assert_eq!(got.active, want.active, "{label} active");
    assert_eq!(got.placed, want.placed, "{label} placed");
}

fn walk_sample(label: &str, got: &SceneCharacterState, want: &WalkSample) {
    assert_eq!(got.active, want.active, "{label} active");
    assert_eq!(got.supported, want.touching, "{label} touching");
    walk_vector(label, "sample position", got.position, want.position);
    walk_vector(label, "sample velocity", got.linear_velocity, want.velocity);
}

/// The frame's own legs against the recorded C# character, beat for beat: the
/// reconcile, the post that carries it and the write-back.
///
/// This is the closing compare the review asked for. The geometric test above
/// proves the seat formula and the stand-in's exclusivity on a scene Ferroan
/// builds; the physics crate's replay proves the ported `CreateAvatar`,
/// `StepCharacter` and `RemoveCharacter`; neither runs `work_for`, the post and
/// `apply` together, so a create that stepped without the intent the presence
/// already held — and a position set the drain wrote back over — left both green.
///
/// The post is the frame's own `frame_tick_held_characters` at the recording's
/// beat and not at `FRAME_TIME`, because the recording's steps are 1/11 s and
/// the frame's are not: a beat of 0.0909 against 1/11 drifts about 1.6 mm over
/// the run's 55 beats, which is past the bits this compare closes. The
/// production door `take_physics_heartbeat` runs the same four at `FRAME_TIME` —
/// the reconcile, the post, the write-back and the acknowledgment — and carries
/// the frame's held rays and bodies with them. The test calls the four directly
/// and posts an empty held list, the recording's run carrying neither.
#[test]
fn a_frame_walks_its_avatar_state_for_state_against_the_recording() {
    const FIXTURE: &str = include_str!("../../../../../fixtures/jolt-record/avatar-walk.txt");

    let record = WalkRecord::parse(FIXTURE);
    assert_eq!(record.field("scenario"), "avatar-walk");
    // The run the recording describes: one step per heartbeat at a flat course,
    // and nothing else acting on the avatar.
    assert_eq!(record.field("physics_rate_hz"), "0");
    assert_eq!(record.field("heartbeat"), "1/11");
    assert_eq!(record.field("slope"), "00000000");
    assert_eq!(record.field("carry"), "00000000 00000000 00000000");
    assert_eq!(record.field("push"), "00000000 00000000 00000000");

    let beat = (1.0 / f64::from(record.rate_hz)) as f32;
    let config =
        Config::parse("[Startup]\nphysics = Jolt\n[Jolt]\nPhysicsStepRate = 0\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n").expect("ini");
    let physics = Physics::start(&config, beat).expect("the worker");
    // The course the recording's own rows carry, in the map's `y * 256 + x`
    // order, and the same course as the region's heightmap.
    let cells: Vec<f32> = record
        .rows
        .iter()
        .flat_map(|&row| std::iter::repeat_n(f32::from_bits(row), 256))
        .collect();
    assert_eq!(cells.len(), 256 * 256);
    physics.set_scene_terrain(&cells).expect("the terrain");
    let map = Heightmap::from_cells(256, 256, cells);
    // The harness warms the terrain before its scenario's Setup.
    physics.heartbeat(f64::from(beat)).expect("warm-up");

    let mut scene = object_scene(
        Vec::new(),
        crate::culling::CullSettings {
            enabled: false,
            interval_ms: 5000.0,
            distance: 32.0,
            region_x: 256,
            region_y: 256,
            viewer_cache: true,
        },
    );
    scene.pose_owner = PoseOwner::Characters;
    scene.character_extent = region_extent(Some(&map));
    let agent = Uuid::from_u128(0x153c_0004);
    // The harness's spawn: the course under the actor, the standing capsule
    // half-height under that, one centimetre of air. The recording's own
    // creation state holds the number, and the compare below says so.
    let course = f32::from_bits(record.rows[60]);
    let spawn = [
        170.0,
        60.0,
        course + stand_half_for(DEFAULT_AVATAR_SIZE) + 0.01,
    ];
    arrive_in(&mut scene, agent, spawn);
    // The actor the pin creates holds `Quaternion.Identity` until
    // `AddToPhysicalScene` writes `m_bodyRot` *after* `AddAvatar` has already
    // built the descriptor (`JoltCharacter.cs` 47 and 159;
    // `ScenePresence.cs` 5550-5559). `Request::Arrive`'s look at EAST is that
    // same identity, so the descriptor the frame builds carries it too.
    assert_eq!(
        scene.presences[&agent].pose.rotation,
        [0.0, 0.0, 0.0, 1.0],
        "the recording's actor is created with no rotation"
    );

    // The request the harness asked: `AgentControlNormalVel` with always-run off
    // (`Harness.cs` 1180-1181), which is the request Ferroan's fast-at flag forms
    // without `always_run`. The walk flag alone would form `AgentControlMidVel`
    // and the recording's states would not be the states of this run.
    let flags = CONTROL_AT_POS | CONTROL_FAST_AT;
    let mut local_id = 0;
    let mut handle = 0;
    for index in 0..record.frames {
        walk_flags_at(
            &mut scene,
            agent,
            1_000 + index as u64 * 91,
            index as u32 + 1,
            flags,
        );
        let work = heartbeat_work(&physics, &mut scene, Some(&map));
        if index == 0 {
            // The create, with the intent inside it: `CreateCharacterInternal`
            // calls `PushMovement` straight after `CreateCharacter`, "so frame 1
            // already has flying/desired set and reports a valid state"
            // (`JoltCharacter.cs` 155-174, 239-248).
            assert_eq!(work.create.len(), 1, "the arrival is created");
            assert!(work.remove.is_empty() && work.transforms.is_empty());
            assert!(
                work.movement.is_empty(),
                "the seat has no handle until the worker answers"
            );
            let create = &work.create[0];
            local_id = scene.characters[&agent].local_id;
            let desc = &create.desc;
            assert_eq!(desc.position, record.states[0].position, "the spawn");
            assert_eq!(desc.user_data, local_id);
            assert_eq!(desc.orientation, [0.0, 0.0, 0.0, 1.0]);
            let bits = |value: f32| format!("{:08X}", value.to_bits());
            assert_eq!(record.field("desc_half_height"), bits(desc.half_height));
            assert_eq!(record.field("desc_radius"), bits(desc.radius));
            // The support radius is the radius under a 0.01 floor, and this
            // radius is above it, so the two lines are the one number.
            assert_eq!(record.field("desc_support_radius"), bits(desc.radius));
            assert_eq!(record.field("desc_mass"), bits(desc.mass));
            assert_eq!(record.field("desc_max_slope"), bits(desc.max_slope_angle));
            assert_eq!(record.field("desc_step_height"), bits(desc.step_height));
            assert_eq!(record.field("desc_push_strength"), bits(desc.push_strength));
            assert_eq!(record.field("desc_jump_speed"), bits(desc.jump_speed));
            // One of the two fields Q153c recorded as a divergence and did not
            // reconcile is closed here. The harness subscribed its character for
            // contact events; Ferroan carried a zero window, so its descriptor
            // wanted nothing and every `Persist` report was gated out. Q153e
            // carries the pin's own 100 ms at construction
            // (`ScenePresence.cs` 5557, `pa.SubscribeEvents(100)`), so the two
            // now agree and the collision plane has a set to read. The other
            // stays: the harness's user data is `ScenePresence.LocalId` and
            // Ferroan's local id is its own, which is what the `desc.user_data`
            // assertion above compares it to.
            assert_eq!(record.field("desc_wants_contact_events"), "1");
            assert!(
                desc.wants_contact_events,
                "Q153e closes the Q153c divergence: the window is carried at \
                 construction, so the descriptor wants contact events as the \
                 harness's does"
            );
            assert_eq!(record.field("intent_jump"), "0");
            assert!(
                !create.jump,
                "the create carries no press, as the recording's `intent_jump` \
                 does: the harness fires `Actor.AvatarJump` at the actor and not \
                 through the animator, and a create passes the latch of a seat it \
                 is creating, which is none (Q981)"
            );
            assert_eq!(record.field("intent_flying"), "0");
            assert!(!create.flying, "the presence is not flying");
            walk_intent(
                "the create's intent",
                create.desired,
                record.field("intent_desired"),
            );
        } else {
            assert!(
                work.create.is_empty() && work.remove.is_empty(),
                "beat {index}: one presence, one create and one remove"
            );
            assert!(
                work.transforms.is_empty(),
                "beat {index}: the drain's own position is not a position set: {:?}",
                work.transforms
            );
            assert_eq!(work.movement.len(), 1, "beat {index}: one placed seat");
            assert_eq!(work.movement[0].handle, handle, "beat {index}");
            assert!(!work.movement[0].jump && !work.movement[0].flying);
            walk_intent(
                &format!("beat {index} push"),
                work.movement[0].desired,
                record.field("intent_desired"),
            );
        }

        let (_pose, answer) = physics
            .frame_tick_held_characters(f64::from(beat), Vec::new(), work)
            .expect("the post reaches the worker");
        assert!(
            answer.refused.is_empty(),
            "beat {index}: {:?}",
            answer.refused
        );
        assert_eq!(answer.states.len(), 1, "beat {index}: one character");
        if index == 0 {
            assert_eq!(
                answer.created.len(),
                1,
                "beat 0: one create, answered with its own handle"
            );
            assert_eq!(answer.created[0].0, local_id);
            handle = answer.created[0].1;
        } else {
            assert!(
                answer.created.is_empty(),
                "beat {index}: one presence, one create"
            );
        }
        apply(&mut scene, &answer, APPLY_NOW_MS);
        acknowledge(&mut scene);

        // The frame's create post applies the work and steps, so the first drain
        // it ever sees is the recording's state 1: state 0 is the state at
        // creation, before any step, which the physics crate's replay closes on
        // its own. The harness reads its sample and the pin's state off the one
        // drain after beat `k`, and so does this.
        let got = &answer.states[0];
        assert_eq!(got.user_data, local_id, "beat {index}");
        walk_sample(&format!("beat {index}"), got, &record.samples[index]);
        if index + 1 < record.states.len() {
            walk_state(
                &format!("beat {index} state"),
                got,
                &record.states[index + 1],
            );
        }
    }

    // The frame's pose is the drain's, written by `apply`: the last sample and
    // the last state are one drain, and the pose holds it.
    let last = record.samples.last().expect("one sample");
    let avatar = &scene.presences[&agent];
    walk_vector(
        "the last frame",
        "the walked pose",
        avatar.pose.position,
        last.position,
    );
    walk_vector(
        "the last frame",
        "the walked velocity",
        avatar.pose.velocity,
        last.velocity,
    );
    assert!(
        last.position[0] - record.states[0].position[0] > 15.0,
        "the avatar did not walk the course: {:?}",
        last.position
    );
    assert!(
        scene.characters[&agent].placed(),
        "the seat the whole run answered is still the frame's"
    );
}

/// A same-region position set reaches the character and survives the drain,
/// through the production post and not through the legs a test assembles.
///
/// `ScenePresence.AbsolutePosition`'s setter writes `PhysicsActor.Position` when
/// the actor exists and `ParentID == 0` (`ScenePresence.cs` 829-843), and
/// `JoltCharacter.Position` stores it and calls `SetCharacterTransform`
/// (`JoltCharacter.cs` 281-293). Ferroan's production code writes
/// `avatar.pose.position` and nothing else — `Request::Teleport`,
/// [`super::super::teleport_bot`], `force_avatar_to_position` and the
/// close-enough snap in `Body::handle_move_to_target_update` — and a request is
/// answered between heartbeats while the next tick runs the heartbeat before the
/// tick, so without the seat's record of what the worker holds, `apply` overwrote
/// the pose from the character's own position and the set never moved the avatar.
/// A sit, a stand and a crossing moved it, because `Body::steps` goes false there
/// and the next post removes and later recreates the character.
#[test]
fn a_same_region_position_set_reaches_the_character_and_survives_the_drain() {
    const TERRAIN: f32 = 25.0;

    let config =
        Config::parse("[Startup]\nphysics = Jolt\n[Jolt]\nPhysicsStepRate = 0\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n").expect("ini");
    let physics = Physics::start(&config, FRAME_TIME).expect("the worker");
    physics
        .set_scene_terrain(&vec![TERRAIN; (REGION_SIZE[0] * REGION_SIZE[1]) as usize])
        .expect("the terrain");

    let mut scene = object_scene(
        Vec::new(),
        crate::culling::CullSettings {
            enabled: false,
            interval_ms: 5000.0,
            distance: 32.0,
            region_x: 256,
            region_y: 256,
            viewer_cache: true,
        },
    );
    scene.pose_owner = PoseOwner::Characters;
    let agent = Uuid::from_u128(0x153c_0005);
    let stand_half = stand_half_for(DEFAULT_AVATAR_SIZE);
    arrive_in(
        &mut scene,
        agent,
        [104.0, 128.0, TERRAIN + stand_half + 0.01],
    );
    let mut map = Some(flat_map(256, TERRAIN));
    scene.character_extent = region_extent(map.as_ref());
    sync_prim_bodies(&physics, &mut scene, true);
    hand_to_physics(&physics, &mut scene);

    // Two walking frames through the production post, so the seat is placed by
    // the worker's own handle and the avatar is moving when the set lands.
    for frame in 0..2 {
        walk_at(&mut scene, agent, 1_000 + u64::from(frame) * 91, frame + 1);
        take_physics_heartbeat(&physics, &mut scene, map.as_ref())
            .expect("the frame's post reaches the worker");
        tick(&mut scene, map.as_mut(), 1);
    }
    let seat = scene.characters[&agent];
    assert!(seat.placed(), "the worker placed the character");
    let before = scene.presences[&agent].pose.position;

    // The production position set. `teleport_bot` is the caller the review names
    // whose own comment points at the pin's setter; the other three write the
    // same field and nothing else.
    let moved = [before[0] + 6.0, before[1], TERRAIN + stand_half + 0.01];
    scene.teleport_bot(agent, moved);
    assert_eq!(scene.presences[&agent].pose.position, moved);
    // The next frame's inbound leg, which the production loop runs before its
    // heartbeat: the reconcile then reads the request this frame's own move
    // formed and not the one the last tick spent, and the transform rides the
    // same post as the push.
    walk_at(&mut scene, agent, 1_000 + 2 * 91, 3);

    let work = heartbeat_work(&physics, &mut scene, map.as_ref());
    assert!(work.create.is_empty() && work.remove.is_empty());
    assert_eq!(
        work.transforms.len(),
        1,
        "the position set is one transform: {work:?}"
    );
    assert_eq!(work.transforms[0].handle, seat.handle);
    assert_eq!(work.transforms[0].position, moved);
    assert_eq!(
        work.transforms[0].orientation,
        scene.presences[&agent].pose.rotation
    );
    assert_eq!(
        work.movement.len(),
        1,
        "and the walking avatar's push rides the same post: {work:?}"
    );
    assert_ne!(
        work.movement[0].desired, [0.0; 3],
        "the avatar is still walking, so the set lands on a moving character"
    );

    take_physics_heartbeat(&physics, &mut scene, map.as_ref())
        .expect("the transform's post reaches the worker");
    tick(&mut scene, map.as_mut(), 1);
    let after = scene.presences[&agent].pose.position;
    assert!(
        (after[0] - moved[0]).abs() < 0.5,
        "the drain wrote the old position back: {before:?} to {moved:?} and the \
         frame ended at {after:?}"
    );

    // And the position the worker now holds is the one the pose holds, so the
    // frame after it asks for a push and no transform: one carried every frame
    // would fight the step the pin's own comment forbids.
    walk_at(&mut scene, agent, 1_000 + 3 * 91, 4);
    let quiet = heartbeat_work(&physics, &mut scene, map.as_ref());
    assert_eq!(
        quiet.movement.len(),
        1,
        "the avatar is still walking: {quiet:?}"
    );
    assert!(
        quiet.transforms.is_empty(),
        "the position set is asked again: {:?}",
        quiet.transforms
    );
}

/// The door's own answer, read back off the handle. Every other test in this
/// module sets `pose_owner` by hand or calls
/// [`crate::frame::physics_selection::select`] with a bool
/// of its own, so none of them can see the two doors that hand `open_scene` its
/// `region_ini`: the region binary calls [`TerrainFrame::with_region_ini`]
/// (`crates/ferroan-region/src/main.rs` 855), and every other door — including
/// the region's own test helpers and [`TerrainFrame::start`] — hands
/// [`TerrainFrame::with_object_settings`] a config a test built. Swapping the two
/// literals at those calls would leave all of them green, either moving every
/// frame in the workspace onto characters or putting the region binary back on
/// the stand-in.
///
/// Both doors get the same config and [`default_jolt_config`] already carries
/// `physics = Jolt`, because that is the production default, so the only thing
/// that separates the two answers is which door was called.
#[tokio::test]
async fn the_door_hands_open_scene_the_ini_it_was_given() {
    use std::sync::Arc;

    use crate::{PhysicsScaleLimits, TerrainFrame};

    let opened = TerrainFrame::with_region_ini(
        None,
        None,
        Arc::default(),
        None,
        PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        default_jolt_config().expect("the rig's config"),
    )
    .expect("the region's own ini door opens");
    assert_eq!(
        opened.pose_owner,
        PoseOwner::Characters,
        "the region's ini carries `physics = Jolt`, so this frame's characters \
         write the pose"
    );
    let rig = TerrainFrame::with_object_settings(
        None,
        None,
        Arc::default(),
        None,
        PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        default_jolt_config().expect("the rig's config"),
    )
    .expect("a rig's door opens");
    assert_eq!(
        rig.pose_owner,
        PoseOwner::StandIn,
        "the same config through the door every rig uses keeps D38's stand-in"
    );
}

/// Q842c: the line the region logs is the decision's own name, so it is the
/// live harness's witness that a `--physics jolt` run reached a Ferroan region
/// and not a greeting. Three doors are told apart here and the harness's check
/// is what the first one earns: the region's ini on `Jolt` logs it, the rig door
/// hands the same config that already carries `physics = Jolt` and logs nothing,
/// and a region whose ini asked for anything other than the exact value logs
/// nothing either, because [`crate::frame::physics_selection::select`] is the
/// only reader of the key
/// and the line is derived from its answer rather than from a second reading.
///
/// The bytes the harness holds are a literal in `xtask/src/live.rs`, and the
/// tie between the two trees is `ferroan_jolt_selection_matches_the_region`
/// there, which reads this constant out of `frame/character.rs` at compile
/// time, so a reword of either copy reddens that test instead of the next live
/// run. This one imports the constant and requires the emitted bytes to carry
/// it, so a reword keeps it green; what it catches is a line that stops being
/// emitted at all, or one emitted on a door that is not the region's.
#[tokio::test]
async fn the_jolt_line_is_what_the_harness_reads() {
    use std::io::Write;
    use std::sync::{Arc, Mutex};

    use crate::frame::character::JOLT_SELECTION_LINE;
    use crate::{PhysicsScaleLimits, TerrainFrame};

    struct Captured(Arc<Mutex<Vec<u8>>>);

    impl Write for Captured {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Captured {
        type Writer = Captured;

        fn make_writer(&'a self) -> Captured {
            Captured(Arc::clone(&self.0))
        }
    }

    /// What `door` emitted while it opened one frame from `ini`.
    fn emitted(door: Door, ini: &str) -> String {
        let lines = Arc::new(Mutex::new(Vec::<u8>::new()));
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::DEBUG)
            .with_writer(Captured(Arc::clone(&lines)))
            .finish();
        let config = Config::parse(ini).expect("the ini parses");
        ferroan_testkit::log_capture::with_default(subscriber, || {
            let opened = match door {
                Door::RegionIni => TerrainFrame::with_region_ini(
                    None,
                    None,
                    Arc::default(),
                    None,
                    PhysicsScaleLimits::default(),
                    true,
                    true,
                    String::new(),
                    config,
                ),
                Door::Rig => TerrainFrame::with_object_settings(
                    None,
                    None,
                    Arc::default(),
                    None,
                    PhysicsScaleLimits::default(),
                    true,
                    true,
                    String::new(),
                    config,
                ),
            };
            assert!(opened.is_ok(), "the {door} door opens");
        });
        String::from_utf8(lines.lock().expect("the lines").clone()).expect("UTF-8")
    }

    #[derive(Clone, Copy)]
    enum Door {
        RegionIni,
        Rig,
    }

    impl std::fmt::Display for Door {
        fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str(match self {
                Self::RegionIni => "region ini",
                Self::Rig => "rig",
            })
        }
    }

    // The bytes the harness writes for `--physics jolt`: `Physics::ferroan_startup_lines`
    // yields one indented key and no `[Jolt]` section, so the region's ini carries
    // the value and nothing around it.
    let jolt = emitted(Door::RegionIni, "[Startup]\n    physics = Jolt\n");
    assert!(
        jolt.contains(JOLT_SELECTION_LINE),
        "the region's ini selected Jolt and the log carries no witness: {jolt}"
    );

    // The same config through the door every rig uses. `default_jolt_config`
    // already carries `physics = Jolt`, so a line here would mean the door was
    // read rather than the config, and every row that steps the stand-in would
    // be claiming a region it never opened.
    let rig = emitted(
        Door::Rig,
        "[Startup]\n    physics = Jolt\n    meshing = Meshmerizer\n",
    );
    assert!(
        !rig.contains(JOLT_SELECTION_LINE),
        "a rig's door logged the region's witness: {rig}"
    );

    // A near-miss value. D110 makes it a warning and leaves the stand-in, so the
    // witness must stay quiet: a harness that read this as Jolt would be green
    // on a region that never left the stand-in.
    let near_miss = emitted(Door::RegionIni, "[Startup]\n    physics = jolt\n");
    assert!(
        !near_miss.contains(JOLT_SELECTION_LINE),
        "a near-miss value logged the witness: {near_miss}"
    );
    let absent = emitted(Door::RegionIni, "[Startup]\n");
    assert!(
        !absent.contains(JOLT_SELECTION_LINE),
        "an ini with no physics key logged the witness: {absent}"
    );

    // Q924: a substituted collision engine. The region leaves the stand-in and
    // the harness's witness is not what it logs, because those bytes name the
    // value `Jolt` and this ini does not say it. A harness that read this line
    // back as Jolt would be green on a start whose ini said something else.
    let substituted = emitted(Door::RegionIni, "[Startup]\n    physics = ubODE\n");
    assert!(
        !substituted.contains(JOLT_SELECTION_LINE),
        "a region on ubODE logged a witness claiming its ini says Jolt: {substituted}"
    );
    assert!(
        substituted.contains("[POSE OWNER] characters"),
        "a region on ubODE left the stand-in and has to say so: {substituted}"
    );
}

/// Q909's fourth item, first half: the record's one key and its one reader.
/// [`crate::frame::character::step_log_from`] is the only reader of
/// `[Startup] PhysicsStepLog`, and the four cases below are the four shapes the
/// live harness can hand it. The last is [`crate::frame::physics_selection::select`]'s
/// gate and for the same reason: the production config already carries `[Startup]` keys of
/// its own, so a door that read this key without knowing where the config came
/// from would switch a region's readout on for every frame a rig opens.
#[test]
fn the_step_log_key_is_read_from_the_regions_ini_and_only_it() {
    use crate::frame::character::{STEP_LOG_KEY, step_log_from};

    assert_eq!(STEP_LOG_KEY, "PhysicsStepLog", "the key's own name");

    let asked = Config::parse("[Startup]\n    PhysicsStepLog = true\n").expect("the ini parses");
    assert!(
        step_log_from(true, &asked),
        "the exact value turns the record on"
    );

    // The space is the ini's and not the key's. `Config` hands the value back
    // as written, so the reader trims it; a value the harness indented is the
    // same value, and an indented `true` that stayed off would leave the pair of
    // logs comparing nothing without saying why.
    let indented =
        Config::parse("[Startup]\n    PhysicsStepLog =   true   \n").expect("the ini parses");
    assert!(step_log_from(true, &indented), "the value is trimmed");

    // D110's near-miss rule: anything that is not exactly `true` leaves the
    // record off, and says so once. The case that would be worst to get wrong is
    // a casing near-miss, because `TRUE` reads as an answer to a human.
    for value in ["TRUE", "True", "yes", "1", "on", ""] {
        let ini = format!("[Startup]\n    PhysicsStepLog = {value}\n");
        let config = Config::parse(&ini).expect("the ini parses");
        assert!(
            !step_log_from(true, &config),
            "'{value}' is not 'true', so the record stays off"
        );
    }

    // The key belongs to `[Startup]` and to no other section: a `[Jolt]` copy is
    // a different key as far as this reader is concerned, and the harness writes
    // only the one.
    let elsewhere = Config::parse("[Jolt]\n    PhysicsStepLog = true\n").expect("the ini parses");
    assert!(
        !step_log_from(true, &elsewhere),
        "the key was read out of a section that is not [Startup]"
    );

    let not_the_regions_ini =
        Config::parse("[Startup]\n    PhysicsStepLog = true\n").expect("the ini parses");
    assert!(
        !step_log_from(false, &not_the_regions_ini),
        "a config that is not the region's ini does not throw the switch"
    );
}

/// Q909's fourth item, second half: the switch reaches a region's scene through
/// the region's ini and through no other door. The witness is the warning
/// `step_log_from` writes for a near-miss value, which is the one thing either
/// door emits when the record is *not* on - so a rig that logged it would mean
/// `scene_open.rs` had called the reader without the gate.
#[test]
fn the_record_is_wired_through_the_regions_ini_door_and_no_other() {
    let near_miss = "[Startup]\n    physics = Jolt\n    PhysicsStepLog = maybe\n";

    let region = capture_lines(|| {
        let _frame = crate::frame::TerrainFrame::with_region_ini(
            None,
            None,
            std::sync::Arc::default(),
            None,
            crate::stored_scene::PhysicsScaleLimits::default(),
            true,
            true,
            String::new(),
            Config::parse(near_miss).expect("the region ini"),
        )
        .expect("the region frame opens");
    });
    assert!(
        region.contains("PhysicsStepLog is 'maybe'"),
        "the region's ini asked for a near-miss value and nothing said so; \
         captured:\n{region}"
    );

    let rig = capture_lines(|| {
        let _frame = crate::frame::TerrainFrame::with_object_settings(
            None,
            None,
            std::sync::Arc::default(),
            None,
            crate::stored_scene::PhysicsScaleLimits::default(),
            true,
            true,
            String::new(),
            Config::parse(near_miss).expect("a rig's config"),
        )
        .expect("a rig's frame opens");
    });
    assert!(
        !rig.contains("PhysicsStepLog"),
        "a rig's door logged a region readout, whatever its config says; \
         captured:\n{rig}"
    );
}

/// Q909's fourth item, third half: the two lines' bytes. This is the record
/// item 5 reads, so its format is the test's subject and not an implementation
/// detail: every number below is one this test set, and each is read back off
/// the line a reader of the live run's log would read.
///
/// The spawn line is the witness Q153d's finding 5 could not get from either
/// side - `docs/found/Q153d.md` 74 records that neither server logged the step
/// height its character was given - and `step_height=0.4500` is the descriptor's
/// own field, `marker_descriptor`'s `DEFAULT_STEP_HEIGHT`, not a constant this
/// test repeats. The two `step=` numbers are the counting rule: `place` spends
/// one drain with no state, which spends no number, and the drain below is the
/// first that carries one.
#[test]
fn the_step_and_spawn_lines_carry_the_numbers_that_were_just_written() {
    let agent = Uuid::from_u128(909);
    let mut scene = character_scene(agent, [128.0, 64.0, 9.0]);
    scene.physics_step_log = true;
    let mut local_id = 0;

    let lines = capture_lines(|| {
        local_id = place(&mut scene, agent, 7);
        // A supported, sliding character on terrain at a steep ground state, and
        // the three velocity groups all different from one another, so a
        // copy-paste between any two of them reddens the tail below. The command
        // and the solved velocity differ only in the vertical, which is the shape
        // the two take in a step that gained gravity: the held command's vertical
        // term stays where the push left it while the solved one carries what the
        // step added to it. Reading `asked_velocity` in the `want` column instead
        // would put `-0.7500` there, and the tail is compared whole.
        let mut answered = state(local_id, [128.0, 64.0, 9.0], [1.0, -2.0, 0.5], true);
        answered.desired_velocity = [3.0, -4.0, 0.25];
        answered.asked_velocity = [3.0, -4.0, -0.75];
        answered.sliding = true;
        answered.ground_is_terrain = true;
        answered.ground_state = 1;
        answered.ground_normal = [0.0, 1.0, 0.0];
        apply(
            &mut scene,
            &CharacterAnswer {
                created: Vec::new(),
                refused: Vec::new(),
                states: vec![answered],
                planes: Vec::new(),
                steps_run: 1,
                step_records: Vec::new(),
            },
            APPLY_NOW_MS,
        );
    });
    let id = local_id.to_string();

    let spawn = lines
        .lines()
        .find(|line| line.contains("[PHYSICS STEP] ferroan spawn"))
        .unwrap_or_else(|| panic!("no spawn line; captured:\n{lines}"));
    assert!(
        spawn.contains(&format!("step=0 id={id}")),
        "the spawn carries this region's drain count before any drain and the \
         local id the reconcile gave, which is the id the descriptor's user data \
         carries: {spawn}"
    );
    assert!(
        spawn.contains("centre=128.0000 64.0000 9.0000"),
        "a frame with no heightmap lifts nothing, so the centre is the asked \
         position: {spawn}"
    );
    assert!(
        spawn.contains("step_height=0.4500"),
        "the step height the descriptor carries: {spawn}"
    );

    let step = lines
        .lines()
        .find(|line| line.contains("[PHYSICS STEP] ferroan step="))
        .unwrap_or_else(|| panic!("no step line; captured:\n{lines}"));
    assert!(
        step.contains(&format!("step=1 id={id}")),
        "the drain that carried a state spent the first number, and the id is \
         the same one the spawn carried, because both come from the seat's local \
         id: {step}"
    );
    // The order is the claim and not the values, so the tail is matched whole
    // and not field by field. The record's own doc and the four documents built
    // on it say the two servers' lines carry the same fields from `step=`
    // through `normal=` in the same order and at the same numeric widths, and
    // that `ground=` is the tail because the managed `CharacterState` has no
    // ground-state enum. A `contains` on each field witnesses none of that, and
    // the form this replaces was weaker than the one before it: `ground=steep
    // sup=true slide=true terr=true` pinned the class immediately ahead of the
    // flags, while `ground=steep` alone pins only that the word appears
    // somewhere in the line. Comparing the whole tail reddens on a reorder, on a
    // dropped field, on a width change and on anything written after it.
    let tail = step
        .split_once(&format!("id={id} "))
        .unwrap_or_else(|| panic!("no `id={id} ` boundary; captured:\n{lines}"))
        .1;
    assert_eq!(
        tail,
        "pos=128.0000 64.0000 9.0000 moved=1.0000 -2.0000 0.5000 \
         want=3.0000 -4.0000 0.2500 sup=true slide=true terr=true \
         normal=0.000000 1.000000 0.000000 ground=steep",
        "every field in the order the doc claims, from `pos=` through `ground=` \
         and ending there: the clamped pose the wire carries and not the state's \
         raw position, Jolt's moved velocity, the held movement command and not \
         the solved velocity the step ended up wanting, the three support flags \
         the C# line also carries, the normal at the \
         precision the pair of logs is read at, and the support class last so \
         the two sides' lines share a prefix through `normal=` and can be diffed \
         column by column. The whole line: {step}"
    );

    // The same two drains with the switch off, which is every run but the
    // physics course: no line at all, because the record is a diagnostic and
    // not a behaviour.
    let mut quiet = character_scene(agent, [128.0, 64.0, 9.0]);
    let silent = capture_lines(|| {
        let placed = place(&mut quiet, agent, 7);
        apply(
            &mut quiet,
            &CharacterAnswer {
                created: Vec::new(),
                refused: Vec::new(),
                states: vec![state(placed, [128.0, 64.0, 9.0], [0.0; 3], true)],
                planes: Vec::new(),
                steps_run: 1,
                step_records: Vec::new(),
            },
            APPLY_NOW_MS,
        );
    });
    assert!(
        !silent.contains("[PHYSICS STEP]"),
        "a region whose ini did not ask for the record wrote one anyway; \
         captured:\n{silent}"
    );
    assert_eq!(
        quiet.physics_steps, 1,
        "the count runs whether or not the record is on, so the number a \
         switched-on run starts at is this region's own drain count"
    );
}

/// Q909's counting rule, first half, and the half the record test above does not
/// carry: an answer that carries a collision plane and no state spends no number.
///
/// The rule is stated at `character.rs` 1356-1360 and it is load-bearing rather
/// than cosmetic, because the number the two lines carry is the one a reader
/// pairs the two servers' logs by, and a frame that only tells an avatar which
/// plane it stands on asked the worker for no steps: `ReportStep` drains the
/// characters and only then calls `DispatchContacts` (`JoltScene.cs` 3203-3219 at
/// Pin10). Spending a number for it would put this region's count ahead of the
/// steps it ran, and the two counts are already known not to start together
/// (`log_step`'s doc), so a reader has nothing left to pair them by.
///
/// The test is here because a mutation says it must be, and not because a reviewer
/// guessed. Widening the guard at 1365 to
/// `!answer.states.is_empty() || !answer.planes.is_empty()` left all 5264 tests of
/// this crate green (`.scratch/q909/mut-m4-r9.log`, rc=0, `ok. 5264 passed;
/// 0 failed`), measured before this test existed. The reason is visible in the
/// suite: its only two plane-carrying answers are `an_answered_plane_that_is_not_finite_is_refused`
/// and `the_seat_going_puts_the_plane_back`, and neither reads `physics_steps`,
/// while the three that do -- this module's record test and its two heartbeat
/// tests -- carry no plane. That mutation is the shape the rule's own prose
/// invites, since the guard's subject reads as "the answer carries something" and
/// the plane is something.
///
/// And this is the test that catches it. The same mutation over the same crate now
/// answers rc=101, `FAILED. 5265 passed; 1 failed; 1 ignored`
/// (`.scratch/q909/mut-witness-r9.log`), the one failure being this test and the
/// assertion being the count at the foot of it -- `left: 1, right: 0`. One failure
/// out of 5266 is the whole of the witness: no other test in the suite can see a
/// plane-only answer, which is why the gap was there.
#[test]
fn an_answer_that_carries_only_a_collision_plane_spends_no_number() {
    let agent = Uuid::from_u128(911);
    let mut scene = character_scene(agent, [128.0, 64.0, 9.0]);
    scene.physics_step_log = true;
    let local_id = place(&mut scene, agent, 7);

    // The one drain the setup ran, `place`'s, carries a create and no state, so
    // the count is still at the zero the spawn line read. Asserted and not
    // assumed: were `place` ever to start spending a number, the assertion after
    // the apply below would pass on a scene that had already moved and this test
    // would witness nothing.
    assert_eq!(
        scene.physics_steps, 0,
        "the setup drained one answer, which carried no state, and the count moved \
         anyway"
    );

    let lines = capture_lines(|| {
        apply(
            &mut scene,
            &CharacterAnswer {
                created: Vec::new(),
                refused: Vec::new(),
                states: Vec::new(),
                planes: vec![(local_id, [0.0, 0.0, 1.0, 26.05])],
                steps_run: 1,
                step_records: Vec::new(),
            },
            APPLY_NOW_MS,
        );
    });

    assert_eq!(
        scene.presences[&agent].collision_plane,
        [0.0, 0.0, 1.0, 26.05],
        "the answer carried no usable plane, so it was not the plane-only frame \
         this test is about and the count would stay at zero whatever the guard \
         says"
    );
    assert_eq!(
        scene.physics_steps, 0,
        "an answer that carries a collision plane and no state spent a number: the \
         guard at character.rs 1365 keys on the states and not on the answer being \
         non-empty"
    );
    assert!(
        !lines.contains("[PHYSICS STEP] ferroan step="),
        "a plane-only answer wrote a step line, so the loop over the states ran on \
         an empty set; captured:\n{lines}"
    );
}

/// Q909's counting rule, second half: one drain carrying two states spends one
/// number and writes both of its lines under that one number.
///
/// Two states is the cheapest shape in which the rule's two halves can be told
/// apart, and the reason this is not a restatement of
/// `a_heartbeat_that_ran_three_steps_writes_three_lines_numbered_in_order`. That
/// test varies `steps_run` over one state, so a count that advanced per state
/// rather than per heartbeat -- `steps_run * states.len()` in place of
/// `steps_run` at `character.rs` 1368 -- answers it exactly as today's does and
/// leaves it green. Here the multiplier is two and the sum is not, so the same
/// mutation reddens on the count and nowhere else.
///
/// The two equal numbers are the other half, and they are a claim about the log
/// and not about the counter: `step` is read once at 1370 and every line the loop
/// writes carries it. A number taken per state -- a loop counter, or the seat's
/// index -- would give the two lines below different numbers, and a reader pairing
/// the two servers' logs by the order of the lines would then pair one of them
/// against the wrong other without either side looking wrong.
#[test]
fn one_drain_of_two_states_spends_one_number_and_writes_both_lines_under_it() {
    let first = Uuid::from_u128(912);
    let second = Uuid::from_u128(913);
    let mut scene = bare_scene();
    scene.pose_owner = PoseOwner::Characters;
    arrive_in(&mut scene, first, [128.0, 64.0, 9.0]);
    arrive_in(&mut scene, second, [130.0, 64.0, 9.0]);
    scene.physics_step_log = true;

    let work = work_for(tuning(), &mut scene, None);
    assert_eq!(work.create.len(), 2, "two arrived presences, two creates");
    assert!(work.remove.is_empty(), "an arrival removes nothing");
    // Read by key and not off the map's iteration order, which a HashMap does not
    // promise, so the same run gives the same two lines twice.
    let first_id = scene.characters[&first].local_id;
    let second_id = scene.characters[&second].local_id;
    assert_ne!(
        first_id, second_id,
        "the two seats share a local id, so the two lines below could not be told \
         apart and the assertion after them would pass on one line"
    );

    // Both seats placed, by an answer that carries no state, so the count is still
    // at zero when the drain below runs.
    apply(
        &mut scene,
        &CharacterAnswer {
            created: vec![(first_id, 7), (second_id, 8)],
            refused: Vec::new(),
            states: Vec::new(),
            planes: Vec::new(),
            steps_run: 1,
            step_records: Vec::new(),
        },
        APPLY_NOW_MS,
    );
    assert_eq!(
        scene.physics_steps, 0,
        "the two creates were answered by one drain that carried no state, and the \
         count moved anyway"
    );

    let lines = capture_lines(|| {
        // One step with both characters drained in it: the shape the worker answers
        // a one-step heartbeat with when two avatars are in the region, `step_records`
        // empty because a one-step heartbeat has no step before its last one.
        apply(
            &mut scene,
            &CharacterAnswer {
                created: Vec::new(),
                refused: Vec::new(),
                states: vec![
                    state(first_id, [128.5, 64.0, 9.0], [1.0, 0.0, 0.0], true),
                    state(second_id, [130.5, 64.0, 9.0], [1.0, 0.0, 0.0], true),
                ],
                planes: Vec::new(),
                steps_run: 1,
                step_records: Vec::new(),
            },
            APPLY_NOW_MS,
        );
    });

    let steps: Vec<&str> = lines
        .lines()
        .filter(|line| line.contains("[PHYSICS STEP] ferroan step="))
        .collect();
    assert_eq!(
        steps.len(),
        2,
        "one line per drained state and not one per drain, so the two avatars are \
         not told the same thing twice; captured:\n{lines}"
    );
    let mut numbers = Vec::with_capacity(steps.len());
    for line in &steps {
        numbers.push(
            line.split("step=")
                .nth(1)
                .and_then(|rest| rest.split(' ').next())
                .unwrap_or("<no step=>")
                .to_string(),
        );
    }
    assert_eq!(
        numbers[0], numbers[1],
        "the two lines of one drain carry two numbers, {:?} and {:?}, so a reader \
         pairing the two servers' logs pairs one of them against the wrong other",
        numbers[0], numbers[1]
    );
    assert_eq!(
        numbers[0], "1",
        "the number is the count after this heartbeat's steps were spent, the same \
         one the record test above reads, and not the count before it and not the \
         seat's index"
    );
    assert_eq!(
        scene.physics_steps, 1,
        "the count advanced by the one step the heartbeat ran and not once per \
         state: two states and one step spent {} numbers",
        scene.physics_steps
    );
}

/// Q909's second FIX on the scene side: a heartbeat that ran more than one
/// backend step writes a line for each of them, in the order the steps ran, and
/// the numbers are the heartbeat's own and not one per drain.
///
/// The worker half is `a_heartbeat_of_four_steps_records_each_step_but_the_last`
/// in `crates/ferroan-physics/src/thread.rs`, which witnesses that the captures
/// are taken between the steps and that the answer carries the count. What only
/// the frame can witness is the two things it does with them: the order the lines
/// are written in and the arithmetic that numbers them, so that the drain's line
/// is the last of the heartbeat and the captured ones are the steps before it.
///
/// There is no captured line on the C# side to compare against — that is the gap
/// — so the expectation here is the arithmetic the FIX states and nothing taken
/// from a recording: three steps, two captured, three lines, numbered 2, 3 and 4
/// after a heartbeat that spent 1.
///
/// The second half of the claim is the pose. A captured line carries the raw
/// pose and the drain's carries the clamped one, because `KeepInRegion` runs
/// inside the drain on both servers and a mid-step read never reaches it; the
/// step at 400 m is outside the region and says so on its own line, and the
/// drain's step at 300 m is clamped to the same edge the clamp test above reads.
#[test]
fn a_heartbeat_that_ran_three_steps_writes_three_lines_numbered_in_order() {
    let agent = Uuid::from_u128(910);
    let mut scene = character_scene(agent, [128.0, 64.0, 9.0]);
    scene.physics_step_log = true;
    let mut local_id = 0;
    let high = crate::walk::DEFAULT_EXTENT - ferroan_physics::EDGE_MARGIN;

    // Two heartbeats, captured apart so the second one's three lines are the
    // whole of what is judged and not three lines among four.
    let first = capture_lines(|| {
        local_id = place(&mut scene, agent, 7);
        // One step, so the counter stands at 1 and the next heartbeat's three
        // steps are the numbers 2, 3 and 4.
        apply(
            &mut scene,
            &CharacterAnswer {
                created: Vec::new(),
                refused: Vec::new(),
                states: vec![state(local_id, [128.0, 64.0, 9.0], [0.0; 3], true)],
                planes: Vec::new(),
                steps_run: 1,
                step_records: Vec::new(),
            },
            APPLY_NOW_MS,
        );
    });
    assert!(
        first.contains("[PHYSICS STEP] ferroan step=1 "),
        "the first heartbeat did not spend the first number; captured:\n{first}"
    );

    let lines = capture_lines(|| {
        // Three steps: the worker captured the first two and the drain carries
        // the third. Each is a different pose, so a line that repeated another's
        // reddens, and the second captured one is outside the region on purpose.
        let captured = |step: i32, x: f32| StepRecord {
            step,
            state: state(local_id, [x, 64.0, 9.0], [0.0; 3], true),
        };
        apply(
            &mut scene,
            &CharacterAnswer {
                created: Vec::new(),
                refused: Vec::new(),
                states: vec![state(local_id, [300.0, 64.0, 9.0], [0.0; 3], true)],
                planes: Vec::new(),
                steps_run: 3,
                step_records: vec![captured(0, 128.5), captured(1, 400.0)],
            },
            APPLY_NOW_MS,
        );
    });
    let id = local_id.to_string();

    let steps: Vec<&str> = lines
        .lines()
        .filter(|line| line.contains("[PHYSICS STEP] ferroan step="))
        .collect();
    assert_eq!(
        steps.len(),
        3,
        "a heartbeat that ran three steps wrote neither two lines nor four; \
         captured:\n{lines}"
    );
    let numbered = [2, 3, 4];
    let expected_pos = [
        "pos=128.5000 64.0000 9.0000",
        // Raw: the clamp is inside the drain and a mid-step read never reaches
        // it, on this server and on the pin's.
        "pos=400.0000 64.0000 9.0000",
    ];
    let expected = numbered
        .iter()
        .zip(expected_pos)
        .map(|(number, pos)| (*number, pos.to_string()))
        .chain(std::iter::once((
            4,
            // Clamped: the drain's own line carries the pose the wire tells the
            // viewer about.
            format!("pos={high:.4} 64.0000 9.0000"),
        )));
    for (line, (number, pos)) in steps.iter().zip(expected) {
        assert!(
            line.contains(&format!("step={number} id={id}")),
            "the line the step numbered {number} did not carry it, and the id \
             with it: {line}"
        );
        assert!(
            line.contains(pos.as_str()),
            "the step numbered {number} did not carry the pose it read: {line}"
        );
    }
    assert_eq!(
        scene.physics_steps, 4,
        "the counter advanced by the steps the two heartbeats ran and not by \
         the drains they answered"
    );
}

/// The re-review's FIX 2 on the scene side: a heartbeat that ran zero steps
/// writes no line, even when the drain still carries a state.
///
/// The worker half - `a_zero_step_heartbeat_answers_zero_and_still_drains_one_state`
/// in `crates/ferroan-physics/src/thread.rs` - holds the answer's shape: with a
/// placed avatar at 45 Hz, a 1 ms worker heartbeat returned zero steps, one
/// state and zero intermediate records, the review's reproduction measured. The
/// pin does not answer that shape at all: `SimulateSubsteps` returns before
/// reporting when no step ran (`JoltScene.cs` 3262 at Pin10, `if (n == 0)
/// return 1f;`), so the C# side of the same heartbeat writes nothing. The frame
/// keeps the worker's drain - the re-review gates the line, not the drain - but
/// the line is gated on the count: the counter above advances by
/// `steps_run.max(0)`, which is zero here, so an ungated final diagnostic
/// repeats the number the last stepping heartbeat spent. Before the gate, the
/// probe after step 1 read a second `[PHYSICS STEP] ferroan step=1` for the
/// zero-step answer; a line is a record of steps, and a heartbeat that stepped
/// nothing has no step to record.
#[test]
fn a_zero_step_heartbeat_that_still_drains_a_state_writes_no_line() {
    let agent = Uuid::from_u128(911);
    let mut scene = character_scene(agent, [128.0, 64.0, 9.0]);
    scene.physics_step_log = true;
    let mut local_id = 0;

    // The review's step 1: one heartbeat that spent the first number.
    let first = capture_lines(|| {
        local_id = place(&mut scene, agent, 7);
        apply(
            &mut scene,
            &CharacterAnswer {
                created: Vec::new(),
                refused: Vec::new(),
                states: vec![state(local_id, [128.0, 64.0, 9.0], [0.0; 3], true)],
                planes: Vec::new(),
                steps_run: 1,
                step_records: Vec::new(),
            },
            APPLY_NOW_MS,
        );
    });
    assert!(
        first.contains("[PHYSICS STEP] ferroan step=1 "),
        "the first heartbeat did not spend the first number; captured:\n{first}"
    );

    // The 1 ms heartbeat: zero steps, one state, zero intermediate records -
    // the shape the worker answers and the pin never reports.
    let second = capture_lines(|| {
        apply(
            &mut scene,
            &CharacterAnswer {
                created: Vec::new(),
                refused: Vec::new(),
                states: vec![state(local_id, [128.0, 64.0, 9.0], [0.0; 3], true)],
                planes: Vec::new(),
                steps_run: 0,
                step_records: Vec::new(),
            },
            APPLY_NOW_MS,
        );
    });
    let steps: Vec<&str> = second
        .lines()
        .filter(|line| line.contains("[PHYSICS STEP] ferroan step="))
        .collect();
    assert!(
        steps.is_empty(),
        "a heartbeat that ran no steps wrote a line for the state it drained, \
         repeating the number the first heartbeat spent; captured:\n{second}"
    );
    assert_eq!(
        scene.physics_steps, 1,
        "the counter moved on a heartbeat that ran no steps"
    );
}

/// Q909's fourth item, the link the three above cannot reach: the install.
/// [`crate::frame::character::step_log_from`] is witnessed as the only reader of
/// the key, `with_region_ini` is witnessed as the only door that calls it, and
/// the two lines' bytes are witnessed with the flag set by hand — so nothing
/// here witnesses that the flag the door resolved is the flag the `Scene`
/// carries, and a change that reads the key correctly and then installs `false`
/// at `scene_open.rs` 673 leaves all three green while switching the record off
/// in every region that asked for it.
///
/// The behavioural form the twelfth draw asked for, and the fourteenth asked for
/// again, is to drive the install for real: give the handle a `#[cfg(test)]` copy
/// of the field the way [`PoseOwner`] has one at 6622 and Q849's period has one at
/// 6632, open a frame through `TerrainFrame::with_region_ini` on a configured ini
/// and read the copy back. Q849's own doc at 6626-6630 says exactly that a test
/// can, so the form is reachable and this row does not take it, for a cost no
/// single test can see: a copy has to be declared inside `struct TerrainFrame`,
/// which ends at `frame.rs` 6633, and the tree cites that file by line number in
/// more than two hundred files, `TASKS.md` with 12 citations at or past 6633 and
/// `WORK_QUEUE.md` with 3 among them. One field here renumbers every one of them,
/// and a record of what another row read is not this row's to renumber.
///
/// So the source witness below is what this row has, and what it proves is stated
/// in its own words and not here: it pins that the install reads the door's local
/// and that nothing else in the file writes the field, and it is not a witness
/// that the flag the door resolved is the flag the `Scene` carries. The copy that
/// would close that is named above with its cost rather than left to be found by
/// the next row that opens a frame.
///
/// So the expectation this test reads is the repository's own source text at
/// `frame/scene_open.rs` and not a capture, which is the only source there is
/// for a site with no counterpart in the pin: the key's spelling comes from the
/// pin's ini reader and `STEP_LOG_KEY` witnesses it above, and the record itself
/// is Ferroan's own diagnostic, so nothing in the pin says how it is installed.
/// What the test cannot see is named here rather than left to be discovered: it
/// witnesses that the install takes the door's local and that nothing else in
/// the file writes the field, and not that the local is `true` on a configured
/// region, which is the near-miss door's gate read from the other side.
#[test]
fn scene_open_installs_the_record_flag_the_door_resolved_and_nothing_else() {
    let source = include_str!("../scene_open.rs");
    let squashed: String = source.chars().filter(|c| !c.is_whitespace()).collect();
    let read = "letphysics_step_log=character::step_log_from(region_ini,&frame_physics.config);";

    // Two mentions of the field in the whole file: the read that resolves it and
    // the shorthand that installs it. The first assertion is a tripwire on a third
    // mention, whether that is a write or a second reader; the second witnesses
    // that the read is the region ini's and not a rig's; and the third witnesses
    // the install itself. The mutation this row's twelfth draw named replaces the
    // install with a literal `false`, which moves no count but the third's, so the
    // three are here together and no one of them is redundant.
    assert_eq!(
        squashed.matches("physics_step_log").count(),
        2,
        "the door resolves the record's flag and installs it, and nothing else in \
         the file writes the field; a third mention is a write the scene did not \
         decide on"
    );
    assert_eq!(
        squashed.matches(read).count(),
        1,
        "exactly one site resolves the flag, from the region ini and not from a \
         rig's own config, so no second door can open the record"
    );
    assert_eq!(
        squashed.matches("physics_step_log,").count(),
        1,
        "the flag is installed on the scene once by field shorthand, so an \
         install replaced by a literal `false` reddens here and nowhere above, \
         because each of the three hands the scene its own field"
    );

    let read_at = squashed.find(read).expect("the door's read of the key");
    let install_at = squashed
        .find("physics_step_log,")
        .expect("the scene literal's install of the flag");
    let scene_at = squashed
        .find("letscene=Scene{")
        .expect("the scene literal the flag is installed on");
    assert!(
        scene_at < install_at,
        "the install at {install_at} is not inside the scene literal that opens \
         at {scene_at}, so it lands on another type and the scene keeps its \
         default"
    );
    assert!(
        read_at < install_at,
        "the read at {read_at} does not precede the install at {install_at}, so \
         the scene cannot carry what the door decided"
    );
}

/// Q909's second FIX, and the one hop of it that had no witness until this test.
/// `work_for`'s `work.record = scene.physics_step_log;` is the only production
/// path that turns the region's resolved flag into the request the physics worker
/// captures mid-step records for, and nothing else in the tree reads the field on
/// the way out: the byte test below sets `physics_step_log` by hand on a `Scene`
/// and drives `apply`, which reads the field itself and never touches `work.record`,
/// and the worker half in `ferroan-physics`'s own thread tests builds a
/// `CharacterWork` by hand. Deleting the line therefore left every suite green
/// while a course run kept the drain's one line per heartbeat and silently lost
/// every mid-step line — which is FIX 2's whole subject, and a regression of it is
/// invisible to a record whose only witness is a live run.
///
/// **The expectation is the field's own contract**, which `CharacterWork::record`'s
/// doc states: the frame sets it from the region's own `[Startup] PhysicsStepLog`
/// key, the same key that decides whether the record is written at all, so a region
/// that writes no line pays no capture and a region that writes one gets a line per
/// step and not one per heartbeat. It is not a capture and not a fixture, because
/// the field is Ferroan's own and the pin has no counterpart to it.
///
/// **Which half of the pair is the witness is stated rather than left to be
/// found.** `CharacterWork::default()` leaves `record` false, so the false state
/// below would pass with the line deleted and **the true state is the one that
/// reddens**; the false half is asserted anyway because it is the half that stops a
/// run which never asked for the record paying for a capture it will not read.
/// Both posts are read, the create and the one after the worker answers, because a
/// request that rode only the first would be one the ordinary frame never sends.
#[test]
fn the_workers_record_request_follows_the_regions_resolved_flag_on_both_posts() {
    for wanted in [true, false] {
        let agent = Uuid::from_u128(9100);
        let mut scene = character_scene(agent, [10.0, 20.0, 30.0]);
        scene.physics_step_log = wanted;
        walk(&mut scene, agent);

        let asked = work_for(tuning(), &mut scene, None);
        assert_eq!(asked.create.len(), 1, "one arriving presence, one create");
        assert!(
            !work_is_idle(&asked),
            "an idle post would make the assertion below vacuous"
        );
        assert_eq!(
            asked.record, wanted,
            "the create post does not carry the region's resolved record flag, so \
             the worker would capture {} and the record would not",
            wanted
        );

        let local_id = scene.characters[&agent].local_id;
        answer_created(&mut scene, agent, local_id, 7);

        let next = work_for(tuning(), &mut scene, None);
        assert!(next.create.is_empty(), "one presence, one create");
        assert_eq!(
            next.movement.len(),
            1,
            "the placed seat takes its own push from the next post, so this is a \
             post the frame really sends and not an idle one"
        );
        assert!(
            !work_is_idle(&next),
            "a steady post that carries no work would make the assertion below vacuous"
        );
        assert_eq!(
            next.record, wanted,
            "the steady post does not carry the region's resolved record flag"
        );
    }
}

/// Q910's self-review: **a paused region creates nothing on arrival.**
///
/// `create_at_arrival` is the heartbeat's create moved earlier, and the
/// heartbeat it moved out of sits behind a gate the move did not carry:
/// `frame/run.rs` 626 reaches `take_physics_heartbeat` only under
/// `if scene.physics_enabled`. The two paths that free a seat are the
/// reconcile's own -- `forget_unplaced` (`frame/character.rs` 799) and
/// `acknowledge` (818), called only at `frame.rs` 17572 and 17588 inside
/// `heartbeat_work` -- so in a characters region with physics off every login
/// would have held a seat and a worker character with nothing to release either,
/// up to the worker's own 256 cap, which refuses from there on and takes the
/// warn at `frame/character.rs` 766. It is bounded and it self-heals if physics
/// comes back, and it is still a regression this row introduced, so the gate
/// rides with the create.
///
/// The pin has no such asymmetry because it does not free on a reconcile:
/// `AddToPhysicalScene` adds ungated (`ScenePresence.cs` 5547-5552) and
/// `RemoveFromPhysicalScene` removes ungated (1821-1836), and `PhysicsEnabled`
/// is read on neither -- the whole tree reads it at `Scene.cs` 962 and 1262 to
/// set it, at `SceneCommandsModule.cs` 199 to toggle it and at
/// `EstateManagementModule.cs` 747 for the water level, which is the one read
/// Ferroan ports (`frame/region_info.rs` 1143). Ferroan's own departure path is
/// where the pin frees and this row does not: `Request::Remove` (`frame.rs`
/// 15494-15569) takes the viewer, the appearance, the group powers, the pending
/// attachments, the sit claims and the permission questions and leaves
/// `scene.characters` alone. Giving it a free path means a blocking post to the
/// worker on a door that does no physics work today, which is a change of a
/// different size and belongs to the row that owns the departure path; the gate
/// is the smaller of the two the review offered and is taken here.
///
/// What the gate must not change is what the viewer is told. The landing cast at
/// `frame.rs` 13744 is not gated, so a paused region still casts, still answers
/// the captured centre and still writes it to the record -- `Scene.cs` 962's
/// `DisablePhysics` is a pin state a viewer cannot see, and a region that
/// answered a different centre with physics off would be one wire format with
/// two answers. Both halves are asserted, and the mirror at the end is the
/// witness that the gate and not the rig is what stopped the create.
#[test]
fn a_physics_off_characters_region_creates_no_character_on_arrival() {
    let (physics, mut scene, agent, map) = q910_rig(0x910_00f6);
    let centre = captured_arrival_centre();
    let seat = [128.0, 128.0, 0.0];
    let viewer = super::open_stored_viewer_with_flags(&mut scene, agent, Q910_LOGIN_FLAGS);
    let _ = viewer.take_avatar_packets(usize::MAX);

    scene.physics_enabled = false;
    let told = q910_arrive(&physics, &mut scene, agent, &map, seat);
    assert_eq!(
        told, centre,
        "a paused region is still told the centre: the landing cast at 13744 is \
         not gated and the gate is on the create alone"
    );
    assert_eq!(
        scene.presences[&agent].pose.position, centre,
        "and the record carries it, so the packet, the stored row and the spawn \
         stay one number with physics off as with it on"
    );
    assert!(
        scene.characters.is_empty(),
        "but no seat and no worker character, because nothing in a paused region \
         frees either: the reconcile is the only release path and 626 stops it"
    );

    // The second login, which is the accumulation the review named: one more
    // seat, one more character, one more local id, and no way back down.
    let second = Uuid::from_u128(0x910_00f7);
    let second_viewer = super::open_stored_viewer_with_flags(&mut scene, second, Q910_LOGIN_FLAGS);
    let _ = second_viewer.take_avatar_packets(usize::MAX);
    let _ = q910_arrive(&physics, &mut scene, second, &map, seat);
    assert!(
        scene.characters.is_empty(),
        "two logins in a paused region, no seats: the 256 cap is never reached \
         and no arrival takes the refuse-and-warn arm"
    );

    // The mirror. Same scene, same worker, same seat, and the only change is the
    // word the console command at `frame.rs` 16070 writes: the next arrival
    // creates, so what stopped the first two was the gate and not the rig.
    scene.physics_enabled = true;
    let third = Uuid::from_u128(0x910_00f8);
    let third_viewer = super::open_stored_viewer_with_flags(&mut scene, third, Q910_LOGIN_FLAGS);
    let _ = third_viewer.take_avatar_packets(usize::MAX);
    let _ = q910_arrive(&physics, &mut scene, third, &map, seat);
    assert_eq!(
        scene.characters.len(),
        1,
        "and the live region's arrival creates the seat the paused ones did not"
    );
    assert!(
        scene.characters.contains_key(&third),
        "the one seat is the third arrival's, not a leftover of the first two"
    );
}

// ---------------------------------------------------------------------------
// Q957: an avatar that lands on level ground comes to rest at the same place
// every time.
//
// Q924 measured the live `avatars` scenario with the shipped configuration and
// found the arrival's contact normal bit-identical across three runs while the
// settled X and Y moved one way in one run and the other way in two:
// `127.99950408935547` and `128.00015258789062`, each below a millimetre from
// the spawn. Every rig in this file before these was built over [`Q910_TERRAIN`],
// a flat 25.0 m cell, and a flat cell has no direction to slide, which is why
// none of them saw it. The live region is not flat: the home store's `terrain`
// row is empty, so `load_world_map` generates `[Terrain] InitialTerrain`, whose
// shipped default is `pinhead-island`, and the spawn (128, 128) is that
// island's one-cell apex.
//
// The figures in the doc comments below are what the rig in this file was
// observed to produce, and each names the run that produced it; the comment
// beside the gap test shows two of them are Q924's to the bit. What the tests
// assert is the three things Q957 asks -- that the same arrival repeats, that
// the ground it lands on decides the rest position, and that the rest position
// stays a fraction of a millimetre off the spawn -- and not the figures
// themselves, which belong to Jolt and would break on a Jolt bump for no reason
// a reader could act on. The first of the three is asserted as a repetition and
// the second as a contrast, the flat ground reading the spawn's x and y exactly
// and the island's reading them not, so that a character path which never moved
// the capsule would fail here rather than pass.
// ---------------------------------------------------------------------------

/// The ground the live `avatars` region stands its avatars on, and the one this
/// section's rigs are built over. The home store's `terrain` row is empty, so
/// `load_world_map` generates `[Terrain] InitialTerrain` and stores it; the
/// shipped default is `pinhead-island` (`crate::initial::DEFAULT_INITIAL_TERRAIN`),
/// and the live harness writes no `[Terrain]` section of its own.
fn q957_island() -> Heightmap {
    crate::initial::InitialTerrain::PinheadIsland
        .generate(REGION_SIZE[0] as i32, REGION_SIZE[1] as i32)
        .expect("the island")
}

/// The island's apex cell (128, 128), and the drop from it to each of its four
/// 1 m neighbours. Neither is read off the code under test: `25.0` is the
/// island's peak and the drop is one cell of its slope, whose ratio is the 0.01
/// gradient per metre that tilts each of the four facets meeting at the apex by
/// 0.8102 degrees.
///
/// The drop is written with eight significant digits and not as the rig printed
/// it, `0.010000228881835938`: both parse to the same binary32, `0x3c23d800`, so
/// the assertion is bit for bit the measurement and the literal carries no digit
/// an `f32` does not hold. The assertion is exact and not a band, because the
/// neighbour heights are a generated row and a change to `crate::initial`'s
/// formula should fail here rather than slide past a tolerance.
const Q957_APEX: f32 = 25.0;
const Q957_APEX_DROP: f32 = 0.010_000_229;

/// Where every arrival in this section is posted: the live region's spawn.
const Q957_SPAWN: [f32; 3] = [128.0, 128.0, 0.0];

/// How far a settled avatar may be from the spawn on x and y. The largest rest
/// position measured below is 0.496 mm -- the stacked pair, at a gap of one
/// frame or more -- so the bound is twice it.
///
/// What the bound excludes is a shove. The depenetration the unfixed tree
/// produced at a stacked arrival was 0.137 m in x, 137 times this bound, and
/// [fixtures/avatars/README.md](../../../../../fixtures/avatars/README.md) 5
/// records the C# owner pushed 2 cm west by the newcomer stacked on it, so a
/// bound near either figure would be a number no reference gives.
///
/// It also sits fifty times under the pin's `POSITION_SMALLTOLERANCE` of
/// 0.05 m (`ScenePresence.cs` 4070 at Pin10), which is the fact that makes the
/// rest position invisible on the wire and visible on the minimap: a creep
/// inside this bound never triggers another position report, and the one update
/// with no threshold is `CoarseLocationUpdate` (`Scene.cs` 1796-1811 at Pin10,
/// every five frames, read from the live position and serialised by a truncating
/// byte cast at `LLClientView.cs` 4865-4867). The spawn lies on a cell border,
/// so that truncation is what turns a sub-millimetre rest position into a dot on
/// the wrong cell.
const Q957_SETTLE_BOUND: f32 = 0.001;

/// [`q910_rig`] over a caller's heightmap, at a `[Jolt] PhysicsStepRate` the
/// caller names. Q910's rig fixes `PhysicsStepRate = 0`, one step per heartbeat;
/// the shipped configuration is `45`, which against the 11.0011 Hz heartbeat
/// makes the substep accumulator alternate four and five. Both are run below,
/// because Q957's first question was whether the step rate or the accumulator's
/// phase was the variable, and it is neither.
fn q957_rig(agent: u128, step_rate: &str, map: &Heightmap) -> (Physics, Scene, Uuid) {
    let config = Config::parse(&format!(
        "[Startup]\nphysics = Jolt\n[Jolt]\nPhysicsStepRate = {step_rate}\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n"
    ))
    .expect("ini");
    let physics = Physics::start(&config, FRAME_TIME).expect("the worker");
    physics.set_scene_terrain(map.cells()).expect("the terrain");
    let mut scene = object_scene(Vec::new(), plane_cull());
    scene.pose_owner = PoseOwner::Characters;
    (physics, scene, Uuid::from_u128(agent))
}

/// How far a pose is from the spawn on x and y: the larger of the two.
fn q957_off_spawn(pose: [f32; 3]) -> f32 {
    let dx = (pose[0] - Q957_SPAWN[0]).abs();
    let dy = (pose[1] - Q957_SPAWN[1]).abs();
    dx.max(dy)
}

/// One arrival over `map`, settled: the pose the region holds `frames` frames
/// later. `warm` frames run before the arrival, which is what the live region
/// does between starting and the first login; the order is the one
/// `q957_the_apex_ignores_the_warmup` measures, warm frames on a scene with no
/// hand-off yet and the rest after it.
fn q957_land(
    agent: u128,
    step_rate: &str,
    map: &mut Heightmap,
    warm: u32,
    frames: u32,
) -> [f32; 3] {
    let (physics, mut scene, owner) = q957_rig(agent, step_rate, map);
    let viewer = super::open_stored_viewer_with_flags(&mut scene, owner, Q910_LOGIN_FLAGS);
    let _ = viewer.take_avatar_packets(usize::MAX);
    for frame in 0..warm {
        q910_frame(&physics, &mut scene, map, frame);
    }
    let _ = q910_arrive(&physics, &mut scene, owner, map, Q957_SPAWN);
    q910_finish(&physics, &mut scene, map);
    for frame in warm..(warm + frames) {
        q910_frame(&physics, &mut scene, map, frame);
    }
    scene.presences[&owner].pose.position
}

/// The stacked pair the live scenario leaves -- an owner, then a second avatar
/// whose landing ray casts onto the first -- with `gap` frames of the loop's own
/// order between the two arrivals, and each avatar's settled pose and collision
/// plane `frames` frames after the second. The gap is the one thing a live run
/// varies: the two bots log in over the network and which reply lands on a frame
/// boundary decides it.
///
/// The plane comes back with the pose because the anomaly the live capture
/// recorded is a pair: the owner's contact normal was bit-identical in all three
/// runs while its settled X and Y moved one way in one and the other way in two.
/// A test that returned only the pose could not say which half of that it had.
///
/// The hand-off is the one `q910_two_presences` uses and not a second one: the
/// finish after the first arrival, frames after the second, and no finish after
/// the second, because the worker is already running and the frame loop's own
/// drain carries the newcomer. That shape was checked and not assumed: a second
/// finish after the newcomer's arrival leaves both rest positions and both planes
/// unchanged to the last digit, so the gap is not an artefact of where the
/// hand-off stops.
fn q957_pair(
    agent: u128,
    step_rate: &str,
    map: &mut Heightmap,
    gap: u32,
    frames: u32,
) -> [([f32; 3], [f32; 4]); 2] {
    let (physics, mut scene, owner) = q957_rig(agent, step_rate, map);
    let viewer = super::open_stored_viewer_with_flags(&mut scene, owner, Q910_LOGIN_FLAGS);
    let _ = viewer.take_avatar_packets(usize::MAX);
    let _ = q910_arrive(&physics, &mut scene, owner, map, Q957_SPAWN);
    q910_finish(&physics, &mut scene, map);
    for frame in 0..gap {
        q910_frame(&physics, &mut scene, map, frame);
    }
    let watcher = Uuid::from_u128(agent + 1);
    let wviewer = super::open_stored_viewer_with_flags(&mut scene, watcher, Q910_LOGIN_FLAGS);
    let _ = wviewer.take_avatar_packets(usize::MAX);
    let _ = q910_arrive(&physics, &mut scene, watcher, map, Q957_SPAWN);
    for frame in gap..(gap + frames) {
        q910_frame(&physics, &mut scene, map, frame);
    }
    let of = |who: Uuid| {
        let presence = &scene.presences[&who];
        (presence.pose.position, presence.collision_plane)
    };
    [of(owner), of(watcher)]
}

/// The apex the spawn stands on. `crate::initial`'s own test witnesses the whole
/// generated row against a capture; this witnesses the one property the rest of
/// the section depends on and that no capture states -- that the spawn's own cell
/// is a maximum over the four cells the avatar's footprint reaches, and by how
/// much. A capsule of the avatar's radius straddles that vertex instead of
/// resting on one facet, which is what gives it more than one place to come to
/// rest.
#[test]
fn q957_the_spawn_is_the_island_s_apex() {
    let map = q957_island();
    let apex = map.height_at(Q957_SPAWN[0], Q957_SPAWN[1]);
    assert_eq!(apex, Q957_APEX, "the island's peak is at the spawn");
    for (x, y) in [
        (127.0, 128.0),
        (129.0, 128.0),
        (128.0, 127.0),
        (128.0, 129.0),
    ] {
        assert_eq!(
            apex - map.height_at(x, y),
            Q957_APEX_DROP,
            "cell ({x}, {y}) is one cell of slope below the apex"
        );
    }
}

/// On flat ground the arrival rests on the spawn's X and Y exactly, at both step
/// rates. This is the contrast that names the ground: every rig before Q957 was
/// built on [`Q910_TERRAIN`] and read this, so the drift Q924 measured live was
/// invisible to all of them.
#[test]
fn q957_flat_ground_rests_on_the_spawn() {
    for step_rate in ["0", "45"] {
        let mut map = flat_map(REGION_SIZE[0] as i32, Q910_TERRAIN);
        let pose = q957_land(0x957_0101, step_rate, &mut map, 0, 80);
        assert_eq!(pose[0], Q957_SPAWN[0], "flat ground, step rate {step_rate}");
        assert_eq!(pose[1], Q957_SPAWN[1], "flat ground, step rate {step_rate}");
    }
}

/// The same arrival, six fresh engines, the live ground. It repeats: all six read
/// the same three floats, `0.000106812` off the spawn on both x and y. Q957's
/// first question was whether the engine or the frame loop was the cause, and
/// this is the answer -- two runs of the same arrival in one process are
/// bit-identical, so neither is.
///
/// The last assertion is the other half of the contrast
/// `q957_flat_ground_rests_on_the_spawn` carries. The flat ground reads the
/// spawn's x and y exactly and this ground does not, and without that second
/// half a character path that never moved the capsule would satisfy every
/// assertion in the section while answering the opposite of what it records.
#[test]
fn q957_the_apex_repeat_six_times() {
    let mut map = q957_island();
    let mut first: Option<[f32; 3]> = None;
    for run in 0..6 {
        let pose = q957_land(0x957_0201, "45", &mut map, 0, 80);
        if let Some(previous) = first.replace(pose) {
            assert_eq!(
                pose, previous,
                "run {run} of six: the same arrival in one process"
            );
        }
    }
    let pose = first.expect("six runs");
    assert!(
        q957_off_spawn(pose) <= Q957_SETTLE_BOUND,
        "{pose:?} rests {Q957_SETTLE_BOUND} m from the spawn's x and y at most, \
         and measured 0.000106812"
    );
    assert!(
        q957_off_spawn(pose) > 0.0,
        "the island's rest position is the spawn's, which is the flat ground's \
         answer and not this ground's: {pose:?}"
    );
}

/// The warm-up frames the live region runs before the first login, and the
/// substep accumulator's phase they leave it in. All eight -- 0, 1, 2, 3, 7, 11,
/// 45 and 100 frames -- read the same three floats as the six above. The phase
/// is not the variable, which is the second half of Q957's first question.
#[test]
fn q957_the_apex_ignores_the_warmup() {
    let mut map = q957_island();
    let mut first: Option<[f32; 3]> = None;
    for warm in [0u32, 1, 2, 3, 7, 11, 45, 100] {
        let pose = q957_land(0x957_0202, "45", &mut map, warm, 80);
        if let Some(previous) = first.replace(pose) {
            assert_eq!(pose, previous, "after {warm} warm-up frames");
        }
    }
}

/// The pair, and the gap between the two arrivals. **This is the variable.** The
/// owner's rest position takes one of two values and which one it takes is the
/// number of frames between the two logins: zero, or one or more. At a gap of
/// zero the owner reads `+0.000152588` on both x and y and the newcomer
/// `-0.000007629`; from a gap of one the owner reads `-0.000495911` on both and
/// the newcomer `+0.000076294`. Every gap from one to six gives the same pair of
/// values, so the settle is deterministic and what varies between live runs is
/// the gap the network decides.
///
/// **Both owner figures are Q924's to the bit and not to the decimal.** The rig's
/// `f32` at a gap of none is `0x4300000a`, which is `128.00015258789062`, ten
/// steps of 1.52587890625e-5 above 128; at a gap of one or more it is
/// `0x42ffffbf`, which is `127.99950408935547`, 65 steps of 7.62939453125e-6
/// below it -- the two spacings, the one above 128 and the one below. The
/// newcomer's at a gap of none is `0x42ffffff`, `127.99999237060547`, one step
/// below 128 and the value entry 028 gives as its example of a Y that truncates
/// to 127 on the minimap. None of the three is asserted, for the reason the
/// section header gives.
///
/// What the rig reproduces of entry 028 is its rule and not its bytes. The
/// vertical component of each newcomer plane is the same `f32` that entry
/// recorded for CHAT and the two horizontal ones are not: `0.0011677643` against
/// its `0.0011677728`, and `-0.00032697443` against its
/// `-0.00032696593552827835`. Each plane still carries its own settle direction,
/// +x+y under +x+y and -x-y under -x-y, "each following its own normal". The
/// owner's plane is the same at both gaps and predicts the direction neither
/// way, which is the anomaly the capture recorded: its normal was the (-x, +y)
/// apex facet, bit-identical across three runs, while the owner moved along the
/// +x+y and the -x-y diagonals, matching neither.
#[test]
fn q957_the_gap_between_two_arrivals_decides_the_rest() {
    let mut map = q957_island();
    let [(to_owner, to_plane), (to_new, to_new_plane)] =
        q957_pair(0x957_0301, "45", &mut map, 0, 80);
    let mut first_stacked: Option<([f32; 3], [f32; 3])> = None;
    for gap in 1..=6u32 {
        let [(ap_owner, ap_plane), (ap_new, ap_new_plane)] =
            q957_pair(0x957_0301, "45", &mut map, gap, 80);
        assert_ne!(
            to_owner, ap_owner,
            "the owner's rest position at a gap of {gap} frames is the other one"
        );
        // **The two-value claim, and why this pair of assertions is here.** The
        // header above states that every gap from one to six gives the same pair,
        // and [docs/found/Q957.md](../../../../../docs/found/Q957.md) and entry
        // 030's headline rest on it. The two assertions above and below pin a gap
        // only against the gap of *none* and against a rerun of *itself*, so six
        // gaps could each settle at a different position and both would stay
        // green. The first gap through the loop is the pair the other five are
        // measured against, which is what makes the headline a claim the test
        // guards rather than one it merely observes.
        //
        // The holder is filled by the `None` arm and never rewritten, because
        // `Option::replace` stores the value it is handed and hands back the one
        // it displaced: that compares each gap with its *predecessor* -- gap 3
        // against gap 2 and so on -- and leaves this comment, both messages below,
        // entry 030 and the finding's own record all naming a gap 1 the code never
        // measures against. The chain of predecessors does prove all six equal, so
        // the assertions were not vacuous; what was wrong is that nothing ran the
        // comparator the four documents name. The pair is `Copy`, so matching on
        // the holder takes no borrow and the `None` arm may assign to it.
        match first_stacked {
            None => first_stacked = Some((ap_owner, ap_new)),
            Some((one_owner, one_new)) => {
                assert_eq!(
                    ap_owner, one_owner,
                    "the owner's rest position at a gap of {gap} frames is not the \
                     one a gap of 1 frame gives, so the stacked pair has one rest \
                     position per gap and not the two the header, docs/found/Q957.md \
                     and entry 030 state"
                );
                assert_eq!(
                    ap_new, one_new,
                    "the newcomer's rest position at a gap of {gap} frames is not \
                     the one a gap of 1 frame gives, so the stacked pair has one \
                     rest position per gap and not two"
                );
            }
        }
        assert_eq!(
            ap_owner,
            q957_pair(0x957_0301, "45", &mut map, gap, 80)[0].0,
            "and a gap of {gap} frames repeats"
        );
        // The half of the recorded anomaly a pose cannot carry. The live capture
        // held the owner's contact normal bit-identical across its three runs
        // while its settled X and Y moved one way in one and the other way in
        // two; the normal is the same at both gaps here and the rest position is
        // not, which is the same anomaly and not a different one. The record is
        // [fixtures/avatars/README.md](../../../../../fixtures/avatars/README.md)
        // 5, which carries both figures and the split between them.
        assert_eq!(
            to_plane, ap_plane,
            "the owner's contact plane at a gap of {gap} frames is the one a gap \
             of no frames gives, while its rest position is the other one: the live \
             capture recorded the normal as bit-identical across its three runs \
             while its settled X and Y were 127.99950408935547 in one run and \
             128.00015258789062 in the other two"
        );
        // The newcomer's ground is the owner's capsule and not the terrain, so
        // its normal moves with the gap where the owner's does not.
        assert_ne!(
            to_new_plane, ap_new_plane,
            "the newcomer's contact normal at a gap of {gap} frames is not the \
             one a gap of no frames gives"
        );
        for (tag, pose) in [("owner", ap_owner), ("newcomer", ap_new)] {
            assert!(
                q957_off_spawn(pose) <= Q957_SETTLE_BOUND,
                "the {tag} at a gap of {gap} frames rests {Q957_SETTLE_BOUND} m \
                 from the spawn's x and y at most"
            );
        }
    }
    for (tag, pose) in [("owner", to_owner), ("newcomer", to_new)] {
        assert!(
            q957_off_spawn(pose) <= Q957_SETTLE_BOUND,
            "the {tag} at a gap of no frames rests {Q957_SETTLE_BOUND} m from \
             the spawn's x and y at most"
        );
    }
}

/// The rest position does not creep. The first drained step takes the arrival's
/// whole 10 mm lift back and leaves the avatar at rest; the 199 frames after it
/// each leave it at the same three floats. Q957's urgency was a minimap dot on
/// the wrong cell, and this is why the dot is wrong at a fixed place rather than
/// wandering -- there is no second report because there is no second movement.
#[test]
fn q957_the_avatar_stops_moving() {
    let mut map = q957_island();
    let (physics, mut scene, owner) = q957_rig(0x957_0401, "45", &map);
    let viewer = super::open_stored_viewer_with_flags(&mut scene, owner, Q910_LOGIN_FLAGS);
    let _ = viewer.take_avatar_packets(usize::MAX);
    let _ = q910_arrive(&physics, &mut scene, owner, &map, Q957_SPAWN);
    q910_finish(&physics, &mut scene, &map);
    let mut rest: Option<[f32; 3]> = None;
    for frame in 0..200u32 {
        q910_frame(&physics, &mut scene, &mut map, frame);
        let pose = scene.presences[&owner].pose.position;
        if let Some(previous) = rest.replace(pose) {
            assert_eq!(
                pose, previous,
                "frame {frame}: a resting avatar moves from where it came to rest"
            );
        }
    }
    let rest = rest.expect("200 frames");
    assert!(
        q957_off_spawn(rest) <= Q957_SETTLE_BOUND,
        "{rest:?} is the rest position and it is inside the bound"
    );
}

// ---------------------------------------------------------------------------
// Q981: the jump key lifts the avatar off the ground
// ---------------------------------------------------------------------------

/// `PREJUMP_DELAY_MS` in `crate::animation`, the delay the pin's second press
/// site waits out before `m_scenePresence.Jump(9.4f)`
/// (`ScenePresenceAnimator.cs` 453-466 at Pin10). Private to that module, so the
/// test carries its own copy: what the assertions below compare is the animator's
/// own clock against this number, and not one constant against itself.
const Q981_PREJUMP_MS: i64 = 450;

/// The animator clock's first sample and one beat of it, in the shape the walk
/// replay's inbound updates carry: a viewer that has been sending updates for a
/// second before the first Page Up, then one update per beat.
const Q981_FIRST_MS: u64 = 1_000;
const Q981_BEAT_MS: u64 = 91;

/// Standard gravity: the `[Jolt] Gravity` default the rig's ini leaves in place
/// and the number `AvatarJumpTests.cs` 21 at the pin gives the same recording.
const Q981_GRAVITY: f32 = 9.80665;

/// The beats one run holds. The recording's own 44, which at 11 Hz is 4 s.
const Q981_FRAMES: u32 = 44;

/// The last beats a run checks for rest.
const Q981_REST: usize = 8;

/// One drained beat: where the engine put the avatar, what it was doing when it
/// got there, and what the animator had said to it.
struct Q981Beat {
    /// The drained centre Z.
    z: f32,
    /// The drained `linear_velocity[2]`.
    vz: f32,
    /// The drained `supported`, which is the pin's `IsColliding` read.
    supported: bool,
    /// `Body::is_colliding` after the write-back: the flag the animator reads.
    colliding: bool,
    /// The animator's motion state after the beat.
    state: u8,
    /// The push this beat's post carried as `_jumpLatched`, and `None` on a beat
    /// whose seat has no handle to push.
    pushed: Option<bool>,
}

/// One avatar on flat ground at 25.0 m, one Page Up held for `hold` beats and
/// released after, `Q981_FRAMES` beats of the character post and its write-back.
///
/// The post is the four legs the walk replay calls directly and not
/// [`q910_frame`], for one reason: the frame's tick runs `heartbeat_end`, which
/// drives the animator off the scene's wall clock (`clock_ms` over
/// `Instant::now`), and the jump is the one branch of `DetermineMovementAnimation`
/// whose answer is a difference of two clocks. `heartbeat_end` stamps the same
/// animator with the same `Actor` on every second beat, so a beat whose wall
/// clock had passed `PREJUMP_DELAY_MS` since the prejump began would press
/// early and the launch would fall on whichever beat the suite happened to reach
/// this test. The four legs are the whole of the character path a press rides:
/// the reconcile that writes the latch and the push, the worker's step, the
/// write-back and the acknowledgment. The animator is driven by [`inbound`]
/// alone, on the clock every assertion below reads.
fn q981_run(agent_id: u128, flags: u32, hold: u32) -> (Vec<Q981Beat>, [f32; 3]) {
    let (physics, mut scene, agent, map) = q910_rig(agent_id);
    let seat = [128.0, 128.0, 0.0];
    let arrived = q910_arrive(&physics, &mut scene, agent, &map, seat);
    q910_finish(&physics, &mut scene, &map);

    let mut beats = Vec::new();
    for index in 0..Q981_FRAMES {
        let now_ms = Q981_FIRST_MS + u64::from(index) * Q981_BEAT_MS;
        let held = if index < hold { flags } else { 0 };
        inbound(&mut scene, agent, &update_at(now_ms, index + 1, held));
        let work = heartbeat_work(&physics, &mut scene, Some(&map));
        let pushed = work.movement.first().map(|movement| movement.jump);
        // The arrival already seated the presence (`arrival_seated` runs the
        // create the heartbeat would have posted, moved earlier and not
        // duplicated), so every beat of the run is one placed seat and one push
        // and neither the create nor the remove ever fires.
        assert!(
            work.create.is_empty(),
            "beat {index}: the arrival already seated the presence"
        );
        assert!(
            work.remove.is_empty(),
            "beat {index}: one presence and no remove"
        );
        assert_eq!(work.movement.len(), 1, "beat {index}: one placed seat");
        if index == 0 {
            assert_eq!(
                pushed,
                Some(false),
                "beat 0: a fresh actor has no ground contact, so the gate at 435 \
                 is still shut and the arrival's seat is unpressed"
            );
        }
        let (_, answer) = physics
            .frame_tick_held_characters(f64::from(FRAME_TIME), Vec::new(), work)
            .expect("the post reaches the worker");
        assert!(
            answer.refused.is_empty(),
            "beat {index}: the post was refused: {:?}",
            answer.refused
        );
        assert_eq!(answer.states.len(), 1, "beat {index}: one character");
        let (z, vz, supported) = (
            answer.states[0].position[2],
            answer.states[0].linear_velocity[2],
            answer.states[0].supported,
        );
        apply(&mut scene, &answer, APPLY_NOW_MS);
        acknowledge(&mut scene);
        let avatar = &scene.presences[&agent];
        assert!(
            (avatar.pose.position[2] - z).abs() <= 1.0e-6,
            "beat {index}: the write-back reads {} against the drain's {z}",
            avatar.pose.position[2]
        );
        beats.push(Q981Beat {
            z,
            vz,
            supported,
            colliding: avatar.body.is_colliding(),
            state: avatar.body.animator().state(),
            pushed,
        });
    }
    (beats, arrived)
}

/// The beat a run takes off on, and the assertion that it is the first one whose
/// animator clock is at least `delay` ms past the prejump's own start: the rule
/// the pin's second press site waits by (`ScenePresenceAnimator.cs` 458), and the
/// one a press moved to the repeat at 482-485 would break, because there the beat
/// before the takeoff is already past the delay too.
fn q981_at_delay(beats: &[Q981Beat], start: usize, delay: i64) -> usize {
    let at = beats
        .iter()
        .position(|beat| !beat.colliding)
        .expect("the avatar leaves the ground");
    assert!(at > start, "beat {at} takes off before the prejump began");
    let elapsed = |index: usize| -> i64 {
        let beat_ms = i64::try_from(Q981_BEAT_MS).expect("a beat fits an i64");
        beat_ms * i64::try_from(index - start).expect("a beat count")
    };
    assert!(
        elapsed(at - 1) < delay,
        "beat {} takes off {} ms into the prejump, before its {delay} ms",
        at - 1,
        elapsed(at - 1)
    );
    assert!(
        elapsed(at) >= delay,
        "beat {at} takes off {} ms into the prejump and the delay is {delay} ms",
        elapsed(at)
    );
    at
}

/// Q981: the jump key lifts the avatar off the ground.
///
/// The end-to-end case. A viewer holds Page Up on the ground, the animator runs
/// its pre-jump delay and reports the press, the post writes it onto the seat's
/// latch and pushes it with the movement, `StepCharacter` launches from the
/// ground, the avatar rises to the height `avatar-jump.txt` records within the
/// tolerance that recording's own test states, comes back down, and rests.
///
/// The compare is against the pinned C# capture and not against a Ferroan round
/// trip: `fixtures/jolt-record/avatar-jump.txt` is the Jolt harness's run of
/// `Actor.AvatarJump` on flat ground at 25.0 m, and [`AvatarJumpTests.cs`] 32-48
/// is the tolerance it states -- the ballistic path of its own launch speed to
/// 2 mm, and its peak rise inside the band `v^2 / 2g` plus the sampling slack
/// `g / 8 rate^2 + 1 mm`. The physics crate's own replay closes the latch and
/// `StepCharacter` against the same file beat for beat; what this closes is the
/// half between them, the animator's report reaching the latch.
///
/// The key is released after the flight so the run ends at rest rather than in
/// the pin's bunny hop, which the next test holds on purpose.
#[test]
fn the_jump_key_lifts_the_avatar_off_the_ground() {
    const FIXTURE: &str = include_str!("../../../../../fixtures/jolt-record/avatar-jump.txt");
    let record = WalkRecord::parse(FIXTURE);
    assert_eq!(record.field("scenario"), "avatar-jump");
    // The run the recording describes: one step per heartbeat, flat ground, no
    // carry, no push and nothing else acting on the avatar.
    assert_eq!(record.field("physics_rate_hz"), "0");
    assert_eq!(record.field("heartbeat"), "1/11");
    assert_eq!(record.field("slope"), "00000000");
    assert_eq!(record.field("carry"), "00000000 00000000 00000000");
    assert_eq!(record.field("push"), "00000000 00000000 00000000");
    let speed = f32::from_bits(hex_bits(record.field("desc_jump_speed")));
    let recorded_peak = f32::from_bits(hex_bits(record.field("peak_rise")));
    assert_eq!(
        speed.to_bits(),
        tuning().jump_speed.to_bits(),
        "the rig's own tuning is the speed the recording launched at"
    );

    let (beats, arrived) = q981_run(0x981_0001, CONTROL_UP_POS, 20);

    // --- it leaves the ground after the pre-jump delay, and not before
    let started = beats
        .iter()
        .position(|beat| beat.state == MOTION_PREJUMPING)
        .expect("the animator prejumps");
    assert_eq!(beats[started].state, MOTION_PREJUMPING);
    let launch = q981_at_delay(&beats, started, Q981_PREJUMP_MS);
    assert_eq!(
        beats[launch].state, MOTION_JUMPING,
        "the press put it in the jump"
    );
    assert_eq!(
        beats[launch].pushed,
        Some(true),
        "beat {launch}: the press rode the post's push"
    );
    // The launch speed is the recording's own first air sample's: `AvatarJump`
    // latches, the step launches at `AvatarJumpSpeed` and the same beat's gravity
    // comes off it. The two beats are not the same width — the recording steps at
    // 1/11 s and this rig's `FRAME_TIME` is 9.09 µs short of one, the difference
    // `q981_post_at`'s doc names — so the bound is the 1e-3 m/s below, which
    // covers that difference's own gravity of about 8.9e-5 m/s and not the bits.
    let first_air = record
        .states
        .iter()
        .skip(1)
        .position(|state| !state.supported)
        .map(|offset| offset + 1)
        .expect("the recording leaves the ground");
    assert!(
        (beats[launch].vz - record.states[first_air].velocity[2]).abs() < 0.001,
        "beat {launch} launches at {} against the recording's {}",
        beats[launch].vz,
        record.states[first_air].velocity[2]
    );

    // --- the ground it left and the ground it came back to
    let ground = beats[launch - 1].z;
    assert!(
        (ground - arrived[2]).abs() <= Q910_SETTLE,
        "the avatar stands at {ground} on the {} the arrival answered",
        arrived[2]
    );
    for beat in &beats[..launch] {
        assert!(beat.colliding, "the prejump is on the ground");
        assert!(
            (beat.z - ground).abs() <= 1.0e-6,
            "the prejump rises to {}",
            beat.z
        );
    }

    // --- the path: `z0 + v t - g t^2 / 2` over the beats the pin's own test
    // keeps, and a peak inside the band it states.
    let land = beats[launch..]
        .iter()
        .position(|beat| beat.colliding)
        .map(|offset| launch + offset)
        .expect("the avatar lands");
    let beat_seconds = f64::from(FRAME_TIME);
    let cut = 2.0 * f64::from(speed) / f64::from(Q981_GRAVITY) - 0.05;
    let rate = 1.0 / beat_seconds;
    let slack = f64::from(Q981_GRAVITY) / (8.0 * rate * rate) + 0.001;
    let analytic = f64::from(speed) * f64::from(speed) / (2.0 * f64::from(Q981_GRAVITY));
    let mut checked = 0usize;
    for (index, beat) in beats.iter().enumerate().take(land).skip(launch) {
        let beats_after = u32::try_from(index + 1 - launch).expect("a beat count");
        let t = f64::from(beats_after) * beat_seconds;
        if t >= cut {
            break;
        }
        let seconds = t as f32;
        let expected = ground + speed * seconds - 0.5 * Q981_GRAVITY * seconds * seconds;
        assert!(
            (beat.z - expected).abs() < 0.002,
            "beat {index}, {t:.3} s after the launch: z {} where the path gives {expected:.6}",
            beat.z
        );
        checked += 1;
    }
    assert!(
        checked >= 5,
        "only {checked} beats of the flight were compared"
    );

    let peak = beats[launch..land]
        .iter()
        .map(|beat| beat.z)
        .fold(f32::MIN, f32::max);
    let rise = peak - ground;
    assert!(
        f64::from(rise) >= analytic - slack && f64::from(rise) <= analytic + 0.001,
        "the rise {rise} is outside the band [{}, {}] the recording's own test \
         states for a launch speed of {speed}",
        analytic - slack,
        analytic + 0.001
    );
    // The recording's own sampled peak, which is a second sampler's reading of
    // the same flight: two of them miss the analytic peak by at most the slack
    // each, so they miss each other by at most twice it.
    assert!(
        (f64::from(rise) - f64::from(recorded_peak)).abs() <= 2.0 * slack,
        "the rise {rise} against the recording's own {} ",
        recorded_peak
    );
    // The recorded peak is inside the band it states, which is what makes the
    // band above this recording's and not an invention of this test.
    let recorded_rate = f64::from(record.rate_hz);
    let recorded_slack = f64::from(Q981_GRAVITY) / (8.0 * recorded_rate * recorded_rate) + 0.001;
    assert!(
        f64::from(recorded_peak) >= analytic - recorded_slack
            && f64::from(recorded_peak) <= analytic + 0.001,
        "the recording's own peak rise {} is inside its band",
        recorded_peak
    );

    // --- it comes back to the ground and rests there
    assert!(
        (beats[land].z - ground).abs() <= Q910_SETTLE,
        "beat {land} lands at {} against the {ground} it left from",
        beats[land].z
    );
    assert!(
        beats[land..].iter().all(|beat| beat.colliding),
        "it stays down"
    );
    let rest = &beats[beats.len() - Q981_REST..];
    for beat in rest {
        assert_eq!(
            beat.z.to_bits(),
            rest[0].z.to_bits(),
            "a resting avatar moves off {}",
            rest[0].z
        );
        assert!(
            beat.vz.abs() <= 0.001,
            "a resting avatar is still moving at {}",
            beat.vz
        );
    }
    assert_eq!(
        rest[0].state, MOTION_ON_SURFACE,
        "the animator came out of the jump block"
    );
}

/// Q981's negative case, the one the latch and the animator's `isJumping` gate
/// are for: a key held through the whole jump.
///
/// The pin hops again -- `isJumping` is released by the landing at
/// `JUMP_PERIOD * 1.5` and the block starts over -- but it does not hop *early*.
/// Two claims, then. No beat of a flight is in the prejump, which is the gate at
/// `ScenePresenceAnimator.cs` 435 and the `isJumping` flag that closes it; and
/// every takeoff carries exactly one push, which is the latch being set by a
/// press and cleared by the drain and not re-set by the key still being down.
#[test]
fn a_key_held_through_the_flight_hops_once_per_landing() {
    let (beats, _) = q981_run(0x981_0002, CONTROL_UP_POS, Q981_FRAMES);

    let takeoffs: Vec<usize> = beats
        .iter()
        .enumerate()
        .filter(|(index, beat)| *index > 0 && !beat.colliding && beats[*index - 1].colliding)
        .map(|(index, _)| index)
        .collect();
    assert!(
        takeoffs.len() >= 2,
        "a held key hops once in {} beats: {takeoffs:?}",
        Q981_FRAMES
    );
    let pushes: Vec<usize> = beats
        .iter()
        .enumerate()
        .filter(|(_, beat)| beat.pushed == Some(true))
        .map(|(index, _)| index)
        .collect();
    assert_eq!(
        pushes.len(),
        takeoffs.len(),
        "the pushes {pushes:?} and the takeoffs {takeoffs:?} are not one each"
    );

    for (number, &takeoff) in takeoffs.iter().enumerate() {
        let landing = beats[takeoff..]
            .iter()
            .position(|beat| beat.colliding)
            .map(|offset| takeoff + offset)
            .expect("every flight lands inside the run");
        assert_eq!(
            beats[takeoff].state, MOTION_JUMPING,
            "takeoff {number} at beat {takeoff}"
        );
        assert_eq!(
            beats[takeoff - 1].state,
            MOTION_PREJUMPING,
            "takeoff {number} at beat {takeoff} comes out of a prejump"
        );
        assert!(
            !beats[takeoff..landing]
                .iter()
                .any(|beat| beat.state == MOTION_PREJUMPING),
            "takeoff {number}'s flight prejumps again before it lands"
        );
        assert_eq!(
            pushes[number], takeoff,
            "takeoff {number} at beat {takeoff} and its push at beat {}",
            pushes[number]
        );
        assert!(
            beats[landing].z <= beats[takeoff].z,
            "takeoff {number} lands above where it took off"
        );
    }
}

/// Q981's other negative, at the same door: the pin excludes nudge up from
/// `heldUp` (`ScenePresenceAnimator.cs` 298-299, where the comment says so and
/// the expression tests `AGENT_CONTROL_UP_POS` alone), so a nudge that does not
/// set that bit never opens the gate at 435.
#[test]
fn a_nudge_up_is_not_a_held_up_and_never_leaves_the_ground() {
    let (beats, arrived) = q981_run(0x981_0003, CONTROL_NUDGE_UP_POS, Q981_FRAMES);
    let ground = arrived[2];
    for (index, beat) in beats.iter().enumerate() {
        assert!(beat.colliding, "beat {index}: a nudge left the ground");
        assert!(beat.supported, "beat {index}: a nudge lost its footing");
        assert_eq!(beat.pushed, Some(false), "beat {index}: a nudge pressed");
        assert!(
            (beat.z - ground).abs() <= Q910_SETTLE,
            "beat {index}: a nudge moved the avatar to {}",
            beat.z
        );
    }
    // `MOTION_PREJUMPING` is written at one place only, inside the gate at
    // `animation.rs` 1628, and that gate reads `held_up` — `CONTROL_UP_POS`
    // alone at 1546, the same expression the pin's `heldUp` tests and the same
    // one that excludes the nudge. A nudge run therefore cannot be in the
    // prejump, and the disjunction would have permitted the one state this
    // test's own claim rules out.
    assert!(
        beats.iter().all(|beat| beat.state == MOTION_ON_SURFACE),
        "a nudge moved the animator off the surface"
    );
}

/// Q981 at the reconcile: the press writes the seat's latch and the **same**
/// post's push carries it. Those are the two halves of the pin's one call --
/// `m_scenePresence.Jump(9.4f)` (`ScenePresenceAnimator.cs` 465) is
/// `PhysicsActor?.AvatarJump(impulseZ)` (`ScenePresence.cs` 6293-6296) and
/// `AvatarJump` (`JoltCharacter.cs` 370-377) sets `_jumpLatched` and calls
/// `PushMovement` straight after -- and an implementation that wrote the latch
/// after the push loop would launch a beat late and leave every assertion above
/// green but the timing one.
///
/// The second `work_for`, with no drain between the two, is the half of the item
/// the frame cannot show: `PushMovement` forwards the latch on **every**
/// `SetCharacterMovement` (`JoltCharacter.cs` 245), so the field is held and not
/// spent by the push that reads it, and `ApplyCharacterState` (205-209) is what
/// releases it.
#[test]
fn the_press_latches_the_seat_and_the_push_carries_it_on_the_same_post() {
    let agent = Uuid::from_u128(0x981_0004);
    let mut scene = character_scene(agent, [128.0, 128.0, 26.05]);
    let local_id = place(&mut scene, agent, 7);
    assert!(
        !scene.characters[&agent].latched,
        "a placed seat starts unpressed"
    );
    // The ground contact the animator's gate at 435 reads, drained the way the
    // region drains it: a fresh actor is not colliding, and `Body::set_colliding`
    // from the drained `SceneCharacterState` is what puts it on the ground.
    apply(
        &mut scene,
        &CharacterAnswer {
            created: Vec::new(),
            refused: Vec::new(),
            states: vec![state(
                local_id,
                [128.0, 128.0, 26.05],
                [0.0, 0.0, 0.0],
                true,
            )],
            planes: Vec::new(),
            steps_run: 1,
            step_records: Vec::new(),
        },
        APPLY_NOW_MS,
    );
    assert!(
        scene.presences[&agent].body.is_colliding(),
        "the avatar is on the ground, so the gate at 435 can open"
    );

    // The prejump, which is not a press.
    inbound(
        &mut scene,
        agent,
        &update_at(Q981_FIRST_MS, 1, CONTROL_UP_POS),
    );
    let work = work_for(tuning(), &mut scene, None);
    assert!(
        !scene.characters[&agent].latched,
        "the prejump latches nothing"
    );
    assert!(!work.movement[0].jump, "the prejump pushes no jump");

    // The delay's end: the pin's second site, and the report.
    inbound(
        &mut scene,
        agent,
        &update_at(Q981_FIRST_MS + 455, 2, CONTROL_UP_POS),
    );
    assert_eq!(
        scene.presences[&agent].body.animator().state(),
        MOTION_JUMPING,
        "455 ms into the prejump is past its 450 ms delay"
    );
    let work = work_for(tuning(), &mut scene, None);
    assert_eq!(work.movement.len(), 1, "one placed stepping seat is pushed");
    assert!(
        scene.characters[&agent].latched,
        "the press wrote the seat's latch"
    );
    assert!(
        work.movement[0].jump,
        "and the same post's push carried it, as `AvatarJump`'s own \
         `PushMovement` does"
    );

    // Held: a second post with no drain between the two still carries it.
    let work = work_for(tuning(), &mut scene, None);
    assert!(
        work.movement[0].jump,
        "the latch is held until the drain releases it, and the push does not \
         spend it"
    );

    // The drain releases it: `ApplyCharacterState` clears the latch once the
    // takeoff has a rising velocity, which is `jump_latch_after_drain`'s own
    // rule and the reason the held key does not launch a second time.
    apply(
        &mut scene,
        &CharacterAnswer {
            created: Vec::new(),
            refused: Vec::new(),
            states: vec![state(
                local_id,
                [128.0, 128.0, 26.37],
                [0.0, 0.0, 3.1],
                false,
            )],
            planes: Vec::new(),
            steps_run: 1,
            step_records: Vec::new(),
        },
        APPLY_NOW_MS,
    );
    assert!(
        !scene.characters[&agent].latched,
        "the drain released it on the way up"
    );
    let work = work_for(tuning(), &mut scene, None);
    assert!(!work.movement[0].jump, "the next post carries nothing");
}

/// Q981's drop, at the same reconcile. The pin's `PhysicsActor?.` does nothing on
/// a presence with no actor, and Ferroan's equivalent is a press the drain takes
/// off a presence that holds no seat.
///
/// The window is one post wide and it is the only one: `Body::steps` is what gives
/// the animator an `Actor` at all, and the create is the first thing a stepping
/// presence gets, so a press can only arrive before a seat where the seat is
/// being created by this very post. The pin has no window -- it creates the actor
/// at attach -- and `frame/character.rs` records the difference.
#[test]
fn a_press_before_the_create_is_dropped_as_the_pins_null_actor_drops_it() {
    let agent = Uuid::from_u128(0x981_0005);
    let mut scene = character_scene(agent, [128.0, 128.0, 26.05]);
    assert!(scene.characters.is_empty(), "no post has run yet");
    // The ground contact, written by the one seam both pose owners write it from
    // and read straight back: T5 has no seat for a drain to come from, which is
    // the whole of the window. The pin creates the actor at attach, so `isColliding`
    // is a fact from the first frame and the press can only be dropped where
    // `PhysicsActor` is null; Ferroan's actor arrives with the create, and the
    // drop is the one post before it.
    scene
        .presences
        .get_mut(&agent)
        .expect("the arrival")
        .body
        .set_colliding(true);
    inbound(
        &mut scene,
        agent,
        &update_at(Q981_FIRST_MS, 1, CONTROL_UP_POS),
    );
    inbound(
        &mut scene,
        agent,
        &update_at(Q981_FIRST_MS + 455, 2, CONTROL_UP_POS),
    );
    assert_eq!(
        scene.presences[&agent].body.animator().state(),
        MOTION_JUMPING,
        "the animator reported a press: without `CONTROL_FINISH_ANIM` the only \
         route into the jumping state from the prejump is the site at 463-466, \
         and that site is the one that reports"
    );

    let work = work_for(tuning(), &mut scene, None);
    assert_eq!(work.create.len(), 1, "the presence is created on this post");
    assert!(
        work.movement.is_empty(),
        "and nothing is pushed, the seat having no handle yet"
    );
    assert!(
        !scene.characters[&agent].latched,
        "the press found no character body and the pin's null actor dropped it"
    );
}

/// Q981's third way, and the one [`work_for`] cannot make on its own: a press
/// reported under the stand-in owner. `heartbeat_work` is the only caller of
/// [`work_for`] and it answers default work without reconciling in a stand-in
/// region, so `work_for`'s own collection loop never runs there and a press would
/// sit on the presence for as long as the animator holds it -- and the animator
/// stamps under that owner anyway, because `heartbeat_end` is ungated and
/// [`Body::steps`] has no pose-owner term. The drop is therefore in
/// [`heartbeat_work`]'s own arm, and what it drops is the pin's report: the two
/// no-collision engines give the avatar a `BasicActor` or a `POSCharacter` and
/// `AvatarJump` is empty in both (`BasicPhysicsActor.cs` 210, `POSCharacter.cs`
/// 247, identical at both pins) against the one body that latches in
/// `JoltCharacter.cs` 370-377.
///
/// The pose owner is resolved once at region open and never changes, so the
/// combination -- a seat in the map for a region the character leg does not own --
/// is one a test or a later row has to build. It is the state the `seats` half of
/// the reconcile is written for, and the launch this test refuses is real in it:
/// the seat is placed **before** the report and not by the post after it, which is
/// the only ordering that reaches the latch, because [`work_for`] collects the
/// presses before its creates and so the post that creates a seat finds no seat to
/// write -- the test above.
#[test]
fn a_press_reported_under_the_stand_in_owner_launches_on_no_later_post() {
    let agent = Uuid::from_u128(0x981_0006);
    let mut scene = bare_scene();
    scene.pose_owner = PoseOwner::StandIn;
    arrive_in(&mut scene, agent, [128.0, 128.0, 26.05]);
    assert!(
        !scene.pose_owner.uses_characters(),
        "the region is the stand-in's, so no post of its own reconciles"
    );
    // The seat, placed by a post the stand-in owner would never have posted.
    let local_id = place(&mut scene, agent, 7);
    // The ground contact the gate at 435 reads, drained the way the region drains
    // it.
    apply(
        &mut scene,
        &CharacterAnswer {
            created: Vec::new(),
            refused: Vec::new(),
            states: vec![state(
                local_id,
                [128.0, 128.0, 26.05],
                [0.0, 0.0, 0.0],
                true,
            )],
            planes: Vec::new(),
            steps_run: 1,
            step_records: Vec::new(),
        },
        APPLY_NOW_MS,
    );
    assert!(
        scene.presences[&agent].body.is_colliding(),
        "the avatar is on the ground, so the gate at 435 can open"
    );

    // The prejump, which is not a press, and then the delay's end.
    inbound(
        &mut scene,
        agent,
        &update_at(Q981_FIRST_MS, 1, CONTROL_UP_POS),
    );
    inbound(
        &mut scene,
        agent,
        &update_at(Q981_FIRST_MS + 455, 2, CONTROL_UP_POS),
    );
    assert_eq!(
        scene.presences[&agent].body.animator().state(),
        MOTION_JUMPING,
        "the animator reported a press under an owner with no character leg"
    );

    // The heartbeat: idle work, and the report taken off the presence with it.
    let config = default_jolt_config().expect("the rig's config");
    let physics = Physics::start(&config, FRAME_TIME).expect("the worker");
    let work = heartbeat_work(&physics, &mut scene, None);
    assert!(
        work_is_idle(&work),
        "a stand-in region's post carries no character work"
    );

    // The first later post that carries the seat. Without the drop above this is
    // the post that launches, on a report the animator made an unknown number of
    // heartbeats earlier.
    let work = work_for(tuning(), &mut scene, None);
    assert_eq!(work.movement.len(), 1, "one placed stepping seat is pushed");
    assert!(
        !scene.characters[&agent].latched,
        "the press was dropped where the pin's empty `AvatarJump` drops it, and \
         never reached the seat"
    );
    assert!(
        !work.movement[0].jump,
        "and the push carried no latch with it"
    );
}

/// Q981's fix round: a press the pause outlives.
///
/// The review's case is a jump press that survives the removal of the actor that
/// received it. Ferroan defers the report onto `Animator::jump_press` and
/// collects it at the next post, so a route that changes which actor holds the
/// press inside that window writes the old actor's press onto the new one's
/// seat. The pin has no window — `DetermineMovementAnimation` calls
/// `ScenePresence.Jump` (6293-6296) synchronously and `AvatarJump` latches the
/// actor it is called on — and it has no window to close either: every route
/// that changes the actor destroys it and builds a fresh one, whose
/// `_jumpLatched` (`JoltCharacter.cs` 56) starts false.
///
/// The route table, which door or function each takes and what happens to the
/// press, is in `docs/found/Q981.md`, and this enum is the routes it names: the
/// four the review's case asks for — the review's own, the same with a sit on a
/// prim, one teleport, and the control where the same actor stays standing
/// across the pause and keeps its press — and the four the self-review found
/// uncovered, a sit target, the non-finite branch, the child agent, which runs
/// the two doors as the pair production runs them, and the eject port's, which
/// is the eighth writer and the one that needed a rig of its own: a rezzed
/// parcel and a second presence, the shape `frame/tests/parcel_freeze_eject_
/// replay.rs` builds off a fixture. The two doors cannot be separated by any
/// route, because every production caller of one pairs it with the other, so
/// each has a test of its own at the foot of this file.
enum Q981Paused {
    /// Nothing at all, which is the control. The same actor stands across the
    /// pause and keeps the press, and that is the pin's answer to the same
    /// question: `PhysicsEnabled = false` stops the scene stepping
    /// (`Scene.cs` 99-115) and takes no actor away, so `JoltCharacter`'s latch
    /// is still set when the scene steps again.
    Standing,
    /// `CONTROL_SIT_ON_GROUND` and then `CONTROL_STAND_UP` as two viewer
    /// updates with Page Up released — the review's case. The sit is the pin's
    /// `HandleAgentSitOnGround`, whose `RemoveFromPhysicalScene` is at 3950, and
    /// the stand is `StandUp`, whose `AddToPhysicalScene` is at 3418.
    GroundSit,
    /// A sit on a prim: the object-seat flag both production doors write —
    /// `Scene::seat_avatar` (`frame.rs` 24182) for the viewer's `AgentSit` and
    /// `seat_from_physics` (`frame/physics_sit.rs` 469) for the sit ray — and
    /// `Body::stand_up` clears. The pin takes the actor away at 3738 and 3817.
    PrimSit,
    /// `Request::Teleport`, the port of `TeleportWithMomentum`
    /// (`ScenePresence.cs` 1872-1891), whose `RemoveFromPhysicalScene` and
    /// `AddToPhysicalScene` pair (1885, 1888) Ferroan stands with
    /// `Body::clear_contact` and `Body::drop_jump_press`, the arm's carry door
    /// writing the momentum 1889 gives beside the two.
    Teleport,
    /// A sit target, the third seat writer and the one `PrimSit` does not reach:
    /// `Body::set_sit` writes the seat the engine's own answers with, and the
    /// pin takes the actor away on it at `HandleAgentSit` (3817) before it
    /// writes it. `Body::stand_up` clears no press of its own —
    /// `Animator::stand_up` sets the animation and the movement and leaves
    /// `jump_press` alone — so the sit's clear is the only thing between the
    /// press and the resume.
    SitTarget,
    /// `handle_movement`'s non-finite branch, the one route Ferroan answers
    /// differently from the pin: `ScenePresence.cs` 2774-2791 takes the actor
    /// away around the fix, where Ferroan writes the centre back from
    /// `last_finite` and keeps the flag, so the press goes at the branch
    /// instead. The pose is poisoned before the beat and the branch is the only
    /// thing that restores it.
    NonFinite,
    /// The child agent, the route the table names at 1791: `Request::MakeChild`
    /// pairs `set_child(true)` with `remove_actor`, and the way back is a
    /// re-arrival, `arrive_at_rest`, which pairs `set_child(false)` with
    /// `add_actor`. Both ends are doors and a route that runs both cannot say
    /// which one dropped the press, so this is the route as production runs it
    /// and the two door tests are what separates them.
    ChildAgent,
    /// `TeleportOnEject` (1901), the eighth writer and the one the port stands
    /// with the position write alone: `ClientOnParcelEjectUser` (2596-2628)
    /// destroys and rebuilds the actor at the pin, and the port keeps the seat
    /// and its handle, clears no contact and carries no momentum, so
    /// `drop_jump_press` is the whole of the stand-in for 1901 and 1905 and the
    /// pose being the actor's read, the position write is the whole of 1903.
    /// The body is therefore still stepping when the resume runs, and the clear
    /// is the only thing between the press and the seat.
    ParcelEject,
}

/// One resumed beat: where the worker put the avatar, what it was doing when it
/// got there, and what the post carried.
struct Q981Resumed {
    /// The drained centre Z.
    z: f32,
    /// The drained `linear_velocity[2]`.
    vz: f32,
    /// `Body::is_colliding` after the write-back: the flag the animator reads.
    colliding: bool,
    /// The push this beat's post carried as `_jumpLatched`, and `None` on a beat
    /// with no placed seat to push.
    pushed: Option<bool>,
    /// The actor generation that push was stamped with (Q981), and `None` on the
    /// same beat. The stamp is what tells the worker a movement belongs to an
    /// older actor, so a trace that changes the actor has to read it.
    pushed_generation: Option<u64>,
    /// The seat's latch after the reconcile wrote it.
    latched: bool,
    /// The substeps the worker ran on this beat. Q981's second trace is a beat
    /// that ran none, and a trace that cannot tell one from another proves
    /// nothing about why the latch survived.
    steps: i32,
}

/// One beat of the four legs with no viewer update: the reconcile, the worker's
/// step, the write-back and the acknowledgment, called directly and not through
/// the frame's tick, for the reason [`q981_run`]'s doc gives.
fn q981_post(physics: &Physics, scene: &mut Scene, map: &Heightmap, agent: Uuid) -> Q981Resumed {
    q981_post_at(physics, scene, map, agent, f64::from(FRAME_TIME))
}

/// [`q981_post`] at a frame time of the test's own choosing. The regular
/// heartbeat is `FRAME_TIME` and every route above runs it, but Q981's second
/// trace is a beat the accumulator hands **no step** to, and a beat that size
/// only exists when the test names it: at a configured 11 Hz the step is
/// `1/11` s and the regular heartbeat is 9.09 µs short of one.
fn q981_post_at(
    physics: &Physics,
    scene: &mut Scene,
    map: &Heightmap,
    agent: Uuid,
    seconds: f64,
) -> Q981Resumed {
    let work = heartbeat_work(physics, scene, Some(map));
    let pushed = work.movement.first().map(|movement| movement.jump);
    let pushed_generation = work.movement.first().map(|movement| movement.generation);
    let latched = scene.characters[&agent].latched;
    assert!(
        work.remove.is_empty(),
        "nothing took the seat away between this beat and the last: {:?}",
        work.remove
    );
    assert_eq!(work.movement.len(), 1, "one placed seat is pushed");
    let (_, answer) = physics
        .frame_tick_held_characters(seconds, Vec::new(), work)
        .expect("the post reaches the worker");
    assert!(answer.refused.is_empty(), "the post was refused");
    assert_eq!(answer.states.len(), 1, "one character");
    apply(scene, &answer, APPLY_NOW_MS);
    acknowledge(scene);
    Q981Resumed {
        z: answer.states[0].position[2],
        vz: answer.states[0].linear_velocity[2],
        colliding: scene.presences[&agent].body.is_colliding(),
        pushed,
        pushed_generation,
        latched,
        steps: answer.steps_run,
    }
}

/// One avatar pressing, on the real worker: arrived on flat ground and placed,
/// the beat that puts it on the ground and the post that drains it, then one
/// Page Up with finish-animation. No post runs after the press, so the report
/// is still on the animator when this answers — which is what
/// [`q981_across_a_pause`] and the two door tests at the foot of this file both
/// start from.
///
/// The answer is the rig, the agent, the map, and the centre the arrival
/// answered, which is the ground the avatar stands on to within [`Q910_SETTLE`].
fn q981_press(agent_id: u128) -> (Physics, Scene, Uuid, Heightmap, f32) {
    q981_press_at(agent_id, "0", f64::from(FRAME_TIME), 1, false)
}

/// [`q981_press`] on a rig at a configured step rate, with the ground spent over
/// `ground_beats` beats of `beat` seconds each. The rate and the beat length are
/// one argument pair because at a configured rate they are not independent: rate
/// 11 with a `FRAME_TIME` ground beat runs **no step** on that first beat, grounds
/// nothing, and the press is dropped by the gate rather than collected. `beat`
/// and the `ground` the answer carries are two different things and are named for
/// it — the first is a duration the post is sent at and the second a height in
/// metres.
///
/// `sit_before` runs a ground sit and a stand-up **before** the press, which is
/// the review's second counter case and not a route of its own: the two draw the
/// actor number the press then belongs to above the one the arrival built, so the
/// actor that receives it is the one the stand left and not the one the arrival
/// built. Both viewer updates
/// land with the physics still on and no post between them, so the seat is never
/// removed, exactly as [`q981_across_a_pause`]'s `GroundSit` arm and
/// [`q981_trace`] run them under a pause; the difference is where they sit
/// against the press and not what they do to the body.
fn q981_press_at(
    agent_id: u128,
    rate: &str,
    beat: f64,
    ground_beats: u32,
    sit_before: bool,
) -> (Physics, Scene, Uuid, Heightmap, f32) {
    let (physics, mut scene, agent, map) = q910_rig_at_rate(agent_id, rate);
    let seat = [128.0, 128.0, 0.0];
    let arrived = q910_arrive(&physics, &mut scene, agent, &map, seat);
    q910_finish(&physics, &mut scene, &map);
    let ground = arrived[2];
    assert!(
        scene.characters[&agent].placed(),
        "the arrival seated the presence, so the resume has a seat to write"
    );

    // The beat that puts the avatar on the ground. A fresh actor has no contact
    // and the gate at `animation.rs` 1628 reads it, so the press rides the beat
    // after this one and not this one.
    let mut sequence = 1;
    inbound(&mut scene, agent, &update_at(Q981_FIRST_MS, sequence, 0));
    sequence += 1;
    for _ in 0..ground_beats {
        q981_post_at(&physics, &mut scene, &map, agent, beat);
    }
    assert!(
        scene.presences[&agent].body.is_colliding(),
        "the last ground drain put the avatar on the ground, so the gate can open"
    );

    if sit_before {
        // The review's second counter case. The sit is the pin's
        // `HandleAgentSitOnGround`, whose `RemoveFromPhysicalScene` is at 3950,
        // and the stand is `StandUp` at 3418, which builds the fresh actor the
        // press then belongs to (`Q981Paused::GroundSit` names the same pair).
        // Neither post runs between them, so the seat is never removed and the
        // body is stepping again by the press.
        inbound(
            &mut scene,
            agent,
            &update_at(
                Q981_FIRST_MS + Q981_BEAT_MS,
                sequence,
                CONTROL_SIT_ON_GROUND,
            ),
        );
        sequence += 1;
        assert!(
            scene.presences[&agent].body.is_sitting(),
            "the ground sit seated it"
        );
        inbound(
            &mut scene,
            agent,
            &update_at(Q981_FIRST_MS + 2 * Q981_BEAT_MS, sequence, CONTROL_STAND_UP),
        );
        sequence += 1;
        assert!(
            !scene.presences[&agent].body.is_sitting(),
            "the stand stood it up"
        );
        // The stand's actor has collided with nothing — `Body::new_actor` clears
        // the flag as the pin's fresh `CharacterVirtual` starts — so one more
        // beat puts the avatar back on the ground the sit never moved and the
        // gate opens on the press beside it.
        q981_post_at(&physics, &mut scene, &map, agent, beat);
        assert!(
            scene.presences[&agent].body.is_colliding(),
            "the beat after the stand put it back on the ground, so the gate can \
             open on the press"
        );
    }

    // Page Up with finish-animation, the review's own key: the pin's first press
    // site (`ScenePresenceAnimator.cs` 449) through `ScenePresence.Jump`
    // (6293-6296) and `JoltCharacter.AvatarJump` (370-377).
    inbound(
        &mut scene,
        agent,
        &update_at(
            Q981_FIRST_MS + if sit_before { 3 } else { 1 } * Q981_BEAT_MS,
            sequence,
            CONTROL_UP_POS | CONTROL_FINISH_ANIM,
        ),
    );
    assert_eq!(
        scene.presences[&agent].body.animator().state(),
        MOTION_JUMPING,
        "the press put the animator in the jump, and the press with it"
    );
    (physics, scene, agent, map, ground)
}

/// The review's case and its six neighbours on the real worker: [`q981_press`],
/// then `paused` while the physics is off, then [`Q981_FRAMES`] beats of the
/// resume.
///
/// The pause is `frame/run.rs` 735's gate and not a call: with `physics_enabled`
/// false the loop takes no heartbeat, so none of the four legs runs and the
/// press stays on the animator. The same gate is what keeps the seat in the map
/// across the sit and the stand, because `work_for` is the only remover and it
/// is behind it too — so the resume finds a placed seat and a press and writes
/// the one onto the other.
///
/// The answer is the resumed beats and the ground [`q981_press`] answered.
fn q981_across_a_pause(agent_id: u128, paused: Q981Paused) -> (Vec<Q981Resumed>, f32) {
    let (physics, mut scene, agent, map, ground) = q981_press(agent_id);
    // [`q981_press`] ran two beats, so the filter holds sequence 2 and
    // `apply` drops anything at or below it.
    let mut sequence = 3;

    // The physics goes off, and the route runs while no post can collect.
    scene.physics_enabled = false;
    match paused {
        Q981Paused::Standing => {}
        Q981Paused::GroundSit => {
            inbound(
                &mut scene,
                agent,
                &update_at(
                    Q981_FIRST_MS + 2 * Q981_BEAT_MS,
                    sequence,
                    CONTROL_SIT_ON_GROUND,
                ),
            );
            sequence += 1;
            assert!(
                scene.presences[&agent].body.is_sitting(),
                "the ground sit seated it"
            );
            inbound(
                &mut scene,
                agent,
                &update_at(Q981_FIRST_MS + 3 * Q981_BEAT_MS, sequence, CONTROL_STAND_UP),
            );
            assert!(
                !scene.presences[&agent].body.is_sitting(),
                "the stand stood it up"
            );
            assert!(
                scene.presences[&agent].body.steps(),
                "and gave it back a stepping body"
            );
        }
        Q981Paused::PrimSit => {
            let body = &mut scene.presences.get_mut(&agent).expect("the presence").body;
            body.set_object_seat(true);
            assert!(body.sits_on_object(), "the sit on a prim seated it");
            body.stand_up();
            assert!(!body.sits_on_object(), "the stand stood it up");
            assert!(body.steps(), "and gave it back a stepping body");
        }
        Q981Paused::Teleport => {
            use crate::frame::{LocalTeleport, Request};
            let (reply, _stored) = tokio::sync::oneshot::channel();
            assert!(
                answer(
                    Request::Teleport {
                        agent,
                        request: LocalTeleport {
                            // Two metres off in X, which is far enough that the
                            // landing is the teleport's and not the cell centre
                            // `place_teleport` swaps for `default_landing`, and
                            // at the Z the arrival answered, which is above the
                            // `half_height` limit and so stays.
                            position: [130.0, 128.0, ground],
                            velocity: [0.0; 3],
                            look_at: EAST,
                            half_height: 0.9,
                            default_landing: [128.0, 128.0, 23.0],
                            size_x: REGION_SIZE[0] as f32,
                            size_y: REGION_SIZE[1] as f32,
                            flags: 0,
                        },
                        reply,
                    },
                    &mut scene,
                    Some(&map),
                    &[],
                    0,
                    no_physics(),
                    Some(&physics),
                ),
                "the teleport was answered"
            );
            assert!(
                scene.presences[&agent].body.steps(),
                "and the body is still stepping"
            );
        }
        Q981Paused::SitTarget => {
            use crate::motion::SitSeat;
            let body = &mut scene.presences.get_mut(&agent).expect("the presence").body;
            body.set_sit(SitSeat {
                part: Uuid::from_u128(0x981_000B),
                group_local_id: 117,
                offset: [0.0, 0.0, 0.0],
            });
            assert!(body.is_sitting(), "the sit target seated it");
            assert!(!body.steps(), "and took the actor out of the tick");
            body.stand_up();
            assert!(!body.is_sitting(), "the stand stood it up");
            assert!(body.steps(), "and gave it back a stepping body");
        }
        Q981Paused::NonFinite => {
            // Poison the centre. The branch is the first thing
            // `handle_movement` reads, and the only thing that restores it: a
            // poisoned centre that survived would be repaired by the resume's
            // own write-back and prove nothing.
            let avatar = scene.presences.get_mut(&agent).expect("the presence");
            avatar.pose.position[2] = f32::NAN;
            inbound(
                &mut scene,
                agent,
                &update_at(Q981_FIRST_MS + 2 * Q981_BEAT_MS, sequence, 0),
            );
            // No `sequence += 1` here as in the other arms: this is the arm's
            // only beat and nothing reads the counter after the match.
            let restored = scene.presences[&agent].pose.position;
            assert!(
                (restored[2] - ground).abs() <= Q910_SETTLE,
                "the branch restored the centre to {} from the poisoned one",
                restored[2]
            );
            assert!(
                scene.presences[&agent].body.is_colliding(),
                "and kept the contact flag, which is Ferroan's side of the \
                 pin's `isphysical`"
            );
        }
        Q981Paused::ChildAgent => {
            use crate::frame::Request;
            let (reply, _stored) = tokio::sync::oneshot::channel();
            assert!(
                answer(
                    Request::MakeChild { agent, reply },
                    &mut scene,
                    Some(&map),
                    &[],
                    0,
                    no_physics(),
                    Some(&physics),
                ),
                "the child request was answered"
            );
            let avatar = scene.presences.get_mut(&agent).expect("the presence");
            assert!(avatar.body.is_child(), "the request made it a child");
            assert!(
                !avatar.body.steps(),
                "and took the actor with it, as `MakeChildAgent` (1791) does"
            );
            // The way back is the re-arrival, which is `arrive_at_rest`:
            // `set_child(false)` and a fresh actor.
            arrive_at_rest(avatar, 0.0);
            assert!(
                avatar.body.steps(),
                "and the re-arrival gave it back a stepping body"
            );
        }
        Q981Paused::ParcelEject => {
            use crate::parcels::ParcelRect;
            use std::sync::Arc;
            // The pin's two presences (2598-2600), one caller owning both
            // parcels and a resident target on the east one. The gap between
            // them is no parcel at all, so the exclusion the eject puts on the
            // parcel the target stands on (2612) has somewhere to send it, and
            // the move is what witnesses the arm ran past the parcel power.
            let caller = Uuid::from_u128(0x981_0011);
            let mut rects = crate::parcels::test_parcel_rects(&[
                ParcelRect {
                    min_x: 0,
                    min_y: 0,
                    max_x: 64,
                    max_y: REGION_SIZE[1] as i32,
                    owner: caller,
                    group: Uuid::nil(),
                    group_owned: false,
                    name: "West".to_owned(),
                },
                ParcelRect {
                    min_x: 128,
                    min_y: 0,
                    max_x: REGION_SIZE[0] as i32,
                    max_y: REGION_SIZE[1] as i32,
                    owner: caller,
                    group: Uuid::nil(),
                    group_owned: false,
                    name: "East".to_owned(),
                },
            ]);
            // The boxes the march reads. `test_parcel_rects` fills the cell
            // grid and no parcel's AABB, and
            // `nearest_point_along_direction`'s clip refuses a parcel whose box
            // was never computed, so the first run of this arm measured the
            // march answering null, the walk falling to the ultimate backup at
            // 6184-6191 and the target's `LastAllowed` — the origin here, the
            // rig never sets one — landing the eject at `[0, 0, 0]`.
            rects.update_geometry(None);
            scene.parcels = Some(Arc::new(rects));
            // The caller is a presence and nothing more: the arm reads it for
            // the alert's name and gives it no seat, so it is arrived and then
            // held the way a login pose is, which keeps the resume's one
            // placed seat the only thing a post pushes.
            arrive_in(&mut scene, caller, [32.0, 128.0, ground]);
            hold_for_arrival(scene.presences.get_mut(&caller).expect("the caller"));
            let before = scene.presences[&agent].pose.position;
            scene.apply_parcel_eject(caller, 0, agent, Some(&map));
            let moved = scene.presences[&agent].pose.position;
            assert!(
                (moved[0] - before[0]).abs() > 1.0,
                "the eject moved the target from {} to {}, past the parcel \
                 power and the exclusion of the parcel it stands on",
                before[0],
                moved[0]
            );
            assert!(
                (moved[2] - before[2]).abs() <= Q910_SETTLE,
                "and kept the centre it had, {} against {}",
                moved[2],
                before[2]
            );
            assert!(
                scene.presences[&agent].body.steps(),
                "the eject took no actor away on this side, so the body is \
                 still stepping and the resume has its seat"
            );
        }
    }

    // The physics comes back and the four legs run again. No viewer update runs
    // across them, so the animator is not stamped and reports nothing further:
    // what the resume carries is the one press the animator made before the
    // pause.
    scene.physics_enabled = true;
    let mut resumed = Vec::new();
    for _ in 0..Q981_FRAMES {
        resumed.push(q981_post(&physics, &mut scene, &map, agent));
    }
    (resumed, ground)
}

/// The assertion the seven dropping routes share: the press the animator made
/// before the pause reached no seat, and the avatar stayed on the ground it
/// stood on.
///
/// The first half is the pin's, read off the two halves of `AvatarJump`'s one
/// call: `_jumpLatched` (372) is set and `PushMovement` (245) forwards it on
/// every `SetCharacterMovement`, so a seat that was never latched pushes no
/// latch. The second half is the review's own reading, which is the rise: it
/// measured `26.050009` to `26.373093` at `+3.1085658` m/s on the first frame
/// after the resume, and a press that died made no rise at all.
fn q981_assert_no_rise(resumed: &[Q981Resumed], ground: f32, route: &str) {
    for (index, beat) in resumed.iter().enumerate() {
        assert!(
            !beat.latched,
            "{route}, beat {index}: the press wrote the seat's latch, the avatar \
             at {} m/s and {} m over the ground it stood at {ground}",
            beat.vz, beat.z
        );
        assert_eq!(
            beat.pushed,
            Some(false),
            "{route}, beat {index}: the push carried a latch the drain had \
             nothing to release"
        );
        assert!(
            beat.colliding,
            "{route}, beat {index}: the avatar left the ground on a press made \
             before the pause"
        );
        assert!(
            (beat.z - ground).abs() <= Q910_SETTLE,
            "{route}, beat {index}: the avatar rose to {} on the ground it \
             stood at {ground}",
            beat.z
        );
    }
}

/// Q981's fix round, the review's case: a press made before the pause outlives a
/// ground sit and a stand-up and launches on the resume.
///
/// The pin drops it twice over. `HandleAgentSitOnGround` (3950) takes the actor
/// away, so the `_jumpLatched` on it goes with it, and `StandUp` (3418) builds a
/// fresh actor whose latch starts false (`JoltCharacter.cs` 56). Ferroan keeps
/// the actor on a sit and stands the body up with `steps()` true again, so the
/// press it collected at the next post finds a seat still in the map and the
/// avatar rises from the ground the sit never moved.
#[test]
fn a_press_outlives_a_ground_sit_and_a_stand_up_across_a_pause() {
    let (resumed, ground) = q981_across_a_pause(0x981_0007, Q981Paused::GroundSit);
    q981_assert_no_rise(&resumed, ground, "the ground sit and the stand");
}

/// The same with a sit on a prim, which is the other two doors: the viewer's
/// `AgentSit` through `seat_avatar` and the sit ray through `seat_from_physics`,
/// both of which take the actor away at 3738 and 3817 and are stood up by
/// `StandUp` at 3418.
///
/// The flag is written here and not through either door because a door needs a
/// rezzed group with a sit target, which is Q629's and Q199a's subject and
/// already has its own tests (`a_sit_request_seats_the_avatar_and_answers_the_
/// viewer` and the `PhysicsSitResponse` cases). What this test adds is the press's
/// fate across the write both of them make.
#[test]
fn a_press_outlives_a_sit_on_a_prim_across_a_pause() {
    let (resumed, ground) = q981_across_a_pause(0x981_0008, Q981Paused::PrimSit);
    q981_assert_no_rise(&resumed, ground, "the sit on a prim and the stand");
}

/// The same across one teleport: `TeleportWithMomentum` (1885, 1888) destroys
/// and rebuilds the actor, and Ferroan stands that pair with `Body::clear_contact`
/// and `Body::drop_jump_press`, the arm's carry door writing the momentum 1889
/// gives beside them. The seat and its handle are kept, so the body is still
/// stepping when the resume runs. The pin's fresh actor has no latch, so the
/// press dies with the old one.
#[test]
fn a_press_outlives_a_teleport_across_a_pause() {
    let (resumed, ground) = q981_across_a_pause(0x981_0009, Q981Paused::Teleport);
    q981_assert_no_rise(&resumed, ground, "the teleport");
}

/// The control, and the one that makes the three above mean something: the same
/// avatar, the same press and the same pause with nothing done to it, so the
/// actor that received the press is the actor that drains it and the press is
/// kept.
///
/// What it launches at is the pinned recording and not a Ferroan round trip.
/// `fixtures/jolt-record/avatar-jump.txt` is the Jolt harness's run of
/// `Actor.AvatarJump` on the same flat ground at the same 25.0 m, and
/// [`AvatarJumpTests.cs`] 32-48 states the band its own peak rise has to fall
/// in: `v^2 / 2g` plus the sampling slack `g / 8 rate^2 + 1 mm`. The extra
/// [`Q910_SETTLE`] on both sides of the band is the arrival's own centimetre,
/// which `q981_run` reads back off `beats[launch - 1].z` and this test reads off
/// the arrival's answer.
#[test]
fn a_press_held_across_a_pause_launches_when_the_physics_comes_back() {
    const FIXTURE: &str = include_str!("../../../../../fixtures/jolt-record/avatar-jump.txt");
    let record = WalkRecord::parse(FIXTURE);
    assert_eq!(record.field("scenario"), "avatar-jump");
    assert_eq!(record.field("physics_rate_hz"), "0");
    assert_eq!(record.field("heartbeat"), "1/11");
    let speed = f32::from_bits(hex_bits(record.field("desc_jump_speed")));
    assert_eq!(
        speed.to_bits(),
        tuning().jump_speed.to_bits(),
        "the rig's own tuning is the speed the recording launched at"
    );

    let (resumed, ground) = q981_across_a_pause(0x981_000A, Q981Paused::Standing);
    assert_eq!(
        resumed[0].pushed,
        Some(true),
        "beat 0 of the resume: the press the animator made before the pause rode \
         the post's push, as `AvatarJump`'s own `PushMovement` does"
    );
    assert!(
        resumed[0].latched,
        "and wrote the seat's latch, the actor being the one that received it"
    );

    let launch = resumed
        .iter()
        .position(|beat| !beat.colliding)
        .expect("the avatar leaves the ground");
    assert_eq!(
        launch, 0,
        "the press launches on the first post after the resume"
    );
    // The launch speed is the recording's own first air sample's, as
    // `the_jump_key_lifts_the_avatar_off_the_ground` closes it: `AvatarJump`
    // latches, `StepCharacter` launches at `AvatarJumpSpeed` and the same
    // beat's gravity comes off it.
    let first_air = record
        .states
        .iter()
        .skip(1)
        .position(|state| !state.supported)
        .map(|offset| offset + 1)
        .expect("the recording leaves the ground");
    assert!(
        (resumed[launch].vz - record.states[first_air].velocity[2]).abs() < 0.001,
        "beat {launch} launches at {} against the recording's {}",
        resumed[launch].vz,
        record.states[first_air].velocity[2]
    );

    let land = resumed[launch..]
        .iter()
        .position(|beat| beat.colliding)
        .map(|offset| launch + offset)
        .expect("the avatar lands");
    let peak = resumed[launch..land]
        .iter()
        .map(|beat| beat.z)
        .fold(f32::MIN, f32::max);
    let rise = peak - ground;
    let beat_seconds = f64::from(FRAME_TIME);
    let rate = 1.0 / beat_seconds;
    let slack = f64::from(Q981_GRAVITY) / (8.0 * rate * rate) + 0.001 + f64::from(Q910_SETTLE);
    let analytic = f64::from(speed) * f64::from(speed) / (2.0 * f64::from(Q981_GRAVITY));
    assert!(
        f64::from(rise) >= analytic - slack
            && f64::from(rise) <= analytic + 0.001 + f64::from(Q910_SETTLE),
        "the rise {rise} is outside the band [{}, {}] the recording's own test \
         states for a launch speed of {speed}",
        analytic - slack,
        analytic + 0.001 + f64::from(Q910_SETTLE)
    );
    // `land` comes out of `resumed[launch..]`'s own `position`, so it is
    // already inside the run and `land < resumed.len()` witnesses nothing the
    // derivation does not carry. The claim worth making is the other one: the
    // flight ended with a beat left after it, so the peak above is the whole
    // flight and not a run that ran out in the air.
    assert!(
        land + 1 < resumed.len(),
        "the flight of {rise} m landed on beat {land} of {} with a beat left \
         after it",
        resumed.len()
    );
}

/// Q981's fix round, the third seat writer: a sit target, which is the seat the
/// engine's own answers with and the one `PrimSit`'s object-seat flag does not
/// reach. The pin takes the actor away at `HandleAgentSit` (3817) before it
/// writes the seat, and `Body::stand_up` gives the sitter back a new actor at
/// 3418.
///
/// What earns it a test of its own is that `Body::stand_up` clears no press:
/// `Animator::stand_up` sets the sit animation and the movement and leaves
/// `jump_press` alone, so the sit's clear is the only thing between the press
/// and the resume. `set_object_seat` and `set_sit` are the two halves of one
/// seat and the pin takes the actor away on both, at 3738 and 3817.
#[test]
fn a_press_outlives_a_sit_target_and_a_stand_up_across_a_pause() {
    let (resumed, ground) = q981_across_a_pause(0x981_000B, Q981Paused::SitTarget);
    q981_assert_no_rise(&resumed, ground, "the sit target and the stand");
}

/// The non-finite branch, the one route of the eight Ferroan answers differently
/// from the pin: `ScenePresence.cs` 2774-2791 takes the actor away around the
/// fix — `isphysical`, then `RemoveFromPhysicalScene` and
/// `AddToPhysicalScene(false)` — while Ferroan writes the centre back from
/// `last_finite` and keeps the flag, so the press goes at the branch instead.
///
/// The route is the poisoning and one beat: the branch is the first thing
/// `handle_movement` reads, and the arm's own assertion is what witnesses the
/// branch ran rather than the centre being repaired downstream by the resume's
/// write-back.
#[test]
fn a_press_outlives_a_non_finite_position_across_a_pause() {
    let (resumed, ground) = q981_across_a_pause(0x981_000C, Q981Paused::NonFinite);
    q981_assert_no_rise(&resumed, ground, "the non-finite position");
}

/// The child agent, the route the table names at 1791, and the one that runs
/// both doors: `Request::MakeChild` pairs `set_child(true)` with `remove_actor`
/// and the re-arrival that follows pairs `set_child(false)` with `add_actor`.
///
/// A route that runs both cannot say which one dropped the press, so this test
/// is the route as production runs it — the child flag closing `steps()` at one
/// end and the fresh actor at the other — and the two below are what separates
/// the doors.
#[test]
fn a_press_outlives_a_child_agent_and_a_re_arrival_across_a_pause() {
    let (resumed, ground) = q981_across_a_pause(0x981_000D, Q981Paused::ChildAgent);
    q981_assert_no_rise(&resumed, ground, "the child agent and the re-arrival");
}

/// The eighth writer, and the one of the eight the port stands with the
/// position write alone. `TeleportOnEject` (1901) destroys and rebuilds the
/// actor inside `ClientOnParcelEjectUser`, and 1901 and 1905 have no counterpart
/// here at all: the port keeps the seat and its handle, clears no contact and
/// carries no momentum, so the pose being the actor's read, the position write
/// is the whole of 1903 and `drop_jump_press` is the entire stand-in for a round
/// trip the pin really runs.
///
/// That is what earns the route a test of its own rather than a row in a table.
/// The seat is placed and the body is stepping at both ends, and the clear at
/// `frame/scene_parcel_freeze_eject.rs` 329 is the only thing between the press
/// and the resume's write. `Q981Paused::Teleport` leaves the body stepping too
/// and is the other route a deleted clear reddens on its own, but its stand-in
/// carries the momentum 1889 gives beside the clear and this one's is the clear
/// and nothing else. The arm's own assertions are what witness the eject ran at
/// all rather than having been refused at one of the port's four gates.
#[test]
fn a_press_outlives_a_parcel_eject_across_a_pause() {
    let (resumed, ground) = q981_across_a_pause(0x981_0010, Q981Paused::ParcelEject);
    q981_assert_no_rise(&resumed, ground, "the parcel eject");
}

/// The two doors, each on its own, which no route test can separate: every
/// production caller of one pairs it with the other. `Request::Arrive`'s hop
/// takes the actor away through `hold_for_arrival` and the arrival that follows
/// builds a fresh one through `arrive_at_rest`, and so does the child agent
/// route above, so a route that runs both leaves the press dropped by whichever
/// clear fires first and a deleted clear on the other invisible.
///
/// The witness that a press was there is `MOTION_JUMPING`, which `determine`
/// writes at the same two sites as the press, and the control that this exact
/// setup reports one is `a_finish_anim_press_reports_at_once_and_not_again`.
/// `take_jump_press` is the only reader and it consumes, so the door runs
/// between the two and the empty take is the answer.
#[test]
fn a_press_dies_at_the_door_that_takes_the_actor_away() {
    let (_physics, mut scene, agent, _map, _ground) = q981_press(0x981_000E);
    let avatar = scene.presences.get_mut(&agent).expect("the presence");
    hold_for_arrival(avatar);
    assert!(!avatar.body.has_actor(), "the door took the actor away");
    assert!(
        avatar.body.take_jump_press().is_none(),
        "and the press that belonged to the actor it took went with it"
    );
}

/// The other door, and the same argument: `hold_for_arrival` is the pin's
/// `RemoveFromPhysicalScene` and this is its `AddToPhysicalScene`, which builds
/// a fresh `CharacterVirtual` whose `_jumpLatched` starts false
/// (`JoltCharacter.cs` 56) whatever the animator still holds. The stored height
/// is zero, which takes the pin's 1.9 default as an arrival of no appearance
/// does.
#[test]
fn a_press_dies_at_the_door_that_builds_a_fresh_actor() {
    let (_physics, mut scene, agent, _map, _ground) = q981_press(0x981_000F);
    let avatar = scene.presences.get_mut(&agent).expect("the presence");
    arrive_at_rest(avatar, 0.0);
    assert!(
        avatar.body.steps(),
        "the door gave the presence a fresh actor"
    );
    assert!(
        avatar.body.take_jump_press().is_none(),
        "and the press that belonged to the actor it replaces died with it"
    );
}

/// The review's two traces of the fix round, which the eight routes above do not
/// reach. In all eight the press is still on the **animator** when the pause
/// runs, because the pause is the frame's own gate and no post collects it. In
/// both traces the press's post has already run: the seat holds the latch, and
/// the seat is the frame's record and not the presence's, so the actor the sit
/// takes away cannot take the latch with it.
///
/// What the two differ in is the one thing that decides whether the drain keeps
/// it. `jump_latch_after_drain`
/// (`crates/ferroan-physics/src/character.rs` 207) releases a latch when the
/// avatar is unsupported or climbing past `JUMP_RELEASE_VZ`, and keeps it when
/// the avatar is supported and slow, so a launch releases and anything else that
/// leaves the avatar supported keeps.
enum Q981Trace {
    /// **Trace A, the review's first**: "Switching to flight before the press's
    /// physics post left the avatar supported at 0 m/s vertically with the seat
    /// latch set." The avatar is flying when the accepting post reaches the
    /// worker, so `StepCharacter` takes the flying branch
    /// (`crates/ferroan-physics/src/native/avatar.rs` 3093) and never reads
    /// `jump_requested` (3152–3154): the step runs, nothing launches, the stick
    /// keeps it on the ground (3277, `!hovering && (flying || gz < 0)`), and the
    /// drain finds it supported at 0 m/s and keeps the latch.
    ///
    /// The flight is switched on **after** the press and not before it, which is
    /// the review's own order — "before the press's physics post" and not before
    /// the press — because the viewer update that carries Page Up recomputes the
    /// flag from `CONTROL_FLY` (`frame/motion.rs` 1421–1423) and a press update
    /// that does not carry it clears flight. Switched on before the press, the
    /// flag is gone by the post and the trace is the ordinary jump.
    Flight,
    /// **Trace B, the review's second**: "At a configured 11 Hz, a regular
    /// 0.0909 s heartbeat ran zero substeps after accepting the press." The step
    /// at 11 Hz is `1/11` s and the regular heartbeat is 9.09 µs short of one, so
    /// a ground beat that spends exactly one step and no carry leaves the
    /// accepting beat running none. Nothing steps the character, so nothing
    /// releases the latch and nothing launches — and the worker's own
    /// `jump_requested` is left set beside it, `StepCharacter` (3227) being the
    /// only thing that clears one.
    ///
    /// The rig has to spend its ground beat at one whole step and not at the
    /// regular heartbeat: at 11 Hz a regular first beat runs no step, grounds
    /// nothing, and the gate at `animation.rs` 1628 drops the press before it
    /// reaches the animator.
    NoStep,
}

/// One trace end to end: the accepting post, the actor number the sit and the
/// stand left, the resume, and the ground [`q981_press_at`] answered.
struct Q981TraceRun {
    /// The post that accepted the press.
    accept: Q981Resumed,
    /// `Body::jump_generation` after the stand — the number the sit and the
    /// stand drew, and the one the resume's push is stamped with.
    generation: u64,
    /// The beats after the resume.
    resumed: Vec<Q981Resumed>,
    /// The centre the arrival answered, which is the ground within
    /// [`Q910_SETTLE`].
    ground: f32,
}

/// How many beats the resume runs. Both traces measured the review's rise on the
/// first one — 26.373093 m at +3.1085658 m/s — and eight says a second did not
/// follow it.
const Q981_TRACE_FRAMES: u32 = 8;

/// [`Q981Trace`] run end to end on the real worker: the rig and the press, the
/// post that accepts it, a ground sit and a stand with the physics off, and the
/// resume.
///
/// The sit and the stand are [`Q981Paused::GroundSit`]'s two viewer updates, run
/// here rather than through [`q981_across_a_pause`] because that helper starts
/// from a press no post has collected and this one starts from a press that has.
fn q981_trace(agent_id: u128, trace: Q981Trace) -> Q981TraceRun {
    let (rate, ground) = match trace {
        Q981Trace::Flight => ("0", f64::from(FRAME_TIME)),
        Q981Trace::NoStep => ("11.0", 1.0 / 11.0),
    };
    let (physics, mut scene, agent, map, ground_z) =
        q981_press_at(agent_id, rate, ground, 1, false);
    // [`q981_press`] ran two beats, so the filter holds sequence 2 and `apply`
    // drops anything at or below it.
    let mut sequence = 3;

    if matches!(trace, Q981Trace::Flight) {
        scene
            .presences
            .get_mut(&agent)
            .expect("the presence")
            .body
            .set_flying(true);
        assert!(
            scene.presences[&agent].body.flying(),
            "the avatar is flying when the press's post reaches the worker"
        );
    }

    let accept = q981_post(&physics, &mut scene, &map, agent);

    // The physics goes off, and the sit and the stand run while no post can
    // collect, so both halves land inside one frame and `steps()` is true again
    // by the resume.
    scene.physics_enabled = false;
    inbound(
        &mut scene,
        agent,
        &update_at(
            Q981_FIRST_MS + 2 * Q981_BEAT_MS,
            sequence,
            CONTROL_SIT_ON_GROUND,
        ),
    );
    sequence += 1;
    assert!(
        scene.presences[&agent].body.is_sitting(),
        "the ground sit seated it"
    );
    inbound(
        &mut scene,
        agent,
        &update_at(Q981_FIRST_MS + 3 * Q981_BEAT_MS, sequence, CONTROL_STAND_UP),
    );
    assert!(
        !scene.presences[&agent].body.is_sitting(),
        "the stand stood it up"
    );
    assert!(
        scene.presences[&agent].body.steps(),
        "and gave it back a stepping body, so the seat is the one the resume \
         still pushes and the worker steps the one it replaces"
    );
    let generation = scene.presences[&agent].body.jump_generation();
    scene.physics_enabled = true;

    let mut resumed = Vec::new();
    for _ in 0..Q981_TRACE_FRAMES {
        resumed.push(q981_post(&physics, &mut scene, &map, agent));
    }
    Q981TraceRun {
        accept,
        generation,
        resumed,
        ground: ground_z,
    }
}

/// **Trace A.** A flight switched on after the press and before its post, then a
/// ground sit and a stand-up, then the resume.
///
/// The accept beat is the review's first sentence measured: the post ran a step,
/// carried the latch, launched nothing, and left the avatar supported at 0 m/s —
/// which is the condition `jump_latch_after_drain` keeps a latch under. The sit
/// then takes the actor away (`ScenePresence.cs` 3950) and the stand builds a
/// fresh one (3418), and the pin's latch dies with the object it hangs on
/// (`JoltCharacter.cs` 56, 372). Ferroan keeps the seat and its handle, so the
/// reconcile in `work_for` is what has to end the press, and the resume is the
/// beat that says whether it did.
#[test]
fn the_seat_latch_of_a_flown_press_does_not_relaunch_the_replacement_actor() {
    let run = q981_trace(0x981_0012, Q981Trace::Flight);
    assert_eq!(
        run.accept.pushed,
        Some(true),
        "the accepting post carried the press to the worker"
    );
    assert!(
        run.accept.latched,
        "and the seat still held the latch after the drain, because the avatar \
         was supported and not climbing"
    );
    assert!(
        run.accept.colliding,
        "the step ran and left the avatar on the ground: the flying branch never \
         reads the latch, so nothing launched"
    );
    assert!(
        run.accept.vz.abs() <= 0.5,
        "supported at {} m/s vertically, the review's own reading and inside the \
         0.5 m/s `JUMP_RELEASE_VZ` the drain releases above",
        run.accept.vz
    );
    assert!(
        (run.accept.z - run.ground).abs() <= Q910_SETTLE,
        "and it never left the ground it stood at {}",
        run.ground
    );
    assert!(
        run.generation > 0,
        "the sit and the stand drew a number above the arrival's own, so the \
         seat's stamp had somewhere to fall behind to"
    );

    q981_assert_no_rise(
        &run.resumed,
        run.ground,
        "the flight switch, the sit and the stand",
    );
    assert_eq!(
        run.resumed[0].pushed_generation,
        Some(run.generation),
        "the resume's push is stamped with the actor the stand left and not with \
         the one the latch was written under"
    );
}

/// **Trace B.** A configured 11 Hz, a regular 0.0909 s accept heartbeat that ran
/// zero substeps, then the same sit and stand-up.
///
/// Same assertion and a different cause: nothing ran, so nothing released the
/// latch and nothing launched, and the worker is left holding `jump_requested`
/// beside the seat. A test that cannot tell a zero-step beat from a stepping one
/// would pass on either, which is why [`Q981Resumed::steps`] is read first.
#[test]
fn the_seat_latch_of_a_zero_step_press_does_not_relaunch_the_replacement_actor() {
    let run = q981_trace(0x981_0013, Q981Trace::NoStep);
    assert_eq!(
        run.accept.steps, 0,
        "the regular heartbeat ran substeps at a configured 11 Hz, so this is the \
         ordinary jump and not the review's trace"
    );
    assert_eq!(
        run.accept.pushed,
        Some(true),
        "the accepting post carried the press to the worker, which took it and \
         stepped nothing on it"
    );
    assert!(
        run.accept.latched,
        "and the seat still held the latch after the drain, which read the ground \
         state the last step left and a velocity of {} m/s",
        run.accept.vz
    );
    assert!(
        run.accept.colliding,
        "the avatar is still on the ground it was put on, nothing having stepped"
    );
    assert!(
        (run.accept.z - run.ground).abs() <= Q910_SETTLE,
        "and it never left the ground it stood at {}",
        run.ground
    );
    assert!(
        run.generation > 0,
        "the sit and the stand drew a number above the arrival's own"
    );

    q981_assert_no_rise(
        &run.resumed,
        run.ground,
        "the zero-step heartbeat, the sit and the stand",
    );
    assert_eq!(
        run.resumed[0].pushed_generation,
        Some(run.generation),
        "the resume's push is stamped with the actor the stand left"
    );
}

/// The control the two traces need, and the half of the press's journey they
/// share with it: the same press on the same rig, with nothing switched on and no
/// pause run, still launches — and the drain still **releases** the latch when it
/// does.
///
/// `a_press_held_across_a_pause_launches_when_the_physics_comes_back` is this
/// control with a pause in it and the launch speed read off the recording. What
/// it adds is the release, which is the condition both traces turn on and the
/// half a reconcile that cleared every latch would pass as well: without it, a
/// fix that ended the press on every post rather than on the actor's change would
/// look like these two.
#[test]
fn the_uninterrupted_actor_still_launches_on_its_own_press() {
    let (physics, mut scene, agent, map, ground) = q981_press(0x981_0014);
    let accept = q981_post(&physics, &mut scene, &map, agent);
    assert_eq!(accept.steps, 1, "rate 0 spends one step per heartbeat");
    assert_eq!(
        accept.pushed,
        Some(true),
        "the press rode the post's push, as `AvatarJump`'s own `PushMovement` does"
    );
    assert!(
        accept.latched,
        "and wrote the seat's latch, the actor being the one that received it"
    );
    assert!(
        accept.vz > 2.0 && accept.vz < tuning().jump_speed,
        "the worker launched at {} m/s, the tuning's own {} with one step of \
         gravity off it",
        accept.vz,
        tuning().jump_speed
    );
    assert!(
        accept.z - ground > 0.2,
        "and it left the ground it stood at {ground}, rising to {}",
        accept.z
    );

    let second = q981_post(&physics, &mut scene, &map, agent);
    assert!(
        !second.latched,
        "the drain released the latch when the avatar left the ground climbing, \
         so the next post carries no press of the same actor's"
    );
    assert_eq!(
        second.pushed,
        Some(false),
        "and the push carried none, the actor being uninterrupted and the latch \
         released rather than stale"
    );
    assert!(
        second.z > accept.z,
        "the avatar is still on the way up: {} against {}",
        second.z,
        accept.z
    );
}

/// One replacement end to end on the real worker: the review's logout and login
/// under a single pause, with the seat and the worker's character both surviving
/// it, and a resume that carries no viewer input at all.
///
/// The pin disposes of the old actor at `ScenePresence.cs` 1289 and builds
/// another on arrival at 1633, and the jump latch lives on that actor
/// (`JoltCharacter.cs` 56). Ferroan's `Request::Remove` takes the presence and
/// nothing else — the seat is `work_for`'s to drop, and `work_for` is behind
/// `frame/run.rs` 735's gate — so the removal and the arrival both run while the
/// physics is off and the resume finds the old seat still placed under the new
/// presence. The returning arrival's own `create_at_arrival` is gated on
/// `physics_enabled` and so creates nothing beside it.
///
/// `sit_before` is [`q981_press_at`]'s and gives the review's two counter cases:
/// false leaves the actor that received the press at the number the arrival
/// built, true at the number the sit raised it to, which is above the one a
/// returning presence starts at.
struct Q981Return {
    /// The post that carried the press to the worker. At a configured 11 Hz that
    /// post runs no substep, so the worker takes the latch and steps nothing on
    /// it — the condition both cases need, and [`Q981Resumed::steps`] witnesses
    /// it rather than assuming it.
    accept: Q981Resumed,
    /// The number the actor that received the press held, which in the second
    /// case the sit and the stand drew above the one the arrival built.
    before: u64,
    /// The number the returning presence's actor holds. Drawn from the region's
    /// one counter ([`crate::motion::ActorSerials`]) and not from a count of its
    /// own, so it sits above `before` in both cases and the seat's latch has
    /// somewhere to fall behind to.
    after: u64,
    /// The beats of the resume, which carry no viewer input.
    resumed: Vec<Q981Resumed>,
    /// One Page Up on the returning presence and the post that carries it. The
    /// control leg, and the half of the fix a test that ended every press would
    /// pass: the comparison has to keep admitting the actor that is here now.
    pressed: Q981Resumed,
    /// The ground [`q981_press_at`] answered.
    ground: f32,
}

/// [`Q981Return`] run end to end. The rate, the beat and the ground beats are
/// [`Q981Trace::NoStep`]'s, because the review measured both cases at 11 Hz on a
/// heartbeat that ran zero substeps.
fn q981_return(agent_id: u128, sit_before: bool) -> Q981Return {
    use crate::frame::Request;
    let (physics, mut scene, agent, map, ground) =
        q981_press_at(agent_id, "11.0", 1.0 / 11.0, 1, sit_before);
    let accept = q981_post(&physics, &mut scene, &map, agent);
    let before = scene.presences[&agent].body.jump_generation();

    // The logout. The physics goes off first, which is the review's own order:
    // the departure and the arrival both run while no heartbeat can take the
    // seat away.
    scene.physics_enabled = false;
    let (reply, _leaving) = tokio::sync::oneshot::channel();
    assert!(
        answer(
            Request::Remove {
                agent,
                owner: None,
                reply,
            },
            &mut scene,
            Some(&map),
            &[],
            0,
            no_physics(),
            Some(&physics),
        ),
        "the departure was answered"
    );
    assert!(
        !scene.presences.contains_key(&agent),
        "the presence is gone, and the actor the press belonged to with it"
    );
    assert!(
        scene.characters[&agent].placed(),
        "and the seat waited for the physics heartbeat that could not run"
    );

    // The login: the same agent id, the same ground, under the same pause.
    q910_arrive(&physics, &mut scene, agent, &map, [128.0, 128.0, 0.0]);
    let after = scene.presences[&agent].body.jump_generation();
    assert!(
        scene.characters[&agent].placed(),
        "the returning presence found the seat the first session left and did \
         not build a second one beside it"
    );

    // The physics comes back and the four legs run again, with no viewer update
    // across them: what the resume carries is the latch the seat already held.
    scene.physics_enabled = true;
    let mut resumed = Vec::new();
    for _ in 0..Q981_TRACE_FRAMES {
        resumed.push(q981_post(&physics, &mut scene, &map, agent));
    }

    // The no-rise assertion, and ahead of the control leg rather than in the two
    // tests below. The control leg presses, and on the unfixed code the resume
    // has already launched the avatar by then: the press rides a body in the air,
    // `determine` returns at `animation.rs` 1603 before the press gate and the
    // animator keeps the state it was in, so the leg fails on an animation state
    // and the rise it stands for is never quoted. Run here the first beat that
    // launched is the one that says so, in both counter cases.
    let route = if sit_before {
        "the sit, the stand, the logout and the login"
    } else {
        "the logout and the login"
    };
    q981_assert_no_rise(&resumed, ground, route);

    // The control leg. The returning presence presses on its own and launches,
    // which is the same reading `the_uninterrupted_actor_still_launches_on_its_
    // own_press` takes of an actor nothing replaced. Sequence 1 rises on a Body
    // that has not been written to, the new presence's own filter holding zero.
    inbound(
        &mut scene,
        agent,
        &update_at(
            Q981_FIRST_MS + 4 * Q981_BEAT_MS,
            1,
            CONTROL_UP_POS | CONTROL_FINISH_ANIM,
        ),
    );
    assert_eq!(
        scene.presences[&agent].body.animator().state(),
        MOTION_JUMPING,
        "the returning presence takes the press"
    );
    let pressed = q981_post(&physics, &mut scene, &map, agent);
    Q981Return {
        accept,
        before,
        after,
        resumed,
        pressed,
        ground,
    }
}

/// **The review's first case.** A logout and a login for the same agent while
/// the physics is paused, with nothing done to the body in between: both
/// arrivals have the same actor number, the comparison at
/// [`crate::frame::character::work_for`] keeps the seat's latch and the first
/// resumed post sends jump. The review measured the new avatar at 26.383112 m
/// at +3.1084805 m/s.
///
/// The pin needs no number to tell the two apart. It disposes of the old actor
/// at `ScenePresence.cs` 1289 with the latch on it (`JoltCharacter.cs` 56) and
/// builds another on arrival at 1633, so the returning avatar's latch is a fresh
/// `false` whatever the previous session pressed. Ferroan keeps the seat and its
/// handle across the pause, and the presence's own counter starts again at the
/// number the arrival built — level with the one the seat's latch was written
/// under, so the reconcile has nowhere to fall behind to.
///
/// The fix moves the number out of the presence. The region's one counter
/// ([`crate::motion::ActorSerials`]) hands the returning arrival a number above
/// every one the region has given out, and the seat falls behind on its own.
#[test]
fn a_replacement_at_the_same_actor_number_does_not_launch_on_the_old_press() {
    let run = q981_return(0x981_0015, false);
    assert_eq!(
        run.accept.steps, 0,
        "the regular heartbeat ran substeps at a configured 11 Hz, so the press \
         reached the worker's latch and nothing released it"
    );
    assert_eq!(
        run.accept.pushed,
        Some(true),
        "the accepting post carried the press to the worker"
    );
    assert!(
        run.accept.latched,
        "and the seat held the latch after the drain"
    );
    assert!(
        run.before > 0,
        "the actor that received the press had a number to be compared against"
    );

    // [`q981_return`] ran [`q981_assert_no_rise`] over these beats ahead of the
    // control leg, for the reason its own comment gives: on the unfixed code the
    // resume launched the avatar and the leg below failed on an animation state
    // instead of on the rise.
    assert_eq!(
        run.resumed[0].pushed_generation,
        Some(run.after),
        "the resume's push is stamped with the returning actor's number"
    );
    assert!(
        run.after > run.before,
        "the returning presence took a number above the one the press belonged \
         to, {} against {}, so the seat's latch had somewhere to fall behind to",
        run.after,
        run.before
    );

    assert_eq!(
        run.pressed.pushed,
        Some(true),
        "the control leg: the returning presence's own press rides its own post"
    );
    assert_eq!(
        run.pressed.pushed_generation,
        Some(run.after),
        "stamped with the same number, which the worker's entry already holds \
         and so still admits"
    );
    assert!(
        run.pressed.vz > 2.0 && run.pressed.vz < tuning().jump_speed,
        "and it launches at {} m/s, the tuning's own {} with one step of gravity \
         off it: a replacement actor is not a dead one",
        run.pressed.vz,
        tuning().jump_speed
    );
    assert!(
        run.pressed.z - run.ground > 0.2,
        "and it leaves the ground it stands at {}, rising to {}",
        run.ground,
        run.pressed.z
    );
}

/// **The review's second case**, named for its own shape: the sit and the stand
/// before the original press drew the old actor's number above the one a
/// returning presence counts to from zero, so the resume sends a number *below*
/// the one the worker's entry holds and the worker refuses the movement at
/// `crates/ferroan-physics/src/native/avatar.rs` 1909 — before it overwrites the
/// `jump_requested` the zero-step accept beat left set at 1915. The review
/// measured the same height and speed as the first case.
///
/// This is the case the seat's own reconcile cannot see. The reconcile clears the
/// latch and brings the seat level, so the push carries no jump at all and the
/// seat reads clean; the stale latch is the worker's, behind a comparison the
/// returning presence's restart put it ahead of. The region's counter closes it
/// from the other side: the returning arrival draws above every number the region
/// has given out, the sit's included, so the push is not below the entry and is
/// not refused.
#[test]
fn a_replacement_below_the_old_actor_number_does_not_launch_either() {
    let run = q981_return(0x981_0016, true);
    assert_eq!(
        run.accept.steps, 0,
        "the same 11 Hz heartbeat that ran no substep on the press"
    );
    assert_eq!(
        run.accept.pushed,
        Some(true),
        "the accepting post carried the press to the worker"
    );
    assert!(
        run.accept.latched,
        "and the seat held the latch after the drain"
    );

    // [`q981_return`] ran [`q981_assert_no_rise`] over these beats ahead of the
    // control leg. Here the rise is the whole of the witness: the seat reads
    // clean and the worker still launched on a latch of its own.
    assert_eq!(
        run.resumed[0].pushed_generation,
        Some(run.after),
        "the resume's push is stamped with the returning actor's number"
    );
    assert!(
        run.after > run.before,
        "the returning presence drew a number above the one the sit left, {} \
         against {}, so the push is not below the worker's entry and is not \
         refused at `native/avatar.rs` 1909 with the latch still set",
        run.after,
        run.before
    );

    assert_eq!(
        run.pressed.pushed,
        Some(true),
        "the control leg: the returning presence's own press rides its own post"
    );
    assert!(
        run.pressed.vz > 2.0 && run.pressed.vz < tuning().jump_speed,
        "and it launches at {} m/s, so the refusal above was the stale latch and \
         not a character the replacement had put out of use",
        run.pressed.vz
    );
    assert!(
        run.pressed.z - run.ground > 0.2,
        "and it leaves the ground it stands at {}, rising to {}",
        run.ground,
        run.pressed.z
    );
}

// ---------------------------------------------------------------------------
// Q981: the independent review's one point. The immediate arrival leaves the
// worker's entry at the actor number zero holds while its seat already carries
// the actor's, so an old number's jump is admitted for a handle no movement has
// reached yet.
// ---------------------------------------------------------------------------

/// One movement posted on a list the frame did not build, which is the review's
/// probe: a jump for a handle, addressed at an actor number, before any
/// movement has run. The answer is the centre Z, the vertical velocity and the
/// substeps the post ran.
fn q981_inject(physics: &Physics, handle: u32, generation: u64) -> (f32, f32, i32) {
    let work = CharacterWork {
        movement: vec![CharacterMovement {
            handle,
            desired: [0.0, 0.0, 0.0],
            jump: true,
            flying: false,
            generation,
        }],
        ..CharacterWork::default()
    };
    let (_, answer) = physics
        .frame_tick_held_characters(f64::from(FRAME_TIME), Vec::new(), work)
        .expect("the injected post reaches the worker");
    assert!(
        answer.refused.is_empty(),
        "a movement the worker drops as an older one is not a refusal"
    );
    assert_eq!(answer.states.len(), 1, "one character answers the post");
    (
        answer.states[0].position[2],
        answer.states[0].linear_velocity[2],
        answer.steps_run,
    )
}

/// The settle the review's probe ran ahead of its injection: empty posts, no
/// movement and therefore no number written, until the character rests on the
/// ground. A jump fires only from walkable ground (`native/avatar.rs` 3184, the
/// pin's 4186), and a character the worker has just made has made no contact.
fn q981_settle(physics: &Physics) -> f32 {
    let mut z = 0.0;
    for _ in 0..Q981_REST {
        let (_, answer) = physics
            .frame_tick_held_characters(f64::from(FRAME_TIME), Vec::new(), CharacterWork::default())
            .expect("the settle post reaches the worker");
        assert!(answer.refused.is_empty());
        assert_eq!(answer.states.len(), 1, "one character answers the post");
        z = answer.states[0].position[2];
    }
    z
}

/// **The review's probe.** A returning arrival creates its worker character
/// through [`crate::frame::character::create_at_arrival`], the create the
/// heartbeat's moved earlier, and that create carried no actor number: the entry
/// the worker made started at zero while the seat beside it was stamped with the
/// returning actor's number. The review injected a generation-1 jump for that
/// handle before the first generation-2 movement, and the worker accepted it —
/// `1 < 0` is false — and launched the character at +3.7820857 m/s.
///
/// The number now rides the create (`Physics::add_scene_character_at`), so the
/// entry holds the actor's number from the moment it exists and the old jump is
/// dropped as the older post it is. The control leg is the other half: the same
/// handle, the same jump, addressed at the number the seat holds, still launches
/// — the comparison has to keep admitting the actor that is here now, which is
/// the half a test that refused every injection would pass.
///
/// The pin has no case to compare against, because it destroys the actor: the
/// latch lives on the `JoltCharacter` (`JoltCharacter.cs` 56) and
/// `RemoveFromPhysicalScene` (`ScenePresence.cs` 1821-1836) takes it with the
/// object, and `AddToPhysicalScene` builds another on arrival (1633). The rise
/// the review measured is the expectation here, and the launch speed is the
/// worker's own tuning as `the_uninterrupted_actor_still_launches_on_its_own_
/// press` reads it.
#[test]
fn an_immediate_arrival_starts_its_worker_entry_at_the_actor_number() {
    let (physics, mut scene, agent, map) = q910_rig(0x981_0020);
    let seat_at = [128.0, 128.0, 0.0];

    // The first session, under the pause the review's own regressions run: the
    // presence draws the region's first number, `create_at_arrival` is gated on
    // `physics_enabled` and so creates nothing, and no seat is held.
    let viewer = super::open_stored_viewer_with_flags(&mut scene, agent, Q910_LOGIN_FLAGS);
    let _ = viewer.take_avatar_packets(usize::MAX);
    scene.physics_enabled = false;
    let _ = q910_arrive(&physics, &mut scene, agent, &map, seat_at);
    q910_finish(&physics, &mut scene, &map);
    let first = scene.presences[&agent].body.jump_generation();

    // The departure. `Request::Remove` takes the presence and nothing else
    // (`frame.rs` 15494-15569), and with the physics off the seat is not the
    // heartbeat's to drop.
    use crate::frame::Request;
    let (reply, _leaving) = tokio::sync::oneshot::channel();
    assert!(
        answer(
            Request::Remove {
                agent,
                owner: None,
                reply,
            },
            &mut scene,
            Some(&map),
            &[],
            0,
            no_physics(),
            Some(&physics),
        ),
        "the departure was answered"
    );
    assert!(
        !scene.presences.contains_key(&agent),
        "the presence is gone"
    );
    assert!(
        scene.characters.is_empty(),
        "and the paused first session never seated it, so the returning arrival \
         has the create door in front of it"
    );

    // The returning arrival with the physics on: the door under test. The seat
    // map is empty, so `create_at_arrival` posts the create and the push.
    scene.physics_enabled = true;
    let _ = q910_arrive(&physics, &mut scene, agent, &map, seat_at);
    let after = scene.presences[&agent].body.jump_generation();
    assert!(
        after > first,
        "the returning presence drew a number above the one the first session \
         built, {} against {}, so the seat has somewhere to fall behind to",
        after,
        first
    );
    let seat = scene.characters[&agent];
    assert_eq!(
        seat.generation, after,
        "the seat is stamped with the returning actor's number"
    );
    let handle = seat.handle;

    // The settle, and then the probe's own injection one number below the seat.
    let ground = q981_settle(&physics);
    let (old_z, old_vz, old_steps) = q981_inject(&physics, handle, after - 1);
    assert!(
        old_steps >= 1,
        "the injected post ran a step, so the jump had somewhere to launch from"
    );
    assert!(
        old_vz.abs() < 1.0,
        "an old number's jump for a handle before the first movement is refused: \
         the worker launched at {} m/s and the seat's actor is at {}",
        old_vz,
        after
    );
    assert!(
        old_z - ground <= Q910_SETTLE,
        "and the character stayed on the ground it settled at {}, rising to {}",
        ground,
        old_z
    );

    // The control leg: the same handle and the same jump at the number the seat
    // holds. Level, not older, so it is admitted and launches.
    let (ctrl_z, ctrl_vz, _ctrl_steps) = q981_inject(&physics, handle, after);
    assert!(
        ctrl_vz > 2.0 && ctrl_vz < tuning().jump_speed,
        "the control leg launches at {} m/s, so the refusal above was the stale \
         number and not a character the arrival had put out of use",
        ctrl_vz
    );
    assert!(
        ctrl_z - ground > 0.2,
        "and it leaves the ground it settled at {}, rising to {}",
        ground,
        ctrl_z
    );
}
