// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Q842b1: the `Full` arm of the delivery post's send loop, witnessed from
//! the worker's own path. `docs/limits/physics.collision-deliveries.md`
//! promises three things of a region that fills the post: it drops the newest
//! delivery — the one the frame would have read last — it keeps the oldest ones
//! it already holds, and it reports the count there once per heartbeat. This is
//! the test that makes all three fail loudly when they break: a `drop_bound`
//! call, a `Full(_)` arm or a `dropped` counter taken out reddens the report
//! claim, a post that held more than its bound reddens the drop claim, and a
//! policy that made room by evicting the oldest reddens the identity claim at
//! the foot of the test, which a count alone cannot.
//!
//! The witness lives in its own test binary on purpose. The counter it reads
//! is one process-global cell that nothing releases, and the lib binary's
//! `a_region_dropped_mid_heartbeat_reports_no_delivery_overflow` claims the
//! cell is never set there, because a post closed by the region's drop is not
//! an overflow and is not counted. Only a region that fills the post can set
//! the cell, and this is the only test that fills one, so the two claims hold
//! in their own processes and neither can see the other's fire. A second
//! witness beside the first in the lib binary would have to serialize against
//! that claim or reset the cell under it — and a reset would wipe the
//! counters of every other test in the binary that asserts its own limit
//! reported, which is the shape `the_257th_caller_is_refused_and_does_not_wait`
//! and the crate's other readout tests take.

use ferroan_config::Config;
use ferroan_physics::{
    AnalyticShape, COLLISION_DELIVERIES, Physics, PrimDynamics, ScenePrim, ScenePrimShape,
};

/// The boxes this region places: the count
/// `the_cost_of_a_region_of_resting_objects` measures for the P4.20d1 row,
/// three hundred wood boxes on a 3 m grid.
const PARTS: usize = 300;

/// The beats that drain, so the post is empty when the accumulation starts
/// and the settling is proven at the rate the bound is sized on.
const WARMUP: usize = 6;

/// The beats that never drain. The post fills partway through at the measured
/// rate — one delivery per resting contacting prim per heartbeat, 2,048
/// against 300 boxes — and every beat after the fill refuses all of them and
/// counts them; thirty beats leave many overflowing beats behind even if the
/// boxes take a beat or two longer to settle.
const BEATS: usize = 30;

/// One wood box resting on the level map: a metre, 5 cm above the terrain at
/// the grid the cost measurement places them, wanting contact events. The
/// box is the ground-only set the tracker never throttles — one delivery per
/// heartbeat for as long as it rests, which is the rate the bound is sized on.
fn resting_box(index: usize) -> ScenePrim {
    let column = u16::try_from(index % 20).expect("a column fits");
    let row = u16::try_from(index / 20).expect("a row fits");
    let local = u32::try_from(index + 1).expect("a local id fits");
    ScenePrim {
        local,
        shape: ScenePrimShape::Analytic(AnalyticShape::Box {
            half: [0.5, 0.5, 0.5],
        }),
        position: [
            100.0 + f32::from(column) * 3.0,
            100.0 + f32::from(row) * 3.0,
            25.55,
        ],
        rotation: [0.0, 0.0, 0.0, 1.0],
        sensor: false,
        phantom: false,
        physical: true,
        convex: false,
        shape_none: false,
        dynamics: Some(PrimDynamics {
            density: 1000.0,
            gravity_modifier: 1.0,
            buoyancy: 0.0,
        }),
        link_root: local,
        friction: 0.5,
        restitution: 0.0,
        rotation_axis_locks: 0,
        wants_contact_events: true,
    }
}

/// The bound's two claims, from the worker's send loop: the region that fills
/// the post drops the newest deliveries and reports the count.
#[test]
fn the_region_that_fills_the_post_drops_the_newest_and_reports_it() {
    let config = Config::parse("[Startup]\nphysics = Jolt\n[Jolt]\nPhysicsStepRate = 0\n")
        .expect("the ini parses");
    let dt = 1.0 / 11.0f32;
    let physics = Physics::start(&config, dt).expect("physics");
    physics
        .set_scene_terrain(&vec![25.0; 256 * 256])
        .expect("the terrain");
    let place: Vec<ScenePrim> = (0..PARTS).map(resting_box).collect();
    physics
        .sync_scene_prims(Vec::new(), place)
        .expect("the three hundred boxes are placed");
    // The warm-up beats prove the setup at the measured rate before the run
    // that must overflow: the last of them hands back exactly the region's
    // worth, one delivery per resting contacting prim, the rate the row of
    // P4.20d1 measured and the bound is sized on.
    let mut deliveries = Vec::new();
    let mut settled = 0;
    for _ in 0..WARMUP {
        physics.heartbeat(f64::from(dt)).expect("the warm-up beat");
        settled = physics.collision_deliveries(&mut deliveries);
        deliveries.clear();
    }
    assert_eq!(
        settled, PARTS,
        "the region did not deliver at the rate the bound is sized on"
    );
    // The accumulation beats never drain, so the post fills and the beats
    // after the fill refuse every delivery and count them once each.
    for _ in 0..BEATS {
        physics.heartbeat(f64::from(dt)).expect("the beat");
    }
    assert!(
        ferroan_diag::metrics().contains("physics.collision-deliveries"),
        "the full post reported no overflow"
    );
    let held = physics.collision_deliveries(&mut deliveries);
    assert_eq!(
        held, COLLISION_DELIVERIES,
        "the post did not hold exactly its bound after filling"
    );
    assert_eq!(
        deliveries.len(),
        held,
        "the drain disagrees with its own count"
    );
    // Which deliveries survived, and not only how many. The bound's rule is that
    // the newest is refused, so the front of the drained post is the oldest
    // delivery the region ever posted — the first accumulating beat's, in the
    // order the dispatch sorted it — and a policy that kept the newest instead
    // would front the post with a later beat's mid-run prim. The count above
    // cannot tell those two apart; this reads which end is there.
    let firsts: Vec<u32> = deliveries
        .iter()
        .take(PARTS)
        .map(|send| send.prim)
        .collect();
    let want: Vec<u32> = (0..PARTS)
        .map(|index| u32::try_from(index + 1).expect("a local id fits"))
        .collect();
    assert!(
        firsts == want,
        "the post did not front with the oldest beat's deliveries in the order \
         the dispatch sorted them: the first eight were {:?}, not {:?}",
        &firsts[..8.min(firsts.len())],
        &want[..8]
    );
    assert_eq!(
        deliveries[PARTS].prim, 1,
        "the second beat's deliveries are not behind the first's"
    );
}
