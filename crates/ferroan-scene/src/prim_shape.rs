// Copyright (c) InWorldz Halcyon Developers
// Copyright (c) Contributors, http://opensimulator.org/
//
// Ported from LSL_Api.cs
// Massively adapted by InWorldz, LLC in March 2011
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
//   * Redistributions in binary form must reproduce the above copyright
//     notice, this list of conditions and the following disclaimer in the
//     documentation and/or other materials provided with the distribution.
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
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs (the PRIM_TYPE shape helpers
//     8754-8962: getScriptPrimType 8759-8793, SetPrimitiveBlockShapeParams
//     8795-8825, SetPrimitiveShapeParamsCommon 8827-8854,
//     SetPrimitiveShapeParamsSphere 8856-8877, SetPrimitiveShapeParamsTorus
//     8879-8928, SetPrimitiveShapeParamsSculpt 8930-8962)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs (enum PrimType
//     80-90, GetPrimType 4181-4215, UpdateShape 5205-5242, UpdateSlice
//     5244-5289)
//   Source/OpenSim.Framework/PrimitiveBaseShape.cs (enum ProfileShape 40-48,
//     HollowShape 50-56, Extrusion 68-74 — the numeric values are followed,
//     the declarations are not copied)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
//   `Primitive.PackPathShear` and `Primitive.UnpackPathShear` are called by the
//   pin but are not declared anywhere in its tree — `Primitive` is OpenMetaverse's
//   class and `Directory.Build.props` takes it as the `UtopiaSkye.OpenMetaverse`
//   1.2.9 package. Their two bodies were measured from that assembly on this
//   host instead of being read: `pack` is `(sbyte)Math.Round(pathShear * 100.0f)`
//   and `unpack` is `pathShear * 0.01f`, both in single precision, and both
//   confirmed against 34 measured pack points and 4 measured unpack points. The
//   pin's own three inline shear decodes (`PrimitiveBaseShape.cs` 1423,
//   `Meshmerizer.cs` 824, `BSScene.cs` 1135) use the same `* 0.01f` form. See
//   `notice/crates-ferroan-scene-src-prim-shape.md`.
//   The five `SetPrimitive*ShapeParams` helpers return the block and let the
//   caller apply it: `UpdateShape`'s physics, group-changed, SHAPE changed-event
//   and full-update sides are the rule's own work in `frame.rs`, not shape
//   arithmetic. `SetPrimitiveShapeParamsSculpt` likewise resolves nothing — the
//   pin's `UUID.TryParse` and `FindInventoryItem` are the rule's, and the
//   `SculptEntry` / `SculptTexture` / `SculptType` writes go through the
//   extra-parameters blob as everywhere else here.
//   `Vector3` is `[f32; 3]`; every helper reads only X and Y, as the pin does.
// SPDX-License-Identifier: MIT

#![cfg_attr(not(test), allow(dead_code))]

//! The prim-shape arithmetic Q502's seven rules act through (the P4.G12.7b row):
//! the path-shear pair, the two prim-type walks, `UpdateSlice`, and the
//! `SetPrimitive*ShapeParams` family the pin's `PRIM_TYPE` case calls.
//!
//! The split follows the pin's own. The helpers here are pure over an
//! [`ObjectShape`] and the marshalled arguments; `UpdateShape`'s and
//! `ScheduleFullUpdate`'s sides live in the frame's handlers over the stored
//! scene's own paths, as Q501's eight rules and Q497's pose handlers do.

use ferroan_scripting::{ListValue, convert_to_double, convert_to_number_body};
use std::num::IntErrorKind;
use uuid::Uuid;

use crate::objects::ObjectShape;
use crate::prim_appearance::{
    PATH_CURVE1, PATH_CURVE2, PATH_FLEXIBLE, PATH_STRAIGHT, PROFILE_CIRCLE, PROFILE_EQUILATERAL,
    PROFILE_HALF, PROFILE_SQUARE, ShapeFields, apply_shape, shape_fields,
};
use crate::shape_floats::ShapeFloats;
use crate::xml::{extra_sculpt, extra_sculpt_entry};

/// `SceneObjectPart.PrimType`, whose numeric values are the `PRIM_TYPE_*` codes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub(crate) enum ScenePrimType {
    Box = 0,
    Cylinder = 1,
    Prism = 2,
    Sphere = 3,
    Torus = 4,
    Tube = 5,
    Ring = 6,
    Sculpt = 7,
}

/// `Math.Min` on two floats. Either side NaN gives NaN; Rust's `f32::min` drops
/// the NaN operand instead, so the NaN case is spelled out here and every clamp
/// below is built from these two.
fn net_min(a: f32, b: f32) -> f32 {
    if a.is_nan() || b.is_nan() {
        f32::NAN
    } else if a < b {
        a
    } else {
        b
    }
}

/// `Math.Max` on two floats, NaN propagating as [`net_min`] does.
fn net_max(a: f32, b: f32) -> f32 {
    if a.is_nan() || b.is_nan() {
        f32::NAN
    } else if a > b {
        a
    } else {
        b
    }
}

/// `Math.Max(low, Math.Min(high, value))` — the shape every clamp in the pin's
/// helpers takes, including the ones whose low bound is not zero.
fn clamp(low: f32, high: f32, value: f32) -> f32 {
    net_max(low, net_min(high, value))
}

/// C#'s `(ushort)(float)`: truncate toward zero, then the value wraps into the
/// target width. Rust's own `as` saturates instead of wrapping, so the
/// intermediate is taken in `i32`. Every product here stays inside `i32`; the
/// one that leaves `0..=50000` is the pin's `cut.X = cut.Y - 0.02f` line, which
/// can reach `-1000`, and `(ushort)(-1000f)` is `64536` on both sides.
fn to_u16(value: f32) -> u16 {
    (value as i32) as u16
}

/// C#'s `(byte)(float)`, as [`to_u16`] is for `ushort`.
fn to_u8(value: f32) -> u8 {
    (value as i32) as u8
}

/// C#'s `(sbyte)(float)`, as [`to_u16`] is for `ushort`. The pin only reaches
/// these with an already-clamped factor, so the wrap never engages.
fn to_sbyte(value: f32) -> i8 {
    (value as i32) as i8
}

/// C#'s `(byte)(double)`. Two of the pin's products are double, not float,
/// because its literal carries a `.` and no `f`: `2.0` at 8838 and `66.666667`
/// at 8918. Both are reproduced in `f64` and called out at the call.
fn to_u8_double(value: f64) -> u8 {
    (value as i32) as u8
}

/// `Primitive.PackPathShear`, measured from the `UtopiaSkye.OpenMetaverse` 1.2.9
/// assembly: `ldarg.0; ldc.r4 100.0f; mul; call Math.Round; conv.i1; ret`.
///
/// The multiply is single precision. That is not a formality: `0.015f * 100.0f`
/// is exactly `1.5f`, which rounds ties-to-even to `2`, while the same product in
/// double is `1.4999999664723873` and rounds to `1`. Measured on the assembly:
/// `0.015 -> 2`.
///
/// `Math.Round`'s default is `MidpointRounding.ToEven`, confirmed by
/// `0.125 -> 12`, `0.635 -> 64` and `0.645 -> 64`. The `conv.i1` wraps rather
/// than saturating for finite inputs the target cannot hold — `128 -> -128`,
/// `255 -> -1`, `256 -> 0`, `300 -> 44`, `-255 -> 1` — and for the inputs a
/// float cannot hold the CLR saturates to `i32` first, which is why `1e10 -> -1`
/// and `-1e10 -> 0`. Rust reproduces both by casting through `i32`, whose own
/// saturation matches: `+Inf -> i32::MAX -> -1`, `-Inf -> i32::MIN -> 0`,
/// `NaN -> 0`.
pub(crate) fn pack_path_shear(shear: f32) -> i8 {
    let rounded = (shear * 100.0f32).round_ties_even();
    (rounded as i32) as i8
}

/// `Primitive.UnpackPathShear`, measured from the same assembly:
/// `ldarg.0; conv.r4; ldc.r4 0.01f; mul; ret`. Measured: `-128 -> -1.28f`,
/// `-100 -> -1f`, `-64 -> -0.64f`, `-3 -> -0.03f`.
///
/// The multiply is the form the pin's own inline shear decodes use
/// (`PrimitiveBaseShape.cs` 1423 and its two siblings), and it is bit-identical
/// to a divide by `100.0f` at every `sbyte`; the multiply is kept because that
/// is what the assembly's IL says.
pub(crate) fn unpack_path_shear(shear: i8) -> f32 {
    f32::from(shear) * 0.01f32
}

/// `Shape.SculptEntry`. Ferroan carries no separate flag: the sculpt entry is
/// the `0x30` (or mesh `0x60`) extra-parameters entry, which is what
/// [`extra_sculpt`] reads back.
pub(crate) fn is_sculpted(shape: &ObjectShape) -> bool {
    extra_sculpt(&shape.extra_params).is_some()
}

/// `LSLSystemAPI.getScriptPrimType` 8759-8793. The `PRIM_TYPE` getter's first
/// element, and the code the getter's own switch then dispatches on.
///
/// This is not [`crate::prim_appearance::prim_type`]: that is the viewer's
/// `GetPrimType(true)`, answers a [`ScenePrimType`] and never sees a sculpt.
pub(crate) fn get_script_prim_type(shape: &ObjectShape) -> i32 {
    if is_sculpted(shape) {
        return ScenePrimType::Sculpt as i32;
    }
    let profile = shape.profile_curve & 0x07;
    let path = shape.path_curve;
    if profile == PROFILE_SQUARE {
        if path == PATH_STRAIGHT || path == PATH_FLEXIBLE {
            return ScenePrimType::Box as i32;
        }
        if path == PATH_CURVE1 {
            return ScenePrimType::Tube as i32;
        }
    } else if profile == PROFILE_CIRCLE {
        if path == PATH_STRAIGHT || path == PATH_FLEXIBLE {
            return ScenePrimType::Cylinder as i32;
        }
        if path == PATH_CURVE1 {
            return ScenePrimType::Torus as i32;
        }
    } else if profile == PROFILE_HALF {
        if path == PATH_CURVE1 || path == PATH_CURVE2 {
            return ScenePrimType::Sphere as i32;
        }
    } else if profile == PROFILE_EQUILATERAL {
        if path == PATH_STRAIGHT || path == PATH_FLEXIBLE {
            return ScenePrimType::Prism as i32;
        }
        if path == PATH_CURVE1 {
            return ScenePrimType::Ring as i32;
        }
    }
    // 8792: every branch that matched an unknown path falls through to here.
    ScenePrimType::Box as i32
}

/// `SceneObjectPart.GetPrimType` 4181-4215, with its optional `ignoreSculpt`.
///
/// `prim_appearance::prim_type` is the same walk called with `ignoreSculpt =
/// true` for the viewer's own use and returns that module's private `PrimKind`;
/// this is the script-side one, which answers a sculpt and carries the pin's
/// numeric values.
pub(crate) fn scene_prim_type(shape: &ObjectShape, ignore_sculpt: bool) -> ScenePrimType {
    if is_sculpted(shape) && !ignore_sculpt {
        return ScenePrimType::Sculpt;
    }
    let profile = shape.profile_curve & 0x07;
    let path = shape.path_curve;
    if profile == PROFILE_SQUARE {
        if path == PATH_STRAIGHT || path == PATH_FLEXIBLE {
            return ScenePrimType::Box;
        }
        if path == PATH_CURVE1 {
            return ScenePrimType::Tube;
        }
    } else if profile == PROFILE_CIRCLE {
        if path == PATH_STRAIGHT || path == PATH_FLEXIBLE {
            return ScenePrimType::Cylinder;
        }
        if path == PATH_CURVE1 {
            return ScenePrimType::Torus;
        }
    } else if profile == PROFILE_HALF {
        if path == PATH_CURVE1 || path == PATH_CURVE2 {
            return ScenePrimType::Sphere;
        }
    } else if profile == PROFILE_EQUILATERAL {
        if path == PATH_STRAIGHT || path == PATH_FLEXIBLE {
            return ScenePrimType::Prism;
        }
        if path == PATH_CURVE1 {
            return ScenePrimType::Ring;
        }
    }
    ScenePrimType::Box
}

/// `PrimitiveBaseShape.HollowShape` as the `PRIM_TYPE` getter's `(int)` reads it
/// (9330 and its two siblings).
///
/// Ferroan keeps no separate field: the hollow shape is the high nibble of
/// `profile_curve`, which is where the pin's `ProfileCurve` getter puts it
/// (`PrimitiveBaseShape.cs` 188) and where its setter takes it from (193-206).
/// That setter replaces an undefined high nibble with `HollowShape.Same`, so a
/// nibble outside the four answers zero rather than itself, as the match below
/// does.
pub(crate) fn get_hollow_shape(shape: &ObjectShape) -> i32 {
    let nibble = shape.profile_curve & 0xf0;
    match nibble {
        16 | 32 | 48 => i32::from(nibble),
        _ => 0,
    }
}

/// `LSLSystemAPI.PrimSlice` 7675-7685 with `DEFAULT_SLICE_VEC` 8757: the
/// `PRIM_SLICE` getter. A sculpt reads `<0, 1, 0>`; a sphere, torus, tube or
/// ring reads its profile cut and every other type its path cut, each as
/// `begin / 50000.0f` and `1 - end / 50000.0f` over the pin's `ushort` fields.
///
/// This is the read side of [`update_slice`], which writes the same two pairs
/// for the same type test.
pub(crate) fn get_prim_slice(shape: &ObjectShape) -> [f32; 3] {
    let kind = scene_prim_type(shape, false);
    if kind == ScenePrimType::Sculpt {
        return [0.0, 1.0, 0.0];
    }
    let (begin, end) = if matches!(
        kind,
        ScenePrimType::Sphere | ScenePrimType::Torus | ScenePrimType::Tube | ScenePrimType::Ring
    ) {
        (shape.profile_begin, shape.profile_end)
    } else {
        (shape.path_begin, shape.path_end)
    };
    [
        f32::from(begin) / 50000.0f32,
        1.0f32 - f32::from(end) / 50000.0f32,
        0.0,
    ]
}

/// The `PRIM_TYPE` getter (`LSLSystemAPI.cs` 9320-9366): the script prim type,
/// then that type's own argument elements in the pin's order.
///
/// The divisors are the pin's own mix. `50000.0f` and `100.0f` are single
/// literals and divide in single precision; `50000.0`, `66.666667` and `100.0`
/// carry a `.` and no `f`, so they are doubles and divide in double precision
/// before the surrounding `(float)` cast. Case 3 divides the profile hollow by
/// the single `50000.0f` where cases 0-2 and 4-6 divide it by the double
/// `50000.0`, and the last three elements of cases 4-6 are double throughout.
/// The difference is in the last bits, so it is followed rather than normalised.
///
/// The part is not needed here: `sculpt_name` is the sculpt case's first
/// element already resolved. The caller runs `ConditionalTextureNameOrUUID`
/// over the entry's texture
/// ([`crate::gltf::conditional_texture_name_or_uuid`]) and hands the text in,
/// as it does for every other key this row answers, and the helper reads it
/// only when the type is seven.
pub(crate) fn get_prim_type_params(shape: &ObjectShape, sculpt_name: &str) -> Vec<ListValue> {
    let prim_type = get_script_prim_type(shape);
    let mut out = vec![ListValue::Int(prim_type)];
    let hollow = || ListValue::Int(get_hollow_shape(shape));
    let twist = || {
        ListValue::Vector([
            f32::from(shape.path_twist_begin) / 100.0f32,
            f32::from(shape.path_twist) / 100.0f32,
            0.0,
        ])
    };
    let path_cut = || {
        ListValue::Vector([
            f32::from(shape.path_begin) / 50000.0f32,
            1.0f32 - f32::from(shape.path_end) / 50000.0f32,
            0.0,
        ])
    };
    let profile_cut = || {
        ListValue::Vector([
            f32::from(shape.profile_begin) / 50000.0f32,
            1.0f32 - f32::from(shape.profile_end) / 50000.0f32,
            0.0,
        ])
    };
    let scales = || {
        ListValue::Vector([
            1.0f32 - (f32::from(shape.path_scale_x) / 100.0f32 - 1.0f32),
            1.0f32 - (f32::from(shape.path_scale_y) / 100.0f32 - 1.0f32),
            0.0,
        ])
    };
    let shear = || {
        // `(sbyte)` of the pin's `byte` field: ferroan stores the wrapped byte.
        ListValue::Vector([
            unpack_path_shear(shape.path_shear_x as i8),
            unpack_path_shear(shape.path_shear_y as i8),
            0.0,
        ])
    };
    match prim_type {
        // 9327-9336: box, cylinder and prism — the profile cut, the hollow in
        // double, the twist, the scales and the shear.
        0..=2 => {
            out.push(hollow());
            out.push(profile_cut());
            out.push(ListValue::Float(
                (f64::from(shape.profile_hollow) / 50000.0) as f32,
            ));
            out.push(twist());
            out.push(scales());
            out.push(shear());
        }
        // 9337-9343: sphere — the path cut, the hollow in single, the twist and
        // the profile cut.
        3 => {
            out.push(hollow());
            out.push(path_cut());
            out.push(ListValue::Float(
                f32::from(shape.profile_hollow) / 50000.0f32,
            ));
            out.push(twist());
            out.push(profile_cut());
        }
        // 9349-9363: torus, tube and ring — the path cut, the hollow in double,
        // the twist, the scales, the shear, the profile cut, the taper, the
        // revolutions over the pin's double `66.666667`, and the offset and skew
        // in double.
        4..=6 => {
            out.push(hollow());
            out.push(path_cut());
            out.push(ListValue::Float(
                (f64::from(shape.profile_hollow) / 50000.0) as f32,
            ));
            out.push(twist());
            out.push(scales());
            out.push(shear());
            out.push(profile_cut());
            out.push(ListValue::Vector([
                f32::from(shape.path_taper_x) / 100.0f32,
                f32::from(shape.path_taper_y) / 100.0f32,
                0.0,
            ]));
            out.push(ListValue::Float(
                (f64::from(shape.path_revolutions) / 66.666667 + 1.0) as f32,
            ));
            out.push(ListValue::Float(
                (f64::from(shape.path_radius_offset) / 100.0) as f32,
            ));
            out.push(ListValue::Float(
                (f64::from(shape.path_skew) / 100.0) as f32,
            ));
        }
        // 9344-9348: sculpt — the texture as a script may see it and the type.
        // `get_script_prim_type` answers 7 only when the entry is there, and the
        // zero pair is what an absent one would leave behind.
        7 => {
            let kind = extra_sculpt_entry(&shape.extra_params).map_or(0, |(_, kind)| kind);
            out.push(ListValue::Text(sculpt_name.as_bytes().to_vec()));
            out.push(ListValue::Int(i32::from(kind)));
        }
        // Unreachable: `get_script_prim_type` answers one of the eight.
        _ => {}
    }
    out
}

/// `SceneObjectPart.UpdateSlice` 5244-5289, without its physics, group-changed
/// and full-update sides. Returns whether the slice moved, which is the pin's
/// `updatePossiblyNeeded` and the only thing its callers act on.
///
/// A sculpt part answers `GetPrimType()` with `SCULPT`, which is in neither the
/// profile-carrying list nor the path-carrying `else`, so it takes the path
/// branch here exactly as the pin does.
pub(crate) fn update_slice(shape: &mut ObjectShape, begin: f32, end: f32) -> bool {
    let (mut begin, mut end) = (begin, end);
    if end < begin {
        std::mem::swap(&mut begin, &mut end);
    }
    let end = net_min(1.0, net_max(0.0, end));
    let begin = net_min(net_min(1.0, net_max(0.0, begin)), end - 0.02);
    let (begin, end) = if begin < 0.02 && end < 0.02 {
        (0.0, 0.02)
    } else {
        (begin, end)
    };

    let u_begin = to_u16(50000.0f32 * begin);
    let u_end = to_u16(50000.0f32 * (1.0f32 - end));
    let profile_side = matches!(
        scene_prim_type(shape, false),
        ScenePrimType::Sphere | ScenePrimType::Torus | ScenePrimType::Tube | ScenePrimType::Ring
    );

    let mut changed = false;
    if profile_side {
        if shape.profile_begin != u_begin || shape.profile_end != u_end {
            shape.profile_begin = u_begin;
            shape.profile_end = u_end;
            changed = true;
        }
    } else if shape.path_begin != u_begin || shape.path_end != u_end {
        shape.path_begin = u_begin;
        shape.path_end = u_end;
        changed = true;
    }
    changed
}

/// A fresh `ObjectShapePacket.ObjectDataBlock`. Every field is zero until a
/// helper assigns it, which is what `UpdateShape` then copies over the part's
/// own shape — so a `PRIM_TYPE` write replaces all eighteen fields rather than
/// merging into the old shape.
fn blank_block() -> ShapeFields {
    ShapeFields {
        path_begin: 0,
        path_end: 0,
        path_scale_x: 0,
        path_scale_y: 0,
        path_shear_x: 0,
        path_shear_y: 0,
        path_skew: 0,
        profile_begin: 0,
        profile_end: 0,
        path_curve: 0,
        profile_curve: 0,
        profile_hollow: 0,
        path_radius_offset: 0,
        path_revolutions: 0,
        path_taper_x: 0,
        path_taper_y: 0,
        path_twist: 0,
        path_twist_begin: 0,
    }
}

/// `SetPrimitiveBlockShapeParams` 8795-8825. Returns the block; the three
/// callers above add their own fields and apply it.
///
/// `shape.path_curve` is read, not written: 8823 copies the part's current path
/// curve onto the block, and it is the `PRIM_TYPE` case that sets the part's
/// curve before calling in.
pub(crate) fn set_primitive_block_shape_params(
    shape: &ObjectShape,
    holeshape: i32,
    cut: [f32; 3],
    hollow: f32,
    twist: [f32; 3],
) -> ShapeFields {
    let mut block = blank_block();

    // 8800-8804: anything outside the four hollow shapes is the same-as-solid.
    let holeshape = if matches!(holeshape, 0 | 16 | 32 | 48) {
        holeshape
    } else {
        0
    };
    // 8806 assigns the whole byte, so the profile nibble stays Circle (0) and
    // only the hollow nibble moves. `PrimitiveBaseShape.ProfileCurve`'s setter
    // would validate both nibbles and accept every value below, so the plain
    // byte write and the property write agree here.
    block.profile_curve = holeshape as u8;

    let cut_x = clamp(0.0, 1.0, cut[0]);
    let cut_y = clamp(0.0, 1.0, cut[1]);
    // 8810 keeps a two-percent band even when the caller asks for less.
    let cut_x = if cut_y - cut_x < 0.02 {
        cut_y - 0.02
    } else {
        cut_x
    };
    block.profile_begin = to_u16(50000.0f32 * cut_x);
    block.profile_end = to_u16(50000.0f32 * (1.0f32 - cut_y));

    let hollow = clamp(0.0, 0.99, hollow);
    block.profile_hollow = to_u16(50000.0f32 * hollow);

    let twist_x = clamp(-1.0, 1.0, twist[0]);
    let twist_y = clamp(-1.0, 1.0, twist[1]);
    block.path_twist_begin = to_sbyte(100.0f32 * twist_x);
    block.path_twist = to_sbyte(100.0f32 * twist_y);

    block.path_curve = shape.path_curve;
    block
}

/// `SetPrimitiveShapeParamsCommon` 8827-8854 — the box, cylinder and prism path.
///
/// The nine parameters are the pin's nine arguments in its own order, one for
/// one, so that a reading of this signature against 8827-8835 needs no
/// translation; the lint's seven is not a shape this port may improve on.
#[allow(clippy::too_many_arguments)]
pub(crate) fn set_primitive_shape_params_common(
    shape: &mut ObjectShape,
    holeshape: i32,
    cut: [f32; 3],
    hollow: f32,
    twist: [f32; 3],
    taper_b: [f32; 3],
    topshear: [f32; 3],
    slice: [f32; 3],
    fudge: u8,
) {
    let mut block = set_primitive_block_shape_params(shape, holeshape, cut, hollow, twist);
    block.profile_curve = block.profile_curve.wrapping_add(fudge);

    // 8836-8839: the pin's literal here is `2.0`, a double, so the product and
    // the truncation are double. `SetPrimitiveShapeParamsTorus` writes `2`, an
    // int, and is single. The difference is the pin's, not this port's.
    let taper_x = clamp(0.0, 2.0, taper_b[0]);
    let taper_y = clamp(0.0, 2.0, taper_b[1]);
    block.path_scale_x = to_u8_double(100.0 * (2.0 - f64::from(taper_x)));
    block.path_scale_y = to_u8_double(100.0 * (2.0 - f64::from(taper_y)));

    let shear_x = clamp(-0.5, 0.5, topshear[0]);
    let shear_y = clamp(-0.5, 0.5, topshear[1]);
    // `(byte)` of an `sbyte` wraps: `-50` stores as `206`.
    block.path_shear_x = pack_path_shear(shear_x) as u8;
    block.path_shear_y = pack_path_shear(shear_y) as u8;

    let mut slice_x = clamp(0.0, 0.98, slice[0]);
    let slice_y = clamp(0.02, 1.0, slice[1]);
    if slice_y - slice_x < 0.02 {
        slice_x = slice_y - 0.02;
    }
    block.path_begin = to_u16(50000.0f32 * slice_x);
    block.path_end = to_u16(50000.0f32 * (1.0f32 - slice_y));

    // 8852 clears the sculpt entry; the blob write that does it here is the
    // rule's, and the shape fields below are what `UpdateShape` copies.
    apply_shape(shape, &block);
}

/// `SetPrimitiveShapeParamsSphere` 8856-8877.
///
/// 8871 compares `dimple.Y` against `cut.X` and assigns from `cut.Y`. That is
/// the pin's own expression, not a transcription slip here, and `cut` is the
/// caller's *unclamped* vector: `Vector3` is a struct, so the clamping inside
/// `SetPrimitiveBlockShapeParams` never reaches back. Reproduced as written.
pub(crate) fn set_primitive_shape_params_sphere(
    shape: &mut ObjectShape,
    holeshape: i32,
    cut: [f32; 3],
    hollow: f32,
    twist: [f32; 3],
    dimple: [f32; 3],
    fudge: u8,
) {
    let mut block = set_primitive_block_shape_params(shape, holeshape, cut, hollow, twist);

    block.path_begin = block.profile_begin;
    block.path_end = block.profile_end;
    block.profile_curve = block.profile_curve.wrapping_add(fudge);
    block.path_scale_x = 100;
    block.path_scale_y = 100;

    let mut dimple_x = clamp(0.0, 1.0, dimple[0]);
    let dimple_y = clamp(0.0, 1.0, dimple[1]);
    if dimple_y - cut[0] < 0.02 {
        dimple_x = cut[1] - 0.02;
    }
    block.profile_begin = to_u16(50000.0f32 * dimple_x);
    block.profile_end = to_u16(50000.0f32 * (1.0f32 - dimple_y));

    apply_shape(shape, &block);
}

/// `SetPrimitiveShapeParamsTorus` 8879-8928 — the torus, tube and ring path.
///
/// The thirteen parameters are the pin's thirteen arguments in its own order,
/// one for one; see the note on `set_primitive_shape_params_common`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn set_primitive_shape_params_torus(
    shape: &mut ObjectShape,
    holeshape: i32,
    cut: [f32; 3],
    hollow: f32,
    twist: [f32; 3],
    holesize: [f32; 3],
    topshear: [f32; 3],
    profilecut: [f32; 3],
    taper_a: [f32; 3],
    revolutions: f32,
    radiusoffset: f32,
    skew: f32,
    fudge: u8,
) {
    let mut block = set_primitive_block_shape_params(shape, holeshape, cut, hollow, twist);

    block.profile_curve = block.profile_curve.wrapping_add(fudge);
    block.path_begin = block.profile_begin;
    block.path_end = block.profile_end;

    // 8892-8895: `2` is an int here, so this product is single precision —
    // unlike the same line in `SetPrimitiveShapeParamsCommon`.
    let hole_x = clamp(0.01, 1.0, holesize[0]);
    let hole_y = clamp(0.05, 0.5, holesize[1]);
    block.path_scale_x = to_u8(100.0f32 * (2.0f32 - hole_x));
    block.path_scale_y = to_u8(100.0f32 * (2.0f32 - hole_y));

    let shear_x = clamp(-0.5, 0.5, topshear[0]);
    let shear_y = clamp(-0.5, 0.5, topshear[1]);
    block.path_shear_x = pack_path_shear(shear_x) as u8;
    block.path_shear_y = pack_path_shear(shear_y) as u8;

    let mut cut_x = clamp(0.0, 1.0, profilecut[0]);
    let mut cut_y = clamp(0.0, 1.0, profilecut[1]);
    // 8904-8908: a five-percent band, and when the band would start below zero
    // the pin moves both ends instead of clamping the start.
    if cut_y - cut_x < 0.05 {
        cut_x = cut_y - 0.05;
        if cut_x < 0.0 {
            cut_x = 0.0;
            cut_y = 0.05;
        }
    }
    block.profile_begin = to_u16(50000.0f32 * cut_x);
    block.profile_end = to_u16(50000.0f32 * (1.0f32 - cut_y));

    let taper_x = clamp(-1.0, 1.0, taper_a[0]);
    let taper_y = clamp(-1.0, 1.0, taper_a[1]);
    block.path_taper_x = to_sbyte(100.0f32 * taper_x);
    block.path_taper_y = to_sbyte(100.0f32 * taper_y);

    // 8917-8918: `66.666667` carries no `f`, so this one is a double product.
    let revolutions = clamp(1.0, 4.0, revolutions);
    block.path_revolutions = to_u8_double(66.666667 * f64::from(revolutions - 1.0));

    let radius_offset = clamp(0.0, 1.0, radiusoffset);
    block.path_radius_offset = to_sbyte(100.0f32 * radius_offset);

    let skew = clamp(-0.95, 0.95, skew);
    block.path_skew = to_sbyte(100.0f32 * skew);

    apply_shape(shape, &block);
}

/// `SetPrimitiveShapeParamsSculpt` 8930-8962. `sculpt_id` is what the rule
/// resolved from the pin's `UUID.TryParse` / `FindInventoryItem` pair; `None`
/// is the pin's 8942 `return`, which writes none of the eighteen fields and no
/// sculpt entry. It does not leave the shape untouched: `PRIM_TYPE` case 7
/// assigned `PathCurve = Curve1` at 8481 before the call and the helper does
/// not put it back, so the curve stays moved and the caller has to write it.
///
/// Returns the `(byte)typeBits` the pin stores as `SculptType`, so the rule can
/// write the sculpt entry through the extra-parameters blob.
pub(crate) fn set_primitive_shape_params_sculpt(
    shape: &mut ObjectShape,
    sculpt_id: Uuid,
    type_bits: i32,
) -> Option<u8> {
    if sculpt_id.is_nil() {
        return None;
    }
    // 8933-8935 and 8944-8951: the low nibble is the type and must be one of
    // 1..=4, or it becomes 1 and the option bits above it are kept.
    const SCULPT_TYPE_MASK: i32 = 0x0f;
    let sculpt_type = type_bits & SCULPT_TYPE_MASK;
    let sculpt_options = type_bits & !SCULPT_TYPE_MASK;
    let type_bits = if matches!(sculpt_type, 1..=4) {
        type_bits
    } else {
        sculpt_options | 1
    };

    // 8932 and 8953-8956: a fresh block, so unlike the four helpers above this
    // one zeroes all eighteen fields rather than inheriting the current shape.
    let mut block = blank_block();
    block.path_scale_x = 100;
    block.path_scale_y = 150;
    block.path_curve = PATH_CURVE1;

    apply_shape(shape, &block);
    Some(type_bits as u8)
}

// ── The seven Q502 rules' conversions ────────────────────────────────────────
//
// One helper per rule, each answering the pin's own outcome and `None` for
// every `break` and `return` its case can reach. The conversions are the
// pin's, not LSL's: `Convert.ToInt32` reads through
// [`get_code`](crate::prim_params::get_code), which parses the text it is
// given and answers `None` for a vector, and `PrimFloat` and the `is not int`
// pattern below are stricter than either.

/// `PrimFloat` (7324-7333): the float, the double and the int carry, and every
/// other element — a string, a key, a vector, a rotation, a list — answers
/// false, which the pin's `break` turns into a skipped rule. Ferroan marshals no
/// double, so the float and the double are one arm.
///
/// This is narrower than [`prim_double`], and the two are not interchangeable:
/// `PRIM_PROJECTOR` and `PRIM_REFLECTION_PROBE` read their floats through it
/// (8308 and 8378) while the type, flexible and point-light rules read theirs
/// through `Convert.ToDouble`.
pub(crate) fn prim_float(value: &ListValue) -> Option<f32> {
    match value {
        ListValue::Int(i) => Some(*i as f32),
        ListValue::Float(f) => Some(*f),
        _ => None,
    }
}

/// The pin's `(float)Convert.ToDouble(data[idx++])`, which the type, flexible
/// and point-light rules use for their floats and which is wider than
/// [`prim_float`]: a text or key element carries the parse, whose refusal the
/// pin's `catch` turns into a skipped rule, and the null carries zero, which
/// `Convert.ToDouble((object)null)` answers. [`alpha_to_f64`]
/// (`prim_params.rs` 603-623) is the same conversion already ported for
/// `PRIM_TEXT`'s alpha, and the `as f32` is the pin's own cast.
pub(crate) fn prim_double(value: &ListValue) -> Option<f32> {
    crate::prim_params::alpha_to_f64(value).map(|value| value as f32)
}

/// The pin's `data[idx] is not int` pattern, which a float element does not
/// satisfy. `PRIM_REFLECTION_PROBE`'s boolean and its flags read through this
/// and its two floats through [`prim_float`].
pub(crate) fn prim_int(value: &ListValue) -> Option<i32> {
    match value {
        ListValue::Int(i) => Some(*i),
        _ => None,
    }
}

/// The pin's `(Vector3)data[idx++]`, which throws `InvalidCastException` for
/// every element that is not a vector.
pub(crate) fn prim_vector(value: &ListValue) -> Option<[f32; 3]> {
    match value {
        ListValue::Vector(vector) => Some(*vector),
        _ => None,
    }
}

/// The pin's `data[idx] is not string` pattern, which an integer, a float, a
/// vector, a rotation, a nested list and the null all fail and whose `break`
/// skips the rule. This is stricter than
/// [`element_to_string`](crate::prim_params::element_to_string), which the
/// rules that call `.ToString()` on the element reach and which carries every
/// shape but the null and the list; `PRIM_PROJECTOR` (8308) is one of the two
/// of this row that pattern guards, the other being `PRIM_COLLISION_SOUND`
/// (8291), which this row does not port.
///
/// The text and the key are one arm here, and not because a key cannot reach
/// it. The inventory lists answer [`ListValue::Key`] for the ids they hand a
/// script, the scene encoder carries that shape back across as a key element,
/// and a script can put the list it holds into a setter, so the arm is live.
/// The two agree because Ferroan builds those keys from the dashed text of the
/// id: [`element_to_string`](crate::prim_params::element_to_string) renders a
/// key as the dashed UUID where its bytes are sixteen and their lossy text
/// otherwise, while text carries its own bytes, so a key built from dashed text
/// comes back as the text it was built from.
pub(crate) fn prim_text(value: &ListValue) -> Option<String> {
    match value {
        ListValue::Text(_) | ListValue::Key(_) => crate::prim_params::element_to_string(value),
        _ => None,
    }
}

/// `PrimSetSlice` (7665-7669) and the eighteen fields `UpdateSlice` leaves
/// behind: a sculpt is left alone, and a pair that moves nothing answers
/// `None`, which is the pin's `updatePossiblyNeeded` false — no group change,
/// no physics write and no `ScheduleFullUpdate`.
pub(crate) fn set_prim_slice(shape: &ObjectShape, slice: [f32; 3]) -> Option<ShapeFields> {
    if scene_prim_type(shape, false) == ScenePrimType::Sculpt {
        return None;
    }
    let mut scratch = shape.clone();
    if !update_slice(&mut scratch, slice[0], slice[1]) {
        return None;
    }
    Some(shape_fields(&scratch))
}

/// `PRIM_FLEXIBLE` (8098-8135): the seven-element remainder guard, the seven
/// conversions whose `catch` each skips the whole rule, the nine values the pin
/// assigns raw and unclamped — a softness above three is the store's to keep,
/// not the blob's — and the path-curve branch for a straight unsculpted prim.
/// The third element is `None` where the branch does not reach, which is a
/// sculpted prim or one whose curve is neither Straight nor Flexible.
///
/// The pin's `sog.IsDeleted || sog.inTransit` gate (8110) is the caller's: it
/// reads the stored scene, and `ScriptSetPhantomStatus` (8131) has no
/// counterpart here at all.
pub(crate) fn flexi_rule(
    values: &[ListValue],
    held: &ShapeFloats,
    path_curve: u8,
    sculpted: bool,
) -> Option<(bool, ShapeFloats, Option<u8>)> {
    if values.len() < 7 {
        return None;
    }
    let on = crate::prim_params::get_code(&values[0])? != 0;
    let softness = crate::prim_params::get_code(&values[1])?;
    let gravity = prim_double(&values[2])?;
    let drag = prim_double(&values[3])?;
    let wind = prim_double(&values[4])?;
    let tension = prim_double(&values[5])?;
    let force = prim_vector(&values[6])?;
    let mut next = *held;
    next.softness = softness;
    next.gravity = gravity;
    next.drag = drag;
    next.wind = wind;
    next.tension = tension;
    next.force = force;
    let curve = if sculpted || !(path_curve == PATH_STRAIGHT || path_curve == PATH_FLEXIBLE) {
        None
    } else if on {
        Some(PATH_FLEXIBLE)
    } else {
        Some(PATH_STRAIGHT)
    };
    Some((on, next, curve))
}

/// `PRIM_POINT_LIGHT` (8137-8160): the five-element remainder guard, the five
/// conversions, and the seven assignments — the colour per axis held to 0..1,
/// the intensity to 0..1, the radius to 0.1..20 and the falloff to 0.01..2.
/// All of them are assigned whether the light is on or not, and the cutoff is
/// never assigned, so it keeps the value the part already held.
pub(crate) fn light_rule(values: &[ListValue], held: &ShapeFloats) -> Option<(bool, ShapeFloats)> {
    if values.len() < 5 {
        return None;
    }
    let on = crate::prim_params::get_code(&values[0])? != 0;
    let color = prim_vector(&values[1])?;
    let intensity = prim_double(&values[2])?;
    let radius = prim_double(&values[3])?;
    let falloff = prim_double(&values[4])?;
    let mut next = *held;
    next.light = [
        clamp(0.0, 1.0, color[0]),
        clamp(0.0, 1.0, color[1]),
        clamp(0.0, 1.0, color[2]),
    ];
    next.intensity = clamp(0.0, 1.0, intensity);
    next.radius = clamp(0.1, 20.0, radius);
    next.falloff = clamp(0.01, 2.0, falloff);
    Some((on, next))
}

/// `PrimSetProjector`'s three clamped holds (7712-7714) and its two `return`s
/// (7702 and 7719). The texture is the caller's to resolve, since resolving one
/// reads the prim's inventory, and `entry_on` is the entry's present state.
/// `None` is the nil texture with the entry already off — the pin's 7719
/// `return`, which writes nothing and schedules nothing.
///
/// The pin's `ShoutError` for a name that is not this prim's texture (7701) is
/// the caller's, and it answers `None` before this runs.
pub(crate) fn projector_values(
    texture: Uuid,
    fov: f32,
    focus: f32,
    ambiance: f32,
    entry_on: bool,
) -> Option<(bool, Uuid, f32, f32, f32)> {
    if !texture.is_nil() {
        return Some((
            true,
            texture,
            clamp(0.0, 3.0, fov),
            clamp(-20.0, 20.0, focus),
            clamp(0.0, 1.0, ambiance),
        ));
    }
    entry_on.then_some((false, Uuid::nil(), 0.0, 0.0, 0.0))
}

/// `PrimSetReflectionProbe` (7759-7783): the two holds, and the `changed` the
/// pin computes against the probe the part already holds. `None` is the
/// `if (!changed) return` at 7780, which writes nothing and schedules nothing.
/// The flags are the pin's `(byte)flags`, which wraps: 300 stores as 44.
pub(crate) fn probe_rule(
    values: &[ListValue],
    held: Option<(f32, f32, u8)>,
) -> Option<(bool, f32, f32, u8)> {
    let active = prim_int(values.first()?)? != 0;
    let ambiance = prim_float(values.get(1)?)?;
    let clip = prim_float(values.get(2)?)?;
    let flags = prim_int(values.get(3)?)? as u8;
    if active {
        let ambiance = clamp(0.0, 100.0, ambiance);
        let clip = clamp(0.0, 1024.0, clip);
        let changed = held.is_none_or(|(old_ambiance, old_clip, old_flags)| {
            old_ambiance != ambiance || old_clip != clip || old_flags != flags
        });
        changed.then_some((true, ambiance, clip, flags))
    } else {
        held.is_some().then_some((false, 0.0, 0.0, 0))
    }
}

// ── The conversions `case PRIM_TYPE` runs, and what each throws ──────────────
//
// `LSLSystemAPI.cs` 8395-8486 is the one setter case of this row with no
// `try`/`catch` around its conversions. `PRIM_MATERIAL`, `PRIM_FLEXIBLE` and
// `PRIM_POINT_LIGHT` wrap theirs and the pin's `catch` skips the rule; here an
// exception leaves the syscall — `SyscallShim.cs` 1218-1228 rethrows it and
// takes the script back out of `Status.Syscall` — and the scheduler stops the
// script (`PhloxExecutionScheduler.cs` 1441-1449), so the walk ends at the
// throwing prim and the rules after it do not run.
//
// Every read below therefore answers the pin's own outcome *and* the
// exception's text, and the two must not be confused: a short remainder is the
// pin's `break` and `type_rule`'s `Ok(None)`, and a value the conversion refuses
// is a throw and its `Err`. [`get_code`](crate::prim_params::get_code) and
// [`alpha_to_f64`](crate::prim_params::alpha_to_f64) answer `None` for both,
// because the paths they were ported for catch; this case does not.
//
// The texts are measured on the runtime and the assemblies the oracle builds
// against — dotnet 10.0.15, OpenMetaverse 1.2.0.0 and the pin's own
// `InWorldz.Phlox.dll` — and not read off a message's shape.

/// `Unable to cast object of type '<name>' to type '<to>'.` — the one message
/// .NET's cast and `Convert` share, and the only thing that differs between
/// the two conversions is the type on each side of it.
fn unable_to_cast(type_name: &str, to: &str) -> String {
    format!("Unable to cast object of type '{type_name}' to type '{to}'.")
}

/// `The input string '<text>' was not in a correct format.` — which
/// `Convert.ToInt32` and `Convert.ToDouble` throw for a string neither of them
/// can parse. The text is the string as it was given, whitespace and all
/// (measured: `" abc "` reads back as `' abc '`), and not a trimmed copy.
fn not_in_a_correct_format(text: &str) -> String {
    format!("The input string '{text}' was not in a correct format.")
}

/// `Value was either too large or too small for an Int32.` — which
/// `Convert.ToInt32` throws for a float outside the 32-bit range and for one
/// that is not finite, `NaN` included, and for a string of digits that does not
/// fit. Measured, and not read off a constant of this file's: the runtime the
/// oracles run under answers this one text for a float above the range, for one
/// below it, for `NaN` and for a string of digits above it, and no other text
/// for any of them.
const OVERFLOW_INT32: &str = "Value was either too large or too small for an Int32.";

/// `Object reference not set to an instance of an object.` — which a cast from
/// a null element throws in place of the `InvalidCastException` a boxed element
/// gets, because there is no object to cast. Measured, and the pairing is the
/// measurement's: an unboxing cast from a null element throws this, and the same
/// cast on a boxed element throws the cast message and not this. An LSL list
/// holds no nulls, so this is a shape the wire can carry and the language
/// cannot (`executor.cpp`, `push_scene_element`'s kind table answers
/// `RawElement::Null` for it).
const NOT_AN_OBJECT: &str = "Object reference not set to an instance of an object.";

/// The boxed type name .NET gives an element of an LSL list, as the cast
/// messages carry it. Measured per shape, and an LSL key is the engine's UUID
/// object and not a string (`scene_link_inventory.rs` records the same arm of
/// `push_scene_element` for the inventory keys).
///
/// The measurement is of the assemblies the engine links and not of their
/// source: each name is what a boxed element of that shape reports in a cast
/// message, and the same measurement reproduces the pair the recording already
/// carries for a string cast to a vector, so it reads those assemblies and not a
/// guess at them. The target a conversion refuses names is `System.IConvertible`,
/// measured for each of the four this file refuses rather than reads.
///
/// The null is the one element with no boxed object, and no cast message names
/// it: every reader below meets the null first and answers `Ok` or
/// `NOT_AN_OBJECT` before it casts, so that arm spells nothing and is here for
/// the match's exhaustiveness.
fn element_type_name(value: &ListValue) -> &'static str {
    match value {
        ListValue::Null => "",
        ListValue::Int(_) => "System.Int32",
        ListValue::Float(_) => "System.Single",
        ListValue::Text(_) => "System.String",
        ListValue::Key(_) => "OpenMetaverse.UUID",
        ListValue::Vector(_) => "OpenMetaverse.Vector3",
        ListValue::Rotation(_) => "OpenMetaverse.Quaternion",
        ListValue::List(_) => "InWorldz.Phlox.Types.LSLList",
    }
}

/// `Convert.ToInt32(data[idx])`: the pin's 8398 (the type code), 8408, 8422,
/// 8436, 8449 and 8461 (the hole shape) and 8480 (the sculpt type).
///
/// Measured. An integer carries. A float carries and rounds half to even —
/// 0.5 → 0, 1.5 → 2, 2.5 → 2, 3.5 → 4, −0.5 → 0 and −2.5 → −2 — which is the
/// rounding [`get_code`](crate::prim_params::get_code) already ports. A string
/// carries when it is an integer literal and nothing else, and throws
/// `FormatException` otherwise: `" 12 "`, `"+12"`, `"12\n"`, `"  12"` and
/// `"00012"` carry, while `"12.7"`, `"1e3"`, `"0x10"`, `"NaN"`, `"Infinity"`,
/// `"1,000"`, the full-width digits and `""` all throw, and so does an inner
/// separator — `"1 2"` and `"12\t3"` throw, the white being allowed at the ends
/// only. A float outside the range or not finite, and a string of digits outside
/// it, throw `OverflowException`. The null carries zero, which
/// `Convert.ToInt32((object)null)` answers. A key, a vector, a rotation or a
/// list throws `InvalidCastException`, none of them being `IConvertible`.
///
/// The string arm is *not* [`get_code`]'s: that one parses with
/// `try_parse_double` and so answers 13 for `"12.7"`, which the pin's
/// `Convert.ToInt32` refuses. The two disagree because the getter reader at
/// 9044 catches and the setter's `case PRIM_TYPE` does not; docs/found/Q502.md
/// records the divergence rather than folding one into the other.
///
/// The string arm's boundary is .NET's and not a trim. Measured at runtime
/// 10.0.15 under SDK 10.0.114 and en-US, what `Convert.ToInt32` carries is
/// `[white]* [sign]? digits [white]* [NUL]*` with white only at U+0009 through
/// U+000D and U+0020: `"  12"`, `"\t\r\n 12 \t\r\n"`, `"+12\0"` and `"12 \0"`
/// answer 12, while `"12\0 "`, `"12\0\t"`, `"12\0\0 "`, `" 12 \0 "` and
/// `"12\t3"` throw, a NUL before the digits throws, and the nineteen code points
/// `str::trim` takes beyond the six throw at either end — so `"\u{a0}0"` throws
/// at the pin where a trim carried zero, and `"0\0"` carries there where a trim
/// threw. [`convert_to_number_body`] is that boundary, and the message a throw
/// carries is the text as it was given and not the body. The two conversions
/// share that boundary and part above it, on the grammar: `Convert.ToDouble`
/// carries every row this arm carries and the decimals, the exponent, the
/// grouping and the word arms besides, so the pin reads both out of this one
/// case — 8398 and 8408 take `Convert.ToInt32` and 8410 takes
/// `(float)Convert.ToDouble`, which is [`type_double`]'s.
fn type_int(value: &ListValue) -> Result<i32, String> {
    match value {
        ListValue::Int(i) => Ok(*i),
        ListValue::Float(f) => type_int32_of_f64(f64::from(*f)),
        ListValue::Text(bytes) => {
            let text = String::from_utf8_lossy(bytes);
            // Nothing to parse is the boundary's `FormatException`, and the
            // message names the text as it was given.
            let Some(body) = convert_to_number_body(&text) else {
                return Err(not_in_a_correct_format(&text));
            };
            match body.parse::<i32>() {
                Ok(parsed) => Ok(parsed),
                // Digits that do not fit are the overflow's, not the parse's.
                Err(error)
                    if matches!(
                        error.kind(),
                        IntErrorKind::PosOverflow | IntErrorKind::NegOverflow
                    ) =>
                {
                    Err(OVERFLOW_INT32.to_owned())
                }
                Err(_) => Err(not_in_a_correct_format(&text)),
            }
        }
        ListValue::Key(_) | ListValue::Vector(_) | ListValue::Rotation(_) | ListValue::List(_) => {
            Err(unable_to_cast(
                element_type_name(value),
                "System.IConvertible",
            ))
        }
        ListValue::Null => Ok(0),
    }
}

/// The rounding of a float `Convert.ToInt32` answers: half to even, and the
/// `OverflowException` of a value outside the 32-bit range or not finite.
fn type_int32_of_f64(value: f64) -> Result<i32, String> {
    if !value.is_finite() {
        return Err(OVERFLOW_INT32.to_owned());
    }
    let rounded = value.round_ties_even();
    if rounded < f64::from(i32::MIN) || rounded > f64::from(i32::MAX) {
        return Err(OVERFLOW_INT32.to_owned());
    }
    Ok(rounded as i32)
}

/// `(Vector3)data[idx]`: the pin's `cut2`, `twist2`, `taper_b2`, `topshear2`,
/// `dimple2`, `holesize2`, `profilecut2` and `taper_a2`.
///
/// Measured: a vector carries and every other boxed element throws
/// `InvalidCastException`. `Vector3` declares one conversion operator and it
/// takes a `Vector3d` — reflection over the assembly finds no other — so an
/// `object` source is an unboxing cast and not a call to it.
fn type_vector(value: &ListValue) -> Result<[f32; 3], String> {
    match value {
        ListValue::Vector(vector) => Ok(*vector),
        ListValue::Null => Err(NOT_AN_OBJECT.to_owned()),
        other => Err(unable_to_cast(
            element_type_name(other),
            "OpenMetaverse.Vector3",
        )),
    }
}

/// `(float)Convert.ToDouble(data[idx])`: the pin's `hollow2` in all seven shape
/// cases and cases 4-6's `revolutions2`, `radiusoffset2` and `skew2`. The
/// `(float)` half never throws, so the narrowing is the pin's and not an
/// outcome of its own.
///
/// Measured: an integer and a float carry; a string carries the
/// `Convert.ToDouble` of it, which is [`convert_to_double`]'s measured boundary
/// and grammar over both of its arms, and refuses `"0x10"`, `"Infinity"` and a
/// Unicode white beside a digit; the null carries zero; a float outside the
/// range and `NaN` carry, because `Convert.ToDouble` answers the double and only
/// the `Int32` conversion overflows. A key, a vector, a rotation or a list
/// throws `InvalidCastException`.
///
/// The narrowing stays the pin's own `(float)` cast and not
/// [`convert_to_single`]: the two agree on every row the `convert-numbers`
/// recording carries, but the cast rounds a double that was itself rounded from
/// the text, and that is what 8410 does.
fn type_double(value: &ListValue) -> Result<f32, String> {
    match value {
        ListValue::Int(i) => Ok(*i as f32),
        ListValue::Float(f) => Ok(*f),
        ListValue::Text(bytes) => {
            let text = String::from_utf8_lossy(bytes);
            convert_to_double(&text)
                .map(|value| value as f32)
                .ok_or_else(|| not_in_a_correct_format(&text))
        }
        ListValue::Key(_) | ListValue::Vector(_) | ListValue::Rotation(_) | ListValue::List(_) => {
            Err(unable_to_cast(
                element_type_name(value),
                "System.IConvertible",
            ))
        }
        ListValue::Null => Ok(0.0),
    }
}

/// What the pin's `PRIM_TYPE` case (8395-8486) leaves behind.
#[derive(Debug)]
pub(crate) enum TypeWrite {
    /// The six shape cases: the eighteen fields the block carries, already
    /// applied to a scratch copy of the part's own shape.
    Shape(ShapeFields),
    /// Case 7: the map text and the type bits. The fields do not exist until
    /// the caller has resolved the map against the prim's inventory, because
    /// 8942's `return` on a nil id writes none of them. The path curve is the
    /// one field that survives that return: 8481 assigned Curve1 before the
    /// call and the helper does not put it back, so the caller writes the curve
    /// on its own and nothing else.
    Sculpt { map: String, type_bits: i32 },
}

/// The pin's `PRIM_TYPE` case: the per-case remainder guard `remain2`, the
/// path curve the case sets before it calls in, and the
/// `SetPrimitiveShapeParams*` helper it reaches.
///
/// The three outcomes are the case's own three. `Ok(Some(write))` is the write.
/// `Ok(None)` is any `break` — the list ending at the rule code (8397), a
/// remainder shorter than the case's own guard, or a type code the switch does
/// not name (8486) — which skips the rule, says nothing and writes nothing, and
/// the walk runs on. `Err(text)` is a conversion the case throws on and catches
/// nothing: the exception leaves the syscall and stops the script, so the walk
/// ends here and the rules after it do not run. `text` is the .NET exception's
/// own message, measured; [`type_int`], [`type_vector`] and [`type_double`] are
/// where each one comes from.
///
/// `DEFAULT_SLICE_VEC` (8757) is the slice the three straight cases pass, and
/// the cylinder's `ProfileShape = Circle` (8426) is already what the block
/// carries: `SetPrimitiveBlockShapeParams` writes the hollow nibble alone, so
/// the low nibble is Circle for every case and the assignment moves nothing.
///
/// Case 7's map read is the one exception to the throw-aware readers, and it is
/// the pin's own `ToString()` rather than a `Convert`: it throws on nothing but
/// the null, an LSL list holds no null, and the nested list it would render
/// (`[1,2]`, measured) is what [`element_to_string`]
/// (`crate::prim_params::element_to_string`) answers `None` for. That divergence
/// is recorded in docs/found/Q502.md and not folded in here, because it is not
/// one of the case's conversions and no recording witnesses it.
pub(crate) fn type_rule(
    shape: &ObjectShape,
    values: &[ListValue],
) -> Result<Option<TypeWrite>, String> {
    let Some(code) = values.first() else {
        // 8397: `if (idx >= data.Length) break;`
        return Ok(None);
    };
    let code = type_int(code)?;
    // `remain2` is the pin's count of the elements after the type code.
    let remain = values.len().saturating_sub(1);
    let mut scratch = shape.clone();
    match code {
        0..=2 => {
            if remain < 6 {
                return Ok(None);
            }
            let holeshape = type_int(&values[1])?;
            let cut = type_vector(&values[2])?;
            let hollow = type_double(&values[3])?;
            let twist = type_vector(&values[4])?;
            let taper_b = type_vector(&values[5])?;
            let topshear = type_vector(&values[6])?;
            scratch.path_curve = PATH_STRAIGHT;
            let fudge = if code == 0 {
                1
            } else if code == 1 {
                0
            } else {
                3
            };
            set_primitive_shape_params_common(
                &mut scratch,
                holeshape,
                cut,
                hollow,
                twist,
                taper_b,
                topshear,
                [0.0, 1.0, 0.0],
                fudge,
            );
            Ok(Some(TypeWrite::Shape(shape_fields(&scratch))))
        }
        3 => {
            if remain < 5 {
                return Ok(None);
            }
            let holeshape = type_int(&values[1])?;
            let cut = type_vector(&values[2])?;
            let hollow = type_double(&values[3])?;
            let twist = type_vector(&values[4])?;
            let dimple = type_vector(&values[5])?;
            scratch.path_curve = PATH_CURVE1;
            set_primitive_shape_params_sphere(
                &mut scratch,
                holeshape,
                cut,
                hollow,
                twist,
                dimple,
                5,
            );
            Ok(Some(TypeWrite::Shape(shape_fields(&scratch))))
        }
        4..=6 => {
            if remain < 11 {
                return Ok(None);
            }
            let holeshape = type_int(&values[1])?;
            let cut = type_vector(&values[2])?;
            let hollow = type_double(&values[3])?;
            let twist = type_vector(&values[4])?;
            let holesize = type_vector(&values[5])?;
            let topshear = type_vector(&values[6])?;
            let profilecut = type_vector(&values[7])?;
            let taper_a = type_vector(&values[8])?;
            let revolutions = type_double(&values[9])?;
            let radiusoffset = type_double(&values[10])?;
            let skew = type_double(&values[11])?;
            scratch.path_curve = PATH_CURVE1;
            let fudge = if code == 4 {
                0
            } else if code == 5 {
                1
            } else {
                3
            };
            set_primitive_shape_params_torus(
                &mut scratch,
                holeshape,
                cut,
                hollow,
                twist,
                holesize,
                topshear,
                profilecut,
                taper_a,
                revolutions,
                radiusoffset,
                skew,
                fudge,
            );
            Ok(Some(TypeWrite::Shape(shape_fields(&scratch))))
        }
        7 => {
            if remain < 2 {
                return Ok(None);
            }
            let map = match crate::prim_params::element_to_string(&values[1]) {
                Some(map) => map,
                // 8479's `ToString()` and not a conversion: a nested list is
                // the one shape the pin renders and this answers `None` for
                // (the doc above records it), and no null reaches an LSL list.
                None => return Ok(None),
            };
            let type_bits = type_int(&values[2])?;
            scratch.path_curve = PATH_CURVE1;
            Ok(Some(TypeWrite::Sculpt { map, type_bits }))
        }
        // The switch names 0-7 and falls through to the `break` at 8486.
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::objects::default_box;
    use crate::prim_appearance::shape_fields;

    fn shape() -> ObjectShape {
        default_box()
    }

    fn sculpted() -> ObjectShape {
        let mut value = shape();
        // A `0x30` sculpt entry, written by the encoder this row does not
        // change so the type helpers are tested against the real blob form:
        // a 17-byte payload, a 16-byte asset id and the type byte.
        let mut payload = [0u8; 17];
        payload[16] = 1;
        value.extra_params = crate::xml::apply_extra_param(&[], 0x30, true, &payload)
            .expect("a 17-byte sculpt payload is inside the extra-parameters bound");
        assert_eq!(extra_sculpt(&value.extra_params), Some(1));
        value
    }

    fn set_profile(value: &mut ObjectShape, profile: u8, path: u8) {
        value.profile_curve = (value.profile_curve & 0xf0) | profile;
        value.path_curve = path;
    }

    #[test]
    fn pack_path_shear_matches_the_measured_assembly() {
        // Every point measured from `UtopiaSkye.OpenMetaverse` 1.2.9's
        // `Primitive.PackPathShear` on this host.
        let cases: [(f32, i8); 34] = [
            (0.0, 0),
            (-0.0, 0),
            (0.005, 0),
            (0.01, 1),
            (-0.01, -1),
            (0.015, 2),
            (0.02, 2),
            (0.1, 10),
            (0.125, 12),
            (0.129, 13),
            (0.5, 50),
            (1.0, 100),
            (1.27, 127),
            (1.275, -128),
            (1.28, -128),
            (2.55, -1),
            (2.56, 0),
            (-1.0, -100),
            (-1.27, -127),
            (-1.28, -128),
            (-2.55, 1),
            (0.635, 64),
            (0.645, 64),
            (1.995, -56),
            (2.0, -56),
            (-0.64, -64),
            (0.3, 30),
            (-0.3, -30),
            (3.0, 44),
            (-3.0, -44),
            (1e10, -1),
            (-1e10, 0),
            (f32::NAN, 0),
            (f32::INFINITY, -1),
        ];
        for (input, want) in cases {
            assert_eq!(pack_path_shear(input), want, "pack_path_shear({input})");
        }
        // The two the assembly was not asked for, from the same saturating
        // `conv.i1` the measured points show.
        assert_eq!(pack_path_shear(f32::NEG_INFINITY), 0);
        // A double-precision multiply would answer 1 here, not 2: the pin's
        // `0.015` case is what pins the multiply to single precision.
        assert_eq!(pack_path_shear(0.015), 2);
    }

    #[test]
    fn unpack_path_shear_matches_the_measured_assembly() {
        assert_eq!(unpack_path_shear(-128), -1.28);
        assert_eq!(unpack_path_shear(-100), -1.0);
        assert_eq!(unpack_path_shear(-64), -0.64);
        assert_eq!(unpack_path_shear(-3), -0.03);
        assert_eq!(unpack_path_shear(0), 0.0);
        assert_eq!(unpack_path_shear(1), 0.01);
        assert_eq!(unpack_path_shear(100), 1.0);
        assert_eq!(unpack_path_shear(127), 1.27);
        // The pin decodes the stored `u8` inline as `b < 128 ? b * 0.01f :
        // (b - 256) * 0.01f` (`PrimitiveBaseShape.cs` 1423). Both forms must
        // agree, or the getter and the wire decode would disagree.
        for b in 0u8..=255 {
            let inline = if b < 128 {
                f32::from(b) * 0.01f32
            } else {
                f32::from(b as i16 - 256) * 0.01f32
            };
            assert_eq!(
                unpack_path_shear(b as i8),
                inline,
                "unpack disagrees with the inline decode at {b}"
            );
        }
    }

    #[test]
    fn get_script_prim_type_walks_the_profile_and_path_curves() {
        let mut value = shape();
        set_profile(&mut value, PROFILE_CIRCLE, PATH_STRAIGHT);
        assert_eq!(get_script_prim_type(&value), 1);
        set_profile(&mut value, PROFILE_CIRCLE, PATH_FLEXIBLE);
        assert_eq!(get_script_prim_type(&value), 1);
        set_profile(&mut value, PROFILE_CIRCLE, PATH_CURVE1);
        assert_eq!(get_script_prim_type(&value), 4);
        set_profile(&mut value, PROFILE_SQUARE, PATH_STRAIGHT);
        assert_eq!(get_script_prim_type(&value), 0);
        set_profile(&mut value, PROFILE_SQUARE, PATH_CURVE1);
        assert_eq!(get_script_prim_type(&value), 5);
        set_profile(&mut value, PROFILE_EQUILATERAL, PATH_STRAIGHT);
        assert_eq!(get_script_prim_type(&value), 2);
        set_profile(&mut value, PROFILE_EQUILATERAL, PATH_FLEXIBLE);
        assert_eq!(get_script_prim_type(&value), 2);
        set_profile(&mut value, PROFILE_EQUILATERAL, PATH_CURVE1);
        assert_eq!(get_script_prim_type(&value), 6);
        set_profile(&mut value, PROFILE_HALF, PATH_CURVE1);
        assert_eq!(get_script_prim_type(&value), 3);
        set_profile(&mut value, PROFILE_HALF, PATH_CURVE2);
        assert_eq!(get_script_prim_type(&value), 3);
    }

    #[test]
    fn get_script_prim_type_falls_through_to_zero() {
        let mut value = shape();
        // A half-circle on a straight path matches the profile and no path.
        set_profile(&mut value, PROFILE_HALF, PATH_STRAIGHT);
        assert_eq!(get_script_prim_type(&value), 0);
        // A profile nibble outside the four the walk knows.
        set_profile(&mut value, 2, PATH_STRAIGHT);
        assert_eq!(get_script_prim_type(&value), 0);
        // A path curve outside the three.
        set_profile(&mut value, PROFILE_SQUARE, PATH_CURVE2);
        assert_eq!(get_script_prim_type(&value), 0);
        // The hollow nibble is masked off: `ProfileCurve & 0x07`, not `& 0x0f`.
        value.profile_curve = 48 | PROFILE_HALF;
        value.path_curve = PATH_CURVE2;
        assert_eq!(get_script_prim_type(&value), 3);
    }

    #[test]
    fn get_script_prim_type_answers_seven_for_a_sculpt() {
        let mut value = sculpted();
        set_profile(&mut value, PROFILE_CIRCLE, PATH_STRAIGHT);
        assert_eq!(get_script_prim_type(&value), 7);
        // The sculpt short-circuit comes first, so even a shape the profile
        // walk would not recognise answers seven.
        value.profile_curve = 2;
        assert_eq!(get_script_prim_type(&value), 7);
    }

    #[test]
    fn scene_prim_type_is_the_viewer_walk_plus_the_sculpt_branch() {
        let mut value = shape();
        set_profile(&mut value, PROFILE_SQUARE, PATH_STRAIGHT);
        assert_eq!(scene_prim_type(&value, false), ScenePrimType::Box);
        assert_eq!(scene_prim_type(&value, true), ScenePrimType::Box);
        set_profile(&mut value, PROFILE_SQUARE, PATH_CURVE1);
        assert_eq!(scene_prim_type(&value, false), ScenePrimType::Tube);
        set_profile(&mut value, PROFILE_CIRCLE, PATH_STRAIGHT);
        assert_eq!(scene_prim_type(&value, false), ScenePrimType::Cylinder);
        set_profile(&mut value, PROFILE_CIRCLE, PATH_FLEXIBLE);
        assert_eq!(scene_prim_type(&value, false), ScenePrimType::Cylinder);
        set_profile(&mut value, PROFILE_CIRCLE, PATH_CURVE1);
        assert_eq!(scene_prim_type(&value, false), ScenePrimType::Torus);
        set_profile(&mut value, PROFILE_HALF, PATH_CURVE2);
        assert_eq!(scene_prim_type(&value, false), ScenePrimType::Sphere);
        set_profile(&mut value, PROFILE_EQUILATERAL, PATH_STRAIGHT);
        assert_eq!(scene_prim_type(&value, false), ScenePrimType::Prism);
        set_profile(&mut value, PROFILE_EQUILATERAL, PATH_CURVE1);
        assert_eq!(scene_prim_type(&value, false), ScenePrimType::Ring);
        set_profile(&mut value, PROFILE_HALF, PATH_STRAIGHT);
        assert_eq!(scene_prim_type(&value, false), ScenePrimType::Box);
        set_profile(&mut value, 2, PATH_STRAIGHT);
        assert_eq!(scene_prim_type(&value, false), ScenePrimType::Box);
    }

    #[test]
    fn scene_prim_type_sees_a_sculpt_only_when_it_is_told_to() {
        let mut value = sculpted();
        set_profile(&mut value, PROFILE_CIRCLE, PATH_STRAIGHT);
        assert_eq!(scene_prim_type(&value, false), ScenePrimType::Sculpt);
        assert_eq!(scene_prim_type(&value, true), ScenePrimType::Cylinder);
        // The default argument is `ignoreSculpt = false`.
        assert_eq!(
            scene_prim_type(&value, false),
            ScenePrimType::Sculpt,
            "a sculpt part must not answer its geometric type by default"
        );
    }

    #[test]
    fn update_slice_orders_then_clamps_the_pair() {
        let mut value = shape();
        // (0.9, 0.1) arrives the wrong way round and is swapped.
        assert!(update_slice(&mut value, 0.9, 0.1));
        assert_eq!(value.path_begin, 5000);
        // `1 - 0.9` is `0.10000002384185791` in single precision, and
        // `50000 *` that is `5000.0011920928955`, which truncates to 5000.
        assert_eq!(value.path_end, 5000);
        // The second call asks for what is already stored, so nothing moves.
        assert!(!update_slice(&mut value, 0.1, 0.9));
    }

    #[test]
    fn update_slice_caps_begin_at_end_minus_two_percent() {
        let mut value = shape();
        update_slice(&mut value, 0.5, 0.5);
        // 0.5 - 0.02 = 0.48 -> 24000, and 1 - 0.5 = 0.5 -> 25000.
        assert_eq!(value.path_begin, 24000);
        assert_eq!(value.path_end, 25000);
    }

    #[test]
    fn update_slice_resets_a_pair_that_is_all_below_two_percent() {
        let mut value = shape();
        // Both ends under two percent: the pin puts the start back at 0 and
        // lifts the end to 0.02, so the stored pair is never empty.
        update_slice(&mut value, 0.0, 0.01);
        assert_eq!(value.path_begin, 0);
        assert_eq!(value.path_end, 49000);
        // An end of exactly 0.02 does not reset. The start is capped at
        // `end - 0.02`, so on this path it can never go negative and the
        // `(ushort)` wrap is unreachable.
        value.path_begin = 0;
        value.path_end = 0;
        update_slice(&mut value, 0.02, 0.0);
        assert_eq!(value.path_begin, 0);
        assert_eq!(value.path_end, 49000);
        // A start above two percent with an end below it: the end alone
        // decides, and the pair is not reset.
        value.path_begin = 0;
        value.path_end = 0;
        update_slice(&mut value, 0.5, 0.01);
        assert_eq!(value.path_begin, 500);
        assert_eq!(value.path_end, 25000);
    }

    #[test]
    fn update_slice_writes_the_profile_pair_for_a_round_prim() {
        let mut value = shape();
        set_profile(&mut value, PROFILE_CIRCLE, PATH_CURVE1);
        assert!(update_slice(&mut value, 0.2, 0.8));
        assert_eq!(value.profile_begin, 10000);
        // `1 - 0.8` is `0.19999998807907104` in single precision and
        // `50000 *` that is `9999.9994039535522`, the float below 10000, so
        // the truncation lands on 9999. The pin stores the same 9999.
        assert_eq!(value.profile_end, 9999);
        // The path pair is untouched on the profile side.
        assert_eq!(value.path_begin, 0);
        assert_eq!(value.path_end, 0);
        assert!(!update_slice(&mut value, 0.2, 0.8));
    }

    #[test]
    fn update_slice_writes_the_path_pair_for_a_sculpt() {
        // `GetPrimType()` answers SCULPT, which is in neither list, so the path
        // branch takes it.
        let mut value = sculpted();
        set_profile(&mut value, PROFILE_CIRCLE, PATH_CURVE1);
        assert!(update_slice(&mut value, 0.3, 0.7));
        assert_eq!(value.path_begin, 15000);
        assert_eq!(value.path_end, 15000);
        assert_eq!(value.profile_begin, 0);
    }

    #[test]
    fn block_shape_params_normalises_the_holeshape_and_clamps_the_rest() {
        let base = shape();
        let block =
            set_primitive_block_shape_params(&base, 7, [0.25, 0.75, 0.0], 0.5, [0.5, -0.5, 0.0]);
        // 7 is not a hollow shape, so it becomes 0 and the profile nibble stays Circle.
        assert_eq!(block.profile_curve, 0);
        assert_eq!(block.profile_begin, 12500);
        assert_eq!(block.profile_end, 12500);
        assert_eq!(block.profile_hollow, 25000);
        assert_eq!(block.path_twist_begin, 50);
        assert_eq!(block.path_twist, -50);
        // 8823 copies the part's own curve onto the block.
        assert_eq!(block.path_curve, base.path_curve);
        // Everything the block does not assign stays zero.
        assert_eq!(block.path_skew, 0);
        assert_eq!(block.path_revolutions, 0);

        for hollow in [0i32, 16, 32, 48] {
            let block = set_primitive_block_shape_params(
                &base,
                hollow,
                [0.0, 1.0, 0.0],
                0.0,
                [0.0, 0.0, 0.0],
            );
            assert_eq!(block.profile_curve, hollow as u8);
        }
    }

    #[test]
    fn block_shape_params_keeps_a_two_percent_band_and_wraps_a_negative_cut() {
        let base = shape();
        // A band narrower than two percent pushes the start below zero.
        let block =
            set_primitive_block_shape_params(&base, 0, [0.5, 0.505, 0.0], 0.0, [0.0, 0.0, 0.0]);
        // cut.X becomes 0.485 -> 24250, and cut.Y is left at 0.505 -> 24750.
        assert_eq!(block.profile_begin, 24250);
        assert_eq!(block.profile_end, 24750);
        // A negative cut wraps through `(ushort)` rather than clamping.
        let block =
            set_primitive_block_shape_params(&base, 0, [-0.02, 0.0, 0.0], 0.0, [0.0, 0.0, 0.0]);
        // Both components clamp to 0, so 8810's repair does run and sets
        // `cut.X` to -0.02; `50000 * -0.02` is -1000 in f32, and the cast wraps.
        assert_eq!(block.profile_begin, 64536);
        assert_eq!(block.profile_end, 50000);
    }

    #[test]
    fn block_shape_params_clamps_hollow_to_ninety_nine_percent() {
        let base = shape();
        let block =
            set_primitive_block_shape_params(&base, 0, [0.0, 1.0, 0.0], 5.0, [0.0, 0.0, 0.0]);
        assert_eq!(block.profile_hollow, 49500);
        let block =
            set_primitive_block_shape_params(&base, 0, [0.0, 1.0, 0.0], -5.0, [0.0, 0.0, 0.0]);
        assert_eq!(block.profile_hollow, 0);
    }

    #[test]
    fn common_shape_params_uses_the_double_two_and_packs_the_shear() {
        let mut value = shape();
        value.path_curve = PATH_STRAIGHT;
        set_primitive_shape_params_common(
            &mut value,
            32,
            [0.1, 0.9, 0.0],
            0.25,
            [0.2, -0.2, 0.0],
            [0.5, 1.5, 0.0],
            [0.25, -0.25, 0.0],
            [0.1, 0.9, 0.0],
            5,
        );
        // 32 | 5, the torus profile nibble.
        assert_eq!(value.profile_curve, 37);
        assert_eq!(value.path_curve, PATH_STRAIGHT);
        // 100 * (2.0 - 0.5) = 150, and 100 * (2.0 - 1.5) = 50.
        assert_eq!(value.path_scale_x, 150);
        assert_eq!(value.path_scale_y, 50);
        // pack(0.25) = 25 and pack(-0.25) = -25, stored as a byte.
        assert_eq!(value.path_shear_x, 25);
        assert_eq!(value.path_shear_y, 231);
        // 50000 * 0.1 = 5000, and 50000 * (1 - 0.9) = 5000.
        assert_eq!(value.path_begin, 5000);
        assert_eq!(value.path_end, 5000);
        assert_eq!(value.profile_begin, 5000);
        assert_eq!(value.profile_end, 5000);
        assert_eq!(value.profile_hollow, 12500);
        assert_eq!(value.path_twist_begin, 20);
        assert_eq!(value.path_twist, -20);
        // The five fields the common path never assigns are zeroed, not kept.
        assert_eq!(value.path_skew, 0);
        assert_eq!(value.path_radius_offset, 0);
        assert_eq!(value.path_revolutions, 0);
        assert_eq!(value.path_taper_x, 0);
        assert_eq!(value.path_taper_y, 0);
    }

    #[test]
    fn common_shape_params_uses_the_single_two_on_the_torus_side() {
        // The same taper value through the torus helper, whose literal is `2`
        // and so is single precision. Both answers are the same here; the test
        // exists so a reader can see the two literals were read, and it fails
        // if either product is moved to the other's precision without the
        // values below changing.
        let mut value = shape();
        set_primitive_shape_params_torus(
            &mut value,
            0,
            [0.0, 1.0, 0.0],
            0.0,
            [0.0, 0.0, 0.0],
            [0.5, 0.25, 0.0],
            [0.0, 0.0, 0.0],
            [0.2, 0.8, 0.0],
            [0.5, -0.5, 0.0],
            2.5,
            0.5,
            0.25,
            1,
        );
        // 100 * (2 - 0.5) = 150 and 100 * (2 - 0.25) = 175.
        assert_eq!(value.path_scale_x, 150);
        assert_eq!(value.path_scale_y, 175);
        assert_eq!(value.path_taper_x, 50);
        assert_eq!(value.path_taper_y, -50);
        // 66.666667 * (2.5 - 1.0) = 100.0000005, truncated.
        assert_eq!(value.path_revolutions, 100);
        assert_eq!(value.path_radius_offset, 50);
        assert_eq!(value.path_skew, 25);
        // The profile band is five percent wide, not two.
        assert_eq!(value.profile_begin, 10000);
        // `1 - 0.8` truncates down to 9999 here as well.
        assert_eq!(value.profile_end, 9999);
        // The path pair copies the profile pair the cut derived, before the
        // band is recomputed: a cut of [0, 1] gives 0 and `50000 * (1 - 1)`.
        assert_eq!(value.path_begin, 0);
        assert_eq!(value.path_end, 0);
        assert_eq!(value.profile_curve, 1);
    }

    #[test]
    fn torus_shape_params_moves_both_ends_when_the_band_would_go_negative() {
        let mut value = shape();
        set_primitive_shape_params_torus(
            &mut value,
            0,
            [0.0, 1.0, 0.0],
            0.0,
            [0.0, 0.0, 0.0],
            [0.5, 0.25, 0.0],
            [0.0, 0.0, 0.0],
            [0.0, 0.01, 0.0],
            [0.0, 0.0, 0.0],
            1.0,
            0.0,
            0.0,
            0,
        );
        // 0.01 - 0.0 = 0.01 < 0.05, so the start becomes -0.04 and the pin
        // resets both ends instead of storing a wrapped start.
        assert_eq!(value.profile_begin, 0);
        assert_eq!(value.profile_end, 47500);
    }

    #[test]
    fn torus_shape_params_clamps_revolutions_and_hole_size() {
        let mut value = shape();
        set_primitive_shape_params_torus(
            &mut value,
            0,
            [0.0, 1.0, 0.0],
            0.0,
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [0.2, 0.8, 0.0],
            [0.0, 0.0, 0.0],
            9.0,
            4.0,
            -3.0,
            0,
        );
        // revolutions clamps to 4, and 66.666667 * 3.0 = 200.000001.
        assert_eq!(value.path_revolutions, 200);
        // holesize.X clamps up to 0.01 -> 100 * 1.99 = 199, and Y down to 0.05
        // -> 100 * 1.95 = 195.
        assert_eq!(value.path_scale_x, 199);
        assert_eq!(value.path_scale_y, 195);
        // radiusoffset clamps to 1 and skew to -0.95.
        assert_eq!(value.path_radius_offset, 100);
        assert_eq!(value.path_skew, -95);
    }

    #[test]
    fn sphere_shape_params_copies_the_cut_then_rewrites_the_profile() {
        let mut value = shape();
        value.path_curve = PATH_CURVE2;
        set_primitive_shape_params_sphere(
            &mut value,
            0,
            [0.2, 0.8, 0.0],
            0.1,
            [0.0, 0.0, 0.0],
            [0.3, 0.7, 0.0],
            3,
        );
        // The path pair is the cut pair, copied before the dimple rewrites the
        // profile pair. `1 - 0.8` truncates the end down to 9999.
        assert_eq!(value.path_begin, 10000);
        assert_eq!(value.path_end, 9999);
        // The dimple band: 0.7 - 0.2 is not below 0.02, so dimple.X stays 0.3.
        assert_eq!(value.profile_begin, 15000);
        assert_eq!(value.profile_end, 15000);
        assert_eq!(value.path_scale_x, 100);
        assert_eq!(value.path_scale_y, 100);
        assert_eq!(value.profile_curve, 3);
        assert_eq!(value.path_curve, PATH_CURVE2);
    }

    #[test]
    fn sphere_shape_params_reads_the_callers_unclamped_cut() {
        // 8871 compares `dimple.Y` against `cut.X` and assigns from `cut.Y`.
        // `Vector3` is a struct, so the block helper's clamping never reaches
        // the caller's vector and this uses the raw values.
        let mut value = shape();
        set_primitive_shape_params_sphere(
            &mut value,
            0,
            [0.9, 0.1, 0.0],
            0.0,
            [0.0, 0.0, 0.0],
            [0.5, 0.5, 0.0],
            0,
        );
        // 0.5 - 0.9 is below 0.02, so dimple.X becomes 0.1 - 0.02 = 0.08.
        assert_eq!(value.profile_begin, 4000);
        // dimple.Y itself is clamped to [0, 1], so the end is 50000 * 0.5.
        assert_eq!(value.profile_end, 25000);
        // A cut the clamp would have lifted still drives the assignment, and a
        // negative one wraps through `(ushort)` instead of clamping: the band
        // fires against the raw 0.9, so dimple.X becomes -0.02 - 0.02 = -0.04
        // and `50000 * -0.04` is -2000, stored as 63536.
        let mut value = shape();
        set_primitive_shape_params_sphere(
            &mut value,
            0,
            [0.9, -0.02, 0.0],
            0.0,
            [0.0, 0.0, 0.0],
            [0.5, 0.5, 0.0],
            0,
        );
        assert_eq!(value.profile_begin, 63536);
    }

    #[test]
    fn sculpt_shape_params_resolves_the_id_then_zeroes_the_block() {
        let mut value = shape();
        set_profile(&mut value, PROFILE_HALF, PATH_CURVE2);
        let id = Uuid::from_u128(0x1111_2222_3333_4444_5555_6666_7777_8888);
        assert_eq!(
            set_primitive_shape_params_sculpt(&mut value, Uuid::nil(), 3),
            None
        );
        // The nil id leaves all eighteen fields alone.
        assert_eq!(value.path_curve, PATH_CURVE2);
        assert_eq!(value.profile_curve & 0x07, PROFILE_HALF);

        // Type 9 is not one of 1..=4, so the low nibble becomes 1 and the
        // option bits above it survive.
        assert_eq!(
            set_primitive_shape_params_sculpt(&mut value, id, 0x20 | 9),
            Some(0x21)
        );
        assert_eq!(value.path_scale_x, 100);
        assert_eq!(value.path_scale_y, 150);
        assert_eq!(value.path_curve, PATH_CURVE1);
        // A fresh block zeroes everything the helper does not assign, including
        // the curve the part carried before.
        assert_eq!(value.profile_curve, 0);
        assert_eq!(value.profile_begin, 0);
        assert_eq!(value.profile_hollow, 0);
        assert_eq!(value.path_twist, 0);
        // A valid type is stored as it came.
        for bits in [1i32, 2, 3, 4] {
            assert_eq!(
                set_primitive_shape_params_sculpt(&mut value, id, bits),
                Some(bits as u8)
            );
        }
    }

    #[test]
    fn a_nan_argument_stays_nan_through_every_clamp() {
        // .NET's `Math.Min` and `Math.Max` propagate NaN; Rust's `f32::min` and
        // `max` drop it. Every clamp in the pin's helpers is written
        // `Math.Max(low, Math.Min(high, v))`, so a NaN argument reaches the
        // conversion, and `(ushort)(50000 * NaN)` is 0 on both sides.
        let base = shape();
        let block = set_primitive_block_shape_params(
            &base,
            0,
            [f32::NAN, 0.5, 0.0],
            f32::NAN,
            [f32::NAN, 0.0, 0.0],
        );
        assert_eq!(block.profile_begin, 0);
        assert_eq!(block.profile_hollow, 0);
        assert_eq!(block.path_twist_begin, 0);

        let mut value = shape();
        set_primitive_shape_params_common(
            &mut value,
            0,
            [0.0, 1.0, 0.0],
            0.0,
            [0.0, 0.0, 0.0],
            [f32::NAN, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            0,
        );
        // `2.0 - NaN` is NaN, `(byte)NaN` is 0, and the slice band check is
        // false against NaN so the start keeps its clamped 0.
        assert_eq!(value.path_scale_x, 0);
        assert_eq!(value.path_begin, 0);
    }

    #[test]
    fn block_of_reads_the_shape_back() {
        let mut value = shape();
        let before = shape_fields(&value);
        set_primitive_shape_params_common(
            &mut value,
            0,
            [0.0, 1.0, 0.0],
            0.0,
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            0,
        );
        assert_ne!(shape_fields(&value), before);
        // The extra-parameters blob is not one of the eighteen, so a shape
        // write leaves it alone.
        assert_eq!(value.extra_params, shape().extra_params);
    }

    /// The high nibble of `profile_curve`, which is where the pin's
    /// `HollowShape` lives (`PrimitiveBaseShape.cs` 188-206).
    #[test]
    fn the_hollow_getter_answers_the_four_nibbles_and_zero_otherwise() {
        let mut value = shape();
        for (nibble, want) in [(0x00u8, 0), (0x10, 16), (0x20, 32), (0x30, 48)] {
            value.profile_curve = nibble | 1;
            assert_eq!(get_hollow_shape(&value), want, "nibble {nibble:#04x}");
        }
        // The low nibble is not part of it: this is the shape the prim-type walk
        // above reads as a sphere, and the getter still answers the hollow.
        value.profile_curve = 48 | PROFILE_HALF;
        assert_eq!(get_hollow_shape(&value), 48);
        // A nibble the enum does not define answers `Same`, not itself: the
        // pin's setter validates with `Enum.IsDefined` and falls back (200-206).
        value.profile_curve = 0x50 | PROFILE_SQUARE;
        assert_eq!(get_hollow_shape(&value), 0);
        value.profile_curve = 0x40;
        assert_eq!(get_hollow_shape(&value), 0);
    }

    /// The read side of [`update_slice`]: the same type test picks the same pair.
    #[test]
    fn the_slice_getter_reads_back_the_pair_the_type_walk_picks() {
        // A box carries its cut on the path pair.
        let mut value = shape();
        set_profile(&mut value, PROFILE_SQUARE, PATH_STRAIGHT);
        assert!(update_slice(&mut value, 0.1, 0.9));
        assert_eq!((value.path_begin, value.path_end), (5000, 5000));
        assert_eq!(get_prim_slice(&value), [0.1, 0.9, 0.0]);

        // A sphere carries it on the profile pair, and the getter reads that
        // pair for the sphere too. `1 - 0.8` truncated the stored end down to
        // 9999, so the read-back is not the 0.8 that went in: the getter answers
        // what is stored, which is what the pin answers.
        set_profile(&mut value, PROFILE_HALF, PATH_CURVE2);
        assert!(update_slice(&mut value, 0.2, 0.8));
        assert_eq!((value.profile_begin, value.profile_end), (10000, 9999));
        let cut = get_prim_slice(&value);
        assert!(
            (cut[0] - 0.2).abs() < 1e-6,
            "the begin read back as {}",
            cut[0]
        );
        assert!(
            (cut[1] - 0.80002).abs() < 1e-6,
            "the end read back as {}, not the 0.80002 the stored 9999 gives",
            cut[1]
        );

        // A sculpt has no cut at all and answers the pin's `DEFAULT_SLICE_VEC`
        // (8757), whatever its two pairs hold.
        let sculpt = sculpted();
        assert_eq!(get_prim_slice(&sculpt), [0.0, 1.0, 0.0]);
    }

    /// 9327-9336 through the setter the write arm uses. The fixture is the one
    /// `common_shape_params_uses_the_double_two_and_packs_the_shear` already
    /// pins, with the box fudge and a hollow the getter must report.
    #[test]
    fn the_type_getter_answers_seven_elements_for_a_box() {
        let mut value = shape();
        value.path_curve = PATH_STRAIGHT;
        set_primitive_shape_params_common(
            &mut value,
            32,
            [0.1, 0.9, 0.0],
            0.25,
            [0.2, -0.2, 0.0],
            [0.5, 1.5, 0.0],
            [0.25, -0.25, 0.0],
            [0.1, 0.9, 0.0],
            1,
        );
        assert_eq!(get_script_prim_type(&value), 0);
        // 32 is the square hollow and the fudge makes the profile nibble square.
        assert_eq!(value.profile_curve, 33);

        let got = get_prim_type_params(&value, "");
        // One element for the type, then six: the hollow, the profile cut, the
        // hollow as a float, the twist, the scales and the shear.
        assert_eq!(got.len(), 7);
        assert_eq!(got[0], ListValue::Int(0));
        assert_eq!(got[1], ListValue::Int(32));
        assert_eq!(got[2], ListValue::Vector([0.1, 0.9, 0.0]));
        // The double `50000.0` over the stored 12500, then cast back.
        assert_eq!(got[3], ListValue::Float(0.25));
        assert_eq!(got[4], ListValue::Vector([0.2, -0.2, 0.0]));
        assert_eq!(got[5], ListValue::Vector([0.5, 1.5, 0.0]));
        // The shear comes back out through `(sbyte)` of the stored byte: 231 is
        // -25, and `unpack_path_shear(-25)` is -0.25.
        assert_eq!(got[6], ListValue::Vector([0.25, -0.25, 0.0]));
        // The caller's resolved sculpt name is not read for a type below seven.
        let ignored = get_prim_type_params(&value, "not used");
        assert_eq!(ignored, got);
    }

    /// 8443-8452 sets the path curve to Curve1 and fudges five, then
    /// 9337-9343 answers the type, the hollow, the *path* cut, the hollow as a
    /// single-precision float, the twist and the profile cut.
    #[test]
    fn the_type_getter_answers_six_elements_for_a_sphere() {
        let mut value = shape();
        value.path_curve = PATH_CURVE1;
        set_primitive_shape_params_sphere(
            &mut value,
            16,
            [0.2, 0.8, 0.0],
            0.1,
            [0.0, 0.0, 0.0],
            [0.3, 0.7, 0.0],
            5,
        );
        assert_eq!(get_script_prim_type(&value), 3);
        assert_eq!(value.profile_curve, 21);
        // The path pair is the cut pair the helper copied before the dimple
        // rewrote the profile pair, and `1 - 0.8` truncated its end to 9999.
        assert_eq!((value.path_begin, value.path_end), (10000, 9999));
        assert_eq!((value.profile_begin, value.profile_end), (15000, 15000));

        let got = get_prim_type_params(&value, "");
        assert_eq!(got.len(), 6);
        assert_eq!(got[0], ListValue::Int(3));
        assert_eq!(got[1], ListValue::Int(16));
        assert_eq!(got[2], ListValue::Vector([0.2, 0.80002, 0.0]));
        // Case 3 divides by the single `50000.0f` where cases 0-2 and 4-6 divide
        // by the double `50000.0`; both answer 0.1 over the stored 5000.
        assert_eq!(got[3], ListValue::Float(0.1));
        assert_eq!(got[4], ListValue::Vector([0.0, 0.0, 0.0]));
        assert_eq!(got[5], ListValue::Vector([0.3, 0.7, 0.0]));
    }

    /// 9349-9363, eleven elements after the type. The last three are the ones
    /// whose divisors carry no `f`, so they divide in double precision and are
    /// cast back; the fixture is the torus the single-precision `2` test above
    /// already pins, with fudge zero so the profile nibble is a circle.
    #[test]
    fn the_type_getter_answers_twelve_elements_for_a_torus() {
        let mut value = shape();
        value.path_curve = PATH_CURVE1;
        set_primitive_shape_params_torus(
            &mut value,
            0,
            [0.0, 1.0, 0.0],
            0.0,
            [0.0, 0.0, 0.0],
            [0.5, 0.25, 0.0],
            [0.0, 0.0, 0.0],
            [0.2, 0.8, 0.0],
            [0.5, -0.5, 0.0],
            2.5,
            0.5,
            0.25,
            0,
        );
        assert_eq!(get_script_prim_type(&value), 4);
        assert_eq!(value.profile_curve, 0);

        let got = get_prim_type_params(&value, "");
        assert_eq!(got.len(), 12);
        assert_eq!(got[0], ListValue::Int(4));
        assert_eq!(got[1], ListValue::Int(0));
        // The path pair is the block's cut pair, copied before the profile band
        // was recomputed, so both ends are zero.
        assert_eq!(got[2], ListValue::Vector([0.0, 1.0, 0.0]));
        assert_eq!(got[3], ListValue::Float(0.0));
        assert_eq!(got[4], ListValue::Vector([0.0, 0.0, 0.0]));
        // `1 - (150/100 - 1)` and `1 - (175/100 - 1)`.
        assert_eq!(got[5], ListValue::Vector([0.5, 0.25, 0.0]));
        assert_eq!(got[6], ListValue::Vector([0.0, 0.0, 0.0]));
        assert_eq!(got[7], ListValue::Vector([0.2, 0.80002, 0.0]));
        assert_eq!(got[8], ListValue::Vector([0.5, -0.5, 0.0]));
        // `(float)(100 / 66.666667 + 1.0)`: the double quotient is
        // 1.4999999925, which rounds to 2.5 in single precision.
        assert_eq!(got[9], ListValue::Float(2.5));
        assert_eq!(got[10], ListValue::Float(0.5));
        assert_eq!(got[11], ListValue::Float(0.25));
    }

    /// 9344-9348: the resolved texture text and the stored type byte. The name
    /// is handed in already resolved, so the helper only carries its bytes.
    #[test]
    fn the_type_getter_answers_three_elements_for_a_sculpt() {
        let mut value = sculpted();
        set_profile(&mut value, PROFILE_CIRCLE, PATH_CURVE1);
        assert_eq!(get_script_prim_type(&value), 7);

        let got = get_prim_type_params(&value, "sculpt map");
        assert_eq!(got.len(), 3);
        assert_eq!(got[0], ListValue::Int(7));
        assert_eq!(got[1], ListValue::Text(b"sculpt map".to_vec()));
        assert_eq!(got[2], ListValue::Int(1));

        // The type comes from the entry, not from the shape fields: rewrite the
        // payload and the answer follows.
        let mut payload = [0u8; 17];
        payload[16] = 4;
        value.extra_params = crate::xml::apply_extra_param(&[], 0x30, true, &payload)
            .expect("a 17-byte sculpt payload is inside the extra-parameters bound");
        assert_eq!(extra_sculpt(&value.extra_params), Some(4));
        assert_eq!(
            get_prim_type_params(&value, "sculpt map")[2],
            ListValue::Int(4)
        );

        // A name the inventory does not resolve to is the caller's problem: the
        // frame arm resolves it to the uuid's own text and passes that in.
        let nil = Uuid::nil().to_string();
        let got = get_prim_type_params(&value, &nil);
        assert_eq!(got[1], ListValue::Text(nil.into_bytes()));
    }

    // ── The seven Q502 rules' conversions, guards and clamps ─────────────────
    //
    // The rules the setters reach, read against the numbers the pin states. The
    // frame arms that call them are the recording set's, which the coordinator
    // owns; these are the units under them.

    fn num(value: i32) -> ListValue {
        ListValue::Int(value)
    }

    fn flt(value: f32) -> ListValue {
        ListValue::Float(value)
    }

    fn vec3(x: f32, y: f32, z: f32) -> ListValue {
        ListValue::Vector([x, y, z])
    }

    fn txt(text: &str) -> ListValue {
        ListValue::Text(text.as_bytes().to_vec())
    }

    #[test]
    fn prim_float_takes_the_float_the_int_and_nothing_else() {
        assert_eq!(prim_float(&flt(2.5)), Some(2.5));
        assert_eq!(prim_float(&num(3)), Some(3.0));
        // The pin's `PrimFloat` (7324-7333) has no text arm, so a script that
        // hands the projector a string gets a skipped rule rather than the parse
        // [`prim_double`] carries.
        assert_eq!(prim_float(&txt("2.5")), None);
        assert_eq!(prim_float(&vec3(1.0, 2.0, 3.0)), None);
        assert_eq!(prim_float(&ListValue::Null), None);
    }

    #[test]
    fn prim_double_carries_the_text_parse_and_the_null_zero() {
        assert_eq!(prim_double(&flt(2.5)), Some(2.5));
        assert_eq!(prim_double(&num(3)), Some(3.0));
        assert_eq!(prim_double(&txt("1.5")), Some(1.5));
        // `Convert.ToDouble((object)null)` answers zero, which is not a refusal.
        assert_eq!(prim_double(&ListValue::Null), Some(0.0));
        // A text the parse refuses, and the shapes `Convert.ToDouble` throws
        // `InvalidCastException` for: both are the pin's `catch`, a skipped rule.
        assert_eq!(prim_double(&txt("abc")), None);
        assert_eq!(prim_double(&vec3(1.0, 2.0, 3.0)), None);
    }

    #[test]
    fn prim_int_and_prim_vector_take_only_their_own_shape() {
        // `data[idx] is not int`: a float does not satisfy the pattern, however
        // exactly it holds a whole number, and neither does a text `Convert`
        // would have parsed.
        assert_eq!(prim_int(&num(-2)), Some(-2));
        assert_eq!(prim_int(&flt(1.0)), None);
        assert_eq!(prim_int(&txt("3")), None);
        // `(Vector3)data[idx++]` throws for every other element.
        assert_eq!(prim_vector(&vec3(1.0, -2.0, 3.5)), Some([1.0, -2.0, 3.5]));
        assert_eq!(prim_vector(&num(1)), None);
        assert_eq!(
            prim_vector(&ListValue::Rotation([0.0, 0.0, 0.0, 1.0])),
            None
        );
    }

    #[test]
    fn prim_text_takes_the_text_and_the_key_and_refuses_the_tostring_shapes() {
        let key = Uuid::from_u128(0x0102_0304_0506_0708_090a_0b0c_0d0e_0f10);
        let dashed = key.to_string();
        // A key reaches this arm and not only as text: the inventory lists
        // answer `ListValue::Key`, the encoder carries that shape back across,
        // and a script can put the list it holds into a setter. These bytes are
        // the sixteen of a UUID, which renders dashed.
        assert_eq!(
            prim_text(&ListValue::Key(key.as_bytes().to_vec())),
            Some(dashed)
        );
        // Stricter than `element_to_string`, which the rules that reach
        // `.ToString()` carry every shape but the null and the list.
        assert_eq!(
            crate::prim_params::element_to_string(&num(3)).as_deref(),
            Some("3")
        );
        assert_eq!(prim_text(&num(3)), None);
        assert_eq!(prim_text(&flt(1.5)), None);
        assert_eq!(prim_text(&vec3(1.0, 2.0, 3.0)), None);
        assert_eq!(prim_text(&ListValue::Null), None);
        assert_eq!(prim_text(&ListValue::List(vec![num(1)])), None);
    }

    #[test]
    fn the_slice_rule_leaves_a_sculpt_alone() {
        // `PrimSetSlice` (7665-7669) returns before `UpdateSlice` for a part
        // whose type is `SCULPT`, which carries its curve in the entry.
        assert_eq!(set_prim_slice(&sculpted(), [0.25, 0.75, 0.0]), None);
    }

    #[test]
    fn the_slice_rule_answers_none_when_the_pair_moves_nothing() {
        // `UpdateSlice`'s `updatePossiblyNeeded`: the default box already
        // carries `<0, 0>`, which is what a `[0, 1]` slice computes, so the pin
        // writes no group change, no physics and schedules nothing.
        let value = shape();
        assert_eq!(set_prim_slice(&value, [0.0, 1.0, 0.0]), None);
    }

    #[test]
    fn the_slice_rule_writes_the_path_pair_on_a_scratch_copy() {
        let value = shape();
        let fields = set_prim_slice(&value, [0.25, 0.75, 0.0])
            .expect("a pair that moves the band is a change");
        // The box is path-carrying, so the pair lands on `path_begin` and
        // `path_end`: `50000 * 0.25` for the begin and `50000 * (1 - 0.75)` for
        // the end, which are the same count.
        assert_eq!(fields.path_begin, 12500);
        assert_eq!(fields.path_end, 12500);
        // The other sixteen fields come back as the part holds them, and the
        // curve the part already carries is not the one the type cases write.
        assert_eq!(fields.path_curve, value.path_curve);
        assert_eq!(fields.profile_curve, value.profile_curve);
        // The helper works on a clone: the caller stores the fields and the
        // part's own shape is only replaced when the edit is applied.
        assert_eq!(value.path_begin, 0);
        assert_eq!(value.path_end, 0);
        // The third element is carried by the list and unused by the pair.
        assert_eq!(set_prim_slice(&value, [0.25, 0.75, 1.0]), Some(fields));
    }

    /// A seven-element flexible rule: on, softness, gravity, drag, wind,
    /// tension, force — the order `PRIM_FLEXIBLE`'s case reads them in.
    fn flexi_values() -> Vec<ListValue> {
        vec![
            num(1),
            num(2),
            flt(0.5),
            flt(0.1),
            flt(0.2),
            flt(1.0),
            vec3(0.0, 0.0, 0.5),
        ]
    }

    #[test]
    fn the_flexi_rule_needs_its_seven_elements() {
        let held = ShapeFloats::default();
        let mut values = flexi_values();
        assert!(flexi_rule(&values, &held, PATH_STRAIGHT, false).is_some());
        // `SetRuleLength` declares seven after the code, so a six-element list
        // ends the walk where the pin's own bound does.
        values.pop();
        assert_eq!(flexi_rule(&values, &held, PATH_STRAIGHT, false), None);
    }

    #[test]
    fn the_flexi_rule_keeps_the_values_the_blob_cannot() {
        // A softness above three does not survive a round trip through the blob:
        // `ExtraParamsToBytes` packs only its two lowest bits into the tension
        // and drag bytes (997-998). The stored field is the pin's field, so a
        // softness the blob would lose is read back whole.
        let held = ShapeFloats {
            softness: 7,
            tension: 0.3,
            drag: 0.4,
            light: [1.0, 0.5, 0.25],
            intensity: 0.75,
            radius: 3.0,
            cutoff: 0.5,
            falloff: 0.25,
            ..ShapeFloats::default()
        };

        let mut values = flexi_values();
        values[1] = num(9);
        let (on, next, curve) = flexi_rule(&values, &held, PATH_STRAIGHT, false)
            .expect("a seven-element rule is applied");
        assert!(on);
        // Assigned raw: the pin clamps nothing here, and `FlexiSoftness` is an
        // `int` passed through with no clamp (670-674).
        assert_eq!(next.softness, 9);
        assert_eq!(next.gravity, 0.5);
        assert_eq!(next.drag, 0.1);
        assert_eq!(next.wind, 0.2);
        assert_eq!(next.tension, 1.0);
        assert_eq!(next.force, [0.0, 0.0, 0.5]);
        // The ten move only with the kind that carries them: `ReadInUpdateExtraParam`
        // writes the switched kind's properties alone (1084-1158), so a flexi
        // write leaves every light value as the part held it.
        assert_eq!(next.light, [1.0, 0.5, 0.25]);
        assert_eq!(next.intensity, 0.75);
        assert_eq!(next.radius, 3.0);
        assert_eq!(next.cutoff, 0.5);
        assert_eq!(next.falloff, 0.25);
        assert_eq!(curve, Some(PATH_FLEXIBLE));
    }

    #[test]
    fn the_flexi_rule_moves_the_path_curve_only_for_a_straight_unsculpted_prim() {
        let held = ShapeFloats::default();
        let values = flexi_values();

        // A straight unsculpted prim takes the curve the pin assigns: Flexible
        // when the script turns the flexi on, Straight when it turns it off.
        let (on, _, curve) =
            flexi_rule(&values, &held, PATH_STRAIGHT, false).expect("a seven-element rule");
        assert!(on);
        assert_eq!(curve, Some(PATH_FLEXIBLE));

        let mut off = flexi_values();
        off[0] = num(0);
        let (on, _, curve) =
            flexi_rule(&off, &held, PATH_STRAIGHT, false).expect("a seven-element rule");
        assert!(!on);
        assert_eq!(curve, Some(PATH_STRAIGHT));

        // A prim whose curve is already Flexible still takes the branch.
        let (_, _, curve) =
            flexi_rule(&values, &held, PATH_FLEXIBLE, false).expect("a seven-element rule");
        assert_eq!(curve, Some(PATH_FLEXIBLE));

        // A sculpted prim carries its curve in the entry, and a curved prim keeps
        // its own: the branch does not reach, and the rule is still applied.
        let (on, _, curve) =
            flexi_rule(&values, &held, PATH_STRAIGHT, true).expect("a sculpt is written too");
        assert!(on);
        assert_eq!(curve, None);
        let (_, _, curve) =
            flexi_rule(&values, &held, PATH_CURVE1, false).expect("a curved prim too");
        assert_eq!(curve, None);
    }

    #[test]
    fn the_flexi_rule_refuses_a_conversion_its_catch_skips() {
        let held = ShapeFloats::default();
        // The force must be a vector: `(Vector3)data[idx++]` throws for every
        // other element.
        let mut values = flexi_values();
        values[6] = num(1);
        assert_eq!(flexi_rule(&values, &held, PATH_STRAIGHT, false), None);
        // The softness reads through `Convert.ToInt32`, which refuses a vector
        // with an `InvalidCastException` of its own.
        let mut values = flexi_values();
        values[1] = vec3(1.0, 2.0, 3.0);
        assert_eq!(flexi_rule(&values, &held, PATH_STRAIGHT, false), None);
        // The four floats read through `Convert.ToDouble`, which parses a text
        // the narrower `PrimFloat` would refuse.
        let mut values = flexi_values();
        values[5] = txt("1.0");
        assert_eq!(
            flexi_rule(&values, &held, PATH_STRAIGHT, false).map(|(_, next, _)| next.tension),
            Some(1.0)
        );
        let mut values = flexi_values();
        values[5] = vec3(1.0, 2.0, 3.0);
        assert_eq!(flexi_rule(&values, &held, PATH_STRAIGHT, false), None);
    }

    /// A five-element point-light rule: on, colour, intensity, radius, falloff.
    fn light_values() -> Vec<ListValue> {
        vec![num(1), vec3(1.0, 1.0, 1.0), flt(1.0), flt(1.0), flt(1.0)]
    }

    #[test]
    fn the_light_rule_needs_its_five_elements() {
        let held = ShapeFloats::default();
        let mut values = light_values();
        assert!(light_rule(&values, &held).is_some());
        values.pop();
        assert_eq!(light_rule(&values, &held), None);
        // The boolean reads through `Convert.ToInt32`, which refuses a vector.
        let mut values = light_values();
        values[0] = vec3(1.0, 0.0, 0.0);
        assert_eq!(light_rule(&values, &held), None);
        // The colour must be a vector.
        let mut values = light_values();
        values[1] = flt(1.0);
        assert_eq!(light_rule(&values, &held), None);
    }

    #[test]
    fn the_light_rule_clamps_the_seven_assignments_and_leaves_the_cutoff() {
        // No rule this row ports assigns the cutoff, so the stored one stands and
        // the next entry re-encode carries it, as the pin's field does.
        let held = ShapeFloats {
            cutoff: 0.5,
            ..ShapeFloats::default()
        };

        let values = vec![num(1), vec3(2.0, -1.0, 0.5), flt(5.0), flt(0.0), flt(9.0)];
        let (on, next) = light_rule(&values, &held).expect("a five-element rule is applied");
        assert!(on);
        // The colour per axis to 0..1, the intensity to 0..1, the radius to
        // 0.1..20 and the falloff to 0.01..2 (8150-8155).
        assert_eq!(next.light, [1.0, 0.0, 0.5]);
        assert_eq!(next.intensity, 1.0);
        assert_eq!(next.radius, 0.1);
        assert_eq!(next.falloff, 2.0);
        assert_eq!(next.cutoff, 0.5);

        // The other side of every range, and the assignments a light being off
        // does not skip.
        let values = vec![
            num(0),
            vec3(0.0, 0.0, 0.0),
            flt(-3.0),
            flt(50.0),
            flt(0.001),
        ];
        let (on, next) = light_rule(&values, &held).expect("a five-element rule is applied");
        assert!(!on);
        assert_eq!(next.light, [0.0, 0.0, 0.0]);
        assert_eq!(next.intensity, 0.0);
        assert_eq!(next.radius, 20.0);
        assert_eq!(next.falloff, 0.01);
    }

    #[test]
    fn the_projector_rule_clamps_the_three_holds() {
        let texture = Uuid::from_u128(0x0102_0304_0506_0708_090a_0b0c_0d0e_0f10);
        let (on, held, fov, focus, ambiance) =
            projector_values(texture, 9.0, -50.0, 4.0, false).expect("a texture is an entry");
        assert!(on);
        assert_eq!(held, texture);
        // The field of view to 0..3, the focus to -20..20 and the ambiance to
        // 0..1 (7712-7714).
        assert_eq!((fov, focus, ambiance), (3.0, -20.0, 1.0));

        let (_, _, fov, focus, ambiance) =
            projector_values(texture, -1.0, -50.0, -1.0, false).expect("a texture is an entry");
        assert_eq!((fov, focus, ambiance), (0.0, -20.0, 0.0));
    }

    #[test]
    fn the_projector_rule_answers_none_for_a_nil_texture_with_no_entry() {
        // A nil texture turns the entry off, and the pin's 7719 `return` writes
        // nothing and schedules nothing when there is no entry to turn off. The
        // three zeros it would have dropped are not observable: no getter reads
        // them once the entry is gone.
        assert_eq!(projector_values(Uuid::nil(), 1.0, 1.0, 1.0, false), None);
        assert_eq!(
            projector_values(Uuid::nil(), 1.0, 1.0, 1.0, true),
            Some((false, Uuid::nil(), 0.0, 0.0, 0.0))
        );
    }

    #[test]
    fn the_probe_rule_clamps_the_two_floats_and_wraps_the_flags() {
        // The flags read as `int` and store as `(byte)`, which wraps: 300 is 44.
        let values = vec![num(1), flt(500.0), flt(5000.0), num(300)];
        assert_eq!(probe_rule(&values, None), Some((true, 100.0, 1024.0, 44)));
        // The floor of both ranges: the ambiance to 0..100 and the clip to
        // 0..1024 (7765-7766).
        let values = vec![num(1), flt(-5.0), flt(-5.0), num(0)];
        assert_eq!(probe_rule(&values, None), Some((true, 0.0, 0.0, 0)));
    }

    #[test]
    fn the_probe_rule_answers_none_when_nothing_changed() {
        // The pin's `if (!changed) return` at 7780: a probe already holding
        // exactly these three values writes nothing and schedules nothing.
        let values = vec![num(1), flt(50.0), flt(10.0), num(2)];
        assert_eq!(probe_rule(&values, None), Some((true, 50.0, 10.0, 2)));
        assert_eq!(probe_rule(&values, Some((50.0, 10.0, 2))), None);
        // Any one of the three moving is a change, and the comparison is against
        // the clamped new value, not the raw one the script handed over.
        assert_eq!(
            probe_rule(&values, Some((50.0, 10.0, 3))),
            Some((true, 50.0, 10.0, 2))
        );
        assert_eq!(
            probe_rule(&values, Some((51.0, 10.0, 2))),
            Some((true, 50.0, 10.0, 2))
        );
    }

    #[test]
    fn the_probe_rule_turns_off_only_when_a_probe_was_held() {
        let values = vec![num(0), flt(1.0), flt(1.0), num(1)];
        // Turning an absent probe off writes nothing, as the pin's
        // `probe == null` branch does.
        assert_eq!(probe_rule(&values, None), None);
        // Turning a held probe off answers the entry's removal and the zeros the
        // pin stores with it.
        assert_eq!(
            probe_rule(&values, Some((50.0, 10.0, 2))),
            Some((false, 0.0, 0.0, 0))
        );
    }

    #[test]
    fn the_probe_rule_refuses_the_elements_its_patterns_do_not_take() {
        // `data[idx] is not int` for the boolean and the flags: a float does not
        // satisfy the pattern however exactly it holds a whole number.
        assert_eq!(
            probe_rule(&[num(1), flt(1.0), flt(1.0), flt(2.0)], None),
            None
        );
        // `PrimFloat` for the two floats, which refuses the text `Convert.ToDouble`
        // would have parsed.
        assert_eq!(
            probe_rule(&[num(1), txt("1.0"), flt(1.0), num(2)], None),
            None
        );
        // A short list, and the empty one.
        assert_eq!(probe_rule(&[num(1)], None), None);
        assert_eq!(probe_rule(&[], None), None);
    }

    /// The seven elements the box, cylinder and prism cases read after the type
    /// code: holeshape, cut, hollow, twist, taper, topshear — seven list
    /// elements beside the code, so `remain2` is six.
    fn straight_case() -> Vec<ListValue> {
        vec![
            num(0),
            num(0),
            vec3(0.5, 0.5, 0.0),
            flt(0.0),
            vec3(0.0, 0.0, 0.0),
            vec3(0.0, 0.0, 0.0),
            vec3(0.0, 0.0, 0.0),
        ]
    }

    /// The six elements the sphere case reads after the code.
    fn sphere_case() -> Vec<ListValue> {
        vec![
            num(3),
            num(0),
            vec3(0.5, 0.5, 0.0),
            flt(0.0),
            vec3(0.0, 0.0, 0.0),
            vec3(0.0, 0.0, 0.0),
        ]
    }

    /// The twelve elements the torus, tube and ring cases read after the code.
    fn torus_case() -> Vec<ListValue> {
        vec![
            num(4),
            num(0),
            vec3(0.5, 0.5, 0.0),
            flt(0.0),
            vec3(0.0, 0.0, 0.0),
            vec3(0.5, 0.25, 0.0),
            vec3(0.0, 0.0, 0.0),
            vec3(0.2, 0.8, 0.0),
            vec3(0.5, -0.5, 0.0),
            flt(2.5),
            flt(0.5),
            flt(0.25),
        ]
    }

    /// The write a rule answers, or a panic naming what it answered instead.
    fn type_write(shape: &ObjectShape, values: &[ListValue]) -> TypeWrite {
        match type_rule(shape, values) {
            Ok(Some(write)) => write,
            other => panic!("the rule answers its write, got {other:?}"),
        }
    }

    /// `Ok(None)` — the pin's own `break` — and nothing else. A rule that
    /// throws is not a break, so this fails on one.
    fn type_breaks(shape: &ObjectShape, values: &[ListValue]) {
        let end = type_rule(shape, values);
        assert!(matches!(end, Ok(None)), "the rule breaks, got {end:?}");
    }

    /// `Err(text)` and nothing else, read as the text alone. [`TypeWrite`] carries
    /// a [`ShapeFields`] and derives no equality, and a throw's whole answer is
    /// the exception's own text — which is the text the pin's kill carries and the
    /// text the two throw sections record.
    fn type_throws(shape: &ObjectShape, values: &[ListValue]) -> String {
        match type_rule(shape, values) {
            Err(text) => text,
            other => panic!("the rule throws, got {other:?}"),
        }
    }

    /// The eighteen fields the six shape cases write, or a panic naming what
    /// the rule answered instead.
    fn type_shape_fields(shape: &ObjectShape, values: &[ListValue]) -> ShapeFields {
        match type_write(shape, values) {
            TypeWrite::Shape(fields) => fields,
            other => panic!("the rule answers its shape, got {other:?}"),
        }
    }

    #[test]
    fn the_type_rule_needs_its_remainder_and_refuses_an_unknown_code() {
        let value = shape();
        // `remain2` is the count of the elements after the type code, so each
        // case names its own: a box's six, a sphere's five, a torus's eleven.
        let mut values = straight_case();
        assert!(matches!(type_rule(&value, &values), Ok(Some(_))));
        values.pop();
        type_breaks(&value, &values);

        let mut values = sphere_case();
        assert!(matches!(type_rule(&value, &values), Ok(Some(_))));
        values.pop();
        type_breaks(&value, &values);

        let mut values = torus_case();
        assert!(matches!(type_rule(&value, &values), Ok(Some(_))));
        values.pop();
        type_breaks(&value, &values);

        // A code the switch does not name: the `break` at 8486.
        let mut values = straight_case();
        values[0] = num(8);
        type_breaks(&value, &values);

        // And a type code `Convert.ToInt32` throws for is *not* that `break`.
        // The case has no `try`/`catch`, so the exception leaves the syscall and
        // stops the script, and the answer carries the exception's own text
        // (Q502's review round, FIX 2). The set's `type-throw-int` section is
        // the pin's record of the same run.
        let mut values = straight_case();
        values[0] = vec3(0.0, 0.0, 0.0);
        assert_eq!(
            type_throws(&value, &values),
            unable_to_cast("OpenMetaverse.Vector3", "System.IConvertible")
        );
    }

    #[test]
    fn the_type_rule_reports_the_throw_it_does_not_catch() {
        let value = shape();
        // The set's two throw runs, element for element. `type-throw-int` puts
        // the string at the type code, where 8398's `Convert.ToInt32` reads it;
        // `type-throw-vector` puts it at the cut, where 8409's `(Vector3)` cast
        // reads it. Both lists are long enough for their case's `remain2`
        // guard, so neither throw is the short remainder's `break`.
        let mut values = straight_case();
        values[0] = txt("abc");
        assert_eq!(type_throws(&value, &values), not_in_a_correct_format("abc"));

        let mut values = straight_case();
        values[2] = txt("abc");
        assert_eq!(
            type_throws(&value, &values),
            unable_to_cast("System.String", "OpenMetaverse.Vector3")
        );

        // A short remainder is still the pin's `break` and not a throw.
        let mut values = straight_case();
        values.pop();
        type_breaks(&value, &values);
    }

    #[test]
    fn the_type_conversions_carry_and_throw_what_the_pin_measured() {
        // `Convert.ToInt32`: the integer, the null, and the floats that round
        // in range — half to even, measured (0.5 → 0, 1.5 → 2, 2.5 → 2, 3.5 → 4).
        assert_eq!(type_int(&num(7)), Ok(7));
        assert_eq!(type_int(&ListValue::Null), Ok(0));
        assert_eq!(type_int(&flt(0.5)), Ok(0));
        assert_eq!(type_int(&flt(1.5)), Ok(2));
        assert_eq!(type_int(&flt(2.5)), Ok(2));
        assert_eq!(type_int(&flt(3.5)), Ok(4));
        // The integer literal, with its whitespace and its sign.
        assert_eq!(type_int(&txt("12")), Ok(12));
        assert_eq!(type_int(&txt(" 12 ")), Ok(12));
        assert_eq!(type_int(&txt("+12")), Ok(12));
        assert_eq!(type_int(&txt("00012")), Ok(12));
        // The strings the pin's `Convert.ToInt32` refuses, each carrying the
        // string as it was given and whitespace and all.
        assert_eq!(type_int(&txt("abc")), Err(not_in_a_correct_format("abc")));
        assert_eq!(
            type_int(&txt(" abc ")),
            Err(not_in_a_correct_format(" abc "))
        );
        assert_eq!(type_int(&txt("")), Err(not_in_a_correct_format("")));
        // `"12.7"` is the divergence from `get_code`, which parses with
        // `double.Parse` and answers 13: the pin's `Convert.ToInt32` refuses a
        // fraction, and this case catches nothing.
        assert_eq!(type_int(&txt("12.7")), Err(not_in_a_correct_format("12.7")));
        assert_eq!(type_int(&txt("1e3")), Err(not_in_a_correct_format("1e3")));
        assert_eq!(type_int(&txt("0x10")), Err(not_in_a_correct_format("0x10")));
        assert_eq!(
            type_int(&txt("1,000")),
            Err(not_in_a_correct_format("1,000"))
        );
        // The boundary the pin's `Convert.ToInt32` takes and a trim does not:
        // the six whites, then one NUL run, then the end. `"\u{a0}0"` is what
        // `llUnescapeURL("%C2%A00")` hands 8408, and the throw there is what
        // kills the script; `"0\0"` is the row that reverses it and belongs to
        // `type_double` below.
        assert_eq!(type_int(&txt("12\0")), Ok(12));
        assert_eq!(type_int(&txt("12 \0")), Ok(12));
        assert_eq!(type_int(&txt("12\n\0")), Ok(12));
        assert_eq!(
            type_int(&txt("\u{a0}0")),
            Err(not_in_a_correct_format("\u{a0}0"))
        );
        assert_eq!(
            type_int(&txt("0\u{a0}")),
            Err(not_in_a_correct_format("0\u{a0}"))
        );
        assert_eq!(
            type_int(&txt("12\0 ")),
            Err(not_in_a_correct_format("12\0 "))
        );
        assert_eq!(
            type_int(&txt("12\0\t")),
            Err(not_in_a_correct_format("12\0\t"))
        );
        // The two overflows: a float outside the range or not finite, and a
        // string of digits outside it.
        assert_eq!(
            type_int(&ListValue::Float(f32::INFINITY)),
            Err(OVERFLOW_INT32.to_owned())
        );
        assert_eq!(
            type_int(&ListValue::Float(f32::NAN)),
            Err(OVERFLOW_INT32.to_owned())
        );
        assert_eq!(type_int(&txt("2147483648")), Err(OVERFLOW_INT32.to_owned()));
        assert_eq!(
            type_int(&txt("-2147483649")),
            Err(OVERFLOW_INT32.to_owned())
        );
        assert_eq!(
            type_int(&txt("99999999999999999999")),
            Err(OVERFLOW_INT32.to_owned())
        );
        // The four shapes that are not `IConvertible`.
        assert_eq!(
            type_int(&vec3(1.0, 2.0, 3.0)),
            Err(unable_to_cast(
                "OpenMetaverse.Vector3",
                "System.IConvertible"
            ))
        );
        assert_eq!(
            type_int(&ListValue::Rotation([0.0, 0.0, 0.0, 1.0])),
            Err(unable_to_cast(
                "OpenMetaverse.Quaternion",
                "System.IConvertible"
            ))
        );
        assert_eq!(
            type_int(&ListValue::Key(
                b"00000000-0000-0000-0000-000000000000".to_vec()
            )),
            Err(unable_to_cast("OpenMetaverse.UUID", "System.IConvertible"))
        );
        assert_eq!(
            type_int(&ListValue::List(vec![])),
            Err(unable_to_cast(
                "InWorldz.Phlox.Types.LSLList",
                "System.IConvertible"
            ))
        );

        // `(Vector3)`: a vector carries, the null has no object to cast, and
        // every other boxed element answers the cast's own text.
        assert_eq!(type_vector(&vec3(1.0, 2.0, 3.0)), Ok([1.0, 2.0, 3.0]));
        assert_eq!(type_vector(&ListValue::Null), Err(NOT_AN_OBJECT.to_owned()));
        for (value, name) in [
            (num(0), "System.Int32"),
            (flt(0.0), "System.Single"),
            (txt("abc"), "System.String"),
            (
                ListValue::Key(b"00000000-0000-0000-0000-000000000000".to_vec()),
                "OpenMetaverse.UUID",
            ),
            (
                ListValue::Rotation([0.0, 0.0, 0.0, 1.0]),
                "OpenMetaverse.Quaternion",
            ),
            (ListValue::List(vec![]), "InWorldz.Phlox.Types.LSLList"),
        ] {
            assert_eq!(
                type_vector(&value),
                Err(unable_to_cast(name, "OpenMetaverse.Vector3")),
                "the {name} element is not the cast's"
            );
        }

        // `(float)Convert.ToDouble`: the number, the null, the parse and its
        // refusal, and the four that are not `IConvertible`. A double outside
        // the range and NaN carry, because only the `Int32` conversion
        // overflows and this one answers the float.
        assert_eq!(type_double(&num(3)), Ok(3.0));
        assert_eq!(type_double(&flt(0.5)), Ok(0.5));
        assert_eq!(type_double(&ListValue::Null), Ok(0.0));
        assert_eq!(type_double(&txt("12.7")), Ok(12.7));
        assert_eq!(type_double(&txt("1e3")), Ok(1000.0));
        assert_eq!(
            type_double(&txt("abc")),
            Err(not_in_a_correct_format("abc"))
        );
        assert_eq!(
            type_double(&txt("0x10")),
            Err(not_in_a_correct_format("0x10"))
        );
        // The same boundary over the hollow's `(float)Convert.ToDouble`, and the
        // reversal of the row above: `"0\0"` is what `llUnescapeURL("0%00")`
        // hands 8410 and it carries, where a trim threw, and `"\u{a0}0"` throws
        // here too where a trim carried zero.
        assert_eq!(type_double(&txt("0\0")), Ok(0.0));
        assert_eq!(type_double(&txt("12.7\0")), Ok(12.7));
        assert_eq!(type_double(&txt("1,000\0")), Ok(1000.0));
        assert_eq!(
            type_double(&txt("\u{a0}0")),
            Err(not_in_a_correct_format("\u{a0}0"))
        );
        assert_eq!(
            type_double(&txt("12\0 ")),
            Err(not_in_a_correct_format("12\0 "))
        );
        // The word arm answers the white and refuses the NUL, which is the one
        // row where `Convert.ToDouble` and `Convert.ToInt32` part on a NUL: the
        // integer refuses `"NaN"` outright, the double carries it.
        match type_double(&txt("NaN")) {
            Ok(value) => assert!(value.is_nan(), "the word carries {}", value),
            Err(text) => panic!("the word throws: {text}"),
        }
        assert_eq!(
            type_double(&txt("NaN\0")),
            Err(not_in_a_correct_format("NaN\0"))
        );
        assert_eq!(
            type_double(&ListValue::Float(f32::INFINITY)),
            Ok(f32::INFINITY)
        );
        // A NaN answers itself and not a throw: `Convert.ToDouble` carries the
        // float straight through, and only the `Int32` conversion above refuses
        // one.
        match type_double(&ListValue::Float(f32::NAN)) {
            Ok(value) => assert!(value.is_nan(), "a NaN float answers {}", value),
            Err(text) => panic!("a NaN float throws: {text}"),
        }
        assert_eq!(
            type_double(&vec3(1.0, 2.0, 3.0)),
            Err(unable_to_cast(
                "OpenMetaverse.Vector3",
                "System.IConvertible"
            ))
        );
        assert_eq!(
            type_double(&ListValue::Rotation([0.0, 0.0, 0.0, 1.0])),
            Err(unable_to_cast(
                "OpenMetaverse.Quaternion",
                "System.IConvertible"
            ))
        );
        assert_eq!(
            type_double(&ListValue::Key(
                b"00000000-0000-0000-0000-000000000000".to_vec()
            )),
            Err(unable_to_cast("OpenMetaverse.UUID", "System.IConvertible"))
        );
        assert_eq!(
            type_double(&ListValue::List(vec![])),
            Err(unable_to_cast(
                "InWorldz.Phlox.Types.LSLList",
                "System.IConvertible"
            ))
        );
    }

    #[test]
    fn the_straight_cases_write_the_straight_curve_and_their_own_fudge() {
        // The fudge each of the three adds to the curve byte (8415, 8428 and
        // 8440): box 1, cylinder 0, prism 3. The holeshape is solid and the
        // profile Circle, so the byte starts at zero and the fudge is the whole
        // of the answer.
        for (code, fudge) in [(0i32, 1u8), (1, 0), (2, 3)] {
            let mut values = straight_case();
            values[0] = num(code);
            let fields = type_shape_fields(&shape(), &values);
            assert_eq!(fields.profile_curve, fudge);
            // The case sets the part's curve to Straight before it calls in, and
            // `SetPrimitiveBlockShapeParams` copies it onto the block.
            assert_eq!(fields.path_curve, PATH_STRAIGHT);
        }
    }

    #[test]
    fn the_round_cases_write_the_curve_one_path() {
        let values = sphere_case();
        let fields = type_shape_fields(&shape(), &values);
        // The sphere's fudge is the literal 5 the case passes (8451).
        assert_eq!(fields.profile_curve, 5);
        assert_eq!(fields.path_curve, PATH_CURVE1);

        for (code, fudge) in [(4i32, 0u8), (5, 1), (6, 3)] {
            let mut values = torus_case();
            values[0] = num(code);
            let fields = type_shape_fields(&shape(), &values);
            assert_eq!(fields.profile_curve, fudge);
            assert_eq!(fields.path_curve, PATH_CURVE1);
        }
    }

    #[test]
    fn the_type_rule_works_on_a_scratch_copy_of_the_part() {
        // A curved prim stays curved in the part: the case rewrites the scratch
        // copy's curve and the caller stores the fields, which carry the new one.
        let mut value = shape();
        value.path_curve = PATH_CURVE2;
        let values = straight_case();
        let fields = type_shape_fields(&value, &values);
        assert_eq!(value.path_curve, PATH_CURVE2);
        assert_eq!(fields.path_curve, PATH_STRAIGHT);
    }

    #[test]
    fn the_sculpt_case_carries_the_map_and_the_type_bits() {
        // A curved prim, so the assertion below witnesses that case 7 writes
        // nothing to the part's own shape rather than restating its default.
        let mut value = shape();
        value.path_curve = PATH_CURVE2;
        let mut values = vec![num(7), txt("sculpt map"), num(1)];
        let TypeWrite::Sculpt { map, type_bits } = type_write(&value, &values) else {
            panic!("case 7 answers its sculpt");
        };
        assert_eq!(map, "sculpt map");
        assert_eq!(type_bits, 1);
        // The fields do not exist until the caller has resolved the map against
        // the prim's inventory, because 8942's `return` on a nil id leaves the
        // shape alone: the part keeps the curve it came in with.
        assert_eq!(value.path_curve, PATH_CURVE2);

        // A short remainder is a skipped rule.
        values.pop();
        type_breaks(&value, &values);

        // The map reads through `.ToString()`, not the `is not string` pattern
        // `PRIM_PROJECTOR` uses, so an integer carries its own text and a vector
        // carries its brackets.
        let values = vec![num(7), num(5), num(1)];
        assert!(matches!(
            type_rule(&value, &values),
            Ok(Some(TypeWrite::Sculpt { map, .. })) if map == "5"
        ));
        let values = vec![num(7), vec3(1.0, 2.0, 3.0), num(1)];
        assert!(matches!(
            type_rule(&value, &values),
            Ok(Some(TypeWrite::Sculpt { map, .. })) if map == "<1, 2, 3>"
        ));
        // The null is the shape `.ToString()` does not reach, and
        // `element_to_string` refuses it. On the pin a null element throws
        // `NullReferenceException` there instead, and an LSL list holds no nulls
        // to throw on (docs/found/Q502.md records the divergence).
        let values = vec![num(7), ListValue::Null, num(1)];
        type_breaks(&value, &values);

        // The type bits read through `Convert.ToInt32`, which carries an integer
        // literal — and refuses a fraction, a key or a vector, as
        // `the_type_conversions_carry_and_throw_what_the_pin_measured` records.
        let values = vec![num(7), txt("map"), txt("4")];
        assert!(matches!(
            type_rule(&value, &values),
            Ok(Some(TypeWrite::Sculpt { type_bits: 4, .. }))
        ));
        let values = vec![num(7), txt("map"), txt("1.5")];
        assert_eq!(type_throws(&value, &values), not_in_a_correct_format("1.5"));
    }
}
