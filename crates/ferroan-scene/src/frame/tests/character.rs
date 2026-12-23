// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q153c: the pose owner, the reconcile, the feed and the answer.
//!
//! The owner's table is the row's first claim — the region's ini and only the
//! region's ini throws the switch, so D38's stand-in stays the default for every
//! frame a rig opens — and the four seams the row names are the four ways
//! `Body::steps` turns false. The exclusivity claim is the Z snap
//! `walk::integrate` makes: a presence with no map and no velocity lands on
//! `AVATAR_SIZE_Z` when the stand-in writes it and stays where the character
//! wrote it when the stand-in does not, so one test can show both halves.

use uuid::Uuid;

use super::{
    FRAME_TIME, REGION_SIZE, Scene, arrive_in, bare_scene, default_jolt_config, flat_map,
    hand_to_physics, object_scene, step_avatars, sync_prim_bodies, take_physics_heartbeat, tick,
};
use crate::frame::character::{
    CharacterSeat, PoseOwner, acknowledge, apply, arrival_centre, forget_unplaced, heartbeat_work,
    region_extent, state_is_usable, work_for, work_is_idle,
};
use crate::motion::{CONTROL_AT_POS, CONTROL_FLY, MotionUpdate, clock_ms};
use ferroan_config::Config;
use ferroan_physics::{
    AvatarTuning, CharacterAnswer, CharacterOp, CharacterRefusal, DEFAULT_AVATAR_SIZE, Intent,
    JoltConfig, Physics, REQUEST_QUEUE, Refusal, SceneCharacterState, desired_velocity,
    stand_half_for,
};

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

/// One drained state, as the worker's `BuildCharacterState` fills it.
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
        },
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
    inbound(scene, agent, &update_at(now_ms, sequence, CONTROL_AT_POS));
}

/// The owner is the region's ini and nothing else (Q153c, D38).
#[test]
fn the_owner_is_the_regions_ini_and_only_the_regions_ini() {
    let jolt = Config::parse("[Startup]\nphysics = Jolt\n").expect("the ini parses");
    let other = Config::parse("[Startup]\nphysics = ubODE\n").expect("the ini parses");
    let absent = Config::default();
    assert_eq!(
        PoseOwner::resolve(true, &jolt),
        PoseOwner::Characters,
        "the operator's ini naming Jolt selects the characters"
    );
    assert_eq!(
        PoseOwner::resolve(true, &other),
        PoseOwner::StandIn,
        "a value that is not exactly Jolt leaves the stand-in, as D110 says"
    );
    assert_eq!(
        PoseOwner::resolve(true, &absent),
        PoseOwner::StandIn,
        "no key leaves the stand-in"
    );
    assert_eq!(
        PoseOwner::resolve(false, &jolt),
        PoseOwner::StandIn,
        "a config that is not the region's ini does not throw the switch"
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
    assert_eq!(PoseOwner::resolve(false, &config), PoseOwner::StandIn);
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
        },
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
        },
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
    let desc = &work.create[0];
    assert_eq!(desc.user_data, scene.characters[&agent].local_id);
    assert_eq!(desc.jump_speed, tuning().jump_speed);
    assert!(!desc.wants_contact_events, "not subscribed at construction");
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
    assert!(CharacterSeat::asked(4).handle == 0, "the sentinel is zero");
}

/// The same seam's second frame, which pins the one-frame intent gap the pin
/// does not have. The create post carries no movement, because the seat is
/// `asked` and has no handle until the worker answers; the post after it carries
/// the placed seat's push. The pin pushes the initial intent inside the create
/// itself — `JoltCharacter.cs` 173-174, and 105-180 whole is byte-identical at
/// Pin9 and Pin10 — so its frame 1 already holds flying and desired, and
/// `CreateAvatar` then applies the caller's arrival velocity through
/// `SetMomentum` (`JoltScene.cs` 1192-1194 at Pin10, 1093-1095 at Pin9, the
/// same three lines in the same order). Ferroan's descriptor carries neither, so
/// its first intent is one post later. [`work_for`]'s own comment carries the
/// measurement; this is the test that notices either half changing.
#[test]
fn a_created_character_takes_its_intent_on_the_next_post() {
    let agent = Uuid::from_u128(25);
    let mut scene = character_scene(agent, [10.0, 20.0, 30.0]);
    walk(&mut scene, agent);

    let asked = work_for(tuning(), &mut scene, None);
    assert_eq!(asked.create.len(), 1, "the arrival is created");
    assert!(
        asked.movement.is_empty(),
        "the create post carries no push: the seat has no handle until the \
         worker answers, so there is nothing to push to"
    );
    let local_id = scene.characters[&agent].local_id;
    answer_created(&mut scene, agent, local_id, 7);

    let next = work_for(tuning(), &mut scene, None);
    assert!(next.create.is_empty(), "one presence, one create");
    assert_eq!(
        next.movement.len(),
        1,
        "the placed seat takes its intent on the next post, a frame after the \
         create the pin would have pushed inside"
    );
    assert_eq!(next.movement[0].handle, 7);
    assert_ne!(
        next.movement[0].desired, [0.0; 3],
        "the walk the presence asked for is the intent the pin pushed on frame 1"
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
    assert!(!pushed.jump, "nothing in Ferroan presses AvatarJump yet");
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
    let config = Config::parse("[Startup]\nphysics = Jolt\n[Jolt]\nAvatarJumpSpeed = 7.5\nAvatarWalkSpeedFactor = 1.25\nAvatarRunSpeedFactor = 2.5\nAvatarFlySpeedFactor = 3.75\nAvatarFlyDownSpeedFactor = 4.25\n").expect("the region's ini parses");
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
        },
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
        },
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
        },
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
/// The deadline is waited out on the clock [`apply`] reads rather than faked,
/// because `apply` stamps `now` itself from `clock_ms(Instant::now())` and a
/// synthetic `now_ms` would put the deadline in the future of a test binary that
/// has run for less than the hold. The bound turns a clock that never moves into
/// a failure instead of a hung suite.
///
/// The state answered with is moving, which is what makes the assertions below
/// witnesses: the loop writes that velocity into the pose and into the body, so
/// a leg without the stop leaves both non-zero. `target_velocity` is the purest
/// of the three, because no write in the loop touches it and the only thing that
/// can zero it here is the stop itself.
#[test]
fn the_character_leg_runs_the_delayed_stop_the_stand_in_leg_runs() {
    use std::time::{Duration, Instant};

    let agent = Uuid::from_u128(24);
    let mut scene = character_scene(agent, [10.0, 20.0, 30.0]);
    let local_id = place(&mut scene, agent, 7);

    let stamped = clock_ms(Instant::now());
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

    let limit = Instant::now() + Duration::from_secs(10);
    while i64::try_from(clock_ms(Instant::now())).unwrap_or(i64::MAX) <= deadline {
        assert!(
            Instant::now() < limit,
            "the scene's clock never passed the delayed stop's deadline {deadline}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }

    apply(
        &mut scene,
        &CharacterAnswer {
            created: Vec::new(),
            refused: Vec::new(),
            states: vec![state(local_id, [12.0, 20.0, 30.0], [2.0, 0.0, 0.0], true)],
        },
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

/// The exclusivity claim, in both halves. A presence that holds a seat had its
/// pose written from the worker's drain, and the tick's stand-in leg must not
/// overwrite it; a presence that holds no seat is the stand-in's, and the same
/// call does move it, so the first assertion is not passing because the
/// stand-in never runs.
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
        },
    );
    let written = scene.presences[&agent].pose.position;
    assert_eq!(written, [10.0, 20.0, 7.5], "the character wrote the pose");
    // The tick runs on the same frame the heartbeat answered.
    step_avatars(&mut scene.presences, None, &scene.characters);
    assert_eq!(
        scene.presences[&agent].pose.position, written,
        "the stand-in overwrote the character's pose: both writers ran on one \
         presence, which is what this row exists to prevent"
    );
    // The other half. With no seat the same call snaps Z to the stand-in's
    // ground, `terrain + AVATAR_SIZE_Z` with no map, so the assertion above is
    // not passing because the stand-in never runs at all.
    let mut alone = character_scene(agent, [10.0, 20.0, 30.0]);
    assert!(alone.characters.is_empty());
    step_avatars(&mut alone.presences, None, &alone.characters);
    assert_eq!(
        alone.presences[&agent].pose.position[2],
        crate::walk::AVATAR_SIZE_Z,
        "with no seat the stand-in writes, and the ground snap is its mark"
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
        work.create[0].user_data, local_id,
        "the descriptor carries the id the refusal has to name"
    );
    work.create[0].position = [f32::NAN, 20.0, 30.0];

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

    apply(&mut scene, &answer);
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
    step_avatars(&mut scene.presences, None, &scene.characters);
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
/// (`crates/ferroan-scene/src/frame/run.rs` 306-342: `drain_inbound`,
/// `hand_to_physics`, `take_physics_heartbeat` under `scene.physics_enabled`,
/// then `tick`), with the last three driven by hand. The frame *thread* is not
/// driven because its own loop needs an attached viewer and a bot's pose is not
/// this row's subject, and the pose owner is set rather than resolved because
/// [`PoseOwner::resolve`] is the unit's claim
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

    let config = Config::parse("[Startup]\nphysics = Jolt\n[Jolt]\nPhysicsStepRate = 0\n").unwrap();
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
    step_avatars(&mut scene.presences, map.as_ref(), &scene.characters);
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

/// The door's own answer, read back off the handle. Every other test in this
/// module sets `pose_owner` by hand or calls [`PoseOwner::resolve`] with a bool
/// of its own, so none of them can see the two doors that hand `open_scene` its
/// `region_ini`: the region binary calls [`TerrainFrame::with_region_ini`]
/// (`crates/ferroan-region/src/main.rs` 971), and every other door — including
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
