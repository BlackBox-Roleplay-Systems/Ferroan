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
//   Source/OpenSim.Region.ScriptEngine.Shared/Api/LSL_Api.cs
//   Source/OpenSim.Region.CoreModules/World/Terrain/TerrainModule.cs
//   Source/OpenSim.Framework/EstateSettings.cs
//   Source/OpenSim.Data.MySQL/MySQLSimulationData.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs
//   Source/OpenSim.Framework/RegionSettings.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q458's ground textures and terrain edits: the three bindings the
//! P4.G7.6 row names, as an `impl Scene` block in the shape Q795c gave the
//! banner groups. The pins' bodies are `LSLSystemAPI.cs` 6717-6733,
//! 21509-21542 and 22327-22343 at Pin10 7dbaf74dd6 — `llModifyLand` also
//! at `LSL_Api.cs` 5735-5739, while the two ground-texture functions are
//! Phlox-only at the pin, absent from the YEngine table — and the terrain
//! module `llModifyLand` routes to is `TerrainModule.cs`:
//!
//! - `llModifyLand(action, brush)` is one call, `ModifyTerrain(
//!   m_host.OwnerID, m_host.AbsolutePosition, (byte)brush, (byte)action)`,
//!   with nothing back and no gate of its own: every permission is the
//!   module's. [`Scene::scene_modify_land`] runs the pin's
//!   `TerrainModule.ModifyTerrain` mapping (TerrainModule.cs 522-555) —
//!   the size ladder (`size > 2` → 3 and a 4.0 m brush, else `size++` and
//!   the brush in metres), the per-action duration (Flatten `7.29·size²`,
//!   Smooth and Revert `0.06·size²`, Noise `0.46·size²`, Raise, Lower and
//!   every unknown action `0.25`), and the point the host itself names
//!   (`client_OnModifyTerrain(user, pos.Z, duration, brushSize, action,
//!   pos.Y, pos.X, pos.Y, pos.X, -1)`, 554 — always north == south and
//!   east == west, so the paint branch, 1380-1432) — into the brush
//!   [`Scene::apply_modify_terrain`] already runs for the viewer's packet,
//!   the Q624 row's port of the six sphere brushes, the per-cell
//!   `CanTerraformLand` admission, the estate-limit clamp against the
//!   baked map and the 20 ms cooldown, proved cell for cell against the
//!   pin's 43 recorded cases.
//! - `llSetGroundTexture(texture, corner)` gates on
//!   `EstateSettings.IsEstateManagerOrOwner(m_host.OwnerID)` (21516-21520,
//!   EstateSettings.cs 376-379) and shouts
//!   `llSetGroundTexture: requires estate manager permissions` on
//!   DEBUG_CHANNEL when the owner is neither; resolves the texture as a
//!   `UUID.TryParse` first and the prim's own task-inventory name under
//!   `AssetType.Texture` second (21522-21528, FindInventoryItem
//!   19519-19527); clamps the corner to 0..3 onto the classic
//!   `TerrainTexture1..4` (never the PBR set); and ends with the row's
//!   `Save()` and a sun trigger (21539-21541).
//! - `llGetGroundTexture(corner)` clamps and returns the matching classic
//!   texture's string (22327-22343): no gate, no host check, the zero
//!   GUID's text for a region with no world.
//!
//! The frame thread answers scene calls with the heightmap held immutably
//! (D39: the frame owns the scene state, and `run`'s loop owns the only
//! mutable map), so `llModifyLand`'s brush does not paint inside the call:
//! the handler builds the `BrushInput` and posts it to the scene's own
//! queue — the `Scene`'s `pending_script_brushes` field — and
//! [`Scene::drain_script_brushes`], the loop's hook run right after every
//! answered request in `frame/run.rs`, applies it with the map before the
//! loop answers anything else. A script's own later call therefore sees
//! the brush the way the pin's synchronous `client_OnModifyTerrain` lets
//! it, and the viewer brushes and the script's share one cooldown, one
//! lock and one admission fold.
//!
//! Two of the pin's tail steps have no analogue here, and both are
//! departures the recording cannot see and docs/found/Q458.md records:
//! `RegionSettings.Save()` (21539) writes the row through a data store the
//! frame thread never reaches (every settings write that persists rides the
//! region's own worker — Q621's `write_terrain_job` is the shape), so the
//! write is in-memory only until a seam lands; and
//! `TriggerEstateToolsSunUpdate` (21541) has no subscriber anywhere in the
//! pin's tree (`OnEstateToolsSunUpdate` is raised, never added to), so the
//! comment's "Force terrain update to all viewers" sends nothing and
//! sending a handshake here would be the divergence.

use super::*;

/// `AssetType.Texture` (OpenMetaverse 1.2.9, the pin's
/// `FindInventoryItem` type at LSLSystemAPI.cs 19524): 0 — the value the
/// object XML spells as an item's `Type` (crate::xml) and the store's
/// `assetType` column carries (MySQLSimulationData.cs 1330).
const ASSET_TYPE_TEXTURE: i32 = 0;

/// The brushes one scene may hold for its loop's map
/// (`script.modify-land-brushes`): the queue drains right after every
/// answered request and one call in flight per thread answers at a time,
/// so a single answered call leaves at most one brush waiting and the cap
/// is the guard against a future second push path, not a working set. A
/// brush past the cap is dropped without the map seeing it — the shape the
/// pin's own drops take (rate limit 1369-1370, busy lock 1371, unknown
/// action 1428-1431: all silent to the script) — and reported here. The
/// queue is the `Scene`'s own field (`pending_script_brushes`), not a
/// thread-local: the answer and the drain belong to one scene by
/// construction, no brush can reach another scene's drain, and the field
/// dies with the scene — the loop's `break` drops the `Scene` and the
/// waiting brushes with it, cleared and unpainted.
const SCRIPT_BRUSH_QUEUE: usize = 16;

/// The probe's first brush place and the step between them (Q458's cap
/// test): 8 m apart on the north line at y 128, so a 4.0 m brush's
/// footprint never reaches the next place and every ground read names
/// exactly one brush.
#[cfg(test)]
const PROBE_BRUSH_WEST: f32 = 32.0;
#[cfg(test)]
const PROBE_BRUSH_STEP: f32 = 8.0;
#[cfg(test)]
const PROBE_BRUSH_NORTH: f32 = 128.0;

impl Scene {
    /// One answered `llModifyLand` call's brush, for the loop to apply. The
    /// cap's refusal is the pin's own silent drop reported: the script hears
    /// nothing either way, as it hears nothing from the rate limit (1369-1370)
    /// or a busy lock (1371).
    fn push_script_brush(&mut self, owner: Uuid, input: crate::terrain_brush::BrushInput) {
        if self.pending_script_brushes.len() >= SCRIPT_BRUSH_QUEUE {
            ferroan_diag::refuse(
                ferroan_diag::SCRIPT_MODIFY_LAND_BRUSHES,
                ferroan_diag::Kind::Hard,
                SCRIPT_BRUSH_QUEUE as u64,
                (SCRIPT_BRUSH_QUEUE + 1) as u64,
                "modify-land",
            );
            return;
        }
        self.pending_script_brushes.push((owner, input));
    }

    /// The cap's own boundary, from the test side (Q458): `pushes` brushes
    /// through [`Self::push_script_brush`] — the handler's own path — at
    /// distinct places 8 m apart, and the queue's shape after: how many
    /// wait and how many the cap refused. Test-only: the real path drains
    /// after every answered request and one call is in flight per thread,
    /// so no sequence of calls can hold more than one brush, and the
    /// boundary is observable only from inside (the bound's own record,
    /// docs/found/Q458.md). Each brush is the handler's shape for
    /// `llModifyLand(1, 3)` — Raise at the size ladder's 4.0 m, the
    /// constant 0.25 duration, the point's own X and Y as both corners —
    /// with `height` the flatten target the Raise never reads.
    #[cfg(test)]
    pub(super) fn probe_script_brushes(&mut self, owner: Uuid, pushes: usize) -> (usize, usize) {
        let before = self.pending_script_brushes.len();
        for index in 0..pushes {
            let west = PROBE_BRUSH_WEST + index as f32 * PROBE_BRUSH_STEP;
            self.push_script_brush(
                owner,
                crate::terrain_brush::BrushInput {
                    action: crate::terrain_brush::effects::RAISE,
                    height: 0.0,
                    strength: 0.25,
                    brush_size: 4.0,
                    north: PROBE_BRUSH_NORTH,
                    west,
                    south: PROBE_BRUSH_NORTH,
                    east: west,
                    parcel_local_id: -1,
                },
            );
        }
        let queued = self.pending_script_brushes.len() - before;
        (queued, pushes - queued)
    }

    /// `llModifyLand` (Q458): the pin's bodies are `LSLSystemAPI.cs`
    /// 6717-6733 (Phlox) and `LSL_Api.cs` 5735-5739 (YEngine) at Pin10
    /// 7dbaf74dd6, and both are one call —
    /// `ITerrainModule.ModifyTerrain(m_host.OwnerID,
    /// m_host.AbsolutePosition, (byte)brush, (byte)action)` — with nothing
    /// back. A null world or host ends it silently: Phlox's `catch` (6728-
    /// 6731) swallows the null reference into a warning log and YEngine's
    /// null-conditional skips the call, so the gone host answers the void
    /// without a change and without a word, as every drop below does.
    pub(super) fn scene_modify_land(&mut self, call: &SceneCall) -> SceneAnswer {
        let gone = SceneAnswer::Value(SceneValue::Void);
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return gone;
        };
        // `m_host.AbsolutePosition` (SceneObjectPart.cs 1367): a root stands
        // at its group position, a member at the root's position plus its
        // offset turned by the root's rotation — the pose facts Q497's
        // reads use — and `m_host.OwnerID` the part's own owner, which for a
        // member can differ from the root's, so the part answers it and the
        // pose the root-relative position.
        let Some(pose) = self.objects.part_pose(local_id) else {
            return gone;
        };
        let owner = self
            .objects
            .view(local_id)
            .map_or(pose.owner_id, |view| view.part.owner_id);
        let Some(&action) = call.args.ints.first() else {
            // The generated arm checked the marker's counts before the
            // bridge ran; a call without its action is the shape that check
            // cannot produce.
            return SceneAnswer::Failed("llModifyLand arrived without its action".into());
        };
        let Some(&brush) = call.args.ints.get(1) else {
            return SceneAnswer::Failed("llModifyLand arrived without its brush".into());
        };
        // `(byte)action` and `(byte)brush` (6726, 5737): unchecked
        // truncation to the low eight bits, so 256 rides as 0 and -1 as 255.
        let action = action as u8;
        let brush = brush as u8;
        // `TerrainModule.ModifyTerrain` (TerrainModule.cs 526-535): the size
        // ladder, the brush in metres and the per-action duration (537-552),
        // each product in the pin's own float order — `7.29f * size * size`
        // is `(7.29f * size) * size` there and here.
        let (size, brush_size) = if brush > 2 {
            (3u8, 4.0f32)
        } else {
            let size = brush + 1;
            (size, f32::from(size))
        };
        let size = f32::from(size);
        let duration = match action {
            crate::terrain_brush::effects::FLATTEN => (7.29f32 * size) * size,
            crate::terrain_brush::effects::SMOOTH | crate::terrain_brush::effects::REVERT => {
                (0.06f32 * size) * size
            }
            crate::terrain_brush::effects::NOISE => (0.46f32 * size) * size,
            // Raise, Lower and every action outside the pin's six (its
            // `default`, 550-551): the constant, whatever the brush.
            _ => 0.25f32,
        };
        let [west, north, height] = pose.world_position;
        // `client_OnModifyTerrain(user, pos.Z, duration, brushSize, action,
        // pos.Y, pos.X, pos.Y, pos.X, -1)` (554): the height is the host's
        // absolute Z — only the flatten brush reads it — and the point is the
        // host's own X and Y, so the handler takes the paint branch
        // (1380-1432) the Q624 fixtures prove.
        self.push_script_brush(
            owner,
            crate::terrain_brush::BrushInput {
                action,
                height,
                strength: duration,
                brush_size,
                north,
                west,
                south: north,
                east: west,
                // The handler's last argument, `-1` (554): a script brush is
                // always the point's own parcel, and the flood arm (1433-1533)
                // is unreachable from here because both corners are the host's
                // own X and Y.
                parcel_local_id: -1,
            },
        );
        gone
    }

    /// `llSetGroundTexture` (Q458): the pin's body is `LSLSystemAPI.cs`
    /// 21509-21542 at Pin10 7dbaf74dd6 — Phlox only, the function absent
    /// from the YEngine table, where a script calling it fails at compile.
    /// The estate gate (21516-21520) is
    /// `World.RegionInfo.EstateSettings.IsEstateManagerOrOwner(m_host.
    /// OwnerID)`, the estate's owner or one of its managers (EstateSettings.
    /// cs 376-379), which the parcel map's `is_estate_staff` already is —
    /// the same fold the paint branch's estate-staff arm reads. The refusal
    /// is a plain `ShoutError` (658-663): the `"Script error: "` prefix, the
    /// 1024-byte cut, DEBUG_CHANNEL, and no pause — the 15 ms `ChatSleep`
    /// belongs to `ScriptShoutError`, which this is not.
    ///
    /// The texture resolves `UUID.TryParse` first and the prim's own task
    /// inventory second (21522-21528): an item whose `Name` equals the text
    /// ordinally and whose `Type` is `AssetType.Texture` (FindInventoryItem,
    /// 19519-19527, first match in enumeration order), and the inventory
    /// path's zero answers nothing. A text that parses to the zero GUID is
    /// not that miss: it rides to the assignment, whose setter maps a zero
    /// to the corner's default (`RegionSettings.cs` 230, 238, 246, 254), so
    /// the zero-uuid text stores the default and reads back as it.
    ///
    /// The corner clamps to 0..3 (21530) onto the classic set — corner 0 is
    /// SW and `TerrainTexture1`, 1 NW, 2 SE, 3 NE — and never touches
    /// `TerrainPBR1..4`. The row's `Save()` (21539) and the sun trigger
    /// (21541) are the two tail steps this frame cannot run and the pin's
    /// viewers never feel: the store is the region's worker's to write
    /// (docs/found/Q458.md), and the trigger has no subscriber at the pin,
    /// so neither a row write nor a fan-out goes out here — the write is
    /// the frame's own settings, and the next handshake a viewer takes
    /// carries it (Q621's builder reads these four).
    pub(super) fn scene_set_ground_texture(&mut self, call: &SceneCall) -> SceneAnswer {
        let gone = SceneAnswer::Value(SceneValue::Void);
        let Some(part) = self.inventory_part(call) else {
            // `if (World == null || m_host == null) return;` (21513).
            return gone;
        };
        // The gate, against the part's owner: the estate owner or a manager,
        // the parcel map's own fold of `EstateSettings` (376-379). A frame
        // with no parcel map holds no estate, and the pin's fresh
        // `EstateSettings` answers its owner for nobody either.
        let allowed = self
            .parcels
            .as_ref()
            .is_some_and(|parcels| parcels.is_estate_staff(part.owner_id));
        if !allowed {
            return SceneAnswer::ValueDelayed {
                value: SceneValue::Void,
                sleep_ms: 0,
                shout: Some(crate::notecard::script_error_shout(
                    "llSetGroundTexture: requires estate manager permissions",
                )),
            };
        }
        let Some(texture) = call.args.texts.first() else {
            return SceneAnswer::Failed("llSetGroundTexture arrived without its texture".into());
        };
        let decoded = String::from_utf8_lossy(texture);
        // `UUID.TryParse` first (21522); the pin's grammar, the UTF-16 port
        // the animation handlers cross their key text with.
        let texture_id = match parse_openmetaverse_uuid(&decoded) {
            Some(id) => id,
            None => {
                // FindInventoryItem(texture, (int)AssetType.Texture)
                // (19523-19525): the ordinal name and the texture type, the
                // first match; `item?.AssetID ?? UUID.Zero` and the zero's
                // return (19525-19527).
                let found = part
                    .items
                    .iter()
                    .find(|item| item.name == *decoded && item.asset_type == ASSET_TYPE_TEXTURE)
                    .map(|item| item.asset_id)
                    .unwrap_or_else(Uuid::nil);
                if found.is_nil() {
                    return gone;
                }
                found
            }
        };
        let Some(&corner) = call.args.ints.first() else {
            return SceneAnswer::Failed("llSetGroundTexture arrived without its corner".into());
        };
        // `corner = Math.Clamp(corner, 0, 3)` (21530) and the switch
        // (21531-21538): 0 SW, 1 NW, 2 SE, 3 NE onto the classic set.
        let corner = corner.clamp(0, 3) as usize;
        // The property's setter maps a zero to the corner's default
        // (`RegionSettings.cs` 230, 238, 246, 254; the constants at
        // 109-112, the same four crate::settings keeps), which only the
        // parsed-zero path can reach: the inventory path returned above.
        self.terrain.textures[corner] = if texture_id.is_nil() {
            Uuid::from_u128(crate::settings::DEFAULT_TEXTURES[corner])
        } else {
            texture_id
        };
        // `ri.RegionSettings.Save()` (21539) and the sun trigger (21541):
        // the store is the region's worker's to write and the trigger has no
        // subscriber at the pin — the module doc and docs/found/Q458.md
        // record both, and nothing goes out here.
        gone
    }

    /// `llGetGroundTexture` (Q458): the pin's body is `LSLSystemAPI.cs`
    /// 22327-22343 at Pin10 7dbaf74dd6 — Phlox only: the corner clamped to
    /// 0..3 (22332) and the matching classic `TerrainTexture1..4` returned
    /// as its string (22334-22341), the zero GUID's 36-char text for a
    /// region with no world (22330). No gate and no host check: the body
    /// reads neither `m_host` nor the caller, so a gone part answers the
    /// setting like a live one, and the frame's settings always exist —
    /// the null-world answer is the settings' own state, the zero the
    /// store's load substitutes (crate::settings) already mapped.
    pub(super) fn scene_get_ground_texture(&self, call: &SceneCall) -> SceneAnswer {
        let Some(&corner) = call.args.ints.first() else {
            return SceneAnswer::Failed("llGetGroundTexture arrived without its corner".into());
        };
        let corner = corner.clamp(0, 3) as usize;
        let id = self.terrain.textures[corner];
        SceneAnswer::Value(SceneValue::Text(id.to_string().into_bytes()))
    }

    /// The loop's hook for the brushes `llModifyLand` posted (Q458): every
    /// entry the thread holds, each through [`Self::apply_modify_terrain`] —
    /// the viewer packet's own handler, so the script's brush shares its
    /// cooldown (`NextModifyTerrainTime`, 1363, 1369-1370), its lock
    /// (1371), the `IsGod` fold (1378), the per-cell `CanTerraformLand`
    /// admission and the estate-limit clamp (1424-1425) — in post order.
    /// `run` calls this right after the answered request, so a script's
    /// later scene call sees the brush the pin's synchronous
    /// `client_OnModifyTerrain` lets it see, and the map's taint rides the
    /// frame's own terrain check to the viewers as its LayerData patches.
    pub(super) fn drain_script_brushes(&mut self, mut map: Option<&mut Heightmap>) {
        // The scene's own queue, taken whole so the borrow ends before the
        // first brush runs: `apply_modify_terrain` takes `&mut self` too.
        let pending = std::mem::take(&mut self.pending_script_brushes);
        for (owner, input) in pending {
            self.apply_modify_terrain(owner, std::slice::from_ref(&input), map.as_deref_mut());
        }
    }
}
