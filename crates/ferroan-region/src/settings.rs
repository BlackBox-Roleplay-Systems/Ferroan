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
//   Source/OpenSim.Framework/EstateSettings.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Apply stored region settings to the handshake, keep the spawn points, and
//! build the `RegionInfo` packet's model over the stored row.
//!
//! SQLite, MySQL and PostgreSQL all read an existing row. A missing file, and a
//! missing MySQL or PostgreSQL row, stay on the fresh handshake defaults.
//! SQLite initializes a missing row with a persistent cache id. Those two
//! backends do not. Spawn points are kept for the life of the value the
//! caller holds. They are not part of the handshake.

use std::sync::Arc;

use ferroan_client::{HandshakeConfig, StoredHandshake};
use ferroan_scene::{RegionSettings, SettingsSource};
use uuid::Uuid;

use crate::config::ObjectStore;

/// Load settings for `region` and overlay them on `handshake`.
///
/// `Ok(None)` keeps the handshake as the caller built it. `Ok(Some)` is the
/// loaded row, including its spawn points. A store that cannot be read is an error.
pub async fn apply_stored_settings(
    store: Option<&ObjectStore>,
    region: Uuid,
    handshake: &mut HandshakeConfig,
) -> Result<Option<Arc<RegionSettings>>, String> {
    let Some(store) = store else {
        tracing::info!("ferroan-region: no region store; handshake keeps fresh defaults");
        return Ok(None);
    };
    match ferroan_scene::open_region_settings(&store.connection, region, store.kind)
        .await
        .map_err(|error| error.to_string())?
    {
        SettingsSource::Row(None) => {
            tracing::info!(
                "ferroan-region: no stored region settings; handshake keeps fresh defaults"
            );
            Ok(None)
        }
        SettingsSource::Row(Some(settings)) => {
            handshake.apply_stored_settings(&handshake_of(&settings));
            tracing::info!(
                "ferroan-region: loaded region settings, {} spawn points",
                settings.spawn_points.len()
            );
            Ok(Some(Arc::from(settings)))
        }
    }
}

fn handshake_of(settings: &RegionSettings) -> StoredHandshake {
    StoredHandshake {
        water_height: narrow(settings.water_height),
        cache_id: settings.cache_id,
        terrain_textures: settings.terrain_textures,
        terrain_pbr: settings.terrain_pbr,
        terrain_start_heights: settings.terrain_start_heights.map(narrow),
        terrain_height_ranges: settings.terrain_height_ranges.map(narrow),
        allow_damage: settings.allow_damage,
        maturity: settings.maturity,
        block_terraform: settings.block_terraform,
        allow_land_resell: settings.allow_land_resell,
        sandbox: settings.sandbox,
        casino: settings.casino,
        god_block_search: settings.god_block_search,
        disable_collisions: settings.disable_collisions,
        disable_scripts: settings.disable_scripts,
        disable_physics: settings.disable_physics,
        block_fly: settings.block_fly,
        restrict_pushing: settings.restrict_pushing,
        allow_land_join_divide: settings.allow_land_join_divide,
        block_show_in_search: settings.block_show_in_search,
    }
}

fn narrow(value: f64) -> f32 {
    let narrow = value as f32;
    if narrow.is_finite() { narrow } else { 0.0 }
}

/// The `RegionInfo` (142) packet's model for one region (Q616a). Extracted
/// from `serve` for the reason `parcel_region` in the binary is extracted:
/// `RegionInfoModel::new` takes the two capacities as adjacent `i32`
/// parameters, so a call site that swaps them compiles, and every viewer would
/// then be told `HardMaxAgents` is the object bound and `HardMaxObjects` the
/// agent bound with nothing red. `RegionType` is the region section's own key,
/// which the handshake already carries as its product name (`config.rs` 592,
/// 631), and `RegionName` is the section name.
///
/// Q717 moved it here from the binary, where only the binary's own tests could
/// reach it: the region-settings reopen proofs build the model through this
/// function — the production startup install's own call — instead of beside
/// it, so a dropped row, a swapped capacity pair or a wrong name reddens the
/// proofs rather than only the binary's tests.
pub fn region_info_model_for(
    config: &crate::config::RegionConfig,
    settings: Option<&RegionSettings>,
    estate: Option<&ferroan_scene::StoredEstate>,
) -> ferroan_scene::RegionInfoModel {
    let mut model = ferroan_scene::RegionInfoModel::new(
        &config.name,
        &config.handshake.product_name,
        config.agent_capacity,
        config.object_capacity,
        settings,
        estate,
    );
    // `EstateManagementModule.RegionLoaded` (122-123) folds the two
    // `[EstateManagement]` ignore keys into the `EstateSettings` `DoDeny*`
    // fields at region load, replacing their `true` initialisers
    // (EstateSettings.cs 307-308), and the `DenyAnonymous`/`DenyMinors`
    // getters (156-159, 236-239) fold the factor into the stored bit the
    // estate word reads. `config`'s two keys are the pin's own reads
    // (`estate_access_ignores` in config.rs), so the model carries the same
    // factor the word must apply: a stock region — the shipped ini's keys
    // commented out (636-645) — stores the bits and does not answer them,
    // and the parcel gate folds the same two keys the same way for the
    // edit path. The fixture's two `DoDeny=false` rows measure the
    // suppression on the pin's own property.
    model.estate.do_deny_minors = !config.estate_ignore_minors;
    model.estate.do_deny_anonymous = !config.estate_ignore_anonymous;
    model
}

#[cfg(test)]
mod tests {
    use ferroan_scene::ObjectStoreKind;

    use super::*;
    use crate::config::ObjectStore;

    const REGION: &str = "11111111-1111-1111-1111-111111111111";

    fn dump() -> serde_json::Value {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/regionstore/settings.json");
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    fn copied_store() -> (ferroan_testkit::TempDir, String) {
        let dir = ferroan_testkit::TempDir::new("ferroan-region-settings");
        let path = dir.path().join("settings.db");
        std::fs::copy(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/regionstore/settings.db"),
            &path,
        )
        .unwrap();
        (dir, format!("Data Source={};Version=3", path.display()))
    }

    #[tokio::test]
    async fn the_handshake_matches_the_csharp_region() {
        let dump = dump();
        let (_dir, connection) = copied_store();
        let region = Uuid::parse_str(REGION).unwrap();
        let mut handshake = HandshakeConfig::for_region(region);
        handshake.sim_name = "Named".to_owned();
        handshake.estate_owner = Uuid::from_u128(0x0e57);
        let owner = handshake.estate_owner;
        let billable = handshake.billable_factor;
        let held = apply_stored_settings(
            Some(&ObjectStore {
                connection: connection.clone(),
                kind: ObjectStoreKind::Sqlite,
            }),
            region,
            &mut handshake,
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(held.spawn_points.len(), 2);
        assert_eq!(handshake.sim_name, "Named");
        assert_eq!(handshake.estate_owner, owner);
        assert_eq!(
            u64::from(handshake.sim_access),
            dump["sim_access"].as_u64().unwrap()
        );
        assert_eq!(handshake.billable_factor, billable);
        assert_eq!(
            handshake.water_height,
            dump["water_height"].as_f64().unwrap() as f32
        );
        assert_eq!(
            handshake.cache_id.as_hyphenated().to_string(),
            dump["cache_id"].as_str().unwrap()
        );
        let textures = dump["terrain_textures"].as_array().unwrap();
        let pbr = dump["terrain_pbr"].as_array().unwrap();
        let starts = dump["terrain_start_heights"].as_array().unwrap();
        let ranges = dump["terrain_height_ranges"].as_array().unwrap();
        for index in 0..4 {
            assert_eq!(
                handshake.terrain_textures[index]
                    .as_hyphenated()
                    .to_string(),
                textures[index].as_str().unwrap()
            );
            assert_eq!(
                handshake.terrain_pbr[index].as_hyphenated().to_string(),
                pbr[index].as_str().unwrap()
            );
            assert_eq!(
                handshake.terrain_start_heights[index],
                starts[index].as_f64().unwrap() as f32
            );
            assert_eq!(
                handshake.terrain_height_ranges[index],
                ranges[index].as_f64().unwrap() as f32
            );
        }
        let mut access_config = handshake.clone();
        for (maturity, access) in [0, 1, 2, 3, -1]
            .into_iter()
            .zip(dump["access_by_maturity"].as_array().unwrap())
        {
            let mut stored = handshake_of(&held);
            stored.maturity = maturity;
            access_config.apply_stored_settings(&stored);
            assert_eq!(
                u64::from(access_config.build(false, false).region_info.sim_access),
                access.as_u64().unwrap()
            );
        }
        let csharp = u32::try_from(dump["csharp_region_flags"].as_u64().unwrap()).unwrap();
        assert_eq!(handshake.region_flags, csharp);
        let classic = handshake.build(false, false);
        let pbr_packet = handshake.build(false, true);
        assert_eq!(classic.region_info.region_flags, handshake.region_flags);
        assert_eq!(classic.region_info.water_height, handshake.water_height);
        assert_eq!(
            classic.region_info.terrain_detail0,
            handshake.terrain_textures[0]
        );
        assert_eq!(classic.region_info.terrain_base0, Uuid::nil());
        assert!(pbr_packet.region_info.terrain_detail0.is_nil());
        assert_eq!(
            pbr_packet.region_info.terrain_detail1,
            handshake.terrain_pbr[1]
        );
        assert_eq!(
            classic.region_info.terrain_start_height00,
            handshake.terrain_start_heights[0]
        );
        assert_eq!(
            classic.region_info.terrain_height_range11,
            handshake.terrain_height_ranges[3]
        );
        let mut untouched = HandshakeConfig::for_region(region);
        let before = untouched.region_flags;
        let cache = untouched.cache_id;
        let missing = apply_stored_settings(
            Some(&ObjectStore {
                connection,
                kind: ObjectStoreKind::Sqlite,
            }),
            Uuid::nil(),
            &mut untouched,
        )
        .await
        .unwrap();
        assert!(missing.is_some());
        assert_eq!(untouched.region_flags, before);
        assert_ne!(untouched.cache_id, cache);
        assert_eq!(untouched.water_height, 20.0);
    }
}
