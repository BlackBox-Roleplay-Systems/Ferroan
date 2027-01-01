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
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//     (the eight bodies 13449-13494 and 13757-13799, `TerrainInBounds`
//      13437-13446, `ShoutError` 658-663, `FindInventoryItem` 19519-19527)
//   Source/OpenSim.Region.ScriptEngine.Shared/Api/OSSL_Api.cs
//     (the YEngine faces 548-610 and 4154-4252, cited for the divergences
//      docs/found/Q519.md records)
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateManagementModule.cs
//     (setEstateTerrainBaseTexture 228-254, SetEstateTerrainTextures
//      256-328, setEstateTerrainTextureHeights 330-333,
//      SetEstateTerrainTextureHeights 686-713, sendRegionHandshakeToAll
//      205-208)
//   Source/OpenSim.Region.CoreModules/World/Terrain/TerrainModule.cs
//     (TaintTerrain 584-594)
//   Source/OpenSim.Framework/TerrainData.cs (the indexer 99-112)
//   Source/OpenSim.Framework/Util.cs (GetTimeStamp 3678-3681)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The eight `os*` terrain calls of P4.G15.3 (Q519): the two height setters,
//! the two height getters, the flush, and the three estate texture writes.
//!
//! The pin's bodies are the Phlox faces in `LSLSystemAPI.cs` — the recording
//! this row's oracle makes is the Phlox harness's — with the YEngine faces in
//! `OSSL_Api.cs` cited beside them wherever the two differ; every divergence
//! is recorded in [docs/found/Q519.md](../../../../docs/found/Q519.md). The
//! gate is the pin's `OsslGate` through [`Scene::scene_gate`], the bounds the
//! pin's `TerrainInBounds`, the permission the pin's `CanTerraformLand`
//! through [`crate::parcels::edit::can_terraform_land`] in the shape the
//! point brush's handler runs it, and the god test the pin's `IsGod` through
//! [`Scene::is_god`].
//!
//! # The heightmap seam
//!
//! The running heightmap is a local of the frame loop
//! ([`super::run`]) and a scene call holds it immutably, so the two
//! mutations the height calls make — the cell write (13454) and the flush's
//! taint ([`HeightMutation::TaintAll`]) — ride [`HeightMutation`] on the
//! scene and the frame loop applies it after the answer and before the next
//! request is answered. The same iteration means a script's next call reads
//! what this one wrote: the reply reaches the script thread inside `answer`,
//! and the frame loop drains the mutation before it receives another request,
//! so the pin's synchronous write and Ferroan's one-iteration-later write
//! answer every script observation alike. The pin's `TerrainData` indexer
//! taints the 16 m patch only when the value changed (TerrainData.cs
//! 99-112); [`Heightmap::assign_cell`](crate::height::Heightmap) is that
//! indexer.
//!
//! # The estate writes and the omitted tail steps
//!
//! The three texture writes assign the live [`TerrainSettings`] model through
//! the pin's three OSSL-path estate methods, cited per handler. Two of the
//! pin's tail steps have no Ferroan counterpart on this path and are not
//! faked: `RegionSettings.Save()` has no frame-side seam (the stored row is
//! written by the region's write worker on the viewer path), and
//! `TriggerRegionInfoChange()` is omitted on the viewer terrain path too
//! ([docs/found/Q621.md](../../../../docs/found/Q621.md)).
//! `sendRegionHandshakeToAll()` (205-208) runs through
//! [`Scene::send_region_handshake_to_all`], which the frame owns. Both
//! omissions are recorded in [docs/found/Q519.md](../../../../docs/found/Q519.md).

use std::time::{Duration, Instant};

use ferroan_diag::{Kind, REGION_TERRAIN_FLUSH_STAMPS, drop_bound};
use uuid::Uuid;

use super::*;
use crate::notecard::{list_item_string, script_error_shout};
use crate::objects::InventoryItem;
use crate::terrain_handshake::{TerrainSettings, corner_index, terrain_height};

/// `AssetType.Texture`, the inventory type the name lookup matches first
/// (13782). The enum is not in the pin's tree; the value is the one
/// [`crate::sky::ASSET_TYPE_TEXTURE`] carries, measured through
/// `tools/skywater-oracle`.
const ASSET_TYPE_TEXTURE: i32 = 0;

/// `AssetType.Material`, the type the name lookup matches when the call's
/// type is 1 (13782). The value [`crate::gltf::ASSET_TYPE_MATERIAL`]
/// carries from the pin's `Enums.cs`.
const ASSET_TYPE_MATERIAL: i32 = 57;

/// The flush throttle's window: the pin's 60 seconds (13490), measured on
/// `Util.GetTimeStamp`'s stopwatch reading (Util.cs 3678-3681), whose
/// counterpart an `Instant` is — the same reading the brush cooldown stamps
/// (`Scene::next_modify_terrain`, Q624).
const FLUSH_WINDOW: Duration = Duration::from_secs(60);

/// The stamp collection's cap: [`FLUSH_WINDOW`] seconds of concurrent
/// flushers is bounded only by the region's script count, so the collection
/// the frame keeps for the pin's per-script field carries its own bound and
/// reports through `region.terrain-flush-stamps`
/// ([docs/limits/region.terrain-flush-stamps.md](../../../../docs/limits/region.terrain-flush-stamps.md)).
/// An entry older than the window can never suppress, so every stamp prunes
/// the expired first and evicts the oldest only when the window still holds
/// the cap; an evicted session's next flush runs unthrottled, which the cap
/// makes possible and the pin — whose field dies with its script — never has
/// to face.
const FLUSH_STAMP_CAP: usize = 256;

/// One heightmap mutation a scene call answered and the frame loop has not
/// yet applied (Q519). The frame loop drains it from [`super::run`] after
/// `answer` and before the next request is answered; a region without a
/// heightmap drops it, as the pin's null `World.Heightmap` answers 0 before
/// any write (13452).
pub(super) enum HeightMutation {
    /// `World.Heightmap[x, y] = val` (13454): the cell write through
    /// `TerrainData`'s indexer, which taints the 16 m patch when the value
    /// changed (TerrainData.cs 99-112).
    Cell(i32, i32, f32),
    /// `TaintTerrain` (TerrainModule.cs 584-594): every patch tainted, so
    /// the frame's next terrain check sends the whole map to every open
    /// viewer — the `LayerData` the row's live clause names. The pin sets
    /// the per-client patch flags; Ferroan's viewer-visible taint is the
    /// map's own bits, which `terrain_check` walks.
    TaintAll,
}

impl HeightMutation {
    /// The mutation onto the frame's own map, the same thread and the same
    /// iteration the answer was made in.
    pub(super) fn apply(self, map: &mut Heightmap) {
        match self {
            // The pin's `World.Heightmap[x, y] = val` writes through
            // `TerrainChannel`'s indexer, which refuses NaN and the
            // infinities before they reach the heightmap
            // (`TerrainChannel.cs` 150-155) — the same guard the point
            // brush's `write_cell` runs (Q624) — while the body answers 1
            // whatever the indexer did (13454). A non-finite height
            // therefore changes nothing and taints nothing, and the 1 the
            // script reads is the pin's.
            Self::Cell(x, y, value) => {
                if value.is_finite() {
                    map.assign_cell(x, y, value);
                }
            }
            Self::TaintAll => map.taint_all_patches(),
        }
    }
}

impl Scene {
    /// `osSetTerrainHeight` (`LSLSystemAPI.cs` 13449-13456) and its
    /// deprecated name `osTerrainSetHeight` (13459-13466), which is the same
    /// body under its own gate and bounds-shout name: the gate first
    /// (`OsslCheck(TlHigh, function)`, 13451 and 13461), then
    /// `TerrainInBounds` (13437-13446: the DEBUG_CHANNEL shout naming the
    /// function and the 0 for a coordinate past `RegionSizeX - 1` or
    /// `RegionSizeY - 1` or below 0), then the null-heightmap 0, then
    /// `CanTerraformLand(m_host.OwnerID, new Vector3(x, y, 0))` (13453,
    /// 13463), then the cell write and the 1 (13454, 13464).
    ///
    /// The YEngine faces differ in three recorded ways (`OSSL_Api.cs`
    /// 548-575): the bounds refusal throws `OSSLError` instead of shouting
    /// and answering 0, `osTerrainSetHeight` shouts a deprecation the Phlox
    /// body does not run, and the setter's null-heightmap guard has no Phlox
    /// counterpart. The recording is the Phlox harness's, so the shout and
    /// the 0 are the behaviour ported; docs/found/Q519.md records the rest.
    pub(super) fn scene_os_set_terrain_height(
        &mut self,
        call: &SceneCall,
        map: Option<&Heightmap>,
        function: &'static str,
    ) -> SceneAnswer {
        // 13451: the gate first, the master switch and the per-function test
        // together against the nil-host caller and `NoWorld` every other
        // scene gate runs. The shipped line for `osSetTerrainHeight` is
        // `ESTATE_MANAGER,ESTATE_OWNER` (`osslDefaultEnable.ini` 197), which
        // `NoWorld` grants no token for — D229's recorded refusal — and
        // `osTerrainSetHeight` ships no line at all, so under the default
        // VeryLow its High threat is refused on both engines alike.
        if let Err(text) = self.scene_gate(ThreatLevel::High, function) {
            return SceneAnswer::Failed(text.into());
        }
        let (Some(x), Some(y), Some(val)) = (
            call.args.ints.first(),
            call.args.ints.get(1),
            call.args.floats.first(),
        ) else {
            // The generated arm checked the marker's counts before the bridge
            // ran; a call without its arguments is the shape that check
            // cannot produce.
            return SceneAnswer::Failed(
                format!("{function} arrived without its coordinates and height").into(),
            );
        };
        // 13452 and `TerrainInBounds` 13437-13446: the shout and the 0. The
        // pin reads `World.RegionInfo.RegionSizeX/Y`; the frame's extent is
        // the same 256 metres (`REGION_SIZE`), which is also the map's cell
        // count for every region the config accepts.
        if !terrain_in_bounds(*x, *y) {
            return SceneAnswer::ValueDelayed {
                value: SceneValue::Int(0),
                sleep_ms: 0,
                shout: Some(script_error_shout(&format!(
                    "{function}: Coordinate out of bounds"
                ))),
            };
        }
        // 13452's `World.Heightmap == null` half: no map, no write, the 0.
        if map.is_none() {
            return SceneAnswer::Value(SceneValue::Int(0));
        }
        // 13453: `CanTerraformLand(m_host.OwnerID, new Vector3(x, y, 0))`.
        // The pin's `PermissionsModule.CanTerraformLand` (2029-2072) with
        // `z = 0` takes the clipped-XY parcel branch, as the brush's fold
        // does; a host the store no longer holds is the pin's null host,
        // which answers the kind's zero here (the pin would fault).
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return SceneAnswer::Value(SceneValue::Int(0));
        };
        let Some(part) = self.objects.script_part(local_id) else {
            return SceneAnswer::Value(SceneValue::Int(0));
        };
        if !self.can_terraform_owner(part.owner_id, *x, *y) {
            return SceneAnswer::Value(SceneValue::Int(0));
        }
        // 13454: the cell write, through the pending mutation the frame loop
        // applies before it answers the next request (the module docs above).
        self.pending_height_mutation = Some(HeightMutation::Cell(*x, *y, *val));
        SceneAnswer::Value(SceneValue::Int(1))
    }

    /// `osGetTerrainHeight` (`LSLSystemAPI.cs` 13469-13474) and its
    /// deprecated name `osTerrainGetHeight` (13477-13482): the bare
    /// `OsslCheck()` (13471, 13479) — the master switch alone, which the
    /// generated arm runs in front — then `TerrainInBounds` under this
    /// name's shout, then the null-heightmap 0f, then `World.Heightmap[x,
    /// y]`, the raw cell through `TerrainData`'s indexer (99-112), not the
    /// interpolated `GetHeight`. The YEngine faces throw where the Phlox
    /// body shouts and answers 0f; docs/found/Q519.md records it.
    pub(super) fn scene_os_get_terrain_height(
        &self,
        call: &SceneCall,
        map: Option<&Heightmap>,
        function: &'static str,
    ) -> SceneAnswer {
        let (Some(x), Some(y)) = (call.args.ints.first(), call.args.ints.get(1)) else {
            return SceneAnswer::Failed(
                format!("{function} arrived without its coordinates").into(),
            );
        };
        if !terrain_in_bounds(*x, *y) {
            return SceneAnswer::ValueDelayed {
                value: SceneValue::Float(0.0),
                sleep_ms: 0,
                shout: Some(script_error_shout(&format!(
                    "{function}: Coordinate out of bounds"
                ))),
            };
        }
        // 13472 and 13480's `World.Heightmap == null` half: no map, the 0f.
        let Some(map) = map else {
            return SceneAnswer::Value(SceneValue::Float(0.0));
        };
        SceneAnswer::Value(SceneValue::Float(map.cell_height(*x, *y)))
    }

    /// `osTerrainFlush` (`LSLSystemAPI.cs` 13487-13494): the throttle first
    /// — `Util.GetTimeStamp()` against the per-script `m_lastOsTerrainFlush`
    /// (13484, constructed once per loaded script,
    /// `PhloxExecutionScheduler.cs` 276), and a call inside 60 seconds
    /// returns before any gate test (13490) — then the stamp (13491, before
    /// the gate, so a denied flush still stamps), then
    /// `OsslCheck(TlVeryLow, "osTerrainFlush")` (13492; the shipped line is
    /// `ESTATE_MANAGER,ESTATE_OWNER`, `osslDefaultEnable.ini` 112), then
    /// `World?.RequestModuleInterface<ITerrainModule>()?.TaintTerrain()`
    /// (13493).
    ///
    /// The throttle's effect is the taint and nothing else while a gate lets
    /// the call through — `TaintTerrain` reaches viewers, not the script — so
    /// the `flush` section holds the call's silence and the stamp state is
    /// unit-tested against injected instants below. Under a refusing gate it
    /// is script-visible after all, and the recording's `gate-reset` section
    /// carries it: the first kill stamps (13491) before the gate refuses
    /// (13492), and a reset keeps the API object the stamp lives in
    /// (`Interpreter.cs` 122-126, `LSLSystemAPI.cs` 691-696,
    /// `PhloxExecutionScheduler.cs` 841-903), so the next call inside the
    /// minute returns here and the script runs on. That is what the marker's
    /// `gate=handler` buys: a generated master-switch test in front of this
    /// handler would take no stamp on the first kill and refuse the second
    /// call where the pin returns it. docs/found/Q519.md records what the two
    /// engines' harnesses can tell apart. The taint rides the pending
    /// mutation; a region without a map drops it, and the pin's
    /// `TaintTerrain` would fault on its null heightmap, which no region
    /// reaches.
    pub(super) fn scene_os_terrain_flush(&mut self, call: &SceneCall) -> SceneAnswer {
        let now = Instant::now();
        // 13490: the throttle, before the stamp and before the gate.
        if terrain_flush_throttled(&self.terrain_flush_stamps, call.session, now) {
            return SceneAnswer::Value(SceneValue::Void);
        }
        // 13491: the stamp, which the gate below may then refuse.
        terrain_flush_stamp(&mut self.terrain_flush_stamps, call.session, now);
        // 13492: the gate.
        if let Err(text) = self.scene_gate(ThreatLevel::VeryLow, "osTerrainFlush") {
            return SceneAnswer::Failed(text.into());
        }
        // 13493: the taint, through the pending mutation.
        self.pending_height_mutation = Some(HeightMutation::TaintAll);
        SceneAnswer::Value(SceneValue::Void)
    }

    /// `osSetTerrainTexture` (`LSLSystemAPI.cs` 13757-13764): the level test
    /// and the null host first — `if (level < 0 || level > 3 || m_host ==
    /// null) return;` (13759), a silent return no gate test in front would
    /// let the script survive — then the estate module and the
    /// `UUID.TryParse` of the texture (13760-13761, both silent returns),
    /// then `if (!World.Permissions.IsGod(m_host.OwnerID)) OsslCheck(TlHigh,
    /// "osSetTerrainTexture")` (13762): the gate under the singular name and
    /// skipped entirely for a god owner, which is why the marker carries
    /// `gate=handler` and this handler runs the test at the pin's own point.
    ///
    /// The write is `setEstateTerrainBaseTexture`
    /// (`EstateManagementModule.cs` 228-254), the OSSL path: the zero-UUID
    /// return, the four cases into the classic set (the OSSL path takes no
    /// viewer flag, so the viewer method's TPBR branch at 640 is not here;
    /// docs/found/Q621.md records the split), the `default: return` before
    /// the tail, then `sendRegionHandshakeToAll()` (205-208). `Save()` and
    /// `TriggerRegionInfoChange()` are omitted; the module docs above and
    /// docs/found/Q519.md record both.
    pub(super) fn scene_os_set_terrain_texture(&mut self, call: &SceneCall) -> SceneAnswer {
        let gone = SceneAnswer::Value(SceneValue::Void);
        // 13759: the level test, silent.
        let Some(level) = call.args.ints.first() else {
            return SceneAnswer::Failed("osSetTerrainTexture arrived without its level".into());
        };
        if *level < 0 || *level > 3 {
            return gone;
        }
        // 13759's `m_host == null` half.
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return gone;
        };
        let Some(part) = self.objects.script_part(local_id) else {
            return gone;
        };
        // 13761: the parse refusal is a silent return, as the pin's
        // `!UUID.TryParse(...)` branch is. The all-zeroes text parses (the
        // pin's `UUID.TryParse` answers true for it) and the zero return is
        // the estate method's own (230-231).
        let Some(texture) = call
            .args
            .texts
            .first()
            .and_then(|text| try_parse_uuid(&String::from_utf8_lossy(text)))
        else {
            return gone;
        };
        // 13762: the gate, skipped for a god owner.
        if !self.is_god(part.owner_id)
            && let Err(text) = self.scene_gate(ThreatLevel::High, "osSetTerrainTexture")
        {
            return SceneAnswer::Failed(text.into());
        }
        // 228-254 and the tail (205-208).
        if os_set_terrain_base_texture(&mut self.terrain, *level, texture) {
            self.send_region_handshake_to_all(&self.terrain);
        }
        SceneAnswer::Value(SceneValue::Void)
    }

    /// `osSetTerrainTextures` (`LSLSystemAPI.cs` 13767-13790): the estate
    /// module and the null host (13770, silent), then the gate under the
    /// SINGULAR name, skipped for a god (13771) — `gate=handler` as its
    /// sibling's — then the four-element list test and the 0-to-2 type test,
    /// each a `ShoutError` on DEBUG_CHANNEL and a return (13772-13773), then
    /// the four-entry walk (13776-13788): `GetLSLStringItem`'s text through
    /// [`list_item_string`], the empty entry the zero UUID, the unparseable
    /// one an inventory lookup by name — the texture type first, the material
    /// type only when the call's type is 1 (13782, the Phlox `??`
    /// shape, not the YEngine face's two-type `GetInventoryItem`) — and a
    /// name the prim holds no item for the third `ShoutError` and a return.
    ///
    /// The write is `SetEstateTerrainTextures`
    /// (`EstateManagementModule.cs` 256-328) when any id is non-zero: type 2
    /// writes the classic and the PBR slot, type 1 the PBR slot, type 0 the
    /// classic slot, each only for a non-zero id, the `default: return`
    /// before the tail, then `sendRegionHandshakeToAll()`. `Save()` and
    /// `TriggerRegionInfoChange()` are omitted, as the sibling's are.
    pub(super) fn scene_os_set_terrain_textures(&mut self, call: &SceneCall) -> SceneAnswer {
        let gone = SceneAnswer::Value(SceneValue::Void);
        // 13770: the estate module (always there: the live `TerrainSettings`)
        // and the null host.
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return gone;
        };
        let Some(part) = self.objects.script_part(local_id) else {
            return gone;
        };
        // 13771: the gate under the singular name, skipped for a god.
        if !self.is_god(part.owner_id)
            && let Err(text) = self.scene_gate(ThreatLevel::High, "osSetTerrainTexture")
        {
            return SceneAnswer::Failed(text.into());
        }
        let (Some(list), Some(ltypes)) = (call.args.lists.first(), call.args.ints.first()) else {
            return SceneAnswer::Failed(
                "osSetTerrainTextures arrived without its list and type".into(),
            );
        };
        // 13772: the four-element test.
        if list.len() != 4 {
            return SceneAnswer::ValueDelayed {
                value: SceneValue::Void,
                sleep_ms: 0,
                shout: Some(script_error_shout(
                    "osSetTerrainTextures first argument is a list of keys or names that must have 4 elements",
                )),
            };
        }
        // 13773: the type test.
        if *ltypes < 0 || *ltypes > 2 {
            return SceneAnswer::ValueDelayed {
                value: SceneValue::Void,
                sleep_ms: 0,
                shout: Some(script_error_shout(
                    "osSetTerrainTextures second argument must be >=0 and <= 2",
                )),
            };
        }
        // 13776-13788: the walk. The list crossed the arena-charged scene
        // walk, against `script.scene-list-bytes` and `script.scene-list-depth`
        // like every list argument.
        let mut ids = [Uuid::nil(); 4];
        let mut has_changes = false;
        for index in 0..4 {
            let text = list_item_string(&list[index]);
            if text.is_empty() {
                // 13779: the empty entry is the zero UUID and the walk goes on.
                continue;
            }
            let name = String::from_utf8_lossy(&text);
            let id = match try_parse_uuid(&name) {
                Some(id) => id,
                None => {
                    // 13780-13785: the name lookup, the texture type first
                    // and the material type only for type 1 — the pin's
                    // `FindInventoryItem(u, Texture) ?? (ltypes == 1 ?
                    // FindInventoryItem(u, Material) : null)`.
                    let found = find_inventory_asset(&part.items, &name, ASSET_TYPE_TEXTURE)
                        .or_else(|| {
                            if *ltypes == 1 {
                                find_inventory_asset(&part.items, &name, ASSET_TYPE_MATERIAL)
                            } else {
                                None
                            }
                        });
                    let Some(asset_id) = found else {
                        return SceneAnswer::ValueDelayed {
                            value: SceneValue::Void,
                            sleep_ms: 0,
                            shout: Some(script_error_shout(&format!(
                                "Invalid key or asset type in osSetTerrainTextures texture {index}"
                            ))),
                        };
                    };
                    asset_id
                }
            };
            ids[index] = id;
            // 13787: any non-zero id sets the flag.
            if id != Uuid::nil() {
                has_changes = true;
            }
        }
        // 13789: the flag is the pin's own test in front of the estate call, so an
        // all-empty list reaches `SetEstateTerrainTextures` not at all and runs no
        // tail — the two halves of the pin's one guard, 13787 setting it and 13789
        // reading it.
        if has_changes && os_set_terrain_textures_write(&mut self.terrain, &ids, *ltypes) {
            self.send_region_handshake_to_all(&self.terrain);
        }
        SceneAnswer::Value(SceneValue::Void)
    }

    /// `osSetTerrainTextureHeight` (`LSLSystemAPI.cs` 13793-13799): the
    /// corner test and the null host first (13795, silent), then the gate
    /// every caller runs, god or not (13796 — unlike the two texture
    /// setters, which skip it for a god), then the god test that reaches the
    /// estate module (13797-13798): a non-god owner that passed the gate
    /// returns without writing.
    ///
    /// The write is `setEstateTerrainTextureHeights`
    /// (`EstateManagementModule.cs` 330-333) over
    /// `SetEstateTerrainTextureHeights` (686-713): the four corner cases
    /// assign the corner's `Elevation1` and `Elevation2` — the region's four
    /// texture-height corners, SW, NW, SE and NE, and not the heightmap —
    /// the `default: return` before the tail, then
    /// `sendRegionHandshakeToAll()`. The elevation properties clamp
    /// (`RegionSettings.cs` 286-339 over `Constants.cs` 60-61), which
    /// [`terrain_height`] is the port of. `Save()` and
    /// `TriggerRegionInfoChange()` are omitted, as the siblings' are.
    pub(super) fn scene_os_set_terrain_texture_height(&mut self, call: &SceneCall) -> SceneAnswer {
        let gone = SceneAnswer::Value(SceneValue::Void);
        let (Some(corner), Some(low), Some(high)) = (
            call.args.ints.first(),
            call.args.floats.first(),
            call.args.floats.get(1),
        ) else {
            return SceneAnswer::Failed(
                "osSetTerrainTextureHeight arrived without its corner and heights".into(),
            );
        };
        // 13795: the corner test and the null host, silent, before the gate.
        if *corner < 0 || *corner > 3 {
            return gone;
        }
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return gone;
        };
        let Some(part) = self.objects.script_part(local_id) else {
            return gone;
        };
        // 13796: the gate, which every caller runs.
        if let Err(text) = self.scene_gate(ThreatLevel::High, "osSetTerrainTextureHeight") {
            return SceneAnswer::Failed(text.into());
        }
        // 13797: the god test.
        if !self.is_god(part.owner_id) {
            return gone;
        }
        // 330-333 over 686-713, and the tail (205-208).
        if os_set_terrain_texture_heights(&mut self.terrain, *corner, *low, *high) {
            self.send_region_handshake_to_all(&self.terrain);
        }
        SceneAnswer::Value(SceneValue::Void)
    }

    /// `CanTerraformLand(m_host.OwnerID, new Vector3(x, y, 0))`
    /// (`PermissionsModule.cs` 2029-2072), the brush handler's fold
    /// (`Scene::paint_point_brush`, Q624): the estate override, the region's
    /// `BlockTerraform`, the clipped-XY parcel (the pin's `z = 0` branch) and
    /// its three grants.
    fn can_terraform_owner(&self, agent: Uuid, x: i32, y: i32) -> bool {
        let groups = self.login_groups(agent);
        let administrator = self.is_administrator(agent);
        let estate_staff = self
            .parcels
            .as_ref()
            .is_some_and(|parcels| parcels.is_estate_staff(agent));
        let block_terraform = self.region_info.settings.block_terraform;
        let parcel = self
            .parcels
            .as_ref()
            .and_then(|map| map.at_metres_clipped(x as f32, y as f32));
        crate::parcels::edit::can_terraform_land(
            agent,
            &|group| groups.get(&group).copied(),
            administrator,
            estate_staff,
            self.permission_mode,
            parcel,
            block_terraform,
        )
    }
}

/// `TerrainInBounds` (`LSLSystemAPI.cs` 13437-13446) without its shout: the
/// pin's `World == null` half has no Ferroan counterpart here (the frame runs
/// with its region), and the coordinate half reads the frame's extent, which
/// is `World.RegionInfo.RegionSizeX/Y`'s 256 for every region the config
/// accepts.
///
/// The pin tests `x > RegionSizeX - 1` (13440). `x < size_x` is the same
/// predicate for `REGION_SIZE`'s fixed 256, and it is the one written here
/// because a `- 1` on the extent would underflow if the extent were ever
/// zero, which clippy's `int_plus_one` refuses and the pin never faces.
fn terrain_in_bounds(x: i32, y: i32) -> bool {
    let (size_x, size_y) = (REGION_SIZE[0] as i32, REGION_SIZE[1] as i32);
    x >= 0 && y >= 0 && x < size_x && y < size_y
}

/// `FindInventoryItem` (`LSLSystemAPI.cs` 19519-19527): the asset id of the
/// first task inventory item whose name matches and whose asset type is the
/// one asked for. The pin reads under `InventoryLock.Read`; Ferroan's stored
/// scene is the frame thread's and the part it hands out is its own.
fn find_inventory_asset(items: &[InventoryItem], name: &str, asset_type: i32) -> Option<Uuid> {
    items
        .iter()
        .find(|item| item.name == name && item.asset_type == asset_type)
        .map(|item| item.asset_id)
}

/// `setEstateTerrainBaseTexture` (`EstateManagementModule.cs` 228-254), the
/// OSSL path's base-texture write: the zero-UUID return (230-231), the four
/// cases into the classic set (235-246) and the `default: return` (247-248),
/// all before the tail. The answer is whether the pin's `Save()`, trigger and
/// `sendRegionHandshakeToAll()` run (251-253).
///
/// The classic property's zero substitution (`RegionSettings.cs` 227-255) is
/// unreachable here: 229 already returned the zero, which is why the
/// substitution lives on the console path and not this one
/// (docs/found/Q621.md, Q727).
fn os_set_terrain_base_texture(settings: &mut TerrainSettings, level: i32, texture: Uuid) -> bool {
    if texture.is_nil() {
        return false;
    }
    let Some(index) = corner_index(level) else {
        return false;
    };
    settings.textures[index] = texture;
    true
}

/// `SetEstateTerrainTextures` (`EstateManagementModule.cs` 256-328): type 2
/// writes the classic and the PBR slot (260-281), type 1 the PBR slot
/// (283-300), type 0 the classic slot (302-319), each only for a non-zero
/// id, and the `default: return` (321-322) before the tail. The answer is
/// whether the switch named the call's type at all; the tail — `Save()`,
/// `TriggerRegionInfoChange()` and `sendRegionHandshakeToAll()` (325-327) —
/// runs only when the caller reaches this method, which the pin decides with
/// its own `hasChanges` test in front of the call (`LSLSystemAPI.cs` 13789),
/// so an all-empty list runs no tail here either.
fn os_set_terrain_textures_write(
    settings: &mut TerrainSettings,
    ids: &[Uuid; 4],
    types: i32,
) -> bool {
    match types {
        2 => {
            for index in 0..4 {
                if !ids[index].is_nil() {
                    settings.textures[index] = ids[index];
                    settings.pbr[index] = ids[index];
                }
            }
        }
        1 => {
            for index in 0..4 {
                if !ids[index].is_nil() {
                    settings.pbr[index] = ids[index];
                }
            }
        }
        0 => {
            for index in 0..4 {
                if !ids[index].is_nil() {
                    settings.textures[index] = ids[index];
                }
            }
        }
        _ => return false,
    }
    true
}

/// `setEstateTerrainTextureHeights` (`EstateManagementModule.cs` 330-333)
/// over `SetEstateTerrainTextureHeights` (686-713): the four corner cases
/// assign the corner's `Elevation1` and `Elevation2` (690-705) and the
/// `default: return` (706-707) is before the tail. The answer is whether the
/// pin's `Save()`, trigger and `sendRegionHandshakeToAll()` run (710-712).
fn os_set_terrain_texture_heights(
    settings: &mut TerrainSettings,
    corner: i32,
    low: f32,
    high: f32,
) -> bool {
    let Some(index) = corner_index(corner) else {
        return false;
    };
    settings.start_heights[index] = terrain_height(f64::from(low));
    settings.height_ranges[index] = terrain_height(f64::from(high));
    true
}

/// `m_lastOsTerrainFlush`'s throttle test (13490): the session stamped inside
/// the window suppresses the call, as the pin's field does for its one script
/// instance.
fn terrain_flush_throttled(
    stamps: &[(SessionId, Instant)],
    session: SessionId,
    now: Instant,
) -> bool {
    stamps
        .iter()
        .any(|(id, stamp)| *id == session && now.saturating_duration_since(*stamp) < FLUSH_WINDOW)
}

/// The stamp half of the throttle (13491): the expired entries pruned (only a
/// stamp inside the window can suppress), this session's own entry replaced,
/// and the cap evicting the oldest when the window still holds it —
/// `region.terrain-flush-stamps`, reported on every eviction.
fn terrain_flush_stamp(stamps: &mut Vec<(SessionId, Instant)>, session: SessionId, now: Instant) {
    stamps.retain(|(_, stamp)| now.saturating_duration_since(*stamp) < FLUSH_WINDOW);
    stamps.retain(|(id, _)| *id != session);
    if stamps.len() >= FLUSH_STAMP_CAP
        && let Some(index) = stamps
            .iter()
            .enumerate()
            .min_by_key(|(_, (_, stamp))| *stamp)
            .map(|(index, _)| index)
    {
        drop_bound(
            REGION_TERRAIN_FLUSH_STAMPS,
            Kind::Hard,
            FLUSH_STAMP_CAP as u64,
            stamps.len() as u64 + 1,
            "os-terrain-flush",
        );
        stamps.remove(index);
    }
    stamps.push((session, now));
}

#[cfg(test)]
mod tests {
    use super::*;
    // Only the test reads the patch side: the pin's 16 m
    // (`TerrainData`'s taint array), which the flush taints whole.
    use crate::height::PATCH_SIZE;

    /// The bounds test is the pin's coordinate half (13440): 0 and
    /// `REGION_SIZE - 1` are inside, −1 and `REGION_SIZE` are outside, on
    /// each axis.
    #[test]
    fn terrain_in_bounds_reads_the_pin_s_coordinate_half() {
        let last = (REGION_SIZE[0] - 1) as i32;
        assert!(terrain_in_bounds(0, 0));
        assert!(terrain_in_bounds(last, last));
        assert!(!terrain_in_bounds(-1, 0));
        assert!(!terrain_in_bounds(0, -1));
        assert!(!terrain_in_bounds(last + 1, 0));
        assert!(!terrain_in_bounds(0, last + 1));
    }

    /// The flush throttle (13490-13491): a stamp inside the window
    /// suppresses, an expired one does not, a different session never does,
    /// and the cap evicts the oldest rather than refusing the stamp.
    #[test]
    fn the_flush_throttle_stamps_per_session_and_evicts_at_the_cap() {
        let mut stamps: Vec<(SessionId, Instant)> = Vec::new();
        let start = Instant::now();
        let session = SessionId::Item(Uuid::nil());
        let other = SessionId::Item(Uuid::from_u128(7));
        // A first call is never throttled: the pin's field starts at 0 and
        // `Util.GetTimeStamp` is the stopwatch reading, far past 60.
        assert!(!terrain_flush_throttled(&stamps, session, start));
        terrain_flush_stamp(&mut stamps, session, start);
        assert_eq!(stamps.len(), 1);
        // Inside the window the session is throttled; another session is not.
        let inside = start + Duration::from_secs(59);
        assert!(terrain_flush_throttled(&stamps, session, inside));
        assert!(!terrain_flush_throttled(&stamps, other, inside));
        // Past the window the same session runs again, and the new stamp
        // replaces its own entry rather than adding one.
        let outside = start + Duration::from_secs(61);
        assert!(!terrain_flush_throttled(&stamps, session, outside));
        terrain_flush_stamp(&mut stamps, session, outside);
        assert_eq!(stamps.len(), 1);
        // The prune runs before the cap, and at `far` the three oldest of those
        // 256 stamps are outside the window: they go, 253 are left, the cap has
        // room and the new stamp lands without an eviction.
        let mut full: Vec<(SessionId, Instant)> = (0..FLUSH_STAMP_CAP)
            .map(|index| {
                (
                    SessionId::Rez(index as u64),
                    start + Duration::from_secs(index as u64),
                )
            })
            .collect();
        let fresh = SessionId::Rez(FLUSH_STAMP_CAP as u64);
        let far = outside + Duration::from_secs(1);
        terrain_flush_stamp(&mut full, fresh, far);
        assert_eq!(
            full.len(),
            FLUSH_STAMP_CAP - 2,
            "the three expired stamps pruned and the cap left alone"
        );
        assert!(
            !(0..3).any(|index| full.iter().any(|(id, _)| *id == SessionId::Rez(index))),
            "the stamps the window expired are the ones pruned"
        );
        assert!(full.iter().any(|(id, _)| *id == fresh));

        // With the window holding the cap the prune takes nothing, so the oldest
        // stamp is the one evicted and the new one still lands.
        let live = start + Duration::from_secs(FLUSH_WINDOW.as_secs() - 1);
        let mut crowded: Vec<(SessionId, Instant)> = (0..FLUSH_STAMP_CAP)
            .map(|index| (SessionId::Rez(index as u64), live))
            .collect();
        let newest = SessionId::Rez(FLUSH_STAMP_CAP as u64);
        terrain_flush_stamp(&mut crowded, newest, live);
        assert_eq!(
            crowded.len(),
            FLUSH_STAMP_CAP,
            "the cap holds and the new stamp lands"
        );
        assert!(
            !crowded.iter().any(|(id, _)| *id == SessionId::Rez(0)),
            "the oldest stamp is the one the cap evicts"
        );
        assert!(crowded.iter().any(|(id, _)| *id == newest));
    }

    /// The two mutations the height calls queue and the frame loop applies:
    /// the cell write is the pin's `TerrainData` indexer (TerrainData.cs
    /// 99-112), so the value lands and the cell's 16 m patch taints, while a
    /// non-finite height is refused by the channel before it reaches the map
    /// (`TerrainChannel.cs` 150-155) and taints nothing — the body answers 1
    /// either way (13454), so the guard is the write's and not the answer's.
    /// The flush's taint is `TaintTerrain`'s half (TerrainModule.cs 584-594):
    /// every patch, so the frame's next check walks all of them in ascending
    /// order, clears them and raises the pin's save flag.
    ///
    /// Neither half is observable in the recording. The pin's harness carries
    /// no `ITerrainModule`, so the body's `World?.RequestModuleInterface<
    /// ITerrainModule>()?.TaintTerrain()` is the null its `?.` answers and the
    /// flush section can only show the call reaching the body; the cell half's
    /// end-to-end path is the heights section's four stored-cell reads, which
    /// a frame that never drained the mutation would answer 0.0 for.
    #[test]
    fn the_height_mutations_write_the_cell_and_taint_every_patch() {
        let side = REGION_SIZE[0] as i32;
        let flat = || Heightmap::from_cells(side, side, vec![0.0; (side * side) as usize]);
        let mut map = flat();
        assert!(map.taints_are_clear(), "a fresh map carries no taint");

        // 13454: `World.Heightmap[x, y] = val` through the indexer.
        HeightMutation::Cell(10, 20, 76.5).apply(&mut map);
        assert_eq!(map.cell_height(10, 20), 76.5);
        assert!(map.is_tainted_at(10, 20));
        assert!(
            !map.is_tainted_at(200, 200),
            "only the written cell's own patch taints"
        );

        // The channel's refusal: nothing lands, nothing taints, and the 1 the
        // script reads is the pin's (13454 answers whatever the indexer did).
        HeightMutation::Cell(0, 0, f32::NAN).apply(&mut map);
        HeightMutation::Cell(1, 1, f32::INFINITY).apply(&mut map);
        assert_eq!(map.cell_height(0, 0), 0.0);
        assert_eq!(map.cell_height(1, 1), 0.0);
        assert!(!map.is_tainted_at(0, 0), "a refused height taints nothing");

        // The flush: every patch, walked and cleared in the pin's order.
        let mut flushed = flat();
        HeightMutation::TaintAll.apply(&mut flushed);
        assert!(flushed.any_patch_tainted());
        let patches = flushed.check_terrain_updates();
        let every = (side / PATCH_SIZE) * (side / PATCH_SIZE);
        assert_eq!(
            patches.len(),
            every as usize,
            "the flush sends the whole map, not one patch"
        );
        assert_eq!(patches.first(), Some(&0));
        assert!(
            patches.windows(2).all(|pair| pair[1] == pair[0] + 1),
            "the check walks the taints in ascending order"
        );
        assert!(
            !flushed.any_patch_tainted(),
            "the check clears what it walks"
        );
        assert!(
            flushed.take_terrain_tick(),
            "and raises the pin's save flag, which the flush alone did not"
        );
    }

    /// The base-texture write carries the pin's returns (228-254): the zero
    /// texture answers false and writes nothing, every corner 0 to 3 writes
    /// its own classic slot and answers true, and the PBR set is untouched —
    /// the OSSL path takes no viewer flag.
    #[test]
    fn the_base_texture_write_is_the_pin_s_switch_and_zero_return() {
        let mut settings = TerrainSettings::default();
        let fresh = TerrainSettings::default();
        let texture = Uuid::from_u128(0x519);
        // 230-231: the zero UUID returns before the assignment and the tail.
        assert!(!os_set_terrain_base_texture(&mut settings, 0, Uuid::nil()));
        assert_eq!(settings, fresh);
        // 235-246: the four cases, each its own classic slot.
        for level in 0..4 {
            assert!(os_set_terrain_base_texture(&mut settings, level, texture));
        }
        for (index, slot) in settings.textures.iter().enumerate() {
            assert_eq!(*slot, texture, "classic slot {index}");
        }
        assert_eq!(settings.pbr, fresh.pbr);
    }

    /// The four-slot write follows the type (256-328): type 2 fills both
    /// sets, type 1 the PBR set, type 0 the classic set, a zero id writes
    /// nothing, and the type the switch has no case for answers false and
    /// writes nothing.
    #[test]
    fn the_four_slot_write_follows_the_type() {
        let first = Uuid::from_u128(1);
        let second = Uuid::from_u128(2);
        let ids = [first, Uuid::nil(), second, Uuid::nil()];
        let mut settings = TerrainSettings::default();
        assert!(os_set_terrain_textures_write(&mut settings, &ids, 0));
        assert_eq!(settings.textures[0], first);
        assert_eq!(settings.textures[2], second);
        assert_eq!(settings.pbr, TerrainSettings::default().pbr);
        let mut settings = TerrainSettings::default();
        assert!(os_set_terrain_textures_write(&mut settings, &ids, 1));
        assert_eq!(settings.pbr[0], first);
        assert_eq!(settings.pbr[2], second);
        assert_eq!(settings.textures, TerrainSettings::default().textures);
        let mut settings = TerrainSettings::default();
        assert!(os_set_terrain_textures_write(&mut settings, &ids, 2));
        assert_eq!(settings.textures[0], first);
        assert_eq!(settings.pbr[0], first);
        assert_eq!(settings.textures[2], second);
        assert_eq!(settings.pbr[2], second);
        let mut settings = TerrainSettings::default();
        assert!(!os_set_terrain_textures_write(&mut settings, &ids, 3));
        assert_eq!(settings, TerrainSettings::default());
    }

    /// The corner write is the pin's clamp (686-713): `low` is Elevation1 and
    /// `high` Elevation2 of the corner, both through `terrain_height`
    /// (`RegionSettings.cs` 286-339 over `Constants.cs` 60-61), and corner 4
    /// — the `default: return` — writes nothing and answers false.
    #[test]
    fn the_texture_height_write_clamps_through_the_property() {
        let mut settings = TerrainSettings::default();
        assert!(os_set_terrain_texture_heights(&mut settings, 2, 5.0, 70.0));
        assert_eq!(settings.start_heights[2], 5.0);
        assert_eq!(settings.height_ranges[2], 70.0);
        // The property clamps to −100 and 4000, and a NaN ranks above every
        // value and answers the maximum (docs/found/Q621.md).
        assert!(os_set_terrain_texture_heights(
            &mut settings,
            0,
            f32::NAN,
            -1000.0
        ));
        assert_eq!(settings.start_heights[0], 4000.0);
        assert_eq!(settings.height_ranges[0], -100.0);
        let before = settings.clone();
        assert!(!os_set_terrain_texture_heights(&mut settings, 4, 1.0, 2.0));
        assert_eq!(settings, before);
    }

    /// The name lookup is `FindInventoryItem`'s (19519-19527): the first item
    /// whose name and asset type both match, and none for a name the prim
    /// holds no item of that type under.
    #[test]
    fn the_name_lookup_matches_name_and_type() {
        let items = vec![
            named_item("grass", ASSET_TYPE_TEXTURE, Uuid::from_u128(11)),
            named_item("grass", ASSET_TYPE_MATERIAL, Uuid::from_u128(22)),
        ];
        assert_eq!(
            find_inventory_asset(&items, "grass", ASSET_TYPE_TEXTURE),
            Some(Uuid::from_u128(11))
        );
        assert_eq!(
            find_inventory_asset(&items, "grass", ASSET_TYPE_MATERIAL),
            Some(Uuid::from_u128(22))
        );
        assert_eq!(
            find_inventory_asset(&items, "dirt", ASSET_TYPE_TEXTURE),
            None
        );
        assert_eq!(find_inventory_asset(&[], "grass", ASSET_TYPE_TEXTURE), None);
    }

    /// One task-inventory row carrying the three fields the lookup reads.
    fn named_item(name: &str, asset_type: i32, asset_id: Uuid) -> InventoryItem {
        InventoryItem {
            item_id: Uuid::nil(),
            parent_part_id: Uuid::nil(),
            asset_id,
            parent_id: Uuid::nil(),
            inv_type: 0,
            asset_type,
            name: name.to_owned(),
            description: String::new(),
            creation_date: 0,
            creator_id: String::new(),
            xml_creator_data: None,
            owner_id: Uuid::nil(),
            last_owner_id: Uuid::nil(),
            group_id: Uuid::nil(),
            next_permissions: 0,
            current_permissions: 0,
            base_permissions: 0,
            everyone_permissions: 0,
            group_permissions: 0,
            flags: 0,
            experience_id: Uuid::nil(),
            running: true,
            perms_granter: Uuid::nil(),
            perms_mask: 0,
            owner_changed: false,
        }
    }
}
