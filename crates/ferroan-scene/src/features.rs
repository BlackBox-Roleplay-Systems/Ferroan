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
//   Source/OpenSim.Region.ClientStack.LindenCaps/SimulatorFeaturesModule.cs
//     (`Initialise` 78–89, `AddFeature` 248–252, `AddOpenSimExtraFeature`
//      254–268, `RemoveFeature` 270–274, `TryGetFeature` 276–280,
//      `TryGetOpenSimExtraFeature` 282–291, `OpenSimExtraFeatureContains`
//      292–300, `GetFeatures` 302–306, `DeepCopy` 308–316)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's simulator features: `SimulatorFeaturesModule`'s `m_features`
//! map, the methods that read and write it, and the default set
//! `Initialise` fills (Q709 wrote the three `OpenSimExtras` methods, Q918 the
//! rest).
//!
//! The pin stores an `OSDMap`, whose values are `OSD`; the typing here is
//! [`Llsd`], the workspace's own LLSD tree, so a value keeps the variant the
//! pin's implicit conversions give it and [`ferroan_llsd::to_xml`] writes the
//! document the capability answers. The lock the pin takes around `m_features`
//! (174, 250, 256, 272, 278, 285, 294, 304) is the caller's: the region holds
//! the whole store behind one `Mutex` on its simulation state.
//!
//! Three parts of the pin's module are not here. `RegisterCaps` (232–246) and
//! `HandleSimulatorFeaturesRequest` (318–358) are the capability itself and
//! live in `crates/ferroan-region/src/simulator_features.rs`. The script-syntax
//! leg — `ReadScriptSyntax` (450–493), the `LSLSyntaxId` feature (184–185) and
//! the `LSLSyntax` cap (241–245) — is the phase 6 plan's question 11 and waits
//! for a later block, so `m_doScriptSyntax` is not read here and no key this
//! module writes carries it. `GetGridExtraFeatures` (378–440) reads
//! `scene.GridService.GetExtraFeatures()` into `SceneGridInfo`; Ferroan's region
//! holds no `SceneGridInfo` and does not read a grid's extra features
//! (docs/found/Q709.md), so the grid's keys reach this map only through a
//! module that publishes them, as `currency-base-uri` does.

use ferroan_llsd::{Llsd, Map};
use ferroan_services::login::startup::DEFAULT_MAX_AGENT_GROUPS;

use crate::attachments::MAX_AGENT_ATTACHMENTS;
use crate::estate::{ESTATE_ACCESS_LIMIT, MAX_ESTATE_MANAGERS};
use crate::frame::{MAX_HEIGHT, MIN_HEIGHT};
use crate::settings::{MAX_TERRAIN, MIN_TERRAIN};

/// `Constants.MaxProfilePicks` (`Constants.cs` 41), 20, and the count
/// `crates/ferroan-client/src/circuit_profiles.rs` cuts a profile-pick packet
/// to (its own `MAX_PROFILE_PICKS`, 142). Stated here as a literal and not as
/// a reference because `ferroan-scene` does not depend on `ferroan-client`, and
/// adding that dependency — or widening a private constant in it — for one
/// integer is not this row's. **The two are not tied by any test**: a change to
/// the client's cut leaves this literal green, and the gap is named in
/// `crates/ferroan-scene/entries/features-simulator-features.md`.
const MAX_PROFILE_PICKS: i32 = 20;

/// `m_features["OpenSimExtras"]` (215, 228, 259–265): the key every extra
/// feature lands under.
pub const OPEN_SIM_EXTRAS: &str = "OpenSimExtras";

/// `[SimulatorFeatures]` as `Initialise` (78–89) reads it.
///
/// The pin reads two keys and this carries the one whose value reaches the
/// map: `ExportSupported` (83), whose field initialiser is `false` and whose
/// only effect is the extra feature at 225–226. `ScriptSyntax` (84) belongs to
/// the script-syntax leg the module doc above names as another row's, so it is
/// not read here and a region that sets it gets the same answer as one that
/// does not.
///
/// nini's `GetBoolean` throws on a value that is not one of its own spellings,
/// and at the pin nothing catches the throw before the region's load ends, so
/// the read is a `Result` like the region's other config reads and a bad value
/// stops startup rather than answering `false`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SimulatorFeaturesConfig {
    /// `ExportSupported` (83), default `false`.
    pub export_supported: bool,
}

/// The region's simulator features: `SimulatorFeaturesModule`'s `m_features`.
///
/// Entries keep insertion order, which is [`Map`]'s own order and not the
/// pin's: `OSDMap` is a .NET dictionary whose enumeration order is not
/// promised, and what the pin writes is recorded by
/// `tools/simulator-features-oracle` beside the bytes Ferroan answers. A key
/// written twice takes the later value and keeps the earlier position, which is
/// what a .NET dictionary indexer assignment does.
///
/// The map carries **no bound and no limit id**, which is the pin's own shape
/// and not an omission: `AddFeature` (248–252) and `AddOpenSimExtraFeature`
/// (254–268) both write under the lock with no count check, and nothing in the
/// file caps a map. No size here comes from outside either — every writer is
/// region code, the one production caller being `publish_currency_base_uri` in
/// `crates/ferroan-region/src/currency.rs`, which inserts the single fixed key
/// `currency-base-uri` holding the region's own configured server URI, a value
/// `config.rs` has already validated and bounded as a URI. A cap would refuse
/// an insertion the pin accepts, so the row that lets a grid's reply reach this
/// map is the row that has to bound it and list the cap in `docs/LIMITS.md`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SimulatorFeatures {
    features: Map,
}

impl SimulatorFeatures {
    /// An empty map, as `SimulatorFeaturesModule` starts before its
    /// constructor's defaults and any module's `RegionLoaded` run.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// `AddDefaultFeatures` (172–230), in the pin's own order, reached the way
    /// the pin reaches it — from `Initialise` (88), after `[SimulatorFeatures]`
    /// has been read (78–87).
    ///
    /// The pin hardcodes twenty keys here and carries a `TODO` above its body
    /// saying they "should be added from other modules rather than hardcoded"
    /// (168–171). This port states a key only where Ferroan's region carries
    /// what the key names, which is the row's own instruction and the reason the
    /// document Ferroan answers is not the pin's byte for byte. A key stated
    /// `true` is a promise the region has to keep, and a viewer that reads a key
    /// Ferroan omits offers that feature to nobody rather than failing an agent
    /// who was told it was there.
    ///
    /// Nothing at the pin reads any omitted key back. A search of the pin's own
    /// `Source` for `MeshRezEnabled`, `MeshUploadEnabled`, `MeshXferEnabled`,
    /// `MirrorsEnabled`, `PhysicsMaterialsEnabled`, `BakesOnMeshEnabled`,
    /// `AvatarSkeleton`, `AnimationSet` and `MaxTextureResolution` finds each
    /// only where this method writes it, so they are advertisements to the
    /// viewer and not switches in the region, and the test applied here is
    /// whether Ferroan's region carries the code the advertisement promises.
    /// What the promise is reads off the advertisement's own operation and not
    /// off a type of the same name elsewhere in the tree: `AnimationSet` (218)
    /// names an upload the region refuses, and the key is omitted below on that
    /// reading rather than on the scene's `AnimationSet` struct.
    /// The full table, key by key with its evidence, is in
    /// `crates/ferroan-scene/entries/features-simulator-features.md`.
    ///
    /// `LSLSyntaxId` (184–185) is not considered at all: it belongs to the
    /// script-syntax leg — `ReadScriptSyntax` (450–493) and the `LSLSyntax` cap
    /// (241–245) — which is the phase 6 plan's question 11, so `m_doScriptSyntax`
    /// is not read and the key never appears.
    pub fn add_default_features(&mut self, config: &SimulatorFeaturesConfig) {
        // `AnimatedObjects` (176–180), a map of `AnimatedObjectMaxTris` 150000
        // over `MaxAgentAnimatedObjectAttachments` 3 — OMITTED: no hit for
        // `AnimatedObject`, for either of its two keys, or for 150000 as a
        // triangle count anywhere in `crates/`, `docs/`, `fixtures/` or `tools/`.
        // The near miss is the animated-mesh keyframe update at
        // `src/frame.rs`'s `FullUpdatewithAnim`, which animates prims the region
        // already holds and is not a viewer animated-object budget.
        //
        // `BakesOnMeshEnabled` (182) — STATED. Ferroan carries the pipeline the
        // key advertises: `crates/ferroan-region/src/viewer_bakes.rs` is the
        // two-stage `UploadBakedTexture` (a POST returns an uploader URL, the
        // second POST stores the body as a temporary local asset), its cap is
        // granted at `crates/ferroan-region/src/caps_policy.rs`, and
        // `docs/ASSET_SYSTEM.md` records server-side baking as storing a
        // visitor's bake as a permanent texture. What Ferroan does **not** carry
        // is the pin's mesh-avatar hook — no hit for `UpdateMeshAvatar`,
        // `MeshAvatar` or `IBakedTextureModule` — so the key is stated for the
        // upload pipeline and not for a server-side mesh avatar.

        self.add_feature("BakesOnMeshEnabled", Llsd::Boolean(true));
        // `LSLSyntaxId` (184–185) — not stated, and not decided here: it belongs
        // to the script-syntax leg (see the note above this method).

        self.add_feature("MaxAgentAttachments", count(MAX_AGENT_ATTACHMENTS));
        // `MaxAgentGroups` (188), `MaxAgentGroupsBasic` (189) and
        // `MaxAgentGroupsPremium` (190), all `Constants.MaxAgentGroups`
        // (`Constants.cs` 35) — STATED at Ferroan's own 60, which is
        // `ferroan_services::login::startup::DEFAULT_MAX_AGENT_GROUPS`, the
        // default the grid side's `[Groups] MaxAgentGroups` read overrides.
        // Reading the constant and not the configured value is the pin's own
        // shape: `AddDefaultFeatures` reads `Constants.MaxAgentGroups` and not
        // what `GroupsModule.Initialise` (198–201) resolved, so a grid that
        // configures a different count is still advertised as 60 here. Nothing
        // in the region enforces a join count, at the pin or here, and
        // `estate::ESTATE_GROUP_LIMIT` (63) is the estate's own group list and a
        // different constant.

        self.add_feature("MaxAgentGroups", Llsd::Integer(DEFAULT_MAX_AGENT_GROUPS));
        self.add_feature(
            "MaxAgentGroupsBasic",
            Llsd::Integer(DEFAULT_MAX_AGENT_GROUPS),
        );
        self.add_feature(
            "MaxAgentGroupsPremium",
            Llsd::Integer(DEFAULT_MAX_AGENT_GROUPS),
        );
        self.add_feature("MaxEstateAccessIds", count(ESTATE_ACCESS_LIMIT));
        self.add_feature("MaxEstateManagers", count(MAX_ESTATE_MANAGERS));
        // `MaxTextureResolution` (195), `Constants.MaxTextureResolution`
        // (`Constants.cs` 67), 2048 — OMITTED: no texture-resolution bound in
        // Ferroan, and texture upload stores a texture with none. The 2048s in
        // the tree are other subsystems: the `VectorRenderModule` and draw
        // canvas clamps and `ferroan-modules`'s own 2048×2048 map-tile sample
        // cap, none of which bounds an agent texture.

        self.add_feature("MaxProfilePicks", Llsd::Integer(MAX_PROFILE_PICKS));
        // `MeshRezEnabled` (199) — STATED. Ferroan carries the mesh-prim
        // pipeline: `crates/ferroan-physics/src/mesh_cache.rs` ports the pin's
        // mesh-asset cache and records its own sources there, with
        // `MeshArrival::Cooked` and bound ids of its own,
        // `crates/ferroan-region/src/fetch_caps.rs` serves `GetMesh`, `GetMesh2`
        // and `ViewerAsset`, and `src/inventory_rez.rs` ports `RezObject` and
        // `GetObjectsToRez`. A mesh prim reaches the world through appearance
        // encoding, the saved scene and crossing rather than through a viewer
        // upload, which is the next key's omission and not this one's.

        self.add_feature("MeshRezEnabled", Llsd::Boolean(true));
        // `MeshUploadEnabled` (200) — OMITTED, and this is the one key where
        // Ferroan answers the opposite of the pin: `fetch_caps.rs` refuses the
        // viewer's mesh-upload POST with "mesh upload is not stored"
        // ([D60](../../../docs/decisions/D60-a-mesh-upload-stores.md), and
        // docs/found/Q852-caps-sent.md records the MeshUploadFlag cap as not
        // granted). Stating the pin's `true` here would promise a viewer a flow
        // the region refuses.

        self.add_feature("MeshXferEnabled", Llsd::Boolean(true));
        // `MirrorsEnabled` (203) — OMITTED: no mirror subsystem. Every
        // `mirror`/`reflect` hit in the tree is a data replica (an estate row,
        // a god-powers mirror) or `PRIM_REFLECTION_PROBE`, an LSL prim
        // parameter and not a mirror.

        self.add_feature("PhysicsMaterialsEnabled", Llsd::Boolean(true));
        // `PhysicsMaterialsEnabled` (205) — STATED:
        // `crates/ferroan-physics/src/materials.rs` ports `JoltPrim.cs`'s
        // `MaterialTable` and `InWorldzMaterialTable` and the `SetMaterial`
        // range check, and carries the preset rows and the live setters' value
        // guards. What is absent is a material *asset* store
        // (`src/prim_params_faces.rs`), which the pin's key does not advertise.

        // `PhysicsShapeTypes` (207–212): all three, because Ferroan handles all
        // three — `src/prim_flags.rs`'s `PHYS_PRIM`, `PHYS_NONE` and
        // `PHYS_CONVEX` over `ExtraPhysicsData.cs` 30–36, and
        // `crates/ferroan-physics/src/native.rs`'s `PRIM_PHYSICS_SHAPE_CONVEX`
        // and `PRIM_PHYSICS_SHAPE_NONE` rows. The pin's order is convex, none,
        // prim.
        let mut shapes = Map::new();
        shapes.insert("convex".to_owned(), Llsd::Boolean(true));
        shapes.insert("none".to_owned(), Llsd::Boolean(true));
        shapes.insert("prim".to_owned(), Llsd::Boolean(true));
        self.add_feature("PhysicsShapeTypes", Llsd::Map(shapes));

        // `OpenSimExtras` (215–228). The pin reads an existing map, adds to it
        // and assigns the whole thing back; on a fresh store the read answers
        // null and the assignment is the creation, so writing through
        // [`Self::add_open_sim_extra_feature`] gives the same map in the same
        // position.
        //
        // `AvatarSkeleton` (217) — OMITTED: no hit for the key or for an avatar
        // skeleton under any alias. Every `Skeleton` in the tree is
        // `GetInventorySkeleton`, an inventory folder, and the pin's own
        // mesh-avatar bake hook has no counterpart here.
        //
        // `AnimationSet` (218) — OMITTED, and the one key this port stated on a
        // weaker test than the rest. The scene does carry `src/animation.rs`'s
        // `AnimationSet`, ported from `AnimationSet.cs` and running on the frame
        // thread, but what the pin's 218 advertises is the viewer's *upload* of
        // one: `BunchOfCaps.cs` 714–719 reads `inventoryType == "animset"` as
        // `CustomInventoryType.AnimationSet` and `CustomAssetType.AnimationSet`,
        // both 0x60 (`CustomTypes.cs` 30–40). Ferroan's upload type switch has
        // no such case — `crates/ferroan-region/src/fetch_caps.rs`'s
        // `upload_kind` answers mesh, sound, animation and texture, and the POST
        // of any other type is refused with "this upload type is not served by
        // this capability" — so stating the key would be exactly the promise the
        // rule above forbids: an object-animation subsystem on the frame is not
        // an animset inventory operation. The key returns when that operation
        // exists, and the recording's row is checked for its absence on every
        // GET (`OMITTED_EXTRAS` in `crates/ferroan-region/tests/simulator_features.rs`).
        self.add_open_sim_extra_feature("MinSimHeight", Llsd::Real(f64::from(MIN_HEIGHT)));
        self.add_open_sim_extra_feature("MaxSimHeight", Llsd::Real(f64::from(MAX_HEIGHT)));
        self.add_open_sim_extra_feature("MinHeightmap", Llsd::Real(MIN_TERRAIN));
        self.add_open_sim_extra_feature("MaxHeightmap", Llsd::Real(MAX_TERRAIN));

        // 225–226, the one key the configuration decides, and the one whose
        // default keeps the document short: a region that does not set
        // `[SimulatorFeatures] ExportSupported` states nothing here, as the
        // pin's `m_ExportSupported` field initialiser (68) does.
        if config.export_supported {
            self.add_open_sim_extra_feature("ExportSupported", Llsd::Boolean(true));
        }
    }

    /// `AddFeature` (248–252): the entry under the key, created when the map
    /// holds no such key and overwritten when it does.
    pub fn add_feature(&mut self, name: &str, value: impl Into<Llsd>) {
        self.features.insert(name.to_owned(), value.into());
    }

    /// `RemoveFeature` (270–274): whether the key was there.
    pub fn remove_feature(&mut self, name: &str) -> bool {
        self.features.shift_remove(name).is_some()
    }

    /// `TryGetFeature` (276–280): the value under the key, or `None` when the
    /// map holds no such key. The pin's `out` parameter keeps whatever the
    /// dictionary held, which for a miss is null, so a miss carries no value
    /// here either.
    #[must_use]
    pub fn try_get_feature(&self, name: &str) -> Option<&Llsd> {
        self.features.get(name)
    }

    /// `GetFeatures` (302–306): a copy of the whole map. The pin's
    /// `new OSDMap(m_features)` copies the dictionary and not the values it
    /// holds, so the copy shares every `OSD` with the original; [`Llsd`] is
    /// owned all the way down and a clone of it is deep, which is also what
    /// [`Self::deep_copy`] needs the pin's serialise-and-parse round trip for.
    #[must_use]
    pub fn get_features(&self) -> Map {
        self.features.clone()
    }

    /// `DeepCopy` (308–316): the map as the capability's reply starts from.
    ///
    /// The pin reaches a true deep copy by serialising `m_features` to LLSD
    /// XML and parsing it straight back (313), because its `OSDMap` holds
    /// references to `OSD` objects a caller may still mutate. A clone of this
    /// store is already deep for the same reason, and the round trip's other
    /// effect — normalising every value to the variant the XML names — is the
    /// identity on the variants this module and its writers produce, which
    /// `a_round_trip_is_the_identity_on_the_defaults` witnesses over the whole
    /// default map rather than assuming.
    #[must_use]
    pub fn deep_copy(&self) -> Map {
        self.features.clone()
    }

    /// The whole map as one [`Llsd::Map`], for the encoder that writes it.
    #[must_use]
    pub fn as_llsd(&self) -> Llsd {
        Llsd::Map(self.features.clone())
    }

    /// `AddOpenSimExtraFeature` (254–268): the entry under the `OpenSimExtras`
    /// key, created when the map holds no extras yet, overwritten when it does.
    /// A key already there takes the new value, which is what makes the money
    /// module's own guard (186–187) the thing that protects a value another
    /// module published first.
    ///
    /// The pin's `extrasMap = extra as OSDMap` (260) answers null when the key
    /// holds something that is not a map, and the next line then writes through
    /// that null and throws; a writer here cannot throw, so an entry under any
    /// other variant replaces it with a fresh map, the same answer 263–264
    /// gives for a key that is not there at all.
    pub fn add_open_sim_extra_feature(&mut self, name: &str, value: impl Into<Llsd>) {
        let extras = self
            .features
            .entry(OPEN_SIM_EXTRAS.to_owned())
            .or_insert_with(Llsd::new_map);
        match extras {
            Llsd::Map(map) => {
                map.insert(name.to_owned(), value.into());
            }
            other => {
                let mut map = Map::new();
                map.insert(name.to_owned(), value.into());
                *other = Llsd::Map(map);
            }
        }
    }

    /// `TryGetOpenSimExtraFeature` (282–291): the value under the key, or
    /// `None` when the map holds no extras, holds no such key, or holds an
    /// extras entry that is not a map — the pin's `extra is OSDMap exm` (287)
    /// answers false for the last of those and the method returns false with
    /// its `out` parameter still null (284).
    #[must_use]
    pub fn try_get_open_sim_extra_feature(&self, name: &str) -> Option<&Llsd> {
        self.extras()?.get(name)
    }

    /// `OpenSimExtraFeatureContains` (292–300): whether the key is there,
    /// whatever its value. `Scene.AllModulesLoaded` guards seven of its writes
    /// with this (`Scene.cs` 1326–1374), so a key another writer published
    /// first survives.
    #[must_use]
    pub fn open_sim_extra_feature_contains(&self, name: &str) -> bool {
        self.extras().is_some_and(|map| map.contains_key(name))
    }

    /// `m_features["OpenSimExtras"]` where it is a map, and nothing otherwise
    /// (215, 259–260, 287, 296).
    fn extras(&self) -> Option<&Map> {
        match self.features.get(OPEN_SIM_EXTRAS) {
            Some(Llsd::Map(map)) => Some(map),
            _ => None,
        }
    }
}

/// One of Ferroan's own counts as the `LLSD` integer the pin's
/// `OSD.FromInteger` writes (187–197). Every count here is a compile-time
/// constant far below `i32::MAX`, so the conversion cannot fail and the
/// `i32::MAX` the `unwrap_or` answers for is a value no caller can reach.
fn count(value: usize) -> Llsd {
    Llsd::Integer(i32::try_from(value).unwrap_or(i32::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The text a stored value carries, the way a caller that expects a string
    /// reads it. A value under another variant reads as `None` and not as the
    /// empty string [`Llsd::as_str`] would answer, so a test that stores a
    /// number and reads it back as text fails rather than passing on an empty.
    fn text(value: Option<&Llsd>) -> Option<&str> {
        value.and_then(|stored| match stored {
            Llsd::String(text) | Llsd::Uri(text) => Some(text.as_str()),
            _ => None,
        })
    }

    /// A published entry reads back, and a second write to the same key takes
    /// the new value as `AddOpenSimExtraFeature` (266) does.
    #[test]
    fn an_extra_feature_reads_back() {
        let mut features = SimulatorFeatures::new();
        assert!(!features.open_sim_extra_feature_contains("currency-base-uri"));
        assert!(
            features
                .try_get_open_sim_extra_feature("currency-base-uri")
                .is_none()
        );

        features.add_open_sim_extra_feature("currency-base-uri", "http://host/");
        assert!(features.open_sim_extra_feature_contains("currency-base-uri"));
        assert_eq!(
            text(features.try_get_open_sim_extra_feature("currency-base-uri")).expect("published"),
            "http://host/"
        );

        features.add_open_sim_extra_feature("currency-base-uri", "http://other/");
        assert_eq!(
            text(features.try_get_open_sim_extra_feature("currency-base-uri"))
                .expect("still published"),
            "http://other/"
        );
        // A second key lands beside the first, so the map is the pin's
        // `OpenSimExtras` and not a one-key slot.
        features.add_open_sim_extra_feature("GridName", "a grid");
        assert_eq!(
            text(features.try_get_open_sim_extra_feature("GridName")).expect("the other key"),
            "a grid"
        );
        assert_eq!(
            text(features.try_get_open_sim_extra_feature("currency-base-uri"))
                .expect("and the first is still there"),
            "http://other/"
        );
    }

    /// A key that is not there is a miss, and an empty value is not one: the
    /// pin's `TryGet` answers on the key alone (288).
    #[test]
    fn a_missing_key_is_a_miss_and_an_empty_value_is_not() {
        let mut features = SimulatorFeatures::new();
        features.add_open_sim_extra_feature("empty", "");
        assert_eq!(
            text(features.try_get_open_sim_extra_feature("empty")),
            Some("")
        );
        assert!(features.open_sim_extra_feature_contains("empty"));
        assert!(features.try_get_open_sim_extra_feature("absent").is_none());
        assert!(!features.open_sim_extra_feature_contains("absent"));
    }

    /// An extras entry that is not a map is a miss for both readers (287, 296),
    /// and the next publication replaces it with a map as 263–264 does for a
    /// key that is not there.
    #[test]
    fn an_extras_entry_that_is_not_a_map_is_a_miss() {
        let mut features = SimulatorFeatures::new();
        features.add_feature(OPEN_SIM_EXTRAS, "not a map");
        assert!(
            features
                .try_get_open_sim_extra_feature("anything")
                .is_none()
        );
        assert!(!features.open_sim_extra_feature_contains("anything"));
        assert!(features.try_get_feature(OPEN_SIM_EXTRAS).is_some());

        features.add_open_sim_extra_feature("a-key", "a-value");
        assert_eq!(
            text(features.try_get_open_sim_extra_feature("a-key")),
            Some("a-value")
        );
        assert!(features.open_sim_extra_feature_contains("a-key"));
    }

    /// `AddFeature` (248–252) and `RemoveFeature` (270–274) over a key the
    /// extras writer does not own, and `GetFeatures` (302–306) handing back a
    /// copy the store does not share.
    #[test]
    fn a_feature_is_added_read_and_removed() {
        let mut features = SimulatorFeatures::new();
        assert!(features.try_get_feature("MaxAgentAttachments").is_none());
        features.add_feature("MaxAgentAttachments", Llsd::Integer(38));
        assert_eq!(
            features.try_get_feature("MaxAgentAttachments"),
            Some(&Llsd::Integer(38))
        );

        let copy = features.get_features();
        features.remove_feature("MaxAgentAttachments");
        assert!(features.try_get_feature("MaxAgentAttachments").is_none());
        assert!(!features.remove_feature("MaxAgentAttachments"));
        assert_eq!(copy.len(), 1);
        assert_eq!(copy.get("MaxAgentAttachments"), Some(&Llsd::Integer(38)));
    }

    /// A value written twice keeps the earlier position and takes the later
    /// value, which is what a .NET dictionary indexer does and what the reply's
    /// member order is read from.
    #[test]
    fn a_rewrite_keeps_the_position_and_takes_the_value() {
        let mut features = SimulatorFeatures::new();
        features.add_feature("one", Llsd::Integer(1));
        features.add_feature("two", Llsd::Integer(2));
        features.add_feature("one", Llsd::Integer(3));
        let map = features.get_features();
        let keys: Vec<&str> = map.keys().map(String::as_str).collect();
        assert_eq!(keys, ["one", "two"]);
        assert_eq!(features.try_get_feature("one"), Some(&Llsd::Integer(3)));
    }

    /// `DeepCopy` (308–316) is the pin's serialise-and-parse round trip, and
    /// the round trip is the identity on every variant the default map holds:
    /// that is what makes the clone at [`Self::deep_copy`] the same document
    /// the pin answers. It is measured over the whole default map and not over
    /// one value per variant, because a key the defaults drop or rename would
    /// otherwise go unseen.
    #[test]
    fn a_round_trip_is_the_identity_on_the_defaults() {
        let mut features = SimulatorFeatures::new();
        features.add_default_features(&SimulatorFeaturesConfig::default());
        let document = features.as_llsd();
        let bytes = ferroan_llsd::to_xml(&document);
        let parsed = ferroan_llsd::from_xml(&bytes).unwrap_or_else(|error| {
            panic!("the defaults did not round trip: {error}");
        });
        assert_eq!(parsed, document, "the round trip moved the defaults");
        assert_eq!(features.deep_copy(), features.get_features());
    }

    /// The default set the row states: every key present with the value it
    /// carries, and every key the row omits absent. This is the test that turns
    /// red when a verdict is wrong in either direction — a key stated that
    /// Ferroan has no code behind, or one dropped that it does — and the table
    /// it witnesses is the one
    /// `crates/ferroan-scene/entries/features-simulator-features.md` carries.
    ///
    /// The numbers are written as literals here and not read back from the
    /// constants `add_default_features` uses, so the test is not a tautology:
    /// a change to `MAX_AGENT_ATTACHMENTS`, to
    /// `ferroan_services::login::startup::DEFAULT_MAX_AGENT_GROUPS`, to either
    /// estate cap or to either height bound turns it red, and the published
    /// document moves with the constant. `MaxProfilePicks` is the one count in
    /// another crate and is the gap the literal above names.
    ///
    /// The member *order* is not asserted. [`Map`] keeps insertion order and
    /// this method writes in the pin's order, but the pin's own `OSDMap` is a
    /// .NET dictionary whose enumeration order is not promised, so what the pin
    /// writes is what `tools/simulator-features-oracle` records and not what a
    /// unit test assumes.
    #[test]
    fn the_defaults_state_only_what_ferroan_has() {
        let mut features = SimulatorFeatures::new();
        features.add_default_features(&SimulatorFeaturesConfig::default());
        let map = features.get_features();

        let mut keys: Vec<&str> = map.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "BakesOnMeshEnabled",
                "MaxAgentAttachments",
                "MaxAgentGroups",
                "MaxAgentGroupsBasic",
                "MaxAgentGroupsPremium",
                "MaxEstateAccessIds",
                "MaxEstateManagers",
                "MaxProfilePicks",
                "MeshRezEnabled",
                "MeshXferEnabled",
                "OpenSimExtras",
                "PhysicsMaterialsEnabled",
                "PhysicsShapeTypes",
            ],
            "the stated top-level keys, and none of the five omitted ones"
        );

        assert_eq!(map["BakesOnMeshEnabled"], Llsd::Boolean(true));
        assert_eq!(map["MaxAgentAttachments"], Llsd::Integer(38));
        assert_eq!(map["MaxAgentGroups"], Llsd::Integer(60));
        assert_eq!(map["MaxAgentGroupsBasic"], Llsd::Integer(60));
        assert_eq!(map["MaxAgentGroupsPremium"], Llsd::Integer(60));
        assert_eq!(map["MaxEstateAccessIds"], Llsd::Integer(500));
        assert_eq!(map["MaxEstateManagers"], Llsd::Integer(20));
        assert_eq!(map["MaxProfilePicks"], Llsd::Integer(20));
        assert_eq!(map["MeshRezEnabled"], Llsd::Boolean(true));
        assert_eq!(map["MeshXferEnabled"], Llsd::Boolean(true));
        assert_eq!(map["PhysicsMaterialsEnabled"], Llsd::Boolean(true));

        // `PhysicsShapeTypes` (207–212), the pin's own three and order.
        let mut shapes = Map::new();
        shapes.insert("convex".to_owned(), Llsd::Boolean(true));
        shapes.insert("none".to_owned(), Llsd::Boolean(true));
        shapes.insert("prim".to_owned(), Llsd::Boolean(true));
        assert_eq!(map["PhysicsShapeTypes"], Llsd::Map(shapes));

        let Some(Llsd::Map(extras)) = map.get(OPEN_SIM_EXTRAS) else {
            panic!("the defaults hold no OpenSimExtras");
        };
        let mut extras_keys: Vec<&str> = extras.keys().map(String::as_str).collect();
        extras_keys.sort_unstable();
        assert_eq!(
            extras_keys,
            [
                "MaxHeightmap",
                "MaxSimHeight",
                "MinHeightmap",
                "MinSimHeight",
            ],
            "the four stated extras, and none of the three omitted ones"
        );
        assert_eq!(extras["MinSimHeight"], Llsd::Real(-100.0));
        assert_eq!(extras["MaxSimHeight"], Llsd::Real(50000.0));
        assert_eq!(extras["MinHeightmap"], Llsd::Real(-100.0));
        assert_eq!(extras["MaxHeightmap"], Llsd::Real(4000.0));

        // The omitted keys, named so the assertion above cannot pass by a
        // rename. Each is absent because Ferroan has no code behind it, and the
        // evidence is in the method's own comments and in the entry file.
        for absent in [
            "AnimatedObjects",
            "LSLSyntaxId",
            "MaxTextureResolution",
            "MeshUploadEnabled",
            "MirrorsEnabled",
        ] {
            assert!(
                map.get(absent).is_none(),
                "{absent} is stated, and Ferroan has no code behind it"
            );
        }
        assert!(
            extras.get("AvatarSkeleton").is_none(),
            "AvatarSkeleton is stated, and no hit in the tree is an avatar skeleton"
        );

        // `AnimationSet` (218) is the one omission whose reason is not a missing
        // subsystem, so it is asserted on its own and not folded into the loop
        // above: the frame does run the scene's `AnimationSet`, and what the
        // pin's 218 advertises is the viewer's *upload* of one —
        // `BunchOfCaps.cs` 714–719 reads `inventoryType == "animset"` as
        // `CustomInventoryType.AnimationSet` and `CustomAssetType.AnimationSet`,
        // both 0x60 (`CustomTypes.cs` 30–40) — which
        // `crates/ferroan-region/src/fetch_caps.rs`'s `upload_kind` refuses with
        // "this upload type is not served by this capability". Stating the key
        // would be a promise the region cannot keep, and the assertion is on the
        // extras map because that is where the pin writes it.
        // `OMITTED_EXTRAS` in `crates/ferroan-region/tests/simulator_features.rs`
        // asks the same question of every served document, so a handler that
        // started advertising the key again reddens both this case and the
        // recording's replay rather than only one of them.
        assert!(
            extras.get("AnimationSet").is_none(),
            "AnimationSet is stated, and the region refuses the animset upload it advertises"
        );
    }

    /// `ExportSupported` (225–226) is the one key the configuration moves, and
    /// the shipped region — the field initialiser at 68, `false` — states
    /// nothing, so the document a default region answers is the one above.
    #[test]
    fn export_supported_is_the_only_key_the_configuration_moves() {
        let mut off = SimulatorFeatures::new();
        off.add_default_features(&SimulatorFeaturesConfig::default());
        let mut on = SimulatorFeatures::new();
        on.add_default_features(&SimulatorFeaturesConfig {
            export_supported: true,
        });

        fn stated(features: &SimulatorFeatures) -> Option<&Llsd> {
            features
                .try_get_feature(OPEN_SIM_EXTRAS)
                .and_then(Llsd::as_map)
                .expect("the defaults hold an extras map")
                .get("ExportSupported")
        }
        assert_eq!(stated(&off), None, "a default region states nothing");
        assert_eq!(stated(&on), Some(&Llsd::Boolean(true)));

        // Nothing else moved with it.
        let mut off_map = off.get_features();
        off_map.shift_remove(OPEN_SIM_EXTRAS);
        let mut on_map = on.get_features();
        on_map.shift_remove(OPEN_SIM_EXTRAS);
        assert_eq!(off_map, on_map);
    }
}
