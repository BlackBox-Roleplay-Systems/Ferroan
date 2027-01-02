// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q611 (P5.72a): the collision-sound behaviors the recording cannot reach.
//! The replay (`collision_sound_replay`) proves the recorded chain; these
//! tests drive the paths around it through the same entry point — the mute
//! gate on a presence (`SoundModule.TriggerCollisionSound` 248-249), the
//! sound-radius write-back (241), the nil-sound return (3134), the
//! dispatcher's started and land-start state with its empty-delivery clear
//! (3007-3008, 3021, 3036, 3056), an unknown prim, the state retirement with
//! the group, the attachment refusal (Q610 F1 on this caller), and the
//! live-frame wiring from P3.18a's dispatch through the inbound queue to the
//! packet, the group window included.
//!
//! Q842b3 (P4.20d2c) added the avatar door's parcel gate to this list
//! (`ScenePresence.ParcelAllowThisAvatarSounds` 250-273), the one branch of that
//! door the recording cannot reach at all: the oracle builds its presence with
//! `RuntimeHelpers.GetUninitializedObject`, so `parcelLock`'s field initializer
//! never ran and the property's own `catch` answers true — the gate stands open
//! for every probe of `case avatar-collision-sound`. The same row added the
//! public door's routing, which the recording cannot reach either: the pin has no
//! second caller, so nothing there records what `TerrainFrame::collision_sound`
//! does with a delivery whose flag says avatar.

use super::collision_sound_replay::AVATAR_LOCAL_ID;
use super::*;

use crate::collision_sounds::{PartSoundState, tick_mask};
use ferroan_physics::{Actor, ActorSets, ContactPhase, ContactReport, FrameInput};

/// The frozen clock the window tests hold (see the replay's `T0_MS`).
const T0_MS: i64 = 1_000_000;

/// The recording's terrain sound id: every row of `table terrain` in
/// `fixtures/jolt-file/collision/replay.txt` carries
/// `be7295c0-a158-11e1-b3dd-0807200c9a66`, and the pin's seven
/// `snd_Terrain*` constants are that one uuid (`CollisionSounds.cs`
/// 86-92) — no material reads a distinct terrain id, so the struck
/// part's material cannot pick the row. The expected id comes from the
/// recording rather than from the ported table the selection reads.
const RECORDED_TERRAIN_SOUND: Uuid = Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0807_200c_9a66);

/// One struck group (stone, type 0, physics, the recording's owner) and two
/// watchers at the contact point's side: the loud one never mutes, the quiet
/// one takes the mute argument. The clock is frozen at `T0_MS`.
fn watchers(muted: bool) -> (Scene, Uuid, Uuid, Arc<ViewerFeed>, Arc<ViewerFeed>) {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(0x6201);
    part.owner_id = Uuid::from_u128(0x6200);
    part.material = 0;
    part.flags |= crate::prim_flags::PHYSICS;
    part.group_position = [128.0, 128.0, 25.0];
    part.shape.pcode = 9;
    part.shape.scale = [1.0, 1.0, 1.0];
    let groups = vec![crate::ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts: vec![part],
    }];
    let mut scene = object_scene(groups, crate::culling::settings(false, false, 5000.0, 32.0));
    scene.region_handle = 4_398_046_513_152;
    *scene
        .collision_clock
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(T0_MS);
    let loud = Uuid::from_u128(0x6210);
    let quiet = Uuid::from_u128(0x6211);
    let loud_feed = open_stored_viewer(&mut scene, loud);
    let quiet_feed = open_stored_viewer(&mut scene, quiet);
    for agent in [loud, quiet] {
        scene.presences.insert(
            agent,
            Avatar::new(agent, pose_at([2.0, 3.0, 4.0]), false, serials()),
        );
    }
    if muted {
        set_mute(&mut scene, quiet, 0x80, 1);
    }
    (scene, loud, quiet, loud_feed, quiet_feed)
}

/// The struck part plus one partner (metal, type 0), the scene the object
/// colliders resolve in. One watcher, the clock frozen at `T0_MS`.
fn struck_and_partner() -> (Scene, Arc<ViewerFeed>) {
    let mut struck = crate::xml::blank_part();
    struck.uuid = Uuid::from_u128(0x6201);
    struck.owner_id = Uuid::from_u128(0x6200);
    struck.material = 0;
    struck.flags |= crate::prim_flags::PHYSICS;
    struck.group_position = [128.0, 128.0, 25.0];
    struck.shape.pcode = 9;
    struck.shape.scale = [1.0, 1.0, 1.0];
    let mut other = crate::xml::blank_part();
    other.uuid = Uuid::from_u128(0x6202);
    other.owner_id = Uuid::from_u128(0x6200);
    other.material = 1;
    other.flags |= crate::prim_flags::PHYSICS;
    other.group_position = [130.0, 128.0, 25.0];
    other.shape.pcode = 9;
    other.shape.scale = [1.0, 1.0, 1.0];
    let groups = vec![
        crate::ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![struck],
        },
        crate::ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![other],
        },
    ];
    let mut scene = object_scene(groups, crate::culling::settings(false, false, 5000.0, 32.0));
    scene.region_handle = 4_398_046_513_152;
    *scene
        .collision_clock
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(T0_MS);
    let agent = Uuid::from_u128(0x6210);
    let feed = open_stored_viewer(&mut scene, agent);
    scene.presences.insert(
        agent,
        Avatar::new(agent, pose_at([2.0, 3.0, 4.0]), false, serials()),
    );
    (scene, feed)
}

fn set_clock(scene: &Scene, now_ms: i64) {
    *scene
        .collision_clock
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(now_ms);
}

/// `ScenePresence.MuteCollisions` from an `AgentUpdate` flag: the movement
/// writer (`motion.rs` 988) is the pin's path, so the test drives it.
fn set_mute(scene: &mut Scene, agent: Uuid, flags: u8, sequence: u32) {
    let mut update = walking_update(1_000 + u64::from(sequence), sequence, 0);
    update.flags = flags;
    let avatar = scene.presences.get_mut(&agent).expect("the presence");
    let _ = avatar.body.apply(&update, 0, &mut avatar.pose);
}

fn contact(speed: f32, position: [f32; 3]) -> ferroan_physics::KeptContact {
    ferroan_physics::KeptContact {
        position,
        normal: [0.0, 0.0, 1.0],
        relative_speed: speed,
        feet: true,
    }
}

fn delivery(
    prim: u32,
    colliders: Vec<(u32, ferroan_physics::KeptContact)>,
) -> ferroan_physics::Delivery {
    ferroan_physics::Delivery {
        prim,
        colliders,
        avatar: false,
    }
}

/// `sounds_in` drains the feed, so a staged test accumulates the count it
/// has heard and answers the running total.
fn heard_total(total: &mut usize, feed: &ViewerFeed) -> usize {
    *total += sounds_in(feed).len();
    *total
}

/// 248-249: a presence with mute collisions receives nothing, before the
/// distance test — both watchers stand at the same pose inside the radius, so
/// the only difference between them is the flag. Unmuting and aging past both
/// windows reaches the same presence with the next send.
#[test]
fn a_presence_with_mute_collisions_receives_nothing_before_the_distance_test() {
    let (mut scene, _loud, quiet, loud_feed, quiet_feed) = watchers(true);
    let struck = scene.objects.groups[0].parts[0].local_id;
    let mut loud_heard = 0;

    scene.collision_sound(
        &delivery(struck, vec![(0, contact(4.0, [4.0, 5.0, 6.0]))]),
        None,
    );
    assert_eq!(
        heard_total(&mut loud_heard, &loud_feed),
        1,
        "the unmuted presence is served at full volume"
    );
    let quiet_first = sounds_in(&quiet_feed);
    assert!(
        quiet_first.is_empty(),
        "the muted presence receives nothing, distance aside"
    );

    // Clear the started state, unmute, and age past both windows: the next
    // terrain strike reaches the presence that now hears.
    scene.collision_sound(&delivery(struck, Vec::new()), None);
    set_mute(&mut scene, quiet, 0, 2);
    set_clock(&scene, T0_MS + 500);
    scene.collision_sound(
        &delivery(struck, vec![(0, contact(4.0, [1.0, 2.0, 3.0]))]),
        None,
    );
    assert_eq!(
        heard_total(&mut loud_heard, &loud_feed),
        2,
        "the loud presence hears it again"
    );
    let quiet_second = sounds_in(&quiet_feed);
    assert_eq!(
        quiet_second.len(),
        1,
        "the unmuted presence hears the next send"
    );
    let packet = &quiet_second[0];
    assert_eq!(
        packet.sound_id, RECORDED_TERRAIN_SOUND,
        "the terrain id the recording's table carries"
    );
    assert_eq!(f64::from(packet.gain).to_bits(), 0x3ff0_0000_0000_0000);
}

/// 241 and its write-back: the part's zero sound radius becomes `MaxDistance`
/// on the first send, read back through the same overlay the pin's part
/// carries (`SoundModule.cs` 195, 241).
#[test]
fn the_first_collision_send_writes_max_distance_as_the_part_sound_radius() {
    let (scene, _loud, _quiet, loud_feed, _quiet_feed) = watchers(false);
    let struck = scene.objects.groups[0].parts[0].local_id;
    assert_eq!(
        scene
            .objects
            .parts_of(struck)
            .expect("the part")
            .0
            .sound_radius,
        0.0,
        "every loader leaves SoundRadius at zero"
    );

    scene.collision_sound(
        &delivery(struck, vec![(0, contact(4.0, [4.0, 5.0, 6.0]))]),
        None,
    );
    let mut heard = 0;
    assert_eq!(heard_total(&mut heard, &loud_feed), 1, "the send played");
    assert_eq!(
        scene
            .objects
            .parts_of(struck)
            .expect("the part")
            .0
            .sound_radius,
        f64::from(crate::sound::DEFAULT_MAX_DISTANCE),
        "MaxDistance was written back"
    );
}

/// 3134: a nil sound id answers before the window and the stamp — the pin's
/// zero-sound return. No recorded path reaches it (the selection always
/// assigns an id), so the call drives it directly.
#[test]
fn a_nil_sound_id_sends_nothing_and_stamps_nothing() {
    let (scene, _loud, _quiet, loud_feed, quiet_feed) = watchers(false);
    let struck = scene.objects.groups[0].parts[0].local_id;
    scene.send_collision_sound(crate::collision_sounds::CollisionSend {
        receiver: struck,
        sound_id: Uuid::nil(),
        volume: 1.0,
        position: [4.0, 5.0, 6.0],
    });
    assert!(sounds_in(&loud_feed).is_empty());
    assert!(sounds_in(&quiet_feed).is_empty());
    assert_eq!(
        scene
            .objects
            .part_sound_state(struck)
            .last_col_sound_sent_time,
        None,
        "3134 answers before the stamp at 3150"
    );
}

/// 3007-3008, 3021, 3036, 3056: a collider in the last delivered update did
/// not start, the land start reads `m_lastLandCollide`, and an empty delivery
/// clears both. Each expected send is preceded by a clock age past the two
/// windows, so what gates is the started state and nothing else.
#[test]
fn a_repeated_collider_does_not_start_and_an_empty_delivery_clears_the_state() {
    let (scene, feed) = struck_and_partner();
    let struck = scene.objects.groups[0].parts[0].local_id;
    let partner = scene.objects.groups[1].parts[0].local_id;
    let mut heard = 0;

    // The first object contact starts: one send to the struck part.
    scene.collision_sound(
        &delivery(struck, vec![(partner, contact(4.0, [4.0, 5.0, 6.0]))]),
        None,
    );
    assert_eq!(
        heard_total(&mut heard, &feed),
        1,
        "the started contact plays"
    );
    let state = scene.objects.part_sound_state(struck);
    assert_eq!(
        state.last_colliders,
        vec![partner],
        "the delivered collider"
    );
    assert!(!state.last_land_collide, "no terrain in the update");

    // The same collider again: not started, no sound, the state unchanged.
    scene.collision_sound(
        &delivery(struck, vec![(partner, contact(4.0, [4.0, 5.0, 6.0]))]),
        None,
    );
    assert_eq!(
        heard_total(&mut heard, &feed),
        1,
        "the repeat does not start"
    );
    assert_eq!(
        scene.objects.part_sound_state(struck).last_colliders,
        vec![partner]
    );

    // The empty delivery clears the state (3007-3008) and sends nothing.
    scene.collision_sound(&delivery(struck, Vec::new()), None);
    let cleared = scene.objects.part_sound_state(struck);
    assert!(cleared.last_colliders.is_empty(), "the colliders cleared");
    assert!(!cleared.last_land_collide, "the land flag cleared");
    assert_eq!(heard_total(&mut heard, &feed), 1, "the clear sends nothing");

    // Aged past both windows, the cleared collider starts again.
    set_clock(&scene, T0_MS + 500);
    scene.collision_sound(
        &delivery(struck, vec![(partner, contact(4.0, [4.0, 5.0, 6.0]))]),
        None,
    );
    assert_eq!(
        heard_total(&mut heard, &feed),
        2,
        "the collider starts again"
    );

    // The terrain reads its own flag: started once, then held.
    set_clock(&scene, T0_MS + 1_000);
    scene.collision_sound(
        &delivery(struck, vec![(0, contact(4.0, [1.0, 2.0, 3.0]))]),
        None,
    );
    assert_eq!(heard_total(&mut heard, &feed), 3, "the land start plays");
    assert!(scene.objects.part_sound_state(struck).last_land_collide);
    scene.collision_sound(
        &delivery(struck, vec![(0, contact(4.0, [1.0, 2.0, 3.0]))]),
        None,
    );
    assert_eq!(
        heard_total(&mut heard, &feed),
        3,
        "the held land start does not play"
    );
}

/// The 2984 guard: an unknown prim resolves to nothing, and the delivery is
/// dropped without touching any state.
#[test]
fn a_delivery_for_an_unknown_prim_is_dropped_without_a_sound() {
    let (scene, _loud, _quiet, loud_feed, quiet_feed) = watchers(false);
    scene.collision_sound(
        &delivery(999, vec![(0, contact(4.0, [4.0, 5.0, 6.0]))]),
        None,
    );
    assert!(sounds_in(&loud_feed).is_empty());
    assert!(sounds_in(&quiet_feed).is_empty());
    assert_eq!(
        scene.objects.part_sound_state(999),
        PartSoundState::default(),
        "the unknown prim gained no state"
    );
}

/// `remove_group` retires the runtime state with the owner: the part's tick,
/// its started state and the group's stamp all go, and a late delivery for
/// the removed part is dropped, as the pin's `Scene == null` guard drops it.
#[test]
fn removing_a_group_retires_its_collision_sound_state() {
    let (scene, _loud, _quiet, loud_feed, _quiet_feed) = watchers(false);
    let struck = scene.objects.groups[0].parts[0].local_id;
    let mut heard = 0;
    scene.collision_sound(
        &delivery(struck, vec![(0, contact(4.0, [4.0, 5.0, 6.0]))]),
        None,
    );
    assert_eq!(heard_total(&mut heard, &loud_feed), 1, "the strike played");
    assert!(
        scene.objects.group_collision_stamp(struck).is_some(),
        "the strike stamped the group"
    );
    assert!(
        scene
            .objects
            .part_sound_state(struck)
            .last_col_sound_sent_time
            .is_some(),
        "the send stamped the part's tick"
    );
    assert!(scene.objects.part_sound_state(struck).last_land_collide);

    assert!(scene.objects.remove_group(struck), "the group leaves");
    assert_eq!(
        scene.objects.part_sound_state(struck),
        PartSoundState::default(),
        "the part's state retired with it"
    );
    assert!(
        scene.objects.group_collision_stamp(struck).is_none(),
        "the group's stamp retired with it"
    );
    assert!(scene.objects.parts_of(struck).is_none(), "the part is gone");

    scene.collision_sound(
        &delivery(struck, vec![(0, contact(4.0, [4.0, 5.0, 6.0]))]),
        None,
    );
    assert_eq!(
        heard_total(&mut heard, &loud_feed),
        1,
        "the removed part sends nothing"
    );
    assert_eq!(
        scene.objects.part_sound_state(struck),
        PartSoundState::default(),
        "the late delivery wrote no state"
    );
}

/// Q610 F1 on this caller: an attached part's wearer is not modelled, so the
/// pin's lookup finds no presence and returns without sending; the same guard
/// answers the collision path (230-235).
#[test]
fn an_attached_part_sends_no_collision_sound() {
    let (scene, agent, _quiet, loud_feed, quiet_feed) = watchers(false);
    let struck = scene.objects.groups[0].parts[0].local_id;
    assert!(
        scene.add_attachment(agent, struck, 4).is_some(),
        "the group seats on the presence"
    );
    scene.collision_sound(
        &delivery(struck, vec![(0, contact(4.0, [4.0, 5.0, 6.0]))]),
        None,
    );
    assert!(
        sounds_in(&loud_feed).is_empty(),
        "the attachment sends nothing"
    );
    assert!(sounds_in(&quiet_feed).is_empty());
}

/// The live wiring: P3.18a's dispatch answers one terrain contact for the
/// struck prim, the delivery rides the inbound queue to the frame thread, and
/// the root receives the packet with the terrain id, the part's identity and
/// the region's handle.
#[test]
fn a_dispatched_delivery_reaches_the_roots_as_a_triggered_sound() {
    let owner = Uuid::from_u128(0x6300);
    let mut group = box_group(0x6301, owner, [1.0, 2.0, 3.0]);
    // The pin's 123 guard: a part without the physics flag answers nothing.
    group.parts[0].flags |= crate::prim_flags::PHYSICS;
    let frame = TerrainFrame::with_objects(None, Arc::new(vec![group]), None).unwrap();
    let prim_id = frame.stored_groups()[0].parts[0].local_id;
    let root_uuid = frame.stored_groups()[0].parts[0].uuid;
    let agent = Uuid::from_u128(0x6302);
    let feed = attach(&frame, agent).1;
    login(&frame, agent, pose_at([2.0, 3.0, 4.0]));
    reuse(&frame, agent);
    frame
        .set_sound(100.0, 0x611_0000_0001, true)
        .unwrap()
        .blocking_wait()
        .unwrap();

    let mut sets = ActorSets::new();
    let output = sets.dispatch(&FrameInput {
        time: 1.0,
        merge_substeps: false,
        overflow: false,
        capacity: 2048,
        actors: vec![Actor {
            id: prim_id,
            subscribed: true,
            physical: true,
            awake: true,
            volume_detect: false,
            avatar: false,
        }],
        contacts: vec![ContactReport {
            phase: ContactPhase::Begin,
            child_a: prim_id,
            user_a: 0,
            child_b: 0,
            user_b: 0,
            body_a: true,
            body_b: false,
            point: [1.0, 2.0, 3.0],
            normal: [0.0, 0.0, 1.0],
            relative_speed: 4.0,
        }],
    });
    let struck = output
        .sends
        .iter()
        .find(|send| send.prim == prim_id)
        .expect("the struck prim is delivered");
    assert!(
        struck.colliders.iter().any(|(id, _)| *id == 0),
        "the terrain names collider 0"
    );
    // Only the struck side is posted: the seam is one delivery, and the test
    // reads one part's PhysicsCollision.
    frame.collision_sound(struck.clone()).unwrap();
    wait_frames(&frame, 2);

    let sounds = sounds_in(&feed);
    assert_eq!(sounds.len(), 1, "one packet from the dispatch");
    let packet = &sounds[0];
    assert_eq!(
        packet.sound_id, RECORDED_TERRAIN_SOUND,
        "the terrain id the recording's table carries"
    );
    assert_eq!(packet.owner_id, owner);
    assert_eq!(packet.object_id, root_uuid);
    assert_eq!(packet.parent_id, root_uuid);
    assert_eq!(packet.handle, 0x611_0000_0001);
    assert_eq!(packet.position, [1.0, 2.0, 3.0]);
    assert_eq!(packet.gain, 1.0, "4 m/s scales to full volume");
}

/// The group window on the live frame, isolated from the part's: the second
/// strike ages 250 ms — past the part's 200 ms window, inside the group's
/// 300 ms — and drops on the group's stamp. A third strike past both windows
/// plays. The clock cell is the test seam (`set_collision_clock_override`).
#[test]
fn the_group_window_drops_a_second_strike_inside_it_on_the_live_frame() {
    let owner = Uuid::from_u128(0x6400);
    let mut struck_group = box_group(0x6401, owner, [1.0, 2.0, 3.0]);
    let mut partner_group = box_group(0x6402, owner, [10.0, 12.0, 13.0]);
    // The pin's 123 guard, on both parts: the physics flag is what makes a
    // delivered delivery sound at all.
    struck_group.parts[0].flags |= crate::prim_flags::PHYSICS;
    partner_group.parts[0].flags |= crate::prim_flags::PHYSICS;
    let frame = TerrainFrame::with_objects(None, Arc::new(vec![struck_group, partner_group]), None)
        .unwrap();
    let prim_id = frame.stored_groups()[0].parts[0].local_id;
    let partner_id = frame.stored_groups()[1].parts[0].local_id;
    let agent = Uuid::from_u128(0x6403);
    let feed = attach(&frame, agent).1;
    login(&frame, agent, pose_at([2.0, 3.0, 4.0]));
    reuse(&frame, agent);
    frame
        .set_sound(100.0, 0x611_0000_0002, true)
        .unwrap()
        .blocking_wait()
        .unwrap();
    frame.set_collision_clock_override(Some(T0_MS));

    let actors = vec![
        Actor {
            id: prim_id,
            subscribed: true,
            physical: true,
            awake: true,
            volume_detect: false,
            avatar: false,
        },
        Actor {
            id: partner_id,
            subscribed: true,
            physical: true,
            awake: true,
            volume_detect: false,
            avatar: false,
        },
    ];
    let mut sets = ActorSets::new();
    let mut heard = 0;

    // The terrain strike at the frozen instant: one send, the group stamped.
    let terrain = sets.dispatch(&FrameInput {
        time: 1.0,
        merge_substeps: false,
        overflow: false,
        capacity: 2048,
        actors: vec![actors[0]],
        contacts: vec![ContactReport {
            phase: ContactPhase::Begin,
            child_a: prim_id,
            user_a: 0,
            child_b: 0,
            user_b: 0,
            body_a: true,
            body_b: false,
            point: [1.0, 2.0, 3.0],
            normal: [0.0, 0.0, 1.0],
            relative_speed: 4.0,
        }],
    });
    let first = terrain
        .sends
        .iter()
        .find(|send| send.prim == prim_id)
        .expect("the struck prim is delivered");
    frame.collision_sound(first.clone()).unwrap();
    wait_frames(&frame, 2);
    assert_eq!(heard_total(&mut heard, &feed), 1, "the first strike plays");

    // 250 ms later the object strike starts (a new collider), but the group's
    // 300 ms window holds it: the part's window would have passed.
    frame.set_collision_clock_override(Some(T0_MS + 250));
    let object = sets.dispatch(&FrameInput {
        time: 2.0,
        merge_substeps: false,
        overflow: false,
        capacity: 2048,
        actors: actors.clone(),
        contacts: vec![ContactReport {
            phase: ContactPhase::Begin,
            child_a: prim_id,
            user_a: prim_id,
            child_b: partner_id,
            user_b: partner_id,
            body_a: true,
            body_b: true,
            point: [4.0, 5.0, 6.0],
            normal: [0.0, 0.0, 1.0],
            relative_speed: 4.0,
        }],
    });
    let second = object
        .sends
        .iter()
        .find(|send| send.prim == prim_id)
        .expect("the struck prim is delivered");
    assert!(
        second.colliders.iter().any(|(id, _)| *id == partner_id),
        "the partner names the collider"
    );
    frame.collision_sound(second.clone()).unwrap();
    wait_frames(&frame, 2);
    assert_eq!(
        heard_total(&mut heard, &feed),
        1,
        "the group window drops the second strike"
    );

    // Past both windows the terrain strike plays again: the dropped update
    // never named terrain, so the land start is clean.
    frame.set_collision_clock_override(Some(T0_MS + 500));
    let third = sets.dispatch(&FrameInput {
        time: 3.0,
        merge_substeps: false,
        overflow: false,
        capacity: 2048,
        actors: vec![actors[0]],
        contacts: vec![ContactReport {
            phase: ContactPhase::Begin,
            child_a: prim_id,
            user_a: 0,
            child_b: 0,
            user_b: 0,
            body_a: true,
            body_b: false,
            point: [1.5, 2.5, 3.5],
            normal: [0.0, 0.0, 1.0],
            relative_speed: 4.0,
        }],
    });
    let third = third
        .sends
        .iter()
        .find(|send| send.prim == prim_id)
        .expect("the struck prim is delivered");
    frame.collision_sound(third.clone()).unwrap();
    wait_frames(&frame, 2);
    let third_sounds = sounds_in(&feed);
    assert_eq!(third_sounds.len(), 1, "the third strike plays");
    assert_eq!(third_sounds[0].sound_id, RECORDED_TERRAIN_SOUND);
    assert_eq!(heard, 1, "the running total before the third");
}

// --- Q842b3 (P4.20d2c): the avatar door's parcel gate -----------------------

/// One partner part and one avatar standing on a parcel map whose two
/// avatar-sound fields the caller picks. The clock is frozen at `T0_MS` and the
/// partner's send window is stamped a second before it, so a send this rig hears
/// came from the avatar door and was not held by the 200 ms window.
fn avatar_parcel_scene(any: bool, group: bool) -> (Scene, Arc<ViewerFeed>, Uuid) {
    avatar_parcel_scene_wearing(any, group, false)
}

/// The same rig with a second part seated on the avatar, so 7222's
/// `nattachments` is 1 and the gate's second test — not the first — is the one
/// under test. The worn part is a group of its own rooted at [`WORN_LOCAL_ID`],
/// which the allocator hands out after the struck part's; a linkset child would
/// seat the struck part's root instead, and the two colliders would be one.
fn avatar_parcel_scene_wearing(
    any: bool,
    group: bool,
    wearer: bool,
) -> (Scene, Arc<ViewerFeed>, Uuid) {
    avatar_parcel_scene_with_struck_sound(any, group, wearer, None)
}

/// The same rig with the struck part carrying a restored object's three saved
/// collision-sound fields — the uuid, the type the pin's setter derived from it
/// and the volume — as [`saved_collision_sound`] reads them. `None` leaves the
/// blank part's own nil, 0 and 0.0. The geometry, the material and the aged send
/// window are the rig's; nothing about the sound is.
fn avatar_parcel_scene_with_struck_sound(
    any: bool,
    group: bool,
    wearer: bool,
    sound: Option<(Uuid, i8, f32)>,
) -> (Scene, Arc<ViewerFeed>, Uuid) {
    let mut other = crate::xml::blank_part();
    other.uuid = Uuid::from_u128(0x6202);
    other.owner_id = Uuid::from_u128(0x6200);
    other.material = 0;
    other.flags |= crate::prim_flags::PHYSICS;
    other.group_position = [130.0, 128.0, 25.0];
    other.shape.pcode = 9;
    other.shape.scale = [1.0, 1.0, 1.0];
    if let Some((uuid, sound_type, volume)) = sound {
        other.collision_sound = uuid;
        other.collision_sound_type = sound_type;
        other.collision_sound_volume = volume;
    }
    let mut groups = vec![crate::ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts: vec![other],
    }];
    if wearer {
        let mut worn = crate::xml::blank_part();
        worn.uuid = Uuid::from_u128(0x6203);
        worn.owner_id = Uuid::from_u128(0x6200);
        worn.material = 0;
        worn.flags |= crate::prim_flags::PHYSICS;
        worn.group_position = [130.0, 132.0, 25.0];
        worn.shape.pcode = 9;
        worn.shape.scale = [1.0, 1.0, 1.0];
        groups.push(crate::ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![worn],
        });
    }
    // The avatar is not a part, so the groups take the ids from 2 up: the first
    // is the one the delivery names as its collider, the second the one seated
    // on the avatar, and neither is the seat the delivery resolves.
    let mut next_local_id = 2;
    let mut scene = object_scene_with(
        groups,
        crate::culling::settings(false, false, 5000.0, 32.0),
        move || {
            let id = next_local_id;
            next_local_id += 1;
            id
        },
    );
    scene.region_handle = 4_398_046_513_152;
    set_clock(&scene, T0_MS);
    // The pin stamps every part at construction (`SceneObjectPart.cs` 465) and
    // refuses inside 200 ms of that stamp, while Ferroan's starts `None` and
    // plays — the difference Q611 recorded and the replay never observes. This
    // rig installs the aged stamp the pin would carry, so the window is open and
    // cannot be what a disallowing parcel is being tested against.
    scene.objects.set_part_sound_state(
        2,
        PartSoundState {
            last_col_sound_sent_time: Some(tick_mask(T0_MS).wrapping_sub(1_000)),
            ..PartSoundState::default()
        },
    );

    // `Parcel::estate_land` (parcels.rs 218, its three avatar-sound fields at
    // 227-229) true, so the cover is the allowing side and the test turns two of
    // them off through the store's own replace path rather than by building a
    // `Parcel` by hand and hoping it matches.
    let map = crate::parcels::test_parcel_cover(Uuid::from_u128(0x6200), 0);
    let mut parcel = map.parcels()[0].clone();
    parcel.any_av_sounds = any;
    parcel.group_av_sounds = group;
    let local_id = parcel.local_id;
    let map = map
        .replaced(local_id, parcel)
        .expect("the parcel the cover handed out");
    assert!(
        map.at_metres(2.0, 3.0).is_some(),
        "the avatar stands on land"
    );
    scene.parcels = Some(Arc::new(map));

    let agent = Uuid::from_u128(0x6210);
    let feed = open_stored_viewer(&mut scene, agent);
    scene.presences.insert(
        agent,
        Avatar::new(agent, pose_at([2.0, 3.0, 4.0]), false, serials()),
    );
    scene.characters.insert(
        agent,
        crate::frame::character::CharacterSeat::asked(AVATAR_LOCAL_ID, [2.0, 3.0, 4.0], 0),
    );
    assert!(
        scene.objects.parts_of(AVATAR_LOCAL_ID).is_none(),
        "the avatar's local id names no part"
    );
    if wearer {
        let seated = scene
            .add_attachment(agent, WORN_LOCAL_ID, 0)
            .expect("the worn part seats on the presence");
        assert_eq!(
            seated,
            Uuid::from_u128(0x6203),
            "the seated root is the worn group's own, not the struck part's"
        );
        assert_eq!(
            scene.attachments_count(agent),
            1,
            "7222's nattachments, the count the gate reads"
        );
    }
    (scene, feed, agent)
}

/// The local id the worn group takes: the allocator hands the struck part 2 and
/// this the group after it, and the avatar's own seat is [`AVATAR_LOCAL_ID`].
const WORN_LOCAL_ID: u32 = 3;

/// Turns the rig's parcel back on between two deliveries: `AnyAVSounds` at the
/// one parcel [`crate::parcels::test_parcel_cover`] holds, through the store's
/// own replace path and not by building a `Parcel` by hand.
fn open_avatar_sounds(scene: &mut Scene) {
    let map = scene
        .parcels
        .as_ref()
        .expect("the rig installed a parcel map");
    let mut parcel = map.parcels()[0].clone();
    parcel.any_av_sounds = true;
    let local_id = parcel.local_id;
    let map = map
        .replaced(local_id, parcel)
        .expect("the parcel the cover handed out");
    scene.parcels = Some(Arc::new(map));
}

/// One loud contact through the avatar door: 8 m/s against the 3.2 m/s the pin
/// gates on, at a position the watcher can hear, on a part whose window is open.
fn loud_avatar_delivery() -> ferroan_physics::Delivery {
    let mut delivered = delivery(AVATAR_LOCAL_ID, vec![(2, contact(8.0, [4.0, 5.0, 6.0]))]);
    delivered.avatar = true;
    delivered
}

fn last_state(scene: &Scene, agent: Uuid) -> (Vec<u32>, bool) {
    let avatar = scene.presences.get(&agent).expect("the presence");
    (avatar.last_colliders.clone(), avatar.last_land_collide)
}

/// 7222-7224 is ahead of the pin's `try` *and* ahead of the state commit at
/// 7364-7365, and both halves are observable: a disallowing parcel sends nothing
/// and writes nothing, so the collider that struck inside it still reads as
/// started when the parcel allows sounds again. The allowing side is the stock
/// fixture — one send, and the collider in the committed list.
///
/// This rig wears nothing, so the gate's first test alone decides it;
/// [`a_wearer_on_a_quiet_parcel_remembers_the_contact_and_sends_nothing`] is the
/// second test's half.
///
/// `GroupAVSounds` alone does not open the gate: 264-272 needs
/// `IsGroupMember` of the parcel's group, `Parcel::estate_land` leaves that nil
/// (parcels.rs 232), and no viewer's login cache holds a nil group.
#[test]
fn a_parcel_that_disallows_avatar_sounds_sends_nothing_and_commits_nothing() {
    let (mut scene, feed, agent) = avatar_parcel_scene(true, true);
    scene.avatar_collision_update(&loud_avatar_delivery());
    assert_eq!(sounds_in(&feed).len(), 1, "AnyAVSounds allows the send");
    assert_eq!(
        last_state(&scene, agent),
        (vec![2], false),
        "the commit at 7364-7365 runs"
    );

    let (mut scene, feed, agent) = avatar_parcel_scene(false, false);
    scene.avatar_collision_update(&loud_avatar_delivery());
    assert!(
        sounds_in(&feed).is_empty(),
        "the parcel refuses the send before the list is built"
    );
    assert_eq!(
        last_state(&scene, agent),
        (Vec::new(), false),
        "the same return is ahead of 7364-7365, so nothing started"
    );

    let (mut scene, feed, _agent) = avatar_parcel_scene(false, true);
    scene.avatar_collision_update(&loud_avatar_delivery());
    assert!(
        sounds_in(&feed).is_empty(),
        "GroupAVSounds with no membership of the parcel's group does not allow"
    );
}

/// 7222-7224's second test, and the packet the first half of this row produced.
/// A quiet parcel returns only for an avatar wearing nothing: a wearer falls
/// through to 7226, the `else` at 7312-7328 walks the same contacts into the two
/// state fields with no sound list, and 7364-7365 commits them. So the contact
/// is remembered and plays nothing — and when the parcel opens the same contact
/// is no longer started (7292) and still plays nothing. Ferroan returned at the
/// gate for every quiet parcel, remembered no collider, and played the
/// continuing contact as a new impact the moment the parcel allowed sounds.
#[test]
fn a_wearer_on_a_quiet_parcel_remembers_the_contact_and_sends_nothing() {
    let (mut scene, feed, agent) = avatar_parcel_scene_wearing(false, false, true);

    scene.avatar_collision_update(&loud_avatar_delivery());
    assert!(
        sounds_in(&feed).is_empty(),
        "a quiet parcel plays nothing, worn or not: 7312-7328 builds no list"
    );
    assert_eq!(
        last_state(&scene, agent),
        (vec![2], false),
        "the silent walk commits what the sound walk would have"
    );

    open_avatar_sounds(&mut scene);
    scene.avatar_collision_update(&loud_avatar_delivery());
    assert!(
        sounds_in(&feed).is_empty(),
        "the remembered collider is not a new impact (7292)"
    );
    assert_eq!(
        last_state(&scene, agent),
        (vec![2], false),
        "the second delivery commits the same state"
    );
}

/// 7231-7252 belongs to a wearer on a quiet parcel too: the gate lets the wearer
/// through, the empty delivery finds state to clear and clears it. The return the
/// gate makes for a non-wearer stands ahead of both, and that half is the test
/// above.
#[test]
fn a_wearer_on_a_quiet_parcel_still_clears_its_state_on_an_empty_delivery() {
    let (mut scene, feed, agent) = avatar_parcel_scene_wearing(false, false, true);
    scene.avatar_collision_update(&loud_avatar_delivery());
    assert!(sounds_in(&feed).is_empty());
    assert_eq!(
        last_state(&scene, agent),
        (vec![2], false),
        "7364-7365 ran on the quiet delivery"
    );

    let mut empty = delivery(AVATAR_LOCAL_ID, Vec::new());
    empty.avatar = true;
    scene.avatar_collision_update(&empty);
    assert_eq!(
        last_state(&scene, agent),
        (Vec::new(), false),
        "7249-7250 clears a wearer's state inside a quiet parcel"
    );
}

// --- Q842b3 (P4.20d2c): the restored sound's derived type --------------------

/// The three collision-sound fields the pin's first recorded XML2 object saved,
/// read through [`crate::from_xml2`] — the reader the restore paths run — from
/// `fixtures/regionstore/objects-xml.json`, whose `<CollisionSound>` cell carries
/// `00000000-0000-0000-0000-0000000000bb` at volume 0.25.
///
/// `disabled` swaps that one cell for the pin's `invalidCollisionSoundUUID`
/// (`SceneObjectPart.cs` 1666), the cell a script-disabled part saves back. The
/// swap is this rig's own: the fixture carries no disabled sound, and the
/// recording's `type-minus-one-skipped` probe reaches the same cell by setting
/// the property the reader's derivation answers.
fn saved_collision_sound(disabled: bool) -> (Uuid, i8, f32) {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../fixtures/regionstore/objects-xml.json"
    ))
    .expect("the region store's XML fixture parses");
    let xml = fixture["groups"][0]["xml2"]
        .as_str()
        .expect("the first group carries XML2");
    let xml = if disabled {
        xml.replace(
            "00000000-0000-0000-0000-0000000000bb",
            "ffffffff-ffff-ffff-ffff-ffffffffffff",
        )
    } else {
        xml.to_string()
    };
    let group = crate::from_xml2(&xml).expect("the pin's recorded group reads");
    assert_eq!(group.parts.len(), 1, "one saved object, one part");
    let part = &group.parts[0];
    (
        part.collision_sound,
        part.collision_sound_type,
        part.collision_sound_volume,
    )
}

/// The restore paths assign the saved uuid through `SceneObjectPart`'s
/// `CollisionSound` property and so derive the type from it
/// (`SceneObjectSerializer.cs` 1128 for XML and OAR, `SQLiteSimulationData.cs`
/// 1870, `MySQLSimulationData.cs` 1198 and `PGSQLSimulationData.cs` 1422 for the
/// three databases; the setter at 1693-1712). Ferroan's readers kept the uuid and
/// left the type at the field initialiser, 0, so an avatar's door read a restored
/// selected sound as a default one and played the material row at the capped
/// curve instead. The pin plays the saved uuid at the part's own volume (292-293:
/// no speed gate, no scaling, no material row), which is what this hears.
#[test]
fn a_restored_selected_sound_plays_its_own_uuid_at_its_own_volume() {
    let saved = saved_collision_sound(false);
    assert_eq!(
        saved.0,
        Uuid::from_u128(0xbb),
        "the cell the fixture carries"
    );
    assert_eq!(saved.1, 1, "the setter derived the type from the uuid");
    assert_eq!(saved.2, 0.25, "and the volume beside it");

    let (mut scene, feed, agent) =
        avatar_parcel_scene_with_struck_sound(true, true, false, Some(saved));
    scene.avatar_collision_update(&loud_avatar_delivery());
    let heard = sounds_in(&feed);
    assert_eq!(heard.len(), 1, "292-293 plays the selected sound once");
    assert_eq!(heard[0].sound_id, Uuid::from_u128(0xbb));
    assert_eq!(
        heard[0].gain, 0.25,
        "the part's own volume, not the material curve"
    );
    assert_eq!(last_state(&scene, agent), (vec![2], false));
}

/// The same cell holding the pin's disabled uuid: the setter derives -1 and
/// 290-291 skips the part before any type arm reads it. Ferroan used to derive 0
/// and play the material row, so a sound a script disabled came back as a noise
/// the part never asked for.
#[test]
fn a_restored_disabled_sound_is_skipped_before_the_type_arms() {
    let saved = saved_collision_sound(true);
    assert_eq!(
        saved.0,
        crate::collision_sounds::INVALID_COLLISION_SOUND,
        "the swapped cell is the pin's disabled uuid"
    );
    assert_eq!(saved.1, -1, "the setter derived the type from the uuid");

    let (mut scene, feed, _agent) =
        avatar_parcel_scene_with_struck_sound(true, true, false, Some(saved));
    scene.avatar_collision_update(&loud_avatar_delivery());
    assert!(
        sounds_in(&feed).is_empty(),
        "290-291 refuses a part whose sounds a script disabled"
    );
}

// --- Q842b3 (P4.20d2c): the public door's routing ---------------------------

/// [`TerrainFrame::collision_sound`] is the delivery dispatch's second caller and
/// the only one a caller outside the frame can reach. Before Q842b3 its inbound
/// arm called [`Scene::collision_sound`] whatever the delivery's flag said, so an
/// avatar-flagged delivery posted through it was read as a part whose local id is
/// the avatar's — an id that names no part — and dropped in silence, with no
/// diagnostic and no sound. The frame's own drain has always routed on the flag,
/// so the two callers disagreed and only one of them could hear an avatar.
///
/// Both halves are here because only the pair tells a routing apart from either
/// door standing alone: the delivery whose flag is cleared names an id that is no
/// part's and must be silent, and the same delivery with the flag set names the
/// seat and must be heard.
///
/// The silent half runs first, and the order carries weight. The struck part's
/// 200 ms send window is unstamped until something actually sends through it, so a
/// frame that always took the avatar door sends here and reddens; did the heard
/// half run first, that frame would stamp the window on the way past and the
/// silent half would then pass on the window alone, and the pair would witness
/// nothing at all about the routing. A frame that always took the prim door fails
/// the heard half in either order.
///
/// The seat's local id is the region's one counter's next draw and the counter
/// lives on the frame thread, so the test seeds it after the viewer's own draw
/// and before the login: [`TerrainFrame::seed_local_ids`] puts the counter at
/// 720000 and the seat the reconcile asks for on the first tick after the login
/// carries 720001. A frame that drew an id between the seed and the seat answers
/// no sound at all here — the failure this test exists to show rather than hide —
/// and the seed is a literal and not `first_local_id`, whose time-based base
/// moves every run. The frame opens through the region's own ini door because
/// that is the one door whose pose owner runs the character leg, and the leg is
/// what asks for the seat at all (D38's stand-in never does).
///
/// The sound is the recording's flesh-against-stone row, `table flesh`'s first
/// cell and the `flesh-row-stone` probe's own send, at the 0.2 the avatar door's
/// cap leaves an 8 m/s contact with.
#[test]
fn the_public_door_routes_on_the_delivery_flag() {
    let owner = Uuid::from_u128(0x6500);
    let mut group = box_group(0x6501, owner, [130.0, 128.0, 25.0]);
    // Stone, so the avatar door's fixed flesh row reads `m_PartPart[28]`. The
    // physics flag is the prim door's 123 guard and this door has no such guard,
    // so the part is left without one: a frame that grew one here would fail this
    // test rather than pass it for the wrong reason.
    group.parts[0].material = 0;
    let frame = TerrainFrame::with_region_ini(
        None,
        Some(crate::parcels::test_parcel_cover(owner, 0)),
        Arc::new(vec![group]),
        None,
        crate::PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        crate::frame::default_jolt_config().expect("the rig's config"),
    )
    .expect("the region's ini door opens");
    let collider = frame.stored_groups()[0].parts[0].local_id;
    let agent = Uuid::from_u128(0x6502);
    let feed = attach(&frame, agent).1;
    // The viewer's own draw, so the seed below is the seat's and not the
    // viewer's.
    frame.seed_local_ids(720000);
    login(&frame, agent, pose_at([2.0, 3.0, 4.0]));
    reuse(&frame, agent);
    frame
        .set_sound(100.0, 0x611_0000_0003, true)
        .unwrap()
        .blocking_wait()
        .unwrap();
    // The seat is asked for on the first tick after the login.
    wait_frames(&frame, 3);

    const AVATAR_SEAT: u32 = 720001;

    // The flag cleared first, while the part's send window is still unstamped. The
    // id names no part, so the prim door's 2984 guard returns and nothing is
    // heard, and `Scene::collision_sound` takes `&self` and returns before it
    // touches any state, so this half leaves nothing for the one after it.
    let mut quiet = delivery(AVATAR_SEAT, vec![(collider, contact(8.0, [4.0, 5.0, 6.0]))]);
    quiet.avatar = false;
    frame.collision_sound(quiet).unwrap();
    wait_frames(&frame, 2);
    assert!(
        sounds_in(&feed).is_empty(),
        "the prim-flagged delivery names no part and sends nothing"
    );

    // The same delivery with the flag set: it names the seat, the seat answers, and
    // the flesh row against the struck part's stone goes out.
    let mut loud = delivery(AVATAR_SEAT, vec![(collider, contact(8.0, [4.0, 5.0, 6.0]))]);
    loud.avatar = true;
    frame.collision_sound(loud).unwrap();
    wait_frames(&frame, 2);

    let heard = sounds_in(&feed);
    assert_eq!(
        heard.len(),
        1,
        "the avatar-flagged delivery was heard through the public door, so the \
         arm routed it on the flag and the seat answered {AVATAR_SEAT}"
    );
    assert_eq!(
        heard[0].sound_id,
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0800_204c_9a66),
        "the flesh row against the struck part's stone"
    );
    assert_eq!(heard[0].owner_id, owner, "the struck part's owner");
    assert_eq!(heard[0].handle, 0x611_0000_0003, "the region's handle");
    assert_eq!(heard[0].position, [4.0, 5.0, 6.0], "the contact's position");
    assert_eq!(
        heard[0].gain, 0.2,
        "the avatar door's cap, before any volmod"
    );
}
