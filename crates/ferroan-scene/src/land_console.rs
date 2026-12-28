// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The land console's seam types (Q703): what a `land clear` answers back from
//! the frame to the region's console handler, the way
//! [`crate::estate_console::ConsoleRegion`] answers an `estate show`.
//!
//! [`TerrainFrame::land_clear`] (`frame.rs`) is the door and
//! `frame/scene_land_console.rs` the apply behind it; the commands themselves
//! are `crates/ferroan-region/src/land_console.rs`. The map the reset leaves is
//! [`crate::parcels::clear`].

use uuid::Uuid;

/// What `land clear` (Q703) answers once the frame has run the reset.
///
/// [`Default`] is the answer for a scene holding no parcel map: the region's
/// name is not known, nothing was reset, and the removal list is empty. The pin
/// has no such leg — its module always holds a land list — so this is Ferroan's
/// own, and the handler answers it with one line naming the refusal the way
/// `estate console` answers a read that cannot reach the scene.
#[derive(Debug, Default, PartialEq)]
pub struct LandCleared {
    /// The region's name, `m_scene.Name` (`LandManagementModule.cs` 2729,
    /// 2733), read off the live scene the handler's two answers name.
    pub region: String,
    /// Whether the reset ran. False when the scene holds no parcel map.
    pub reset: bool,
    /// How many parcels the map holds after the reset. One: `Clear(true)`
    /// (874-897) leaves the region the single parcel `CreateDefaultParcel`
    /// (312-325) makes.
    pub parcels: usize,
    /// The local id that parcel carries. `ResetSimLandObjects` (302) puts
    /// `m_lastLandLocalID` back at `LandChannel.START_LAND_LOCAL_ID - 1`
    /// (`LandChannel.cs` 72), so `AddLandObject` (755) assigns 1 again.
    pub local_id: i32,
    /// The global id of every parcel the map held before the reset — the pin's
    /// `landworkList` (876-881), which `Clear` fires `TriggerLandObjectRemoved`
    /// for at 890-895 and which the frame queues for the database.
    pub removed: Vec<Uuid>,
}
