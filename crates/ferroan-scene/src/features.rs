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
//     (`AddOpenSimExtraFeature` 254–268, `TryGetOpenSimExtraFeature`
//      282–291, `OpenSimExtraFeatureContains` 292–300)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's simulator features: the `OpenSimExtras` map a region module
//! publishes through, and the three of `ISimulatorFeaturesModule`'s methods
//! that read and write it (Q709).
//!
//! This is the **write side only**. The `SimulatorFeatures` capability that
//! hands the map to a viewer is `SimulatorFeaturesModule.RegisterCaps`
//! (232–246) and is P6.47; nothing in Ferroan serves it today, so this store
//! has no reader outside the module that publishes into it and the tests that
//! drive it. [`SimulatorFeatures::add_open_sim_extra_feature`] and its two
//! readers are the pin's own three methods over one map, with the lock the pin
//! takes around `m_features` (250, 256, 278) replaced by the caller's.
//!
//! Two parts of the pin's module are not here and are not this row's: the
//! default feature set `SimulatorFeaturesModule` fills in its constructor
//! (the `MeshUploadEnabled`, `PhysicsShapeTypes` and friends block ending at
//! 229), and the `OSD` typing of a value. The pin stores an [`OSD`][1]; the
//! only value any Ferroan writer puts in this map today is the string
//! [`crate::money::currency_base_uri`] publishes, so the entries are held as
//! text and P6.47 widens the typing when it serves the capability.

use std::collections::BTreeMap;

/// The region's extra features: the `OpenSimExtras` map of
/// `SimulatorFeaturesModule`, which is where every key a region module
/// publishes outside the viewer's own feature list lands (215, 228, 254–268).
///
/// Entries keep their insertion order nowhere and are ordered by key instead,
/// because nothing here writes a document: the ordering only has to be stable
/// for a test to read. The pin's `OSDMap` is a dictionary whose enumeration
/// order .NET does not promise, and P6.47 decides the spelling a viewer sees.
///
/// The map carries **no bound and no limit id**, which is the pin's own shape
/// and not an omission: `AddOpenSimExtraFeature` (254–268) writes
/// `extrasMap[name] = value` under the lock with no count check, and nothing
/// in the file caps a map. No size here comes from outside either — the one
/// production writer is `publish_currency_base_uri` in
/// `crates/ferroan-region/src/currency.rs`, which inserts the single fixed key
/// `currency-base-uri` holding the region's own configured server URI, a value
/// `config.rs` has already validated and bounded as a URI. A cap would refuse
/// an insertion the pin accepts, so the row that lets a grid's reply reach this
/// map is the row that has to bound it and list the cap in `docs/LIMITS.md`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SimulatorFeatures {
    extras: BTreeMap<String, String>,
}

impl SimulatorFeatures {
    /// An empty map, as `SimulatorFeaturesModule` starts before its
    /// constructor's defaults and any module's `RegionLoaded` run.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// `AddOpenSimExtraFeature` (254–268): the entry under the `OpenSimExtras`
    /// key, created when the map holds no extras yet, overwritten when it does.
    /// A key already there takes the new value, which is what makes the money
    /// module's own guard (186–187) the thing that protects a value another
    /// module published first.
    pub fn add_open_sim_extra_feature(&mut self, name: &str, value: &str) {
        self.extras.insert(name.to_owned(), value.to_owned());
    }

    /// `TryGetOpenSimExtraFeature` (282–291): the value under the key, or
    /// `None` when the map holds no extras or holds no such key. The pin's
    /// `out` parameter is set to null before the lookup (284), so a miss
    /// carries no value here either.
    #[must_use]
    pub fn try_get_open_sim_extra_feature(&self, name: &str) -> Option<&str> {
        self.extras.get(name).map(String::as_str)
    }

    /// `OpenSimExtraFeatureContains` (292–300): whether the key is there,
    /// whatever its value. `Scene.AllModulesLoaded` guards eight of its writes
    /// with this (1326–1378), so a key another writer published first survives.
    #[must_use]
    pub fn open_sim_extra_feature_contains(&self, name: &str) -> bool {
        self.extras.contains_key(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
            features
                .try_get_open_sim_extra_feature("currency-base-uri")
                .expect("published"),
            "http://host/"
        );

        features.add_open_sim_extra_feature("currency-base-uri", "http://other/");
        assert_eq!(
            features
                .try_get_open_sim_extra_feature("currency-base-uri")
                .expect("still published"),
            "http://other/"
        );
        // A second key lands beside the first, so the map is the pin's
        // `OpenSimExtras` and not a one-key slot.
        features.add_open_sim_extra_feature("GridName", "a grid");
        assert_eq!(
            features
                .try_get_open_sim_extra_feature("GridName")
                .expect("the other key"),
            "a grid"
        );
        assert_eq!(
            features
                .try_get_open_sim_extra_feature("currency-base-uri")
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
        assert_eq!(features.try_get_open_sim_extra_feature("empty"), Some(""));
        assert!(features.open_sim_extra_feature_contains("empty"));
        assert!(features.try_get_open_sim_extra_feature("absent").is_none());
        assert!(!features.open_sim_extra_feature_contains("absent"));
    }
}
