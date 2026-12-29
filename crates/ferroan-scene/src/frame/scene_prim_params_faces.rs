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
//     material and override cases at 8162 PRIM_ALPHA_MODE, 8178 PRIM_NORMAL,
//     8198 PRIM_SPECULAR, 8242 IW_PRIM_ALPHA and PrimSetRenderMaterial 19897;
//     GetPrimParams 9034-9406 with the material selection at 9112-9135,
//     IW_PRIM_ALPHA at 9137-9144 and the five override cases at 9388-9398;
//     PrimSetGltf 19910-19968, PrimGetGltf 19974-19984, PrimGetGltfFace
//     19986-20027, GltfOut 20029, GltfSlot 20031-20037, GltfUnset 20050,
//     GltfTexture 20052-20067, GltfVector 20069-20076, GltfFloat 20086-20093,
//     PrimFloat 7324-7333, PrimEditFaceMaterials 7363-7400 and GetFaceMaterial
//     7408-7439)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs
//     (SetFaceColorAlpha 3970-4025, reached from LSLSystemAPI.cs 7884)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: the rules run over the stored scene's own resolution — the
//   part's stored texture entry and side count through
//   crate::prim_appearance::parsed_entry, the override through crate::gltf — and
//   the host the three name-resolving rules read is the script's own part, as the
//   pin's m_host is; the pin's ShoutError on DEBUG_CHANNEL, its
//   TriggerScriptChangedEvent(Changed.TEXTURE) and its SendFullUpdateToAllClients
//   have no counterpart in the bridge — the frame's appearance offer is, and it
//   offers on change only, as D-Q499-colour-write-offers-on-change records — and
//   PRIM_NORMAL, PRIM_SPECULAR and PRIM_ALPHA_MODE have no write body because
//   PrimEditFaceMaterials 7363-7400 returns at its first line without a region
//   IMaterialsModule and Ferroan carries no materials store; docs/found/Q503.md
//   records each. The texture-entry half of the row is crate::prim_params_faces,
//   which holds no frame access at all.
// SPDX-License-Identifier: MIT

//! Q503's face and material rules of the two prim-params walks: the half that
//! reaches the frame — the stored scene, the override store and the viewer offer.
//!
//! Row P4.G12.7c (Q503) widens the two switches Q501 built in `crate::frame` and
//! adds its bodies here and in [`crate::prim_params_faces`], so the shared file
//! keeps its dispatch arms and the two rows that land at the same time — P4.G12.7b
//! (Q502) adds the shape rules to the same two switches — merge without a fight.
//! A new method of this group is `pub(super)`, the visibility a private method of
//! `crate::frame` has once Q795c's split has moved it out, and the measurement
//! behind the split is in [docs/found/Q795.md](../../../../docs/found/Q795.md).
//!
//! What reaches the frame here and nowhere else:
//!
//! * The three name-resolving rules read the **script's own prim**, not the prim
//!   the rule lands on: `TextureKeyOrName` (7155-7167) walks `m_host.TaskInventory`
//!   for PRIM_TEXTURE's write, `RenderMaterialKeyOrName` (19866-19878) for
//!   PRIM_RENDER_MATERIAL's, and `GltfTexture` (20052-20067) for the four
//!   `PRIM_GLTF_*` rules'. A link write therefore names the asset the host's
//!   inventory holds and every selected part takes it.
//! * PRIM_TEXTURE's **read** is the one read in the row whose two prims are apart
//!   (9074 passes no `namesFrom`, so 9557-9561 reads the name from `m_host` and the
//!   key from the read part's own owner mask). Every read of the render material
//!   and of the four overrides names the read part alone, because
//!   `ConditionalMaterialNameOrUUID` passes `namesFrom: part` (9571-9573).
//! * The texture-entry writes go through [`Scene::write_face_entry`], which is
//!   `UpdateTextureEntry` (`SceneObjectPart.cs` 5390-5413) and the frame's own
//!   offer path: a rule that wrote nothing stores nothing and offers nothing, and
//!   the bytes stored are what the read answers, so a value reads back quantised
//!   through the entry's own byte form exactly as it does at the pin.
//!
//! The pin's two rule-level `ShoutError`s — `llSetPrimitiveParams:
//! PRIM_RENDER_MATERIAL: material "<name>" not found` (19875) and `llSetPrimitive
//! Params: <rule>: texture "<name>" not found` (19918) — go to DEBUG_CHANNEL,
//! which no script can listen on, and carrying them would change the setter
//! walk's own answer shape. As in Q505's row, a name that resolves to nothing
//! answers without a write and the shout is recorded rather than sent
//! (docs/found/Q505.md, docs/found/Q503.md).

use super::*;

use ferroan_types::TextureEntry;

use crate::prim_params::element_to_string;
use crate::prim_params_faces::{
    push_bump_shiny, push_colour, push_face_material, push_fullbright, push_glow, push_texgen,
    push_texture, read_converted_float, read_exact_int, read_face_range, read_lenient_int,
    read_vector, set_bump_shiny_rule, set_colour_alpha, set_fullbright_rule, set_glow_rule,
    set_texgen_rule, set_texture_rule,
};

/// `GltfTexture`'s three answers (LSLSystemAPI.cs 20052-20067 at Pin10
/// 7dbaf74dd6): the value of the element, a name that is neither an inventory
/// item of the script's prim nor a key — the pin's `found = false`, which it
/// shouts about and then skips the rule for — or the wrong type, which it skips
/// silently. The first two both answer without a write here, and the difference
/// between them is the shout only.
enum GltfTexture {
    WrongType,
    NotFound,
    /// `None` is the clear: the element was the empty string, `GltfUnset`'s unset
    /// (20050). `Some` is a key, the zero key arriving as the viewer's
    /// `GLTF_OVERRIDE_NULL_UUID` because `set_texture` stores nothing for one.
    Value(Option<Uuid>),
}

// ── The override value readers Q503 adds (LSLSystemAPI.cs 20047-20115) ───────
//
// `GltfColor`, `GltfUnit`, `GltfInt` and `GltfAlphaMode` are already ported for
// Q505's `llSetLinkGLTFOverrides` in the parent module, and the four
// `PRIM_GLTF_*` rules' own values run through them unchanged. Two readers the
// G12.8 functions never needed are new here: `GltfVector`, which does **not**
// clamp (the rule clamps the repeats into ±10000 and the offsets into ±1 itself,
// 19959-19964), and `GltfFloat`, which does not clamp either (20086-20093) and
// so is not `GltfUnit` — the rotation parameter takes it raw. `PrimFloat`
// (7324-7333) is the same conversion without the unset test: a float, or an
// integer taken as one, and nothing else.

/// `GltfVector`: a vector, the unset (empty text or key) clears it, else wrong
/// type. No clamp — the caller clamps the two components the pin clamps.
fn read_gltf_vector(value: &ListValue) -> Result<Option<[f32; 3]>, ()> {
    match value {
        ListValue::Text(bytes) | ListValue::Key(bytes) if bytes.is_empty() => Ok(None),
        ListValue::Vector(components) => Ok(Some(*components)),
        _ => Err(()),
    }
}

/// `GltfFloat` and, without its unset test, `PrimFloat` (7324-7333): a float or an
/// integer taken as one, the unset clears, else wrong type. No clamp.
fn read_gltf_float(value: &ListValue) -> Result<Option<f32>, ()> {
    match value {
        ListValue::Text(bytes) | ListValue::Key(bytes) if bytes.is_empty() => Ok(None),
        ListValue::Float(f) => Ok(Some(*f)),
        ListValue::Int(i) => Ok(Some(*i as f32)),
        _ => Err(()),
    }
}

/// `PrimFloat` alone: the shape `IW_PRIM_ALPHA`'s alpha takes (8244). There is no
/// unset here — an empty string is neither a float nor an integer, so it is the
/// wrong type and the rule skips, as the pin's `PrimFloat` default does.
fn read_prim_float(value: &ListValue) -> Option<f32> {
    match value {
        ListValue::Float(f) => Some(*f),
        ListValue::Int(i) => Some(*i as f32),
        _ => None,
    }
}

/// `GltfTexture` (20052-20067), resolved against the script's own prim. The unset
/// test is `GltfUnset`, `v is string s && s.Length == 0`, and Phlox's lists hold
/// keys as strings, so an empty text and an empty key are both the unset — the
/// comment over the parent module's four readers records why a key element
/// carries its text. Every other string is a name: a texture item in the host's
/// inventory matched by name and `AssetType.Texture`, else the text as a key
/// (`TextureKeyOrName` 7155-7167, which [`gltf::resolve_texture`] is).
fn read_gltf_texture(host: &ObjectPart, value: &ListValue) -> GltfTexture {
    if !matches!(value, ListValue::Text(_) | ListValue::Key(_)) {
        // 20057: an integer, a float, a vector, a rotation, the null and a list
        // are all the wrong type, and each skips the rule.
        return GltfTexture::WrongType;
    }
    // `element_to_string` on those two variants is the element's `ToString()`:
    // the text itself, and a key its dashed UUID. Neither can fail, so the
    // default below is unreachable rather than a fallback for bad input.
    let name = element_to_string(value).unwrap_or_default();
    if name.is_empty() {
        return GltfTexture::Value(None);
    }
    match gltf::resolve_texture(host, &name) {
        None => GltfTexture::NotFound,
        // 20064: the zero key is the viewer's null-texture override, not a zero
        // key, because the override's own setter stores nothing for one.
        Some(id) if id.is_nil() => GltfTexture::Value(Some(gltf::NULL_TEXTURE_OVERRIDE)),
        Some(id) => GltfTexture::Value(Some(id)),
    }
}

/// `GltfSlot` (20031-20037): the override column one of the four `PRIM_GLTF_*`
/// rules reads and writes. `PRIM_GLTF_BASE_COLOR` is the `_ =>` arm here, as it is
/// in the pin's.
fn gltf_slot(code: i32) -> usize {
    match code {
        crate::prim_params::PRIM_GLTF_NORMAL => gltf::SLOT_NORMAL,
        crate::prim_params::PRIM_GLTF_METALLIC_ROUGHNESS => gltf::SLOT_METALLIC_ROUGHNESS,
        crate::prim_params::PRIM_GLTF_EMISSIVE => gltf::SLOT_EMISSIVE,
        _ => gltf::SLOT_BASE_COLOR,
    }
}

/// One `PRIM_GLTF_*` value as the pin's readers see it: the element at `at`, or
/// the null when the slice stops short. The setter walk bounds every rule by its
/// own value count before it runs one (`set_walk`'s `idx + length > rules.len()`),
/// so a slice that stops short cannot reach a reader — and were it to, the null is
/// a shape no reader accepts, which answers the wrong type and writes nothing
/// rather than indexing past the end of the slice.
fn gltf_value(values: &[ListValue], at: usize) -> &ListValue {
    values.get(at).unwrap_or(&ListValue::Null)
}

/// The repeats' per-axis clamp (19956-19957): ±10000, which .NET's `Math.Clamp`
/// and Rust's both answer NaN for a NaN argument.
fn clamp_repeats(value: f32) -> f32 {
    value.clamp(-10000.0, 10000.0)
}

/// The offsets' per-axis clamp (19959-19960): ±1, and not [0, 1] — a GLTF offset
/// is signed, unlike the texture-entry offsets Q500's rules write.
fn clamp_offsets(value: f32) -> f32 {
    value.clamp(-1.0, 1.0)
}

impl Scene {
    // ── The Q503 face, material and override rules ─────────────────────────
    //
    // The pin's cases are `SetPrimRule` 7871's at 8162 (PRIM_ALPHA_MODE), 8178
    // (PRIM_NORMAL), 8198 (PRIM_SPECULAR), 8242 (IW_PRIM_ALPHA) and
    // `PrimSetRenderMaterial` 19897, `PrimSetGltf` 19910 for the four
    // `PRIM_GLTF_*` rules, and `GetPrimParams` 9034-9406's at 9112-9135, 9137-9144
    // and 9388-9398. The texture-entry rules' own bodies — the ones that touch
    // nothing but one parsed entry and one side count — are in
    // [`crate::prim_params_faces`], and this file is what they need from the frame:
    // the stored entry, the host's inventory, the override store and the viewer
    // offer. A gone or hidden part is the pin's null part and answers nothing, as
    // every scene read and write does (Q432c, Q505).

    /// The stored entry and side count one texture-entry rule reads, through
    /// [`StoredScene::part_texture`] — the same resolution Q499's and Q500's face
    /// reads run, so a value the part's own script wrote reads back through the
    /// entry's own byte quantisation. A gone or hidden part is absent.
    ///
    /// The pin's own null test is `part.Shape.Textures == null` (`FacesRead`
    /// 9023-9032 and the block at 9121-9126), and [`crate::prim_appearance`] 's
    /// `parsed_entry` never answers null: an entry with no bytes parses to one with
    /// a default face. So the null branch the pin takes for a prim with no texture
    /// entry is here the default face's own values, which every reader below
    /// already answers for a face the wire left out, and the two agree.
    fn face_entry(&self, local_id: u32) -> Option<(i32, TextureEntry)> {
        self.objects.part_texture(local_id)
    }

    /// The stored part the read answers, with the admitted-part overlays applied —
    /// the resolution `prim_param_read` runs for Q501's own reads and the one
    /// [`StoredScene::with_edits`] carries over the same shape and materials fields
    /// the override and texture reads need.
    fn face_part(&self, local_id: u32) -> Option<Arc<ObjectPart>> {
        self.objects
            .view(local_id)
            .map(|view| self.objects.with_edits(view.part))
    }

    /// One texture-entry rule's write and the pin's `UpdateTextureEntry`
    /// (`SceneObjectPart.cs` 5390-5413 at Pin10): read the part's stored entry,
    /// run the rule over it, and store the bytes only when the rule answered that
    /// it wrote. The rule's own `false` is the pin's `break` out of its case with
    /// no `UpdateTextureEntry` — a face the prim does not have, which leaves the
    /// entry as it was and schedules no update — and it is the one shape the
    /// texture-entry rules take that is not a plain write.
    ///
    /// `apply_appearance` skips the store when the entry did not change
    /// (`texture_changed` compares the effective faces over the side count), which
    /// is the pin's `GetDirtyFlags` early return, and the viewer offer waits for
    /// that stored change. The one rule where the pin sends an update whatever the
    /// entry held is PRIM_COLOR, and `D-Q499-colour-write-offers-on-change`
    /// records why this row does not reproduce it.
    fn write_face_entry(&self, local_id: u32, apply: impl FnOnce(&mut TextureEntry, i32) -> bool) {
        let Some((sides, mut entry)) = self.face_entry(local_id) else {
            // The part is gone or hidden: the pin's null part, nothing runs.
            return;
        };
        if !apply(&mut entry, sides) {
            return;
        }
        let effect = self.objects.apply_appearance(
            local_id,
            &crate::AppearanceEdit::Texture {
                local_id,
                bytes: entry.to_bytes(),
            },
        );
        if effect.full {
            self.offer_appearance(local_id, effect.anim);
        }
    }

    // ── The setter rules ───────────────────────────────────────────────────

    /// PRIM_COLOR's set case (7875-7886): `SetFaceColorAlpha` over the faces the
    /// rule names, with the rule's own alpha, then the full update the pin sends
    /// whatever the entry held. The face is `Convert.ToInt32`'s and so lenient,
    /// the colour must be a vector, and the alpha goes through `Convert.ToDouble`;
    /// each wrong shape skips the rule and the rules after it still apply.
    pub(super) fn prim_face_colour_set(&self, local_id: u32, values: &[ListValue]) {
        let Some(face) = read_lenient_int(values, 0) else {
            return;
        };
        let Some(colour) = read_vector(values, 1) else {
            return;
        };
        let Some(alpha) = read_converted_float(values, 2) else {
            return;
        };
        // The rule's case sends the full update unconditionally (7884, right after
        // `SetFaceColorAlpha` 7883), so it goes out even for a face the prim does not
        // have and even when the entry came out unchanged, and `SetFaceColorAlpha`
        // itself updates only on its two face-matching branches (3993 and 4022). The
        // closure therefore answers `true` whatever `set_colour_alpha` wrote.
        self.write_face_entry(local_id, |entry, sides| {
            set_colour_alpha(entry, sides, face, colour, alpha);
            true
        });
    }

    /// PRIM_TEXTURE's set case (7888-7913): `ApplyTex` over the faces the rule
    /// names, with the texture applied only when the name resolved to a non-zero
    /// key (7904 — "Neither found: the texture stays as it is and the rest still
    /// applies"). The name resolves against the **script's own prim**'s task
    /// inventory (`TextureKeyOrName` 7155-7167 reads `m_host.TaskInventory`), not
    /// the prim the rule lands on, so a link write names the asset the host holds
    /// and every selected part takes it.
    pub(super) fn prim_face_texture_set(
        &self,
        host: Option<&ObjectPart>,
        local_id: u32,
        values: &[ListValue],
    ) {
        let Some(face) = read_lenient_int(values, 0) else {
            return;
        };
        // 7892: `data[idx++]?.ToString() ?? string.Empty`. The null the pin's `?.`
        // guards answers the empty text and the rule continues, and a list
        // stringifies to its type name; both resolve to no texture, so the empty
        // text stands for the two and `TextureKeyOrName`'s own empty test (7157)
        // answers the zero key for it, which `set_texture_rule` reads as "leave the
        // face's texture as it is".
        let name = values
            .get(1)
            .and_then(element_to_string)
            .unwrap_or_default();
        let Some(repeats) = read_vector(values, 2) else {
            return;
        };
        let Some(offsets) = read_vector(values, 3) else {
            return;
        };
        let Some(rotation) = read_converted_float(values, 4) else {
            return;
        };
        // A gone host resolves no texture. The pin's walk never runs with a null
        // `m_host`, so the two cannot be told apart in a recording.
        let texture_id = host.and_then(|host| gltf::resolve_texture(host, &name));
        self.write_face_entry(local_id, |entry, _sides| {
            set_texture_rule(entry, face, texture_id, repeats, offsets, rotation);
            true
        });
    }

    /// PRIM_GLOW's set case (7915-7935): the glow clamped into [0, 1], then the
    /// face rule the pin's comment names `SetGlow` — `ALL_SIDES` writes every face
    /// below the count **and** the default texture's, a face inside `[0, sides)` is
    /// created and written, and any other face answers the rule's `break` with no
    /// write and no update (7929-7930). That `break` is the `false` this rule's
    /// closure answers, and it is the one face rule in the row that stops rather
    /// than skipping: the rules after it in the list still apply, because the
    /// `break` leaves the case and not the walk.
    pub(super) fn prim_face_glow_set(&self, local_id: u32, values: &[ListValue]) {
        let Some(face) = read_lenient_int(values, 0) else {
            return;
        };
        let Some(glow) = read_converted_float(values, 1) else {
            return;
        };
        self.write_face_entry(local_id, |entry, sides| {
            set_glow_rule(entry, sides, face, glow)
        });
    }

    /// PRIM_FULLBRIGHT's set case (7937-7949), over `WriteFaces` (8977-8989): a
    /// face inside `[0, sides)` or `ALL_SIDES` is written and the entry updated,
    /// and any other face answers the rule's `break` and nothing runs. The bright
    /// argument is `Convert.ToInt32(data[idx + 1]) != 0` (7942), so an integer of
    /// any value but zero is true and the lenient conversion is the pin's.
    pub(super) fn prim_face_fullbright_set(&self, local_id: u32, values: &[ListValue]) {
        let Some(face) = read_lenient_int(values, 0) else {
            return;
        };
        let Some(bright) = read_lenient_int(values, 1) else {
            return;
        };
        self.write_face_entry(local_id, |entry, sides| {
            set_fullbright_rule(entry, sides, face, bright != 0)
        });
    }

    /// PRIM_BUMP_SHINY's set case (7951-7967), over `WriteFaces`: the shiny level
    /// 0..3 in the material byte's top two bits and anything else none (7962), and
    /// the bump kept to its five bits (7963) so it cannot write the fullbright or
    /// shiny bits. All three arguments are `Convert.ToInt32`'s.
    pub(super) fn prim_face_bump_shiny_set(&self, local_id: u32, values: &[ListValue]) {
        let Some(face) = read_lenient_int(values, 0) else {
            return;
        };
        let Some(shiny) = read_lenient_int(values, 1) else {
            return;
        };
        let Some(bump) = read_lenient_int(values, 2) else {
            return;
        };
        self.write_face_entry(local_id, |entry, sides| {
            set_bump_shiny_rule(entry, sides, face, shiny, bump)
        });
    }

    /// PRIM_TEXGEN's set case (8226-8240), over `WriteFaces` and `SetFaceTexGen`
    /// (9006-9011): any mode but `PRIM_TEXGEN_PLANAR` maps the face default, and
    /// the case carries no bounds check of its own — the walk's value count is what
    /// bounds it — because the pin reads `data[idx]` and `data[idx + 1]` bare
    /// (8232). Both face arguments are exact integers here (`is not int`), unlike
    /// the four `Convert.ToInt32` rules above, which is the difference
    /// [`read_exact_int`] and [`read_lenient_int`] carry.
    pub(super) fn prim_face_texgen_set(&self, local_id: u32, values: &[ListValue]) {
        let Some(face) = read_exact_int(values, 0) else {
            return;
        };
        let Some(mode) = read_exact_int(values, 1) else {
            return;
        };
        self.write_face_entry(local_id, |entry, sides| {
            set_texgen_rule(entry, sides, face, mode)
        });
    }

    /// IW_PRIM_ALPHA's set case (8242-8248): `SetAlpha` (7266-7299), the write
    /// `llSetAlpha` makes — the alpha clamped into [0, 1] and each face's RGB kept,
    /// every face below the count created for `ALL_SIDES` and then the default
    /// texture's, and a face inside `[0, sides)` created and written. A face that
    /// is neither `ALL_SIDES` nor inside that range runs neither branch, so the
    /// entry is not stored and no update is scheduled; the closure's `false` is
    /// that. The face argument is an exact integer and the alpha [`read_prim_float`]
    /// (`PrimFloat` 7324-7333), a float or an integer taken as one.
    pub(super) fn prim_face_alpha_set(&self, local_id: u32, values: &[ListValue]) {
        let Some(face) = read_exact_int(values, 0) else {
            return;
        };
        let Some(alpha) = values.get(1).and_then(read_prim_float) else {
            return;
        };
        self.write_face_entry(local_id, |entry, sides| {
            if face != ALL_SIDES && !(0..sides).contains(&face) {
                return false;
            }
            crate::prim_appearance::set_face_alpha(entry, sides, face, alpha);
            true
        });
    }

    /// PRIM_RENDER_MATERIAL's set case (19897-19902): `RenderMaterialKeyOrName`
    /// against the script's own prim (19866-19878), then `SetPartRenderMaterial`
    /// (19883-19888). Q505's `apply_render_material` is that body already — the
    /// resolve, the `face < 0 && face != ALL_SIDES` guard at 19885,
    /// `GltfMaterialOverride.SetRenderMaterial` and the viewer send on a change —
    /// so the rule calls it and this row writes no second body. The face argument
    /// is an exact integer, and a name that resolves to nothing answers without a
    /// write: the pin shouts there and the bridge carries no shout channel.
    pub(super) fn prim_render_material_set(
        &self,
        host: Option<&ObjectPart>,
        local_id: u32,
        values: &[ListValue],
    ) {
        let Some(face) = read_exact_int(values, 0) else {
            return;
        };
        let Some(host) = host else {
            return;
        };
        // 19899: `materialArg?.ToString()` — the null the `?.` guards answers the
        // empty text, and `RenderMaterialKeyOrName`'s own empty test (19869)
        // refuses it, so the empty text stands for the null and for a list shape
        // the engine cannot produce.
        let name = values
            .get(1)
            .and_then(element_to_string)
            .unwrap_or_default();
        self.apply_render_material(local_id, host, &name, face);
    }

    /// The four `PRIM_GLTF_*` set cases (19910-19968): `[ face, texture, repeats,
    /// offsets, rotation_in_radians, ...the rule's own values ]`, any value given
    /// as `""` clearing that override. `PrimSetGltf` returns without a write for a
    /// face that is neither a real face nor `ALL_SIDES` (19912), for a texture
    /// that is neither an inventory item nor a key (19917-19920, where the pin
    /// shouts), and for any value of the wrong type — and it reads **all** of them
    /// before the edit runs, so a wrong type anywhere leaves the part alone. The
    /// repeats clamp into ±10000 and the offsets into ±1 (19959-19964), and the
    /// rotation does not clamp.
    ///
    /// The write is `GltfMaterialOverride.Edit` (19956), which is [`gltf::edit`],
    /// and the viewer send on a change is Q505's `offer_material` — the same pair
    /// `llSetLinkGLTFOverrides` and `llSetLinkRenderMaterial` run.
    pub(super) fn prim_gltf_set(
        &self,
        host: Option<&ObjectPart>,
        local_id: u32,
        code: i32,
        values: &[ListValue],
    ) {
        let Some(face) = read_exact_int(values, 0) else {
            return;
        };
        if face < 0 && face != ALL_SIDES {
            return;
        }
        let Some(host) = host else {
            return;
        };
        let slot = gltf_slot(code);
        let texture = match read_gltf_texture(host, gltf_value(values, 1)) {
            // 19915: a wrong type returns silently. 19917-19920: a name that is
            // neither an item nor a key shouts and returns. Neither writes.
            GltfTexture::WrongType | GltfTexture::NotFound => return,
            GltfTexture::Value(texture) => texture,
        };
        let Ok(repeats) = read_gltf_vector(gltf_value(values, 2)) else {
            return;
        };
        let Ok(offsets) = read_gltf_vector(gltf_value(values, 3)) else {
            return;
        };
        let Ok(rotation) = read_gltf_float(gltf_value(values, 4)) else {
            return;
        };
        // 19926-19954: the rule's own values, in the pin's order, each cleared by
        // the unset and each refusing a wrong type.
        let extra: Vec<gltf::OverrideEdit> = match code {
            crate::prim_params::PRIM_GLTF_BASE_COLOR => {
                // [ ..., vector color, float alpha, integer alpha_mode, float
                //   alpha_mask_cutoff, integer double_sided ]. The alpha mode is
                //   `GltfAlphaMode`'s, which refuses one outside
                //   `PRIM_ALPHA_MODE_NONE..PRIM_ALPHA_MODE_EMISSIVE` — the reader
                //   in the parent module already carries that range.
                let Ok(base_color) = read_gltf_color(gltf_value(values, 5)) else {
                    return;
                };
                let Ok(base_alpha) = read_gltf_unit(gltf_value(values, 6)) else {
                    return;
                };
                let Ok(alpha_mode) = read_gltf_alpha_mode(gltf_value(values, 7)) else {
                    return;
                };
                let Ok(cutoff) = read_gltf_unit(gltf_value(values, 8)) else {
                    return;
                };
                let Ok(double_sided) = read_gltf_int(gltf_value(values, 9)) else {
                    return;
                };
                vec![
                    gltf::OverrideEdit::BaseColor(base_color),
                    gltf::OverrideEdit::BaseAlpha(base_alpha),
                    gltf::OverrideEdit::AlphaMode(alpha_mode),
                    gltf::OverrideEdit::AlphaCutoff(cutoff),
                    gltf::OverrideEdit::DoubleSided(double_sided.map(|side| side != 0)),
                ]
            }
            crate::prim_params::PRIM_GLTF_METALLIC_ROUGHNESS => {
                // [ ..., float metallic_factor, float roughness_factor ].
                let Ok(metallic) = read_gltf_unit(gltf_value(values, 5)) else {
                    return;
                };
                let Ok(roughness) = read_gltf_unit(gltf_value(values, 6)) else {
                    return;
                };
                vec![
                    gltf::OverrideEdit::MetallicFactor(metallic),
                    gltf::OverrideEdit::RoughnessFactor(roughness),
                ]
            }
            crate::prim_params::PRIM_GLTF_EMISSIVE => {
                // [ ..., vector emissive_tint ].
                let Ok(emissive) = read_gltf_color(gltf_value(values, 5)) else {
                    return;
                };
                vec![gltf::OverrideEdit::EmissiveColor(emissive)]
            }
            _ => Vec::new(),
        };
        let mut edits = vec![
            gltf::OverrideEdit::Texture(slot, texture),
            gltf::OverrideEdit::Scale(
                slot,
                repeats.map(|repeats| [clamp_repeats(repeats[0]), clamp_repeats(repeats[1])]),
            ),
            gltf::OverrideEdit::Offset(
                slot,
                offsets.map(|offsets| [clamp_offsets(offsets[0]), clamp_offsets(offsets[1])]),
            ),
            gltf::OverrideEdit::Rotation(slot, rotation),
        ];
        edits.extend(extra);
        let changed = self
            .objects
            .apply_render_materials(local_id, |part| gltf::edit(part, face, &edits));
        if changed {
            self.offer_material(local_id);
        }
    }

    /// PRIM_ALPHA_MODE, PRIM_NORMAL and PRIM_SPECULAR's set cases (8162-8224) —
    /// and they have none, because at the pin these three have none either. Each
    /// runs `PrimEditFaceMaterials` (7363-7400), whose first line is
    /// `if (materials == null || part?.ParentGroup == null || part.ParentGroup.IsDeleted) return;`,
    /// and the region's `IMaterialsModule` is `World.RequestModuleInterface`'s
    /// answer: the pin's own recording region loads only `ChatModule`, so at the
    /// pin all three change nothing, and Ferroan carries no materials store to
    /// change anything with.
    ///
    /// The arm is here and named rather than left out of the switch, because the
    /// row asks that nothing silently do nothing: an absent arm is
    /// indistinguishable from a rule the count table does not define, and this one
    /// is defined, read by the pin, and waiting on a store. What that store would
    /// have to carry — the per-face `MaterialID` on the texture entry, the
    /// `GetMaterialCopy`/`AddNewMaterial`/`RemoveMaterial` refcounts, the content
    /// hash that gives an edited material its id and none for one that is all
    /// defaults, and the material asset's own persistence — is recorded under Open
    /// questions in the lane report and in docs/found/Q503.md. Their **read** half
    /// is portable and is answered, below.
    pub(super) fn prim_face_material_unsupported(&self) {}

    // ── The getter rules ───────────────────────────────────────────────────

    /// PRIM_COLOR's read (9053-9064): `<R, G, B>` and `A` per face, the effective
    /// face's RGBA, and `Vector3.One` with `1f` for a face the entry does not have.
    pub(super) fn prim_face_colour_get(
        &self,
        local_id: u32,
        values: &[ListValue],
        out: &mut Vec<ListValue>,
    ) {
        let Some(face) = read_lenient_int(values, 0) else {
            return;
        };
        let Some((sides, entry)) = self.face_entry(local_id) else {
            return;
        };
        push_colour(&entry, sides, face, out);
    }

    /// PRIM_TEXTURE's read (9066-9080): four values per face — the texture as its
    /// inventory name, its key or `NULL_KEY`; the repeats with a zero Z; the
    /// offsets with a zero Z; and the rotation. This is the one read in the row
    /// whose two prims are apart (see the module doc), so it takes the host and
    /// resolves the read part's own overlays for the key half.
    pub(super) fn prim_face_texture_get(
        &self,
        host: Option<&ObjectPart>,
        local_id: u32,
        values: &[ListValue],
        out: &mut Vec<ListValue>,
    ) {
        let Some(face) = read_lenient_int(values, 0) else {
            return;
        };
        let Some(host) = host else {
            return;
        };
        let Some(part) = self.face_part(local_id) else {
            return;
        };
        let Some((sides, entry)) = self.face_entry(local_id) else {
            return;
        };
        push_texture(host, &part, &entry, sides, face, out);
    }

    /// PRIM_GLOW's read (9082-9089): one float per face, the effective glow, and
    /// zero for a face the entry does not have.
    pub(super) fn prim_face_glow_get(
        &self,
        local_id: u32,
        values: &[ListValue],
        out: &mut Vec<ListValue>,
    ) {
        let Some(face) = read_lenient_int(values, 0) else {
            return;
        };
        let Some((sides, entry)) = self.face_entry(local_id) else {
            return;
        };
        push_glow(&entry, sides, face, out);
    }

    /// PRIM_FULLBRIGHT's read (9091-9098): one integer per face, 1 or 0.
    pub(super) fn prim_face_fullbright_get(
        &self,
        local_id: u32,
        values: &[ListValue],
        out: &mut Vec<ListValue>,
    ) {
        let Some(face) = read_lenient_int(values, 0) else {
            return;
        };
        let Some((sides, entry)) = self.face_entry(local_id) else {
            return;
        };
        push_fullbright(&entry, sides, face, out);
    }

    /// PRIM_BUMP_SHINY's read (9100-9110): two integers per face — the shiny level
    /// back in `PRIM_SHINY_*` 0..3 and the bump's own five bits.
    pub(super) fn prim_face_bump_shiny_get(
        &self,
        local_id: u32,
        values: &[ListValue],
        out: &mut Vec<ListValue>,
    ) {
        let Some(face) = read_lenient_int(values, 0) else {
            return;
        };
        let Some((sides, entry)) = self.face_entry(local_id) else {
            return;
        };
        push_bump_shiny(&entry, sides, face, out);
    }

    /// PRIM_TEXGEN's read (9112-9135): one integer per face, the face's mapping
    /// shifted back to `PRIM_TEXGEN_DEFAULT` 0 and `PRIM_TEXGEN_PLANAR` 1 (9130).
    pub(super) fn prim_face_texgen_get(
        &self,
        local_id: u32,
        values: &[ListValue],
        out: &mut Vec<ListValue>,
    ) {
        let Some(face) = read_exact_int(values, 0) else {
            return;
        };
        let Some((sides, entry)) = self.face_entry(local_id) else {
            return;
        };
        push_texgen(&entry, sides, face, out);
    }

    /// IW_PRIM_ALPHA's read (9137-9144): `GetAlpha` (7306-7321) — one float, a
    /// face's alpha, `ALL_SIDES` the sum over the faces accumulated in a `double`
    /// and cast once, and a face that does not exist zero.
    /// [`crate::prim_appearance::alpha_of`] is that body and `llGetAlpha`'s own
    /// binding runs it too, so the rule calls it and writes no second one.
    pub(super) fn prim_face_alpha_get(
        &self,
        local_id: u32,
        values: &[ListValue],
        out: &mut Vec<ListValue>,
    ) {
        let Some(face) = read_exact_int(values, 0) else {
            return;
        };
        let Some((sides, entry)) = self.face_entry(local_id) else {
            return;
        };
        out.push(ListValue::Float(crate::prim_appearance::alpha_of(
            &entry, sides, face,
        )));
    }

    /// The three material rules' read (9112-9135, over `GetFaceMaterial`
    /// 7408-7439): one face's values **per face the selection names**, so
    /// `ALL_SIDES` on a six-sided prim answers six faces' worth — four entries
    /// for PRIM_NORMAL, seven for PRIM_SPECULAR and two for PRIM_ALPHA_MODE each.
    /// With no region `IMaterialsModule` the pin answers `UUID.Zero` for the
    /// face's material id and then a fresh `FaceMaterial`, so every face reads
    /// SL's defaults and the face's own stored material is not consulted at all
    /// — which is why this needs the side count and no entry, and why
    /// [`push_face_material`] takes no part.
    ///
    /// The face argument is an exact integer, as it is on the setter.
    pub(super) fn prim_face_material_get(
        &self,
        local_id: u32,
        code: i32,
        values: &[ListValue],
        out: &mut Vec<ListValue>,
    ) {
        let Some(face) = read_exact_int(values, 0) else {
            return;
        };
        let Some(sides) = self.objects.part_sides(local_id) else {
            return;
        };
        push_face_material(sides, face, code, out);
    }

    /// The five override rules' read: `PrimGetGltf` (19974-19984) over
    /// `PrimGetGltfFace` (19986-20027). `ALL_SIDES` answers every face below the
    /// count and a face inside `[0, sides)` that face, and anything else answers
    /// nothing — a selection of its own, not `FacesRead`'s, and it takes no
    /// texture entry, so a prim with no entry answers the empty string per face
    /// rather than nothing.
    ///
    /// A value that is not overridden reads as the empty string (`GltfOut` 20029
    /// and the three `string.Empty` arms), the viewer's null-texture override reads
    /// as `NULL_KEY` (20000-20001), and any other stored texture reads through
    /// `ConditionalMaterialNameOrUUID` with the **read part** as `namesFrom`
    /// (9571-9573) — so unlike PRIM_TEXTURE's read this one names no second prim.
    /// PRIM_RENDER_MATERIAL answers `RenderMaterialAsSeen` and returns before the
    /// override is read at all (19988-19992).
    pub(super) fn prim_gltf_get(
        &self,
        local_id: u32,
        code: i32,
        values: &[ListValue],
        out: &mut Vec<ListValue>,
    ) {
        let Some(face) = read_exact_int(values, 0) else {
            return;
        };
        let Some(sides) = self.objects.part_sides(local_id) else {
            return;
        };
        let Some(range) = read_face_range(sides, face) else {
            return;
        };
        let Some(part) = self.face_part(local_id) else {
            return;
        };
        let slot = gltf_slot(code);
        for index in range {
            if code == crate::prim_params::PRIM_RENDER_MATERIAL {
                out.push(ListValue::Text(
                    gltf::render_material_as_seen(&part, index).into_bytes(),
                ));
                continue;
            }
            let override_data = gltf::get_override(&part, index);
            push_override_texture(&override_data, slot, &part, out);
            push_override_transform(override_data.scale(slot), out);
            push_override_transform(override_data.offset(slot), out);
            push_override_float(override_data.rotation(slot), out);
            match code {
                crate::prim_params::PRIM_GLTF_BASE_COLOR => {
                    push_override_colour(override_data.base_color, out);
                    push_override_float(override_data.base_alpha, out);
                    push_override_int(override_data.alpha_mode, out);
                    push_override_float(override_data.alpha_cutoff, out);
                    push_override_sided(override_data.double_sided, out);
                }
                crate::prim_params::PRIM_GLTF_METALLIC_ROUGHNESS => {
                    push_override_float(override_data.metallic_factor, out);
                    push_override_float(override_data.roughness_factor, out);
                }
                crate::prim_params::PRIM_GLTF_EMISSIVE => {
                    push_override_colour(override_data.emissive_color, out);
                }
                _ => {}
            }
        }
    }
}

// ── The override read's five shapes (PrimGetGltfFace 19994-20027) ────────────
//
// Every one of them answers the empty text for a value the face does not override,
// which is the same shape `GltfUnset` reads back on the write side (20050) — so a
// rule's own read and write are inverses on the unset, and a rule that clears a
// column reads it back as `""`.

/// An unset override: the empty text, the string the pin adds (20029).
fn push_unset(out: &mut Vec<ListValue>) {
    out.push(ListValue::Text(Vec::new()));
}

/// The texture column (19994-20002): unset, the viewer's null-texture override as
/// `NULL_KEY`, or the stored key as its name, its key on a full-perm object or
/// `NULL_KEY`.
fn push_override_texture(
    override_data: &gltf::GltfOverride,
    slot: usize,
    part: &ObjectPart,
    out: &mut Vec<ListValue>,
) {
    match override_data.texture(slot) {
        None => push_unset(out),
        Some(id) if id == gltf::NULL_TEXTURE_OVERRIDE => {
            out.push(ListValue::Text(Uuid::nil().to_string().into_bytes()));
        }
        Some(id) => out.push(ListValue::Text(
            gltf::conditional_material_name_or_uuid(part, &id.to_string()).into_bytes(),
        )),
    }
}

/// The scale and offset columns (20003-20008): a `Vector3` with a zero Z, or unset.
fn push_override_transform(value: Option<[f32; 2]>, out: &mut Vec<ListValue>) {
    match value {
        Some([x, y]) => out.push(ListValue::Vector([x, y, 0.0])),
        None => push_unset(out),
    }
}

/// `GltfOut` over a `float?` (20029): the rotation, the base alpha, the alpha
/// cutoff, the metallic and roughness factors — or unset.
fn push_override_float(value: Option<f32>, out: &mut Vec<ListValue>) {
    match value {
        Some(value) => out.push(ListValue::Float(value)),
        None => push_unset(out),
    }
}

/// The base colour and the emissive tint (20012, 20023): a `Vector3`, or unset.
fn push_override_colour(value: Option<[f32; 3]>, out: &mut Vec<ListValue>) {
    match value {
        Some(value) => out.push(ListValue::Vector(value)),
        None => push_unset(out),
    }
}

/// The alpha mode (20014): an integer, the pin's `(object)o.AlphaMode.Value`, or
/// unset.
fn push_override_int(value: Option<i32>, out: &mut Vec<ListValue>) {
    match value {
        Some(mode) => out.push(ListValue::Int(mode)),
        None => push_unset(out),
    }
}

/// The double-sided flag (20016): `1` or `0`, or unset.
fn push_override_sided(value: Option<bool>, out: &mut Vec<ListValue>) {
    match value {
        Some(side) => out.push(ListValue::Int(i32::from(side))),
        None => push_unset(out),
    }
}

// The guard the recording cannot see, witnessed against the two functions that
// carry it and the store between them. Every `PRIM_GLTF_*` case in
// `prim-params-faces.txt` writes a texture name, a non-nil key or the unset, and
// `rendermaterial_nil` puts its `NULL_KEY` on PRIM_RENDER_MATERIAL, which is a
// different rule — so neither mapping runs in the replay. It is witnessed here
// and not beside the guards in [`crate::prim_params_faces`], because both
// mappings are in this file.
#[cfg(test)]
mod tests {
    use super::*;
    use ferroan_types::{PERM_COPY, PERM_MODIFY, PERM_TRANSFER};

    /// A face's render material, set so that `EditFace` keeps the texture: a face
    /// with none has everything but its transforms cleared (`edit_face`).
    const MATERIAL: Uuid = Uuid::from_u128(0x5030_00a3);

    /// A six-sided blank part — `blank_part`'s shape is an uncut box — whose face
    /// 0 carries a render material, and the owner mask the read's name-or-key half
    /// reads.
    fn a_part_with_a_material(owner_mask: u32) -> ObjectPart {
        let mut part = crate::xml::blank_part();
        part.owner_mask = owner_mask;
        assert!(
            gltf::set_render_material(&mut part, 0, MATERIAL),
            "face 0 of a blank part exists, so the material is stored"
        );
        part
    }

    /// `NULL_KEY` on one of the four `PRIM_GLTF_*` texture parameters. The pin
    /// stores the viewer's null-texture override and not the zero key, because
    /// `SetTexture` (`GltfMaterialOverride.cs` 86 at Pin10 7dbaf74dd6) drops a
    /// zero, and it reads that override back as `NULL_KEY` (`LSLSystemAPI.cs`
    /// 20000-20001 over the write at 20065). The constant is the pin's
    /// `NullTextureOverride` (`GltfMaterialOverride.cs` 69), all ones.
    ///
    /// The full-perm mask is what makes the read's branch load-bearing rather than
    /// incidental: without it `ConditionalMaterialNameOrUUID` (20002) answers
    /// `NULL_KEY` for a key the object is not full-perm on anyway, and a dropped
    /// mapping would pass unnoticed. On a full-perm object it answers the stored
    /// key's own text, so the assertion below tells the branch apart from its
    /// absence, and a constant of the wrong bytes — the nil key it stands for,
    /// which the setter drops — answers the unset empty text instead.
    #[test]
    fn a_null_key_texture_stores_the_override_key_and_reads_back_null_key() {
        let full = PERM_MODIFY | PERM_COPY | PERM_TRANSFER;
        let mut part = a_part_with_a_material(full);
        let nil = ListValue::Key(Uuid::nil().to_string().into_bytes());

        // The write, `GltfTexture` 20064-20065: the name resolves to the zero key,
        // and the zero key is not what gets stored.
        let GltfTexture::Value(Some(stored)) = read_gltf_texture(&part, &nil) else {
            panic!("NULL_KEY is a key and parses, so it is a value and not a shout");
        };
        assert_eq!(
            stored,
            gltf::NULL_TEXTURE_OVERRIDE,
            "the zero key arrives as the viewer's all-ones override"
        );
        assert_eq!(
            gltf::NULL_TEXTURE_OVERRIDE.to_string(),
            "ffffffff-ffff-ffff-ffff-ffffffffffff",
            "the pin's NullTextureOverride (GltfMaterialOverride.cs 69 at Pin10 \
             7dbaf74dd6) is those bytes and not something derived from them, and \
             not the zero key it stands for, which the setter would drop"
        );
        assert_eq!(
            gltf::conditional_material_name_or_uuid(&part, &stored.to_string()),
            stored.to_string(),
            "a full-perm object reads a stored non-nil key as its own text, so the \
             branch below is what answers NULL_KEY"
        );

        // Stored on the face through the override's own setter, then read back
        // through the read's texture column (19994-20002).
        assert!(gltf::edit(
            &mut part,
            0,
            &[gltf::OverrideEdit::Texture(
                gltf::SLOT_BASE_COLOR,
                Some(stored)
            )],
        ));
        let written = gltf::get_override(&part, 0);
        assert_eq!(
            written.texture(gltf::SLOT_BASE_COLOR),
            Some(gltf::NULL_TEXTURE_OVERRIDE),
            "the setter keeps the all-ones key and drops only the nil it stands for"
        );
        let mut out = Vec::new();
        push_override_texture(&written, gltf::SLOT_BASE_COLOR, &part, &mut out);
        assert_eq!(
            out,
            vec![ListValue::Text(Uuid::nil().to_string().into_bytes())],
            "the override reads back as NULL_KEY (20000-20001), not as the unset"
        );
    }
}
