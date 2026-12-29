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
//   * Redistributions in binary form must reproduce the above copyright notice,
//     this list of conditions and the following disclaimer in the documentation
//     and/or other materials provided with the distribution.
//
//   * Neither the name of halcyon nor the names of its contributors may be used
//     to endorse or promote products derived from this software without specific
//     prior written permission.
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
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs (SetPrimRule 7871 with the Q503
//     face cases at 7875 PRIM_COLOR, 7888 PRIM_TEXTURE, 7915 PRIM_GLOW, 7937
//     PRIM_FULLBRIGHT, 7951 PRIM_BUMP_SHINY, 8226 PRIM_TEXGEN and 8242
//     IW_PRIM_ALPHA; GetPrimParams 9034-9406 with the same rules' read cases at
//     9053-9110, 9112-9135 and 9137-9144; the per-face material writes and the
//     comment block above them 8964-9011; FacesRead 9023-9032; GetFaceMaterial
//     7408-7439; ConditionalTextureNameOrUUID 9552-9562)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs
//     (SetFaceColorAlpha 3970-4025)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: the rules run over one parsed TextureEntry and the part's own
//   side count the frame reads from the stored scene, and the walk that calls
//   them is crate::prim_params' — no second walk, and no edit to that file at
//   all; the writes go through the entry's own setters so a face the wire left
//   out is created and an attribute bit is set only where the value differs from
//   the inherited one, as TextureEntryFace's setters do; Bumpiness.Brightness,
//   Shininess, Bumpiness, MappingType and AssetType are values the pin reads from
//   libopenmetaverse and Phlox rather than from its own tree, and the one number
//   the row cannot observe is recorded at its constant below; the pin's
//   ShoutError on DEBUG_CHANNEL, its TriggerScriptChangedEvent(Changed.TEXTURE)
//   and its ScheduleFullUpdate have no counterpart in the bridge — the frame's
//   appearance offer is, and it offers on change only, as
//   D-Q499-colour-write-offers-on-change records — and PRIM_NORMAL,
//   PRIM_SPECULAR and PRIM_ALPHA_MODE have no write here at all, because
//   PrimEditFaceMaterials 7363-7400 returns at its first line without a region
//   IMaterialsModule and Ferroan carries no materials store; docs/found/Q503.md
//   records each.
// SPDX-License-Identifier: MIT

//! Q503's face rules of the two prim-params walks: the half that reads and
//! writes one part's texture entry and asks nothing of the frame.
//!
//! Row P4.G12.7c (Q503) adds its rules to the walk Q501 built in
//! [`crate::prim_params`] and does not write a second one. The rule codes, the
//! setter value counts and the getter value counts are already there and that
//! file is not edited at all; what is here is the rules' own bodies over one
//! parsed [`TextureEntry`] and the part's own side count. It sits beside
//! `prim_params.rs` because row P4.G12.7b (Q502) adds the shape rules to the same
//! two walks at the same time: the shared file keeps its dispatch arms, and the
//! two rows' bodies stay in files of their own so the two merge without a fight.
//!
//! What is **not** here, and why:
//!
//! * The render material and the four `PRIM_GLTF_*` rules read and write
//!   `GltfMaterialOverride` through the frame's own override readers and the
//!   store's render-material write, and live in [`crate::frame`]'s
//!   `scene_prim_params_faces`.
//! * PRIM_NORMAL, PRIM_SPECULAR and PRIM_ALPHA_MODE **write** through
//!   `PrimEditFaceMaterials` (`LSLSystemAPI.cs` 7363-7400), which returns at its
//!   first line when the region has no `IMaterialsModule`. Ferroan has no
//!   materials store, and the pin's own recording region loads only `ChatModule`,
//!   so the write half of those three rules changes nothing at the pin and has no
//!   arm here; what is missing is the pin's per-face `MaterialID` store, its
//!   `GetMaterialCopy`/`AddNewMaterial`/`RemoveMaterial` refcounts and its
//!   material asset persistence, and
//!   [docs/found/Q503.md](../../../docs/found/Q503.md) records them. Their
//!   **read** half is portable and is below: `GetFaceMaterial` 7408-7439 with no
//!   module answers a fresh `FaceMaterial` (`SOPMaterial.cs` 102-135), whose
//!   defaults are SL's, and `ConditionalTextureNameOrUUID` of a zero key is the
//!   nil key with no inventory read and no permission read.
//!
//! Every face a read here answers is the effective one, as Q499's and Q500's are:
//! `TextureEntry::GetFace` never answers null for an ordinary entry, so a face the
//! wire leaves out reads the default face, as
//! [`crate::prim_appearance::effective_face`] gives.

use std::ops::RangeInclusive;

use ferroan_scripting::ListValue;
use ferroan_types::{Color4, MAX_FACES, TextureEntry, TextureFaceSet, TextureFaceView};
use uuid::Uuid;

use crate::objects::ObjectPart;
use crate::prim_appearance::{effective_face, write_default_set, write_face_set};
use crate::prim_params::{alpha_to_f64, get_code};

// ── The values the pin reads from libopenmetaverse and Phlox ────────────────

/// `SceneObjectPart.ALL_SIDES` (`SceneObjectPart.cs` 99) and `SlConst`'s of the
/// same name: the value -1, which names every face of a prim.
/// [`crate::prim_appearance`] and [`crate::frame`] each carry their own copy, and
/// these are the face rules' own.
const ALL_SIDES: i32 = -1;

/// `MappingType.Default` and `MappingType.Planar` as the texture entry's media
/// byte stores them: the two bits under `TEX_MAP_MASK` 0x06, so Planar is 2, and
/// the getter shifts the pair back (9130, "MappingType Default 0, Planar 2"). The
/// enum is in libopenmetaverse and not in the pin's tree; the two values are that
/// comment's and the mask's.
const MAPPING_DEFAULT: u8 = 0;
const MAPPING_PLANAR: u8 = 2;

/// `PRIM_TEXGEN_PLANAR`, the one mode `PRIM_TEXGEN` treats as planar (8236:
/// "mode == PRIM_TEXGEN_PLANAR ? MappingType.Planar : MappingType.Default"), so
/// any other mode maps the face default.
const TEXGEN_PLANAR: i32 = 1;

/// `Bumpiness.Brightness`, the value the pin's `SetFaceBumpShiny` writes between
/// its two real ones (9001). The constant is in libopenmetaverse and not in the
/// pin's tree, and its number is **not observable** through this row: the third
/// write overwrites the five bits the first one touched, and for every
/// placeholder below `0x20` the two writes either side of it leave the same
/// stored material byte and the same attribute bit, so a fullbright face keeps its
/// bit whatever the placeholder is. Any value in `1..=0x1f` does what the pin's
/// comment at 8966-8973 asks of it — giving the face a byte of its own so the
/// write that follows is compared with what the face holds — and one is used here.
const BUMP_PLACEHOLDER: u8 = 1;

/// The five bits a bump keeps, `BUMP_MASK` 0x1f, so a bump write cannot reach the
/// fullbright or the shiny bits (7963, `(Bumpiness)(bump & 0x1F)`). The entry's
/// own setters mask with `0xe0` and `0x3f` between them; this is the rule's own
/// bound on what a script may ask for.
const BUMP_MASK: i32 = 0x1f;

/// The four shiny levels, `PRIM_SHINY_NONE` to `PRIM_SHINY_HIGH`: `shiny << 6`
/// puts 0..3 in the top two bits of the material byte and anything else is none
/// (7962). The enum is in libopenmetaverse; that line gives the shift.
const SHINY_MAX: i32 = 3;

/// `FaceMaterial.SpecularLightExponent`'s default (`SOPMaterial.cs` 102-135),
/// which is what PRIM_SPECULAR's read answers with no materials module.
const SPECULAR_LIGHT_EXPONENT: i32 = 51;

/// `FaceMaterial.EnvironmentIntensity`'s default.
const ENVIRONMENT_INTENSITY: i32 = 0;

/// `FaceMaterial.DiffuseAlphaMode`'s default, `PRIM_ALPHA_MODE_BLEND`, which is
/// what PRIM_ALPHA_MODE's read answers with no materials module.
const ALPHA_MODE_BLEND: i32 = 1;

// ── The face selection the write helpers and the reads share ────────────────

/// Which face a [`write_faces`] call names: the entry's default texture, or one of
/// the prim's own faces. The two are written through different setters
/// (`TextureEntry::apply_default` and `apply_face`) and read through different
/// ones (`default_view` and `effective_face`), which is why the selection is a
/// value and not an index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FaceSlot {
    /// `TextureEntry.DefaultTexture`, which the pin's `WriteFaces` writes first
    /// for `ALL_SIDES` and which is never null on an entry it parsed.
    Default,
    /// `TextureEntry.FaceTextures[index]`, created on a single-face write.
    Face(usize),
}

/// The face a read answers at one index, and the face a write compares against:
/// the face itself when the wire created it, else the default face's.
fn slot_view(entry: &TextureEntry, slot: FaceSlot) -> Option<TextureFaceView> {
    match slot {
        FaceSlot::Default => entry.default_view(),
        FaceSlot::Face(index) => effective_face(entry, index),
    }
}

/// One slot's field set written back through the entry's own setters.
fn write_slot(entry: &mut TextureEntry, slot: FaceSlot, set: &TextureFaceSet) {
    match slot {
        FaceSlot::Default => write_default_set(entry, set),
        FaceSlot::Face(index) => write_face_set(entry, index, set),
    }
}

/// `WriteFaces` (`LSLSystemAPI.cs` 8977-8989): run `write` over the faces a rule
/// names, and answer whether it ran at all — `false` is the rule's `break`, which
/// leaves the entry untouched and sends no update (7946, 7964 and 8237).
///
/// `ALL_SIDES` writes the default texture first and then only the faces the entry
/// already holds; it creates none. That is unlike [`set_face_alpha`] and unlike
/// [`set_colour_alpha`]'s single-face branch, both of which do create one, and the
/// pin is the same way: `WriteFaces` tests `te.FaceTextures[i] != null` where
/// `SetAlpha` calls `CreateFace(i)`. Its `i < te.FaceTextures.Length` guard (8982)
/// never binds, because
/// [`number_of_sides`](crate::prim_appearance::number_of_sides) answers at most
/// nine and the entry holds [`MAX_FACES`]. A face number outside `[0, sides)`
/// answers `false`.
///
/// `write` runs once per face and builds the edit that face takes from the value it
/// already shows, so the pin's per-face early return stays the pin's: a face that
/// already shows the requested value takes no edit at all and another face may
/// still take one.
fn write_faces(
    entry: &mut TextureEntry,
    sides: i32,
    face: i32,
    mut write: impl FnMut(&mut TextureEntry, FaceSlot),
) -> bool {
    if face == ALL_SIDES {
        write(entry, FaceSlot::Default);
        for index in 0..sides.max(0) as usize {
            if entry.has_face(index) {
                write(entry, FaceSlot::Face(index));
            }
        }
        return true;
    }
    if face < 0 || face >= sides {
        return false;
    }
    write(entry, FaceSlot::Face(face as usize));
    true
}

/// The faces a per-face read answers: every face of the prim for `ALL_SIDES`, the
/// one face asked for, and none for a face the prim does not have. `None` is the
/// pin's `yield break` (9028) and its `te == null` break (9125); the part being
/// null is the pin's null part (9036), which the frame answers before the walk and
/// which `StoredScene::part_texture` answers the same way. An `ALL_SIDES` over a
/// prim with no sides is the empty range `0..=-1` the pin's
/// `for (f = 0; f <= -1; f++)` runs zero times.
pub(crate) fn read_face_range(sides: i32, face: i32) -> Option<RangeInclusive<i32>> {
    let first = if face == ALL_SIDES { 0 } else { face };
    let last = if face == ALL_SIDES { sides - 1 } else { face };
    if first < 0 || last >= sides {
        None
    } else {
        Some(first..=last)
    }
}

/// The face one read answers. A parsed entry always carries a default face, so the
/// `None` is a degenerate shape and [`blank_face`] is what the pin's `f == null`
/// branches (9059, 9072, 9087, 9096 and 9106-9107) answer for one.
fn read_face(entry: &TextureEntry, index: usize) -> TextureFaceView {
    effective_face(entry, index).unwrap_or_else(blank_face)
}

/// The face an entry with no default face and no face of its own answers: white,
/// opaque, untiled, unrotated, unlit, unshiny and unmapped. This is the same face
/// `TextureEntry::new(Uuid::nil())`'s default gives, which is why one literal
/// serves both the pin's null branch and ferroan's degenerate entry — and it is
/// what the pin's null branches push, value for value, for colour, texture, glow,
/// fullbright, bump, shiny and texgen alike.
fn blank_face() -> TextureFaceView {
    TextureFaceView {
        texture_id: Uuid::nil(),
        material_id: Uuid::nil(),
        rgba: Color4::from_floats(1.0, 1.0, 1.0, 1.0),
        repeat_u: 1.0,
        repeat_v: 1.0,
        offset_u: 0.0,
        offset_v: 0.0,
        rotation: 0.0,
        glow: 0.0,
        bump: 0,
        shiny: 0,
        fullbright: false,
        media_flags: false,
        mapping: 0,
    }
}

// ── The element conversions these rules run ─────────────────────────────────

/// `Convert.ToInt32(data[idx++])` in a `try`/`catch` — PRIM_COLOR's face (7879),
/// PRIM_TEXTURE's (7892), PRIM_GLOW's (7919), PRIM_FULLBRIGHT's two (7941-7942)
/// and PRIM_BUMP_SHINY's three (7955-7957). [`get_code`] is that conversion, ties
/// to even, and `None` is the `catch`, which these five rules answer by skipping
/// their own argument and moving on.
///
/// These rules take their face and their numbers **leniently**, unlike the ones
/// the frame's own arms read, which the pin types with `is not int` (8168, 8183,
/// 8205, 8231, 8245, 8509, 9120 and 9395) and which therefore take
/// [`read_exact_int`] instead. A float, a parsed number in text and a key are all
/// a face here and none of them is one there.
pub(crate) fn read_lenient_int(values: &[ListValue], at: usize) -> Option<i32> {
    values.get(at).and_then(get_code)
}

/// `data[idx] is not int` — the exact pattern PRIM_TEXGEN, IW_PRIM_ALPHA,
/// PRIM_NORMAL, PRIM_SPECULAR, PRIM_ALPHA_MODE, PRIM_RENDER_MATERIAL and the four
/// `PRIM_GLTF_*` rules use for their face and their mode. A float, a text and a
/// key all fail it, and the rule then skips itself: PRIM_TEXGEN and IW_PRIM_ALPHA
/// `break` (8231, 8245 and 9120, 9141), PRIM_RENDER_MATERIAL returns (8509 into
/// 19899) and `PrimSetGltf` returns (19912). The frame's arms read their face once
/// and reuse it, so the index is the reader's own.
pub(crate) fn read_exact_int(values: &[ListValue], at: usize) -> Option<i32> {
    match values.get(at) {
        Some(ListValue::Int(value)) => Some(*value),
        _ => None,
    }
}

/// `(Vector3)data[idx]` — PRIM_COLOR's colour (7880) and PRIM_TEXTURE's repeats
/// and offsets (7894-7895). A rotation, a float and an integer all throw
/// `InvalidCastException`, which the rule's `catch` turns into a skipped argument.
pub(crate) fn read_vector(values: &[ListValue], at: usize) -> Option<[f32; 3]> {
    match values.get(at) {
        Some(ListValue::Vector(value)) => Some(*value),
        _ => None,
    }
}

/// `(float)Convert.ToDouble(data[idx])` — PRIM_COLOR's alpha (7881), PRIM_GLOW's
/// glow (7920) and PRIM_OMEGA's spin rate and gain (8064-8065), the last two
/// inside one `try` whose `catch` skips the rule. [`alpha_to_f64`] is the pin's
/// `Convert.ToDouble` over the same element, measured against the pin's own
/// assemblies, and the narrowing cast back to a float is exact on what it
/// carries; a vector, a rotation or a list throws and the rule is skipped.
pub(crate) fn read_converted_float(values: &[ListValue], at: usize) -> Option<f32> {
    alpha_to_f64(values.get(at)?).map(|value| value as f32)
}

/// The clamp `Math.Max(0f, Math.Min(1f, value))` (7882, 7921) and
/// `Vector3.Clamp(colour, 0, 1)` (`SceneObjectPart.cs` 3972). `f32::clamp` bounds
/// every finite component and answers NaN for a NaN input exactly as .NET's two
/// calls do, which is what [`crate::prim_appearance`]'s own colour clamp measures.
fn clamp_unit(value: f32) -> f32 {
    value.clamp(0.0, 1.0)
}

// ── The setter rules (SetPrimRule 7871) ─────────────────────────────────────

/// PRIM_COLOR (7875-7886): `SetFaceColorAlpha(face, colour, alpha)` with a
/// non-null alpha, which is [`crate::prim_appearance::set_face_colour`] with the
/// alpha written as well — the two are one C# method and two Ferroan functions
/// because the null-alpha call keeps each face's alpha and this one does not. The
/// colour is clamped component-wise and so is the alpha, as 7882 and
/// `SceneObjectPart.cs` 3972 each do.
///
/// A face inside `[0, sides)` is created and written. `ALL_SIDES` writes every
/// face the wire created and the default texture's, in the pin's own order — the
/// face first, then the default, once per face (`SceneObjectPart.cs` 3998-4021) —
/// and creates **no** face, so a prim whose wire entry left faces out keeps them
/// out and they go on inheriting the default. The default's write stays inside the
/// loop as the pin has it: with no sides the loop never runs and the pin leaves
/// the default alone too. Any other face writes nothing and leaves the entry as it
/// was, and the rule still sends its full update, which Ferroan's offer-on-change
/// does not (D-Q499-colour-write-offers-on-change).
pub(crate) fn set_colour_alpha(
    entry: &mut TextureEntry,
    sides: i32,
    face: i32,
    colour: [f32; 3],
    alpha: f32,
) {
    let rgba = Color4::from_floats(
        clamp_unit(colour[0]),
        clamp_unit(colour[1]),
        clamp_unit(colour[2]),
        clamp_unit(alpha),
    );
    let set = TextureFaceSet {
        rgba: Some(rgba),
        ..TextureFaceSet::default()
    };
    if face >= 0 && face < sides {
        write_face_set(entry, face as usize, &set);
    } else if face == ALL_SIDES {
        for index in 0..sides.max(0) as usize {
            if entry.has_face(index) {
                write_face_set(entry, index, &set);
            }
            write_default_set(entry, &set);
        }
    }
}

/// PRIM_TEXTURE (7888-7913): `ApplyTex` over the faces the rule names, with the
/// texture id applied only when the name resolved to one (7904 — "Neither found:
/// the texture stays as it is and the rest still applies"). The frame resolves the
/// name through the script's own prim (`gltf::resolve_texture`, `TextureKeyOrName`
/// 7155-7167) and passes `None` for a name that resolved to nothing or to the zero
/// key, which is the pin's `texUUID != UUID.Zero` test; the entry then takes the
/// repeats, the offsets and the rotation alone. The rule takes no side count,
/// because neither of the pin's two loops bounds by it.
///
/// The two loops are the pin's own and are not alike, and the difference is worth
/// keeping: `ALL_SIDES` runs **eight** faces (7909) where `SetTexture` runs
/// `sides` (`LSLSystemAPI.cs` 7236), so a six-sided prim takes faces six and seven
/// too, and it creates every face it names. A single face goes through
/// `CreateFace` inside a `catch` (7910), so a negative face and a face at or past
/// the entry's [`MAX_FACES`] both change nothing; `TextureEntry::apply_face`
/// refuses the same two indices and reports the refusal through `texture.faces`
/// before it answers the `Err`, which the pin's catch does not, so the bound is
/// here and not in the write.
pub(crate) fn set_texture_rule(
    entry: &mut TextureEntry,
    face: i32,
    texture_id: Option<Uuid>,
    repeats: [f32; 3],
    offsets: [f32; 3],
    rotation: f32,
) {
    let set = TextureFaceSet {
        // A nil id is the pin's `UUID.Zero`, and the entry's absent field is the
        // pin's skipped `f.TextureID`.
        texture_id: texture_id.filter(|id| !id.is_nil()),
        repeat_u: Some(repeats[0]),
        repeat_v: Some(repeats[1]),
        offset_u: Some(offsets[0]),
        offset_v: Some(offsets[1]),
        rotation: Some(rotation),
        ..TextureFaceSet::default()
    };
    if face == ALL_SIDES {
        for index in 0..8 {
            write_face_set(entry, index, &set);
        }
    } else if face >= 0 && (face as usize) < MAX_FACES {
        write_face_set(entry, face as usize, &set);
    }
}

/// PRIM_GLOW (7915-7935): the glow clamped into [0, 1] and written to the faces
/// the rule names. `ALL_SIDES` creates and writes every face below the side count
/// **and** the default texture's (7928-7929); a face inside `[0, sides)` is created
/// and written; any other face answers the rule's `break` with no write and no
/// update (7931-7932), which is the one face rule here that stops rather than
/// skipping. The glow goes through the entry's own byte quantisation, as every
/// glow read and write does.
pub(crate) fn set_glow_rule(entry: &mut TextureEntry, sides: i32, face: i32, glow: f32) -> bool {
    let set = TextureFaceSet {
        glow: Some(clamp_unit(glow)),
        ..TextureFaceSet::default()
    };
    if face == ALL_SIDES {
        for index in 0..sides.max(0) as usize {
            write_face_set(entry, index, &set);
        }
        write_default_set(entry, &set);
        return true;
    }
    if face < 0 || face >= sides {
        return false;
    }
    write_face_set(entry, face as usize, &set);
    true
}

/// PRIM_FULLBRIGHT (7937-7949), over [`write_faces`]. The two writes are the pin's
/// `SetFaceFullbright` (8991-8996) and the placeholder is load-bearing: the entry's
/// own setter compares the new byte with the byte the face keeps, so writing
/// fullbright **off** to a face that inherits it on would compare equal and leave
/// the face inheriting — the pin's comment at 8966-8973 is exactly that, and the
/// `true` write between is what gives the face a byte of its own.
pub(crate) fn set_fullbright_rule(
    entry: &mut TextureEntry,
    sides: i32,
    face: i32,
    bright: bool,
) -> bool {
    write_faces(entry, sides, face, |entry, slot| {
        if slot_view(entry, slot).is_some_and(|view| view.fullbright) == bright {
            return;
        }
        if !bright {
            write_slot(entry, slot, &set_fullbright(true));
        }
        write_slot(entry, slot, &set_fullbright(bright));
    })
}

fn set_fullbright(bright: bool) -> TextureFaceSet {
    TextureFaceSet {
        fullbright: Some(bright),
        ..TextureFaceSet::default()
    }
}

/// PRIM_BUMP_SHINY (7951-7967), over [`write_faces`]. The shiny level a script may
/// ask for is 0..3, which `shiny << 6` puts in the top two bits of the material
/// byte and anything else is none (7962); the bump keeps to its five bits (7963).
/// The three writes are the pin's `SetFaceBumpShiny` (8998-9004) and carry the same
/// load-bearing placeholder as [`set_fullbright_rule`], with the two byte masks
/// the entry's own setters use between them so neither write reaches the other's
/// bits.
pub(crate) fn set_bump_shiny_rule(
    entry: &mut TextureEntry,
    sides: i32,
    face: i32,
    shiny: i32,
    bump: i32,
) -> bool {
    let shiny = if (0..=SHINY_MAX).contains(&shiny) {
        (shiny << 6) as u8
    } else {
        0
    };
    let bump = (bump & BUMP_MASK) as u8;
    write_faces(entry, sides, face, |entry, slot| {
        let shows =
            slot_view(entry, slot).is_some_and(|view| view.shiny == shiny && view.bump == bump);
        if shows {
            return;
        }
        write_slot(entry, slot, &set_bump(BUMP_PLACEHOLDER));
        write_slot(entry, slot, &set_shiny(shiny));
        write_slot(entry, slot, &set_bump(bump));
    })
}

fn set_bump(bump: u8) -> TextureFaceSet {
    TextureFaceSet {
        bump: Some(bump),
        ..TextureFaceSet::default()
    }
}

fn set_shiny(shiny: u8) -> TextureFaceSet {
    TextureFaceSet {
        shiny: Some(shiny),
        ..TextureFaceSet::default()
    }
}

/// PRIM_TEXGEN (8226-8240), over [`write_faces`]: any mode but `PRIM_TEXGEN_PLANAR`
/// maps the face default, and the two writes are the pin's `SetFaceTexGen`
/// (9006-9011) with the same load-bearing placeholder — the media byte's two
/// mapping bits are the value a cleared texgen would compare equal to on a face
/// that inherits Planar from its default. The media flag bit below them is not
/// touched: the entry's setter edits the byte it inherited and sets the attribute
/// bit only where the result differs.
pub(crate) fn set_texgen_rule(entry: &mut TextureEntry, sides: i32, face: i32, mode: i32) -> bool {
    let mapping = if mode == TEXGEN_PLANAR {
        MAPPING_PLANAR
    } else {
        MAPPING_DEFAULT
    };
    write_faces(entry, sides, face, |entry, slot| {
        if slot_view(entry, slot).is_some_and(|view| view.mapping == mapping) {
            return;
        }
        write_slot(entry, slot, &set_mapping(MAPPING_PLANAR));
        write_slot(entry, slot, &set_mapping(mapping));
    })
}

fn set_mapping(mapping: u8) -> TextureFaceSet {
    TextureFaceSet {
        mapping: Some(mapping),
        ..TextureFaceSet::default()
    }
}

// ── The getter rules (GetPrimParams 9034-9406) ──────────────────────────────

/// PRIM_COLOR's read (9053-9064): `<R, G, B>` and `A` per face, the effective
/// face's RGBA. A face the entry does not have answers `Vector3.One` and `1f`
/// (9059), which is [`blank_face`]'s RGBA and so needs no branch of its own.
pub(crate) fn push_colour(entry: &TextureEntry, sides: i32, face: i32, out: &mut Vec<ListValue>) {
    let Some(range) = read_face_range(sides, face) else {
        return;
    };
    for index in range {
        let view = read_face(entry, index as usize);
        out.push(ListValue::Vector([view.rgba.r, view.rgba.g, view.rgba.b]));
        out.push(ListValue::Float(view.rgba.a));
    }
}

/// PRIM_TEXTURE's read (9066-9080): four values per face — the texture as its
/// inventory name, its key or `NULL_KEY`; the repeats with a zero Z; the offsets
/// with a zero Z; and the rotation in radians.
///
/// The name-or-key rule here is the one at 9074, which passes **no** `namesFrom`
/// and so reads the name from `m_host`'s task inventory while the key still comes
/// from the read part's own owner mask (`ConditionalTextureNameOrUUID` 9557-9561,
/// with `namesFrom ?? m_host`). That is the one read in the walk whose two prims
/// are apart: a script reading another prim's face answers its own prim's
/// inventory name for an asset that sits there, and `NULL_KEY` for one that does
/// not when the target is not full-perm. Q500's `llGetTexture` and Q505's
/// render-material reads name the script's own part and pass the same prim twice.
pub(crate) fn push_texture(
    host: &ObjectPart,
    target: &ObjectPart,
    entry: &TextureEntry,
    sides: i32,
    face: i32,
    out: &mut Vec<ListValue>,
) {
    let Some(range) = read_face_range(sides, face) else {
        return;
    };
    for index in range {
        let view = read_face(entry, index as usize);
        out.push(ListValue::Text(
            crate::gltf::conditional_texture_name_or_uuid_from(host, target, view.texture_id)
                .into_bytes(),
        ));
        out.push(ListValue::Vector([view.repeat_u, view.repeat_v, 0.0]));
        out.push(ListValue::Vector([view.offset_u, view.offset_v, 0.0]));
        out.push(ListValue::Float(view.rotation));
    }
}

/// PRIM_GLOW's read (9082-9089): one float per face, the effective glow.
pub(crate) fn push_glow(entry: &TextureEntry, sides: i32, face: i32, out: &mut Vec<ListValue>) {
    let Some(range) = read_face_range(sides, face) else {
        return;
    };
    for index in range {
        out.push(ListValue::Float(read_face(entry, index as usize).glow));
    }
}

/// PRIM_FULLBRIGHT's read (9091-9098): one integer per face, 1 or 0.
pub(crate) fn push_fullbright(
    entry: &TextureEntry,
    sides: i32,
    face: i32,
    out: &mut Vec<ListValue>,
) {
    let Some(range) = read_face_range(sides, face) else {
        return;
    };
    for index in range {
        out.push(ListValue::Int(i32::from(
            read_face(entry, index as usize).fullbright,
        )));
    }
}

/// PRIM_BUMP_SHINY's read (9100-9110): two integers per face — the shiny level
/// back in `PRIM_SHINY_*` 0..3, and the bump's own five bits.
pub(crate) fn push_bump_shiny(
    entry: &TextureEntry,
    sides: i32,
    face: i32,
    out: &mut Vec<ListValue>,
) {
    let Some(range) = read_face_range(sides, face) else {
        return;
    };
    for index in range {
        let view = read_face(entry, index as usize);
        out.push(ListValue::Int(i32::from(view.shiny >> 6)));
        out.push(ListValue::Int(i32::from(view.bump)));
    }
}

/// PRIM_TEXGEN's read (9112-9135), the texgen arm of the four rules that share the
/// selection: one integer per face, the face's mapping shifted back to
/// `PRIM_TEXGEN_DEFAULT` 0 and `PRIM_TEXGEN_PLANAR` 1 (9130).
pub(crate) fn push_texgen(entry: &TextureEntry, sides: i32, face: i32, out: &mut Vec<ListValue>) {
    let Some(range) = read_face_range(sides, face) else {
        return;
    };
    for index in range {
        out.push(ListValue::Int(
            i32::from(read_face(entry, index as usize).mapping) >> 1,
        ));
    }
}

/// `GetFaceMaterial`'s read (7408-7439) for the three material rules, which share
/// PRIM_TEXGEN's selection at 9112-9135: **one face's values per face the
/// selection names**, so `ALL_SIDES` on a six-sided prim answers six faces'
/// worth — four entries for PRIM_NORMAL, seven for PRIM_SPECULAR and two for
/// PRIM_ALPHA_MODE each, 24, 42 and 12 in all. With no region `IMaterialsModule`
/// the pin answers `UUID.Zero` for the face's material id (7410) and then
/// `mat ??= new FaceMaterial()` (7411-7412), so every face reads SL's defaults
/// and the face's own stored material is not consulted at all — which is why
/// this takes no entry and no part, and why the six faces' answers are alike.
///
/// What each of the three answers per face. `get_value_count` (22530-22538)
/// gives `1` for each of them, and that one is the count of the rule's *input*
/// — the face element the walk consumes — not of its answers:
/// * PRIM_NORMAL — the map (`NULL_KEY`: a zero key answers the nil key with no
///   inventory read and no permission read), `<1, 1, 0>`, `<0, 0, 0>` and `0.0`.
/// * PRIM_SPECULAR — the same four, then `<1, 1, 1>`, `51` and `0`: the light
///   colour is `255 * (1/255)` per component, which is exactly `1.0` in binary
///   floating point, and the exponent and the environment intensity are the
///   `FaceMaterial` defaults (`SOPMaterial.cs` 102-135).
/// * PRIM_ALPHA_MODE — `1` and `0`, `PRIM_ALPHA_MODE_BLEND` and its zero cutoff.
pub(crate) fn push_face_material(sides: i32, face: i32, code: i32, out: &mut Vec<ListValue>) {
    let Some(range) = read_face_range(sides, face) else {
        return;
    };
    for _ in range {
        match code {
            crate::prim_params::PRIM_NORMAL => push_face_material_map(out),
            crate::prim_params::PRIM_SPECULAR => {
                push_face_material_map(out);
                // The light colour is `FaceMaterial.SpecularLightColor{R,G,B}` —
                // 255 each — times the pin's own `1f / 255f` (7426), which is
                // exactly `1.0` in binary floating point, and then the exponent
                // and the environment intensity, both `byte` fields cast to `int`.
                out.push(ListValue::Vector([1.0, 1.0, 1.0]));
                out.push(ListValue::Int(SPECULAR_LIGHT_EXPONENT));
                out.push(ListValue::Int(ENVIRONMENT_INTENSITY));
            }
            crate::prim_params::PRIM_ALPHA_MODE => {
                out.push(ListValue::Int(ALPHA_MODE_BLEND));
                out.push(ListValue::Int(0));
            }
            _ => {}
        }
    }
}

/// The four values PRIM_NORMAL and PRIM_SPECULAR both open with (7417-7421,
/// 7425-7429): the map, the repeats, the offsets and the rotation, each the
/// `FaceMaterial` default — a zero map id, which `ConditionalTextureNameOrUUID`
/// answers as `NULL_KEY` with no inventory read and no permission read, repeats of
/// one, offsets of zero and a rotation of zero.
fn push_face_material_map(out: &mut Vec<ListValue>) {
    out.push(ListValue::Text(Uuid::nil().to_string().into_bytes()));
    out.push(ListValue::Vector([1.0, 1.0, 0.0]));
    out.push(ListValue::Vector([0.0, 0.0, 0.0]));
    out.push(ListValue::Float(0.0));
}

// The three guards the recording cannot see, each witnessed against the rule
// function rather than against a prim. The recording is the row's evidence and it
// meets the row's contract — every rule on `ALL_SIDES` and on one face — but a
// guard is observable in it only where some case reads back the face the guard
// would have written, and three of these have no such case. Each one is a fact
// about the fixture rather than about the code, and each is recorded in the
// round's report so the next round does not inherit the gap silently.
#[cfg(test)]
mod tests {
    use super::*;

    /// The bump keeps to its five bits (7963) so that it cannot write the
    /// fullbright or shiny bits, which is what the pin's own comment above it
    /// (7960-7961) says the mask is for. The recording cannot witness it: the
    /// read path masks the material byte again (`TextureFaceView.bump` is
    /// `material & BUMP_MASK`), so an unmasked 63 reads back the same 31, and the
    /// one bit an unmasked 63 can reach past the five is the fullbright bit —
    /// which `fullbright_nonzero` has already set on every face before
    /// `bumpshiny_bump_mask` runs, so the write has nothing left to show. Traced
    /// on a fresh entry, masked gives material 95 and `95 & 0x20` is zero while
    /// unmasked gives 127 and `127 & 0x20` is not. The fullbright flag is the
    /// witness; the bump value is not.
    #[test]
    fn a_bump_past_the_five_bits_writes_no_fullbright() {
        let mut entry = TextureEntry::new(Uuid::nil());
        assert!(
            set_bump_shiny_rule(&mut entry, 6, ALL_SIDES, 1, 63),
            "the rule ran on a six-sided prim"
        );
        let view = entry.default_view();
        assert_eq!(
            view.map(|view| view.shiny),
            Some(1u8 << 6),
            "shiny 1 is stored shifted into the byte's top two bits"
        );
        assert_eq!(
            view.map(|view| view.bump),
            Some(31),
            "bump 63 keeps to the pin's five bits"
        );
        assert_eq!(
            view.map(|view| view.fullbright),
            Some(false),
            "the mask exists so the bump cannot set the fullbright bit (7960-7961)"
        );
    }

    /// `data[idx] is not int` — the pattern the exact rules use for their face
    /// and their mode (8168, 8183, 8205, 8231, 8245, 8509, 9120, 9395). No
    /// recording case feeds one of those rules an element that is not an integer:
    /// the stops section's `stop_color_face_not_int` puts a vector where a face
    /// goes, but PRIM_COLOR's face is read by the shared walk and not here, and
    /// the other stops cases that reach these readers pass a face the count
    /// refuses rather than one the type refuses. The reader is therefore witnessed
    /// against its own contract, and against the lenient reader beside it.
    #[test]
    fn a_face_that_is_not_an_integer_is_no_face() {
        assert_eq!(read_exact_int(&[ListValue::Int(4)], 0), Some(4));
        assert_eq!(read_exact_int(&[ListValue::Float(4.0)], 0), None);
        assert_eq!(read_exact_int(&[ListValue::Text(b"4".to_vec())], 0), None);
        assert_eq!(read_exact_int(&[ListValue::Key(b"4".to_vec())], 0), None);
        assert_eq!(read_exact_int(&[ListValue::Null], 0), None);
        assert_eq!(read_exact_int(&[ListValue::Vector([0.0; 3])], 0), None);
        assert_eq!(read_exact_int(&[], 0), None, "a missing element is no face");
        // The contrast the two readers exist for (7919 against 8231): `Convert.
        // ToInt32` carries a float and parses a number in text, so the lenient
        // rules take both and the exact ones take neither.
        assert_eq!(read_lenient_int(&[ListValue::Float(4.0)], 0), Some(4));
        assert_eq!(
            read_lenient_int(&[ListValue::Text(b"4".to_vec())], 0),
            Some(4)
        );
    }

    /// `SetFaceColorAlpha` tests `face >= 0 && face < nsides` (3982) before it
    /// calls `CreateFace`, so a face past the prim's count writes nothing and
    /// creates nothing. No recording case can see that guard: the colour cases
    /// name only `ALL_SIDES`, 0 and 4 on a six-sided prim, and the stops
    /// section's `stop_face_past_every_rule` writes the colour on face 6 but reads
    /// it back through `PfPair`, which reads faces 0 and 4 — neither of which a
    /// face-6 write can touch, created or not.
    #[test]
    fn a_colour_write_past_the_face_count_creates_no_face() {
        let mut entry = TextureEntry::new(Uuid::nil());
        set_colour_alpha(&mut entry, 6, 6, [1.0, 0.0, 0.0], 1.0);
        assert!(
            !entry.has_face(6),
            "face 6 is past a six-sided prim's count, so no face is created"
        );
        set_colour_alpha(&mut entry, 6, 5, [1.0, 0.0, 0.0], 1.0);
        assert!(
            entry.has_face(5),
            "face 5 is inside the count and is created, so the guard is a bound and not a refusal"
        );
    }
}
