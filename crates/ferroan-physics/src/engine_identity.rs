// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The engine identity the `os*` physics-info calls read (Q531, P4.G18.2).
//!
//! The pin's Jolt module stores its identity on the physics scene when the
//! region initialises it — `EngineType = Name` and
//! `EngineName = $"{_backend.Name} {_backend.Version}"`
//! (`Source/OpenSim.Region.PhysicsModules.Jolt/JoltScene.cs` 599-600 at
//! Pin10 7dbaf74dd6d4c520d31875b7e37a31fade29323a; the same assignment at
//! Pin9 41f18f983bb2bfc82e033fed410d361ba57d5aa4 502-503) — and every value
//! in it is the module's own constant: `JoltScene.Name` is `"Jolt"`
//! (`JoltScene.cs` 405 at Pin10, 333 at Pin9), and the backend's `Name` and
//! `Version` are `"Jolt"` and `"5.x"`
//! (`Source/OpenSim.Region.PhysicsModules.Jolt.Backend/JoltPhysicsBackend.cs`
//! 45-46 at Pin10, 44-45 at Pin9). `osGetPhysicsEngineType` and
//! `osGetPhysicsEngineName` answer them (`Source/Phlox.ScriptEngine/LSLSystemAPI.cs`
//! 11829-11843 at Pin10) and `osCheckODE` compares the type against
//! `"OpenDynamicsEngine"` (12317-12321), which the Jolt module never stores.
//!
//! Ferroan's frame starts its Jolt worker with every region — a
//! `[Startup] physics` other than `Jolt` takes the warning and still runs
//! Jolt — so the identity is these two constants, and the pin's
//! null-physics-scene branches (`"unknown"`, `"NoEngine"`, `World?` guards)
//! have no counterpart in a running region, which always has its engine.
//! The version string is the pin's own placeholder `"5.x"`, not the native
//! build Ferroan links: the observable answer is the pin's string, and a
//! script reading it must not tell the two servers apart. No code is copied;
//! the constants are the values the pin's code stores and returns.

/// The `EngineType` string `osGetPhysicsEngineType` answers: `JoltScene.Name`
/// (`JoltScene.cs` 405 at Pin10), stored at `EngineType = Name` (599).
pub const ENGINE_TYPE: &str = "Jolt";

/// The `EngineName` string `osGetPhysicsEngineName` answers:
/// `$"{_backend.Name} {_backend.Version}"` (`JoltScene.cs` 600 at Pin10),
/// the backend's own `"Jolt"` and `"5.x"` (`JoltPhysicsBackend.cs` 45-46).
pub const ENGINE_NAME: &str = "Jolt 5.x";
