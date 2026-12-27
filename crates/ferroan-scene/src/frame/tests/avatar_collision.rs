// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The avatar door of the frame's collision drain (Q842b2), over a real Jolt
//! worker and the real post, not over a hand-built delivery.

use super::{
    FRAME_TIME, REGION_SIZE, Scene, arrive_in, hand_to_physics, object_scene, sync_prim_bodies,
    take_physics_heartbeat, tick,
};
use crate::frame::character::{PoseOwner, region_extent};
use crate::height::Heightmap;
use ferroan_config::Config;
use ferroan_physics::Physics;
use uuid::Uuid;

/// The level terrain every cell of the region carries, so the only two supports
/// an avatar can find are the terrain and the platform below.
const TERRAIN: f32 = 25.0;
/// Full extents and centre of the rezzed platform, as the part's shape reads
/// them: 10 × 10 × 0.3 m, so its top is 0.3 m above the terrain. It carries a
/// local id of its own, which is what the avatar's delivery names as a collider
/// and what the terrain, whose user data is zero, cannot.
const PLATFORM: ([f32; 3], [f32; 3]) = ([5.0, 5.0, 0.15], [104.0, 128.0, 25.15]);
/// The X of a column with no prim in it, well clear of the platform's edge, so
/// an avatar moved there rests on the terrain and on nothing else.
const BARE_X: f32 = 130.0;
/// Frames a fall is given. The arrival is 3 m above its support and covers the
/// gap in a handful of frames; the budget is what a stalled worker costs before
/// the test says so rather than before the region ends.
const SETTLE: u32 = 240;
/// Frames the empty update is given. The avatar is above every support when it
/// is asked for, and the budget is deliberately short: the worker sends an
/// empty update on the one frame after contact stops and nothing after it, so a
/// long wait would only let the avatar fall back onto a support and dirty the
/// state the assertion is reading.
const CLEAR: u32 = 4;

/// One part, physics on, at [`PLATFORM`]. A rezzed group rather than a held
/// box: a held box is not a placed part and its body carries no user data, so
/// the contact it answers with would read as terrain and the avatar's collider
/// list would stay empty no matter what the drain did.
fn platform_group() -> crate::ObjectGroup {
    let (half, centre) = PLATFORM;
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(0x842b_0010);
    part.name = "Platform".to_owned();
    part.owner_id = Uuid::from_u128(0x842b_0011);
    part.flags |= crate::prim_flags::PHYSICS;
    part.group_position = centre;
    part.shape.scale = [half[0] * 2.0, half[1] * 2.0, half[2] * 2.0];
    part.shape.profile_curve = 1;
    part.shape.path_curve = 16;
    part.shape.path_scale_x = 100;
    part.shape.path_scale_y = 100;
    crate::ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts: vec![part],
    }
}

/// The rig: a worker over flat terrain, the scene's map over the same cells, one
/// rezzed platform and one presence arrived 3 m above it, handed to the worker.
fn rig() -> (Physics, Scene, Uuid, Heightmap) {
    let config =
        Config::parse("[Startup]\nphysics = Jolt\n[Jolt]\nPhysicsStepRate = 0\n").expect("ini");
    let physics = Physics::start(&config, FRAME_TIME).expect("the worker");
    let cells = vec![TERRAIN; (REGION_SIZE[0] * REGION_SIZE[1]) as usize];
    physics.set_scene_terrain(&cells).expect("the terrain");
    let mut scene = object_scene(
        vec![platform_group()],
        crate::culling::settings(false, false, 5000.0, 32.0),
    );
    scene.pose_owner = PoseOwner::Characters;
    let map = Heightmap::from_cells(REGION_SIZE[0] as i32, REGION_SIZE[1] as i32, cells);
    let agent = Uuid::from_u128(0x842b_0001);
    arrive_in(
        &mut scene,
        agent,
        [PLATFORM.1[0], PLATFORM.1[1], TERRAIN + 3.0],
    );
    scene.character_extent = region_extent(Some(&map));
    sync_prim_bodies(&physics, &mut scene, true);
    hand_to_physics(&physics, &mut scene);
    (physics, scene, agent, map)
}

/// The pair the pin keeps on the presence and no wire carries:
/// `ScenePresence.m_lastColliders` and `m_lastLandCollide` (`ScenePresence.cs`
/// 345–346 at Pin10), which `RaiseCollisionScriptEvents` (7220–7368) rebuilds
/// from the delivery and clears when the delivery names nothing.
fn state(scene: &Scene, agent: Uuid) -> (Vec<u32>, bool) {
    let avatar = scene.presences.get(&agent).expect("the presence");
    (avatar.last_colliders.clone(), avatar.last_land_collide)
}

/// One frame of the production loop: the post to the worker, the drain inside
/// it, and the scene's tick. This is the whole leg under test — nothing here
/// calls the drain or the two doors it routes to.
fn step(physics: &Physics, scene: &mut Scene, map: &mut Heightmap) {
    use std::sync::atomic::Ordering;

    let pose = take_physics_heartbeat(physics, scene, Some(map))
        .expect("the frame's post reaches the worker");
    scene
        .time_dilation
        .store(pose.time_dilation_bits, Ordering::Release);
    tick(scene, Some(map), 1);
}

/// Runs frames until `done` reads true of the presence's pair, or the budget
/// runs out, and returns what the pair was after every frame it ran — the trace
/// a failure reports, and the reason a stalled worker says so here instead of
/// hanging the suite.
fn until(
    physics: &Physics,
    scene: &mut Scene,
    map: &mut Heightmap,
    agent: Uuid,
    frames: u32,
    done: impl Fn(&(Vec<u32>, bool)) -> bool,
) -> Vec<(Vec<u32>, bool)> {
    let mut trace = Vec::new();
    for _ in 0..frames {
        step(physics, scene, map);
        let now = state(scene, agent);
        let enough = done(&now);
        trace.push(now);
        if enough {
            break;
        }
    }
    trace
}

/// The distinct pairs a run passed through, in the order they first appeared. A
/// stall reads as the one entry it never left and a wrong landing as the two it
/// moved between, where the trace itself would print one entry per frame.
fn seen(trace: &[(Vec<u32>, bool)]) -> Vec<&(Vec<u32>, bool)> {
    let mut out: Vec<&(Vec<u32>, bool)> = Vec::new();
    for now in trace {
        if !out.contains(&now) {
            out.push(now);
        }
    }
    out
}

/// Q842b2's own leg, end to end: the worker's dispatch, the bounded post and
/// [`drain_collision_deliveries`] routing what came through.
///
/// The routing is what the presence's pair witnesses, because the two doors
/// write disjoint state and nothing else writes it. `collision_sound` stamps a
/// part's collision-sound state, keyed by the delivery's part local id, and a
/// character's id resolves to no part; `avatar_collision_update` is the only
/// writer of `m_lastColliders` and `m_lastLandCollide` on the presence. So a
/// drain that sent a character's delivery to the part door — the branch
/// inverted, or the flag dropped on the way through the post — would leave this
/// pair at its initial empty and false for the whole run, and every assertion
/// below reddens. The same run carries the platform's own delivery through the
/// part door in the same drain, so the two doors are exercised side by side and
/// neither is standing in for the other.
///
/// The geometry is chosen so the two fields are told apart rather than moving
/// together. Landing on the platform names a collider and not terrain, so the
/// list fills and the land flag stays down; landing on the terrain names terrain
/// and no collider, so the flag comes up and the list empties. Each clear phase
/// then follows the landing that made one of the two fields non-trivial: the
/// first clears a non-empty list, the second a raised land flag. A drain that
/// cleared only one of them leaves the other behind and the matching phase
/// reddens.
#[test]
fn the_frame_runs_the_avatar_door_over_what_the_worker_delivered() {
    let (physics, mut scene, agent, mut map) = rig();
    let platform = scene.objects.physics_roots()[0];
    let stand_half = ferroan_physics::stand_half_for(ferroan_physics::DEFAULT_AVATAR_SIZE);
    let clear_of_everything = [BARE_X, PLATFORM.1[1], TERRAIN + stand_half + 12.0];

    // The avatar falls onto the platform. The delivery names the platform's
    // local id and not terrain, so the list takes it and the land flag stays
    // down: `RaiseCollisionScriptEvents`'s non-empty path rebuilds both
    // fields from the delivery at 7364–7365 rather than adding to them.
    let landing = until(&physics, &mut scene, &mut map, agent, SETTLE, |now| {
        !now.0.is_empty() || now.1
    });
    let on_the_platform = landing.last().expect("a frame ran");
    assert_eq!(
        on_the_platform.0,
        vec![platform],
        "the avatar landed on the platform and the delivery named anything else: {} frames, the pairs it passed through {:?}",
        landing.len(),
        seen(&landing)
    );
    assert!(
        !on_the_platform.1,
        "the platform's contact read as terrain: {landing:?}"
    );

    // Moved clear of every support, the worker's next dispatch names nothing for
    // this avatar and the post carries an empty delivery. The list is non-empty
    // at this point, so the door's nothing-to-do return does not apply — the
    // pin's 7233–7234, which returns without touching either field only when
    // both are already empty — and the clear runs, the pin's 7249–7250.
    scene.teleport_bot(agent, clear_of_everything);
    let first_clear = until(&physics, &mut scene, &mut map, agent, CLEAR, |now| {
        now.0.is_empty() && !now.1
    });
    let cleared = first_clear.last().expect("a frame ran");
    assert!(
        cleared.0.is_empty() && !cleared.1,
        "the empty update after the platform's landing left {:?}: {} frames, the pairs it passed through {:?}",
        cleared,
        first_clear.len(),
        seen(&first_clear)
    );

    // The same avatar, now over a column with no prim in it. It falls onto the
    // terrain, whose user data is zero, so the delivery names terrain: the land
    // flag comes up and the list is empty, the other half of the same rebuild.
    scene.teleport_bot(agent, [BARE_X, PLATFORM.1[1], TERRAIN + stand_half + 3.0]);
    let terrain_landing = until(&physics, &mut scene, &mut map, agent, SETTLE, |now| now.1);
    let on_the_terrain = terrain_landing.last().expect("a frame ran");
    assert!(
        on_the_terrain.1,
        "the avatar never reached the terrain: {} frames, the pairs it passed through {:?}",
        terrain_landing.len(),
        seen(&terrain_landing)
    );
    assert!(
        on_the_terrain.0.is_empty(),
        "the terrain entered the collider list as if it were a part: {terrain_landing:?}"
    );

    // And clear again, this time with the land flag raised and the list already
    // empty. Both fields come back to what the presence was born with.
    scene.teleport_bot(agent, clear_of_everything);
    let second_clear = until(&physics, &mut scene, &mut map, agent, CLEAR, |now| {
        now.0.is_empty() && !now.1
    });
    let cleared_again = second_clear.last().expect("a frame ran");
    assert!(
        cleared_again.0.is_empty() && !cleared_again.1,
        "the empty update after the terrain's landing left {:?}: {} frames, the pairs it passed through {:?}",
        cleared_again,
        second_clear.len(),
        seen(&second_clear)
    );
}
