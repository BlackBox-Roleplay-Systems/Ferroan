// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! `RegionStop::stop`'s no-watch branch, driven from the stop itself.
//!
//! Production installs the region's handle with no circuits watch, because
//! flipping one ends `stage_circuits` and with it the dispatch task that would
//! answer the very call a delete or a close runs. So the pin's `Scene.Close`
//! kick loop has to reach the sessions over each one's own cancel instead
//! (`Scene.cs` 1584–1599), and `SimulationState::kick_every_circuit` is the
//! branch that runs it. That function has a test of its own in the parent
//! module; what only this file can say is that the stop takes the branch, and
//! that the branch tells the circuits a running region has seated.
//!
//! It lives here rather than beside the stop because seating a circuit goes
//! through `SimulationState::accept`, which is private to `simulation`.

use super::*;

use crate::region_stop::{RegionStop, STOP_BOUND, StopAnswer};

/// A stop with no watch tells a seated root down and a seated child off.
///
/// Both circuits are seated before the stop runs, so a stop that never reaches
/// the kick answers the timeout below rather than passing on an empty region.
/// The pin's loop splits the presence walk on `IsChildAgent`
/// (`Scene.cs` 1584–1599): a root is told down with `KickUser` and then
/// `DisableSimulator`, a child takes the latter alone, and each goes down its
/// own cancel so that one circuit's stop does not end another's dispatch.
#[tokio::test]
async fn a_stop_with_no_watch_tells_every_seated_circuit_down() {
    let caps = CapsRegistry::new("http://127.0.0.1:8002").unwrap();
    let (sender, mut receiver) = mpsc::channel(2);
    let config = test_config("http://127.0.0.1:8003", Uuid::from_u128(5));
    let state = SimulationState::new(&config, caps, sender);
    state.accept(synthetic_agent()).unwrap();
    let mut root = receiver.recv().await.unwrap();
    let mut child = synthetic_agent();
    child.agent_id = Uuid::from_u128(11);
    child.session_id = Uuid::from_u128(12);
    child.secure_session_id = Uuid::from_u128(13);
    child.circuit_code = 14;
    child.caps_path = Uuid::from_u128(15).to_string();
    // A teleport child, not a view child: `view_child` needs no flags.
    child.child = true;
    state.accept(child).unwrap();
    let mut child = receiver.recv().await.unwrap();
    root.mark_root();

    // The shape `startup.rs` installs, less the writer's seat: no circuits
    // watch, so the stop runs `Scene.Close`'s own loop over the sessions.
    let stop = RegionStop::new(
        config.id,
        config.name.clone(),
        Some(Arc::new(
            ferroan_scene::TerrainFrame::start_without_map().unwrap(),
        )),
        state,
        None,
        None,
        None,
        STOP_BOUND,
    );
    let answer = tokio::time::timeout(Duration::from_secs(30), stop.stop())
        .await
        .expect("the stop hung with two circuits seated");
    assert!(
        matches!(answer, StopAnswer::Stopped),
        "the stop did not run the order: {answer:?}"
    );
    let told = tokio::time::timeout(Duration::from_secs(5), root.replaced())
        .await
        .expect("the seated root circuit was never told down");
    assert!(
        matches!(told, CircuitStop::Shutdown),
        "a seated root was not told to shut down: {told:?}"
    );
    let told = tokio::time::timeout(Duration::from_secs(5), child.replaced())
        .await
        .expect("the seated child circuit was never told off");
    assert!(
        matches!(told, CircuitStop::Disable),
        "a seated child was not told to disable: {told:?}"
    );
}
