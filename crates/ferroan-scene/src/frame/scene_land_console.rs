// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The land console's door (Q703): the region's post into the frame for a
//! `land clear` and the frame's reset behind it — `TerrainFrame::land_clear`
//! and `Scene::apply_land_clear`.
//!
//! This file exists while `frame.rs` is being split (Q795c moves the
//! `impl Scene` banner groups into `frame/scene_<area>.rs`): the row's new
//! scene methods land here and `frame.rs` carries only the `mod` line, the
//! `Request` variant, the door and the dispatch arm, per the busy-file rule the
//! dispatcher set for this item. The map the reset leaves is
//! [`crate::parcels::clear`], and the commands are
//! `crates/ferroan-region/src/land_console.rs`.
//!
//! `land show` needs no door of its own: its two argument legs and its two
//! report legs read the region's parcel map through `TerrainFrame::parcels` and
//! `TerrainFrame::region_handle`, doors the frame already had, so the row adds no
//! post here. The detail leg reads the map's own `by_local_id` and not
//! [`TerrainFrame::parcel_known`] — the parcel-properties cap's door, which Q660
//! added and which this item's first draft routed the leg through before the two
//! report legs landed. The builders and the four OpenMetaverse name tables are
//! `crates/ferroan-region/src/land_console.rs`, and the recording that measures
//! them is `fixtures/god-land/observations.json`'s `landConsole` group
//! (docs/found/Q703.md).

use super::*;

impl TerrainFrame {
    /// `land clear` (Q703). One door with an answer, because the pin's handler
    /// runs `Clear(true)` (874-897) on the console thread and only then prints
    /// what it did (`LandManagementModule.cs` 2726-2729): the region's console
    /// handler blocks on this and answers with the pin's own line once the
    /// reset has run and its two queues have been offered.
    ///
    /// The question the pin asks before this (`ConsoleBase.Prompt`,
    /// `ConsoleBase.cs` 142-151) is asked by the handler, not here, because it
    /// belongs to the console session and not to the region.
    pub fn land_clear(&self) -> Result<Pending<crate::land_console::LandCleared>, TerrainError> {
        let (reply, answer) = pending();
        self.request(Request::LandClear { reply })?;
        Ok(answer)
    }
}

impl Scene {
    /// `LandManagementModule.Clear(setupDefaultParcel: true)` (874-897) over
    /// this region's parcels: the swap, the two queues and the sends.
    ///
    /// The reset itself is [`crate::parcels::clear`], which is `ResetSimLandObjects`
    /// (291-306) and `CreateDefaultParcel` (312-325) and answers both the map it
    /// leaves and the global ids it dropped.
    ///
    /// The two queues run in `Clear`'s own order, which is not the join's:
    /// `CreateDefaultParcel` (888) ends in `AddLandObject`'s `TriggerLandObjectAdded`
    /// (825), which `Scene.cs` 953 wires to `StoreLandObject`, so the default
    /// parcel is **stored before** the removal loop at 890-895 runs — the order
    /// `frame/oar_parcels.rs` keeps for the same call. The two sets are disjoint
    /// parcels: the reset's parcel is a new `LandData` and so a new random global
    /// id (`LandData.cs` 748), not one of the parcels it replaced, so no row is
    /// written over another and what the order decides is only the state a crash
    /// leaves behind. `write_land` runs a message's removals before its store, so
    /// a store and a removal set that collapse onto one message reach the table
    /// removals first either way.
    ///
    /// The pin's `Clear` sends nothing to a viewer — `SendLandUpdateToAvatarsOverMe`
    /// is called at 1320-1321, 1412 and 1983 and from `LandObject.cs` 2040,
    /// 2065 and 2166, and `ForEachClient(SendParcelOverlay)` at eleven other
    /// sites, and none of them is inside `Clear`, `ResetSimLandObjects` or
    /// `CreateDefaultParcel`. The sends below are Ferroan's own addition, which
    /// the row asks for ("the parcel reset with its messages to the viewers"):
    /// a viewer here reads its parcel state on `AgentMovementComplete` alone, so
    /// an avatar standing on the region would otherwise go on showing parcels
    /// that no longer exist until it moved or logged in again. docs/found/Q703.md
    /// records the divergence.
    pub(super) fn apply_land_clear(&mut self) -> crate::land_console::LandCleared {
        let region = self.region_info.sim_name.clone();
        let Some(current) = self.parcels.clone() else {
            // A scene with no parcel map holds no parcels and cannot reset any.
            // `open_scene` always gives one, so this is the shutdown window and
            // not a clear that failed halfway.
            log::warn!(
                "ferroan-scene: a land clear arrived at a scene holding no parcel map; nothing was reset"
            );
            return crate::land_console::LandCleared {
                region,
                ..Default::default()
            };
        };
        let crate::parcels::clear::Cleared { map, removed } = current.cleared(land_claim_now());
        let local_id = map.default_local_id().unwrap_or_default();
        let parcels = map.parcels().len();
        let next = Arc::new(map);
        self.parcels = Some(Arc::clone(&next));
        // 888's store, then 890-895's removals. The removal list is bounded by
        // `region.land-removals`, whose ceiling is `region.parcels`, so one
        // clear's old parcels always fit in a single call.
        if let Some(land) = Self::stored_land_write(&next, local_id) {
            self.queue_land_write(land);
        }
        self.queue_land_removals(removed.clone());
        // `frame/oar_parcels.rs`'s walk over the new map, which for a cleared
        // region is the one parcel every avatar stands over, and
        // `apply_parcel_divide`'s overlay to every client, because the overlay
        // is what lists the parcels a viewer can see and every one of them just
        // changed.
        for parcel in next.parcels() {
            self.send_land_update_over(parcel.local_id);
        }
        for (agent, _local) in self.viewer_order() {
            self.send_parcel_overlay(agent);
        }
        crate::land_console::LandCleared {
            region,
            reset: true,
            parcels,
            local_id,
            removed,
        }
    }
}

/// The claim time the pin's `Util.UnixTimeSinceEpoch` gives the parcel
/// `CreateDefaultParcel` (323) makes, read the way
/// [`crate::parcels::open_stored_parcels`] reads the one a startup's generated
/// default gets and the way `frame/oar_parcels.rs`'s `parcel_claim_now` reads
/// the one a load makes, so a parcel a clear creates and a parcel either of
/// those creates carries the same field from the same clock.
fn land_claim_now() -> i32 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i32
}
