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

use ferroan_scripting::ListValue;
use uuid::Uuid;

use crate::objects::ObjectShape;
use crate::prim_appearance::{
    PATH_CURVE1, PATH_CURVE2, PATH_FLEXIBLE, PATH_STRAIGHT, PROFILE_CIRCLE, PROFILE_EQUILATERAL,
    PROFILE_HALF, PROFILE_SQUARE, ShapeFields, apply_shape,
};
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
/// is the pin's 8942 `return`, which leaves the shape untouched.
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
        // cut.Y - cut.X = 0 - -0.02 = 0.02, which is not below 0.02, so the
        // start stays negative: 50000 * -0.02 = -1000 -> 64536.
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
}
