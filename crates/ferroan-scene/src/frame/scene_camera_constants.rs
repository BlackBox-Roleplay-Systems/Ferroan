// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q480a's two constant-getter relays: `llGetCameraAspect` and
//! `llGetCameraFOV` (binding ids 48002-48003, P4.G9.6a), the two of the
//! row's four bindable names whose float answer the scene channel carries.
//!
//! This module is Q480a's own, not a Q795 move: `frame.rs` is being split
//! into one child module per banner group and this row adds none of them, so
//! its two handlers live here from the start and `frame.rs` carries the one
//! `mod` line and the two dispatch arms of [`Scene::scene_call`], the shape
//! Q528's `scene_npc_movement` and Q456's `scene_return_objects` set. The
//! measurement and the map are in
//! [docs/found/Q795.md](../../../../docs/found/Q795.md).
//!
//! The pin's two bodies are `return 1.7778f;` (`LSLSystemAPI.cs` 2187-2192
//! at Pin10 `7dbaf74dd6`, the standard widescreen 16:9 default) and
//! `return 1.0472f;` (2193-2198, the Firestorm-default vertical FOV in
//! radians), both under the comment that the viewer never sends the reading
//! to the server. A pure marker's result is `int`, `str` or `outcome` only
//! (`bindings_gen.rs`'s `parse_result`) and `Outcome` carries no float
//! variant, so a float answer exists only on a scene marker — the Q546
//! wallclock's shape exactly, its body also reading no scene state, so these
//! handlers relay the two constants from [`ferroan_scripting::camera_aspect`]
//! and [`ferroan_scripting::camera_fov`] over the D181 request channel. The
//! grammar gap the shape stands for — two compile-time constants on the
//! frame's blocking path — is recorded in
//! [docs/found/Q480.md](../../../../docs/found/Q480.md) rather than worked
//! around.
//!
//! No handler resolves the call's owner: the pin's bodies check no host, so
//! the constants answer for a gone part alike, which the replay's probe
//! (`crates/ferroan-scene/src/frame/tests/camera_replay.rs`) holds. The
//! recording is `fixtures/script-oracle/camera.txt`, written by
//! `tools/script-oracle` on the real Phlox engine at the pin; the two
//! deprecated siblings of the row (`llTakeCamera`, `llReleaseCamera`, ids
//! 48000-48001) are pure bindings with no frame side at all.

use super::*;

impl Scene {
    // ── Q480a (P4.G9.6a): the two constant getters ────────────────────────

    /// `llGetCameraAspect` (Q480a): `return 1.7778f;`
    /// (`LSLSystemAPI.cs` 2187-2192 at Pin10), the pin's standard widescreen
    /// 16:9 default — the viewer never sends the reading to the server, and
    /// the body reads no scene state and no host, so the constant answers for
    /// a gone part alike and the relay needs no owner resolution (the
    /// wallclock's shape, Q546). The conversion is
    /// [`ferroan_scripting::camera_aspect`], whose bits the recording's
    /// `aspect` line pins through the script's own float formatter.
    pub(super) fn scene_get_camera_aspect(&self) -> SceneAnswer {
        SceneAnswer::Value(SceneValue::Float(ferroan_scripting::camera_aspect()))
    }

    /// `llGetCameraFOV` (Q480a): `return 1.0472f;`
    /// (`LSLSystemAPI.cs` 2193-2198 at Pin10), the pin's Firestorm-default
    /// vertical FOV in radians, as above. The conversion is
    /// [`ferroan_scripting::camera_fov`].
    pub(super) fn scene_get_camera_fov(&self) -> SceneAnswer {
        SceneAnswer::Value(SceneValue::Float(ferroan_scripting::camera_fov()))
    }
}
