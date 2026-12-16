// Copyright (c) Contributors, http://opensimulator.org/
// See CONTRIBUTORS.TXT for a full list of copyright holders.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//     * Redistributions of source code must retain the above copyright
//       notice, this list of conditions and the following disclaimer.
//     * Redistributions in binary form must reproduce the above copyright
//       notice, this list of conditions and the following disclaimer in the
//       documentation and/or other materials provided with the distribution.
//     * Neither the name of the OpenSimulator Project nor the
//       names of its contributors may be used to endorse or promote products
//       derived from this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE DEVELOPERS ``AS IS'' AND ANY
// EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
// IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE CONTRIBUTORS BE LIABLE FOR ANY
// DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
// (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
// LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
// ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
// SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// The quotations from http://wiki.secondlife.com/wiki/Linden_Vehicle_Tutorial
// are Copyright (c) 2009 Linden Research, Inc and are used under their license
// of Creative Commons Attribution-Share Alike 3.0
// (http://creativecommons.org/licenses/by-sa/3.0/).
// Those quotations are not copied: this port reads the controller's own
// members and copies no documented value.
//
// Copyright (c) 2015, InWorldz Halcyon Developers
// All rights reserved.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//
//   * Redistributions of source code must retain the above copyright notice, this
//     list of conditions and the following disclaimer.
//
//   * Redistributions in binary form must reproduce the above copyright notice,
//     this list of conditions and the following disclaimer in the documentation
//     and/or other materials provided with the distribution.
//
//   * Neither the name of halcyon nor the names of its
//     contributors may be used to endorse or promote products derived from
//     this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
// AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
// IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
// FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
// DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
// SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
// CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
// OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
// OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Cite VehicleController.cs 1-65. The full Halcyon terms are also in
// licenses/Halcyon.txt. The OpenSimulator terms are in
// licenses/OpenSimulator-BSD-3-Clause.txt.

// Copyright (c) 2026 Legion Builds
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.PhysicsModules.Jolt/JoltScene.cs
//   (LogHeader, line 54; the shared console dispatch, lines 665-687; the
//    vehiclestatus arm, lines 745-748; VehicleStatus, lines 854-866)
//   and
//   Source/OpenSim.Region.PhysicsModules.Jolt/JoltPrim.cs
//   (IsPhysicalBody and IsVehicle, lines 183-184; VehicleInfo, lines 194-200)
//   and
//   Source/OpenSim.Region.PhysicsModules.Jolt.Vehicles/VehicleController.cs
//   (IsActive, lines 388-391; GetFloatParam, line 413; the Type getter,
//    lines 4114-4131)
//   KanikaBreed/OpenSim-Tranquillity @ 41f18f983bb2bfc82e033fed410d361ba57d5aa4.
// The diagnostic remains available under MPL-2.0. The type mapping and the
// controller reads remain available under BSD-3-Clause. Both form part of
// Ferroan's MIT-licensed work.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors.
// SPDX-License-Identifier: MPL-2.0 AND BSD-3-Clause

//! `jolt vehiclestatus` — the live vehicle-state diagnostic.
//!
//! `VehicleStatus` (`JoltScene.cs` 854–866) copies `_prims.Values` under the
//! lock (856–858), filters it to the prims whose `_vehicle` is not null (859,
//! `IsVehicle` at `JoltPrim.cs` 184), prints the header with both raw counts
//! and the water level at one decimal (860), the NO-prim line when no prim
//! has a vehicle (861–862), one line per vehicle (863–864), and the EXPECT
//! legend (865). Unlike `AvatarStatus`, which answers the empty scene and
//! returns before its header (817), this handler has no early return: the
//! empty scene prints the header, the NO-prim line and the legend.
//!
//! The per-vehicle line is the LocalID left-aligned at six, the name
//! interpolated raw (864 escapes nothing), the physical flag (`IsPhysicalBody`,
//! `JoltPrim.cs` 183), and [`vehicle_info`] — `JoltPrim.VehicleInfo()`
//! (194–200): the controller's `Type`, its `IsActive`, and its Buoyancy and
//! HoverHeight params at two decimals (`GetFloatParam`, VehicleController.cs
//! 413, a stored-param read). The "no-vehicle" branch of `VehicleInfo` (196)
//! is unreachable here: the loop holds only the prims `IsVehicle` selected.
//!
//! The type is the pin's own mapping (VehicleController.cs 4114–4131), which
//! answers the C# enum's member name — the report carries `TYPE_BOAT`, not the
//! legend's hardcoded `Boat` (865); both spellings are recorded in
//! [the found record](../../../docs/found/Q203.md). `IsActive` (388–391) is
//! `_props.Type != VehicleType.None`, the same source as the type, so
//! [`vehicle_info`] derives it from [`VehicleController::is_active`] rather
//! than storing a second copy.
//!
//! The dispatch lines are the shared ones (665–687): the missing-backend line
//! before the stamp (674–675), the region stamp at the root prompt (686–687).
//! The region refusal (`WrongConsoleScene`, 669–670) belongs to P3.27 and is
//! not modelled here, and neither are the other arms before `vehiclestatus`
//! in the dispatch (745–748 is its own arm); this is the handler that arm
//! calls.
//!
//! No wall-clock field is in the text, so none is masked, and the report
//! reads no body: the four controller reads are stored-param reads and the
//! type change defers its running-state reset. No command is added to the
//! Ferroan console: the name is registered (Q175) and the console wiring for
//! the body queries is a later row, as [`crate::sensor_test`] is. The prim
//! list is the scene's own table, whose depth Ferroan bounds at
//! [`MAX_REPORTED_PRIMS`], and a caller past that bound is refused with
//! `physics.vehicle-status-prims` (docs/LIMITS.md) rather than reported.

use ferroan_diag::{Kind as LimitKind, PHYSICS_VEHICLE_STATUS_PRIMS, refuse};

use crate::console_cmds::SCENE;
use crate::sensor_query::yes_no;
use crate::terrain_probe::fmt_fixed;
use crate::vehicle_params::{F_BUOY, F_HOVER_H, Kind as VehicleKind};
use crate::vehicle_step::VehicleController;

/// The prims one report may hold.
///
/// Pin9 does not cap `_prims` (`JoltScene.cs` 215 is a plain
/// `Dictionary<uint, JoltPrim>` and 856–858 copies every value), so the cap
/// is Ferroan's: it is the depth of the scene's own prim admission. That
/// admission is the configured `MaxBodies` less the terrain body
/// (`physics.scene-bodies`), and the pin's own parse caps `MaxBodies` at
/// 8,388,607 (`JoltConfig.cs` 212, Jolt's BodyID index limit), so no scene
/// can hand this diagnostic more than 8,388,606 prims. A caller that does is
/// refused with [`PHYSICS_VEHICLE_STATUS_PRIMS`] and answers no line, as
/// [`crate::metrics_report`] refuses a report past its region cap.
pub const MAX_REPORTED_PRIMS: usize = 8_388_606;

/// One prim the report may hold: the fields `VehicleStatus` reads off a
/// `JoltPrim` — the LocalID it prints and the `_prims` key (863), its Name
/// (864), its physical flag (`JoltPrim.cs` 183), and its vehicle controller
/// when it has one (`IsVehicle`, `JoltPrim.cs` 184, is the controller being
/// non-null).
pub struct VehicleStatusPrim<'a> {
    /// The prim's LocalID, the `_prims` key (863).
    pub local_id: u32,
    /// The prim's name, interpolated raw: 864 escapes nothing.
    pub name: &'a str,
    /// `IsPhysicalBody` (`JoltPrim.cs` 183).
    pub physical: bool,
    /// The prim's vehicle controller, null for a non-vehicle (`IsVehicle`,
    /// `JoltPrim.cs` 184).
    pub vehicle: Option<&'a VehicleController>,
}

/// The report the pinned handler speaks for `jolt vehiclestatus`.
///
/// `region` is `RegionName`, the stamp's own word (687). `root_prompt` is
/// `MainConsole.Instance.ConsoleScene is null` (686). A `false` backend is
/// the null the dispatch reads once (674–675) and answers before anything
/// else, so an absent backend speaks the one line even with prims in the
/// scene. `water` is `WaterLevel`, printed at one decimal (860). `prims` are
/// in the order the scene's dictionary enumerated them; the pin reports that
/// order and this keeps it, sorting or reversing the list would print a
/// different report for the same scene.
///
/// The returned text is the console lines joined with `\n`, without a
/// trailing newline, as the pinned handler speaks them. `None` is the refusal
/// past [`MAX_REPORTED_PRIMS`], which reports `physics.vehicle-status-prims`
/// and speaks nothing.
pub fn vehicle_status(
    region: &str,
    root_prompt: bool,
    water: f32,
    backend_present: bool,
    prims: &[VehicleStatusPrim<'_>],
) -> Option<String> {
    // 674-675: a teardown on another thread nulls the backend, and the
    // dispatch answers that line before the stamp.
    if !backend_present {
        return Some(format!("{SCENE} no backend."));
    }
    // Ferroan's own bound; the pin has none (856-858 copies every prim).
    if prims.len() > MAX_REPORTED_PRIMS {
        refuse(
            PHYSICS_VEHICLE_STATUS_PRIMS,
            LimitKind::Hard,
            MAX_REPORTED_PRIMS as u64,
            u64::try_from(prims.len()).unwrap_or(u64::MAX),
            "physics.vehicle-status",
        );
        return None;
    }

    let mut lines: Vec<String> = Vec::new();
    if root_prompt {
        lines.push(format!("{SCENE} --- region '{region}' ---"));
    }

    // 859: FindAll keeps the dictionary's order.
    let vehicles: Vec<(&VehicleStatusPrim, &VehicleController)> = prims
        .iter()
        .filter_map(|prim| prim.vehicle.map(|controller| (prim, controller)))
        .collect();

    // 860: both counts are raw — every prim, then the vehicles among them.
    lines.push(format!(
        "{SCENE} vehiclestatus: {} prims, {} with a vehicle controller (water={}):",
        prims.len(),
        vehicles.len(),
        fmt_fixed(water, 1),
    ));

    // 861-862: the empty answer, and no return — the legend below still
    // prints, unlike AvatarStatus's early return at its 817.
    if vehicles.is_empty() {
        lines.push(
            "  NO prim has a vehicle. If you set llSetVehicleType and see this, the vehicle did NOT reach physics (script/plumbing) - reset the script to re-run state_entry."
                .to_string(),
        );
    }

    for (prim, controller) in vehicles {
        // 863-864: the identity and the physical flag, then VehicleInfo's
        // four reads. The "no-vehicle" branch (JoltPrim.cs 196) is
        // unreachable: the loop holds only what IsVehicle selected.
        lines.push(format!(
            "  id={:<6} '{}' physical={}  {}",
            prim.local_id,
            prim.name,
            yes_no(prim.physical),
            vehicle_info(controller),
        ));
    }

    // 865: the legend, which every run that reached the header prints, the
    // empty one included. Its "type=Boat" is the pin's own hardcoded word,
    // not the member name the lines above print; the found record names the
    // pair.
    lines.push(
        "  EXPECT for a live boat: type=Boat active=Y buoyancy=1.00 physical=Y. Then it should HOVER at water+0.5, not fall/sink."
            .to_string(),
    );
    Some(lines.join("\n"))
}

/// `JoltPrim.VehicleInfo()` (`JoltPrim.cs` 194–200), the four live reads one
/// vehicle's line carries: the type member name, the active flag, and the
/// Buoyancy and HoverHeight params at two decimals. The "no-vehicle" branch
/// (196) is unreachable from [`vehicle_status`], which holds only the prims
/// `IsVehicle` selected, so this takes the controller directly.
#[must_use]
pub fn vehicle_info(controller: &VehicleController) -> String {
    format!(
        "type={} active={} buoyancy={} hoverHeight={}",
        type_name(controller.vehicle_type()),
        yes_no(controller.is_active()),
        fmt_fixed(controller.get_float_param(F_BUOY), 2),
        fmt_fixed(controller.get_float_param(F_HOVER_H), 2),
    )
}

/// The member name the pin's `Type` getter returns
/// (VehicleController.cs 4114–4131): the C# prints the enum member, so the
/// report carries `TYPE_BOAT` and not the legend's hardcoded `Boat`.
#[must_use]
pub fn type_name(kind: VehicleKind) -> &'static str {
    match kind {
        VehicleKind::None => "TYPE_NONE",
        VehicleKind::Sled => "TYPE_SLED",
        VehicleKind::Car => "TYPE_CAR",
        VehicleKind::Boat => "TYPE_BOAT",
        VehicleKind::Airplane => "TYPE_AIRPLANE",
        VehicleKind::Balloon => "TYPE_BALLOON",
        VehicleKind::Sailboat => "TYPE_SAILBOAT",
        VehicleKind::Motorcycle => "TYPE_MOTORCYCLE",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vehicle_body::VehicleBody;
    use crate::vehicle_laws::VehicleSettings;
    use crate::vehicle_math::{IDENTITY, Quat, Vec3, ZERO};
    use sha2::{Digest, Sha256};
    use std::cell::Cell;
    use std::path::PathBuf;
    use std::sync::Arc;

    /// The oracle's fixed clock as ticks: 2000-01-01T00:00:00Z in the host's
    /// 1e7 ticks to the second. The diagnostic path reads no clock — the type
    /// change defers its running-state reset and the four reads are stored
    /// params — so the value only makes "never read" checkable: a port that
    /// stamped from a moving clock still reproduces the recorded text, and
    /// the oracle's two reads are what would catch a moving one.
    const T0_TICKS: i64 = 630_822_816_000_000_000;

    fn fixed_clock() -> Arc<dyn Fn() -> i64 + Send + Sync> {
        Arc::new(|| T0_TICKS)
    }

    /// The body the replayed controllers hold: the diagnostic reads no body
    /// and the setup runs on params only, so every member counts and the
    /// count must stay zero — the proof the oracle's mirror body gives on
    /// the C# side, replayed here.
    #[derive(Default)]
    struct NeverTouched {
        calls: Cell<u32>,
    }

    impl NeverTouched {
        fn touch(&self) -> f32 {
            self.calls.set(self.calls.get() + 1);
            0.0
        }
    }

    impl VehicleBody for NeverTouched {
        fn position(&self) -> Vec3 {
            self.touch();
            ZERO
        }
        fn orientation(&self) -> Quat {
            self.touch();
            IDENTITY
        }
        fn linear_velocity(&self) -> Vec3 {
            self.touch();
            ZERO
        }
        fn set_linear_velocity(&mut self, _velocity: Vec3) {
            self.touch();
        }
        fn angular_velocity(&self) -> Vec3 {
            self.touch();
            ZERO
        }
        fn set_angular_velocity(&mut self, _angular_velocity: Vec3) {
            self.touch();
        }
        fn mass(&self) -> f32 {
            self.touch()
        }
        fn inertia_diagonal(&self) -> Vec3 {
            self.touch();
            ZERO
        }
        fn gravity(&self) -> Vec3 {
            self.touch();
            ZERO
        }
        fn set_gravity_factor(&mut self, _factor: f32) {
            self.touch();
        }
        fn has_collision(&self) -> bool {
            self.touch();
            false
        }
        fn add_force(&mut self, _force: Vec3) {
            self.touch();
        }
        fn add_torque(&mut self, _torque: Vec3) {
            self.touch();
        }
        fn keep_awake(&mut self) {
            self.touch();
        }
        fn get_terrain_height(&self, _pos: Vec3) -> f32 {
            self.touch()
        }
        fn get_water_level(&self, _pos: Vec3) -> f32 {
            self.touch()
        }
    }

    /// One prim of a recorded case: the printed identity and the setup the
    /// run drove before recording.
    struct PrimRecord {
        local_id: u32,
        physical: bool,
        name: String,
        /// `None` is a non-vehicle prim.
        vehicle: Option<VehicleSetup>,
    }

    /// The controller setup and the values the pin's own members answered
    /// after it, as `calls.txt` records them.
    struct VehicleSetup {
        type_code: Option<i32>,
        floats: Vec<(i32, f32)>,
        reported_type: String,
        reported_active: bool,
        buoyancy_bits: u32,
        hover_bits: u32,
    }

    struct CaseRecord {
        console: String,
        backend_present: bool,
        water_bits: u32,
        prims: Vec<PrimRecord>,
    }

    /// The recorded fixture, replayed through the ported handler.
    #[test]
    fn vehicle_status_fixture_matches_the_pinned_handler() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/jolt-file");
        let manifest = std::fs::read_to_string(root.join("manifest.txt")).expect("manifest");
        assert!(
            manifest.lines().any(|line| line == "vehicle-status"),
            "{manifest}"
        );
        let result =
            std::fs::read_to_string(root.join("vehicle-status/result.txt")).expect("result");
        let calls = std::fs::read_to_string(root.join("vehicle-status/calls.txt")).expect("calls");

        // The payload is everything before the digest line, and the digest is
        // its SHA-256, as the file oracle writes it.
        let rest = result.strip_suffix('\n').expect("trailing newline");
        let (left, digest) = rest.rsplit_once("\ndigest ").expect("digest");
        let payload = format!("{left}\n");
        let computed =
            Sha256::digest(payload.as_bytes())
                .iter()
                .fold(String::new(), |mut text, byte| {
                    text.push_str(&format!("{byte:02X}"));
                    text
                });
        assert_eq!(digest, computed, "digest");

        // The header the oracle states about its own capture. Every one of
        // these is a number the replay reads back rather than repeats, so a
        // fixture edited by hand fails here before it fails somewhere else.
        assert!(
            payload.starts_with(
                "format 1\nsource JoltScene.cs 854-866\ndispatch JoltScene.cs 665-687\ndispatch JoltScene.cs 745-748\nsource JoltPrim.cs 183-184 194-200\nsource VehicleController.cs 388-391 413 4114-4131\nregion North\nsettings VehicleSettings.Default\nclock fixed 2000-01-01T00:00:00Z\nnative not_called\n"
            ),
            "{}",
            // Cut on a character boundary: the recorded names are the oracle's
            // verbatim, so a regenerated fixture carrying a multi-byte one
            // must still fail this assertion with its head printed, not panic
            // mid-character.
            &payload[..payload.floor_char_boundary(200.min(payload.len()))]
        );
        let region = line_value(&payload, "region ").expect("region").to_string();
        assert_eq!(
            line_value(&payload, "settings "),
            Some("VehicleSettings.Default")
        );
        assert_eq!(
            line_value(&payload, "clock "),
            Some("fixed 2000-01-01T00:00:00Z")
        );
        assert_eq!(line_value(&payload, "native "), Some("not_called"));
        assert_eq!(
            line_value(&calls, "region ").expect("calls region"),
            region.as_str()
        );

        // The oracle's claim about its own capture: this project masks a
        // wall-clock or a process field as `#`, and no recorded case body
        // carries one.
        let bodies = parse_cases(&payload);
        assert!(
            !bodies.iter().any(|(_, body)| body.contains('#')),
            "a recorded case body carries a masked field"
        );

        let records = parse_calls(&calls);
        assert_eq!(bodies.len(), records.len(), "one record per case");
        assert_eq!(bodies.len(), 10, "every recorded case replays");
        for (name, body) in &bodies {
            let record = &records
                .iter()
                .find(|(recorded, _)| recorded == name)
                .unwrap_or_else(|| panic!("no call record for case {name}"))
                .1;
            let root_prompt = record.console == "root";
            assert!(root_prompt || record.console == "region", "{name}: scope");

            // Rebuild the controllers from the recorded setup calls, and the
            // prims around them in the recorded order.
            let mut names: Vec<String> = Vec::new();
            let mut built: Vec<VehicleController> = Vec::new();
            let mut slots: Vec<Option<usize>> = Vec::new();
            for prim in &record.prims {
                names.push(prim.name.clone());
                match &prim.vehicle {
                    None => slots.push(None),
                    Some(setup) => {
                        let mut controller =
                            VehicleController::new(VehicleSettings::default(), 1.0, fixed_clock());
                        controller.defer_state_changes = true;
                        if let Some(code) = setup.type_code {
                            controller.process_type_change(code);
                        }
                        let mut double = NeverTouched::default();
                        for (code, value) in &setup.floats {
                            controller.process_float_param(*code, *value, &mut double);
                        }
                        // The read-backs the pin's own members answered
                        // after the setup, bit-exact: the replay proves the
                        // Rust controller holds the state the recording
                        // names, and the body count proves neither the
                        // setup nor the reads reached it.
                        assert_eq!(
                            type_name(controller.vehicle_type()),
                            setup.reported_type,
                            "case {name} prim {}: the type",
                            prim.local_id
                        );
                        assert_eq!(
                            controller.is_active(),
                            setup.reported_active,
                            "case {name} prim {}: the active flag",
                            prim.local_id
                        );
                        assert_eq!(
                            controller.get_float_param(F_BUOY).to_bits(),
                            setup.buoyancy_bits,
                            "case {name} prim {}: the buoyancy",
                            prim.local_id
                        );
                        assert_eq!(
                            controller.get_float_param(F_HOVER_H).to_bits(),
                            setup.hover_bits,
                            "case {name} prim {}: the hover height",
                            prim.local_id
                        );
                        assert_eq!(
                            double.calls.get(),
                            0,
                            "case {name}: the setup touched the body"
                        );
                        built.push(controller);
                        slots.push(Some(built.len() - 1));
                    }
                }
            }
            let prims: Vec<VehicleStatusPrim> = record
                .prims
                .iter()
                .zip(&slots)
                .zip(&names)
                .map(|((prim, slot), name)| VehicleStatusPrim {
                    local_id: prim.local_id,
                    name: name.as_str(),
                    physical: prim.physical,
                    vehicle: match slot {
                        Some(index) => Some(&built[*index]),
                        None => None,
                    },
                })
                .collect();

            let spoken = vehicle_status(
                &region,
                root_prompt,
                f32::from_bits(record.water_bits),
                record.backend_present,
                &prims,
            );
            assert_eq!(spoken.as_deref(), Some(body.as_str()), "case {name}");
        }
    }

    /// The report's own arms, each on a case the recording pins, so a port
    /// that dropped one answers a different fixture text.
    #[test]
    fn every_reported_arm_is_reached_by_a_recorded_case() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/jolt-file");
        let result =
            std::fs::read_to_string(root.join("vehicle-status/result.txt")).expect("result");
        let payload = result
            .strip_suffix('\n')
            .expect("trailing newline")
            .rsplit_once("\ndigest ")
            .expect("digest")
            .0
            .to_string();
        let bodies = parse_cases(&format!("{payload}\n"));
        for name in [
            "TYPE_NONE",
            "TYPE_SLED",
            "TYPE_CAR",
            "TYPE_BOAT",
            "TYPE_AIRPLANE",
            "TYPE_BALLOON",
            "TYPE_SAILBOAT",
            "TYPE_MOTORCYCLE",
        ] {
            assert!(
                bodies
                    .iter()
                    .any(|(_, body)| body.contains(&format!("type={name}"))),
                "no recorded case carries type={name}"
            );
        }
        for needle in [
            "NO prim has a vehicle.",
            "no backend.",
            "EXPECT for a live boat",
            "'PhysY' physical=Y",
            "'PhysN' physical=N",
            "type=TYPE_NONE active=N buoyancy=0.50 hoverHeight=0.00",
            "(water=20.0)",
            "(water=7.5)",
            "(water=0.0)",
            "(water=-1.5)",
        ] {
            assert!(
                bodies.iter().any(|(_, body)| body.contains(needle)),
                "no recorded case carries {needle}"
            );
        }
    }

    /// The four reads of one line, straight off the live controller: the
    /// documented boat preset, an overridden car, an untyped controller the
    /// float path alone left with, and every kind's member name.
    #[test]
    fn vehicle_info_reads_the_live_controller() {
        let mut boat = VehicleController::new(VehicleSettings::default(), 1.0, fixed_clock());
        boat.defer_state_changes = true;
        boat.process_type_change(3);
        assert_eq!(
            vehicle_info(&boat),
            "type=TYPE_BOAT active=Y buoyancy=1.00 hoverHeight=0.00"
        );

        let mut car = VehicleController::new(VehicleSettings::default(), 1.0, fixed_clock());
        car.defer_state_changes = true;
        car.process_type_change(2);
        let mut body = NeverTouched::default();
        car.process_float_param(27, -0.5, &mut body);
        car.process_float_param(24, 1.25, &mut body);
        assert_eq!(
            vehicle_info(&car),
            "type=TYPE_CAR active=Y buoyancy=-0.50 hoverHeight=1.25"
        );
        assert_eq!(body.calls.get(), 0, "the param path touched the body");

        // The float path alone leaves the type None and the active flag N,
        // with the override still stored: the reachable active=N the
        // recording carries.
        let mut untyped = VehicleController::new(VehicleSettings::default(), 1.0, fixed_clock());
        untyped.defer_state_changes = true;
        untyped.process_float_param(27, 0.5, &mut body);
        assert_eq!(
            vehicle_info(&untyped),
            "type=TYPE_NONE active=N buoyancy=0.50 hoverHeight=0.00"
        );
        assert_eq!(body.calls.get(), 0);

        for (code, name) in [
            (0, "TYPE_NONE"),
            (1, "TYPE_SLED"),
            (2, "TYPE_CAR"),
            (3, "TYPE_BOAT"),
            (4, "TYPE_AIRPLANE"),
            (5, "TYPE_BALLOON"),
            (10_001, "TYPE_SAILBOAT"),
            (10_002, "TYPE_MOTORCYCLE"),
        ] {
            let mut controller =
                VehicleController::new(VehicleSettings::default(), 1.0, fixed_clock());
            controller.process_type_change(code);
            assert_eq!(type_name(controller.vehicle_type()), name);
        }
    }

    /// The cap is the scene's own admission depth: one past it is refused and
    /// speaks nothing, the missing-backend line answers before the bound, and
    /// one at it reports, with the raw count in the header.
    #[test]
    fn the_report_refuses_past_the_prim_admission() {
        let mut prims: Vec<VehicleStatusPrim<'static>> = Vec::with_capacity(MAX_REPORTED_PRIMS + 1);
        for index in 0..=MAX_REPORTED_PRIMS {
            prims.push(VehicleStatusPrim {
                local_id: u32::try_from(index).expect("the index fits a LocalID"),
                name: "Bulk",
                physical: false,
                vehicle: None,
            });
        }
        assert_eq!(prims.len(), MAX_REPORTED_PRIMS + 1);

        assert!(
            vehicle_status("North", false, 20.0, true, &prims).is_none(),
            "a report past the cap is refused"
        );
        let report = ferroan_diag::render();
        assert!(
            report.contains(
                "limit physics.vehicle-status-prims hard refuse configured=8388606 observed=8388607 route=physics.vehicle-status"
            ),
            "{report}"
        );

        // The dispatch answers the missing backend before any bound (674-675).
        assert_eq!(
            vehicle_status("North", false, 20.0, false, &prims).as_deref(),
            Some("[JOLT SCENE] no backend.")
        );

        // One below the cap the same list reports, and the count in the
        // header is the raw one the pin prints.
        prims.pop();
        let spoken = vehicle_status("North", true, 20.0, true, &prims)
            .expect("a report at the cap is answered");
        assert!(
            spoken.starts_with(
                "[JOLT SCENE] --- region 'North' ---\n[JOLT SCENE] vehiclestatus: 8388606 prims, 0 with a vehicle controller (water=20.0):"
            ),
            "{}",
            &spoken[..spoken.floor_char_boundary(200.min(spoken.len()))]
        );
        assert!(spoken.contains("NO prim has a vehicle."));
        assert!(spoken.ends_with("not fall/sink."));
    }

    /// The `case NAME LEN` blocks of the result payload, byte-exact.
    fn parse_cases(payload: &str) -> Vec<(String, String)> {
        let bytes = payload.as_bytes();
        let mut cases = Vec::new();
        let mut index = 0;
        while index < bytes.len() {
            let line_end = bytes[index..]
                .iter()
                .position(|byte| *byte == b'\n')
                .map(|offset| index + offset)
                .unwrap_or(bytes.len());
            let line = &payload[index..line_end];
            index = line_end + 1;
            let Some(rest) = line.strip_prefix("case ") else {
                continue;
            };
            let (name, length) = rest
                .rsplit_once(' ')
                .unwrap_or_else(|| panic!("case header {line}"));
            let length: usize = length
                .parse()
                .unwrap_or_else(|error| panic!("case length: {error}"));
            let body = payload
                .get(index..index + length)
                .unwrap_or_else(|| panic!("case {name} body past the end"));
            index += length + 1;
            cases.push((name.to_string(), body.to_string()));
        }
        cases
    }

    /// The per-case records of `calls.txt`.
    fn parse_calls(text: &str) -> Vec<(String, CaseRecord)> {
        let mut records: Vec<(String, CaseRecord)> = Vec::new();
        let mut current: Option<(String, CaseRecord)> = None;
        for line in text.lines() {
            if line == "format 1"
                || line.starts_with("source ")
                || line.starts_with("dispatch ")
                || line.starts_with("region ")
                || line.starts_with("settings ")
                || line.starts_with("clock ")
            {
                continue;
            }
            if let Some(name) = line.strip_prefix("case ") {
                if let Some(done) = current.take() {
                    records.push(done);
                }
                current = Some((
                    name.to_string(),
                    CaseRecord {
                        console: String::new(),
                        backend_present: true,
                        water_bits: 0,
                        prims: Vec::new(),
                    },
                ));
                continue;
            }
            let (_, record) = current.as_mut().expect("a case before its lines");
            if let Some(scope) = line.strip_prefix("console ") {
                record.console = scope.to_string();
            } else if line == "backend none" {
                record.backend_present = false;
            } else if line == "backend present" {
                record.backend_present = true;
            } else if let Some(water) = line.strip_prefix("water ") {
                record.water_bits = u32::from_str_radix(water, 16).expect("water bits");
            } else if let Some(prim) = line.strip_prefix("prim ") {
                if prim != "none" {
                    record.prims.push(parse_prim(prim));
                }
            } else {
                panic!("unexpected calls line {line:?}");
            }
        }
        if let Some(done) = current {
            records.push(done);
        }
        records
    }

    /// One `prim` line: the identity, the name as hex bytes, then either
    /// `vehicle none` or the type code, the float overrides in call order and
    /// the four read-backs the pin's own members answered.
    fn parse_prim(text: &str) -> PrimRecord {
        // The caller stripped the leading "prim ", so the fields are the
        // LocalID, the physical flag, the name's hex, "vehicle" and the tail.
        let fields: Vec<&str> = text.split(' ').collect();
        assert!(
            fields.len() >= 5,
            "a prim line with fewer than five fields: {text}"
        );
        assert_eq!(fields[3], "vehicle", "{text}");
        let local_id = fields[0].parse().expect("local id");
        let physical = fields[1] == "1";
        let name = decode_text(fields[2]);
        let vehicle = if fields[4] == "none" {
            None
        } else {
            assert_eq!(fields[4], "type", "{text}");
            Some(parse_setup(&fields[5..]))
        };
        PrimRecord {
            local_id,
            physical,
            name,
            vehicle,
        }
    }

    /// The setup tail of one `prim` line, after `vehicle type`: the type code
    /// or "-", the float overrides in call order, then the read-backs.
    fn parse_setup(fields: &[&str]) -> VehicleSetup {
        let type_code = if fields.first() == Some(&"-") {
            None
        } else {
            Some(
                fields
                    .first()
                    .expect("a type code")
                    .parse()
                    .expect("type code"),
            )
        };
        let mut floats = Vec::new();
        let mut index = 1;
        while fields.get(index) == Some(&"float") {
            let code = fields
                .get(index + 1)
                .expect("a float code")
                .parse()
                .expect("float code");
            let value = bits(fields.get(index + 2).expect("a float value"));
            floats.push((code, value));
            index += 3;
        }
        assert_eq!(
            fields.get(index),
            Some(&"reported"),
            "the read-backs follow"
        );
        VehicleSetup {
            type_code,
            floats,
            reported_type: fields
                .get(index + 1)
                .expect("the reported type")
                .to_string(),
            reported_active: *fields.get(index + 2).expect("the active flag") == "1",
            buoyancy_bits: raw_bits(fields.get(index + 3).expect("the buoyancy bits")),
            hover_bits: raw_bits(fields.get(index + 4).expect("the hover bits")),
        }
    }

    fn decode_text(hex: &str) -> String {
        let bytes: Vec<u8> = hex
            .as_bytes()
            .chunks(2)
            .map(|pair| {
                u8::from_str_radix(std::str::from_utf8(pair).expect("an ascii pair"), 16)
                    .expect("a hex byte")
            })
            .collect();
        String::from_utf8(bytes).expect("a utf8 name")
    }

    fn line_value<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
        text.lines().find_map(|line| line.strip_prefix(prefix))
    }

    fn bits(text: &str) -> f32 {
        f32::from_bits(raw_bits(text))
    }

    fn raw_bits(text: &str) -> u32 {
        u32::from_str_radix(text, 16).expect("float bits")
    }
}
