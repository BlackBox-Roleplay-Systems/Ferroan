// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// The engine names below are read from the five physics modules the pin ships,
// each of which compares the merged `[Startup] physics` against its own `Name`
// with an ordinal C# `==` and enables itself on a match:
//   Source/OpenSim.Region.PhysicsModules.Jolt/JoltModule.cs
//   (EngineName 31, Name 37, the read and the compare 42-43)
//   Source/OpenSim.Region.PhysicsModules.ubODE/ODEModule.cs
//   (Name 26, the read 44 and the compare 45)
//   Source/OpenSim.Region.PhysicsModules.BulletS/BSScene.cs
//   (Name 204, the read 218 and the compare 219)
//   Source/OpenSim.Region.PhysicsModules.BasicPhysics/BasicPhysicsScene.cs
//   (Name 57, the read 76 and the compare 77)
//   Source/OpenSim.Region.PhysicsModules.POS/POSScene.cs
//   (Name 50, the read 69 and the compare 70)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// as a reference only; no code is copied from any of them. The shipped default
// the item's problem is measured against is `Source/OpenSim.Server.RegionServer/
// AppData/RegionServerDefaults.ini` 313 at the same revision, and the name list
// the pin's own test carries is `Tests/OpenSim.Region.PhysicsModules.Jolt.Tests/
// NotSelectedTests.cs` 40-42.

//! Q924 (rows P3.15 and P3.76): which `[Startup] physics` values put an avatar
//! on the Jolt characters, and the one key of Ferroan's own that takes it back
//! off for a release.
//!
//! [`super::character::PoseOwner`] is the decision Q153c made — who writes an
//! avatar's position — and this module is the rule Q924 made for *what that
//! decision reads*. Before this row the rule was "exactly `Jolt`", which is the
//! Jolt module's own selection (`JoltModule.cs` 43) and not a rule about
//! collisions: it left an operator who brought the shipped ini files, whose
//! `[Startup]` block ends `physics = ubODE` (`RegionServerDefaults.ini` 313),
//! with avatars that walk through everything on Ferroan and collide with
//! everything on the C# server beside it. The pin has no such rule to copy.
//! There is no factory and no name-to-engine table anywhere in it: each of the
//! five modules self-selects in its own `Initialise` by comparing the merged
//! value against its own `Name`, so the set of names the pin answers to *is* the
//! set of `Name` literals, and which of them collide an avatar is a fact about
//! each engine's `AddAvatar`, not about the key.
//!
//! ## The two sets, and where each name came from
//!
//! [`COLLISION_ENGINES`] is the three the pin answers to whose `AddAvatar`
//! builds a real character body: `Jolt` (`JoltScene.cs` 1164-1204, a
//! `JoltCharacter` capsule), `ubODE` (`ODEScene.cs` 1269-1279, an `OdeCharacter`
//! over a real ODE body) and `BulletSim` (`BSScene.cs` 534-551, a `BSCharacter`).
//! An avatar in any of the three stands on things and stops at walls.
//! [`NO_COLLISION_ENGINES`] is the two the pin answers to whose `AddAvatar`
//! builds no collision body: `basicphysics` (`BasicPhysicsScene.cs` 130-139, a
//! `BasicActor` holding position, velocity and flying flag and nothing else) and
//! `POS` (`POSScene.cs` 113-122, a `POSCharacter` its own `Simulate` hand-
//! integrates past the comment "Completely Bogus Collision Detection!!!" at 222).
//!
//! That second name is a fact about `AddAvatar` and not about the engine's whole
//! behaviour, and the difference is measured rather than assumed: `POSScene`
//! registers the scene (89), stores the prims it is given (148), tests the
//! avatar's overlap against them inside `Simulate` (170) and restores the
//! avatar's Z with the result (225). An avatar dropped from (40, 40, 13) over
//! flat terrain for 25 steps of 0.05 s ends at Z 11.8975 m with zero vertical
//! velocity beside a 4 m cube centred at (40, 40, 10), and at Z 5.0375 m at
//! -12.25 m/s without one - `fixtures/walk/pos-cbcd-drop.json`, which
//! `tools/pos-oracle` reruns against the module. Ferroan's stand-in ignores
//! prims (`walk.rs` 28), so `physics = POS` is a value the pin answers to whose
//! avatars stop at a prim and whose Ferroan stand-in walks through one.
//! [D-Q924](../../../../docs/decisions/D-Q924-avatar-physics-on-by-default.md)
//! records that difference as a deliberate compatibility exception; the
//! stand-in stays, because the item's brief keeps D38's writer for one more
//! release and Q196 is the row that removes it.
//!
//! The two sets are the whole of the pin's answer, and a value in neither leaves
//! the region on the stand-in exactly as an absent key does, because on the pin a
//! value in neither selects no module at all: every module passes `string.Empty`
//! as its Nini default (`JoltModule.cs` 42, `ODEModule.cs` 44, `BSScene.cs` 218,
//! `POSScene.cs` 69, `BasicPhysicsScene.cs` 76), `string.Empty` equals no `Name`,
//! and `Scene.PhysicsScene` then resolves to null
//! (`SceneGraph.cs` 118-124). Ferroan has no null physics scene to resolve to —
//! D110 runs Jolt for the prims whatever the key says — so "the pin selects no
//! engine" is read here as "the pin gives the avatar no collision", which is the
//! stand-in.
//!
//! **`OpenDynamicsEngine` is not in either set**, and that is the one place this
//! module departs from the item's own list. No module at this pin answers to it:
//! it appears only as a doc comment (`SharedBase/PhysicsScene.cs` 101), as the
//! string `osCheckODE` compares (`LSLSystemAPI.cs` 12320), and as one word of
//! the stale metadata line the shipped example carries
//! (`RegionServer.ini.example` 287, whose own choices at 289-294 list `ubODE`
//! and not `OpenDynamicsEngine`). ubODE's `EngineType` is its `Name`
//! (`ODEScene.cs` 319), so `osCheckODE()` answers 0 on the pin even in a
//! `physics = ubODE` region. Treating it as a name would make Ferroan select the
//! characters for a value the pin ignores, which is the same class of divergence
//! this row exists to close. [docs/found/Q924.md](../../../../docs/found/Q924.md)
//! records it.
//!
//! ## The way back
//!
//! [`OperatorKey`] is `[Ferroan] AvatarPhysics`, a key of Ferroan's own that no
//! C# module reads and that no shipped ini carries. `standin` forces
//! D38's walking stand-in whatever the engine key says, so an operator whose
//! region misbehaves on the characters has one line to write and one to remove.
//! Any other value is a typo Ferroan will not guess at: it warns, naming the key
//! and the value it accepts, and follows the engine rule. Q196 removes the
//! stand-in and this key with it (P3.76); until then the stand-in stays, and so
//! does the way back to it.
//!
//! ## What is not here
//!
//! The console's `physics` toggle is a different axis and is not read here: it
//! writes the per-region `DisablePhysics` flag the pin's `Scene.cs` 962 turns
//! into `PhysicsEnabled`, and Ferroan's equivalent is
//! [`ferroan_physics::console_physics`]. The three script calls that depend on
//! physics answer from Ferroan's own engine identity and not from the key, as
//! they did before this row: `osGetPhysicsEngineType` from
//! [`ferroan_physics::ENGINE_TYPE`] (`scene_engine_identity.rs` 82),
//! `osGetPhysicsEngineName` from [`ferroan_physics::ENGINE_NAME`] (97), and
//! `osCheckODE` by comparing that same [`ENGINE_TYPE`] with
//! `"OpenDynamicsEngine"` (111). Ferroan runs Jolt for the prims under D110
//! either way, so no engine key moves them and neither does the operator key.
//!
//! The decision is made once when the scene opens and never per frame, which is
//! [`super::character::PoseOwner`]'s own constraint and not repeated here.

use super::*;

/// The engine names the pin's modules answer to that collide an avatar with the
/// region's prims (Q924).
///
/// Each is a `Name` a module returns and compares `[Startup] physics` against,
/// cited per name in this module's header, and each builds a real character body
/// in `AddAvatar`: `Jolt` at `JoltScene.cs` 1164-1204, `ubODE` at
/// `ODEScene.cs` 1269-1279 and `BulletSim` at `BSScene.cs` 534-551, all at Pin10
/// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`. An avatar in a region whose ini
/// names one of the three stands on things and stops at walls, which is what
/// rows P3.15 and P3.76 ask for.
///
/// Ordinal and case-sensitive, as the pin's `==` is: `jolt`, `JOLT` and
/// `ubode` select nothing and leave the stand-in, exactly as a lowercase `jolt`
/// selects no module on the C# server.
///
/// `pub(crate)` and not private because the tests that hold the two sets against
/// the pin's own list live in `frame/tests/`, a sibling module and not a
/// descendant: a private const here is unreachable from there and the test would
/// have to copy the names, which is the one thing a tying test must not do.
pub(crate) const COLLISION_ENGINES: [&str; 3] = ["Jolt", "ubODE", "BulletSim"];

/// The engine names the pin's modules answer to whose `AddAvatar` builds no
/// collision body (Q924), held for the test and compiled for nothing else.
///
/// `basicphysics` and `POS`. [`select`] needs no arm for them: a name the pin
/// answers to whose `AddAvatar` builds no body and a name no module answers to
/// at all both read here as "the pin gives Ferroan's avatar no collision it can
/// use", which is the stand-in. The name is about `AddAvatar` and not about the
/// engine's whole behaviour - `POSScene` does test the avatar against the prims
/// and restore its Z (`POSScene.cs` 170 and 225, measured in
/// `fixtures/walk/pos-cbcd-drop.json`) - and it is about the avatar and not
/// about the scene: a name in *neither* table selects no module and leaves
/// `Scene.PhysicsScene` null on the pin (`SceneGraph.cs` 118-124), while these
/// two do select one.
/// [D-Q924](../../../../docs/decisions/D-Q924-avatar-physics-on-by-default.md)
/// records the `POS` half of that as a deliberate compatibility exception. The
/// table exists so `the_two_name_tables_are_the_pins_own_five` can prove
/// [`COLLISION_ENGINES`] is the pin's *collision* set and not its whole set -
/// the difference between the two is the one a table built by reading the
/// shipped ini's metadata line would get wrong. `#[cfg(test)]` and not
/// `pub(crate)`, because production does not read it and the lib build would
/// call it dead.
#[cfg(test)]
pub(crate) const NO_COLLISION_ENGINES: [&str; 2] = ["basicphysics", "POS"];

/// The section of the Ferroan-own key that forces D38's stand-in (Q924).
///
/// `[Ferroan]` is Ferroan's own section and no C# module reads it, so the key
/// cannot collide with one and cannot be silently ignored by the server the
/// operator is standing beside.
pub(crate) const OPERATOR_SECTION: &str = "Ferroan";

/// The key in [`OPERATOR_SECTION`] (Q924).
pub(crate) const OPERATOR_KEY: &str = "AvatarPhysics";

/// The only value of [`OPERATOR_KEY`] Ferroan acts on (Q924).
const OPERATOR_STANDIN: &str = "standin";

/// What `[Ferroan] AvatarPhysics` said, read once when the scene opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OperatorKey {
    /// The key is not in the region's ini, which is the case every shipped ini
    /// is in: Ferroan ships no copy of `RegionServerDefaults.ini` and adds no
    /// key to one.
    Absent,
    /// `standin`. D38's walking stand-in writes the pose whatever the engine key
    /// says, for one release.
    StandIn,
    /// Some other value. Ferroan does not act on it, warns at the start and
    /// follows the engine rule, so a misspelling is loud and not silent.
    Other,
}

/// What the region ini decided, in the three forms the start's readouts need.
///
/// One reading of the config and one decision, so the owner the frame stores,
/// the line the operator sees and the warning a typo earns cannot disagree with
/// each other. Q924 removed the `PoseOwner::resolve` wrapper that used to be the
/// only way in and left this as it: a wrapper would be a second door, and the
/// region's one production caller needs all three fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Selection {
    /// Which of the two writers owns an avatar's position.
    pub(crate) owner: super::character::PoseOwner,
    /// The bytes the start logs naming the selection, and `None` for anything
    /// that is not exactly `Jolt`.
    ///
    /// [`super::character::JOLT_SELECTION_LINE`] names the value `Jolt` in its
    /// own text, so it is a witness for that value and for no other: a region
    /// that got here on `ubODE` would log a line claiming the ini says `Jolt`.
    /// The live harness reads those bytes back as the Ferroan side of a
    /// `--physics jolt` run (`xtask/src/live.rs`, `FERROAN_JOLT_SELECTION`), and
    /// a substituted engine has no line to read, because the substitution is
    /// already announced by `ferroan-physics`' own D110 warning
    /// (`jolt_config.rs`, `startup_physics_warning`), which names the value and
    /// says Ferroan runs Jolt in its place.
    pub(crate) line: Option<&'static str>,
    /// What the Ferroan-own key said, for the start's warning and for the pose
    /// owner's line to tell the two stand-ins apart.
    pub(crate) operator: OperatorKey,
}

/// The one decision, made once when the scene opens and never per frame.
///
/// `region_ini` is whether `config` is the operator's ini and not a test rig's
/// synthetic one, and it is the discriminator Q153c put here unchanged: the
/// rigs' [`super::default_jolt_config`] already
/// carries `physics = Jolt`, because that is the production default, so reading
/// the key alone would move every frame in the workspace onto the characters and
/// change the evidence of every row that stepped the stand-in. "The default stays
/// the stand-in" (D38) means a switch only the region's own ini can throw, and
/// Q924 widens *which* values throw it and nothing else.
#[must_use]
pub(crate) fn select(region_ini: bool, config: &Config) -> Selection {
    if !region_ini {
        return Selection {
            owner: super::character::PoseOwner::StandIn,
            line: None,
            operator: OperatorKey::Absent,
        };
    }
    let operator = operator_key(config);
    // The way back wins over the engine rule. It is checked first and returned
    // on its own so that a region forced onto the stand-in logs no selection
    // line at all: the harness's witness is the line, and a line claiming the
    // characters wrote the pose would be a lie in the one case where they did
    // not.
    if operator == OperatorKey::StandIn {
        return Selection {
            owner: super::character::PoseOwner::StandIn,
            line: None,
            operator,
        };
    }
    // `Config::get` answers `Some("")` for a key present with no value and
    // `None` for an absent one, and both fall through to the stand-in here, as
    // the pin's two fall through to no module: `""` equals no `Name`.
    let engine = config.get("Startup", "physics").unwrap_or("");
    if COLLISION_ENGINES.contains(&engine) {
        Selection {
            owner: super::character::PoseOwner::Characters,
            line: if engine == "Jolt" {
                Some(super::character::JOLT_SELECTION_LINE)
            } else {
                None
            },
            operator,
        }
    } else {
        Selection {
            owner: super::character::PoseOwner::StandIn,
            line: None,
            operator,
        }
    }
}

/// What `[Ferroan] AvatarPhysics` said, read once.
///
/// Case-sensitive and ordinal, as every other Nini read in this workspace is:
/// `ferroan-config` records the pin's own behaviour at `crates/ferroan-config/
/// src/parse.rs` 176 and the region's at `crates/ferroan-region/src/config.rs`
/// 1231, so `Standin` and `STANDIN` are [`OperatorKey::Other`] and earn the
/// warning rather than the way back.
#[must_use]
pub(crate) fn operator_key(config: &Config) -> OperatorKey {
    match config.get(OPERATOR_SECTION, OPERATOR_KEY) {
        None => OperatorKey::Absent,
        Some(value) if value == OPERATOR_STANDIN => OperatorKey::StandIn,
        Some(_) => OperatorKey::Other,
    }
}

/// The operator-facing refusal text for [`OperatorKey::Other`], which the caller
/// logs. A function and not a macro so the tests can hold the wording without
/// opening a frame.
#[must_use]
pub(crate) fn operator_warning(operator: OperatorKey) -> Option<String> {
    match operator {
        OperatorKey::Other => Some(format!(
            "[Ferroan] {OPERATOR_KEY} is not \"{OPERATOR_STANDIN}\"; Ferroan follows \
             [Startup] physics. Remove the key to follow it, or set it to \"{OPERATOR_STANDIN}\" \
             to keep D38's walking stand-in for an avatar."
        )),
        OperatorKey::Absent | OperatorKey::StandIn => None,
    }
}
