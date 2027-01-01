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
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/OpenSim.Region.Framework/Scenes/GltfMaterialOverride.cs
//   Source/OpenSim.Region.ScriptEngine.Shared/Api/LSL_Api.cs
//   Source/OpenSim.Framework/MapAndArray.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q505's render-material bindings: the material read and write, the
//! GLTF override, and the link-wide forms of both.
//!
//! Q795c moved this group out of `crate::frame`'s `impl Scene` and edited no
//! body, so a feature that edits one of these methods lands here and not in
//! `frame.rs`, and a merge that changes one lands here too. The banner and the
//! comment under it came with the group. The split command runs only against
//! an unsplit `frame.rs`: once the move has landed, main's `frame.rs` declares
//! this module and the command refuses it, so a later round resolves in the
//! child modules, or restores the `frame.rs` from before the declarations
//! landed and re-runs `banners all`. A method the move took out is
//! `pub(super)`, which is the visibility a private method of `crate::frame`
//! had before the move: the frame module and its descendants, and no one else.
//! The measurement behind the split and the rest of the map are in
//! [docs/found/Q795.md](../../../../docs/found/Q795.md).

use super::*;

impl Scene {
    // ── The Q505 render-material and GLTF-override bindings ───────────────
    //
    // The pin's bodies are `LSLSystemAPI.cs` 19764-19858, 20117-20120,
    // 21383-21401, 21753-21763 and 22356-22407 at Pin10 7dbaf74dd6, and the
    // override storage is `GltfMaterialOverride.cs` (ported in
    // [`crate::gltf`]). A gone part answers the null host as every scene read
    // and write does (Q432c): a read answers the empty or zero value, a write
    // runs nothing. The pin's `ShoutError` on DEBUG_CHANNEL and its
    // `ScriptSleep(200)` have no counterpart in the bridge — the recordings
    // carry no shout and no delay — and docs/found/Q505.md records each. Its
    // `TriggerScriptChangedEvent(Changed.MATERIAL)` had none either until Q848:
    // `apply_render_material` and `scene_set_link_render_material` now post the
    // flag behind the write that changed something, as both pin raisers do
    // (`LSL_Api.cs` 21900-21901, `LSLSystemAPI.cs` 19886-19887). Q505's
    // recordings carry no changed handler, so nothing there witnesses the post;
    // `llSetLinkGLTFOverrides` (19809-19860) raises no flag and posts none.

    /// `GetLinkParts` (`LSLSystemAPI.cs` 7050-7080): the prims a link number
    /// names. The host is the script's own part; a link that names several
    /// prims, one past the last prim, or a gone host names none. The pin keeps
    /// two orders apart and so does this: the three set-shaped cases walk
    /// `group.Parts.OrderBy(p => p.LinkNum)` (7057, 7060 and 7063) and sort,
    /// while the numeric branch's `GetLinkNumPart` reads `m_parts.GetArray()` —
    /// the group's storage order, `MapAndArray.cs` 168-179 — for both its
    /// position check and its scan (`SceneObjectGroup.cs` 4201-4213).
    /// [`StoredScene::link_parts`] resolves the same function over local ids and
    /// reads the same two orders, so the two name the same part.
    pub(super) fn get_link_parts(&self, owner_local: u32, link: i32) -> Vec<ObjectPart> {
        let Some(root_id) = self.objects.root_local(owner_local) else {
            return Vec::new();
        };
        // `group.Parts`: the live group walk, root first, as the pin's group
        // method sees it (Q71). A hidden member fails the view, as a gone part
        // does. The list is `StoredScene::group_local_ids`, which answers the
        // store-facing group's own array for a group admitted from storage and
        // `PartsInLinkOrder` for a runtime linkset; either way it is the same
        // list [`StoredScene::link_parts`] reads, so the two resolvers of
        // `GetLinkParts` cannot name different parts, and the sort the three
        // set-shaped cases apply is the pin's and not this list's.
        let Some(stored) = self.live_group_parts(root_id) else {
            return Vec::new();
        };
        match link {
            LINK_SET | LINK_ALL_OTHERS | LINK_ALL_CHILDREN => {
                // `group.Parts.OrderBy(p => p.LinkNum)`; the store order is
                // admission order, and the sort is the pin's for a group whose
                // numbers do not follow its order.
                let mut all = stored;
                all.sort_by_key(|part| part.link_num);
                match link {
                    LINK_SET => all,
                    LINK_ALL_OTHERS => all
                        .into_iter()
                        .filter(|p| p.local_id != owner_local)
                        .collect(),
                    LINK_ALL_CHILDREN => {
                        all.into_iter().filter(|p| p.local_id != root_id).collect()
                    }
                    _ => Vec::new(),
                }
            }
            LINK_THIS => stored
                .into_iter()
                .filter(|p| p.local_id == owner_local)
                .collect(),
            0 | LINK_ROOT => stored
                .into_iter()
                .filter(|p| p.local_id == root_id)
                .collect(),
            n if n > 1 && usize::try_from(n).is_ok_and(|n| n <= stored.len()) => {
                // `GetLinkNumPart`: the part at the link position when its
                // number matches, else the one whose number is n. Both of the
                // pin's reads are unsorted — the position check
                // `parts[linknum - 1]` at `SceneObjectGroup.cs` 4201-4207 and
                // the scan under it at 4209-4213 — so both read `stored`, and
                // where two parts share a link number this answers the same
                // part [`StoredScene::link_parts`] does, which reads the same
                // list. Sorting first would answer a different one, and that is
                // how the two resolvers disagreed before this row read one order
                // in both.
                let at = (n - 1) as usize;
                let found = if stored[at].link_num == n {
                    Some(stored[at].clone())
                } else {
                    stored.iter().find(|p| p.link_num == n).cloned()
                };
                found.into_iter().collect()
            }
            _ => Vec::new(),
        }
    }

    /// `ScheduleOverrideUpdate`'s viewer send
    /// (`GltfMaterialOverride.cs` 537-542): the `MaterialOvr | FullUpdate`
    /// word, to every open viewer that can see the part.
    pub(super) fn offer_material(&self, local_id: u32) {
        for (viewer_agent, _) in self.viewer_order() {
            if !self.is_open(&viewer_agent) {
                continue;
            }
            let Some(priority) = self.offer_priority(viewer_agent, local_id) else {
                continue;
            };
            let Some(viewer) = self.viewers.get(&viewer_agent) else {
                continue;
            };
            viewer.link.feed.offer_material(priority, local_id);
        }
    }

    /// The shared body of `llSetRenderMaterial` and `llRenderMaterial`:
    /// resolve the material from the host's inventory or as a key, then set it
    /// on the face (`ALL_SIDES` for `llRenderMaterial`), offering the viewers
    /// when anything changed.
    pub(super) fn apply_render_material(
        &self,
        local_id: u32,
        host: &ObjectPart,
        name: &str,
        face: i32,
    ) {
        let Some(material) = gltf::resolve_render_material(host, name) else {
            // The pin shouts `material "<name>" not found` and sets nothing.
            return;
        };
        if face < 0 && face != ALL_SIDES {
            // `SetPartRenderMaterial` 19885: a face that is neither a real
            // face nor ALL_SIDES changes nothing.
            return;
        }
        let changed = self.objects.apply_render_materials(local_id, |part| {
            gltf::set_render_material(part, face, material)
        });
        if changed {
            // Both pin raisers sit behind the write that changed something
            // (`LSL_Api.cs` 21900-21901, `LSLSystemAPI.cs` 19886-19887), so a
            // render material the face already carries raises nothing.
            self.post_part_changed(local_id, crate::changed::CHANGED_MATERIAL);
            self.offer_material(local_id);
        }
    }

    /// `llGetRenderMaterial` (`LSLSystemAPI.cs` 19764-19771): ALL_SIDES reads
    /// face zero; a face that does not exist reads NULL_KEY; the face's render
    /// material reads as its inventory name, its key on a full-perm object, or
    /// NULL_KEY.
    pub(super) fn scene_get_render_material(&self, call: &SceneCall) -> SceneAnswer {
        let none = SceneAnswer::Value(SceneValue::Text(Uuid::nil().to_string().into_bytes()));
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return none;
        };
        let Some(part) = self.objects.script_part(local_id) else {
            return none;
        };
        let Some(&face) = call.args.ints.first() else {
            return SceneAnswer::Failed("llGetRenderMaterial arrived without its face".into());
        };
        let face = if face == ALL_SIDES { 0 } else { face };
        if face < 0 || face >= number_of_sides(&part.shape) {
            return none;
        }
        SceneAnswer::Value(SceneValue::Text(
            gltf::render_material_as_seen(&part, face).into_bytes(),
        ))
    }

    /// `llSetRenderMaterial` (`LSLSystemAPI.cs` 19773-19780).
    pub(super) fn scene_set_render_material(&self, call: &SceneCall) -> SceneAnswer {
        let gone = SceneAnswer::Value(SceneValue::Void);
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return gone;
        };
        let Some(host) = self.objects.script_part(local_id) else {
            return gone;
        };
        let Some(material) = call.args.texts.first() else {
            return SceneAnswer::Failed("llSetRenderMaterial arrived without its material".into());
        };
        let Some(&face) = call.args.ints.first() else {
            return SceneAnswer::Failed("llSetRenderMaterial arrived without its face".into());
        };
        self.apply_render_material(local_id, &host, &String::from_utf8_lossy(material), face);
        gone
    }

    /// `llRenderMaterial` (`LSLSystemAPI.cs` 20117-20120):
    /// `llSetRenderMaterial(materialId, ALL_SIDES)`.
    pub(super) fn scene_render_material(&self, call: &SceneCall) -> SceneAnswer {
        let gone = SceneAnswer::Value(SceneValue::Void);
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return gone;
        };
        let Some(host) = self.objects.script_part(local_id) else {
            return gone;
        };
        let Some(material) = call.args.texts.first() else {
            return SceneAnswer::Failed("llRenderMaterial arrived without its material".into());
        };
        self.apply_render_material(
            local_id,
            &host,
            &String::from_utf8_lossy(material),
            ALL_SIDES,
        );
        gone
    }

    /// `llIsLinkGLTFMaterial` (`LSLSystemAPI.cs` 19782-19802): TRUE when the
    /// face has a glTF render material; ALL_SIDES only when every face has
    /// one. FALSE for a face or link that does not exist, and for a link that
    /// names several prims.
    pub(super) fn scene_is_link_gltf_material(&self, call: &SceneCall) -> SceneAnswer {
        let zero = SceneAnswer::Value(SceneValue::Int(0));
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return zero;
        };
        let Some(&link) = call.args.ints.first() else {
            return SceneAnswer::Failed("llIsLinkGLTFMaterial arrived without its link".into());
        };
        let Some(&face) = call.args.ints.get(1) else {
            return SceneAnswer::Failed("llIsLinkGLTFMaterial arrived without its face".into());
        };
        if link == LINK_SET || link == LINK_ALL_OTHERS || link == LINK_ALL_CHILDREN {
            return zero;
        }
        let Some(part) = self.get_link_parts(local_id, link).into_iter().next() else {
            return zero;
        };
        let sides = number_of_sides(&part.shape);
        if face == ALL_SIDES {
            if sides == 0 {
                return zero;
            }
            let every = (0..sides).all(|f| !gltf::get_render_material(&part, f).is_nil());
            return SceneAnswer::Value(SceneValue::Int(i32::from(every)));
        }
        if face < 0 || face >= sides {
            return zero;
        }
        SceneAnswer::Value(SceneValue::Int(i32::from(
            !gltf::get_render_material(&part, face).is_nil(),
        )))
    }

    /// `llSetLinkGLTFOverrides` (`LSLSystemAPI.cs` 19809-19858): pairs of an
    /// OVERRIDE_GLTF_* constant and its value, `""` clearing that override. A
    /// face that does not exist changes nothing; the answer is TRUE when a
    /// face changed.
    pub(super) fn scene_set_link_gltf_overrides(&self, call: &SceneCall) -> SceneAnswer {
        let zero = SceneAnswer::Value(SceneValue::Int(0));
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return zero;
        };
        let Some(&link) = call.args.ints.first() else {
            return SceneAnswer::Failed("llSetLinkGLTFOverrides arrived without its link".into());
        };
        let Some(&face) = call.args.ints.get(1) else {
            return SceneAnswer::Failed("llSetLinkGLTFOverrides arrived without its face".into());
        };
        let Some(overrides) = call.args.lists.first() else {
            return SceneAnswer::Failed("llSetLinkGLTFOverrides arrived without its list".into());
        };
        let mut edits: Vec<gltf::OverrideEdit> = Vec::new();
        let mut index = 0;
        while index + 1 < overrides.len() {
            let value = &overrides[index + 1];
            let param = match &overrides[index] {
                ListValue::Int(param) => *param,
                // The pin shouts "parameter {i} must be an OVERRIDE_GLTF_*
                // constant." and answers 0; the bridge has no shout channel.
                _ => return zero,
            };
            let edit: Result<gltf::OverrideEdit, ()> = match param {
                gltf::OVERRIDE_GLTF_BASE_COLOR_FACTOR => {
                    read_gltf_color(value).map(gltf::OverrideEdit::BaseColor)
                }
                gltf::OVERRIDE_GLTF_BASE_ALPHA => {
                    read_gltf_unit(value).map(gltf::OverrideEdit::BaseAlpha)
                }
                gltf::OVERRIDE_GLTF_BASE_ALPHA_MODE => {
                    read_gltf_alpha_mode(value).map(gltf::OverrideEdit::AlphaMode)
                }
                gltf::OVERRIDE_GLTF_BASE_ALPHA_MASK => {
                    read_gltf_unit(value).map(gltf::OverrideEdit::AlphaCutoff)
                }
                gltf::OVERRIDE_GLTF_BASE_DOUBLE_SIDED => read_gltf_int(value).map(|double_sided| {
                    gltf::OverrideEdit::DoubleSided(double_sided.map(|d| d != 0))
                }),
                gltf::OVERRIDE_GLTF_METALLIC_FACTOR => {
                    read_gltf_unit(value).map(gltf::OverrideEdit::MetallicFactor)
                }
                gltf::OVERRIDE_GLTF_ROUGHNESS_FACTOR => {
                    read_gltf_unit(value).map(gltf::OverrideEdit::RoughnessFactor)
                }
                gltf::OVERRIDE_GLTF_EMISSIVE_FACTOR => {
                    read_gltf_color(value).map(gltf::OverrideEdit::EmissiveColor)
                }
                // The pin shouts "invalid value for parameter {param}." and
                // answers 0.
                _ => Err(()),
            };
            match edit {
                Ok(edit) => edits.push(edit),
                Err(()) => return zero,
            }
            index += 2;
        }
        if edits.is_empty() || (face < 0 && face != ALL_SIDES) {
            return zero;
        }
        let mut changed = false;
        for part in self.get_link_parts(local_id, link) {
            let part_local = part.local_id;
            let part_changed = self
                .objects
                .apply_render_materials(part_local, |part| gltf::edit(part, face, &edits));
            changed |= part_changed;
            if part_changed {
                self.offer_material(part_local);
            }
        }
        SceneAnswer::Value(SceneValue::Int(i32::from(changed)))
    }

    /// `llGetMaterialOverride` (`LSLSystemAPI.cs` 21383-21401): the face's
    /// stored GLTF override data verbatim, or the empty string. The parameter
    /// list is declared but the body never reads it.
    pub(super) fn scene_get_material_override(&self, call: &SceneCall) -> SceneAnswer {
        let empty = SceneAnswer::Value(SceneValue::Text(Vec::new()));
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return empty;
        };
        let Some(part) = self.objects.script_part(local_id) else {
            return empty;
        };
        let Some(&face) = call.args.ints.first() else {
            return SceneAnswer::Failed("llGetMaterialOverride arrived without its face".into());
        };
        let Some(overrides) = part
            .shape
            .materials
            .as_ref()
            .and_then(|materials| materials.overrides.as_ref())
        else {
            return empty;
        };
        for entry in overrides {
            if (face == ALL_SIDES || entry.te_index == face as u8) && !entry.data.is_empty() {
                return SceneAnswer::Value(SceneValue::Text(entry.data.clone().into_bytes()));
            }
        }
        empty
    }

    /// `llSetLinkRenderMaterial` (`LSLSystemAPI.cs` 21753-21763):
    /// `llSetRenderMaterial` on the link's prims, the material resolved from
    /// the host's inventory or as a key.
    pub(super) fn scene_set_link_render_material(&self, call: &SceneCall) -> SceneAnswer {
        let gone = SceneAnswer::Value(SceneValue::Void);
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return gone;
        };
        let Some(host) = self.objects.script_part(local_id) else {
            return gone;
        };
        let Some(&link) = call.args.ints.first() else {
            return SceneAnswer::Failed("llSetLinkRenderMaterial arrived without its link".into());
        };
        let Some(material) = call.args.texts.first() else {
            return SceneAnswer::Failed(
                "llSetLinkRenderMaterial arrived without its material".into(),
            );
        };
        let Some(&face) = call.args.ints.get(1) else {
            return SceneAnswer::Failed("llSetLinkRenderMaterial arrived without its face".into());
        };
        let Some(material) =
            gltf::resolve_render_material(&host, &String::from_utf8_lossy(material))
        else {
            return gone;
        };
        if face < 0 && face != ALL_SIDES {
            return gone;
        }
        for part in self.get_link_parts(local_id, link) {
            let part_local = part.local_id;
            let changed = self.objects.apply_render_materials(part_local, |part| {
                gltf::set_render_material(part, face, material)
            });
            if changed {
                // `llSetLinkRenderMaterial` (`LSLSystemAPI.cs` 21753-21762) runs
                // the same `SetPartRenderMaterial` per part, so every part whose
                // override changed raises the flag and the others raise nothing.
                self.post_part_changed(part_local, crate::changed::CHANGED_MATERIAL);
                self.offer_material(part_local);
            }
        }
        gone
    }

    /// `llGetLinkGLTFOverrides` (`LSLSystemAPI.cs` 22356-22407): the first
    /// matching link part's stored override data, parsed and answered one
    /// readable key and its `OSD.ToString()` value per stored member — or
    /// `raw` and the text when the data does not parse. Only the first part
    /// with overrides is read.
    pub(super) fn scene_get_link_gltf_overrides(&self, call: &SceneCall) -> SceneAnswer {
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return SceneAnswer::Value(SceneValue::List(Vec::new()));
        };
        let Some(&link) = call.args.ints.first() else {
            return SceneAnswer::Failed("llGetLinkGLTFOverrides arrived without its link".into());
        };
        let Some(&face) = call.args.ints.get(1) else {
            return SceneAnswer::Failed("llGetLinkGLTFOverrides arrived without its face".into());
        };
        let mut result: Vec<ListValue> = Vec::new();
        for part in self.get_link_parts(local_id, link) {
            let Some(overrides) = part
                .shape
                .materials
                .as_ref()
                .and_then(|materials| materials.overrides.as_ref())
            else {
                continue;
            };
            for entry in overrides {
                if face != ALL_SIDES && entry.te_index != face as u8 {
                    continue;
                }
                if entry.data.is_empty() {
                    continue;
                }
                match ferroan_llsd::from_notation(entry.data.as_bytes()) {
                    Ok(Llsd::Map(map)) => {
                        for (key, value) in map.iter() {
                            result.push(ListValue::Text(
                                readable_override_key(key).as_bytes().to_vec(),
                            ));
                            result.push(ListValue::Text(osd_to_string(value).into_bytes()));
                        }
                    }
                    // A value that parses to anything but a map adds nothing;
                    // one that does not parse adds `raw` and the text.
                    Ok(_) => {}
                    Err(_) => {
                        result.push(ListValue::Text(b"raw".to_vec()));
                        result.push(ListValue::Text(entry.data.clone().into_bytes()));
                    }
                }
            }
            break;
        }
        SceneAnswer::Value(SceneValue::List(result))
    }
}
