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
// EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
// WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE CONTRIBUTORS BE LIABLE FOR ANY
// DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
// (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
// LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
// ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
// SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Also cited, under its own notice (BSD-3-Clause (Halcyon)):
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs.
// Also cited, under its own notice (MPL-2.0):
//   Source/Phlox.ScriptEngine/SlConst.cs.
// Also cited, under its own notice (Apache-2.0):
//   Source/InWorldz.Phlox/Types/LSLList.cs,
//   Source/InWorldz.Phlox/Compiler/TypesVisitor.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/OpenSim.Region.CoreModules/World/LightShare/EnvironmentModule.cs
//   Source/Phlox.ScriptEngine/SlConst.cs
//   Source/OpenSim.Region.CoreModules/World/Permissions/PermissionsModule.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.Permissions.cs
//   Source/InWorldz.Phlox/Types/LSLList.cs
//   Source/InWorldz.Phlox/Compiler/TypesVisitor.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneBase.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The three environment calls' frame half (Q462, P4.G7.10), in its own file
//! under the row's busy-file rule as Q461's sun, moon and day module is:
//! `frame.rs` carries the `mod` line and the three dispatch arms and adds no
//! import. `llGetEnvironment`, `llSetEnvironment` and `llReplaceEnvironment`
//! are `LSLSystemAPI.cs` 20807-20895, 20897-20955 and 20957-21001 at Pin10
//! 7dbaf74dd6d4c520d31875b7e37a31fade29323a, and all three reach the
//! environment through the one door Q803 installed —
//! [`TerrainFrame::set_environment_module`](crate::environment_door) — with no
//! second way in and no environment state of this crate's own.
//!
//! **The gate is the host's, not the argument's.** Both setters take a
//! `Vector3 pos` and neither reads it: `llSetEnvironment`'s permission test
//! (20903-20904) and `llReplaceEnvironment`'s (20963-20964) both hand
//! `World.LandChannel.GetLandObject` the host's `m_host.AbsolutePosition`, and
//! `llGetEnvironment` computes `float altitude = pos.Z;` (20813) and never
//! reads it again. The argument's own use is the one the *getter* makes of it:
//! `GetDayLength(pos)`, `GetSunRot(pos)` and the four other position forms read
//! the parcel at `pos` and its Z as the altitude. `pos` is therefore carried
//! for the getter and dropped for the two setters, which is the pin's shape and
//! not an omission.
//!
//! **One shout, not one per parameter.** `ShoutError` (658-663) is a
//! `HostSimChat` on the debug channel and both setters' loops can reach it once
//! per unknown parameter, in the order the walk meets them, while
//! [`SceneAnswer::ValueDelayed`] carries one `shout` and no more. This answers
//! the first and drops the rest, which is the gap Q491's
//! `llParcelMediaCommandList` records at [docs/found/Q491.md](../../../../docs/found/Q491.md)
//! and that a widening of the bridge, not this row, would close. A refusal
//! drops it too, for the reason Q491's does: the pin spoke each shout as the
//! walk met it and then threw, and [`SceneAnswer::Failed`] carries no shout.
//!
//! **What a set changes reaches the module, and the store and the refresh ride
//! a region-side job.** The pin mutates the object `GetRegionEnvironment()`
//! returned — the stored row when the region has one and `m_DefaultEnv` when it
//! does not (`EnvironmentModule.cs` 1007-1010) — and then stores it and asks
//! for the light-share refresh (20949-20953, 20986-20990). This half performs
//! the mutation, so every later read on the frame thread sees it. Neither the
//! store nor the refresh can run here: the refresh's spec carries two closures
//! the region builds and the scene crate cannot — the caps registration and the
//! event sink, as `crate::light_share::RefreshSpec`'s own field comments say —
//! and the store is a database write that would stall the frame loop. Both ride
//! [`Scene::admit_environment_store`], the queue Q803's settings-save door
//! shaped, and the region-side completion that runs them is
//! `ferroan_region::light_share_push::store_region_environment`.

use super::*;

use ferroan_scripting::unix_time_since_epoch_secs;

/// `SlConst.cs` 80: `ENV_OK`, the answer every path that reaches the end of
/// either setter gives. It is the only success code the row has —
/// `ENV_NOT_EXPERIENCE` (-1, 81), `ENV_NO_EXPERIENCE_PERMISSION` (-2),
/// `ENV_NO_ENVIRONMENT` (-3), `ENV_INVALID_AGENT` (-4) and `ENV_INVALID_RULE`
/// (-5) belong to Q463's two agent calls, which none of these three reaches.
/// The `-1` the setters do answer is the literal at 20901, 20907 and 20911 and
/// is `ENV_NOT_EXPERIENCE`'s value by coincidence and not by name.
const ENV_OK: i32 = 1;

/// `LSLSystemAPI.cs` 20804-20805: the two parameters both setters write and the getter
/// reads from the module. Every other parameter of the getter's switch is one
/// of the nine `SKY_*` codes at `SlConst.cs` 385-393.
const ENV_DAY_LENGTH: i32 = 200;
const ENV_DAY_OFFSET: i32 = 201;

/// `SlConst.cs` 385-393, the nine sky parameters `llGetEnvironment` answers
/// from literals the body carries and not from the module. The codes are
/// `ViewerSky`'s and not an enumeration of this row's own.
const SKY_AMBIENT: i32 = 0;
const SKY_CLOUDS: i32 = 2;
const SKY_DOME: i32 = 4;
const SKY_GAMMA: i32 = 5;
const SKY_GLOW: i32 = 6;
const SKY_MOON: i32 = 9;
const SKY_STAR_BRIGHTNESS: i32 = 13;
const SKY_SUN: i32 = 14;
const SKY_TRACKS: i32 = 15;

/// The day-length window both setters apply, in seconds: `llSetEnvironment`'s
/// `dayLen >= 14400 && dayLen <= 604800` test (20926), inside which the value
/// is stored as it came, and `llReplaceEnvironment`'s
/// `Math.Clamp(day_length, 14400, 604800)` (20975), which reaches the same two
/// ends from either side. Four hours and a week. The two part company on what
/// they do outside it — one writes nothing, one clamps — and not on the bounds.
const DAY_LENGTH_MIN: i32 = 14_400;
const DAY_LENGTH_MAX: i32 = 604_800;

/// The three answers the shared permission gate gives, and why the pin's throw
/// is not one of its refusals.
enum EnvironmentGate {
    /// `CanEditParcelProperties` answered true (20903, 20963).
    Open,
    /// It answered false: the body shouts and answers -1 (20905-20908,
    /// 20965-20968).
    Refused,
    /// The pin threw before it answered. `World.LandChannel.GetLandObject` had
    /// no land channel to answer with, or answered null and
    /// `GenericParcelOwnerPermission` (PermissionsModule.cs 1138-1153) read
    /// `parcel.LandData.OwnerID` off it with no null test — the second throw
    /// only once a permissions module subscribes, `Scene.Permissions.cs` 953
    /// making the handler optional.
    Gone,
}

/// `Convert.ToInt32(object)` over the kinds an `LSLList` element can be, with
/// the body's `try`/`catch { continue; }` (20820-20822, 20917-20918) read as
/// `None`.
///
/// The engine's own list of the three kinds a list carries is
/// `LSLList.GetLSLIntegerItem`'s test (InWorldz.Phlox/Types/LSLList.cs
/// 414-435): `int`, `float` and `string`, and nothing else. An `int` is itself.
/// A `float` goes through the CLR's widening and rounding, which rounds half to
/// **even** and not toward zero — so 14400.5 answers 14400 and 14401.5 answers
/// 14402 — and a result the checked conversion cannot hold answers `None` as
/// the overflow the `catch` takes. A `string` is parsed as `Convert.ToInt32`
/// parses one and unparseable text, the empty string included, answers `None`.
/// A `null` element is `0`, the CLR's own answer for a null argument. A vector,
/// a rotation or a nested list throws `InvalidCastException` and answers `None`
/// with it. The nested list is the one of the three no script can produce: the
/// pin's compiler refuses a list literal whose element is a list
/// (`Compiler/TypesVisitor.cs` 852-853), so that arm is code parity reached only
/// through the bridge, and the recording set carries no case for it.
///
/// This is *not* [`crate::cast_ray::integer_item`], which Ferroan's particle
/// casts use and which is the engine's `GetLSLIntegerItem` — a different
/// conversion that truncates toward zero and answers `i32::MIN` for an
/// out-of-range float, where `Convert.ToInt32` throws. The two part company on
/// exactly the shapes this row's lists carry, so the conversion is its own, and
/// [docs/found/Q462.md](../../../../docs/found/Q462.md) names the shapes the
/// recording has to confirm rather than a reading this file settles alone.
fn convert_to_int32(entry: &ListValue) -> Option<i32> {
    match entry {
        ListValue::Null => Some(0),
        ListValue::Int(value) => Some(*value),
        ListValue::Float(value) => float_to_int32(*value),
        // A key element is text as far as `Convert.ToInt32` is concerned: the
        // engine hands it the key's string form, which is the shape
        // `CastToInt`-shaped text parsing is given elsewhere in the crate.
        ListValue::Text(text) | ListValue::Key(text) => match std::str::from_utf8(text) {
            Ok(text) => text_to_int32(text),
            Err(_) => None,
        },
        ListValue::Vector(_) | ListValue::Rotation(_) | ListValue::List(_) => None,
    }
}

/// `Convert.ToInt32(float)`: the value widens to a `double`, rounds half to
/// even, and a result outside `i32` answers the `OverflowException` the
/// caller's `catch` takes. A non-finite value never reaches an `i32` and
/// answers `None` with it.
fn float_to_int32(value: f32) -> Option<i32> {
    let value = f64::from(value);
    if !value.is_finite() {
        return None;
    }
    let floor = value.floor();
    let fraction = value - floor;
    let rounded = if fraction > 0.5 {
        floor + 1.0
    } else if fraction < 0.5 {
        floor
    } else if floor % 2.0 == 0.0 {
        // Exactly half and the lower neighbour is even: it stays.
        floor
    } else {
        // Exactly half and the lower neighbour is odd: it moves up.
        // `(-2.5).floor()` is `-3.0`, odd, and the answer is `-2.0`.
        floor + 1.0
    };
    if rounded < f64::from(i32::MIN) || rounded > f64::from(i32::MAX) {
        return None;
    }
    Some(rounded as i32)
}

/// `Convert.ToInt32(string)`: `int.Parse` under `NumberStyles.Integer`, which
/// trims the six code points U+0009 through U+000D and U+0020 from both ends,
/// allows a leading sign and nothing else — no thousands separator, no radix
/// prefix, no decimal point. An empty or unparseable string throws
/// `FormatException`, which the caller's `catch` takes; a null string is `0`,
/// and the empty string is not null.
fn text_to_int32(text: &str) -> Option<i32> {
    // The trimmed set is written out rather than named, because neither of
    // Rust's two whitespace predicates is the pin's: `is_ascii_whitespace`
    // drops U+000B, which `NumberStyles.Integer` takes, and `is_whitespace` is
    // the Unicode set, which is twenty-five code points and so takes the
    // nineteen beyond the six that the pin refuses. Measured on .NET 10.0.15
    // through `Convert.ToInt32` over all twenty-five, and carried by the three
    // `conv-*` cases the `environment` recording records; the walk that refuses
    // the nineteen is `the_conversion_trims_the_pins_six_and_no_more`, and
    // `xmlrpc.rs`'s `trim_pin_whitespace` keeps the narrower five on purpose
    // because that route's own deserializer throws on U+000B first
    // (`docs/found/Q462.md`).
    let trimmed = text.trim_matches(|c: char| matches!(c, '\t'..='\r' | ' '));
    let (negative, digits) = match trimmed.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, trimmed.strip_prefix('+').unwrap_or(trimmed)),
    };
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let parsed = digits.parse::<i64>().ok()?;
    let signed = if negative { -parsed } else { parsed };
    i32::try_from(signed).ok()
}

/// The pin's null host throwing on `.OwnerID` and `.AbsolutePosition`, as Q461's
/// `gone_host` answers the same read for the same pin lines — a per-row copy,
/// kept because hoisting it would edit two rows' files, as `scene_sun_moon_day.rs`
/// records at its own three.
fn environment_gone_host(function: &str) -> SceneAnswer {
    SceneAnswer::Failed(
        format!("{function}: the calling part is gone, which the pin's null host throws on").into(),
    )
}

/// The pin's null land channel, which Q461's `gone_land_channel` states for the
/// getter: `m_landChannel` is assigned only inside `RegionLoaded`
/// (`EnvironmentModule.cs` 144) and dereferenced with no null check at 989, so
/// a position-form read before the region loads throws. This row reaches the
/// same read twice more, in the two setters at 20904 and 20964 on
/// `World.LandChannel` rather than on the module's own field, and then hands
/// what it answers to [`Self::environment_gate`], whose second arm is a null
/// land object: the pin's `GetLandObject` answers null for a position outside
/// the land list and `GenericParcelOwnerPermission` reads `parcel.LandData`
/// off it at `PermissionsModule.cs` 1140 with no test of its own. Two throws
/// and one refusal, because the pin answers a script neither and the text names
/// the read both make. Q461's wording word for word, so a readout names the same
/// thing whichever row reached it.
fn environment_gone_land(function: &str) -> SceneAnswer {
    SceneAnswer::Failed(
        format!(
            "{function}: the region holds no land channel, which the pin's parcel lookup throws on"
        )
        .into(),
    )
}

/// The pin's null environment, the module installed and holding none, which
/// Q461's `gone_environment` states for its region forms and this row reaches
/// inside `GetEnvironment(pos)`: that ends at the same `m_scene.RegionEnvironment
/// ?? m_DefaultEnv` (993) and answers null when the parcel carries no
/// environment of its own and neither slot has one, so `GetDayLength(pos)`
/// dereferences it at 1099-1102 and the four sun and moon forms after it do the
/// same. The port's `None` is those two slots empty. Q461's wording word for
/// word, for the same reason [`Self::environment_gone_land`] keeps its own.
fn environment_gone_module(function: &str) -> SceneAnswer {
    SceneAnswer::Failed(
        format!("{function}: the environment module holds no environment, which the pin throws on")
            .into(),
    )
}

impl Scene {
    /// The calling part's owner, `m_host.OwnerID` (20903, 20963): the object's
    /// owner, which for a deeded object is the group and not the avatar who rezd
    /// it — `ReturnHost`'s reading of the same pin line. `None` is the gone or
    /// hidden part, and the pin meets it as a null host.
    fn environment_host_owner(&self, call: &SceneCall) -> Option<Uuid> {
        let local_id = self.scene_owner_local(&call.owner)?;
        self.objects.script_part(local_id).map(|part| part.owner_id)
    }

    /// The host's absolute position, `m_host.AbsolutePosition` (20904, 20964):
    /// the part's own world position, resolved the way Q461's
    /// `day_cycle_host_position` resolves the same read. `None` is the gone host
    /// above.
    fn environment_host_position(&self, call: &SceneCall) -> Option<[f32; 3]> {
        let local_id = self.scene_owner_local(&call.owner)?;
        self.objects
            .part_pose(local_id)
            .map(|pose| pose.world_position)
    }

    /// `CanEditParcelProperties(m_host.OwnerID, GetLandObject(x, y), 0, false)`
    /// (20903-20904, 20963-20964), the one permission question both setters ask
    /// and the only gate either has. The powers argument is the pin's `0` — no
    /// group power at all — and `allowEstateManager` its `false`, so an estate
    /// manager who is neither the parcel's owner nor an administrator is refused
    /// here exactly as
    /// [`parcel_owner_permission`](crate::parcels::edit::parcel_owner_permission)
    /// documents for that pair (TB233, section 5 question 11 of the plan).
    ///
    /// The receiver is not a module. `World.Permissions` is the scene's own
    /// `ScenePermissions` (`SceneBase.cs` 168-169, built unconditionally at
    /// `Scene.cs` 1277), and its `CanEditParcelProperties`
    /// (`Scene.Permissions.cs` 942-953) is a fan-out over
    /// `OnEditParcelProperties` that answers `true` when nothing subscribes, at
    /// 953. `DefaultPermissionsModule` subscribes at `PermissionsModule.cs` 273
    /// and its private handler is 1405-1411. [`PermissionMode`] carries both
    /// arms — `NoModule` is the no-subscriber one and answers `true` the same
    /// way — so a test that wants this gate to refuse has to ask for `Enforce`.
    fn environment_gate(&self, agent: Uuid, position: [f32; 3]) -> EnvironmentGate {
        let Some(map) = self.parcels.clone() else {
            // The pin's `World.LandChannel` before `RegionLoaded` assigned it,
            // which the module's own null test at `EnvironmentModule.cs`
            // 144-149 proves it can be, and so a null reference on
            // `GetLandObject`.
            return EnvironmentGate::Gone;
        };
        let Some(parcel) = map.at_metres(position[0], position[1]) else {
            // `GetLandObject` answered null: the position is outside the
            // region's land list, and the pin reads `.LandData` off it.
            return EnvironmentGate::Gone;
        };
        let groups = self.login_groups(agent);
        let (administrator, _estate_staff, _estate, _resell) = self.edit_answers(&map, agent);
        let allowed = crate::parcels::edit::parcel_owner_permission(
            agent,
            parcel,
            0,
            administrator,
            self.permission_mode,
            &|group| groups.get(&group).copied(),
            false,
        );
        if allowed {
            EnvironmentGate::Open
        } else {
            EnvironmentGate::Refused
        }
    }

    /// `llGetEnvironment` (20807-20895): the module's answer for each parameter
    /// the script names, in the order it names them, as a flat list.
    ///
    /// No module answers the empty list (20809-20810) — not a refusal, the pin's
    /// own `return new LSLList()` — and that is the only branch that answers
    /// without one. With a module, the walk takes **every** element (20818:
    /// `i < paramList.Length`, one parameter per element and not the setter's
    /// pairs), skips the ones `Convert.ToInt32` cannot take, and answers each
    /// named parameter's value.
    ///
    /// Four of the eleven arms read the module and seven are literals the body
    /// carries: `ENV_DAY_LENGTH` and `ENV_DAY_OFFSET` are the module's position
    /// forms, and `SKY_SUN` and `SKY_MOON` are the sun's and moon's rotation and
    /// direction at `pos` with the scale, brightness and default-texture words
    /// the body fixes beside them. The seven wholly literal arms are copied at
    /// the body's own order and value, because a viewer reads the positions in
    /// the list and not the names, and `SKY_MOON`'s five elements are not in the
    /// order its two locals were computed.
    ///
    /// An unknown parameter shouts and adds nothing (20888-20891); the first
    /// shout is this answer's and the rest are the divergence the module doc
    /// names. A position form the module cannot answer refuses the whole call,
    /// which is the pin's null land channel throwing out of `GetEnvironment` and
    /// losing the list built so far with it.
    ///
    /// The pin's comment at 20814-20816 reads "If pos.X == -1 and pos.Y == -1,
    /// use region environment / Otherwise use parcel environment at that
    /// position (we use region for both since OpenSim parcel environments share
    /// the same ViewerEnvironment in most setups)", and the body contradicts the
    /// second half: the position forms look the parcel up at `pos` and take its
    /// Z as the altitude. [docs/found/Q462.md](../../../../docs/found/Q462.md)
    /// records it.
    pub(super) fn scene_get_environment(&self, call: &SceneCall) -> SceneAnswer {
        let Some(shared) = self.environment.as_ref() else {
            // 20809-20810: no module, an empty list, no refusal.
            return SceneAnswer::Value(SceneValue::List(Vec::new()));
        };
        let position = call.args.vectors.first().copied().unwrap_or([0.0; 3]);
        let entries: &[ListValue] = call.args.lists.first().map(Vec::as_slice).unwrap_or(&[]);
        // The pin reads the wall clock inside the module
        // (`Util.UnixTimeSinceEpochSecs`, `EnvironmentModule.cs` 1016) and has
        // no seam; Q461 injects one the same way and a recording's instants read
        // through it.
        let now = unix_time_since_epoch_secs(self.wall_now());
        let module = shared.blocking_lock();
        let parcels = self.parcels.as_deref();
        let mut out: Vec<ListValue> = Vec::new();
        let mut shout: Option<String> = None;
        for entry in entries {
            let Some(param) = convert_to_int32(entry) else {
                // 20820-20822: the conversion threw, the element is skipped.
                continue;
            };
            match param {
                // The six position forms share one shape and two refusals, both
                // of them Q461's. The first is no parcel map at all, which the
                // pin meets as `World.LandChannel` being null before
                // `RegionLoaded` assigned it (`EnvironmentModule.cs` 144-149)
                // and throws on `m_landChannel.GetLandObject` at 989. The
                // second is the module answering `None`, which is the pin
                // answering null at 993 when both of its slots are empty. A
                // parcel the map cannot answer for is neither: the pin falls
                // back at 993 and the module falls back the same way, and so
                // does one whose cell carries no environment. In both arms the
                // pin throws at the caller, which dereferences the null, and
                // loses the list built so far with it — so each is a
                // whole-call refusal, as Q461's `day_cycle_position` makes them.
                ENV_DAY_LENGTH => {
                    let Some(parcels) = parcels else {
                        return environment_gone_land("llGetEnvironment");
                    };
                    match module.get_day_length_at(parcels, position) {
                        Some(value) => out.push(ListValue::Int(value)),
                        None => return environment_gone_module("llGetEnvironment"),
                    }
                }
                ENV_DAY_OFFSET => {
                    let Some(parcels) = parcels else {
                        return environment_gone_land("llGetEnvironment");
                    };
                    match module.get_day_offset_at(parcels, position) {
                        Some(value) => out.push(ListValue::Int(value)),
                        None => return environment_gone_module("llGetEnvironment"),
                    }
                }
                // 20832-20840: the rotation, then the scale, then the direction.
                // The pin computes both locals before the adds and appends the
                // direction last.
                SKY_SUN => {
                    let Some(parcels) = parcels else {
                        return environment_gone_land("llGetEnvironment");
                    };
                    let Some(rotation) = module.get_sun_rot_at(parcels, position, now) else {
                        return environment_gone_module("llGetEnvironment");
                    };
                    let Some(direction) = module.get_sun_dir_at(parcels, position, now) else {
                        return environment_gone_module("llGetEnvironment");
                    };
                    out.push(ListValue::Rotation(rotation));
                    out.push(ListValue::Float(1.0));
                    out.push(ListValue::Vector(direction));
                }
                // 20841-20851: rotation, scale, brightness, the
                // default-texture word, then the direction — five elements, and
                // the direction is last though the pin computed it second.
                SKY_MOON => {
                    let Some(parcels) = parcels else {
                        return environment_gone_land("llGetEnvironment");
                    };
                    let Some(rotation) = module.get_moon_rot_at(parcels, position, now) else {
                        return environment_gone_module("llGetEnvironment");
                    };
                    let Some(direction) = module.get_moon_dir_at(parcels, position, now) else {
                        return environment_gone_module("llGetEnvironment");
                    };
                    out.push(ListValue::Rotation(rotation));
                    out.push(ListValue::Float(0.5));
                    out.push(ListValue::Float(1.0));
                    out.push(ListValue::Int(1));
                    out.push(ListValue::Vector(direction));
                }
                // 20852-20859: the three sky-track altitudes. Track 1 is ground
                // level and is not in the list.
                SKY_TRACKS => {
                    out.push(ListValue::Float(1000.0));
                    out.push(ListValue::Float(2000.0));
                    out.push(ListValue::Float(3000.0));
                }
                SKY_AMBIENT => out.push(ListValue::Vector([0.25, 0.25, 0.26])),
                SKY_GAMMA => out.push(ListValue::Float(1.0)),
                SKY_GLOW => {
                    out.push(ListValue::Float(0.5));
                    out.push(ListValue::Float(0.1));
                }
                SKY_STAR_BRIGHTNESS => out.push(ListValue::Float(256.0)),
                SKY_DOME => {
                    out.push(ListValue::Float(0.96));
                    out.push(ListValue::Float(15000.0));
                    out.push(ListValue::Float(1605.0));
                }
                SKY_CLOUDS => {
                    out.push(ListValue::Vector([0.41, 0.41, 0.41]));
                    out.push(ListValue::Float(0.27));
                    out.push(ListValue::Float(0.42));
                    out.push(ListValue::Float(0.0));
                    out.push(ListValue::Vector([0.01, 0.01, 0.0]));
                    out.push(ListValue::Vector([1.0, 0.53, 1.0]));
                    out.push(ListValue::Vector([1.0, 0.52, 1.0]));
                    out.push(ListValue::Int(1));
                }
                // 20888-20891: the unknown parameter shouts and adds nothing.
                _ => {
                    if shout.is_none() {
                        shout = Some(script_error_shout(&format!(
                            "llGetEnvironment: unknown parameter {param}"
                        )));
                    }
                }
            }
        }
        match shout {
            Some(shout) => SceneAnswer::ValueDelayed {
                value: SceneValue::List(out),
                sleep_ms: 0,
                shout: Some(shout),
            },
            None => SceneAnswer::Value(SceneValue::List(out)),
        }
    }

    /// `llSetEnvironment` (20897-20955): the two day fields, gated, and
    /// `ENV_OK` on every path that reaches the end.
    ///
    /// The order is the pin's: the module (20900-20901), the permission gate on
    /// the host's own parcel (20903-20908), the region environment (20910-20911),
    /// then the walk. The first of the three refusals answers -1 and shouts; the
    /// second and third answer -1 silently, because 20901 and 20911 carry no
    /// `ShoutError` and 20906 does.
    ///
    /// The walk takes pairs while `i < paramList.Length - 1` (20914), so a list
    /// of one element writes nothing and a list of three writes only its first
    /// pair; the odd trailing element is never read. The key conversion has its
    /// own `catch` (20917-20918) and so does each value's (20923-20932,
    /// 20935-20941), and a value that fails either is skipped without a shout.
    /// `ENV_DAY_LENGTH` writes only inside the window at 20926-20930 and
    /// `ENV_DAY_OFFSET` writes unconditionally at 20937-20939; anything else
    /// shouts "not yet supported for setting" (20943-20945) and changes nothing.
    /// A change stores and refreshes (20949-20953), which is the region-side job
    /// the module doc names.
    pub(super) fn scene_set_environment(&mut self, call: &SceneCall) -> SceneAnswer {
        let Some(shared) = self.environment.clone() else {
            // 20900-20901: no module, -1, no shout.
            return SceneAnswer::Value(SceneValue::Int(-1));
        };
        let Some(owner) = self.environment_host_owner(call) else {
            return environment_gone_host("llSetEnvironment");
        };
        let Some(position) = self.environment_host_position(call) else {
            return environment_gone_host("llSetEnvironment");
        };
        match self.environment_gate(owner, position) {
            EnvironmentGate::Open => {}
            EnvironmentGate::Gone => return environment_gone_land("llSetEnvironment"),
            // 20905-20908.
            EnvironmentGate::Refused => {
                return SceneAnswer::ValueDelayed {
                    value: SceneValue::Int(-1),
                    sleep_ms: 0,
                    shout: Some(script_error_shout(
                        "llSetEnvironment: insufficient permissions",
                    )),
                };
            }
        }
        let entries: &[ListValue] = call.args.lists.first().map(Vec::as_slice).unwrap_or(&[]);
        // `blocking_lock` and not a mutable variant: tokio's `Mutex` has no
        // `blocking_lock_mut`, and the guard's own `DerefMut` is what makes the
        // writes below reach the module. The frame loop is a plain thread, so
        // blocking on it is the honest wait and not a yield to a scheduler this
        // thread does not live in, as Q461's `day_cycle_module` records.
        let mut module = shared.blocking_lock();
        // 20910-20911: the region environment, then the default, and -1 with no
        // shout when neither is there. The walk below cannot mark a change on a
        // null environment — `get_region_environment_mut` answers `None` on the
        // same state — so this arm and the writes agree on one answer.
        if module.get_region_environment().is_none() {
            return SceneAnswer::Value(SceneValue::Int(-1));
        }
        let mut changed = false;
        let mut shout: Option<String> = None;
        let mut index = 0usize;
        // 20914: `i < paramList.Length - 1`, so the last element of an odd list
        // is never a key; `entries.len() - 1` would underflow on an empty list
        // where the CLR's `0 - 1` is `-1` and the loop never runs.
        while index + 1 < entries.len() {
            let Some(param) = convert_to_int32(&entries[index]) else {
                index += 2;
                continue;
            };
            match param {
                ENV_DAY_LENGTH => {
                    if let Some(value) = convert_to_int32(&entries[index + 1])
                        .filter(|value| (DAY_LENGTH_MIN..=DAY_LENGTH_MAX).contains(value))
                        && let Some(environment) = module.get_region_environment_mut()
                    {
                        environment.day_length = value;
                        changed = true;
                    }
                }
                ENV_DAY_OFFSET => {
                    if let Some(value) = convert_to_int32(&entries[index + 1])
                        && let Some(environment) = module.get_region_environment_mut()
                    {
                        environment.day_offset = value;
                        changed = true;
                    }
                }
                _ => {
                    if shout.is_none() {
                        shout = Some(script_error_shout(&format!(
                            "llSetEnvironment: parameter {param} not yet supported for setting"
                        )));
                    }
                }
            }
            index += 2;
        }
        if changed {
            self.admit_environment_store();
        }
        match shout {
            Some(shout) => SceneAnswer::ValueDelayed {
                value: SceneValue::Int(ENV_OK),
                sleep_ms: 0,
                shout: Some(shout),
            },
            None => SceneAnswer::Value(SceneValue::Int(ENV_OK)),
        }
    }

    /// `llReplaceEnvironment` (20957-21001): the same gate, the same two fields,
    /// and `ENV_OK`.
    ///
    /// Two of the five arguments are read by nothing — `pos` and `track` appear
    /// in no statement of the body — and the third, `environment`, is logged and
    /// no further: the pin's own comment at 20992-20994 reads "Full asset loading
    /// is not implemented yet — only day_length and day_offset changes are
    /// applied", and 20995-20998 logs the asset's name on `Information`. There
    /// is no asset fetch on this path and no asset test, so the row's "an asset
    /// that is not a setting" clause has no arm here; the test that clause
    /// describes is `llReplaceAgentEnvironment`'s (21087-21088, Q463's), and
    /// [docs/found/Q462.md](../../../../docs/found/Q462.md) records that rather
    /// than an invented fetch.
    ///
    /// The day length is clamped and not refused: `day_length > 0` admits every
    /// positive value and `Math.Clamp(day_length, 14400, 604800)` (20975-20977)
    /// brings 1 up to 14400 and a week and a day down to 604800, where
    /// `llSetEnvironment`'s test (20926) writes nothing outside the window. The
    /// day offset is written for every value but `-1` (20980-20983). Both are
    /// silent: this body has no `ShoutError` of its own beyond the gate's, and
    /// the log line is not a shout.
    pub(super) fn scene_replace_environment(&mut self, call: &SceneCall) -> SceneAnswer {
        let Some(shared) = self.environment.clone() else {
            // 20960-20961.
            return SceneAnswer::Value(SceneValue::Int(-1));
        };
        let Some(owner) = self.environment_host_owner(call) else {
            return environment_gone_host("llReplaceEnvironment");
        };
        let Some(position) = self.environment_host_position(call) else {
            return environment_gone_host("llReplaceEnvironment");
        };
        match self.environment_gate(owner, position) {
            EnvironmentGate::Open => {}
            EnvironmentGate::Gone => return environment_gone_land("llReplaceEnvironment"),
            // 20965-20968.
            EnvironmentGate::Refused => {
                return SceneAnswer::ValueDelayed {
                    value: SceneValue::Int(-1),
                    sleep_ms: 0,
                    shout: Some(script_error_shout(
                        "llReplaceEnvironment: insufficient permissions",
                    )),
                };
            }
        }
        let name = call
            .args
            .texts
            .first()
            .map(|text| String::from_utf8_lossy(text).into_owned())
            .unwrap_or_default();
        // The trampoline's slot order for `args=vsiii`: one vector at slot 0, one
        // text at slot 0, and the three integers at 0, 1 and 2 in the body's own
        // parameter order, so slot 0 is `track` and slot 2 is `day_offset`.
        // Slots are counted per kind and not per argument.
        let day_length = call.args.ints.get(1).copied().unwrap_or(0);
        let day_offset = call.args.ints.get(2).copied().unwrap_or(0);
        // `blocking_lock` and not a mutable variant: tokio's `Mutex` has no
        // `blocking_lock_mut`, and the guard's own `DerefMut` is what makes the
        // writes below reach the module. The frame loop is a plain thread, so
        // blocking on it is the honest wait and not a yield to a scheduler this
        // thread does not live in, as Q461's `day_cycle_module` records.
        let mut module = shared.blocking_lock();
        if module.get_region_environment().is_none() {
            // 20970-20971.
            return SceneAnswer::Value(SceneValue::Int(-1));
        }
        let mut changed = false;
        if day_length > 0 {
            let value = day_length.clamp(DAY_LENGTH_MIN, DAY_LENGTH_MAX);
            if let Some(environment) = module.get_region_environment_mut() {
                environment.day_length = value;
                changed = true;
            }
        }
        if day_offset != -1
            && let Some(environment) = module.get_region_environment_mut()
        {
            environment.day_offset = day_offset;
            changed = true;
        }
        drop(module);
        if changed {
            self.admit_environment_store();
        }
        if !name.is_empty() {
            // 20995-20998: the pin's `m_log.LogInformation`, which is not a shout
            // and reaches no script. `tracing` and not `log` for the reason
            // `scene_environment_door.rs` gives at its closed queue's own drop:
            // no `log` logger is installed anywhere in the workspace.
            tracing::info!(
                "[PhloxAPI]: llReplaceEnvironment: EEP asset '{name}' load not yet implemented, day_length/offset applied"
            );
        }
        SceneAnswer::Value(SceneValue::Int(ENV_OK))
    }
}
