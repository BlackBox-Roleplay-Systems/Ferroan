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
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.ClientStack.LindenCaps/WebFetchInvDescModule.cs
//   Source/OpenSim.Region.ClientStack.LindenCaps/FetchLibDescModule.cs
//   Source/OpenSim.Region.ClientStack.LindenCaps/FetchInventory2Module.cs
//   Source/OpenSim.Region.ClientStack.LindenCaps/GetAssetsModule.cs
//   Source/OpenSim.Region.ClientStack.LindenCaps/BunchOfCaps/BunchOfCapsModule.cs
//   Source/OpenSim.Region.ClientStack.LindenCaps/BunchOfCaps/BunchOfCaps.cs
//   KanikaBreed/OpenSim-Tranquillity @ 40432e0f83d3802434f898a4e28687bd977d5cf5
// The five inventory-saver grants Q857 and Q896 added follow
//   Source/OpenSim.Region.ClientStack.LindenCaps/BunchOfCaps/BunchOfCaps.cs
//     (the constructor 131-160, which sets `ItemUpdatedCall` from
//      `m_Scene.CapsUpdateItemAsset` at 156 and both task-script delegates from
//      `m_Scene.CapsUpdateTaskInventoryScriptAsset` at 157-158, and
//      `RegisterInventoryServiceHandlers` 240-300)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Which capability names a region grants, following each module's Initialise
//! and RegisterCaps. The seed still returns a name only when the client asks.

use ferroan_client::{CapGrantSet, CapTarget};
use ferroan_config::Config;

use crate::config::RegionConfigError;

const SECTION: &str = "ClientStack.LindenCaps";
/// The two `[Modules]` keys the build window's two modules are loaded under.
/// `RegionModulesControllerPlugin.cs` 259 builds the key as `"Setup_" +
/// node.ID`, and `PluginRegistration.cs` 39 and 50 give the two ids.
const BUNCH_OF_CAPS_SELECTOR: &str = "Setup_BunchOfCapsModule";
const MESH_UPLOAD_FLAG_SELECTOR: &str = "Setup_MeshUploadFlagModule";

/// The names a region grants, in the order the pin's modules register them.
///
/// An `Err` is a configuration value the pin's Nini getter throws on, which
/// ends that region's startup at the pin rather than starting it without the
/// module — `MoapModule.Initialise` (66) through `RegionModulesControllerPlugin`
/// 401, `OpenSimBase` 457 and `LoadRegionsPlugin` 131, none of which catches.
/// Ferroan refuses the same start instead of granting a seed for a region the
/// pin would never have built.
pub fn cap_grants(config: &Config) -> Result<CapGrantSet, RegionConfigError> {
    let mut grants = CapGrantSet::default();
    // BunchOfCaps registers this on every region whose config exists. The
    // seed omits it unless the client lists the name.
    grants.grant("NewFileAgentInventory", CapTarget::Local);
    // BunchOfCaps.RegisterInventoryServiceHandlers (240-300) binds one
    // `SimpleOSDMapHandler` per pair, reusing a single `oreq` for both names,
    // and registers it under an agent-inventory name with `addToListener: true`
    // and under a second name with `false`. That flag suppresses the duplicate
    // listener entry, not access: the names of a pair share one handler and one
    // path, and the recording's `registration` reads that path in the
    // listener's simple-stream dictionary for all sixteen `SimpleOSDMapHandler`
    // names, and not for `NewFileAgentInventory`, which `Caps.RegisterHandler`
    // (244-246) adds as an ordinary stream handler. The whole block sits behind
    // `ItemUpdatedCall is not null` (249), and the constructor sets that
    // delegate from `m_Scene.CapsUpdateItemAsset` (156) with nothing the
    // configuration can turn off. Of the seventeen names it registers, the
    // seven that save an item in the agent's own inventory are granted here,
    // unconditionally, in the same group as the inventory upload, and with them
    // the three Q896 names that reach an object's task inventory —
    // `UpdateNotecardTaskInventory` (254), and the compile-and-start pair behind
    // `TaskScriptUpdatedCall is not null` (277) whose two delegates the
    // constructor sets from `m_Scene.CapsUpdateTaskInventoryScriptAsset`
    // (157-158), so three names and not two are that saver's — and with them the
    // category Q911 grants below for a reason that is not saving an item. Eleven
    // of the seventeen are granted and the other six belong elsewhere: the four
    // object-inventory and legacy partners (262, 266, 270, 274) share a handler
    // and a path with a name granted above, and `SetScriptEngine` (286) and
    // `CopyInventoryFromNotecard` (290-291) save nothing.
    // `UpdateAnimSetTaskInventory` is not among the seventeen: the pin comments
    // its registration out (258), so it registers nothing and there is nothing to
    // grant. `docs/found/Q857.md` records the first two of the eleven; Q929 adds
    // the gesture, settings, material and anim-set names;
    // `docs/found/Q896.md` records the three task names; Q911 adds the category,
    // which saves a folder.
    grants.grant("UpdateNotecardAgentInventory", CapTarget::Local);
    // Q896's notecard task name (254), the pin's own "// a object inv": the same
    // handler and path as the agent name above, reached through
    // `UpdateInventoryItemAsset`'s object branch and `Scene.CapsUpdateItemAsset`'s.
    grants.grant("UpdateNotecardTaskInventory", CapTarget::Local);
    grants.grant("UpdateAnimSetAgentInventory", CapTarget::Local);
    grants.grant("UpdateScriptAgent", CapTarget::Local);
    grants.grant("UpdateSettingsAgentInventory", CapTarget::Local);
    grants.grant("UpdateMaterialAgentInventory", CapTarget::Local);
    grants.grant("UpdateGestureAgentInventory", CapTarget::Local);
    // Q896's compile-and-start saver (280-281), the pair registered under one
    // handler behind `TaskScriptUpdatedCall`. `UpdateScriptTaskInventory` is the
    // pin's own "//legacy" name and is granted with its partner: a viewer that
    // sends it must be answered, and a seed that refused it would answer at the
    // listener rather than at the cap.
    grants.grant("UpdateScriptTask", CapTarget::Local);
    grants.grant("UpdateScriptTaskInventory", CapTarget::Local);
    // `CreateInventoryCategory` (Q911) is the third registration in the same
    // method to sit outside that gate: 293-294 binds it to a
    // `SimpleStreamHandler` over the module's new-cap path with no verb and no
    // configuration key of its own, so the grant is unconditional and the
    // handler checks the verb itself (`BunchOfCaps.cs` 1192-1196). The body is
    // `inventory_category_caps`; `CopyInventoryFromNotecard` (290-291), the
    // registration beside it, stays ungranted as the row above says.
    crate::inventory_category_caps::grant(&mut grants);
    // LandManagementModule.EventManagerOnRegisterCaps registers
    // RemoteParcelRequest and ParcelPropertiesUpdate on every agent's cap
    // set, independent of the client-stack section below, so both are
    // granted like the inventory upload (the pin's own registrations,
    // LandManagementModule.cs 2085 and 2087-2091).
    grants.grant("RemoteParcelRequest", CapTarget::Local);
    grants.grant("ParcelPropertiesUpdate", CapTarget::Local);
    // BunchOfCaps.RegisterRegionServiceHandlers registers DispatchRegionInfo
    // on every region's cap set (`BunchOfCaps.cs` 231-232), in the same
    // unconditional group and before the section check below.
    grants.grant("DispatchRegionInfo", CapTarget::Local);
    // The build window's three capabilities are registered by the same
    // `RegisterRegionServiceHandlers` (BunchOfCaps.cs 192-199 at Pin10) and in
    // the same group as DispatchRegionInfo: each is a `SimpleOSDMapHandler` at
    // a random path per agent, with no `[ClientStack.LindenCaps]` switch in
    // front of it. `GetObjectPhysicsData` and `GetObjectCost` read `object_ids`;
    // `ResourceCostSelected` reads `selected_roots` or `selected_prims`. Q919.
    //
    // The group is **not** unconditional, and the switch is the module selector
    // rather than a cap setting: `PluginRegistration.cs` 39 registers
    // `BunchOfCapsModule` as a non-shared region module, and
    // `RegionModulesControllerPlugin.cs` 116 asks `CheckModuleEnabled` (256-284)
    // before it adds the module at all, so `[Modules] Setup_BunchOfCapsModule =
    // disabled` leaves the module uninitialized and every name it would have
    // registered ungranted. Q919's fifth finding measured all four names still
    // granted under that setting. The selector is read through
    // [`crate::config::setup_module_enabled`], the pin's own rule and the one
    // the presence gate already uses, so `Disabled` and a class that is not the
    // module's suppress the names too.
    //
    // Only the three names this row owns are suppressed. `BunchOfCapsModule`
    // also registers the upload path, the two agent-inventory savers and
    // `DispatchRegionInfo`, which earlier rows grant from their own measurements
    // and which a row may not withdraw from under another row's selector; the
    // narrowing is recorded in `docs/found/Q919.md`.
    if crate::config::setup_module_enabled(
        config.get("Modules", BUNCH_OF_CAPS_SELECTOR),
        crate::config::BUNCH_OF_CAPS_MODULE_CLASS,
    ) {
        grants.grant(crate::object_costs::PHYSICS_DATA_CAP, CapTarget::Local);
        grants.grant(crate::object_costs::OBJECT_COST_CAP, CapTarget::Local);
        grants.grant(
            crate::object_costs::RESOURCE_COST_SELECTED_CAP,
            CapTarget::Local,
        );
    }
    // WorldMapModule.OnRegisterCaps registers MapLayer on every agent's cap set
    // at a random path (`WorldMapModule.cs` 272), in the same unconditional
    // group: it is the module's own event, not a `[ClientStack.LindenCaps]`
    // name. The grant is unconditional here because the module's enable test —
    // `[Map]`/`[Startup] WorldMapModule` equal to `WorldMap` (142-144) — is not
    // this row's, and Q645's block worker is ungated for the same reason.
    // docs/found/Q646.md records the divergence.
    grants.grant(crate::world_map::MAP_LAYER_CAP, CapTarget::Local);
    // SimulatorFeaturesModule.RegisterCaps (232-246) registers SimulatorFeatures
    // on every agent's cap set at a random path, on the region's own event and
    // with no configuration test: the `[ClientStack.LindenCaps]` key
    // `Cap_SimulatorFeatures` the shipped defaults carry (`RegionServerDefaults.ini`
    // 965, set to the empty string) has no reader anywhere in the pin's source,
    // and the module's own `Initialise` (78-89) reads `[SimulatorFeatures]` for
    // two booleans that reach the feature map and not the grant. So the name is
    // unconditional here too, in the same group as MapLayer, and the seed omits
    // it unless the client lists it.
    grants.grant(
        crate::simulator_features::SIMULATOR_FEATURES_CAP,
        CapTarget::Local,
    );
    // MoapModule registers both names on the region's own event, not through
    // `[ClientStack.LindenCaps]`, so the grant is made before the section check
    // below returns (`MoapModule.cs` 88 and 101-118).
    crate::object_media::grant(&mut grants, config)?;
    // MeshUploadFlagModule registers its one name on the region's own event
    // too (MeshUploadFlagModule.cs 73-80 and 109-119 at Pin10), so the grant
    // sits with the media grant's rather than under the section check below.
    // Its gate differs from the media module's in the default: `Enabled` starts
    // true in the constructor (55-58), `Initialise` returns without touching it
    // when `[Mesh]` is absent (62-66), and a `[Mesh]` section without the key
    // leaves it on because `GetBoolean` is handed `Enabled` as its default
    // (69). The pin's shipped configuration carries `[Mesh] AllowMeshUpload =
    // true` (RegionServerDefaults.ini 1139-1143), so a stock region grants the
    // name. Q919.
    //
    // The module selector stands in front of that read, as it stands in front of
    // the build window's three names above: `PluginRegistration.cs` 50 registers
    // `MeshUploadFlagModule`, and a disabled module is skipped at
    // `RegionModulesControllerPlugin.cs` 267 **before** `Initialise` runs, so
    // `[Mesh] AllowMeshUpload` is never read for it and its uncaught Nini
    // `ArgumentException` never reaches the start. Checking the selector first
    // is therefore not only the grant's rule but the order the pin reads them
    // in: a region configured `Setup_MeshUploadFlagModule = disabled` with a
    // malformed `[Mesh]` section starts here where the pin starts it, and does
    // not grant the name either way. Q919's fifth finding.
    if crate::config::setup_module_enabled(
        config.get("Modules", MESH_UPLOAD_FLAG_SELECTOR),
        crate::config::MESH_UPLOAD_FLAG_MODULE_CLASS,
    ) {
        crate::mesh_upload_flag::grant(&mut grants, config)?;
    }
    // ExperienceModule registers its fourteen caps from RegionLoaded's
    // OnRegisterCaps when `[Experience] Enabled` reads as the string `true`,
    // on the region's own event and independent of the `[ClientStack.LindenCaps]`
    // section below. Its `Initialise` reads `Enabled` with `GetString` and a
    // string compare, which throws nothing, so the grant returns no error the
    // way the media grant's Nini `GetBoolean` throw does.
    crate::experience_caps::grant(&mut grants, config);
    // EnvironmentModule registers EnvironmentSettings and ExtEnvironment from
    // RegionLoaded's OnRegisterCaps (352-369), on the region's own event and
    // not through the `[ClientStack.LindenCaps]` seed, so both names belong in
    // the unconditional group above the section check. The module's own gate is
    // `Initialise`'s 83: `Cap_EnvironmentSettings` exactly `localhost`, which
    // `AddRegion` (110-111) and `RegionLoaded` both return on when it is not,
    // so a region without that word subscribes to nothing and grants nothing.
    // The same key carries `ExtEnvironment` — `RegionServerDefaults.ini` 926's
    // own comment says so beside the key — and the pin registers the two names
    // together or not at all.
    crate::environment_caps::grant(&mut grants, config);
    // BunchOfCaps.OnRegisterCaps (207-211) registers GroupMemberData on every
    // agent's cap set behind `ConfigOptions.AllowCapGroupMemberData`, and that
    // flag's field initialiser (BunchOfCapsModule.cs 53) is `true`.
    // RegionLoaded's section block (137-152) reads `Cap_GroupMemberData` with a
    // `"localhost"` default and only ever *overwrites* the flag with
    // `!string.IsNullOrEmpty(url)` (143-144), so the cap is on when the section
    // is missing entirely and on when the section is there and the key is not —
    // which is every case but a key configured to the empty string. It belongs
    // above the section check below for that reason, and it is granted `Local`
    // whatever the value is: 209-210 registers on `GetNewCapPath()` and the URL
    // the section carries is never read, so an external value turns nothing into
    // a proxy and turns nothing off. `RegionServerDefaults.ini` 941 ships
    // `Cap_GroupMemberData = "localhost"` in the section at 913, so a stock
    // region grants it.
    let group_member_data = cap_setting(config, "Cap_GroupMemberData", "localhost");
    if !group_member_data.is_empty() {
        grants.grant(crate::group_member_data::CAP_NAME, CapTarget::Local);
    }
    // MaterialsModule.OnRegisterCaps registers RenderMaterials and
    // ModifyMaterialParams on every agent's cap set (230-243), at a random path
    // each, so the first belongs in this unconditional group above the section
    // check. The module's gate is `Initialise`'s (70-83, the read at 77):
    // `[Materials] enable_materials` reads as the field's own true, so a stock
    // region is on, and `AddRegion` 91-102 returns before it subscribes when
    // the key reads false. `grant` reads both keys, because `Initialise` reads
    // both before `AddRegion` tests the first.
    //
    // Only the first name is granted. `ModifyMaterialParams` is the PBR pair —
    // the shape's `RenderMaterials` entries and the `MatOvrd` overrides — whose
    // scene side is on main from Q505 and whose negotiated UDP send is Q65c3b,
    // but whose capability handler is not ported: it writes a stored prim and
    // schedules an update, and Ferroan has no path from a capability handler to
    // a stored prim yet. A grant whose handler is a refusal is a URL a viewer is
    // given and cannot use, so the name stays ungranted and
    // `docs/found/Q923.md` records it. The seed flag the name carries is
    // unaffected — `CapsFlags.PBR` is set from the name a viewer asks for, not
    // from what the region registered (`crates/ferroan-client/src/caps.rs`
    // 1013-1014, `docs/found/Q65c3b.md`) — so Q65c3b's viewer keeps its bit.
    crate::materials::grant(&mut grants, config)?;
    if !config.section_names().any(|name| name == SECTION) {
        return Ok(grants);
    }
    // EstateAccessCapModule.Initialise (EstateAccess.cs 54-68) enables the
    // cap when Cap_EstateAccess is non-empty and neither "false" (ignore
    // case) nor "0"; RegisterCaps (127-135) then registers the local
    // handler whatever the value is — unlike the asset caps below, the
    // value is never a URL here, and an external value still gets the
    // local handler. The shipped defaults carry "localhost"
    // (RegionServerDefaults.ini 924), so the cap is on in a stock region.
    let estate_access = cap_setting(config, "Cap_EstateAccess", "");
    if !estate_access.is_empty()
        && !estate_access.eq_ignore_ascii_case("false")
        && estate_access != "0"
    {
        grants.grant("EstateAccess", CapTarget::Local);
    }
    // EstateChangeInfoCapModule.Initialise (EstateChangeInfo.cs 55-64) enables
    // the module when Cap_EstateChangeInfo is exactly "localhost": ordinal and
    // case-sensitive, with neither the external-URL branch the asset caps
    // carry nor the "false"/"0" exclusions above. RegisterCaps (123-130) then
    // registers one local handler per agent under a random path. A value that
    // is not that word leaves `m_Enabled` false, and AddRegion (66-72) and
    // RegionLoaded (86-105) both return before they subscribe, so the seed
    // names no URL and a disabled cap has no handler at all.
    //
    // The shipped defaults carry the key **commented out** —
    // `;Cap_EstateChangeInfo = "localhost"  broken on viewers`
    // (RegionServerDefaults.ini 925, beside the uncommented Cap_EstateAccess
    // at 924) — so a stock region grants no EstateChangeInfo cap and the UDP
    // `estatechangeinfo` path is the one a viewer reaches.
    let estate_change_info = cap_setting(config, "Cap_EstateChangeInfo", "");
    if !estate_change_info.is_empty() && estate_change_info == "localhost" {
        grants.grant("EstateChangeInfo", CapTarget::Local);
    }
    let descendents = cap_setting(config, "Cap_FetchInventoryDescendents2", "");
    if !descendents.is_empty() {
        local_or_external(&mut grants, "FetchInventoryDescendents2", descendents);
    }
    let library_descendents = cap_setting(config, "Cap_FetchLibDescendents2", "");
    if !library_descendents.is_empty() {
        local_or_external(&mut grants, "FetchLibDescendents2", library_descendents);
    }
    // RegisterCaps calls the local helper only. The helper's external branch
    // is unreachable, so a configured external URL is not granted.
    let fetch_items = cap_setting(config, "Cap_FetchInventory2", "");
    if fetch_items == "localhost" {
        grants.grant("FetchInventory2", CapTarget::Local);
        if cap_setting(config, "Cap_FetchLib2", "localhost") == "localhost" {
            grants.grant("FetchLib2", CapTarget::Local);
        }
    }
    // UploadBakedTexture registers on its own. An empty asset section still
    // grants it, and a missing asset section returns before the texture caps.
    let baked = cap_setting(config, "Cap_UploadBakedTexture", "");
    if baked == "localhost" {
        grants.grant("UploadBakedTexture", CapTarget::Local);
    } else if !baked.trim().is_empty() {
        grants.grant("UploadBakedTexture", CapTarget::External(baked.to_owned()));
    }
    let texture = cap_setting(config, "Cap_GetTexture", "");
    let mesh = cap_setting(config, "Cap_GetMesh", "");
    let mesh2 = cap_setting(config, "Cap_GetMesh2", "");
    let asset = cap_setting(config, "Cap_GetAsset", "");
    if texture.is_empty() && mesh.is_empty() && mesh2.is_empty() && asset.is_empty() {
        return Ok(grants);
    }
    // GetTexture's external branch registers the string even when it is empty,
    // once another asset cap has enabled the module.
    if texture == "localhost" {
        grants.grant("GetTexture", CapTarget::Local);
    } else {
        grants.grant("GetTexture", CapTarget::External(texture.to_owned()));
    }
    optional_asset(&mut grants, "GetMesh", mesh);
    optional_asset(&mut grants, "GetMesh2", mesh2);
    optional_asset(&mut grants, "ViewerAsset", asset);
    Ok(grants)
}

fn cap_setting<'a>(config: &'a Config, key: &str, default: &'a str) -> &'a str {
    config.get(SECTION, key).unwrap_or(default)
}

fn local_or_external(grants: &mut CapGrantSet, name: &str, url: &str) {
    if url == "localhost" {
        grants.grant(name, CapTarget::Local);
    } else {
        grants.grant(name, CapTarget::External(url.to_owned()));
    }
}

fn optional_asset(grants: &mut CapGrantSet, name: &str, url: &str) {
    if url == "localhost" {
        grants.grant(name, CapTarget::Local);
    } else if !url.is_empty() {
        grants.grant(name, CapTarget::External(url.to_owned()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grants(text: &str) -> CapGrantSet {
        cap_grants(&Config::parse(text).unwrap()).unwrap()
    }

    #[test]
    fn a_missing_section_grants_the_unconditional_caps() {
        // BunchOfCaps' upload and region-info caps and LandManagementModule's
        // parcel-id and parcel-properties caps are registered on every region;
        // the client-stack caps are not, without the section.
        let grants = grants("[Startup]\n");
        assert!(grants.contains("NewFileAgentInventory"));
        assert!(grants.contains("RemoteParcelRequest"));
        assert!(grants.contains("ParcelPropertiesUpdate"));
        assert!(grants.contains("DispatchRegionInfo"));
        // BunchOfCaps' flag is a field initialiser of `true`, so the group panel's
        // cap is here too and not behind the section (Q762).
        assert!(grants.contains(crate::group_member_data::CAP_NAME));
        assert!(!grants.contains("FetchInventoryDescendents2"));
        assert!(!grants.contains("GetTexture"));
    }

    /// `SimulatorFeaturesModule.RegisterCaps` (232–246) registers the name on
    /// every agent's cap set at a path minted from `UUID.Random()`, on the
    /// region's own `OnRegisterCaps` event and with no configuration test, so
    /// the grant is unconditional and sits above the `[ClientStack.LindenCaps]`
    /// section check like `MapLayer`'s.
    ///
    /// The shipped defaults carry a `[ClientStack.LindenCaps]` key
    /// `Cap_SimulatorFeatures` (`RegionServerDefaults.ini` 965, set to the empty
    /// string) and it is **not** the switch: no reader of that key exists
    /// anywhere in the pin's own `Source` or `Tests`, and the module's own
    /// `Initialise` (78–89) reads `[SimulatorFeatures]`, a different section,
    /// for two booleans that reach the feature map and not the grant. This is
    /// the wiring test for that: dropping the grant call, or moving it below
    /// the section check, fails here rather than passing every other test.
    #[test]
    fn the_simulator_features_name_is_unconditional() {
        let name = crate::simulator_features::SIMULATOR_FEATURES_CAP;
        for text in [
            "[Startup]\n",
            "[Startup]\n[ClientStack.LindenCaps]\n",
            "[Startup]\n[ClientStack.LindenCaps]\nCap_SimulatorFeatures = \n",
            "[SimulatorFeatures]\nExportSupported = true\n",
        ] {
            let granted = grants(text);
            assert!(
                granted.contains(name),
                "{name} missing from {text:?}, and the pin registers it with no \
                 configuration test"
            );
        }
        // And it is granted as a local name, so the seed mints a path for it
        // when the client lists it and the request comes back to this region
        // rather than to a URL the configuration chose.
        let grants = grants("[Startup]\n");
        assert_eq!(
            grants
                .iter()
                .find(|(found, _)| *found == name)
                .map(|(_, target)| target),
            Some(&CapTarget::Local),
            "{name} must be a local grant"
        );
    }

    /// `BunchOfCaps.RegisterInventoryServiceHandlers` 250-275 registers seven
    /// agent-inventory savers, one per asset type, each under a name a viewer
    /// is given and, except for the anim-set, a second name of the same handler:
    /// 258 comments `UpdateAnimSetTaskInventory` out. Three rows grant from the
    /// block. Q857 served the notecard and the script in an agent's own
    /// inventory, Q929 adds the gesture, the environment settings, the material
    /// and the anim-set, and Q896 (P5.104a) serves the same two handlers inside
    /// an object and grants their three task names —
    /// `UpdateNotecardTaskInventory` (254, "// a object inv") and the
    /// `UpdateScriptTask` pair (280-281) behind `TaskScriptUpdatedCall`. No
    /// other partner is granted: `UpdateScriptAgentInventory`,
    /// `UpdateSettingsTaskInventory`, `UpdateMaterialTaskInventory` and
    /// `UpdateGestureTaskInventory` (262, 266, 270, 274) share a handler and a
    /// path with a name granted above, and `UpdateAnimSetTaskInventory`
    /// registers nothing at the pin. `docs/found/Q857.md` and
    /// `docs/found/Q896.md` record the split.
    #[test]
    fn the_ten_inventory_saver_names_are_granted_and_the_partners_are_not() {
        let grants = grants("[Startup]\n");
        for name in [
            "NewFileAgentInventory",
            "UpdateNotecardAgentInventory",
            "UpdateNotecardTaskInventory",
            "UpdateAnimSetAgentInventory",
            "UpdateScriptAgent",
            "UpdateSettingsAgentInventory",
            "UpdateMaterialAgentInventory",
            "UpdateGestureAgentInventory",
            "UpdateScriptTask",
            "UpdateScriptTaskInventory",
        ] {
            assert!(grants.contains(name), "{name} is not granted");
        }
        for name in [
            "UpdateScriptAgentInventory",
            "UpdateSettingsTaskInventory",
            "UpdateMaterialTaskInventory",
            "UpdateGestureTaskInventory",
        ] {
            assert!(!grants.contains(name), "{name} is granted");
        }
        // The pin comments this one out (258), so it is not among the seventeen
        // names the recording sees and a grant for it would name a cap the pin
        // never registers.
        assert!(!grants.contains("UpdateAnimSetTaskInventory"));
    }

    /// `ExperienceModule.RegisterCaps` fires on the region's own
    /// `OnRegisterCaps` event, so all fourteen names it registers — the ten
    /// read ones, `ExperiencePreferences` since Q644 and the remaining write
    /// three since Q669 — are granted without the `[ClientStack.LindenCaps]`
    /// section and are absent whenever `Initialise`'s string compare reads off.
    /// This is the wiring test for the grant call in [`cap_grants`]: dropping
    /// that call, or moving it below the section check, fails here rather than
    /// passing every other test.
    #[test]
    fn the_experience_read_caps_need_their_own_section_alone() {
        const READ: [&str; 10] = [
            "GetExperiences",
            "GetAdminExperiences",
            "GetCreatorExperiences",
            "GetExperienceInfo",
            "IsExperienceAdmin",
            "IsExperienceContributor",
            "RegionExperiences",
            "GroupExperiences",
            "FindExperienceByName",
            "ExperienceQuery",
        ];
        // Q644 grants the preferences name for the cap's GET.
        const PREFS: &str = "ExperiencePreferences";
        // The remaining write names are P5.51c (Q669), which ports `AgentExperiences`
        // GET and POST, `UpdateExperience` and `GetMetadata`.
        const WRITE: [&str; 3] = ["AgentExperiences", "UpdateExperience", "GetMetadata"];
        for text in [
            "[Startup]\n[Experience]\nEnabled = true\n",
            "[Startup]\n[ClientStack.LindenCaps]\n[Experience]\nEnabled = true\n",
        ] {
            let granted = grants(text);
            for name in READ.iter().copied().chain([PREFS]).chain(WRITE) {
                assert!(granted.contains(name), "{name} missing from {text:?}");
            }
        }
        // Every shape the pin's `GetString` compare reads off, including the
        // value a quoted config entry carries with its inner spaces.
        for text in [
            "[Startup]\n",
            "[Experience]\n",
            "[Experience]\nEnabled = false\n",
            "[Experience]\nEnabled = True\n",
            "[Experience]\nEnabled = 1\n",
            "[Experience]\nEnabled = \" true \"\n",
        ] {
            let granted = grants(text);
            for name in READ.iter().chain(WRITE.iter()).chain([PREFS].iter()) {
                assert!(!granted.contains(name), "{name} granted by {text:?}");
            }
        }
    }

    #[test]
    fn shipped_defaults_are_local_handlers() {
        let text = "\
[ClientStack.LindenCaps]
Cap_FetchInventoryDescendents2 = localhost
Cap_FetchInventory2 = localhost
Cap_FetchLibDescendents2 = localhost
Cap_FetchLib2 = localhost
Cap_GetTexture = localhost
Cap_GetMesh = localhost
Cap_GetMesh2 = localhost
Cap_GetAsset = localhost
";
        let grants = grants(text);
        for name in [
            "FetchInventoryDescendents2",
            "FetchInventory2",
            "FetchLibDescendents2",
            "FetchLib2",
            "GetTexture",
            "GetMesh",
            "GetMesh2",
            "ViewerAsset",
            "NewFileAgentInventory",
        ] {
            assert!(grants.contains(name), "{name}");
        }
    }

    #[test]
    fn an_external_fetch_inventory2_url_is_not_registered() {
        let grants = grants(
            "[ClientStack.LindenCaps]\nCap_FetchInventory2 = http://assets.example/inv\nCap_FetchLib2 = localhost\n",
        );
        assert!(!grants.contains("FetchInventory2"));
        assert!(!grants.contains("FetchLib2"));
    }

    #[test]
    fn fetch_lib2_waits_for_fetch_inventory2() {
        let grants = grants("[ClientStack.LindenCaps]\nCap_FetchLib2 = localhost\n");
        assert!(!grants.contains("FetchLib2"));
    }

    #[test]
    fn an_empty_get_texture_is_registered_when_another_asset_cap_enables_the_module() {
        let grants = grants("[ClientStack.LindenCaps]\nCap_GetMesh = localhost\n");
        assert!(grants.contains("GetMesh"));
        assert!(grants.contains("GetTexture"));
        assert!(!grants.contains("ViewerAsset"));
    }

    fn baked_target(text: &str) -> Option<CapTarget> {
        grants(text)
            .iter()
            .find(|(name, _)| *name == "UploadBakedTexture")
            .map(|(_, target)| target.clone())
    }

    fn estate_access_target(text: &str) -> Option<CapTarget> {
        grants(text)
            .iter()
            .find(|(name, _)| *name == "EstateAccess")
            .map(|(_, target)| target.clone())
    }

    /// `RegisterCaps` at the pin for each `Cap_EstateAccess` value
    /// (`fixtures/estate-access/cases.json`, `registration` rows). The pin's
    /// final registration is the row's `module_enabled_after_region_loaded`
    /// with its estate module present; the value itself never reaches the URL
    /// — every registered row is the local handler on a random path
    /// (`path_is_uuid`), an external value included.
    #[test]
    fn estate_access_grants_follow_the_pinned_registration() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/estate-access/cases.json"
        );
        let document: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let rows = document["registration"].as_array().unwrap();
        assert_eq!(rows.len(), 12);
        for row in rows {
            let label = row["label"].as_str().unwrap();
            // `RegionLoaded` (EstateAccess.cs 90-109) stood the module down
            // because this harness scene has no estate module; a running
            // region always has one, and the policy grants from the config
            // alone (docs/found/Q718.md).
            if label == "no-estate-module" {
                continue;
            }
            let config = row["config"].as_str().unwrap();
            let text = match row["setting_read"].as_str() {
                // The value the pin read, from the shipped defaults file or
                // the section line alike; the empty one is the missing key
                // the ini read answers with.
                Some(value) => {
                    format!("[ClientStack.LindenCaps]\nCap_EstateAccess = \"{value}\"\n")
                }
                None if config.contains("without Cap_EstateAccess") => {
                    "[ClientStack.LindenCaps]\n".to_owned()
                }
                None => "[Startup]\n".to_owned(),
            };
            let granted = row["granted"].as_array().unwrap();
            let expected = if row["module_enabled_after_region_loaded"].as_bool().unwrap()
                && row["estate_module"].as_bool().unwrap()
            {
                assert_eq!(granted.len(), 1, "{label}");
                assert_eq!(granted[0]["name"].as_str().unwrap(), "EstateAccess");
                assert!(granted[0]["path_is_uuid"].as_bool().unwrap(), "{label}");
                assert!(
                    granted[0]["listener_has_path"].as_bool().unwrap(),
                    "{label}"
                );
                Some(CapTarget::Local)
            } else {
                assert!(granted.is_empty(), "{label}");
                None
            };
            assert_eq!(estate_access_target(&text), expected, "{label}");
        }
    }

    /// The shipped defaults carry the setting (`RegionServerDefaults.ini`
    /// 924), so a stock region registers the cap.
    #[test]
    fn the_shipped_default_grants_the_cap() {
        let text = "[ClientStack.LindenCaps]\nCap_EstateAccess = \"localhost\"\n";
        assert_eq!(estate_access_target(text), Some(CapTarget::Local));
    }

    fn estate_change_target(text: &str) -> Option<CapTarget> {
        grants(text)
            .iter()
            .find(|(name, _)| *name == "EstateChangeInfo")
            .map(|(_, target)| target.clone())
    }

    /// `RegisterCaps` at the pin for each `Cap_EstateChangeInfo` value
    /// (`fixtures/region-write/cases/estatechangecap.txt`, the
    /// `estatechangecap registration` rows, generated by
    /// `cargo xtask region-write generate`). The pin's final registration is
    /// the row's `enabled_after_region_loaded` with its estate module present,
    /// and the compare at EstateChangeInfo.cs 62 is ordinal: `LOCALHOST` and
    /// `" localhost"` both leave the module disabled, where `Cap_EstateAccess`
    /// above is case-insensitive and takes any non-empty value that is neither
    /// `"false"` nor `"0"`.
    #[test]
    fn estate_change_info_grants_follow_the_pinned_registration() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/region-write/cases/estatechangecap.txt"
        );
        let recorded =
            std::fs::read_to_string(path).unwrap_or_else(|error| panic!("the fixture: {error}"));
        let rows: Vec<&str> = recorded
            .lines()
            .filter(|line| line.starts_with("estatechangecap registration "))
            .collect();
        assert_eq!(rows.len(), 11, "one row per registration shape");
        for row in rows {
            let rest = row
                .strip_prefix("estatechangecap registration ")
                .and_then(|tail| tail.split(" -> ").nth(1))
                .unwrap_or_else(|| panic!("the row carries no answer: {row}"));
            let label = row
                .strip_prefix("estatechangecap registration ")
                .and_then(|tail| tail.split(" -> ").next())
                .unwrap();
            let field = |from: &str, to: &str| -> String {
                let start = rest
                    .find(from)
                    .unwrap_or_else(|| panic!("{label}: the row carries no `{from}`: {row}"))
                    + from.len();
                let tail = &rest[start..];
                if to.is_empty() {
                    // An empty `to` reads to the end of the row, which is where
                    // `granted=` sits: `find("")` answers 0 and would read the
                    // field as empty in silence.
                    return tail.to_owned();
                }
                let end = tail
                    .find(to)
                    .unwrap_or_else(|| panic!("{label}: no `{to}` after `{from}`: {row}"));
                tail[..end].to_owned()
            };
            // `RegionLoaded` (EstateChangeInfo.cs 97-102) stood the module down
            // because this harness scene has no estate module; a running region
            // always has one, and the policy grants from the config alone, as
            // the `EstateAccess` row above does for the same reason
            // (docs/found/Q718.md).
            if label == "no-estate-module" {
                continue;
            }
            let enabled = field("enabled_after_region_loaded=", " ");
            let granted = field("granted=", "");
            let setting = field("setting=", " enabled=");
            // The value the pin read, from the shipped defaults file or the
            // section line alike. `<null>` is the missing section, where the
            // pin's `config` was null and `Initialise` returned at 58-59.
            let text = if setting == "<null>" {
                "[Startup]\n".to_owned()
            } else {
                format!("[ClientStack.LindenCaps]\nCap_EstateChangeInfo = \"{setting}\"\n")
            };
            let expected = if enabled == "True" && granted != "none" {
                assert!(
                    granted.starts_with("path_is_uuid=True listener_has_path=True"),
                    "{label}: {granted}"
                );
                Some(CapTarget::Local)
            } else {
                assert_eq!(granted, "none", "{label}");
                None
            };
            assert_eq!(estate_change_target(&text), expected, "{label}");
        }
    }

    /// The shipped defaults carry the key **commented out**
    /// (`RegionServerDefaults.ini` 925, `;Cap_EstateChangeInfo = "localhost"
    /// broken on viewers`), so a stock region grants no URL and the UDP
    /// `estatechangeinfo` path is the one a viewer reaches. The row above reads
    /// that file through the pin's own Nini; this is the same claim on the
    /// policy side, and it is the one difference from `EstateAccess`, whose key
    /// is live at 924.
    #[test]
    fn the_shipped_default_grants_no_estate_change_info_cap() {
        assert_eq!(
            estate_change_target("[ClientStack.LindenCaps]\n"),
            None,
            "the section without the key"
        );
        assert_eq!(
            estate_change_target("[Startup]\n"),
            None,
            "no section at all"
        );
        assert_eq!(
            estate_change_target(
                "[ClientStack.LindenCaps]\nCap_EstateChangeInfo = \"localhost\"\n"
            ),
            Some(CapTarget::Local),
            "the word the gate compares against"
        );
    }

    fn group_member_data_target(text: &str) -> Option<CapTarget> {
        grants(text)
            .iter()
            .find(|(name, _)| *name == crate::group_member_data::CAP_NAME)
            .map(|(_, target)| target.clone())
    }

    /// `BunchOfCaps.OnRegisterCaps` 207-211 for each `Cap_GroupMemberData`
    /// value. Two shapes decide the grant and both are the module's rather than
    /// the section's: `AllowCapGroupMemberData` is a field initialiser of `true`
    /// (BunchOfCapsModule.cs 53) that the section block only overwrites
    /// (143-144), so a region with no `[ClientStack.LindenCaps]` section at all
    /// still grants the cap; and the overwrite tests non-emptiness alone, so
    /// `"false"` and `"0"` grant where `Cap_EstateAccess` above refuses them.
    /// The value is never a URL at the registration either — 209-210 registers
    /// on `GetNewCapPath()` — so an external value grants the local handler and
    /// not an `External` target. The first case is the wiring test: moving the
    /// grant below the section check at [`cap_grants`] fails it alone.
    #[test]
    fn group_member_data_grants_follow_the_pinned_flag() {
        assert_eq!(
            group_member_data_target("[Startup]\n"),
            Some(CapTarget::Local),
            "no section at all leaves the field initialiser's true"
        );
        for text in [
            "[ClientStack.LindenCaps]\n",
            "[ClientStack.LindenCaps]\nCap_GetTexture = localhost\n",
            "[ClientStack.LindenCaps]\nCap_GroupMemberData = \"localhost\"\n",
            "[ClientStack.LindenCaps]\nCap_GroupMemberData = localhost\n",
            "[ClientStack.LindenCaps]\nCap_GroupMemberData = \"false\"\n",
            "[ClientStack.LindenCaps]\nCap_GroupMemberData = \"0\"\n",
            "[ClientStack.LindenCaps]\nCap_GroupMemberData = http://groups.example/caps\n",
        ] {
            assert_eq!(
                group_member_data_target(text),
                Some(CapTarget::Local),
                "{text:?}"
            );
        }
        assert_eq!(
            group_member_data_target("[ClientStack.LindenCaps]\nCap_GroupMemberData =\n"),
            None,
            "the empty value 143-144 reads as off"
        );
        assert_eq!(
            group_member_data_target("[ClientStack.LindenCaps]\nCap_GroupMemberData = \"\"\n"),
            None,
            "the empty value quoted, as RegionServerDefaults.ini writes it"
        );
        // The other four flags the same block reads at 140-151 are not this
        // item's, and none of them is granted here.
        let grants = grants("[ClientStack.LindenCaps]\n");
        for name in [
            "HomeLocation",
            "GroupAPIv1",
            "LandResources",
            "AttachmentResources",
        ] {
            assert!(!grants.contains(name), "{name}");
        }
    }

    /// `RegisterCaps` at the pin for each `Cap_UploadBakedTexture` value
    /// (`fixtures/viewer-bakes/cases.json`, `upload.registration`).
    #[test]
    fn baked_upload_grants_follow_the_pinned_registration() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/viewer-bakes/cases.json"
        );
        let document: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let rows = document["upload"]["registration"].as_array().unwrap();
        assert_eq!(rows.len(), 4);
        for row in rows {
            let setting = row["setting"].as_str().unwrap();
            let text =
                format!("[ClientStack.LindenCaps]\nCap_UploadBakedTexture = \"{setting}\"\n");
            let expected = if row["local"].as_bool().unwrap() {
                assert!(row["local_path_is_uuid"].as_bool().unwrap());
                assert!(row["listener_has_path"].as_bool().unwrap());
                Some(CapTarget::Local)
            } else {
                row["external"]
                    .as_str()
                    .map(|url| CapTarget::External(url.to_owned()))
            };
            assert_eq!(baked_target(&text), expected, "{setting:?}");
        }
    }

    /// The seventeen names `BunchOfCaps.RegisterInventoryServiceHandlers`
    /// registers at the pin (`fixtures/viewer-bakes/cases.json`,
    /// `saved_item_asset.registration`), and of those the eleven the shipped
    /// configuration grants: the upload path Q857 followed, the two agent
    /// savers it adds, the four Q929 adds for the gesture, the environment
    /// settings, the material and the anim-set, the three task names Q896
    /// (P5.104a) adds, and the `CreateInventoryCategory` Q911 grants though it
    /// saves a folder and not an item. The six that no shipped configuration
    /// asks for stay ungranted, the assertion below naming how many.
    /// `UpdateAnimSetTaskInventory` is not among the seventeen, its registration
    /// being commented out at the pin (258).
    #[test]
    fn the_saved_item_registration_seventeen_names_and_eleven_granted() {
        let document: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../fixtures/viewer-bakes/cases.json"
            ))
            .unwrap(),
        )
        .unwrap();
        let rows = document["saved_item_asset"]["registration"]
            .as_array()
            .unwrap();
        assert_eq!(rows.len(), 17, "every name the pin registers");
        let saved = grants("[Startup]\n");
        let mut granted = Vec::new();
        for row in rows {
            let name = row["name"].as_str().unwrap();
            // Every name but `NewFileAgentInventory` has its path in the
            // listener's simple-stream dictionary, `addToListener: false`
            // suppressing only the duplicate entry of a pair; that one goes
            // through `Caps.RegisterHandler` (244-246), whose indexer adds an
            // ordinary stream handler, and so is not in that dictionary. The
            // sixteen are the block's fifteen `SimpleOSDMapHandler` names plus
            // `CreateInventoryCategory` (293-294), a `SimpleStreamHandler`.
            assert_eq!(
                row["listener_has_path"].as_bool().unwrap(),
                name != "NewFileAgentInventory",
                "{name}"
            );
            if saved.contains(name) {
                granted.push(name.to_owned());
            }
        }
        assert_eq!(
            granted,
            vec![
                "NewFileAgentInventory",
                "UpdateNotecardAgentInventory",
                "UpdateNotecardTaskInventory",
                "UpdateAnimSetAgentInventory",
                "UpdateScriptAgent",
                "UpdateSettingsAgentInventory",
                "UpdateMaterialAgentInventory",
                "UpdateGestureAgentInventory",
                "UpdateScriptTask",
                "UpdateScriptTaskInventory",
                "CreateInventoryCategory"
            ],
            "in the pin's own registration order, which is not the order the \
             items were added in: by provenance the upload path granted \
             before this row, the two savers Q857 adds, the four Q929 adds, \
             the three task names Q896 adds and the category Q911 grants last \
             at 293-294, and none of the other six"
        );
    }

    #[test]
    fn localhost_baked_upload_is_a_local_handler_without_asset_caps() {
        let text = "[ClientStack.LindenCaps]\nCap_UploadBakedTexture = localhost\n";
        assert_eq!(baked_target(text), Some(CapTarget::Local));
        assert!(!grants(text).contains("GetTexture"));
    }

    #[test]
    fn an_external_baked_upload_keeps_the_raw_url() {
        assert_eq!(
            baked_target(
                "[ClientStack.LindenCaps]\nCap_UploadBakedTexture = http://bakes.example/up\n"
            ),
            Some(CapTarget::External("http://bakes.example/up".to_owned()))
        );
    }

    #[test]
    fn a_padded_localhost_baked_upload_is_external() {
        assert_eq!(
            baked_target("[ClientStack.LindenCaps]\nCap_UploadBakedTexture = \" localhost\"\n"),
            Some(CapTarget::External(" localhost".to_owned()))
        );
    }

    /// Q919's fifth finding, on the pin's own rule. `PluginRegistration.cs` 39
    /// and 50 register the two modules as non-shared region modules and
    /// `RegionModulesControllerPlugin.cs` 116 asks `CheckModuleEnabled` (256-284)
    /// before adding either, so a `disabled` selector leaves the module
    /// uninitialized and the names it would have registered ungranted.
    ///
    /// Each setting suppresses **only** the names its own module owns: the three
    /// build-window capabilities belong to `BunchOfCapsModule` and the mesh flag
    /// to `MeshUploadFlagModule`, and neither withdrawal reaches the other's
    /// names or the earlier rows' names in the same unconditional group. The
    /// selector takes the pin's whole rule through
    /// [`crate::config::setup_module_enabled`], so `Disabled` — which is not the
    /// one word — and a class that is not the module's suppress the names too,
    /// while an empty class and the module's own full type name do not.
    #[test]
    fn a_disabled_build_window_module_suppresses_only_its_own_names() {
        const BUNCH_CLASS: &str = "OpenSim.Region.ClientStack.LindenCaps.BunchOfCapsModule";
        const MESH_CLASS: &str = "OpenSim.Region.ClientStack.LindenCaps.MeshUploadFlagModule";
        /// The four names Q919 adds, in the order the policy grants them.
        const ALL: [&str; 4] = [
            crate::object_costs::PHYSICS_DATA_CAP,
            crate::object_costs::OBJECT_COST_CAP,
            crate::object_costs::RESOURCE_COST_SELECTED_CAP,
            crate::mesh_upload_flag::MESH_UPLOAD_FLAG_CAP,
        ];

        let stock = grants("[Startup]\n");
        for name in ALL {
            assert!(stock.contains(name), "{name} missing from a stock region");
        }

        // The review's two measurements, each on its own: all four names stayed
        // granted under both settings, which is the finding.
        for (text, withdrawn) in [
            ("[Modules]\nSetup_BunchOfCapsModule = disabled\n", &ALL[..3]),
            (
                "[Modules]\nSetup_MeshUploadFlagModule = disabled\n",
                &ALL[3..],
            ),
        ] {
            let granted = grants(text);
            for name in ALL {
                assert_eq!(
                    granted.contains(name),
                    !withdrawn.contains(&name),
                    "{name} under {text:?}: the pin leaves the module \
                     uninitialized, so its names are ungranted"
                );
            }
            // The names another module or an earlier row registers stay
            // granted: this withdrawal is Q919's and no wider.
            for name in ["NewFileAgentInventory", "DispatchRegionInfo"] {
                assert!(granted.contains(name), "{name} under {text:?}");
            }
        }

        // The pin's whole selector rule and not only the one word: `Disabled`
        // is not `disabled`, so it falls to the class branch at 271-280, which
        // refuses it as a class that is not the module's. An empty class and the
        // module's own full type name load it; any other class does not.
        for (value, loaded) in [
            ("disabled".to_owned(), false),
            ("Disabled".to_owned(), false),
            ("9000/".to_owned(), true),
            ("9000/SomeOther.Module".to_owned(), false),
            (format!("9000/{BUNCH_CLASS}"), true),
            (BUNCH_CLASS.to_owned(), true),
        ] {
            let text = format!("[Modules]\nSetup_BunchOfCapsModule = {value}\n");
            assert_eq!(
                grants(&text).contains(crate::object_costs::OBJECT_COST_CAP),
                loaded,
                "Setup_BunchOfCapsModule = {value:?}"
            );
        }
        for (value, loaded) in [
            ("disabled".to_owned(), false),
            ("Disabled".to_owned(), false),
            (format!("9000/{MESH_CLASS}"), true),
            (MESH_CLASS.to_owned(), true),
            (
                "OpenSim.Region.ClientStack.LindenCaps.OtherModule".to_owned(),
                false,
            ),
        ] {
            let text = format!("[Modules]\nSetup_MeshUploadFlagModule = {value}\n");
            assert_eq!(
                grants(&text).contains(ALL[3]),
                loaded,
                "Setup_MeshUploadFlagModule = {value:?}"
            );
        }
    }

    /// The selector is read **before** the disabled module's configuration,
    /// because the pin skips the module at `RegionModulesControllerPlugin.cs`
    /// 267 and `MeshUploadFlagModule.Initialise` never runs. A malformed
    /// `[Mesh] AllowMeshUpload` is the Nini `ArgumentException` the pin's own
    /// uncaught throw makes end startup (`fixtures/viewer-bakes/cases.json`,
    /// `mesh_upload_flag`'s `yes` configuration, which the oracle's README
    /// records as refused by Nini and caught by no `try` in the controller); a
    /// region that does not load the module must not read that value at all, so
    /// it starts here and grants nothing.
    #[test]
    fn a_disabled_mesh_module_does_not_read_the_mesh_section() {
        let text = "[Modules]\nSetup_MeshUploadFlagModule = disabled\n\
                    [Mesh]\nAllowMeshUpload = yes\n";
        let granted = cap_grants(&Config::parse(text).unwrap())
            .unwrap_or_else(|error| panic!("a disabled module reads no [Mesh]: {error}"));
        assert!(!granted.contains(crate::mesh_upload_flag::MESH_UPLOAD_FLAG_CAP));
        // The control: the same `[Mesh]` section under a module that loads is
        // the pin's start-ending throw, and the grant policy reports it.
        let loaded = "[Startup]\n[Mesh]\nAllowMeshUpload = yes\n";
        assert!(cap_grants(&Config::parse(loaded).unwrap()).is_err());
    }

    #[test]
    fn whitespace_or_empty_baked_upload_is_not_granted() {
        for text in [
            "[ClientStack.LindenCaps]\nCap_UploadBakedTexture = \"   \"\n",
            "[ClientStack.LindenCaps]\nCap_UploadBakedTexture =\n",
            "[ClientStack.LindenCaps]\n",
        ] {
            let grants = grants(text);
            assert!(
                !grants.contains("UploadBakedTexture"),
                "{text:?} granted {}",
                grants
                    .iter()
                    .map(|(name, _)| name)
                    .collect::<Vec<_>>()
                    .join(",")
            );
        }
    }
}
